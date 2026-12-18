//! Browser source: renders a web page with a locally installed Chromium-based
//! browser (Edge, Chrome, Chromium, Brave) in headless mode, streaming frames
//! over the DevTools protocol with a transparent background.
//!
//! No browser engine is linked into AstroStream: the browser process only
//! exists while a browser source is visible, and the screencast only sends a
//! frame when the page actually changes.

use super::frames::{Frame, SourceSlot};
use super::sources::{Runtime, Worker};
use base64::Engine as _;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Finds a Chromium-based browser. `ASTRO_BROWSER` overrides.
pub fn find_browser() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ASTRO_BROWSER")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(p);
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        for base in ["ProgramFiles(x86)", "ProgramFiles", "LocalAppData"] {
            if let Some(b) = std::env::var_os(base) {
                let b = PathBuf::from(b);
                candidates.push(b.join(r"Microsoft\Edge\Application\msedge.exe"));
                candidates.push(b.join(r"Google\Chrome\Application\chrome.exe"));
                candidates.push(b.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"));
                candidates.push(b.join(r"Chromium\Application\chrome.exe"));
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        for app in [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        ] {
            candidates.push(app.into());
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let path = std::env::var_os("PATH").unwrap_or_default();
        // Real binaries first: on some distros `chromium-browser` is only a
        // launcher that asks to install a snap.
        for name in [
            "google-chrome",
            "google-chrome-stable",
            "microsoft-edge",
            "brave-browser",
            "chromium",
            "chromium-browser",
        ] {
            for dir in std::env::split_paths(&path) {
                candidates.push(dir.join(name));
            }
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Minimal HTTP GET against the DevTools endpoint.
fn http_get(port: u16, path: &str) -> Option<String> {
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    write!(
        s,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    // Chrome keeps the connection open, so read exactly Content-Length.
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = s.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&buf);
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let len = head
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse::<usize>().ok())?
                })
                .unwrap_or(usize::MAX);
            if body.len() >= len {
                return Some(body[..len].to_string());
            }
        }
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    Some(text.split_once("\r\n\r\n")?.1.to_string())
}

/// Parses "DevTools listening on ws://127.0.0.1:PORT/devtools/browser/…".
pub fn parse_devtools_port(line: &str) -> Option<u16> {
    let rest = line.split("ws://").nth(1)?;
    let hostport = rest.split('/').next()?;
    hostport.rsplit(':').next()?.parse().ok()
}

struct BrowserProc {
    child: Child,
    profile: PathBuf,
}

impl Drop for BrowserProc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

fn launch(exe: &std::path::Path, w: u32, h: u32) -> Result<(BrowserProc, u16), String> {
    let profile = std::env::temp_dir().join(format!(
        "astrostream-browser-{}-{}",
        std::process::id(),
        astro_core::model::new_id()
    ));
    let mut cmd = crate::ffmpeg::command(exe);
    // The sandbox stays on for users; CI runners whose kernel blocks it
    // can opt out explicitly.
    if std::env::var_os("ASTRO_BROWSER_NO_SANDBOX").is_some() {
        cmd.arg("--no-sandbox");
    }
    let mut child = cmd
        .args([
            "--headless=new".to_string(),
            "--remote-debugging-port=0".to_string(),
            format!("--user-data-dir={}", profile.display()),
            format!("--window-size={w},{h}"),
            "--hide-scrollbars".into(),
            "--mute-audio".into(),
            "--no-first-run".into(),
            "--no-default-browser-check".into(),
            "--disable-extensions".into(),
            "--disable-background-networking".into(),
            "--disable-sync".into(),
            "--disable-features=Translate,MediaRouter".into(),
            "--force-device-scale-factor=1".into(),
            "--autoplay-policy=no-user-gesture-required".into(),
            "about:blank".into(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stderr = child.stderr.take().ok_or("no stderr")?;
    let (tx, rx) = crossbeam_channel::bounded(1);
    let tail = std::sync::Arc::new(Mutex::new(String::new()));
    let tail2 = tail.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(port) = parse_devtools_port(&line) {
                let _ = tx.try_send(port);
            } else if !line.contains("dbus") {
                *tail2.lock() = line.chars().take(200).collect();
            }
        }
    });
    let proc = BrowserProc { child, profile };
    let port = rx
        .recv_timeout(Duration::from_secs(15))
        .map_err(|_| format!("browser did not start ({}): {}", exe.display(), tail.lock()))?;
    Ok((proc, port))
}

fn page_ws_url(port: u16) -> Option<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Some(body) = http_get(port, "/json/list") {
            if let Ok(Value::Array(list)) = serde_json::from_str::<Value>(&body) {
                if let Some(url) = list
                    .iter()
                    .find(|t| t["type"] == "page")
                    .and_then(|t| t["webSocketDebuggerUrl"].as_str())
                {
                    return Some(url.to_string());
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

type Ws = tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>;

fn send(ws: &mut Ws, id: &mut u64, method: &str, params: Value) -> Result<(), String> {
    *id += 1;
    let msg = json!({ "id": *id, "method": method, "params": params }).to_string();
    ws.send(tungstenite::Message::text(msg))
        .map_err(|e| e.to_string())
}

fn run_session(
    url: &str,
    w: u32,
    h: u32,
    slot: &SourceSlot,
    stop: &AtomicBool,
    status: &Mutex<String>,
) -> Result<(), String> {
    let exe = find_browser()
        .ok_or("no Chromium-based browser found (Edge, Chrome, Chromium or Brave)")?;
    let (_proc, port) = launch(&exe, w, h)?;
    let ws_url = page_ws_url(port).ok_or("no page target")?;
    let (mut ws, _) = tungstenite::connect(ws_url.as_str()).map_err(|e| e.to_string())?;
    if let tungstenite::stream::MaybeTlsStream::Plain(s) = ws.get_mut() {
        let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
    }
    let mut id = 0u64;
    send(
        &mut ws,
        &mut id,
        "Emulation.setDefaultBackgroundColorOverride",
        json!({"color": {"r": 0, "g": 0, "b": 0, "a": 0}}),
    )?;
    send(
        &mut ws,
        &mut id,
        "Emulation.setDeviceMetricsOverride",
        json!({"width": w, "height": h, "deviceScaleFactor": 1, "mobile": false}),
    )?;
    send(&mut ws, &mut id, "Page.enable", json!({}))?;
    send(&mut ws, &mut id, "Page.navigate", json!({ "url": url }))?;
    send(
        &mut ws,
        &mut id,
        "Page.startScreencast",
        json!({"format": "png", "maxWidth": w, "maxHeight": h, "everyNthFrame": 1}),
    )?;
    status.lock().clear();
    while !stop.load(Ordering::SeqCst) {
        let msg = match ws.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(e) => return Err(e.to_string()),
        };
        let Ok(text) = msg.to_text() else { continue };
        let Ok(v) = serde_json::from_str::<Value>(text) else {
            continue;
        };
        if v["method"] == "Page.screencastFrame" {
            let session = v["params"]["sessionId"].clone();
            send(
                &mut ws,
                &mut id,
                "Page.screencastFrameAck",
                json!({ "sessionId": session }),
            )?;
            if let Some(data) = v["params"]["data"].as_str() {
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let img = img.to_rgba8();
                        let (iw, ih) = img.dimensions();
                        slot.publish(Frame::rgba(iw, ih, img.into_raw()));
                    }
                }
            }
        }
    }
    let _ = ws.close(None);
    Ok(())
}

pub fn browser_worker(
    url: String,
    w: u32,
    h: u32,
    slot: Arc<SourceSlot>,
    status: Arc<Mutex<String>>,
    _fps: u32,
) -> Runtime {
    let (w, h) = (w.clamp(64, 3840), h.clamp(64, 2160));
    Runtime::Worker(Worker::spawn("browser", move |stop, _| {
        // Transparent placeholder so the item has a size immediately.
        slot.publish(Frame::solid(w, h, [0, 0, 0, 0]));
        while !stop.load(Ordering::SeqCst) {
            if let Err(e) = run_session(&url, w, h, &slot, &stop, &status) {
                log::warn!("browser source: {e}");
                *status.lock() = e;
            }
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end && !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devtools_port() {
        assert_eq!(
            parse_devtools_port(
                "DevTools listening on ws://127.0.0.1:41235/devtools/browser/abc-123"
            ),
            Some(41235)
        );
        assert_eq!(parse_devtools_port("something else"), None);
    }

    /// Renders a real page when a browser is installed (skipped otherwise).
    #[test]
    fn renders_a_transparent_page() {
        if find_browser().is_none() {
            eprintln!("no Chromium-based browser installed; skipping live browser test");
            return;
        }
        let dir = std::env::temp_dir().join(format!("astro-page-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = dir.join("p.html");
        std::fs::write(
            &page,
            "<html><body style='margin:0;background:transparent'><div style='width:50px;height:40px;background:#ff1493'></div></body></html>",
        )
        .unwrap();
        let slot = Arc::new(SourceSlot::default());
        let status = Arc::new(Mutex::new(String::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (s2, st2, stop2) = (slot.clone(), status.clone(), stop.clone());
        let url = format!("file://{}", page.display());
        let t = std::thread::spawn(move || run_session(&url, 200, 100, &s2, &stop2, &st2));
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut ok = false;
        while Instant::now() < deadline {
            if let Some(f) = slot.latest() {
                if f.w == 200 && f.data.len() == 200 * 100 * 4 {
                    let px = |x: usize, y: usize| {
                        f.data[(y * 200 + x) * 4..(y * 200 + x) * 4 + 4].to_vec()
                    };
                    if px(10, 10)[0] > 200 && px(10, 10)[3] == 255 {
                        assert_eq!(px(150, 80)[3], 0, "background must be transparent");
                        ok = true;
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        stop.store(true, Ordering::SeqCst);
        let r = t.join();
        std::fs::remove_dir_all(&dir).ok();
        assert!(ok, "no frame rendered: {} {:?}", status.lock(), r.ok());
    }
}
