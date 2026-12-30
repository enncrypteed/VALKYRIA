//! Live overlay mode, input, server rules and transient effects.
use super::{KeybindSlot, ModCategory, ModId, OverlayStore, OverlayTelemetry};
use std::collections::VecDeque;
use std::path::Path;

/// Transient feedback. The icon is independent of the message wording.
#[derive(Clone, Debug)]
pub struct OverlayToast {
    pub message: String,
    pub until: f64,
    pub reset: bool,
    pub(crate) undo: Option<Box<ResetSnapshot>>,
}

#[derive(Clone, Debug)]
pub(crate) struct ResetSnapshot {
    id: ModId,
    profile: String,
    config: super::ModConfig,
    key: Option<String>,
}

impl OverlayToast {
    pub const DURATION: f64 = 1.8;
    const UNDO_DURATION: f64 = 5.;
    pub(crate) fn duration(&self) -> f64 {
        if self.undo.is_some() { Self::UNDO_DURATION } else { Self::DURATION }
    }
}

/// Interactive overlay display mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayMode {
    #[default]
    Closed,
    Menu,
    HudEditor,
}

/// Sidebar navigation pages in the Mod Menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayPage {
    #[default]
    Mods,
    Wardrobe,
    Radio,
    Profiles,
    Keybinds,
    Preferences,
}

/// Active magnetic snap guide line displayed during HUD editor dragging.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapGuide {
    pub vertical: bool,
    pub pos_px: f32,
}

/// Active HUD widget drag state.
#[derive(Clone, Copy, Debug)]
pub struct HudDragState {
    pub id: ModId,
    pub grab_off_x: f32,
    pub grab_off_y: f32,
}

/// Active slider drag target inside Mod Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderTarget {
    Fine(crate::details::Field),
    Adjust(crate::customization::Adjustment),
    Scale,
    BgOpacity,
    CrosshairSize,
    CrosshairGap,
    ZoomFactor,
    CapeSpeed,
    CapeLift,
    CapeWind,
    ItemSpinSpeed,
    ItemYaw,
    ItemLandTicks,
    ItemBounceHeight,
    OutlineGap,
    OutlineCycle,
    ParticleScale,
    EffectStrength,
    GlintSpeed,
    OutlineWidth,
    FillOpacity,
}

impl SliderTarget {
    pub(crate) fn precision_range(self, id: super::ModId) -> Option<(i16, i16)> {
        use super::ModId::*;
        use SliderTarget::*;
        match (id, self) {
            (_, Fine(field)) if id!=Hotbar && field!=crate::details::Field::LookDistance => {
                let (lo,_,hi,_) = field.spec();
                (lo<hi).then_some((lo,hi))
            }
            (WavyCapes, EffectStrength) => Some((0, 100)),
            (WavyCapes, CapeSpeed) => Some((10, 200)),
            (WavyCapes, CapeLift) => Some((50, 150)),
            (WavyCapes, CapeWind) => Some((0, 20)),
            (BlockHighlight, OutlineWidth) => Some((1, 8)),
            (BlockHighlight, OutlineGap) => Some((0, 90)),
            (BlockHighlight, OutlineCycle) => Some((10, 300)),
            (BlockHighlight, EffectStrength | FillOpacity) => Some((0, 100)),
            (ItemPhysics, ItemSpinSpeed | ItemBounceHeight) => Some((0, 200)),
            (ItemPhysics, ItemYaw) => Some((-180, 180)),
            (ItemPhysics, ItemLandTicks) => Some((1, 12)),
            _ => None,
        }
    }
}

