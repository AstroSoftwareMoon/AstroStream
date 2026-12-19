//! Profiles (video/output/stream settings, destinations, hotkeys…) and
//! app-level settings, with JSON persistence and export/import.

use crate::control::{default_hotkeys, Hotkey};
use crate::encode::{Codec, Container, EncoderKind, Preset};
use crate::i18n::Lang;
use crate::services::{strip_keys, Destination};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoSettings {
    pub landscape: (u32, u32),
    pub portrait: (u32, u32),
    pub fps: u32,
    /// Compose and output the 9:16 canvas too.
    pub vertical_enabled: bool,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            landscape: (1920, 1080),
            portrait: (1080, 1920),
            fps: 30,
            vertical_enabled: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordSettings {
    pub folder: String,
    pub container: Container,
    pub encoder: EncoderKind,
    pub codec: Codec,
    pub preset: Preset,
    /// CQ/CRF value.
    pub quality: u32,
    pub audio_kbps: u32,
    /// Bit i → record track i+1.
    pub tracks: u8,
    /// Record the vertical canvas to its own file as well.
    pub record_vertical: bool,
    /// Replay buffer length in seconds.
    #[serde(default = "default_replay_seconds")]
    pub replay_seconds: u32,
}

fn default_replay_seconds() -> u32 {
    30
}

impl Default for RecordSettings {
    fn default() -> Self {
        Self {
            folder: String::new(),
            container: Container::Mp4,
            encoder: EncoderKind::Auto,
            codec: Codec::H264,
            preset: Preset::Balanced,
            quality: 20,
            audio_kbps: 192,
            tracks: 0b11,
            record_vertical: true,
            replay_seconds: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamSettings {
    pub encoder: EncoderKind,
    pub preset: Preset,
    pub bitrate_kbps: u32,
    pub vertical_bitrate_kbps: u32,
    pub audio_kbps: u32,
    pub keyint_s: u32,
}

impl Default for StreamSettings {
    fn default() -> Self {
        Self {
            encoder: EncoderKind::Auto,
            preset: Preset::Balanced,
            bitrate_kbps: 6000,
            vertical_bitrate_kbps: 4500,
            audio_kbps: 160,
            keyint_s: 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertSettings {
    pub twitch_channel: String,
    pub duration_ms: u32,
    /// Alert kinds that are ignored.
    pub disabled: Vec<crate::alerts::AlertKind>,
    /// Custom headline per kind, with `{user}`, `{amount}`, `{message}`.
    pub templates: Vec<(crate::alerts::AlertKind, String)>,
    /// Ignore cheers below this many bits and raids below this many viewers.
    pub min_amount: u32,
}

impl AlertSettings {
    /// Applies filters and templates; None if the alert should be dropped.
    pub fn prepare(&self, mut e: crate::alerts::AlertEvent) -> Option<crate::alerts::AlertEvent> {
        use crate::alerts::AlertKind::*;
        if self.disabled.contains(&e.kind) {
            return None;
        }
        if matches!(e.kind, Cheer | Raid) && e.amount.unwrap_or(0) < self.min_amount {
            return None;
        }
        if e.headline.is_none() {
            if let Some((_, t)) = self
                .templates
                .iter()
                .find(|(k, t)| *k == e.kind && !t.trim().is_empty())
            {
                e.headline = Some(crate::alerts::apply_template(t, &e));
            }
        }
        Some(e)
    }
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self {
            twitch_channel: String::new(),
            duration_ms: 5000,
            disabled: Vec::new(),
            templates: Vec::new(),
            min_amount: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlSettings {
    pub enabled: bool,
    pub port: u16,
    /// Listen on all interfaces (phones on the LAN). Requires the token.
    pub allow_lan: bool,
    pub token: String,
}

impl Default for ControlSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            port: 4455,
            allow_lan: false,
            token: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptionSettings {
    /// Path to a whisper.cpp ggml model file.
    pub model_path: String,
    pub language: String,
}

impl Default for CaptionSettings {
    fn default() -> Self {
        Self {
            model_path: String::new(),
            language: "auto".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiProvider {
    /// Local models through Ollama: nothing leaves this computer.
    Ollama,
    /// OpenAI (ChatGPT models).
    OpenAi,
    /// Anthropic (Claude models), through the official SDK.
    Anthropic,
    /// Any OpenAI-compatible server (LM Studio, llama.cpp, OpenRouter…).
    Compatible,
}

impl AiProvider {
    pub const ALL: [AiProvider; 4] = [
        AiProvider::Ollama,
        AiProvider::OpenAi,
        AiProvider::Anthropic,
        AiProvider::Compatible,
    ];
    pub fn label(self) -> &'static str {
        match self {
            AiProvider::Ollama => "Ollama (local)",
            AiProvider::OpenAi => "OpenAI / ChatGPT",
            AiProvider::Anthropic => "Anthropic / Claude",
            AiProvider::Compatible => "OpenAI-compatible (LM Studio…)",
        }
    }
    pub fn default_url(self) -> &'static str {
        match self {
            AiProvider::Ollama => "http://127.0.0.1:11434",
            AiProvider::OpenAi => "https://api.openai.com/v1",
            AiProvider::Anthropic => "",
            AiProvider::Compatible => "http://127.0.0.1:1234/v1",
        }
    }
    /// Suggested model; every field stays editable.
    pub fn default_model(self) -> &'static str {
        match self {
            AiProvider::Ollama => "llama3.2",
            AiProvider::OpenAi => "",
            AiProvider::Anthropic => "claude-opus-5-5",
            AiProvider::Compatible => "",
        }
    }
    pub fn needs_key(self) -> bool {
        matches!(self, AiProvider::OpenAi | AiProvider::Anthropic)
    }
    pub fn is_local(self) -> bool {
        matches!(self, AiProvider::Ollama)
    }
}

/// The optional AI co-host. Off by default; keys stay in the local profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub enabled: bool,
    pub provider: AiProvider,
    pub model: String,
    pub base_url: String,
    pub api_key: String,
    /// Extra instructions (personality, rules).
    pub persona: String,
    /// Recent chat lines included as context.
    pub context_lines: usize,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: AiProvider::Ollama,
            model: AiProvider::Ollama.default_model().into(),
            base_url: AiProvider::Ollama.default_url().into(),
            api_key: String::new(),
            persona: String::new(),
            context_lines: 40,
        }
    }
}

/// A profile: how to output. Shareable (keys can be stripped on export).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub format: u32,
    pub name: String,
    pub video: VideoSettings,
    pub record: RecordSettings,
    pub stream: StreamSettings,
    pub destinations: Vec<Destination>,
    pub hotkeys: Vec<Hotkey>,
    pub alerts: AlertSettings,
    pub control: ControlSettings,
    pub captions: CaptionSettings,
    /// Ids of plugins the user enabled.
    pub plugins: Vec<String>,
    /// Monitoring output device (empty = default).
    pub monitor_device: String,
    pub ai: AiSettings,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            format: 1,
            name: "Default".into(),
            video: VideoSettings::default(),
            record: RecordSettings::default(),
            stream: StreamSettings::default(),
            destinations: Vec::new(),
            hotkeys: default_hotkeys(),
            alerts: AlertSettings::default(),
            control: ControlSettings::default(),
            captions: CaptionSettings::default(),
            plugins: Vec::new(),
            monitor_device: String::new(),
            ai: AiSettings::default(),
        }
    }
}

impl Profile {
    /// JSON for sharing. Stream keys and the control token are removed
    /// unless explicitly included.
    pub fn export_json(&self, include_keys: bool) -> String {
        let mut p = self.clone();
        if !include_keys {
            strip_keys(&mut p.destinations);
            p.control.token.clear();
            p.ai.api_key.clear();
        }
        serde_json::to_string_pretty(&p).expect("profile serializes")
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let mut p: Profile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        p.sanitize();
        Ok(p)
    }

    /// Clamps values so a hand-edited file can't break the app.
    pub fn sanitize(&mut self) {
        let v = &mut self.video;
        let clamp_size = |(w, h): (u32, u32)| {
            (
                crate::capture::even(w.clamp(256, 7680)),
                crate::capture::even(h.clamp(256, 7680)),
            )
        };
        v.landscape = clamp_size(v.landscape);
        v.portrait = clamp_size(v.portrait);
        v.fps = v.fps.clamp(10, 120);
        self.stream.bitrate_kbps = self.stream.bitrate_kbps.clamp(300, 100_000);
        self.stream.vertical_bitrate_kbps = self.stream.vertical_bitrate_kbps.clamp(300, 100_000);
        self.stream.keyint_s = self.stream.keyint_s.clamp(1, 10);
        self.record.quality = self.record.quality.clamp(10, 40);
        if self.record.tracks == 0 {
            self.record.tracks = 1;
        }
        if self.control.port == 0 {
            self.control.port = 4455;
        }
    }
}

/// App-level settings (which profile and collection are open).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// None = follow the system language.
    pub language: Option<Lang>,
    pub profile: String,
    pub collection: String,
    pub studio_mode: bool,
    /// Custom ffmpeg executable (empty = bundled or PATH).
    pub ffmpeg_path: String,
    pub first_run_done: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: None,
            profile: "Default".into(),
            collection: "Default".into(),
            studio_mode: false,
            ffmpeg_path: String::new(),
            first_run_done: false,
        }
    }
}

