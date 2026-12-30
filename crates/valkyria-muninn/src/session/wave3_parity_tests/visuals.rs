//! Lighting, models, camera effects and particles.
use super::*;

#[test]
fn skull_owner_nbt_extracts_base64_texture_url_and_deterministic_uuid() {
    // Base64 of: {"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/abc123"}}}
    let b64 = "eyJ0ZXh0dXJlcyI6eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjMTIzIn19fQ==";
    let mut tex_entry = NbtCompound::new();
    tex_entry.set_string("Value", b64);
    let mut props = NbtCompound::new();
    props.set_list("textures", vec![NbtTag::Compound(tex_entry)]);
    let mut owner = NbtCompound::new();
    owner.set_string("Id", "069a79f4-44e9-4726-a5be-fca90e38aaf5");
    owner.set_compound("Properties", props);
    let mut root = NbtCompound::new();
    root.set_compound("SkullOwner", owner);

    let (uuid, url) = extract_skull_owner_profile(Some(&root)).expect("skull profile");
    assert_eq!(
        url.as_deref(),
        Some("http://textures.minecraft.net/texture/abc123")
    );
    assert_eq!(uuid, deterministic_url_uuid("http://textures.minecraft.net/texture/abc123"));
    assert_eq!(
        parse_uuid_str("069a79f4-44e9-4726-a5be-fca90e38aaf5"),
        Some([
            0x06, 0x9a, 0x79, 0xf4, 0x44, 0xe9, 0x47, 0x26, 0xa5, 0xbe, 0xfc, 0xa9, 0x0e, 0x38,
            0xaa, 0xf5
        ])
    );
}

#[test]
fn entity_fire_overlay_renders_in_front_of_steve_with_ccw_camera_facing_winding() {
    // Camera right = +X -> camera-toward = R × Up = (1,0,0) × (0,1,0) = (0,0,+1) = +Z.
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    append_entity_fire_overlay(
        [0.0, 64.0, 0.0],
        0.6,
        1.8,
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        &mut verts,
        &mut indices,
    );
    // Steve (w=0.6, h=1.8, scale=0.84, remaining_h=2.1428) -> 5 stacked layers (20 verts, 30 indices)
    assert_eq!(verts.len(), 20);
    assert_eq!(indices.len(), 30);

    // Every single flame layer must sit strictly IN FRONT OF Steve (`z > 0.0`) and step backward
    // (`z_off -= 0.03 * scale`) per layer, with exact CCW camera-facing winding (`normal = +Z`).
    let mut prev_z = f32::INFINITY;
    for layer in 0..5 {
        let v0 = glam::Vec3::from(verts[layer * 4].pos);
        let v1 = glam::Vec3::from(verts[layer * 4 + 1].pos);
        let v2 = glam::Vec3::from(verts[layer * 4 + 2].pos);
        assert!(v0.z > 0.0, "layer {layer} must sit in front of entity (z={})", v0.z);
        assert!(v0.z < prev_z, "layer {layer} must step back from previous layer");
        prev_z = v0.z;
        let tri_n = (v1 - v0).cross(v2 - v0).normalize();
        assert!(
            tri_n.z > 0.99,
            "layer {layer} triangle winding must face camera (+Z), got {tri_n:?}"
        );
    }
}

fn equip_classic_item(session: &mut GameSession, world: &mut ClientWorld, id: i16, count: u8) {
    use valkyria_ui::overlay_state::{ModId, OverlayProfile};
    world.set_block(4, 63, 2, 1 << 4);
    session.spawned = true;
    session.gamemode = 0;
    session.physics = PlayerPhysicsState::new(4.5, 64., 2.5, 0., 0.);
    session.physics.on_ground = true;
    session.food = 10;
    session.inventory.slots[36] = Some(ItemStack::new(id, count, 0));
    session.inventory.slots[37] = Some(ItemStack::new(262, 1, 0));
    session.item_to_render = session.inventory.slots[36].clone();
    session.equipped_item_slot = 0;
    session.equip_progress = 1.;
    session.prev_equip_progress = 1.;
    let mut profile = OverlayProfile::default_profile();
    profile.get_mut(ModId::OldAnimations).enabled = true;
    session.visuals.sync(&profile, 0., false);
}

fn start_classic_use(session: &mut GameSession, world: &mut ClientWorld, id: i16, count: u8) {
    equip_classic_item(session, world, id, count);
    session.handle_right_click_ex(world, None, None);
}

#[test]
fn classic_last_bite_returns_to_the_same_grip_without_reequipping() {
    for ack_tick in [30, 32, 36] {
        let (mut session, tx, rx, _connection) = make_test_session();
        let mut world = ClientWorld::new();
        start_classic_use(&mut session, &mut world, 297, 3);
        let hand = |s: &GameSession, t| s.build_first_person_pass(t, 0., 0.).0;
        let idle = hand(&session, 1.);
        let mut previous = idle.clone();
        for tick in 1..=ack_tick {
            session.tick_20tps(&mut world, PlayerInput::default(), 0., 0., None, false, true);
            // The JAR leaves the bite transform exactly when count reaches zero.
            if tick < 32 {
                assert_eq!(hand(&session, 0.), previous, "bite discontinuity on tick {tick}");
            } else {
                assert_eq!(hand(&session, 0.), idle);
            }
            previous = hand(&session, 1.);
            if tick == 31 {
                assert_ne!(previous, idle);
            }
        }
        tx.send(ServerPacket::EntityStatus { entity_id: session.self_entity_id, status: 9 }).unwrap();
        session.pump_packets(&mut world);
        assert!(!session.is_using_item());
        assert_eq!(session.inventory.held_item().unwrap().count, 2);
        assert_eq!(hand(&session, 0.5), idle, "completion at tick {ack_tick}");
        let mut last = hand(&session, 1.);
        for _ in 0..4 {
            session.tick_20tps(&mut world, PlayerInput::default(), 0., 0., None, false, false);
            assert_eq!(session.equip_progress, 1.);
            assert_eq!(session.first_person_rendered_item().unwrap().count, 2);
            assert_eq!(hand(&session, 0.), last);
            last = hand(&session, 1.);
        }
        assert_eq!(last, idle);
        assert!(!rx.try_iter().any(|p| matches!(p, ClientPacket::Animation)));
    }
}