/// Complete live runtime controller for the native PvP overlay.
#[derive(Clone, Debug)]
pub struct OverlayRuntime {
    pub sky_action: Option<crate::customization::SkyAction>,
    pub sky_status: String,
    pub sky_preview: Option<u64>,
    pub store: OverlayStore,
    // The preview has its own profile, scroll position and bindings. It is never saved.
    pub(crate) defaults_preview: Option<Box<OverlayRuntime>>,
    pub ram: Option<crate::overlay_ui::RamEditor>,
    pub(crate) launcher_theme: crate::menus::TitleTheme,
    pub mode: OverlayMode,
    pub page: OverlayPage,
    pub category: ModCategory,
    pub picture:crate::overlay_ui::layers::PictureState,
    pub active_mod_settings: Option<ModId>,
    pub radio: crate::overlay_ui::radio::Radio,
    pub wardrobe: crate::overlay_ui::wardrobe::Wardrobe,
    pub studio: crate::overlay_ui::Studio,
    pub counter_query: String,
    pub counter_page: usize,
    pub search_query: String,
    pub option_search: String,
    pub option_focus: bool,
    pub folded: std::collections::BTreeSet<(ModId, String)>,
    pub search_focused: bool,
    pub scroll_y: f32,
    pub(crate) sidebar_scroll:f32,
    pub grid_return_y: f32,
    pub(crate) gallery_player: bool,
    pub native_selected: ModId,
    pub(crate) dragging_glass: bool,
    pub(crate) keyboard_mod: Option<ModId>,
    pub(crate) menu_focus: Option<Box<crate::overlay_ui::HitAction>>,
    pub(crate) head_gesture: Option<(f64,bool)>,
    pub hud_library: Option<crate::overlay_ui::HudLibrary>,
    pub(crate) editor_settings: bool,
    pub editing_selected: Option<ModId>,
    pub(crate) hud_edit: crate::overlay_ui::HudEdit,
    pub dragging_hud: Option<HudDragState>,
    pub resizing_hud: Option<crate::overlay_ui::HudResize>,
    pub color_picker: Option<crate::overlay_ui::ColorPicker>,
    pub dragging_slider: Option<(ModId, SliderTarget)>,
    pub capturing_keybind: Option<KeybindSlot>,
    pub media:crate::overlay_ui::media::MediaState,
    pub bind_conflict: Option<super::BindConflict>,
    pub game_keys: std::collections::BTreeMap<String,String>,
    pub show_unbound_mods: bool,
    pub active_guides: Vec<SnapGuide>,
    pub toast: Option<OverlayToast>,
    pub lmb_clicks: VecDeque<f64>,
    pub rmb_clicks: VecDeque<f64>,
    pub sprint_toggled: bool,
    pub zoom_current: f32,
    pub freelook_active: bool,
    pub freelook_yaw_deg: f32,
    pub freelook_pitch_deg: f32,
    pub dirty_save: bool,
    storage_blocked: bool,
    storage_notice: Option<&'static str>,
    last_save_error: Option<f64>,
    pub last_change_secs: f64,
    pub opened_at: Option<f64>,
    pub key_motion: [f32; 13],
    last_key_update: f64,
    pub state_version: u64,
    /// Last rendered HUD bounding rectangles `(id, x, y, w, h)` in screen pixels for hit-testing & snapping.
    pub hud_rects: Vec<(ModId, f32, f32, f32, f32)>,
}

impl Default for OverlayRuntime {
    fn default() -> Self {
        Self::new(OverlayStore::default())
    }
}

impl OverlayRuntime {
    fn seed_new_menu(&mut self) {
        // Seed all bundled profiles without changing per-mod reset values or
        // the defaults used to migrate an existing profile.
        for profile in self.store.profiles.values_mut() {
            for id in ModId::ALL {
                profile.get_mut(id).enabled = false;
            }
        }
        let prefs = &mut self.store.prefs;
        prefs.sidebar_layout = super::SidebarLayout::Wide;
        prefs.sidebar_categories = Some(true);
        prefs.sidebar_search = true;
        prefs.menu_palette = Some(crate::menus::TitleTheme::Black);
        self.inherit_menu_colors(false);
    }

