//! Key bindings, sensitivity and volume controls.

use super::input::ListScrollbar;
use crate::app_controller::{ActiveDragControl, AppMode, AppController};
use valkyria_render::FrameInput;
use valkyria_ui::menus::slider_ratio_at;
use valkyria_ui::settings_screens::{
    CONTROLS_ROW_HEIGHT, CONTROLS_SCROLLBAR_X_OFFSET, ControlsAction, ControlsTopOption, SoundSettingsAction,
    build_controls_screen, build_sounds_screen, controls_click_at, controls_list_bounds, controls_max_scroll,
    controls_top_option_rect, sound_slider_drag_value, sounds_click_at,
};
use valkyria_ui::{ScaledResolution, ScreenDrawBatches};

impl AppController {
    /// Consume binding input even when the key is unsupported, so it cannot
    /// accidentally activate the control beneath the cursor.
    fn capture_binding(&mut self, input: &FrameInput) -> bool {
        let mouse_button = [
            input.left_click_pressed,
            input.right_click_pressed,
            input.middle_click_pressed,
        ]
        .into_iter()
        .position(|pressed| pressed);
        let changed = if let Some(button) = mouse_button {
            self.controls_state.handle_mouse_bind(button as i32).is_some()
        } else if let Some(name) = &input.last_pressed_key_name {
            self.controls_state.capture_key(name).is_some()
        } else {
            return false;
        };
        if changed {
            self.sync_live_keybinds_from_controls();
            self.menu_audio.play_ui_click();
            self.persist_options();
        }
        true
    }

    pub(super) fn update_controls(&mut self, input: &FrameInput, res: ScaledResolution, pending: &mut Option<String>) -> ScreenDrawBatches {
        let mut back = false;
        let listening = self.controls_state.listening_index.is_some();
        let binding_input_consumed = listening && self.capture_binding(input);
        let state = &mut self.controls_state;
        state.search_clock = self.elapsed_secs;
        let field = &mut state.search;
        field.x = res.scaled_width as i32 / 2 + 5;
        let clear = input.escape_pressed && (field.is_focused || !field.text.is_empty());
        if !listening {
            if input.left_click_pressed {
                field.mouse_clicked(res, input.mouse_x_px, input.mouse_y_px, 0);
            }
            if clear {
                field.set_text("");
                field.set_focused(false);
                state.scroll_offset = 0.;
            } else if input.ctrl_down && input.was_key_pressed("KeyF") {
                field.set_focused(true);
                field.select_all();
            } else {
                let (changed, copy) = super::input::apply_gui_text_field_input(field, input);
                if changed { state.scroll_offset = 0.; }
                if copy.is_some() { *pending = copy; }
            }
        }
        if !listening && input.escape_pressed && !clear {
            self.menu_audio.play_ui_click();
            back = true;
        }

        let mut shown = self.controls_state.scroll_offset as f32;
        self.wheel[0].step(&mut shown, self.elapsed_secs, self.session_input.overlay.store.prefs.reduce_motion,
            input, |target| { self.controls_state.scroll_offset = target; self.controls_state.scroll_by((-input.scroll_delta * 20) as f32, res); self.controls_state.scroll_offset });
        self.controls_state.scroll_offset = shown;

        let (top, bottom) = controls_list_bounds(res);
        let max_scroll = controls_max_scroll(res, &self.controls_state);
        let scrollbar = ListScrollbar {
            left: res.scaled_width as i32 / 2 + CONTROLS_SCROLLBAR_X_OFFSET,
            top,
            bottom,
            max_scroll,
            content_height: self.controls_state.list_rows().len() as i32 * CONTROLS_ROW_HEIGHT,
        };

        if !binding_input_consumed {
            if input.left_click_pressed {
                if let Some(grab_offset_y) = scrollbar.grab(res, input, &mut self.controls_state.scroll_offset) {
                    self.active_drag = Some(ActiveDragControl::ControlsScrollbar { grab_offset_y });
                } else if let Some(action) =
                    controls_click_at(res, &self.controls_state, input.mouse_x_px, input.mouse_y_px)
                {
                    self.menu_audio.play_ui_click();
                    if action == ControlsAction::Done {
                        back = true;
                    } else {
                        if matches!(action, ControlsAction::SetSensitivity(_)) {
                            self.active_drag = Some(ActiveDragControl::ControlsSensitivity);
                        }
                        let keybinds_changed = matches!(
                            action,
                            ControlsAction::BindKey { .. } | ControlsAction::ResetKey(_) | ControlsAction::ResetAllKeys
                        );
                        self.controls_state.apply(action);
                        if keybinds_changed {
                            self.sync_live_keybinds_from_controls();
                        }
                        self.persist_options();
                    }
                }
            } else if input.left_mouse_down {
                match self.active_drag {
                    Some(ActiveDragControl::ControlsScrollbar { grab_offset_y }) => {
                        scrollbar.drag(
                            res,
                            input.mouse_y_px,
                            grab_offset_y,
                            &mut self.controls_state.scroll_offset,
                        );
                    }
                    Some(ActiveDragControl::ControlsSensitivity) => {
                        let (slider_left, _, slider_width, _) =
                            controls_top_option_rect(res, ControlsTopOption::Sensitivity);
                        let mouse_gui_x = input.mouse_x_px / (res.scale_factor.max(1) as f32);
                        let sensitivity = slider_ratio_at(mouse_gui_x, slider_left, slider_width);
                        self.controls_state.apply(ControlsAction::SetSensitivity(sensitivity));
                        self.persist_options();
                    }
                    _ => {}
                }
            }
        }
        let batches = build_controls_screen(res, &self.controls_state, input.mouse_x_px, input.mouse_y_px);
        if back {
            self.active_drag = None;
            self.controls_state.listening_index = None;
            self.controls_state.search.set_text("");
            self.controls_state.search.set_focused(false);
            let return_session = self.mode.take_settings_session();
            self.mode = AppMode::Options { return_session };
        }
        batches
    }

