//! AstroStream look: near-black surfaces, magenta→violet accent gradient
//! (the AstroTune family), Inter typography and soft rounded shapes.

use eframe::egui::{
    self, epaint, pos2, vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(12, 12, 14);
pub const PANEL: Color32 = Color32::from_rgb(20, 20, 23);
pub const CARD: Color32 = Color32::from_rgb(29, 29, 33);
pub const CARD_HOVER: Color32 = Color32::from_rgb(38, 38, 43);
pub const CARD_ACTIVE: Color32 = Color32::from_rgb(46, 46, 52);
pub const BORDER: Color32 = Color32::from_rgb(44, 44, 50);
pub const TEXT: Color32 = Color32::from_rgb(242, 242, 243);
pub const TEXT_DIM: Color32 = Color32::from_rgb(154, 154, 160);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(96, 96, 104);
pub const ACCENT: Color32 = Color32::from_rgb(255, 20, 147);
pub const ACCENT2: Color32 = Color32::from_rgb(150, 40, 255);
pub const LIVE: Color32 = Color32::from_rgb(255, 59, 92);
pub const GREEN: Color32 = Color32::from_rgb(52, 211, 153);
pub const YELLOW: Color32 = Color32::from_rgb(251, 191, 36);

pub const R_SM: u8 = 8;
pub const R_MD: u8 = 12;
pub const R_LG: u8 = 16;

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        m(a.r(), b.r()),
        m(a.g(), b.g()),
        m(a.b(), b.b()),
        m(a.a(), b.a()),
    )
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
    };
    add(&mut fonts, "inter", crate::engine::text::FONT_REGULAR);
    add(
        &mut fonts,
        "inter-semibold",
        crate::engine::text::FONT_SEMIBOLD,
    );
    add(&mut fonts, "inter-bold", crate::engine::text::FONT_BOLD);
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    add(
        &mut fonts,
        "noto-emoji",
        epaint_default_fonts::NOTO_EMOJI_REGULAR,
    );
    // The bundled Inter files have their Private-Use-Area glyphs stripped
    // (see assets/fonts/README.md) so they never shadow the Phosphor icons.
    let fallback: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|f| f != "phosphor")
        .collect();
    for (fam, main) in [
        (FontFamily::Proportional, "inter"),
        (bold(), "inter-bold"),
        (semibold(), "inter-semibold"),
    ] {
        let mut v = vec![
            main.to_string(),
            "phosphor".to_string(),
            "noto-emoji".to_string(),
        ];
        v.extend(fallback.iter().cloned());
        fonts.families.insert(fam, v);
    }
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        use egui::TextStyle as T;
        style.text_styles = [
            (T::Small, FontId::new(11.5, FontFamily::Proportional)),
            (T::Body, FontId::new(13.5, FontFamily::Proportional)),
            (T::Button, FontId::new(13.5, semibold())),
            (T::Heading, FontId::new(20.0, bold())),
            (T::Monospace, FontId::new(12.5, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size = vec2(36.0, 28.0);
        style.spacing.slider_width = 160.0;
        style.spacing.combo_width = 180.0;
        style.spacing.scroll.floating = true;
        style.animation_time = 0.16;

        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::from_rgb(16, 16, 19);
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = ACCENT.gamma_multiply(0.55);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.window_corner_radius = CornerRadius::same(R_LG);
        v.menu_corner_radius = CornerRadius::same(R_MD);
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_shadow = epaint::Shadow {
            offset: [0, 12],
            blur: 40,
            spread: 0,
            color: Color32::from_black_alpha(140),
        };
        v.popup_shadow = v.window_shadow;
        v.slider_trailing_fill = true;
        for (w, fill, stroke) in [
            (&mut v.widgets.noninteractive, PANEL, BORDER),
            (&mut v.widgets.inactive, CARD, Color32::TRANSPARENT),
            (
                &mut v.widgets.hovered,
                CARD_HOVER,
                Color32::from_rgb(60, 60, 68),
            ),
            (&mut v.widgets.active, CARD_ACTIVE, ACCENT),
            (&mut v.widgets.open, CARD_ACTIVE, BORDER),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, stroke);
            w.corner_radius = CornerRadius::same(R_SM);
            w.expansion = 0.0;
        }
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_DIM);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    });
}

