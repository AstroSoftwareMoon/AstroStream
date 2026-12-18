//! Camera background removal without a green screen, fully local.
//!
//! Uses Google's MediaPipe *Selfie Segmenter* (Apache-2.0, 250 KB) run by
//! `tract` (pure Rust, CPU). The model's last layer is a custom
//! transposed-convolution op tract doesn't know, so the bundled model is cut
//! just before it and that tiny layer (2×2 kernel, stride 2, 16→1 channels,
//! then a sigmoid) is computed here.

use super::frames::{Frame, SourceSlot};
use super::sources::{Runtime, Worker};
use astro_core::capture::PixelFormat;
use astro_core::model::BackgroundMode;
use parking_lot::Mutex;
use std::io::Read;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tract_tflite::prelude::*;

const MODEL: &[u8] = include_bytes!("../../assets/models/selfie_segmenter_body.tflite");
/// Weights of the removed head layer: `[ky][kx][channel]`.
#[allow(clippy::excessive_precision)]
const HEAD_KERNEL: [[[f32; 16]; 2]; 2] = include!("../../assets/models/selfie_head_kernel.rs");
const HEAD_BIAS: f32 = 0.532_714_8;
const N: usize = 256;

pub struct Segmenter {
    model: Arc<TypedRunnableModel>,
    /// Smoothed person probability, N×N.
    mask: Vec<f32>,
    primed: bool,
}

impl Segmenter {
    pub fn new() -> Result<Self, String> {
        let model = tract_tflite::tflite()
            .model_for_read(&mut std::io::Cursor::new(MODEL))
            .and_then(|m| m.into_optimized())
            .and_then(|m| m.into_runnable())
            .map_err(|e| format!("segmentation model: {e}"))?;
        Ok(Self {
            model,
            mask: vec![0.0; N * N],
            primed: false,
        })
    }

    /// Runs the model on an RGBA frame and updates the smoothed mask.
    pub fn infer(&mut self, rgba: &[u8], w: u32, h: u32) -> Result<&[f32], String> {
        let (w, h) = (w as usize, h as usize);
        let input = tract_ndarray::Array4::from_shape_fn((1, N, N, 3), |(_, y, x, c)| {
            let sx = (x * w) / N;
            let sy = (y * h) / N;
            rgba[(sy * w + sx) * 4 + c] as f32 / 255.0
        });
        let out = self
            .model
            .run(tvec!(Tensor::from(input).into()))
            .map_err(|e| e.to_string())?;
        let f = out[0]
            .to_plain_array_view::<f32>()
            .map_err(|e| e.to_string())?;
        let alpha = if self.primed { 0.55 } else { 1.0 };
        for y in 0..N / 2 {
            for x in 0..N / 2 {
                for (ky, krow) in HEAD_KERNEL.iter().enumerate() {
                    for (kx, k) in krow.iter().enumerate() {
                        let mut v = HEAD_BIAS;
                        for (c, kc) in k.iter().enumerate() {
                            v += f[[0, y, x, c]] * kc;
                        }
                        let p = 1.0 / (1.0 + (-v).exp());
                        let i = (2 * y + ky) * N + 2 * x + kx;
                        self.mask[i] += alpha * (p - self.mask[i]);
                    }
                }
            }
        }
        self.primed = true;
        Ok(&self.mask)
    }
}

