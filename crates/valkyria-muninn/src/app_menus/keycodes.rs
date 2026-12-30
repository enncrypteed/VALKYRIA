//! Physical keys used by the controls menu.
use valkyria_settings::{LwjglKey, WINIT_KEY_MAPPINGS};
use valkyria_ui::settings_screens::format_lwjgl_key;

/// Accept the canonical LWJGL and winit spellings plus the menu's Meta aliases.
fn keyboard_names(name: &str) -> Option<(&'static str, &'static str)> {
    let name = match name {
        "METALEFT" => "LMETA",
        "METARIGHT" => "RMETA",
        other => other,
    };
    WINIT_KEY_MAPPINGS.iter().find_map(|&(code, winit)| {
        let key = LwjglKey::from_code(code)?;
        // These keys have settings entries but the menu has no physical binding for them.
        if code <= 0 || matches!(key, LwjglKey::Apps | LwjglKey::NumpadComma) {
            return None;
        }
        let lwjgl = key.name();
        (name == lwjgl || winit.eq_ignore_ascii_case(name)).then_some((lwjgl, winit))
    })
}

pub(crate) fn lwjgl_name_to_winit_code(name: &str) -> &'static str {
    // The menu counts mouse buttons from one, winit from zero.
    match name.trim().to_ascii_uppercase().as_str() {
        "BUTTON 1" | "LMB" | "MOUSE0" | "MOUSELEFT" => "Mouse0",
        "BUTTON 2" | "RMB" | "MOUSE1" | "MOUSERIGHT" => "Mouse1",
        "BUTTON 3" | "MMB" | "MOUSE2" | "MOUSEMIDDLE" => "Mouse2",
        "BUTTON 4" | "MOUSE3" => "Mouse3",
        "BUTTON 5" | "MOUSE4" => "Mouse4",
        "ESC" => "Escape",
        other => keyboard_names(other).map_or("", |(_, winit)| winit),
    }
}

#[cfg(test)]
pub(crate) fn winit_code_to_lwjgl_name(code: &str) -> &'static str {
    match code.trim().to_ascii_uppercase().as_str() {
        "MOUSE0" | "LMB" => "Button 1",
        "MOUSE1" | "RMB" => "Button 2",
        "MOUSE2" | "MMB" => "Button 3",
        "MOUSE3" => "Button 4",
        "MOUSE4" => "Button 5",
        other => keyboard_names(other).map_or("NONE", |(lwjgl, _)| lwjgl),
    }
}

pub(crate) fn lwjgl_keycode_to_winit_code(key_code: i32) -> &'static str {
    lwjgl_name_to_winit_code(&format_lwjgl_key(key_code))
}

#[test]
fn menu_key_aliases_keep_their_legacy_mapping() {
    for &(code, name) in WINIT_KEY_MAPPINGS {
        let key = LwjglKey::from_code(code).unwrap();
        if code <= 0 || matches!(key, LwjglKey::Apps | LwjglKey::NumpadComma) {
            continue;
        }
        assert_eq!(lwjgl_name_to_winit_code(key.name()), name);
        assert_eq!(winit_code_to_lwjgl_name(name), key.name());
    }
    assert_eq!(lwjgl_name_to_winit_code(" mouse4 "), "Mouse4");
    assert_eq!(lwjgl_name_to_winit_code("ESC"), "Escape");
    assert_eq!(winit_code_to_lwjgl_name("esc"), "NONE");
    assert_eq!(lwjgl_name_to_winit_code("MetaLeft"), "SuperLeft");
    assert_eq!(winit_code_to_lwjgl_name("MetaRight"), "RMETA");
    assert_eq!(lwjgl_name_to_winit_code("ContextMenu"), "");
    assert_eq!(winit_code_to_lwjgl_name("NumpadComma"), "NONE");
}
