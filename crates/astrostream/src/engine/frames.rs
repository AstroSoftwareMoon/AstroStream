//! Frame hand-off between capture threads, the compositor and outputs.

use astro_core::model::Id;
use parking_lot::{Mutex, RwLock};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixFmt {
    /// Y plane followed by interleaved UV plane, full-range BT.709.
    Nv12,
    /// 8-bit RGBA, straight alpha.
    Rgba,
}

pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub fmt: PixFmt,
    pub data: Vec<u8>,
}

impl Frame {
    pub fn rgba(w: u32, h: u32, data: Vec<u8>) -> Self {
        debug_assert_eq!(data.len(), (w * h * 4) as usize);
        Self {
            w,
            h,
            fmt: PixFmt::Rgba,
            data,
        }
    }
    pub fn solid(w: u32, h: u32, c: [u8; 4]) -> Self {
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..w * h {
            data.extend_from_slice(&c);
        }
        Self::rgba(w, h, data)
    }
}

/// Latest frame of one source. Writers replace it; the compositor uploads it
/// when `seq` changes.
pub struct SourceSlot {
    frame: Mutex<Option<Arc<Frame>>>,
    seq: AtomicU64,
    size: AtomicU64,
    /// Animation value 0..1 set by animated sources (alerts), multiplies
    /// opacity and drives the slide-in.
    anim: AtomicU32,
}

impl Default for SourceSlot {
    fn default() -> Self {
        Self {
            frame: Mutex::new(None),
            seq: AtomicU64::new(0),
            size: AtomicU64::new(0),
            anim: AtomicU32::new(1.0f32.to_bits()),
        }
    }
}

impl SourceSlot {
    pub fn publish(&self, f: Frame) {
        self.size
            .store(((f.w as u64) << 32) | f.h as u64, Ordering::Relaxed);
        *self.frame.lock() = Some(Arc::new(f));
        self.seq.fetch_add(1, Ordering::Release);
    }
    pub fn clear(&self) {
        *self.frame.lock() = None;
        self.size.store(0, Ordering::Relaxed);
        self.seq.fetch_add(1, Ordering::Release);
    }
    pub fn seq(&self) -> u64 {
        self.seq.load(Ordering::Acquire)
    }
    pub fn latest(&self) -> Option<Arc<Frame>> {
        self.frame.lock().clone()
    }
    /// Size of the last frame, if any.
    pub fn size(&self) -> Option<(u32, u32)> {
        let v = self.size.load(Ordering::Relaxed);
        (v != 0).then_some(((v >> 32) as u32, v as u32))
    }
    pub fn set_anim(&self, v: f32) {
        self.anim.store(v.to_bits(), Ordering::Relaxed);
    }
    pub fn anim(&self) -> f32 {
        f32::from_bits(self.anim.load(Ordering::Relaxed))
    }
}

/// All source slots, by source id.
#[derive(Clone, Default)]
pub struct Slots(Arc<RwLock<HashMap<Id, Arc<SourceSlot>>>>);

impl Slots {
    pub fn get_or_create(&self, id: Id) -> Arc<SourceSlot> {
        if let Some(s) = self.0.read().get(&id) {
            return s.clone();
        }
        self.0.write().entry(id).or_default().clone()
    }
    pub fn get(&self, id: Id) -> Option<Arc<SourceSlot>> {
        self.0.read().get(&id).cloned()
    }
    pub fn remove(&self, id: Id) {
        self.0.write().remove(&id);
    }
}

/// Encoded-ready NV12 frame of a whole canvas.
pub struct CanvasFrame {
    pub data: Arc<Vec<u8>>,
    pub seq: u64,
}

/// Latest composited NV12 frame per canvas, read by output writers.
#[derive(Default)]
pub struct OutputFrames {
    pub canvases: [Mutex<Option<CanvasFrame>>; 2],
    /// How many outputs currently need each canvas (0 = skip readback).
    pub wanted: [AtomicU32; 2],
}

impl OutputFrames {
    pub fn latest(&self, canvas: usize) -> Option<(Arc<Vec<u8>>, u64)> {
        self.canvases[canvas]
            .lock()
            .as_ref()
            .map(|f| (f.data.clone(), f.seq))
    }
    pub fn want(&self, canvas: usize, on: bool) {
        if on {
            self.wanted[canvas].fetch_add(1, Ordering::SeqCst);
        } else {
            let _ = self.wanted[canvas].fetch_update(Ordering::SeqCst, Ordering::SeqCst, |v| {
                Some(v.saturating_sub(1))
            });
        }
    }
    pub fn is_wanted(&self, canvas: usize) -> bool {
        self.wanted[canvas].load(Ordering::SeqCst) > 0
    }
}
