use super::*;
use std::collections::HashSet;

// LWJGL2 Scancode Mapping Tests

#[test]
fn lwjgl2_table_has_unique_codes_and_names_and_roundtrips() {
    let mut seen_codes = HashSet::new();
    let mut seen_names = HashSet::new();

    for &(key, name) in LwjglKey::ALL {
        let code = key.code();
        assert!(seen_codes.insert(code), "duplicate LWJGL2 code {code}");
        assert!(seen_names.insert(name), "duplicate LWJGL2 name {name}");

        assert_eq!(LwjglKey::from_code(code), Some(key));
        assert_eq!(key.name(), name);
        assert_eq!(lwjgl_key_name(code), Some(name));
        assert_eq!(lwjgl_from_name(name), Some(code));
        assert_eq!(lwjgl_from_name(&name.to_ascii_lowercase()), Some(code));
        assert_eq!(LwjglKey::from_name(name), Some(key));
    }
}

#[test]
fn lwjgl2_core_scancodes_match_1_8_9_spec() {
    let expected: &[(i32, LwjglKey, &str)] = &[
        (0, LwjglKey::None, "NONE"),
        (1, LwjglKey::Escape, "ESCAPE"),
        (2, LwjglKey::Key1, "1"),
        (3, LwjglKey::Key2, "2"),
        (4, LwjglKey::Key3, "3"),
        (5, LwjglKey::Key4, "4"),
        (6, LwjglKey::Key5, "5"),
        (7, LwjglKey::Key6, "6"),
        (8, LwjglKey::Key7, "7"),
        (9, LwjglKey::Key8, "8"),
        (10, LwjglKey::Key9, "9"),
        (11, LwjglKey::Key0, "0"),
        (15, LwjglKey::Tab, "TAB"),
        (16, LwjglKey::Q, "Q"),
        (17, LwjglKey::W, "W"),
        (18, LwjglKey::E, "E"),
        (19, LwjglKey::R, "R"),
        (20, LwjglKey::T, "T"),
        (28, LwjglKey::Return, "RETURN"),
        (29, LwjglKey::LControl, "LCONTROL"),
        (30, LwjglKey::A, "A"),
        (31, LwjglKey::S, "S"),
        (32, LwjglKey::D, "D"),
        (33, LwjglKey::F, "F"),
        (35, LwjglKey::H, "H"),
        (42, LwjglKey::LShift, "LSHIFT"),
        (46, LwjglKey::C, "C"),
        (48, LwjglKey::B, "B"),
        (50, LwjglKey::M, "M"),
        (53, LwjglKey::Slash, "SLASH"),
        (54, LwjglKey::RShift, "RSHIFT"),
        (57, LwjglKey::Space, "SPACE"),
        (59, LwjglKey::F1, "F1"),
        (60, LwjglKey::F2, "F2"),
        (61, LwjglKey::F3, "F3"),
        (62, LwjglKey::F4, "F4"),
        (63, LwjglKey::F5, "F5"),
        (64, LwjglKey::F6, "F6"),
        (65, LwjglKey::F7, "F7"),
        (66, LwjglKey::F8, "F8"),
        (67, LwjglKey::F9, "F9"),
        (68, LwjglKey::F10, "F10"),
        (87, LwjglKey::F11, "F11"),
        (88, LwjglKey::F12, "F12"),
        (199, LwjglKey::Home, "HOME"),
        (200, LwjglKey::Up, "UP"),
        (201, LwjglKey::Prior, "PRIOR"),
        (203, LwjglKey::Left, "LEFT"),
        (205, LwjglKey::Right, "RIGHT"),
        (207, LwjglKey::End, "END"),
        (208, LwjglKey::Down, "DOWN"),
        (209, LwjglKey::Next, "NEXT"),
        (210, LwjglKey::Insert, "INSERT"),
        (211, LwjglKey::Delete, "DELETE"),
        (-100, LwjglKey::MouseLeft, "LMB"),
        (-99, LwjglKey::MouseRight, "RMB"),
        (-98, LwjglKey::MouseMiddle, "MMB"),
    ];

    for &(code, key, name) in expected {
        assert_eq!(key.code(), code);
        assert_eq!(LwjglKey::from_code(code), Some(key));
        assert_eq!(lwjgl_key_name(code), Some(name));
        assert_eq!(lwjgl_from_name(name), Some(code));
    }

    // Aliases & vanilla display string formatting
    assert_eq!(lwjgl_from_name("KEY_LSHIFT"), Some(42));
    assert_eq!(lwjgl_from_name("esc"), Some(1));
    assert_eq!(lwjgl_from_name("Enter"), Some(28));
    assert_eq!(lwjgl_from_name("LCtrl"), Some(29));
    assert_eq!(lwjgl_from_name("Button 1"), Some(-100));
    assert_eq!(lwjgl_from_name("Button 2"), Some(-99));
    assert_eq!(lwjgl_from_name("Button 3"), Some(-98));
    assert_eq!(lwjgl_from_name("Mouse10"), Some(-91));
    assert_eq!(lwjgl_from_name(""), None);
    assert_eq!(lwjgl_from_name("NOT_A_KEY"), None);

    assert_eq!(vanilla_key_display_string(-100), "Button 1");
    assert_eq!(vanilla_key_display_string(-99), "Button 2");
    assert_eq!(vanilla_key_display_string(-98), "Button 3");
    assert_eq!(vanilla_key_display_string(17), "W");
    assert_eq!(vanilla_key_display_string(256 + ('a' as i32)), "A");
}

