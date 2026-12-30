//! Key names, action bindings and F3 debug chords.
use std::fmt::Write as _;

mod camera;
#[cfg(test)]
mod tests;

pub use camera::{MouseFilter, SmoothCameraFilter};
pub use crate::keycodes::{LwjglKey, WINIT_KEY_MAPPINGS};

impl LwjglKey {
    /// Returns the raw LWJGL 2 integer keycode (`options.txt` encoding).
    #[inline]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Returns `true` if this key represents a mouse button (`-100..=-1`).
    #[inline]
    pub const fn is_mouse_button(self) -> bool {
        (self as i32) < 0
    }

    /// Returns the 0-based mouse button index (`0` = LMB, `1` = RMB, `2` = MMB)
    /// if this key is a mouse button.
    #[inline]
    pub const fn mouse_button_index(self) -> Option<u8> {
        let code = self as i32;
        if code >= -100 && code < 0 {
            Some((code + 100) as u8)
        } else {
            None
        }
    }

    /// Parses a canonical LWJGL 2 name or common alias (case-insensitive) into a [`LwjglKey`].
    pub fn from_name(name: &str) -> Option<Self> {
        lwjgl_from_name(name).and_then(Self::from_code)
    }

    /// Formats this key identically to vanilla 1.8.9 `GameSettings.getKeyDisplayString(int)`
    /// (with English `key.mouseButton = "Button %s"`).
    pub fn display_string(self) -> String {
        vanilla_key_display_string(self.code())
    }

    /// Parses a winit `KeyCode` / W3C DOM `KeyboardEvent.code` or mouse button name
    /// (e.g. `"KeyW"`, `"Space"`, `"ShiftLeft"`, `"Digit1"`, `"MouseLeft"`) into a [`LwjglKey`].
    pub fn from_winit_name(key_name: &str) -> Option<Self> {
        winit_key_to_lwjgl(key_name).and_then(Self::from_code)
    }

    /// Returns the canonical winit `KeyCode` / W3C DOM key name for this key
    /// (e.g. `"KeyW"`, `"Space"`, `"ShiftLeft"`, `"Digit1"`, `"MouseLeft"`).
    pub fn winit_name(self) -> Option<&'static str> {
        lwjgl_to_winit_key(self.code())
    }
}

impl From<LwjglKey> for i32 {
    #[inline]
    fn from(key: LwjglKey) -> Self {
        key.code()
    }
}

/// Maps an LWJGL 2 keycode (including `-100..=-93` mouse buttons) to its
/// canonical LWJGL 2 name (`"NONE"`, `"ESCAPE"`, `"1"`, `"TAB"`, `"RETURN"`,
/// `"LCONTROL"`, `"LSHIFT"`, `"RSHIFT"`, `"SPACE"`, `"F1"`..`"F12"`, `"LMB"`, etc.).
#[inline]
const fn lwjgl_key_name(code: i32) -> Option<&'static str> {
    match LwjglKey::from_code(code) {
        Some(key) => Some(key.name()),
        None => None,
    }
}

