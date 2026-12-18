//! Unified chat feed shown inside AstroStream: viewer messages from every
//! connected platform, alerts and the AI assistant's replies, in one list.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatKind {
    Message,
    Alert,
    Assistant,
    System,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatLine {
    pub kind: ChatKind,
    /// "twitch", "kick", "youtube", "astrostream"…
    pub platform: String,
    pub channel: String,
    pub user: String,
    /// Name colour chosen by the viewer, if the platform provides one.
    #[serde(default)]
    pub color: Option<[u8; 3]>,
    /// "broadcaster", "mod", "vip", "sub"
    #[serde(default)]
    pub badges: Vec<String>,
    pub text: String,
    /// Milliseconds since the Unix epoch.
    pub at_ms: u64,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl ChatLine {
    pub fn system(text: impl Into<String>) -> Self {
        Self {
            kind: ChatKind::System,
            platform: "astrostream".into(),
            channel: String::new(),
            user: String::new(),
            color: None,
            badges: Vec::new(),
            text: text.into(),
            at_ms: now_ms(),
        }
    }

    pub fn is_mod(&self) -> bool {
        self.badges.iter().any(|b| b == "mod" || b == "broadcaster")
    }

    /// Looks like a question for the streamer ("?" or a question word).
    pub fn is_question(&self) -> bool {
        self.kind == ChatKind::Message
            && (self.text.contains('?')
                || self.text.contains('¿')
                || [
                    "how ",
                    "what ",
                    "why ",
                    "when ",
                    "cómo ",
                    "qué ",
                    "por qué ",
                    "cuándo ",
                ]
                .iter()
                .any(|w| self.text.to_lowercase().starts_with(w)))
    }
}

/// Fixed-size history with a running counter so the UI can show unread
/// messages.
pub struct ChatLog {
    lines: VecDeque<ChatLine>,
    cap: usize,
    total: u64,
}

impl Default for ChatLog {
    fn default() -> Self {
        Self::with_capacity(500)
    }
}

impl ChatLog {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            lines: VecDeque::with_capacity(cap),
            cap: cap.max(1),
            total: 0,
        }
    }

    pub fn push(&mut self, line: ChatLine) {
        if self.lines.len() == self.cap {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
        self.total += 1;
    }

    /// Messages ever pushed (for unread counters).
    pub fn total(&self) -> u64 {
        self.total
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &ChatLine> {
        self.lines.iter()
    }

    /// The last `n` lines, oldest first.
    pub fn last(&self, n: usize) -> Vec<ChatLine> {
        self.lines
            .iter()
            .skip(self.lines.len().saturating_sub(n))
            .cloned()
            .collect()
    }

    /// Plain-text transcript of recent viewer messages (for the assistant).
    pub fn transcript(&self, n: usize) -> String {
        self.last(n)
            .iter()
            .filter(|l| matches!(l.kind, ChatKind::Message | ChatKind::Alert))
            .map(|l| match l.kind {
                ChatKind::Alert => format!("[alert] {}", l.text),
                _ => format!("{} ({}): {}", l.user, l.platform, l.text),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Parses a Twitch `color` tag (`#FF00AA`).
pub fn parse_hex_color(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// Stable, readable colour for users without one (hash of the name).
pub fn color_for(name: &str) -> [u8; 3] {
    const PALETTE: [[u8; 3]; 8] = [
        [255, 105, 180],
        [167, 139, 250],
        [56, 189, 248],
        [52, 211, 153],
        [251, 191, 36],
        [248, 113, 113],
        [244, 114, 182],
        [129, 140, 248],
    ];
    let h = name
        .bytes()
        .fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    PALETTE[(h as usize) % PALETTE.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(user: &str, text: &str) -> ChatLine {
        ChatLine {
            kind: ChatKind::Message,
            platform: "twitch".into(),
            channel: "astro".into(),
            user: user.into(),
            color: None,
            badges: vec![],
            text: text.into(),
            at_ms: 0,
        }
    }

    #[test]
    fn log_is_bounded_and_counts() {
        let mut log = ChatLog::with_capacity(3);
        for i in 0..5 {
            log.push(msg("a", &i.to_string()));
        }
        assert_eq!(log.len(), 3);
        assert_eq!(log.total(), 5);
        assert_eq!(
            log.last(2)
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>(),
            vec!["3", "4"]
        );
    }

    #[test]
    fn transcript_skips_assistant_and_system() {
        let mut log = ChatLog::default();
        log.push(msg("Luna", "hola!"));
        log.push(ChatLine::system("connected"));
        let mut a = msg("AI", "x");
        a.kind = ChatKind::Assistant;
        log.push(a);
        assert_eq!(log.transcript(10), "Luna (twitch): hola!");
    }

    #[test]
    fn colors_and_questions() {
        assert_eq!(parse_hex_color("#FF00AA"), Some([255, 0, 170]));
        assert_eq!(parse_hex_color(""), None);
        assert_eq!(color_for("luna"), color_for("luna"));
        assert!(msg("a", "¿qué juego es?").is_question());
        assert!(msg("a", "what game is this").is_question());
        assert!(!msg("a", "gg").is_question());
    }
}