#[test]
fn classic_last_item_swaps_once_and_never_poses_the_replacement_as_food() {
    for (id, replacement) in [(297, None), (282, Some(281)), (335, Some(325)), (373, Some(374))] {
        let (mut s, tx, _rx, _connection) = make_test_session();
        let mut world = ClientWorld::new();
        start_classic_use(&mut s, &mut world, id, 1);
        for _ in 0..31 {
            s.tick_20tps(&mut world, PlayerInput::default(), 0., 0., None, false, true);
        }
        let last = s.build_first_person_pass(1., 0., 0.).0;
        tx.send(ServerPacket::EntityStatus { entity_id: s.self_entity_id, status: 9 }).unwrap();
        s.pump_packets(&mut world);
        assert_eq!(s.inventory.held_item().map(|i| i.item_id), replacement);
        s.tick_20tps(&mut world, PlayerInput::default(), 0., 0., None, false, false);
        assert_ne!(s.build_first_person_pass(0., 0., 0.).0, last);
        assert_eq!(s.equip_progress, 0.6);
        for _ in 0..5 {
            s.tick_20tps(&mut world, PlayerInput::default(), 0., 0., None, false, false);
        }
        assert_eq!(s.first_person_rendered_item().map(|i| i.item_id), replacement);
        assert_eq!(s.equip_progress, 1.);
    }
}

#[test]
fn classic_release_restores_the_free_swing_and_keeps_the_bow_or_rod_equipped() {
    for id in [297, 335, 276, 261, 346] {
        let (mut s, _tx, _rx, _connection) = make_test_session();
        let mut world = ClientWorld::new();
        start_classic_use(&mut s, &mut world, id, 1);
        assert_eq!(s.equip_progress, 1.);
        if id == 346 {
            assert!(s.swing_in_progress);
            continue;
        }
        let target = BlockPos::new(4, 65, 4);
        world.set_block(target.x, target.y, target.z, 1 << 4);
        for tick in 0..15 {
            s.tick_20tps(&mut world, PlayerInput::default(), 0., 0.,
                Some((target, Face::North)), tick >= 12, true);
        }
        let last = s.build_first_person_pass(1., 0., 0.).0;
        s.tick_20tps(&mut world, PlayerInput::default(), 0., 0., None, false, false);
        assert_eq!(s.equip_progress, 1.);
        assert!(!s.is_using_item());
        assert_eq!(s.first_person_swing(0.), 2. / 6.);
        assert_ne!(last, s.build_first_person_pass(0., 0., 0.).0);
        if id == 261 {
            assert!(s.inventory.slots[37].is_none());
        }
        for _ in 0..6 {
            s.tick_20tps(&mut world, PlayerInput::default(), 0., 0., None, false, false);
        }
        assert_eq!(s.first_person_swing(0.5), 0.);
    }
}

#[test]
fn classic_equip_exceptions_are_per_action_and_preserve_real_switches() {
    use valkyria_ui::overlay_state::{ModId, OverlayProfile};
    let (mut s, _tx, _rx, _connection) = make_test_session();
    let mut profile = OverlayProfile::default_profile();
    profile.get_mut(ModId::OldAnimations).enabled = true;
    s.visuals.sync(&profile, 0., false);
    let classic = &s.visuals.classic;
    for id in [261, 276, 346] {
        assert!(classic.same_grip(&ItemStack::new(id, 1, 0), &ItemStack::new(id, 1, 1)));
    }
    assert!(!classic.same_grip(&ItemStack::new(322, 1, 0), &ItemStack::new(322, 1, 1)));
    assert!(!classic.same_grip(&ItemStack::new(373, 1, 0), &ItemStack::new(374, 1, 0)));
    let mut world = ClientWorld::new();
    start_classic_use(&mut s, &mut world, 297, 3);
    profile.get_mut(ModId::OldAnimations).animations.classic_eat = false;
    s.visuals.sync(&profile, 0., false);
    s.usable_items.finish_locally_on_zero = true;
    for _ in 0..32 {
        s.tick_20tps(&mut world, PlayerInput::default(), 0., 0., None, false, true);
    }
    assert_eq!(s.equip_progress, 0.);
    assert_eq!(s.inventory.held_item().unwrap().count, 2);
}

#[test]
fn classic_block_target_emits_local_fragments_without_digging() {
    use valkyria_ui::{details::Field, overlay_state::{ModId, OverlayProfile}};
    for (mode, block, particles, expected) in [
        (0, true, true, false), (1, false, true, false), (1, true, false, true),
        (1, true, true, true), (2, false, true, true),
    ] {
        let (mut s, _tx, rx, _connection) = make_test_session();
        let mut world = ClientWorld::new();
        start_classic_use(&mut s, &mut world, 322, 2);
        let mut profile = OverlayProfile::default_profile();
        let cfg = profile.get_mut(ModId::OldAnimations);
        cfg.enabled = true;
        cfg.set(Field::ClassicUseSwing, mode);
        cfg.set(Field::ClassicHitParticles, i16::from(particles));
        s.visuals.sync(&profile, 0., false);
        let target = BlockPos::new(4, 65, 4);
        world.set_block(target.x, target.y, target.z, 1 << 4);
        for _ in 0..3 {
            s.tick_20tps(&mut world, PlayerInput::default(), 0., 0.,
                block.then_some((target, Face::North)), true, true);
        }
        assert_eq!(s.first_person_swing(0.5) > 0., expected);
        assert_eq!(!s.particles.is_empty(), expected && particles && block);
        assert_eq!(world.get_block(target.x, target.y, target.z), 1 << 4);
        assert!(!s.mining.is_hitting_block());
        assert!(!rx.try_iter().any(|p| matches!(p, ClientPacket::Animation | ClientPacket::PlayerDigging { .. })));
    }
}

#[test]
fn classic_hand_mesh_matches_1710_at_the_first_bite_last_bite_and_draw() {
    // Measured view-space sprite centers from a 1.7.10 GL trace, before sway.
    // These samples exercise the real session counter, equip height, cached
    // mesh and partial tick path as well as the renderer's model transform.
    for (id, ticks, partial, swing, equip, center) in [
        (322, 1, 0.5, 0., 1., [0.40597707, -0.32383394, -0.82356787]),
        (322, 15, 0.25, 0.5416667, 1., [-0.22692363, -0.38100848, -0.54291874]),
        (260, 31, 0.75, 0.29166666, 1., [-0.25925854, -0.41947502, -0.5220139]),
        (373, 12, 0., 0., 1., [0.021290317, -0.30283034, -0.62397057]),
        (276, 11, 0.5, 0.9166667, 1., [0.20643005, -0.30291602, -0.75225264]),
        (261, 19, 0.25, 0.20833333, 1., [0.037761867, -0.33772296, -0.84241676]),
        (346, 0, 0.75, 0.125, 0.35, [0.09570969, -0.7889168, -1.0335621]),
    ] {
        let (mut game, _tx, _rx, _connection) = make_test_session();
        let mut world = ClientWorld::new();
        start_classic_use(&mut game, &mut world, id, 1);
        assert!(!game.visuals.classic.auto_eat);
        for _ in 0..ticks {
            game.tick_20tps(&mut world, PlayerInput::default(), 0., 0., None, false, true);
        }
        game.prev_swing_progress = swing;
        game.swing_progress = swing;
        game.prev_equip_progress = equip;
        game.equip_progress = equip;
        let hand = game.build_first_person_pass(partial, 0., 0.).0;
        let actual = hand[..8].iter().map(|v| glam::Vec3::from(v.pos)).sum::<glam::Vec3>() / 8.;
        assert!(actual.abs_diff_eq(glam::Vec3::from(center), 1e-6), "id={id}, tick={ticks}, got {actual}");
    }
}

