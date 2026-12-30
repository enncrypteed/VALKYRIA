//! Alignment is between corresponding edges. Opposing edges in the same lane
//! need enough room for both selection outlines, plus a visible gutter.
use super::{hud_edit::Rect, overlay_ui_scale};
use crate::overlay_state::{ModId, SnapGuide};

pub(super) fn outline(dp: f32) -> f32 {
    (5. * dp).round().max(2.)
}
fn gutter(dp: f32) -> f32 {
    2. * outline(dp) + (6. * dp).round()
}

#[derive(Clone, Copy)]
struct Target {
    pos: f32,
    guide: f32,
    score: f32,
}

#[derive(Default)]
struct Axis {
    best: Option<Target>,
}
impl Axis {
    fn choose(&mut self, c: Target) {
        if self.best.is_none_or(|b| c.score < b.score) {
            self.best = Some(c);
        }
    }
}

pub(super) fn solve(
    dragged: ModId,
    [x, y, w, h]: [f32; 4],
    [sw, sh]: [f32; 2],
    rects: &[Rect],
    ghosts: &[(&'static str, f32, f32, f32, f32)],
    previous: &[SnapGuide],
) -> (f32, f32, Vec<SnapGuide>) {
    let dp = overlay_ui_scale(sw as u32, sh as u32);
    let gap = gutter(dp);
    let mut result = [x, y];
    let mut guides = Vec::with_capacity(2);
    for axis in 0..2 {
        let vertical = axis == 0;
        let (raw, size, bound, cross, extent) = if vertical {
            (x, w, sw, y, h)
        } else {
            (y, h, sh, x, w)
        };
        let limit = (bound - size).max(0.);
        let held = previous
            .iter()
            .find(|g| g.vertical == vertical)
            .map(|g| g.pos_px);
        let mut best = Axis::default();
        let mut offer = |pos: f32, guide: f32, radius: f32, penalty: f32| {
            if pos < -0.5 || pos > limit + 0.5 {
                return;
            }
            let delta = (raw - pos).abs() / dp;
            let sticky = held.is_some_and(|p| (guide - p).abs() < 0.6);
            if delta <= radius + if sticky { 4. } else { 0. } {
                best.choose(Target {
                    pos: pos.clamp(0., limit),
                    guide,
                    score: delta + penalty - if sticky { 3. } else { 0. },
                });
            }
        };
        // One axis can align to the screen while the other docks to a neighbor.
        for (pos, line) in [
            (12., 12.),
            ((bound - size) * 0.5, bound * 0.5),
            (limit - 12., bound - 12.),
        ] {
            offer(pos, line, 8., 12.);
        }
        let mut lane = Vec::new();
        for (l, t, r, b, ghost) in rects
            .iter()
            .filter(|r| r.0 != dragged)
            .map(|&(_, l, t, r, b)| (l, t, r, b, false))
            .chain(ghosts.iter().map(|&(_, l, t, r, b)| (l, t, r, b, true)))
        {
            let (start, len, side, span) = if vertical { (l, r, t, b) } else { (t, b, l, r) };
            let end = start + len;
            let distance = (side - cross - extent).max(cross - side - span).max(0.) / dp;
            let near = distance <= 42. && !ghost;
            let penalty = if ghost {
                13.
            } else {
                (distance / 12.).min(12.)
            };
            let radius = if near { 11. } else { 6. };
            // Favor an aligned outside edge over a near-identical center.
            for f in [0., 1., 0.5] {
                offer(
                    start + (len - size) * f,
                    start + len * f,
                    radius,
                    penalty + if f == 0.5 { 1. } else { 0. },
                );
            }
            if distance > 0. {
                continue;
            }
            if !ghost {
                lane.push((start, end));
            }
            // Catch a drop even if the pointer has crossed the desired gap
            // and the two editor borders are already touching.
            for (p, line) in [(end + gap, end + gap), (start - size - gap, start - gap)] {
                // Capture contact, but do not reach farther into open space.
                let at_contact = (raw - end).abs().min((raw + size - start).abs()) < gap;
                offer(
                    p,
                    line,
                    if ghost {
                        7.
                    } else if at_contact {
                        18.
                    } else {
                        11.
                    },
                    penalty - 2.,
                );
            }
        }
        lane.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in lane.windows(2) {
            let [(a, b), (c, d)] = [pair[0], pair[1]];
            let space = c - b;
            if space >= size + 2. * gap {
                let middle = b + (space - size) * 0.5;
                offer(middle, middle + size * 0.5, 9., -4.);
            }
            if space >= gap - 0.5 && space <= 96. * dp {
                offer(d + space, d + space, 9., -4.);
                offer(a - space - size, a - space, 9., -4.);
            }
        }
        if let Some(t) = best.best {
            result[axis] = t.pos;
            guides.push(SnapGuide {
                vertical,
                pos_px: t.guide,
            });
        }
    }
    (result[0], result[1], guides)
}

/// Only dock single, close-width widgets on a two-axis snap. Existing
/// user-created links have priority over automatic stack placement.
pub(super) fn stack(
    profile: &crate::overlay_state::OverlayProfile,
    (id, x, y, w, h): Rect,
    rects: &[Rect],
    dp: f32,
    guides: &[SnapGuide],
) -> Option<crate::overlay_state::config::HudPin> {
    use crate::overlay_state::config::HudPin;
    if guides.len() != 2 || !super::links::allowed(id) || w <= 0. {
        return None;
    }
    let gap = gutter(dp);
    for &(to, px, py, pw, ph) in rects {
        if !super::links::target(to)
            || !(0.84..=1.16).contains(&(pw / w))
            || super::links::follows(profile, to, id)
        {
            continue;
        }
        let above = (y + h + gap - py).abs() < 0.75;
        if !above && (py + ph + gap - y).abs() >= 0.75 {
            continue;
        }
        let Some(side) = [2, 0, 1]
            .into_iter()
            .find(|&edge| (x - px + edge as f32 * 0.5 * (w - pw)).abs() < 0.75)
        else {
            continue;
        };
        return Some(HudPin {
            stack: true,
            parent: Some(to),
            own: [side, if above { 2 } else { 0 }],
            target: [side, if above { 0 } else { 2 }],
            offset: [0., if above { -gap / dp } else { gap / dp }],
        });
    }
    None
}