// All 33 Vanilla Keybinds + Conflict Detection + options.txt Round-Trip

#[test]
fn all_33_vanilla_keybinds_match_game_settings_defaults() {
    assert_eq!(KeybindAction::COUNT, 33);
    assert_eq!(KeybindAction::ALL.len(), 33);

    let map = KeybindMap::default();
    let expected: &[(KeybindAction, &str, i32)] = &[
        (KeybindAction::Attack, "key.attack", -100),
        (KeybindAction::UseItem, "key.use", -99),
        (KeybindAction::Forward, "key.forward", 17),
        (KeybindAction::Left, "key.left", 30),
        (KeybindAction::Back, "key.back", 31),
        (KeybindAction::Right, "key.right", 32),
        (KeybindAction::Jump, "key.jump", 57),
        (KeybindAction::Sneak, "key.sneak", 42),
        (KeybindAction::Sprint, "key.sprint", 29),
        (KeybindAction::Drop, "key.drop", 16),
        (KeybindAction::Inventory, "key.inventory", 18),
        (KeybindAction::Chat, "key.chat", 20),
        (KeybindAction::PlayerList, "key.playerlist", 15),
        (KeybindAction::PickBlock, "key.pickItem", -98),
        (KeybindAction::Command, "key.command", 53),
        (KeybindAction::Screenshot, "key.screenshot", 60),
        (KeybindAction::TogglePerspective, "key.togglePerspective", 63),
        (KeybindAction::SmoothCamera, "key.smoothCamera", 0),
        (KeybindAction::StreamStartStop, "key.streamStartStop", 64),
        (
            KeybindAction::StreamPauseUnpause,
            "key.streamPauseUnpause",
            65,
        ),
        (KeybindAction::StreamCommercials, "key.streamCommercial", 0),
        (KeybindAction::StreamToggleMic, "key.streamToggleMic", 0),
        (KeybindAction::Fullscreen, "key.fullscreen", 87),
        (
            KeybindAction::SpectatorOutlines,
            "key.spectatorOutlines",
            0,
        ),
        (KeybindAction::Hotbar1, "key.hotbar.1", 2),
        (KeybindAction::Hotbar2, "key.hotbar.2", 3),
        (KeybindAction::Hotbar3, "key.hotbar.3", 4),
        (KeybindAction::Hotbar4, "key.hotbar.4", 5),
        (KeybindAction::Hotbar5, "key.hotbar.5", 6),
        (KeybindAction::Hotbar6, "key.hotbar.6", 7),
        (KeybindAction::Hotbar7, "key.hotbar.7", 8),
        (KeybindAction::Hotbar8, "key.hotbar.8", 9),
        (KeybindAction::Hotbar9, "key.hotbar.9", 10),
    ];

    assert_eq!(expected.len(), 33);
    for (idx, &(action, desc, code)) in expected.iter().enumerate() {
        assert_eq!(KeybindAction::ALL[idx], action);
        assert_eq!(action.description(), desc);
        assert_eq!(action.options_key(), format!("key_{desc}"));
        assert_eq!(KeybindAction::from_description(desc), Some(action));
        assert_eq!(
            KeybindAction::from_options_key(&format!("key_{desc}")),
            Some(action)
        );
        assert_eq!(action.default_keycode(), code);
        assert_eq!(map.get(action), code);
        assert!(map.is_default(action));
    }

    // Default bindings have zero conflicts even though 4 actions are unbound (0).
    assert!(map.all_conflicts().is_empty());
    assert!(!map.has_conflict(KeybindAction::SmoothCamera));
    assert!(!map.has_conflict(KeybindAction::SpectatorOutlines));
}

