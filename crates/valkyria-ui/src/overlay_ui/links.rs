//! Widget constraints use fitted rectangles, including dynamic text, stretch and GUI scale.
use super::{OverlayInput, hud_edit::Rect, overlay_ui_scale};
use crate::overlay_state::{ModConfig, ModId, OverlayProfile, OverlayRuntime, config::HudPin};

pub(super) fn target(id:ModId)->bool {
    allowed(id) || id==ModId::ScoreboardTweaks
}
pub(super) fn allowed(id: ModId) -> bool {
    id.meta().is_hud
        && !matches!(
            id,
            ModId::ChatTweaks | ModId::TabList | ModId::ScoreboardTweaks
        )
}
fn factor(a: u8) -> f32 {
    a.min(2) as f32 * 0.5
}
fn point((_, x, y, w, h): Rect, at: [u8; 2]) -> [f32; 2] {
    [x + w * factor(at[0]), y + h * factor(at[1])]
}
fn find(rects: &[Rect], id: ModId) -> Option<Rect> {
    rects.iter().copied().find(|r| r.0 == id)
}
pub(super) fn follows(profile: &OverlayProfile, child: ModId, parent: ModId) -> bool {
    let mut id = child;
    for _ in ModId::ALL {
        if id == parent {
            return true;
        }
        let Some(next) = profile.get(id).pin.and_then(|p| p.parent) else {
            return false;
        };
        id = next;
    }
    true
}
fn pair(a: f32, size: f32, b: f32, other: f32) -> (u8, u8) {
    if a >= b + other {
        return (0, 2);
    }
    if a + size <= b {
        return (2, 0);
    }
    let m = (0..=2)
        .min_by(|&u, &v| {
            let d = |t| (a - b + (size - other) * factor(t)).abs();
            d(u).total_cmp(&d(v))
        })
        .unwrap();
    (m, m)
}

pub(super) fn place(cfg: &mut ModConfig, child: Rect, rects: &[Rect], screen: [f32; 2]) {
    let Some(pin) = &mut cfg.pin else { return };
    let p = point(child, pin.own);
    let dp = overlay_ui_scale(screen[0] as u32, screen[1] as u32);
    if let Some(parent) = pin.parent {
        if let Some(rect) = find(rects, parent) {
            let q = point(rect, pin.target);
            pin.offset = [(p[0] - q[0]) / dp, (p[1] - q[1]) / dp];
        } else {
            cfg.pin = None;
        }
    } else {
        pin.offset = [p[0] / screen[0].max(1.), p[1] / screen[1].max(1.)];
    }
}
pub(super) fn change(
    rt: &mut OverlayRuntime,
    i: &OverlayInput<'_>,
    parent: Option<ModId>,
    axis: Option<usize>,
) {
    let Some(id) = rt.editing_selected else {
        return;
    };
    let Some(r) = find(&rt.hud_rects, id) else {
        return;
    };
    if !allowed(id) || rt.store.profile().get(id).locked {
        return;
    }
    let mut pin = rt.store.profile().get(id).pin.unwrap_or_default();
    if let Some(axis) = axis {
        pin.own[axis] = (pin.own[axis].min(2) + 1) % 3;
    } else if let Some(to) = parent {
        if !target(to) || follows(rt.store.profile(), to, id) {
            rt.push_toast("Choose a different HUD widget", i.now_secs);
            return;
        }
        let Some(p) = find(&rt.hud_rects, to) else {
            return;
        };
        let (cx, px) = pair(r.1, r.3, p.1, p.3);
        let (cy, py) = pair(r.2, r.4, p.2, p.4);
        pin = HudPin {
            stack: false,
            parent: Some(to),
            own: [cx, cy],
            target: [px, py],
            offset: [0.; 2],
        };
        rt.push_toast(
            format!("{} follows {}", id.meta().name, to.meta().name),
            i.now_secs,
        );
    } else {
        pin = HudPin::default();
    }
    let screen = [
        i.display_width.max(1) as f32,
        i.display_height.max(1) as f32,
    ];
    let cfg = rt.store.profile_mut().get_mut(id);
    cfg.x = r.1 / screen[0];
    cfg.y = r.2 / screen[1];
    cfg.pin = (pin.parent.is_some() || pin.own != [0, 0]).then_some(pin);
    place(cfg, r, &rt.hud_rects, screen);
    rt.mark_changed(i.now_secs);
}

