//! Geometry helpers for the scene editor and compositor: fitting, hit testing,
//! drag/resize with snapping, and transition easing.

use crate::model::{Canvas, Crop, Id, Rect, Scene};

/// Largest rect with the source aspect ratio that fits in `w`×`h`, centred.
pub fn fit_rect(src_w: f32, src_h: f32, w: f32, h: f32) -> Rect {
    if src_w <= 0.0 || src_h <= 0.0 {
        return Rect::new(0.0, 0.0, w, h);
    }
    let scale = (w / src_w).min(h / src_h);
    let (rw, rh) = (src_w * scale, src_h * scale);
    Rect::new((w - rw) / 2.0, (h - rh) / 2.0, rw, rh)
}

/// Smallest rect with the source aspect ratio that covers `w`×`h`, centred.
pub fn fill_rect(src_w: f32, src_h: f32, w: f32, h: f32) -> Rect {
    if src_w <= 0.0 || src_h <= 0.0 {
        return Rect::new(0.0, 0.0, w, h);
    }
    let scale = (w / src_w).max(h / src_h);
    let (rw, rh) = (src_w * scale, src_h * scale);
    Rect::new((w - rw) / 2.0, (h - rh) / 2.0, rw, rh)
}

/// Normalised UV rectangle (u0, v0, u1, v1) of the visible part of a source
/// after cropping.
pub fn crop_uv(crop: &Crop, src_w: u32, src_h: u32) -> [f32; 4] {
    if src_w == 0 || src_h == 0 {
        return [0.0, 0.0, 1.0, 1.0];
    }
    let (w, h) = (src_w as f32, src_h as f32);
    let u0 = (crop.left as f32 / w).clamp(0.0, 1.0);
    let v0 = (crop.top as f32 / h).clamp(0.0, 1.0);
    let u1 = (1.0 - crop.right as f32 / w).clamp(u0, 1.0);
    let v1 = (1.0 - crop.bottom as f32 / h).clamp(v0, 1.0);
    [u0, v0, u1, v1]
}

/// Topmost visible, unlocked item under the point.
pub fn hit_test(scene: &Scene, canvas: Canvas, x: f32, y: f32) -> Option<Id> {
    scene
        .items
        .iter()
        .rev()
        .find(|i| {
            let l = i.layout(canvas);
            l.visible && l.rect.contains(x, y)
        })
        .map(|i| i.id)
}

/// Resize handles of a selected item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Handle {
    pub const ALL: [Handle; 4] = [
        Handle::TopLeft,
        Handle::TopRight,
        Handle::BottomLeft,
        Handle::BottomRight,
    ];
    pub fn position(self, r: &Rect) -> (f32, f32) {
        match self {
            Handle::TopLeft => (r.x, r.y),
            Handle::TopRight => (r.right(), r.y),
            Handle::BottomLeft => (r.x, r.bottom()),
            Handle::BottomRight => (r.right(), r.bottom()),
        }
    }
}

/// Returns the handle within `radius` canvas pixels of the point.
pub fn handle_at(r: &Rect, x: f32, y: f32, radius: f32) -> Option<Handle> {
    Handle::ALL.into_iter().find(|h| {
        let (hx, hy) = h.position(r);
        (hx - x).abs() <= radius && (hy - y).abs() <= radius
    })
}

/// Snaps a moved rect to canvas edges and centre lines when within
/// `threshold` pixels. Returns the snapped rect and the guides that fired
/// (vertical x positions, horizontal y positions) for drawing.
pub fn snap_move(r: Rect, cw: f32, ch: f32, threshold: f32) -> (Rect, Vec<f32>, Vec<f32>) {
    let mut out = r;
    let mut vx = Vec::new();
    let mut hy = Vec::new();
    // Candidate offsets on X: left edge, centre, right edge against 0, cw/2, cw.
    let xs = [(r.x, 0.0), (r.x + r.w / 2.0, cw / 2.0), (r.right(), cw)];
    if let Some((cur, target)) = xs
        .iter()
        .copied()
        .filter(|(c, t)| (c - t).abs() <= threshold)
        .min_by(|a, b| (a.0 - a.1).abs().total_cmp(&(b.0 - b.1).abs()))
    {
        out.x += target - cur;
        vx.push(target);
    }
    let ys = [(r.y, 0.0), (r.y + r.h / 2.0, ch / 2.0), (r.bottom(), ch)];
    if let Some((cur, target)) = ys
        .iter()
        .copied()
        .filter(|(c, t)| (c - t).abs() <= threshold)
        .min_by(|a, b| (a.0 - a.1).abs().total_cmp(&(b.0 - b.1).abs()))
    {
        out.y += target - cur;
        hy.push(target);
    }
    (out, vx, hy)
}