#[test]
fn keybind_rebind_unbind_conflicts_and_reset() {
    let mut map = KeybindMap::new();

    // Bind Sprint to W (conflicts with Forward).
    map.rebind_key(KeybindAction::Sprint, LwjglKey::W);
    assert_eq!(map.get(KeybindAction::Sprint), LwjglKey::W.code());
    assert!(!map.is_default(KeybindAction::Sprint));
    assert!(map.has_conflict(KeybindAction::Forward));
    assert!(map.has_conflict(KeybindAction::Sprint));
    assert_eq!(
        map.conflicts(KeybindAction::Forward),
        vec![KeybindAction::Sprint]
    );
    assert_eq!(
        map.all_conflicts(),
        vec![(
            LwjglKey::W.code(),
            vec![KeybindAction::Forward, KeybindAction::Sprint]
        )]
    );

    // Unbind Forward -> conflict disappears; multiple unbound keys never conflict.
    map.unbind(KeybindAction::Forward);
    assert!(map.is_unbound(KeybindAction::Forward));
    assert!(!map.has_conflict(KeybindAction::Forward));
    assert!(!map.has_conflict(KeybindAction::Sprint));
    assert!(map.all_conflicts().is_empty());

    // Reset one action vs reset all.
    map.reset(KeybindAction::Forward);
    assert_eq!(map.get(KeybindAction::Forward), LwjglKey::W.code());
    assert!(map.has_conflict(KeybindAction::Forward));

    map.rebind_key(KeybindAction::Hotbar9, LwjglKey::R);
    map.reset_all();
    assert_eq!(map, KeybindMap::default());
    assert!(map.all_conflicts().is_empty());
}

#[test]
fn keybind_options_txt_full_33_roundtrip() {
    let mut custom = KeybindMap::new();
    custom.rebind_key(KeybindAction::Sprint, LwjglKey::R);
    custom.rebind_key(KeybindAction::Hotbar8, LwjglKey::F);
    custom.rebind_key(KeybindAction::Hotbar9, LwjglKey::Mouse4);
    custom.rebind_key(KeybindAction::SmoothCamera, LwjglKey::C);
    custom.unbind(KeybindAction::StreamStartStop);

    let serialized = custom.to_options_txt();
    let lines: Vec<&str> = serialized.lines().collect();
    assert_eq!(lines.len(), 33);
    assert_eq!(lines[0], "key_key.attack:-100");
    assert_eq!(lines[8], "key_key.sprint:19");
    assert_eq!(lines[17], "key_key.smoothCamera:46");
    assert_eq!(lines[18], "key_key.streamStartStop:0");
    assert_eq!(lines[31], "key_key.hotbar.8:33");
    assert_eq!(lines[32], "key_key.hotbar.9:-97");

    // Round-trip directly and also mixed with non-key options + malformed lines + CRLF.
    assert_eq!(KeybindMap::from_options_txt(&serialized), custom);

    let mixed = format!(
        "mouseSensitivity:0.5\r\nkey_key.forward:bad_int\r\n{}\r\nrenderDistance:12\r\n",
        serialized.replace('\n', "\r\n")
    );
    assert_eq!(KeybindMap::from_options_txt(&mixed), custom);
}

