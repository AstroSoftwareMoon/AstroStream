//! Runs video sources only while they are visible somewhere (program,
//! preview, transitions), so an idle scene costs nothing — OBS keeps every
//! source of every scene alive.
#![allow(dead_code)] // some accessors exist for diagnostics and tests

use super::frames::{Frame, PixFmt, Slots, SourceSlot};
use crate::platform;
use astro_core::capture::{CaptureInput, PixelFormat};
use astro_core::model::{Id, Source, SourceKind};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::io::Read;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How long an unused source keeps running (quick scene switching).
const LINGER: Duration = Duration::from_secs(12);

/// Extra services some sources need.
#[derive(Clone)]
pub struct SourceEnv {
    pub fps: u32,
    pub alerts: Arc<Mutex<astro_core::alerts::AlertQueue>>,
    pub alert_duration_ms: Arc<std::sync::atomic::AtomicU32>,
    pub captions: Arc<Mutex<String>>,
    pub sounds: super::audio::SoundPlayer,
    pub audio: super::audio::MediaStarter,
}

pub struct Worker {
    pub stop: Arc<AtomicBool>,
    pub child: Arc<Mutex<Option<Child>>>,
    pub handle: Option<JoinHandle<()>>,
    /// Something to drop when the source stops (e.g. its audio).
    pub extra: Option<Box<dyn Send>>,
}

impl Worker {
    pub fn spawn(
        name: &str,
        f: impl FnOnce(Arc<AtomicBool>, Arc<Mutex<Option<Child>>>) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
        let (s, c) = (stop.clone(), child.clone());
        let handle = std::thread::Builder::new()
            .name(name.to_string())
            .spawn(move || f(s, c))
            .ok();
        Self {
            stop,
            child,
            handle,
            extra: None,
        }
    }

    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.extra.take();
        if let Some(mut c) = self.child.lock().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(h) = self.handle.take() {
            // Don't block the UI on a stuck thread: it exits on its own.
            std::thread::spawn(move || {
                let _ = h.join();
            });
        }
    }
}

pub enum Runtime {
    Worker(Worker),
    Static,
}

struct Running {
    key: String,
    rt: Runtime,
    last_used: Instant,
    status: Arc<Mutex<String>>,
}

#[derive(Default)]
pub struct SourceManager {
    running: HashMap<Id, Running>,
}

fn config_key(s: &Source, fps: u32) -> String {
    format!(
        "{}|{}|{fps}",
        serde_json::to_string(&s.kind).unwrap_or_default(),
        serde_json::to_string(&s.filters.background).unwrap_or_default()
    )
}

