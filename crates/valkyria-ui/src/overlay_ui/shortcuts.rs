//! A small, local action menu for the card under the pointer. The scene and
//! catalog keep their current positions, and outside clicks only close the menu.
use super::{
    DARK_INK, HitAction, HitRegion, INK, INK_2, OverlayActionOutput, OverlayInput, OverlayUiState,
    WHITE, actions,
    canvas::Canvas,
    catalog,
    detail::Part,
    frost, icons,
    motion::{alpha, mix},
    widgets,
};
use crate::{
    modern_font::Symbol,
    overlay_state::{ModId, OverlayRuntime},
};

#[derive(Debug, Clone)]
pub(super) struct Menu {
    id: ModId,
    anchor: [f32; 2],
    selected: Option<usize>,
    cursor: [f32; 2],
}

fn entries(rt: &OverlayRuntime, id: ModId) -> [(&'static str, Symbol, HitAction); 4] {
    let fav = rt.store.prefs.favorites.contains(&id);
    let enabled = rt.store.profile().get(id).enabled;
    [
        (
            "Open settings",
            Symbol::Gear,
            HitAction::OpenModSettings(id),
        ),
        (
            if enabled { "Disable" } else { "Enable" },
            if enabled { Symbol::EyeOff } else { Symbol::Eye },
            HitAction::ToggleMod(id),
        ),
        (
            if fav { "Unfavorite" } else { "Favorite" },
            if fav {
                Symbol::StarFilled
            } else {
                Symbol::Star
            },
            HitAction::ToggleFavorite(id),
        ),
        ("Reset to defaults", Symbol::Reset, HitAction::ResetMod(id)),
    ]
}

pub(super) fn input(
    rt: &mut OverlayRuntime,
    ui: &OverlayUiState,
    i: &OverlayInput<'_>,
    host: &str,
    out: &mut OverlayActionOutput,
) -> bool {
    if !catalog::active(rt)
        || rt.color_picker.is_some()
        || rt.capturing_keybind.is_some()
        || rt.studio.card_drag.is_some()
    {
        rt.studio.shortcuts = None;
        return false;
    }
    let pointed = || {
        ui.hits
            .iter()
            .rev()
            .find(|h| h.contains(i.mouse_x, i.mouse_y))
            .map(|h| &h.action)
    };
    if let Some(mut menu) = rt.studio.shortcuts.take() {
        if i.escape_pressed || i.right_pressed || i.scroll_delta != 0 {
            rt.invalidate();
            return true;
        }
        if [i.mouse_x, i.mouse_y] != menu.cursor {
            menu.cursor = [i.mouse_x, i.mouse_y];
            menu.selected = None;
        }
        let items = entries(rt, menu.id);
        let index = if i.left_pressed {
            // Accept only menu entries from a rendered popup, never the card beneath it.
            if ui.shortcut_owner == Some(menu.id) {
                items.iter().position(|(_, _, a)| Some(a) == pointed())
            } else {
                None
            }
        } else if i.enter_pressed {
            menu.selected
        } else {
            if let Some(key @ ("ArrowDown" | "ArrowUp")) = i.last_pressed_key {
                let n = items.len();
                menu.selected = Some(if key == "ArrowDown" {
                    menu.selected.map_or(0, |v| (v + 1) % n)
                } else {
                    menu.selected.map_or(n - 1, |v| (v + n - 1) % n)
                });
                rt.invalidate();
            }
            rt.studio.shortcuts = Some(menu);
            return true;
        };
        if let Some(index) = index {
            actions::apply(items[index].2.clone(), rt, i, host, out);
        }
        rt.invalidate();
        return true;
    }
    if i.right_pressed
        && let Some(
            HitAction::OpenModSettings(id)
            | HitAction::ToggleFavorite(id)
            | HitAction::ToggleMod(id),
        ) = pointed()
    {
        rt.studio.shortcuts = Some(Menu {
            id: *id,
            anchor: [i.mouse_x, i.mouse_y],
            selected: None,
            cursor: [i.mouse_x, i.mouse_y],
        });
        rt.search_focused = false;
        rt.invalidate();
        return true;
    }
    false
}

pub(super) fn draw(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    ui: &mut OverlayUiState,
    mouse: [f32; 2],
    screen: [f32; 2],
    dp: f32,
) {
    let Some(menu) = rt.studio.shortcuts.as_ref() else {
        return;
    };
    ui.shortcut_owner = Some(menu.id);
    let accent = catalog::accent(rt);
    let ink = widgets::focus_ink(accent, c.light);
    let edge = if c.light { DARK_INK } else { WHITE };
    let entries = entries(rt, menu.id);
    let w = 216. * dp;
    let h = (51. + 35. * entries.len() as f32) * dp;
    let margin = 9. * dp;
    let fit = |v: f32, size: f32, bound: f32| {
        let start = if v + size + margin > bound {
            v - size
        } else {
            v
        };
        start
            .clamp(margin, (bound - size - margin).max(margin))
            .round()
    };
    let x = fit(menu.anchor[0], w, screen[0]);
    let y = fit(menu.anchor[1], h, screen[1]);
    let rect = [x, y, w, h];
    let card = super::native::Theme::new(rt).card;
    let light = c.light;
    let radius = c.metrics.radius(14.) * dp;
    c.shadow(rect, radius, 18. * dp, 0.42);
    c.push_solid(|d| {
        frost::pane(d, rect, radius, alpha(card, 0.98), accent, light, 0.42);
        d.push_rect(
            x + 13. * dp,
            y + 40. * dp,
            w - 26. * dp,
            dp,
            alpha(edge, 0.12),
        );
    });
    let name = menu.id.meta().name;
    let px = 14. * dp * ((w - 53. * dp) / c.measure(14. * dp, true, true, name).max(1.)).min(1.);
    icons::symbol(
        c,
        icons::mod_symbol(menu.id),
        x + 23. * dp,
        y + 21. * dp,
        18. * dp,
        ink,
    );
    c.text(
        x + 42. * dp,
        y + 21. * dp - px * 0.5,
        px,
        true,
        true,
        name,
        INK,
        false,
    );
    for (n, (label, icon, action)) in entries.into_iter().enumerate() {
        let top = y + (45. + 35. * n as f32) * dp;
        let hit = HitRegion::new([x + 6. * dp, top, w - 12. * dp, 35. * dp], action);
        let hot = menu
            .selected
            .map_or_else(|| hit.contains(mouse[0], mouse[1]), |v| v == n);
        let hover = ui.motion.over(Part::CardMenu(n), hot);
        if hover > 0.001 {
            c.push_solid(|d| {
                d.push_rounded_rect(
                    hit.x,
                    top,
                    hit.w,
                    hit.h,
                    8. * dp,
                    alpha(accent, 0.22 * hover),
                )
            });
        }
        let cy = top + 17.5 * dp;
        icons::symbol(c, icon, x + 23. * dp, cy, 16. * dp, mix(INK_2, ink, hover));
        c.text(
            x + 42. * dp,
            cy - 7. * dp,
            14. * dp,
            true,
            true,
            label,
            mix(INK, WHITE, hover),
            false,
        );
        ui.hits.push(hit);
    }
}
