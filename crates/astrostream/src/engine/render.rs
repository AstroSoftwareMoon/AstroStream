//! The render thread: drives the compositor at the canvas frame rate.

use super::compositor::{Compositor, DisplayViews, DrawItem, ProgramDraw};
use super::frames::{OutputFrames, Slots};
use super::{ActiveTransition, Shared};
use astro_core::model::{Canvas, Id, SceneCollection, SourceKind};
use eframe::egui;
use parking_lot::{Mutex, RwLock};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What the UI needs from the render thread.
#[derive(Default)]
pub struct RenderLink {
    pub views: Mutex<[Option<DisplayViews>; 2]>,
    pub views_gen: AtomicU64,
    pub ui_visible: AtomicBool,
    /// Average GPU frame preparation time in microseconds.
    pub frame_us: AtomicU32,
    pub frames: AtomicU64,
    pub running: AtomicBool,
}

/// Builds the draw list of a scene for one canvas.
pub fn scene_draw(c: &SceneCollection, scene: Id, canvas: Canvas, slots: &Slots) -> Vec<DrawItem> {
    let Some(scene) = c.scene(scene) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(scene.items.len());
    for item in &scene.items {
        let l = item.layout(canvas);
        if !l.visible {
            continue;
        }
        let Some(src) = c.source(item.source) else {
            continue;
        };
        let Some(slot) = slots.get(item.source) else {
            continue;
        };
        if slot.size().is_none() {
            continue;
        }
        let mut rect = l.rect;
        let mut opacity = src.filters.opacity;
        if matches!(
            src.kind,
            SourceKind::Alerts { .. } | SourceKind::Captions { .. }
        ) {
            let a = slot.anim();
            if a <= 0.001 {
                continue;
            }
            opacity *= a;
            if matches!(src.kind, SourceKind::Alerts { .. }) {
                // Slide in from slightly above while fading.
                let e = astro_core::layout::ease_in_out(a);
                rect.y -= (1.0 - e) * rect.h * 0.25;
            }
        }
        out.push(DrawItem {
            source: item.source,
            rect,
            crop: [
                item.crop.left,
                item.crop.top,
                item.crop.right,
                item.crop.bottom,
            ],
            opacity,
            mirror: src.filters.mirror,
        });
    }
    out
}

pub fn spawn(
    device: eframe::wgpu::Device,
    queue: eframe::wgpu::Queue,
    shared: Arc<RwLock<Shared>>,
    slots: Slots,
    outputs: Arc<OutputFrames>,
    link: Arc<RenderLink>,
    ctx: egui::Context,
) {
    link.running.store(true, Ordering::SeqCst);
    std::thread::Builder::new()
        .name("compositor".into())
        .spawn(move || {
            run(
                Compositor::new(device, queue),
                shared,
                slots,
                outputs,
                link,
                ctx,
            )
        })
        .expect("spawn compositor");
}

