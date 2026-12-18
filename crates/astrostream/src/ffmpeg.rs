//! Locating and spawning ffmpeg, and detecting working encoders.

use astro_core::encode::{probe_encoder_args, Codec, EncoderKind};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;

static FFMPEG: OnceLock<Option<PathBuf>> = OnceLock::new();
static CUSTOM: OnceLock<String> = OnceLock::new();

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// Sets a user-chosen ffmpeg path (must be called before the first lookup).
pub fn set_custom_path(p: &str) {
    if !p.trim().is_empty() {
        let _ = CUSTOM.set(p.trim().to_string());
    }
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|d| d.join(exe(name)))
        .find(|p| p.is_file())
}

/// ffmpeg next to the executable (bundled releases) → `ffmpeg/` subfolder →
/// PATH → common install locations.
pub fn ffmpeg_path() -> Option<PathBuf> {
    FFMPEG
        .get_or_init(|| {
            if let Some(c) = CUSTOM.get() {
                let p = PathBuf::from(c);
                if p.is_file() {
                    return Some(p);
                }
            }
            if let Ok(me) = std::env::current_exe() {
                if let Some(dir) = me.parent() {
                    for cand in [
                        dir.join(exe("ffmpeg")),
                        dir.join("ffmpeg").join(exe("ffmpeg")),
                    ] {
                        if cand.is_file() {
                            return Some(cand);
                        }
                    }
                }
            }
            if let Some(p) = find_in_path("ffmpeg") {
                return Some(p);
            }
            [
                "/opt/homebrew/bin/ffmpeg",
                "/usr/local/bin/ffmpeg",
                "/usr/bin/ffmpeg",
            ]
            .iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
        })
        .clone()
}

/// ffprobe next to ffmpeg, or in PATH.
pub fn ffprobe_path() -> Option<PathBuf> {
    let ff = ffmpeg_path()?;
    let p = ff.with_file_name(exe("ffprobe"));
    if p.is_file() {
        Some(p)
    } else {
        find_in_path("ffprobe")
    }
}

/// A `Command` that never opens a console window on Windows.
pub fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// Spawns ffmpeg with the given arguments and piped stdio.
pub fn spawn(args: &[String], stdin: bool, stdout: bool) -> std::io::Result<Child> {
    let path = ffmpeg_path()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "ffmpeg not found"))?;
    log::debug!("ffmpeg {}", redact_args(args).join(" "));
    command(&path)
        .args(args)
        .stdin(if stdin { Stdio::piped() } else { Stdio::null() })
        .stdout(if stdout {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::piped())
        .spawn()
}

/// Hides anything that looks like a stream key in logged command lines.
pub fn redact_args(args: &[String]) -> Vec<String> {
    args.iter()
        .map(|a| {
            if a.starts_with("rtmp://") || a.starts_with("rtmps://") {
                match a.rfind('/') {
                    Some(i) if i > 8 => format!("{}/••••••", &a[..i]),
                    _ => a.clone(),
                }
            } else {
                a.clone()
            }
        })
        .collect()
}

/// Runs ffmpeg to completion and returns (success, stderr).
pub fn run(args: &[String]) -> Option<(bool, String)> {
    let path = ffmpeg_path()?;
    let out = command(&path)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    Some((
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

/// ffmpeg version string (first line of `-version`).
pub fn version() -> Option<String> {
    let path = ffmpeg_path()?;
    let out = command(&path)
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .map(|l| l.to_string())
}

/// Tests each encoder family with a tiny real encode. Takes ~1 s; run it on
/// a background thread.
pub fn detect_encoders() -> Vec<EncoderKind> {
    let mut ok = Vec::new();
    for kind in EncoderKind::AUTO_ORDER {
        // Skip families that can't exist on this OS to save time.
        let possible = match kind {
            EncoderKind::VideoToolbox => cfg!(target_os = "macos"),
            EncoderKind::Vaapi => {
                cfg!(target_os = "linux") && Path::new("/dev/dri/renderD128").exists()
            }
            EncoderKind::Amf => cfg!(windows),
            EncoderKind::QuickSync | EncoderKind::Nvenc => !cfg!(target_os = "macos"),
            _ => true,
        };
        if !possible {
            continue;
        }
        if let Some(args) = probe_encoder_args(kind, Codec::H264) {
            if let Some((true, _)) = run(&args) {
                ok.push(kind);
            }
        }
    }
    ok
}

/// Width and height of the first video stream of a media file.
pub fn probe_size(path: &str) -> Option<(u32, u32)> {
    let probe = ffprobe_path()?;
    let out = command(&probe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0:s=x",
            path,
        ])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (w, h) = text.trim().split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_rtmp_keys() {
        let a = vec![
            "-f".to_string(),
            "flv".into(),
            "rtmp://live.twitch.tv/app/live_123".into(),
        ];
        let r = redact_args(&a);
        assert_eq!(r[2], "rtmp://live.twitch.tv/app/••••••");
        assert_eq!(r[0], "-f");
    }
}
