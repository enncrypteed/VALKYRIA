//! Keyboard scan codes and mouse buttons used by options.txt.
//! Negative codes represent mouse buttons, and zero means unbound.

// Keep wire IDs, canonical names, winit names and display labels in the same
// order. Some LWJGL keys have no winit counterpart or public numeric alias.
macro_rules! key_table {
    ($($key:ident = $code:literal, $name:literal $(, $winit:literal)?
        $(=> $label:literal)? $(as $alias:ident)?;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(i32)]
        pub enum LwjglKey {
            $($key = $code,)+
        }

        impl LwjglKey {
            pub const ALL: &'static [(Self, &'static str)] = &[
                $((Self::$key, $name),)+
            ];

            pub const fn from_code(code: i32) -> Option<Self> {
                match code {
                    $($code => Some(Self::$key),)+
                    _ => None,
                }
            }

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$key => $name,)+
                }
            }
        }

        $($(pub const $alias: i32 = $code;)?)+

        pub const ALL_KEYCODES: &[(i32, &str)] = &[
            $($(($code, $label),)?)+
        ];

        pub const WINIT_KEY_MAPPINGS: &[(i32, &str)] = &[
            $($(($code, $winit),)?)+
        ];
    };
}

key_table! {
    MouseLeft = -100, "LMB", "MouseLeft" => "LMB" as MOUSE_LEFT;
    MouseRight = -99, "RMB", "MouseRight" => "RMB" as MOUSE_RIGHT;
    MouseMiddle = -98, "MMB", "MouseMiddle" => "MMB" as MOUSE_MIDDLE;
    Mouse4 = -97, "MOUSE4", "Mouse4" => "Mouse4" as MOUSE_4;
    Mouse5 = -96, "MOUSE5", "Mouse5" => "Mouse5" as MOUSE_5;
    Mouse6 = -95, "MOUSE6", "Mouse6" => "Mouse6";
    Mouse7 = -94, "MOUSE7", "Mouse7" => "Mouse7";
    Mouse8 = -93, "MOUSE8", "Mouse8" => "Mouse8";

    None = 0, "NONE", "None" => "None" as KEY_NONE;
    Escape = 1, "ESCAPE", "Escape" => "Esc" as KEY_ESCAPE;
    Key1 = 2, "1", "Digit1" => "1" as KEY_1;
    Key2 = 3, "2", "Digit2" => "2" as KEY_2;
    Key3 = 4, "3", "Digit3" => "3" as KEY_3;
    Key4 = 5, "4", "Digit4" => "4" as KEY_4;
    Key5 = 6, "5", "Digit5" => "5" as KEY_5;
    Key6 = 7, "6", "Digit6" => "6" as KEY_6;
    Key7 = 8, "7", "Digit7" => "7" as KEY_7;
    Key8 = 9, "8", "Digit8" => "8" as KEY_8;
    Key9 = 10, "9", "Digit9" => "9" as KEY_9;
    Key0 = 11, "0", "Digit0" => "0" as KEY_0;
    Minus = 12, "MINUS", "Minus" => "-" as KEY_MINUS;
    Equals = 13, "EQUALS", "Equal" => "=" as KEY_EQUALS;
    Back = 14, "BACK", "Backspace" => "Backspace" as KEY_BACKSPACE;
    Tab = 15, "TAB", "Tab" => "Tab" as KEY_TAB;
    Q = 16, "Q", "KeyQ" => "Q" as KEY_Q;
    W = 17, "W", "KeyW" => "W" as KEY_W;
    E = 18, "E", "KeyE" => "E" as KEY_E;
    R = 19, "R", "KeyR" => "R" as KEY_R;
    T = 20, "T", "KeyT" => "T" as KEY_T;
    Y = 21, "Y", "KeyY" => "Y" as KEY_Y;
    U = 22, "U", "KeyU" => "U" as KEY_U;
    I = 23, "I", "KeyI" => "I" as KEY_I;
    O = 24, "O", "KeyO" => "O" as KEY_O;
    P = 25, "P", "KeyP" => "P" as KEY_P;
    LBracket = 26, "LBRACKET", "BracketLeft" => "[" as KEY_LBRACKET;
    RBracket = 27, "RBRACKET", "BracketRight" => "]" as KEY_RBRACKET;
    Return = 28, "RETURN", "Enter" => "Enter" as KEY_RETURN;
    LControl = 29, "LCONTROL", "ControlLeft" => "LCtrl" as KEY_LCONTROL;
    A = 30, "A", "KeyA" => "A" as KEY_A;
    S = 31, "S", "KeyS" => "S" as KEY_S;
    D = 32, "D", "KeyD" => "D" as KEY_D;
    F = 33, "F", "KeyF" => "F" as KEY_F;
    G = 34, "G", "KeyG" => "G" as KEY_G;
    H = 35, "H", "KeyH" => "H" as KEY_H;
    J = 36, "J", "KeyJ" => "J" as KEY_J;
    K = 37, "K", "KeyK" => "K" as KEY_K;
    L = 38, "L", "KeyL" => "L" as KEY_L;
    Semicolon = 39, "SEMICOLON", "Semicolon" => ";" as KEY_SEMICOLON;
    Apostrophe = 40, "APOSTROPHE", "Quote" => "'" as KEY_APOSTROPHE;
    Grave = 41, "GRAVE", "Backquote" => "`" as KEY_GRAVE;
    LShift = 42, "LSHIFT", "ShiftLeft" => "LShift" as KEY_LSHIFT;
    Backslash = 43, "BACKSLASH", "Backslash" => "\\" as KEY_BACKSLASH;
    Z = 44, "Z", "KeyZ" => "Z" as KEY_Z;
    X = 45, "X", "KeyX" => "X" as KEY_X;
    C = 46, "C", "KeyC" => "C" as KEY_C;
    V = 47, "V", "KeyV" => "V" as KEY_V;
    B = 48, "B", "KeyB" => "B" as KEY_B;
    N = 49, "N", "KeyN" => "N" as KEY_N;
    M = 50, "M", "KeyM" => "M" as KEY_M;
    Comma = 51, "COMMA", "Comma" => "," as KEY_COMMA;
    Period = 52, "PERIOD", "Period" => "." as KEY_PERIOD;
    Slash = 53, "SLASH", "Slash" => "/" as KEY_SLASH;
    RShift = 54, "RSHIFT", "ShiftRight" => "RShift" as KEY_RSHIFT;
    Multiply = 55, "MULTIPLY", "NumpadMultiply" => "Numpad*" as KEY_MULTIPLY;
    LMenu = 56, "LMENU", "AltLeft" => "LAlt" as KEY_LMENU;
    Space = 57, "SPACE", "Space" => "Space" as KEY_SPACE;
    Capital = 58, "CAPITAL", "CapsLock" => "CapsLock" as KEY_CAPITAL;

    F1 = 59, "F1", "F1" => "F1" as KEY_F1;
    F2 = 60, "F2", "F2" => "F2" as KEY_F2;
    F3 = 61, "F3", "F3" => "F3" as KEY_F3;
    F4 = 62, "F4", "F4" => "F4" as KEY_F4;
    F5 = 63, "F5", "F5" => "F5" as KEY_F5;
    F6 = 64, "F6", "F6" => "F6" as KEY_F6;
    F7 = 65, "F7", "F7" => "F7" as KEY_F7;
    F8 = 66, "F8", "F8" => "F8" as KEY_F8;
    F9 = 67, "F9", "F9" => "F9" as KEY_F9;
    F10 = 68, "F10", "F10" => "F10" as KEY_F10;
    NumLock = 69, "NUMLOCK", "NumLock" => "NumLock" as KEY_NUMLOCK;
    Scroll = 70, "SCROLL", "ScrollLock" => "ScrollLock" as KEY_SCROLL;

    Numpad7 = 71, "NUMPAD7", "Numpad7" => "Numpad7" as KEY_NUMPAD7;
    Numpad8 = 72, "NUMPAD8", "Numpad8" => "Numpad8" as KEY_NUMPAD8;
    Numpad9 = 73, "NUMPAD9", "Numpad9" => "Numpad9" as KEY_NUMPAD9;
    Subtract = 74, "SUBTRACT", "NumpadSubtract" => "Numpad-" as KEY_SUBTRACT;
    Numpad4 = 75, "NUMPAD4", "Numpad4" => "Numpad4" as KEY_NUMPAD4;
    Numpad5 = 76, "NUMPAD5", "Numpad5" => "Numpad5" as KEY_NUMPAD5;
    Numpad6 = 77, "NUMPAD6", "Numpad6" => "Numpad6" as KEY_NUMPAD6;
    Add = 78, "ADD", "NumpadAdd" => "Numpad+" as KEY_ADD;
    Numpad1 = 79, "NUMPAD1", "Numpad1" => "Numpad1" as KEY_NUMPAD1;
    Numpad2 = 80, "NUMPAD2", "Numpad2" => "Numpad2" as KEY_NUMPAD2;
    Numpad3 = 81, "NUMPAD3", "Numpad3" => "Numpad3" as KEY_NUMPAD3;
    Numpad0 = 82, "NUMPAD0", "Numpad0" => "Numpad0" as KEY_NUMPAD0;
    Decimal = 83, "DECIMAL", "NumpadDecimal" => "Numpad." as KEY_DECIMAL;
    F11 = 87, "F11", "F11" => "F11" as KEY_F11;
    F12 = 88, "F12", "F12" => "F12" as KEY_F12;

    F13 = 100, "F13", "F13" => "F13" as KEY_F13;
    F14 = 101, "F14", "F14" => "F14" as KEY_F14;
    F15 = 102, "F15", "F15" => "F15" as KEY_F15;
    F16 = 103, "F16", "F16" => "F16" as KEY_F16;
    F17 = 104, "F17", "F17" => "F17" as KEY_F17;
    F18 = 105, "F18", "F18" => "F18" as KEY_F18;
    Kana = 112, "KANA";
    F19 = 113, "F19", "F19" => "F19" as KEY_F19;
    Convert = 121, "CONVERT";
    NoConvert = 123, "NOCONVERT";
    Yen = 125, "YEN";
    NumpadEquals = 141, "NUMPADEQUALS", "NumpadEqual" => "Numpad=" as KEY_NUMPADEQUALS;
    Circumflex = 144, "CIRCUMFLEX";
    At = 145, "AT";
    Colon = 146, "COLON";
    Underline = 147, "UNDERLINE";
    Kanji = 148, "KANJI";
    Stop = 149, "STOP";
    Ax = 150, "AX";
    Unlabeled = 151, "UNLABELED";
    NumpadEnter = 156, "NUMPADENTER", "NumpadEnter" => "NumpadEnter" as KEY_NUMPADENTER;

    RControl = 157, "RCONTROL", "ControlRight" => "RCtrl" as KEY_RCONTROL;
    Section = 167, "SECTION";
    NumpadComma = 179, "NUMPADCOMMA", "NumpadComma";
    Divide = 181, "DIVIDE", "NumpadDivide" => "Numpad/" as KEY_DIVIDE;
    SysRq = 183, "SYSRQ", "PrintScreen" => "PrintScreen" as KEY_SYSRQ;
    RMenu = 184, "RMENU", "AltRight" => "RAlt" as KEY_RMENU;
    Function = 196, "FUNCTION";
    Pause = 197, "PAUSE", "Pause" => "Pause" as KEY_PAUSE;

    Home = 199, "HOME", "Home" => "Home" as KEY_HOME;
    Up = 200, "UP", "ArrowUp" => "Up" as KEY_UP;
    Prior = 201, "PRIOR", "PageUp" => "PageUp" as KEY_PRIOR;
    Left = 203, "LEFT", "ArrowLeft" => "Left" as KEY_LEFT;
    Right = 205, "RIGHT", "ArrowRight" => "Right" as KEY_RIGHT;
    End = 207, "END", "End" => "End" as KEY_END;
    Down = 208, "DOWN", "ArrowDown" => "Down" as KEY_DOWN;
    Next = 209, "NEXT", "PageDown" => "PageDown" as KEY_NEXT;
    Insert = 210, "INSERT", "Insert" => "Insert" as KEY_INSERT;
    Delete = 211, "DELETE", "Delete" => "Delete" as KEY_DELETE;
    Clear = 218, "CLEAR";
    LMeta = 219, "LMETA", "SuperLeft" => "LMeta" as KEY_LMETA;
    RMeta = 220, "RMETA", "SuperRight" => "RMeta" as KEY_RMETA;
    Apps = 221, "APPS", "ContextMenu" => "Apps" as KEY_APPS;
    Power = 222, "POWER";
    Sleep = 223, "SLEEP";
}

