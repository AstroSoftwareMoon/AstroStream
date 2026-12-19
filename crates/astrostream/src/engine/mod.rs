//! Runtime engine: sources, compositor, audio, outputs.

pub mod audio;
pub mod browser;
pub mod captions;
pub mod compositor;
pub mod frames;
pub mod output;
pub mod overlays;
pub mod render;
pub mod segment;
pub mod sources;
pub mod text;

use astro_core::alerts::{AlertEvent, AlertQueue};
use astro_core::encode::{Codec, EncoderKind, VideoEncode, VideoFormat};
use astro_core::model::{Canvas, Id, SceneCollection, TransitionKind};
use astro_core::settings::{Profile, VideoSettings};
use frames::{OutputFrames, Slots};
use output::{RecordRequest, Recording, StreamRequest, Streaming};
use parking_lot::{Mutex, RwLock};
use std::path::PathBuf;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct ActiveTransition {
    pub from: Id,
    pub to: Id,
    pub kind: TransitionKind,
    pub start: Instant,
    pub duration_ms: u32,
}

/// State shared with the render thread.
pub struct Shared {
    pub collection: SceneCollection,
    pub video: VideoSettings,
    pub studio_mode: bool,
    pub preview_enabled: bool,
    pub transition: Option<ActiveTransition>,
    /// Set by the render thread when a transition finished.
    pub program_changed: bool,
}

/// A message for the UI (toast).
#[derive(Debug, Clone)]
pub struct Notice {
    pub text: String,
    pub error: bool,
    pub at: Instant,
}

pub struct Engine {
    pub shared: Arc<RwLock<Shared>>,
    pub slots: Slots,
    pub outputs: Arc<OutputFrames>,
    pub link: Arc<render::RenderLink>,
    pub sources: sources::SourceManager,
    pub audio: audio::AudioEngine,
    pub recordings: Vec<Recording>,
    pub streams: Vec<Streaming>,
    pub replay: Option<output::ReplayBuffer>,
    pub alerts: Arc<Mutex<AlertQueue>>,
    pub alert_duration: Arc<AtomicU32>,
    pub captions: Arc<Mutex<String>>,
    pub detected: Arc<Mutex<Option<Vec<EncoderKind>>>>,
    pub notices: Arc<Mutex<Vec<Notice>>>,
    pub last_recording: Arc<Mutex<Option<PathBuf>>>,
    pub caption_worker: Option<captions::CaptionWorker>,
    last_sync: Instant,
}

impl Engine {
    pub fn new(collection: SceneCollection, profile: &Profile, studio_mode: bool) -> Self {
        let detected = Arc::new(Mutex::new(None));
        {
            let d = detected.clone();
            std::thread::Builder::new()
                .name("encoder-detect".into())
                .spawn(move || {
                    let found = crate::ffmpeg::detect_encoders();
                    log::info!("working encoders: {found:?}");
                    *d.lock() = Some(found);
                })
                .ok();
        }
        Self {
            shared: Arc::new(RwLock::new(Shared {
                collection,
                video: profile.video.clone(),
                studio_mode,
                preview_enabled: true,
                transition: None,
                program_changed: false,
            })),
            slots: Slots::default(),
            outputs: Arc::new(OutputFrames::default()),
            link: Arc::new(render::RenderLink::default()),
            sources: sources::SourceManager::default(),
            audio: audio::AudioEngine::new(),
            recordings: Vec::new(),
            streams: Vec::new(),
            replay: None,
            alerts: Arc::new(Mutex::new(AlertQueue::default())),
            alert_duration: Arc::new(AtomicU32::new(profile.alerts.duration_ms)),
            captions: Arc::new(Mutex::new(String::new())),
            detected,
            notices: Arc::new(Mutex::new(Vec::new())),
            last_recording: Arc::new(Mutex::new(None)),
            caption_worker: None,
            last_sync: Instant::now() - std::time::Duration::from_secs(10),
        }
    }

    pub fn notify(&self, text: impl Into<String>, error: bool) {
        let text = text.into();
        if error {
            log::warn!("{text}");
        }
        self.notices.lock().push(Notice {
            text,
            error,
            at: Instant::now(),
        });
    }

    pub fn is_recording(&self) -> bool {
        !self.recordings.is_empty()
    }
    pub fn is_replay_active(&self) -> bool {
        self.replay.is_some()
    }

    pub fn start_replay(&mut self, profile: &Profile) -> Result<(), String> {
        if self.replay.is_some() {
            return Ok(());
        }
        let r = &profile.record;
        let enc = VideoEncode {
            encoder: self.encoder_for(r.encoder),
            codec: r.codec,
            preset: r.preset,
            rate: output::record_rate(r.quality),
            keyint_s: astro_core::encode::REPLAY_SEGMENT_S,
        };
        let rb = output::ReplayBuffer::start(
            Canvas::Landscape.index(),
            Self::canvas_format(profile, Canvas::Landscape),
            enc,
            r.audio_kbps,
            r.replay_seconds.clamp(5, 600),
            &mut self.audio,
            self.outputs.clone(),
        )?;
        self.replay = Some(rb);
        Ok(())
    }

