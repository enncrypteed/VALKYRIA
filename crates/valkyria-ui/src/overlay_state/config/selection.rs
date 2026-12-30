//! Face-local selection geometry shared by world rendering and the rotating preview.
use super::{ModConfig, rgb_u8};

type Rgba = [f32; 4];

#[derive(Clone, Copy)]
pub struct SelectionStyle {
    top: Rgba,
    bottom: Rgba,
    fill: Rgba,
    width: f32,
    gap: f32,
    outline_target: bool,
    fill_target: bool,
}

impl SelectionStyle {
    pub fn new(cfg: &ModConfig, elapsed: f64) -> Self {
        let e = &cfg.effects;
        let top = cfg.effect_rgba(elapsed * e.outline_cycle.clamp(10, 300) as f64 / 100.);
        let bottom = if e.outline_gradient {
            rgb_u8(e.outline_end, top[3])
        } else {
            top
        };
        let mut fill = if e.custom_fill {
            rgb_u8(e.fill_color, 1.)
        } else {
            top
        };
        fill[3] = e.fill_opacity.min(100) as f32 * 0.01;
        Self {
            top,
            bottom,
            fill,
            width: e.outline_width.clamp(1, 8) as f32 / 128.,
            gap: e.outline_gap.min(90) as f32 * 0.01,
            outline_target: e.outline_target,
            fill_target: e.fill_target,
        }
    }

    pub fn vanilla() -> Self {
        let line = [0., 0., 0., 0.4];
        Self {
            top: line,
            bottom: line,
            fill: [0.; 4],
            width: 0.010,
            gap: 0.,
            outline_target: false,
            fill_target: false,
        }
    }

    pub fn color(&self, edge: bool, height: f32) -> Rgba {
        if !edge {
            return self.fill;
        }
        let h = height.clamp(0., 1.);
        std::array::from_fn(|i| self.bottom[i] + (self.top[i] - self.bottom[i]) * h)
    }

    /// The callback receives non-overlapping rectangles in face-local units.
    /// Gaps are filled, not left transparent or double-blended at corners.
    pub fn face(&self, w: f32, h: f32, targeted: bool, mut emit: impl FnMut([f32; 4], bool)) {
        let mut rect = |x: f32, y: f32, right: f32, bottom: f32, edge: bool| {
            if right > x
                && bottom > y
                && (edge || (self.fill[3] > 0. && (targeted || !self.fill_target)))
            {
                emit([x, y, right - x, bottom - y], edge);
            }
        };
        if self.top[3] <= 0. || (self.outline_target && !targeted) {
            rect(0., 0., w, h, false);
            return;
        }
        let t = self.width.min(w * 0.5).min(h * 0.5);
        rect(t, t, w - t, h - t, false);
        if self.gap == 0. {
            rect(0., 0., w, t, true);
            rect(0., h - t, w, h, true);
            rect(0., t, t, h - t, true);
            rect(w - t, t, w, h - t, true);
            return;
        }
        let a = (w * (1. - self.gap) * 0.5).max(t);
        let b = (h * (1. - self.gap) * 0.5).max(t);
        for y in [0., h - t] {
            rect(0., y, a, y + t, true);
            rect(a, y, w - a, y + t, false);
            rect(w - a, y, w, y + t, true);
        }
        for x in [0., w - t] {
            rect(x, t, x + t, b, true);
            rect(x, b, x + t, h - b, false);
            rect(x, h - b, x + t, h - t, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay_state::ModId;

    #[test]
    fn gaps_and_thin_shapes_cover_the_face_exactly_once() {
        let mut cfg = ModConfig::default_for(ModId::BlockHighlight);
        for gap in [0, 1, 50, 90, 255] {
            cfg.effects.outline_gap = gap;
            cfg.effects.outline_width = 8;
            for (w, h) in [(1., 1.), (1., 0.0625), (0.04, 0.02)] {
                let mut area = 0.;
                SelectionStyle::new(&cfg, 0.).face(w, h, false, |[x,y,a,b], _| {
                    assert!(x >= 0. && y >= 0. && x+a <= w+1e-6 && y+b <= h+1e-6);
                    area += a*b;
                });
                assert!((area-w*h).abs() < 1e-6);
            }
        }
    }
}