#[test]
fn classic_auto_swing_is_opt_in_and_does_not_attack() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
    use valkyria_ui::{details::Field, overlay_state::ModId};

    for (id, damage) in [(322, 1), (297, 0), (335, 0), (373, 0)] {
        let (mut game, _tx, rx, _connection) = make_test_session();
        let mut world = ClientWorld::new();
        equip_classic_item(&mut game, &mut world, id, 1);
        game.inventory.slots[36].as_mut().unwrap().damage = damage;
        game.item_to_render = game.inventory.slots[36].clone();
        game.set_screen(SessionScreen::None);
        let mut state = SessionInputState { overlay_enabled_for_app: true, ..Default::default() };
        let profile = state.overlay.store.profile_mut();
        profile.get_mut(ModId::OldAnimations).enabled = true;
        profile.get_mut(ModId::Viewmodel).enabled = true;
        profile.get_mut(ModId::Viewmodel).custom.scale = -10;
        let camera = CameraState { pos: [4.5, 65.62, 2.5], yaw_rad: 0., pitch_rad: 0. };
        let mut frame = |game: &mut GameSession, state: &mut SessionInputState, start: bool, dt| {
            let input = FrameInput {
                display_width: 1920, display_height: 1080, mouse_grabbed: true,
                right_mouse_down: true, right_click_pressed: start,
                ..Default::default()
            };
            game.update_with_app_state(
                &mut world, &camera, &input, dt, 100., state,
                &LiveKeyBindings::default(), false, false, false, 8, false,
            )
        };
        for tick in 0..14 {
            frame(&mut game, &mut state, tick == 0, 0.05);
        }
        let original = frame(&mut game, &mut state, false, 0.025);
        assert!(game.is_using_item());
        assert_eq!(game.usable_items.remaining_ticks(), 18);
        assert!(!game.visuals.classic.auto_eat);
        assert!(!game.swing_in_progress && !game.mining.is_hitting_block());
        let set_mode = |state: &mut SessionInputState, value| {
            state.overlay.store.profile_mut().get_mut(ModId::OldAnimations).set(Field::ClassicEatSwing, value);
        };
        set_mode(&mut state, 0);
        let off = frame(&mut game, &mut state, false, 0.);
        assert!(!game.visuals.classic.eat);
        set_mode(&mut state, 1);
        let manual = frame(&mut game, &mut state, false, 0.);
        assert!(game.visuals.classic.eat && !game.visuals.classic.auto_eat);
        assert_ne!(manual.first_person_verts, off.first_person_verts);
        set_mode(&mut state, 2);
        assert_eq!(original.first_person_verts, manual.first_person_verts);
        let auto = frame(&mut game, &mut state, false, 0.);
        assert!(game.visuals.classic.auto_eat);
        let center = |f: &valkyria_render::FrameExtras| {
            let v = f.first_person_verts[..8].iter().map(|v| glam::Vec3::from(v.pos)).sum::<glam::Vec3>() / 8.;
            f.hand_fx_matrix.unwrap().transform_point3(v)
        };
        assert!(center(&auto).distance(center(&manual)) > 0.1, "weak swing for {id}");
        state.overlay.store.prefs.reduce_motion = true;
        let reduced = frame(&mut game, &mut state, false, 0.);
        assert_eq!(manual.first_person_verts, reduced.first_person_verts);
        assert_eq!(game.usable_items.remaining_ticks(), 18);
        assert!(!rx.try_iter().any(|p| matches!(p, ClientPacket::Animation | ClientPacket::PlayerDigging { .. }
            | ClientPacket::UseEntity { .. })));
    }
}

#[test]
fn classic_golden_apple_matches_1710_held_input_in_all_four_cases() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
    use valkyria_ui::overlay_state::ModId;

    // Replay the four held-input combinations from the vanilla 1.7.10 client.
    // Use real raycasts and the regular input path, without injecting a swing.
    let mut baseline = None;
    for (attack, block) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut game, _tx, rx, _connection) = make_test_session();
        let mut world = ClientWorld::new();
        equip_classic_item(&mut game, &mut world, 322, 2);
        game.inventory.slots[36].as_mut().unwrap().damage = 1;
        game.item_to_render = game.inventory.slots[36].clone();
        game.set_screen(SessionScreen::None);
        let target = BlockPos::new(4, 65, 4);
        if block {
            world.set_block(target.x, target.y, target.z, 1 << 4);
        }
        let mut state = SessionInputState { overlay_enabled_for_app: true, ..Default::default() };
        state.overlay.store.profile_mut().get_mut(ModId::OldAnimations).enabled = true;
        let camera = CameraState {
            pos: [4.5, 65.62, 2.5], yaw_rad: std::f32::consts::FRAC_PI_2, pitch_rad: 0.,
        };
        let mut frames = Vec::new();
        for tick in 0..24 {
            let input = FrameInput {
                display_width: 1280, display_height: 720, mouse_grabbed: true,
                yaw_rad: camera.yaw_rad, pitch_rad: camera.pitch_rad,
                right_mouse_down: true, right_click_pressed: tick == 0,
                left_mouse_down: attack && tick >= 4, left_click_pressed: attack && tick == 4,
                ..Default::default()
            };
            let output = game.update_with_app_state(
                &mut world, &camera, &input, 0.05, 100., &mut state,
                &LiveKeyBindings::default(), false, false, false, 8, false,
            );
            assert_eq!(game.usable_items.remaining_ticks(), 31 - tick);
            assert!(!game.visuals.classic.auto_eat);
            assert!(!output.first_person_verts.is_empty());
            assert_eq!(game.interpolated_arm_swing(0.5), 0.);
            let expected = attack && block && tick > 4;
            assert_eq!(game.first_person_swing(0.5) > 0., expected,
                "attack={attack}, block={block}, tick={tick}");
            if tick == 5 {
                assert_eq!(!game.particles.is_empty(), attack && block);
            }
            frames.push(output.first_person_verts);
        }
        if attack && block {
            assert_ne!(baseline.as_ref().unwrap(), &frames);
        } else {
            assert_eq!(baseline.get_or_insert_with(|| frames.clone()), &frames);
        }
        assert!(!game.mining.is_hitting_block());
        assert_eq!(world.get_block(target.x, target.y, target.z), if block { 1 << 4 } else { 0 });
        assert!(!rx.try_iter().any(|p| matches!(p, ClientPacket::Animation | ClientPacket::UseEntity { .. }
            | ClientPacket::PlayerDigging { .. })));
    }
}

