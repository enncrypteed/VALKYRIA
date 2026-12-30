//! Modal priority, search shortcuts, dragging and hit tests for recorded regions.

use super::{
    HitAction, OverlayActionOutput, OverlayInput, OverlayUiState, actions, color, counter, library,
    resize, set_interface_scale, studio,
};
use crate::overlay_state::{
    ModCategory, ModId, OverlayMode, OverlayPage, OverlayRuntime, pretty_key_name,
};

/// Processes clicks, dragging, magnetic HUD snapping, scroll-to-scale, search typing,
/// `Ctrl+K`, `Ctrl+V` Share Code import, and keybind rebinding.
pub fn handle_overlay_input(
    runtime: &mut OverlayRuntime,
    ui: &OverlayUiState,
    inp: &OverlayInput<'_>,
    server_host: &str,
) -> OverlayActionOutput {
    // Never dispatch preview targets to the real profile, even between two rendered frames.
    if runtime.defaults_preview.is_some() {
        preview_input(runtime, ui, inp);
        return OverlayActionOutput::default();
    }
    if ui.previewing_defaults {
        return OverlayActionOutput::default();
    }
    let result=if super::hud_edit::begin(runtime,inp) {
        OverlayActionOutput::default()
    } else {
        dispatch(runtime,ui,inp,server_host)
    };
    super::hud_edit::finish(runtime);
    result
}

fn preview_input(rt: &mut OverlayRuntime, ui: &OverlayUiState, inp: &OverlayInput<'_>) {
    let action = if inp.left_pressed && ui.previewing_defaults {
        ui.hits.iter().rev().find(|h| h.contains(inp.mouse_x, inp.mouse_y)).map(|h| &h.action)
    } else {
        None
    };
    if inp.escape_pressed || matches!(action, Some(HitAction::ExitPreview)) {
        rt.defaults_preview = None;
        rt.invalidate();
        return;
    }
    if matches!(action, Some(HitAction::CloseMenu | HitAction::ScrimClose)) {
        rt.close();
        return;
    }
    let Some(sample) = rt.defaults_preview.as_deref_mut() else { return };
    // Only navigation is allowed. In particular RAM, clipboard and profile actions stay inert.
    if let Some(a @ (HitAction::NavPage(_) | HitAction::SelectCategory(_))) = action {
        actions::apply(a.clone(), sample, inp, "", &mut OverlayActionOutput::default());
        rt.invalidate();
    } else if inp.scroll_delta != 0 && ui.previewing_defaults
        && let Some([x, y, w, h]) = ui.scroll_area
        && (x..=x + w).contains(&inp.mouse_x) && (y..=y + h).contains(&inp.mouse_y) {
        let step = if sample.page == OverlayPage::Mods { ui.catalog_pitch.max(1.) } else { 38. };
        sample.scroll_y = (sample.scroll_y - inp.scroll_delta as f32 * step).clamp(0., ui.max_scroll_y);
        rt.invalidate();
    }
}

