//! Controls & Keybinds (`GuiControls.java` + `GuiKeyBindingList.java`)

use crate::components::scroll::{SlotStyle, list_overlays};
use super::{
    CONTROLS_LIST_BOTTOM_MARGIN, CONTROLS_LIST_TOP, CONTROLS_LIST_WIDTH, CONTROLS_ROW_HEIGHT,
    CONTROLS_SCROLLBAR_X_OFFSET, KEYBIND_BUTTON_WIDTH, KEYBIND_RESET_WIDTH, OPTION_BUTTON_WIDTH, SettingsTextLists,
    VANILLA_KEYBIND_COUNT, WHITE, format_lwjgl_key, parse_lwjgl_key, slider_ratio_at,
};
use crate::components::{clamped_scroll_i32, is_valid_resolution, point_in_rect};
use crate::components::background::push_scrolled_background;
use crate::components::buttons::{
    button_text_color, button_uv, clamp_unit_ratio, on_off_label, push_vanilla_button_bg, push_vanilla_slider,
};
use crate::i18n_bridge::tr;
use crate::quad::{UiDrawList, measure_text, measure_unicode_text};
use crate::screens::{BUTTON_HEIGHT, ScreenDrawBatches, ScreenTexture, mouse_to_gui};
use crate::vanilla_hud::ScaledResolution;

/// Vanilla 1.8.9 keybind categories in alphabetical `I18n.format` display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeybindCategory {
    Gameplay,
    Inventory,
    Miscellaneous,
    Movement,
    Multiplayer,
    Streaming,
}

impl KeybindCategory {
    /// Vanilla 1.8.9 English display label (`en_US.lang`).
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Gameplay => "Gameplay",
            Self::Inventory => "Inventory",
            Self::Miscellaneous => "Miscellaneous",
            Self::Movement => "Movement",
            Self::Multiplayer => "Multiplayer",
            Self::Streaming => "Streaming",
        }
    }

    /// Vanilla 1.8.9 translation key (`key.categories.*`).
    #[inline]
    pub const fn lang_key(self) -> &'static str {
        match self {
            Self::Gameplay => "key.categories.gameplay",
            Self::Inventory => "key.categories.inventory",
            Self::Miscellaneous => "key.categories.misc",
            Self::Movement => "key.categories.movement",
            Self::Multiplayer => "key.categories.multiplayer",
            Self::Streaming => "key.categories.stream",
        }
    }
}

/// Single keybinding entry displayed in `GuiKeyBindingList`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeybindEntry {
    /// Vanilla `options.txt` key description (`key.forward`, `key.attack`, ...).
    pub id: &'static str,
    /// Vanilla 1.8.9 English display label (`en_US.lang`).
    pub label: &'static str,
    /// Vanilla category header.
    pub category: KeybindCategory,
    /// Vanilla default LWJGL 2 keycode (`0` = NONE, `< 0` = mouse button `btn - 100`).
    pub default_key_code: i32,
    /// Currently bound LWJGL 2 keycode.
    pub key_code: i32,
}

impl KeybindEntry {
    #[inline]
    pub const fn new(
        id: &'static str,
        label: &'static str,
        category: KeybindCategory,
        default_key_code: i32,
    ) -> Self {
        Self {
            id,
            label,
            category,
            default_key_code,
            key_code: default_key_code,
        }
    }

    /// Returns `true` when this keybind differs from its vanilla default.
    #[inline]
    pub const fn is_modified(self) -> bool {
        self.key_code != self.default_key_code
    }
}