/// Bilinear sample of the N×N mask at normalised coordinates.
fn sample(mask: &[f32], u: f32, v: f32) -> f32 {
    let x = (u * N as f32 - 0.5).clamp(0.0, (N - 1) as f32);
    let y = (v * N as f32 - 0.5).clamp(0.0, (N - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(N - 1), (y0 + 1).min(N - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let a = mask[y0 * N + x0] * (1.0 - fx) + mask[y0 * N + x1] * fx;
    let b = mask[y1 * N + x0] * (1.0 - fx) + mask[y1 * N + x1] * fx;
    a * (1.0 - fy) + b * fy
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Cheap strong blur: downscale by `f`, box-blur twice.
fn blurred_small(
    rgba: &[u8],
    w: usize,
    h: usize,
    f: usize,
    radius: usize,
) -> (Vec<f32>, usize, usize) {
    let (sw, sh) = ((w / f).max(1), (h / f).max(1));
    let mut small = vec![0f32; sw * sh * 3];
    for sy in 0..sh {
        for sx in 0..sw {
            let mut acc = [0f32; 3];
            let mut n = 0.0;
            for y in sy * f..((sy + 1) * f).min(h) {
                for x in sx * f..((sx + 1) * f).min(w) {
                    let i = (y * w + x) * 4;
                    for c in 0..3 {
                        acc[c] += rgba[i + c] as f32;
                    }
                    n += 1.0;
                }
            }
            for c in 0..3 {
                small[(sy * sw + sx) * 3 + c] = acc[c] / f32::max(n, 1.0);
            }
        }
    }
    for _ in 0..2 {
        let mut tmp = small.clone();
        for y in 0..sh {
            for x in 0..sw {
                let mut acc = [0f32; 3];
                let mut n = 0.0;
                for xx in x.saturating_sub(radius)..=(x + radius).min(sw - 1) {
                    for c in 0..3 {
                        acc[c] += small[(y * sw + xx) * 3 + c];
                    }
                    n += 1.0;
                }
                for c in 0..3 {
                    tmp[(y * sw + x) * 3 + c] = acc[c] / n;
                }
            }
        }
        for y in 0..sh {
            for x in 0..sw {
                let mut acc = [0f32; 3];
                let mut n = 0.0;
                for yy in y.saturating_sub(radius)..=(y + radius).min(sh - 1) {
                    for c in 0..3 {
                        acc[c] += tmp[(yy * sw + x) * 3 + c];
                    }
                    n += 1.0;
                }
                for c in 0..3 {
                    small[(y * sw + x) * 3 + c] = acc[c] / n;
                }
            }
        }
    }
    (small, sw, sh)
}

/// Applies the background mode to an RGBA frame in place.
pub fn apply(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    mask: &[f32],
    mode: &BackgroundMode,
    bg: Option<&image::RgbaImage>,
) {
    let (w, h) = (w as usize, h as usize);
    let blur = match mode {
        BackgroundMode::Blur { strength } => Some(blurred_small(
            rgba,
            w,
            h,
            8,
            (*strength as usize / 8).max(1),
        )),
        _ => None,
    };
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let a = smoothstep(0.35, 0.65, sample(mask, u, v));
            let i = (y * w + x) * 4;
            match mode {
                BackgroundMode::Remove => rgba[i + 3] = (a * rgba[i + 3] as f32) as u8,
                BackgroundMode::Blur { .. } => {
                    let (small, sw, sh) = blur.as_ref().expect("blur computed");
                    let sx = ((u * *sw as f32) as usize).min(sw - 1);
                    let sy = ((v * *sh as f32) as usize).min(sh - 1);
                    for c in 0..3 {
                        let b = small[(sy * sw + sx) * 3 + c];
                        rgba[i + c] = (rgba[i + c] as f32 * a + b * (1.0 - a)) as u8;
                    }
                }
                BackgroundMode::Image { .. } => match bg {
                    Some(img) => {
                        let p = img.get_pixel(
                            ((u * img.width() as f32) as u32).min(img.width() - 1),
                            ((v * img.height() as f32) as u32).min(img.height() - 1),
                        );
                        for c in 0..3 {
                            rgba[i + c] = (rgba[i + c] as f32 * a + p[c] as f32 * (1.0 - a)) as u8;
                        }
                    }
                    None => rgba[i + 3] = (a * 255.0) as u8,
                },
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn camera_with_background(
    device: String,
    w: u32,
    h: u32,
    cam_fps: u32,
    bg: BackgroundMode,
    slot: Arc<SourceSlot>,
    status: Arc<Mutex<String>>,
    fps: u32,
) -> Runtime {
    Runtime::Worker(Worker::spawn("camera-vbg", move |stop, child_slot| {
        let mut seg = match Segmenter::new() {
            Ok(s) => s,
            Err(e) => {
                *status.lock() = e;
                return;
            }
        };
        let bg_img = match &bg {
            BackgroundMode::Image { path } => image::open(path).ok().map(|i| {
                i.resize_to_fill(w, h, image::imageops::FilterType::Triangle)
                    .to_rgba8()
            }),
            _ => None,
        };
        while !stop.load(Ordering::SeqCst) {
            let input = crate::platform::camera_input(&device, w, h, cam_fps);
            let args = input.args(fps, w, h, PixelFormat::Rgba);
            let mut child = match crate::ffmpeg::spawn(&args, false, true) {
                Ok(c) => c,
                Err(e) => {
                    *status.lock() = e.to_string();
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                }
            };
            let mut out = child.stdout.take().expect("stdout");
            *child_slot.lock() = Some(child);
            let size = (w * h * 4) as usize;
            let mut last_infer = Instant::now() - Duration::from_secs(1);
            loop {
                let mut buf = vec![0u8; size];
                if out.read_exact(&mut buf).is_err() || stop.load(Ordering::SeqCst) {
                    break;
                }
                // ~15 inferences per second is plenty; the mask is smoothed.
                if last_infer.elapsed() >= Duration::from_millis(66) {
                    last_infer = Instant::now();
                    if let Err(e) = seg.infer(&buf, w, h) {
                        *status.lock() = e;
                    }
                }
                apply(&mut buf, w, h, &seg.mask, &bg, bg_img.as_ref());
                slot.publish(Frame::rgba(w, h, buf));
            }
            if let Some(mut c) = child_slot.lock().take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            if !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_loads_and_runs() {
        let mut s = Segmenter::new().expect("bundled model loads");
        let frame = vec![128u8; 64 * 48 * 4];
        let m = s.infer(&frame, 64, 48).unwrap();
        assert_eq!(m.len(), N * N);
        assert!(m.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn remove_mode_sets_alpha_from_mask() {
        let mut px = vec![200u8; 4 * 4 * 4];
        let mut mask = vec![0.0; N * N];
        for y in 0..N {
            for x in 0..N / 2 {
                mask[y * N + x] = 1.0;
            }
        }
        apply(&mut px, 4, 4, &mask, &BackgroundMode::Remove, None);
        assert_eq!(px[3], 200, "person kept");
        assert_eq!(px[(3 * 4 + 3) * 4 + 3], 0, "background removed");
    }
}
