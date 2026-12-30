//! Profile migration, persisted preferences, keybinds and atomic store updates.
use super::{ACCENT_THEMES, BEDWARS_ITEMS, COUNTER_LIMIT, ModConfig, ModId, counter_catalog, rgb_u8};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
mod storage;

/// ModId is dense and stable within this binary. Only named keys cross the
/// serialization boundary, so older profiles and shared layouts keep working.
#[derive(Clone, Debug, PartialEq)]
pub struct ModSettings(Box<[Option<ModConfig>]>);

impl ModSettings {
    #[inline]
    pub fn get(&self, id: &ModId) -> Option<&ModConfig> {
        self.0[*id as usize].as_ref()
    }

    #[inline]
    pub fn get_mut(&mut self, id: &ModId) -> Option<&mut ModConfig> {
        self.0[*id as usize].as_mut()
    }

    pub fn remove(&mut self, id: &ModId) -> Option<ModConfig> {
        self.0[*id as usize].take()
    }

    pub fn len(&self) -> usize {
        self.0.iter().flatten().count()
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }
}

impl Serialize for ModSettings {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(ModId::ALL.into_iter().filter_map(|id| {
            self.get(&id).map(|config| (id, config))
        }))
    }
}

impl<'de> Deserialize<'de> for ModSettings {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut map = super::registry::read_mod_map(deserializer)?;
        Ok(Self(ModId::ALL.into_iter().map(|id| map.remove(&id)).collect()))
    }
}

/// A named profile containing full settings and HUD layout for every mod.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OverlayProfile {
    #[serde(default, skip_serializing_if="Option::is_none")]
    pub local_keys: Option<OverlayKeybinds>,
    #[serde(default, skip_serializing_if="is_false")]
    pub profile_keys:bool,
    pub mods: ModSettings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hud_groups: Vec<BTreeSet<ModId>>,
    #[serde(default = "merge_default")]
    pub merge_backgrounds: bool,
    // Never persist the effective values over the user's enabled flags or layout.
    #[serde(skip)]
    pub(crate) library: super::ModLibrary,
}

fn is_false(value:&bool)->bool{!*value}
fn merge_default() -> bool { true }

impl OverlayProfile {
    pub fn default_profile() -> Self {
        let mods = ModSettings(ModId::ALL.into_iter().map(|id| Some(ModConfig::default_for(id))).collect());
        Self { mods, local_keys:None, profile_keys:false, library:Default::default(), hud_groups:Vec::new(), merge_backgrounds:true }
    }

    fn wars_preset() -> Self {
        let mut p = Self::default_profile();
        for id in [ModId::Ping, ModId::ArmorStatus, ModId::PotionEffects, ModId::ReachCombo] {
            p.get_mut(id).enabled = true;
        }
        p
    }

    pub fn bedwars_preset() -> Self {
        let mut p = Self::wars_preset();
        p.get_mut(ModId::ScoreboardTweaks).scoreboard.hide_numbers = true;
        p
    }

    pub fn skywars_preset() -> Self {
        let mut p = Self::wars_preset();
        p.get_mut(ModId::Coordinates).enabled = false;
        p
    }

