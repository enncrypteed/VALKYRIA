//! Route debug chords before typing, then dispatch GUI input before simulation.
use super::fullbright_step;
use crate::app_controller::SessionInputState;
use crate::app_menus::apply_gui_text_field_input;
use crate::session::{GameSession, SessionScreen, WindowKind};
use valkyria_render::{FrameInput, LiveKeyBindings};
use valkyria_ui::book_and_tooltips::BookKey;
use valkyria_ui::containers_ui::creative_origin;
use valkyria_ui::overlay_state::{KeybindSlot as K, ModId};
use valkyria_ui::ScaledResolution;
use valkyria_world::ClientWorld;
use std::borrow::Cow;

impl GameSession {
    // A chord fires immediately and suppresses the F3 toggle on key-up.
    fn debug_chords(&mut self, input: &FrameInput, state: &mut SessionInputState) -> (bool, bool) {
        let f3_held = input.is_key_held("F3");
        state
            .f3_consumed_keys
            .retain(|k| input.is_key_held(k));
        let mut chord_fired_this_frame = false;
        let mut consume = |key| {
            state.f3_chord_used = true;
            chord_fired_this_frame = true;
            if !state.f3_consumed_keys.contains(&key) {
                state.f3_consumed_keys.push(key);
            }
        };
        if input.f3_b_pressed {
            consume("KeyB");
            self.ui_toggles.toggle_entity_hitboxes();
        }
        if input.f3_a_pressed {
            consume("KeyA");
        }
        if input.f3_d_pressed {
            consume("KeyD");
            self.chat.clear();
        }
        if input.f3_h_pressed {
            consume("KeyH");
            self.advanced_tooltips = !self.advanced_tooltips;
        }
        if f3_held && input.was_key_pressed("KeyF") {
            consume("KeyF");
            state.f3_render_distance_delta = if input.shift_down { -1 } else { 1 };
        }
        if f3_held && input.was_key_pressed("KeyP") {
            consume("KeyP");
            state.f3_toggle_pause_on_lost_focus = true;
        }
        if f3_held && input.was_key_pressed("KeyS") {
            consume("KeyS");
            state.f3_reload_sounds = true;
        }
        if f3_held && input.was_key_pressed("KeyT") {
            consume("KeyT");
            state.f3_reload_resources = true;
        }
        if f3_held && input.was_key_pressed("KeyR") {
            consume("KeyR");
            state.f3_reload_shaders = true;
        }
        if input.f3_pressed {
            if f3_held {
                state.f3_was_held = true;
                state.f3_chord_used = chord_fired_this_frame;
            } else if !chord_fired_this_frame {
                // Single-frame synthetic press where held_key_names does not include F3
                self.f3_debug_open = !self.f3_debug_open;
                self.ui_toggles.debug_screen = self.f3_debug_open;
            }
        }
        if state.f3_was_held && !f3_held {
            if !state.f3_chord_used {
                self.f3_debug_open = !self.f3_debug_open;
                self.ui_toggles.debug_screen = self.f3_debug_open;
            }
            state.f3_was_held = false;
            state.f3_chord_used = false;
        }

        (f3_held, chord_fired_this_frame)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn route_screen_input(
        &mut self,
        world: &mut ClientWorld,
        input: &FrameInput,
        state: &mut SessionInputState,
        resolution: ScaledResolution,
        delta_secs: f32,
        live_keybinds: &LiveKeyBindings,
    ) -> (bool, bool, Option<K>) {
        let (f3_held, fired) = self.debug_chords(input, state);
        let debug_input = f3_held || fired;
        let mut filtered_input = Cow::Borrowed(input);
        if debug_input && !input.typed_chars.is_empty() {
            filtered_input.to_mut().typed_chars.retain(|ch| {
                !matches!(ch.to_ascii_lowercase(), 'a' | 'b' | 'd' | 'f' | 'h' | 'p' | 'r' | 's' | 't')
            });
        }
        let typed_chars_filtered = filtered_input.typed_chars.as_slice();

        // Send GUI actions at the next tick before movement packets.
        self.defer_gui_packets = true;

        let mut command_search = false;
        let pressed=input.last_pressed_key_name.as_deref().and_then(|key|state.overlay.action_for(key,&input.held_key_names));
        if state.overlay_enabled_for_app && self.spawned && !self.dead_screen {
            let typing_in_vanilla = matches!(self.screen, SessionScreen::ChatInput)
                || self.sleeping
                || self.sign_editor.is_some()
                || self.book_screen.is_some()
                || self.command_block_screen.is_some()
                || (self.screen.is_creative() && self.creative_state.search_focused)
                || (self.window_kind() == Some(WindowKind::Anvil)
                    && self.anvil_state.name_field.is_focused
                    && self.anvil_state.name_field.enabled);
            let capturing_kb = state.overlay.capturing_keybind.is_some() || state.overlay.bind_conflict.is_some();
            if !typing_in_vanilla && !capturing_kb && !self.any_screen_open()
                && !state.overlay.is_open() && pressed.is_none() && input.ctrl_down
                && input.last_pressed_key_name.as_deref() == Some("KeyK")
            {
                command_search = true;
                valkyria_ui::overlay_ui::open_command_search(&mut state.overlay,self.elapsed_secs,
                    [input.mouse_x_px,input.mouse_y_px]);
            } else if !typing_in_vanilla
                && !capturing_kb
                && pressed==Some(K::OpenMenu)
            {
                if state.overlay.is_open() {
                    state.overlay.close();
                    state.overlay.maybe_flush_save(&state.overlay_path, self.elapsed_secs, true);
                } else if !self.any_screen_open() {
                    state.overlay.opened_at = Some(self.elapsed_secs);
                    if state.overlay.store.prefs.start_in_editor {
                        state.overlay.enter_editor();
                    } else {
                        state.overlay.open_menu();
                    }
                }
            } else if let Some(K::ModToggle(id)) = pressed
                && !typing_in_vanilla && !capturing_kb && !self.any_screen_open()
            {
                state.overlay.trigger_toggle(id, &self.connected_server_host, self.elapsed_secs);
            }
            self.overlay_open = state.overlay.is_open();
            let profile = state.overlay.store.profile();
            self.item_physics.configure(profile.get(ModId::ItemPhysics));
            self.visuals.sync(profile, self.elapsed_secs, state.overlay.store.prefs.reduce_motion);
            self.tuning.held_id=self.inventory.slots[36+self.inventory.selected_hotbar.min(8) as usize].as_ref().map_or(0,|v| v.item_id);
            state.overlay.studio.held_item=self.tuning.held_id;
            self.tuning.sync(profile);
            self.tuning.editing = state.overlay.mode == valkyria_ui::overlay_state::OverlayMode::HudEditor;
            self.tuning.chat=Some(valkyria_ui::game_hud::ChatLayout::from_config(profile.get(ModId::ChatTweaks),
                [self.chat_scale,self.chat_width,self.chat_height_focused,self.chat_height_unfocused]));
            let particles=profile.get(ModId::Particles);
            let density = if particles.enabled { particles.particle_style().rates } else { [100;4] };
            self.particles.spawn_percent=density;
            self.vanilla_particles.spawn_percent=density;
            let previous_layers = (self.extras.skin_depth, self.extras.local_layers_only);
            if self.extras.sync(profile, self.tick_count, self.dimension) {
                self.caches.gpu_particles.get_mut().last_key = Default::default();
            }
            if previous_layers != (self.extras.skin_depth, self.extras.local_layers_only) {
                self.caches.first_person_mesh.get_mut().base_key = None;
                self.caches.paper_doll.get_mut().key = None;
                self.caches.steady_entities.get_mut().key = None;
            }
            if !state.overlay.library().includes(ModId::WavyCapes) {
                self.extras.cape_wave=0.;
                self.extras.cape_fallback=false;
            }
            if self.extras.cape_fallback && !self.self_has_cape && !self.extras.fallback_uploaded {
                self.pending_custom_cape_rgba = Some(valkyria_models::cosmetics::valk_cape());
                self.extras.fallback_uploaded = true;
            }
            let hurt = profile.get(ModId::HurtCam);
            self.camera_fx.hurt_roll_scale = if hurt.enabled { hurt.effects.strength.min(100) as f32 * 0.01 } else { 1. };
            let scope = if self.is_singleplayer {
                valkyria_ui::details::Field::ConfirmSingle
            } else {
                valkyria_ui::details::Field::ConfirmMulti
            };
            self.extras.confirm &= profile.get(ModId::ConfirmDisconnect).val(scope) != 0;
            self.overlay_fullbright = state
                .overlay
                .is_mod_active(ModId::Fullbright, &self.connected_server_host);
            self.fullbright_strength = fullbright_step(
                self.fullbright_strength,
                profile.get(ModId::Fullbright),
                self.overlay_fullbright,
                self.dimension,
                self.time_of_day,
                delta_secs,
                state.overlay.store.prefs.reduce_motion,
            );
            self.overlay_hide_vanilla_crosshair =
                state.overlay.is_mod_active(ModId::Crosshair, &self.connected_server_host);
            let sb_active = state
                .overlay
                .is_mod_active(ModId::ScoreboardTweaks, &self.connected_server_host);
            let sb_cfg = state.overlay.store.profile().get(ModId::ScoreboardTweaks);
            self.overlay_hide_scoreboard_numbers = sb_active && sb_cfg.scoreboard.hide_numbers;
            self.overlay_hide_scoreboard = sb_active && sb_cfg.scoreboard.hidden;
            state.overlay.maybe_flush_save(&state.overlay_path, self.elapsed_secs, false);
        } else {
            self.overlay_open = false;
            self.overlay_fullbright=false;
            self.fullbright_strength=0.;
            self.item_physics = Default::default();
            self.visuals = Default::default();
            self.extras = Default::default();
            self.tuning = Default::default();
            self.particles.spawn_percent=[100;4];
            self.vanilla_particles.spawn_percent=[100;4];
            self.camera_fx.hurt_roll_scale = 1.;
        }

        let peek=self.spawned && !self.dead_screen && !self.any_screen_open() && !self.overlay_open
            && !input.ctrl_down && input.is_key_held("KeyY") && state.overlay.action_for("KeyY",&input.held_key_names).is_none();
        let finding=self.chat_navigation(input,resolution,peek);
        if !self.spawned {
            if input.escape_pressed {
                self.quit_requested = true;
            }
        } else if self.dead_screen {
            if input.left_click_pressed {
                self.handle_death_click(resolution, input.mouse_x_px, input.mouse_y_px);
            }
        } else if self.overlay_open {
            if !command_search && let Some(clip) = state.menu_input(input, typed_chars_filtered, self.elapsed_secs, &self.connected_server_host) {
                self.pending_set_clipboard = Some(clip);
            }
            if command_search || (input.left_click_pressed && state.overlay_ui.tap_at(input.mouse_x_px,input.mouse_y_px)) {
                self.audio.play_overlay_tap(state.overlay.store.prefs.interface_sound);
            }
            self.overlay_open = state.overlay.is_open();
            if !self.overlay_open {
                // Done and Escape can follow the last drop within the save debounce.
                state.overlay.maybe_flush_save(&state.overlay_path, self.elapsed_secs, true);
            }
        } else if finding {
            // Search consumes typing and Enter without touching the outgoing draft.
        } else if input.escape_pressed {
            if self.any_screen_open() {
                self.close_active_screen();
            } else {
                self.set_screen(SessionScreen::PauseMenu);
            }
        } else if self.pending_resource_pack_prompt.is_some() {
            if input.left_click_pressed {
                self.handle_resource_pack_prompt_click(resolution, input.mouse_x_px, input.mouse_y_px);
            }
        } else if self.confirm_link_screen.is_some() {
            if input.left_click_pressed {
                self.handle_confirm_link_click(resolution, input.mouse_x_px, input.mouse_y_px);
            }
        } else if let Some(credits) = &mut self.win_game_screen {
            // Read Space/jump directly from held_key_names because screen_open zeroes `input.jump`!
            credits.fast_forward = input.jump
                || input.is_key_held("Space")
                || input.is_key_held(&live_keybinds.jump);
        } else if self.command_block_screen.is_some() {
            // Wire full GuiTextField editing (Left/Right/Home/End/Delete/Ctrl+A/Ctrl+C/Ctrl+X/Paste + click focus)
            if let Some((_, cb)) = &mut self.command_block_screen {
                let gui_width = resolution.scaled_width as i32;
                cb.command_field.x = gui_width / 2 - 150;
                cb.command_field.y = 50;
                cb.command_field.width = 300;
                cb.command_field.height = 20;
                if input.left_click_pressed {
                    cb.command_field
                        .mouse_clicked(resolution, input.mouse_x_px, input.mouse_y_px, 0);
                }
                let (_, copy_out) =
                    apply_gui_text_field_input(&mut cb.command_field, filtered_input.as_ref());
                if let Some(c) = copy_out {
                    self.pending_set_clipboard = Some(c);
                }
            }
            self.handle_command_block_input(
                resolution,
                &[],
                false,
                input.enter_pressed,
                input.left_click_pressed,
                input.mouse_x_px,
                input.mouse_y_px,
            );
        } else if self.sleeping {
            // Exact vanilla `GuiSleepMP extends GuiChat` (`GuiSleepMP.java:7-44`):
            // - Click `"Leave Bed"` wakes player (`STOP_SLEEPING`, C0B(2)); other clicks hit-test chat links.
            // - Keyboard/text/backspace/Up/Down/Tab/Enter edit & send chat WITHOUT closing the sleep screen!
            let woke = if input.left_click_pressed {
                self.handle_sleep_click(resolution, input.mouse_x_px, input.mouse_y_px)
            } else {
                false
            };
            if !woke {
                self.handle_chat_input_keys(world, resolution, input, typed_chars_filtered, false);
            }
        } else if self.book_screen.is_some() {
            if let Some(ref pasted) = input.paste_text
                && let Some(book) = &mut self.book_screen
            {
                book.handle_key(BookKey::Paste(pasted.clone()));
            }
            self.handle_book_input(
                resolution,
                typed_chars_filtered,
                input.backspace_pressed,
                input.enter_pressed,
                input.left_click_pressed,
                input.mouse_x_px,
                input.mouse_y_px,
            );
        } else if self.sign_editor.is_some() {
            self.handle_sign_editor_input(
                resolution,
                typed_chars_filtered,
                input.backspace_pressed,
                input.enter_pressed,
                input.up_pressed,
                input.down_pressed,
                input.left_click_pressed,
                input.mouse_x_px,
                input.mouse_y_px,
            );
        } else if self.achievements_screen.is_some() {
            self.handle_achievements_input(
                resolution,
                input.left_click_pressed,
                input.left_mouse_down,
                input.scroll_delta,
                input.mouse_x_px,
                input.mouse_y_px,
            );
        } else if self.stats_screen.is_some() {
            self.handle_stats_input(
                resolution,
                input.left_click_pressed,
                input.left_mouse_down,
                input.scroll_delta,
                input.mouse_x_px,
                input.mouse_y_px,
            );
        } else if matches!(self.screen, SessionScreen::ChatInput) {
            self.handle_chat_input_keys(world, resolution, input, typed_chars_filtered, true);
        } else if self.screen.is_creative() {
            if input.toggle_inventory_pressed && !self.creative_state.search_focused {
                self.close_active_screen();
            } else if input.open_chat_pressed && !self.creative_state.search_focused {
                // Vanilla GuiContainerCreative.java:221-223: T jumps directly to Search Items tab
                self.creative_state
                    .select_tab(valkyria_ui::containers_ui::CreativeTab::Search);
            } else {
                // Exact vanilla GuiContainerCreative.java:233 / GuiContainer.java:517-527:
                // On the Search tab, `checkHotbarKeys` runs BEFORE `searchField.textboxKeyTyped`
                // whenever cursor is empty and hovering a Creative slot, so pressing 1..9 copies
                // the hovered item into hotbar 1..9 instead of typing the digit into Search.
                let creative_search_hotbar_swap = self.creative_state.search_focused
                    && input.hotbar_key.is_some()
                    && self.inventory.cursor.is_none()
                    && {
                        let (gui_left, gui_top) = creative_origin(resolution);
                        matches!(
                            valkyria_ui::containers_ui::creative_click_at_with_origin(
                                resolution,
                                gui_left,
                                gui_top,
                                &self.creative_state,
                                input.mouse_x_px,
                                input.mouse_y_px,
                            ),
                            Some(
                                valkyria_ui::containers_ui::CreativeClickAction::PickCatalogItem { .. }
                                    | valkyria_ui::containers_ui::CreativeClickAction::ClickHotbarSlot(_)
                                    | valkyria_ui::containers_ui::CreativeClickAction::ClickSurvivalSlot(_)
                            )
                        )
                    };
                let suppress_hotbar_char = if creative_search_hotbar_swap {
                    input.hotbar_key.map(|hb| char::from(b'1' + hb.min(8)))
                } else {
                    None
                };
                if self.creative_state.search_focused {
                    for &ch in typed_chars_filtered {
                        if !ch.is_control()
                            && !(creative_search_hotbar_swap
                                && (suppress_hotbar_char == Some(ch)
                                    || typed_chars_filtered.len() == 1))
                        {
                            self.creative_state.push_search_char(ch);
                        }
                    }
                    if let Some(ref pasted) = input.paste_text {
                        for ch in pasted.chars() {
                            if !ch.is_control() {
                                self.creative_state.push_search_char(ch);
                            }
                        }
                    }
                    if input.backspace_pressed {
                        self.creative_state.backspace_search();
                    }
                }
                if input.scroll_delta != 0 {
                    if !self.extras.scroll || !self.extras.tooltip.active {
                        self.creative_state.scroll_by_rows(-input.scroll_delta);
                    }
                }
                if input.left_click_pressed {
                    self.handle_creative_click(
                        resolution,
                        input.mouse_x_px,
                        input.mouse_y_px,
                        false,
                        input.shift_down,
                    );
                }
                if input.left_mouse_down {
                    self.update_creative_scrollbar_drag(resolution, input.mouse_y_px);
                } else {
                    self.creative_scrolling = false;
                }
                if input.right_click_pressed {
                    self.handle_creative_click(
                        resolution,
                        input.mouse_x_px,
                        input.mouse_y_px,
                        true,
                        input.shift_down,
                    );
                }
                if creative_search_hotbar_swap {
                    self.handle_container_hotkey(
                        resolution,
                        input.mouse_x_px,
                        input.mouse_y_px,
                        input.hotbar_key,
                        false,
                        false,
                        false,
                    );
                } else if (!self.creative_state.search_focused
                    && (input.hotbar_key.is_some()
                        || input.drop_item_pressed
                        || input.drop_stack_pressed))
                    || input.middle_click_pressed
                {
                    let non_search = !self.creative_state.search_focused;
                    self.handle_container_hotkey(
                        resolution,
                        input.mouse_x_px,
                        input.mouse_y_px,
                        if non_search { input.hotbar_key } else { None },
                        non_search && input.drop_item_pressed,
                        non_search && input.drop_stack_pressed,
                        input.middle_click_pressed,
                    );
                }
            }
        } else if self.screen.is_workstation() {
            // Exact vanilla `GuiRepair.java:85-92`: only intercept E / hotbar / drop keys while
            // Anvil rename field is BOTH focused AND enabled (i.e. slot 0 has an item!).
            let anvil_typing = self.window_kind() == Some(WindowKind::Anvil)
                && self.anvil_state.name_field.is_focused
                && self.anvil_state.name_field.enabled;
            if input.toggle_inventory_pressed && !anvil_typing {
                self.close_active_screen();
            } else {
                if anvil_typing {
                    let (text_changed, copy_out) =
                        apply_gui_text_field_input(&mut self.anvil_state.name_field, filtered_input.as_ref());
                    if let Some(c) = copy_out {
                        self.pending_set_clipboard = Some(c);
                    }
                    if text_changed {
                        self.send_anvil_rename();
                    }
                }
                if input.left_click_pressed {
                    self.handle_extra_container_click(
                        resolution,
                        input.mouse_x_px,
                        input.mouse_y_px,
                        false,
                        input.shift_down,
                    );
                }
                if input.right_click_pressed {
                    self.handle_extra_container_click(
                        resolution,
                        input.mouse_x_px,
                        input.mouse_y_px,
                        true,
                        input.shift_down,
                    );
                }
                if (!anvil_typing
                    && (input.hotbar_key.is_some()
                        || input.drop_item_pressed
                        || input.drop_stack_pressed))
                    || input.middle_click_pressed
                {
                    self.handle_container_hotkey(
                        resolution,
                        input.mouse_x_px,
                        input.mouse_y_px,
                        if anvil_typing { None } else { input.hotbar_key },
                        !anvil_typing && input.drop_item_pressed,
                        !anvil_typing && input.drop_stack_pressed,
                        input.middle_click_pressed,
                    );
                }
            }
        } else if input.toggle_inventory_pressed {
            if self.screen.is_inventory_or_chest() {
                self.close_active_screen();
            } else if !self.screen.is_open() {
                self.open_player_inventory();
            }
        } else if !self.screen.is_open()
            && input.open_chat_pressed
            && !debug_input
        {
            self.chat_input.open_with("");
            self.extras.selection = Default::default();
            self.set_screen(SessionScreen::ChatInput);
        } else if !self.screen.is_open() && input.open_command_pressed {
            self.chat_input.open_with("/");
            self.extras.selection = Default::default();
            self.set_screen(SessionScreen::ChatInput);
        } else if self.screen.is_open() {
            let media_click=input.left_click_pressed && state.overlay_enabled_for_app &&
                self.is_pause_menu_open() && !self.has_modal_screen() && self.extras.confirm_until<=self.elapsed_secs &&
                valkyria_ui::overlay_ui::media::pause_click(&mut state.overlay,resolution,[input.mouse_x_px,input.mouse_y_px]);
            if input.left_click_pressed && !media_click {
                self.handle_screen_click(
                    resolution,
                    input.mouse_x_px,
                    input.mouse_y_px,
                    false,
                    input.shift_down,
                );
            }
            if input.right_click_pressed {
                self.handle_screen_click(
                    resolution,
                    input.mouse_x_px,
                    input.mouse_y_px,
                    true,
                    input.shift_down,
                );
            }
            if self.screen.is_inventory_or_chest() && (input.hotbar_key.is_some()
                || input.drop_item_pressed
                || input.drop_stack_pressed
                || input.middle_click_pressed)
            {
                self.handle_container_hotkey(
                    resolution,
                    input.mouse_x_px,
                    input.mouse_y_px,
                    input.hotbar_key,
                    input.drop_item_pressed,
                    input.drop_stack_pressed,
                    input.middle_click_pressed,
                );
            }
        }
        if self.spawned {
            self.update_container_drag(
                resolution,
                input.mouse_x_px,
                input.mouse_y_px,
                input.left_mouse_down,
                input.right_mouse_down,
                input.middle_mouse_down,
            );
        }
        self.defer_gui_packets = false;
        (f3_held, peek, pressed)
    }
}