/// Returns `true` if `keycode` encodes a mouse button (`-100..=-1`).
#[cfg(test)]
#[inline]
fn is_mouse_button(keycode: i32) -> bool {
    (-100..0).contains(&keycode)
}

/// Converts an LWJGL 2 mouse keycode (`-100..=-1`) to its 0-based mouse button
/// index (`0` = LMB, `1` = RMB, `2` = MMB, ...).
#[cfg(test)]
#[inline]
fn mouse_button_index(keycode: i32) -> Option<u8> {
    if is_mouse_button(keycode) {
        Some((keycode + 100) as u8)
    } else {
        None
    }
}

/// Converts a 0-based mouse button index (`0..=99`) into its 1.8.9 LWJGL 2 keycode (`-100..=-1`).
#[cfg(test)]
#[inline]
fn mouse_button_to_keycode(button_index: u8) -> Option<i32> {
    if button_index < 100 {
        Some(i32::from(button_index) - 100)
    } else {
        None
    }
}

/// Maps an LWJGL 2 keycode to its canonical readable name.
#[cfg(test)]
fn keycode_to_name(keycode: i32) -> Option<&'static str> {
    ALL_KEYCODES
        .iter()
        .find_map(|&(code, name)| (code == keycode).then_some(name))
}

/// Formats any LWJGL 2 keycode for display, falling back to `Mouse<N>` for
/// extra mouse buttons or `Key(<code)>` for unknown keyboard codes.
#[cfg(test)]
fn format_keycode(keycode: i32) -> String {
    if let Some(name) = keycode_to_name(keycode) {
        return name.to_string();
    }
    if let Some(idx) = mouse_button_index(keycode) {
        return format!("Mouse{}", usize::from(idx) + 1);
    }
    format!("Key({keycode})")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keybinds_and_chords::lwjgl_from_name as name_to_keycode;
    use std::collections::HashSet;

    #[test]
    fn canonical_table_has_unique_codes_and_names() {
        let mut codes = HashSet::new();
        let mut names = HashSet::new();
        for &(code, name) in ALL_KEYCODES {
            assert!(codes.insert(code), "duplicate keycode {code}");
            assert!(
                names.insert(name.to_ascii_uppercase()),
                "duplicate key name {name}"
            );
        }
    }

    #[test]
    fn all_lwjgl2_keycodes_roundtrip() {
        for &(code, name) in ALL_KEYCODES {
            assert_eq!(keycode_to_name(code), Some(name));
            assert_eq!(name_to_keycode(name), Some(code));
            assert_eq!(name_to_keycode(&name.to_ascii_lowercase()), Some(code));
            assert_eq!(name_to_keycode(&name.to_ascii_uppercase()), Some(code));
        }
    }

    #[test]
    fn common_vanilla_keybinds_map_as_expected() {
        let expected = [
            (17, "W"),
            (30, "A"),
            (31, "S"),
            (32, "D"),
            (57, "Space"),
            (42, "LShift"),
            (29, "LCtrl"),
            (18, "E"),
            (20, "T"),
            (15, "Tab"),
            (1, "Esc"),
            (2, "1"),
            (3, "2"),
            (4, "3"),
            (5, "4"),
            (6, "5"),
            (7, "6"),
            (8, "7"),
            (9, "8"),
            (10, "9"),
            (-100, "LMB"),
            (-99, "RMB"),
            (-98, "MMB"),
        ];
        for (code, name) in expected {
            assert_eq!(keycode_to_name(code), Some(name));
            assert_eq!(name_to_keycode(name), Some(code));
        }
    }

    #[test]
    fn aliases_and_mouse_helpers_work() {
        assert_eq!(name_to_keycode("Escape"), Some(KEY_ESCAPE));
        assert_eq!(name_to_keycode("LControl"), Some(KEY_LCONTROL));
        assert_eq!(name_to_keycode("Return"), Some(KEY_RETURN));
        assert_eq!(name_to_keycode("Button1"), Some(MOUSE_LEFT));
        assert_eq!(name_to_keycode("Mouse2"), Some(MOUSE_RIGHT));
        assert_eq!(name_to_keycode("Mouse3"), Some(MOUSE_MIDDLE));
        assert_eq!(name_to_keycode("Mouse12"), Some(-89));
        assert_eq!(format_keycode(-89), "Mouse12");
        assert_eq!(format_keycode(250), "Key(250)");

        assert!(is_mouse_button(-100));
        assert!(is_mouse_button(-1));
        assert!(!is_mouse_button(0));
        assert!(!is_mouse_button(17));
        assert_eq!(mouse_button_index(-100), Some(0));
        assert_eq!(mouse_button_index(-99), Some(1));
        assert_eq!(mouse_button_index(-98), Some(2));
        assert_eq!(mouse_button_to_keycode(0), Some(-100));
        assert_eq!(mouse_button_to_keycode(1), Some(-99));
        assert_eq!(mouse_button_to_keycode(2), Some(-98));
        assert_eq!(mouse_button_to_keycode(100), None);
    }
}