/// All 33 vanilla 1.8.9 `GameSettings.keyBindings` in exact `GuiKeyBindingList` sorted order
/// (sorted by localized category, then localized description; `KeyBinding.compareTo`).
pub const VANILLA_DEFAULT_KEYBINDS: [KeybindEntry; VANILLA_KEYBIND_COUNT] = [
    // Gameplay (4)
    KeybindEntry::new("key.attack", "Attack/Destroy", KeybindCategory::Gameplay, -100),
    KeybindEntry::new("key.drop", "Drop Item", KeybindCategory::Gameplay, 16),
    KeybindEntry::new("key.pickItem", "Pick Block", KeybindCategory::Gameplay, -98),
    KeybindEntry::new("key.use", "Use Item/Place Block", KeybindCategory::Gameplay, -99),
    // Inventory (10)
    KeybindEntry::new("key.hotbar.1", "Hotbar Slot 1", KeybindCategory::Inventory, 2),
    KeybindEntry::new("key.hotbar.2", "Hotbar Slot 2", KeybindCategory::Inventory, 3),
    KeybindEntry::new("key.hotbar.3", "Hotbar Slot 3", KeybindCategory::Inventory, 4),
    KeybindEntry::new("key.hotbar.4", "Hotbar Slot 4", KeybindCategory::Inventory, 5),
    KeybindEntry::new("key.hotbar.5", "Hotbar Slot 5", KeybindCategory::Inventory, 6),
    KeybindEntry::new("key.hotbar.6", "Hotbar Slot 6", KeybindCategory::Inventory, 7),
    KeybindEntry::new("key.hotbar.7", "Hotbar Slot 7", KeybindCategory::Inventory, 8),
    KeybindEntry::new("key.hotbar.8", "Hotbar Slot 8", KeybindCategory::Inventory, 9),
    KeybindEntry::new("key.hotbar.9", "Hotbar Slot 9", KeybindCategory::Inventory, 10),
    KeybindEntry::new("key.inventory", "Inventory", KeybindCategory::Inventory, 18),
    // Miscellaneous (5)
    KeybindEntry::new(
        "key.spectatorOutlines",
        "Highlight Players (Spectators)",
        KeybindCategory::Miscellaneous,
        0,
    ),
    KeybindEntry::new("key.screenshot", "Take Screenshot", KeybindCategory::Miscellaneous, 60),
    KeybindEntry::new(
        "key.smoothCamera",
        "Toggle Cinematic Camera",
        KeybindCategory::Miscellaneous,
        0,
    ),
    KeybindEntry::new("key.fullscreen", "Toggle Fullscreen", KeybindCategory::Miscellaneous, 87),
    KeybindEntry::new(
        "key.togglePerspective",
        "Toggle Perspective",
        KeybindCategory::Miscellaneous,
        63,
    ),
    // Movement (7)
    KeybindEntry::new("key.jump", "Jump", KeybindCategory::Movement, 57),
    KeybindEntry::new("key.sneak", "Sneak", KeybindCategory::Movement, 42),
    KeybindEntry::new("key.sprint", "Sprint", KeybindCategory::Movement, 29),
    KeybindEntry::new("key.left", "Strafe Left", KeybindCategory::Movement, 30),
    KeybindEntry::new("key.right", "Strafe Right", KeybindCategory::Movement, 32),
    KeybindEntry::new("key.back", "Walk Backwards", KeybindCategory::Movement, 31),
    KeybindEntry::new("key.forward", "Walk Forwards", KeybindCategory::Movement, 17),
    // Multiplayer (3)
    KeybindEntry::new("key.playerlist", "List Players", KeybindCategory::Multiplayer, 15),
    KeybindEntry::new("key.chat", "Open Chat", KeybindCategory::Multiplayer, 20),
    KeybindEntry::new("key.command", "Open Command", KeybindCategory::Multiplayer, 53),
    // Streaming (4)
    KeybindEntry::new(
        "key.streamPauseUnpause",
        "Pause/Unpause Stream",
        KeybindCategory::Streaming,
        65,
    ),
    KeybindEntry::new(
        "key.streamToggleMic",
        "Push To Talk/Mute",
        KeybindCategory::Streaming,
        0,
    ),
    KeybindEntry::new(
        "key.streamCommercial",
        "Show Stream Commercials",
        KeybindCategory::Streaming,
        0,
    ),
    KeybindEntry::new(
        "key.streamStartStop",
        "Start/Stop Stream",
        KeybindCategory::Streaming,
        64,
    ),
];

/// Returns a fresh `Vec` of all 33 vanilla 1.8.9 keybindings in sorted `GuiKeyBindingList` order.
pub fn vanilla_default_keybinds() -> Vec<KeybindEntry> {
    VANILLA_DEFAULT_KEYBINDS.to_vec()
}

/// Top-area controls in `GuiControls.optionsArr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControlsTopOption {
    InvertMouse,
    Sensitivity,
    Touchscreen,
}

const CONTROLS_TOP_OPTIONS: [ControlsTopOption; 3] = [
    ControlsTopOption::InvertMouse,
    ControlsTopOption::Sensitivity,
    ControlsTopOption::Touchscreen,
];

/// Single visual row inside `GuiKeyBindingList` (either a category header or a keybind entry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeybindListRow {
    Category(KeybindCategory),
    Binding(usize),
}

/// Full interactive state of the vanilla 1.8.9 Controls screen (`GuiControls`).
#[derive(Clone, Debug, PartialEq)]
pub struct ControlsScreenState {
    /// `options.invertMouse` (`Invert Mouse: ON/OFF`).
    pub invert_mouse: bool,
    /// `options.sensitivity` in `0.0..=1.0` (`*yawn*` .. `100%` .. `HYPERSPEED!!!`).
    pub sensitivity: f32,
    /// `options.touchscreen` (`Touchscreen Mode: ON/OFF`).
    pub touchscreen: bool,
    /// Categorized keybinds (defaults to all 33 vanilla 1.8.9 keybinds).
    pub keybinds: Vec<KeybindEntry>,
    pub search: crate::debug_and_widgets::GuiTextField,
    pub search_clock: f64,
    /// Index into `keybinds` currently listening for a new key/mouse press (`> key <`).
    pub listening_index: Option<usize>,
    /// Vertical scroll offset of `GuiKeyBindingList` in scaled GUI pixels.
    pub scroll_offset: f32,
}

