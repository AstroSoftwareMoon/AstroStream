//! Out-of-process plugin host. See `astro_core::plugin` for the protocol.

use super::Request;
use astro_core::control::{Event, API_VERSION};
use astro_core::plugin::{decode_plugin, encode_host, HostMessage, Manifest, PluginMessage};
use crossbeam_channel::{bounded, unbounded, Sender};
use parking_lot::Mutex;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub running: bool,
    pub error: Option<String>,
}

struct Running {
    manifest: Manifest,
    tx: Sender<HostMessage>,
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    actions: Arc<Mutex<Vec<(String, String)>>>,
    error: Arc<Mutex<Option<String>>>,
    alive: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct PluginHost {
    running: Vec<Running>,
    found: Vec<(PathBuf, Result<Manifest, String>)>,
}

/// Lists plugin folders (each with a `plugin.json`).
pub fn scan(dir: &Path) -> Vec<(PathBuf, Result<Manifest, String>)> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut entries: Vec<_> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    entries.sort();
    for p in entries {
        let mf = p.join("plugin.json");
        if mf.is_file() {
            let m = std::fs::read_to_string(&mf)
                .map_err(|e| e.to_string())
                .and_then(|t| Manifest::parse(&t));
            out.push((p, m));
        }
    }
    out
}

impl PluginHost {
    /// Starts enabled plugins, stops disabled ones.
    pub fn apply(
        &mut self,
        dir: &Path,
        enabled: &[String],
        requests: Sender<Request>,
        ctx: eframe::egui::Context,
    ) {
        self.found = scan(dir);
        // Stop everything not enabled anymore (or removed).
        let keep: Vec<String> = self
            .found
            .iter()
            .filter_map(|(_, m)| m.as_ref().ok())
            .filter(|m| enabled.contains(&m.id))
            .map(|m| m.id.clone())
            .collect();
        let (stay, gone): (Vec<_>, Vec<_>) = self
            .running
            .drain(..)
            .partition(|r| keep.contains(&r.manifest.id));
        for r in gone {
            shutdown(r);
        }
        self.running = stay;
        for (path, m) in self.found.clone() {
            let Ok(m) = m else { continue };
            if !keep.contains(&m.id) || self.running.iter().any(|r| r.manifest.id == m.id) {
                continue;
            }
            self.running
                .push(start(path, m, requests.clone(), ctx.clone()));
        }
    }

    pub fn broadcast(&self, e: &Event) {
        for r in &self.running {
            let _ = r.tx.try_send(HostMessage::Event { event: e.clone() });
        }
    }