#[test]
fn keybind_input_state_tracks_held_and_click_queue() {
    let map = KeybindMap::default();
    let mut input = KeybindInputState::new();

    input.set_key_bind_state(&map, LwjglKey::W.code(), true);
    input.on_tick(&map, LwjglKey::W.code());
    input.on_tick(&map, LwjglKey::W.code());

    assert!(input.is_key_down(KeybindAction::Forward));
    assert!(input.is_pressed(KeybindAction::Forward));
    assert!(input.is_pressed(KeybindAction::Forward));
    assert!(!input.is_pressed(KeybindAction::Forward));

    input.unpress_all();
    assert!(!input.is_key_down(KeybindAction::Forward));
}

// F3 Debug Chord Dispatcher + actionKeyF3 Suppression Tests

#[test]
fn f3_alone_toggles_debug_hud_immediately_on_press_with_shift_and_alt() {
    let mut state = F3ChordState::new();

    // Vanilla 1.8.9 (Minecraft.java:1511-1515): F3 press immediately toggles HUD; release is a no-op.
    assert_eq!(
        state.on_key(LwjglKey::F3, true, false, 100),
        Some(F3ChordAction::ToggleDebugHud {
            profiler_chart: false,
            lagometer: false,
        })
    );
    assert!(state.is_f3_down());
    assert!(!state.action_key_f3());
    assert_eq!(state.on_key(LwjglKey::F3, false, false, 150), None);

    // Shift + F3 -> profiler chart on press.
    assert_eq!(state.on_key(LwjglKey::LShift, true, false, 200), None);
    assert_eq!(
        state.on_key(LwjglKey::F3, true, false, 210),
        Some(F3ChordAction::ToggleDebugHud {
            profiler_chart: true,
            lagometer: false,
        })
    );
    assert_eq!(state.on_key(LwjglKey::F3, false, false, 220), None);
    assert_eq!(state.on_key(LwjglKey::LShift, false, false, 230), None);

    // Alt + F3 -> lagometer on press.
    assert_eq!(state.on_key(LwjglKey::LMenu, true, false, 300), None);
    assert_eq!(
        state.on_key(LwjglKey::F3, true, false, 310),
        Some(F3ChordAction::ToggleDebugHud {
            profiler_chart: false,
            lagometer: true,
        })
    );
    assert_eq!(state.on_key(LwjglKey::F3, false, false, 320), None);
    assert_eq!(state.on_key(LwjglKey::LMenu, false, false, 330), None);
}

