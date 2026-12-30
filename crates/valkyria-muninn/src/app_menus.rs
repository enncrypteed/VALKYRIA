//! Screen dispatch for the title menu, world selection, server browser and settings.
//! Each handler owns its input, transitions and drawing. The title alone renders a world.

mod connection;
mod controls;
mod events;
mod input;
mod keycodes;
mod options;
mod resources;
pub(crate) mod servers;
mod video;
mod world_options;
mod worlds;

pub(crate) use input::apply_gui_text_field_input;
#[cfg(test)]
pub(crate) use input::{compute_slot_scrollbar_thumb, scrollbar_drag_scroll_offset};
pub(crate) use keycodes::lwjgl_keycode_to_winit_code;
#[cfg(test)]
pub(crate) use keycodes::{lwjgl_name_to_winit_code, winit_code_to_lwjgl_name};
#[cfg(test)]
pub(crate) use servers::multiplayer_row_icon_play_hit;
pub(crate) use worlds::{existing_save_folder_names, serialize_customize_world_json, serialize_flat_world_preset};

use crate::app_controller::{AppMode, AppController};
use valkyria_render::{FrameExtras, FrameInput};
use valkyria_ui::ScaledResolution;
use valkyria_ui::menus::MainMenuAction;
use valkyria_ui::resource_pack_and_lang_screens::LanguageScreenState;
use valkyria_world::ClientWorld;
use std::path::Path;

/// Opens a directory in the OS file manager (creating it first if missing).
fn open_folder_in_os(dir: &Path) {
    if let Err(e) = std::fs::create_dir_all(dir) {
        log::warn!("Failed to create folder {:?}: {}", dir, e);
        return;
    }
    let abs = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    #[cfg(target_os = "windows")]
    {
        // Strip extended-length `\\?\` prefix so Windows Explorer accepts the path cleanly.
        let s = abs.to_string_lossy();
        let cleaned = s.strip_prefix(r"\\?\").unwrap_or(&s);
        let _ = std::process::Command::new("explorer").arg(cleaned).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(&abs).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&abs).spawn();
    }
}

impl AppController {
    pub(crate) fn update_menu_mode_into(
        &mut self,
        world: &mut ClientWorld,
        input: &FrameInput,
        res: ScaledResolution,
        pending_clipboard: &mut Option<String>,
    ) -> FrameExtras {
        let batches = match self.mode {
            AppMode::InGame(_) => unreachable!("in-game input is handled by the active session"),
            AppMode::MainMenu => return self.update_main_menu(world, input, res, pending_clipboard),
            AppMode::SelectWorld(..) => self.update_select_world(world, input, res),
            AppMode::ConfirmDeleteWorld { .. } => self.update_confirm_delete_world(input, res),
            AppMode::CreateWorld(..) => self.update_create_world(world, input, res, pending_clipboard),
            AppMode::RenameWorld { .. } => self.update_rename_world(input, res, pending_clipboard),
            AppMode::CreateFlatWorld { .. } => self.update_create_flat_world(input, res, pending_clipboard),
            AppMode::CustomizeWorld { .. } => self.update_customize_world(input, res),
            AppMode::DirectConnect(..) => self.update_direct_connect(world, input, res, pending_clipboard),
            AppMode::Connecting { .. } => self.update_connecting(input, res),
            AppMode::Disconnected { .. } => self.update_disconnected(input, res),
            AppMode::Multiplayer => self.update_multiplayer(world, input, res),
            AppMode::ConfirmDeleteServer { .. } => self.update_confirm_delete_server(input, res),
            AppMode::AddServer { .. } => self.update_add_server(input, res, pending_clipboard),
            AppMode::ShareToLan { .. } => self.update_share_to_lan(input, res),
            AppMode::SkinCustomization { .. } => self.update_skin_customization(input, res),
            AppMode::ChatOptions { .. } => self.update_chat_options(input, res),
            AppMode::Options { .. } => self.update_options(input, res),
            AppMode::VideoSettings { .. } => self.update_video_settings(input, res),
            AppMode::Shaders { .. } => self.update_shaders(input, res),
            AppMode::ShaderOptions { .. } => self.update_shader_options(input, res),
            AppMode::Controls { .. } => self.update_controls(input, res, pending_clipboard),
            AppMode::Sounds { .. } => self.update_sounds(input, res, pending_clipboard),
            AppMode::ResourcePacks { .. } => self.update_resource_packs(input, res, pending_clipboard),
            AppMode::Language { .. } => self.update_language(input, res),
        };
        FrameExtras {
            screen_open: true,
            screen_batches: Some(batches),
            ..FrameExtras::default()
        }
    }