impl SourceManager {
    /// Starts sources that became active, restarts changed ones and stops
    /// those unused for a while.
    pub fn sync(&mut self, sources: &[Source], active: &[Id], slots: &Slots, env: &SourceEnv) {
        let now = Instant::now();
        for s in sources {
            if !active.contains(&s.id) {
                continue;
            }
            let key = config_key(s, env.fps);
            let restart = match self.running.get_mut(&s.id) {
                Some(r) if r.key == key => {
                    r.last_used = now;
                    false
                }
                _ => true,
            };
            if restart {
                if let Some(old) = self.running.remove(&s.id) {
                    if let Runtime::Worker(w) = old.rt {
                        w.shutdown();
                    }
                }
                let slot = slots.get_or_create(s.id);
                let status = Arc::new(Mutex::new(String::new()));
                let rt = start(s, slot, env, status.clone());
                self.running.insert(
                    s.id,
                    Running {
                        key,
                        rt,
                        last_used: now,
                        status,
                    },
                );
            }
        }
        let expired: Vec<Id> = self
            .running
            .iter()
            .filter(|(id, r)| {
                let exists = sources.iter().any(|s| s.id == **id);
                !exists || (!active.contains(id) && now.duration_since(r.last_used) > LINGER)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            if let Some(r) = self.running.remove(&id) {
                if let Runtime::Worker(w) = r.rt {
                    w.shutdown();
                }
            }
            slots.remove(id);
        }
    }

    /// Short status text for a source (errors), if any.
    pub fn status(&self, id: Id) -> Option<String> {
        let s = self.running.get(&id)?.status.lock().clone();
        (!s.is_empty()).then_some(s)
    }

    pub fn is_running(&self, id: Id) -> bool {
        self.running.contains_key(&id)
    }

    pub fn shutdown(&mut self) {
        for (_, r) in self.running.drain() {
            if let Runtime::Worker(w) = r.rt {
                w.shutdown();
            }
        }
    }
}

fn start(
    s: &Source,
    slot: Arc<SourceSlot>,
    env: &SourceEnv,
    status: Arc<Mutex<String>>,
) -> Runtime {
    let fps = env.fps;
    match &s.kind {
        SourceKind::Color {
            color,
            width,
            height,
        } => {
            slot.publish(Frame::solid(
                (*width).clamp(1, 8192),
                (*height).clamp(1, 8192),
                *color,
            ));
            Runtime::Static
        }
        SourceKind::Text { text, style } => {
            slot.publish(super::text::render_text(text, style));
            Runtime::Static
        }
        SourceKind::Image { path } if !path.to_ascii_lowercase().ends_with(".gif") => {
            match image::open(path) {
                Ok(img) => {
                    let img = img.to_rgba8();
                    let (w, h) = img.dimensions();
                    let mut px = img.into_raw();
                    // One-click background removal works on pictures too.
                    if let Some(bg) = &s.filters.background {
                        match super::segment::Segmenter::new() {
                            Ok(mut seg) => {
                                if let Ok(mask) = seg.infer(&px, w, h) {
                                    let mask = mask.to_vec();
                                    let bg_img = match bg {
                                        astro_core::model::BackgroundMode::Image { path } => {
                                            image::open(path).ok().map(|i| {
                                                i.resize_to_fill(
                                                    w,
                                                    h,
                                                    image::imageops::FilterType::Triangle,
                                                )
                                                .to_rgba8()
                                            })
                                        }
                                        _ => None,
                                    };
                                    super::segment::apply(
                                        &mut px,
                                        w,
                                        h,
                                        &mask,
                                        bg,
                                        bg_img.as_ref(),
                                    );
                                }
                            }
                            Err(e) => *status.lock() = e,
                        }
                    }
                    slot.publish(Frame::rgba(w, h, px));
                }
                Err(e) => {
                    *status.lock() = e.to_string();
                    slot.clear();
                }
            }
            Runtime::Static
        }
        SourceKind::Image { path } => media_worker(path.clone(), true, slot, status, fps),
        SourceKind::Media { path, looping } => {
            let mut rt = media_worker(path.clone(), *looping, slot, status, fps);
            if let Runtime::Worker(w) = &mut rt {
                w.extra = Some(Box::new(env.audio.media_audio(s.id, path, *looping)));
            }
            rt
        }
        SourceKind::Screen { display } => {
            let display = display.clone();
            capture_worker(
                "screen",
                move |attempt| {
                    #[cfg(windows)]
                    if attempt > 0 {
                        return platform::screen_input_fallback(&display);
                    }
                    let _ = attempt;
                    platform::screen_input(&display)
                },
                PixelFormat::Nv12,
                slot,
                status,
                fps,
            )
        }
        SourceKind::Window { window } => {
            let window = window.clone();
            capture_worker(
                "window",
                move |_| platform::window_input(&window),
                PixelFormat::Nv12,
                slot,
                status,
                fps,
            )
        }
        SourceKind::Camera {
            device,
            width,
            height,
            fps: cam_fps,
        } => {
            let (device, w, h, cf) = (device.clone(), *width, *height, *cam_fps);
            if let Some(bg) = s.filters.background.clone() {
                return super::segment::camera_with_background(
                    device, w, h, cf, bg, slot, status, fps,
                );
            }
            capture_worker(
                "camera",
                move |_| Some((platform::camera_input(&device, w, h, cf), w, h)),
                PixelFormat::Nv12,
                slot,
                status,
                fps,
            )
        }
        SourceKind::Browser { url, width, height } => {
            super::browser::browser_worker(url.clone(), *width, *height, slot, status, fps)
        }
        SourceKind::Alerts { style } => {
            super::overlays::alerts_worker(style.clone(), env.clone(), slot)
        }
        SourceKind::Captions { style, .. } => {
            super::overlays::captions_worker(style.clone(), env.clone(), slot)
        }
    }
}

fn media_worker(
    path: String,
    looping: bool,
    slot: Arc<SourceSlot>,
    status: Arc<Mutex<String>>,
    fps: u32,
) -> Runtime {
    capture_worker(
        "media",
        move |_| {
            let (w, h) = crate::ffmpeg::probe_size(&path).unwrap_or((1280, 720));
            let scale = (1920.0 / w.max(1) as f32)
                .min(1080.0 / h.max(1) as f32)
                .min(1.0);
            let (w, h) = (
                ((w as f32 * scale) as u32).max(2),
                ((h as f32 * scale) as u32).max(2),
            );
            Some((
                CaptureInput::File {
                    path: path.clone(),
                    looping,
                },
                w,
                h,
            ))
        },
        PixelFormat::Rgba,
        slot,
        status,
        fps,
    )
}

/// Generic ffmpeg capture loop: resolves the input, reads raw frames,
/// restarts after failures (unplugged camera, closed window…).
pub fn capture_worker(
    name: &str,
    resolve: impl Fn(u32) -> Option<(CaptureInput, u32, u32)> + Send + 'static,
    fmt: PixelFormat,
    slot: Arc<SourceSlot>,
    status: Arc<Mutex<String>>,
    fps: u32,
) -> Runtime {
    Runtime::Worker(Worker::spawn(name, move |stop, child_slot| {
        let mut attempt = 0u32;
        while !stop.load(Ordering::SeqCst) {
            let Some((input, w, h)) = resolve(attempt) else {
                *status.lock() = "not available".into();
                sleep_unless(&stop, Duration::from_secs(2));
                attempt += 1;
                continue;
            };
            let fmt = if input.may_have_alpha() {
                PixelFormat::Rgba
            } else {
                fmt
            };
            let (w, h) = match fmt {
                PixelFormat::Nv12 => (astro_core::capture::even(w), astro_core::capture::even(h)),
                PixelFormat::Rgba => (w, h),
            };
            let args = input.args(fps, w, h, fmt);
            let started = Instant::now();
            let frames = run_capture(&args, w, h, fmt, &slot, &stop, &child_slot, &status);
            if stop.load(Ordering::SeqCst) {
                break;
            }
            if frames == 0 || started.elapsed() < Duration::from_secs(2) {
                attempt += 1;
            } else {
                attempt = 0;
            }
            sleep_unless(
                &stop,
                Duration::from_millis(if frames > 0 { 300 } else { 1500 }),
            );
        }
    }))
}

fn sleep_unless(stop: &AtomicBool, d: Duration) {
    let end = Instant::now() + d;
    while Instant::now() < end && !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[allow(clippy::too_many_arguments)]
fn run_capture(
    args: &[String],
    w: u32,
    h: u32,
    fmt: PixelFormat,
    slot: &SourceSlot,
    stop: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    status: &Mutex<String>,
) -> u64 {
    let mut child = match crate::ffmpeg::spawn(args, false, true) {
        Ok(c) => c,
        Err(e) => {
            *status.lock() = e.to_string();
            return 0;
        }
    };
    let mut stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take();
    *child_slot.lock() = Some(child);
    let err_tail = Arc::new(Mutex::new(String::new()));
    if let Some(mut e) = stderr {
        let tail = err_tail.clone();
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = e.read_to_string(&mut buf);
            let last: String = buf.lines().rev().take(2).collect::<Vec<_>>().join(" | ");
            *tail.lock() = last;
        });
    }
    let size = fmt.frame_size(w, h);
    let pix = match fmt {
        PixelFormat::Nv12 => PixFmt::Nv12,
        PixelFormat::Rgba => PixFmt::Rgba,
    };
    let mut frames = 0u64;
    loop {
        let mut buf = vec![0u8; size];
        if stdout.read_exact(&mut buf).is_err() || stop.load(Ordering::SeqCst) {
            break;
        }
        frames += 1;
        if frames == 1 {
            status.lock().clear();
        }
        slot.publish(Frame {
            w,
            h,
            fmt: pix,
            data: buf,
        });
    }
    if let Some(mut c) = child_slot.lock().take() {
        let _ = c.kill();
        let _ = c.wait();
    }
    if frames == 0 && !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
        let t = err_tail.lock().clone();
        *status.lock() = if t.is_empty() {
            "capture failed".into()
        } else {
            t
        };
    }
    frames
}