    pub fn ensure_all_mods(&mut self) {
        let mut assigned = BTreeSet::new();
        self.hud_groups.retain_mut(|group| {
            group.retain(|id| id.meta().is_hud && !assigned.contains(id));
            if group.len() < 2 { return false; }
            assigned.extend(group.iter().copied());
            true
        });
        // Older profiles stored the fixed Bed Wars strip as Inventory HUD mode 1.
        if self.mods.get(&ModId::ItemCounter).is_none()
            && let Some(inv) = self.mods.get_mut(&ModId::InventoryHud)
            && inv.mode == 1
        {
            inv.mode = 0;
            let mut counter = inv.clone();
            counter.hud.counter_items = BEDWARS_ITEMS.to_vec();
            inv.enabled = false;
            self.mods.0[ModId::ItemCounter as usize] = Some(counter);
        }
        // Old long durations would dominate a short combat sequence.
        let fx=self.get_mut(ModId::KillEffects);
        let duration=crate::details::Field::KillDuration;
        if fx.details.get(&duration).is_some_and(|&n|n>duration.spec().2) {
            fx.set(duration,duration.spec().1);
        }
        fx.effect_favorites &= super::config::Finisher::MASK;
        fx.mode = super::config::Finisher::valid_or_default(fx.mode);
        for field in super::config::Finisher::OVERRIDES {
            fx.set(field, fx.effect_assignment(field) as i16);
        }
        let ch = self.get_mut(ModId::Crosshair);
        ch.sanitize_reticle();
        let keys = &mut self.get_mut(ModId::Keystrokes).keystrokes;
        keys.keys.truncate(6);
        keys.caps.truncate(7+keys.keys.len());
        for cap in &mut keys.caps {
            cap.label = cap.label.chars().filter(|ch| !ch.is_control() && *ch!='§').take(8).collect();
        }
        for cfg in self.mods.0.iter_mut().flatten() {
            if let Some(parts) = &mut cfg.hud.affixes {
                for part in parts {
                    *part = part.chars().filter(|c| !c.is_control() && *c != '§').take(16).collect();
                }
            }
        }
        let cps = self.get_mut(ModId::Cps);
        cps.hud.caption = cps.hud.caption.chars().take(16).collect();
        let counter = self.get_mut(ModId::ItemCounter);
        let mut seen = BTreeSet::new();
        counter.hud.counter_items.truncate(COUNTER_LIMIT);
        counter.hud.counter_items.retain(|id| seen.insert(*id) && counter_catalog().iter().any(|e| e.0 == *id));
        if counter.hud.counter_items.is_empty() {
            counter.hud.counter_items = BEDWARS_ITEMS.to_vec();
        }
        counter.mode = counter.mode.min(1);
        for id in ModId::ALL {
            self.get_mut(id);
        }
    }

    #[inline]
    pub fn get(&self, id: ModId) -> &ModConfig {
        if !self.library.includes(id) {
            static UNAVAILABLE: std::sync::LazyLock<Vec<ModConfig>> = std::sync::LazyLock::new(|| {
                ModId::ALL.into_iter().map(|id| {
                    let mut cfg=ModConfig::default_for(id);
                    cfg.enabled=false;
                    cfg
                }).collect()
            });
            return &UNAVAILABLE[id as usize];
        }
        self.mods.get(&id).expect("ensure_all_mods guarantees every ModId exists")
    }

    #[inline]
    pub fn get_mut(&mut self, id: ModId) -> &mut ModConfig {
        self.mods.0[id as usize].get_or_insert_with(|| ModConfig::default_for(id))
    }

    pub fn enabled_count(&self) -> usize {
        ModId::ALL.iter().filter(|&&id| self.library.includes(id) && self.mods.get(&id).is_some_and(|c| c.enabled)).count()
    }
}

/// Overlay-specific rebindable keybinds (winit physical key debug names, e.g. `"ShiftRight"`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayKeybinds {
    pub open_menu: String,
    pub toggle_sprint: String,
    pub zoom: String,
    pub freelook: String,
    #[serde(default)]
    pub look_back: String,
    pub camera_initialized:bool,
    pub third_person: String,
    pub swap_shoulder: String,
    pub media_pause: String,
    pub media_prev: String,
    pub media_next: String,
    pub media_hide: String,
    /// Optional enable/disable shortcuts, separate from the held action keys.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "super::registry::read_mod_map")]
    pub mod_toggles: BTreeMap<ModId, String>,
}

impl Default for OverlayKeybinds {
    fn default() -> Self {
        Self {
            open_menu: KeybindSlot::OpenMenu.default_key().to_owned(),
            toggle_sprint: KeybindSlot::ToggleSprint.default_key().to_owned(),
            zoom: KeybindSlot::Zoom.default_key().to_owned(),
            freelook: KeybindSlot::Freelook.default_key().to_owned(),
            look_back: String::new(),
            camera_initialized:false,
            third_person: String::new(),
            swap_shoulder: String::new(),
            media_pause: String::new(),
            media_prev: String::new(),
            media_next: String::new(),
            media_hide: String::new(),
            mod_toggles: BTreeMap::new(),
        }
    }
}

