//! Native alerts: event types, a display queue, and a parser for Twitch chat
//! (IRC) notices so subs, resubs, gifts, raids and cheers can be shown
//! **without an account, a token, or any third-party alert website**. The
//! anonymous `justinfan` login can read any public channel.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    Follow,
    Subscribe,
    Resubscribe,
    GiftSub,
    Raid,
    Cheer,
    Donation,
    Custom,
}

impl AlertKind {
    /// Translation key of the kind's name.
    pub fn key(self) -> &'static str {
        match self {
            AlertKind::Follow => "alert_follow",
            AlertKind::Subscribe => "alert_subscribe",
            AlertKind::Resubscribe => "alert_resubscribe",
            AlertKind::GiftSub => "alert_gift_sub",
            AlertKind::Raid => "alert_raid",
            AlertKind::Cheer => "alert_cheer",
            AlertKind::Donation => "alert_donation",
            AlertKind::Custom => "alert_custom",
        }
    }

    pub const ALL: [AlertKind; 8] = [
        AlertKind::Follow,
        AlertKind::Subscribe,
        AlertKind::Resubscribe,
        AlertKind::GiftSub,
        AlertKind::Raid,
        AlertKind::Cheer,
        AlertKind::Donation,
        AlertKind::Custom,
    ];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlertEvent {
    pub kind: AlertKind,
    pub user: String,
    #[serde(default)]
    pub amount: Option<u32>,
    #[serde(default)]
    pub message: Option<String>,
    /// Pre-rendered headline (from a user template); None = default text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headline: Option<String>,
}

/// Fills `{user}`, `{amount}` and `{message}` in a template.
pub fn apply_template(t: &str, e: &AlertEvent) -> String {
    t.replace("{user}", &e.user)
        .replace("{amount}", &e.amount.unwrap_or(1).to_string())
        .replace("{message}", e.message.as_deref().unwrap_or(""))
}

impl AlertEvent {
    pub fn new(
        kind: AlertKind,
        user: impl Into<String>,
        amount: Option<u32>,
        message: Option<String>,
    ) -> Self {
        Self {
            kind,
            user: user.into(),
            amount,
            message,
            headline: None,
        }
    }

    /// Headline shown on stream, in the UI language.
    pub fn headline(&self, lang: crate::i18n::Lang) -> String {
        if let Some(h) = &self.headline {
            return h.clone();
        }
        use crate::i18n::Lang::*;
        let u = &self.user;
        let n = self.amount.unwrap_or(1);
        match (self.kind, lang) {
            (AlertKind::Follow, En) => format!("{u} is now following!"),
            (AlertKind::Follow, Es) => format!("¡{u} te sigue!"),
            (AlertKind::Subscribe, En) => format!("{u} just subscribed!"),
            (AlertKind::Subscribe, Es) => format!("¡{u} se ha suscrito!"),
            (AlertKind::Resubscribe, En) => format!("{u} resubscribed for {n} months!"),
            (AlertKind::Resubscribe, Es) => format!("¡{u} lleva {n} meses suscrito!"),
            (AlertKind::GiftSub, En) => format!("{u} gifted {n} subs!"),
            (AlertKind::GiftSub, Es) => format!("¡{u} ha regalado {n} subs!"),
            (AlertKind::Raid, En) => format!("{u} is raiding with {n} viewers!"),
            (AlertKind::Raid, Es) => format!("¡{u} llega en raid con {n} espectadores!"),
            (AlertKind::Cheer, En) => format!("{u} cheered {n} bits!"),
            (AlertKind::Cheer, Es) => format!("¡{u} ha enviado {n} bits!"),
            (AlertKind::Donation, En) => format!("{u} donated {n}!"),
            (AlertKind::Donation, Es) => format!("¡{u} ha donado {n}!"),
            (AlertKind::Custom, _) => u.clone(),
        }
    }
}

/// FIFO of alerts; one is shown at a time for its duration.
#[derive(Default)]
pub struct AlertQueue {
    pending: VecDeque<AlertEvent>,
    current: Option<(AlertEvent, f64)>,
}

/// How long the enter/exit animation lasts, in ms.
pub const ALERT_ANIM_MS: f64 = 450.0;

impl AlertQueue {
    pub fn push(&mut self, e: AlertEvent) {
        // Avoid floods: keep at most 50 waiting alerts.
        if self.pending.len() < 50 {
            self.pending.push_back(e);
        }
    }