    fn title_mods(&mut self, world: &mut ClientWorld, input: &FrameInput, res: ScaledResolution) -> FrameExtras {
        use valkyria_ui::overlay_state::OverlayMode;
        let overlay=&self.session_input.overlay;
        let progress=overlay.wardrobe.approach(self.elapsed_secs,overlay.store.prefs.reduce_motion);
        self.night_menu.approach=progress.unwrap_or(0.);
        let mut frame = self.night_frame(world, res, input, false);
        self.night_menu.approach=0.;
        let state = &mut self.session_input;
        let prefs = state.overlay.menu_prefs();
        if let Some(t) = progress && prefs.glass_menu && !self.shaders.enabled() {
            frame.hud_blurs = valkyria_ui::overlay_ui::wardrobe::fitting_glass_regions(
                res.display_width, res.display_height, t,
            );
            frame.world_blur = valkyria_render::post_process::gui_blur(0, 0);
        } else if progress.is_none() && prefs.blur_menu_backdrop() && state.overlay.mode == OverlayMode::Menu && !self.shaders.enabled() {
            frame.world_blur = valkyria_render::post_process::menu_filter(prefs,res.display_width,res.display_height);
        }
        let telemetry = state.title_overlay_tel.get_or_insert_with(Default::default).as_mut();
        telemetry.elapsed_secs = self.elapsed_secs;
        telemetry.username.clone_from(&self.username);
        telemetry.key_w = input.forward;
        telemetry.key_a = input.left;
        telemetry.key_s = input.back;
        telemetry.key_d = input.right;
        telemetry.key_space = input.jump;
        telemetry.key_lmb = input.left_mouse_down;
        telemetry.key_rmb = input.right_mouse_down;
        telemetry.zoom_held = state.overlay.held(valkyria_ui::overlay_state::KeybindSlot::Zoom,&input.held_key_names);
        telemetry.profile_skin = Some(crate::night_menu::PROFILE_ICON);
        telemetry.avatar = Default::default();
        if let Some(req)=valkyria_ui::overlay_ui::avatar_request(&mut state.overlay,self.elapsed_secs){
            let (skin,slim,cape)=self.night_menu.preview_player();
            if let Some(upload)=state.avatar_preview.frame(req,skin,slim,cape,&mut telemetry.avatar){
                frame.keyed_ui_icon_uploads.push(upload);
            }
        }
        state.world_preview.prepare(&mut state.overlay,telemetry,&self.block_atlas,&self.item_atlas);
        let item_icon = |id| {
            crate::item_icons::to_slot_item(&valkyria_nbt::ItemStack::new(id, 1, 0),
                &self.block_atlas, &self.item_atlas, Some(&self.block_icon_atlas))
        };
        state.overlay_ui.populate_title_items(
            &state.overlay, telemetry, [input.mouse_x_px, input.mouse_y_px], item_icon,
        );
        let font = state.modern_font.as_deref();
        if let Some(cached) = valkyria_ui::overlay_ui::build_retained_catalog(
            &mut state.overlay, &mut state.overlay_ui, telemetry, res,
            [input.mouse_x_px, input.mouse_y_px], font,
        ) {
            frame.screen_batches = None;
            frame.screen_batches_cached = Some(cached);
        } else {
            frame.screen_batches = Some(valkyria_ui::overlay_ui::build_overlay_full_batches(
                &mut state.overlay, &mut state.overlay_ui, telemetry, res,
                input.mouse_x_px, input.mouse_y_px, font,
            ));
        }
        frame
    }

