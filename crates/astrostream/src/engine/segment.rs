//! Camera background removal (filled in with the advanced features).

use super::frames::SourceSlot;
use super::sources::Runtime;
use astro_core::model::BackgroundMode;
use parking_lot::Mutex;
use std::sync::Arc;

#[allow(clippy::too_many_arguments)]
pub fn camera_with_background(
    device: String,
    w: u32,
    h: u32,
    cam_fps: u32,
    _bg: BackgroundMode,
    slot: Arc<SourceSlot>,
    status: Arc<Mutex<String>>,
    fps: u32,
) -> Runtime {
    super::sources::capture_worker(
        "camera",
        move |_| Some((crate::platform::camera_input(&device, w, h, cam_fps), w, h)),
        astro_core::capture::PixelFormat::Nv12,
        slot,
        status,
        fps,
    )
}