    pub(crate) fn preview_defaults(&mut self) {
        if self.mode != OverlayMode::Menu || self.page != OverlayPage::Preferences
            || self.active_mod_settings.is_some() || self.defaults_preview.is_some() {
            return;
        }
        let mut sample = Self::default();
        sample.launcher_theme = self.launcher_theme;
        sample.seed_new_menu();
        sample.store.prefs.private_mode = self.store.prefs.private_mode;
        sample.ram = self.ram.clone();
        sample.open_menu();
        sample.page = OverlayPage::Preferences;
        self.defaults_preview = Some(Box::new(sample));
        self.invalidate();
    }

    pub fn menu_prefs(&self) -> &super::OverlayPrefs {
        &self.defaults_preview.as_deref().unwrap_or(self).store.prefs
    }

    /// Loading failures keep the overlay usable without saving defaults over user data.
    pub fn load(path: &Path) -> Self {
        let mut loaded=match OverlayStore::load_checked(path) {
            Ok((store, recovered)) => {
                let mut runtime = Self::new(store);
                if !recovered && !path.exists() {
                    // Seed only new installations. Existing and recovered profiles
                    // retain their preferences, including the shortcut hint.
                    runtime.seed_new_menu();
                }
                if recovered {
                    runtime.storage_notice = Some("Profiles recovered from backup");
                }
                runtime
            }
            Err(error) => {
                eprintln!("Profiles are read-only ({}): {error}", path.display());
                let mut runtime = Self::default();
                runtime.storage_blocked = true;
                runtime.storage_notice = Some("Could not load profiles. Changes won't be saved.");
                runtime
            }
        };
        if let Some(dir)=path.parent() {
            match super::ModLibrary::load(dir) {
                Ok(library)=>for profile in loaded.store.profiles.values_mut() {
                    profile.library=library.clone();
                },
                Err(error)=> {
                    eprintln!("{error}");
                    loaded.storage_notice=Some("Could not read the mod library");
                }
            }
        }
        loaded
    }

    pub fn library(&self)->&super::ModLibrary { &self.store.profile().library }

    pub fn available_binding(&self,slot:KeybindSlot)->bool {
        self.library().includes(match slot {
            KeybindSlot::OpenMenu=>return true,
            KeybindSlot::ToggleSprint=>ModId::ToggleSprint,
            KeybindSlot::Zoom=>ModId::Zoom,
            KeybindSlot::Freelook=>ModId::Freelook,
            KeybindSlot::LookBack | KeybindSlot::ThirdPerson => ModId::LookBack,
            KeybindSlot::SwapShoulder => ModId::CameraTweaks,
            KeybindSlot::MediaPause | KeybindSlot::MediaNext | KeybindSlot::MediaPrev | KeybindSlot::MediaHide => ModId::NowPlaying,
            KeybindSlot::ModToggle(id)=>id,
        })
    }

