use super::make_test_session;

/// Optional cross-implementation fixtures from the owner’s local vanilla 1.8.9 JAR.
/// Uses make_test_session's in-memory channels and never joins a server.
#[test]
#[ignore = "requires offline vanilla combat.tsv"]
fn vanilla_trace_melee_momentum() {
    let dir = std::path::PathBuf::from(std::env::var_os("VALK_VANILLA_TRACES").unwrap());
    let (mut game, _tx, _rx, _connection) = make_test_session();
    game.spawned = true;
    game.gamemode = 0;
    let mut count = 0;
    let mut kinds = std::collections::BTreeSet::new();
    let data = std::fs::read_to_string(dir.join("combat.tsv")).unwrap();
    for line in data.lines() {
        let mut f = line.split_whitespace();
        let kind = f.next().unwrap();
        kinds.insert(kind);
        let id = 100 + count;
        match kind {
            "player" => {
                game.entities.spawn_player(
                    id,
                    [count as u8; 16],
                    "Other".into(),
                    272,
                    2048,
                    278,
                    0,
                    0,
                );
            }
            "painting" => {
                game.entities
                    .spawn_painting(id, "Kebab".into(), 8, 64, 9, 0);
            }
            "orb" => {
                game.entities.spawn_xp_orb(id, 272, 2048, 278);
            }
            _ if kind.starts_with("mob") => {
                game.entities.spawn_mob(
                    id,
                    kind[3..].parse().unwrap(),
                    272,
                    2048,
                    278,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                );
            }
            _ => {
                let object = kind.strip_prefix("obj").unwrap().parse().unwrap();
                game.entities
                    .spawn_object(id, object, 272, 2048, 278, 0, 0, 0, 0, 0);
            }
        }
        let sprint: bool = f.next().unwrap().parse().unwrap();
        game.physics.set_sprinting(sprint);
        game.physics.motion_x = f.next().unwrap().parse().unwrap();
        game.physics.motion_y = -0.0784;
        game.physics.motion_z = f.next().unwrap().parse().unwrap();
        let expected: [f64; 3] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
        let next_sprint: bool = f.next().unwrap().parse().unwrap();
        game.handle_left_click_entity(id);
        let p = &game.physics;
        assert_eq!(
            [p.motion_x, p.motion_y, p.motion_z],
            expected,
            "case {count}: {kind}"
        );
        assert_eq!(p.sprinting, next_sprint, "case {count}: {kind}");
        count += 1;
    }
    assert_eq!((count, kinds.len()), (160, 20));
}

#[test]
#[ignore = "requires offline vanilla walk.tsv"]
fn vanilla_trace_walking_events() {
    use valkyria_physics::{EntityAction as A, PlayerPhysicsState, WalkingPacket as W};
    let dir = std::path::PathBuf::from(std::env::var_os("VALK_VANILLA_TRACES").unwrap());
    let mut p = PlayerPhysicsState::new(0., 0., 0., 0., 0.);
    let mut count = 0;
    for line in std::fs::read_to_string(dir.join("walk.tsv"))
        .unwrap()
        .lines()
    {
        let mut f = line.split_whitespace();
        let [x, y, z] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
        p.set_position(x, y, z);
        p.yaw = f.next().unwrap().parse().unwrap();
        p.pitch = f.next().unwrap().parse().unwrap();
        p.on_ground = f.next().unwrap().parse().unwrap();
        p.set_sprinting(f.next().unwrap().parse().unwrap());
        p.sneaking = f.next().unwrap().parse().unwrap();
        let current = f.next().unwrap().parse().unwrap();
        let mut events = Vec::new();
        for packet in p.build_walking_packets_for_view(current) {
            let code = match packet {
                W::EntityAction(a) => match a {
                    A::StartSneaking => "A0".into(),
                    A::StopSneaking => "A1".into(),
                    A::StartSprinting => "A3".into(),
                    A::StopSprinting => "A4".into(),
                },
                W::OnGroundOnly { on_ground } => format!("M00{}", u8::from(on_ground)),
                W::Position {
                    x: px,
                    y: py,
                    z: pz,
                    on_ground,
                } => {
                    assert_eq!([px, py, pz], [x, y, z]);
                    format!("M10{}", u8::from(on_ground))
                }
                W::Look {
                    yaw,
                    pitch,
                    on_ground,
                } => {
                    assert_eq!([yaw, pitch], [p.yaw, p.pitch]);
                    format!("M01{}", u8::from(on_ground))
                }
                W::PositionLook {
                    x: px,
                    y: py,
                    z: pz,
                    yaw,
                    pitch,
                    on_ground,
                } => {
                    assert_eq!([px, py, pz], [x, y, z]);
                    assert_eq!([yaw, pitch], [p.yaw, p.pitch]);
                    format!("M11{}", u8::from(on_ground))
                }
            };
            events.push(code);
        }
        let result = if events.is_empty() {
            "-".to_string()
        } else {
            events.join(",")
        };
        assert_eq!(result, f.next().unwrap(), "walking tick {count}");
        count += 1;
    }
    assert_eq!(count, 2000);
}

