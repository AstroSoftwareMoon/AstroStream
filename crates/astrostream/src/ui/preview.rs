//! Centre: canvas previews with direct manipulation, transitions and the
//! studio-mode preview/program pair.

use super::theme::*;
use super::{AstroApp, Drag, ViewMode};
use astro_core::i18n::tr;
use astro_core::layout::{handle_at, hit_test, resize, snap_move, Handle};
use astro_core::model::{Canvas, TransitionKind};
use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke,
};
use egui_phosphor::regular as icon;

fn transition_label(k: TransitionKind) -> &'static str {
    match k {
        TransitionKind::Cut => tr("tr_cut"),
        TransitionKind::Fade => tr("tr_fade"),
        TransitionKind::SlideLeft => tr("tr_slide_left"),
        TransitionKind::SlideUp => tr("tr_slide_up"),
        TransitionKind::Wipe => tr("tr_wipe"),
    }
}

pub fn show(app: &mut AstroApp, ui: &mut egui::Ui) {
    let studio = app.engine.shared.read().studio_mode;
    let vertical = app.profile.video.vertical_enabled;
    if !vertical && app.view != ViewMode::Landscape {
        app.view = ViewMode::Landscape;
    }

    // Toolbar.
    ui.horizontal(|ui| {
        if vertical {
            for (mode, label) in [
                (ViewMode::Landscape, "16:9".to_string()),
                (ViewMode::Portrait, "9:16".to_string()),
                (ViewMode::Both, tr("both").to_string()),
            ] {
                if pill_button(ui, &label, app.view == mode, vec2(64.0, 28.0)).clicked() {
                    app.view = mode;
                }
            }
            ui.add_space(12.0);
        }
        let mut t = app.engine.shared.read().collection.transition;
        let before = t;
        ui.label(RichText::new(icon::ARROWS_LEFT_RIGHT).color(TEXT_DIM));
        for k in TransitionKind::ALL {
            let w = pill_width(ui, transition_label(k), 64.0);
            if pill_button(ui, transition_label(k), t.kind == k, vec2(w, 28.0)).clicked() {
                t.kind = k;
            }
        }
        if t.kind != TransitionKind::Cut {
            ui.add(
                egui::DragValue::new(&mut t.duration_ms)
                    .range(100..=3000)
                    .speed(10)
                    .suffix(" ms"),
            );
        }
        if t != before {
            app.engine.shared.write().collection.transition = t;
            app.mark_collection_dirty();
        }
    });
    ui.add_space(6.0);

    let avail = ui.available_rect_before_wrap();
    ui.allocate_rect(avail, Sense::hover());
    let canvases: Vec<Canvas> = match app.view {
        ViewMode::Landscape => vec![Canvas::Landscape],
        ViewMode::Portrait => vec![Canvas::Portrait],
        ViewMode::Both => vec![Canvas::Landscape, Canvas::Portrait],
    };

    if studio {
        let canvas = canvases[0];
        let mid_w = 120.0;
        let half = (avail.width() - mid_w) / 2.0;
        let left = Rect::from_min_size(avail.min, vec2(half, avail.height()));
        let mid = Rect::from_min_size(pos2(left.right(), avail.top()), vec2(mid_w, avail.height()));
        let right = Rect::from_min_size(pos2(mid.right(), avail.top()), vec2(half, avail.height()));
        canvas_view(app, ui, canvas, left, true, true);
        canvas_view(app, ui, canvas, right, false, false);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(mid)
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        child.add_space(mid.height() / 2.0 - 30.0);
        let (tk, td) = app.transition();
        if primary_button(
            &mut child,
            tr("transition"),
            icon::ARROW_RIGHT,
            vec2(108.0, 40.0),
            (ACCENT, ACCENT2),
        )
        .on_hover_text("Space")
        .clicked()
        {
            app.engine.transition_to_preview(tk, td);
        }
        child.label(
            RichText::new(transition_label(tk))
                .color(TEXT_DIM)
                .size(12.0),
        );
    } else {
        // Split the area between the visible canvases, proportionally to
        // their aspect so both get a sensible size.
        let n = canvases.len();
        if n == 1 {
            canvas_view(app, ui, canvases[0], avail, true, false);
        } else {
            let (lw, lh) = app.canvas_size(Canvas::Landscape);
            let (pw, ph) = app.canvas_size(Canvas::Portrait);
            let la = lw as f32 / lh as f32;
            let pa = pw as f32 / ph as f32;
            let share = la / (la + pa);
            let left =
                Rect::from_min_size(avail.min, vec2(avail.width() * share - 6.0, avail.height()));
            let right = Rect::from_min_max(pos2(left.right() + 12.0, avail.top()), avail.max);
            canvas_view(app, ui, Canvas::Landscape, left, true, false);
            canvas_view(app, ui, Canvas::Portrait, right, true, false);
        }
    }
}

