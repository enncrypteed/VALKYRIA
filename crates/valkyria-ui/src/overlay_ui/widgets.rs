//! Common overlay controls and theme previews.

use super::{ColorTarget, HitAction, HitRegion, INK, INK_2, OverlayUiState, WHITE};
use super::canvas::Canvas;
use super::icons::{IconKind, draw_icon};
use super::motion::{alpha, mix};
use crate::overlay_state::OverlayRuntime;

/// Use the switch's animated value, so text and thumb settle on the same frame.
pub(super) fn label_strength(level: f32, hover: f32) -> f32 {
    let emphasis = level + (1. - level) * hover * 0.8;
    0.75 + 0.25 * emphasis.clamp(0., 1.)
}

/// The foreground pass maps white to the light theme's dark text when needed.
pub(super) fn state_label(level: f32, hover: f32) -> [f32; 4] {
    alpha(WHITE, label_strength(level, hover))
}

pub(super) fn theme_rgb(rt: &OverlayRuntime, target: ColorTarget) -> [u8; 3] {
    rt.color_picker.as_ref().and_then(|picker| picker.preview_rgb(target)).unwrap_or_else(|| target.current(rt))
}

/// Derive control colors from the live picker without changing its saved RGB.
pub(super) fn interaction(accent: [f32;4], light: bool) -> [f32;4] {
    let l = super::catalog::luminance(accent);
    let mut color = accent;
    let peak = accent[0].max(accent[1]).max(accent[2]);
    for c in &mut color[..3] { *c = (*c - (peak - *c) * 0.39).max(0.); }
    if light { super::catalog::accent_ink(color, true) }
    else { mix(color, WHITE, ((0.12 - l) * 2.8).max(0.)) }
}

/// Keep literal matches more saturated than the surrounding secondary text.
pub(super) fn search_ink(accent: [f32;4], light: bool) -> [f32;4] {
    if light { focus_ink(accent, true) }
    else { super::catalog::accent_ink(accent, false) }
}

pub(super) fn focus_ink(accent: [f32;4], light: bool) -> [f32;4] {
    let ink = super::catalog::accent_ink(accent, light);
    mix(ink, if light { super::DARK_INK } else { WHITE }, if light { 0.12 } else { 0.42 })
}

/// Keep thin marks legible even with black as the fill color.
pub(super) fn detail_ink(accent: [f32; 4]) -> [f32; 4] {
    let light = accent[0] * 0.299 + accent[1] * 0.587 + accent[2] * 0.114;
    mix(accent, WHITE, (0.46 - light).max(0.))
}

/// Keep the same track, thumb clearance and travel in cards, settings and preferences.
pub(super) fn switch(canvas: &mut Canvas<'_>, [cx, cy]: [f32; 2], height: f32, level: f32,
    accent: [f32; 4], hover: f32) {
    let (light,glass)=(canvas.light,canvas.glass);
    canvas.push_solid(|d| paint_switch(d,[cx,cy],height,level,accent,hover,light,glass));
}

/// Draw a switch in physical pixels on either a menu or overlay draw list.
#[allow(clippy::too_many_arguments)]
pub fn paint_switch(d:&mut crate::quad::UiDrawList,[cx,cy]:[f32;2],height:f32,level:f32,
    accent:[f32;4],hover:f32,light:bool,glass:bool) {
    let h = height.round().max(6.);
    let w = (height * super::tokens::SWITCH_ASPECT).round().max(h);
    let r = h * 0.5;
    let (x, y) = ((cx - w * 0.5).round(), (cy - r).round());
    let off = if light { [0.60, 0.62, 0.69, 1.] } else { [0.245, 0.255, 0.31, 1.] };
    let track = interaction(accent, light);
    // Keep the white knob visible even on pastel and white tracks.
    let track = mix(track, super::DARK_INK,
        ((super::catalog::luminance(track) - 0.32) * 0.62).clamp(0., 0.44));
    // The light comes on before the thumb finishes settling.
    let light_level = level * level * (3. - 2. * level);
    let fill = mix(off, track, light_level);
    let knob = [0.985, 0.987, 1., 1.];
    let stroke = if light { super::DARK_INK } else { WHITE };

        d.push_rounded_rect(x, y, w, h, r, fill);
        d.push_rounded_border(x, y, w, h, r, false,
            alpha(stroke, if glass { 0.13 } else { 0.18 } + hover * 0.18));
        let thumb = r * (0.76 + 0.04 * hover);
        let travel = 4. * level * (1. - level) * r * 0.34;
        let mid = x + r + (w - h) * level;
        d.push_circle(mid, y + r + 0.85, thumb + 0.55, alpha(super::DARK_INK, 0.32));
        d.push_rounded_rect(mid - thumb - travel * 0.5, y + r - thumb,
            2. * thumb + travel, 2. * thumb, thumb, knob);
}