/// Measure the difference between timer policies rather than declaring either correct.
/// The launcher-free runner passes the frame cap verified against app_runner.rs.
#[test]
#[ignore = "requires offline vanilla stall.tsv and the frame cap"]
fn vanilla_trace_frame_pauses() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
    use valkyria_world::ClientWorld;
    use std::fmt::Write;
    let dir = std::path::PathBuf::from(std::env::var_os("VALK_VANILLA_TRACES").unwrap());
    let cap: f32 = std::env::var("VALK_TEST_FRAME_CAP")
        .unwrap()
        .parse()
        .unwrap();
    let mut report = String::from(
        "milliseconds\tvanilla_ticks\tclient_ticks\tvanilla_remainder\tclient_remainder\n",
    );
    let mut differences = 0;
    let mut rows = 0;
    for line in std::fs::read_to_string(dir.join("stall.tsv"))
        .unwrap()
        .lines()
    {
        let mut f = line.split_whitespace();
        let ms: u64 = f.next().unwrap().parse().unwrap();
        let expected: u64 = f.next().unwrap().parse().unwrap();
        let residual: f32 = f.next().unwrap().parse().unwrap();
        let (mut game, _tx, _rx, _connection) = make_test_session();
        game.spawned = true;
        let mut state = SessionInputState::default();
        let mut world = ClientWorld::new();
        world.set_block(4, 63, 2, 16);
        let camera = CameraState {
            pos: [4.5, 65.62, 2.5],
            yaw_rad: 0.,
            pitch_rad: 0.,
        };
        let input = FrameInput {
            display_width: 1280,
            display_height: 720,
            mouse_grabbed: true,
            ..Default::default()
        };
        let delta = std::time::Duration::from_millis(ms).as_secs_f32().min(cap);
        let before = game.tick_count;
        let _frame = game.update_with_app_state(
            &mut world,
            &camera,
            &input,
            delta,
            60.,
            &mut state,
            &LiveKeyBindings::default(),
            false,
            false,
            false,
            8,
            false,
        );
        let actual = game.tick_count - before;
        let phase = game.tick_accum / 0.05;
        if actual != expected || (phase - residual).abs() > 1e-5 {
            differences += 1;
        }
        writeln!(report, "{ms}\t{expected}\t{actual}\t{residual}\t{phase}").unwrap();
        rows += 1;
    }
    assert_eq!(rows, 16);
    std::fs::write(dir.join("frame-pauses.tsv"), report).unwrap();
    println!("Observed {differences} timer differences over {rows} supplied frame intervals.");
}