    pub fn new(mut store: OverlayStore) -> Self {
        store.sanitize();
        let launcher_theme=crate::menus::TitleTheme::from_launcher(&std::env::var("VALK_MENU_THEME").unwrap_or_default());
        store.prefs.sync_launcher_colors(launcher_theme);
        Self {
            store,
            ram: None,
            defaults_preview: None,
            launcher_theme,
            mode: OverlayMode::Closed,
            page: OverlayPage::Mods,
            category: ModCategory::All,
            picture:Default::default(),
            active_mod_settings: None,
            radio: Default::default(),
            wardrobe: Default::default(),
            studio: Default::default(),
            counter_query: String::new(),
            counter_page: 0,
            search_query: String::new(),
            option_search: String::new(),
            option_focus: false,
            folded: ModId::ALL.into_iter().filter(|id| id.meta().is_hud)
                .flat_map(|id| {
                    let dense=id.is_readout() || matches!(id,ModId::Clock|ModId::Cps|ModId::Fps|ModId::Coordinates|
                        ModId::Ping|ModId::ArmorStatus|ModId::PotionEffects|ModId::ReachCombo);
                    std::iter::once((id,"TEXT".to_owned()))
                        .chain(dense.then(||(id,"BACKGROUND".to_owned())))
                }).collect(),
            search_focused: false,
            scroll_y: 0.0,
            sidebar_scroll:0.,
            grid_return_y: 0.0,
            gallery_player: false,
            native_selected: ModId::Keystrokes,
            dragging_glass: false,
            keyboard_mod: None,
            menu_focus: None,
            head_gesture: None,
            sky_action: None,
            sky_status: String::new(),
            sky_preview: None,
            hud_library: None,
            editor_settings: false,
            editing_selected: None,
            hud_edit: Default::default(),
            dragging_hud: None,
            resizing_hud: None,
            color_picker: None,
            dragging_slider: None,
            capturing_keybind: None,
            media:Default::default(),
            bind_conflict: None,
            game_keys: Default::default(),
            show_unbound_mods: false,
            active_guides: Vec::new(),
            toast: None,
            lmb_clicks: VecDeque::with_capacity(32),
            rmb_clicks: VecDeque::with_capacity(32),
            sprint_toggled: false,
            zoom_current: 1.0,
            freelook_active: false,
            freelook_yaw_deg: 0.0,
            freelook_pitch_deg: 0.0,
            dirty_save: false,
            storage_blocked: false,
            storage_notice: None,
            last_save_error: None,
            last_change_secs: 0.0,
            opened_at: None,
            key_motion: [0.0; 13],
            last_key_update: 0.0,
            state_version: 1,
            hud_rects: Vec::with_capacity(16),
        }
    }

    #[inline]
    pub fn is_open(&self) -> bool {
        self.mode != OverlayMode::Closed
    }

    /// Request a redraw for transient changes without scheduling a profile write.
    #[inline]
    pub fn invalidate(&mut self) {
        self.state_version = self.state_version.wrapping_add(1).max(1);
    }
    #[inline]
    pub fn mark_changed(&mut self, now_secs: f64) {
        // A later edit must never be replaced by an old reset snapshot.
        if self.toast.as_ref().is_some_and(|t| t.undo.is_some()) {
            self.toast = None;
        }
        self.dirty_save = true;
        self.last_change_secs = now_secs;
        self.invalidate();
    }

    /// Allocate a single snapshot only on reset. It lives with the notification.
    pub(crate) fn reset_with_undo(&mut self, id: ModId, now: f64, message: &str,
                                 reset: impl FnOnce(&mut Self)) {
        let before = Box::new(ResetSnapshot {
            id,
            profile: self.store.active_profile.clone(),
            config: self.store.profile().get(id).clone(),
            key: self.store.bindings().mod_toggles.get(&id).cloned(),
        });
        reset(self);
        let changed = self.store.profile().get(id) != &before.config ||
            self.store.bindings().mod_toggles.get(&id) != before.key.as_ref();
        if !changed {
            // A second click on an already reset control must not burn Undo.
            if !self.toast.as_ref().is_some_and(|t| t.undo.is_some() && t.until > now) {
                self.push_toast("Already at defaults", now);
            }
            return;
        }
        self.mark_changed(now);
        self.toast = Some(OverlayToast {
            message: message.to_owned(), until: now + OverlayToast::UNDO_DURATION, reset: true, undo: Some(before),
        });
    }

    pub(crate) fn undo_reset(&mut self, now: f64) {
        let Some(t) = &mut self.toast else { return };
        if now >= t.until { return; }
        let Some(saved) = t.undo.take() else { return };
        if saved.profile != self.store.active_profile { self.toast = None; return; }
        *self.store.profile_mut().get_mut(saved.id) = saved.config;
        if let Some(key) = saved.key {
            self.store.bindings_mut().mod_toggles.insert(saved.id, key);
        } else {
            self.store.bindings_mut().mod_toggles.remove(&saved.id);
        }
        self.mark_changed(now);
        self.push_toast("Reset undone", now);
    }