    pub fn len(&self) -> usize {
        self.pending.len() + usize::from(self.current.is_some())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Advances time; returns the alert on screen and its visibility (0..1,
    /// for fade/slide animation).
    pub fn tick(&mut self, now_ms: f64, duration_ms: u32) -> Option<(&AlertEvent, f32)> {
        let d = duration_ms.max(1000) as f64;
        if let Some((_, start)) = &self.current {
            if now_ms - start >= d {
                self.current = None;
            }
        }
        if self.current.is_none() {
            if let Some(next) = self.pending.pop_front() {
                self.current = Some((next, now_ms));
            }
        }
        let (e, start) = self.current.as_ref()?;
        let t = now_ms - start;
        let vis = if t < ALERT_ANIM_MS {
            t / ALERT_ANIM_MS
        } else if t > d - ALERT_ANIM_MS {
            (d - t) / ALERT_ANIM_MS
        } else {
            1.0
        };
        Some((e, vis.clamp(0.0, 1.0) as f32))
    }
}

/// What a line from Twitch IRC means for us.
#[derive(Debug, Clone, PartialEq)]
pub enum IrcEvent {
    Alert(AlertEvent),
    Chat {
        user: String,
        text: String,
        color: Option<[u8; 3]>,
        badges: Vec<String>,
    },
    Ping(String),
    Other,
}

/// Unescapes IRCv3 tag values.
fn unescape_tag(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('s') => out.push(' '),
                Some(':') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some('r') => out.push('\r'),
                Some('n') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Parses one raw IRC line from `irc.chat.twitch.tv`.
pub fn parse_twitch_irc(line: &str) -> IrcEvent {
    let line = line.trim_end_matches(['\r', '\n']);
    if let Some(p) = line.strip_prefix("PING ") {
        return IrcEvent::Ping(p.to_string());
    }
    let mut rest = line;
    let mut tags = std::collections::HashMap::new();
    if let Some(r) = rest.strip_prefix('@') {
        let (t, after) = r.split_once(' ').unwrap_or((r, ""));
        for kv in t.split(';') {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            tags.insert(k.to_string(), unescape_tag(v));
        }
        rest = after;
    }
    let mut prefix_user = String::new();
    if let Some(r) = rest.strip_prefix(':') {
        let (p, after) = r.split_once(' ').unwrap_or((r, ""));
        prefix_user = p.split('!').next().unwrap_or("").to_string();
        rest = after;
    }
    let (command, params) = rest.split_once(' ').unwrap_or((rest, ""));
    let trailing = params.split_once(" :").map(|(_, t)| t.to_string());
    let display = tags
        .get("display-name")
        .filter(|s| !s.is_empty())
        .cloned()
        .or_else(|| tags.get("login").cloned())
        .unwrap_or(prefix_user.clone());
    let num = |k: &str| tags.get(k).and_then(|v| v.parse::<u32>().ok());

    match command {
        "USERNOTICE" => {
            let msg_id = tags.get("msg-id").map(String::as_str).unwrap_or("");
            let (kind, amount) = match msg_id {
                "sub" => (AlertKind::Subscribe, None),
                "resub" => (AlertKind::Resubscribe, num("msg-param-cumulative-months")),
                "subgift" => (AlertKind::GiftSub, Some(1)),
                "submysterygift" => (AlertKind::GiftSub, num("msg-param-mass-gift-count")),
                "raid" => {
                    let user = tags
                        .get("msg-param-displayName")
                        .cloned()
                        .unwrap_or(display.clone());
                    return IrcEvent::Alert(AlertEvent {
                        kind: AlertKind::Raid,
                        user,
                        amount: num("msg-param-viewerCount"),
                        message: None,
                        headline: None,
                    });
                }
                _ => return IrcEvent::Other,
            };
            IrcEvent::Alert(AlertEvent {
                kind,
                user: display,
                amount,
                message: trailing,
                headline: None,
            })
        }
        "PRIVMSG" => {
            if let Some(bits) = num("bits") {
                return IrcEvent::Alert(AlertEvent {
                    kind: AlertKind::Cheer,
                    user: display,
                    amount: Some(bits),
                    message: trailing,
                    headline: None,
                });
            }
            IrcEvent::Chat {
                user: display,
                text: trailing.unwrap_or_default(),
                color: tags
                    .get("color")
                    .and_then(|c| crate::chat::parse_hex_color(c)),
                badges: tags
                    .get("badges")
                    .map(|b| {
                        b.split(',')
                            .filter_map(|x| {
                                let name = x.split('/').next()?;
                                Some(
                                    match name {
                                        "broadcaster" => "broadcaster",
                                        "moderator" => "mod",
                                        "vip" => "vip",
                                        "subscriber" | "founder" => "sub",
                                        _ => return None,
                                    }
                                    .to_string(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        }
        _ => IrcEvent::Other,
    }
}

/// Lines to send to join a channel anonymously (read-only).
pub fn twitch_irc_login(channel: &str) -> Vec<String> {
    let ch = channel.trim().trim_start_matches('#').to_ascii_lowercase();
    vec![
        "CAP REQ :twitch.tv/tags twitch.tv/commands".to_string(),
        "PASS SCHMOOPIIE".to_string(),
        "NICK justinfan48213".to_string(),
        format!("JOIN #{ch}"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;

    #[test]
    fn parses_sub_resub_gift_raid_cheer() {
        let sub = r"@badge-info=;display-name=Luna;login=luna;msg-id=sub;msg-param-cumulative-months=1 :tmi.twitch.tv USERNOTICE #astro";
        assert_eq!(
            parse_twitch_irc(sub),
            IrcEvent::Alert(AlertEvent {
                kind: AlertKind::Subscribe,
                user: "Luna".into(),
                amount: None,
                message: None,
                headline: None,
            })
        );
        let resub = r"@display-name=Sol;msg-id=resub;msg-param-cumulative-months=14 :tmi.twitch.tv USERNOTICE #astro :Great\sstream!";
        match parse_twitch_irc(resub) {
            IrcEvent::Alert(a) => {
                assert_eq!(a.kind, AlertKind::Resubscribe);
                assert_eq!(a.amount, Some(14));
                assert_eq!(a.message.as_deref(), Some(r"Great\sstream!"));
            }
            e => panic!("{e:?}"),
        }
        let gift = "@display-name=Nova;msg-id=submysterygift;msg-param-mass-gift-count=5 :tmi.twitch.tv USERNOTICE #astro";
        match parse_twitch_irc(gift) {
            IrcEvent::Alert(a) => assert_eq!((a.kind, a.amount), (AlertKind::GiftSub, Some(5))),
            e => panic!("{e:?}"),
        }
        let raid = r"@display-name=raider;msg-id=raid;msg-param-displayName=Big\sRaider;msg-param-viewerCount=321 :tmi.twitch.tv USERNOTICE #astro";
        match parse_twitch_irc(raid) {
            IrcEvent::Alert(a) => {
                assert_eq!(a.kind, AlertKind::Raid);
                assert_eq!(a.user, "Big Raider");
                assert_eq!(a.amount, Some(321));
            }
            e => panic!("{e:?}"),
        }
        let cheer = "@bits=100;display-name=Comet :comet!comet@comet.tmi.twitch.tv PRIVMSG #astro :cheer100 hi";
        match parse_twitch_irc(cheer) {
            IrcEvent::Alert(a) => assert_eq!((a.kind, a.amount), (AlertKind::Cheer, Some(100))),
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn chat_and_ping() {
        assert_eq!(parse_twitch_irc(":tmi.twitch.tv PING"), IrcEvent::Other);
        assert_eq!(
            parse_twitch_irc("PING :tmi.twitch.tv"),
            IrcEvent::Ping(":tmi.twitch.tv".into())
        );
        assert_eq!(
            parse_twitch_irc("@display-name=Ana :ana!ana@ana.tmi.twitch.tv PRIVMSG #astro :hola!"),
            IrcEvent::Chat {
                user: "Ana".into(),
                text: "hola!".into(),
                color: None,
                badges: vec![]
            }
        );
    }

    #[test]
    fn chat_colors_and_badges() {
        let l = "@badges=moderator/1,subscriber/12;color=#1E90FF;display-name=Mod :m!m@m.tmi.twitch.tv PRIVMSG #astro :hi";
        match parse_twitch_irc(l) {
            IrcEvent::Chat { color, badges, .. } => {
                assert_eq!(color, Some([0x1e, 0x90, 0xff]));
                assert_eq!(badges, vec!["mod", "sub"]);
            }
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn unescapes_tags() {
        assert_eq!(unescape_tag(r"a\sb\:c\\d"), r"a b;c\d");
    }

    #[test]
    fn queue_shows_one_at_a_time_with_animation() {
        let mut q = AlertQueue::default();
        for u in ["a", "b"] {
            q.push(AlertEvent {
                kind: AlertKind::Follow,
                user: u.into(),
                amount: None,
                message: None,
                headline: None,
            });
        }
        let (e, vis) = q.tick(0.0, 3000).unwrap();
        assert_eq!(e.user, "a");
        assert_eq!(vis, 0.0);
        assert_eq!(q.tick(1500.0, 3000).unwrap().1, 1.0);
        assert!(q.tick(2900.0, 3000).unwrap().1 < 0.5);
        assert_eq!(q.tick(3000.0, 3000).unwrap().0.user, "b");
        assert!(q.tick(6100.0, 3000).is_none());
        assert!(q.is_empty());
    }

    #[test]
    fn headlines_are_localised() {
        let e = AlertEvent {
            kind: AlertKind::Raid,
            user: "X".into(),
            amount: Some(10),
            message: None,
            headline: None,
        };
        assert!(e.headline(Lang::En).contains("raiding"));
        assert!(e.headline(Lang::Es).contains("raid"));
        assert!(e.headline(Lang::Es).contains("10"));
    }

    #[test]
    fn anonymous_login() {
        let l = twitch_irc_login("#AstroChannel");
        assert_eq!(l.last().unwrap(), "JOIN #astrochannel");
        assert!(l.iter().any(|x| x.starts_with("NICK justinfan")));
    }
}
