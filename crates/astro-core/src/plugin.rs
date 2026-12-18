//! Plugin protocol.
//!
//! Plugins are **separate processes** that talk to AstroStream with one JSON
//! object per line over stdin/stdout. Consequences:
//!
//! * any language works (Python, Node, Go, Rust, a shell script…);
//! * a crashing or hanging plugin can't take the app down with it;
//! * there is no binary ABI to break: the protocol is versioned
//!   ([`crate::control::API_VERSION`]) and only ever grows. Unknown messages
//!   and fields are ignored on both sides.
//!
//! A plugin lives in `<config>/plugins/<folder>/plugin.json`:
//!
//! ```json
//! { "id": "clock", "name": "Clock", "version": "1.0.0", "api": 1,
//!   "command": ["python3", "main.py"], "description": "Shows the time" }
//! ```

use crate::control::{Command, Event, Reply};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    /// Minimum protocol version the plugin needs.
    #[serde(default = "one")]
    pub api: u32,
    /// Program and arguments, run with the plugin folder as working dir.
    pub command: Vec<String>,
    #[serde(default)]
    pub description: String,
}

fn one() -> u32 {
    1
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let m: Manifest = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if m.id.trim().is_empty() || m.id.contains(['/', '\\', '.']) {
            return Err("plugin id must be a simple non-empty name".into());
        }
        if m.command.is_empty() {
            return Err("plugin command is empty".into());
        }
        if m.api > crate::control::API_VERSION {
            return Err(format!(
                "plugin needs API {} but this AstroStream provides {}",
                m.api,
                crate::control::API_VERSION
            ));
        }
        Ok(m)
    }
}

/// Host → plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostMessage {
    Hello {
        api: u32,
        app_version: String,
        language: String,
    },
    Event {
        event: Event,
    },
    Response {
        id: u64,
        reply: Reply,
    },
    /// The user pressed a button/hotkey bound to the plugin's action.
    Action {
        action: String,
    },
    Shutdown,
}

/// Plugin → host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PluginMessage {
    /// Ask the host to do something. The reply comes back as `response`.
    Request {
        id: u64,
        command: Command,
    },
    /// Adds a button to the quick panel / a target for hotkeys.
    RegisterAction {
        action: String,
        label: String,
    },
    Log {
        message: String,
    },
    /// Anything we don't know yet (newer plugin, older host).
    #[serde(other)]
    Unknown,
}

pub fn encode_host(msg: &HostMessage) -> String {
    let mut s = serde_json::to_string(msg).expect("host message serializes");
    s.push('\n');
    s
}

/// Parses one line from a plugin. Blank lines → None. Lines that aren't
/// JSON become a log message so `print()` debugging still shows up.
pub fn decode_plugin(line: &str) -> Option<PluginMessage> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    match serde_json::from_str::<PluginMessage>(line) {
        Ok(m) => Some(m),
        Err(_) => Some(PluginMessage::Log {
            message: line.chars().take(500).collect(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_validation() {
        let ok = r#"{"id":"clock","name":"Clock","command":["python3","main.py"]}"#;
        let m = Manifest::parse(ok).unwrap();
        assert_eq!(m.api, 1);
        assert!(Manifest::parse(r#"{"id":"../x","name":"X","command":["a"]}"#).is_err());
        assert!(Manifest::parse(r#"{"id":"x","name":"X","command":[]}"#).is_err());
        assert!(Manifest::parse(r#"{"id":"x","name":"X","api":999,"command":["a"]}"#).is_err());
    }

    #[test]
    fn decodes_requests_and_tolerates_unknown() {
        let m = decode_plugin(r#"{"type":"request","id":7,"command":{"cmd":"set_text","source":"Clock","text":"12:00"}}"#).unwrap();
        assert_eq!(
            m,
            PluginMessage::Request {
                id: 7,
                command: Command::SetText {
                    source: "Clock".into(),
                    text: "12:00".into()
                }
            }
        );
        assert_eq!(
            decode_plugin(r#"{"type":"some_future_message","x":1}"#),
            Some(PluginMessage::Unknown)
        );
        assert_eq!(
            decode_plugin("hello from print()"),
            Some(PluginMessage::Log {
                message: "hello from print()".into()
            })
        );
        assert_eq!(decode_plugin("   "), None);
    }

    #[test]
    fn host_messages_are_single_lines() {
        let s = encode_host(&HostMessage::Event {
            event: Event::StreamStarted,
        });
        assert!(s.ends_with('\n'));
        assert_eq!(s.matches('\n').count(), 1);
        assert!(s.contains(r#""type":"event""#));
        assert!(s.contains(r#""event":"stream_started""#));
    }
}