#[test]
fn all_f3_chords_fire_without_invented_1_10_chat_feedback() {
    let chords: &[(LwjglKey, bool, F3ChordAction)] = &[
        (LwjglKey::A, false, F3ChordAction::ReloadChunks),
        (LwjglKey::B, false, F3ChordAction::ToggleEntityHitboxes),
        (LwjglKey::D, false, F3ChordAction::ClearChat),
        (LwjglKey::F, false, F3ChordAction::CycleRenderDistance(1)),
        (LwjglKey::F, true, F3ChordAction::CycleRenderDistance(-1)),
        (LwjglKey::H, false, F3ChordAction::ToggleAdvancedTooltips),
        (LwjglKey::P, false, F3ChordAction::TogglePauseOnLostFocus),
        (LwjglKey::S, false, F3ChordAction::ReloadSoundAndResources),
        (LwjglKey::T, false, F3ChordAction::ReloadResources),
    ];

    let mut state = F3ChordState::new();
    let mut t = 1_000_u64;

    for &(key, with_shift, expected_action) in chords {
        if with_shift {
            assert_eq!(state.on_key(LwjglKey::LShift, true, false, t), None);
            t += 10;
        }
        assert_eq!(
            state.on_key(LwjglKey::F3, true, false, t),
            Some(F3ChordAction::ToggleDebugHud {
                profiler_chart: with_shift,
                lagometer: false,
            })
        );
        t += 10;
        assert_eq!(state.on_key(key, true, false, t), Some(expected_action));
        assert!(state.action_key_f3());
        t += 10;
        // Repeat events must not re-fire chord.
        assert_eq!(state.on_key(key, true, true, t), None);
        t += 10;
        assert_eq!(state.on_key(key, false, false, t), None);
        t += 10;
        assert_eq!(state.on_key(LwjglKey::F3, false, false, t), None);
        assert!(!state.is_f3_down());
        assert!(!state.action_key_f3());
        t += 10;
        if with_shift {
            assert_eq!(state.on_key(LwjglKey::LShift, false, false, t), None);
            t += 10;
        }
    }

    // Vanilla 1.8.9 F3 chords emit NO [Debug]: chat feedback (only TriggerDebugCrash has a crash title).
    assert_eq!(F3ChordAction::ReloadChunks.static_feedback(), None);
    assert_eq!(F3ChordAction::ToggleEntityHitboxes.toggle_feedback(true), None);
    assert_eq!(F3ChordAction::ToggleEntityHitboxes.toggle_feedback(false), None);
    assert_eq!(F3ChordAction::ClearChat.static_feedback(), None);
    assert_eq!(
        F3ChordAction::render_distance_feedback(cycle_render_distance(12, 1, 2, 16)),
        "RenderDistance: 13"
    );
    assert_eq!(
        F3ChordAction::render_distance_feedback(cycle_render_distance(2, -1, 2, 16)),
        "RenderDistance: 2"
    );
    assert_eq!(F3ChordAction::ToggleAdvancedTooltips.toggle_feedback(true), None);
    assert_eq!(F3ChordAction::ToggleAdvancedTooltips.toggle_feedback(false), None);
    assert_eq!(F3ChordAction::TogglePauseOnLostFocus.toggle_feedback(true), None);
    assert_eq!(F3ChordAction::TogglePauseOnLostFocus.toggle_feedback(false), None);
    assert_eq!(F3ChordAction::ReloadSoundAndResources.static_feedback(), None);
    assert_eq!(F3ChordAction::ReloadResources.static_feedback(), None);
    assert_eq!(
        F3ChordAction::TriggerDebugCrash.static_feedback(),
        Some("Manually triggered debug crash")
    );
}

#[test]
fn f3_plus_c_early_release_is_silent_and_6s_hold_triggers_crash() {
    let mut state = F3ChordState::new();
    assert_eq!(state.debug_crash_hold_ms(), 6_000);

    // Short press (< 6s): no warning, no CopyDebugCoords on early release.
    assert_eq!(
        state.on_key(LwjglKey::F3, true, false, 1_000),
        Some(F3ChordAction::ToggleDebugHud {
            profiler_chart: false,
            lagometer: false,
        })
    );
    assert_eq!(state.on_key(LwjglKey::C, true, false, 1_050), None);
    assert_eq!(state.tick(5_000), None);
    assert_eq!(state.on_key(LwjglKey::C, false, false, 5_500), None);
    assert_eq!(state.on_key(LwjglKey::F3, false, false, 5_600), None);

    // Full 6s hold (Minecraft.java:1434): does not crash at 5_999ms elapsed, crashes at 6_000ms.
    assert_eq!(
        state.on_key(LwjglKey::F3, true, false, 20_000),
        Some(F3ChordAction::ToggleDebugHud {
            profiler_chart: false,
            lagometer: false,
        })
    );
    assert_eq!(state.on_key(LwjglKey::C, true, false, 20_100), None);
    assert_eq!(state.tick(26_099), None);
    assert_eq!(state.tick(26_100), Some(F3ChordAction::TriggerDebugCrash));
    // Subsequent release after crash already triggered is a no-op.
    assert_eq!(state.on_key(LwjglKey::C, false, false, 26_200), None);
    assert_eq!(state.on_key(LwjglKey::F3, false, false, 26_300), None);
}

// MouseFilter & SmoothCameraFilter Tests

