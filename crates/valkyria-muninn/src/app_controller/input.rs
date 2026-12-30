//! Input ownership and reset boundaries between sessions.

use valkyria_ui::ScreenDrawBatches;
use valkyria_ui::modern_font::ModernFontAtlas;
use valkyria_ui::overlay_state::{OverlayRuntime, OverlayTelemetry};
use valkyria_ui::overlay_ui::OverlayUiState;
use std::path::PathBuf;
use std::sync::Arc;

/// Only held state survives a render wait. Click and drop latches stay
/// in SessionInputState and are consumed exactly once by the next tick.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TickSample {
    pub movement: valkyria_physics::PlayerInput,
    pub yaw: f32,
    pub pitch: f32,
    pub grabbed: bool,
    pub left_down: bool,
    pub right_down: bool,
}

/// Input chords, button latches and overlay state retained between frames.
#[derive(Debug, Default)]
pub(crate) struct SessionInputState {
    pub(crate) tick_sample: Option<TickSample>,
    pub(crate) deferred_camera: Option<(f64, f64, f64, f32, f32)>,
    pub(crate) local_capes: crate::local_capes::Picker,
    pub(crate) shortcuts: super::shortcuts::Shortcuts,
    pub(crate) media: super::media::Media,
    pub(crate) pending_modifier: Option<String>,
    pub(crate) prev_screen_open: bool,
    pub(crate) suppress_mouse_until_release: bool,
    pub(crate) f3_was_held: bool,
    pub(crate) f3_chord_used: bool,
    pub(crate) f3_consumed_keys: Vec<&'static str>,
    pub(crate) f3_render_distance_delta: i8,
    pub(crate) f3_toggle_pause_on_lost_focus: bool,
    pub(crate) f3_reload_sounds: bool,
    pub(crate) f3_reload_resources: bool,
    pub(crate) f3_reload_shaders: bool,
    pub(crate) lmb_click_count: u8,
    pub(crate) rmb_click_count: u8,
    pub(crate) mmb_pressed_latch: bool,
    pub(crate) drop_item_latch: bool,
    pub(crate) drop_stack_latch: bool,
    pub(crate) pending_screenshots: std::collections::VecDeque<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
    // Overlay runtime and cached HUD state.
    pub(crate) overlay_enabled_for_app: bool,
    pub(crate) overlay_path: PathBuf,
    pub(crate) overlay: OverlayRuntime,
    pub(crate) overlay_ui: OverlayUiState,
    pub(crate) avatar_preview: crate::session::AvatarPreview,
    pub(crate) world_preview: crate::session::WorldPreview,
    pub(crate) reticle: crate::session::Reticle,
    pub(crate) picture: crate::session::Picture,
    pub(crate) title_sky: crate::session::Panorama,
    pub(crate) modern_font: Option<Arc<ModernFontAtlas>>,
    pub(crate) overlay_hud_cache_key: u64,
    pub(crate) overlay_hud_cache_ver: u64,
    pub(crate) overlay_hud_cached: Option<Arc<ScreenDrawBatches>>,
    pub(crate) overlay_merged_key: Option<(u64, u64)>,
    pub(crate) overlay_merged_ver: u64,
    pub(crate) overlay_merged_batches: Option<Arc<ScreenDrawBatches>>,
    pub(crate) cached_wall_clock_secs: f64,
    pub(crate) cached_wall_clock_hms: (u8, u8, u8),
    pub(crate) overlay_tel_scratch: OverlayTelemetry,
    pub(crate) gameplay_hud: valkyria_ui::overlay_ui::GameplayHud,
    pub(crate) frame_stats: super::frame_stats::FrameStats,
    // Title previews never borrow gameplay inventory or server data. Keep their
    // resolved icons across frames, until the active resource pack changes.
    pub(crate) title_overlay_tel: Option<Box<OverlayTelemetry>>,
    pub(crate) freelook_anchor_yaw: f32,
    pub(crate) freelook_anchor_pitch: f32,
    pub(crate) freelook_prev_yaw: f32,
    pub(crate) freelook_prev_pitch: f32,
    pub(crate) freelook_blocked_toast_sent: bool,
}

impl SessionInputState {
    pub(crate) fn request_screenshot(&mut self, frame: &mut valkyria_render::FrameExtras) {
        let (reply, result) = std::sync::mpsc::channel();
        frame.take_screenshot = true;
        frame.copy_screenshot = true;
        frame.screenshot_reply = Some(reply);
        self.pending_screenshots.push_back(result);
    }