/// Maps an LWJGL 2 key name, optional `KEY_`-prefixed constant name, or common
/// alias (ASCII case-insensitive) back to its raw LWJGL 2 `i32` scancode.
///
/// Supports dynamic mouse button names (`"Button 1"`..`"Button 100"`,
/// `"Mouse1"`..`"Mouse100"`) mapped to `-100..=-1`.
pub fn lwjgl_from_name(name: &str) -> Option<i32> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }

    let upper = trimmed.to_ascii_uppercase();
    let normalized = upper.strip_prefix("KEY_").unwrap_or(&upper);

    // Exact canonical match
    for &(key, canonical) in LwjglKey::ALL {
        if canonical == normalized {
            return Some(key.code());
        }
    }

    // Dynamic "MOUSE<N>" or "BUTTON<N>" (1-based N in 1..=100 -> -100..=-1)
    if let Some(rest) = normalized
        .strip_prefix("MOUSE")
        .or_else(|| normalized.strip_prefix("BUTTON"))
        .map(|s| s.trim_start_matches([' ', '_']))
        && let Ok(n) = rest.parse::<u8>()
        && (1..=100).contains(&n)
    {
        return Some(i32::from(n - 1) - 100);
    }

    // Common human-readable / symbol / alternate LWJGL 2 aliases
    match normalized {
        "UNBOUND" => Some(LwjglKey::None.code()),
        "ESC" => Some(LwjglKey::Escape.code()),
        "-" => Some(LwjglKey::Minus.code()),
        "=" => Some(LwjglKey::Equals.code()),
        "BACKSPACE" => Some(LwjglKey::Back.code()),
        "[" => Some(LwjglKey::LBracket.code()),
        "]" => Some(LwjglKey::RBracket.code()),
        "ENTER" => Some(LwjglKey::Return.code()),
        "LCTRL" | "LEFTCTRL" | "LEFT_CTRL" | "LEFT_CONTROL" => Some(LwjglKey::LControl.code()),
        "RCTRL" | "RIGHTCTRL" | "RIGHT_CTRL" | "RIGHT_CONTROL" => Some(LwjglKey::RControl.code()),
        ";" => Some(LwjglKey::Semicolon.code()),
        "'" => Some(LwjglKey::Apostrophe.code()),
        "`" | "TILDE" => Some(LwjglKey::Grave.code()),
        "LEFTSHIFT" | "LEFT_SHIFT" => Some(LwjglKey::LShift.code()),
        "RIGHTSHIFT" | "RIGHT_SHIFT" => Some(LwjglKey::RShift.code()),
        "\\" => Some(LwjglKey::Backslash.code()),
        "," => Some(LwjglKey::Comma.code()),
        "." => Some(LwjglKey::Period.code()),
        "/" => Some(LwjglKey::Slash.code()),
        "NUMPAD*" | "NUMPAD_MULTIPLY" => Some(LwjglKey::Multiply.code()),
        "LALT" | "LEFTALT" | "LEFT_ALT" => Some(LwjglKey::LMenu.code()),
        "RALT" | "RIGHTALT" | "RIGHT_ALT" => Some(LwjglKey::RMenu.code()),
        "CAPSLOCK" | "CAPS_LOCK" => Some(LwjglKey::Capital.code()),
        "NUM_LOCK" => Some(LwjglKey::NumLock.code()),
        "SCROLLLOCK" | "SCROLL_LOCK" => Some(LwjglKey::Scroll.code()),
        "NUMPAD-" | "NUMPAD_SUBTRACT" => Some(LwjglKey::Subtract.code()),
        "NUMPAD+" | "NUMPAD_ADD" => Some(LwjglKey::Add.code()),
        "NUMPAD." | "NUMPAD_DECIMAL" => Some(LwjglKey::Decimal.code()),
        "NUMPAD=" | "NUMPAD_EQUALS" => Some(LwjglKey::NumpadEquals.code()),
        "NUMPAD_ENTER" => Some(LwjglKey::NumpadEnter.code()),
        "NUMPAD/" | "NUMPAD_DIVIDE" => Some(LwjglKey::Divide.code()),
        "PRINTSCREEN" | "PRINT_SCREEN" => Some(LwjglKey::SysRq.code()),
        "PAGEUP" | "PAGE_UP" => Some(LwjglKey::Prior.code()),
        "PAGEDOWN" | "PAGE_DOWN" => Some(LwjglKey::Next.code()),
        "INS" => Some(LwjglKey::Insert.code()),
        "DEL" => Some(LwjglKey::Delete.code()),
        "LWIN" | "LSUPER" | "LEFT_META" => Some(LwjglKey::LMeta.code()),
        "RWIN" | "RSUPER" | "RIGHT_META" => Some(LwjglKey::RMeta.code()),
        "LEFTMOUSE" | "LEFT_MOUSE" => Some(LwjglKey::MouseLeft.code()),
        "RIGHTMOUSE" | "RIGHT_MOUSE" => Some(LwjglKey::MouseRight.code()),
        "MIDDLEMOUSE" | "MIDDLE_MOUSE" => Some(LwjglKey::MouseMiddle.code()),
        _ => None,
    }
}

/// Adapted from `GameSettings.getKeyDisplayString(int)` in Minecraft 1.8.9
/// (using default English `en_US` translation `key.mouseButton=Button %s`).
fn vanilla_key_display_string(code: i32) -> String {
    if code < 0 {
        format!("Button {}", code + 101)
    } else if code < 256 {
        lwjgl_key_name(code)
            .map(str::to_string)
            .unwrap_or_else(|| format!("NONE({code})"))
    } else {
        let ch = char::from_u32((code - 256) as u32).unwrap_or('?');
        ch.to_uppercase().collect()
    }
}

/// Maps a winit `KeyCode` / W3C DOM `KeyboardEvent.code` or mouse button name
/// (e.g. `"KeyW"`, `"Space"`, `"ShiftLeft"`, `"ControlLeft"`, `"Digit1"`, `"MouseLeft"`)
/// to its vanilla 1.8.9 LWJGL 2 integer keycode (`options.txt` encoding).
///
/// Matching is ASCII case-insensitive and also accepts common DOM/winit variants
/// (`"MetaLeft"`, `"OSLeft"`, `"MouseBack"`, `"MouseForward"`, `"MouseOther(N)"`)
/// as well as canonical LWJGL 2 names (`"W"`, `"LSHIFT"`, `"Button 1"`).
fn winit_key_to_lwjgl(key_name: &str) -> Option<i32> {
    let trimmed = key_name.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Exact canonical winit/DOM table lookup (case-insensitive)
    for &(code, winit_name) in WINIT_KEY_MAPPINGS {
        if winit_name.eq_ignore_ascii_case(trimmed) {
            return Some(code);
        }
    }

    // Additional winit / W3C DOM aliases & dynamic `MouseOther(N)`
    let upper = trimmed.to_ascii_uppercase();
    if let Some(inner) = upper
        .strip_prefix("MOUSEOTHER(")
        .and_then(|s| s.strip_suffix(')'))
        && let Ok(idx) = inner.trim().parse::<u8>()
        && idx < 100
    {
        return Some(i32::from(idx) - 100);
    }

    match upper.as_str() {
        "METALEFT" | "OSLEFT" => return Some(LwjglKey::LMeta.code()),
        "METARIGHT" | "OSRIGHT" => return Some(LwjglKey::RMeta.code()),
        "MOUSEBUTTONLEFT" => return Some(LwjglKey::MouseLeft.code()),
        "MOUSEBUTTONRIGHT" => return Some(LwjglKey::MouseRight.code()),
        "MOUSEBUTTONMIDDLE" => return Some(LwjglKey::MouseMiddle.code()),
        "MOUSEBACK" | "MOUSEBUTTONBACK" => return Some(LwjglKey::Mouse4.code()),
        "MOUSEFORWARD" | "MOUSEBUTTONFORWARD" => return Some(LwjglKey::Mouse5.code()),
        "UNIDENTIFIED" => return Some(LwjglKey::None.code()),
        _ => {}
    }

    // Fallback to LWJGL 2 key name / "Button N" / "MouseN" parser
    lwjgl_from_name(trimmed)
}

