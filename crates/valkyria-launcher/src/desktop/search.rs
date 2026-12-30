//! Shared text fields for Mods, Settings, Wardrobe and Logs.
use super::*;

pub(super) fn search_label(response: &Response, label: &str, value: &str) {
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(WidgetType::TextEdit, response.enabled(), label);
        info.current_text_value = Some(value.to_owned());
        info
    });
}

pub(super) fn search_field(ui: &mut Ui, r: Rect, query: &mut String, ph: &str) -> bool {
    search_field_with_radius(ui, r, query, ph, 10.)
}

pub(super) fn search_field_with_radius(
    ui: &mut Ui,
    r: Rect,
    query: &mut String,
    ph: &str,
    radius: f32,
) -> bool {
    let width = r.width();
    let p = ui.painter().clone();
    let c = palette(ui);
    let field_id = ui.id().with(ph);
    if search_shortcut(ui) {
        ui.memory_mut(|m| m.request_focus(field_id));
    }
    let input = Rect::from_min_max(r.min, r.max - vec2(if query.is_empty() { 0. } else { 34. }, 0.));
    if ui
        .interact(input, field_id.with("frame"), pointer_click())
        .on_hover_cursor(CursorIcon::Text)
        .clicked()
    {
        ui.memory_mut(|m| m.request_focus(field_id));
    }
    let focus = ui.memory(|m| m.has_focus(field_id));
    let halo = transition(ui.ctx(), field_id.with("glow"), focus, 0.16);
    let over = transition(
        ui.ctx(),
        field_id.with("hover"),
        ui.rect_contains_pointer(r),
        0.14,
    );
    if halo > 0.01 {
        p.rect_filled(r.expand(3.), radius + 3., c.accent.gamma_multiply(0.10 * halo));
    }
    p.rect_filled(r, radius, blend(buttons::surface(c), c.hover, 0.44 * over));
    p.rect_stroke(
        r,
        radius,
        Stroke::new(1_f32, blend(buttons::edge(c), c.accent, halo.max(0.36 * over))),
    );
    glyph(
        &p,
        "Search",
        r.left_center() + vec2(18., 0.),
        16.,
        if focus { c.accent } else { c.sub },
    );
    let area = box_at(r.left() + 34., r.top() + 7., width - 68., 25.);
    let res = ui.put(
        area,
        TextEdit::singleline(query)
            .id(field_id)
            .font(medium(13.))
            .frame(false)
            .clip_text(true),
    );
    search_label(&res, ph, query);
    if !query.is_empty() {
        let at = r.right_center() - vec2(17., 0.);
        let clear = hit(ui, Rect::from_center_size(at, Vec2::splat(28.)), "clear-search");
        clear.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Clear search"));
        let t = transition(ui.ctx(), clear.id, clear.hovered() || clear.has_focus(), 0.12);
        p.rect_filled(
            Rect::from_center_size(at, Vec2::splat(24.)),
            buttons::CONTROL_RADIUS,
            c.accent.gamma_multiply(0.13 * t),
        );
        if clear.has_focus() {
            p.circle_stroke(at, 12., Stroke::new(1.5_f32, c.accent));
        }
        glyph(&p, "Close", at, 14., blend(c.sub, c.accent, t));
        if clear.on_hover_text("Clear search").clicked() {
            query.clear();
            res.request_focus();
            return true;
        }
    }
    res.changed()
}
