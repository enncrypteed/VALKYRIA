//! Differential replay of physically consistent input edges supplied by the
//! offline Java 1.8.9 test lab. There is no live transport or OS mouse input.
use super::{
    ClientPacket, ClientWorld, ItemStack, PlayerPhysicsState, SessionScreen, make_test_session,
};
use crate::app_controller::SessionInputState;
use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
use valkyria_ui::{details::Field, overlay_state::ModId};
use std::fmt::Write as _;
use std::path::PathBuf;

pub(super) fn events(rx: &std::sync::mpsc::Receiver<ClientPacket>) -> String {
    let mut trace = String::new();
    for message in rx.try_iter() {
        let c = match message {
            ClientPacket::Animation => 'S',
            ClientPacket::UseEntity { action: 1, .. } => 'A',
            ClientPacket::UseEntity { action: 0, .. } => 'I',
            ClientPacket::UseEntityAt { .. } => 'T',
            ClientPacket::PlayerBlockPlacementStack { face, .. }
            | ClientPacket::PlayerBlockPlacement { face, .. } => {
                if face == -1 {
                    'B'
                } else {
                    'P'
                }
            }
            ClientPacket::PlayerDigging { status: 5, .. } => 'R',
            ClientPacket::PlayerDigging { status: 0, .. } => 'D',
            ClientPacket::PlayerDigging { status: 1, .. } => 'X',
            ClientPacket::PlayerDigging { status: 2, .. } => 'F',
            ClientPacket::PlayerDigging { .. } => '?',
            _ => continue,
        };
        trace.push(c);
    }
    if trace.is_empty() {
        trace.push('-')
    }
    trace
}

/// Each token contains one frame's time in 12.5 ms units, press counts,
/// final button state and aim (empty, player, stone).
fn replay(seed: &str, steps: &str, classic: bool, output: &mut String) {
    let (mut game, _tx, rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    world.set_block(8, 63, 7, 16);
    if std::env::var_os("VALK_SWORD_WALL").is_some() {
        world.set_block(10, 65, 7, 16);
    }
    game.spawned = true;
    game.gamemode = 0;
    game.physics = PlayerPhysicsState::new(8.5, 64., 7.23, 0., 0.);
    game.physics.on_ground = true;
    game.inventory.slots[36] = Some(ItemStack::new(276, 1, 0));
    game.item_to_render = game.inventory.slots[36].clone();
    game.equipped_item_slot = 0;
    game.entities
        .spawn_player(401, [8; 16], "Other".into(), 272, 2048, 296, 0, 0);
    game.set_screen(SessionScreen::None);
    let mut state = SessionInputState {
        overlay_enabled_for_app: true,
        ..Default::default()
    };
    let profile = state.overlay.store.profile_mut();
    let settings = profile.get_mut(ModId::OldAnimations);
    settings.enabled = classic;
    settings.animations.classic_block = true;
    settings.set(Field::ClassicUseSwing, 2);
    settings.set(Field::ClassicEatSwing, 2);
    game.visuals.sync(profile, 0., false);
    let bindings = LiveKeyBindings::default();
    for (step, group) in steps.split_whitespace().enumerate() {
        let before = game.tick_count;
        let mut units = 0u32;
        for token in group.split('/') {
            let mut fields = token.split(',').map(|s| s.parse::<u8>().unwrap());
            let [span, l, r, held, aim] = std::array::from_fn(|_| fields.next().unwrap());
            assert!(fields.next().is_none() && (1..=8).contains(&span) && held <= 3 && aim <= 2);
            units += u32::from(span);
            let camera = CameraState {
                pos: [8.5, 65.62, 7.23],
                yaw_rad: match aim {
                    1 => std::f32::consts::FRAC_PI_2,
                    2 => 0.,
                    _ => -std::f32::consts::FRAC_PI_2,
                },
                pitch_rad: 0.,
            };
            let input = FrameInput {
                display_width: 1280,
                display_height: 720,
                mouse_grabbed: true,
                yaw_rad: camera.yaw_rad,
                pitch_rad: camera.pitch_rad,
                left_mouse_down: held & 1 != 0,
                right_mouse_down: held & 2 != 0,
                left_click_count: l,
                right_click_count: r,
                left_click_pressed: l > 0,
                right_click_pressed: r > 0,
                ..Default::default()
            };
            let dt = f32::from(span) / 80.;
            game.update_with_app_state(
                &mut world,
                &camera,
                &input,
                dt,
                1. / dt,
                &mut state,
                &bindings,
                false,
                false,
                false,
                8,
                false,
            );
            let p = &game.physics;
            assert!(
                [
                    p.pos_x, p.pos_y, p.pos_z, p.motion_x, p.motion_y, p.motion_z
                ]
                .iter()
                .all(|v| v.is_finite()),
                "nonfinite state {seed} step {step}"
            );
        }
        assert!(units == 4 || units == 8);
        let trace = events(&rx);
        writeln!(
            output,
            "{seed} {step} {} {} {} {} {} {}",
            u8::from(classic),
            game.tick_count - before,
            u8::from(game.is_using_item()) | (u8::from(game.is_hitting_block()) << 1),
            game.left_click_counter,
            game.right_click_delay,
            trace
        )
        .unwrap();
    }
}

#[test]
#[ignore = "reads generated 1.8.9 offline sword fuzz traces"]
fn offline_sword_fuzz() {
    let dir = PathBuf::from(
        std::env::var_os("VALK_SWORD_FUZZ_DIR").expect("set the offline fixture directory"),
    );
    let data = std::fs::read_to_string(dir.join("cases.txt")).unwrap();
    let routes: Vec<_> = data.lines().filter(|s| !s.trim().is_empty()).collect();
    assert!(!routes.is_empty());
    let parallelism = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    let mut report = String::new();
    std::thread::scope(|scope| {
        let mut jobs = Vec::new();
        for slice in routes.chunks(routes.len().div_ceil(parallelism)) {
            jobs.push(
                std::thread::Builder::new()
                    .stack_size(12 * 1024 * 1024)
                    .spawn_scoped(scope, move || {
                        let mut local = String::new();
                        for row in slice {
                            let (seed, steps) = row.split_once(' ').unwrap();
                            for classic in [false, true] {
                                replay(seed, steps, classic, &mut local);
                            }
                        }
                        local
                    })
                    .unwrap(),
            );
        }
        for job in jobs {
            report.push_str(&job.join().unwrap())
        }
    });
    println!(
        "{} cases replayed twice, {} observations",
        routes.len(),
        report.lines().count()
    );
    std::fs::write(dir.join("actual.tsv"), report).unwrap();
}