fn dispatch(runtime:&mut OverlayRuntime,ui:&OverlayUiState,inp:&OverlayInput<'_>,server_host:&str)->OverlayActionOutput {
    let mut out = OverlayActionOutput::default();
    if runtime.bind_conflict.is_some() {
        use crate::overlay_state::BindResolution;
        if inp.escape_pressed {
            runtime.resolve_binding(BindResolution::Cancel,inp.now_secs);
        } else if inp.left_pressed && let Some(h)=ui.hits.iter().rev().find(|h|h.contains(inp.mouse_x,inp.mouse_y))
            && let HitAction::ResolveBind(choice)=h.action {
            runtime.resolve_binding(choice,inp.now_secs);
        }
        return out;
    }
    if inp.scroll_delta != 0 || inp.left_pressed {
        runtime.studio.reveal_end = None;
    }
    if !runtime.is_open() {
        return out;
    }

    if inp.left_pressed || inp.right_pressed || inp.scroll_delta != 0 || inp.escape_pressed || inp.ctrl_down {
        if runtime.menu_focus.take().is_some() { runtime.invalidate(); }
    }
    if runtime.studio.palette.is_some() {
        super::palette::input(runtime, ui, inp, server_host, &mut out);
        return out;
    }
    if runtime.mode == OverlayMode::Menu && runtime.color_picker.is_none()
        && runtime.capturing_keybind.is_none()
        && runtime.toast.as_ref().is_some_and(|t| t.undo.is_some() && inp.now_secs < t.until)
        && ((inp.left_pressed && ui.hits.iter().rev().find(|h| h.contains(inp.mouse_x, inp.mouse_y))
            .is_some_and(|h| h.action == HitAction::UndoReset))
            || (inp.ctrl_down && inp.last_pressed_key == Some("KeyZ") && !runtime.option_focus
                && !runtime.search_focused && runtime.studio.value_edit.is_none()
                && runtime.active_mod_settings != Some(ModId::Crosshair))) {
        runtime.undo_reset(inp.now_secs);
        return out;
    }
    if super::shortcuts::input(runtime,ui,inp,server_host,&mut out) {return out;}
    if super::catalog::drag_input(runtime,ui,inp,server_host,&mut out) { return out; }
    if runtime.mode==OverlayMode::Menu && inp.scroll_delta!=0
        && let Some(([x,y,w,h],max))=ui.sidebar_area
        && (x..x+w).contains(&inp.mouse_x) && (y..y+h).contains(&inp.mouse_y) {
        runtime.sidebar_scroll=(runtime.sidebar_scroll-38.*inp.scroll_delta as f32).clamp(0.,max);
        runtime.invalidate();
        return out;
    }
    if super::radio::input(runtime,ui,inp){return out;}
    if super::wardrobe::input(runtime, ui, inp) { return out; }
    if super::ram::input(runtime, ui, inp, &mut out) {
        return out;
    }
    if super::native::controls::input(runtime,ui,inp) {
        return out;
    }
    if super::avatar_panel::input(runtime,ui,inp) {return out;}
    if studio::input(runtime, ui, inp) {
        return out;
    }
    if runtime.color_picker.is_some() {
        return color::input(runtime, ui, inp);
    }
    if runtime.mode == OverlayMode::Menu && runtime.page == OverlayPage::Preferences
        && runtime.active_mod_settings.is_none() && !runtime.search_focused
        && let Some(code) = inp.paste_text.map(str::trim).and_then(|p| p.strip_prefix("VALK-COLORS-1-"))
    {
        super::color::paste_palette(runtime, code, inp.now_secs);
        return out;
    }
    if runtime.hud_library.is_some() && !library::toolbar_click(runtime, ui, inp) {
        library::input(runtime, ui, inp);
        return out;
    }
    if runtime.resizing_hud.is_some() {
        resize::update(runtime, inp);
        return out;
    }

    if super::effect_preview::input(runtime, ui, inp) { return out; }
    if super::focus::input(runtime, ui, inp, server_host, &mut out) {
        return out;
    }

    // Input priority mirrors painting order. A modal, held drag or key capture consumes the frame.
    if handle_keyboard(runtime, ui, inp, server_host) || handle_drag(runtime, ui, inp) {
        return out;
    }
    if super::native::library(runtime) && super::native::wheel(runtime,ui,inp) {
        return out;
    }
    // Scroll wheel inside Mod Menu viewport
    if runtime.mode == OverlayMode::Menu
        && inp.scroll_delta != 0
        && let Some([scroll_left_px, scroll_top_px, scroll_width_px, scroll_height_px]) = ui.scroll_area
        && inp.mouse_x >= scroll_left_px
        && inp.mouse_x <= scroll_left_px + scroll_width_px
        && inp.mouse_y >= scroll_top_px
        && inp.mouse_y <= scroll_top_px + scroll_height_px
    {
        let step = if runtime.page == OverlayPage::Mods && runtime.active_mod_settings.is_none() {
            runtime.keyboard_mod=None;
            if super::catalog::active(runtime) {
                ui.catalog_pitch.max(1.)
            } else {
                scroll_height_px * 0.25
            }
        } else {
            38.0
        };
        runtime.scroll_y = (runtime.scroll_y - (inp.scroll_delta as f32) * step).clamp(0.0, ui.max_scroll_y);
        runtime.invalidate();
    }

    // Left click hit-testing (topmost hit wins)
    if inp.left_pressed {
        let hit_action = ui.hits.iter().rev().find(|r| r.contains(inp.mouse_x, inp.mouse_y)).map(|r| r.action.clone());

        if let Some(action) = hit_action {
            if matches!(action,HitAction::GlassOpacity) {
                runtime.dragging_glass=true;
                super::catalog::set_opacity(runtime,ui,inp.mouse_x,inp.now_secs);
            }
            let anchor=if matches!(action,HitAction::OpenColor(_)){
                ui.hits.iter().rev().find(|r|r.action==action && r.contains(inp.mouse_x,inp.mouse_y)).map(|r|[r.x,r.y,r.w,r.h])
            }else{None};
            actions::apply(action, runtime, inp, server_host, &mut out);
            if let (Some(rect),Some(picker))=(anchor,runtime.color_picker.as_mut()){picker.anchor=Some(rect);}
            return out;
        }

        // HUD Editor: click on any HUD widget to select + start dragging (or click empty space to deselect)
        if runtime.mode == OverlayMode::HudEditor {
            if let Some(&(id, rx, ry, _, _)) = runtime.hud_rects.iter().rev().find(|&&(_, rx, ry, rw, rh)| {
                inp.mouse_x >= rx && inp.mouse_x <= rx + rw && inp.mouse_y >= ry && inp.mouse_y <= ry + rh
            }) {
                super::hud_edit::pick(runtime,id,rx,ry,inp);
            } else {
                super::hud_edit::clear_selection(runtime);
                runtime.invalidate();
            }
        }
    }

    out
}