/// Draws one canvas (program or preview texture) fitted in `area`.
fn canvas_view(
    app: &mut AstroApp,
    ui: &mut egui::Ui,
    canvas: Canvas,
    area: Rect,
    editable: bool,
    is_preview: bool,
) {
    let (cw, ch) = app.canvas_size(canvas);
    let fit =
        astro_core::layout::fit_rect(cw as f32, ch as f32, area.width(), area.height() - 26.0);
    // Top-aligned, horizontally centred.
    let rect = Rect::from_min_size(area.min + vec2(fit.x, 26.0), vec2(fit.w, fit.h));
    let painter = ui.painter_at(area.expand(2.0));

    // Header label.
    let studio = app.engine.shared.read().studio_mode;
    let live = app.engine.is_streaming() && !is_preview;
    let title = if studio {
        if is_preview {
            tr("preview")
        } else {
            tr("program")
        }
    } else {
        match canvas {
            Canvas::Landscape => tr("canvas_landscape"),
            Canvas::Portrait => tr("canvas_portrait"),
        }
    };
    painter.text(
        pos2(rect.left() + 2.0, rect.top() - 14.0),
        egui::Align2::LEFT_CENTER,
        title.to_uppercase(),
        FontId::new(11.0, semibold()),
        TEXT_FAINT,
    );
    painter.text(
        pos2(rect.right() - 2.0, rect.top() - 14.0),
        egui::Align2::RIGHT_CENTER,
        format!("{cw}×{ch}"),
        FontId::new(11.0, semibold()),
        TEXT_FAINT,
    );

    // Glow behind the live program.
    if live {
        let t = ui.input(|i| i.time) as f32;
        let a = 0.25 + 0.15 * (t * 2.5).sin();
        painter.rect_filled(
            rect.expand(4.0),
            CornerRadius::same(R_MD),
            LIVE.gamma_multiply(a * 0.5),
        );
    }
    painter.rect_filled(rect, CornerRadius::same(R_SM), Color32::BLACK);
    let tex = app.textures.ids[canvas.index()].map(|(p, pv, _)| if is_preview { pv } else { p });
    match tex {
        Some(t) => {
            painter.image(
                t,
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                icon::MOON_STARS,
                FontId::proportional(40.0),
                TEXT_FAINT,
            );
        }
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(R_SM),
        Stroke::new(1.0, BORDER),
        egui::StrokeKind::Outside,
    );
    if live {
        // Bottom-right, where overlays rarely are.
        let label = format!("{} {}", icon::BROADCAST, tr("live"));
        let bw = ui
            .painter()
            .layout_no_wrap(label.clone(), FontId::new(11.0, bold()), Color32::WHITE)
            .size()
            .x
            + 20.0;
        let badge = Rect::from_min_size(rect.max - vec2(bw + 10.0, 32.0), vec2(bw, 22.0));
        painter.rect_filled(badge, CornerRadius::same(255), LIVE);
        painter.text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::new(11.0, bold()),
            Color32::WHITE,
        );
    }

    if !editable {
        return;
    }
    interact(app, ui, canvas, rect, (cw, ch));
}