    fn update_main_menu(
        &mut self,
        world: &mut ClientWorld,
        input: &FrameInput,
        res: ScaledResolution,
        pending_clipboard: &mut Option<String>,
    ) -> FrameExtras {
        let state = &mut self.session_input;
        let clicked = self.night_menu.title_click(res, input, state.overlay.is_open());
        if state.overlay.is_open() {
            if state.overlay.capturing_keybind.is_none() && state.overlay.bind_conflict.is_none() && input.last_pressed_key_name.as_deref().and_then(|key|state.overlay.action_for(key,&input.held_key_names))==Some(valkyria_ui::overlay_state::KeybindSlot::OpenMenu) {
                state.overlay.exit_title_overlay(self.elapsed_secs);
            } else if let Some(text) = state.menu_input(input, &input.typed_chars, self.elapsed_secs, "") {
                *pending_clipboard = Some(text);
            }
            if input.left_click_pressed && state.overlay_ui.tap_at(input.mouse_x_px,input.mouse_y_px) {
                self.menu_audio.play_overlay_tap(state.overlay.store.prefs.interface_sound);
            }
            if state.overlay.finish_fitting_exit(self.elapsed_secs) {
                self.night_menu.returned_at=Some(self.elapsed_secs);
            }
            let open = state.overlay.is_open();
            state.overlay.maybe_flush_save(&state.overlay_path, self.elapsed_secs, !open);
            if open {
                return self.title_mods(world, input, res);
            }
            // Consume the closing click before it reaches the scene or the title buttons.
            let mut released = input.clone();
            released.left_click_pressed = false;
            return self.night_title(world, res, &released);
        }
        if self.night_menu.panel_open() {
            return self.night_title(world, res, input);
        }
        if input.ctrl_down && input.last_pressed_key_name.as_deref() == Some("KeyK")
            && state.overlay.action_for("KeyK",&input.held_key_names).is_none() {
            valkyria_ui::overlay_ui::open_command_search(&mut state.overlay,self.elapsed_secs,
                [input.mouse_x_px,input.mouse_y_px]);
            return self.title_mods(world,input,res);
        }
        if input.left_click_pressed && self.night_menu.persona_at(input.mouse_x_px,input.mouse_y_px) {
            self.menu_audio.play_ui_click();
            state.overlay.opened_at=Some(self.elapsed_secs);
            state.overlay.active_mod_settings=None;
            state.overlay.page=valkyria_ui::overlay_state::OverlayPage::Wardrobe;
            state.overlay.open_menu();
            state.overlay.wardrobe.enter_scene(self.elapsed_secs);
            return self.title_mods(world,input,res);
        }
        let mut quit = false;
        if let Some(action) = clicked {
            self.menu_audio.play_ui_click();
            match action {
                MainMenuAction::Mods => {
                    state.overlay.opened_at = Some(self.elapsed_secs);
                    state.overlay.active_mod_settings = None;
                    state.overlay.page = valkyria_ui::overlay_state::OverlayPage::Mods;
                    state.overlay.open_menu();
                    return self.title_mods(world, input, res);
                }
                MainMenuAction::Singleplayer => {
                    self.open_select_world();
                }
                MainMenuAction::Multiplayer => {
                    self.multiplayer_scroll = 0;
                    self.mp_last_click_row = None;
                    self.mode = AppMode::Multiplayer;
                    self.refresh_server_pings();
                }
                MainMenuAction::Options => {
                    self.mode = AppMode::Options { return_session: None };
                }
                MainMenuAction::Language => {
                    self.mode = AppMode::Language {
                        state: LanguageScreenState::from_languages(
                            &self.available_languages,
                            &self.vanilla_options.lang,
                            self.vanilla_options.force_unicode_font,
                        ),
                        return_session: None,
                        return_to_main_menu: true,
                    };
                }
                MainMenuAction::Quit => {
                    self.shutdown_integrated_server();
                    quit = true;
                }
            }
        }
        let mut frame = self.night_title(world, res, input);
        frame.quit_requested = quit;
        frame
    }
}

// One target per list. Wheel input updates the target while all hit tests
// see the visible offset. Dragging, filtering or switching menus cancels it.
#[derive(Default)]
pub(crate) struct Wheel { target: f32, shown: f32, last: f64 }

impl Wheel {
    fn step(&mut self, at: &mut f32, now: f64, still: bool, input: &valkyria_render::FrameInput,
            scroll: impl FnOnce(f32) -> f32) {
        let dt = now - self.last;
        if still || input.left_mouse_down || input.left_click_pressed || dt > 0.15 || dt < 0.
            || (*at-self.shown).abs() > 0.51 {
            self.target = *at;
            self.shown = *at;
        }
        self.last = now;
        if input.scroll_delta != 0 { self.target = scroll(self.target); }
        let mix = if still {1.} else {1. - (-32. * dt.clamp(0.001,0.15) as f32).exp()};
        self.shown += (self.target-self.shown)*mix;
        if (self.target-self.shown).abs() < 0.1 { self.shown = self.target; }
        *at = self.shown;
    }
}

#[test]
fn wheel_accumulates_and_stops_for_clicks() {
    let mut wheel=Wheel::default();
    let mut at=0.;
    let mut input=valkyria_render::FrameInput {scroll_delta:-1,..Default::default()};
    wheel.step(&mut at,0.02,false,&input,|target|target+20.);
    assert!(at>0. && at<20.);
    wheel.step(&mut at,0.03,false,&input,|target|target+20.);
    assert_eq!(wheel.target,40.);
    input.scroll_delta=0;
    input.left_click_pressed=true;
    let hit=at;
    wheel.step(&mut at,0.04,false,&input,|_|0.);
    assert_eq!(at,hit);
    input.scroll_delta=-1;
    wheel.step(&mut at,0.05,true,&input,|_|50.);
    assert_eq!(at,50.);
}
