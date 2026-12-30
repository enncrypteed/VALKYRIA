//! Shared motion and surfaces for the settings toolbar and segmented controls.
use super::canvas::LabelRole;
use super::{
    DARK_INK, HitAction, HitRegion, INK, INK_2, OverlayUiState, WHITE,
    canvas::Canvas,
    icons::{IconKind, draw_icon},
    motion::{alpha, mix},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Part {
    Metric(usize),
    Header(usize),
    Filter,
    FilterFocus,
    Master,
    Heading(usize),
    Undo,
    Unbind(usize),
    CardMenu(usize),
    Reset(usize),
    Preset(usize),
    GroupReset(usize),
    Selection(usize),
    WardrobeTab,
    Segment(usize, usize),
    Swatch(usize, usize),
    Color(usize, usize),
    Tool(usize),
    Slider(usize),
    SliderValue(usize),
    Grip(usize),
    CompareHandle,
    Scene(usize),
}

pub(super) fn plate(
    c: &mut Canvas<'_>,
    rect: [f32; 4],
    dp: f32,
    accent: [f32; 4],
    hover: f32,
    selected: bool,
) {
    let line = if c.light { DARK_INK } else { WHITE };
    let surface = if c.glass {
        if c.light { [0.98, 0.98, 1., 0.90] } else { [0.105, 0.108, 0.133, 0.92] }
    } else {
        alpha(line, 0.048)
    };
    let active = if c.glass { mix(surface, accent, 0.15) } else { alpha(accent, 0.16) };
    let fill = if selected { active } else { mix(surface, active, hover) };
    let border = mix(
        alpha(line, 0.112),
        alpha(accent, 0.54),
        hover.max(if selected { 0.56 } else { 0. }),
    );
    c.panel(rect, super::tokens::CONTROL * dp, dp, fill, border);
}

/// A group shares one perimeter. Internal joins are square so the fill
/// reaches the exact same boundary as the action that owns it.
pub(super) fn segment_fill(c:&mut Canvas<'_>, rect:[f32;4],radius:f32,
    left:bool,right:bool,fill:[f32;4]) {
    let [x,y,w,h]=rect;
    c.push_solid(|d| d.push_rounded_rect_corners(x,y,w,h,radius,left,right,right,left,fill));
}

pub(super) const COMMAND_LABEL: f32 = 15.;

#[allow(clippy::too_many_arguments)]
pub(super) fn command(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    rect: [f32; 4],
    mouse: [f32; 2],
    dp: f32,
    icon: Option<IconKind>,
    text: &str,
    action: HitAction,
    accent: [f32; 4],
    active: bool,
    part: Part,
) {
    let [x, y, w, h] = rect;
    let hit = HitRegion { x, y, w, h, action };
    let hover = ui.motion.over(part, hit.contains(mouse[0], mouse[1]));
    let press = ui.motion.press(&hit.action);
    let toolbar = matches!(part, Part::Header(_));
    if hover > 0.001 || active || press > 0.001 {
        let opacity = if active {0.14 + hover * 0.06 + press*0.08} else {hover*0.16 + press*0.12};
        let radius=c.metrics.radius(if toolbar && c.glass {11.} else {super::tokens::CONTROL})*dp;
        segment_fill(c,rect,radius,!toolbar || part==Part::Header(0),!toolbar,alpha(accent,opacity));
        ui.motion.click_glint(c,&hit.action,rect,radius);
    }
    let ink = if active {
        accent
    } else {
        mix(INK_2, INK, if toolbar { 0.62 + 0.38 * hover } else { hover })
    };
    let copy = matches!(hit.action, HitAction::Studio(super::StudioAction::Copy));
    let iw = if icon.is_some() {
        if toolbar { 26. * dp } else { 22. * dp }
    } else if copy {
        18. * dp
    } else {
        0.
    };
    let size = if toolbar { COMMAND_LABEL * dp } else { (super::tokens::CAPTION - press * 0.6) * dp };
    let px =
        size * ((w - iw - 10. * dp) / c.measure(size, true, true, text).max(1.)).clamp(0.35, 1.);
    let tw = c.measure(px, true, true, text);
    let left = x + (w - tw - iw) * 0.5;
    if let Some(ic) = icon {
        draw_icon(
            c,
            ic,
            left + (if toolbar { 9. } else { 7. }) * dp,
            y + h * 0.5,
            (if toolbar { 18. } else { 15. + 1.2 * hover }) * dp,
            mix(ink, accent, hover),
        );
    }
    if copy {
        let cy = y + h * 0.5;
        let tint = mix(ink, accent, hover);
        c.push_solid(|d| {
            d.push_rounded_border(
                left,
                cy - 6. * dp,
                9. * dp,
                9. * dp,
                2. * dp,
                false,
                alpha(tint, 0.65),
            );
            d.push_rounded_rect(
                left + 3. * dp,
                cy - 3. * dp,
                9. * dp,
                9. * dp,
                2. * dp,
                DARK_INK,
            );
            d.push_rounded_border(
                left + 3. * dp,
                cy - 3. * dp,
                9. * dp,
                9. * dp,
                2. * dp,
                false,
                tint,
            );
        });
    }
    if toolbar && c.modern_font.is_some() {
        // Align commands to one cap line regardless of descenders in a binding.
        c.label(left+iw,y+(h-px)*0.5,px,LabelRole::Selected,text,ink);
    } else {
        c.text_centered_in(left + iw, y, tw, h, px, true, true, text, ink, false);
    }
    ui.hits.push(hit);
}

// Interpolate the actual interval, so uneven labels, resizing and display scale
// changes cannot misalign the moving thumb with the selected option.
#[allow(clippy::too_many_arguments)]
pub(super) fn segments(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    rect: [f32; 4],
    mouse: [f32; 2],
    dp: f32,
    key: usize,
    opts: &[&str],
    active: usize,
    accent: [f32; 4],
    action: impl Fn(usize) -> HitAction,
) {
    if opts.is_empty() {
        return;
    }
    let [x, y, w, h] = rect;
    // Equal cells give short names the same target as long ones. All labels
    // use one font size and one cap line, including names with descenders.
    let bh = h;
    let cell = w / opts.len() as f32;
    let boundary = |i: usize| {
        if i == opts.len() {
            x + w
        } else {
            x + cell * i as f32
        }
    };
    let widest = opts
        .iter()
        .map(|name| c.measure(13. * dp, true, true, name))
        .fold(1., f32::max);
    let size = 13. * dp * ((cell - 10. * dp) / widest).clamp(0.55, 1.);
    let baseline_center = (y + bh * 0.5).round();
    let pos = ui
        .motion
        .detail(
            Part::Selection(key),
            active.min(opts.len() - 1) as f32,
            0.19,
        )
        .clamp(0., (opts.len() - 1) as f32);
    let i = pos.floor() as usize;
    let t = pos - i as f32;
    let j = (i + 1).min(opts.len() - 1);
    let thumb = boundary(i) + (boundary(j) - boundary(i)) * t;
    let end = boundary(i + 1) + (boundary(j + 1) - boundary(i + 1)) * t;
    let span = end - thumb;
    let top = y;
    // Keep the text, seam and hit areas fixed while the inset selection glides.
    let chosen = if c.light {
        alpha(accent, 0.18)
    } else {
        let deep = ((0.29 - super::catalog::luminance(accent)) / 0.08).clamp(0., 1.);
        mix(accent, [0., 0., 0., 1.], 0.13 * deep)
    };
    let fg = if c.light {
        DARK_INK
    } else {
        super::catalog::on_fill(chosen)
    };
    let line = if c.light { DARK_INK } else { WHITE };
    let radius = c.metrics.radius(8. * dp).min(bh * 0.5);
    let base = if c.light {
        alpha(WHITE, 0.64)
    } else {
        alpha(DARK_INK, 0.60)
    };
    c.panel([x, y, w, bh], 8. * dp, dp, base, alpha(line, 0.14));
    // Clip only the outside corners of the strip. The selected cell has
    // exactly the same bounds as its hit area, without a second inset pill.
    segment_fill(
        c,
        [thumb, top, span, bh],
        radius,
        thumb - x < radius,
        x + w - end < radius,
        chosen,
    );
    for (j, &label) in opts.iter().enumerate() {
        let bx = boundary(j);
        let bw = boundary(j + 1) - bx;
        let hit = HitRegion::new([bx, top, bw, bh], action(j));
        let hot = hit.contains(mouse[0], mouse[1]);
        let hover = ui.motion.over(Part::Segment(key, j), hot);
        let covered = ((thumb + span).min(bx + bw) - thumb.max(bx)).max(0.) / bw.max(1.);
        let press = ui.motion.press(&hit.action);
        if hover > 0.001 || press > 0.001 {
            let inner = [bx, top, bw, bh];
            segment_fill(
                c,
                inner,
                radius,
                j == 0,
                j + 1 == opts.len(),
                alpha(line, hover * 0.075 * (1. - covered)),
            );
            if hot && hover > 0.001 {
                c.push_solid(|d| {
                    d.push_clipped_glow(
                        mouse,
                        47. * dp,
                        inner,
                        radius,
                        alpha(line, hover * 0.09 * (1. - covered)),
                    )
                });
            }
            ui.motion.click_glint(c, &hit.action, inner, radius);
        }
        let color = mix(
            mix(INK_2, INK, hover),
            fg,
            ((covered - 0.32) / 0.36).clamp(0., 1.),
        );
        let text_w = c.measure(size, true, true, label);
        let role = if j == active {LabelRole::Selected} else {LabelRole::Label};
        c.label((bx+(bw-text_w)*0.5).round(),baseline_center-size*0.5,size,role,label,color);
        ui.hits.push(hit);
    }
}