    pub(super) fn update_sounds(&mut self, input: &FrameInput, res: ScaledResolution, pending: &mut Option<String>) -> ScreenDrawBatches {
        if self.event_mixer.open {
            return self.update_events(input,res,pending);
        }
        if input.left_click_pressed && valkyria_ui::settings_screens::event_tab_hit(res,input.mouse_x_px,input.mouse_y_px) {
            self.active_drag = None;
            let mixer = &mut self.event_mixer;
            mixer.open = true;
            mixer.first = 0;
            mixer.search.x = res.scaled_width as i32 / 2 - 155;
            mixer.search.set_max_string_length(80);
            mixer.names = self.menu_audio.registry().event_names().map(str::to_owned).collect();
            mixer.index_names();
            self.menu_audio.play_ui_click();
            return valkyria_ui::settings_screens::build_event_screen(res,mixer,input.mouse_x_px,input.mouse_y_px,self.elapsed_secs);
        }
        let mut back = input.escape_pressed;
        let mut volume_changed = false;
        let sound_action = if input.left_click_pressed {
            let action = sounds_click_at(res, input.mouse_x_px, input.mouse_y_px);
            if let Some(SoundSettingsAction::SetVolume(category, _)) = action {
                self.active_drag = Some(ActiveDragControl::SoundSlider(category));
            }
            action
        } else if input.left_mouse_down {
            if let Some(ActiveDragControl::SoundSlider(category)) = self.active_drag {
                sound_slider_drag_value(res, category, input.mouse_x_px)
            } else {
                None
            }
        } else {
            if matches!(self.active_drag, Some(ActiveDragControl::SoundSlider(_))) {
                self.menu_audio.play_ui_click();
                self.active_drag = None;
            }
            None
        };
        if let Some(action) = sound_action {
            if action == SoundSettingsAction::Done {
                self.menu_audio.play_ui_click();
                back = true;
            } else {
                self.sound_settings.apply(action);
                volume_changed = true;
            }
        }
        let batches = build_sounds_screen(res, &self.sound_settings, input.mouse_x_px, input.mouse_y_px);
        if volume_changed {
            self.persist_options();
            Self::apply_sound_volumes(&self.sound_settings, &mut self.menu_audio, self.mode.live_session());
        }
        if back {
            self.active_drag = None;
            let return_session = self.mode.take_settings_session();
            self.mode = AppMode::Options { return_session };
        }
        batches
    }
}
