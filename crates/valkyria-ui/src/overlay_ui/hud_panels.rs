//! Coalesce touching rows and columns after final fitting, in display pixels.
//! Keep widget hit boxes, label quads and item textures independent.
use super::{canvas::Canvas, hud_edit::Rect, studio};
use crate::{
    details::Field,
    overlay_state::{ModConfig, ModId, OverlayProfile, rgb_u8},
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pub batch: usize,
    pub start: usize,
    pub end: usize,
}
pub(super) type Spans = [Option<Span>; ModId::ALL.len()];

fn compatible(a: &ModConfig, b: &ModConfig) -> bool {
    a.style.bg_color == b.style.bg_color
        && a.style.gradient_end == b.style.gradient_end
        && a.style.bg_opacity == b.style.bg_opacity
        && a.val(Field::Border) == b.val(Field::Border)
        && (a.val(Field::Border) == 0
            || (a.style.edge_color == b.style.edge_color
                && a.val(Field::BorderAlpha) == b.val(Field::BorderAlpha)))
}

// Only rectangular unions. Do not cover empty corners of L-shaped layouts.
fn joined(a: [f32; 4], b: [f32; 4], gap: f32) -> Option<[f32; 4]> {
    let [l, t, r, d] = a;
    let [x, y, u, v] = b;
    let near = |n: f32| n >= -gap && n <= gap;
    let aligned = |m: f32, n: f32| (m - n).abs() <= 3.;
    // Stacked labels often differ by a few glyphs. Accept a shared edge
    // or center line, but do not fill a large empty area beside a short row.
    let same_band = |a: f32, b: f32, x: f32, y: f32| {
        let small = (b - a).min(y - x);
        let large = (b - a).max(y - x);
        (large - small <= 4. || small >= large * 0.68)
            && (aligned(a, x) || aligned(b, y) || aligned((a + b) * 0.5, (x + y) * 0.5))
    };
    let row = same_band(t, d, y, v) && (near(x - r) || near(l - u));
    let column = same_band(l, r, x, u) && (near(y - d) || near(t - v));
    (row || column).then_some([l.min(x), t.min(y), r.max(u), d.max(v)])
}

pub(super) fn merge(
    canvas: &mut Canvas<'_>,
    rects: &[Rect],
    spans: &Spans,
    p: &OverlayProfile,
    dp: f32,
) {
    if !p.merge_backgrounds || rects.len() < 2 {
        return;
    }
    let mut boxes = [None; ModId::ALL.len()];
    let mut merged = [false; ModId::ALL.len()];
    for (i, &(id, x, y, w, h)) in rects.iter().enumerate() {
        if spans[id as usize].is_some() {
            boxes[i] = Some([x, y, x + w, y + h]);
        }
    }
    loop {
        let mut changed = false;
        for i in 0..rects.len() {
            let Some(mut a) = boxes[i] else {
                continue;
            };
            for j in i + 1..rects.len() {
                let Some(b) = boxes[j] else {
                    continue;
                };
                let id = rects[i].0;
                let other = rects[j].0;
                // Keep backgrounds joined when a grouped FPS/CPS value loses a digit.
                let extra = if p
                    .hud_groups
                    .iter()
                    .any(|g| g.contains(&id) && g.contains(&other))
                {
                    20.
                } else {
                    0.
                };
                if let Some(union) = joined(a, b, (6. + extra) * dp)
                    && compatible(p.get(id), p.get(other))
                {
                    boxes[i] = Some(union);
                    boxes[j] = None;
                    a = union;
                    merged[i] = true;
                    merged[j] = true;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    if !merged.contains(&true) {
        return;
    }
    let mut layer = Canvas::new(None);
    for (index, &(id, ..)) in rects.iter().enumerate() {
        if !merged[index] {
            continue;
        }
        let span = spans[id as usize].unwrap();
        for v in &mut canvas.batches.batches[span.batch].1.vertices[span.start..span.end] {
            v.pos = [0., 0.];
        }
        if let Some([l, t, r, b]) = boxes[index] {
            let c = p.get(id);
            let fill = rgb_u8(
                c.style.bg_color,
                (c.style.bg_opacity as f32 * 0.01).min(0.95),
            );
            studio::backdrop(&mut layer, c, [l, t, r - l, b - t], c.scale * dp, fill);
        }
    }
    canvas.batches.batches.splice(0..0, layer.finish().batches);
}