/// Selectable keybind slots on the Keybinds screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeybindSlot {
    OpenMenu,
    ToggleSprint,
    Zoom,
    Freelook,
    LookBack, ThirdPerson, SwapShoulder, MediaPause, MediaPrev, MediaNext, MediaHide,
    ModToggle(ModId),
}

impl KeybindSlot {
    pub const ALL: [KeybindSlot; 11] = [
        Self::OpenMenu, Self::ToggleSprint, Self::Zoom, Self::Freelook, Self::LookBack,
        Self::ThirdPerson, Self::SwapShoulder, Self::MediaPause, Self::MediaPrev,
        Self::MediaNext, Self::MediaHide,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            KeybindSlot::OpenMenu => "Open mods menu",
            KeybindSlot::ToggleSprint => "Toggle sprint",
            KeybindSlot::Zoom => "Zoom",
            KeybindSlot::Freelook => "Freelook",
            Self::LookBack => "Look back",
            Self::ThirdPerson => "Third person",
            Self::SwapShoulder => "Swap shoulders",
            Self::MediaPause => "Play / Pause",
            Self::MediaPrev => "Previous track",
            Self::MediaNext => "Next track",
            Self::MediaHide => "Hide music",
            KeybindSlot::ModToggle(id) => id.meta().name,
        }
    }

    pub const fn default_key(self) -> &'static str {
        match self {
            KeybindSlot::OpenMenu => "ShiftRight",
            KeybindSlot::ToggleSprint => "ControlLeft",
            KeybindSlot::Zoom => "KeyC",
            KeybindSlot::Freelook => "AltLeft",
            Self::LookBack => "KeyV",
            Self::ThirdPerson | Self::SwapShoulder | Self::MediaPause | Self::MediaPrev |
            Self::MediaNext | Self::MediaHide | Self::ModToggle(_) => "",
        }
    }
}

/// Percentages of the display-dependent menu size. 100 is Auto.
pub const INTERFACE_SCALES: [u16; 6] = [70, 85, 100, 115, 130, 150];

pub const DEFAULT_MENU_BG: [u8; 3] = [13, 17, 21];
pub const DEFAULT_SIDEBAR_BG: [u8; 3] = [15, 17, 21];

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum SidebarLayout {
    #[default]
    Auto,
    Wide,
    Compact,
    Icons,
}

pub const DEFAULT_CARD_BG: [u8; 3] = [27, 33, 40];

/// Only affects the overlay controls. HUD widgets keep their individual font and shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuStyle {
    #[default]
    Modern,
    Minecraft,
}

impl MenuStyle {
    /// Used when the menu dimmer is active and the player has not selected a GUI Blur strength.
    pub fn backdrop_radius(self, height: u32) -> u32 {
        match self {
            Self::Modern => (height / 58).clamp(6, 24),
            Self::Minecraft => (height / 180).clamp(2, 9),
        }
    }
}

/// A reversible appearance preset. Keep account, HUD, input and accessibility choices live.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Appearance {
    menu_style: MenuStyle,
    tabbed_menu: bool,
    native_menu: bool,
    sidebar_layout: SidebarLayout,
    #[serde(default)]
    sidebar_categories: Option<bool>,
    sidebar_search: bool,
    glass_menu: bool,
    glass_opacity: u8,
    menu_density: i8,
    menu_corners: i8,
    menu_palette: Option<crate::menus::TitleTheme>,
    launcher_colors: u8,
    accent_idx: usize,
    custom_accent: Option<[u8; 3]>,
    menu_background: [u8; 3],
    card_background: [u8; 3],
    sidebar_background: [u8;3],
}

