//! Resource pack selection and language changes.

use super::open_folder_in_os;
use crate::app_controller::{AppMode, AppController};
use valkyria_assets::i18n::I18n;
use valkyria_render::FrameInput;
use valkyria_ui::resource_pack_and_lang_screens::{
    LanguageAction, ResourcePacksAction, build_language_screen, build_resource_packs_screen, language_click_at,
    resource_packs_click_at,
};
use valkyria_ui::{ScaledResolution, ScreenDrawBatches};

impl AppController {
    pub(super) fn update_resource_packs(&mut self, input: &FrameInput, res: ScaledResolution, pending_clipboard:&mut Option<String>) -> ScreenDrawBatches {
        let AppMode::ResourcePacks { state, .. } = &mut self.mode else {
            unreachable!("expected ResourcePacks")
        };
        let mut back = input.escape_pressed && !state.escape_browser();
        let pointer = [input.mouse_x_px,input.mouse_y_px];
        let captured = state.browser_motion(res,pointer,input.left_mouse_down && !input.focus_lost,
            input.left_click_released && !input.focus_lost,self.elapsed_secs,
            self.session_input.overlay.store.prefs.reduce_motion);
        if captured && input.left_click_released && !input.focus_lost {
            self.menu_audio.play_overlay_tap(self.session_input.overlay.store.prefs.interface_sound);
        }
        if !captured && !input.escape_pressed && let Some(b)=state.browser.as_mut() {
            if input.ctrl_down && input.was_key_pressed("KeyF") {
                b.search.set_focused(true);
            } else if input.enter_pressed || input.focus_lost {
                b.search.set_focused(false);
            } else if !input.left_click_pressed {
                let (changed,copy)=super::input::apply_gui_text_field_input(&mut b.search,input);
                if copy.is_some(){ *pending_clipboard=copy; }
                if changed {state.update_filter();}
            }
        }
        let mut done_selected: Option<Vec<String>> = None;
        if !back && !captured && !input.escape_pressed {
            let mut left = state.available_scroll;
            let mut right = state.selected_scroll;
            let still = self.session_input.overlay.store.prefs.reduce_motion;
            let right_target = self.wheel[8].target;
            self.wheel[7].step(&mut left,self.elapsed_secs,still,input, |target| {
                state.available_scroll = target;
                state.selected_scroll = right_target;
                state.handle_mouse_wheel(res,input.mouse_x_px,input.mouse_y_px,input.scroll_delta as f32);
                state.available_scroll
            });
            self.wheel[8].step(&mut right,self.elapsed_secs,still,input, |_| state.selected_scroll);
            state.available_scroll = left;
            state.selected_scroll = right;
            if input.left_click_pressed {
                if !state.preset_press(res,input.mouse_x_px,input.mouse_y_px,input.shift_down)
                    && !state.browser_press(res,input.mouse_x_px,input.mouse_y_px,input.left_mouse_down && !input.left_click_released)
                    && let Some(action) = resource_packs_click_at(res, state, input.mouse_x_px, input.mouse_y_px) {
                    self.menu_audio.play_ui_click();
                    match action {
                        ResourcePacksAction::OpenFolder => {
                            open_folder_in_os(&crate::paths().packs);
                        }
                        ResourcePacksAction::Done(selected_names) => {
                            done_selected = Some(selected_names);
                            back = true;
                        }
                        ResourcePacksAction::Changed => {}
                    }
                }
            } else if input.left_mouse_down {
                state.handle_mouse_drag(res, input.mouse_y_px);
            } else {
                state.handle_mouse_release();
            }
        }
        if let Some(b)=state.browser.as_mut() && std::mem::take(&mut b.prefs_changed) {
            let session=&mut self.session_input;
            session.overlay.store.prefs.favorite_packs.clone_from(&b.favorites);
            session.overlay.store.prefs.pack_presets.clone_from(&b.presets);
            session.overlay.store.prefs.available_pack_order=state.available.iter().map(|p|p.id.clone()).collect();
            session.overlay.mark_changed(self.elapsed_secs);
            session.overlay.maybe_flush_save(&session.overlay_path,self.elapsed_secs,true);
            if !captured { self.menu_audio.play_overlay_tap(session.overlay.store.prefs.interface_sound); }
        }
        let packs_changed = state.changed;
        let batches = build_resource_packs_screen(res, state, input.mouse_x_px, input.mouse_y_px);
        if let Some(selected_names) = done_selected {
            self.selected_resource_packs = selected_names;
            self.persist_options();
            if packs_changed {
                self.pending_reload_packs = Some(self.build_active_pack_stack_paths());
                self.pending_reload_all_chunks = true;
            }
        }
        if back {
            let return_session = self.mode.take_settings_session();
            self.mode = AppMode::Options { return_session };
        }
        batches
    }