/// Resizes `r` by dragging `handle` to (x, y). With `keep_aspect` the opposite
/// corner stays fixed and the aspect ratio of `r` is preserved.
pub fn resize(r: Rect, handle: Handle, x: f32, y: f32, keep_aspect: bool) -> Rect {
    const MIN: f32 = 8.0;
    let (ax, ay) = match handle {
        Handle::TopLeft => (r.right(), r.bottom()),
        Handle::TopRight => (r.x, r.bottom()),
        Handle::BottomLeft => (r.right(), r.y),
        Handle::BottomRight => (r.x, r.y),
    };
    let mut w = (x - ax).abs().max(MIN);
    let mut h = (y - ay).abs().max(MIN);
    if keep_aspect && r.w > 0.0 && r.h > 0.0 {
        let aspect = r.w / r.h;
        // Follow whichever axis the pointer moved further along.
        if w / aspect > h {
            h = w / aspect;
        } else {
            w = h * aspect;
        }
    }
    let nx = match handle {
        Handle::TopLeft | Handle::BottomLeft => ax - w,
        _ => ax,
    };
    let ny = match handle {
        Handle::TopLeft | Handle::TopRight => ay - h,
        _ => ay,
    };
    Rect::new(nx, ny, w, h)
}

/// Smooth ease-in-out (cubic) used by all transitions and UI animations.
pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// Progress of a transition started at `start_ms`, eased, in 0..=1.
pub fn transition_progress(start_ms: f64, now_ms: f64, duration_ms: u32) -> f32 {
    if duration_ms == 0 {
        return 1.0;
    }
    ease_in_out(((now_ms - start_ms) / duration_ms as f64) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ItemLayout, SceneItem};

    #[test]
    fn fit_and_fill() {
        let r = fit_rect(1280.0, 720.0, 1920.0, 1080.0);
        assert_eq!(r, Rect::new(0.0, 0.0, 1920.0, 1080.0));
        let r = fit_rect(1920.0, 1080.0, 1080.0, 1920.0);
        assert_eq!(r.w, 1080.0);
        assert!((r.h - 607.5).abs() < 0.01);
        let r = fill_rect(1920.0, 1080.0, 1080.0, 1920.0);
        assert_eq!(r.h, 1920.0);
        assert!(r.x < 0.0);
    }

    #[test]
    fn crop_to_uv() {
        let uv = crop_uv(
            &Crop {
                left: 100,
                top: 0,
                right: 100,
                bottom: 50,
            },
            1000,
            500,
        );
        assert_eq!(uv, [0.1, 0.0, 0.9, 0.9]);
        // Over-cropping never inverts the rect.
        let uv = crop_uv(
            &Crop {
                left: 800,
                top: 0,
                right: 800,
                bottom: 0,
            },
            1000,
            500,
        );
        assert!(uv[2] >= uv[0]);
    }

    fn item(id: u64, rect: Rect, visible: bool) -> SceneItem {
        SceneItem {
            id,
            source: id,
            locked: false,
            crop: Crop::default(),
            landscape: ItemLayout { rect, visible },
            portrait: ItemLayout { rect, visible },
        }
    }

    #[test]
    fn hit_test_picks_topmost_visible() {
        let mut scene = Scene::new("s", 0);
        scene
            .items
            .push(item(1, Rect::new(0.0, 0.0, 100.0, 100.0), true));
        scene
            .items
            .push(item(2, Rect::new(50.0, 50.0, 100.0, 100.0), true));
        scene
            .items
            .push(item(3, Rect::new(60.0, 60.0, 10.0, 10.0), false));
        assert_eq!(hit_test(&scene, Canvas::Landscape, 65.0, 65.0), Some(2));
        assert_eq!(hit_test(&scene, Canvas::Landscape, 10.0, 10.0), Some(1));
        assert_eq!(hit_test(&scene, Canvas::Landscape, 500.0, 500.0), None);
    }

    #[test]
    fn snapping_to_edges_and_centre() {
        let (r, vx, hy) = snap_move(Rect::new(6.0, 533.0, 100.0, 20.0), 1920.0, 1080.0, 10.0);
        assert_eq!(r.x, 0.0);
        assert_eq!(r.y, 530.0); // centre 543 → 540
        assert_eq!(vx, vec![0.0]);
        assert_eq!(hy, vec![540.0]);
        let (r, vx, _) = snap_move(Rect::new(300.0, 300.0, 100.0, 20.0), 1920.0, 1080.0, 10.0);
        assert_eq!(r.x, 300.0);
        assert!(vx.is_empty());
    }

    #[test]
    fn resize_keeps_aspect_and_anchor() {
        let r = Rect::new(100.0, 100.0, 160.0, 90.0);
        let n = resize(r, Handle::BottomRight, 420.0, 150.0, true);
        assert_eq!((n.x, n.y), (100.0, 100.0));
        assert!((n.w / n.h - 16.0 / 9.0).abs() < 1e-3);
        assert_eq!(n.w, 320.0);
        let n = resize(r, Handle::TopLeft, 0.0, 0.0, false);
        assert_eq!(n.right(), r.right());
        assert_eq!(n.bottom(), r.bottom());
        assert_eq!((n.w, n.h), (260.0, 190.0));
    }

    #[test]
    fn easing_is_monotonic_and_bounded() {
        let mut last = -1.0;
        for i in 0..=100 {
            let v = ease_in_out(i as f32 / 100.0);
            assert!(v >= last);
            last = v;
        }
        assert_eq!(ease_in_out(0.0), 0.0);
        assert_eq!(ease_in_out(1.0), 1.0);
        assert_eq!(transition_progress(0.0, 50.0, 0), 1.0);
        assert!(transition_progress(0.0, 200.0, 400) > 0.4);
    }
}
