//! Commands and events shared by hotkeys, the quick-control web panel, the
//! local HTTP API and plugins. One vocabulary everywhere.
//!
//! **Stability rule:** this is a public protocol. Variants and fields are only
//! ever *added*; nothing is renamed or removed. Unknown fields are ignored, so
//! old plugins keep working with new versions and vice versa.

use serde::{Deserialize, Serialize};

/// Protocol version announced to plugins and API clients.
pub const API_VERSION: u32 = 1;

/// Something to do. `scene`/`source` accept a name or a numeric id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    /// Cut/transition the program to a scene (in studio mode: to preview).
    SwitchScene {
        scene: String,
    },
    /// Put a scene in preview (studio mode).
    PreviewScene {
        scene: String,
    },
    /// Studio mode: send preview to program with the current transition.
    Transition,
    StartStream,
    StopStream,
    ToggleStream,
    StartRecording,
    StopRecording,
    ToggleRecording,
    /// Start/stop the replay buffer (last N seconds kept in memory/disk).
    ToggleReplayBuffer,
    /// Save the replay buffer to the recordings folder.
    SaveReplay,
    ToggleStudioMode,
    /// Toggle mute (or set it when `muted` is given) of a mixer channel.
    SetMute {
        source: String,
        #[serde(default)]
        muted: Option<bool>,
    },
    SetVolume {
        source: String,
        volume_db: f32,
    },
    /// Show/hide a source in a scene (current program scene if omitted).
    SetSourceVisible {
        source: String,
        #[serde(default)]
        scene: Option<String>,
        #[serde(default)]
        visible: Option<bool>,
    },
    /// Change the text of a text source.
    SetText {
        source: String,
        text: String,
    },
    /// Change the file of an image source.
    SetImage {
        source: String,
        path: String,
    },
    /// Trigger an on-stream alert.
    ShowAlert {
        kind: crate::alerts::AlertKind,
        user: String,
        #[serde(default)]
        amount: Option<u32>,
        #[serde(default)]
        message: Option<String>,
    },
    /// While live, start/stop streaming to one destination (name or id)
    /// without touching the others. Toggles when `live` is omitted.
    SetDestination {
        destination: String,
        #[serde(default)]
        live: Option<bool>,
    },
    /// Ask the AI assistant; the answer appears in the chat panel.
    AskAssistant {
        prompt: String,
    },
    /// Run an action registered by a plugin.
    RunAction {
        action: String,
    },
    /// Returns a [`StateSnapshot`].
    GetState,
}

