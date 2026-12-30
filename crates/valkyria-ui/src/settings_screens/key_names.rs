//! Keyboard codes, Winit aliases and Minecraft mouse labels for the Controls screen.
//! Put the canonical display name first so parsing and display cannot drift.

macro_rules! keyboard {
    ($($code:literal => $name:literal $(| $alias:literal)*,)+) => {
        fn keyboard_code(name: &str) -> Option<i32> {
            match name {
                $($name $(| $alias)* => Some($code),)+
                _ => None,
            }
        }

        fn keyboard_name(code: i32) -> Option<&'static str> {
            match code {
                $($code => Some($name),)+
                _ => None,
            }
        }
    };
}

keyboard! {
    0 => "NONE" | "UNBOUND",
    1 => "ESCAPE" | "ESC",
    2 => "1",
    3 => "2",
    4 => "3",
    5 => "4",
    6 => "5",
    7 => "6",
    8 => "7",
    9 => "8",
    10 => "9",
    11 => "0",
    12 => "MINUS" | "-",
    13 => "EQUALS" | "EQUAL" | "=",
    14 => "BACK" | "BACKSPACE",
    15 => "TAB",
    16 => "Q",
    17 => "W",
    18 => "E",
    19 => "R",
    20 => "T",
    21 => "Y",
    22 => "U",
    23 => "I",
    24 => "O",
    25 => "P",
    26 => "LBRACKET" | "BRACKETLEFT" | "[",
    27 => "RBRACKET" | "BRACKETRIGHT" | "]",
    28 => "RETURN" | "ENTER",
    29 => "LCONTROL" | "CONTROLLEFT" | "LCTRL" | "CTRL",
    30 => "A",
    31 => "S",
    32 => "D",
    33 => "F",
    34 => "G",
    35 => "H",
    36 => "J",
    37 => "K",
    38 => "L",
    39 => "SEMICOLON" | ";",
    40 => "APOSTROPHE" | "QUOTE" | "'",
    41 => "GRAVE" | "BACKQUOTE" | "`",
    42 => "LSHIFT" | "SHIFTLEFT" | "SHIFT",
    43 => "BACKSLASH" | "\\",
    44 => "Z",
    45 => "X",
    46 => "C",
    47 => "V",
    48 => "B",
    49 => "N",
    50 => "M",
    51 => "COMMA" | ",",
    52 => "PERIOD" | ".",
    53 => "SLASH" | "/",
    54 => "RSHIFT" | "SHIFTRIGHT",
    55 => "MULTIPLY" | "NUMPADMULTIPLY",
    56 => "LMENU" | "ALTLEFT" | "LALT" | "ALT",
    57 => "SPACE",
    58 => "CAPITAL" | "CAPSLOCK",
    59 => "F1",
    60 => "F2",
    61 => "F3",
    62 => "F4",
    63 => "F5",
    64 => "F6",
    65 => "F7",
    66 => "F8",
    67 => "F9",
    68 => "F10",
    69 => "NUMLOCK",
    70 => "SCROLL" | "SCROLLLOCK",
    71 => "NUMPAD7",
    72 => "NUMPAD8",
    73 => "NUMPAD9",
    74 => "SUBTRACT" | "NUMPADSUBTRACT",
    75 => "NUMPAD4",
    76 => "NUMPAD5",
    77 => "NUMPAD6",
    78 => "ADD" | "NUMPADADD",
    79 => "NUMPAD1",
    80 => "NUMPAD2",
    81 => "NUMPAD3",
    82 => "NUMPAD0",
    83 => "DECIMAL" | "NUMPADDECIMAL",
    87 => "F11",
    88 => "F12",
    100 => "F13",
    101 => "F14",
    102 => "F15",
    103 => "F16",
    104 => "F17",
    105 => "F18",
    113 => "F19",
    141 => "NUMPADEQUALS" | "NUMPADEQUAL",
    156 => "NUMPADENTER",
    157 => "RCONTROL" | "CONTROLRIGHT" | "RCTRL",
    181 => "DIVIDE" | "NUMPADDIVIDE",
    183 => "SYSRQ" | "PRINTSCREEN",
    184 => "RMENU" | "ALTRIGHT" | "RALT",
    197 => "PAUSE",
    199 => "HOME",
    200 => "UP" | "ARROWUP",
    201 => "PRIOR" | "PAGEUP",
    203 => "LEFT" | "ARROWLEFT",
    205 => "RIGHT" | "ARROWRIGHT",
    207 => "END",
    208 => "DOWN" | "ARROWDOWN",
    209 => "NEXT" | "PAGEDOWN",
    210 => "INSERT",
    211 => "DELETE",
    219 => "LMETA" | "SUPERLEFT" | "METALEFT",
    220 => "RMETA" | "SUPERRIGHT" | "METARIGHT",
}

/// Parses an LWJGL 2 key name, winit `KeyCode` name, or mouse button label into a vanilla
/// 1.8.9 LWJGL 2 keycode (`0` = NONE, `< 0` = mouse button `-100 + btn`).
pub fn parse_lwjgl_key(key_name: &str) -> Option<i32> {
    let trimmed = key_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    let normalized = upper
        .strip_prefix("KEY")
        .filter(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_alphabetic())
        .or_else(|| {
            upper
                .strip_prefix("DIGIT")
                .filter(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
        })
        .unwrap_or(&upper);

    if let Some(rest) = normalized
        .strip_prefix("BUTTON ")
        .or_else(|| normalized.strip_prefix("BUTTON"))
        && let Ok(btn_one_based) = rest.trim().parse::<i32>()
        && btn_one_based >= 1
    {
        return Some(btn_one_based - 101);
    }
    if let Some(rest) = normalized.strip_prefix("KEY_")
        && let Ok(code) = rest.parse::<i32>()
    {
        return Some(code);
    }

    if let Some(code) = keyboard_code(normalized) {
        return Some(code);
    }
    let code = match normalized {
        "LMB" | "MOUSE0" | "MOUSELEFT" => -100,
        "RMB" | "MOUSE1" | "MOUSERIGHT" => -99,
        "MMB" | "MOUSE2" | "MOUSEMIDDLE" => -98,
        _ => {
            let mut chars = trimmed.chars();
            if let (Some(ch), None) = (chars.next(), chars.next())
                && ch.is_ascii_graphic()
            {
                256 + (ch.to_ascii_uppercase() as i32)
            } else {
                return None;
            }
        }
    };
    Some(code)
}

/// Formats an LWJGL 2 keycode identically to vanilla `GameSettings.getKeyDisplayString(int)`.
pub fn format_lwjgl_key(key_code: i32) -> String {
    if key_code < 0 {
        return format!("Button {}", key_code + 101);
    }
    if key_code >= 256 {
        return char::from_u32((key_code - 256) as u32)
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| format!("KEY_{key_code}"));
    }
    keyboard_name(key_code)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("KEY_{key_code}"))
}

#[test]
fn canonical_keyboard_labels_and_unknown_codes_round_trip() {
    for code in 0..256 {
        assert_eq!(parse_lwjgl_key(&format_lwjgl_key(code)), Some(code));
    }
    for (alias, name) in [("KeyQ", "Q"), ("Digit0", "0"), ("CTRL", "LCONTROL"), ("NumpadAdd", "ADD")] {
        assert_eq!(format_lwjgl_key(parse_lwjgl_key(alias).unwrap()), name);
    }
}
