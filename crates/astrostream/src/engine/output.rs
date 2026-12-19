//! Recording and streaming outputs.
//!
//! * Video: the compositor's NV12 frames are written to ffmpeg's stdin by a
//!   writer paced by the wall clock (frame *n* at t0 + n/fps). If the encoder
//!   lags, frames are repeated, never skipped, so video time always equals
//!   wall time and stays in sync with audio.
//! * Audio: each track is a loopback TCP connection fed by the mixer.
//! * Streaming: one encoder writes MPEG-TS to stdout; AstroStream fans it out
//!   to one lightweight `-c copy` relay per platform. Each relay reconnects
//!   independently with backoff.
#![allow(dead_code)] // some accessors exist for diagnostics and tests

use super::audio::AudioEngine;
use super::frames::OutputFrames;
use astro_core::encode::{
    finalize_mp4_args, record_args, relay_args, replay_args, replay_pick, replay_save_args,
    stream_encoder_args, AudioInput, Container, EncoderKind, ProgressParser, RateControl,
    VideoEncode, VideoFormat,
};
use astro_core::model::Id;
use astro_core::services::Destination;
use crossbeam_channel::{bounded, Receiver, Sender};
use parking_lot::Mutex;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct EncoderStats {
    pub fps: f32,
    pub bitrate_kbps: f32,
    pub frames_written: u64,
    /// Frames repeated because the encoder couldn't keep up.
    pub lagged_frames: u64,
    pub last_error: String,
    pub encoder: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RelayState {
    Connecting,
    Live,
    Reconnecting { attempt: u32, reason: String },
    Stopped,
}

#[derive(Debug, Clone)]
pub struct RelayStatus {
    pub id: Id,
    pub name: String,
    pub platform: astro_core::services::Platform,
    pub state: RelayState,
    pub bitrate_kbps: f32,
    pub reconnects: u32,
    /// When the current state began.
    pub since: Instant,
}

/// One running encoder process with its feeders.
struct EncoderProc {
    child: Arc<Mutex<Option<Child>>>,
    stop: Arc<AtomicBool>,
    sinks: Vec<u64>,
    canvas: usize,
    exited: Arc<AtomicBool>,
}

fn black_nv12(v: &VideoFormat) -> Arc<Vec<u8>> {
    let y = (v.width * v.height) as usize;
    let mut d = vec![16u8; y];
    d.extend(std::iter::repeat_n(128u8, y / 2));
    Arc::new(d)
}

fn video_writer(
    mut stdin: ChildStdin,
    frames: Arc<OutputFrames>,
    canvas: usize,
    v: VideoFormat,
    stop: Arc<AtomicBool>,
    t0: Instant,
    stats: Arc<Mutex<EncoderStats>>,
) {
    let black = black_nv12(&v);
    let size = v.nv12_frame_size();
    let mut last = black.clone();
    let mut last_seq = 0;
    let mut n: u64 = 0;
    while !stop.load(Ordering::SeqCst) {
        let due = t0 + Duration::from_secs_f64(n as f64 / v.fps as f64);
        let now = Instant::now();
        if due > now {
            std::thread::sleep(due - now);
        }
        let mut fresh = false;
        if let Some((f, seq)) = frames.latest(canvas) {
            if f.len() == size && seq != last_seq {
                last = f;
                last_seq = seq;
                fresh = true;
            }
        }
        if stdin.write_all(&last).is_err() {
            break;
        }
        n += 1;
        let mut s = stats.lock();
        s.frames_written = n;
        if !fresh && n > v.fps as u64 {
            s.lagged_frames += 1;
        }
    }
    // Dropping stdin sends EOF so ffmpeg finalises the file.
}

fn audio_writer(listener: TcpListener, rx: Receiver<Vec<u8>>, stop: Arc<AtomicBool>) {
    let _ = listener.set_nonblocking(true);
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut sock: Option<TcpStream> = None;
    while sock.is_none() && !stop.load(Ordering::SeqCst) && Instant::now() < deadline {
        match listener.accept() {
            Ok((s, _)) => sock = Some(s),
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    let Some(mut sock) = sock else { return };
    let _ = sock.set_nonblocking(false);
    let _ = sock.set_nodelay(true);
    while !stop.load(Ordering::SeqCst) {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(b) => {
                if sock.write_all(&b).is_err() {
                    break;
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    let _ = sock.shutdown(std::net::Shutdown::Both);
}

fn stderr_reader(
    stderr: impl Read + Send + 'static,
    stats: Arc<Mutex<EncoderStats>>,
    on_progress: Option<Arc<dyn Fn(f32) + Send + Sync>>,
) {
    std::thread::spawn(move || {
        let mut parser = ProgressParser::default();
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if astro_core::encode::is_progress_line(&line) {
                if let Some(p) = parser.feed(&line) {
                    let mut s = stats.lock();
                    s.fps = p.fps;
                    s.bitrate_kbps = p.bitrate_kbps;
                    if let Some(cb) = &on_progress {
                        cb(p.bitrate_kbps);
                    }
                }
            } else if !line.trim().is_empty() {
                log::info!("ffmpeg: {line}");
                stats.lock().last_error = line.chars().take(200).collect();
            }
        }
    });
}

/// Starts an encoder: ffmpeg + video writer + one audio feeder per track.
#[allow(clippy::too_many_arguments)]
fn start_encoder(
    make_args: impl Fn(&[AudioInput]) -> Vec<String>,
    tracks: &[(usize, String)],
    audio: &mut AudioEngine,
    frames: Arc<OutputFrames>,
    canvas: usize,
    v: VideoFormat,
    stats: Arc<Mutex<EncoderStats>>,
    want_stdout: bool,
) -> Result<(EncoderProc, Option<std::process::ChildStdout>), String> {
    let stop = Arc::new(AtomicBool::new(false));
    let mut inputs = Vec::new();
    let mut feeders = Vec::new();
    let mut sinks = Vec::new();
    for (track, title) in tracks {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let (sink, rx) = audio.add_sink(*track);
        sinks.push(sink);
        inputs.push(AudioInput {
            port,
            title: title.clone(),
        });
        feeders.push((listener, rx));
    }
    frames.want(canvas, true);
    let t0 = Instant::now();
    let args = make_args(&inputs);
    let mut child = match crate::ffmpeg::spawn(&args, true, want_stdout) {
        Ok(c) => c,
        Err(e) => {
            frames.want(canvas, false);
            for s in &sinks {
                audio.remove_sink(*s);
            }
            return Err(e.to_string());
        }
    };
    let stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take();
    if let Some(err) = child.stderr.take() {
        stderr_reader(err, stats.clone(), None);
    }
    {
        let (frames, stop, stats) = (frames.clone(), stop.clone(), stats.clone());
        std::thread::Builder::new()
            .name("video-writer".into())
            .spawn(move || video_writer(stdin, frames, canvas, v, stop, t0, stats))
            .map_err(|e| e.to_string())?;
    }
    for (listener, rx) in feeders {
        let stop = stop.clone();
        std::thread::Builder::new()
            .name("audio-writer".into())
            .spawn(move || audio_writer(listener, rx, stop))
            .map_err(|e| e.to_string())?;
    }
    let child = Arc::new(Mutex::new(Some(child)));
    let exited = Arc::new(AtomicBool::new(false));
    {
        // Watch for the process ending on its own (errors).
        let (child, exited) = (child.clone(), exited.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(250));
            let mut g = child.lock();
            match g.as_mut().map(|c| c.try_wait()) {
                Some(Ok(Some(_))) | None => {
                    exited.store(true, Ordering::SeqCst);
                    break;
                }
                _ => {}
            }
        });
    }
    Ok((
        EncoderProc {
            child,
            stop,
            sinks,
            canvas,
            exited,
        },
        stdout,
    ))
}

impl EncoderProc {
    /// Stops feeding, lets ffmpeg finish, and returns once it exited.
    fn finish(self, audio: &AudioEngine, frames: &OutputFrames, kill: bool) {
        self.stop.store(true, Ordering::SeqCst);
        for s in &self.sinks {
            audio.remove_sink(*s);
        }
        frames.want(self.canvas, false);
        let child = self.child.clone();
        let deadline = Instant::now() + Duration::from_secs(if kill { 2 } else { 20 });
        loop {
            let mut g = child.lock();
            let Some(c) = g.as_mut() else { break };
            match c.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    drop(g);
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => {
                    let _ = c.kill();
                    let _ = c.wait();
                    break;
                }
            }
        }
    }
}

// ───────────────────────────── recording ─────────────────────────────

pub struct Recording {
    proc: Option<EncoderProc>,
    pub path: PathBuf,
    pub container: Container,
    pub started: Instant,
    pub stats: Arc<Mutex<EncoderStats>>,
    pub canvas: usize,
}

pub struct RecordRequest {
    pub canvas: usize,
    pub video: VideoFormat,
    pub encode: VideoEncode,
    pub audio_kbps: u32,
    pub container: Container,
    pub path: PathBuf,
    /// (track index, title)
    pub tracks: Vec<(usize, String)>,
}

impl Recording {
    pub fn start(
        req: RecordRequest,
        audio: &mut AudioEngine,
        frames: Arc<OutputFrames>,
    ) -> Result<Self, String> {
        if let Some(dir) = req.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let stats = Arc::new(Mutex::new(EncoderStats {
            encoder: req.encode.encoder.label().to_string(),
            ..Default::default()
        }));
        let path = req.path.to_string_lossy().into_owned();
        let (proc, _) = start_encoder(
            |inputs| {
                record_args(
                    &req.video,
                    inputs,
                    &req.encode,
                    req.audio_kbps,
                    req.container,
                    &path,
                )
            },
            &req.tracks,
            audio,
            frames,
            req.canvas,
            req.video,
            stats.clone(),
            false,
        )?;
        Ok(Self {
            proc: Some(proc),
            path: req.path,
            container: req.container,
            started: Instant::now(),
            stats,
            canvas: req.canvas,
        })
    }

    /// True if ffmpeg died on its own (e.g. encoder unavailable).
    pub fn failed(&self) -> bool {
        self.proc
            .as_ref()
            .is_some_and(|p| p.exited.load(Ordering::SeqCst))
    }

    pub fn frames_written(&self) -> u64 {
        self.stats.lock().frames_written
    }

    /// Stops and finalises. Runs the slow part on a background thread and
    /// calls `done` with the final path (or an error).
    pub fn stop(
        mut self,
        audio: &AudioEngine,
        frames: &OutputFrames,
        done: impl FnOnce(Result<PathBuf, String>) + Send + 'static,
    ) {
        if let Some(p) = self.proc.take() {
            p.finish(audio, frames, false);
        }
        let path = self.path.clone();
        let container = self.container;
        std::thread::spawn(move || {
            if !path.exists() {
                done(Err("recording file was not created".into()));
                return;
            }
            if container == Container::Mp4 {
                done(finalize_mp4(&path).map(|_| path.clone()));
            } else {
                done(Ok(path));
            }
        });
    }
}

/// Remuxes the crash-safe fragmented MP4 into a regular MP4 in place.
pub fn finalize_mp4(path: &Path) -> Result<(), String> {
    let tmp = path.with_extension("finalizing.mp4");
    let args = finalize_mp4_args(&path.to_string_lossy(), &tmp.to_string_lossy());
    match crate::ffmpeg::run(&args) {
        Some((true, _)) => std::fs::rename(&tmp, path).map_err(|e| e.to_string()),
        Some((false, err)) => {
            let _ = std::fs::remove_file(&tmp);
            // The fragmented file is still valid and playable.
            Err(err.lines().last().unwrap_or("finalize failed").to_string())
        }
        None => Err("ffmpeg not found".into()),
    }
}

// ───────────────────────────── replay buffer ─────────────────────────────

/// Keeps the last N seconds of program output on disk as a ring of short
/// MPEG-TS segments, so a highlight can be saved after it happened.
pub struct ReplayBuffer {
    proc: Option<EncoderProc>,
    dir: PathBuf,
    pub seconds: u32,
    pub stats: Arc<Mutex<EncoderStats>>,
}

impl ReplayBuffer {
    pub fn start(
        canvas: usize,
        video: VideoFormat,
        encode: VideoEncode,
        audio_kbps: u32,
        seconds: u32,
        audio: &mut AudioEngine,
        frames: Arc<OutputFrames>,
    ) -> Result<Self, String> {
        let tmp = std::env::temp_dir();
        clean_stale_replays(&tmp);
        let dir = tmp.join(format!("astrostream-replay-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let stats = Arc::new(Mutex::new(EncoderStats {
            encoder: encode.encoder.label().to_string(),
            ..Default::default()
        }));
        let d = dir.to_string_lossy().into_owned();
        let (proc, _) = start_encoder(
            |inputs| replay_args(&video, &inputs[0], &encode, audio_kbps, &d, seconds),
            &[(0, "Mix".to_string())],
            audio,
            frames,
            canvas,
            video,
            stats.clone(),
            false,
        )?;
        Ok(Self {
            proc: Some(proc),
            dir,
            seconds,
            stats,
        })
    }

    pub fn failed(&self) -> bool {
        self.proc
            .as_ref()
            .is_some_and(|p| p.exited.load(Ordering::SeqCst))
    }

    /// Joins the newest segments into `dst` on a background thread.
    pub fn save(&self, dst: PathBuf, done: impl FnOnce(Result<PathBuf, String>) + Send + 'static) {
        let dir = self.dir.clone();
        let seconds = self.seconds;
        std::thread::spawn(move || done(save_replay(&dir, seconds, &dst).map(|_| dst)));
    }

    pub fn stop(mut self, audio: &AudioEngine, frames: &OutputFrames) {
        if let Some(p) = self.proc.take() {
            p.finish(audio, frames, false);
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Removes buffers left behind by a crashed/killed instance. A live buffer
/// writes a segment every 2 s, so anything idle for 10 minutes is stale.
fn clean_stale_replays(tmp: &Path) {
    let Ok(rd) = std::fs::read_dir(tmp) else {
        return;
    };
    for e in rd.flatten() {
        if !e
            .file_name()
            .to_string_lossy()
            .starts_with("astrostream-replay-")
        {
            continue;
        }
        let idle = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|d| d > Duration::from_secs(600));
        if idle {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

fn save_replay(dir: &Path, seconds: u32, dst: &Path) -> Result<(), String> {
    let csv = std::fs::read_to_string(dir.join("segments.csv"))
        .map_err(|_| "replay buffer is still empty".to_string())?;
    let segs = replay_pick(&csv, seconds);
    if segs.is_empty() {
        return Err("replay buffer is still empty".into());
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // Copy the segments first: ffmpeg may overwrite them while we join.
    let work = dir.join(format!("save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let mut list = String::new();
    for name in &segs {
        let to = work.join(name);
        std::fs::copy(dir.join(name), &to).map_err(|e| format!("{name}: {e}"))?;
        list.push_str(&format!(
            "file '{}'\n",
            to.to_string_lossy()
                .replace('\\', "/")
                .replace('\'', "'\\''")
        ));
    }
    let list_path = work.join("list.txt");
    std::fs::write(&list_path, list).map_err(|e| e.to_string())?;
    let args = replay_save_args(&list_path.to_string_lossy(), &dst.to_string_lossy());
    let res = crate::ffmpeg::run(&args);
    let _ = std::fs::remove_dir_all(&work);
    match res {
        Some((true, _)) => Ok(()),
        Some((false, err)) => Err(err
            .lines()
            .last()
            .unwrap_or("replay save failed")
            .to_string()),
        None => Err("ffmpeg not found".into()),
    }
}

// ───────────────────────────── streaming ─────────────────────────────

struct RelaySlot {
    dest: Id,
    tx: Mutex<Option<Sender<Arc<Vec<u8>>>>>,
    status: Mutex<RelayStatus>,
    stop: AtomicBool,
    child: Mutex<Option<Child>>,
}

impl RelaySlot {
    fn shutdown(&self) {
        self.stop.store(true, Ordering::SeqCst);
        *self.tx.lock() = None;
        if let Some(mut c) = self.child.lock().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.status.lock().state = RelayState::Stopped;
    }
}

type RelayList = Arc<Mutex<Vec<Arc<RelaySlot>>>>;

/// One live encoder shared by every destination with the same canvas and
/// bitrate. Destinations can be added and removed while it runs.
pub struct Streaming {
    proc: Option<EncoderProc>,
    relays: RelayList,
    pub started: Instant,
    pub stats: Arc<Mutex<EncoderStats>>,
    pub canvas: usize,
    pub kbps: u32,
    bytes: Arc<AtomicU64>,
}

pub struct StreamRequest {
    pub canvas: usize,
    pub video: VideoFormat,
    pub encode: VideoEncode,
    pub audio_kbps: u32,
    pub destinations: Vec<Destination>,
}

const TS_CHUNK: usize = 188 * 32;

fn spawn_relay(d: &Destination) -> Arc<RelaySlot> {
    let slot = Arc::new(RelaySlot {
        dest: d.id,
        tx: Mutex::new(None),
        status: Mutex::new(RelayStatus {
            id: d.id,
            name: d.name.clone(),
            platform: d.platform,
            state: RelayState::Connecting,
            bitrate_kbps: 0.0,
            reconnects: 0,
            since: Instant::now(),
        }),
        stop: AtomicBool::new(false),
        child: Mutex::new(None),
    });
    let (s, url) = (slot.clone(), d.url());
    std::thread::Builder::new()
        .name("relay".into())
        .spawn(move || relay_supervisor(s, url))
        .ok();
    slot
}

impl Streaming {
    pub fn start(
        req: StreamRequest,
        audio: &mut AudioEngine,
        frames: Arc<OutputFrames>,
    ) -> Result<Self, String> {
        if req.destinations.is_empty() {
            return Err("no destinations".into());
        }
        let kbps = match req.encode.rate {
            RateControl::Cbr(k) => k,
            RateControl::Quality(_) => 0,
        };
        let stats = Arc::new(Mutex::new(EncoderStats {
            encoder: req.encode.encoder.label().to_string(),
            ..Default::default()
        }));
        let (proc, stdout) = start_encoder(
            |inputs| stream_encoder_args(&req.video, &inputs[0], &req.encode, req.audio_kbps),
            &[(0, "Mix".to_string())],
            audio,
            frames,
            req.canvas,
            req.video,
            stats.clone(),
            true,
        )?;
        let mut stdout = stdout.ok_or("encoder has no stdout")?;
        let relays: RelayList = Arc::new(Mutex::new(
            req.destinations.iter().map(spawn_relay).collect(),
        ));
        let bytes = Arc::new(AtomicU64::new(0));
        {
            let relays = relays.clone();
            let bytes = bytes.clone();
            std::thread::Builder::new()
                .name("ts-fanout".into())
                .spawn(move || {
                    loop {
                        let mut buf = vec![0u8; TS_CHUNK];
                        if stdout.read_exact(&mut buf).is_err() {
                            break;
                        }
                        bytes.fetch_add(TS_CHUNK as u64, Ordering::Relaxed);
                        let chunk = Arc::new(buf);
                        let list = relays.lock().clone();
                        for r in &list {
                            let mut tx = r.tx.lock();
                            if let Some(t) = tx.as_ref() {
                                if t.try_send(chunk.clone()).is_err() {
                                    // Network too slow or relay died: drop it,
                                    // its supervisor reconnects on its own.
                                    *tx = None;
                                    if let Some(c) = r.child.lock().as_mut() {
                                        let _ = c.kill();
                                    }
                                }
                            }
                        }
                    }
                    for r in relays.lock().iter() {
                        *r.tx.lock() = None;
                    }
                })
                .map_err(|e| e.to_string())?;
        }
        Ok(Self {
            proc: Some(proc),
            relays,
            started: Instant::now(),
            stats,
            canvas: req.canvas,
            kbps,
            bytes,
        })
    }

    /// Starts sending to one more destination without touching the others.
    pub fn add_destination(&self, d: &Destination) {
        let mut list = self.relays.lock();
        if !list.iter().any(|r| r.dest == d.id) {
            list.push(spawn_relay(d));
        }
    }

    /// Stops one destination; returns how many remain.
    pub fn remove_destination(&self, id: Id) -> usize {
        let mut list = self.relays.lock();
        if let Some(pos) = list.iter().position(|r| r.dest == id) {
            let r = list.remove(pos);
            std::thread::spawn(move || r.shutdown());
        }
        list.len()
    }

    pub fn has_destination(&self, id: Id) -> bool {
        self.relays.lock().iter().any(|r| r.dest == id)
    }

    pub fn relays(&self) -> Vec<RelayStatus> {
        self.relays
            .lock()
            .iter()
            .map(|r| r.status.lock().clone())
            .collect()
    }

    pub fn failed(&self) -> bool {
        self.proc
            .as_ref()
            .is_some_and(|p| p.exited.load(Ordering::SeqCst))
    }

    pub fn encoded_bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    pub fn frames_written(&self) -> u64 {
        self.stats.lock().frames_written
    }

    pub fn stop(mut self, audio: &AudioEngine, frames: &OutputFrames) {
        let relays = std::mem::take(&mut *self.relays.lock());
        for r in &relays {
            r.stop.store(true, Ordering::SeqCst);
        }
        if let Some(p) = self.proc.take() {
            p.finish(audio, frames, true);
        }
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            for r in relays {
                r.shutdown();
            }
        });
    }
}

/// Backoff before reconnect attempt `n` (1-based): 2, 4, 8, 15, 15… seconds.
pub fn backoff(attempt: u32) -> Duration {
    Duration::from_secs(match attempt {
        0 | 1 => 2,
        2 => 4,
        3 => 8,
        _ => 15,
    })
}

fn relay_supervisor(slot: Arc<RelaySlot>, url: String) {
    let mut attempt = 0u32;
    while !slot.stop.load(Ordering::SeqCst) {
        let args = relay_args(&url);
        let mut child = match crate::ffmpeg::spawn(&args, true, false) {
            Ok(c) => c,
            Err(e) => {
                slot.status.lock().state = RelayState::Reconnecting {
                    attempt: attempt + 1,
                    reason: e.to_string(),
                };
                attempt += 1;
                std::thread::sleep(backoff(attempt));
                continue;
            }
        };
        let mut stdin = child.stdin.take().expect("stdin");
        let stderr = child.stderr.take();
        let (tx, rx) = bounded::<Arc<Vec<u8>>>(256);
        *slot.child.lock() = Some(child);
        *slot.tx.lock() = Some(tx);
        let last_err = Arc::new(Mutex::new(String::new()));
        if let Some(err) = stderr {
            let (slot, last_err) = (slot.clone(), last_err.clone());
            std::thread::spawn(move || {
                let mut parser = ProgressParser::default();
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    if astro_core::encode::is_progress_line(&line) {
                        if let Some(p) = parser.feed(&line) {
                            let mut st = slot.status.lock();
                            if p.out_time_us > 0 && st.state != RelayState::Live {
                                st.state = RelayState::Live;
                                st.since = Instant::now();
                            }
                            st.bitrate_kbps = p.bitrate_kbps;
                        }
                    } else if !line.trim().is_empty() {
                        log::warn!("relay: {line}");
                        *last_err.lock() = line.chars().take(160).collect();
                    }
                }
            });
        }
        let started = Instant::now();
        while let Ok(chunk) = rx.recv() {
            if stdin.write_all(&chunk).is_err() {
                break;
            }
        }
        drop(stdin);
        *slot.tx.lock() = None;
        if let Some(mut c) = slot.child.lock().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if slot.stop.load(Ordering::SeqCst) {
            break;
        }
        // Stayed up for a while → it was a fresh drop, reset the backoff.
        if started.elapsed() > Duration::from_secs(60) {
            attempt = 0;
        }
        attempt += 1;
        {
            let mut st = slot.status.lock();
            st.reconnects += 1;
            st.bitrate_kbps = 0.0;
            st.state = RelayState::Reconnecting {
                attempt,
                reason: last_err.lock().clone(),
            };
        }
        let wait = backoff(attempt);
        let end = Instant::now() + wait;
        while Instant::now() < end && !slot.stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(100));
        }
        if !slot.stop.load(Ordering::SeqCst) {
            slot.status.lock().state = RelayState::Connecting;
        }
    }
    slot.status.lock().state = RelayState::Stopped;
}

/// Picks the encoder: a concrete choice, or the best detected for Auto.
pub fn resolve_encoder(choice: EncoderKind, detected: &[EncoderKind]) -> EncoderKind {
    match choice {
        EncoderKind::Auto => detected.first().copied().unwrap_or(EncoderKind::X264),
        other => other,
    }
}

/// Recording rate control for an encoder.
pub fn record_rate(quality: u32) -> RateControl {
    RateControl::Quality(quality)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_save_joins_newest_segments() {
        let dir = std::env::temp_dir().join(format!("astro-replay-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.to_string_lossy().into_owned();
        // 8 s of A/V in 2 s segments, same muxer settings as the live buffer.
        let gen: Vec<String> = [
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x240:rate=30",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000",
            "-t",
            "8",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-g",
            "60",
            "-c:a",
            "aac",
            "-f",
            "segment",
            "-segment_time",
            "2",
            "-segment_format",
            "mpegts",
            "-segment_list_type",
            "csv",
            "-segment_list",
            &format!("{d}/segments.csv"),
            &format!("{d}/seg%03d.ts"),
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        match crate::ffmpeg::run(&gen) {
            Some((true, _)) => {}
            Some((false, e)) if e.contains("libx264") || e.contains("Unknown encoder") => return,
            None => return, // no ffmpeg on this machine
            Some((false, e)) => panic!("{e}"),
        }
        let dst = dir.join("out").join("clip.mp4");
        save_replay(&dir, 4, &dst).unwrap();
        let Some(ffprobe) = crate::ffmpeg::ffprobe_path() else {
            return;
        };
        let probe = std::process::Command::new(ffprobe)
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "csv=p=0",
            ])
            .arg(&dst)
            .output()
            .unwrap();
        let dur: f64 = String::from_utf8_lossy(&probe.stdout)
            .trim()
            .parse()
            .unwrap();
        assert!((3.5..=6.5).contains(&dur), "duration {dur}");
        // An empty buffer reports an error instead of producing a file.
        assert!(save_replay(&dir.join("nope"), 4, &dst).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backoff_grows_and_caps() {
        assert_eq!(backoff(1), Duration::from_secs(2));
        assert_eq!(backoff(3), Duration::from_secs(8));
        assert_eq!(backoff(10), Duration::from_secs(15));
    }

    #[test]
    fn auto_picks_first_detected() {
        assert_eq!(resolve_encoder(EncoderKind::Auto, &[]), EncoderKind::X264);
        assert_eq!(
            resolve_encoder(EncoderKind::Auto, &[EncoderKind::Nvenc, EncoderKind::X264]),
            EncoderKind::Nvenc
        );
        assert_eq!(
            resolve_encoder(EncoderKind::Vaapi, &[EncoderKind::Nvenc]),
            EncoderKind::Vaapi
        );
    }

    #[test]
    fn black_frame_is_limited_range() {
        let v = VideoFormat {
            width: 4,
            height: 2,
            fps: 30,
        };
        let b = black_nv12(&v);
        assert_eq!(b.len(), 12);
        assert_eq!(b[0], 16);
        assert_eq!(b[8], 128);
    }
}