fn handle_keyboard(runtime: &mut OverlayRuntime, ui:&OverlayUiState, inp: &OverlayInput<'_>, server_host: &str) -> bool {
    // Keybind capture mode intercepts next key press cleanly
    if let Some(slot) = runtime.capturing_keybind {
        if inp.escape_pressed {
            runtime.capturing_keybind = None;
            runtime.invalidate();
            return true;
        }
        if inp.backspace_pressed || inp.last_pressed_key == Some("Delete") {
            let def = if inp.backspace_pressed {slot.default_key().to_owned()} else {String::new()};
            runtime.capturing_keybind = None;
            let cleared = def.is_empty();
            if runtime.set_keybind_value(slot, def, inp.now_secs) {
                runtime.push_reset_toast(if cleared { "Keybind cleared" } else { "Keybind reset to default" }, inp.now_secs);
            }
            return true;
        }
        if let Some(key) = inp.last_pressed_key
            && !key.is_empty()
        {
            let pretty = pretty_key_name(key);
            runtime.capturing_keybind = None;
            if runtime.set_keybind_value(slot, key.to_owned(), inp.now_secs) {
                runtime.push_toast(format!("Bound {} to {pretty}", slot.label()), inp.now_secs);
            }
            return true;
        }
        // A click ends capture and still reaches the clicked control, including Reset.
        if inp.left_pressed {
            runtime.capturing_keybind = None;
            runtime.invalidate();
            return false;
        }
        return true;
    }

    if ui.grouped_settings && runtime.active_mod_settings.is_some_and(super::settings::filterable) {
        if inp.ctrl_down && inp.last_pressed_key == Some("KeyF") {
            runtime.option_focus = true;
            runtime.invalidate();
            return true;
        }
        if inp.escape_pressed && (runtime.option_focus || !runtime.option_search.is_empty()) {
            runtime.option_search.clear();
            runtime.option_focus = false;
            runtime.scroll_y = 0.;
            runtime.invalidate();
            return true;
        }
        if runtime.option_focus && !inp.left_pressed && !(inp.ctrl_down && inp.last_pressed_key == Some("KeyK")) {
            if inp.enter_pressed {
                runtime.option_focus = false;
                return true;
            }
            let q = &mut runtime.option_search;
            if inp.backspace_pressed {
                q.pop();
            }
            for ch in inp.typed_chars.iter().copied().chain(inp.paste_text.unwrap_or("").chars()) {
                if !ch.is_control() && q.chars().count() < 40 {
                    q.push(ch);
                }
            }
            if inp.backspace_pressed || !inp.typed_chars.is_empty() || inp.paste_text.is_some() {
                runtime.scroll_y = 0.;
                runtime.invalidate();
                return true;
            }
        }
    }
    // Escape closes settings drilldown -> closes menu / exits HUD editor
    if inp.escape_pressed {
        runtime.keyboard_mod=None;
        if runtime.search_focused {
            if runtime.active_mod_settings == Some(ModId::ItemCounter) {
                runtime.counter_query.clear();
                runtime.counter_page = 0;
            } else {
                runtime.search_query.clear();
            }
            runtime.search_focused = false;
            runtime.scroll_y = 0.0;
            return true;
        }
        match runtime.mode {
            OverlayMode::HudEditor => runtime.close(),
            OverlayMode::Menu => {
                if (runtime.store.prefs.native_menu || runtime.store.prefs.catalog_layout()) && runtime.active_mod_settings.is_none() && runtime.page != OverlayPage::Mods {
                    runtime.page=OverlayPage::Mods;
                    runtime.scroll_y=0.;
                    runtime.invalidate();
                } else if runtime.editor_settings {
                    library::back_to_editor(runtime);
                } else if runtime.active_mod_settings.is_some() {
                    runtime.active_mod_settings = None;
                    runtime.scroll_y = runtime.grid_return_y;
                    runtime.invalidate();
                } else {
                    runtime.close();
                }
            }
            OverlayMode::Closed => {}
        }
        return true;
    }

    // Ctrl+K opens global Mods search bar immediately
    if runtime.mode == OverlayMode::Menu
        && inp.ctrl_down
        && inp.last_pressed_key.is_some_and(|k| k.eq_ignore_ascii_case("KeyK"))
    {
        if runtime.store.prefs.sidebar_search {
            super::palette::open(runtime, inp);
            return true;
        }
        runtime.option_focus = false;
        runtime.option_search.clear();
        runtime.page = OverlayPage::Mods;
        runtime.keyboard_mod=None;
        runtime.active_mod_settings = None;
        runtime.category = ModCategory::All;
        runtime.editor_settings = false;
        runtime.search_focused = true;
        runtime.scroll_y = 0.0;
        runtime.invalidate();
        return true;
    }

    // Ctrl+V on Profiles page imports a HIL1:... Share Code!
    if runtime.mode == OverlayMode::Menu
        && runtime.page == OverlayPage::Profiles
        && let Some(pasted) = inp.paste_text
    {
        match runtime.import_profile_share_code(pasted, inp.now_secs) {
            Ok(()) => runtime.push_toast("Imported profile from Share Code!", inp.now_secs),
            Err(e) => runtime.push_toast(format!("Import failed: {e}"), inp.now_secs),
        }
        return true;
    }

    if super::native::library(runtime) {
        if super::native::keys(runtime,ui,inp,server_host){return true;}
    } else if super::catalog::active(runtime) && super::catalog::keyboard(runtime,ui,inp,server_host) {
        return true;
    }

    // Search bar text typing when focused
    if runtime.mode == OverlayMode::Menu && runtime.search_focused {
        let counter = runtime.active_mod_settings == Some(ModId::ItemCounter);
        let query = if counter { &mut runtime.counter_query } else { &mut runtime.search_query };
        let mut changed = false;
        if inp.backspace_pressed && !query.is_empty() {
            query.pop();
            changed = true;
        }
        if let Some(pasted) = inp.paste_text {
            for ch in pasted.chars() {
                if !ch.is_control() && query.chars().count() < 40 {
                    query.push(ch);
                    changed = true;
                }
            }
        }
        for &ch in inp.typed_chars {
            if !ch.is_control() && query.chars().count() < 40 {
                query.push(ch);
                changed = true;
            }
        }
        if changed {
            if counter {
                runtime.counter_page = 0;
            }
            runtime.scroll_y = 0.0;
            runtime.invalidate();
        }
    }

    if inp.enter_pressed && runtime.search_focused {
        if runtime.active_mod_settings == Some(ModId::ItemCounter) {
            counter::submit(runtime, inp.now_secs);
            return true;
        }
        let q = runtime.search_query.trim().to_lowercase();
        if !q.is_empty()
            && let Some(id) = super::menu::ordered_mods(runtime, runtime.category, &q, server_host).first().copied()
        {
            if super::native::library(runtime) {
                runtime.native_selected=id;
                runtime.search_focused=false;
                runtime.invalidate();
                return true;
            }
            runtime.grid_return_y = runtime.scroll_y;
            runtime.active_mod_settings = Some(id);
            runtime.invalidate();
            runtime.search_focused = false;
            runtime.scroll_y = 0.0;
            return true;
        }
    }

    if inp.ctrl_down && inp.scroll_delta != 0 && runtime.dragging_hud.is_none() {
        let scales = crate::overlay_state::INTERFACE_SCALES;
        let i = scales.iter().position(|&s| s == runtime.store.prefs.interface_scale).unwrap_or(2);
        let next = if inp.scroll_delta > 0 { (i + 1).min(scales.len() - 1) } else { i.saturating_sub(1) };
        set_interface_scale(runtime, scales[next], inp.now_secs);
        return true;
    }

    false
}