// Resolve each chain once. A missing parent keeps the child's independent
// placement. Ignore malformed cyclic links in imported profiles.
pub(super) fn resolve(rects: &mut [Rect], profile: &OverlayProfile, screen: [f32; 2], dp: f32) {
    let mut ready = [false; ModId::ALL.len()];
    let mut above = [None; ModId::ALL.len()];
    let mut required = 0.0f32;
    let board = ModId::ScoreboardTweaks;
    above[board as usize] = Some(0.0f32);
    for r in rects.iter() {
        ready[r.0 as usize] = profile.get(r.0).pin.is_none() || !allowed(r.0);
    }
    for _ in 0..rects.len() {
        let mut progress = false;
        for j in 0..rects.len() {
            let (id, _, _, mut w, mut h) = rects[j];
            if ready[id as usize] {
                continue;
            }
            let Some(pin) = profile.get(id).pin else {
                continue;
            };
            let origin = if let Some(parent) = pin.parent {
                if !ready[parent as usize] {
                    continue;
                }
                let Some(rect) = find(rects, parent) else {
                    continue;
                };
                if pin.stack && w>0. && h>0. && rect.3>0. {
                    // Preserve aspect ratio. A changing name or a different server
                    // should never make a widget tiny or stretch it across the screen.
                    let ratio=rect.3/w;
                    if (0.82..=1.18).contains(&ratio) && h*ratio<=screen[1] {
                        w=rect.3;
                        h*=ratio;
                        rects[j].3=w;
                        rects[j].4=h;
                    }
                }
                // Record the unclipped height of stacks above the sidebar.
                // Otherwise clamping every child independently piles them at y=0.
                if pin.stack && pin.own[1] == 2 && pin.target[1] == 0
                    && let Some(previous) = above[parent as usize]
                {
                    let distance = previous + h - pin.offset[1] * dp;
                    required = required.max(distance);
                    above[id as usize] = Some(distance);
                }
                let [x, y] = point(rect, pin.target);
                [x + pin.offset[0] * dp, y + pin.offset[1] * dp]
            } else {
                [pin.offset[0] * screen[0], pin.offset[1] * screen[1]]
            };
            if origin.iter().all(|n| n.is_finite()) {
                rects[j].1 = (origin[0] - factor(pin.own[0]) * w)
                    .round()
                    .clamp(0., (screen[0] - w).max(0.));
                rects[j].2 = (origin[1] - factor(pin.own[1]) * h)
                    .round()
                    .clamp(0., (screen[1] - h).max(0.));
            }
            ready[id as usize] = true;
            progress = true;
        }
        if !progress {
            break;
        }
    }
    if required > 0.0 && let Some((_, bx, top, bw, _)) = find(rects, board)
        && required > top
    {
        // Fit the whole stack at once. If the board touches the top edge,
        // use the adjacent column instead of shrinking the widgets to zero.
        let beside = top < required * 0.6;
        let bottom = if beside { required.min(screen[1]) } else { top };
        let scale = bottom / required;
        for (id, x, y, w, h) in rects.iter_mut() {
            if *id == board { continue; }
            let Some(distance) = above[*id as usize] else { continue };
            let edge = profile.get(*id).pin.map_or(1., |p| factor(p.own[0]));
            *x += *w * (1. - scale) * edge;
            *w *= scale;
            *h *= scale;
            if beside {
                *x = if bx >= screen[0] - bx - bw {
                    bx - *w - 8. * dp
                } else {
                    bx + bw + 8. * dp
                };
            }
            *x = x.clamp(0., (screen[0] - *w).max(0.));
            *y = (bottom - distance * scale).clamp(0., (screen[1] - *h).max(0.));
        }
    }
}