impl Default for ControlsScreenState {
    fn default() -> Self {
        Self {
            invert_mouse: false,
            sensitivity: 0.5,
            touchscreen: false,
            keybinds: vanilla_default_keybinds(),
            search: crate::debug_and_widgets::GuiTextField::new(44, 0, 42, 150, 20),
            search_clock: 0.,
            listening_index: None,
            scroll_offset: 0.0,
        }
    }
}

/// Interactive action returned by [`controls_click_at`] or keyboard/mouse rebind helpers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ControlsAction {
    ToggleInvertMouse(bool),
    SetSensitivity(f32),
    ToggleTouchscreen(bool),
    /// User clicked a keybind button; caller should enter listening mode for this index.
    StartRebind(usize),
    /// User pressed a key or mouse button while listening (`key_code == 0` unbinds).
    BindKey { index: usize, key_code: i32 },
    /// Per-row `"Reset"` clicked for keybind `index`.
    ResetKey(usize),
    /// Bottom `"Reset Keys"` button clicked.
    ResetAllKeys,
    /// Bottom `"Done"` button clicked.
    Done,
}

impl ControlsScreenState {
    /// Builds the flattened sequence of category headers and keybind rows for `GuiKeyBindingList`.
    pub fn list_rows(&self) -> Vec<KeybindListRow> {
        let mut rows = Vec::with_capacity(self.keybinds.len() + 6);
        let mut last_cat: Option<KeybindCategory> = None;
        let query = self.search.text.trim().to_lowercase();
        let exact_key = query.chars().count() == 1 && self.keybinds.iter()
            .any(|kb| format_lwjgl_key(kb.key_code).eq_ignore_ascii_case(&query));
        for (idx, kb) in self.keybinds.iter().enumerate() {
            if exact_key && !format_lwjgl_key(kb.key_code).eq_ignore_ascii_case(&query) {
                continue;
            }
            if !query.is_empty() && !kb.label.to_lowercase().contains(&query)
                && !tr(kb.id, kb.label).to_lowercase().contains(&query)
                && !format_lwjgl_key(kb.key_code).to_lowercase().contains(&query)
            {
                continue;
            }
            if last_cat != Some(kb.category) {
                last_cat = Some(kb.category);
                rows.push(KeybindListRow::Category(kb.category));
            }
            rows.push(KeybindListRow::Binding(idx));
        }
        rows
    }

    /// Maximum pixel width across all keybind labels (`GuiKeyBindingList.maxListLabelWidth`).
    pub fn max_label_width(&self) -> i32 {
        self.keybinds
            .iter()
            .map(|kb| measure_text(1.0, kb.label).ceil() as i32)
            .max()
            .unwrap_or(0)
    }

    /// Returns `true` if any keybind differs from its vanilla default (`buttonReset.enabled`).
    pub fn has_modified_keybinds(&self) -> bool {
        self.keybinds.iter().any(|kb| kb.is_modified())
    }

    /// Returns `true` if keybind `index` shares a non-zero keycode with another keybind
    /// (`GuiKeyBindingList.java:129-137`).
    pub fn has_conflict(&self, index: usize) -> bool {
        let Some(kb) = self.keybinds.get(index) else {
            return false;
        };
        if kb.key_code == 0 {
            return false;
        }
        self.keybinds
            .iter()
            .enumerate()
            .any(|(i, other)| i != index && other.key_code == kb.key_code)
    }

    /// Applies a [`ControlsAction`] to `self`. Returns `true` when `ControlsAction::Done`.
    pub fn apply(&mut self, action: ControlsAction) -> bool {
        match action {
            ControlsAction::ToggleInvertMouse(v) => {
                self.invert_mouse = v;
                false
            }
            ControlsAction::SetSensitivity(sens) => {
                if sens.is_finite() {
                    self.sensitivity = sens.clamp(0.0, 1.0);
                }
                false
            }
            ControlsAction::ToggleTouchscreen(v) => {
                self.touchscreen = v;
                false
            }
            ControlsAction::StartRebind(idx) => {
                if idx < self.keybinds.len() {
                    self.listening_index = Some(idx);
                }
                false
            }
            ControlsAction::BindKey { index, key_code } => {
                if let Some(kb) = self.keybinds.get_mut(index) {
                    kb.key_code = key_code;
                }
                self.listening_index = None;
                false
            }
            ControlsAction::ResetKey(idx) => {
                if let Some(kb) = self.keybinds.get_mut(idx) {
                    kb.key_code = kb.default_key_code;
                }
                if self.listening_index == Some(idx) {
                    self.listening_index = None;
                }
                false
            }
            ControlsAction::ResetAllKeys => {
                for kb in &mut self.keybinds {
                    kb.key_code = kb.default_key_code;
                }
                self.listening_index = None;
                false
            }
            ControlsAction::Done => {
                self.listening_index = None;
                true
            }
        }
    }