/// Maps a vanilla 1.8.9 LWJGL 2 integer keycode back to its canonical winit `KeyCode` /
/// W3C DOM `KeyboardEvent.code` or mouse button name (`"KeyW"`, `"Space"`, `"ShiftLeft"`,
/// `"Digit1"`, `"MouseLeft"`, etc.).
fn lwjgl_to_winit_key(keycode: i32) -> Option<&'static str> {
    WINIT_KEY_MAPPINGS
        .iter()
        .find_map(|&(code, name)| (code == keycode).then_some(name))
}

/// Formats a vanilla 1.8.9 LWJGL 2 keycode as its Controls-screen display label
/// (e.g. `17` -> `"W"`, `57` -> `"SPACE"`, `42` -> `"LSHIFT"`, `-100` -> `"Button 1"`).
#[cfg(test)]
#[inline]
fn lwjgl_to_display_label(keycode: i32) -> String {
    vanilla_key_display_string(keycode)
}

/// Converts a winit/DOM key name directly into its vanilla 1.8.9 Controls display label
/// (e.g. `"KeyW"` -> `"W"`, `"Space"` -> `"SPACE"`, `"ShiftLeft"` -> `"LSHIFT"`,
/// `"MouseLeft"` -> `"Button 1"`).
#[cfg(test)]
fn winit_key_to_display_label(key_name: &str) -> Option<String> {
    winit_key_to_lwjgl(key_name).map(vanilla_key_display_string)
}

/// Type alias exposing [`KeybindMap`] as `KeybindRegistry` for live Controls integration.
pub type KeybindRegistry = KeybindMap;

// Vanilla 1.8.9 Keybind Registry (All 33 Keybinds + Conflict Detection)

/// Vanilla 1.8.9 keybinding categories (`GameSettings.java`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeybindCategory {
    Movement,
    Gameplay,
    Inventory,
    Multiplayer,
    Misc,
    Stream,
}

impl KeybindCategory {
    /// Returns the exact vanilla 1.8.9 translation key (`"key.categories.*"`).
    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::Movement => "key.categories.movement",
            Self::Gameplay => "key.categories.gameplay",
            Self::Inventory => "key.categories.inventory",
            Self::Multiplayer => "key.categories.multiplayer",
            Self::Misc => "key.categories.misc",
            Self::Stream => "key.categories.stream",
        }
    }
}

// Row order is the order of GameSettings.keyBindings and the array index
// used by KeybindMap. Keep the options key derived from the description.
macro_rules! actions {
    ($($action:ident, $description:literal, $category:ident, $key:ident;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(usize)]
        pub enum KeybindAction {
            $($action,)+
        }

        impl KeybindAction {
            pub const COUNT: usize = 33;
            pub const ALL: [Self; Self::COUNT] = [$(Self::$action,)+];

            pub const fn description(self) -> &'static str {
                match self { $(Self::$action => $description,)+ }
            }

            pub const fn options_key(self) -> &'static str {
                match self { $(Self::$action => concat!("key_", $description),)+ }
            }

            pub const fn category(self) -> KeybindCategory {
                match self { $(Self::$action => KeybindCategory::$category,)+ }
            }

            pub const fn default_key(self) -> LwjglKey {
                match self { $(Self::$action => LwjglKey::$key,)+ }
            }

            pub fn from_description(desc: &str) -> Option<Self> {
                match desc {
                    $($description => Some(Self::$action),)+
                    _ => None,
                }
            }
        }
    };
}