impl AppSettings {
    pub fn effective_lang(&self) -> Lang {
        self.language.unwrap_or_else(Lang::system)
    }
}

/// File-system layout of the config directory.
#[derive(Debug, Clone)]
pub struct Store {
    pub root: PathBuf,
}

/// Makes a name safe to use as a file name.
pub fn file_safe(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim().to_string();
    if s.is_empty() {
        "Untitled".into()
    } else {
        s
    }
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn settings_path(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn profile_path(&self, name: &str) -> PathBuf {
        self.root
            .join("profiles")
            .join(format!("{}.json", file_safe(name)))
    }
    pub fn collection_path(&self, name: &str) -> PathBuf {
        self.root
            .join("collections")
            .join(format!("{}.json", file_safe(name)))
    }
    pub fn plugins_dir(&self) -> PathBuf {
        self.root.join("plugins")
    }

    fn list(&self, sub: &str) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.root.join(sub))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension()? != "json" {
                    return None;
                }
                Some(p.file_stem()?.to_string_lossy().into_owned())
            })
            .collect();
        v.sort();
        v
    }
    pub fn list_profiles(&self) -> Vec<String> {
        self.list("profiles")
    }
    pub fn list_collections(&self) -> Vec<String> {
        self.list("collections")
    }

    pub fn load_settings(&self) -> AppSettings {
        read_json(&self.settings_path()).unwrap_or_default()
    }
    pub fn save_settings(&self, s: &AppSettings) -> std::io::Result<()> {
        write_atomic(
            &self.settings_path(),
            &serde_json::to_string_pretty(s).unwrap(),
            false,
        )
    }

    pub fn load_profile(&self, name: &str) -> Option<Profile> {
        let mut p: Profile = read_json(&self.profile_path(name))?;
        p.sanitize();
        Some(p)
    }
    /// Profiles contain stream keys: written owner-only on Unix.
    pub fn save_profile(&self, p: &Profile) -> std::io::Result<()> {
        write_atomic(&self.profile_path(&p.name), &p.export_json(true), true)
    }

    pub fn load_collection(&self, name: &str) -> Option<crate::model::SceneCollection> {
        let text = std::fs::read_to_string(self.collection_path(name)).ok()?;
        crate::model::SceneCollection::from_json(&text).ok()
    }
    pub fn save_collection(&self, c: &crate::model::SceneCollection) -> std::io::Result<()> {
        write_atomic(&self.collection_path(&c.name), &c.to_json(), false)
    }
}

