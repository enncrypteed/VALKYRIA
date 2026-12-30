//! Tab focus follows visible controls by action, never by a stale screen coordinate.
use super::{
    HitAction, HitRegion, OverlayActionOutput, OverlayInput, OverlayUiState, actions,
    canvas::Canvas,
};
use crate::overlay_state::{OverlayMode, OverlayRuntime};

fn eligible(hit: &HitRegion) -> bool {
    use HitAction::*;
    hit.h >= 6.
        && hit.w >= 6.
        && matches!(
            hit.action,
            NavPage(_)
                | Wardrobe(_)
                | PreviewDefaults
                | BackToMods
                | SelectCategory(_)
                | EnterEditor
                | QuickSearch
                | FocusSearch
                | ClearSearch
                | FilterOptions
                | ClearOptions
                | OpenModSettings(_)
                | ToggleMod(_)
                | Effect(super::EffectAction::Scene(_) | super::EffectAction::Zoom(_) | super::EffectAction::Playback | super::EffectAction::Reset)
                | ToggleFavorite(_)
                | FoldSection(..)
                | ToggleField(..)
                | SetSegment(..)
                | OpenColor(_)
                | PickColor(..)
                | ToggleChroma(_)
                | StartRebind(_)
                | Unbind(_)
                | JumpToModInEditor(_)
                | TogglePref(_)
                | SetInterfaceScale(_)
                | SetSidebar(_)
                | SetSidebarCategories(_)
                | SetInterfaceSound(_)
                | CycleCorners
                | CycleDensity
                | PaletteSlot(_)
                | CopyPalette
                | SetMenuPalette(_)
                | SetThemeColor(..)
                | SelectProfile(_)
                | ShowUnboundMods
                | EditValue(_)
                | Restore(..)
                | UndoReset
                | Native(_)
                | Studio(
                    super::StudioAction::Avatar(super::AvatarAction::Hit | super::AvatarAction::Slow | super::AvatarAction::Animal(_) | super::AvatarAction::Burst(_) |
                        super::AvatarAction::Compare(_) | super::AvatarAction::Pause | super::AvatarAction::Reset)
                        | super::StudioAction::Scene(_) | super::StudioAction::Material(_) | super::StudioAction::Import | super::StudioAction::Cutout | super::StudioAction::TraceImage |
                    super::StudioAction::Toggle(_)
                        | super::StudioAction::Select(..)
                        | super::StudioAction::Label(_)
                        | super::StudioAction::Brackets
                        | super::StudioAction::Hand(_) | super::StudioAction::HandCategory(_)
                        | super::StudioAction::Bind | super::StudioAction::RemoveKey(_)
                        | super::StudioAction::ChooseCap(_) | super::StudioAction::NameCap(_)
                        | super::StudioAction::WidenCap(_) | super::StudioAction::ResetCap(_)
                        | super::StudioAction::EffectTab(_) | super::StudioAction::StarEffect(_)
                        | super::StudioAction::AssignEffect(_) | super::StudioAction::Mirror(_)
                        | super::StudioAction::PixelHistory(_)
                        | super::StudioAction::Advanced
                )
        )
}

pub(super) fn input(
    rt: &mut OverlayRuntime,
    ui: &OverlayUiState,
    key: &OverlayInput<'_>,
    host: &str,
    out: &mut OverlayActionOutput,
) -> bool {
    if rt.mode != OverlayMode::Menu
        || rt.capturing_keybind.is_some()
        || key.ctrl_down
        || key.left_pressed
        || rt.dragging_slider.is_some()
        || rt.dragging_glass
    {
        return false;
    }
    let code = key.last_pressed_key.unwrap_or_default();
    let tab = code == "Tab";
    let reverse = (tab && key.shift_down) || matches!(code, "ArrowUp" | "ArrowLeft");
    if !tab && rt.menu_focus.is_none() {
        return false;
    }
    if tab || matches!(code, "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight") {
        // The avatar and the Profiles link lead to the same action. Visit it once,
        // preferring the link painted last, or Tab could loop between duplicates.
        let mut controls: Vec<&HitRegion> = Vec::new();
        for hit in ui.hits.iter().rev().filter(|h| eligible(h)) {
            if !controls.iter().any(|other| other.action == hit.action) {
                controls.push(hit);
            }
        }
        if controls.is_empty() {
            return false;
        }
        controls.sort_by_key(|h| ((h.y + h.h * 0.5).round() as i32, h.x.round() as i32));
        if reverse {
            controls.reverse();
        }
        let next = controls
            .iter()
            .position(|h| Some(&h.action) == rt.menu_focus.as_deref())
            .map_or(0, |i| (i + 1) % controls.len());
        rt.menu_focus = Some(Box::new(controls[next].action.clone()));
        rt.keyboard_mod = None;
        rt.search_focused = false;
        rt.option_focus = false;
        rt.invalidate();
        return true;
    }
    if !key.enter_pressed && code != "Space" && code != "Enter" {
        return false;
    }
    let Some(hit) = ui
        .hits
        .iter()
        .rev()
        .find(|h| eligible(h) && Some(&h.action) == rt.menu_focus.as_deref())
    else {
        rt.menu_focus = None;
        return false;
    };
    let before = (rt.page, rt.active_mod_settings, rt.category);
    actions::apply(hit.action.clone(), rt, key, host, out);
    if before != (rt.page, rt.active_mod_settings, rt.category)
        || rt.mode != OverlayMode::Menu
        || rt.capturing_keybind.is_some()
        || rt.search_focused
        || rt.option_focus
        || rt.color_picker.is_some()
        || rt.studio.palette.is_some()
        || rt.studio.value_edit.is_some()
    {
        rt.menu_focus = None;
    }
    rt.invalidate();
    true
}

pub(super) fn paint(c: &mut Canvas<'_>, rt: &OverlayRuntime, ui: &OverlayUiState, dp: f32) {
    let Some(action) = rt.menu_focus.as_deref() else {
        return;
    };
    let Some(hit) = ui
        .hits
        .iter()
        .rev()
        .find(|h| &h.action == action && eligible(h))
    else {
        return;
    };
    let color = super::native::accent(rt, 1.);
    let radius = c.metrics.radius(super::tokens::CONTROL) * dp;
    let gap = 2. * dp;
    c.push_solid(|d| {
        d.push_rounded_border(
            hit.x - gap,
            hit.y - gap,
            hit.w + 2. * gap,
            hit.h + 2. * gap,
            radius,
            true,
            color,
        );
    });
}