actions! {
    Attack, "key.attack", Gameplay, MouseLeft;
    UseItem, "key.use", Gameplay, MouseRight;
    Forward, "key.forward", Movement, W;
    Left, "key.left", Movement, A;
    Back, "key.back", Movement, S;
    Right, "key.right", Movement, D;
    Jump, "key.jump", Movement, Space;
    Sneak, "key.sneak", Movement, LShift;
    Sprint, "key.sprint", Movement, LControl;
    Drop, "key.drop", Gameplay, Q;
    Inventory, "key.inventory", Inventory, E;
    Chat, "key.chat", Multiplayer, T;
    PlayerList, "key.playerlist", Multiplayer, Tab;
    PickBlock, "key.pickItem", Gameplay, MouseMiddle;
    Command, "key.command", Multiplayer, Slash;
    Screenshot, "key.screenshot", Misc, F2;
    TogglePerspective, "key.togglePerspective", Misc, F5;
    SmoothCamera, "key.smoothCamera", Misc, None;
    StreamStartStop, "key.streamStartStop", Stream, F6;
    StreamPauseUnpause, "key.streamPauseUnpause", Stream, F7;
    StreamCommercials, "key.streamCommercial", Stream, None;
    StreamToggleMic, "key.streamToggleMic", Stream, None;
    Fullscreen, "key.fullscreen", Misc, F11;
    SpectatorOutlines, "key.spectatorOutlines", Misc, None;
    Hotbar1, "key.hotbar.1", Inventory, Key1;
    Hotbar2, "key.hotbar.2", Inventory, Key2;
    Hotbar3, "key.hotbar.3", Inventory, Key3;
    Hotbar4, "key.hotbar.4", Inventory, Key4;
    Hotbar5, "key.hotbar.5", Inventory, Key5;
    Hotbar6, "key.hotbar.6", Inventory, Key6;
    Hotbar7, "key.hotbar.7", Inventory, Key7;
    Hotbar8, "key.hotbar.8", Inventory, Key8;
    Hotbar9, "key.hotbar.9", Inventory, Key9;
}

impl KeybindAction {
    /// Returns the default raw LWJGL 2 integer keycode for this action.
    #[inline]
    pub const fn default_keycode(self) -> i32 {
        self.default_key().code()
    }

    /// Looks up a [`KeybindAction`] by its `options.txt` `key_key.*` key.
    #[inline]
    pub fn from_options_key(key: &str) -> Option<Self> {
        key.strip_prefix("key_").and_then(Self::from_description)
    }
}

/// Complete registry of all 33 vanilla 1.8.9 keybindings with rebinding,
/// unbinding, conflict detection, reset, and `options.txt` `key_key.*`
/// serialization/parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeybindMap {
    bindings: [i32; KeybindAction::COUNT],
}

impl Default for KeybindMap {
    fn default() -> Self {
        Self::new()
    }
}

impl KeybindMap {
    /// Creates a [`KeybindMap`] populated with all 33 exact vanilla 1.8.9 defaults.
    pub const fn new() -> Self {
        let mut bindings = [0i32; KeybindAction::COUNT];
        let mut i = 0;
        while i < KeybindAction::COUNT {
            bindings[i] = KeybindAction::ALL[i].default_keycode();
            i += 1;
        }
        Self { bindings }
    }

    /// Returns the raw LWJGL 2 keycode currently bound to `action`.
    #[inline]
    pub const fn get(&self, action: KeybindAction) -> i32 {
        self.bindings[action as usize]
    }

    /// Returns the [`LwjglKey`] bound to `action` if it maps to a known constant.
    #[inline]
    pub const fn get_key(&self, action: KeybindAction) -> Option<LwjglKey> {
        LwjglKey::from_code(self.bindings[action as usize])
    }

    /// Rebinds `action` to a raw LWJGL 2 integer keycode (`0` unbinds).
    #[inline]
    pub fn rebind(&mut self, action: KeybindAction, keycode: i32) {
        self.bindings[action as usize] = keycode;
    }

    /// Rebinds `action` to a typed [`LwjglKey`].
    #[inline]
    pub fn rebind_key(&mut self, action: KeybindAction, key: LwjglKey) {
        self.bindings[action as usize] = key.code();
    }

    /// Unbinds `action` by setting its keycode to `0` (`LwjglKey::None`).
    #[inline]
    pub fn unbind(&mut self, action: KeybindAction) {
        self.bindings[action as usize] = LwjglKey::None.code();
    }

    /// Returns `true` if `action` is currently unbound (`keycode == 0`).
    #[inline]
    pub const fn is_unbound(&self, action: KeybindAction) -> bool {
        self.bindings[action as usize] == 0
    }

    /// Returns `true` if `action` is still bound to its vanilla 1.8.9 default.
    #[inline]
    pub const fn is_default(&self, action: KeybindAction) -> bool {
        self.bindings[action as usize] == action.default_keycode()
    }

    /// Resets a single `action` back to its vanilla 1.8.9 default keycode.
    #[inline]
    pub fn reset(&mut self, action: KeybindAction) {
        self.bindings[action as usize] = action.default_keycode();
    }

    /// Resets all 33 keybinds back to their vanilla 1.8.9 default keycodes.
    pub fn reset_all(&mut self) {
        *self = Self::new();
    }

    /// Returns all other actions sharing the same non-zero keycode as `action`.
    ///
    /// Matches `GuiKeyBindingList.KeyEntry.drawEntry` in 1.8.9: unbound keys
    /// (`keycode == 0`) never conflict with one another.
    pub fn conflicts(&self, action: KeybindAction) -> Vec<KeybindAction> {
        let code = self.get(action);
        if code == 0 {
            return Vec::new();
        }
        KeybindAction::ALL
            .into_iter()
            .filter(|&other| other != action && self.get(other) == code)
            .collect()
    }