    /// Handles a keyboard key press while listening (`GuiControls.keyTyped`, lines 90-106).
    ///
    /// Pressing `ESC` (`lwjgl_keycode == 1`) unbinds the keybind (`0` / `NONE`).
    pub fn handle_key_press(&mut self, lwjgl_keycode: i32) -> Option<ControlsAction> {
        let idx = self.listening_index?;
        let new_code = if lwjgl_keycode == 1 { 0 } else { lwjgl_keycode };
        let action = ControlsAction::BindKey {
            index: idx,
            key_code: new_code,
        };
        self.apply(action);
        Some(action)
    }

    /// Handles a mouse button press (`0` = LMB, `1` = RMB, `2` = MMB, ...) while listening
    /// (`GuiControls.mouseClicked`, lines 73-76: `-100 + button`).
    pub fn handle_mouse_bind(&mut self, mouse_button: i32) -> Option<ControlsAction> {
        let idx = self.listening_index?;
        let action = ControlsAction::BindKey {
            index: idx,
            key_code: -100 + mouse_button,
        };
        self.apply(action);
        Some(action)
    }

    /// Returns the currently armed keybind entry (`> key <` listening mode), if any.
    #[inline]
    pub fn selected_keybind(&self) -> Option<&KeybindEntry> {
        self.listening_index.and_then(|idx| self.keybinds.get(idx))
    }

    /// Captures a pressed key name (LWJGL 2 name like `"W"`, `"SPACE"`, `"LSHIFT"`, `"Escape"`,
    /// winit `KeyCode` name like `"KeyW"`, `"ShiftLeft"`, or mouse button `"Button 1"`) for the
    /// currently armed keybind.
    ///
    /// - Pressing `"Escape"` (case-insensitive) unbinds the keybind to `0` (`"NONE"`).
    /// - Exits `> key <` listening mode (`listening_index = None`).
    /// - Returns `Some((keybind_id, bound_key_display_name))` when a keybind was updated,
    ///   or `None` if no keybind was armed or `key_name` is empty/unrecognized.
    pub fn capture_key(&mut self, key_name: &str) -> Option<(String, String)> {
        let idx = self.listening_index?;
        if idx >= self.keybinds.len() {
            self.listening_index = None;
            return None;
        }
        let trimmed = key_name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let new_code = if trimmed.eq_ignore_ascii_case("escape")
            || trimmed.eq_ignore_ascii_case("esc")
        {
            0
        } else {
            let parsed = parse_lwjgl_key(trimmed)?;
            if parsed == 1 { 0 } else { parsed }
        };
        let kb = &mut self.keybinds[idx];
        kb.key_code = new_code;
        let id = kb.id.to_string();
        self.listening_index = None;
        Some((id, format_lwjgl_key(new_code)))
    }

    /// Resets every keybind back to its vanilla 1.8.9 default and exits `> key <` listening mode.
    pub fn reset_all_keybinds(&mut self) {
        self.apply(ControlsAction::ResetAllKeys);
    }

    /// Scrolls the keybind list by `delta_px` (positive = scroll down) and clamps to bounds.
    pub fn scroll_by(&mut self, delta_px: f32, res: ScaledResolution) {
        let base = if self.scroll_offset.is_finite() {
            self.scroll_offset
        } else {
            0.0
        };
        let delta = if delta_px.is_finite() { delta_px } else { 0.0 };
        let max_scroll = controls_max_scroll(res, self) as f32;
        self.scroll_offset = (base + delta).clamp(0.0, max_scroll);
    }
}

/// Formats the exact vanilla 1.8.9 localized mouse sensitivity label (`*yawn*` .. `HYPERSPEED!!!`).
pub fn format_controls_sensitivity_label(sensitivity: f32) -> String {
    let prefix = tr("options.sensitivity", "Sensitivity");
    let r = clamp_unit_ratio(sensitivity);
    if r <= 0.0001 {
        format!("{prefix}: {}", tr("options.sensitivity.min", "*yawn*"))
    } else if r >= 0.9999 {
        format!("{prefix}: {}", tr("options.sensitivity.max", "HYPERSPEED!!!"))
    } else {
        let pct = (r * 200.0).round() as i32;
        format!("{prefix}: {pct}%")
    }
}

