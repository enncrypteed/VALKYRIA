//! Scrolling card view shared by the Wardrobe and HUD library.
//! Positions are in rows so resizing keeps the same items in view.
use super::{
    HitRegion, OverlayInput, OverlayUiState,
    canvas::{Canvas, clip_quads_y},
    motion::alpha,
};
#[derive(Clone, Debug, Default)]
pub(super) struct Scroll {
    pub target: f32,
    grab: Option<f32>,
}
#[derive(Clone, Debug, Default)]
pub(super) struct View {
    pub bounds: [f32; 4],
    pub offset: f32,
    max: f32,
    thumb: f32,
    scale: f32,
    rows: usize,
    key: u64,
    time: f64,
}
impl Scroll {
    pub fn input(&mut self, v: &View, i: &OverlayInput<'_>, keys: bool) -> bool {
        let [x, y, w, h] = v.bounds;
        if v.max <= 0. || h <= 0. {
            self.grab = None;
            self.target = 0.;
            return false;
        }
        let inside = (x..x + w).contains(&i.mouse_x) && (y..y + h).contains(&i.mouse_y);
        let travel = (h - v.thumb).max(1.);
        if inside && i.left_pressed && i.mouse_x > x + w - 12. * v.scale {
            let dy = i.mouse_y - y - travel * v.offset / v.max;
            self.grab = Some(if (0.0..v.thumb).contains(&dy) {
                dy
            } else {
                v.thumb * 0.5
            });
        }
        if let Some(delta) = self.grab {
            self.target = ((i.mouse_y - y - delta) / travel).clamp(0., 1.) * v.max;
            if i.left_released || !i.left_down {
                self.grab = None;
            }
            return true;
        }
        let step = match i.last_pressed_key {
            Some("PageDown") if keys => v.rows as f32,
            Some("PageUp") if keys => -(v.rows as f32),
            _ if inside && i.scroll_delta != 0 => -(i.scroll_delta as f32).clamp(-4., 4.),
            _ => return false,
        };
        self.target = (self.target.min(v.max) + step).clamp(0., v.max);
        true
    }
}
impl View {
    pub fn begin(
        &mut self,
        state: &Scroll,
        bounds: [f32; 4],
        rows: usize,
        total: usize,
        scale: f32,
        key: u64,
        now: f64,
        reduced: bool,
    ) -> bool {
        self.bounds = bounds;
        self.scale = scale;
        self.rows = rows;
        self.max = total.saturating_sub(rows) as f32;
        self.thumb = (bounds[3] * rows as f32 / total.max(rows) as f32).max(24. * scale);
        let target = state.target.clamp(0., self.max);
        let dt = (now - self.time) as f32;
        self.time = now;
        if reduced || self.key != key || state.grab.is_some() || dt <= 0. || dt > 0.25 {
            self.offset = target;
        } else {
            self.offset += (target - self.offset) * (1. - (-24. * dt).exp());
        }
        self.key = key;
        self.offset = self.offset.clamp(0., self.max);
        if (target - self.offset).abs() < 0.002 {
            self.offset = target;
        }
        self.offset != target
    }
    pub fn gutter(&self) -> f32 {
        if self.max > 0. { 12. * self.scale } else { 0. }
    }
    pub fn bar(&self, c: &mut Canvas<'_>, accent: [f32; 4]) {
        if self.max <= 0. {
            return;
        }
        let [x, y, w, h] = self.bounds;
        let s = self.scale;
        let at = y + (h - self.thumb) * self.offset / self.max;
        c.push_solid(|d| {
            d.push_rounded_rect(x + w - 5. * s, y, 4. * s, h, 2. * s, alpha(accent, 0.12));
            d.push_rounded_rect(
                x + w - 5. * s,
                at,
                4. * s,
                self.thumb,
                2. * s,
                alpha(accent, 0.8),
            );
        });
    }
}
pub(super) fn clip(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    mark: (usize, usize),
    hit_start: usize,
    top: f32,
    bottom: f32,
) {
    let (batch, mut skip) = mark;
    for (_, list) in &mut c.batches.batches[batch..] {
        clip_quads_y(list, skip / 4, top, bottom);
        skip = 0;
    }
    for hit in &mut ui.hits[hit_start..] {
        let end = (hit.y + hit.h).min(bottom);
        hit.y = hit.y.max(top);
        hit.h = (end - hit.y).max(0.);
    }
    ui.hits.retain(|hit: &HitRegion| hit.h > 0.);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_scrollbar_and_wheel_are_bounded_and_scoped() {
        let mut scroll = Scroll::default();
        let mut view = View::default();
        let bounds = [80., 50., 300., 250.];
        view.begin(&scroll, bounds, 2, 6, 1., 1, 1., false);
        assert!(!scroll.input(
            &view,
            &OverlayInput {
                mouse_x: 450.,
                mouse_y: 100.,
                scroll_delta: -1,
                ..Default::default()
            },
            true
        ));
        assert!(scroll.input(
            &view,
            &OverlayInput {
                mouse_x: 180.,
                mouse_y: 100.,
                scroll_delta: -1,
                ..Default::default()
            },
            true
        ));
        assert!(view.begin(&scroll, bounds, 2, 6, 1., 1, 1.016, false));
        assert!(view.offset > 0. && view.offset < 1.);
        for (y, pressed) in [(85., true), (410., false)] {
            assert!(scroll.input(
                &view,
                &OverlayInput {
                    mouse_x: 378.,
                    mouse_y: y,
                    left_pressed: pressed,
                    left_down: pressed,
                    left_released: !pressed,
                    ..Default::default()
                },
                true
            ));
        }
        assert_eq!(scroll.target, 4.);
        assert!(scroll.grab.is_none());
        view.begin(&scroll, bounds, 2, 1, 1., 2, 1.03, false);
        assert_eq!(view.offset, 0.);
        assert_eq!(view.gutter(), 0.);
    }
}