    pub fn push_toast(&mut self, msg: impl Into<String>, now_secs: f64) {
        self.show_toast(msg.into(), now_secs, false);
    }

    pub fn push_reset_toast(&mut self, msg: impl Into<String>, now_secs: f64) {
        self.show_toast(msg.into(), now_secs, true);
    }

    fn show_toast(&mut self, message: String, now_secs: f64, reset: bool) {
        self.toast = Some(OverlayToast { message, until: now_secs + OverlayToast::DURATION, reset, undo: None });
        self.invalidate();
    }

    /// All transitions release pointer state. Menu navigation preserves the active page and focus.
    fn transition(&mut self, mode: OverlayMode) {
        self.defaults_preview = None;
        if mode == OverlayMode::Closed || (mode == OverlayMode::HudEditor && !self.editor_settings && self.mode != mode) {
            self.hud_edit = Default::default();
        }
        self.mode = mode;
        if let Some(editor) = &mut self.ram { editor.cancel(); }
        self.studio.clear_controls();
        self.wardrobe.leave();
        self.dragging_glass = false;
        self.keyboard_mod = None;
        self.menu_focus = None;
        self.head_gesture = None;
        self.option_search.clear();
        self.option_focus = false;
        self.hud_library = None;
        self.editor_settings = false;
        self.dragging_hud = None;
        self.dragging_slider = None;
        self.resizing_hud = None;
        self.color_picker = None;
        self.active_guides.clear();
        if mode != OverlayMode::Menu {
            self.search_focused = false;
            self.capturing_keybind = None;
            self.bind_conflict = None;
        }
        self.invalidate();
    }

    pub fn open_menu(&mut self) {
        self.transition(OverlayMode::Menu);
    }

    pub fn enter_editor(&mut self) {
        self.active_mod_settings = None;
        self.transition(OverlayMode::HudEditor);
    }

    pub fn close(&mut self) {
        self.transition(OverlayMode::Closed);
    }

