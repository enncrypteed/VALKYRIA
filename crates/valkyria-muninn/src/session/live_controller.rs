//! Frame ordering for the live game session.
mod hud_cache;
mod interaction;
mod overlay;
mod screens;

pub(crate) use hud_cache::local_wall_clock_hms;
#[cfg(test)]
pub(crate) use interaction::{chat_input_word_jump_left, chat_input_word_jump_right};

use crate::app_controller::{SessionInputState, TickSample};
use crate::session::{GameSession, SessionScreen, TickActions, camera_to_mc_yaw_pitch};
use valkyria_nbt::ItemStack;
use valkyria_physics::PlayerInput;
use valkyria_render::{CameraState, FrameExtras, FrameInput, LiveController, LiveKeyBindings};
use valkyria_render::camera_fx::orient_camera_third_person_world;
use valkyria_ui::{ScaledResolution, ScreenDrawBatches};
use valkyria_ui::overlay_state::{KeybindSlot as K, ModId};
use valkyria_world::ClientWorld;
use std::sync::Arc;
use std::time::Instant;

/// Inventory forms of the four translucent blocks. Ordinary glass, webs
/// and foliage are alpha-tested cutouts. A stained pane is an extruded sprite.
fn translucent_hand_item(rendered: Option<&ItemStack>) -> bool {
    rendered.is_some_and(|stack| matches!(stack.item_id, 79 | 95 | 160 | 165))
}

#[test]
fn first_person_translucent_items_exclude_cutouts_and_ordinary_glass() {
    assert!(!translucent_hand_item(None));
    for id in [79, 95, 160, 165] {
        assert!(translucent_hand_item(Some(&ItemStack::new(id, 1, 0))));
    }
    for id in [2, 18, 20, 30, 78, 102, 138, 174, 298, 373, 383, 397, 425] {
        assert!(!translucent_hand_item(Some(&ItemStack::new(id, 1, 0))));
    }
}

/// Cached layers stay shared. Copy geometry directly into its final batch once.
fn merge_cached_batches(dst: &mut ScreenDrawBatches, src: &ScreenDrawBatches) {
    dst.batches.reserve(src.batches.len());
    for (tex, list) in &src.batches {
        dst.batch_mut(*tex).append(list);
    }
}

#[test]
fn cached_overlay_merge_preserves_draw_order_and_rebases_shared_batches() {
    use valkyria_ui::screens::ScreenTexture::{FontAscii, Solid};
    let mut dst = ScreenDrawBatches::new();
    dst.batch_mut(Solid).push_rect(0., 0., 1., 1., [1.; 4]);
    let mut src = ScreenDrawBatches::new();
    for (i, tex) in [Solid, FontAscii, Solid].into_iter().enumerate() {
        src.batch_mut(tex).push_rect(i as f32 + 1., 0., 1., 1., [1.; 4]);
    }
    let mut expected = dst.clone();
    for (tex, batch) in src.batches.clone() {
        expected.push(tex, batch);
    }
    merge_cached_batches(&mut dst, &src);
    assert_eq!(dst.batches.len(), 3);
    for ((tex, batch), (want_tex, want)) in dst.batches.iter().zip(&expected.batches) {
        assert_eq!(tex, want_tex);
        assert_eq!(batch.vertex_bytes(), want.vertex_bytes());
        assert_eq!(batch.indices, want.indices);
    }
}


fn fullbright_step(
    current: f32,
    cfg: &valkyria_ui::overlay_state::ModConfig,
    enabled: bool,
    dimension: i32,
    time: i64,
    dt: f32,
    reduced: bool,
) -> f32 {
    use valkyria_ui::details::Field;
    let night = (13000..23000).contains(&time.rem_euclid(24000));
    let active = enabled && (cfg.val(Field::NightOnly) == 0 || (dimension == 0 && night));
    let target = if active {
        cfg.val(Field::Brightness) as f32 * 0.01
    } else {
        0.
    };
    let duration = cfg.val(Field::LightFade) as f32 * 0.001;
    if duration <= 0. || reduced {
        return target;
    }
    let delta = dt.max(0.) / duration;
    current + (target - current).clamp(-delta, delta)
}

impl GameSession {
    fn simulation_step(
        &mut self,
        world: &mut ClientWorld,
        state: &mut SessionInputState,
        sample: TickSample,
        screen_open: bool,
        camera_pos: [f64; 3],
    ) {
        let (yaw_deg, pitch_deg) = (sample.yaw, sample.pitch);
        // Minecraft.runTick selects the target with partialTicks=1. The
        // interpolated camera is used for rendering only.
        let tick_eye = if self.spawned {
            let eye_h = f64::from(self.physics.eye_height());
            [self.physics.pos_x, self.physics.pos_y + eye_h, self.physics.pos_z]
        } else {
            camera_pos
        };
        let (tick_block_hit, tick_entity_hit) =
            self.raycast_target_ex(world, tick_eye, yaw_deg, pitch_deg);
        let tick_mining_target = if tick_entity_hit.is_none() {
            tick_block_hit.as_ref().map(|b| (b.pos, b.face))
        } else {
            None
        };

        let mut tick_phys_input = PlayerInput::default();
        if !screen_open {
            tick_phys_input = sample.movement;
            tick_phys_input.sprint |= state.overlay_enabled_for_app
                && state.overlay.is_mod_active(ModId::ToggleSprint, &self.connected_server_host)
                && state.overlay.sprint_toggled;
            tick_phys_input.using_item = self.usable_items.is_using_item();
        }
        let tick_fresh_lmb_click =
            !screen_open && sample.grabbed && state.lmb_click_count > 0;
        let tick_holding_lmb = !screen_open && sample.grabbed && sample.left_down;
        let tick_actions = if !screen_open {
            let lmb_n = if sample.grabbed { state.lmb_click_count } else { 0 };
            let rmb_n = if sample.grabbed { state.rmb_click_count } else { 0 };
            TickActions {
                lmb_pressed: lmb_n > 0,
                rmb_pressed: rmb_n > 0,
                mmb_pressed: sample.grabbed && state.mmb_pressed_latch,
                drop_item: state.drop_item_latch,
                drop_stack: state.drop_stack_latch,
                extra_lmb_clicks: lmb_n.saturating_sub(1),
                extra_rmb_clicks: rmb_n.saturating_sub(1),
            }
        } else {
            TickActions::default()
        };
        state.lmb_click_count = 0;
        state.rmb_click_count = 0;
        state.mmb_pressed_latch = false;
        state.drop_item_latch = false;
        state.drop_stack_latch = false;
        let tick_holding_rmb = !screen_open && sample.grabbed && sample.right_down;

        self.tick_20tps_with_actions(
            world,
            tick_phys_input,
            yaw_deg,
            pitch_deg,
            tick_mining_target,
            tick_holding_lmb,
            tick_holding_rmb,
            tick_fresh_lmb_click,
            tick_actions,
            tick_block_hit.as_ref(),
            tick_entity_hit.as_ref(),
        );
    }

