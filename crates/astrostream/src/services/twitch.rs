//! Reads a public Twitch chat anonymously and turns subs, gifts, raids and
//! bits into native alerts. No account, no token, no third-party website.

use super::Request;
use astro_core::alerts::{parse_twitch_irc, twitch_irc_login, IrcEvent};
use astro_core::chat::{ChatKind, ChatLine};
use astro_core::control::{Command, Event};
use crossbeam_channel::Sender;
use parking_lot::Mutex;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub struct TwitchReader {
    stop: Arc<AtomicBool>,
    pub channel: String,
    pub status: Arc<Mutex<String>>,
}

impl TwitchReader {
    pub fn start(
        channel: &str,
        tx: Sender<Request>,
        events: Sender<Event>,
        chat: Sender<ChatLine>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new("…".to_string()));
        let channel = channel.trim().trim_start_matches('#').to_ascii_lowercase();
        {
            let (stop, status, ch) = (stop.clone(), status.clone(), channel.clone());
            std::thread::Builder::new()
                .name("twitch-chat".into())
                .spawn(move || {
                    let mut attempt = 0u64;
                    while !stop.load(Ordering::SeqCst) {
                        *status.lock() = format!("connecting to #{ch}…");
                        match run(&ch, &tx, &events, &chat, &stop, &status) {
                            Ok(()) => attempt = 0,
                            Err(e) => {
                                attempt += 1;
                                *status.lock() = format!("offline: {e}");
                            }
                        }
                        let wait = Duration::from_secs((2 * attempt).clamp(2, 30));
                        let end = std::time::Instant::now() + wait;
                        while std::time::Instant::now() < end && !stop.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(200));
                        }
                    }
                })
                .ok();
        }
        Self {
            stop,
            channel,
            status,
        }
    }
}

impl Drop for TwitchReader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn run(
    ch: &str,
    tx: &Sender<Request>,
    events: &Sender<Event>,
    chat: &Sender<ChatLine>,
    stop: &AtomicBool,
    status: &Mutex<String>,
) -> std::io::Result<()> {
    // ASTRO_TWITCH_IRC=host:port points at another server (testing).
    let addr =
        std::env::var("ASTRO_TWITCH_IRC").unwrap_or_else(|_| "irc.chat.twitch.tv:6667".into());
    let mut sock = TcpStream::connect(addr.as_str())?;
    sock.set_read_timeout(Some(Duration::from_secs(1)))?;
    for l in twitch_irc_login(ch) {
        sock.write_all(format!("{l}\r\n").as_bytes())?;
    }
    let mut reader = BufReader::new(sock.try_clone()?);
    let mut line = String::new();
    let mut idle = 0;
    while !stop.load(Ordering::SeqCst) {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return Err(std::io::Error::other("closed")),
            Ok(_) => {
                idle = 0;
                if line.contains(" 366 ") {
                    *status.lock() = format!("connected to #{ch}");
                }
                match parse_twitch_irc(&line) {
                    IrcEvent::Ping(p) => sock.write_all(format!("PONG {p}\r\n").as_bytes())?,
                    IrcEvent::Alert(a) => {
                        let _ = tx.send((
                            Command::ShowAlert {
                                kind: a.kind,
                                user: a.user,
                                amount: a.amount,
                                message: a.message,
                            },
                            None,
                        ));
                    }
                    IrcEvent::Chat {
                        user,
                        text,
                        color,
                        badges,
                    } => {
                        let _ = chat.try_send(ChatLine {
                            kind: ChatKind::Message,
                            platform: "twitch".into(),
                            channel: ch.to_string(),
                            user: user.clone(),
                            color,
                            badges,
                            text: text.clone(),
                            at_ms: astro_core::chat::now_ms(),
                        });
                        let _ = events.try_send(Event::ChatMessage {
                            user,
                            text,
                            platform: "twitch".into(),
                            channel: ch.to_string(),
                        });
                    }
                    IrcEvent::Other => {}
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                idle += 1;
                if idle == 240 {
                    sock.write_all(b"PING :astrostream\r\n")?;
                } else if idle > 300 {
                    return Err(std::io::Error::other("timeout"));
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