    /// Returns `true` if any other action is bound to the same non-zero keycode.
    pub fn has_conflict(&self, action: KeybindAction) -> bool {
        let code = self.get(action);
        if code == 0 {
            return false;
        }
        KeybindAction::ALL
            .into_iter()
            .any(|other| other != action && self.get(other) == code)
    }

    /// Returns every non-zero keycode bound to two or more actions, along with
    /// all actions sharing that keycode in canonical [`KeybindAction::ALL`] order.
    pub fn all_conflicts(&self) -> Vec<(i32, Vec<KeybindAction>)> {
        let mut seen_codes: Vec<i32> = Vec::new();
        let mut result = Vec::new();
        for action in KeybindAction::ALL {
            let code = self.get(action);
            if code == 0 || seen_codes.contains(&code) {
                continue;
            }
            let group = self.actions_for_keycode(code);
            if group.len() >= 2 {
                seen_codes.push(code);
                result.push((code, group));
            }
        }
        result
    }

    /// Returns all actions currently bound to `keycode` (empty when `keycode == 0`).
    pub fn actions_for_keycode(&self, keycode: i32) -> Vec<KeybindAction> {
        if keycode == 0 {
            return Vec::new();
        }
        KeybindAction::ALL
            .into_iter()
            .filter(|&action| self.get(action) == keycode)
            .collect()
    }

    /// Returns the vanilla display string for the key currently bound to `action`.
    pub fn display_string(&self, action: KeybindAction) -> String {
        vanilla_key_display_string(self.get(action))
    }

    /// Rebinds `action` from a winit/DOM key name (e.g. `"KeyR"`, `"ShiftLeft"`, `"Mouse4"`).
    /// Returns `true` if `key_name` mapped to a valid LWJGL 2 keycode and the binding was updated.
    pub fn rebind_winit_key(&mut self, action: KeybindAction, key_name: &str) -> bool {
        if let Some(code) = winit_key_to_lwjgl(key_name) {
            self.rebind(action, code);
            true
        } else {
            false
        }
    }

    /// Returns the canonical winit/DOM key name currently bound to `action`, if mapped.
    pub fn winit_key_name(&self, action: KeybindAction) -> Option<&'static str> {
        lwjgl_to_winit_key(self.get(action))
    }

    /// Returns `true` if `key_name` (winit/DOM name) matches the non-zero keycode bound to `action`.
    pub fn matches_winit_key(&self, action: KeybindAction, key_name: &str) -> bool {
        let bound = self.get(action);
        bound != 0 && winit_key_to_lwjgl(key_name) == Some(bound)
    }

    /// Returns all actions currently bound to the given winit/DOM `key_name`.
    pub fn actions_for_winit_key(&self, key_name: &str) -> Vec<KeybindAction> {
        match winit_key_to_lwjgl(key_name) {
            Some(code) => self.actions_for_keycode(code),
            None => Vec::new(),
        }
    }

    /// Iterates over all 33 `(KeybindAction, keycode)` pairs in canonical
    /// `GameSettings.keyBindings` order.
    pub fn iter(&self) -> impl Iterator<Item = (KeybindAction, i32)> + '_ {
        KeybindAction::ALL
            .into_iter()
            .map(|action| (action, self.get(action)))
    }

    /// Serializes all 33 keybinds to vanilla 1.8.9 `options.txt` lines
    /// (`key_key.<name>:<keycode>\n`) in exact `GameSettings.keyBindings` order.
    pub fn to_options_txt(&self) -> String {
        let mut out = String::with_capacity(KeybindAction::COUNT * 28);
        for action in KeybindAction::ALL {
            let _ = writeln!(out, "{}:{}", action.options_key(), self.get(action));
        }
        out
    }

    /// Parses `key_key.*:<i32>` lines from an `options.txt` document and
    /// overlays valid bindings onto `self`, skipping non-keybind or malformed
    /// lines just like `GameSettings.loadOptions()`.
    pub fn parse_options_txt_into(&mut self, text: &str) {
        for raw_line in text.lines() {
            let line = raw_line.trim_end_matches('\r');
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            if let Some(action) = KeybindAction::from_options_key(key)
                && let Ok(code) = value.trim().parse::<i32>()
            {
                self.rebind(action, code);
            }
        }
    }

    /// Parses an `options.txt` document starting from vanilla 1.8.9 defaults
    /// and overlaying every valid `key_key.*:<i32>` entry.
    pub fn from_options_txt(text: &str) -> Self {
        let mut map = Self::new();
        map.parse_options_txt_into(text);
        map
    }
}

/// Runtime keybind press/click tracker mirroring `net.minecraft.client.settings.KeyBinding`
/// (`pressed` + `pressTime` queue, `onTick`, `setKeyBindState`, `isPressed`, `unPressAllKeys`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeybindInputState {
    pressed: [bool; KeybindAction::COUNT],
    press_time: [u32; KeybindAction::COUNT],
}