// Recreate legacy preset snapshots for profile compatibility tests only.
#[cfg(test)]
impl OverlayPrefs {
    pub(crate) fn toggle_dusk(&mut self) {
        if let Some(saved) = self.before_dusk.take() {
            self.menu_style = saved.menu_style;
            self.tabbed_menu = saved.tabbed_menu;
            self.native_menu = saved.native_menu;
            self.sidebar_layout = saved.sidebar_layout;
            self.sidebar_categories = saved.sidebar_categories;
            self.sidebar_search = saved.sidebar_search;
            self.glass_menu = saved.glass_menu;
            self.glass_opacity = saved.glass_opacity;
            self.menu_density = saved.menu_density;
            self.menu_corners = saved.menu_corners;
            self.menu_palette = saved.menu_palette;
            self.launcher_colors = saved.launcher_colors;
            self.accent_idx = saved.accent_idx;
            self.custom_accent = saved.custom_accent;
            self.menu_background = saved.menu_background;
            self.card_background = saved.card_background;
            self.sidebar_background = saved.sidebar_background;
            return;
        }
        self.before_dusk = Some(Appearance {
            menu_style: self.menu_style,
            tabbed_menu: self.tabbed_menu,
            native_menu: self.native_menu,
            sidebar_layout: self.sidebar_layout,
            sidebar_categories: self.sidebar_categories,
            sidebar_search: self.sidebar_search,
            glass_menu: self.glass_menu,
            glass_opacity: self.glass_opacity,
            menu_density: self.menu_density,
            menu_corners: self.menu_corners,
            menu_palette: self.menu_palette,
            launcher_colors: self.launcher_colors,
            accent_idx: self.accent_idx,
            custom_accent: self.custom_accent,
            menu_background: self.menu_background,
            card_background: self.card_background,
            sidebar_background: self.sidebar_background,
        });
        self.menu_style = MenuStyle::Modern;
        self.tabbed_menu = false;
        self.native_menu = false;
        self.sidebar_layout = SidebarLayout::Wide;
        self.sidebar_categories = Some(false);
        self.sidebar_search = true;
        self.glass_menu = true;
        self.glass_opacity = 88;
        self.menu_density = 0;
        self.menu_corners = 0;
        self.launcher_colors = 0;
        self.menu_palette = None;
        self.accent_idx = 0;
        self.custom_accent = Some([240, 156, 169]);
        self.menu_background = [46, 50, 68];
        self.card_background = [66, 71, 93];
        self.sidebar_background = [38, 42, 58];
    }
}

/// Global theme & behavior preferences persisted alongside profiles.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayPrefs {
    #[serde(skip_serializing_if="Option::is_none")]
    pub(crate) before_dusk: Option<Appearance>,
    /// Personal shortcuts stay local when sharing or switching HUD profiles.
    #[serde(deserialize_with = "super::registry::read_mod_set")]
    pub favorites: BTreeSet<ModId>,
    #[serde(skip_serializing_if="Vec::is_empty")]
    pub card_order: Vec<ModId>,
    /// Relative to the automatic window scale. Old profiles inherit the automatic size.
    pub interface_scale: u16,
    pub menu_style: MenuStyle,
    /// Keep rounded controls with bitmap labels. HUD font choices stay independent.
    pub minecraft_text: bool,
    /// Overlay labels are independent of title-screen and individual HUD fonts.
    pub overlay_pixel_text: bool,
    pub reduce_motion: bool,
    pub sidebar_search: bool,
    /// Local presentation only. Account, player names and server traffic stay intact.
    pub private_mode: bool,
    /// Device-local sharing preference, never part of a shared mod profile.
    pub share_tab_badge: bool,
    pub interface_sound: u8,
    #[serde(skip_serializing_if="BTreeSet::is_empty")]
    pub favorite_servers: BTreeSet<String>,
    #[serde(skip_serializing_if="BTreeSet::is_empty")]
    pub favorite_packs: BTreeSet<String>,
    #[serde(default)]
    pub pack_presets: [Option<Vec<String>>;3],
    #[serde(skip_serializing_if="Vec::is_empty")]
    pub available_pack_order: Vec<String>,
    // Older files without an index used slot zero to migrate native_accent.
    #[serde(default)]
    pub accent_idx: usize,
    pub custom_accent: Option<[u8; 3]>,
    /// Local four-color presets, independent of the selected HUD profile.
    pub(crate) saved_palettes: [Option<[[u8; 3]; 4]>; 3],
    /// Accent, background, card and sidebar independently inherit after a reset.
    /// Old profiles without this field retain their explicit selections.
    pub(crate) launcher_colors: u8,
    /// None follows the launcher. Individual overrides remain independent of the base palette.
    pub(crate) menu_palette: Option<crate::menus::TitleTheme>,
    pub menu_background: [u8; 3],
    pub card_background: [u8; 3],
    pub dim_backdrop: bool,
    pub glass_menu: bool,
    pub tabbed_menu: bool,
    pub native_menu: bool,
    pub sidebar_layout: SidebarLayout,
    /// None preserves the navigation used by older profiles until the user picks a style.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar_categories: Option<bool>,
    pub sidebar_background: [u8;3],
    #[serde(default, rename="native_accent", skip_serializing)]
    legacy_accent: u8,
    pub glass_opacity: u8,
    /// -1 compact, 0 standard, 1 spacious. Independent of global GUI scale.
    pub menu_density: i8,
    pub menu_corners: i8,
    pub start_in_editor: bool,
    pub snapping: bool,
}