#[test]
fn classic_block_swing_rejects_released_clicks_air_and_ineligible_blocks() {
    let (mut s, _tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    start_classic_use(&mut s, &mut world, 322, 2);
    let pos = BlockPos::new(4, 65, 4);
    let target = Some((pos, Face::North));
    assert!(!s.classic_use_attack(&world, target, true, true));
    world.set_block(pos.x, pos.y, pos.z, 1 << 4);
    assert!(!s.classic_use_attack(&world, target, false, true));
    s.left_click_counter = 2;
    assert!(!s.classic_use_attack(&world, target, true, false));
    s.left_click_counter = 0;
    s.gamemode = 2;
    s.capabilities.allow_edit = false;
    assert!(!s.classic_use_attack(&world, target, true, false));
    assert!(s.particles.is_empty());
    s.gamemode = 0;
    assert!(s.classic_use_attack(&world, target, true, false));
    assert!(!s.particles.is_empty());
}

#[test]
fn classic_held_attack_cycles_only_the_viewmodel_during_use() {
    use valkyria_ui::overlay_state::{ModId, OverlayProfile};

    for id in [276, 297, 335, 373, 261] {
        let (mut session, _tx, rx, _connection) = make_test_session();
        let mut world = ClientWorld::new();
        start_classic_use(&mut session, &mut world, id, 1);
        let mut profile = OverlayProfile::default_profile();
        profile.get_mut(ModId::OldAnimations).enabled = true;
        let mut last = Vec::new();
        let target = BlockPos::new(4, 65, 4);
        world.set_block(target.x, target.y, target.z, 1 << 4);
        for step in 0..10 {
            session.tick_20tps(&mut world, PlayerInput::default(), 0., 0.,
                Some((target, Face::North)), true, true);
            assert!(session.is_using_item(), "use stopped for {id}");
            let hand = session.build_first_person_pass(0.5, 0., 0.).0;
            assert!(!hand.is_empty());
            assert_eq!(session.interpolated_arm_swing(0.5), 0.);
            let phase = session.first_person_swing(0.5);
            match step {
                3 | 7 => {
                    assert!((phase - 2.5 / 6.).abs() < 1e-6);
                    last = session.build_first_person_pass(1., 0., 0.).0;
                }
                4 | 8 => {
                    assert_eq!(phase, 0.75, "restart for {id}");
                    if id == 276 {
                        assert_eq!(session.build_first_person_pass(0., 0., 0.).0, last);
                        assert_ne!(hand, last);
                    }
                }
                _ => {}
            }
        }
        let classic = session.build_first_person_pass(0.5, 0., 0.).0;
        if id == 261 {
            session.tick_count += 1000;
            assert_eq!(session.build_first_person_pass(0.5, 0., 0.).0, classic);
        }
        let options = &mut profile.get_mut(ModId::OldAnimations).animations;
        match id {
            276 => options.classic_block = false,
            261 => options.classic_bow = false,
            _ => options.classic_eat = false,
        }
        session.visuals.sync(&profile, 0., false);
        assert_eq!(session.first_person_swing(0.5), 0.);
        let disabled = session.build_first_person_pass(0.5, 0., 0.).0;
        assert_ne!(classic, disabled);
        profile.get_mut(ModId::OldAnimations).enabled = false;
        session.visuals.sync(&profile, 0., false);
        assert_eq!(session.build_first_person_pass(0.5, 0., 0.).0, disabled);
        assert!(!rx.try_iter().any(|p| matches!(p, ClientPacket::Animation | ClientPacket::UseEntity { .. })));
    }
}

#[test]
fn classic_miss_respects_swing_duration_and_clears_on_slot_change() {
    use valkyria_ui::overlay_state::{ModId, OverlayProfile};
    let (mut session, _tx, rx, _connection) = make_test_session();
    session.spawned = true;
    let mut profile = OverlayProfile::default_profile();
    profile.get_mut(ModId::OldAnimations).enabled = true;
    session.visuals.sync(&profile, 0., false);
    for duration in [4, 6, 10] {
        session.tick_classic_swing(false, true, duration);
        for _ in 0..duration / 2 {
            session.tick_classic_swing(false, true, duration);
        }
        assert_eq!(session.first_person_swing(1.), 0.5);
        session.tick_classic_swing(false, true, duration);
        assert_eq!(session.first_person_swing(0.5), 0.75);
        for _ in 0..=duration {
            session.tick_classic_swing(false, false, duration);
        }
        assert_eq!(session.first_person_swing(0.5), 0.);
    }
    session.tick_classic_swing(false, true, 6);
    session.tick_classic_swing(false, false, 6);
    assert!(session.first_person_swing(0.5) > 0.);
    session.select_hotbar(1);
    assert_eq!(session.first_person_swing(0.5), 0.);
    session.tick_classic_swing(false, false, 6);
    session.select_hotbar(0);
    assert_eq!(session.first_person_swing(0.5), 0.);
    session.visuals.sync(&profile, 0., true);
    session.tick_classic_swing(false, true, 6);
    session.tick_classic_swing(false, false, 6);
    assert_eq!(session.first_person_swing(0.5), 0.);
    assert!(!rx.try_iter().any(|p| matches!(p, ClientPacket::Animation)));
}

#[test]
fn classic_miss_hands_back_to_real_click_without_a_pose_jump() {
    use valkyria_ui::overlay_state::{ModId, OverlayProfile};
    let (mut session, _tx, rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    world.set_block(4, 63, 2, 1 << 4);
    session.spawned = true;
    session.physics = PlayerPhysicsState::new(4.5, 64., 2.5, 0., 0.);
    session.physics.on_ground = true;
    let mut profile = OverlayProfile::default_profile();
    profile.get_mut(ModId::OldAnimations).enabled = true;
    session.visuals.sync(&profile, 0., false);
    session.left_click_counter = 6;
    let mut tick = |s: &mut GameSession, click: bool| {
        s.tick_20tps_with_actions(
            &mut world, PlayerInput::default(), 0., 0., None, false, false, click,
            TickActions { lmb_pressed: click, ..Default::default() }, None, None,
        );
    };
    tick(&mut session, true);
    tick(&mut session, false);
    tick(&mut session, false);
    let last = session.first_person_swing(1.);
    assert_eq!(last, 2. / 6.);
    assert_eq!(session.interpolated_arm_swing(1.), 0.);
    assert!(!rx.try_iter().any(|p| matches!(p, ClientPacket::Animation)));
    tick(&mut session, true);
    assert_eq!(session.first_person_swing(0.), last);
    assert_eq!(session.first_person_swing(1.), 1.);
    tick(&mut session, false);
    assert_eq!(session.first_person_swing(0.5), 1. / 12.);
    assert_eq!(rx.try_iter().filter(|p| matches!(p, ClientPacket::Animation)).count(), 1);
}

#[test]
fn first_person_lowering_stack_uses_its_own_action_after_hotbar_change() {
    for active_id in [261, 297, 335, 276] {
        let (mut session, _tx, _rx, _connection) = make_test_session();
        let mut world = ClientWorld::new();
        session.spawned = true;
        session.gamemode = 0;
        session.food = 10;
        session.inventory.slots[36] = Some(ItemStack::new(1, 1, 0));
        session.inventory.slots[37] = Some(ItemStack::new(active_id, 1, 0));
        session.inventory.slots[38] = Some(ItemStack::new(262, 1, 0));
        session.equipped_item_slot = 0;
        session.item_to_render = session.inventory.slots[36].clone();
        session.prev_equip_progress = 1.0;
        session.equip_progress = 1.0;
        session.select_hotbar(1);
        session.handle_right_click_ex(&mut world, None, None);
        session.tick_20tps(&mut world, PlayerInput::default(), 0.0, 0.0, None, false, true);
        assert!(session.usable_items.remaining_ticks() > 0, "active item {active_id}");
        assert_eq!(session.first_person_rendered_item().unwrap().item_id, 1);

        // A stone block should lower normally even if the player is already
        // drawing a bow, eating, drinking or blocking in the new slot.
        session.prev_swing_progress = 2.0 / 6.0;
        session.swing_progress = 3.0 / 6.0;
        let actual = session.build_first_person_pass(0.5, 0.0, 0.0);
        session.usable_items.clear_item_use();
        session.prev_swing_progress = 0.0;
        session.swing_progress = 0.0;
        let idle = session.build_first_person_pass(0.5, 0.0, 0.0);
        assert!(!actual.0.is_empty());
        assert_eq!(actual.0, idle.0, "old stone stack, active item {active_id}");
        assert_eq!(actual.1, idle.1);

        for _ in 0..2 {
            session.tick_20tps(&mut world, PlayerInput::default(), 0.0, 0.0, None, false, false);
        }
        assert_eq!(session.first_person_rendered_item().unwrap().item_id, active_id);
    }
}

#[test]
fn builtin_tile_entity_world_textures_cover_all_chests_skulls_and_banners() {
    assert_eq!(
        GameSession::builtin_te_world_texture(BuiltInTileEntity::Chest, 0),
        EntityBatchTexture::Mob(MobTextureKey::ChestNormal)
    );
    assert_eq!(
        GameSession::builtin_te_world_texture(BuiltInTileEntity::TrappedChest, 0),
        EntityBatchTexture::Extra(ExtraEntityTexture::TrappedChest)
    );
    assert_eq!(
        GameSession::builtin_te_world_texture(BuiltInTileEntity::EnderChest, 0),
        EntityBatchTexture::Extra(ExtraEntityTexture::ChestEnder)
    );
    assert_eq!(
        GameSession::builtin_te_world_texture(BuiltInTileEntity::Skull, 0),
        EntityBatchTexture::Mob(MobTextureKey::Skeleton)
    );
    assert_eq!(
        GameSession::builtin_te_world_texture(BuiltInTileEntity::Skull, 1),
        EntityBatchTexture::Extra(ExtraEntityTexture::WitherSkeleton)
    );
    assert_eq!(
        GameSession::builtin_te_world_texture(BuiltInTileEntity::Skull, 2),
        EntityBatchTexture::Mob(MobTextureKey::Zombie)
    );
    assert_eq!(
        GameSession::builtin_te_world_texture(BuiltInTileEntity::Skull, 3),
        EntityBatchTexture::Mob(MobTextureKey::Steve)
    );
    assert_eq!(
        GameSession::builtin_te_world_texture(BuiltInTileEntity::Skull, 4),
        EntityBatchTexture::Mob(MobTextureKey::Creeper)
    );
    assert_eq!(
        GameSession::builtin_te_world_texture(BuiltInTileEntity::Banner, 0),
        EntityBatchTexture::Extra(ExtraEntityTexture::DynamicBanner)
    );
}

#[test]
fn held_banner_nbt_reads_base_color_and_patterns() {
    let mut pat = NbtCompound::new();
    pat.set_string("Pattern", "cbo");
    pat.set_int("Color", 14);
    let mut be = NbtCompound::new();
    be.set_int("Base", 1);
    be.set_list("Patterns", vec![NbtTag::Compound(pat)]);
    let mut root = NbtCompound::new();
    root.insert("BlockEntityTag", NbtTag::Compound(be));
    let stack = ItemStack {
        item_id: 425,
        count: 1,
        damage: 15,
        nbt: Some(root),
    };
    let (base, patterns) = banner_item_base_and_patterns(&stack);
    assert_eq!(base, 1);
    assert_eq!(patterns, vec![("cbo".to_owned(), 14)]);
    assert_ne!(banner_spec_hash(base, &patterns), banner_spec_hash(base, &[]));

    let plain_banner = ItemStack {
        item_id: 425,
        count: 1,
        damage: 4,
        nbt: None,
    };
    assert_eq!(banner_item_base_and_patterns(&plain_banner), (4, Vec::new()));
}

#[test]
fn minimal_particle_filter_preserves_explosions_crits_and_breaks() {
    assert!(is_critical_particle_id(0)); // EXPLOSION_NORMAL
    assert!(is_critical_particle_id(1)); // EXPLOSION_LARGE
    assert!(is_critical_particle_id(2)); // EXPLOSION_HUGE
    assert!(is_critical_particle_id(9)); // CRIT
    assert!(is_critical_particle_id(10)); // CRIT_MAGIC
    assert!(is_critical_particle_id(37)); // BLOCK_CRACK
    assert!(!is_critical_particle_id(24)); // PORTAL
    assert!(!is_critical_particle_id(26)); // FLAME
}

#[test]
fn wave5c_boss_darken_sky_smooth_ramp_and_decay_match_entity_renderer() {
    // Exact vanilla `EntityRenderer.java:289-299`: +0.05/tick up to 1.0, -0.0125/tick down to 0.0.
    let mut m = 0.0_f32;
    for _ in 0..10 {
        m = step_boss_darken_sky(m, true);
    }
    assert!((m - 0.5).abs() < 1e-5, "10 ticks with Wither -> 0.5, got {m}");
    for _ in 0..15 {
        m = step_boss_darken_sky(m, true);
    }
    assert!((m - 1.0).abs() < 1e-6, "clamped at 1.0, got {m}");
    // Decay without Wither: 80 ticks from 1.0 -> 0.0
    for _ in 0..40 {
        m = step_boss_darken_sky(m, false);
    }
    assert!((m - 0.5).abs() < 1e-5, "40 ticks decay -> 0.5, got {m}");
    for _ in 0..45 {
        m = step_boss_darken_sky(m, false);
    }
    assert!(m.abs() < 1e-6, "clamped at 0.0, got {m}");
}

#[test]
fn stationary_shadows_match_uncached_projection_through_edits_and_swaps() {
    let (mut game, _, _, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    game.spawned = true;
    game.has_sky = true;
    game.time_of_day = 6000;
    for x in -5..=5 {
        for z in 0..=9 {
            world.set_block(x, 63, z, 1 << 4);
        }
    }
    for n in 0..12 {
        game.entities.spawn_player(
            10 + n,
            [n as u8; 16],
            format!("P{n}"),
            (n % 6 - 3) * 32,
            2048,
            (3 + n / 6) * 32,
            0,
            0,
        );
    }
    let sky = game.current_sky(1.);
    let draw = |g: &GameSession, w: &ClientWorld, x| {
        let out = g.build_textured_sky_and_shadows(w, [x, 65.62, 0.5], &sky, 1., false, true, 3);
        (out.shadow_verts, out.shadow_indices)
    };
    for (i, x) in [0., 1., 1., 5., 32., 32., -2., -3., 0.]
        .into_iter()
        .enumerate()
    {
        if i == 3 {
            world.apply_block_change(0, 63, 3, 20 << 4);
        }
        if i == 6 {
            game.entities.destroy_entities(&[10, 12, 16]);
        }
        let cached = draw(&game, &world, x);
        assert!(cached == draw(&game, &world, x));
        if x == 32. {
            assert!(cached.0.is_empty());
        } else {
            assert!(!cached.0.is_empty());
        }
        // A nonzero interpolation span selects the ordinary projection.
        // At partial tick 1 the actor ends at exactly its original location.
        for (_, e) in game.entities.iter_mut() {
            e.prev_x = e.x - 0.25;
        }
        let reference = draw(&game, &world, x);
        assert!(cached == reference, "shadow difference on view {i}");
        for (_, e) in game.entities.iter_mut() {
            e.prev_x = e.x;
        }
    }
}

#[test]
fn first_person_sway_preserves_per_vertex_reference_during_turns_and_swings() {
    let (mut game, _, _, _connection) = make_test_session();
    game.spawned = true;
    game.self_skin_parts = 0x7f;
    game.equipped_item_slot = 0;
    game.render_arm_yaw = 2.;
    game.prev_render_arm_yaw = -3.;
    game.render_arm_pitch = -4.;
    game.prev_render_arm_pitch = 5.;
    game.extras.skin_depth = 1.;
    let mut rgba = [255; 64 * 64 * 4];
    for (i, p) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if (i + i / 64) % 2 == 0 {
            p[3] = 0;
        }
    }
    game.extras.local_mask = valkyria_models::cosmetics::SkinMask::from_rgba(&rgba);
    for id in [0, 1, 276, 373, 358] {
        game.item_to_render = (id != 0).then(|| ItemStack::new(id, 1, 0));
        for n in 0..15 {
            game.swing_progress = if n < 6 { n as f32 / 6. } else { 0. };
            game.prev_swing_progress = if n < 6 { (n + 5) as f32 % 6. / 6. } else { 0. };
            let pt = (n % 4) as f32 * 0.25;
            let yaw = 125. - n as f32 * 13.;
            let pitch = -60. + n as f32 * 6.;
            game.render_arm_initialized = false;
            let mut reference = game.build_first_person_pass(pt, yaw, pitch);
            game.render_arm_initialized = true;
            let sway = game.first_person_hand_sway_matrix(yaw, pitch, pt);
            let rot = glam::Mat3::from_mat4(sway);
            for v in reference
                .0
                .iter_mut()
                .chain(reference.4.iter_mut().flat_map(|b| b.1.iter_mut()))
            {
                v.pos = sway.transform_point3(glam::Vec3::from(v.pos)).to_array();
                v.normal = (rot * glam::Vec3::from(v.normal))
                    .normalize_or_zero()
                    .to_array();
            }
            for _ in 0..3 {
                let frame = game.build_first_person_pass(pt, yaw, pitch);
                assert!(
                    frame == reference,
                    "first-person mismatch on item {id}, pose {n}"
                );
            }
        }
    }
}

#[test]
fn wave5c_render_arm_pitch_yaw_damping_halves_error_each_tick() {
    // Exact `EntityPlayerSP.java:483-486`: `arm += (target - arm) * 0.5`.
    let mut arm_pitch = 0.0_f32;
    let mut arm_yaw = 10.0_f32;
    arm_pitch = step_render_arm_angle(arm_pitch, 40.0);
    arm_yaw = step_render_arm_angle(arm_yaw, 50.0);
    assert!((arm_pitch - 20.0).abs() < 1e-6);
    assert!((arm_yaw - 30.0).abs() < 1e-6);
    arm_pitch = step_render_arm_angle(arm_pitch, 40.0);
    arm_yaw = step_render_arm_angle(arm_yaw, 50.0);
    assert!((arm_pitch - 30.0).abs() < 1e-6);
    assert!((arm_yaw - 40.0).abs() < 1e-6);
}

#[test]
fn wave5c_block_particle_override_maps_grass_mycelium_podzol_and_tesrs() {
    // Grass (2), Farmland (60), Mycelium (110), Podzol (3:2) -> untinted `"dirt"`
    assert_eq!(block_particle_texture_override(2, 0), Some("dirt"));
    assert_eq!(block_particle_texture_override(110, 0), Some("dirt"));
    assert_eq!(block_particle_texture_override(60, 0), Some("dirt"));
    assert_eq!(block_particle_texture_override(3, 2), Some("dirt"));
    assert_eq!(block_particle_texture_override(3, 0), None);
    // TESRs -> oak planks / obsidian / soul sand
    assert_eq!(block_particle_texture_override(54, 0), Some("planks_oak"));
    assert_eq!(block_particle_texture_override(146, 0), Some("planks_oak"));
    assert_eq!(block_particle_texture_override(63, 0), Some("planks_oak"));
    assert_eq!(block_particle_texture_override(130, 0), Some("obsidian"));
    assert_eq!(block_particle_texture_override(144, 0), Some("soul_sand"));
    assert_eq!(block_particle_texture_override(1, 0), None);
}

#[test]
fn wave5c_pickup_fx_quadratic_three_tick_flight_matches_entity_pickup_fx() {
    let mut fx = PickupFx {
        start_pos: [0.0, 64.0, 0.0],
        collector_eid: 7,
        fallback_target: [3.0, 64.0, 6.0],
        y_offset: 0.5,
        age: 0,
        max_age: 3,
        visual: PickupFxVisual::XpOrb {
            xp_value: 5,
            age_ticks: 0.0,
        },
    };
    let collector = [3.0, 64.0, 6.0];
    // At age=0, partial=0 -> t=0 -> start_pos
    let p0 = fx.interpolated_pos(collector, 0.0);
    assert!((p0[0] - 0.0).abs() < 1e-5);
    assert!((p0[1] - 64.0).abs() < 1e-5);
    assert!((p0[2] - 0.0).abs() < 1e-5);

    // At age=1, partial=0.5 -> t_lin = 1.5/3.0 = 0.5 -> t = 0.25 (quadratic!)
    fx.age = 1;
    let p_mid = fx.interpolated_pos(collector, 0.5);
    assert!((p_mid[0] - 0.75).abs() < 1e-5);
    assert!((p_mid[1] - 64.125).abs() < 1e-5);
    assert!((p_mid[2] - 1.5).abs() < 1e-5);

    // At age=2, partial=1.0 -> t_lin = 1.0 -> collector + (0, 0.5, 0)
    fx.age = 2;
    let p_end = fx.interpolated_pos(collector, 1.0);
    assert!((p_end[0] - 3.0).abs() < 1e-5);
    assert!((p_end[1] - 64.5).abs() < 1e-5);
    assert!((p_end[2] - 6.0).abs() < 1e-5);
}

#[test]
fn wave5c_shadow_full_cube_and_light_brightness_table_and_invisibility_checks() {
    // Exact vanilla `WorldProvider.generateLightBrightnessTable()`
    assert!((light_brightness_table_189(0) - 0.0).abs() < 1e-6);
    assert!((light_brightness_table_189(15) - 1.0).abs() < 1e-6);
    // Non-linear curve: level 7 -> f = 8/15 -> (7/15) / (24/15 + 1) = 7 / 39 ≈ 0.179487
    assert!((light_brightness_table_189(7) - (7.0 / 39.0)).abs() < 1e-5);

    // Full cubes receive drop shadows; slabs, stairs, fences, walls, snow, carpets, chests, enchanting tables do NOT
    assert!(is_full_cube_for_shadow(1, true));   // Stone
    assert!(is_full_cube_for_shadow(2, true));   // Grass
    assert!(is_full_cube_for_shadow(43, true));  // Double stone slab
    assert!(!is_full_cube_for_shadow(44, true)); // Stone slab
    assert!(!is_full_cube_for_shadow(53, true)); // Oak stairs
    assert!(!is_full_cube_for_shadow(54, true)); // Chest
    assert!(!is_full_cube_for_shadow(78, true)); // Snow layer
    assert!(!is_full_cube_for_shadow(85, true)); // Fence
    assert!(!is_full_cube_for_shadow(116, true)); // Enchantment table
    assert!(!is_full_cube_for_shadow(130, true)); // Ender chest
    assert!(!is_full_cube_for_shadow(139, true)); // Cobblestone wall
    assert!(!is_full_cube_for_shadow(146, true)); // Trapped chest
    assert!(!is_full_cube_for_shadow(171, true)); // Carpet
    assert!(!is_full_cube_for_shadow(0, false));  // Air

    // Invisibility logic: Potion ID 14 OR metadata invisible flag
    let mut potions = PotionEffects::new();
    assert!(!potions.has_effect(14));
    potions.add_effect(ActivePotionEffect::new(14, 0, 200, true));
    assert!(potions.has_effect(14));

    // Particle 41 (`MobAppearance`) always passes critical filter even under Minimal particles
    assert!(is_critical_particle_id(41));

    // Tab head sentinel keys are distinct from each other and from salted player UUID keys
    let sample_uuid = [0x12u8; 16];
    let ukey = tab_head_ui_icon_key(sample_uuid);
    assert_ne!(TAB_HEAD_STEVE_ICON_KEY, TAB_HEAD_ALEX_ICON_KEY);
    assert_ne!(ukey, TAB_HEAD_STEVE_ICON_KEY);
    assert_ne!(ukey, TAB_HEAD_ALEX_ICON_KEY);
}

#[test]
fn wave6c2_rain_precip_height_detects_roof_vs_open_sky() {
    let mut world = ClientWorld::new();
    world.apply_block_change(0, 63, 0, 2 << 4); // Grass ground at y=63
    let (precip_open, bid_open) = column_precip_height(&world, 0, 0);
    assert_eq!((precip_open, bid_open), (64, 2));
    // Player feet at y=64 under open sky: precip_open (64) > 64 is FALSE -> outdoor!
    assert!(!(precip_open > 64));

    world.apply_block_change(0, 66, 0, 1 << 4); // Stone roof at y=66
    let (precip_roofed, bid_roofed) = column_precip_height(&world, 0, 0);
    assert_eq!((precip_roofed, bid_roofed), (67, 1));
    // Exact EntityRenderer.java:1257: hit_y = (67 - 1) + 0.1 = 66.1 > 64 + 1 && 67 > 64 -> muffled!
    let hit_y = (precip_roofed - 1) as f64 + 0.1;
    assert!(hit_y > (64 + 1) as f64 && precip_roofed > 64);
}

#[test]
fn wave9_beacon_extension_projectile_flags_xp_light_and_falling_block_zfight_guard() {
    // 1. Beacon 40-tick smooth extension ramp vs already-active chunk load default `1.0`
    let mut te_store = TileEntityStore::new();
    let loaded_active = BlockPos::new(0, 64, 0);
    let activating = BlockPos::new(10, 64, 0);
    te_store.insert(
        loaded_active,
        TileEntityData::Beacon {
            active: true,
            levels: 4,
            primary_effect: 1,
            secondary_effect: 0,
            beam_color: [1.0, 1.0, 1.0],
        },
    );
    te_store.insert(
        activating,
        TileEntityData::Beacon {
            active: false,
            levels: 0,
            primary_effect: 0,
            secondary_effect: 0,
            beam_color: [1.0, 1.0, 1.0],
        },
    );
    let mut scales = HashMap::new();
    step_beacon_beam_scales(&mut scales, &te_store);
    assert_eq!(scales.get(&loaded_active), Some(&(1.0, 1.0)));
    assert_eq!(scales.get(&activating), Some(&(0.0, 0.0)));

    // Activate second beacon and step 40 ticks: reaches exact 1.0 at tick 40!
    te_store.insert(
        activating,
        TileEntityData::Beacon {
            active: true,
            levels: 1,
            primary_effect: 1,
            secondary_effect: 0,
            beam_color: [1.0, 1.0, 1.0],
        },
    );
    step_beacon_beam_scales(&mut scales, &te_store);
    let (p1, c1) = scales[&activating];
    assert!((p1 - 0.0).abs() < 1e-6 && (c1 - 0.025).abs() < 1e-6);
    for _ in 1..40 {
        step_beacon_beam_scales(&mut scales, &te_store);
    }
    assert!((scales[&activating].1 - 1.0).abs() < 1e-5);

    // 2. Projectile fullbright (63, 64, 72) & enchantment glint (75, effect-bearing 73)
    assert_eq!(projectile_fullbright_and_glint(63, 0), (true, false));
    assert_eq!(projectile_fullbright_and_glint(64, 0), (true, false));
    assert_eq!(projectile_fullbright_and_glint(72, 0), (true, false));
    assert_eq!(projectile_fullbright_and_glint(75, 0), (false, true));
    assert_eq!(projectile_fullbright_and_glint(73, 0), (false, false)); // Splash water bottle
    assert_eq!(projectile_fullbright_and_glint(73, 16385), (false, true)); // Splash Regen potion
    assert_eq!(projectile_fullbright_and_glint(61, 0), (false, false)); // Snowball

    // 3. XP Orb world lighting (`+7` block light clamped to 15, preserves sky light)
    assert_eq!(xp_orb_render_light(0, 0), (7, 0));
    assert_eq!(xp_orb_render_light(5, 12), (12, 12));
    assert_eq!(xp_orb_render_light(11, 4), (15, 4));

    // 4. Falling Block same-block Z-fight guard (`RenderFallingBlock.java:31`)
    let mut world = ClientWorld::new();
    let sand = 12u16 << 4;
    assert!(!should_skip_falling_block_render(&world, 4.5, 64.2, 4.5, sand));
    world.set_block(4, 64, 4, sand);
    assert!(should_skip_falling_block_render(&world, 4.5, 64.2, 4.5, sand));
    assert!(!should_skip_falling_block_render(&world, 4.5, 64.2, 4.5, 13u16 << 4));
}

#[test]
fn repeated_arm_swing_keeps_last_rendered_phase_for_hands_map_and_f5() {
    fn positions(session: &GameSession, partial: f32) -> Vec<[f32; 3]> {
        let (main, _, _, _, extra) = session.build_first_person_pass(partial, 0., 0.);
        main.into_iter()
            .chain(extra.into_iter().flat_map(|(_, vertices, _)| vertices))
            .map(|v| v.pos)
            .collect()
    }
    for id in [-1, 1, 276, 358] {
        let (mut session, _tx, rx, _connection) = make_test_session();
        let mut world = ClientWorld::new();
        world.set_block(4, 63, 2, 1 << 4);
        session.spawned = true;
        session.physics = PlayerPhysicsState::new(4.5, 64., 2.5, 0., 0.);
        session.physics.on_ground = true;
        session.inventory.slots[36] = (id > 0).then(|| ItemStack::new(id, 1, 0));
        session.item_to_render = session.inventory.slots[36].clone();
        session.equipped_item_slot = 0;
        session.equip_progress = 1.;
        session.prev_equip_progress = 1.;
        let tick = |s: &mut GameSession, w: &mut ClientWorld| {
            s.tick_20tps(w, PlayerInput::default(), 0., 0., None, false, false);
        };
        session.trigger_arm_swing();
        for _ in 0..4 {
            tick(&mut session, &mut world);
        }
        let last = positions(&session, 1.);
        assert!(!last.is_empty());
        assert_eq!(session.self_interpolated_anim(1., 0., 0.).swing_progress, 0.5);

        session.trigger_arm_swing();
        assert_eq!(positions(&session, 1.), last, "pre-tick pose for {id}");
        tick(&mut session, &mut world);
        assert_eq!(positions(&session, 0.), last, "restart discontinuity for {id}");
        assert_ne!(positions(&session, 0.5), last);
        for (partial, phase) in [(0., 0.5), (0.25, 0.625), (0.5, 0.75), (0.75, 0.875), (1., 1.)] {
            assert_eq!(session.self_interpolated_anim(partial, 0., 0.).swing_progress, phase);
        }
        tick(&mut session, &mut world);
        assert!((session.interpolated_arm_swing(0.5) - 1. / 12.).abs() < 1e-6);
        for _ in 0..6 {
            tick(&mut session, &mut world);
        }
        assert_eq!(session.interpolated_arm_swing(0.5), 0.);
        assert!(!session.swing_in_progress);
        assert_eq!(rx.try_iter().filter(|p| matches!(p, ClientPacket::Animation)).count(), 2);
    }
}

#[test]
fn held_mining_restarts_swing_before_sampling_the_tick() {
    let (mut session, _tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    let target = BlockPos::new(4, 65, 4);
    world.set_block(4, 63, 2, 1 << 4);
    world.set_block(target.x, target.y, target.z, 49 << 4);
    session.spawned = true;
    session.gamemode = 0;
    session.physics = PlayerPhysicsState::new(4.5, 64., 2.5, 0., 0.);
    session.physics.on_ground = true;
    session.left_click_counter = 0;
    // At 20 TPS the repeated six-tick swing wraps when the fourth interval ends.
    for tick in 0..17 {
        session.tick_20tps_with_click(
            &mut world, PlayerInput::default(), 0., 0., Some((target, Face::North)),
            true, false, tick == 0,
        );
        let expected = if tick == 0 { 0. } else { [0.75, 1./12., 0.25, 5./12.][tick % 4] };
        let observed = session.interpolated_arm_swing(0.5);
        assert!((observed - expected).abs() < 1e-6, "tick {tick}: {observed} vs {expected}");
    }
}

#[test]
fn changing_swing_duration_keeps_the_previous_sample() {
    let (mut session, _tx, _rx, _connection) = make_test_session();
    session.trigger_arm_swing();
    for _ in 0..3 {
        session.tick_arm_swing(0, 0);
    }
    assert_eq!(session.interpolated_arm_swing(1.), 2. / 6.);
    session.tick_arm_swing(2, 0);
    assert_eq!(session.interpolated_arm_swing(0.), 2. / 6.);
    assert_eq!(session.interpolated_arm_swing(1.), 3. / 4.);
    session.trigger_arm_swing();
    session.tick_arm_swing(0, 2);
    assert_eq!(session.interpolated_arm_swing(0.5), 0.875);
    session.tick_arm_swing(0, 2);
    assert_eq!(session.interpolated_arm_swing(1.), 0.1);
}

#[test]
fn first_person_f5_settle_and_hand_angles() {
    use crate::session::render_world_fx::arm_yaw_delta;
    assert_eq!(arm_yaw_delta(179., -179.), 2.);
    assert_eq!(arm_yaw_delta(-179., 179.), -2.);
    let (mut g, _tx, _rx, _conn) = make_test_session();
    g.elapsed_secs = 1.;
    g.extras.perspective_changed_at = Some(1.);
    g.prev_equip_progress = 1.;
    g.equip_progress = 1.;
    assert!((g.hand_height(0.) - 0.945).abs() < 0.001);
    g.extras.reduce_motion = true;
    assert_eq!(g.hand_height(0.), 1.);
    g.extras.reduce_motion = false;
    g.elapsed_secs = 1.13;
    assert_eq!(g.hand_height(0.), 1.);
    g.prev_equip_progress = 0.;
    let heights = (0..=20).map(|i| g.hand_height(i as f32 / 20.)).collect::<Vec<_>>();
    assert!(heights.windows(2).all(|p| p[0] <= p[1]));
}
