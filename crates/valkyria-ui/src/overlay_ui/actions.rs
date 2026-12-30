//! Apply actions selected by the hit test, including live slider edits.

use super::{
    ColorPicker, ColorTarget, HitAction, HudLibrary, OverlayActionOutput, OverlayInput, SegField, counter, library,
    resize, set_interface_scale, studio,
};
use crate::overlay_state::{
    ACCENT_THEMES, CrosshairStyle, ModConfig, ModId, OverlayMode, OverlayPage, OverlayProfile, OverlayRuntime,
    SliderTarget,
};
use crate::overlay_state::config::ReticleOptions;

pub(super) fn apply(
    action: HitAction,
    runtime: &mut OverlayRuntime,
    inp: &OverlayInput<'_>,
    server_host: &str,
    out: &mut OverlayActionOutput,
) {
    runtime.keyboard_mod = None;
    runtime.option_focus = false;
    if !runtime.store.prefs.reduce_motion && matches!(action,HitAction::Effect(_) | HitAction::Studio(_) |
        HitAction::Media(_) | HitAction::ToggleMod(_) | HitAction::SetSegment(..) | HitAction::ResetMod(_) |
        HitAction::Sky(_) | HitAction::NewProfile | HitAction::CopyShareCode | HitAction::ImportShareCodeHint |
        HitAction::SelectProfile(_) | HitAction::DuplicateProfile(_) | HitAction::DeleteProfile(_) |
        HitAction::StartRebind(_) | HitAction::TrySlot(_)) {
        let origin = inp.left_pressed.then_some([inp.mouse_x, inp.mouse_y]);
        runtime.studio.press = Some((inp.now_secs, action.clone(), origin));
    }
    if matches!(
        action,
        HitAction::OpenModSettings(_) | HitAction::NavPage(_) | HitAction::BackToMods | HitAction::SelectCategory(_)
    ) {
        runtime.option_search.clear();
    }
    if !matches!(action, HitAction::FocusSearch) {
        runtime.search_focused = false;
    }
    match action {
        HitAction::Effect(action) => super::effect_preview::apply(runtime,action),
        HitAction::RamEdit => {
            if let Some(editor) = &mut runtime.ram {
                editor.begin();
                runtime.invalidate();
            }
        }
        HitAction::RamAuto => out.ram_limit = Some(String::new()),
        HitAction::RamApply => out.ram_limit = runtime.ram.as_ref().and_then(|r| r.draft.clone()),
        HitAction::SettingRow(_) => {}
        HitAction::ResetSetting(setting) => setting.reset(runtime,inp.now_secs),
        HitAction::SetSidebarCategories(categories) => {
            runtime.store.prefs.sidebar_categories = Some(categories);
            runtime.grid_return_y = 0.;
            runtime.mark_changed(inp.now_secs);
        }
        HitAction::SetSidebar(layout) => {
            runtime.store.prefs.sidebar_layout=layout;
            runtime.scroll_y=0.;
            runtime.mark_changed(inp.now_secs);
        }
        HitAction::EditValue(target) => {
            runtime.studio.value_edit=Some((target,String::new()));
            runtime.invalidate();
        }
        HitAction::TrySlot(slot) => {
            runtime.studio.sample_slot=slot.min(8);
            runtime.invalidate();
        }
        HitAction::Native(a) => super::native::apply(a,runtime,inp.now_secs),
        HitAction::CloseMenu | HitAction::ScrimClose => runtime.close(),
        HitAction::ModalConsume => {}
        HitAction::EnterEditor => runtime.enter_editor(),
        HitAction::ExitEditor => runtime.close(),
        HitAction::AddHud if runtime.mode == OverlayMode::HudEditor => {
            runtime.hud_library = Some(HudLibrary::new(inp.now_secs));
            runtime.invalidate();
        }
        HitAction::AddHud | HitAction::Library(_) => {}
        HitAction::EditorOpenMods => {
            runtime.page = OverlayPage::Mods;
            runtime.active_mod_settings = None;
            runtime.open_menu();
        }
        HitAction::Hud(a) => super::hud_edit::apply(runtime,a,inp),
        HitAction::EditorToggleSnap => {
            runtime.store.prefs.snapping = !runtime.store.prefs.snapping;
            let on = runtime.store.prefs.snapping;
            runtime.mark_changed(inp.now_secs);
            runtime.push_toast(if on { "Snapping enabled" } else { "Snapping disabled" }, inp.now_secs);
        }
        HitAction::EditorResetLayout => {
            super::hud_edit::clear_selection(runtime);
            let profile = runtime.store.profile_mut();
            profile.hud_groups.clear();
            for id in ModId::ALL {
                if id.meta().is_hud {
                    let c = profile.get_mut(id);
                    c.reset_placement(id);
                    c.locked = false;
                }
            }
            runtime.mark_changed(inp.now_secs);
            runtime.push_reset_toast("HUD layout reset", inp.now_secs);
        }
        HitAction::ResizeHud(id, dx, dy) => resize::start(runtime, inp, id, dx, dy),
        HitAction::Picker(_) => {}
        HitAction::OpenColor(target) => {
            let mut picker=ColorPicker::new(runtime,target);
            picker.anchor=Some([inp.mouse_x,inp.mouse_y,0.,0.]);
            runtime.color_picker=Some(picker);
            runtime.invalidate();
        }
        HitAction::EditorToolSettings(id) => library::settings(runtime, id),
        HitAction::EditorScale(id, direction) => {
            if runtime.mode == OverlayMode::HudEditor && runtime.editing_selected == Some(id) {
                super::hud_edit::scale(runtime, id, direction, inp);
            }
        }
        HitAction::EditorToolLock(id) => {
            let ids=super::hud_edit::targets(runtime,id);
            let locked=!ids.iter().any(|&m|runtime.store.profile().get(m).locked);
            for m in ids {runtime.store.profile_mut().get_mut(m).locked=locked;}
            runtime.mark_changed(inp.now_secs);
            runtime.push_toast(if locked { "Position locked" } else { "Position unlocked" }, inp.now_secs);
        }
        HitAction::EditorToolReset(id) => {
            let m = id.meta();
            for m in super::hud_edit::targets(runtime,id) {
                runtime.store.profile_mut().get_mut(m).reset_placement(m);
            }
            runtime.mark_changed(inp.now_secs);
            runtime.push_reset_toast(format!("{} position reset", m.name), inp.now_secs);
        }
        HitAction::EditorToolDisable(id) => {
            if id==ModId::ChatTweaks || runtime.hud_edit.selection.contains(&ModId::ChatTweaks){return;}
            for m in super::hud_edit::targets(runtime,id) { library::hide(runtime, m, inp.now_secs); }
            runtime.push_toast(format!("Removed {} from HUD", id.meta().name), inp.now_secs);
        }
        HitAction::Radio(action)=>super::radio::apply(runtime,action),
        HitAction::Wardrobe(action) => super::wardrobe::apply(runtime, action, inp),
        HitAction::NavPage(page) => {
            runtime.wardrobe.leave();
            runtime.editor_settings = false;
            runtime.page = page;
            runtime.active_mod_settings = None;
            runtime.scroll_y = 0.;
            runtime.invalidate();
        }
        HitAction::BackToMods if runtime.editor_settings => library::back_to_editor(runtime),
        HitAction::BackToMods => {
            runtime.active_mod_settings = None;
            runtime.scroll_y = runtime.grid_return_y;
            runtime.invalidate();
        }
        HitAction::Studio(a) => studio::act(runtime, a, inp.now_secs, out),
        HitAction::Counter(action) => counter::apply(runtime, action, inp.now_secs),
        HitAction::GlassOpacity => {}
        HitAction::SetInterfaceSound(level) => {
            runtime.store.prefs.interface_sound = level.min(2);
            runtime.mark_changed(inp.now_secs);
        }
        HitAction::CycleDensity | HitAction::CycleCorners => {
            let value = if matches!(action, HitAction::CycleDensity) {
                &mut runtime.store.prefs.menu_density
            } else {
                &mut runtime.store.prefs.menu_corners
            };
            *value = match *value { 0 => 1, 1 => -1, _ => 0 };
            runtime.mark_changed(inp.now_secs);
        }
        HitAction::ClearSearch => {
            runtime.search_query.clear();
            runtime.scroll_y = 0.0;
            runtime.search_focused = true;
        }
        HitAction::FilterOptions => {
            runtime.option_focus = true;
            runtime.invalidate();
        }
        HitAction::ClearOptions => {
            runtime.option_search.clear();
            runtime.scroll_y = 0.;
            runtime.option_focus = true;
            runtime.invalidate();
        }
        HitAction::FoldSection(id, title) => {
            let key = (id, title);
            if !runtime.folded.remove(&key) {
                runtime.folded.insert(key);
            }
            runtime.invalidate();
        }
        HitAction::QuickSearch => super::palette::open(runtime, inp),
        HitAction::QuickResult(_) => {} // Handled by the modal before page input.
        HitAction::FocusSearch => {
            runtime.search_focused = true;
            runtime.invalidate();
        }
        HitAction::SelectCategory(cat) => {
            runtime.page = OverlayPage::Mods;
            runtime.active_mod_settings = None;
            runtime.editor_settings = false;
            runtime.category = cat;
            runtime.scroll_y = 0.0;
            runtime.invalidate();
        }
        HitAction::Sky(action) => runtime.sky_action = Some(action),
        HitAction::ToggleFavorite(id) => {
            let favorites = &mut runtime.store.prefs.favorites;
            if !favorites.remove(&id) {
                favorites.insert(id);
            }
            runtime.mark_changed(inp.now_secs);
        }
        HitAction::ToggleMod(id) => runtime.toggle_mod(id, server_host, inp.now_secs),
        HitAction::OpenModSettings(id) => {
            runtime.search_focused = false;
            runtime.grid_return_y = runtime.scroll_y;
            runtime.editor_settings = false;
            runtime.active_mod_settings = Some(id);
            runtime.scroll_y = 0.0;
            runtime.invalidate();
        }
        HitAction::JumpToModInEditor(id) => {
            runtime.enter_editor();
            library::select(runtime,id,inp.now_secs);
        }
        HitAction::ResetMod(id) => {
            let message = format!("{} reset to defaults", id.meta().name);
            runtime.reset_with_undo(id, inp.now_secs, &message, |rt| {
                let mut def = ModConfig::default_for(id);
                def.enabled = rt.store.profile().get(id).enabled;
                *rt.store.profile_mut().get_mut(id) = def;
                rt.store.bindings_mut().mod_toggles.remove(&id);
            });
        }
        HitAction::Restore(id, field) => super::refine::reset(runtime, id, &[field], inp.now_secs),
        HitAction::RestoreGroup(id, fields) => super::refine::reset(runtime, id, &fields, inp.now_secs),
        HitAction::UndoReset => runtime.undo_reset(inp.now_secs),
        HitAction::ToggleField(id, field) => {
            let c = runtime.store.profile_mut().get_mut(id);

            field.toggle(c);
            runtime.head_gesture=Some((inp.now_secs,field.read(c)));
            runtime.mark_changed(inp.now_secs);
        }
        HitAction::SetSegment(id, field, val) => {
            if id==ModId::KillEffects && field==SegField::Mode {
                runtime.studio.viewer.act(super::AvatarAction::Hit);
            }
            let c = runtime.store.profile_mut().get_mut(id);

            field.assign(c, val);
            runtime.mark_changed(inp.now_secs);
        }
        HitAction::DragSlider(id, target, x0, x1) => {
            runtime.dragging_slider = Some((id, target));
            apply_slider_drag(runtime, id, target, x0, x1, inp.mouse_x, inp.now_secs);
        }
        HitAction::PickColor(id, field, col) => {
            ColorTarget::Widget(id, field).apply(runtime, col, inp.now_secs);
        }
        HitAction::ToggleChroma(id) => {
            let c = runtime.store.profile_mut().get_mut(id);
            c.style.chroma = !c.style.chroma;
            runtime.mark_changed(inp.now_secs);
        }
        HitAction::SelectProfile(name) => {
            if runtime.store.profiles.contains_key(&name) {
                runtime.store.active_profile = name.clone();
                runtime.mark_changed(inp.now_secs);
                runtime.push_toast(format!("Switched to {name}"), inp.now_secs);
            }
        }
        HitAction::NewProfile => {
            let name = next_profile_name(runtime, "Custom", 1);
            let mut profile=OverlayProfile::default_profile();
            profile.library=runtime.library().clone();
            runtime.store.profiles.insert(name.clone(),profile);
            runtime.store.active_profile = name.clone();
            runtime.mark_changed(inp.now_secs);
            runtime.push_toast(format!("Created profile {name}"), inp.now_secs);
        }
        HitAction::DuplicateProfile(src) => {
            if let Some(cloned) = runtime.store.profiles.get(&src).cloned() {
                let name = next_profile_name(runtime, &src, 2);
                runtime.store.profiles.insert(name.clone(), cloned);
                runtime.store.active_profile = name.clone();
                runtime.mark_changed(inp.now_secs);
                runtime.push_toast(format!("Duplicated to {name}"), inp.now_secs);
            }
        }
        HitAction::DeleteProfile(name) => {
            if runtime.store.profiles.len() > 1 {
                runtime.store.profiles.remove(&name);
                runtime.store.sanitize();
                runtime.mark_changed(inp.now_secs);
                runtime.push_toast(format!("Deleted {name}"), inp.now_secs);
            }
        }
        HitAction::CopyShareCode => match runtime.export_active_profile_share_code() {
            Ok(code) => {
                out.copy_to_clipboard = Some(code);
                runtime.push_toast("Copied HIL1 Share Code to clipboard!", inp.now_secs);
            }
            Err(e) => runtime.push_toast(format!("Export error: {e}"), inp.now_secs),
        },
        HitAction::ImportShareCodeHint => {
            runtime.push_toast("Press Ctrl+V to import a HIL1:... Share Code!", inp.now_secs);
        }
        HitAction::MediaSeek(left,width) => {
            let at=((inp.mouse_x-left)/width.max(1.)).clamp(0.,1.);
            super::media::handle(runtime,super::media::Command::Seek((at*1000.).round() as u16),inp.now_secs)
        }
        HitAction::Media(cmd) => super::media::handle(runtime,cmd,inp.now_secs),
        HitAction::BindingScope => runtime.change_binding_scope(inp.now_secs),
        HitAction::ResolveBind(choice) => runtime.resolve_binding(choice,inp.now_secs),
        HitAction::ShowUnboundMods => {
            runtime.show_unbound_mods = !runtime.show_unbound_mods;
            runtime.scroll_y = 0.;
            runtime.invalidate();
        }
        HitAction::StartRebind(slot) => {
            runtime.capturing_keybind = Some(slot);
            runtime.invalidate();
        }
        HitAction::Unbind(slot) => {
            runtime.capturing_keybind = None;
            if !runtime.keybind_value(slot).is_empty()
                && runtime.set_keybind_value(slot, String::new(), inp.now_secs)
            {
                runtime.push_toast(format!("{} unbound", slot.label()), inp.now_secs);
            }
        }
        HitAction::ResetKeybind(slot) => {
            if runtime.set_keybind_value(slot, slot.default_key().to_owned(), inp.now_secs) {
                runtime.push_reset_toast("Keybind reset", inp.now_secs);
            }
        }
        HitAction::SetInterfaceScale(value) => set_interface_scale(runtime, value, inp.now_secs),
        HitAction::SetThemeColor(target, rgb) => target.apply(runtime, rgb, inp.now_secs),
        HitAction::PaletteSlot(index) => super::color::slot(runtime, index, inp.shift_down, inp.now_secs),
        HitAction::CopyPalette => {
            out.copy_to_clipboard = Some(super::color::palette_code(runtime));
            runtime.push_toast("Palette copied. Use Ctrl+V in Preferences to apply.", inp.now_secs);
        }
        HitAction::SetMenuPalette(palette) => runtime.set_menu_palette(palette, inp.now_secs),
        HitAction::ResetMenuColors => runtime.reset_menu_colors(inp.now_secs),
        HitAction::PreviewDefaults => runtime.preview_defaults(),
        HitAction::ExitPreview => {} // Handled on the outer runtime before dispatch.
        HitAction::SetAccent(0) => {
            super::ColorTarget::Accent.inherit(runtime);
            runtime.mark_changed(inp.now_secs);
        }
        HitAction::SetAccent(idx) => {
            super::ColorTarget::Accent.unlink(runtime);
            runtime.store.prefs.custom_accent = None;
            runtime.store.prefs.accent_idx = idx.min(ACCENT_THEMES.len() - 1);
            runtime.mark_changed(inp.now_secs);
        }
        HitAction::TogglePref(field) => {
            field.toggle(&mut runtime.store.prefs);
            if field == super::PrefField::ShareTabBadge {
                let message = if !runtime.store.prefs.share_tab_badge { "Badge and outfit sharing off" }
                    else if runtime.store.prefs.private_mode { "Private mode pauses badge and outfit sharing" }
                    else { "Sharing badge and outfit in multiplayer" };
                runtime.push_toast(message,inp.now_secs);
            }
            runtime.head_gesture=Some((inp.now_secs,field.read(&runtime.store.prefs)));
            runtime.mark_changed(inp.now_secs);
        }
    }
}

