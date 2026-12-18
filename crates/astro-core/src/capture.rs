//! ffmpeg command lines for capturing screens, windows, cameras, capture
//! cards, media files and desktop audio.
//!
//! Every video capture outputs raw frames on stdout at a fixed, known size so
//! the app can read exact frame-sized chunks:
//! * opaque sources → NV12 (1.5 bytes/pixel, converted to RGB on the GPU),
//! * sources that may carry alpha (media files) → RGBA.
//!
//! NV12 output is BT.709 **full range** so screen content keeps exact colours.

/// Where a capture comes from, already resolved to platform specifics.
#[derive(Debug, Clone, PartialEq)]
pub enum CaptureInput {
    /// Linux/X11 region of the X display (`:0.0`) — one monitor.
    X11Screen {
        display: String,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
    },
    /// Linux/X11 single window by XID.
    X11Window { display: String, window_id: u64 },
    /// Windows desktop duplication (DXGI), fast path. `output` = monitor index.
    DdaScreen { output: u32 },
    /// Windows GDI region capture (fallback, any Windows version).
    GdiScreen { x: i32, y: i32, w: u32, h: u32 },
    /// Windows GDI window capture by exact title.
    GdiWindow { title: String },
    /// macOS AVFoundation screen device index ("Capture screen N").
    AvfScreen { index: u32 },
    /// Linux V4L2 device (webcams, HDMI capture cards).
    V4l2 {
        device: String,
        w: u32,
        h: u32,
        fps: u32,
    },
    /// Windows DirectShow device by name.
    Dshow {
        name: String,
        w: u32,
        h: u32,
        fps: u32,
    },
    /// macOS AVFoundation camera by name.
    AvfCamera {
        name: String,
        w: u32,
        h: u32,
        fps: u32,
    },
    /// Local media file played in real time.
    File { path: String, looping: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Nv12,
    Rgba,
}

impl PixelFormat {
    pub fn frame_size(self, w: u32, h: u32) -> usize {
        match self {
            PixelFormat::Nv12 => (w * h * 3 / 2) as usize,
            PixelFormat::Rgba => (w * h * 4) as usize,
        }
    }
    pub fn ffmpeg_name(self) -> &'static str {
        match self {
            PixelFormat::Nv12 => "nv12",
            PixelFormat::Rgba => "rgba",
        }
    }
}

/// Rounds down to an even number ≥ 2 (NV12 needs even dimensions).
pub fn even(v: u32) -> u32 {
    (v & !1).max(2)
}

fn s(v: impl ToString) -> String {
    v.to_string()
}

impl CaptureInput {
    /// Whether frames may carry transparency.
    pub fn may_have_alpha(&self) -> bool {
        matches!(self, CaptureInput::File { path, .. } if {
            let p = path.to_ascii_lowercase();
            p.ends_with(".webm") || p.ends_with(".mov") || p.ends_with(".gif") || p.ends_with(".png") || p.ends_with(".apng")
        })
    }

    pub fn is_file(&self) -> bool {
        matches!(self, CaptureInput::File { .. })
    }