impl OverlayPrefs {
    pub fn wide_sidebar(&self)->bool {
        self.sidebar_layout==SidebarLayout::Wide ||
            (self.sidebar_layout==SidebarLayout::Auto && self.glass_menu && !self.native_menu)
    }

    /// Narrow rails leave the filters in the content pane. A temporary
    /// change of width must not overwrite the user's wide-sidebar choice.
    pub fn categories_in_sidebar(&self) -> bool {
        self.wide_sidebar() && self.sidebar_categories
            .unwrap_or_else(|| !self.catalog_layout())
    }

    pub fn catalog_layout(&self) -> bool {
        !self.native_menu && self.menu_style == MenuStyle::Modern && !self.tabbed_menu
    }

    pub fn blur_menu_backdrop(&self) -> bool {
        // Glass always uses its own backdrop. Keep the saved dimmer value for other styles.
        if self.catalog_layout() {
            self.glass_menu
        } else {
            !self.native_menu && self.dim_backdrop
        }
    }
}

impl Default for OverlayPrefs {
    fn default() -> Self {
        Self {
            favorites: BTreeSet::new(),
            card_order: Vec::new(),
            interface_scale: 100,
            menu_style: MenuStyle::default(),
            minecraft_text: false,
            overlay_pixel_text: false,
            reduce_motion: false,
            sidebar_search: false,
            private_mode: false,
            share_tab_badge: true,
            interface_sound: 1,
            favorite_servers: BTreeSet::new(),
            favorite_packs: BTreeSet::new(),
            pack_presets: Default::default(),
            available_pack_order: Vec::new(),
            accent_idx: 1, // Violet (#7C5CFF)
            custom_accent: None,
            saved_palettes: [None; 3],
            launcher_colors: 0,
            menu_palette: None,
            menu_background: DEFAULT_MENU_BG,
            card_background: DEFAULT_CARD_BG,
            dim_backdrop: true,
            glass_menu: true,
            tabbed_menu: false,
            native_menu: false,
            sidebar_layout: SidebarLayout::Auto,
            sidebar_background: DEFAULT_SIDEBAR_BG,
            legacy_accent: 0,
            before_dusk: None,
            sidebar_categories: None,
            glass_opacity: 34,
            menu_density: 0,
            menu_corners: 0,
            start_in_editor: false,
            snapping: true,
        }
    }
}

/// Top-level JSON-persisted store saved to `.local/overlay_profiles.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayStore {
    pub saved_reticles: Vec<ModConfig>,
    pub active_profile: String,
    pub profiles: BTreeMap<String, OverlayProfile>,
    pub prefs: OverlayPrefs,
    pub keybinds: OverlayKeybinds,
}

impl Default for OverlayStore {
    fn default() -> Self {
        let mut profiles = BTreeMap::new();
        profiles.insert("Default".to_owned(), OverlayProfile::default_profile());
        profiles.insert("Bedwars".to_owned(), OverlayProfile::bedwars_preset());
        profiles.insert("Skywars".to_owned(), OverlayProfile::skywars_preset());
        Self {
            saved_reticles: Vec::new(),
            active_profile: "Default".to_owned(),
            profiles,
            prefs: OverlayPrefs::default(),
            keybinds: OverlayKeybinds::default(),
        }
    }
}

impl OverlayStore {
    pub fn bindings(&self) -> &OverlayKeybinds {
        if !self.profile().profile_keys { return &self.keybinds; }
        self.profile().local_keys.as_ref().unwrap_or(&self.keybinds)
    }

