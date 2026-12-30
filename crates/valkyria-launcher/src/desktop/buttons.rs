//! Shared violet actions over the launcher scenes.
use super::*;

pub(super) const PANEL_RADIUS: f32 = 8.;
pub(super) const CONTROL_RADIUS: f32 = 6.;

pub(super) fn primary(ui: &Ui, bounds: Rect, response: &Response) -> (Rect, f32) {
    primary_with_radius(ui, bounds, response, 13.)
}

pub(super) fn primary_with_radius(ui: &Ui, bounds: Rect, response: &Response, max_radius: f32) -> (Rect, f32) {
    let pal = palette(ui);
    let p = ui.painter();
    let hot = transition(
        ui.ctx(),
        response.id.with("action-hot"),
        response.hovered() || response.has_focus(),
        0.18,
    );
    let press = transition(
        ui.ctx(),
        response.id.with("action-down"),
        response.is_pointer_button_down_on(),
        0.075,
    );
    let moving = !ui.ctx().data(|d| {
        d.get_temp::<bool>(Id::new("reduce-motion"))
            .unwrap_or(false)
    });
    let rect = if moving {
        bounds
            .translate(vec2(0., -1.6 * hot + 2.6 * press))
            .shrink2(vec2(2., 0.75) * press)
    } else {
        bounds
    };
    let radius = (rect.height() * 0.22).max(9.).min(max_radius);
    let mut halo = epaint::RectShape::filled(
        rect.shrink(3.).translate(vec2(0., 5.)),
        radius,
        pal.primary.gamma_multiply(0.31 + hot * 0.28 - press * 0.16),
    );
    halo.blur_width = 19. + hot * 9.;
    p.add(halo);
    let tint = blend(pal.primary, Color32::WHITE, 0.07 * hot);
    p.rect_filled(rect, radius, blend(tint, Color32::BLACK, press * 0.12));
    pointer_glow(p, rect, radius, response, Color32::WHITE, hot * 0.15);
    p.rect_stroke(
        rect,
        radius,
        Stroke::new(1_f32, glass((59. + hot * 45.) as u8)),
    );
    if response.has_focus() {
        p.rect_stroke(rect.expand(3.), radius + 3., Stroke::new(1.5_f32, pal.ink));
    }
    (rect, hot)
}

pub(super) fn surface(pal: theme::Palette) -> Color32 {
    if pal.neutral {
        return glass_panel(pal);
    }
    if pal.light {
        rgba(255, 255, 255, 158)
    } else {
        rgba(18, 19, 33, 138)
    }
}
pub(super) fn glass_panel(pal: theme::Palette) -> Color32 {
    // egui blends the launcher in gamma space. Scale the white channels
    // with alpha so highlights retain the scene instead of clipping to white.
    if pal.light { Color32::WHITE.gamma_multiply(0.47) } else { rgba(23, 24, 26, 123) }
}

pub(super) fn edge(pal: theme::Palette) -> Color32 {
    pal.ink.gamma_multiply(if pal.light { 0.14 } else { 0.16 })
}
pub(super) fn group(ui: &Ui, r: Rect) {
    let pal = palette(ui);
    ui.painter()
        .rect(r, 12., surface(pal), Stroke::new(1_f32, edge(pal)));
}
pub(super) fn segment(ui: &Ui, r: Rect, b: &Response, active: bool) -> Color32 {
    let t = transition(ui.ctx(), b.id.with("selected"), active, 0.17);
    segment_fill(ui, r, 8., t);
    segment_label(ui, r, b, t, 8.)
}

fn segment_tint(pal: theme::Palette) -> Color32 {
    if pal.neutral { pal.ink.gamma_multiply(0.54) } else if pal.light { pal.primary } else { Color32::from_rgb(156, 126, 255) }
}

pub(super) fn segment_fill(ui: &Ui, r: Rect, radius: f32, amount: f32) {
    let tint = segment_tint(palette(ui));
    ui.painter().rect(
        r, radius, tint.gamma_multiply(0.28 * amount),
        Stroke::new(1_f32, tint.gamma_multiply(0.36 * amount)),
    );
}

pub(super) fn segment_label(ui: &Ui, r: Rect, b: &Response, t: f32, radius: f32) -> Color32 {
    let pal = palette(ui);
    let p = ui.painter();
    let hot = transition(
        ui.ctx(),
        b.id.with("over"),
        b.hovered() || b.has_focus(),
        0.13,
    );
    p.rect_filled(r, radius, segment_tint(pal).gamma_multiply(0.12 * hot));
    if b.has_focus() {
        p.rect_stroke(r, radius, Stroke::new(1_f32, pal.accent));
    }
    pointer_glow(p, r, radius, b, pal.ink, hot * 0.09);
    let text = if pal.neutral {
        pal.ink
    } else if pal.light {
        pal.accent
    } else {
        Color32::from_rgb(225, 216, 255)
    };
    blend(blend(pal.ink, pal.sub, 0.38 * (1. - hot)), text, t)
}

// Soften only a partially visible row. Keep its hit box and keyboard order intact.
pub(super) fn scrolling(ui: &Ui, card: Rect) -> Painter {
    let mut paint = ui.painter().clone();
    let fraction = (paint.clip_rect().intersect(card).height() / card.height()).clamp(0., 1.);
    paint.multiply_opacity(fraction * fraction * (3. - 2. * fraction));
    paint
}
