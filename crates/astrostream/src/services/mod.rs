//! Background services that talk to the app through commands and events:
//! global hotkeys, the local control API + quick panel, plugins and the
//! Twitch chat reader (chat panel + alerts) and the AI assistant.

#[cfg(test)]
mod tests {
    #[test]
    fn splits_channels() {
        assert_eq!(
            super::twitch_channels("Astro, #luna nova,astro"),
            vec!["astro", "luna", "nova"]
        );
        assert!(super::twitch_channels("  ").is_empty());
    }
}

pub mod ai;
pub mod bundled;
pub mod control;
pub mod hotkeys;
pub mod plugins;
pub mod twitch;

use astro_core::chat::{ChatLine, ChatLog};
use astro_core::control::{Command, Event, Reply, StateSnapshot};
use astro_core::settings::{Profile, Store};
use crossbeam_channel::{unbounded, Receiver, Sender};
use eframe::egui;
use parking_lot::Mutex;
use std::sync::Arc;

pub type Request = (Command, Option<Sender<Reply>>);

pub struct Services {
    tx: Sender<Request>,
    rx: Receiver<Request>,
    events_tx: Sender<Event>,
    events_rx: Receiver<Event>,
    state: Arc<Mutex<StateSnapshot>>,
    ctx: egui::Context,
    store: Store,
    hotkeys: hotkeys::Hotkeys,
    control: Option<control::ControlServer>,
    control_error: Option<String>,
    plugins: plugins::PluginHost,
    twitch: Vec<twitch::TwitchReader>,
    applied: Option<Profile>,
    chat_tx: Sender<ChatLine>,
    chat_rx: Receiver<ChatLine>,
    /// Unified chat feed (all platforms, alerts, assistant).
    pub chat: ChatLog,
    pub ai_busy: usize,
}

impl Services {
    pub fn start(profile: &Profile, store: &Store, ctx: egui::Context) -> Self {
        let (tx, rx) = unbounded();
        let (events_tx, events_rx) = unbounded();
        let (chat_tx, chat_rx) = unbounded();
        let hotkeys = hotkeys::Hotkeys::new(tx.clone(), ctx.clone());
        bundled::install(&store.plugins_dir());
        let mut s = Self {
            tx,
            rx,
            events_tx,
            events_rx,
            state: Arc::new(Mutex::new(StateSnapshot::default())),
            ctx,
            store: store.clone(),
            hotkeys,
            control: None,
            control_error: None,
            plugins: plugins::PluginHost::default(),
            twitch: Vec::new(),
            applied: None,
            chat_tx,
            chat_rx,
            chat: ChatLog::default(),
            ai_busy: 0,
        };
        s.reconfigure(profile);
        s
    }

    /// Applies the parts of the profile the services care about.
    pub fn reconfigure(&mut self, p: &Profile) {
        let prev = self.applied.clone();
        let changed =
            |f: &dyn Fn(&Profile) -> String| prev.as_ref().is_none_or(|old| f(old) != f(p));
        if changed(&|x| serde_json::to_string(&x.hotkeys).unwrap_or_default()) {
            self.hotkeys.apply(&p.hotkeys);
        }
        if changed(&|x| serde_json::to_string(&x.control).unwrap_or_default()) {
            self.control = None;
            self.control_error = None;
            if p.control.enabled && !p.control.token.is_empty() {
                match control::ControlServer::start(
                    p.control.port,
                    p.control.allow_lan,
                    p.control.token.clone(),
                    self.tx.clone(),
                    self.state.clone(),
                ) {
                    Ok(c) => {
                        log::info!("quick panel on port {}", c.port);
                        self.control = Some(c);
                    }
                    Err(e) => {
                        log::warn!("control server: {e}");
                        self.control_error = Some(e);
                    }
                }
            }
        }
        // Plugins: re-scan every time (cheap) so the reload button works.
        self.plugins.apply(
            &self.store.plugins_dir(),
            &p.plugins,
            self.tx.clone(),
            self.ctx.clone(),
        );
        // Several Twitch channels at once (comma separated), e.g. for collabs.
        let wanted = twitch_channels(&p.alerts.twitch_channel);
        let current: Vec<String> = self.twitch.iter().map(|t| t.channel.clone()).collect();
        if wanted != current {
            self.twitch = wanted
                .iter()
                .map(|c| {
                    twitch::TwitchReader::start(
                        c,
                        self.tx.clone(),
                        self.events_tx.clone(),
                        self.chat_tx.clone(),
                    )
                })
                .collect();
            if !wanted.is_empty() {
                self.chat
                    .push(ChatLine::system(format!("Twitch: #{}", wanted.join(", #"))));
            }
        }
        self.applied = Some(p.clone());
    }

    /// A sender other parts of the app use to add lines to the chat feed.
    pub fn chat_sender(&self) -> Sender<ChatLine> {
        self.chat_tx.clone()
    }

    /// Commands received since the last frame.
    pub fn poll(&mut self) -> Vec<Request> {
        for line in self.chat_rx.try_iter().collect::<Vec<_>>() {
            if line.platform == "ai" {
                self.ai_busy = self.ai_busy.saturating_sub(1);
            }
            self.chat.push(line);
        }
        for e in self.events_rx.try_iter().collect::<Vec<_>>() {
            self.plugins.broadcast(&e);
        }
        self.rx.try_iter().collect()
    }

    pub fn emit(&mut self, e: Event) {
        self.plugins.broadcast(&e);
        self.ctx.request_repaint();
    }

    pub fn publish_state(&mut self, s: StateSnapshot) {
        *self.state.lock() = s;
    }

    pub fn actions(&self) -> Vec<(String, String, String)> {
        self.plugins.actions()
    }

    pub fn run_action(&mut self, action: &str) -> bool {
        let ok = self.plugins.run_action(action);
        if ok {
            self.plugins.broadcast(&Event::ActionTriggered {
                action: action.to_string(),
            });
        }
        ok
    }

    pub fn plugin_list(&self) -> Vec<plugins::PluginInfo> {
        self.plugins.list()
    }

    pub fn panel_url(&self) -> Option<String> {
        self.control.as_ref().map(|c| c.url())
    }

    pub fn twitch_status(&self) -> String {
        self.twitch
            .iter()
            .map(|t| t.status.lock().clone())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    pub fn shutdown(&mut self) {
        self.plugins.shutdown();
        self.control = None;
        self.twitch.clear();
    }
}

/// Splits "a, #b c" into ["a", "b", "c"] (lower-case, unique, max 5).
pub fn twitch_channels(s: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for c in s.split(|c: char| c == ',' || c.is_whitespace()) {
        let c = c.trim().trim_start_matches('#').to_ascii_lowercase();
        if !c.is_empty() && !v.contains(&c) && v.len() < 5 {
            v.push(c);
        }
    }
    v
}

/// Opens a URL or folder with the system handler.
pub fn open_url(target: &str) {
    #[cfg(windows)]
    let r = crate::ffmpeg::command(std::path::Path::new("explorer"))
        .arg(target)
        .spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(target).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(target).spawn();
    if let Err(e) = r {
        log::warn!("open {target}: {e}");
    }
}