#[test]
fn mouse_filter_matches_exact_vanilla_1_8_9_math() {
    // Exact hand-verified trace of net.minecraft.util.MouseFilter.smooth(delta, sens)
    // with sensitivity = 0.25_f32:
    //
    // Step 1: delta = 10.0, sens = 0.25
    //   target = 10.0
    //   d = (10.0 - 0.0) * 0.25 = 2.5
    //   last = 0.0 + (2.5 - 0.0) * 0.5 = 1.25
    //   d > 0 && d > last => d = 1.25
    //   remaining = 1.25, return 1.25
    //
    // Step 2: delta = 0.0, sens = 0.25
    //   target = 10.0
    //   d = (10.0 - 1.25) * 0.25 = 2.1875
    //   last = 1.25 + (2.1875 - 1.25) * 0.5 = 1.71875
    //   d > 0 && d > last => d = 1.71875
    //   remaining = 2.96875, return 1.71875
    //
    // Step 3: delta = 0.0, sens = 0.25
    //   target = 10.0
    //   d = (10.0 - 2.96875) * 0.25 = 1.7578125
    //   last = 1.71875 + (1.7578125 - 1.71875) * 0.5 = 1.73828125
    //   d > 0 && d > last => d = 1.73828125
    //   remaining = 4.70703125, return 1.73828125
    //
    // Step 4: delta = 0.0, sens = 0.25
    //   target = 10.0
    //   d = (10.0 - 4.70703125) * 0.25 = 1.3232421875
    //   last = 1.73828125 + (1.3232421875 - 1.73828125) * 0.5 = 1.53076171875
    //   d > 0 && d > last is FALSE (1.3232421875 <= 1.53076171875) => d unchanged!
    //   remaining = 6.0302734375, return 1.3232421875
    let mut filter = MouseFilter::new();

    let s1 = filter.smooth(10.0, 0.25);
    assert_eq!(s1, 1.25);
    assert_eq!(filter.target_value(), 10.0);
    assert_eq!(filter.remaining_value(), 1.25);
    assert_eq!(filter.last_amount(), 1.25);

    let s2 = filter.smooth(0.0, 0.25);
    assert_eq!(s2, 1.71875);
    assert_eq!(filter.remaining_value(), 2.96875);
    assert_eq!(filter.last_amount(), 1.71875);

    let s3 = filter.smooth(0.0, 0.25);
    assert_eq!(s3, 1.73828125);
    assert_eq!(filter.remaining_value(), 4.70703125);
    assert_eq!(filter.last_amount(), 1.73828125);

    let s4 = filter.smooth(0.0, 0.25);
    assert_eq!(s4, 1.3232421875);
    assert_eq!(filter.remaining_value(), 6.0302734375);
    assert_eq!(filter.last_amount(), 1.53076171875);

    // Negative impulse symmetry:
    filter.reset();
    assert_eq!(filter.target_value(), 0.0);
    assert_eq!(filter.remaining_value(), 0.0);
    assert_eq!(filter.last_amount(), 0.0);

    let neg1 = filter.smooth(-10.0, 0.25);
    assert_eq!(neg1, -1.25);
    assert_eq!(filter.remaining_value(), -1.25);
    assert_eq!(filter.last_amount(), -1.25);
}