    pub fn bindings_mut(&mut self) -> &mut OverlayKeybinds {
        if self.profile().profile_keys && self.profile().local_keys.is_some() {
            return self.profile_mut().local_keys.as_mut().unwrap();
        }
        &mut self.keybinds
    }

    pub fn sanitize(&mut self) {
        if self.profiles.is_empty() {
            *self = Self::default();
            return;
        }
        self.saved_reticles.truncate(3);
        for cfg in &mut self.saved_reticles {
            cfg.sanitize_reticle();
        }
        for profile in self.profiles.values_mut() {
            profile.ensure_all_mods();
        }
        if !self.profiles.contains_key(&self.active_profile) {
            self.active_profile = self.profiles.keys().next().cloned().unwrap_or_else(|| "Default".to_owned());
        }
        if !INTERFACE_SCALES.contains(&self.prefs.interface_scale) {
            self.prefs.interface_scale = 100;
        }
        // Old Flat profiles already set native_menu. Ignore the retired corner flag.
        self.prefs.menu_style=MenuStyle::Modern;
        self.prefs.tabbed_menu=false;
        let old=std::mem::take(&mut self.prefs.legacy_accent);
        if self.prefs.native_menu && self.prefs.custom_accent.is_none() && self.prefs.accent_idx==0 && old>0 {
            self.prefs.custom_accent=[[155,182,255],[188,159,255],[253,153,181],[255,184,113],[255,255,255]].get(old as usize-1).copied();
        }
        // Legacy list mode wins if an external editor set both layout flags.
        self.prefs.menu_density = self.prefs.menu_density.clamp(-1, 1);
        self.prefs.menu_corners = self.prefs.menu_corners.clamp(-1, 1);
        self.prefs.glass_opacity = self.prefs.glass_opacity.clamp(34, 92);
        if self.prefs.accent_idx >= ACCENT_THEMES.len() {
            self.prefs.accent_idx = 0;
        }
    }

    #[inline]
    pub fn profile(&self) -> &OverlayProfile {
        self.profiles
            .get(&self.active_profile)
            .or_else(|| self.profiles.values().next())
            .expect("sanitize guarantees at least one profile")
    }

    #[inline]
    pub fn profile_mut(&mut self) -> &mut OverlayProfile {
        let key = self.active_profile.clone();
        self.profiles.entry(key).or_insert_with(OverlayProfile::default_profile)
    }

    #[inline]
    pub fn accent_rgb(&self) -> [u8; 3] {
        self.prefs.custom_accent.unwrap_or_else(|| ACCENT_THEMES[self.prefs.accent_idx.min(ACCENT_THEMES.len() - 1)].0)
    }

    pub fn accent_rgba(&self, alpha: f32) -> [f32; 4] {
        rgb_u8(self.accent_rgb(), alpha)
    }
}

#[test]
fn tab_sharing_defaults_on_and_respects_saved_choices() {
    assert!(OverlayPrefs::default().share_tab_badge);
    let old: OverlayPrefs = serde_json::from_str("{}").unwrap();
    assert!(old.share_tab_badge);
    let off: OverlayPrefs = serde_json::from_str(r#"{"share_tab_badge":false}"#).unwrap();
    assert!(!off.share_tab_badge);
}

#[test]
fn legacy_screenshot_entries_do_not_discard_profiles() {
    let mut json = serde_json::to_value(OverlayStore::default()).unwrap();
    let mods = json["profiles"]["Default"]["mods"].as_object_mut().unwrap();
    let old = mods.remove("skin_layers").unwrap();
    mods.remove("wavy_capes");
    mods.insert("screenshots".into(),old);
    json["prefs"]["favorites"] = serde_json::json!(["screenshots","fps"]);
    json["keybinds"]["mod_toggles"] = serde_json::json!({"screenshots":"KeyT","fps":"KeyF"});
    let mut store: OverlayStore = serde_json::from_value(json).unwrap();
    store.sanitize();
    assert_eq!(store.profile().mods.len(),ModId::ALL.len());
    assert_eq!(store.prefs.favorites,BTreeSet::from([ModId::Fps]));
    assert_eq!(store.keybinds.mod_toggles[&ModId::Fps],"KeyF");
    assert!(!serde_json::to_string(&store).unwrap().contains("screenshots"));
}
