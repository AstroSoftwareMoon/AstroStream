//! CPU text rasterisation for text sources, alerts and captions.

use super::frames::Frame;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use astro_core::model::TextStyle;
use std::sync::OnceLock;

pub const FONT_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
pub const FONT_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");
pub const FONT_BOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-Bold.ttf");

fn font(bold: bool) -> &'static FontRef<'static> {
    static R: OnceLock<FontRef<'static>> = OnceLock::new();
    static B: OnceLock<FontRef<'static>> = OnceLock::new();
    if bold {
        B.get_or_init(|| FontRef::try_from_slice(FONT_BOLD).expect("bundled font"))
    } else {
        R.get_or_init(|| FontRef::try_from_slice(FONT_REGULAR).expect("bundled font"))
    }
}

fn emoji() -> &'static FontRef<'static> {
    static E: OnceLock<FontRef<'static>> = OnceLock::new();
    E.get_or_init(|| {
        FontRef::try_from_slice(epaint_default_fonts::NOTO_EMOJI_REGULAR)
            .expect("bundled emoji font")
    })
}

/// Font that has a glyph for `ch`: Inter first, then Noto Emoji.
fn font_for(ch: char, bold: bool) -> &'static FontRef<'static> {
    let f = font(bold);
    if ch.is_whitespace() || f.glyph_id(ch).0 != 0 {
        return f;
    }
    let e = emoji();
    if e.glyph_id(ch).0 != 0 {
        e
    } else {
        f
    }
}

/// Simple RGBA canvas with straight alpha and "over" blending.
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            px: vec![0; (w * h * 4) as usize],
        }
    }

    #[allow(clippy::needless_range_loop)]
    pub fn blend(&mut self, x: i32, y: i32, c: [u8; 4], cov: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let a = (c[3] as f32 / 255.0) * cov.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        let da = self.px[i + 3] as f32 / 255.0;
        let oa = a + da * (1.0 - a);
        for k in 0..3 {
            let s = c[k] as f32;
            let d = self.px[i + k] as f32;
            self.px[i + k] = if oa > 0.0 {
                ((s * a + d * da * (1.0 - a)) / oa).round() as u8
            } else {
                0
            };
        }
        self.px[i + 3] = (oa * 255.0).round() as u8;
    }

    /// Filled rounded rectangle with anti-aliased corners.
    pub fn rounded_rect(&mut self, x0: f32, y0: f32, w: f32, h: f32, r: f32, c: [u8; 4]) {
        let r = r.min(w / 2.0).min(h / 2.0);
        for y in y0.floor() as i32..(y0 + h).ceil() as i32 {
            for x in x0.floor() as i32..(x0 + w).ceil() as i32 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let cx = px.clamp(x0 + r, x0 + w - r);
                let cy = py.clamp(y0 + r, y0 + h - r);
                let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                let cov = (r - d + 0.5).clamp(0.0, 1.0);
                let inside_x = (px - x0).min(x0 + w - px).clamp(0.0, 1.0);
                let inside_y = (py - y0).min(y0 + h - py).clamp(0.0, 1.0);
                self.blend(x, y, c, cov * inside_x.min(1.0) * inside_y.min(1.0));
            }
        }
    }

    /// Horizontal gradient fill (used for alert accents).
    #[allow(clippy::too_many_arguments)]
    pub fn gradient_rect(
        &mut self,
        x0: f32,
        y0: f32,
        w: f32,
        h: f32,
        r: f32,
        a: [u8; 4],
        b: [u8; 4],
    ) {
        let r = r.min(w / 2.0).min(h / 2.0);
        for y in y0.floor() as i32..(y0 + h).ceil() as i32 {
            for x in x0.floor() as i32..(x0 + w).ceil() as i32 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let cx = px.clamp(x0 + r, x0 + w - r);
                let cy = py.clamp(y0 + r, y0 + h - r);
                let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                let cov = (r - d + 0.5).clamp(0.0, 1.0);
                let t = ((px - x0) / w).clamp(0.0, 1.0);
                let c = [
                    (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t) as u8,
                    (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t) as u8,
                    (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t) as u8,
                    (a[3] as f32 + (b[3] as f32 - a[3] as f32) * t) as u8,
                ];
                self.blend(x, y, c, cov);
            }
        }
    }

    /// Copies an RGBA image scaled to fit `w`×`h` at (x, y).
    pub fn draw_image(&mut self, img: &image::RgbaImage, x: i32, y: i32, w: u32, h: u32) {
        let scaled = image::imageops::resize(
            img,
            w.max(1),
            h.max(1),
            image::imageops::FilterType::Triangle,
        );
        for (ix, iy, p) in scaled.enumerate_pixels() {
            self.blend(x + ix as i32, y + iy as i32, p.0, 1.0);
        }
    }

    pub fn into_frame(self) -> Frame {
        Frame::rgba(self.w, self.h, self.px)
    }
}