#[test]
fn smooth_camera_filter_tick_frame_and_reset_on_toggle_off() {
    let mut cam = SmoothCameraFilter::new();
    assert!(!cam.is_enabled());

    // Vanilla default sensitivity = 0.5 -> f = 0.5, scale = 0.125 * 8.0 = 1.0.
    assert_eq!(SmoothCameraFilter::sensitivity_scale(0.5), 1.0);

    // When disabled, apply_frame passes raw*scale straight through (with invert flag).
    assert_eq!(cam.apply_frame(12.0, -4.0, 0.5, false, 0.5), (12.0, -4.0));
    assert_eq!(cam.apply_frame(12.0, -4.0, 0.5, true, 0.75), (12.0, 4.0));

    // Toggle smooth camera ON.
    assert!(cam.toggle());
    assert!(cam.is_enabled());

    // Frame 1 accumulates raw mouse input; before first tick smoothCamFilterX/Y are 0.
    let (dx0, dy0) = cam.apply_frame(20.0, -10.0, 0.5, false, 0.5);
    assert_eq!((dx0, dy0), (0.0, 0.0));

    // Tick runs MouseFilter::smooth(accum, 0.05 * scale) with scale = 1.0 -> sens = 0.05.
    // Expected: target = 20.0, d = 20 * 0.05 = 1.0, last = 0.5, clamped to 0.5.
    // Pitch: target = -10.0, d = -0.5, last = -0.25, clamped to -0.25.
    cam.tick(0.5);
    assert_eq!(cam.smooth_cam_filter_x(), 0.5);
    assert_eq!(cam.smooth_cam_filter_y(), -0.25);

    // Next frame at partial_ticks = 0.5 emits filter * (0.5 - 0.0).
    let (dx1, dy1) = cam.apply_frame(0.0, 0.0, 0.5, false, 0.5);
    assert_eq!(dx1, 0.25);
    assert_eq!(dy1, -0.125);

    // Next frame at partial_ticks = 1.0 emits filter * (1.0 - 0.5).
    let (dx2, dy2) = cam.apply_frame(0.0, 0.0, 0.5, false, 1.0);
    assert_eq!(dx2, 0.25);
    assert_eq!(dy2, -0.125);

    // Toggling OFF must immediately reset both MouseFilters and smooth state.
    assert!(!cam.toggle());
    assert!(!cam.is_enabled());
    assert_eq!(cam.smooth_cam_filter_x(), 0.0);
    assert_eq!(cam.smooth_cam_filter_y(), 0.0);
    assert_eq!(cam.yaw_filter().target_value(), 0.0);
    assert_eq!(cam.yaw_filter().remaining_value(), 0.0);
    assert_eq!(cam.yaw_filter().last_amount(), 0.0);
    assert_eq!(cam.pitch_filter().target_value(), 0.0);
    assert_eq!(cam.pitch_filter().remaining_value(), 0.0);
    assert_eq!(cam.pitch_filter().last_amount(), 0.0);
}

// Winit/DOM Key <-> LWJGL 2 Keycode & Display Label Mapping Tests

#[test]
fn winit_key_table_has_unique_codes_and_names_and_roundtrips() {
    let mut seen_codes = HashSet::new();
    let mut seen_names = HashSet::new();

    for &(code, winit_name) in WINIT_KEY_MAPPINGS {
        assert!(seen_codes.insert(code), "duplicate LWJGL code {code}");
        assert!(
            seen_names.insert(winit_name.to_ascii_uppercase()),
            "duplicate winit key name {winit_name}"
        );
        assert_eq!(lwjgl_to_winit_key(code), Some(winit_name));
        assert_eq!(winit_key_to_lwjgl(winit_name), Some(code));
        assert_eq!(
            winit_key_to_lwjgl(&winit_name.to_ascii_lowercase()),
            Some(code)
        );
        let key = LwjglKey::from_code(code).expect("valid LwjglKey");
        assert_eq!(key.winit_name(), Some(winit_name));
        assert_eq!(LwjglKey::from_winit_name(winit_name), Some(key));
    }
}

