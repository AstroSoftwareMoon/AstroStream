//! Local control API and the quick-control web panel.
//!
//! * `GET  /?token=…`            quick panel (phone/tablet friendly)
//! * `GET  /api/state?token=…`   JSON [`StateSnapshot`]
//! * `POST /api/command?token=…` JSON [`Command`] → JSON [`Reply`]
//!
//! Listens on 127.0.0.1 only unless LAN access is enabled. Every request
//! must carry the token (query `token` or header `X-Astro-Token`), which also
//! protects against web pages trying to call localhost.

use super::Request;
use astro_core::control::{Command, Reply, StateSnapshot};
use crossbeam_channel::{bounded, Sender};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const PANEL: &str = include_str!("panel.html");

pub struct ControlServer {
    stop: Arc<AtomicBool>,
    pub port: u16,
    pub lan: bool,
    pub token: String,
}

/// Constant-time-ish comparison for the token.
fn token_ok(given: &str, token: &str) -> bool {
    given.len() == token.len()
        && given
            .bytes()
            .zip(token.bytes())
            .fold(0u8, |a, (x, y)| a | (x ^ y))
            == 0
}

fn query_param<'a>(url: &'a str, key: &str) -> Option<&'a str> {
    let q = url.split_once('?')?.1;
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then_some(v)
    })
}

/// Random token for the panel/API (std's RandomState is seeded from the OS RNG).
pub fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let alphabet = b"abcdefghijkmnpqrstuvwxyz23456789";
    (0..24u64)
        .map(|i| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(i);
            alphabet[(h.finish() % 32) as usize] as char
        })
        .collect()
}

impl ControlServer {
    pub fn start(
        port: u16,
        lan: bool,
        token: String,
        tx: Sender<Request>,
        state: Arc<Mutex<StateSnapshot>>,
    ) -> Result<Self, String> {
        let addr = if lan {
            format!("0.0.0.0:{port}")
        } else {
            format!("127.0.0.1:{port}")
        };
        let server = tiny_http::Server::http(&addr).map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        {
            let (stop, token) = (stop.clone(), token.clone());
            std::thread::Builder::new()
                .name("control-http".into())
                .spawn(move || {
                    while !stop.load(Ordering::SeqCst) {
                        let Ok(Some(mut req)) = server.recv_timeout(Duration::from_millis(300))
                        else {
                            continue;
                        };
                        let url = req.url().to_string();
                        let path = url.split('?').next().unwrap_or("/").to_string();
                        let given = query_param(&url, "token")
                            .map(str::to_string)
                            .or_else(|| {
                                req.headers()
                                    .iter()
                                    .find(|h| h.field.equiv("X-Astro-Token"))
                                    .map(|h| h.value.as_str().to_string())
                            })
                            .unwrap_or_default();
                        let json =
                            tiny_http::Header::from_bytes("Content-Type", "application/json")
                                .expect("header");
                        if !token_ok(&given, &token) {
                            let _ = req.respond(
                                tiny_http::Response::from_string(
                                    r#"{"ok":false,"error":"bad token"}"#,
                                )
                                .with_status_code(401)
                                .with_header(json),
                            );
                            continue;
                        }
                        match (req.method().as_str(), path.as_str()) {
                            ("GET", "/") => {
                                let html = tiny_http::Header::from_bytes(
                                    "Content-Type",
                                    "text/html; charset=utf-8",
                                )
                                .expect("header");
                                let _ = req.respond(
                                    tiny_http::Response::from_string(PANEL).with_header(html),
                                );
                            }
                            ("GET", "/api/state") => {
                                let body =
                                    serde_json::to_string(&*state.lock()).unwrap_or_default();
                                let _ = req.respond(
                                    tiny_http::Response::from_string(body).with_header(json),
                                );
                            }
                            ("POST", "/api/command") => {
                                let mut body = String::new();
                                let _ = req.as_reader().take_string(&mut body, 64 * 1024);
                                let reply = match serde_json::from_str::<Command>(&body) {
                                    Ok(cmd) => {
                                        let (rtx, rrx) = bounded(1);
                                        let _ = tx.send((cmd, Some(rtx)));
                                        rrx.recv_timeout(Duration::from_secs(3))
                                            .unwrap_or_else(|_| Reply::err("timeout"))
                                    }
                                    Err(e) => Reply::err(format!("bad command: {e}")),
                                };
                                let code = if reply.ok { 200 } else { 400 };
                                let body = serde_json::to_string(&reply).unwrap_or_default();
                                let _ = req.respond(
                                    tiny_http::Response::from_string(body)
                                        .with_status_code(code)
                                        .with_header(json),
                                );
                            }
                            _ => {
                                let _ = req.respond(
                                    tiny_http::Response::from_string("not found")
                                        .with_status_code(404),
                                );
                            }
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
        }
        Ok(Self {
            stop,
            port,
            lan,
            token,
        })
    }

    pub fn url(&self) -> String {
        let host = if self.lan {
            local_ip().unwrap_or_else(|| "127.0.0.1".into())
        } else {
            "127.0.0.1".into()
        };
        format!("http://{host}:{}/?token={}", self.port, self.token)
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Best-effort LAN address (no packets are sent: UDP connect only picks a route).
fn local_ip() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.0.1:9").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

trait TakeString {
    fn take_string(&mut self, out: &mut String, max: u64) -> std::io::Result<usize>;
}
impl<R: std::io::Read + ?Sized> TakeString for R {
    fn take_string(&mut self, out: &mut String, max: u64) -> std::io::Result<usize> {
        use std::io::Read;
        self.take(max).read_to_string(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens() {
        let a = new_token();
        assert_eq!(a.len(), 24);
        assert!(token_ok(&a, &a));
        assert!(!token_ok("x", &a));
        assert_eq!(
            query_param("/api/state?a=1&token=abc", "token"),
            Some("abc")
        );
        assert_eq!(query_param("/", "token"), None);
    }

    #[test]
    fn serves_state_and_commands_with_token() {
        let (tx, rx) = crossbeam_channel::unbounded::<Request>();
        let state = Arc::new(Mutex::new(StateSnapshot {
            program: "Main".into(),
            ..Default::default()
        }));
        let srv = ControlServer::start(47_455, false, "secret".into(), tx, state).unwrap();
        // Answer commands like the app would.
        std::thread::spawn(move || {
            while let Ok((cmd, reply)) = rx.recv() {
                if let Some(r) = reply {
                    let _ = r.send(if cmd == Command::ToggleRecording {
                        Reply::ok()
                    } else {
                        Reply::err("no")
                    });
                }
            }
        });
        let get = |path: &str| -> String {
            use std::io::{Read, Write};
            let mut s = std::net::TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
            write!(
                s,
                "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        assert!(get("/api/state").starts_with("HTTP/1.1 401"));
        let ok = get("/api/state?token=secret");
        assert!(ok.contains("\"program\":\"Main\""), "{ok}");
        assert!(get("/?token=secret").contains("<html"));
        use std::io::{Read, Write};
        let body = r#"{"cmd":"toggle_recording"}"#;
        let mut s = std::net::TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
        write!(
            s,
            "POST /api/command HTTP/1.1\r\nHost: x\r\nX-Astro-Token: secret\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        assert!(out.contains("\"ok\":true"));
    }
}
