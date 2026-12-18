//! System-wide keyboard shortcuts (work while a game has focus).

use super::Request;
use astro_core::control::Hotkey;
use crossbeam_channel::Sender;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Parses an accelerator like `Ctrl+Shift+F9`.
pub fn parse(keys: &str) -> Option<HotKey> {
    let k = keys.trim();
    if k.is_empty() {
        return None;
    }
    k.parse::<HotKey>().ok()
}

pub struct Hotkeys {
    manager: Option<GlobalHotKeyManager>,
    registered: Vec<HotKey>,
    map: Arc<parking_lot::Mutex<HashMap<u32, astro_core::control::Command>>>,
    stop: Arc<AtomicBool>,
}

impl Hotkeys {
    /// Must be created on the main thread.
    pub fn new(tx: Sender<Request>, ctx: eframe::egui::Context) -> Self {
        let manager = match GlobalHotKeyManager::new() {
            Ok(m) => Some(m),
            Err(e) => {
                log::warn!("global hotkeys unavailable: {e}");
                None
            }
        };
        let map: Arc<parking_lot::Mutex<HashMap<u32, astro_core::control::Command>>> =
            Default::default();
        let stop = Arc::new(AtomicBool::new(false));
        {
            let (map, stop) = (map.clone(), stop.clone());
            std::thread::Builder::new()
                .name("hotkeys".into())
                .spawn(move || {
                    let rx = GlobalHotKeyEvent::receiver();
                    while !stop.load(Ordering::SeqCst) {
                        if let Ok(ev) = rx.recv_timeout(std::time::Duration::from_millis(300)) {
                            if ev.state == HotKeyState::Pressed {
                                if let Some(cmd) = map.lock().get(&ev.id).cloned() {
                                    let _ = tx.send((cmd, None));
                                    ctx.request_repaint();
                                }
                            }
                        }
                    }
                })
                .ok();
        }
        Self {
            manager,
            registered: Vec::new(),
            map,
            stop,
        }
    }

    pub fn apply(&mut self, list: &[Hotkey]) {
        let Some(m) = &self.manager else { return };
        let _ = m.unregister_all(&self.registered);
        self.registered.clear();
        let mut map = self.map.lock();
        map.clear();
        for h in list {
            if let Some(hk) = parse(&h.keys) {
                match m.register(hk) {
                    Ok(()) => {
                        map.insert(hk.id(), h.command.clone());
                        self.registered.push(hk);
                    }
                    Err(e) => log::warn!("hotkey {}: {e}", h.keys),
                }
            }
        }
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(m) = &self.manager {
            let _ = m.unregister_all(&self.registered);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_accelerators() {
        assert!(super::parse("Ctrl+Shift+F9").is_some());
        assert!(super::parse("Alt+1").is_some());
        assert!(super::parse("").is_none());
        assert!(super::parse("Ctrl+Nope").is_none());
    }
}
