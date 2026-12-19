//! Real-time audio: device capture, the 10 ms mixer clock, monitoring and
//! the PCM feeds for recordings/streams.
//!
//! The mixer thread is the master clock: it produces exactly 100 blocks per
//! second of wall time. Every capture device is resampled onto that clock
//! (see `astro_core::audio::resync`), and the video writer uses the same wall
//! clock, so audio and video can't drift apart.
#![allow(dead_code)] // some accessors exist for diagnostics and tests

use astro_core::audio::meter::MeterReading;
use astro_core::audio::mixer::{MixOutput, SourceProcessor, TrackMixer};
use astro_core::audio::resync::ResyncBuffer;
use astro_core::audio::{AudioKind, AudioSource, Block, MonitorMode, BLOCK, SAMPLE_RATE, TRACKS};
use astro_core::model::Id;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{bounded, Receiver, Sender, TrySendError};
use parking_lot::{Mutex, RwLock};
use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

type Buf = Arc<Mutex<ResyncBuffer>>;

#[derive(Clone, Copy, Default)]
pub struct ChannelStats {
    pub reading: [MeterReading; 2],
    pub comp_reduction_db: f32,
    pub gate_open: bool,
    pub active: bool,
}

/// A consumer of one mixer track (recording / stream encoder input).
struct Sink {
    id: u64,
    track: usize,
    tx: Sender<Vec<u8>>,
}

#[derive(Default)]
struct Shared {
    config: RwLock<Vec<AudioSource>>,
    buffers: RwLock<HashMap<Id, Buf>>,
    stats: Mutex<HashMap<Id, ChannelStats>>,
    track_stats: Mutex<[[MeterReading; 2]; TRACKS]>,
    sinks: Mutex<Vec<Sink>>,
    monitor: Mutex<Option<Buf>>,
    /// Mono 48 kHz feed of one source for live captions.
    caption_tap: Mutex<Option<(Id, Sender<Vec<f32>>)>>,
    errors: Mutex<HashMap<Id, String>>,
    dropped_blocks: AtomicU64,
    running: AtomicBool,
    /// Effects bus (alert sounds): mixed into track 1 and the monitor.
    fx: Mutex<Option<Buf>>,
    /// Audio of playing video files, by source id (mixed into track 1).
    media: Mutex<HashMap<Id, Buf>>,
}

/// Plays the audio track of a video file in real time into the mix.
/// Dropping it stops playback.
pub struct MediaAudio {
    shared: Arc<Shared>,
    id: Id,
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<std::process::Child>>>,
}

impl Drop for MediaAudio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(mut c) = self.child.lock().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.shared.media.lock().remove(&self.id);
    }
}

