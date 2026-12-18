//! Native overlays rendered without a browser: alert box and live captions.

use super::frames::{Frame, SourceSlot};
use super::sources::{Runtime, SourceEnv, Worker};
use astro_core::model::{AlertStyle, TextStyle};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Shows queued alerts one by one with a slide/fade animation.
pub fn alerts_worker(style: AlertStyle, env: SourceEnv, slot: Arc<SourceSlot>) -> Runtime {
    Runtime::Worker(Worker::spawn("alerts", move |stop, _| {
        let image = style
            .image
            .as_deref()
            .and_then(|p| image::open(p).ok())
            .map(|i| i.to_rgba8());
        slot.publish(Frame::solid(800, 300, [0, 0, 0, 0]));
        slot.set_anim(0.0);
        let t0 = Instant::now();
        let mut shown: Option<(String, String)> = None;
        let frame_time = Duration::from_millis(1000 / env.fps.max(10) as u64);
        while !stop.load(Ordering::SeqCst) {
            let now = t0.elapsed().as_secs_f64() * 1000.0;
            let duration = env.alert_duration_ms.load(Ordering::Relaxed);
            let current = {
                let mut q = env.alerts.lock();
                q.tick(now, duration)
                    .map(|(e, vis)| (e.headline(astro_core::i18n::lang()), e.message.clone(), vis))
            };
            match current {
                Some((headline, message, vis)) => {
                    let key = (headline.clone(), message.clone().unwrap_or_default());
                    if shown.as_ref() != Some(&key) {
                        slot.publish(super::text::render_alert(
                            &headline,
                            message.as_deref(),
                            style.accent,
                            image.as_ref(),
                        ));
                        shown = Some(key);
                        if style.sound_enabled {
                            match style.sound.as_deref().filter(|p| !p.is_empty()) {
                                Some(path) => env.sounds.file(path, style.volume_db),
                                None => env.sounds.chime(style.volume_db),
                            }
                        }
                    }
                    slot.set_anim(vis);
                }
                None => {
                    slot.set_anim(0.0);
                    shown = None;
                }
            }
            std::thread::sleep(frame_time);
        }
    }))
}

/// Shows the latest caption line.
pub fn captions_worker(style: TextStyle, env: SourceEnv, slot: Arc<SourceSlot>) -> Runtime {
    Runtime::Worker(Worker::spawn("captions", move |stop, _| {
        let mut last = String::from("\u{0}");
        slot.publish(Frame::solid(1600, 200, [0, 0, 0, 0]));
        slot.set_anim(0.0);
        while !stop.load(Ordering::SeqCst) {
            let text = env.captions.lock().clone();
            if text != last {
                if text.trim().is_empty() {
                    slot.set_anim(0.0);
                } else {
                    let mut st = style.clone();
                    if st.background[3] == 0 {
                        st.background = [0, 0, 0, 170];
                    }
                    slot.publish(super::text::render_text(&wrap(&text, 60), &st));
                    slot.set_anim(1.0);
                }
                last = text;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }))
}

/// Keeps the last two lines of at most `width` characters.
pub fn wrap(text: &str, width: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    let n = lines.len();
    lines[n.saturating_sub(2)..].join("\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn wraps_to_last_two_lines() {
        let t = "one two three four five six seven eight nine ten";
        let w = super::wrap(t, 10);
        assert_eq!(w.lines().count(), 2);
        assert_eq!(w, "eight nine\nten");
        assert_eq!(super::wrap("", 10), "");
    }
}
