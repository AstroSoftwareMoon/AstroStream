//! Browser source (filled in with the advanced features).

use super::frames::SourceSlot;
use super::sources::Runtime;
use parking_lot::Mutex;
use std::sync::Arc;

pub fn browser_worker(
    _url: String,
    _w: u32,
    _h: u32,
    slot: Arc<SourceSlot>,
    status: Arc<Mutex<String>>,
    _fps: u32,
) -> Runtime {
    slot.clear();
    *status.lock() = "browser source not available yet".into();
    Runtime::Static
}