    fn input_args(&self, fps: u32) -> Vec<String> {
        match self {
            CaptureInput::X11Screen {
                display,
                x,
                y,
                w,
                h,
            } => vec![
                s("-f"),
                s("x11grab"),
                s("-framerate"),
                s(fps),
                s("-draw_mouse"),
                s("1"),
                s("-video_size"),
                format!("{w}x{h}"),
                s("-i"),
                format!("{display}+{x},{y}"),
            ],
            CaptureInput::X11Window { display, window_id } => vec![
                s("-f"),
                s("x11grab"),
                s("-framerate"),
                s(fps),
                s("-draw_mouse"),
                s("1"),
                s("-window_id"),
                format!("0x{window_id:x}"),
                s("-i"),
                s(display),
            ],
            CaptureInput::DdaScreen { output } => vec![
                s("-f"),
                s("lavfi"),
                s("-i"),
                format!("ddagrab=output_idx={output}:framerate={fps}:draw_mouse=1"),
            ],
            CaptureInput::GdiScreen { x, y, w, h } => vec![
                s("-f"),
                s("gdigrab"),
                s("-framerate"),
                s(fps),
                s("-offset_x"),
                s(x),
                s("-offset_y"),
                s(y),
                s("-video_size"),
                format!("{w}x{h}"),
                s("-i"),
                s("desktop"),
            ],
            CaptureInput::GdiWindow { title } => vec![
                s("-f"),
                s("gdigrab"),
                s("-framerate"),
                s(fps),
                s("-i"),
                format!("title={title}"),
            ],
            CaptureInput::AvfScreen { index } => vec![
                s("-f"),
                s("avfoundation"),
                s("-capture_cursor"),
                s("1"),
                s("-framerate"),
                s(fps),
                s("-i"),
                format!("Capture screen {index}:none"),
            ],
            CaptureInput::V4l2 { device, w, h, fps } => vec![
                s("-f"),
                s("v4l2"),
                s("-framerate"),
                s(fps),
                s("-video_size"),
                format!("{w}x{h}"),
                s("-i"),
                s(device),
            ],
            CaptureInput::Dshow { name, w, h, fps } => vec![
                s("-f"),
                s("dshow"),
                s("-rtbufsize"),
                s("64M"),
                s("-framerate"),
                s(fps),
                s("-video_size"),
                format!("{w}x{h}"),
                s("-i"),
                format!("video={name}"),
            ],
            CaptureInput::AvfCamera { name, w, h, fps } => vec![
                s("-f"),
                s("avfoundation"),
                s("-framerate"),
                s(fps),
                s("-video_size"),
                format!("{w}x{h}"),
                s("-i"),
                format!("{name}:none"),
            ],
            CaptureInput::File { path, looping } => {
                let mut a = vec![s("-re")];
                if *looping {
                    a.extend([s("-stream_loop"), s("-1")]);
                }
                if path.to_ascii_lowercase().ends_with(".webm") {
                    // The native VP9 decoder drops alpha; libvpx keeps it.
                    a.extend([s("-c:v"), s("libvpx-vp9")]);
                }
                a.extend([s("-i"), s(path)]);
                a
            }
        }
    }

    /// Full ffmpeg argument list producing raw frames of `w`×`h` on stdout.
    pub fn args(&self, fps: u32, w: u32, h: u32, fmt: PixelFormat) -> Vec<String> {
        let mut a = vec![
            s("-hide_banner"),
            s("-loglevel"),
            s("error"),
            s("-nostdin"),
            s("-fflags"),
            s("nobuffer"),
            s("-thread_queue_size"),
            s("16"),
        ];
        a.extend(self.input_args(fps));
        let (w, h) = match fmt {
            PixelFormat::Nv12 => (even(w), even(h)),
            PixelFormat::Rgba => (w.max(1), h.max(1)),
        };
        let mut vf = String::new();
        if matches!(self, CaptureInput::DdaScreen { .. }) {
            vf.push_str("hwdownload,format=bgra,");
        }
        // Fit inside the target size, keep aspect, pad the rest.
        vf.push_str(&format!(
            "scale={w}:{h}:force_original_aspect_ratio=decrease:flags=bilinear"
        ));
        match fmt {
            PixelFormat::Nv12 => {
                vf.push_str(":out_color_matrix=bt709:out_range=full");
                vf.push_str(&format!(",pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black"));
            }
            PixelFormat::Rgba => {
                vf.push_str(&format!(
                    ",format=rgba,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black@0"
                ));
            }
        }
        if !self.is_file() {
            // Live inputs: emit at the canvas rate, duplicating/dropping as needed.
            vf.push_str(&format!(",fps={fps}"));
        }
        a.extend([
            s("-vf"),
            vf,
            s("-an"),
            s("-f"),
            s("rawvideo"),
            s("-pix_fmt"),
            s(fmt.ffmpeg_name()),
            s("pipe:1"),
        ]);
        a
    }
}

/// Linux desktop audio: capture the PulseAudio/PipeWire monitor of the
/// default output as f32 stereo 48 kHz on stdout.
pub fn pulse_monitor_args(device: &str) -> Vec<String> {
    let dev = if device.is_empty() {
        "@DEFAULT_MONITOR@"
    } else {
        device
    };
    vec![
        s("-hide_banner"),
        s("-loglevel"),
        s("error"),
        s("-nostdin"),
        s("-f"),
        s("pulse"),
        s("-fragment_size"),
        s("3840"),
        s("-i"),
        s(dev),
        s("-ac"),
        s("2"),
        s("-ar"),
        s("48000"),
        s("-f"),
        s("f32le"),
        s("pipe:1"),
    ]
}

/// Lists capture devices: ffmpeg prints them on stderr in a platform format.
pub fn list_devices_args(format: &str) -> Vec<String> {
    vec![
        s("-hide_banner"),
        s("-list_devices"),
        s("true"),
        s("-f"),
        s(format),
        s("-i"),
        s(if format == "avfoundation" {
            ""
        } else {
            "dummy"
        }),
    ]
}