    pub fn stop_replay(&mut self) {
        if let Some(r) = self.replay.take() {
            r.stop(&self.audio, &self.outputs);
        }
    }

    /// Writes the replay buffer to `folder`; reports through notices.
    pub fn save_replay(&self, folder: PathBuf) -> Result<(), String> {
        let Some(r) = &self.replay else {
            return Err(astro_core::i18n::tr("replay_not_running").to_string());
        };
        let now = chrono::Local::now();
        let name = now.format("Replay %Y-%m-%d %H-%M-%S.mp4").to_string();
        let notices = self.notices.clone();
        let last = self.last_recording.clone();
        r.save(folder.join(name), move |res| {
            let (text, error) = match res {
                Ok(p) => {
                    *last.lock() = Some(p.clone());
                    (
                        format!("{}: {}", astro_core::i18n::tr("replay_saved"), p.display()),
                        false,
                    )
                }
                Err(e) => (e, true),
            };
            notices.lock().push(Notice {
                text,
                error,
                at: Instant::now(),
            });
        });
        Ok(())
    }

    pub fn is_streaming(&self) -> bool {
        !self.streams.is_empty()
    }

    /// Program/preview switching that respects studio mode.
    pub fn select_scene(&self, id: Id, kind: TransitionKind, duration_ms: u32) {
        let mut s = self.shared.write();
        if s.studio_mode {
            s.collection.preview = id;
        } else {
            Self::transition_locked(&mut s, id, kind, duration_ms);
        }
    }

    /// Studio mode: send preview live.
    pub fn transition_to_preview(&self, kind: TransitionKind, duration_ms: u32) {
        let mut s = self.shared.write();
        let to = s.collection.preview;
        Self::transition_locked(&mut s, to, kind, duration_ms);
    }

    fn transition_locked(s: &mut Shared, to: Id, kind: TransitionKind, duration_ms: u32) {
        let from = match &s.transition {
            Some(t) => t.to,
            None => s.collection.program,
        };
        if from == to {
            return;
        }
        if kind == TransitionKind::Cut || duration_ms == 0 {
            s.transition = None;
            s.collection.program = to;
            s.program_changed = true;
        } else {
            s.transition = Some(ActiveTransition {
                from,
                to,
                kind,
                start: Instant::now(),
                duration_ms,
            });
        }
    }

    pub fn push_alert(&self, e: AlertEvent) {
        self.alerts.lock().push(e);
    }

    /// Called every UI frame: keeps sources/audio in sync with the model
    /// and watches outputs.
    pub fn tick(&mut self, profile: &Profile, force: bool) {
        if !force && self.last_sync.elapsed().as_millis() < 200 {
            return;
        }
        self.last_sync = Instant::now();
        let (sources, active, audio) = {
            let s = self.shared.read();
            let mut scenes = vec![s.collection.program];
            if s.studio_mode {
                scenes.push(s.collection.preview);
            }
            if let Some(t) = &s.transition {
                scenes.push(t.from);
                scenes.push(t.to);
            }
            (
                s.collection.sources.clone(),
                s.collection.active_sources(&scenes),
                s.collection.audio.clone(),
            )
        };
        let env = sources::SourceEnv {
            fps: profile.video.fps,
            alerts: self.alerts.clone(),
            alert_duration_ms: self.alert_duration.clone(),
            captions: self.captions.clone(),
            sounds: self.audio.sound_player(),
            audio: self.audio.media_starter(),
        };
        self.sources.sync(&sources, &active, &self.slots, &env);
        // Live captions run only while a captions source is visible.
        let want = sources
            .iter()
            .filter(|s| active.contains(&s.id))
            .find_map(|s| match &s.kind {
                astro_core::model::SourceKind::Captions {
                    audio_source: Some(a),
                    ..
                } => Some(*a),
                _ => None,
            })
            .map(|a| {
                (
                    a,
                    profile.captions.model_path.clone(),
                    profile.captions.language.clone(),
                )
            });
        if want.as_ref() != self.caption_worker.as_ref().map(|w| &w.key) {
            self.caption_worker = None;
            self.audio.set_caption_tap(None);
            self.captions.lock().clear();
            if let Some((audio_id, model, lang)) = want {
                let (tx, rx) = crossbeam_channel::bounded(500);
                self.audio.set_caption_tap(Some((audio_id, tx)));
                self.caption_worker = Some(captions::CaptionWorker::start(
                    audio_id,
                    model,
                    lang,
                    rx,
                    self.captions.clone(),
                ));
            }
        }
        self.audio.sync(&audio, &profile.monitor_device);
        self.alert_duration.store(
            profile.alerts.duration_ms,
            std::sync::atomic::Ordering::Relaxed,
        );

        // Outputs that died on their own.
        if self.recordings.iter().any(|r| r.failed()) {
            let err = self
                .recordings
                .iter()
                .map(|r| r.stats.lock().last_error.clone())
                .find(|e| !e.is_empty());
            self.notify(
                format!(
                    "{}: {}",
                    astro_core::i18n::tr("encoder_error"),
                    err.unwrap_or_default()
                ),
                true,
            );
            self.stop_recording();
        }
        if self.replay.as_ref().is_some_and(|r| r.failed()) {
            let err = self
                .replay
                .as_ref()
                .map(|r| r.stats.lock().last_error.clone())
                .unwrap_or_default();
            self.notify(
                format!("{}: {err}", astro_core::i18n::tr("encoder_error")),
                true,
            );
            self.stop_replay();
        }
        if self.streams.iter().any(|s| s.failed()) {
            let err = self
                .streams
                .iter()
                .map(|r| r.stats.lock().last_error.clone())
                .find(|e| !e.is_empty());
            self.notify(
                format!(
                    "{}: {}",
                    astro_core::i18n::tr("encoder_error"),
                    err.unwrap_or_default()
                ),
                true,
            );
            self.stop_stream();
        }
    }