fn interact(
    app: &mut AstroApp,
    ui: &mut egui::Ui,
    canvas: Canvas,
    rect: Rect,
    (cw, ch): (u32, u32),
) {
    let id = ui.scope_id().with(("canvas", canvas.index()));
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let scale = rect.width() / cw as f32;
    let to_canvas = |p: egui::Pos2| ((p.x - rect.left()) / scale, (p.y - rect.top()) / scale);
    let to_screen = |x: f32, y: f32| pos2(rect.left() + x * scale, rect.top() + y * scale);
    let scene_id = app.edited_scene();

    // Selection rectangle of the selected item on this canvas.
    let selected_rect = app.selected.and_then(|sel| {
        let s = app.engine.shared.read();
        let it = s
            .collection
            .scene(scene_id)?
            .items
            .iter()
            .find(|i| i.id == sel)?;
        let l = it.layout(canvas);
        l.visible.then_some((l.rect, it.locked))
    });

    if let Some(pos) = resp.interact_pointer_pos() {
        let (px, py) = to_canvas(pos);
        if resp.drag_started() {
            let handle_radius = 10.0 / scale;
            let mut started = None;
            if let (Some(sel), Some((r, locked))) = (app.selected, selected_rect) {
                if !locked {
                    if let Some(h) = handle_at(&r, px, py, handle_radius) {
                        started = Some(Drag {
                            item: sel,
                            canvas,
                            handle: Some(h),
                            start_rect: r,
                            start_pointer: (px, py),
                        });
                    }
                }
            }
            if started.is_none() {
                let s = app.engine.shared.read();
                if let Some(scene) = s.collection.scene(scene_id) {
                    // Keep the current selection if the press is inside it.
                    let target = match (app.selected, selected_rect) {
                        (Some(sel), Some((r, _))) if r.contains(px, py) => Some(sel),
                        _ => hit_test(scene, canvas, px, py),
                    };
                    if let Some(item) = target {
                        if let Some(it) = scene.items.iter().find(|i| i.id == item) {
                            if !it.locked {
                                started = Some(Drag {
                                    item,
                                    canvas,
                                    handle: None,
                                    start_rect: it.layout(canvas).rect,
                                    start_pointer: (px, py),
                                });
                            }
                        }
                        app.selected = Some(item);
                    }
                }
            }
            app.drag = started;
        }
        if let Some(d) = app.drag.filter(|d| d.canvas == canvas) {
            if resp.dragged() {
                let free = ui.input(|i| i.modifiers.shift);
                let (dx, dy) = (px - d.start_pointer.0, py - d.start_pointer.1);
                let (new_rect, guides) = match d.handle {
                    None => {
                        let moved = astro_core::model::Rect::new(
                            d.start_rect.x + dx,
                            d.start_rect.y + dy,
                            d.start_rect.w,
                            d.start_rect.h,
                        );
                        if ui.input(|i| i.modifiers.alt) {
                            (moved, (vec![], vec![]))
                        } else {
                            let (r, vx, hy) = snap_move(moved, cw as f32, ch as f32, 12.0 / scale);
                            (r, (vx, hy))
                        }
                    }
                    Some(h) => (resize(d.start_rect, h, px, py, !free), (vec![], vec![])),
                };
                app.guides = guides;
                let mut s = app.engine.shared.write();
                if let Some(it) = s
                    .collection
                    .scene_mut(scene_id)
                    .and_then(|sc| sc.items.iter_mut().find(|i| i.id == d.item))
                {
                    it.layout_mut(canvas).rect = new_rect;
                }
            }
        }
    }
    if resp.drag_stopped() {
        if app.drag.is_some() {
            app.mark_collection_dirty();
        }
        app.drag = None;
        app.guides = (vec![], vec![]);
    }
    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let (px, py) = to_canvas(pos);
            let s = app.engine.shared.read();
            app.selected = s
                .collection
                .scene(scene_id)
                .and_then(|sc| hit_test(sc, canvas, px, py));
        }
    }

    // Keyboard nudging.
    if resp.hovered() && !ui.ctx().egui_wants_keyboard_input() {
        if let Some(sel) = app.selected {
            let step = if ui.input(|i| i.modifiers.shift) {
                10.0
            } else {
                1.0
            };
            let (dx, dy) = ui.input(|i| {
                let mut d = (0.0, 0.0);
                if i.key_pressed(egui::Key::ArrowLeft) {
                    d.0 -= step;
                }
                if i.key_pressed(egui::Key::ArrowRight) {
                    d.0 += step;
                }
                if i.key_pressed(egui::Key::ArrowUp) {
                    d.1 -= step;
                }
                if i.key_pressed(egui::Key::ArrowDown) {
                    d.1 += step;
                }
                d
            });
            if dx != 0.0 || dy != 0.0 {
                let mut s = app.engine.shared.write();
                if let Some(it) = s
                    .collection
                    .scene_mut(scene_id)
                    .and_then(|sc| sc.items.iter_mut().find(|i| i.id == sel))
                {
                    if !it.locked {
                        let r = &mut it.layout_mut(canvas).rect;
                        r.x += dx;
                        r.y += dy;
                    }
                }
                drop(s);
                app.mark_collection_dirty();
            }
        }
    }

    // Overlay: guides, selection box and handles.
    let painter = ui.painter_at(rect);
    for x in &app.guides.0 {
        painter.line_segment(
            [to_screen(*x, 0.0), to_screen(*x, ch as f32)],
            Stroke::new(1.0, ACCENT2),
        );
    }
    for y in &app.guides.1 {
        painter.line_segment(
            [to_screen(0.0, *y), to_screen(cw as f32, *y)],
            Stroke::new(1.0, ACCENT2),
        );
    }
    // Hover outline.
    if let Some(hp) = resp.hover_pos() {
        let (px, py) = to_canvas(hp);
        let s = app.engine.shared.read();
        if let Some(sc) = s.collection.scene(scene_id) {
            if let Some(h) = hit_test(sc, canvas, px, py) {
                if Some(h) != app.selected {
                    if let Some(it) = sc.items.iter().find(|i| i.id == h) {
                        let r = it.layout(canvas).rect;
                        painter.rect_stroke(
                            Rect::from_min_max(
                                to_screen(r.x, r.y),
                                to_screen(r.right(), r.bottom()),
                            ),
                            CornerRadius::ZERO,
                            Stroke::new(1.0, Color32::WHITE.gamma_multiply(0.35)),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
            }
        }
    }
    let selected_rect = app.selected.and_then(|sel| {
        let s = app.engine.shared.read();
        let it = s
            .collection
            .scene(scene_id)?
            .items
            .iter()
            .find(|i| i.id == sel)?;
        let l = it.layout(canvas);
        l.visible.then_some((l.rect, it.locked))
    });
    if let Some((r, locked)) = selected_rect {
        let sr = Rect::from_min_max(to_screen(r.x, r.y), to_screen(r.right(), r.bottom()));
        let color = if locked { TEXT_DIM } else { ACCENT };
        painter.rect_stroke(
            sr,
            CornerRadius::ZERO,
            Stroke::new(2.0, color),
            egui::StrokeKind::Outside,
        );
        if !locked {
            for h in Handle::ALL {
                let (hx, hy) = h.position(&r);
                let c = to_screen(hx, hy);
                painter.circle_filled(c, 5.5, Color32::WHITE);
                painter.circle_stroke(c, 5.5, Stroke::new(2.0, ACCENT));
            }
            // Cursor hints.
            if let Some(hp) = resp.hover_pos() {
                let (px, py) = to_canvas(hp);
                if let Some(h) = handle_at(&r, px, py, 10.0 / scale) {
                    ui.ctx().set_cursor_icon(match h {
                        Handle::TopLeft | Handle::BottomRight => egui::CursorIcon::ResizeNwSe,
                        _ => egui::CursorIcon::ResizeNeSw,
                    });
                } else if r.contains(px, py) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
                }
            }
        }
    }
}