/// Replay the same ordered corrections one at a time and with several delivery
/// groupings. This exercises the receive queue and acknowledgements in memory.
#[test]
#[ignore = "requires offline vanilla corrections.tsv"]
fn vanilla_trace_correction_batches() {
    use valkyria_protocol::{ClientPacket, ServerPacket};
    use valkyria_world::ClientWorld;
    let dir = std::path::PathBuf::from(std::env::var_os("VALK_VANILLA_TRACES").unwrap());
    let data = std::fs::read_to_string(dir.join("corrections.tsv")).unwrap();
    let rows = data.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 256);
    for size in [1, 2, 7, 32, 256] {
        let (mut game, tx, rx, _connection) = make_test_session();
        let mut world = ClientWorld::new();
        game.physics.set_position(8.5, 64., 8.5);
        game.physics.yaw = 175.;
        game.physics.pitch = 15.;
        game.physics.motion_x = 0.25;
        game.physics.motion_y = 0.18;
        game.physics.motion_z = -0.28;
        for chunk in rows.chunks(size) {
            let mut expected = Vec::new();
            for record in chunk {
                let mut f = record.split_whitespace();
                let flags = f.next().unwrap().parse().unwrap();
                let [x, y, z] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
                let [yaw, pitch] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
                tx.send(ServerPacket::PlayerPosLook {
                    x,
                    y,
                    z,
                    yaw,
                    pitch,
                    flags,
                })
                .unwrap();
                let pos: [f64; 3] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
                let rotation: [f32; 2] =
                    std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
                let ground: bool = f.next().unwrap().parse().unwrap();
                let velocity: [f64; 3] =
                    std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
                expected.push((pos, rotation, ground, velocity));
            }
            game.pump_packets(&mut world)
                .expect("missing camera update");
            let mut replies = rx.try_iter().filter_map(|packet| match packet {
                ClientPacket::PlayerPosLook {
                    x,
                    y,
                    z,
                    yaw,
                    pitch,
                    on_ground,
                } => Some(([x, y, z], [yaw, pitch], on_ground)),
                _ => None,
            });
            for &(pos, rotation, ground, _) in &expected {
                assert_eq!(
                    replies.next(),
                    Some((pos, rotation, ground)),
                    "batch size {size}"
                );
            }
            assert!(replies.next().is_none());
            let (pos, rotation, _, velocity) = *expected.last().unwrap();
            let p = &game.physics;
            assert_eq!(pos, [p.pos_x, p.pos_y, p.pos_z]);
            assert_eq!(rotation, [p.yaw, p.pitch]);
            assert_eq!(velocity, [p.motion_x, p.motion_y, p.motion_z]);
        }
    }
}