    /// Checks whether `id` is blocked by server rules on `server_host` (e.g. `Freelook` on `*.hypixel.net`).
    pub fn blocked_reason(&self, id: ModId, server_host: &str) -> Option<&'static str> {
        let suffix = id.meta().blocked_suffix?;
        let host = server_host.trim().split(':').next().unwrap_or("");
        let start = host.len().checked_sub(suffix.len())?;
        let boundary = start == 0 || host.as_bytes()[start - 1] == b'.';
        (boundary && host.as_bytes()[start..].eq_ignore_ascii_case(suffix.as_bytes())).then_some(suffix)
    }

    /// Returns true if `id` is both enabled in the active profile AND allowed on `server_host`.
    #[inline]
    pub fn is_mod_active(&self, id: ModId, server_host: &str) -> bool {
        self.store.profile().get(id).enabled && self.blocked_reason(id, server_host).is_none()
    }

    /// Quantize only active press/release transitions so idle HUDs still hit the batch cache.
    pub fn update_key_motion(&mut self, tel: &OverlayTelemetry) -> u64 {
        let dt = (tel.elapsed_secs - self.last_key_update).clamp(0.0, 0.1) as f32;
        self.last_key_update = tel.elapsed_secs;
        let speed = self.store.profile().get(ModId::Keystrokes).val(crate::details::Field::KeySpeed) as f32 * 0.01;
        let dt = if speed == 0. { 1. } else { dt * speed };
        let mut signature = 0;
        for (i, down) in [tel.key_w, tel.key_a, tel.key_s, tel.key_d, tel.key_lmb, tel.key_rmb, tel.key_space]
            .into_iter()
            .chain(tel.extra_keys)
            .enumerate()
        {
            let v = &mut self.key_motion[i];
            *v = if down { (*v + dt * 18.0).min(1.0) } else { (*v - dt * 10.0).max(0.0) };
            signature |= ((*v * 8.0).round() as u64) << (4 * i);
        }
        signature
    }

    pub fn record_frame_clicks(&mut self, left: u8, right: u8, now: f64) {
        if left == 0 && right == 0 { return; }
        self.lmb_clicks.extend(std::iter::repeat_n(now, left as usize));
        self.rmb_clicks.extend(std::iter::repeat_n(now, right as usize));
        self.prune_clicks(now);
    }

    /// Records a mouse click timestamp for the rolling 1.0-second CPS counter.
    pub fn record_click(&mut self, right_button: bool, now_secs: f64) {
        let q = if right_button { &mut self.rmb_clicks } else { &mut self.lmb_clicks };
        q.push_back(now_secs);
        self.prune_clicks(now_secs);
    }

    /// Prunes click timestamps older than 1.0 second and returns `(left_cps, right_cps)`.
    pub fn prune_clicks(&mut self, now_secs: f64) -> (usize, usize) {
        while let Some(&front) = self.lmb_clicks.front() {
            if now_secs - front > 1.0 {
                self.lmb_clicks.pop_front();
            } else {
                break;
            }
        }
        while let Some(&front) = self.rmb_clicks.front() {
            if now_secs - front > 1.0 {
                self.rmb_clicks.pop_front();
            } else {
                break;
            }
        }
        (self.lmb_clicks.len(), self.rmb_clicks.len())
    }

    /// Updates smooth zoom factor every frame (`1.0` when not zooming, up to `zoom_factor` when held).
    pub fn update_zoom(&mut self, zoom_held: bool, dt: f32) -> f32 {
        let cfg = self.store.profile().get(ModId::Zoom);
        if !zoom_held || !cfg.enabled || self.is_open() {
            self.studio.zoom_delta = 0.;
        }
        let target = if cfg.enabled && zoom_held && !self.is_open() {
            (cfg.zoom.factor + self.studio.zoom_delta).clamp(2.0, 8.0)
        } else {
            1.0
        };
        if cfg.zoom.smooth {
            let alpha = (dt * cfg.val(crate::details::Field::ZoomSpeed) as f32).clamp(0.0, 1.0);
            self.zoom_current += (target - self.zoom_current) * alpha;
            if (self.zoom_current - target).abs() < 0.005 {
                self.zoom_current = target;
            }
        } else {
            self.zoom_current = target;
        }
        self.zoom_current
    }

    pub(crate) fn toggle_mod(&mut self, id: ModId, host: &str, now_secs: f64) {
        if !self.library().includes(id) { return; }
        if let Some(server) = self.blocked_reason(id, host) {
            self.push_toast(format!("{} is blocked on {server}", id.meta().name), now_secs);
            return;
        }
        let config = self.store.profile_mut().get_mut(id);
        config.enabled = !config.enabled;
        self.head_gesture=Some((now_secs,config.enabled));
        self.mark_changed(now_secs);
    }

    /// Flushes debounced config changes to disk (`>= 0.25s` since last change, or immediate if `force`).
    pub fn maybe_flush_save(&mut self, path: &Path, now_secs: f64, force: bool) {
        if self.is_open() && let Some(message) = self.storage_notice.take() {
            self.push_toast(message, now_secs);
        }
        if self.storage_blocked || !self.dirty_save || path.as_os_str().is_empty() {
            return;
        }
        if !force && (now_secs - self.last_change_secs < 0.25
            || self.last_save_error.is_some_and(|last| (0.0..5.0).contains(&(now_secs - last)))) {
            return;
        }
        match self.store.save_atomic(path) {
            Ok(()) => {
                self.dirty_save = false;
                self.last_save_error = None;
            }
            Err(error) => {
                if self.last_save_error.is_none() {
                    eprintln!("Could not save profiles ({}): {error}", path.display());
                    self.push_toast("Could not save profiles. Retrying shortly.", now_secs);
                }
                self.last_save_error = Some(now_secs);
            }
        }
    }
}
