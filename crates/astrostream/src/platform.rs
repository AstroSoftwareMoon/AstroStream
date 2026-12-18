//! Enumerates capturable things on this OS: monitors, windows, cameras and
//! capture cards, audio devices; and resolves model sources to ffmpeg inputs.

use astro_core::capture::{even, CaptureInput};
use cpal::traits::{DeviceTrait, HostTrait};

#[derive(Debug, Clone, PartialEq)]
pub struct DisplayInfo {
    /// Stable-ish identifier stored in the scene (index as text).
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowInfo {
    /// Platform id (X11 XID in hex, or the title on Windows).
    pub id: String,
    pub title: String,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CameraInfo {
    /// What ffmpeg needs (device path or name).
    pub id: String,
    pub name: String,
}

// ───────────────────────────── Linux / X11 ─────────────────────────────

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt as _;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

    /// X display to capture. `ASTRO_CAPTURE_DISPLAY` lets you capture a
    /// different X server than the one AstroStream's window is on.
    pub fn x_display() -> String {
        std::env::var("ASTRO_CAPTURE_DISPLAY")
            .or_else(|_| std::env::var("DISPLAY"))
            .unwrap_or_else(|_| ":0".into())
    }

    fn connect() -> Option<(x11rb::rust_connection::RustConnection, usize)> {
        x11rb::connect(Some(&x_display())).ok()
    }

    pub fn displays() -> Vec<DisplayInfo> {
        let mut out = Vec::new();
        if let Some((conn, screen_num)) = connect() {
            let root = conn.setup().roots[screen_num].root;
            if let Ok(Ok(reply)) = conn.randr_get_monitors(root, true).map(|c| c.reply()) {
                for (i, m) in reply.monitors.iter().enumerate() {
                    let name = conn
                        .get_atom_name(m.name)
                        .ok()
                        .and_then(|c| c.reply().ok())
                        .map(|r| String::from_utf8_lossy(&r.name).into_owned())
                        .unwrap_or_else(|| format!("Monitor {}", i + 1));
                    out.push(DisplayInfo {
                        id: i.to_string(),
                        name: format!("{} ({}×{})", name, m.width, m.height),
                        x: m.x as i32,
                        y: m.y as i32,
                        w: m.width as u32,
                        h: m.height as u32,
                    });
                }
            }
            if out.is_empty() {
                let s = &conn.setup().roots[screen_num];
                out.push(DisplayInfo {
                    id: "0".into(),
                    name: format!("Screen ({}×{})", s.width_in_pixels, s.height_in_pixels),
                    x: 0,
                    y: 0,
                    w: s.width_in_pixels as u32,
                    h: s.height_in_pixels as u32,
                });
            }
        }
        out
    }

    pub fn windows() -> Vec<WindowInfo> {
        let mut out = Vec::new();
        let Some((conn, screen_num)) = connect() else {
            return out;
        };
        let root = conn.setup().roots[screen_num].root;
        let atom = |name: &[u8]| {
            conn.intern_atom(false, name)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| r.atom)
        };
        let (Some(list), Some(net_name), Some(utf8)) = (
            atom(b"_NET_CLIENT_LIST"),
            atom(b"_NET_WM_NAME"),
            atom(b"UTF8_STRING"),
        ) else {
            return out;
        };
        let Ok(Ok(prop)) = conn
            .get_property(false, root, list, AtomEnum::WINDOW, 0, 4096)
            .map(|c| c.reply())
        else {
            return out;
        };
        for wid in prop.value32().into_iter().flatten() {
            let title = conn
                .get_property(false, wid, net_name, utf8, 0, 1024)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| String::from_utf8_lossy(&r.value).into_owned())
                .filter(|t| !t.is_empty())
                .or_else(|| {
                    conn.get_property(false, wid, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 1024)
                        .ok()
                        .and_then(|c| c.reply().ok())
                        .map(|r| String::from_utf8_lossy(&r.value).into_owned())
                })
                .unwrap_or_default();
            if title.is_empty() {
                continue;
            }
            let (w, h) = conn
                .get_geometry(wid)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|g| (g.width as u32, g.height as u32))
                .unwrap_or((1280, 720));
            out.push(WindowInfo {
                id: format!("{wid:x}"),
                title,
                w,
                h,
            });
        }
        out
    }

    pub fn window_size(id: &str) -> Option<(u32, u32)> {
        let wid = u32::from_str_radix(id, 16).ok()?;
        let (conn, _) = connect()?;
        let g = conn.get_geometry(wid).ok()?.reply().ok()?;
        Some((g.width as u32, g.height as u32))
    }

    pub fn cameras() -> Vec<CameraInfo> {
        let mut out = Vec::new();
        let Ok(rd) = std::fs::read_dir("/sys/class/video4linux") else {
            return out;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let p = e.path();
            // Only capture nodes (index 0); index 1+ are metadata nodes.
            let index = std::fs::read_to_string(p.join("index")).unwrap_or_default();
            if index.trim() != "0" && !index.trim().is_empty() {
                continue;
            }
            let name = std::fs::read_to_string(p.join("name"))
                .unwrap_or_default()
                .trim()
                .to_string();
            let dev = format!("/dev/{}", e.file_name().to_string_lossy());
            out.push(CameraInfo {
                name: if name.is_empty() { dev.clone() } else { name },
                id: dev,
            });
        }
        out
    }
}