impl Default for KeybindInputState {
    fn default() -> Self {
        Self::new()
    }
}

impl KeybindInputState {
    pub const fn new() -> Self {
        Self {
            pressed: [false; KeybindAction::COUNT],
            press_time: [0; KeybindAction::COUNT],
        }
    }

    /// Mirrors `KeyBinding.setKeyBindState(int keyCode, boolean pressed)`.
    pub fn set_key_bind_state(&mut self, keybinds: &KeybindMap, keycode: i32, is_pressed: bool) {
        if keycode == 0 {
            return;
        }
        for action in KeybindAction::ALL {
            if keybinds.get(action) == keycode {
                self.pressed[action as usize] = is_pressed;
            }
        }
    }

    /// Mirrors `KeyBinding.onTick(int keyCode)` (increments click queue on keydown).
    pub fn on_tick(&mut self, keybinds: &KeybindMap, keycode: i32) {
        if keycode == 0 {
            return;
        }
        for action in KeybindAction::ALL {
            if keybinds.get(action) == keycode {
                self.press_time[action as usize] =
                    self.press_time[action as usize].saturating_add(1);
            }
        }
    }

    /// Mirrors `KeyBinding.isKeyDown()`.
    #[inline]
    pub const fn is_key_down(&self, action: KeybindAction) -> bool {
        self.pressed[action as usize]
    }

    /// Mirrors `KeyBinding.isPressed()`: consumes one queued press and returns `true`.
    #[inline]
    pub fn is_pressed(&mut self, action: KeybindAction) -> bool {
        let count = &mut self.press_time[action as usize];
        if *count == 0 {
            false
        } else {
            *count -= 1;
            true
        }
    }

    /// Mirrors `KeyBinding.unPressAllKeys()`.
    pub fn unpress_all(&mut self) {
        self.pressed = [false; KeybindAction::COUNT];
        self.press_time = [0; KeybindAction::COUNT];
    }
}

// 1.8.9 F3 Debug Chord Dispatcher

/// Default `F3+C` hold duration (6 seconds) required to trigger a manual debug
/// crash (`Minecraft.java:1434`, `debugCrashKeyPressTime >= 6000L`).
pub const DEBUG_CRASH_HOLD_MS: u64 = 6_000;

/// Original 1.8.9 `Minecraft.java` `debugCrashKeyPressTime` threshold (`6000L` ms).
pub const DEBUG_CRASH_HOLD_MS_VANILLA_1_8_9: u64 = 6_000;

/// Actions dispatched by the F3 debug chord state machine (`Minecraft.java:1433-1515`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum F3ChordAction {
    /// `F3` pressed -> immediately toggles `gameSettings.showDebugInfo` (`Minecraft.java:1511-1515`).
    ToggleDebugHud {
        /// `Shift+F3` -> `gameSettings.showDebugProfilerChart`
        profiler_chart: bool,
        /// `Alt+F3` -> `gameSettings.showLagometer`
        lagometer: bool,
    },
    /// `F3+A` -> `renderGlobal.loadRenderers()` (silent in 1.8.9).
    ReloadChunks,
    /// `F3+B` -> `renderManager.setDebugBoundingBox(...)` (silent in 1.8.9).
    ToggleEntityHitboxes,
    /// `F3+D` -> Clear chat history (`ingameGUI.getChatGUI().clearChatMessages()`).
    ClearChat,
    /// `F3+F` (`+1`) / `F3+Shift+F` (`-1`) -> adjust render distance (silent in 1.8.9).
    CycleRenderDistance(i8),
    /// `F3+H` -> toggle `advancedItemTooltips` (silent in 1.8.9).
    ToggleAdvancedTooltips,
    /// `F3+P` -> toggle `pauseOnLostFocus` (silent in 1.8.9).
    TogglePauseOnLostFocus,
    /// `F3+S` -> `refreshResources()` (silent in 1.8.9).
    ReloadSoundAndResources,
    /// `F3+T` -> `refreshResources()` (silent in 1.8.9).
    ReloadResources,
    /// Retained for API compatibility; vanilla 1.8.9 does not emit a chat warning on `F3+C` press.
    DebugCrashWarning,
    /// Retained for API compatibility; vanilla 1.8.9 does not copy coordinates on early `F3+C` release.
    CopyDebugCoords,
    /// `F3+C` held continuously for 6 seconds (`6_000` ms) -> trigger manual debug crash.
    TriggerDebugCrash,
}