/// Filled convex rounded rect with a left→right colour gradient.
pub fn gradient_rect(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    left: Color32,
    right: Color32,
) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let mut pts = Vec::new();
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    for (c, start) in corners {
        for i in 0..=8 {
            let a = (start + i as f32 * 90.0 / 8.0).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    let mut mesh = egui::Mesh::default();
    let color_at = |p: egui::Pos2| lerp(left, right, (p.x - rect.left()) / rect.width().max(1.0));
    mesh.colored_vertex(rect.center(), color_at(rect.center()));
    for p in &pts {
        mesh.colored_vertex(*p, color_at(*p));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The AstroStream mark: a crescent moon with a broadcast dot.
pub fn logo(painter: &egui::Painter, center: egui::Pos2, size: f32) {
    let r = size * 0.5;
    // Crescent from many small gradient discs along an arc.
    let steps = 40;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let a = (110.0 + t * 250.0f32).to_radians();
        let p = center + vec2(a.cos(), a.sin()) * r * 0.62;
        let w = r * (0.16 + 0.18 * (1.0 - (t * 2.0 - 1.0).abs()));
        painter.circle_filled(p, w, lerp(ACCENT2, ACCENT, t));
    }
    painter.circle_filled(center + vec2(r * 0.42, -r * 0.42), r * 0.2, ACCENT);
    painter.circle_stroke(
        center + vec2(r * 0.42, -r * 0.42),
        r * 0.36,
        Stroke::new(r * 0.07, ACCENT.gamma_multiply(0.6)),
    );
}

/// Pill button with gradient (primary action).
pub fn primary_button(
    ui: &mut Ui,
    text: &str,
    icon: &str,
    size: Vec2,
    colors: (Color32, Color32),
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let press = if resp.is_pointer_button_down_on() {
        0.97
    } else {
        1.0
    };
    let r = Rect::from_center_size(rect.center(), rect.size() * press);
    let (a, b) = colors;
    let a = lerp(a, Color32::WHITE, hover * 0.12);
    let b = lerp(b, Color32::WHITE, hover * 0.12);
    if hover > 0.0 {
        ui.painter().rect_filled(
            r.expand(3.0 * hover),
            CornerRadius::same(255),
            a.gamma_multiply(0.18 * hover),
        );
    }
    gradient_rect(ui.painter(), r, r.height() / 2.0, a, b);
    let label = if icon.is_empty() {
        text.to_string()
    } else {
        format!("{icon}  {text}")
    };
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::new(14.0, bold()),
        Color32::WHITE,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Width a pill needs for `text` (at least `min`).
pub fn pill_width(ui: &Ui, text: &str, min: f32) -> f32 {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::new(13.0, semibold()), TEXT);
    (g.size().x + 26.0).max(min)
}

/// Rounded secondary pill button.
pub fn pill_button(ui: &mut Ui, text: &str, active: bool, size: Vec2) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let on = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("a"), active, 0.18);
    let fill = lerp(
        lerp(CARD, CARD_HOVER, hover),
        ACCENT.gamma_multiply(0.22),
        on,
    );
    ui.painter().rect(
        rect,
        CornerRadius::same(255),
        fill,
        Stroke::new(1.0, lerp(Color32::TRANSPARENT, ACCENT, on)),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::new(13.0, semibold()),
        lerp(TEXT_DIM, TEXT, hover.max(on)),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Square icon button.
pub fn icon_button(ui: &mut Ui, icon: &str, tip: &str, active: bool) -> Response {
    icon_button_sized(ui, icon, tip, active, 28.0)
}

pub fn icon_button_sized(ui: &mut Ui, icon: &str, tip: &str, active: bool, s: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(s, s), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    if hover > 0.0 || active {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(R_SM),
            if active {
                ACCENT.gamma_multiply(0.2 + 0.1 * hover)
            } else {
                CARD_HOVER.gamma_multiply(hover)
            },
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        FontId::proportional(s * 0.58),
        if active {
            ACCENT
        } else {
            lerp(TEXT_DIM, TEXT, hover)
        },
    );
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    }
}

/// iOS-style toggle switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let size = vec2(38.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.15);
    let fill = lerp(Color32::from_rgb(58, 58, 64), ACCENT, t);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(255), fill);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), 8.0, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Labelled toggle row.
pub fn toggle_row(ui: &mut Ui, label: &str, on: &mut bool) -> Response {
    ui.horizontal(|ui| {
        let r = toggle(ui, on);
        ui.label(label);
        r
    })
    .inner
}

/// Small uppercase section title.
pub fn section_title(ui: &mut Ui, text: &str) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .font(FontId::new(11.0, semibold()))
            .color(TEXT_FAINT)
            .extra_letter_spacing(1.2),
    );
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(R_MD))
        .inner_margin(egui::Margin::same(12))
}

/// Horizontal stereo level meter.
pub fn meter(
    ui: &mut Ui,
    width: f32,
    readings: &[astro_core::audio::meter::MeterReading; 2],
    muted: bool,
) {
    use astro_core::audio::meter::meter_position;
    let (rect, _) = ui.allocate_exact_size(vec2(width, 12.0), Sense::hover());
    let p = ui.painter();
    for (i, r) in readings.iter().enumerate() {
        let bar = Rect::from_min_size(
            rect.min + vec2(0.0, i as f32 * 7.0),
            vec2(rect.width(), 5.0),
        );
        p.rect_filled(bar, CornerRadius::same(3), Color32::from_rgb(40, 40, 46));
        let level = meter_position(r.peak_db);
        if level > 0.0 {
            let filled = Rect::from_min_size(bar.min, vec2(bar.width() * level, bar.height()));
            let (a, b) = if muted {
                (TEXT_FAINT, TEXT_FAINT)
            } else {
                (
                    GREEN,
                    lerp(GREEN, if r.peak_db > -6.0 { LIVE } else { YELLOW }, level),
                )
            };
            gradient_rect(p, filled, 2.5, a, b);
        }
        let hold = meter_position(r.hold_db);
        if hold > 0.02 {
            let x = bar.left() + bar.width() * hold;
            p.line_segment(
                [pos2(x, bar.top()), pos2(x, bar.bottom())],
                Stroke::new(2.0, if r.hold_db > -1.0 { LIVE } else { TEXT }),
            );
        }
    }
}

/// Formats seconds as H:MM:SS / MM:SS.
pub fn clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn clock_format() {
        assert_eq!(super::clock(5), "00:05");
        assert_eq!(super::clock(3725), "1:02:05");
    }
}