    pub(super) fn update_language(&mut self, input: &FrameInput, res: ScaledResolution) -> ScreenDrawBatches {
        let AppMode::Language { state, .. } = &mut self.mode else {
            unreachable!("expected Language")
        };
        let mut back = input.escape_pressed;
        let mut selected_lang: Option<String> = None;
        let mut unicode_toggle: Option<bool> = None;
        if !back {
            let mut shown = state.scroll_amount as f32;
            self.wheel[4].step(&mut shown, self.elapsed_secs, self.session_input.overlay.store.prefs.reduce_motion,
                input, |target| { state.scroll_amount = target; state.handle_mouse_wheel(res, input.scroll_delta as f32); state.scroll_amount });
            state.scroll_amount = shown;
            if input.left_click_pressed {
                if let Some(action) = language_click_at(res, state, input.mouse_x_px, input.mouse_y_px) {
                    self.menu_audio.play_ui_click();
                    match action {
                        LanguageAction::SelectLanguage(code) => selected_lang = Some(code),
                        LanguageAction::ToggleForceUnicode(v) => unicode_toggle = Some(v),
                        LanguageAction::Done => back = true,
                    }
                }
            } else if input.left_mouse_down {
                state.handle_mouse_drag(res, input.mouse_y_px);
            } else {
                state.handle_mouse_release();
            }
        }
        let batches = build_language_screen(res, state, input.mouse_x_px, input.mouse_y_px);
        if let Some(code) = selected_lang {
            self.vanilla_options.lang = code.clone();
            let pack_stack = self.build_active_pack_stack();
            self.i18n = I18n::load_language(
                &self.client_jar_path,
                Some(crate::paths().assets.as_path()),
                pack_stack.as_ref(),
                &code,
            );
            valkyria_ui::i18n_bridge::set_ui_translations(self.i18n.entries().clone());
            self.sync_force_unicode_font();
            log::info!(
                "Loaded I18n language '{}' ({} keys, active_packs={})",
                self.i18n.active_lang(),
                self.i18n.len(),
                pack_stack.as_ref().map(|s| s.overlays().len()).unwrap_or(0),
            );
            self.persist_options();
            // Send `C15 ClientSettings` immediately with updated locale when in-game!
            let settings = self.current_client_settings();
            if let AppMode::Language {
                return_session: Some(ref mut session),
                ..
            } = self.mode
            {
                Self::publish_client_settings(session, settings);
            }
        }
        if let Some(force_unicode) = unicode_toggle {
            self.vanilla_options.force_unicode_font = force_unicode;
            self.sync_force_unicode_font();
            self.persist_options();
        }
        if back {
            let prev = std::mem::replace(&mut self.mode, AppMode::MainMenu);
            let (return_session, to_main) = match prev {
                AppMode::Language {
                    return_session,
                    return_to_main_menu,
                    ..
                } => (return_session, return_to_main_menu),
                _ => (None, false),
            };
            if to_main && return_session.is_none() {
                self.mode = AppMode::MainMenu;
            } else {
                self.mode = AppMode::Options { return_session };
            }
        }
        batches
    }
}