/// Parses `ffmpeg -list_devices true -f dshow -i dummy` output into video
/// device names.
pub fn parse_dshow_video_devices(stderr: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in stderr.lines() {
        // New format: [dshow @ 0x..] "Name" (video)
        if line.contains("(video)") || line.contains("(audio, video)") {
            if let Some(name) = quoted(line) {
                out.push(name);
            }
        }
    }
    if out.is_empty() {
        // Old format: section headers then quoted names.
        let mut in_video = false;
        for line in stderr.lines() {
            if line.contains("DirectShow video devices") {
                in_video = true;
            } else if line.contains("DirectShow audio devices") {
                in_video = false;
            } else if in_video && !line.contains("Alternative name") {
                if let Some(name) = quoted(line) {
                    out.push(name);
                }
            }
        }
    }
    out
}

/// Parses `ffmpeg -f avfoundation -list_devices true -i ""` output into
/// (video devices, screens). Entries look like `[0] FaceTime HD Camera`.
pub fn parse_avfoundation_devices(stderr: &str) -> (Vec<String>, Vec<(u32, String)>) {
    let mut cams = Vec::new();
    let mut screens = Vec::new();
    let mut in_video = false;
    for line in stderr.lines() {
        if line.contains("AVFoundation video devices") {
            in_video = true;
            continue;
        }
        if line.contains("AVFoundation audio devices") {
            in_video = false;
            continue;
        }
        if !in_video {
            continue;
        }
        if let Some(rest) = line.split("] [").nth(1) {
            if let Some((idx, name)) = rest.split_once("] ") {
                let name = name.trim().to_string();
                if let Some(n) = name.strip_prefix("Capture screen ") {
                    if let Ok(i) = n.trim().parse() {
                        screens.push((i, name.clone()));
                    }
                } else if idx.parse::<u32>().is_ok() {
                    cams.push(name);
                }
            }
        }
    }
    (cams, screens)
}

fn quoted(line: &str) -> Option<String> {
    let start = line.find('"')? + 1;
    let end = line[start..].find('"')? + start;
    let name = &line[start..end];
    if name.starts_with('@') {
        return None; // alternative (moniker) name
    }
    Some(name.to_string())
}