#[test]
fn winit_dom_keys_map_to_vanilla_lwjgl_codes_and_display_labels() {
    let cases: &[(&str, i32, &str)] = &[
        ("KeyW", 17, "W"),
        ("KeyA", 30, "A"),
        ("KeyS", 31, "S"),
        ("KeyD", 32, "D"),
        ("Space", 57, "SPACE"),
        ("ShiftLeft", 42, "LSHIFT"),
        ("ShiftRight", 54, "RSHIFT"),
        ("ControlLeft", 29, "LCONTROL"),
        ("ControlRight", 157, "RCONTROL"),
        ("AltLeft", 56, "LMENU"),
        ("AltRight", 184, "RMENU"),
        ("KeyE", 18, "E"),
        ("KeyQ", 16, "Q"),
        ("KeyT", 20, "T"),
        ("KeyF", 33, "F"),
        ("F3", 61, "F3"),
        ("F5", 63, "F5"),
        ("Tab", 15, "TAB"),
        ("Escape", 1, "ESCAPE"),
        ("Slash", 53, "SLASH"),
        ("Digit1", 2, "1"),
        ("Digit2", 3, "2"),
        ("Digit3", 4, "3"),
        ("Digit4", 5, "4"),
        ("Digit5", 6, "5"),
        ("Digit6", 7, "6"),
        ("Digit7", 8, "7"),
        ("Digit8", 9, "8"),
        ("Digit9", 10, "9"),
        ("Digit0", 11, "0"),
        ("MouseLeft", -100, "Button 1"),
        ("MouseRight", -99, "Button 2"),
        ("MouseMiddle", -98, "Button 3"),
        ("Mouse4", -97, "Button 4"),
        ("Mouse5", -96, "Button 5"),
    ];

    for &(winit_name, expected_code, expected_label) in cases {
        assert_eq!(winit_key_to_lwjgl(winit_name), Some(expected_code));
        assert_eq!(lwjgl_to_winit_key(expected_code), Some(winit_name));
        assert_eq!(
            winit_key_to_display_label(winit_name).as_deref(),
            Some(expected_label)
        );
        assert_eq!(lwjgl_to_display_label(expected_code), expected_label);
    }

    // Common DOM / winit aliases
    assert_eq!(winit_key_to_lwjgl("MetaLeft"), Some(219));
    assert_eq!(winit_key_to_lwjgl("OSRight"), Some(220));
    assert_eq!(winit_key_to_lwjgl("MouseBack"), Some(-97));
    assert_eq!(winit_key_to_lwjgl("MouseForward"), Some(-96));
    assert_eq!(winit_key_to_lwjgl("MouseOther(3)"), Some(-97));
    assert_eq!(winit_key_to_lwjgl("Unidentified"), Some(0));
    assert_eq!(winit_key_to_lwjgl("UnknownWinitKey"), None);
    assert_eq!(winit_key_to_display_label("UnknownWinitKey"), None);
}

#[test]
fn keybind_registry_live_winit_rebind_and_options_txt_persistence() {
    let mut reg = KeybindRegistry::new();

    // Default checks via winit names
    assert_eq!(reg.winit_key_name(KeybindAction::Forward), Some("KeyW"));
    assert!(reg.matches_winit_key(KeybindAction::Forward, "KeyW"));
    assert!(reg.matches_winit_key(KeybindAction::Attack, "MouseLeft"));
    assert_eq!(
        reg.actions_for_winit_key("ShiftLeft"),
        vec![KeybindAction::Sneak]
    );

    // Live rebind from Controls screen using winit key names -> persist to options.txt
    assert!(reg.rebind_winit_key(KeybindAction::Sprint, "KeyR"));
    assert!(reg.rebind_winit_key(KeybindAction::Drop, "KeyG"));
    assert!(reg.rebind_winit_key(KeybindAction::Hotbar9, "MouseBack"));
    assert!(!reg.rebind_winit_key(KeybindAction::Jump, "NotARealKey"));

    assert_eq!(reg.display_string(KeybindAction::Sprint), "R");
    assert_eq!(reg.display_string(KeybindAction::Drop), "G");
    assert_eq!(reg.display_string(KeybindAction::Hotbar9), "Button 4");
    assert!(reg.matches_winit_key(KeybindAction::Sprint, "KeyR"));
    assert!(reg.matches_winit_key(KeybindAction::Hotbar9, "Mouse4"));

    // Round-trip through vanilla options.txt
    let saved = reg.to_options_txt();
    let reloaded = KeybindRegistry::from_options_txt(&saved);
    assert_eq!(reloaded, reg);
    assert_eq!(reloaded.winit_key_name(KeybindAction::Sprint), Some("KeyR"));
    assert_eq!(reloaded.winit_key_name(KeybindAction::Drop), Some("KeyG"));
    assert_eq!(
        reloaded.winit_key_name(KeybindAction::Hotbar9),
        Some("Mouse4")
    );
}