/// Keep all hover feedback inside the control. Only a drag adds a focus ring.
pub(super) fn slider_thumb(
    d: &mut crate::quad::UiDrawList, [x, y]: [f32; 2], dp: f32, ink: [f32; 4], active: f32, grip: f32,
) {
    let r = (7.5 + 0.85 * active) * dp;
    if grip > 0.005 {
        d.push_circle(x, y, r + 3. * dp, alpha(ink, 0.21 * grip));
    }
    d.push_circle(x, y + dp, r + 0.6 * dp, alpha(super::DARK_INK, 0.28));
    d.push_circle(x, y, r, mix(WHITE, ink, 0.42 + 0.58 * active));
    d.push_circle(x, y, r - (1.5 + grip) * dp, WHITE);
}

pub(super) fn draw_switch_visual(
    canvas: &mut Canvas<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    level: f32,
    accent: [f32; 4],
) {
    if canvas.modern_menu {
        switch(canvas, [x + w * 0.5, y + h * 0.5], h, level, accent, 0.);
        return;
    }
    let u = h / 11.;
    let l = x + (w - h) * 0.5;
    canvas.push_solid(|d| {
        d.push_rect(l, y, h, h, mix([0.04, 0.055, 0.072, 0.84], mix(accent, WHITE, 0.7), level));
        d.push_border(l, y, h, h, u.max(1.), alpha(INK, 0.42 + level * 0.4));
        for (i, (a, b)) in
            [(2., 5.), (3., 6.), (4., 7.), (5., 6.), (6., 5.), (7., 4.), (8., 3.)].into_iter().enumerate()
        {
            let opacity = (level * 7. - i as f32).clamp(0., 1.);
            if opacity > 0. {
                d.push_rect(l + a * u, y + b * u, u, 2. * u, alpha([0.08, 0.11, 0.15, 1.], opacity));
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn tile(canvas: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, dp: f32, hover: bool, active: bool) {
    if canvas.light {
        let c=crate::menus::TitleTheme::Light.colors();
        let fill=if active {c.selected} else if hover {c.border} else {c.base};
        canvas.panel([x,y,w,h],9.*dp,dp,fill,c.border);
        return;
    }
    let bg = if hover {
        [0.17, 0.196, 0.23, 0.98]
    } else if active {
        [0.125, 0.147, 0.175, 0.98]
    } else {
        [0.074, 0.092, 0.116, 0.89]
    };
    let edge = alpha(INK, if hover { 0.68 } else if active { 0.40 } else { 0.17 });
    let bg = if canvas.glass { alpha(bg, if active || hover {0.49} else {0.31}) } else { bg };
    canvas.panel([x, y, w, h], 9. * dp, (2. * dp).round().max(1.), bg, edge);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_pill_button(
    canvas: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    icon: Option<IconKind>,
    label: &str,
    active: bool,
    primary: bool,
    accent: [f32; 4],
    _accent_soft: [f32; 4],
    mouse_x: f32,
    mouse_y: f32,
    dp: f32,
    action: HitAction,
) {
    let hov = mouse_x >= x && mouse_x <= x + w && mouse_y >= y && mouse_y <= y + h;
    let modern = canvas.modern_menu;
    let hover = if modern { ui.motion.button_hover(&action, hov) } else { u8::from(hov) as f32 };
    let press = if modern { ui.motion.press(&action) } else { 0. };
    let fg = if canvas.light {
        let c = crate::menus::TitleTheme::Light.colors();
        if matches!(action, HitAction::DeleteProfile(_)) { [0.69, 0.12, 0.22, 1.] }
        else if primary || active { c.accent } else { mix(c.text, c.accent, hover) }
    } else if primary && modern {
        super::menu::bar_ink(accent, WHITE)
    } else if primary {
        WHITE
    } else if active {
        mix(accent, WHITE, 0.76)
    } else if matches!(action, HitAction::DeleteProfile(_)) {
        mix(accent, WHITE, 0.15 + 0.21 * hover)
    } else {
        mix(INK_2, INK, hover)
    };
    // Animate the face inside its original hit area. Keep labels pixel-aligned.
    let inset = 1.5 * dp * press;
    let face = [x + inset, y + inset, w - 2. * inset, h - 2. * inset];
    if modern {
        let (bg, edge) = if canvas.light {
            let c = crate::menus::TitleTheme::Light.colors();
            let fill = if active || primary { c.selected } else { mix(c.base, c.selected, hover * 0.48) };
            (fill, mix(c.border, c.accent, hover))
        } else if primary {
            (mix(accent, WHITE, 0.11 * hover), alpha(INK, 0.22 + 0.16 * hover))
        } else if active {
            (alpha(accent, 0.17 + 0.07 * hover), alpha(accent, 0.27 + 0.22 * hover))
        } else {
            let opacity = if canvas.glass { 0.31 + 0.18 * hover } else { 0.89 + 0.09 * hover };
            let bg = mix([0.074, 0.092, 0.116, 1.], [0.15, 0.16, 0.22, 1.], hover);
            (alpha(bg, opacity), mix(alpha(INK, 0.17), alpha(accent, 0.72), hover))
        };
        let corner = super::tokens::CONTROL * dp;
        canvas.panel(face, corner, dp, bg, edge);
        let radius = canvas.metrics.radius(corner);
        if hov && hover > 0.001 && ui.motion.icon_motion(1.) > 0. {
            let tint = if primary { WHITE } else { accent };
            canvas.push_solid(|d| d.push_clipped_glow(
                [mouse_x, mouse_y], (62. * dp).min(w), face, radius, alpha(tint, hover * 0.14),
            ));
        }
        ui.motion.click_glint(canvas, &action, face, radius);
    } else {
        tile(canvas, x, y, w, h, dp, hov, primary || active);
    }
    if let Some(ic) = icon {
        let px = 13.5 * dp;
        let available = (w - 34. * dp).max(1.);
        let px = px * (available / canvas.measure(px, true, modern, label).max(1.)).min(1.);
        let label_w = canvas.measure(px, true, modern, label);
        let start = x + (w - label_w - 22. * dp) * 0.5;
        let pop = if modern { ui.motion.icon_motion(hover) - press } else { 0. };
        draw_icon(canvas, ic, start + 7. * dp, y + h * 0.5, (15. + 1.4 * pop) * dp, fg);
        canvas.text(start + 22. * dp, y + (h - px) * 0.5, px, true, modern, label, fg, false);
    } else {
        let px = 13.5 * dp;
        let px = px * ((w - 14. * dp) / canvas.measure(px, true, modern, label).max(1.)).min(1.);
        canvas.text_centered_in(x, y, w, h, px, true, modern, label, fg, false);
        use crate::customization::SkyAction;
        let direction = match action {
            HitAction::Sky(SkyAction::Previous) => -1.,
            HitAction::Sky(SkyAction::Next) => 1.,
            _ => 0.,
        };
        if modern && direction != 0. && hover > 0.01 {
            let text = canvas.measure(px, true, true, label);
            if w - text > 44. * dp {
                let travel = ui.motion.icon_motion(hover);
                let tip = x + w * 0.5 + direction * (text * 0.5 + (10. + 4. * travel - 2. * press) * dp);
                let mid = y + h * 0.5;
                canvas.push_solid(|d| {
                    for dy in [-3.5, 3.5] {
                        d.push_solid_line(tip - direction * 3.5 * dp, mid + dy * dp, tip, mid,
                            1.5 * dp, 0.4 * dp, alpha(fg, 0.9 * hover));
                    }
                });
            }
        }
    }
    ui.hits.push(HitRegion { x, y, w, h, action });
}