    /// The window thread owns the session even when the GPU is behind.
    /// No new frame is built here. Preserve any camera correction for the next one.
    pub(crate) fn tick_during_render_wait(
        &mut self,
        world: &mut ClientWorld,
        state: &mut SessionInputState,
        elapsed: f32,
    ) {
        let Some(mut sample) = state.tick_sample else { return };
        self.elapsed_secs += f64::from(elapsed);
        self.tick_accum = 0.0;
        if let Some(position) = self.pump_packets(world) {
            state.deferred_camera = Some(position);
            sample.yaw = position.3;
            sample.pitch = position.4;
        }
        if !self.spawned || self.quit_requested || self.disconnect_reason.is_some() {
            state.tick_sample = None;
            return;
        }
        let eye = [self.physics.pos_x, self.physics.pos_y + f64::from(self.physics.eye_height()), self.physics.pos_z];
        self.audio.update_listener(eye, sample.yaw, sample.pitch);
        self.simulation_step(world, state, sample, self.any_screen_open(), eye);
    }


    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_with_app_state(
        &mut self,
        world: &mut ClientWorld,
        camera: &CameraState,
        input: &FrameInput,
        delta_secs: f32,
        fps: f32,
        state: &mut SessionInputState,
        live_keybinds: &LiveKeyBindings,
        invert_y_mouse: bool,
        force_unicode_font: bool,
        reduced_debug_info: bool,
        render_distance: u8,
        entity_shadows: bool,
    ) -> FrameExtras {
        let mut frame_extras = FrameExtras::default();
        self.update_with_app_state_into(
            world,
            camera,
            input,
            delta_secs,
            fps,
            state,
            live_keybinds,
            invert_y_mouse,
            force_unicode_font,
            reduced_debug_info,
            render_distance,
            entity_shadows,
            &mut frame_extras,
        );
        frame_extras
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_with_app_state_into(
        &mut self,
        world: &mut ClientWorld,
        camera: &CameraState,
        input: &FrameInput,
        delta_secs: f32,
        fps: f32,
        state: &mut SessionInputState,
        live_keybinds: &LiveKeyBindings,
        invert_y_mouse: bool,
        force_unicode_font: bool,
        reduced_debug_info: bool,
        render_distance: u8,
        entity_shadows: bool,
        frame_extras: &mut FrameExtras,
    ) {
        self.update_frame_into(
            world, camera, input, delta_secs, fps, state, live_keybinds, invert_y_mouse, force_unicode_font,
            reduced_debug_info, render_distance, entity_shadows, false, frame_extras,
        );
    }

    pub(crate) fn take_world_reset(&mut self) -> bool {
        std::mem::take(&mut self.world_reset_pending)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_frame_into(
        &mut self,
        world: &mut ClientWorld,
        camera: &CameraState,
        input: &FrameInput,
        delta_secs: f32,
        fps: f32,
        state: &mut SessionInputState,
        live_keybinds: &LiveKeyBindings,
        invert_y_mouse: bool,
        force_unicode_font: bool,
        reduced_debug_info: bool,
        render_distance: u8,
        entity_shadows: bool,
        behind_settings: bool,
        frame_extras: &mut FrameExtras,
    ) {
        let fps_cfg = state.overlay.store.profile().get(valkyria_ui::overlay_state::ModId::Fps);
        let mode = if state.overlay_enabled_for_app && self.spawned &&
            (fps_cfg.enabled || state.overlay.active_mod_settings == Some(valkyria_ui::overlay_state::ModId::Fps)) {
            fps_cfg.val(valkyria_ui::details::Field::FpsStats)
        } else { 0 };
        state.overlay_tel_scratch.fps_stats = state.frame_stats.sample(mode);
        // A server keeps simulating under Options. Only the settings UI may consume input.
        let neutral;
        let input = if behind_settings {
            neutral = FrameInput {
                display_width: input.display_width,
                display_height: input.display_height,
                camera_right: input.camera_right,
                camera_up: input.camera_up,
                yaw_rad: camera.yaw_rad,
                pitch_rad: camera.pitch_rad,
                ..Default::default()
            };
            &neutral
        } else {
            input
        };
        frame_extras.clear_for_reuse();
        let simulation_delta = input.simulation_delta_secs.unwrap_or(delta_secs);
        self.elapsed_secs += f64::from(simulation_delta);

        // Only the renderer knows when readback, encoding and the write have completed.
        while let Some(result) = state.poll_screenshot() {
            match result {
                Ok(saved_path) => {
                    let name = saved_path.file_name().and_then(|s| s.to_str()).unwrap_or("screenshot.png");
                    let abs_path = std::fs::canonicalize(&saved_path).unwrap_or_else(|_| saved_path.clone());
                    self.push_screenshot_success_chat(name, &abs_path.to_string_lossy());
                }
                Err(error) => {
                    let json = serde_json::json!({
                        "translate": "screenshot.failure",
                        "with": [error],
                    });
                    self.push_chat_json_vanilla(&json.to_string());
                }
            }
        }

        {
            use valkyria_ui::details::Field as F;
            let rt=&state.overlay;
            let chat=rt.store.profile().get(ModId::ChatTweaks);
            let names=rt.store.profile().get(ModId::Nametags);
            let tools=&mut self.extras.chat_tools;
            let still=rt.store.prefs.reduce_motion;
            tools.arrival_ms=if still {0}else{chat.val(F::ChatArrivalMs)};
            tools.scroll_ms=if still {0}else{chat.val(F::ChatScrollMs)};
            tools.heads=chat.val(F::ChatHeads);
            tools.own_tag=names.val(F::ShowOwnTag)!=0;
            tools.ping=names.val(F::TagPing)!=0;
        }
        let t_pump = Instant::now();
        let teleport = self.pump_packets(world).or(state.deferred_camera.take());
        let perf_pump_ns = t_pump.elapsed().as_nanos().min(u32::MAX as u128) as u32;
        let t_phys = Instant::now();
        let screen_open_before = !self.spawned || self.any_screen_open();

        if input.f1_pressed && !screen_open_before {
            self.ui_toggles.toggle_hide_gui();
        }

        let resolution = ScaledResolution::new(
            input.display_width.max(1),
            input.display_height.max(1),
            self.gui_scale_setting.into(),
            force_unicode_font,
        );

        let (f3_held, peek, pressed) = self.route_screen_input(
            world, input, state, resolution, delta_secs, live_keybinds,
        );

        // Terrain loading owns the pointer until the player spawns.
        let screen_open = behind_settings || !self.spawned || self.any_screen_open();
        state.shortcuts.tick(&state.overlay,input,pressed,
            state.overlay_enabled_for_app && !screen_open && !state.prev_screen_open && !self.dead_screen &&
            !self.sleeping && self.camera_entity_id.is_none_or(|id|id==self.self_entity_id) && teleport.is_none(),
            self.elapsed_secs,delta_secs,&self.connected_server_host);
        state.overlay.media.in_menu=screen_open;
        if state.overlay_enabled_for_app && !input.focus_lost && !behind_settings &&
            (!screen_open || self.is_pause_menu_open()) && !self.overlay_open &&
            !state.prev_screen_open && !self.dead_screen && state.overlay.is_mod_active(ModId::NowPlaying,&self.connected_server_host) {
            use valkyria_ui::overlay_ui::media::Command;
            let command=match pressed{
                Some(K::MediaPause)=>Some(Command::Toggle),Some(K::MediaPrev)=>Some(Command::Previous),
                Some(K::MediaNext)=>Some(Command::Next),Some(K::MediaHide)=>Some(Command::Mask),_=>None,
            };
            if let Some(command)=command{state.overlay.media.queue(command)}
        }
        if !self.is_pause_menu_open() || !self.extras.confirm {
            self.extras.confirm_until = 0.;
        }
        if state.overlay_enabled_for_app {
            self.tuning.sky.sync(&mut state.overlay, self.elapsed_secs);
            if let Some(upload) = self.tuning.sky.thumbnail.take() {
                self.pending_keyed_ui_icon_uploads.push(upload);
            }
        }

        // Require release before a click that closed a screen can reach the world.
        if state.prev_screen_open && !screen_open {
            state.suppress_mouse_until_release = true;
        }
        let mouse_suppressed = state.suppress_mouse_until_release;
        if state.suppress_mouse_until_release
            && !input.left_mouse_down
            && !input.right_mouse_down
            && !input.middle_mouse_down
            && !input.left_click_pressed
            && !input.right_click_pressed
            && !input.middle_click_pressed
        {
            state.suppress_mouse_until_release = false;
        }
        state.prev_screen_open = screen_open;

        let eff_lmb_down = input.left_mouse_down && !mouse_suppressed;
        let eff_lmb_pressed = input.left_click_pressed && !mouse_suppressed;
        let eff_rmb_down = input.right_mouse_down && !mouse_suppressed;
        let eff_rmb_pressed = input.right_click_pressed && !mouse_suppressed;
        let eff_mmb_pressed = input.middle_click_pressed && !mouse_suppressed;

        if matches!(self.screen, SessionScreen::Inventory) {
            self.refresh_2x2_crafting_preview();
        }

        if !screen_open {
            if input.cycle_camera_pressed {
                self.camera_fx.cycle_third_person();
                self.extras.perspective_changed_at = (!state.overlay.store.prefs.reduce_motion)
                    .then_some(self.elapsed_secs);
            }
            if self.gamemode != 3 {
                if input.drop_stack_pressed {
                    state.drop_stack_latch = true;
                } else if input.drop_item_pressed {
                    state.drop_item_latch = true;
                }
            }
            if self.gamemode == 3 {
                self.tick_spectator_hud_fade();
                if eff_mmb_pressed {
                    if self.spectator.hud.open {
                        // Exact vanilla `GuiSpectator.func_175261_b` (`GuiSpectator.java:146-156`):
                        // middle-click while open executes the currently highlighted slot.
                        let sel = self.spectator.hud.selected_slot;
                        self.activate_spectator_slot(sel);
                    } else {
                        self.open_spectator_root();
                    }
                }
                if let Some(slot) = input.hotbar_key {
                    if !self.spectator.hud.open {
                        self.open_spectator_root();
                    }
                    self.activate_spectator_slot(slot);
                }
                if !peek && input.scroll_delta != 0 {
                    if self.spectator.hud.open {
                        self.spectator.interact(self.elapsed_secs);
                        self.spectator.hud.scroll_slot(-input.scroll_delta);
                    } else {
                        // Exact vanilla `Minecraft.java:1401-1404`: mouse wheel adjusts spectator fly speed
                        // in `±0.005F` increments clamped to `[0.0, 0.2]`.
                        let step = if input.scroll_delta < 0 { -0.005_f32 } else { 0.005_f32 };
                        self.capabilities.fly_speed =
                            (self.capabilities.fly_speed + step).clamp(0.0, 0.2);
                        self.physics.fly_speed = self.capabilities.fly_speed;
                    }
                }
            } else {
                if let Some(slot) = input.hotbar_key {
                    self.select_hotbar(slot);
                }
                if !peek && input.scroll_delta != 0 {
                    let zoom=state.overlay.store.profile().get(ModId::Zoom);
                    if state.overlay_enabled_for_app && zoom.enabled && zoom.val(valkyria_ui::details::Field::Wheel)!=0 && state.shortcuts.zooming {
                        let amount=zoom.zoom.factor+state.overlay.studio.zoom_delta+0.5*input.scroll_delta as f32;
                        state.overlay.studio.zoom_delta=amount.clamp(2.,8.)-zoom.zoom.factor;
                    } else { self.scroll_hotbar(input.scroll_delta); }
                }
            }
        }

        self.is_blocking_sword = !screen_open && self.usable_items.is_blocking();
        self.last_render_distance = render_distance;

        // Tick with the authoritative teleport angles, before applying local camera effects.
        let (raw_yaw_deg, raw_pitch_deg) = if let Some((_, _, _, tyaw, tpitch)) = teleport {
            (tyaw, tpitch)
        } else {
            camera_to_mc_yaw_pitch(input.yaw_rad, input.pitch_rad)
        };

        // Native PvP Overlay gameplay mechanics: CPS, Toggle Sprint, Smooth Zoom, & Freelook
        let mut freelook_release_restore: Option<(f32, f32)> = None;
        let (yaw_deg, pitch_deg) = if state.overlay_enabled_for_app && !screen_open {
            if input.mouse_grabbed {
                // A render frame can contain several press edges. Observe the input,
                // never consume or replay the gameplay queue.
                state.overlay.record_frame_clicks(
                    if eff_lmb_pressed { input.left_click_count.max(1) } else { 0 },
                    if eff_rmb_pressed { input.right_click_count.max(1) } else { 0 },
                    self.elapsed_secs,
                );
            }
            if state
                .overlay
                .is_mod_active(ModId::ToggleSprint, &self.connected_server_host)
                && pressed==Some(K::ToggleSprint)
            {
                state.overlay.sprint_toggled = !state.overlay.sprint_toggled;
            }
            let zoom_held = state.shortcuts.zooming;
            let _ = state.overlay.update_zoom(zoom_held, delta_secs);

            let fl_held = state.shortcuts.orbit || (state.overlay.blocked_reason(ModId::Freelook,&self.connected_server_host).is_some() && state.overlay.held(K::Freelook,&input.held_key_names));
            let fl_enabled = state.overlay.store.profile().get(ModId::Freelook).enabled;
            let fl_blocked = state
                .overlay
                .blocked_reason(ModId::Freelook, &self.connected_server_host);
            if fl_held && fl_enabled && fl_blocked.is_none() && teleport.is_none() {
                if !state.overlay.freelook_active {
                    state.overlay.freelook_active = true;
                    state.freelook_anchor_yaw = raw_yaw_deg;
                    state.freelook_anchor_pitch = raw_pitch_deg;
                    state.overlay.freelook_yaw_deg = raw_yaw_deg;
                    state.overlay.freelook_pitch_deg = raw_pitch_deg;
                    state.freelook_prev_yaw = raw_yaw_deg;
                    state.freelook_prev_pitch = raw_pitch_deg;
                } else {
                    let mut dy = raw_yaw_deg - state.freelook_prev_yaw;
                    while dy > 180.0 {
                        dy -= 360.0;
                    }
                    while dy < -180.0 {
                        dy += 360.0;
                    }
                    let dp = raw_pitch_deg - state.freelook_prev_pitch;
                    state.overlay.freelook_yaw_deg += dy;
                    state.overlay.freelook_pitch_deg =
                        (state.overlay.freelook_pitch_deg + dp).clamp(-89.9, 89.9);
                    state.freelook_prev_yaw = raw_yaw_deg;
                    state.freelook_prev_pitch = raw_pitch_deg;
                }
                (state.freelook_anchor_yaw, state.freelook_anchor_pitch)
            } else {
                if fl_held && fl_enabled && let Some(host) = fl_blocked {
                    if !state.freelook_blocked_toast_sent {
                        state.freelook_blocked_toast_sent = true;
                        state
                            .overlay
                            .push_toast(format!("Freelook is blocked on {host}"), self.elapsed_secs);
                    }
                } else if !fl_held {
                    state.freelook_blocked_toast_sent = false;
                }
                if state.overlay.freelook_active {
                    state.overlay.freelook_active = false;
                    freelook_release_restore =
                        Some((state.freelook_anchor_yaw, state.freelook_anchor_pitch));
                }
                (raw_yaw_deg, raw_pitch_deg)
            }
        } else {
            if state.overlay_enabled_for_app {
                let _ = state.overlay.update_zoom(false, delta_secs);
                if state.overlay.freelook_active {
                    state.overlay.freelook_active = false;
                    freelook_release_restore =
                        Some((state.freelook_anchor_yaw, state.freelook_anchor_pitch));
                }
            }
            (raw_yaw_deg, raw_pitch_deg)
        };

        let cur_eye = if let Some((tx, ty, tz, _, _)) = teleport {
            [tx, ty, tz]
        } else if self.spawned {
            let eye_h = if self.physics.sneaking { 1.54 } else { 1.62 };
            [
                self.physics.pos_x,
                self.physics.pos_y + eye_h,
                self.physics.pos_z,
            ]
        } else {
            camera.pos
        };
        // The listener must be current when a tick emits positional sounds.
        let will_run_tick = self.tick_accum + simulation_delta >= 0.05;
        if will_run_tick {
            self.audio.update_listener(cur_eye, yaw_deg, pitch_deg);
        }

        // MovementInputFromOptions samples held keys at the tick. Mouse actions queue clicks.
        let suppress_back_move = state.f3_consumed_keys.contains(&"KeyS")
            || (f3_held && input.is_key_held("KeyS"));
        let suppress_left_move = state.f3_consumed_keys.contains(&"KeyA")
            || (f3_held && input.is_key_held("KeyA"));
        let suppress_right_move = state.f3_consumed_keys.contains(&"KeyD")
            || (f3_held && input.is_key_held("KeyD"));

        if !screen_open {
            if eff_lmb_pressed && input.mouse_grabbed {
                state.lmb_click_count = state.lmb_click_count.saturating_add(input.left_click_count.max(1)).min(16);
            }
            if eff_rmb_pressed && input.mouse_grabbed {
                state.rmb_click_count = state.rmb_click_count.saturating_add(input.right_click_count.max(1)).min(16);
            }
            if eff_mmb_pressed && input.mouse_grabbed {
                state.mmb_pressed_latch = true;
            }
        } else {
            // Exact vanilla `Minecraft.java:1443` (`displayGuiScreen`): `leftClickCounter = 10000` while screen open
            self.left_click_counter = 10_000;
            state.lmb_click_count = 0;
            state.rmb_click_count = 0;
            state.mmb_pressed_latch = false;
            state.drop_item_latch = false;
            state.drop_stack_latch = false;
        }

        let sample = TickSample {
            movement: PlayerInput {
                forward: input.forward,
                backward: input.back && !suppress_back_move,
                left: input.left && !suppress_left_move,
                right: input.right && !suppress_right_move,
                jump: input.jump,
                sneak: input.sneak,
                sprint: input.sprint,
                using_item: false,
            },
            yaw: yaw_deg,
            pitch: pitch_deg,
            grabbed: input.mouse_grabbed,
            left_down: eff_lmb_down,
            right_down: eff_rmb_down,
        };
        state.tick_sample = (!screen_open && input.mouse_grabbed).then_some(sample);
        self.tick_accum += simulation_delta;
        let mut ticks_run = 0;
        while self.tick_accum >= 0.05 && ticks_run < 5 {
            self.tick_accum -= 0.05;
            ticks_run += 1;
            self.simulation_step(world, state, sample, screen_open, camera.pos);
        }

        let partial_ticks = (self.tick_accum / 0.05).clamp(0.0, 1.0);

        let (active_eye, camera_override) = if let Some((tx, ty, tz, tyaw, tpitch)) = teleport {
            ([tx, ty, tz], Some(([tx, ty, tz], Some((tyaw, tpitch)))))
        } else if self.spawned {
            let eye_h = f64::from(self.physics.eye_height());
            let sp = self.self_interpolated_render_pos(partial_ticks);
            let eye = [sp[0], sp[1] + eye_h, sp[2]];
            (eye, Some((eye, freelook_release_restore)))
        } else {
            (camera.pos, None)
        };

        let (block_hit, entity_hit) = self.raycast_target(world, active_eye, yaw_deg, pitch_deg);

        if !will_run_tick || active_eye != cur_eye {
            self.audio.update_listener(active_eye, yaw_deg, pitch_deg);
        }
        self.vanilla_particles.set_viewer_pos(Some([
            active_eye[0] as f32,
            active_eye[1] as f32,
            active_eye[2] as f32,
        ]));

        // Attach camera to `S43` `camera_entity_id` when spectating another entity!
        let (mut cam_base_eye, cam_base_yaw, cam_base_pitch, attached_other_entity) =
            if let Some(cam_eid) = self.camera_entity_id
                && cam_eid != self.self_entity_id
                && let Some(ent) = self.entities.get(cam_eid)
            {
                let ep = ent.interpolated_pos(partial_ticks);
                let ent_eye = [ep[0], ep[1] + f64::from(ent.eye_height()), ep[2]];
                (
                    ent_eye,
                    ent.interpolated_head_yaw(partial_ticks),
                    ent.interpolated_pitch(partial_ticks),
                    true,
                )
            } else {
                (active_eye, yaw_deg, pitch_deg, false)
            };

        let reduce = state.overlay.store.prefs.reduce_motion;
        let smooth_view = !reduce && self.spawned && teleport.is_none() && !attached_other_entity && !self.sleeping;
        let height = f64::from(self.physics.eye_height());
        let shown = self.extras.eye_height.unwrap_or(height);
        let offset = if smooth_view && (shown-height).abs() < 0.3 {
            (shown-height) * (-f64::from(delta_secs) * 32.).exp()
        } else { 0. };
        let offset = if offset.abs() < 0.0001 { 0. } else { offset };
        self.extras.eye_height = Some(height + offset);
        cam_base_eye[1] += offset;

        // Exact vanilla `Minecraft.java:854-856`: suffocating inside an opaque block forces 1st-person view!
        let active_eye_suffocate_uv = if self.spawned {
            self.first_person_suffocate_uv(world, active_eye)
        } else {
            None
        };
        if active_eye_suffocate_uv.is_some() {
            self.camera_fx.third_person_mode = 0;
        }
        // This temporary render pose is restored after building the frame.
        // The F5 setting and movement/aim packet angles stay independent.
        let saved_perspective = self.camera_fx.third_person_mode;
        let quick = state.shortcuts.perspective.filter(|_|active_eye_suffocate_uv.is_none() && !attached_other_entity);
        if let Some(mode)=quick {self.camera_fx.third_person_mode=mode;}
        let freelook_cam = state.overlay_enabled_for_app && state.overlay.freelook_active;
        let is_third_person = self.camera_fx.third_person_mode != 0 || freelook_cam;
        if !is_third_person || freelook_cam { self.tuning.last_distance = None; }
        let render_camera_override = if !attached_other_entity && self.sleeping && self.spawned {
            let sp = self.self_interpolated_render_pos(partial_ticks);
            Some(self.sleeping_camera_pose(world, sp))
        } else if freelook_cam {
            let (cam_p, cam_yaw, cam_pitch) = orient_camera_third_person_world(
                world,
                cam_base_eye,
                state.overlay.freelook_yaw_deg,
                state.overlay.freelook_pitch_deg,
                1,
            );
            Some((cam_p, cam_yaw, cam_pitch))
        } else if is_third_person {
            let (mut cam_p, cam_yaw, cam_pitch) = self.tuning.third_person(
                world, cam_base_eye, cam_base_yaw, cam_base_pitch, self.camera_fx.third_person_mode, delta_secs,
                quick.map(|_|state.shortcuts.distance),state.shortcuts.mirror,
            );
            if quick.is_none() && !state.overlay.store.prefs.reduce_motion {
                // Ease out over the last 8% of the collision-tested ray. Never rotate aim
                // or fly the camera through the player when switching to front view.
                let amount = self.perspective_residual() * 0.08;
                for i in 0..3 {
                    cam_p[i] += (cam_base_eye[i] - cam_p[i]) * amount;
                }
            }
            Some((cam_p, cam_yaw, cam_pitch))
        } else if attached_other_entity || offset != 0. {
            Some((cam_base_eye, cam_base_yaw, cam_base_pitch))
        } else {
            None
        };

        let render_cam_pos = render_camera_override
            .map(|(p, _, _)| p)
            .unwrap_or(cam_base_eye);
        // Clamp horizon fog far-plane to the actual streamed server view distance so setting
        // `renderDistance:32` on an RD-16 singleplayer or RD-10/12 full-world server still fades
        // distant chunks smoothly into sky mist instead of cutting sharply against the sky!
        let fog_distance_chunks: u8 = {
            let mut distance_chunks = render_distance.max(2);
            if self.is_singleplayer {
                distance_chunks = distance_chunks.min(valkyria_server::MAX_SERVER_VIEW_DISTANCE as u8);
            } else {
                let loaded_chunks = world.chunks.len();
                if loaded_chunks >= 225 {
                    let camera_chunk_x = (render_cam_pos[0].floor() as i32) >> 4;
                    let camera_chunk_z = (render_cam_pos[2].floor() as i32) >> 4;
                    if self.fog_radius_cache.0 != camera_chunk_x
                        || self.fog_radius_cache.1 != camera_chunk_z
                        || self.fog_radius_cache.2 != loaded_chunks
                    {
                        let mut max_chunk_radius = 0i32;
                        for chunk_pos in world.chunks.keys() {
                            let radius = (chunk_pos.x - camera_chunk_x).abs().max((chunk_pos.z - camera_chunk_z).abs());
                            if radius > max_chunk_radius {
                                max_chunk_radius = radius;
                            }
                        }
                        self.fog_radius_cache =
                            (camera_chunk_x, camera_chunk_z, loaded_chunks, max_chunk_radius.clamp(8, 32) as u8);
                    }
                    distance_chunks = distance_chunks.min(self.fog_radius_cache.3);
                }
            }
            distance_chunks.max(2)
        };
        let (in_water, in_lava) = self.eye_fluid_state(world, render_cam_pos);
        let sky = self.current_sky_for_view(
            world,
            render_cam_pos,
            cam_base_yaw,
            cam_base_pitch,
            fog_distance_chunks,
            partial_ticks,
        );
        // Apply exact vanilla `EntityRenderer.updateFogColor` (`EntityRenderer.java:1495-1591`):
        // underground/cave `fogColor2..fogColor1` multiplier applies to ALL media & dimensions
        // BEFORE Void-Y darkening, Blindness fade, Boss darkening, and Night Vision brightening!
        let cave_fog_mult = self.interpolated_cave_fog_multiplier(partial_ticks);
        let blindness_ticks = self
            .potions
            .get(15)
            .map(|e| e.duration_ticks)
            .unwrap_or(0);
        let nv_ticks = self
            .potions
            .get(16)
            .map(|e| e.duration_ticks)
            .unwrap_or(0);
        let nv_bright =
            valkyria_render::glint_and_fb_capture::night_vision_brightness(nv_ticks, partial_ticks);
        let boss_darken_sky = self.interpolated_boss_darken_sky(partial_ticks);
        let fog = valkyria_render::camera_fx::compute_fog_189_vanilla_full(
            in_water,
            in_lava,
            blindness_ticks,
            self.dimension as i8,
            if in_water { self.respiration_level() } else { 0 },
            self.potions.has_effect(13),
            nv_bright,
            boss_darken_sky,
            cave_fog_mult,
            render_cam_pos[1],
            sky.fog_rgb,
            (fog_distance_chunks as f32) * 16.0,
            self.level_type.eq_ignore_ascii_case("flat"),
        );
        let fog_override = Some((fog.color, fog.start, fog.end));
        let fog_density = fog.density;
        let mut fx = self.camera_fx;
        if let Some((amount, keep_bow)) = self.extras.fov {
            let bow = if keep_bow && self.usable_items.active_action()
                == valkyria_physics::projectiles_and_items::ItemUseAction::Bow {
                (self.usable_items.ticks_used() as f32 / 20.).clamp(0., 1.)
            } else { 0. };
            let fixed = 1. - bow * bow * 0.15;
            for v in [&mut fx.fov_modifier_hand, &mut fx.fov_modifier_hand_prev] {
                *v = fixed + (*v - fixed) * amount;
            }
        }
        // Smooth only the short sprint transition. Bow, zoom and water stay responsive.
        let sprint = self.physics.sprinting;
        let target = fx.fov_modifier_hand_prev + (fx.fov_modifier_hand - fx.fov_modifier_hand_prev) * partial_ticks;
        let (was, previous, until) = self.extras.sprint_fov.unwrap_or((sprint, target, 0.));
        let until = if was != sprint { self.elapsed_secs + 0.22 } else { until };
        let eased = if smooth_view && self.elapsed_secs < until && self.usable_items.remaining_ticks() <= 0 {
            target + (previous - target) * (-delta_secs * 36.).exp()
        } else { target };
        self.extras.sprint_fov = Some((sprint, eased, until));
        fx.fov_modifier_hand_prev = eased;
        fx.fov_modifier_hand = eased;
        let base_eff_fov = fx.effective_fov(quick.and(state.shortcuts.fov).unwrap_or(self.base_fov_deg), in_water, partial_ticks);
        let zoom_div = if state.overlay_enabled_for_app {
            state.overlay.zoom_current.max(1.0)
        } else {
            1.0
        };
        let fov_override_deg = Some((base_eff_fov / zoom_div).clamp(10.,140.));
        // Enable `view_fx_matrix` (view bobbing + hurt roll + nausea wobble) for world rendering,
        // and `hand_fx_matrix` (hurt roll + view bobbing ONLY, no nausea wobble: `EntityRenderer.java:651-662`)
        // for the Pass 5a first-person hand/item!
        let view_fx_matrix = Some(self.camera_fx.view_fx_matrix(partial_ticks));
        let hand = self.camera_fx.hand_fx_matrix(partial_ticks);
        let hand_fx_matrix = Some(self.tuning.hand.map_or(hand, |model| hand * model));

        let include_self_entity = is_third_person || self.sleeping || attached_other_entity;
        self.extras.remote_outfits.sync(&self.badges,&self.entities,self.elapsed_secs,
            state.overlay.store.prefs.reduce_motion,self.extras.cape_wave>0.,&mut self.pending_keyed_skin_uploads);
        self.extras.worn.sync(state.overlay.wardrobe.equipped(),include_self_entity && self.spawned,
            self.elapsed_secs,state.overlay.store.prefs.reduce_motion,self.extras.cape_wave>0.,&mut self.pending_keyed_skin_uploads);
        let (cull_yaw, cull_pitch) = render_camera_override
            .map(|(_, cy, cp)| (cy, cp))
            .unwrap_or((cam_base_yaw, cam_base_pitch));
        let cull_aspect =
            (input.display_width.max(1) as f32) / (input.display_height.max(1) as f32);
        let entity_frustum = crate::session::EntityCullFrustum::from_mc_camera(
            render_cam_pos,
            cull_yaw,
            cull_pitch,
            fov_override_deg.unwrap_or(self.base_fov_deg),
            cull_aspect,
        );
        let perf_phys_ns = t_phys.elapsed().as_nanos().min(u32::MAX as u128) as u32;
        let t_ents = Instant::now();
        frame_extras.partial_ticks = partial_ticks;
        frame_extras.gpu_entity_boxes.clear();
        frame_extras.gpu_entity_glint_boxes.clear();
        frame_extras.gpu_entity_translucent_boxes.clear();
        frame_extras.gpu_entity_skin_keys.clear();
        frame_extras.gpu_dropped_block_uvs.clear();
        frame_extras.gpu_dropped_blocks.clear();
        frame_extras.gpu_dropped_block_glint.clear();
        frame_extras.gpu_extruded_mesh_snapshot = None;
        frame_extras.gpu_extruded_draws.clear();
        frame_extras.gpu_extruded_instances.clear();
        let model_origin=super::model_space::origin(render_cam_pos,self.shaders_active);
        frame_extras.entity_origin=model_origin;
        let keep_retained=model_origin==[0.;3];
        frame_extras.retained_lit_entities=None;
        frame_extras.retained_entity_boxes=None;
        let mut gpu_box_out = crate::session::GpuEntityBoxOut {
            opaque: &mut frame_extras.gpu_entity_boxes,
            glint_armor: &mut frame_extras.gpu_entity_glint_boxes,
            translucent: &mut frame_extras.gpu_entity_translucent_boxes,
            skin_keys: &mut frame_extras.gpu_entity_skin_keys,
            dropped_block_uvs: &mut frame_extras.gpu_dropped_block_uvs,
            dropped_blocks: &mut frame_extras.gpu_dropped_blocks,
            dropped_block_glint: &mut frame_extras.gpu_dropped_block_glint,
            extruded_mesh_snapshot: &mut frame_extras.gpu_extruded_mesh_snapshot,
            extruded_draws: &mut frame_extras.gpu_extruded_draws,
            extruded_instances: &mut frame_extras.gpu_extruded_instances,
            retained_lit_entities: keep_retained.then_some(&mut frame_extras.retained_lit_entities),
            retained_entity_boxes: keep_retained.then_some(&mut frame_extras.retained_entity_boxes),
        };
        // Both renderers accept instanced boxes and extruded items.
        let gpu_box_arg = Some(&mut gpu_box_out);
        self.build_lit_entity_batches_into(
            world,
            partial_ticks,
            include_self_entity,
            yaw_deg,
            pitch_deg,
            input.camera_right,
            input.camera_up,
            Some(&entity_frustum),
            gpu_box_arg,
            &mut frame_extras.lit_entity_batches,
            Some(&mut frame_extras.recycled_entity_bufs),
            model_origin,
        );
        let before_fx=frame_extras.lit_entity_batches.len();
        self.draw_finishers(&mut frame_extras.lit_entity_batches);
        if !keep_retained {
            super::model_space::translate_batches(&mut frame_extras.lit_entity_batches[before_fx..],model_origin);
        }
        let perf_ents_ns = t_ents.elapsed().as_nanos().min(u32::MAX as u128) as u32;
        let t_fp_part = Instant::now();
        let hide_gui = behind_settings || self.ui_toggles.hide_gui;
        let hide_fp_hand = is_third_person || hide_gui || self.gamemode == 3 || self.sleeping;
        let first_person_glint = !hide_fp_hand && self.held_item_has_glint();
        let (first_person_texture, first_person_extra_texture) = if hide_fp_hand {
            frame_extras.first_person_verts.clear();
            frame_extras.first_person_indices.clear();
            frame_extras.first_person_extra_batches.clear();
            (None, None)
        } else {
            self.build_first_person_pass_into(
                partial_ticks,
                yaw_deg,
                pitch_deg,
                &mut frame_extras.first_person_verts,
                &mut frame_extras.first_person_indices,
                &mut frame_extras.first_person_extra_batches,
            )
        };
        // Exact vanilla `EntityRenderer.java:665-668`: Pass 5 3D First-Person Overlays (fire,
        // underwater, suffocation) render in 1st-person when awake & non-spectator — NOT hidden by F1!
        let show_fp_overlays = !behind_settings && !is_third_person && !self.sleeping && self.gamemode != 3;
        let first_person_fire = show_fp_overlays && self.is_local_burning();
        let first_person_underwater = show_fp_overlays && in_water;
        let first_person_suffocate_uv = if show_fp_overlays {
            if self.spawned && render_cam_pos == active_eye {
                active_eye_suffocate_uv
            } else {
                self.first_person_suffocate_uv(world, render_cam_pos)
            }
        } else {
            None
        };
        let first_person_cam_yaw_pitch = [cam_base_yaw, cam_base_pitch];
        let first_person_brightness = self.player_eye_light_brightness(world, render_cam_pos);
        let first_person_fov_deg = Some(self.camera_fx.hand_fov(in_water, partial_ticks));

        frame_extras.gpu_particles = self.build_gpu_particles_cached(
            world,
            input.camera_right,
            input.camera_up,
            partial_ticks,
        );
        let perf_fp_part_ns = t_fp_part.elapsed().as_nanos().min(u32::MAX as u128) as u32;
        let t_sky_sh = Instant::now();
        self.build_textured_sky_and_shadows_into(
            world,
            [
                render_cam_pos[0] as f32,
                render_cam_pos[1] as f32,
                render_cam_pos[2] as f32,
            ],
            &sky,
            partial_ticks,
            is_third_person,
            entity_shadows,
            render_distance,
            Some(&entity_frustum),
            frame_extras,
        );
        let perf_sky_sh_ns = t_sky_sh.elapsed().as_nanos().min(u32::MAX as u128) as u32;
        let t_hud_ov = Instant::now();
        let selected_block = if screen_open {
            None
        } else {
            block_hit
                .as_ref()
                .map(|b| b.pos)
                .filter(|&p| self.should_draw_block_outline(world, p))
        };
        let selected_block_bounds =
            selected_block.and_then(|p| self.selection_bounds(world, p));
        let mut pre_hud_batches = if hide_gui {
            None
        } else {
            self.build_pre_hud_batches_with_eye_brightness(
                resolution,
                first_person_brightness,
                partial_ticks,
            )
        };
        let effective_reduced_debug = self.server_reduced_debug || reduced_debug_info;
        if !hide_gui && self.spawned && !screen_open && self.f3_debug_open && !effective_reduced_debug {
            let batches = pre_hud_batches.get_or_insert_with(ScreenDrawBatches::new);
            let mut axis_solid = valkyria_ui::quad::UiDrawList::with_capacity(6);
            valkyria_ui::vanilla_hud::push_f3_debug_crosshair(
                &mut axis_solid,
                resolution,
                cam_base_yaw,
                cam_base_pitch,
            );
            batches.push(valkyria_ui::screens::ScreenTexture::Solid, axis_solid);
        }
        let still=state.overlay.store.prefs.reduce_motion;
        self.extras.reduce_motion=still;
        let held=!screen_open && input.tab_down;
        let tab=self.extras.tab_motion.unwrap_or(0.);
        let next=if hide_gui || screen_open || still {f32::from(held)}
            else if held {(tab+delta_secs/0.145).min(1.)}
            else {(tab-delta_secs/0.095).max(0.)};
        self.extras.tab_motion=Some(next);
        let show_tab=held || next>0.;
        let (overlay_batches, overlay_cached) = if hide_gui {
            (None, None)
        } else if self.f3_debug_open {
            let ob_cached = self.build_overlay_batches_cached(
                resolution,
                show_tab,
                in_water,
                partial_ticks,
            );
            let (f3_ver, f3_arc) = self.build_f3_overlay_cached(
                world,
                resolution,
                fps,
                yaw_deg,
                pitch_deg,
                block_hit.as_ref(),
                reduced_debug_info,
            );
            if let Some((ob_ver, existing_arc)) = ob_cached {
                let m_key = (ob_ver, f3_ver);
                let mut cache = self.caches.f3_overlay.borrow_mut();
                if cache.merged_key != Some(m_key) || cache.merged_version == 0 {
                    let mut merged = (*existing_arc).clone();
                    merge_cached_batches(&mut merged, &f3_arc);
                    cache.merged_key = Some(m_key);
                    cache.merged_version = cache.merged_version.wrapping_add(1).max(1);
                    cache.merged_batches = Arc::new(merged);
                }
                (
                    None,
                    Some((
                        cache.merged_version | (0b11u64 << 62),
                        Arc::clone(&cache.merged_batches),
                    )),
                )
            } else if f3_ver != 0 {
                // Reserve bit 63 to distinguish F3 revisions from other retained overlays.
                (None, Some((f3_ver | (1u64 << 63), f3_arc)))
            } else {
                (None, None)
            }
        } else {
            (
                None,
                self.build_overlay_batches_cached(
                    resolution,
                    show_tab,
                    in_water,
                    partial_ticks,
                ),
            )
        };
        let t_tags = Instant::now();
        let reuse_tag_anchors = frame_extras
            .gpu_nametags
            .take()
            .map(|g| g.anchors)
            .unwrap_or_default();
        let mut gpu_nametags = if !hide_gui {
            self.build_gpu_nametag_frame_with_reuse(
                world,
                resolution,
                render_cam_pos,
                entity_hit,
                partial_ticks,
                reuse_tag_anchors,
                model_origin,
            )
        } else {
            None
        };
        if let Some(frame) = gpu_nametags.as_mut() && frame.anchors.len() > 1 {
            let cache = self.caches.gpu_nametags.get_mut();
            let view = super::render_world_fx::tag_overlap::View {
                eye: super::model_space::local(render_cam_pos, model_origin),
                angles: [cull_yaw, cull_pitch],
                target: entity_hit,
            };
            cache.overlap.apply(&self.entities, &cache.slots, frame.mesh_version, view, &mut frame.anchors);
        }
        let perf_tags_ns = t_tags.elapsed().as_nanos().min(u32::MAX as u128) as u32;
        let (mut screen_batches, mut screen_batches_cached, mut post_doll_batches) = if behind_settings {
            self.extras.last_tooltip_screen_ver = None;
            (None, None, None)
        } else if !self.spawned {
            self.extras.last_tooltip_screen_ver = None;
            let store = &state.overlay.store;
            let modern = store.prefs.menu_style == valkyria_ui::overlay_state::MenuStyle::Modern;
            let loading = valkyria_ui::options_view::with_menu_style(modern,state.menu_font(),|| {
                valkyria_ui::world_and_server_screens::terrain_transition(resolution,
                    store.accent_rgba(1.),self.elapsed_secs,store.prefs.reduce_motion)
            });
            (Some(loading), None, None)
        } else if self.extras.chat_tools.search.is_some() && matches!(self.screen,SessionScreen::ChatInput) {
            (Some(self.search_panel(resolution)),None,None)
        } else if self.is_pause_menu_open() {
            self.extras.tooltip = Default::default();
            self.extras.last_tooltip_screen_ver = None;
            let modern = state.overlay.store.prefs.menu_style == valkyria_ui::overlay_state::MenuStyle::Modern;
            valkyria_ui::options_view::with_menu_style(modern, state.menu_font(), || {
                self.build_screen_batches_cached_with_post_doll(resolution, input.mouse_x_px, input.mouse_y_px)
            })
        } else if self.extras.scroll && screen_open {
            if input.scroll_delta != 0 && self.extras.tooltip.active {
                self.extras.tooltip_scroll_rev = self.extras.tooltip_scroll_rev.wrapping_add(1);
            }
            let (batches, scroll) = valkyria_ui::screens::with_tooltip_scroll(
                self.extras.tooltip,
                input.scroll_delta.saturating_mul(self.extras.tooltip_step),
                || self.build_screen_batches_cached_with_post_doll(resolution, input.mouse_x_px, input.mouse_y_px),
            );
            let cached_ver = batches.1.as_ref().map(|(v, _)| *v);
            if cached_ver.is_none() || cached_ver != self.extras.last_tooltip_screen_ver {
                self.extras.tooltip = scroll;
                self.extras.last_tooltip_screen_ver = cached_ver;
            }
            batches
        } else {
            self.extras.tooltip = Default::default();
            self.extras.last_tooltip_screen_ver = None;
            self.build_screen_batches_cached_with_post_doll(resolution, input.mouse_x_px, input.mouse_y_px)
        };
        // Apply after tooltip cache bookkeeping so the wheel keeps its real version.
        self.animate_inventory_open(&mut screen_batches_cached, screen_batches.as_mut());
        if !behind_settings && self.extras.confirm_until > self.elapsed_secs {
            let scale = resolution.scale_factor as f32;
            let text = if self.is_singleplayer { "Click again to save and quit" } else { "Click again to disconnect" };
            let width = valkyria_ui::quad::measure_unicode_text(scale, text);
            valkyria_ui::screens::push_screen_text(post_doll_batches.get_or_insert_with(Default::default),
                (resolution.display_width as f32 - width) * 0.5, resolution.display_height as f32 - 18. * scale,
                scale, text, [1., 0.74, 0.35, 1.], true);
        }

        if !behind_settings && state.overlay_enabled_for_app && self.is_pause_menu_open() && !self.has_modal_screen()
            && self.extras.confirm_until<=self.elapsed_secs
            && let Some(card)=valkyria_ui::overlay_ui::media::pause(&state.overlay,resolution,[input.mouse_x_px,input.mouse_y_px],state.modern_font.as_deref()){
            post_doll_batches.get_or_insert_with(Default::default).batches.extend(card.batches);
        }

        frame_extras.overlay_cached = overlay_cached;
        frame_extras.screen_batches = screen_batches;
        frame_extras.screen_batches_cached = screen_batches_cached;
        frame_extras.post_doll_batches = post_doll_batches;
        if !behind_settings && state.overlay_enabled_for_app && self.spawned && (!hide_gui || self.overlay_open) {
            let view = overlay::OverlayView {
                resolution, fps, delta_secs, yaw_deg, screen_open, effective_reduced_debug,
                mouse_down: [eff_lmb_down, eff_rmb_down],
            };
            self.compose_overlay(world, state, input, view, frame_extras);
        }
        let debug_line_verts = self.build_debug_hitbox_lines(
            partial_ticks,
            include_self_entity,
            yaw_deg,
            pitch_deg,
        );
        let (world_border_verts, world_border_indices) =
            self.build_world_border_geometry(render_cam_pos, render_distance);

        let preview = if state.overlay_enabled_for_app && (!screen_open ||
            state.overlay.mode == valkyria_ui::overlay_state::OverlayMode::HudEditor)
            && state.overlay.store.profile().get(ModId::PlayerPreview).enabled {
            state.overlay.hud_rects.iter().find(|r| r.0 == ModId::PlayerPreview)
                .map(|&(_, x, y, w, h)| [x, y, w, h])
        } else { None };
        let paper_doll_shared = if hide_gui || !self.spawned {
            None
        } else if preview.is_some() {
            self.build_player_preview(resolution, 0., 0., preview)
        } else {
            self.build_paper_doll(resolution, input.mouse_x_px, input.mouse_y_px)
        };

        frame_extras.camera_override = camera_override;
        frame_extras.render_camera_override = render_camera_override;
        frame_extras.fov_override_deg = fov_override_deg;
        frame_extras.view_fx_matrix = view_fx_matrix;
        frame_extras.hand_fx_matrix = hand_fx_matrix;
        frame_extras.fog_override = fog_override;
        frame_extras.fog_density = fog_density;
        frame_extras.selected_block = if hide_gui { None } else { selected_block };
        frame_extras.selected_block_bounds = if hide_gui { None } else { selected_block_bounds };
        self.visuals.draw_selection(frame_extras, block_hit.as_ref().map(|hit| hit.face.normal()));
        frame_extras.glint_style = self.visuals.glint;
        frame_extras.fire_height = self.extras.fire;
        let blur_view = [cull_yaw, cull_pitch];
        let blur_fov = fov_override_deg.unwrap_or(self.base_fov_deg);
        let blur_paused = screen_open || self.overlay_open || self.shaders_active || !self.spawned;
        frame_extras.motion_retention = self.extras.history(
            blur_paused, render_cam_pos, self.camera_fx.third_person_mode as i32, delta_secs,
        );
        frame_extras.world_blur = if self.shaders_active { 0 } else {
            self.extras.blur(screen_open || self.overlay_open, blur_view, delta_secs,
                resolution.display_height, blur_fov)
        };
        // Keep a light blur with the menu dimmer. Respect GUI Blur's own strength when enabled.
        if self.overlay_open && !self.shaders_active && frame_extras.world_blur == 0
            && state.overlay.mode == valkyria_ui::overlay_state::OverlayMode::Menu
            && state.overlay.menu_prefs().blur_menu_backdrop()
            && !state.overlay.store.profile().get(ModId::GuiBlur).enabled
        {
            frame_extras.world_blur = valkyria_render::post_process::menu_filter(
                state.overlay.menu_prefs(), resolution.display_width, resolution.display_height);
        }
        frame_extras.hud_blurs.clear();
        frame_extras.grade_extra=0;
        if !self.shaders_active {
            frame_extras.world_blur |= self.tuning.grade;
            frame_extras.grade_extra=self.tuning.grade_extra;
            if state.overlay_enabled_for_app && !hide_gui && !screen_open && !self.overlay_open {
                let profile=state.overlay.store.profile();
                for &(id,x,y,w,h) in &state.overlay.hud_rects {
                    let radius=profile.get(id).val(valkyria_ui::details::Field::Blur);
                    if radius>0 {
                        frame_extras.hud_blurs.push([x as u32,y as u32,w.ceil() as u32,h.ceil() as u32,radius as u32]);
                    }
                }
            }
        }
        frame_extras.gpu_nametags = gpu_nametags;
        frame_extras.vsync = None;
        frame_extras.gui_scale = Some(self.gui_scale_setting);
        frame_extras.first_person_texture = first_person_texture;
        // The lowering item can differ from the selected slot for several frames.
        frame_extras.first_person_translucent = first_person_texture.is_some()
            && translucent_hand_item(self.first_person_rendered_item());
        frame_extras.first_person_extra_texture = first_person_extra_texture;
        frame_extras.first_person_glint = first_person_glint;
        frame_extras.first_person_fire = first_person_fire;
        frame_extras.first_person_underwater = first_person_underwater;
        frame_extras.first_person_suffocate_uv = first_person_suffocate_uv;
        frame_extras.first_person_cam_yaw_pitch = first_person_cam_yaw_pitch;
        frame_extras.first_person_brightness = first_person_brightness;
        frame_extras.first_person_fov_deg = first_person_fov_deg;
        frame_extras.block_cracks = self.active_block_cracks();
        frame_extras.sky = Some(sky);
        frame_extras.shader_state = if self.shaders_active {
            let rain_now = self.visual_rain(partial_ticks);
            let wet_rate = if rain_now > self.shader_wetness {
                delta_secs * 0.05
            } else {
                delta_secs * 0.015
            };
            self.shader_wetness += (rain_now - self.shader_wetness) * wet_rate.clamp(0.0, 1.0);
            let (cam_yaw_rad, cam_pitch_rad) =
                valkyria_render::mc_yaw_pitch_to_camera(cull_yaw, cull_pitch);
            let eff_fov = fov_override_deg.unwrap_or(self.base_fov_deg);
            let far_plane = (fog.end * 1.5).max(512.0);
            let world_time = self.visual_time().rem_euclid(24_000) as i32;
            let world_day = (self.time_of_day.max(0) / 24_000) as i32;
            let moon_phase = world_day.rem_euclid(8);
            // OptiFine `sunAngle`: 0.0 = sunrise, 0.25 = noon, 0.5 = sunset, 0.75 = midnight
            // Vanilla `celestial_angle`: 0.0 = noon, 0.25 = sunset, 0.5 = midnight, 0.75 = sunrise
            let sun_angle = (sky.celestial_angle + 0.25).rem_euclid(1.0);
            let block_x = render_cam_pos[0].floor() as i32;
            let block_y = (render_cam_pos[1].floor() as i32).clamp(0, 255);
            let block_z = render_cam_pos[2].floor() as i32;
            let (bl_raw, sl_raw) = world.get_light_from_neighbors(block_x, block_y, block_z);
            let eye_block = i32::from(bl_raw) * 16;
            let eye_sky = i32::from(sl_raw) * 16;
            let (held_item_id, held_block_light) = self.held_item_shader_info();
            let is_eye_in_water = if in_water {
                1
            } else if in_lava {
                2
            } else {
                0
            };
            Some(valkyria_render::shaderpack::vk_pipeline::ShaderFrameState {
                menu_moon: None,
                camera_pos: [
                    render_cam_pos[0] as f32,
                    render_cam_pos[1] as f32,
                    render_cam_pos[2] as f32,
                ],
                camera_yaw_rad: cam_yaw_rad,
                camera_pitch_rad: cam_pitch_rad,
                view_fx: view_fx_matrix.unwrap_or(glam::Mat4::IDENTITY),
                fov_deg: eff_fov,
                near: 0.05,
                far: far_plane,
                world_time,
                world_day,
                moon_phase,
                frame_time: delta_secs.clamp(1.0 / 2000.0, 0.25),
                frame_time_counter: self.shader_time_counter,
                sun_angle,
                rain_strength: rain_now,
                wetness: self.shader_wetness,
                sky_color: sky.sky_rgb,
                fog_color: fog.color,
                fog_start: fog.start,
                fog_end: fog.end,
                fog_density,
                eye_brightness: [eye_block, eye_sky],
                held_item_id,
                held_block_light,
                is_eye_in_water,
                night_vision: nv_bright,
                blindness: if blindness_ticks > 0 { 1.0 } else { 0.0 },
                screen_brightness: self.gamma_setting,
                hide_gui: i32::from(hide_gui),
                atlas_size: [
                    self.block_atlas.width as f32,
                    self.block_atlas.height as f32,
                ],
                partial_ticks,
            })
        } else {
            None
        };
        if let Some(start) = self.extras.world_entered {
            let t = ((self.elapsed_secs - start) / 0.20).clamp(0.,1.) as f32;
            if t >= 1. || reduce || !self.spawned {
                self.extras.world_entered = None;
            } else if !hide_gui {
                pre_hud_batches.get_or_insert_with(ScreenDrawBatches::new)
                    .batch_mut(valkyria_ui::ScreenTexture::Solid).push_rect(0.,0.,
                        resolution.display_width as f32, resolution.display_height as f32,
                        [0.,0.,0.,0.38*(1.-t).powi(2)]);
            }
        }
        frame_extras.pre_hud_batches = pre_hud_batches;
        frame_extras.hud = None;
        if state.overlay_enabled_for_app {
            self.tuning.update_slot(state.overlay.store.profile().get(ModId::Hotbar),
                self.inventory.selected_hotbar, self.elapsed_secs, if still {1.} else {delta_secs});
        }
        frame_extras.hud_cached = if hide_gui || !self.spawned {
            None
        } else {
            Some(self.build_vanilla_hud_state_cached(
                resolution,
                Some(world),
                partial_ticks,
                self.f3_debug_open,
                reduced_debug_info,
                entity_hit,
                block_hit.as_ref().map(|b| b.pos),
            ))
        };
        frame_extras.perf_cpu = Some(valkyria_render::LiveCpuPerfSample {
            pump_ns: perf_pump_ns,
            phys_ns: perf_phys_ns,
            ents_ns: perf_ents_ns,
            fp_part_ns: perf_fp_part_ns,
            sky_sh_ns: perf_sky_sh_ns,
            tags_ns: perf_tags_ns,
            hud_ov_ns: t_hud_ov
                .elapsed()
                .as_nanos()
                .saturating_sub(perf_tags_ns as u128)
                .min(u32::MAX as u128) as u32,
            total_ents: self.entities.len() as u32,
            total_tes: self.tile_entities.len() as u32,
        });
        frame_extras.overlay_batches = overlay_batches;
        frame_extras.screen_open = screen_open;
        if !debug_line_verts.is_empty() {
            frame_extras.debug_line_verts = debug_line_verts;
        }
        if !self.pending_block_atlas_updates.is_empty() {
            frame_extras.atlas_tile_updates
                .extend(self.pending_block_atlas_updates.drain(..));
        }
        if !self.pending_item_atlas_updates.is_empty() {
            frame_extras.item_atlas_tile_updates
                .extend(self.pending_item_atlas_updates.drain(..));
        }
        if !world_border_verts.is_empty() {
            frame_extras.world_border_verts = world_border_verts;
            frame_extras.world_border_indices = world_border_indices;
        }
        frame_extras.mouse_sensitivity = None;
        frame_extras.invert_y_mouse = invert_y_mouse;
        frame_extras.paper_doll = None;
        frame_extras.paper_doll_skin = None;
        frame_extras.paper_doll_shared = paper_doll_shared;
        frame_extras.gui_3d_book = if hide_gui || !self.spawned {
            None
        } else {
            self.build_gui_enchanting_book(resolution, partial_ticks)
        };
        frame_extras.smooth_camera = false;
        if input.f2_pressed {
            if input.ctrl_down && matches!(self.screen,SessionScreen::ChatInput) {
                if let Some(rect)=self.chat_crop(resolution) {
                    state.request_screenshot(frame_extras);
                    frame_extras.screenshot_crop=Some(rect);
                }
            } else { state.request_screenshot(frame_extras); }
        }
        frame_extras.filled_map_rgba = self.pending_filled_map_rgba.take();
        frame_extras.banner_rgba = self.pending_banner_rgba.take();
        frame_extras.custom_skin_rgba = self.pending_custom_skin_rgba.take();
        frame_extras.custom_cape_rgba = self.pending_custom_cape_rgba.take();
        if !self.pending_keyed_skin_uploads.is_empty() {
            frame_extras.keyed_skin_uploads
                .extend(self.pending_keyed_skin_uploads.drain(..));
        }
        if !self.pending_keyed_cape_uploads.is_empty() {
            frame_extras.keyed_cape_uploads
                .extend(self.pending_keyed_cape_uploads.drain(..));
        }
        if !self.pending_keyed_banner_uploads.is_empty() {
            frame_extras.keyed_banner_uploads
                .extend(self.pending_keyed_banner_uploads.drain(..));
        }
        if !self.pending_keyed_map_uploads.is_empty() {
            frame_extras.keyed_map_uploads
                .extend(self.pending_keyed_map_uploads.drain(..));
        }
        frame_extras.head_tile_uploads.append(&mut self.extras.heads.pending);
        if !self.pending_keyed_ui_icon_uploads.is_empty() {
            frame_extras.keyed_ui_icon_uploads
                .extend(self.pending_keyed_ui_icon_uploads.drain(..));
        }
        frame_extras.first_person_map_id = self
            .first_person_rendered_item()
            .filter(|st| st.item_id == 358)
            .map(|st| i32::from(st.damage));
        frame_extras.spectator_vision = self.spectator_vision_mode();
        frame_extras.set_clipboard = self.pending_set_clipboard.take();
        frame_extras.reload_resource_packs = None;
        frame_extras.keybind_overrides = None;
        frame_extras.world_changed = self.take_world_reset();
        frame_extras.reload_all_chunks = input.f3_a_pressed;
        frame_extras.toggle_fullscreen = input.f11_pressed;
        frame_extras.quit_requested = self.quit_requested;
        self.camera_fx.third_person_mode = saved_perspective;
    }
}

impl LiveController for GameSession {
    fn update(
        &mut self,
        world: &mut ClientWorld,
        camera: &CameraState,
        input: &FrameInput,
        delta_secs: f32,
        fps: f32,
    ) -> FrameExtras {
        let mut frame_extras = FrameExtras::default();
        self.update_into(world, camera, input, delta_secs, fps, &mut frame_extras);
        frame_extras
    }

    fn update_into(
        &mut self,
        world: &mut ClientWorld,
        camera: &CameraState,
        input: &FrameInput,
        delta_secs: f32,
        fps: f32,
        frame_extras: &mut FrameExtras,
    ) {
        let mut temp_state = SessionInputState::default();
        let default_kb = LiveKeyBindings::default();
        self.update_with_app_state_into(
            world,
            camera,
            input,
            delta_secs,
            fps,
            &mut temp_state,
            &default_kb,
            false,
            false,
            false,
            8,
            true,
            frame_extras,
        );
    }

    fn account_name(&self) -> Option<&str> {
        Some(&self.username)
    }

    fn perf_context(&self) -> String {
        let mode = if self.capabilities.is_flying {
            "CREATIVE-FLY"
        } else {
            "WALK 1.8.9"
        };
        let cam_tag = match self.camera_fx.third_person_mode {
            1 => "F5:3rd-Back",
            2 => "F5:3rd-Front",
            _ => "F5:1st",
        };
        format!(
            "{}:{} ({}) | {} | {} | E=Inv T=Chat Tab=List Q=Drop | chunks:{} ents:{}",
            self.host,
            self.port,
            self.username,
            mode,
            cam_tag,
            self.chunks_received,
            self.entities.len()
        )
    }
}

#[cfg(test)]
mod instrument_tests {
    use super::hud_cache::compute_overlay_hud_cache_key;
    use super::*;
    use valkyria_ui::{
        details::Field,
        overlay_state::{ModConfig, OverlayRuntime, OverlayTelemetry},
    };
    #[test]
    fn night_filter_and_fade_are_rate_independent() {
        let mut cfg = ModConfig::default_for(ModId::Fullbright);
        cfg.set(Field::NightOnly, 1);
        assert_eq!(fullbright_step(0., &cfg, true, 0, 6000, 0.1, false), 0.);
        assert_eq!(fullbright_step(0., &cfg, true, -1, 18000, 0.1, false), 0.);
        assert_eq!(fullbright_step(0., &cfg, true, 0, 18000, 0.1, false), 1.);
        cfg.set(Field::LightFade, 1000);
        let mut at = 0.;
        for _ in 0..30 {
            at = fullbright_step(at, &cfg, true, 0, 18000, 1. / 60., false);
        }
        assert!((at - 0.5).abs() < 0.0001);
        assert_eq!(fullbright_step(at, &cfg, false, 0, 18000, 0.1, true), 0.);
        assert_eq!(fullbright_step(at, &cfg, true, 0, 18000, 0.1, true), 1.);
    }

    #[test]
    fn new_huds_update_cached_meshes_only_for_relevant_changes() {
        let mut rt = OverlayRuntime::default();
        for id in ModId::ALL {
            rt.store.profile_mut().get_mut(id).enabled = false;
        }
        let key = |r: &OverlayRuntime, t: &OverlayTelemetry| {
            compute_overlay_hud_cache_key(r, t, ScaledResolution::new(1366, 768, 0, false), 0, 0)
        };
        for id in ModId::ALL.into_iter().filter(|id| id.is_readout()) {
            let a = OverlayTelemetry::default();
            let mut b = a.clone();
            match id {
                ModId::Speed => b.readings.horizontal = 4.5,
                ModId::Biome => b.readings.biome = Some(4),
                ModId::FrameTime => b.readings.frame_revision = 1,
                ModId::WorldClock => b.readings.time = 8000,
                ModId::SessionTime => b.elapsed_secs = 99.,
                ModId::Direction => b.yaw_deg = 70.,
                ModId::HealthHud => b.readings.health = 15.,
                ModId::Saturation => b.readings.saturation = 6.,
                _ => unreachable!(),
            }
            assert_eq!(key(&rt, &a), key(&rt, &b), "{id:?}");
            rt.store.profile_mut().get_mut(id).enabled = true;
            assert_ne!(key(&rt, &a), key(&rt, &b), "{id:?}");
            rt.store.profile_mut().get_mut(id).enabled = false;
        }
    }
}
