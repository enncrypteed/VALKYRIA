//! HUD selection, resize handles, snap guides and toolbar.

use super::canvas::Canvas;
use super::icons::{IconKind, draw_icon};
use super::motion::{alpha, mix};
use super::{
    BAD, DARK_INK, HitAction, HitRegion, HudLibrary, INK, INK_2, LibraryAction, OverlayUiState,
    WARN, WHITE, color, library, menu, resize,
};
use crate::overlay_state::{ModId, OverlayRuntime, OverlayTelemetry};
use crate::vanilla_hud::ScaledResolution;

/// Inspector typography is independent of the selected widget's font and scale.
fn inspector(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    runtime: &OverlayRuntime,
    (id, _, _, ww, hh): (ModId, f32, f32, f32, f32),
    [x, y, w, h]: [f32; 4],
    [mx, my]: [f32; 2],
    s: f32,
    accent: [f32; 4],
) {
    let cfg = runtime.store.profile().get(id);
    let locked_any = runtime
        .hud_edit
        .selection
        .iter()
        .any(|&m| runtime.store.profile().get(m).locked)
        || cfg.locked;
    let dark = !c.light;
    let edge = if dark { WHITE } else { DARK_INK };
    let theme = super::native::Theme::new(runtime);
    let panel = if dark {
        mix(theme.card, theme.base, 0.22)
    } else {
        theme.card
    };
    let muted = alpha(edge, 0.12);
    let danger = if dark { BAD } else { [0.74, 0.14, 0.24, 1.] };
    let lock = if dark { WARN } else { [0.65, 0.34, 0.04, 1.] };
    let highlight = if cfg.locked { lock } else { accent };
    c.shadow([x, y, w, h], 16. * s, 20. * s, 0.48);
    c.push_solid(|d| {
        super::frost::pane(
            d,
            [x, y, w, h],
            16. * s,
            alpha(panel, 0.965),
            highlight,
            !dark,
            0.16,
        )
    });
    ui.hits.push(HitRegion::new([x, y, w, h], HitAction::ModalConsume));

    let left = x + 14. * s;
    let right = x + w - 14. * s;
    let mid = y + 28. * s;
    let modern = c.modern_menu;
    c.push_solid(|d| {
        d.push_rounded_rect(
            left,
            mid - 18. * s,
            36. * s,
            36. * s,
            10. * s,
            alpha(highlight, 0.135),
        );
    });
    let ic = if cfg.locked {
        IconKind::Lock
    } else {
        super::icons::mod_icon(id)
    };
    if !cfg.locked && modern && c.modern_font.is_some() {
        super::icons::symbol(
            c,
            super::icons::mod_symbol(id),
            left + 18. * s,
            mid,
            22. * s,
            highlight,
        );
    } else {
        draw_icon(c, ic, left + 18. * s, mid, 21. * s, highlight);
    }
    let text_x = left + 46. * s;
    let n = runtime.hud_edit.selection.len();
    let group_title = format!("{n} widgets");
    let title = if n > 1 {
        group_title.as_str()
    } else {
        id.meta().name
    };
    let width = right - 110. * s - text_x;
    let size = 16. * s;
    let size = size * (width / c.measure(size, true, modern, title).max(1.)).min(1.);
    c.text(
        text_x,
        mid - 10. * s - size * 0.5,
        size,
        true,
        modern,
        title,
        INK,
        false,
    );
    let dims = if n > 1 {
        format!("Lead: {}", id.meta().name)
    } else {
        format!("{} × {} px", ww.round() as u32, hh.round() as u32)
    };
    c.text(
        text_x,
        mid + 4. * s,
        12.5 * s,
        false,
        modern,
        &dims,
        INK_2,
        false,
    );

    let sx = right - 100. * s;
    c.panel(
        [sx, mid - 16. * s, 100. * s, 32. * s],
        9. * s,
        s,
        alpha(edge, 0.045),
        muted,
    );
    c.text_centered_in(
        sx + 25. * s,
        mid - 16. * s,
        50. * s,
        32. * s,
        13. * s,
        true,
        modern,
        &format!("{:.0}%", cfg.scale * 100.),
        highlight,
        false,
    );
    for (i, direction) in [-1, 1].into_iter().enumerate() {
        let enabled = !locked_any
            && if direction < 0 {
                cfg.scale > resize::MIN_SCALE
            } else {
                cfg.scale < resize::MAX_SCALE
            };
        let bx = sx + i as f32 * 73. * s;
        let r = HitRegion::new([bx, mid - 16. * s, 27. * s, 32. * s], HitAction::EditorScale(id, direction));
        let hover = ui.motion.editor_hover(i, enabled && r.contains(mx, my));
        let ink = if enabled {
            mix(c.foreground(INK), accent, hover)
        } else {
            alpha(edge, 0.26)
        };
        let cx = (bx + 13.5 * s).round();
        c.push_solid(|d| {
            d.push_rounded_rect(
                bx + s,
                mid - 14. * s,
                25. * s,
                28. * s,
                8. * s,
                alpha(accent, 0.17 * hover),
            );
            let stroke = (1.8 * s).round().max(1.);
            d.push_rect(cx - 5. * s, mid - stroke * 0.5, 10. * s, stroke, ink);
            if direction > 0 {
                d.push_rect(cx - stroke * 0.5, mid - 5. * s, stroke, 10. * s, ink);
            }
        });
        if enabled {
            ui.hits.push(r);
        }
    }

    let actions = [
        (
            IconKind::Gear,
            "Settings",
            HitAction::EditorToolSettings(id),
        ),
        (
            IconKind::Lock,
            if locked_any { "Unlock" } else { "Lock" },
            HitAction::EditorToolLock(id),
        ),
        (IconKind::Reset, "Reset", HitAction::EditorToolReset(id)),
        (IconKind::EyeOff, "Hide", HitAction::EditorToolDisable(id)),
    ];
    let gap = 2. * s;
    let n = if id == ModId::ChatTweaks || runtime.hud_edit.selection.contains(&ModId::ChatTweaks) {
        3
    } else {
        4
    };
    let bw = (right - left - (n - 1) as f32 * gap) / n as f32;
    c.panel(
        [left, y + 54. * s, right - left, 32. * s],
        9. * s,
        s,
        alpha(edge, 0.044),
        alpha(edge, 0.09),
    );
    for (i, (icon, label, action)) in actions.into_iter().take(n).enumerate() {
        let l = left + i as f32 * (bw + gap);
        let t = y + 54. * s;
        let r = HitRegion::new([l, t, bw, 32. * s], action);
        let hover = ui.motion.editor_hover(2 + i, r.contains(mx, my));
        let locked = i == 1 && cfg.locked;
        let hue = if i == 3 {
            danger
        } else if locked {
            lock
        } else {
            accent
        };
        let ink = if locked || i == 3 {
            hue
        } else {
            mix(c.foreground(INK), accent, hover)
        };
        c.push_solid(|d| {
            if i > 0 {
                d.push_rect(l - gap * 0.5, t + 8. * s, s.max(1.), 16. * s, muted);
            }
            d.push_rounded_rect(
                l + 2. * s,
                t + 2. * s,
                bw - 4. * s,
                28. * s,
                7. * s,
                alpha(hue, if locked { 0.17 } else { 0.14 * hover }),
            );
        });
        let px = 12.5 * s;
        let px = px * ((bw - 24. * s) / c.measure(px, true, modern, label).max(1.)).min(1.);
        let tw = c.measure(px, true, modern, label);
        let start = l + (bw - tw - 19. * s) * 0.5;
        draw_icon(c, icon, start + 7. * s, t + 16. * s, 14. * s, ink);
        c.text(
            start + 19. * s,
            t + 16. * s - px * 0.5,
            px,
            true,
            modern,
            label,
            ink,
            false,
        );
        ui.hits.push(r);
    }
    if runtime.hud_edit.selection.len()<=1 && super::links::allowed(id) {
        use super::HudAction as H;
        let pin=cfg.pin.unwrap_or_default();
        let link=pin.parent.map(|p|format!("Unlink {}",p.meta().name)).unwrap_or_else(||"Attach to...".into());
        let xs=["Left edge","Center X","Right edge"];
        let ys=["Top edge","Center Y","Bottom edge"];
        let bw=(right-left-10.*s)/3.;
        for (j,(label,action,on)) in [
            (link.as_str(),H::Attach,pin.parent.is_some()),
            (xs[pin.own[0].min(2) as usize],H::PivotX,pin.own[0]!=0),
            (ys[pin.own[1].min(2) as usize],H::PivotY,pin.own[1]!=0)
        ].into_iter().enumerate(){
            chip(c,ui,[left+j as f32*(bw+5.*s),y+h-40.*s,bw,29.*s],[mx,my],s,20+j,
                 label,HitAction::Hud(action),on,None,accent);
        }
    }
    if super::layers::compact(id) {
        return;
    }
    color::quick_colors(
        c,
        ui,
        id,
        cfg,
        [left, y + 96. * s, right - left],
        s,
        [mx, my],
        accent,
    );
    style_controls(
        c,
        ui,
        runtime,
        id,
        [left, y + 137. * s, right - left],
        [mx, my],
        s,
        accent,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_hud_editor_foreground(
    canvas: &mut Canvas<'_>,
    runtime: &OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    res: ScaledResolution,
    mouse_x: f32,
    mouse_y: f32,
    dp: f32,
) {
    let screen_width_px = res.display_width.max(1) as f32;
    let screen_height_px = res.display_height.max(1) as f32;
    ui.inspector_rect = None;
    let library_scale = dp;
    // The short toolbar can use larger labels than the full mod grid in a small window.
    let dp = (dp * 1.12)
        .max(0.78_f32.min(screen_width_px / 1024.))
        .min(screen_width_px / 790.)
        .min(screen_height_px / 460.);
    canvas.light = runtime.store.prefs.light_menu();
    canvas.glass = false;
    let accent = super::catalog::accent(runtime);
    let theme = super::native::Theme::new(runtime);
    let edge_ink = if canvas.light { DARK_INK } else { WHITE };
    let panel = mix(theme.card, theme.base, 0.40);
    let tint = if canvas.light {
        accent
    } else {
        mix(accent, WHITE, 0.30)
    };
    let line = (2. * dp).round().max(1.);
    let pad = super::snap::outline(dp);
    let selected = runtime
        .hud_rects
        .iter()
        .copied()
        .find(|r| Some(r.0) == runtime.editing_selected);
    let placement = runtime.hud_library.as_ref().and_then(HudLibrary::placement);
    let highlighted = placement.map(|p| p.0).or(runtime.editing_selected);
    for &(id, x, y, ww, hh) in &runtime.hud_rects {
        let active = Some(id) == highlighted
            || (placement.is_none() && runtime.hud_edit.selection.contains(&id));
        if active && placement.is_none() && runtime.hud_edit.selection.len() > 1 {
            canvas.push_solid(|d| d.push_circle(x + ww * 0.5, y - pad, 2.7 * dp, tint));
            continue;
        }
        let over = mouse_x >= x && mouse_x <= x + ww && mouse_y >= y && mouse_y <= y + hh;
        let locked = runtime.store.profile().get(id).locked;
        let edge = if active {
            if locked {
                WARN
            } else {
                mix(accent, WHITE, 0.32)
            }
        } else if over {
            INK
        } else {
            alpha(INK, 0.21)
        };
        canvas.push_solid(|d| {
            let (l, r, t, b) = (x - pad, x + ww + pad, y - pad, y + hh + pad);
            if active || over {
                d.push_rounded_border(
                    l - 1.,
                    t - 1.,
                    r - l + 2.,
                    b - t + 2.,
                    6. * dp,
                    false,
                    alpha(DARK_INK, 0.82),
                );
            }
            d.push_rounded_border(l, t, r - l, b - t, 5. * dp, active && line >= 2., edge);
            if active && !locked {
                for (ax, ay) in [(l, t), (r, t), (l, b), (r, b)] {
                    d.push_circle(ax, ay, (2.9 * dp).max(2.), DARK_INK);
                    d.push_circle(ax, ay, (1.9 * dp).max(1.25), tint);
                }
            }
        });
    }

    if runtime.hud_edit.selection.len() > 1
        && placement.is_none()
        && let Some([l, t, w, h]) = super::hud_edit::bounds(
            runtime
                .hud_rects
                .iter()
                .copied()
                .filter(|r| runtime.hud_edit.selection.contains(&r.0)),
        )
    {
        let summary = format!("{} selected",runtime.hud_edit.selection.len());
        let badge_w = canvas.measure(12.*dp,true,true,&summary)+22.*dp;
        let bx = (l+w*0.5-badge_w*0.5).clamp(0.,(screen_width_px-badge_w).max(0.));
        let by = if t > 38.*dp { t-36.*dp } else { (t+h+14.*dp).min(screen_height_px-23.*dp) };
        canvas.push_solid(|d| {
            d.push_rounded_rect(bx,by,badge_w,22.*dp,10.*dp,alpha(panel,0.97));
            d.push_rounded_border(
                l - pad * 2.,
                t - pad * 2.,
                w + pad * 4.,
                h + pad * 4.,
                8. * dp,
                false,
                alpha(tint, 0.82),
            )
        });
        canvas.text_centered_in(bx,by,badge_w,22.*dp,12.*dp,true,true,&summary,INK,false);
    }
    // Stop guides at the selection so the numbers remain readable.
    let drag_bounds = super::hud_edit::bounds(
        runtime
            .hud_rects
            .iter()
            .copied()
            .filter(|r| runtime.hud_edit.selection.contains(&r.0)),
    );
    for g in &runtime.active_guides {
        canvas.push_solid(|d| {
            let [x, y, w, h] = drag_bounds.unwrap_or([0.; 4]);
            let (lo, hi, end) = if g.vertical {
                (y, y + h, screen_height_px)
            } else {
                (x, x + w, screen_width_px)
            };
            let guide = g.pos_px.round();
            for (start, stop) in [(0., lo - pad), (hi + pad, end)] {
                if stop <= start {
                    continue;
                }
                if g.vertical {
                    d.push_rect(guide - 1., start, 3., stop - start, alpha(DARK_INK, 0.48));
                    d.push_rect(guide, start, 1., stop - start, tint);
                    d.push_circle(
                        guide + 0.5,
                        if start == 0. { stop } else { start },
                        2.5 * dp,
                        tint,
                    );
                } else {
                    d.push_rect(start, guide - 1., stop - start, 3., alpha(DARK_INK, 0.48));
                    d.push_rect(start, guide, stop - start, 1., tint);
                    d.push_circle(
                        if start == 0. { stop } else { start },
                        guide + 0.5,
                        2.5 * dp,
                        tint,
                    );
                }
            }
        });
    }

    if runtime.dragging_hud.is_some() || runtime.resizing_hud.is_some() {
        distances(
            canvas,
            runtime,
            [screen_width_px, screen_height_px],
            dp,
            accent,
        );
    }
    if placement.is_some() {
        return;
    }

    if runtime.hud_library.is_none()
        && let Some((id, x, y, ww, hh)) = selected
        && runtime.hud_edit.selection.len() <= 1
        && !runtime.store.profile().get(id).locked
    {
        resize::handles(
            canvas,
            ui,
            id,
            [x, y, ww, hh],
            [screen_width_px, screen_height_px],
            [mouse_x, mouse_y],
            pad,
            dp,
            mix(accent, WHITE, 0.36),
        );
    }

    use super::HudAction as H;
    let library_open = runtime.hud_library.is_some();
    let collapsed = runtime.hud_edit.collapsed && !library_open;
    let collapse = (None, "", 35., false, HitAction::Hud(H::Collapse));
    let full;
    let preferences;
    let tools: &[_] = if collapsed {
        std::slice::from_ref(&collapse)
    } else {
        let brand_width = if screen_width_px / dp < 1060. { 139. } else { 170. };
        let brand = (None, "", brand_width, false, HitAction::EditorOpenMods);
        let add = if library_open {
            (Some(IconKind::Close), "Close", 119., true, HitAction::Library(LibraryAction::Close))
        } else {
            (Some(IconKind::Plus), "Add HUD", 119., true, HitAction::AddHud)
        };
        let done = (None, "Done", 87., false, HitAction::ExitEditor);
        let snap = |width| (None, "Snap", width, runtime.store.prefs.snapping, HitAction::EditorToggleSnap);
        if runtime.hud_edit.tools {
            preferences = [
                brand,
                add,
                snap(91.),
                (None, "Merge", 100., runtime.store.profile().merge_backgrounds, HitAction::Hud(H::Merge)),
                (Some(IconKind::Reset), "Reset layout", 133., false, HitAction::EditorResetLayout),
                (Some(IconKind::Back), "Back", 83., false, HitAction::Hud(H::Tools)),
                done,
                collapse,
            ];
            &preferences
        } else {
            full = [
                brand,
                add,
                (Some(IconKind::Search), "Search", 105., false, HitAction::Hud(H::Search)),
                snap(94.),
                (Some(IconKind::Gear), "Preferences", 138., false, HitAction::Hud(H::Tools)),
                done,
                collapse,
            ];
            &full
        }
    };
    let inset = 8. * dp;
    let tool_gap = 4. * dp;
    let width_sum = tools.iter().map(|tool| tool.2).sum::<f32>();
    let unit = dp.min(
        (screen_width_px - 2. * inset - 12. * dp - (tools.len() - 1) as f32 * tool_gap) / width_sum,
    );
    let bar_w = 2. * inset + width_sum * unit + (tools.len() - 1) as f32 * tool_gap;
    let bar_h = if collapsed { 46. * dp } else { 56. * dp };
    let center = ((screen_width_px - bar_w) * 0.5).round();
    let top = inset.round().max(1.);
    // Shift sideways before docking below a crowded top row.
    let mut left = inset;
    let mut right = screen_width_px - inset;
    let mut avoid = false;
    for &(id,x,y,w,_) in &runtime.hud_rects {
        if y >= top + bar_h + pad {continue;}
        if x+w*0.5 < screen_width_px*0.5 {
            left=left.max(x+w+pad+inset);
        } else {
            right=right.min(x-pad-inset);
        }
        if x < center+bar_w && x+w > center && (id == ModId::TabList || Some(id)==runtime.editing_selected ||
            runtime.store.profile().get(id).pin.is_some_and(|pin|pin.parent.is_some())) {
            avoid=true;
        }
    }
    let fits=left+bar_w<=right;
    let bx=if avoid && fits && runtime.hud_library.is_none(){
        center.clamp(left,right-bar_w).round()
    }else{center};
    let dock_low = (avoid && !fits && selected.is_none() && runtime.hud_library.is_none()) || selected
        .is_some_and(|(_, x, y, ww, _)| y < top + bar_h + pad && x < bx + bar_w && x + ww > bx);
    let by = if dock_low {
        let hotbar = 22. * res.scale_factor as f32 + pad + inset;
        (screen_height_px - top.max(hotbar) - bar_h).max(0.)
    } else {
        top
    };
    let panel_border = alpha(edge_ink, 0.15);
    if let Some((_, _, _, ww, hh)) = selected
        && runtime.resizing_hud.is_some()
    {
        let label = format!("{} × {} px", ww.round() as u32, hh.round() as u32);
        let width = canvas.measure(13. * dp, true, canvas.modern_menu, &label) + 26. * dp;
        let left = (mouse_x - width * 0.5).clamp(0., (screen_width_px - width).max(0.));
        let ty = if mouse_y > 60. * dp {
            mouse_y - 52. * dp
        } else {
            mouse_y + 20. * dp
        };
        canvas.panel(
            [left, ty, width, 32. * dp],
            9. * dp,
            dp,
            panel,
            panel_border,
        );
        canvas.text_centered_in(
            left,
            ty,
            width,
            32. * dp,
            13. * dp,
            true,
            canvas.modern_menu,
            &label,
            tint,
            !canvas.modern_menu,
        );
    }
    if runtime.hud_edit.linking {
        for &(id,x,y,w,h) in &runtime.hud_rects {
            if Some(id)==runtime.editing_selected || !super::links::target(id){continue;}
            let hot=mouse_x>=x && mouse_x<x+w && mouse_y>=y && mouse_y<y+h;
            canvas.panel([x-3.*dp,y-3.*dp,w+6.*dp,h+6.*dp],5.*dp,dp,
                alpha(accent,if hot{0.22}else{0.02}),alpha(accent,if hot{1.}else{0.46}));
        }
        let label="Click another widget to attach   ·   Esc to cancel";
        let w=canvas.measure(14.*dp,true,canvas.modern_menu,label)+30.*dp;
        let x=(screen_width_px-w)*0.5;
        let y=screen_height_px-52.*dp;
        canvas.panel([x,y,w,36.*dp],10.*dp,dp,alpha(DARK_INK,0.94),accent);
        canvas.text_centered_in(x,y,w,36.*dp,14.*dp,true,canvas.modern_menu,label,WHITE,false);
        return;
    }
    // Hide the inspector while the attached chooser owns the space below the toolbar.
    if runtime.hud_library.is_none()
        && let Some((id, x, y, ww, hh)) = selected
        && runtime.dragging_hud.is_none()
        && runtime.resizing_hud.is_none()
    {
        let dp = dp.min(
            (screen_width_px / 1390.)
                .min(screen_height_px / 860.)
                .clamp(0.66, 1.22),
        );
        let width = 340. * dp;
        let extra=if runtime.hud_edit.selection.len()<=1 && super::links::allowed(id){35.}else{0.};
        let height = (extra + if super::layers::compact(id) {
            98.
        } else if runtime.hud_edit.selection.len() > 1 {
            279.
        } else {
            247.
        }) * dp;
        let margin = 13. * dp;
        // Anchor to the lead widget even when a group spans the screen.
        let centered = x + (ww - width) * 0.5;
        let middle = y + (hh - height) * 0.5;
        let candidates = [
            (centered, y + hh + margin),
            (centered, y - margin - height),
            (x + ww + margin, middle),
            (x - margin - width, middle),
        ];
        let mut best = (f32::INFINITY, margin, margin);
        for (rank, (cx, cy)) in candidates.into_iter().enumerate() {
            let left = cx
                .clamp(margin, (screen_width_px - width - margin).max(margin))
                .round();
            let crosses = left < bx + bar_w && left + width > bx;
            let min_y = if crosses && !dock_low {
                by + bar_h + margin
            } else {
                margin
            };
            let max_y = if crosses && dock_low {
                by - margin - height
            } else {
                screen_height_px - margin - height
            };
            let ty = cy.clamp(min_y, max_y.max(min_y)).round();
            // A clear view of the selected widget takes priority. Other widgets
            // only break ties among nearby options, never push the panel away.
            let mut score = rank as f32 * 0.04;
            let gap_x = (left - x - ww).max(x - left - width).max(0.);
            let gap_y = (ty - y - hh).max(y - ty - height).max(0.);
            score += ((gap_x.hypot(gap_y) - margin).max(0.) / margin.max(1.)).min(20.);
            for &(widget, wx, wy, w, h) in &runtime.hud_rects {
                let dx = ((left + width).min(wx + w + pad) - left.max(wx - pad)).max(0.);
                let dy = ((ty + height).min(wy + h + pad) - ty.max(wy - pad)).max(0.);
                let overlap = dx * dy;
                if overlap <= 0. {
                    continue;
                }
                if widget == id {
                    score += 1000. + overlap;
                } else {
                    score += overlap / (width * height).max(1.)
                        * if runtime.hud_edit.selection.contains(&widget) {
                            3.
                        } else {
                            0.25
                        };
                }
            }
            if score < best.0 {
                best = (score, left, ty);
            }
            if score == 0. {
                break;
            }
        }
        let (_, left, ty) = best;
        ui.inspector_rect = Some([left, ty, width, height]);
        if runtime.color_picker.is_some() {
            return;
        }
        inspector(
            canvas,
            ui,
            runtime,
            (id, x, y, ww, hh),
            [left, ty, width, height],
            [mouse_x, mouse_y],
            dp,
            accent,
        );
    }

    if runtime.hud_library.is_some() {
        canvas.push_solid(|d| {
            d.push_rect(
                0.,
                0.,
                screen_width_px,
                screen_height_px,
                [0.012, 0.015, 0.029, 0.55],
            )
        });
    }
    let bounds = [bx, by, bar_w, bar_h];
    let modern = canvas.modern_menu;
    let light = canvas.light;
    let glass = runtime.store.prefs.glass_menu;
    canvas.shadow(bounds, bar_h * 0.5, 16. * dp, 0.42);
    canvas.push_solid(|d| {
        super::frost::pane(
            d,
            bounds,
            bar_h * 0.5,
            alpha(panel, if glass { 0.92 } else { 1. }),
            accent,
            light,
            0.16,
        )
    });
    ui.hits.push(HitRegion::new([bx, by, bar_w, bar_h], HitAction::ModalConsume));
    let mut x = bx + inset;
    for (idx, (icon, text, width, active, action)) in tools.iter().cloned().enumerate() {
        let width = width * unit;
        let y = by + inset;
        let height = bar_h - 2. * inset;
        let region = HitRegion::new([x, y, width, height], action);
        let over = region.contains(mouse_x, mouse_y);
        let add = matches!(
            region.action,
            HitAction::AddHud | HitAction::Library(LibraryAction::Close)
        );
        let done = matches!(region.action, HitAction::ExitEditor);
        let hover = ui.motion.toolbar_hover(5 + idx, over);
        if matches!(region.action, HitAction::EditorOpenMods) {
            let mid = y + height * 0.5;
            if runtime.store.prefs.private_mode {
                canvas.push_solid(|d| crate::modern_font::private_mark(d,[x+width*0.5,mid],17.*dp,tint));
            } else if canvas.modern_font.is_some() {
                use crate::modern_font::{PINNED_MODERN_FONT_ATLAS_KEY, logo_at_height, wing_uv};
                let (uv, h) = logo_at_height((width * 0.128).min(22. * dp));
                let left = (x + (width - 6.46 * h) * 0.5 - 2. * dp).round();
                let side = (1.34 * h).round();
                let ink = mix(canvas.foreground(WHITE), accent, 0.20 + 0.65 * hover);
                let d = canvas.current_list_mut(crate::ScreenTexture::DynamicUiIcon(
                    PINNED_MODERN_FONT_ATLAS_KEY,
                ));
                d.push_textured_rect(
                    left,
                    (mid - side * 0.5).round(),
                    side,
                    side,
                    wing_uv(),
                    WHITE,
                );
                d.push_textured_rect(
                    (left + 1.46 * h).round(),
                    (mid - h * 0.5).round(),
                    5. * h,
                    h,
                    uv,
                    ink,
                );
            } else {
                canvas.text_centered_in(
                    x,
                    y,
                    width,
                    height,
                    15. * dp,
                    true,
                    true,
                    "VALKYRIA",
                    tint,
                    false,
                );
            }
            canvas.push_solid(|d| {
                d.push_rect(
                    x + width - 4. * dp,
                    y + 7. * dp,
                    dp.max(1.),
                    height - 14. * dp,
                    panel_border,
                )
            });
            ui.hits.push(region);
            x += width + tool_gap;
            continue;
        }
        if matches!(region.action, HitAction::Hud(H::Collapse)) {
            let mid = y + height * 0.5;
            let cx = x + width * 0.5;
            let dir = if collapsed != dock_low { 1. } else { -1. };
            let ink = mix(canvas.foreground(INK_2), accent, hover);
            canvas.push_solid(|d| {
                for sign in [-1., 1.] {
                    d.push_solid_line(
                        cx,
                        mid + dir * 2.5 * dp,
                        cx + sign * 5. * dp,
                        mid - dir * 2.5 * dp,
                        1.8 * dp,
                        0.4 * dp,
                        ink,
                    );
                }
            });
            ui.hits.push(region);
            break;
        }
        let snap = matches!(
            region.action,
            HitAction::EditorToggleSnap | HitAction::Hud(H::Merge)
        );
        let fill = if add {
            mix(accent, edge_ink, 0.09 * hover)
        } else if done {
            alpha(accent, 0.15 + 0.12 * hover)
        } else {
            alpha(edge_ink, 0.08 * hover)
        };
        canvas.push_solid(|d| {
            if add {
                super::frost::button(
                    d,
                    [x, y, width, height],
                    height * 0.5,
                    mix(fill, WHITE, 0.13),
                    fill,
                    light,
                    hover,
                );
            } else {
                d.push_rounded_rect(x, y, width, height, height * 0.5, fill);
            }
        });
        let fg = if add {
            menu::bar_ink(fill, WHITE)
        } else if done || (snap && active) {
            tint
        } else {
            mix(canvas.foreground(INK), accent, hover)
        };
        let icon_space = if icon.is_some() || done { 25. * dp } else { 0. };
        let switch_space = if snap { 35. * dp } else { 0. };
        let px = 14.5 * dp;
        let px = px
            * ((width - icon_space - switch_space - 16. * dp)
                / canvas.measure(px, true, modern, text).max(1.))
            .min(1.);
        let tw = canvas.measure(px, true, modern, text);
        let left = x + (width - tw - icon_space - switch_space) * 0.5;
        let mid = y + height * 0.5;
        if add {
            canvas.light = false;
        }
        if let Some(ic) = icon {
            draw_icon(canvas, ic, left + 9. * dp, mid, (18. + hover) * dp, fg);
        } else if done {
            canvas.push_solid(|d| {
                d.push_solid_line(
                    left + 3. * dp,
                    mid,
                    left + 7. * dp,
                    mid + 4. * dp,
                    1.9 * dp,
                    0.55 * dp,
                    fg,
                );
                d.push_solid_line(
                    left + 7. * dp,
                    mid + 4. * dp,
                    left + 15. * dp,
                    mid - 5. * dp,
                    1.9 * dp,
                    0.55 * dp,
                    fg,
                );
            });
        }
        let tx = left + icon_space;
        canvas.text(tx, mid - px * 0.5, px, true, modern, text, fg, false);
        canvas.light = light;
        if snap {
            let value = if matches!(region.action, HitAction::Hud(H::Merge)) {
                ui.motion.detail(
                    super::detail::Part::Selection(883),
                    active as u8 as f32,
                    0.16,
                )
            } else {
                ui.motion
                    .preference_switch(super::PrefField::Snapping, active)
            };
            super::widgets::switch(
                canvas,
                [tx + tw + 22. * dp, mid],
                14. * dp,
                value,
                accent,
                hover,
            );
        }
        ui.hits.push(region);
        x += width + tool_gap;
    }
    if !collapsed && selected.is_none() && runtime.hud_library.is_none() {
        let hint = match runtime.hud_edit.scenario {
            1 => "Combat preview     ·     P   Next preview",
            2 => "Building preview     ·     P   Next preview",
            3 => "Survival preview     ·     P   Live HUD",
            _ => "Ctrl + click   Select multiple      Ctrl + Z   Undo      P   Preview",
        };
        let px = 13. * dp;
        let tw = canvas.measure(px, true, modern, hint) + 32. * dp;
        let x = (screen_width_px - tw) * 0.5;
        let y = if dock_low {by-39.*dp} else {by + bar_h + 9. * dp};
        if !runtime
            .hud_rects
            .iter()
            .any(|&(_, l, t, w, h)| l < x + tw && l + w > x && t < y + 30. * dp && t + h > y)
        {
            canvas.panel(
                [x, y, tw, 30. * dp],
                10. * dp,
                dp,
                alpha(panel, 0.94),
                panel_border,
            );
            canvas.text_centered_in(x, y, tw, 30. * dp, px, true, modern, hint, INK_2, false);
        }
    }
    if let Some(lib) = &runtime.hud_library {
        let join_y = if dock_low { by } else { by + bar_h };
        library::draw(
            canvas,
            runtime,
            lib,
            ui,
            tel,
            [screen_width_px * 0.5, join_y, screen_height_px],
            dock_low,
            [mouse_x, mouse_y],
            library_scale,
        );
    }
}

fn chip(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    rect: [f32; 4],
    mouse: [f32; 2],
    s: f32,
    index: usize,
    label: &str,
    action: HitAction,
    selected: bool,
    swatch: Option<[u8; 3]>,
    accent: [f32; 4],
) {
    let [x, y, w, h] = rect;
    let hit = HitRegion { x, y, w, h, action };
    let hover = ui
        .motion
        .editor_hover(index, hit.contains(mouse[0], mouse[1]));
    let edge = if c.light { DARK_INK } else { WHITE };
    let fill = if selected {
        alpha(accent, 0.105 + hover * 0.1)
    } else {
        alpha(edge, 0.045 + hover * 0.07)
    };
    c.panel(
        rect,
        8. * s,
        s,
        fill,
        alpha(
            if selected { accent } else { edge },
            if selected { 0.27 } else { 0.08 },
        ),
    );
    if let Some(rgb) = swatch {
        c.push_solid(|d| {
            d.push_circle(x + w * 0.5, y + h * 0.5, 8. * s, alpha(edge, 0.4));
            d.push_circle(
                x + w * 0.5,
                y + h * 0.5,
                6.5 * s,
                crate::overlay_state::rgb_u8(rgb, 1.),
            );
        });
        ui.hits.push(hit);
        return;
    }
    let pad = if selected { 13. * s } else { 0. };
    let px = 12.5 * s;
    let px = px * ((w - pad - 7. * s) / c.measure(px, true, c.modern_menu, label).max(1.)).min(1.);
    if selected {
        let start = x + (w - pad - c.measure(px, true, c.modern_menu, label)) * 0.5;
        let mid = y + h * 0.5;
        c.push_solid(|d| {
            d.push_solid_line(
                start,
                mid,
                start + 3. * s,
                mid + 3. * s,
                1.5 * s,
                0.4 * s,
                accent,
            );
            d.push_solid_line(
                start + 3. * s,
                mid + 3. * s,
                start + 8. * s,
                mid - 3. * s,
                1.5 * s,
                0.4 * s,
                accent,
            );
        });
    }
    c.text_centered_in(
        x + pad,
        y,
        w - pad,
        h,
        px,
        true,
        c.modern_menu,
        label,
        if selected {
            INK
        } else {
            mix(INK_2, WHITE, hover)
        },
        false,
    );
    ui.hits.push(hit);
}

fn style_controls(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    rt: &OverlayRuntime,
    id: ModId,
    [x, y, w]: [f32; 3],
    mouse: [f32; 2],
    s: f32,
    accent: [f32; 4],
) {
    use super::{ColorField, ColorTarget, HudAction as H};
    use crate::details::Field;
    let cfg = rt.store.profile().get(id);
    let st = &cfg.style;
    let many = rt.hud_edit.selection.len() > 1;
    let grouped = super::hud_edit::is_group(rt);
    if many {
        c.text(
            x,
            y + 5. * s,
            14. * s,
            true,
            c.modern_menu,
            "Shared style",
            INK,
            false,
        );
    }
    let gap = 5. * s;
    let border = cfg.val(Field::Border);
    let border_label = if border == 0 {
        "Border".to_owned()
    } else {
        format!("Border {border} px")
    };
    if many {
        let bw = 84. * s;
        for (j, (title, act)) in [
            (if grouped { "Ungroup" } else { "Group" }, H::Group),
            ("Match style", H::Match),
        ]
        .into_iter()
        .enumerate()
        {
            chip(
                c,
                ui,
                [
                    x + w - 2. * bw - gap + (bw + gap) * j as f32,
                    y,
                    bw,
                    25. * s,
                ],
                mouse,
                s,
                9 + j,
                title,
                HitAction::Hud(act),
                j == 0,
                None,
                accent,
            );
        }
    }
    let top = if many { y + 32. * s } else { y };
    let width = (w - 2. * gap) / 3.;
    // The font is an explicit choice, independent of the menu's own typography.
    super::detail::segments(
        c,
        ui,
        [x, top, w, 30. * s],
        mouse,
        s,
        921,
        &crate::overlay_state::config::HudStyle::FONT_NAMES,
        st.font_index(),
        accent,
        |choice| HitAction::Hud(H::Font(choice as u8)),
    );
    for (j, (label, act, active)) in [
        ("Shadow", H::Shadow, st.text_shadow),
        ("Text outline", H::Outline, st.text_outline),
        ("Background", H::Background, st.show_bg),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = [x + j as f32 * (width + gap), top + 34. * s, width, 29. * s];
        chip(
            c,
            ui,
            rect,
            mouse,
            s,
            11 + j,
            label,
            HitAction::Hud(act),
            active,
            None,
            accent,
        );
    }
    let half = (w - gap) * 0.5;
    for (j, (label, action, active, field, rgb)) in [
        (
            "Gradient",
            H::Gradient,
            st.gradient_end.is_some(),
            ColorField::Gradient,
            st.gradient_end.unwrap_or(rt.store.accent_rgb()),
        ),
        (
            &border_label,
            H::Border,
            border > 0,
            ColorField::Edge,
            st.edge_color,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let left = x + j as f32 * (half + gap);
        let y = top + 68. * s;
        let sw = 32. * s;
        chip(
            c,
            ui,
            [left, y, half - sw - gap, 29. * s],
            mouse,
            s,
            14 + j,
            label,
            HitAction::Hud(action),
            active,
            None,
            accent,
        );
        chip(
            c,
            ui,
            [left + half - sw, y, sw, 29. * s],
            mouse,
            s,
            17 + j,
            "",
            HitAction::OpenColor(ColorTarget::Widget(id, field)),
            false,
            Some(rgb),
            accent,
        );
    }
}

/// Dimension lines use the rendered pixel rectangles, including stretch and fit.
fn distances(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    [sw, sh]: [f32; 2],
    s: f32,
    accent: [f32; 4],
) {
    let is_selected =
        |id: ModId| rt.hud_edit.selection.contains(&id) || Some(id) == rt.editing_selected;
    let Some([l, t, w, h]) =
        super::hud_edit::bounds(rt.hud_rects.iter().copied().filter(|r| is_selected(r.0)))
    else {
        return;
    };
    let (r, b) = (l + w, t + h);
    let (mut left, mut right, mut above, mut below) = (0_f32, sw, 0_f32, sh);
    for &(id, x, y, ww, hh) in &rt.hud_rects {
        if is_selected(id) {
            continue;
        }
        if y < b && y + hh > t {
            if x + ww <= l {
                left = left.max(x + ww);
            }
            if x >= r {
                right = right.min(x);
            }
        }
        if x < r && x + ww > l {
            if y + hh <= t {
                above = above.max(y + hh);
            }
            if y >= b {
                below = below.min(y);
            }
        }
    }
    let ink = mix(accent, WHITE, 0.5);
    for (v, start, end, cross) in [
        (false, left, l, t + h * 0.5),
        (false, r, right, t + h * 0.5),
        (true, above, t, l + w * 0.5),
        (true, b, below, l + w * 0.5),
    ] {
        if end < start {
            continue;
        }
        let length = end - start;
        let mid = (start + end) * 0.5;
        let (cx, cy) = if v { (cross, mid) } else { (mid, cross) };
        c.push_solid(|d| {
            let stroke = s.max(1.);
            if v {
                d.push_rect(cx, start, stroke, length, alpha(ink, 0.8));
                for at in [start, end] {
                    d.push_rect(cx - 4. * s, at, 8. * s, stroke, ink);
                }
            } else {
                d.push_rect(start, cy, length, stroke, alpha(ink, 0.8));
                for at in [start, end] {
                    d.push_rect(at, cy - 4. * s, stroke, 8. * s, ink);
                }
            }
        });
        let text = format!("{} px", length.round() as u32);
        let width = c.measure(13. * s, true, true, &text) + 18. * s;
        let height = 23. * s;
        let x = (cx - width * 0.5
            + if v && length < height + 10. * s {
                width * 0.5 + 8. * s
            } else {
                0.
            })
        .clamp(0., (sw - width).max(0.));
        let y = (cy
            - height * 0.5
            - if !v && length < width + 8. * s {
                height + 4. * s
            } else {
                0.
            })
        .clamp(0., (sh - height).max(0.));
        c.panel(
            [x, y, width, height],
            7. * s,
            s,
            [0.045, 0.052, 0.086, 0.97],
            alpha(ink, 0.65),
        );
        let light = c.light;
        c.light = false;
        c.text_centered_in(
            x,
            y,
            width,
            height,
            13. * s,
            true,
            true,
            &text,
            WHITE,
            false,
        );
        c.light = light;
    }
}

impl OverlayUiState {
    /// Use the hit rectangles so blur tracks each moving panel.
    pub fn editor_glass_regions(&self, rt: &OverlayRuntime) -> Vec<[u32; 5]> {
        if rt.mode != crate::overlay_state::OverlayMode::HudEditor
            || !rt.store.prefs.glass_menu
            || rt
                .hud_library
                .as_ref()
                .is_some_and(|lib| lib.placement().is_some())
        {
            return Vec::new();
        }
        self.hits
            .iter()
            .filter(|hit| hit.action == HitAction::ModalConsume)
            .map(|hit| {
                [
                    hit.x.round() as u32,
                    hit.y.round() as u32,
                    hit.w.round() as u32,
                    hit.h.round() as u32,
                    7,
                ]
            })
            .collect()
    }
}