    /// The render worker can take several game frames to encode and save a PNG.
    pub(crate) fn poll_screenshot(&mut self) -> Option<Result<PathBuf, String>> {
        use std::sync::mpsc::TryRecvError;
        let result = match self.pending_screenshots.front()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("The renderer could not capture this frame.".into()),
        };
        self.pending_screenshots.pop_front();
        Some(result)
    }

    pub(crate) fn menu_font(&self) -> Option<Arc<ModernFontAtlas>> {
        let prefs = &self.overlay.store.prefs;
        if prefs.menu_style == valkyria_ui::overlay_state::MenuStyle::Modern && !prefs.minecraft_text {
            self.modern_font.clone()
        } else {
            None
        }
    }

    /// Title screen and in-game overlays use the same bindings and hit targets.
    pub(crate) fn menu_input(
        &mut self,
        input: &valkyria_render::FrameInput,
        typed_chars: &[char],
        now: f64,
        server: &str,
    ) -> Option<String> {
        use valkyria_ui::overlay_ui::{OverlayInput, handle_overlay_input};
        let mut binding;
        let mut key=input.last_pressed_key_name.as_deref();
        if self.overlay.capturing_keybind.is_some() {
            if input.focus_lost {
                self.pending_modifier=None;
                self.overlay.capturing_keybind=None;
                return None;
            }
            if let Some(raw)=key {
                if valkyria_ui::overlay_state::modifier(raw).is_some(){
                    self.pending_modifier=Some(raw.to_owned());
                    key=None;
                }else if raw!="Delete" {
                    self.pending_modifier=None;
                    binding=valkyria_ui::overlay_state::input_chord(raw,&input.held_key_names);
                    key=Some(&binding);
                }
            }
            if key.is_none() && self.pending_modifier.as_deref().is_some_and(|k|!input.is_key_held(k)){
                binding=self.pending_modifier.take().unwrap();
                key=Some(&binding);
            }
        }else{self.pending_modifier=None}
        let ov_inp = OverlayInput {
            display_width: input.display_width,
            display_height: input.display_height,
            mouse_x: input.mouse_x_px,
            mouse_y: input.mouse_y_px,
            left_pressed: input.left_click_pressed,
            left_down: input.left_mouse_down,
            left_released: input.left_click_released,
            right_pressed: input.right_click_pressed,
            scroll_delta: input.scroll_delta,
            shift_down: input.shift_down,
            ctrl_down: input.ctrl_down,
            escape_pressed: input.escape_pressed,
            backspace_pressed: input.backspace_pressed,
            enter_pressed: input.enter_pressed,
            last_pressed_key: key,
            typed_chars: typed_chars,
            paste_text: input.paste_text.as_deref(),
            now_secs: now,
        };
        let out = handle_overlay_input(&mut self.overlay, &self.overlay_ui, &ov_inp, server);
        #[cfg(windows)]
        if let Some(value) = out.ram_limit {
            use valkyria_launcher::ram::Limit;
            if let Some(editor) = &mut self.overlay.ram {
                let result = Limit::parse(&value).and_then(|limit| {
                    let old = Limit::parse(&editor.current)?;
                    limit.apply_to_game()?;
                    if let Err(e) = limit.save(&crate::paths().valk) {
                        old.apply_to_game()?;
                        return Err(e);
                    }
                    Ok(limit.input())
                });
                let message = match result {
                    Ok(value) => {
                        let label = if value.is_empty() { "Auto".to_owned() } else { format!("{value} GB") };
                        editor.applied(value);
                        format!("Game RAM limit · {label}")
                    }
                    Err(error) => {
                        log::warn!("Could not apply game RAM limit: {error}");
                        editor.error = Some("Check the RAM limit".into());
                        error
                    }
                };
                self.overlay.push_toast(message, now);
            }
        }
        out.copy_to_clipboard
    }

    pub(crate) fn reset_on_session_start(&mut self) {
        self.tick_sample = None;
        self.deferred_camera = None;
        self.shortcuts = Default::default();
        self.pending_modifier = None;
        self.frame_stats = Default::default();
        self.overlay_tel_scratch.fps_stats = [None;2];
        self.overlay_tel_scratch.sidebar_link = None;
        self.overlay_tel_scratch.sidebar = None;
        self.overlay_tel_scratch.sidebar_rect = None;
        self.overlay_tel_scratch.sidebar_key = None;
        self.prev_screen_open = false;
        self.suppress_mouse_until_release = false;
        self.f3_was_held = false;
        self.f3_chord_used = false;
        self.f3_consumed_keys.clear();
        self.f3_render_distance_delta = 0;
        self.f3_toggle_pause_on_lost_focus = false;
        self.f3_reload_sounds = false;
        self.f3_reload_resources = false;
        self.f3_reload_shaders = false;
        self.lmb_click_count = 0;
        self.rmb_click_count = 0;
        self.mmb_pressed_latch = false;
        self.drop_item_latch = false;
        self.drop_stack_latch = false;
        self.pending_screenshots.clear();
        self.overlay.close();
        self.title_overlay_tel = None;
        self.overlay.sprint_toggled = false;
        self.overlay.zoom_current = 1.0;
        self.overlay.freelook_active = false;
        self.freelook_blocked_toast_sent = false;
        self.overlay_hud_cache_key = 0;
        self.gameplay_hud = Default::default();
        self.overlay_merged_key = None;
    }

    pub(crate) fn arm_click_through_suppression(&mut self) {
        self.suppress_mouse_until_release = true;
    }
}