// ───────────────────────────── Windows ─────────────────────────────

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, TRUE};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
    };

    unsafe extern "system" fn monitor_cb(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = &mut *(data as *mut Vec<DisplayInfo>);
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(m, &mut info as *mut _ as *mut _) != 0 {
            let r = info.monitorInfo.rcMonitor;
            let i = list.len();
            list.push(DisplayInfo {
                id: i.to_string(),
                name: format!(
                    "Monitor {} ({}×{})",
                    i + 1,
                    r.right - r.left,
                    r.bottom - r.top
                ),
                x: r.left,
                y: r.top,
                w: (r.right - r.left) as u32,
                h: (r.bottom - r.top) as u32,
            });
        }
        TRUE
    }

    pub fn displays() -> Vec<DisplayInfo> {
        let mut list: Vec<DisplayInfo> = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                Some(monitor_cb),
                &mut list as *mut _ as LPARAM,
            );
        }
        list
    }

    unsafe extern "system" fn window_cb(hwnd: HWND, data: LPARAM) -> BOOL {
        let list = &mut *(data as *mut Vec<WindowInfo>);
        if IsWindowVisible(hwnd) == 0 {
            return TRUE;
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return TRUE;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        let (w, h) = (
            (r.right - r.left).max(0) as u32,
            (r.bottom - r.top).max(0) as u32,
        );
        if w < 50 || h < 50 || title == "Program Manager" {
            return TRUE;
        }
        list.push(WindowInfo {
            id: title.clone(),
            title,
            w,
            h,
        });
        TRUE
    }

    pub fn windows() -> Vec<WindowInfo> {
        let mut list: Vec<WindowInfo> = Vec::new();
        unsafe {
            EnumWindows(Some(window_cb), &mut list as *mut _ as LPARAM);
        }
        list
    }

    pub fn window_size(id: &str) -> Option<(u32, u32)> {
        windows()
            .into_iter()
            .find(|w| w.id == id)
            .map(|w| (w.w, w.h))
    }

    pub fn cameras() -> Vec<CameraInfo> {
        let args = astro_core::capture::list_devices_args("dshow");
        let Some((_, stderr)) = crate::ffmpeg::run(&args) else {
            return Vec::new();
        };
        astro_core::capture::parse_dshow_video_devices(&stderr)
            .into_iter()
            .map(|n| CameraInfo {
                id: n.clone(),
                name: n,
            })
            .collect()
    }
}

// ───────────────────────────── macOS ─────────────────────────────

#[cfg(target_os = "macos")]
mod imp {
    use super::*;

    fn avf() -> (Vec<String>, Vec<(u32, String)>) {
        let args = astro_core::capture::list_devices_args("avfoundation");
        crate::ffmpeg::run(&args)
            .map(|(_, e)| astro_core::capture::parse_avfoundation_devices(&e))
            .unwrap_or_default()
    }

    pub fn displays() -> Vec<DisplayInfo> {
        avf()
            .1
            .into_iter()
            .map(|(i, name)| DisplayInfo {
                id: i.to_string(),
                name,
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            })
            .collect()
    }