fn read_json<T: for<'de> Deserialize<'de>>(p: &Path) -> Option<T> {
    let text = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&text).ok()
}

/// Writes via a temporary file + rename so a crash never leaves a
/// half-written settings file.
pub fn write_atomic(path: &Path, contents: &str, private: bool) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, contents)?;
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = private;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::Platform;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("astro-test-{tag}-{}", crate::model::new_id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn export_strips_keys_unless_asked() {
        let mut p = Profile::default();
        let mut d = Destination::new(Platform::Twitch);
        d.key = "live_secret".into();
        p.destinations.push(d);
        p.control.token = "tok".into();
        p.ai.api_key = "sk-secret-ai".into();
        let shared = p.export_json(false);
        assert!(!shared.contains("live_secret"));
        assert!(!shared.contains("\"tok\""));
        assert!(!shared.contains("sk-secret-ai"));
        assert!(p.export_json(true).contains("live_secret"));
        let back = Profile::from_json(&p.export_json(true)).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn sanitize_fixes_bad_values() {
        let mut p = Profile::default();
        p.video.fps = 1000;
        p.video.landscape = (1921, 99_999);
        p.record.tracks = 0;
        p.sanitize();
        assert_eq!(p.video.fps, 120);
        assert_eq!(p.video.landscape, (1920, 7680));
        assert_eq!(p.record.tracks, 1);
    }

    #[test]
    fn partial_files_use_defaults() {
        let p = Profile::from_json(r#"{"name":"Mine","video":{"fps":60}}"#).unwrap();
        assert_eq!(p.name, "Mine");
        assert_eq!(p.video.fps, 60);
        assert_eq!(p.video.landscape, (1920, 1080));
        assert!(!p.hotkeys.is_empty());
    }

    #[test]
    fn store_roundtrip_and_private_profiles() {
        let store = Store::new(tmpdir("store"));
        let p = Profile {
            name: "Gaming/1".into(),
            ..Default::default()
        };
        store.save_profile(&p).unwrap();
        assert_eq!(store.list_profiles(), vec!["Gaming_1".to_string()]);
        assert_eq!(store.load_profile("Gaming/1").unwrap(), p);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(store.profile_path("Gaming/1"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let c = crate::model::SceneCollection::empty("Main");
        store.save_collection(&c).unwrap();
        assert_eq!(store.load_collection("Main").unwrap(), c);
        let mut s = store.load_settings();
        s.studio_mode = true;
        store.save_settings(&s).unwrap();
        assert!(store.load_settings().studio_mode);
        std::fs::remove_dir_all(&store.root).ok();
    }

    #[test]
    fn alert_filters_and_templates() {
        use crate::alerts::{AlertEvent, AlertKind};
        let a = AlertSettings {
            disabled: vec![AlertKind::Follow],
            templates: vec![(AlertKind::Subscribe, "¡{user} entra al club!".into())],
            min_amount: 100,
            ..Default::default()
        };
        assert!(a
            .prepare(AlertEvent::new(AlertKind::Follow, "x", None, None))
            .is_none());
        assert!(a
            .prepare(AlertEvent::new(AlertKind::Cheer, "x", Some(50), None))
            .is_none());
        assert!(a
            .prepare(AlertEvent::new(AlertKind::Cheer, "x", Some(500), None))
            .is_some());
        let s = a
            .prepare(AlertEvent::new(AlertKind::Subscribe, "Luna", None, None))
            .unwrap();
        assert_eq!(s.headline.as_deref(), Some("¡Luna entra al club!"));
    }

    #[test]
    fn safe_names() {
        assert_eq!(file_safe("a/b\\c:d"), "a_b_c_d");
        assert_eq!(file_safe("  "), "Untitled");
        assert_eq!(file_safe("Mi perfil ñ"), "Mi perfil ñ");
    }
}