/// Offline attack + use audit. Compare game actions and blocking transitions,
/// including a missed target, key releases, and multiple presses within a tick.
#[test]
#[ignore = "requires offline vanilla sword.tsv"]
fn vanilla_trace_sword_overlap() {
    use super::{ClientPacket, ClientWorld, ItemStack, PlayerPhysicsState, SessionScreen};
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
    use valkyria_ui::{
        details::Field,
        overlay_state::{ModId, OverlayProfile},
    };
    use std::fmt::Write;
    let dir = std::path::PathBuf::from(std::env::var_os("VALK_VANILLA_TRACES").unwrap());
    let data = std::fs::read_to_string(dir.join("sword.tsv")).unwrap();
    let mut audit = String::from(
        "frame_order\tanimations\troute\ttick\tleft\tright\theld\ttarget\tvanilla\tclient\tuse_expected\tuse_actual\tleft_delay_expected\tleft_delay_actual\tright_delay_expected\tright_delay_actual\n",
    );
    let mut baseline = Vec::new();
    let mut changed = 0;
    let mut reordered = 0;
    let mut attack_changes = 0;
    for (classic, split) in [(false, 0), (true, 0), (true, 1), (true, 2)] {
        let mut profile = OverlayProfile::default_profile();
        let settings = profile.get_mut(ModId::OldAnimations);
        settings.enabled = classic;
        settings.animations.classic_block = true;
        settings.set(Field::ClassicUseSwing, 2);
        settings.set(Field::ClassicEatSwing, 2);
        let mut action_diff = [0; 2];
        let mut state_diff = [0; 2];
        let mut total = [0; 2];
        let mut session = None;
        let mut world = ClientWorld::new();
        for (index, line) in data.lines().enumerate() {
            let mut f = line.split_whitespace();
            let id: u16 = f.next().unwrap().parse().unwrap();
            let tick: u8 = f.next().unwrap().parse().unwrap();
            let left: u8 = f.next().unwrap().parse().unwrap();
            let right: u8 = f.next().unwrap().parse().unwrap();
            let held: u8 = f.next().unwrap().parse().unwrap();
            let target: bool = f.next().unwrap().parse().unwrap();
            let blocking: bool = f.next().unwrap().parse().unwrap();
            let left_delay: i32 = f.next().unwrap().parse().unwrap();
            let right_delay: i32 = f.next().unwrap().parse().unwrap();
            let events = f.next().unwrap();
            if tick == 0 {
                world = ClientWorld::new();
                world.set_block(8, 63, 7, 16);
                let (mut game, tx, rx, live) = make_test_session();
                game.spawned = true;
                game.gamemode = 0;
                game.physics = PlayerPhysicsState::new(8.5, 64., 7.23, 0., 0.);
                game.physics.on_ground = true;
                game.inventory.slots[36] = Some(ItemStack::new(276, 1, 0));
                game.item_to_render = game.inventory.slots[36].clone();
                game.equipped_item_slot = 0;
                game.visuals.sync(&profile, 0., false);
                game.entities
                    .spawn_player(401, [8; 16], "Other".into(), 272, 2048, 296, 0, 0);
                game.set_screen(SessionScreen::None);
                let mut state = SessionInputState {
                    overlay_enabled_for_app: true,
                    ..Default::default()
                };
                *state.overlay.store.profile_mut() = profile.clone();
                session = Some((game, tx, rx, live, state));
            }
            let (game, _, rx, _, state) = session.as_mut().unwrap();
            let camera = CameraState {
                pos: [8.5, 65.62, 7.23],
                yaw_rad: if target {
                    std::f32::consts::FRAC_PI_2
                } else {
                    0.
                },
                pitch_rad: 0.,
            };
            // Deliver the same edges all at once, or distribute them over two
            // render frames in either order. The tick sees identical held state.
            let mut frame = |l: u8, r: u8, buttons: u8, seconds: f32| {
                let input = FrameInput {
                    display_width: 1280,
                    display_height: 720,
                    mouse_grabbed: true,
                    yaw_rad: camera.yaw_rad,
                    pitch_rad: camera.pitch_rad,
                    left_mouse_down: buttons & 1 != 0,
                    right_mouse_down: buttons & 2 != 0,
                    left_click_count: l,
                    right_click_count: r,
                    left_click_pressed: l > 0,
                    right_click_pressed: r > 0,
                    ..Default::default()
                };
                game.update_with_app_state(
                    &mut world,
                    &camera,
                    &input,
                    seconds,
                    1. / seconds,
                    state,
                    &LiveKeyBindings::default(),
                    false,
                    false,
                    false,
                    8,
                    false,
                );
            };
            if split == 0 {
                frame(left, right, held, 0.05);
            } else {
                let a = u8::from(left > 1 || left > 0 && split == 1);
                let b = u8::from(right > 1 || right > 0 && split == 2);
                let buttons = held & (u8::from(a == left) | (u8::from(b == right) << 1));
                frame(a, b, buttons, 0.025);
                frame(left - a, right - b, held, 0.025);
            }
            let mut got = String::new();
            for message in rx.try_iter() {
                match message {
                    ClientPacket::Animation => got.push('S'),
                    ClientPacket::UseEntity { action: 1, .. } => got.push('A'),
                    ClientPacket::UseEntity { action: 0, .. } => got.push('I'),
                    ClientPacket::UseEntityAt { .. } => got.push('T'),
                    ClientPacket::PlayerBlockPlacementStack { .. }
                    | ClientPacket::PlayerBlockPlacement { .. } => got.push('B'),
                    ClientPacket::PlayerDigging { status: 5, .. } => got.push('R'),
                    ClientPacket::PlayerDigging { .. } => got.push('D'),
                    _ => {}
                }
            }
            if got.is_empty() {
                got.push('-');
            }
            let actual = (
                got.clone(),
                game.is_using_item(),
                game.left_click_counter,
                game.right_click_delay,
            );
            if split != 0 {
                reordered += usize::from(baseline[index] != actual);
            } else if classic {
                changed += usize::from(baseline[index] != actual)
            } else {
                baseline.push(actual);
            }
            attack_changes += usize::from(got.matches('A').count() != events.matches('A').count());
            let group = usize::from(id > 512);
            total[group] += 1;
            let state = blocking != game.is_using_item()
                || left_delay != game.left_click_counter as i32
                || right_delay != game.right_click_delay as i32;
            action_diff[group] += usize::from(got != events);
            state_diff[group] += usize::from(state);
            if got != events || state {
                writeln!(audit,"{split}\t{classic}\t{id}\t{tick}\t{left}\t{right}\t{held}\t{target}\t{events}\t{got}\t{blocking}\t{}\t{left_delay}\t{}\t{right_delay}\t{}",game.is_using_item(),game.left_click_counter,game.right_click_delay).unwrap();
            }
        }
        println!(
            "Old Animations {classic} | frame order {split} | samples {total:?} | action differences {action_diff:?} | blocking or delay differences {state_diff:?}"
        );
        assert_eq!(total, [3584, 108]);
        assert_eq!((action_diff[0], state_diff[0]), (0, 0));
    }
    std::fs::write(dir.join("sword-diff.tsv"), audit).unwrap();
    println!("Action/state differences from toggling Old Animations: {changed}");
    println!(
        "Action/state differences from rendering order: {reordered}. Attack count differences: {attack_changes}"
    );
    assert_eq!((changed, reordered, attack_changes), (0, 0, 0));
}