    pub fn encoder_for(&self, choice: EncoderKind) -> EncoderKind {
        let detected = self.detected.lock().clone().unwrap_or_default();
        output::resolve_encoder(choice, &detected)
    }

    fn canvas_format(profile: &Profile, canvas: Canvas) -> VideoFormat {
        let (w, h) = match canvas {
            Canvas::Landscape => profile.video.landscape,
            Canvas::Portrait => profile.video.portrait,
        };
        VideoFormat {
            width: w,
            height: h,
            fps: profile.video.fps,
        }
    }

    pub fn start_recording(&mut self, profile: &Profile, folder: PathBuf) -> Result<(), String> {
        if self.is_recording() {
            return Ok(());
        }
        let r = &profile.record;
        let enc = VideoEncode {
            encoder: self.encoder_for(r.encoder),
            codec: r.codec,
            preset: r.preset,
            rate: output::record_rate(r.quality),
            keyint_s: 2,
        };
        let names = {
            let s = self.shared.read();
            s.collection
                .audio
                .iter()
                .map(|a| (a.tracks, a.name.clone()))
                .collect::<Vec<_>>()
        };
        let mut tracks = Vec::new();
        for t in 0..astro_core::audio::TRACKS {
            if r.tracks & (1 << t) != 0 {
                let title = if t == 0 {
                    "Mix".to_string()
                } else {
                    names
                        .iter()
                        .filter(|(mask, _)| mask & (1 << t) != 0)
                        .map(|(_, n)| n.clone())
                        .collect::<Vec<_>>()
                        .join(" + ")
                };
                tracks.push((
                    t,
                    if title.is_empty() {
                        format!("Track {}", t + 1)
                    } else {
                        title
                    },
                ));
            }
        }
        let now = chrono::Local::now();
        use chrono::{Datelike, Timelike};
        let date = (now.year(), now.month(), now.day());
        let time = (now.hour(), now.minute(), now.second());
        let mut canvases = vec![Canvas::Landscape];
        if profile.video.vertical_enabled && r.record_vertical {
            canvases.push(Canvas::Portrait);
        }
        for canvas in canvases {
            let suffix = if canvas == Canvas::Portrait {
                " vertical"
            } else {
                ""
            };
            let name = astro_core::encode::recording_file_name(date, time, suffix, r.container);
            let req = RecordRequest {
                canvas: canvas.index(),
                video: Self::canvas_format(profile, canvas),
                encode: enc.clone(),
                audio_kbps: r.audio_kbps,
                container: r.container,
                path: folder.join(name),
                tracks: tracks.clone(),
            };
            match Recording::start(req, &mut self.audio, self.outputs.clone()) {
                Ok(rec) => self.recordings.push(rec),
                Err(e) => {
                    self.stop_recording();
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    pub fn stop_recording(&mut self) {
        for rec in self.recordings.drain(..) {
            let notices = self.notices.clone();
            let last = self.last_recording.clone();
            rec.stop(&self.audio, &self.outputs, move |res| {
                let (text, error) = match res {
                    Ok(p) => {
                        *last.lock() = Some(p.clone());
                        (
                            format!(
                                "{}: {}",
                                astro_core::i18n::tr("recording_saved"),
                                p.display()
                            ),
                            false,
                        )
                    }
                    Err(e) => (e, true),
                };
                notices.lock().push(Notice {
                    text,
                    error,
                    at: Instant::now(),
                });
            });
        }
    }

    pub fn start_stream(&mut self, profile: &Profile) -> Result<(), String> {
        if self.is_streaming() {
            return Ok(());
        }
        let dests: Vec<_> = profile
            .destinations
            .iter()
            .filter(|d| d.enabled)
            .cloned()
            .collect();
        if dests.is_empty() {
            return Err(astro_core::i18n::tr("err_no_destinations").into());
        }
        for d in &dests {
            if let Err(k) = d.validate() {
                return Err(format!("{}: {}", d.name, astro_core::i18n::tr(k)));
            }
        }
        if !profile.video.vertical_enabled {
            if let Some(d) = dests.iter().find(|d| d.canvas == Canvas::Portrait) {
                return Err(format!(
                    "{}: {}",
                    d.name,
                    astro_core::i18n::tr("vertical_enabled")
                ));
            }
        }
        let st = &profile.stream;
        let groups = astro_core::services::encoder_groups(&dests, |c| match c {
            Canvas::Landscape => st.bitrate_kbps,
            Canvas::Portrait => st.vertical_bitrate_kbps,
        });
        for (canvas, kbps, group) in groups {
            if let Err(e) = self.start_group(profile, canvas, kbps, group) {
                self.stop_stream();
                return Err(e);
            }
        }
        Ok(())
    }

    fn start_group(
        &mut self,
        profile: &Profile,
        canvas: Canvas,
        kbps: u32,
        group: Vec<astro_core::services::Destination>,
    ) -> Result<(), String> {
        let st = &profile.stream;
        let req = StreamRequest {
            canvas: canvas.index(),
            video: Self::canvas_format(profile, canvas),
            encode: VideoEncode {
                encoder: self.encoder_for(st.encoder),
                codec: Codec::H264,
                preset: st.preset,
                rate: astro_core::encode::RateControl::Cbr(kbps),
                keyint_s: st.keyint_s,
            },
            audio_kbps: st.audio_kbps,
            destinations: group,
        };
        let s = Streaming::start(req, &mut self.audio, self.outputs.clone())?;
        self.streams.push(s);
        Ok(())
    }

    /// While live: starts or stops a single destination without
    /// interrupting the others. Destinations join the encoder that already
    /// produces their canvas/bitrate, or get a new one.
    pub fn set_destination_live(
        &mut self,
        profile: &Profile,
        id: Id,
        on: bool,
    ) -> Result<(), String> {
        if !self.is_streaming() {
            return Ok(());
        }
        if on {
            let Some(d) = profile.destinations.iter().find(|d| d.id == id).cloned() else {
                return Err("unknown destination".into());
            };
            if let Err(k) = d.validate() {
                return Err(format!("{}: {}", d.name, astro_core::i18n::tr(k)));
            }
            if d.canvas == Canvas::Portrait && !profile.video.vertical_enabled {
                return Err(format!(
                    "{}: {}",
                    d.name,
                    astro_core::i18n::tr("vertical_enabled")
                ));
            }
            if self.streams.iter().any(|s| s.has_destination(id)) {
                return Ok(());
            }
            let kbps = d.bitrate_kbps.unwrap_or(match d.canvas {
                Canvas::Landscape => profile.stream.bitrate_kbps,
                Canvas::Portrait => profile.stream.vertical_bitrate_kbps,
            });
            match self
                .streams
                .iter()
                .find(|s| s.canvas == d.canvas.index() && s.kbps == kbps)
            {
                Some(s) => s.add_destination(&d),
                None => self.start_group(profile, d.canvas, kbps, vec![d])?,
            }
        } else {
            let mut empty = Vec::new();
            for (i, s) in self.streams.iter().enumerate() {
                if s.has_destination(id) && s.remove_destination(id) == 0 {
                    empty.push(i);
                }
            }
            for i in empty.into_iter().rev() {
                let s = self.streams.remove(i);
                s.stop(&self.audio, &self.outputs);
            }
        }
        Ok(())
    }

    /// Status of every live destination.
    pub fn relay_statuses(&self) -> Vec<output::RelayStatus> {
        self.streams.iter().flat_map(|s| s.relays()).collect()
    }

    pub fn stream_started(&self) -> Option<Instant> {
        self.streams.iter().map(|s| s.started).min()
    }

    pub fn stop_stream(&mut self) {
        for s in self.streams.drain(..) {
            s.stop(&self.audio, &self.outputs);
        }
    }

    pub fn shutdown(&mut self) {
        self.stop_stream();
        self.stop_recording();
        self.stop_replay();
        self.sources.shutdown();
        self.link
            .running
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }
}