/// ffmpeg arguments decoding a file's audio as real-time f32 stereo 48 kHz.
pub fn media_audio_args(path: &str, looping: bool) -> Vec<String> {
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostdin", "-re"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    if looping {
        a.extend(["-stream_loop".into(), "-1".into()]);
    }
    a.extend(
        [
            "-i", path, "-vn", "-ac", "2", "-ar", "48000", "-f", "f32le", "pipe:1",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    a
}

/// Lets sources start media audio without owning the engine.
#[derive(Clone)]
pub struct MediaStarter {
    engine: Arc<Shared>,
}

impl MediaStarter {
    pub fn media_audio(&self, id: Id, path: &str, looping: bool) -> MediaAudio {
        AudioEngine::start_media(&self.engine, id, path, looping)
    }
}

/// Plays alert sounds into the mix so viewers hear them too.
#[derive(Clone)]
pub struct SoundPlayer {
    shared: Arc<Shared>,
}

impl SoundPlayer {
    fn bus(&self) -> Buf {
        self.shared
            .fx
            .lock()
            .get_or_insert_with(|| Arc::new(Mutex::new(ResyncBuffer::new(SAMPLE_RATE))))
            .clone()
    }

    /// Built-in two-note chime (no file needed).
    pub fn chime(&self, volume_db: f32) {
        let samples = chime_samples(astro_core::audio::db_to_lin(volume_db));
        let bus = self.bus();
        std::thread::spawn(move || feed_realtime(&bus, &samples));
    }

    /// Decodes any audio file with ffmpeg and plays it in real time
    /// (falls back to the chime if the file can't be decoded).
    pub fn file(&self, path: &str, volume_db: f32) {
        let player = self.clone();
        let args: Vec<String> = [
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-t",
            "15",
            "-i",
            path,
            "-vn",
            "-ac",
            "2",
            "-ar",
            "48000",
            "-f",
            "f32le",
            "pipe:1",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        std::thread::spawn(move || {
            let decoded = crate::ffmpeg::ffmpeg_path().and_then(|ff| {
                crate::ffmpeg::command(&ff)
                    .args(&args)
                    .stdin(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .output()
                    .ok()
                    .filter(|o| o.status.success() && !o.stdout.is_empty())
                    .map(|o| o.stdout)
            });
            match decoded {
                Some(bytes) => {
                    let g = astro_core::audio::db_to_lin(volume_db);
                    let samples: Vec<f32> = bytes
                        .chunks_exact(4)
                        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) * g)
                        .collect();
                    feed_realtime(&player.bus(), &samples);
                }
                None => player.chime(volume_db),
            }
        });
    }
}

/// Writes interleaved stereo samples into the bus at real-time pace.
fn feed_realtime(bus: &Buf, samples: &[f32]) {
    for chunk in samples.chunks(BLOCK * 2) {
        bus.lock().push_interleaved(chunk, 2);
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A soft "ding-dong" in the AstroStream style: two sine notes with decay.
pub fn chime_samples(gain: f32) -> Vec<f32> {
    let sr = SAMPLE_RATE as f32;
    let len = (sr * 1.1) as usize;
    let mut out = Vec::with_capacity(len * 2);
    for i in 0..len {
        let t = i as f32 / sr;
        let note = |f: f32, start: f32| {
            if t < start {
                return 0.0;
            }
            let tt = t - start;
            let env = (1.0 - (-tt * 60.0).exp()) * (-tt * 4.0).exp();
            env * ((2.0 * std::f32::consts::PI * f * tt).sin()
                + 0.3 * (2.0 * std::f32::consts::PI * f * 2.0 * tt).sin())
        };
        let v = (note(880.0, 0.0) + note(1318.5, 0.16)) * 0.35 * gain;
        out.push(v);
        out.push(v);
    }
    out
}

enum DeviceCmd {
    Start(AudioSource),
    Stop(Id),
    Monitor(Option<String>),
}

pub struct AudioEngine {
    shared: Arc<Shared>,
    cmd: Sender<DeviceCmd>,
    started: HashMap<Id, String>,
    monitor_on: Option<String>,
    next_sink: u64,
}

fn device_key(a: &AudioSource) -> String {
    serde_json::to_string(&a.kind).unwrap_or_default()
}

impl AudioEngine {
    pub fn new() -> Self {
        let shared = Arc::new(Shared::default());
        shared.running.store(true, Ordering::SeqCst);
        let (tx, rx) = bounded::<DeviceCmd>(64);
        {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("audio-devices".into())
                .spawn(move || device_thread(shared, rx))
                .expect("spawn audio device thread");
        }
        {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("audio-mixer".into())
                .spawn(move || mixer_thread(shared))
                .expect("spawn mixer thread");
        }
        Self {
            shared,
            cmd: tx,
            started: HashMap::new(),
            monitor_on: None,
            next_sink: 1,
        }
    }

    /// Applies the mixer configuration: starts/stops devices as needed.
    pub fn sync(&mut self, sources: &[AudioSource], monitor_device: &str) {
        *self.shared.config.write() = sources.to_vec();
        for s in sources {
            let key = device_key(s);
            if self.started.get(&s.id) != Some(&key) {
                if self.started.contains_key(&s.id) {
                    let _ = self.cmd.send(DeviceCmd::Stop(s.id));
                }
                self.shared
                    .buffers
                    .write()
                    .entry(s.id)
                    .or_insert_with(|| Arc::new(Mutex::new(ResyncBuffer::new(SAMPLE_RATE))));
                let _ = self.cmd.send(DeviceCmd::Start(s.clone()));
                self.started.insert(s.id, key);
            }
            if let Some(b) = self.shared.buffers.read().get(&s.id) {
                b.lock().set_delay_ms(s.sync_offset_ms);
            }
        }
        let gone: Vec<Id> = self
            .started
            .keys()
            .filter(|id| !sources.iter().any(|s| s.id == **id))
            .copied()
            .collect();
        for id in gone {
            let _ = self.cmd.send(DeviceCmd::Stop(id));
            self.started.remove(&id);
            self.shared.buffers.write().remove(&id);
            self.shared.stats.lock().remove(&id);
        }
        let want_monitor = sources
            .iter()
            .any(|s| s.monitor != MonitorMode::Off)
            .then(|| monitor_device.to_string());
        if want_monitor != self.monitor_on {
            let _ = self.cmd.send(DeviceCmd::Monitor(want_monitor.clone()));
            self.monitor_on = want_monitor;
        }
    }

    pub fn stats(&self, id: Id) -> ChannelStats {
        self.shared
            .stats
            .lock()
            .get(&id)
            .copied()
            .unwrap_or_default()
    }

    pub fn track_stats(&self, track: usize) -> [MeterReading; 2] {
        self.shared.track_stats.lock()[track]
    }

    pub fn error(&self, id: Id) -> Option<String> {
        self.shared.errors.lock().get(&id).cloned()
    }

    /// Subscribes to a track's PCM (interleaved f32 LE stereo, 10 ms chunks).
    pub fn add_sink(&mut self, track: usize) -> (u64, Receiver<Vec<u8>>) {
        // 6 s of buffering while ffmpeg starts up.
        let (tx, rx) = bounded(600);
        let id = self.next_sink;
        self.next_sink += 1;
        self.shared.sinks.lock().push(Sink {
            id,
            track: track.min(TRACKS - 1),
            tx,
        });
        (id, rx)
    }

    pub fn remove_sink(&self, id: u64) {
        self.shared.sinks.lock().retain(|s| s.id != id);
    }

    pub fn set_caption_tap(&self, tap: Option<(Id, Sender<Vec<f32>>)>) {
        *self.shared.caption_tap.lock() = tap;
    }

    pub fn media_starter(&self) -> MediaStarter {
        MediaStarter {
            engine: self.shared.clone(),
        }
    }

    /// Starts the audio of a video file source.
    fn start_media(shared: &Arc<Shared>, id: Id, path: &str, looping: bool) -> MediaAudio {
        let buf: Buf = Arc::new(Mutex::new(ResyncBuffer::new(SAMPLE_RATE)));
        shared.media.lock().insert(id, buf.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let child: Arc<Mutex<Option<std::process::Child>>> = Arc::new(Mutex::new(None));
        let args = media_audio_args(path, looping);
        let (s, c) = (stop.clone(), child.clone());
        std::thread::Builder::new()
            .name("media-audio".into())
            .spawn(move || {
                let Ok(mut ch) = crate::ffmpeg::spawn(&args, false, true) else {
                    return;
                };
                let mut out = ch.stdout.take().expect("stdout");
                *c.lock() = Some(ch);
                let mut bytes = vec![0u8; 480 * 2 * 4];
                while !s.load(Ordering::SeqCst) && out.read_exact(&mut bytes).is_ok() {
                    let f: Vec<f32> = bytes
                        .chunks_exact(4)
                        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                        .collect();
                    buf.lock().push_interleaved(&f, 2);
                }
            })
            .ok();
        MediaAudio {
            shared: shared.clone(),
            id,
            stop,
            child,
        }
    }

    pub fn sound_player(&self) -> SoundPlayer {
        SoundPlayer {
            shared: self.shared.clone(),
        }
    }

    pub fn dropped_blocks(&self) -> u64 {
        self.shared.dropped_blocks.load(Ordering::Relaxed)
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shared.running.store(false, Ordering::SeqCst);
    }
}

// ───────────────────────────── mixer clock ─────────────────────────────

fn mixer_thread(shared: Arc<Shared>) {
    let mut processors: HashMap<Id, SourceProcessor> = HashMap::new();
    let mut blocks: HashMap<Id, Block> = HashMap::new();
    let mut mixer = TrackMixer::default();
    let mut out = MixOutput::default();
    let mut bytes = Vec::with_capacity(BLOCK * 8);
    let mut media_blocks: HashMap<Id, Block> = HashMap::new();
    let mut media_cfg = AudioSource::new(
        "Media",
        AudioKind::Input {
            device: String::new(),
        },
        0,
    );
    media_cfg.tracks = 1;
    media_cfg.monitor = MonitorMode::Off;
    let mut fx_block = Block::silent();
    let mut fx_cfg = AudioSource::new(
        "Alerts",
        AudioKind::Input {
            device: String::new(),
        },
        0,
    );
    fx_cfg.tracks = 1;
    fx_cfg.monitor = MonitorMode::MonitorAndOutput;
    let period = Duration::from_micros(1_000_000 * BLOCK as u64 / SAMPLE_RATE as u64);
    let t0 = Instant::now();
    let mut k: u64 = 0;
    while shared.running.load(Ordering::SeqCst) {
        let due = t0 + period * (k as u32 + 1);
        let now = Instant::now();
        if due > now {
            std::thread::sleep(due - now);
        }
        // If we fell far behind (machine suspended), resynchronise.
        let behind = Instant::now().saturating_duration_since(t0 + period * (k as u32 + 1));
        if behind > Duration::from_millis(500) {
            k += (behind.as_micros() / period.as_micros()) as u64;
        }
        k += 1;

        let config = shared.config.read().clone();
        let buffers = shared.buffers.read().clone();
        let mut active = HashMap::new();
        for s in &config {
            let block = blocks.entry(s.id).or_default();
            let real = match buffers.get(&s.id) {
                Some(b) => b.lock().pull(block),
                None => {
                    block.clear();
                    false
                }
            };
            active.insert(s.id, real);
            if let Some((tap_id, tx)) = shared.caption_tap.lock().as_ref() {
                if *tap_id == s.id {
                    let mono: Vec<f32> = block.ch[0]
                        .iter()
                        .zip(&block.ch[1])
                        .map(|(a, b)| (a + b) * 0.5)
                        .collect();
                    let _ = tx.try_send(mono);
                }
            }
            processors.entry(s.id).or_default().process(s, block);
        }
        processors.retain(|id, _| config.iter().any(|s| s.id == *id));
        blocks.retain(|id, _| config.iter().any(|s| s.id == *id));

        // Effects bus (alert sounds) → main track and monitor.
        let fx_real = match shared.fx.lock().as_ref() {
            Some(b) => b.lock().pull(&mut fx_block),
            None => false,
        };
        // Video files' own audio → main track.
        let media: Vec<(Id, Buf)> = shared
            .media
            .lock()
            .iter()
            .map(|(k, v)| (*k, v.clone()))
            .collect();
        media_blocks.retain(|id, _| media.iter().any(|(m, _)| m == id));
        let mut media_live = Vec::new();
        for (id, b) in &media {
            let block = media_blocks.entry(*id).or_default();
            if b.lock().pull(block) {
                media_live.push(*id);
            }
        }
        mixer.mix(
            config
                .iter()
                .filter_map(|s| Some((s, blocks.get(&s.id)?)))
                .chain(fx_real.then_some((&fx_cfg, &fx_block)))
                .chain(
                    media_live
                        .iter()
                        .filter_map(|id| Some((&media_cfg, media_blocks.get(id)?))),
                ),
            &mut out,
        );

        {
            let mut stats = shared.stats.lock();
            for s in &config {
                if let Some(p) = processors.get(&s.id) {
                    stats.insert(
                        s.id,
                        ChannelStats {
                            reading: p.reading,
                            comp_reduction_db: p.comp_reduction_db,
                            gate_open: p.gate_open,
                            active: active.get(&s.id).copied().unwrap_or(false),
                        },
                    );
                }
            }
            *shared.track_stats.lock() = out.track_readings;
        }

        {
            let sinks = shared.sinks.lock();
            for sink in sinks.iter() {
                bytes.clear();
                out.tracks[sink.track].write_interleaved_f32(&mut bytes);
                if let Err(TrySendError::Full(_)) = sink.tx.try_send(bytes.clone()) {
                    shared.dropped_blocks.fetch_add(1, Ordering::Relaxed);
                }
            }
        }

        if let Some(m) = shared.monitor.lock().as_ref() {
            let mut inter = Vec::with_capacity(BLOCK * 2);
            for i in 0..BLOCK {
                inter.push(out.monitor.ch[0][i]);
                inter.push(out.monitor.ch[1][i]);
            }
            m.lock().push_interleaved(&inter, 2);
        }
    }
}

// ───────────────────────────── devices ─────────────────────────────

enum Capture {
    Cpal(cpal::Stream),
    Process(Arc<AtomicBool>, Arc<Mutex<Option<std::process::Child>>>),
}

fn device_thread(shared: Arc<Shared>, rx: Receiver<DeviceCmd>) {
    let mut captures: HashMap<Id, Capture> = HashMap::new();
    let mut monitor: Option<cpal::Stream> = None;
    while let Ok(cmd) = rx.recv() {
        match cmd {
            DeviceCmd::Start(src) => {
                let buf = shared.buffers.read().get(&src.id).cloned();
                let Some(buf) = buf else { continue };
                match start_capture(&src, buf) {
                    Ok(c) => {
                        shared.errors.lock().remove(&src.id);
                        captures.insert(src.id, c);
                    }
                    Err(e) => {
                        log::warn!("audio source {}: {e}", src.name);
                        shared.errors.lock().insert(src.id, e);
                    }
                }
            }
            DeviceCmd::Stop(id) => {
                if let Some(c) = captures.remove(&id) {
                    stop_capture(c);
                }
            }
            DeviceCmd::Monitor(dev) => {
                monitor = None;
                *shared.monitor.lock() = None;
                if let Some(dev) = dev {
                    match start_monitor(&dev) {
                        Ok((stream, buf)) => {
                            *shared.monitor.lock() = Some(buf);
                            monitor = Some(stream);
                        }
                        Err(e) => log::warn!("monitoring: {e}"),
                    }
                }
            }
        }
    }
    drop(monitor);
    for (_, c) in captures {
        stop_capture(c);
    }
}

fn stop_capture(c: Capture) {
    match c {
        Capture::Cpal(s) => drop(s),
        Capture::Process(stop, child) => {
            stop.store(true, Ordering::SeqCst);
            if let Some(mut ch) = child.lock().take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
        }
    }
}

fn find_device(host: &cpal::Host, name: &str, output: bool) -> Option<cpal::Device> {
    if name.is_empty() {
        return if output {
            host.default_output_device()
        } else {
            host.default_input_device()
        };
    }
    let mut it: Box<dyn Iterator<Item = cpal::Device>> = if output {
        Box::new(host.output_devices().ok()?)
    } else {
        Box::new(host.input_devices().ok()?)
    };
    it.find(|d| d.description().map(|x| x.name() == name).unwrap_or(false))
}

fn start_capture(src: &AudioSource, buf: Buf) -> Result<Capture, String> {
    match &src.kind {
        AudioKind::Input { device } => {
            let host = cpal::default_host();
            let dev = find_device(&host, device, false)
                .or_else(|| host.default_input_device())
                .ok_or("no input device")?;
            cpal_input(&dev, buf, false).map(Capture::Cpal)
        }
        AudioKind::Desktop { device } => {
            #[cfg(windows)]
            {
                // WASAPI: an output device opened for input = loopback.
                let host = cpal::default_host();
                let dev = find_device(&host, device, true)
                    .or_else(|| host.default_output_device())
                    .ok_or("no output device")?;
                cpal_input(&dev, buf, true).map(Capture::Cpal)
            }
            #[cfg(target_os = "linux")]
            {
                pulse_monitor(device, buf)
            }
            #[cfg(target_os = "macos")]
            {
                let _ = (device, buf);
                Err("macOS needs a loopback device (e.g. BlackHole) added as a microphone".into())
            }
        }
    }
}

fn cpal_input(dev: &cpal::Device, buf: Buf, loopback: bool) -> Result<cpal::Stream, String> {
    let cfg = if loopback {
        dev.default_output_config()
    } else {
        dev.default_input_config()
    }
    .map_err(|e| e.to_string())?;
    let rate = cfg.sample_rate();
    let channels = cfg.channels() as usize;
    *buf.lock() = ResyncBuffer::new(rate);
    let err = |e: cpal::Error| log::warn!("audio stream error: {e}");
    let config = cfg.config();
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => {
            let b = buf.clone();
            dev.build_input_stream::<f32, _, _>(
                config,
                move |data, _| b.lock().push_interleaved(data, channels),
                err,
                None,
            )
        }
        cpal::SampleFormat::I16 => {
            let b = buf.clone();
            dev.build_input_stream::<i16, _, _>(
                config,
                move |data, _| {
                    let f: Vec<f32> = data.iter().map(|s| *s as f32 / 32768.0).collect();
                    b.lock().push_interleaved(&f, channels)
                },
                err,
                None,
            )
        }
        cpal::SampleFormat::I32 => {
            let b = buf.clone();
            dev.build_input_stream::<i32, _, _>(
                config,
                move |data, _| {
                    let f: Vec<f32> = data.iter().map(|s| *s as f32 / 2_147_483_648.0).collect();
                    b.lock().push_interleaved(&f, channels)
                },
                err,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let b = buf.clone();
            dev.build_input_stream::<u16, _, _>(
                config,
                move |data, _| {
                    let f: Vec<f32> = data
                        .iter()
                        .map(|s| (*s as f32 - 32768.0) / 32768.0)
                        .collect();
                    b.lock().push_interleaved(&f, channels)
                },
                err,
                None,
            )
        }
        other => return Err(format!("unsupported sample format {other:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

#[cfg(target_os = "linux")]
fn pulse_monitor(device: &str, buf: Buf) -> Result<Capture, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let child: Arc<Mutex<Option<std::process::Child>>> = Arc::new(Mutex::new(None));
    let (s, c) = (stop.clone(), child.clone());
    let args = astro_core::capture::pulse_monitor_args(device);
    *buf.lock() = ResyncBuffer::new(SAMPLE_RATE);
    std::thread::Builder::new()
        .name("desktop-audio".into())
        .spawn(move || {
            while !s.load(Ordering::SeqCst) {
                let Ok(mut ch) = crate::ffmpeg::spawn(&args, false, true) else {
                    std::thread::sleep(Duration::from_secs(3));
                    continue;
                };
                let mut out = ch.stdout.take().expect("stdout");
                *c.lock() = Some(ch);
                let mut bytes = vec![0u8; 480 * 2 * 4];
                while out.read_exact(&mut bytes).is_ok() {
                    let f: Vec<f32> = bytes
                        .chunks_exact(4)
                        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                        .collect();
                    buf.lock().push_interleaved(&f, 2);
                }
                if let Some(mut ch) = c.lock().take() {
                    let _ = ch.kill();
                    let _ = ch.wait();
                }
                if !s.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_secs(2));
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Capture::Process(stop, child))
}

fn start_monitor(device: &str) -> Result<(cpal::Stream, Buf), String> {
    let host = cpal::default_host();
    let dev = find_device(&host, device, true)
        .or_else(|| host.default_output_device())
        .ok_or("no output device")?;
    let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
    let rate = cfg.sample_rate();
    let channels = cfg.channels() as usize;
    let buf: Buf = Arc::new(Mutex::new(ResyncBuffer::with_rates(SAMPLE_RATE, rate)));
    let b = buf.clone();
    let mut l = Vec::new();
    let mut r = Vec::new();
    let mut fill = move |n: usize| -> (Vec<f32>, Vec<f32>) {
        l.resize(n, 0.0);
        r.resize(n, 0.0);
        b.lock().pull_into(&mut l, &mut r);
        (l.clone(), r.clone())
    };
    let err = |e: cpal::Error| log::warn!("monitor stream error: {e}");
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => dev.build_output_stream::<f32, _, _>(
            cfg.config(),
            move |data: &mut [f32], _| {
                let frames = data.len() / channels.max(1);
                let (l, r) = fill(frames);
                for (i, frame) in data.chunks_mut(channels.max(1)).enumerate() {
                    for (c, s) in frame.iter_mut().enumerate() {
                        *s = if c % 2 == 0 { l[i] } else { r[i] };
                    }
                }
            },
            err,
            None,
        ),
        cpal::SampleFormat::I16 => dev.build_output_stream::<i16, _, _>(
            cfg.config(),
            move |data: &mut [i16], _| {
                let frames = data.len() / channels.max(1);
                let (l, r) = fill(frames);
                for (i, frame) in data.chunks_mut(channels.max(1)).enumerate() {
                    for (c, s) in frame.iter_mut().enumerate() {
                        let v = if c % 2 == 0 { l[i] } else { r[i] };
                        *s = (v.clamp(-1.0, 1.0) * 32767.0) as i16;
                    }
                }
            },
            err,
            None,
        ),
        other => return Err(format!("unsupported monitor format {other:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chime_is_audible_and_bounded() {
        let s = chime_samples(1.0);
        assert_eq!(s.len() % 2, 0);
        let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.2 && peak <= 1.0, "peak {peak}");
    }

    #[test]
    fn media_audio_args_loop_and_realtime() {
        let a = media_audio_args("clip.mp4", true);
        assert!(a.contains(&"-re".to_string()));
        assert!(a.windows(2).any(|w| w[0] == "-stream_loop" && w[1] == "-1"));
        assert_eq!(a.last().unwrap(), "pipe:1");
        assert!(!media_audio_args("x", false).contains(&"-stream_loop".to_string()));
    }

    /// A video file's soundtrack reaches track 1 (needs ffmpeg; skipped otherwise).
    #[test]
    fn media_audio_reaches_track_one() {
        if crate::ffmpeg::ffmpeg_path().is_none() {
            eprintln!("ffmpeg not installed; skipping");
            return;
        }
        let path = std::env::temp_dir().join(format!("astro-media-{}.mkv", std::process::id()));
        let gen = [
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=f=440:d=3",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x64:d=3",
            "-shortest",
            path.to_str().unwrap(),
        ]
        .map(String::from);
        assert!(crate::ffmpeg::run(&gen).is_some_and(|(ok, _)| ok));
        let mut engine = AudioEngine::new();
        let (_, rx) = engine.add_sink(0);
        let media = engine
            .media_starter()
            .media_audio(42, path.to_str().unwrap(), false);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut heard = 0.0f32;
        // lavfi's sine is at 1/8 full scale (~0.125 peak).
        while std::time::Instant::now() < deadline && heard < 0.05 {
            if let Ok(bytes) = rx.recv_timeout(Duration::from_millis(100)) {
                for b in bytes.chunks_exact(4) {
                    heard = heard.max(f32::from_le_bytes([b[0], b[1], b[2], b[3]]).abs());
                }
            }
        }
        drop(media);
        let _ = std::fs::remove_file(&path);
        assert!(heard > 0.05, "media audio not mixed (peak {heard})");
    }

    /// Alert sounds must reach the recorded/streamed main track.
    #[test]
    fn effects_bus_reaches_track_one() {
        let mut engine = AudioEngine::new();
        let (_, rx) = engine.add_sink(0);
        engine.sound_player().chime(0.0);
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut heard = 0.0f32;
        while std::time::Instant::now() < deadline && heard < 0.1 {
            if let Ok(bytes) = rx.recv_timeout(Duration::from_millis(100)) {
                for b in bytes.chunks_exact(4) {
                    heard = heard.max(f32::from_le_bytes([b[0], b[1], b[2], b[3]]).abs());
                }
            }
        }
        assert!(heard > 0.1, "chime not mixed into track 1 (peak {heard})");
    }
}