fn next_profile_name(runtime: &OverlayRuntime, prefix: &str, mut n: usize) -> String {
    loop {
        let candidate = format!("{prefix} {n}");
        if !runtime.store.profiles.contains_key(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

impl SegField {
    fn assign(self, c: &mut ModConfig, val: u8) {
        match self {
            SegField::Mode => c.mode = val,
            SegField::Font => c.style.set_font(val),
            SegField::CpsFormat => {
                c.hud.cps_both_buttons = val == 0;
                c.set(crate::details::Field::RightOnly, i16::from(val==2));
            },
            SegField::CoordsDecimals => c.hud.decimals = if val == 0 { 0 } else { 1 },
            SegField::ClockFormat => c.hud.clock_24h = val == 0,
            SegField::CrosshairStyle => {
                c.reticle.style = match val {
                    1 => CrosshairStyle::Dot,
                    2 => CrosshairStyle::Circle,
                    3 => CrosshairStyle::Pixels,
                    4 => CrosshairStyle::Png,

                    _ => CrosshairStyle::Plus,
                };
            }
        }
    }
}
pub(super) fn apply_slider_drag(
    runtime: &mut OverlayRuntime,
    id: ModId,
    target: SliderTarget,
    x0: f32,
    x1: f32,
    mouse_x: f32,
    now_secs: f64,
) {
    let frac = ((mouse_x - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0);
    let c = runtime.store.profile_mut().get_mut(id);
    match target {
        SliderTarget::Fine(field) => {
            let (min, _, max, _) = field.spec();
            c.set(field, min + (frac * (max - min) as f32).round() as i16);
        }
        SliderTarget::Adjust(param) => {
            let (min, max) = param.range();
            let custom = if id == ModId::Viewmodel { c.hand_pose_mut(runtime.studio.held_item) } else { &mut c.custom };
            *param.value(custom) = min + (frac * (max - min) as f32).round() as i16;
        }
        SliderTarget::Scale => {
            c.scale = ((resize::MIN_SCALE + frac * (resize::MAX_SCALE - resize::MIN_SCALE)) * 20.).round() / 20.;
        }
        SliderTarget::BgOpacity => {
            c.style.bg_opacity = (frac * 90.0).round().clamp(0.0, 90.0) as u8;
        }
        SliderTarget::CrosshairSize => {
            let min = ReticleOptions::MIN_SIZE as f32;
            let max = ReticleOptions::MAX_SIZE as f32;
            c.reticle.size = (min + frac * (max - min)).round().clamp(min, max) as u8;
        }
        SliderTarget::CrosshairGap => {
            let max = ReticleOptions::MAX_GAP as f32;
            c.reticle.gap = (frac * max).round().clamp(0.0, max) as u8;
        }
        SliderTarget::ParticleScale => c.effects.particle_scale = 25 + (frac * 35.).round() as u16 * 5,
        SliderTarget::EffectStrength => c.effects.strength = (frac * 100.).round() as u8,
        SliderTarget::FillOpacity => c.effects.fill_opacity = (frac * 100.).round() as u8,
        SliderTarget::OutlineWidth => c.effects.outline_width = 1 + (frac * 7.).round() as u8,
        SliderTarget::GlintSpeed => c.effects.glint_speed = (frac * 40.).round() as u16 * 5,
        SliderTarget::CapeSpeed => c.effects.cape_speed = 10 + (frac * 190.).round() as u8,
        SliderTarget::CapeLift => c.effects.cape_lift = 50 + (frac * 100.).round() as u8,
        SliderTarget::CapeWind => c.effects.cape_wind = (frac * 20.).round() as u8,
        SliderTarget::ItemSpinSpeed => c.items.spin_speed = (frac * 200.).round() as u16,
        SliderTarget::ItemYaw => c.items.item_yaw = (frac * 360.).round() as i16 - 180,
        SliderTarget::ItemLandTicks => c.items.item_land_ticks = 1 + (frac * 11.).round() as u8,
        SliderTarget::ItemBounceHeight => c.items.item_bounce_height = (frac * 200.).round() as u16,
        SliderTarget::OutlineGap => c.effects.outline_gap = (frac * 90.).round() as u8,
        SliderTarget::OutlineCycle => c.effects.outline_cycle = 10 + (frac * 290.).round() as u16,
        SliderTarget::ZoomFactor => {
            c.zoom.factor = (((2.0 + frac * 6.0) * 2.0).round() / 2.0).clamp(2.0, 8.0);
        }
    }
    runtime.mark_changed(now_secs);
}