impl F3ChordAction {
    /// Returns the vanilla 1.8.9 static feedback string, if any.
    ///
    /// Vanilla 1.8.9 (`Minecraft.java:1433-1515`) does not print `[Debug]:` chat messages
    /// for F3 chords (those were added in 1.10+); only `TriggerDebugCrash` carries the
    /// vanilla crash report title `"Manually triggered debug crash"`.
    pub const fn static_feedback(self) -> Option<&'static str> {
        match self {
            Self::TriggerDebugCrash => Some("Manually triggered debug crash"),
            Self::ToggleDebugHud { .. }
            | Self::ReloadChunks
            | Self::ToggleEntityHitboxes
            | Self::ClearChat
            | Self::CycleRenderDistance(_)
            | Self::ToggleAdvancedTooltips
            | Self::TogglePauseOnLostFocus
            | Self::ReloadSoundAndResources
            | Self::ReloadResources
            | Self::DebugCrashWarning
            | Self::CopyDebugCoords => None,
        }
    }

    /// Returns vanilla 1.8.9 toggle feedback for F3 chords (`None` in 1.8.9, since
    /// `[Debug]:` chat messages were added in 1.10+).
    pub fn toggle_feedback(self, _enabled: bool) -> Option<&'static str> {
        self.static_feedback()
    }

    /// Formats the render distance string (retained for API compatibility; vanilla 1.8.9
    /// `F3+F` does not print a chat message).
    pub fn render_distance_feedback(new_render_distance: u8) -> String {
        format!("RenderDistance: {new_render_distance}")
    }
}

/// Applies a `CycleRenderDistance(delta)` step clamped to `[min_chunks, max_chunks]`
/// (vanilla 1.8.9 uses `min = 2`, `max = 16` or `32` on 64-bit JVMs).
#[cfg(test)]
#[inline]
fn cycle_render_distance(current: u8, delta: i8, min_chunks: u8, max_chunks: u8) -> u8 {
    let next = i16::from(current) + i16::from(delta);
    next.clamp(i16::from(min_chunks), i16::from(max_chunks)) as u8
}

/// Stateful 1.8.9 F3 debug chord dispatcher implementing `actionKeyF3` release
/// suppression and `F3+C` timed crash / coordinate-copy handling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct F3ChordState {
    f3_down: bool,
    action_key_f3: bool,
    lshift_down: bool,
    rshift_down: bool,
    lalt_down: bool,
    ralt_down: bool,
    c_down: bool,
    debug_crash_press_time_ms: Option<u64>,
    debug_crash_hold_ms: u64,
}

impl Default for F3ChordState {
    fn default() -> Self {
        Self::new()
    }
}

impl F3ChordState {
    /// Creates a new [`F3ChordState`] with the default 10-second `F3+C` crash
    /// hold threshold ([`DEBUG_CRASH_HOLD_MS`]).
    pub const fn new() -> Self {
        Self::with_crash_hold_ms(DEBUG_CRASH_HOLD_MS)
    }

    /// Creates a new [`F3ChordState`] with a custom `F3+C` hold threshold in
    /// milliseconds (e.g. [`DEBUG_CRASH_HOLD_MS_VANILLA_1_8_9`] = `6_000`).
    pub const fn with_crash_hold_ms(debug_crash_hold_ms: u64) -> Self {
        Self {
            f3_down: false,
            action_key_f3: false,
            lshift_down: false,
            rshift_down: false,
            lalt_down: false,
            ralt_down: false,
            c_down: false,
            debug_crash_press_time_ms: None,
            debug_crash_hold_ms,
        }
    }

    /// Returns `true` while F3 is held down.
    #[inline]
    pub const fn is_f3_down(&self) -> bool {
        self.f3_down
    }

    /// Returns `true` if an F3 chord has fired during the current F3 hold,
    /// meaning releasing F3 will suppress toggling the debug HUD.
    #[inline]
    pub const fn action_key_f3(&self) -> bool {
        self.action_key_f3
    }

    /// Returns `true` if either Left Shift or Right Shift is currently held.
    #[inline]
    pub const fn is_shift_down(&self) -> bool {
        self.lshift_down || self.rshift_down
    }

    /// Returns `true` if either Left Alt or Right Alt is currently held.
    #[inline]
    pub const fn is_alt_down(&self) -> bool {
        self.lalt_down || self.ralt_down
    }

    /// Returns the timestamp (in milliseconds) when the current `F3+C` hold started, if active.
    #[inline]
    pub const fn debug_crash_press_time_ms(&self) -> Option<u64> {
        self.debug_crash_press_time_ms
    }

    /// Returns the configured `F3+C` crash hold duration in milliseconds.
    #[inline]
    pub const fn debug_crash_hold_ms(&self) -> u64 {
        self.debug_crash_hold_ms
    }

    /// Resets all held-key and chord state (e.g. when the game loses window
    /// focus or opens a modal GUI screen).
    pub fn reset(&mut self) {
        self.f3_down = false;
        self.action_key_f3 = false;
        self.lshift_down = false;
        self.rshift_down = false;
        self.lalt_down = false;
        self.ralt_down = false;
        self.c_down = false;
        self.debug_crash_press_time_ms = None;
    }