/// Parses `xrandr --listmonitors` into (name, x, y, w, h).
pub fn parse_xrandr_monitors(out: &str) -> Vec<(String, i32, i32, u32, u32)> {
    // " 0: +*DP-1 2560/597x1440/336+0+0  DP-1"
    let mut v = Vec::new();
    for line in out.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let geo = parts[2];
        let parse = || -> Option<(i32, i32, u32, u32)> {
            let (wpart, rest) = geo.split_once('x')?;
            let w: u32 = wpart.split('/').next()?.parse().ok()?;
            let mut it = rest.split('+');
            let h: u32 = it.next()?.split('/').next()?.parse().ok()?;
            let x: i32 = it.next()?.parse().ok()?;
            let y: i32 = it.next()?.parse().ok()?;
            Some((x, y, w, h))
        };
        if let Some((x, y, w, h)) = parse() {
            let name = parts.last().unwrap_or(&"").to_string();
            v.push((name, x, y, w, h));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(a: &[String], k: &str, v: &str) -> bool {
        a.windows(2).any(|w| w[0] == k && w[1] == v)
    }

    #[test]
    fn x11_screen_region() {
        let a = CaptureInput::X11Screen {
            display: ":0.0".into(),
            x: 1920,
            y: 0,
            w: 2560,
            h: 1440,
        }
        .args(30, 1920, 1080, PixelFormat::Nv12);
        assert!(pair(&a, "-f", "x11grab"));
        assert!(pair(&a, "-i", ":0.0+1920,0"));
        assert!(pair(&a, "-video_size", "2560x1440"));
        assert!(pair(&a, "-pix_fmt", "nv12"));
        let vf = &a[a.iter().position(|x| x == "-vf").unwrap() + 1];
        assert!(vf.contains("scale=1920:1080"));
        assert!(vf.contains("out_range=full"));
        assert!(vf.ends_with("fps=30"));
        assert_eq!(a.last().unwrap(), "pipe:1");
    }

    #[test]
    fn nv12_dimensions_are_even() {
        let a = CaptureInput::GdiWindow {
            title: "Game".into(),
        }
        .args(60, 1279, 721, PixelFormat::Nv12);
        let vf = &a[a.iter().position(|x| x == "-vf").unwrap() + 1];
        assert!(vf.starts_with("scale=1278:720"));
        assert!(pair(&a, "-i", "title=Game"));
        assert_eq!(PixelFormat::Nv12.frame_size(4, 2), 12);
        assert_eq!(PixelFormat::Rgba.frame_size(4, 2), 32);
    }

    #[test]
    fn dda_downloads_from_gpu() {
        let a = CaptureInput::DdaScreen { output: 1 }.args(60, 1920, 1080, PixelFormat::Nv12);
        assert!(pair(
            &a,
            "-i",
            "ddagrab=output_idx=1:framerate=60:draw_mouse=1"
        ));
        let vf = &a[a.iter().position(|x| x == "-vf").unwrap() + 1];
        assert!(vf.starts_with("hwdownload,format=bgra,"));
    }

    #[test]
    fn webm_keeps_alpha_and_files_are_realtime() {
        let i = CaptureInput::File {
            path: "/x/alert.webm".into(),
            looping: true,
        };
        assert!(i.may_have_alpha());
        let a = i.args(30, 640, 360, PixelFormat::Rgba);
        assert!(pair(&a, "-c:v", "libvpx-vp9"));
        assert!(pair(&a, "-stream_loop", "-1"));
        assert!(a.contains(&"-re".to_string()));
        let vf = &a[a.iter().position(|x| x == "-vf").unwrap() + 1];
        assert!(vf.contains("color=black@0"));
        assert!(!vf.contains("fps="));
    }

    #[test]
    fn camera_inputs() {
        let a = CaptureInput::V4l2 {
            device: "/dev/video0".into(),
            w: 1280,
            h: 720,
            fps: 30,
        }
        .args(30, 1280, 720, PixelFormat::Nv12);
        assert!(pair(&a, "-f", "v4l2"));
        assert!(pair(&a, "-i", "/dev/video0"));
        let a = CaptureInput::Dshow {
            name: "Elgato HD60".into(),
            w: 1920,
            h: 1080,
            fps: 60,
        }
        .args(60, 1920, 1080, PixelFormat::Nv12);
        assert!(pair(&a, "-i", "video=Elgato HD60"));
    }

    #[test]
    fn parses_dshow_both_formats() {
        let new = r#"[dshow @ 000001] "Integrated Camera" (video)
[dshow @ 000001]   Alternative name "@device_pnp_\\?\usb"
[dshow @ 000001] "Cam Link 4K" (video)
[dshow @ 000001] "Microphone (Realtek)" (audio)"#;
        assert_eq!(
            parse_dshow_video_devices(new),
            vec!["Integrated Camera", "Cam Link 4K"]
        );
        let old = r#"[dshow @ 0] DirectShow video devices (some may be both video and audio devices)
[dshow @ 0]  "USB Camera"
[dshow @ 0]     Alternative name "@device_pnp_xyz"
[dshow @ 0] DirectShow audio devices
[dshow @ 0]  "Mic""#;
        assert_eq!(parse_dshow_video_devices(old), vec!["USB Camera"]);
    }

    #[test]
    fn parses_avfoundation() {
        let out = r#"[AVFoundation indev @ 0x1] AVFoundation video devices:
[AVFoundation indev @ 0x1] [0] FaceTime HD Camera
[AVFoundation indev @ 0x1] [1] Capture screen 0
[AVFoundation indev @ 0x1] AVFoundation audio devices:
[AVFoundation indev @ 0x1] [0] MacBook Pro Microphone"#;
        let (cams, screens) = parse_avfoundation_devices(out);
        assert_eq!(cams, vec!["FaceTime HD Camera"]);
        assert_eq!(screens, vec![(0, "Capture screen 0".to_string())]);
    }

    #[test]
    fn parses_xrandr() {
        let out = "Monitors: 2\n 0: +*DP-1 2560/597x1440/336+0+0  DP-1\n 1: +HDMI-1 1920/527x1080/296+2560+180  HDMI-1\n";
        let m = parse_xrandr_monitors(out);
        assert_eq!(m.len(), 2);
        assert_eq!(m[1], ("HDMI-1".to_string(), 2560, 180, 1920, 1080));
    }

    #[test]
    fn pulse_monitor_default() {
        let a = pulse_monitor_args("");
        assert!(pair(&a, "-i", "@DEFAULT_MONITOR@"));
        assert!(pair(&a, "-f", "f32le"));
    }
}
