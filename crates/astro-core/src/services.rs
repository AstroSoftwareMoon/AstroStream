//! Streaming destinations (RTMP/RTMPS ingest presets).

use crate::model::{new_id, Canvas, Id};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Platform {
    Twitch,
    YouTube,
    Kick,
    Facebook,
    TikTok,
    Custom,
}

impl Platform {
    pub const ALL: [Platform; 6] = [
        Platform::Twitch,
        Platform::YouTube,
        Platform::Kick,
        Platform::Facebook,
        Platform::TikTok,
        Platform::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Platform::Twitch => "Twitch",
            Platform::YouTube => "YouTube",
            Platform::Kick => "Kick",
            Platform::Facebook => "Facebook",
            Platform::TikTok => "TikTok",
            Platform::Custom => "Custom",
        }
    }

    /// Default ingest server. Users can always paste their own.
    pub fn default_server(self) -> &'static str {
        match self {
            Platform::Twitch => "rtmp://live.twitch.tv/app",
            Platform::YouTube => "rtmp://a.rtmp.youtube.com/live2",
            Platform::Kick => "rtmps://fa723fc1b171.global-contribute.live-video.net/app",
            Platform::Facebook => "rtmps://live-api-s.facebook.com:443/rtmp",
            // TikTok gives each eligible account its own server URL.
            Platform::TikTok | Platform::Custom => "",
        }
    }

    /// Canvas the platform expects by default.
    pub fn default_canvas(self) -> Canvas {
        match self {
            Platform::TikTok => Canvas::Portrait,
            _ => Canvas::Landscape,
        }
    }

    /// Maximum video bitrate the platform accepts (kbit/s), as documented
    /// by each platform; used to warn before going live.
    pub fn max_bitrate_kbps(self) -> Option<u32> {
        match self {
            Platform::Twitch => Some(8000),
            Platform::Kick => Some(8000),
            Platform::Facebook => Some(9000),
            Platform::TikTok => Some(6000),
            Platform::YouTube | Platform::Custom => None,
        }
    }

    /// Accent colour for the UI.
    pub fn color(self) -> [u8; 3] {
        match self {
            Platform::Twitch => [145, 70, 255],
            Platform::YouTube => [255, 0, 51],
            Platform::Kick => [83, 252, 24],
            Platform::Facebook => [24, 119, 242],
            Platform::TikTok => [37, 244, 238],
            Platform::Custom => [200, 200, 210],
        }
    }
}

/// One place to stream to. Stream keys only ever live in the local profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Destination {
    pub id: Id,
    pub platform: Platform,
    pub name: String,
    pub server: String,
    pub key: String,
    pub enabled: bool,
    pub canvas: Canvas,
}

impl Destination {
    pub fn new(platform: Platform) -> Self {
        Self {
            id: new_id(),
            platform,
            name: platform.label().to_string(),
            server: platform.default_server().to_string(),
            key: String::new(),
            enabled: true,
            canvas: platform.default_canvas(),
        }
    }

    /// Full ingest URL (`server/key`).
    pub fn url(&self) -> String {
        let server = self.server.trim().trim_end_matches('/');
        let key = self.key.trim().trim_start_matches('/');
        if key.is_empty() {
            server.to_string()
        } else {
            format!("{server}/{key}")
        }
    }

    /// Validates before going live; returns a translation key on error.
    pub fn validate(&self) -> Result<(), &'static str> {
        let server = self.server.trim();
        if server.is_empty() {
            return Err("err_no_server");
        }
        let lower = server.to_ascii_lowercase();
        if !(lower.starts_with("rtmp://") || lower.starts_with("rtmps://")) {
            return Err("err_bad_server");
        }
        if self.key.trim().is_empty() && self.platform != Platform::Custom {
            return Err("err_no_key");
        }
        Ok(())
    }

    /// The URL with the stream key hidden, safe to show in logs and UI.
    pub fn redacted_url(&self) -> String {
        redact_url(&self.url(), &self.key)
    }
}

/// Replaces a secret inside `text` with asterisks.
pub fn redact_url(text: &str, key: &str) -> String {
    let key = key.trim();
    if key.len() < 3 {
        return text.to_string();
    }
    text.replace(key, "••••••")
}

/// Removes stream keys (for exporting a profile to share it).
pub fn strip_keys(dests: &mut [Destination]) {
    for d in dests {
        d.key.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_urls() {
        let mut d = Destination::new(Platform::Twitch);
        d.key = "live_123_abc".into();
        assert_eq!(d.url(), "rtmp://live.twitch.tv/app/live_123_abc");
        d.server = "rtmp://example.com/live/".into();
        d.key = " /k ".into();
        assert_eq!(d.url(), "rtmp://example.com/live/k");
    }

    #[test]
    fn validation() {
        let mut d = Destination::new(Platform::YouTube);
        assert_eq!(d.validate(), Err("err_no_key"));
        d.key = "abcd-efgh".into();
        assert!(d.validate().is_ok());
        d.server = "http://nope".into();
        assert_eq!(d.validate(), Err("err_bad_server"));
        let mut t = Destination::new(Platform::TikTok);
        t.key = "x".into();
        assert_eq!(t.validate(), Err("err_no_server"));
        assert_eq!(t.canvas, Canvas::Portrait);
        let mut c = Destination::new(Platform::Custom);
        c.server = "rtmp://localhost/live/stream".into();
        assert!(c.validate().is_ok(), "custom URLs may embed the key");
    }

    #[test]
    fn keys_never_leak_in_redacted_output() {
        let mut d = Destination::new(Platform::Kick);
        d.key = "sk_us-west-2_SECRET".into();
        let r = d.redacted_url();
        assert!(!r.contains("SECRET"));
        assert!(r.starts_with("rtmps://"));
        let mut list = vec![d];
        strip_keys(&mut list);
        assert!(list[0].key.is_empty());
    }
}