    pub fn windows() -> Vec<WindowInfo> {
        Vec::new()
    }

    pub fn window_size(_: &str) -> Option<(u32, u32)> {
        None
    }

    pub fn cameras() -> Vec<CameraInfo> {
        avf()
            .0
            .into_iter()
            .map(|n| CameraInfo {
                id: n.clone(),
                name: n,
            })
            .collect()
    }
}

pub use imp::{cameras, displays, window_size, windows};

/// Whether window capture is supported on this OS.
pub fn supports_window_capture() -> bool {
    !cfg!(target_os = "macos")
}

/// Resolves a screen source to an ffmpeg input and its native size.
pub fn screen_input(display_id: &str) -> Option<(CaptureInput, u32, u32)> {
    let list = displays();
    let d = list
        .iter()
        .find(|d| d.id == display_id)
        .or_else(|| list.first())?
        .clone();
    #[cfg(target_os = "linux")]
    let input = CaptureInput::X11Screen {
        display: imp::x_display(),
        x: d.x,
        y: d.y,
        w: d.w,
        h: d.h,
    };
    #[cfg(windows)]
    let input = if std::env::var_os("ASTRO_GDI").is_some() {
        CaptureInput::GdiScreen {
            x: d.x,
            y: d.y,
            w: d.w,
            h: d.h,
        }
    } else {
        CaptureInput::DdaScreen {
            output: d.id.parse().unwrap_or(0),
        }
    };
    #[cfg(target_os = "macos")]
    let input = CaptureInput::AvfScreen {
        index: d.id.parse().unwrap_or(0),
    };
    Some((input, even(d.w), even(d.h)))
}

/// GDI fallback for a display (Windows), used if desktop duplication fails.
#[cfg(windows)]
pub fn screen_input_fallback(display_id: &str) -> Option<(CaptureInput, u32, u32)> {
    let list = displays();
    let d = list
        .iter()
        .find(|d| d.id == display_id)
        .or_else(|| list.first())?;
    Some((
        CaptureInput::GdiScreen {
            x: d.x,
            y: d.y,
            w: d.w,
            h: d.h,
        },
        even(d.w),
        even(d.h),
    ))
}

pub fn window_input(window_id: &str) -> Option<(CaptureInput, u32, u32)> {
    let (w, h) = window_size(window_id).unwrap_or((1280, 720));
    #[cfg(target_os = "linux")]
    let input = CaptureInput::X11Window {
        display: imp::x_display(),
        window_id: u64::from_str_radix(window_id, 16).ok()?,
    };
    #[cfg(windows)]
    let input = CaptureInput::GdiWindow {
        title: window_id.to_string(),
    };
    #[cfg(target_os = "macos")]
    return None;
    #[cfg(not(target_os = "macos"))]
    Some((input, even(w.max(2)), even(h.max(2))))
}

pub fn camera_input(device: &str, w: u32, h: u32, fps: u32) -> CaptureInput {
    #[cfg(target_os = "linux")]
    return CaptureInput::V4l2 {
        device: device.to_string(),
        w,
        h,
        fps,
    };
    #[cfg(windows)]
    return CaptureInput::Dshow {
        name: device.to_string(),
        w,
        h,
        fps,
    };
    #[cfg(target_os = "macos")]
    return CaptureInput::AvfCamera {
        name: device.to_string(),
        w,
        h,
        fps,
    };
}

/// Names of audio input devices (microphones, line-ins).
pub fn audio_inputs() -> Vec<String> {
    let host = cpal::default_host();
    host.input_devices()
        .map(|it| {
            it.filter_map(|d| d.description().ok().map(|x| x.name().to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// Names of audio output devices (for monitoring / Windows loopback).
pub fn audio_outputs() -> Vec<String> {
    let host = cpal::default_host();
    host.output_devices()
        .map(|it| {
            it.filter_map(|d| d.description().ok().map(|x| x.name().to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether desktop audio capture is available on this OS.
pub fn supports_desktop_audio() -> bool {
    // Windows: WASAPI loopback. Linux: PulseAudio/PipeWire monitor via ffmpeg.
    // macOS needs a loopback driver (e.g. BlackHole) added as an input.
    !cfg!(target_os = "macos")
}
