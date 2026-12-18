//! Plugins shipped with AstroStream, installed into the plugins folder on
//! first run (existing files are never overwritten, so your edits stay).

pub const FILES: &[(&str, &str)] = &[
    (
        "_sdk/astro.py",
        include_str!("../../../../plugins/_sdk/astro.py"),
    ),
    (
        "auto-brb/main.py",
        include_str!("../../../../plugins/auto-brb/main.py"),
    ),
    (
        "auto-brb/plugin.json",
        include_str!("../../../../plugins/auto-brb/plugin.json"),
    ),
    (
        "chat-commands/main.py",
        include_str!("../../../../plugins/chat-commands/main.py"),
    ),
    (
        "chat-commands/plugin.json",
        include_str!("../../../../plugins/chat-commands/plugin.json"),
    ),
    (
        "chat-overlay/main.py",
        include_str!("../../../../plugins/chat-overlay/main.py"),
    ),
    (
        "chat-overlay/plugin.json",
        include_str!("../../../../plugins/chat-overlay/plugin.json"),
    ),
    (
        "clock/main.py",
        include_str!("../../../../plugins/clock/main.py"),
    ),
    (
        "clock/plugin.json",
        include_str!("../../../../plugins/clock/plugin.json"),
    ),
    (
        "countdown/main.py",
        include_str!("../../../../plugins/countdown/main.py"),
    ),
    (
        "countdown/plugin.json",
        include_str!("../../../../plugins/countdown/plugin.json"),
    ),
    (
        "now-playing/main.py",
        include_str!("../../../../plugins/now-playing/main.py"),
    ),
    (
        "now-playing/plugin.json",
        include_str!("../../../../plugins/now-playing/plugin.json"),
    ),
    (
        "sub-goal/main.py",
        include_str!("../../../../plugins/sub-goal/main.py"),
    ),
    (
        "sub-goal/plugin.json",
        include_str!("../../../../plugins/sub-goal/plugin.json"),
    ),
    (
        "supporters/main.py",
        include_str!("../../../../plugins/supporters/main.py"),
    ),
    (
        "supporters/plugin.json",
        include_str!("../../../../plugins/supporters/plugin.json"),
    ),
    (
        "uptime/main.py",
        include_str!("../../../../plugins/uptime/main.py"),
    ),
    (
        "uptime/plugin.json",
        include_str!("../../../../plugins/uptime/plugin.json"),
    ),
    (
        "webhook-alerts/main.py",
        include_str!("../../../../plugins/webhook-alerts/main.py"),
    ),
    (
        "webhook-alerts/plugin.json",
        include_str!("../../../../plugins/webhook-alerts/plugin.json"),
    ),
];

/// Copies missing bundled plugin files into `dir`.
pub fn install(dir: &std::path::Path) {
    for (rel, contents) in FILES {
        let p = dir.join(rel);
        if p.exists() {
            continue;
        }
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(&p, contents) {
            log::warn!("install plugin file {}: {e}", p.display());
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_bundled_manifest_is_valid() {
        let manifests: Vec<_> = super::FILES
            .iter()
            .filter(|(p, _)| p.ends_with("plugin.json"))
            .collect();
        assert!(manifests.len() >= 10);
        for (p, text) in manifests {
            let m =
                astro_core::plugin::Manifest::parse(text).unwrap_or_else(|e| panic!("{p}: {e}"));
            assert!(p.starts_with(&format!("{}/", m.id)), "{p} id {}", m.id);
        }
    }
}