    /// (plugin, action id, label)
    pub fn actions(&self) -> Vec<(String, String, String)> {
        self.running
            .iter()
            .flat_map(|r| {
                r.actions
                    .lock()
                    .iter()
                    .map(|(a, l)| {
                        (
                            r.manifest.id.clone(),
                            format!("{}:{a}", r.manifest.id),
                            l.clone(),
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    pub fn run_action(&self, full: &str) -> bool {
        let Some((plugin, action)) = full.split_once(':') else {
            return false;
        };
        match self.running.iter().find(|r| r.manifest.id == plugin) {
            Some(r) if r.actions.lock().iter().any(|(a, _)| a == action) => {
                let _ = r.tx.try_send(HostMessage::Action {
                    action: action.to_string(),
                });
                true
            }
            _ => false,
        }
    }

    pub fn list(&self) -> Vec<PluginInfo> {
        self.found
            .iter()
            .map(|(path, m)| match m {
                Ok(m) => {
                    let r = self.running.iter().find(|r| r.manifest.id == m.id);
                    PluginInfo {
                        id: m.id.clone(),
                        name: m.name.clone(),
                        version: m.version.clone(),
                        description: m.description.clone(),
                        running: r.is_some_and(|r| r.alive.load(Ordering::SeqCst)),
                        error: r.and_then(|r| r.error.lock().clone()),
                    }
                }
                Err(e) => PluginInfo {
                    id: path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    name: path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    version: String::new(),
                    description: String::new(),
                    running: false,
                    error: Some(e.clone()),
                },
            })
            .collect()
    }

    pub fn shutdown(&mut self) {
        for r in self.running.drain(..) {
            shutdown(r);
        }
    }
}

fn shutdown(r: Running) {
    let _ = r.tx.try_send(HostMessage::Shutdown);
    r.stop.store(true, Ordering::SeqCst);
    let child = r.child.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        if let Some(mut c) = child.lock().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    });
}

fn start(
    dir: PathBuf,
    m: Manifest,
    requests: Sender<Request>,
    ctx: eframe::egui::Context,
) -> Running {
    let (tx, rx) = bounded::<HostMessage>(256);
    let stop = Arc::new(AtomicBool::new(false));
    let child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
    let actions: Arc<Mutex<Vec<(String, String)>>> = Default::default();
    let error: Arc<Mutex<Option<String>>> = Default::default();
    let alive = Arc::new(AtomicBool::new(false));
    let r = Running {
        manifest: m.clone(),
        tx: tx.clone(),
        stop: stop.clone(),
        child: child.clone(),
        actions: actions.clone(),
        error: error.clone(),
        alive: alive.clone(),
    };
    std::thread::Builder::new()
        .name(format!("plugin-{}", m.id))
        .spawn(move || {
            let mut crashes = 0;
            while !stop.load(Ordering::SeqCst) && crashes < 4 {
                // "python3" isn't a command on most Windows installs.
                let programs: Vec<&str> = if m.command[0] == "python3" && cfg!(windows) {
                    vec!["python", "py", "python3"]
                } else {
                    vec![m.command[0].as_str()]
                };
                let spawned = programs.iter().find_map(|prog| {
                    let mut cmd = crate::ffmpeg::command(Path::new(prog));
                    cmd.args(&m.command[1..])
                        .current_dir(&dir)
                        .env("ASTROSTREAM_API", API_VERSION.to_string())
                        .env("PYTHONUNBUFFERED", "1")
                        .env("PYTHONIOENCODING", "utf-8")
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped());
                    cmd.spawn().ok()
                });
                let mut c = match spawned.ok_or_else(|| "not found".to_string()) {
                    Ok(c) => c,
                    Err(e) => {
                        *error.lock() = Some(format!("{}: {e}", m.command[0]));
                        return;
                    }
                };
                alive.store(true, Ordering::SeqCst);
                error.lock().take();
                let mut stdin = c.stdin.take().expect("stdin");
                let stdout = c.stdout.take().expect("stdout");
                let stderr = c.stderr.take().expect("stderr");
                *child.lock() = Some(c);
                let id = m.id.clone();
                std::thread::spawn(move || {
                    for l in BufReader::new(stderr).lines().map_while(Result::ok) {
                        log::info!("[plugin {id}] {l}");
                    }
                });
                // Writer: host → plugin.
                let (wtx, wrx) = unbounded::<String>();
                let hello = HostMessage::Hello {
                    api: API_VERSION,
                    app_version: astro_core::VERSION.into(),
                    language: astro_core::i18n::lang().code().into(),
                };
                let _ = wtx.send(encode_host(&hello));
                let writer = std::thread::spawn(move || {
                    for line in wrx {
                        if stdin
                            .write_all(line.as_bytes())
                            .and_then(|_| stdin.flush())
                            .is_err()
                        {
                            break;
                        }
                    }
                });
                // Forward queued host messages to the writer.
                let fwd_stop = Arc::new(AtomicBool::new(false));
                {
                    let (rx, wtx, fwd_stop) = (rx.clone(), wtx.clone(), fwd_stop.clone());
                    std::thread::spawn(move || {
                        while !fwd_stop.load(Ordering::SeqCst) {
                            if let Ok(msg) = rx.recv_timeout(Duration::from_millis(200)) {
                                if wtx.send(encode_host(&msg)).is_err() {
                                    break;
                                }
                            }
                        }
                    });
                }
                // Reader: plugin → host.
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    match decode_plugin(&line) {
                        Some(PluginMessage::Request { id, command }) => {
                            let (rtx, rrx) = bounded(1);
                            let _ = requests.send((command, Some(rtx)));
                            ctx.request_repaint();
                            let wtx = wtx.clone();
                            std::thread::spawn(move || {
                                let reply = rrx
                                    .recv_timeout(Duration::from_secs(5))
                                    .unwrap_or_else(|_| astro_core::control::Reply::err("timeout"));
                                let _ = wtx.send(encode_host(&HostMessage::Response { id, reply }));
                            });
                        }
                        Some(PluginMessage::RegisterAction { action, label }) => {
                            let mut a = actions.lock();
                            a.retain(|(x, _)| *x != action);
                            a.push((action, label));
                        }
                        Some(PluginMessage::Log { message }) => {
                            log::info!("[plugin {}] {message}", m.id)
                        }
                        Some(PluginMessage::Unknown) | None => {}
                    }
                }
                fwd_stop.store(true, Ordering::SeqCst);
                drop(wtx);
                let _ = writer.join();
                alive.store(false, Ordering::SeqCst);
                if let Some(mut c) = child.lock().take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                crashes += 1;
                *error.lock() = Some(format!("exited, restarting ({crashes}/3)"));
                std::thread::sleep(Duration::from_secs(2 * crashes));
            }
            if crashes >= 4 {
                *error.lock() = Some("stopped after repeated crashes".into());
            }
        })
        .ok();
    r
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn runs_a_shell_plugin_end_to_end() {
        let dir = std::env::temp_dir().join(format!("astro-plugins-{}", std::process::id()));
        let p = dir.join("echo");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(
            p.join("plugin.json"),
            r#"{"id":"echo","name":"Echo","version":"1.0","command":["sh","main.sh"]}"#,
        )
        .unwrap();
        // Registers an action, then asks the host to switch scene once.
        std::fs::write(
            p.join("main.sh"),
            "read hello\necho '{\"type\":\"register_action\",\"action\":\"wave\",\"label\":\"Wave\"}'\necho '{\"type\":\"request\",\"id\":1,\"command\":{\"cmd\":\"switch_scene\",\"scene\":\"Game\"}}'\nread reply\necho \"$reply\" > reply.txt\nsleep 5\n",
        )
        .unwrap();
        let (tx, rx) = crossbeam_channel::unbounded::<Request>();
        let mut host = PluginHost::default();
        host.apply(
            &dir,
            &["echo".to_string()],
            tx,
            eframe::egui::Context::default(),
        );
        let (cmd, reply) = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("plugin request");
        assert_eq!(
            cmd,
            astro_core::control::Command::SwitchScene {
                scene: "Game".into()
            }
        );
        reply
            .unwrap()
            .send(astro_core::control::Reply::ok())
            .unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let written = std::fs::read_to_string(p.join("reply.txt")).unwrap();
        assert!(
            written.contains("\"type\":\"response\"") && written.contains("\"ok\":true"),
            "{written}"
        );
        assert_eq!(
            host.actions(),
            vec![("echo".into(), "echo:wave".into(), "Wave".into())]
        );
        assert!(host.run_action("echo:wave"));
        assert!(host.list()[0].running);
        host.shutdown();
        std::fs::remove_dir_all(&dir).ok();
    }
}