fn handle_drag(runtime: &mut OverlayRuntime, ui: &OverlayUiState, inp: &OverlayInput<'_>) -> bool {
    if runtime.dragging_glass {
        if inp.left_released || !inp.left_down {
            runtime.dragging_glass=false;
        } else {
            super::catalog::set_opacity(runtime,ui,inp.mouse_x,inp.now_secs);
            return true;
        }
    }
    // Active slider dragging (smooth continuous tracking)
    if let Some((mod_id, target)) = runtime.dragging_slider {
        if !inp.left_down || inp.left_released {
            runtime.dragging_slider = None;
        } else if let Some(region) = ui
            .hits
            .iter()
            .rev()
            .find(|h| matches!(h.action, HitAction::DragSlider(mid, t, _, _) if mid == mod_id && t == target))
            && let HitAction::DragSlider(_, _, x0, x1) = region.action
        {
            actions::apply_slider_drag(runtime, mod_id, target, x0, x1, inp.mouse_x, inp.now_secs);
            return true;
        }
    }

    // HUD Editor dragging & scroll-to-scale
    if runtime.mode == OverlayMode::HudEditor {
        if inp.right_pressed
            && runtime.dragging_hud.is_none()
            && !ui.hits.iter().any(|r| r.contains(inp.mouse_x, inp.mouse_y))
            && let Some(&(id, ..)) = runtime
                .hud_rects
                .iter()
                .rev()
                .find(|&&(_, x, y, w, h)| (x..=x + w).contains(&inp.mouse_x) && (y..=y + h).contains(&inp.mouse_y))
        {
            library::settings(runtime, id);
            return true;
        }
        // Scroll maintains the proportions set with the side handles.
        if inp.scroll_delta != 0 && runtime.dragging_hud.is_none() && !ui.hits.iter().any(|r| r.contains(inp.mouse_x, inp.mouse_y)) {
            let target_id = runtime
                .hud_rects
                .iter()
                .rev()
                .find(|&&(_, rx, ry, rw, rh)| {
                    inp.mouse_x >= rx && inp.mouse_x <= rx + rw && inp.mouse_y >= ry && inp.mouse_y <= ry + rh
                })
                .map(|r| r.0)
                .or(runtime.editing_selected);
            if let Some(id) = target_id
                && !runtime.store.profile().get(id).locked
            {
                super::hud_edit::scale(runtime, id, if inp.scroll_delta > 0 { 1 } else { -1 }, inp);
            }
        }

        // Ongoing HUD widget drag with magnetic snapping
        if let Some(drag) = runtime.dragging_hud {
            super::hud_edit::drag(runtime,ui,inp,drag);
            return true;
        }
    }

    false
}