/// Lays out lines and returns (width, height, line height, ascent).
pub fn measure(text: &str, size: f32, bold: bool) -> (f32, f32, f32, f32) {
    let scale = PxScale::from(size);
    let f = font(bold).as_scaled(scale);
    let line_h = f.height() + f.line_gap();
    let mut max_w: f32 = 0.0;
    let mut lines = 0;
    for line in text.split('\n') {
        lines += 1;
        let mut w = 0.0;
        let mut prev: Option<(ab_glyph::GlyphId, *const FontRef<'static>)> = None;
        for ch in line.chars() {
            let fr = font_for(ch, bold);
            let sf = fr.as_scaled(scale);
            let id = sf.glyph_id(ch);
            if let Some((p, pf)) = prev {
                if std::ptr::eq(pf, fr) {
                    w += sf.kern(p, id);
                }
            }
            w += sf.h_advance(id);
            prev = Some((id, fr as *const _));
        }
        max_w = max_w.max(w);
    }
    (max_w, line_h * lines.max(1) as f32, line_h, f.ascent())
}

#[allow(clippy::too_many_arguments)]
/// Draws text with its top-left at (x, y).
pub fn draw_text(
    c: &mut Canvas,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    bold: bool,
    color: [u8; 4],
) {
    let scale = PxScale::from(size);
    let f = font(bold).as_scaled(scale);
    let line_h = f.height() + f.line_gap();
    for (li, line) in text.split('\n').enumerate() {
        let mut caret = ab_glyph::point(x, y + f.ascent() + li as f32 * line_h);
        let mut prev: Option<(ab_glyph::GlyphId, *const FontRef<'static>)> = None;
        for ch in line.chars() {
            let fr = font_for(ch, bold);
            let sf = fr.as_scaled(scale);
            let id = sf.glyph_id(ch);
            if let Some((p, pf)) = prev {
                if std::ptr::eq(pf, fr) {
                    caret.x += sf.kern(p, id);
                }
            }
            let g = id.with_scale_and_position(scale, caret);
            caret.x += sf.h_advance(id);
            prev = Some((id, fr as *const _));
            if let Some(o) = fr.outline_glyph(g) {
                let b = o.px_bounds();
                o.draw(|gx, gy, cov| {
                    c.blend(
                        b.min.x as i32 + gx as i32,
                        b.min.y as i32 + gy as i32,
                        color,
                        cov,
                    );
                });
            }
        }
    }
}

/// Renders a text source to a tightly sized RGBA frame.
pub fn render_text(text: &str, style: &TextStyle) -> Frame {
    if text.trim().is_empty() {
        // Nothing to show: transparent, so no empty background pill.
        return Frame::solid(2, 2, [0, 0, 0, 0]);
    }
    let size = style.size.clamp(8.0, 400.0);
    let (tw, th, _, _) = measure(text, size, style.bold);
    let pad = if style.background[3] > 0 {
        size * 0.35
    } else {
        size * 0.12
    };
    let outline = if style.outline {
        (size / 14.0).max(1.5)
    } else {
        0.0
    };
    let w = (tw + pad * 2.0 + outline * 2.0).ceil().max(2.0) as u32;
    let h = (th + pad * 2.0 + outline * 2.0).ceil().max(2.0) as u32;
    let mut c = Canvas::new(w, h);
    if style.background[3] > 0 {
        c.rounded_rect(0.0, 0.0, w as f32, h as f32, size * 0.3, style.background);
    }
    let (x, y) = (pad + outline, pad + outline);
    if style.outline {
        let o = outline;
        let steps = 12;
        for i in 0..steps {
            let a = i as f32 / steps as f32 * std::f32::consts::TAU;
            draw_text(
                &mut c,
                text,
                x + a.cos() * o,
                y + a.sin() * o,
                size,
                style.bold,
                [0, 0, 0, 200],
            );
        }
    }
    draw_text(&mut c, text, x, y, size, style.bold, style.color);
    c.into_frame()
}

/// Renders an alert card: gradient accent bar, optional image, headline and
/// message. The frame is always 800×300 (stable layout); the card is drawn
/// at the top and sized to its content.
pub fn render_alert(
    headline: &str,
    message: Option<&str>,
    accent: [u8; 4],
    image: Option<&image::RgbaImage>,
) -> Frame {
    let (w, h) = (800u32, 300u32);
    let mut c = Canvas::new(w, h);
    let message = message
        .map(|m| m.chars().take(90).collect::<String>())
        .filter(|m| !m.trim().is_empty());
    let img_h = if image.is_some() { 110.0 } else { 0.0 };
    let mut size = 44.0;
    while size > 20.0 && measure(headline, size, true).0 > w as f32 - 90.0 {
        size -= 2.0;
    }
    let mut ms = 26.0;
    if let Some(m) = &message {
        while ms > 15.0 && measure(m, ms, false).0 > w as f32 - 90.0 {
            ms -= 1.0;
        }
    }
    let pad = 26.0;
    let text_h = size * 1.25 + if message.is_some() { ms * 1.5 } else { 0.0 };
    let card_y = if img_h > 0.0 { img_h * 0.55 } else { 6.0 };
    let card_h = (pad * 2.0 + text_h + if img_h > 0.0 { img_h * 0.45 } else { 0.0 })
        .min(h as f32 - card_y - 8.0);
    c.rounded_rect(
        14.0,
        card_y + 8.0,
        w as f32 - 28.0,
        card_h,
        26.0,
        [0, 0, 0, 80],
    );
    c.rounded_rect(
        10.0,
        card_y,
        w as f32 - 20.0,
        card_h,
        26.0,
        [16, 16, 20, 240],
    );
    let accent2 = [
        (accent[0] as u16 / 2 + 70) as u8,
        (accent[1] as u16 / 3) as u8,
        255u8,
        accent[3],
    ];
    c.gradient_rect(10.0, card_y, w as f32 - 20.0, 8.0, 4.0, accent, accent2);
    if let Some(img) = image {
        let aspect = img.width() as f32 / img.height().max(1) as f32;
        let ih = img_h as u32;
        let iw = (ih as f32 * aspect) as u32;
        c.draw_image(img, ((w - iw.min(w)) / 2) as i32, 0, iw.min(w), ih);
    }
    let top = card_y + pad + if img_h > 0.0 { img_h * 0.45 } else { 0.0 };
    let (tw, _, _, _) = measure(headline, size, true);
    draw_text(
        &mut c,
        headline,
        (w as f32 - tw) / 2.0,
        top,
        size,
        true,
        [255, 255, 255, 255],
    );
    if let Some(m) = &message {
        let (mw, _, _, _) = measure(m, ms, false);
        draw_text(
            &mut c,
            m,
            (w as f32 - mw) / 2.0,
            top + size * 1.3,
            ms,
            false,
            [205, 205, 215, 255],
        );
    }
    c.into_frame()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_frame_has_ink() {
        let f = render_text("Hola AstroStream", &TextStyle::default());
        assert!(f.w > 200 && f.h > 40);
        let opaque = f
            .data
            .chunks(4)
            .filter(|p| p[3] > 200 && p[0] > 200)
            .count();
        assert!(opaque > 500, "white glyph pixels: {opaque}");
    }

    #[test]
    fn emoji_fall_back_and_empty_text_is_transparent() {
        let with = measure("hi 💜", 40.0, false).0;
        let without = measure("hi ", 40.0, false).0;
        assert!(with > without + 10.0, "emoji has an advance");
        let f = render_text(
            "   ",
            &TextStyle {
                background: [255, 0, 0, 255],
                ..Default::default()
            },
        );
        assert!(f.data.iter().skip(3).step_by(4).all(|a| *a == 0));
    }

    #[test]
    fn multiline_is_taller() {
        let one = measure("a", 40.0, false).1;
        let two = measure("a\nb", 40.0, false).1;
        assert!((two - 2.0 * one).abs() < 0.01);
    }

    #[test]
    fn alert_card_renders() {
        let f = render_alert(
            "Luna just subscribed!",
            Some("Love the stream"),
            [255, 20, 147, 255],
            None,
        );
        assert_eq!((f.w, f.h), (800, 300));
        // Accent bar at the top-left of the card is pink.
        let i = ((8 * 800 + 60) * 4) as usize;
        assert!(
            f.data[i] > 200 && f.data[i + 2] > 100,
            "{:?}",
            &f.data[i..i + 4]
        );
    }
}