fn run(
    mut comp: Compositor,
    shared: Arc<RwLock<Shared>>,
    slots: Slots,
    outputs: Arc<OutputFrames>,
    link: Arc<RenderLink>,
    ctx: egui::Context,
) {
    let mut next = Instant::now();
    let mut avg_us = 0f32;
    let mut last_signature = 0u64;
    while link.running.load(Ordering::SeqCst) {
        let t_start = Instant::now();
        // Snapshot what we need under a short read lock.
        let (fps, sizes, vertical, program, preview, studio, transition, preview_on, draws) = {
            let s = shared.read();
            let v = &s.video;
            let canvases = [Canvas::Landscape, Canvas::Portrait];
            let vertical = v.vertical_enabled;
            let mut draws: Vec<(ProgramDraw, Option<Vec<DrawItem>>)> = Vec::new();
            let now = Instant::now();
            for (ci, canvas) in canvases.iter().enumerate() {
                if ci == 1 && !vertical {
                    break;
                }
                let program = match &s.transition {
                    Some(t) => {
                        let ms = now.duration_since(t.start).as_secs_f64() * 1000.0;
                        let p = astro_core::layout::transition_progress(0.0, ms, t.duration_ms);
                        ProgramDraw::Transition {
                            from: scene_draw(&s.collection, t.from, *canvas, &slots),
                            to: scene_draw(&s.collection, t.to, *canvas, &slots),
                            kind: t.kind.code(),
                            progress: p,
                        }
                    }
                    None => ProgramDraw::Scene(scene_draw(
                        &s.collection,
                        s.collection.program,
                        *canvas,
                        &slots,
                    )),
                };
                let preview = (s.studio_mode && s.preview_enabled)
                    .then(|| scene_draw(&s.collection, s.collection.preview, *canvas, &slots));
                draws.push((program, preview));
            }
            (
                v.fps,
                [v.landscape, v.portrait],
                vertical,
                s.collection.program,
                s.collection.preview,
                s.studio_mode,
                s.transition.clone(),
                s.preview_enabled,
                draws,
            )
        };
        let _ = (program, preview, studio, preview_on);

        // Finish transitions.
        if let Some(ActiveTransition {
            start,
            duration_ms,
            to,
            ..
        }) = transition
        {
            if start.elapsed() >= Duration::from_millis(duration_ms as u64) {
                let mut s = shared.write();
                if s.transition.as_ref().is_some_and(|t| t.start == start) {
                    s.collection.program = to;
                    s.transition = None;
                    s.program_changed = true;
                }
            }
        }

        let mut views_changed = comp.ensure_canvas(0, sizes[0].0, sizes[0].1);
        if vertical {
            views_changed |= comp.ensure_canvas(1, sizes[1].0, sizes[1].1);
        } else if comp.has_canvas(1) {
            comp.drop_canvas(1);
            views_changed = true;
        }
        if views_changed {
            *link.views.lock() = [comp.display_views(0), comp.display_views(1)];
            link.views_gen.fetch_add(1, Ordering::SeqCst);
        }

        let mut used: Vec<Id> = Vec::new();
        for (p, pv) in &draws {
            let mut add = |items: &[DrawItem]| {
                for i in items {
                    if !used.contains(&i.source) {
                        used.push(i.source);
                    }
                }
            };
            match p {
                ProgramDraw::Scene(i) => add(i),
                ProgramDraw::Transition { from, to, .. } => {
                    add(from);
                    add(to);
                }
            }
            if let Some(i) = pv {
                add(i);
            }
        }
        // Skip the whole frame when nothing changed: same source frames,
        // same layout, no transition, no encoder waiting. A static scene
        // then costs (almost) nothing while idle.
        let signature = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            sizes.hash(&mut h);
            vertical.hash(&mut h);
            for id in &used {
                id.hash(&mut h);
                slots.get(*id).map(|s| s.seq()).hash(&mut h);
            }
            for (p, pv) in &draws {
                let items: Vec<&DrawItem> = match p {
                    ProgramDraw::Scene(i) => i.iter().collect(),
                    ProgramDraw::Transition {
                        from, to, progress, ..
                    } => {
                        progress.to_bits().hash(&mut h);
                        from.iter().chain(to.iter()).collect()
                    }
                };
                for i in items.into_iter().chain(pv.iter().flatten()) {
                    i.source.hash(&mut h);
                    [i.rect.x, i.rect.y, i.rect.w, i.rect.h, i.opacity]
                        .map(f32::to_bits)
                        .hash(&mut h);
                    i.crop.hash(&mut h);
                    i.mirror.hash(&mut h);
                }
                pv.is_some().hash(&mut h);
            }
            h.finish()
        };
        let readback = outputs.is_wanted(0) || outputs.is_wanted(1);
        let unchanged = signature == last_signature && !views_changed && !readback;
        last_signature = signature;
        if unchanged {
            comp.collect(&outputs, false);
        } else {
            comp.upload(&slots, &used);
            let mut cmds = Vec::new();
            for (ci, (p, pv)) in draws.iter().enumerate() {
                if let Some(c) = comp.render_canvas(ci, p, pv.as_deref(), outputs.is_wanted(ci)) {
                    cmds.push(c);
                }
            }
            comp.submit(cmds);
            comp.collect(&outputs, false);
        }

        let us = t_start.elapsed().as_micros() as f32;
        avg_us = avg_us * 0.95 + us * 0.05;
        link.frame_us.store(avg_us as u32, Ordering::Relaxed);
        link.frames.fetch_add(1, Ordering::Relaxed);

        let visible = link.ui_visible.load(Ordering::Relaxed);
        if visible && !unchanged {
            ctx.request_repaint();
        }
        let active = visible || outputs.is_wanted(0) || outputs.is_wanted(1);
        let interval = if active {
            Duration::from_secs_f64(1.0 / fps.max(1) as f64)
        } else {
            Duration::from_millis(250)
        };
        next += interval;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else if now - next > interval * 4 {
            next = now; // fell behind; don't try to catch up
        }
    }
}