    /// Processes a single LWJGL 2 keyboard press/release event at `now_ms`, matching
    /// vanilla Minecraft 1.8.9 `Minecraft.java:1433-1515`:
    ///
    /// - Pressing `F3` immediately toggles the debug HUD (`ToggleDebugHud`) with the
    ///   current Shift (`profiler_chart`) and Alt (`lagometer`) modifier state.
    /// - Pressing a chord key (`A`, `B`, `D`, `F`, `H`, `P`, `S`, `T`) while `F3` is
    ///   held dispatches the corresponding [`F3ChordAction`].
    /// - Holding `F3+C` continuously for `debug_crash_hold_ms` (`6_000` ms default)
    ///   emits [`F3ChordAction::TriggerDebugCrash`]; releasing early cancels silently
    ///   (no 1.13+ `CopyDebugCoords` and no 1.10+ chat warning).
    pub fn on_key_event(
        &mut self,
        keycode: i32,
        pressed: bool,
        is_repeat: bool,
        now_ms: u64,
    ) -> Option<F3ChordAction> {
        // Track modifier state regardless of repeat flag.
        match keycode {
            x if x == LwjglKey::LShift.code() => self.lshift_down = pressed,
            x if x == LwjglKey::RShift.code() => self.rshift_down = pressed,
            x if x == LwjglKey::LMenu.code() => self.lalt_down = pressed,
            x if x == LwjglKey::RMenu.code() => self.ralt_down = pressed,
            _ => {}
        }

        // Handle F3 press and release (Minecraft.java:1433-1443, 1511-1515).
        if keycode == LwjglKey::F3.code() {
            if pressed {
                if !is_repeat && !self.f3_down {
                    self.f3_down = true;
                    self.action_key_f3 = false;
                    // If C was already held before F3 went down, arm the 6s crash timer.
                    if self.c_down && self.debug_crash_press_time_ms.is_none() {
                        self.debug_crash_press_time_ms = Some(now_ms);
                    }
                    // Vanilla 1.8.9 toggles the debug HUD immediately on F3 key press.
                    return Some(F3ChordAction::ToggleDebugHud {
                        profiler_chart: self.is_shift_down(),
                        lagometer: self.is_alt_down(),
                    });
                }
                return self.tick(now_ms);
            }

            // F3 released: check if F3+C already met the crash threshold, else cancel silently.
            let active_crash_start = self.debug_crash_press_time_ms.take();
            self.f3_down = false;
            self.action_key_f3 = false;

            if let Some(start_ms) = active_crash_start
                && now_ms.saturating_sub(start_ms) >= self.debug_crash_hold_ms
            {
                return Some(F3ChordAction::TriggerDebugCrash);
            }
            return None;
        }

        // Handle C press/release for F3+C 6-second hold-to-crash (Minecraft.java:1433-1443).
        if keycode == LwjglKey::C.code() {
            if pressed {
                self.c_down = true;
                if self.f3_down && !is_repeat && self.debug_crash_press_time_ms.is_none() {
                    self.action_key_f3 = true;
                    self.debug_crash_press_time_ms = Some(now_ms);
                    return None;
                }
                return self.tick(now_ms);
            } else {
                self.c_down = false;
                if let Some(start_ms) = self.debug_crash_press_time_ms.take()
                    && now_ms.saturating_sub(start_ms) >= self.debug_crash_hold_ms
                {
                    return Some(F3ChordAction::TriggerDebugCrash);
                }
                return None;
            }
        }

        // Ignore key releases and OS key repeats for remaining F3 chords.
        if !pressed || is_repeat || !self.f3_down {
            return None;
        }

        let action = match LwjglKey::from_code(keycode) {
            Some(LwjglKey::A) => Some(F3ChordAction::ReloadChunks),
            Some(LwjglKey::B) => Some(F3ChordAction::ToggleEntityHitboxes),
            Some(LwjglKey::D) => Some(F3ChordAction::ClearChat),
            Some(LwjglKey::F) => Some(F3ChordAction::CycleRenderDistance(if self.is_shift_down() {
                -1
            } else {
                1
            })),
            Some(LwjglKey::H) => Some(F3ChordAction::ToggleAdvancedTooltips),
            Some(LwjglKey::P) => Some(F3ChordAction::TogglePauseOnLostFocus),
            Some(LwjglKey::S) => Some(F3ChordAction::ReloadSoundAndResources),
            Some(LwjglKey::T) => Some(F3ChordAction::ReloadResources),
            _ => None,
        };

        if action.is_some() {
            self.action_key_f3 = true;
        }
        action
    }

    /// Convenience wrapper around [`Self::on_key_event`] taking a typed [`LwjglKey`].
    #[inline]
    pub fn on_key(
        &mut self,
        key: LwjglKey,
        pressed: bool,
        is_repeat: bool,
        now_ms: u64,
    ) -> Option<F3ChordAction> {
        self.on_key_event(key.code(), pressed, is_repeat, now_ms)
    }

    /// Advances time-based F3 chord checks (specifically the `F3+C` hold timer).
    /// Call once per client tick or frame with monotonic millisecond time `now_ms`.
    pub fn tick(&mut self, now_ms: u64) -> Option<F3ChordAction> {
        if let Some(start_ms) = self.debug_crash_press_time_ms {
            if !self.f3_down || !self.c_down {
                self.debug_crash_press_time_ms = None;
                return None;
            }
            if now_ms.saturating_sub(start_ms) >= self.debug_crash_hold_ms {
                self.debug_crash_press_time_ms = None;
                return Some(F3ChordAction::TriggerDebugCrash);
            }
        }
        None
    }
}