/// Formats a keybind button's display string, including vanilla listening (`> key <`) and
/// duplicate-binding conflict (`§c`) formatting (`GuiKeyBindingList.java:139-148`).
pub fn format_keybind_button_label(state: &ControlsScreenState, index: usize) -> String {
    let Some(kb) = state.keybinds.get(index) else {
        return String::new();
    };
    let key_name = format_lwjgl_key(kb.key_code);
    if state.listening_index == Some(index) {
        format!("§f> §e{key_name}§f <")
    } else if state.has_conflict(index) {
        format!("§c{key_name}")
    } else {
        key_name
    }
}

/// Returns `(x, y, width, height)` in scaled GUI pixels for a top-area control on `GuiControls`
/// (`GuiControls.java:33-46`).
#[inline]
pub const fn controls_top_option_rect(
    res: ScaledResolution,
    option: ControlsTopOption,
) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    match option {
        ControlsTopOption::InvertMouse => (gui_width / 2 - 155, 18, OPTION_BUTTON_WIDTH, BUTTON_HEIGHT),
        ControlsTopOption::Sensitivity => (gui_width / 2 + 5, 18, OPTION_BUTTON_WIDTH, BUTTON_HEIGHT),
        ControlsTopOption::Touchscreen => (gui_width / 2 - 155, 42, OPTION_BUTTON_WIDTH, BUTTON_HEIGHT),
    }
}

/// Returns `(x, y, width, height)` for the bottom-left `"Done"` button (`GuiControls.java:28`).
#[inline]
pub const fn controls_done_button_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    (gui_width / 2 - 155, gui_height - 29, OPTION_BUTTON_WIDTH, BUTTON_HEIGHT)
}

/// Returns `(x, y, width, height)` for the bottom-right `"Reset Keys"` button (`GuiControls.java:29`).
#[inline]
pub const fn controls_reset_all_button_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    (gui_width / 2 + 5, gui_height - 29, OPTION_BUTTON_WIDTH, BUTTON_HEIGHT)
}

/// Returns `(top, bottom)` in scaled GUI pixels for `GuiKeyBindingList`.
#[inline]
pub const fn controls_list_bounds(res: ScaledResolution) -> (i32, i32) {
    let gui_height = res.scaled_height as i32;
    let top = CONTROLS_LIST_TOP;
    let bottom = if gui_height > CONTROLS_LIST_TOP + CONTROLS_LIST_BOTTOM_MARGIN {
        gui_height - CONTROLS_LIST_BOTTOM_MARGIN
    } else {
        top
    };
    (top, bottom)
}

/// Maximum vertical scroll offset in scaled GUI pixels for `GuiKeyBindingList`.
pub fn controls_max_scroll(res: ScaledResolution, state: &ControlsScreenState) -> i32 {
    let (top, bottom) = controls_list_bounds(res);
    let row_count = state.list_rows().len() as i32;
    let content_h = row_count * CONTROLS_ROW_HEIGHT;
    let visible_h = (bottom - top) - 4;
    (content_h - visible_h).max(0)
}

/// Returns `(keybind_button_rect, reset_button_rect)` in scaled GUI pixels for row `row_idx`
/// inside `GuiKeyBindingList` (`GuiKeyBindingList.java:122-127`, `GuiSlot.java:164-165`).
#[inline]
pub fn controls_key_row_rects(
    res: ScaledResolution,
    row_idx: usize,
    scroll_px: i32,
) -> ((i32, i32, i32, i32), (i32, i32, i32, i32)) {
    let gui_width = res.scaled_width as i32;
    let (top, _) = controls_list_bounds(res);
    let entry_left = gui_width / 2 - CONTROLS_LIST_WIDTH / 2 + 2;
    let row_y = top + 4 - scroll_px + (row_idx as i32) * CONTROLS_ROW_HEIGHT;
    let btn_change = (entry_left + 105, row_y, KEYBIND_BUTTON_WIDTH, BUTTON_HEIGHT);
    let btn_reset = (entry_left + 190, row_y, KEYBIND_RESET_WIDTH, BUTTON_HEIGHT);
    (btn_change, btn_reset)
}