/// Things that happened, broadcast to plugins.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    SceneChanged {
        scene: String,
    },
    PreviewChanged {
        scene: String,
    },
    StreamStarted,
    StreamStopped,
    RecordingStarted {
        path: String,
    },
    RecordingStopped {
        path: String,
    },
    Alert {
        alert: crate::alerts::AlertEvent,
    },
    ChatMessage {
        user: String,
        text: String,
        #[serde(default)]
        platform: String,
        #[serde(default)]
        channel: String,
    },
    ActionTriggered {
        action: String,
    },
    Caption {
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SceneInfo {
    pub id: u64,
    pub name: String,
    pub color: [u8; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AudioInfo {
    pub id: u64,
    pub name: String,
    pub muted: bool,
    pub volume_db: f32,
    pub level_db: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ActionInfo {
    pub id: String,
    pub label: String,
    pub plugin: String,
}

/// Snapshot used by the web panel and `get_state`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct StateSnapshot {
    pub api: u32,
    pub version: String,
    pub scenes: Vec<SceneInfo>,
    pub program: String,
    pub preview: String,
    pub studio_mode: bool,
    pub streaming: bool,
    pub recording: bool,
    pub stream_seconds: u64,
    pub record_seconds: u64,
    pub audio: Vec<AudioInfo>,
    pub actions: Vec<ActionInfo>,
    #[serde(default)]
    pub destinations: Vec<DestinationInfo>,
    /// Recent chat (viewer messages, alerts, assistant replies).
    #[serde(default)]
    pub chat: Vec<crate::chat::ChatLine>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct DestinationInfo {
    pub id: u64,
    pub name: String,
    pub platform: String,
    pub enabled: bool,
    /// connecting / live / reconnecting / stopped / off
    pub state: String,
    pub bitrate_kbps: f32,
}

/// Reply to a command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<StateSnapshot>,
}

impl Reply {
    pub fn ok() -> Self {
        Self {
            ok: true,
            error: None,
            state: None,
        }
    }
    pub fn err(e: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(e.into()),
            state: None,
        }
    }
}

/// Resolves a "name or id" reference against `(id, name)` pairs
/// (exact id, then exact name, then case-insensitive name).
pub fn resolve<'a, I>(reference: &str, items: I) -> Option<u64>
where
    I: IntoIterator<Item = (u64, &'a str)> + Clone,
{
    let r = reference.trim();
    if let Ok(id) = r.parse::<u64>() {
        if items.clone().into_iter().any(|(i, _)| i == id) {
            return Some(id);
        }
    }
    if let Some((id, _)) = items.clone().into_iter().find(|(_, n)| *n == r) {
        return Some(id);
    }
    items
        .into_iter()
        .find(|(_, n)| n.eq_ignore_ascii_case(r))
        .map(|(id, _)| id)
}

/// A global keyboard shortcut bound to a command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hotkey {
    /// Accelerator such as `Ctrl+Shift+F1`.
    pub keys: String,
    pub command: Command,
}

/// Default hotkeys (chosen to be unlikely to clash with games).
pub fn default_hotkeys() -> Vec<Hotkey> {
    vec![
        Hotkey {
            keys: "Ctrl+Shift+F9".into(),
            command: Command::ToggleRecording,
        },
        Hotkey {
            keys: "Ctrl+Shift+F10".into(),
            command: Command::ToggleStream,
        },
        Hotkey {
            keys: "Ctrl+Shift+F11".into(),
            command: Command::Transition,
        },
        Hotkey {
            keys: "Ctrl+Shift+M".into(),
            command: Command::SetMute {
                source: "Mic".into(),
                muted: None,
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_json_shape_is_stable() {
        let c: Command =
            serde_json::from_str(r#"{"cmd":"switch_scene","scene":"Gaming"}"#).unwrap();
        assert_eq!(
            c,
            Command::SwitchScene {
                scene: "Gaming".into()
            }
        );
        let c: Command = serde_json::from_str(r#"{"cmd":"set_mute","source":"Mic"}"#).unwrap();
        assert_eq!(
            c,
            Command::SetMute {
                source: "Mic".into(),
                muted: None
            }
        );
        // Unknown extra fields are ignored (forward compatibility).
        let c: Command =
            serde_json::from_str(r#"{"cmd":"toggle_recording","future_field":42}"#).unwrap();
        assert_eq!(c, Command::ToggleRecording);
        assert_eq!(
            serde_json::to_string(&Command::StartStream).unwrap(),
            r#"{"cmd":"start_stream"}"#
        );
    }

    #[test]
    fn event_json_shape() {
        let e = Event::SceneChanged {
            scene: "Just Chatting".into(),
        };
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            r#"{"event":"scene_changed","scene":"Just Chatting"}"#
        );
    }

    #[test]
    fn resolves_by_id_and_name() {
        let items = [(10u64, "Gaming"), (20, "Chat")];
        let it = items.iter().map(|(i, n)| (*i, *n));
        assert_eq!(resolve("20", it.clone()), Some(20));
        assert_eq!(resolve("Gaming", it.clone()), Some(10));
        assert_eq!(resolve("chat", it.clone()), Some(20));
        assert_eq!(resolve("nope", it), None);
    }

    #[test]
    fn default_hotkeys_roundtrip() {
        let h = default_hotkeys();
        let json = serde_json::to_string(&h).unwrap();
        let back: Vec<Hotkey> = serde_json::from_str(&json).unwrap();
        assert_eq!(h, back);
    }
}
