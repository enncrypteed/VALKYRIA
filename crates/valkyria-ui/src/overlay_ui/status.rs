//! Compact status for mods controlled entirely by the header switch.
use super::{DARK_INK, INK, INK_2, WHITE, canvas::Canvas, icons, motion::alpha, tokens};
use crate::overlay_state::{ModId, OverlayRuntime, OverlayTelemetry};

pub(super) fn draw(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    tel: &OverlayTelemetry,
    id: ModId,
    [x, y, w, h]: [f32; 4],
    dp: f32,
) -> f32 {
    let blocked = rt.blocked_reason(id, &tel.server_host);
    let active = rt.is_mod_active(id, &tel.server_host);
    let accent = super::native::accent(rt, 1.);
    let edge = if c.light { DARK_INK } else { WHITE };
    let card = super::native::Theme::new(rt).card;
    let width = w.min(590. * dp);
    let height = 216. * dp;
    let left = x + (w - width) * 0.5;
    let top = y + (h - height).max(0.) * 0.4 - rt.scroll_y;
    let center = x + w * 0.5;
    let message = if id == ModId::Exclusive {
        "F11 requests exclusive display access when enabled and borderless when off."
    } else { id.meta().desc };
    let reason;
    let status = if let Some(server) = blocked {
        reason = format!("Unavailable on {server}");
        &reason
    } else if active {
        "Enabled"
    } else {
        "Disabled"
    };
    c.panel(
        [left, top, width, height],
        tokens::PANEL * dp,
        dp,
        alpha(card, if c.glass { 0.86 } else { 1. }),
        alpha(edge, 0.10),
    );
    let tint = if active { accent } else { c.foreground(INK_2) };
    c.push_solid(|d| d.push_circle(center, top + 51. * dp, 31. * dp, alpha(tint, 0.12)));
    icons::symbol(
        c,
        icons::mod_symbol(id),
        center,
        top + 51. * dp,
        34. * dp,
        tint,
    );
    let badge = c.measure(14. * dp, true, true, status) + 32. * dp;
    c.panel(
        [center - badge * 0.5, top + 164. * dp, badge, 30. * dp],
        15. * dp,
        dp,
        alpha(tint, 0.10),
        alpha(tint, 0.23),
    );
    for (text, size, cy, bold, color) in [
        (id.meta().name, 22., 104., true, INK),
        (message, 15., 134., false, INK_2),
        (status, 14., 179., true, tint),
    ] {
        let px = size * dp;
        let px = px * ((width - 36. * dp) / c.measure(px, bold, true, text).max(1.)).min(1.);
        c.text_centered_in(
            left,
            top + (cy - 15.) * dp,
            width,
            30. * dp,
            px,
            bold,
            true,
            text,
            color,
            false,
        );
    }
    height
}