/// Hit-tests the Controls screen at physical display pixel `(mouse_x_px, mouse_y_px)`.
///
/// Mirrors vanilla `GuiControls.mouseClicked` (`GuiControls.java:72-80`):
/// - When `state.listening_index` is `Some(idx)`, left-clicking binds LMB (`-100`) to `idx`.
/// - Otherwise checks top options, bottom `"Done"` / `"Reset Keys"`, and visible keybind rows.
pub fn controls_click_at(
    res: ScaledResolution,
    state: &ControlsScreenState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<ControlsAction> {
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;
    let slider_gui_x = mouse_x_px / (res.scale_factor as f32);

    // Vanilla GuiControls.mouseClicked: clicking while listening binds mouse button 0 (-100).
    if let Some(idx) = state.listening_index {
        return Some(ControlsAction::BindKey {
            index: idx,
            key_code: -100,
        });
    }

    // Top controls (`Invert Mouse`, `Sensitivity`, `Touchscreen Mode`)
    for opt in CONTROLS_TOP_OPTIONS {
        let (bx, by, bw, bh) = controls_top_option_rect(res, opt);
        if point_in_rect(mouse_gui_x, mouse_gui_y, bx, by, bw, bh) {
            return Some(match opt {
                ControlsTopOption::InvertMouse => {
                    ControlsAction::ToggleInvertMouse(!state.invert_mouse)
                }
                ControlsTopOption::Sensitivity => {
                    ControlsAction::SetSensitivity(slider_ratio_at(slider_gui_x, bx, bw))
                }
                ControlsTopOption::Touchscreen => {
                    ControlsAction::ToggleTouchscreen(!state.touchscreen)
                }
            });
        }
    }

    // Bottom buttons (`Done`, `Reset Keys`)
    let (dx, dy, dw, dh) = controls_done_button_rect(res);
    if point_in_rect(mouse_gui_x, mouse_gui_y, dx, dy, dw, dh) {
        return Some(ControlsAction::Done);
    }
    let (rx, ry, rw, rh) = controls_reset_all_button_rect(res);
    if point_in_rect(mouse_gui_x, mouse_gui_y, rx, ry, rw, rh) {
        if state.has_modified_keybinds() {
            return Some(ControlsAction::ResetAllKeys);
        }
        return None;
    }

    // Keybind list rows (strictly clipped to `[top, bottom)`)
    let (top, bottom) = controls_list_bounds(res);
    if mouse_gui_y < top || mouse_gui_y >= bottom {
        return None;
    }
    let max_scroll = controls_max_scroll(res, state);
    let scroll_px = clamped_scroll_i32(state.scroll_offset, max_scroll);
    let rows = state.list_rows();

    for (row_idx, row) in rows.iter().enumerate() {
        let KeybindListRow::Binding(kb_idx) = *row else {
            continue;
        };
        let (btn_change, btn_reset) = controls_key_row_rects(res, row_idx, scroll_px);
        if point_in_rect(mouse_gui_x, mouse_gui_y, btn_change.0, btn_change.1, btn_change.2, btn_change.3) {
            return Some(ControlsAction::StartRebind(kb_idx));
        }
        if point_in_rect(mouse_gui_x, mouse_gui_y, btn_reset.0, btn_reset.1, btn_reset.2, btn_reset.3) {
            if state.keybinds[kb_idx].is_modified() {
                return Some(ControlsAction::ResetKey(kb_idx));
            }
            return None;
        }
    }

    None
}

/// Builds `GuiControls` + `GuiKeyBindingList` draw batches.
pub fn build_controls_screen(
    res: ScaledResolution,
    state: &ControlsScreenState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    if !is_valid_resolution(res) {
        return out;
    }

    let gui_width = res.scaled_width as i32;
    let gui_scale = res.scale_factor as f32;
    let (top, bottom) = controls_list_bounds(res);
    let rows = state.list_rows();
    let content_h = (rows.len() as i32) * CONTROLS_ROW_HEIGHT;
    let max_scroll = (content_h - ((bottom - top) - 4)).max(0);
    let scroll_px = clamped_scroll_i32(state.scroll_offset, max_scroll);
    let max_label_w = state.max_label_width();
    let entry_left = gui_width / 2 - CONTROLS_LIST_WIDTH / 2 + 2;
    let mouse_gui = mouse_to_gui(res, mouse_x_px, mouse_y_px);
    let in_list = mouse_gui.is_some_and(|(_, my)| my >= top && my < bottom);

    // 1. Recessed scrolled `options_background.png` (`32/255` tint) inside `[top, bottom)`
    push_scrolled_background(
        out.batch_mut(ScreenTexture::OptionsBackground),
        0,
        top,
        gui_width,
        bottom - top,
        gui_scale,
        true,
        scroll_px,
    );

    // Draw the list first so the header and footer clip partially visible rows.
    let mut list_widgets = UiDrawList::new();
    let mut list_text = SettingsTextLists::default();
    let reset_label = tr("controls.reset", "Reset");

    for (row_idx, row) in rows.iter().enumerate() {
        let row_y = top + 4 - scroll_px + (row_idx as i32) * CONTROLS_ROW_HEIGHT;
        if row_y + CONTROLS_ROW_HEIGHT <= top || row_y >= bottom {
            continue;
        }
        match *row {
            KeybindListRow::Category(cat) => {
                // `GuiKeyBindingList.CategoryEntry.drawEntry` (`slotHeight - 4 = 16`, `y + 16 - 9 - 1`)
                let cat_label = tr(cat.lang_key(), cat.label());
                let label_w = measure_unicode_text(1.0, &cat_label);
                let cx = ((gui_width as f32) * 0.5 - label_w * 0.5) * gui_scale;
                let cy = ((row_y + (CONTROLS_ROW_HEIGHT - 4) - 9 - 1) as f32) * gui_scale;
                if !crate::options_view::modern_label(
                    &mut list_text.modern, [0, row_y + 6, gui_width, 8], gui_scale, &cat_label, WHITE,
                ) {
                    list_text.push_text(cx, cy, gui_scale, &cat_label, WHITE, false);
                }
            }
            KeybindListRow::Binding(kb_idx) => {
                let kb = state.keybinds[kb_idx];
                let (btn_change, btn_reset) = controls_key_row_rects(res, row_idx, scroll_px);

                // Key description text (`GuiKeyBindingList.java:114-121`)
                let kb_desc = tr(kb.id, kb.label);
                let desc_x = ((entry_left + 90 - max_label_w) as f32) * gui_scale;
                let desc_y = ((row_y + (CONTROLS_ROW_HEIGHT - 4) / 2 - 4) as f32) * gui_scale;
                if !crate::options_view::modern_caption(
                    &mut list_text.modern, desc_x, desc_y, (btn_change.0 - 4) as f32 * gui_scale - desc_x, gui_scale, &kb_desc,
                ) {
                    list_text.push_text(desc_x, desc_y, gui_scale, &kb_desc, WHITE, false);
                }

                // Change keybind button (`75×20`)
                let change_hovered = in_list
                    && mouse_gui.is_some_and(|(mx, my)| {
                        point_in_rect(mx, my, btn_change.0, btn_change.1, btn_change.2, btn_change.3)
                    });
                let change_uv = button_uv(true, change_hovered);
                push_vanilla_button_bg(
                    &mut list_widgets,
                    btn_change.0,
                    btn_change.1,
                    btn_change.2,
                    btn_change.3,
                    change_uv,
                    gui_scale,
                );
                let bind_label = format_keybind_button_label(state, kb_idx);
                list_text.push_centered_button_label(
                    btn_change.0,
                    btn_change.1,
                    btn_change.2,
                    btn_change.3,
                    &bind_label,
                    button_text_color(true, change_hovered),
                    gui_scale,
                );

                // Per-row `"Reset"` button (`50×20`), disabled when at vanilla default
                let reset_enabled = kb.is_modified();
                let reset_hovered = reset_enabled
                    && in_list
                    && mouse_gui.is_some_and(|(mx, my)| {
                        point_in_rect(mx, my, btn_reset.0, btn_reset.1, btn_reset.2, btn_reset.3)
                    });
                let reset_uv = button_uv(reset_enabled, reset_hovered);
                push_vanilla_button_bg(
                    &mut list_widgets,
                    btn_reset.0,
                    btn_reset.1,
                    btn_reset.2,
                    btn_reset.3,
                    reset_uv,
                    gui_scale,
                );
                let reset_color = button_text_color(reset_enabled, reset_hovered);
                list_text.push_centered_button_label(
                    btn_reset.0,
                    btn_reset.1,
                    btn_reset.2,
                    btn_reset.3,
                    &reset_label,
                    reset_color,
                    gui_scale,
                );
            }
        }
    }

    out.push(ScreenTexture::GuiWidgets, list_widgets);
    list_text.flush_into(&mut out);

    // 3. Header/footer `options_background.png` caps (`64/255`), 4px edge shadows, & scrollbar
    let scrollbar_x = gui_width / 2 + CONTROLS_SCROLLBAR_X_OFFSET;
    list_overlays(
        &mut out, res, [top, bottom], content_h,
        [scroll_px, max_scroll], scrollbar_x, SlotStyle::Settings,
    );

    // 4. Fixed top controls (`Invert Mouse`, `Sensitivity`, `Touchscreen Mode`) & bottom buttons
    let mut fixed_widgets = UiDrawList::new();
    let mut fixed_text = SettingsTextLists::default();

    let controls_title = tr("controls.title", "Controls");
    fixed_text.push_centered_title(gui_width, 8, &controls_title, gui_scale);

    for opt in CONTROLS_TOP_OPTIONS {
        let (bx, by, bw, bh) = controls_top_option_rect(res, opt);
        let hovered = mouse_gui.is_some_and(|(mx, my)| point_in_rect(mx, my, bx, by, bw, bh));
        let label = match opt {
            ControlsTopOption::InvertMouse => {
                let uv = button_uv(true, hovered);
                push_vanilla_button_bg(&mut fixed_widgets, bx, by, bw, bh, uv, gui_scale);
                let invert_prefix = tr("options.invertMouse", "Invert Mouse");
                on_off_label(&invert_prefix, state.invert_mouse)
            }
            ControlsTopOption::Sensitivity => {
                push_vanilla_slider(
                    &mut fixed_widgets,
                    bx,
                    by,
                    bw,
                    bh,
                    clamp_unit_ratio(state.sensitivity),
                    gui_scale,
                );
                format_controls_sensitivity_label(state.sensitivity)
            }
            ControlsTopOption::Touchscreen => {
                let uv = button_uv(true, hovered);
                push_vanilla_button_bg(&mut fixed_widgets, bx, by, bw, bh, uv, gui_scale);
                let touch_prefix = tr("options.touchscreen", "Touchscreen Mode");
                on_off_label(&touch_prefix, state.touchscreen)
            }
        };
        fixed_text.push_centered_button_label(
            bx,
            by,
            bw,
            bh,
            &label,
            button_text_color(true, hovered),
            gui_scale,
        );
    }

    // Bottom `"Done"`
    let (dx, dy, dw, dh) = controls_done_button_rect(res);
    let done_hovered = mouse_gui.is_some_and(|(mx, my)| point_in_rect(mx, my, dx, dy, dw, dh));
    push_vanilla_button_bg(
        &mut fixed_widgets,
        dx,
        dy,
        dw,
        dh,
        button_uv(true, done_hovered),
        gui_scale,
    );
    let done_label = tr("gui.done", "Done");
    fixed_text.push_centered_button_label(
        dx,
        dy,
        dw,
        dh,
        &done_label,
        button_text_color(true, done_hovered),
        gui_scale,
    );

    // Bottom `"Reset Keys"` (`enabled = has_modified_keybinds()`, `GuiControls.java:122`)
    let reset_all_enabled = state.has_modified_keybinds();
    let (rx, ry, rw, rh) = controls_reset_all_button_rect(res);
    let reset_all_hovered = reset_all_enabled
        && mouse_gui.is_some_and(|(mx, my)| point_in_rect(mx, my, rx, ry, rw, rh));
    push_vanilla_button_bg(
        &mut fixed_widgets,
        rx,
        ry,
        rw,
        rh,
        button_uv(reset_all_enabled, reset_all_hovered),
        gui_scale,
    );
    let reset_all_label = tr("controls.resetAll", "Reset Keys");
    fixed_text.push_centered_button_label(
        rx,
        ry,
        rw,
        rh,
        &reset_all_label,
        button_text_color(reset_all_enabled, reset_all_hovered),
        gui_scale,
    );

    out.push(ScreenTexture::GuiWidgets, fixed_widgets);
    fixed_text.flush_into(&mut out);
    let mut field = state.search.clone();
    field.x = gui_width / 2 + 5;
    field.render_into(&mut out, res, state.search_clock);
    if field.text.is_empty() && !field.is_focused {
        crate::screens::push_screen_text(&mut out, (field.x + 5) as f32 * gui_scale,
            48. * gui_scale, gui_scale, "Search action or key", [0.65,0.65,0.65,1.], false);
    }
    if rows.is_empty() {
        let msg = "No matching controls";
        crate::screens::push_screen_text(&mut out, (gui_width as f32 - measure_unicode_text(1.,msg))*0.5*gui_scale,
            (top+12) as f32 * gui_scale, gui_scale, msg, WHITE, true);
    }

    out.prune_empty();
    out
}

#[test]
fn search_keeps_original_binding_indices() {
    let mut state = ControlsScreenState::default();
    let i = state.keybinds.iter().position(|k| k.label == "Jump").unwrap();
    for query in ["jUmP", "space"] {
        state.search.set_text(query);
        assert!(state.list_rows().contains(&KeybindListRow::Binding(i)));
    }
    let res = ScaledResolution::new(640, 480, 2, false);
    let (button, _) = controls_key_row_rects(res, 1, 0);
    let click = controls_click_at(res, &state, (button.0+2) as f32 * 2., (button.1+2) as f32 * 2.).unwrap();
    assert_eq!(click, ControlsAction::StartRebind(i));
    state.apply(click);
    state.handle_key_press(16);
    state.search.set_text("Q");
    assert!(state.list_rows().contains(&KeybindListRow::Binding(i)));
    assert!(state.has_conflict(i));
    state.search.set_text("zzz-no-binding");
    assert!(state.list_rows().is_empty());
}
