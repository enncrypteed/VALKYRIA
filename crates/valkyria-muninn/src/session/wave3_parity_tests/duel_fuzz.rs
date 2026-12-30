//! Serverless fight replay. External data supplies both simulated players'
//! snapshots and incoming impulses. The game still resolves actual input,
//! attack eligibility, entity targeting, blocking, movement and HUD state.
use super::{
    ClientWorld, ItemStack, PlayerPhysicsState, ServerPacket, SessionScreen, make_test_session,
};
use crate::app_controller::SessionInputState;
use valkyria_protocol::WorldBorderEvent;
use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
use valkyria_ui::{details::Field, overlay_state::ModId};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::PathBuf;

fn run(fight: &[&str], side: usize, frames: u8, out: &mut String) {
    let (mut game, tx, rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    for x in 0..16 {
        for z in 0..16 {
            world.set_block(x, 63, z, 16);
        }
    }
    game.spawned = true;
    game.gamemode = 0;
    game.has_valid_health = true;
    game.health = 20.;
    let yaw = if side == 0 { -90. } else { 90. };
    let start = if side == 0 { 6.75 } else { 9.25 };
    game.physics = PlayerPhysicsState::new(start, 64., 8.5, yaw, 0.);
    game.physics.on_ground = true;
    game.world_border
        .apply(WorldBorderEvent::SetCenter { x: 8., z: 8. }, 0.);
    game.world_border
        .apply(WorldBorderEvent::SetSize { diameter: 12. }, 0.);
    game.inventory.slots[36] = Some(ItemStack::new(276, 1, 0));
    game.item_to_render = game.inventory.slots[36].clone();
    game.equipped_item_slot = 0;
    game.entities
        .spawn_player(401, [8; 16], "Opponent".into(), 256, 2048, 272, 0, 0);
    game.set_screen(SessionScreen::None);
    let mut state = SessionInputState {
        overlay_enabled_for_app: true,
        ..Default::default()
    };
    let profile = state.overlay.store.profile_mut();
    let cfg = profile.get_mut(ModId::OldAnimations);
    cfg.enabled = true;
    cfg.animations.classic_block = true;
    cfg.set(Field::ClassicUseSwing, 2);
    profile.get_mut(ModId::Cps).enabled = true;
    game.visuals.sync(profile, 0., false);
    let keys = LiveKeyBindings::default();
    let mut clicks: VecDeque<(f64, u8, u8)> = VecDeque::new();
    let mut expected = [0usize; 2];
    let dt = 0.05 / (frames as f32);
    for (time, step) in fight.iter().skip(side).step_by(2).enumerate() {
        let mut f = step.split_whitespace();
        let seed = f.next().unwrap();
        let tick: usize = f.next().unwrap().parse().unwrap();
        assert_eq!(tick, time);
        assert_eq!(side, f.next().unwrap().parse::<usize>().unwrap());
        let [l, r, buttons, m] = std::array::from_fn(|_| f.next().unwrap().parse::<u8>().unwrap());
        let [vx, vy] = std::array::from_fn(|_| f.next().unwrap().parse::<i16>().unwrap());
        let [x, y, z] = std::array::from_fn(|_| f.next().unwrap().parse::<f64>().unwrap());
        if vx != 0 || vy != 0 {
            tx.send(ServerPacket::EntityVelocity {
                entity_id: game.self_entity_id,
                vx,
                vy,
                vz: 0,
            })
            .unwrap();
            tx.send(ServerPacket::UpdateHealth {
                health: game.health - 0.25,
                food: 20,
                saturation: 5.,
            })
            .unwrap();
        }
        let entity = game.entities.get_mut(401).unwrap();
        entity.x = x;
        entity.y = y;
        entity.z = z;
        entity.prev_x = x;
        entity.prev_y = y;
        entity.prev_z = z;
        let eye = [
            game.physics.pos_x,
            game.physics.pos_y + f64::from(game.physics.eye_height()),
            game.physics.pos_z,
        ];
        let contact = game.raycast_target_ex(&world, eye, yaw, 0.).1.is_some();
        let camera = CameraState {
            pos: eye,
            yaw_rad: if side == 0 { 0. } else { std::f32::consts::PI },
            pitch_rad: 0.,
        };
        let before = game.tick_count;
        let mut counter = (0, 0);
        for sample in 0..frames {
            // The same input reaches a single frame or several subframes.
            let distribute = |n: u8| n / frames + u8::from(sample < n % frames);
            let left = distribute(l);
            let right = distribute(r);
            let input = FrameInput {
                display_width: 1280,
                display_height: 720,
                mouse_grabbed: true,
                yaw_rad: camera.yaw_rad,
                pitch_rad: 0.,
                left_mouse_down: buttons & 1 != 0,
                right_mouse_down: buttons & 2 != 0,
                left_click_count: left,
                right_click_count: right,
                left_click_pressed: left != 0,
                right_click_pressed: right != 0,
                forward: m & 1 != 0,
                back: m & 2 != 0,
                left: m & 4 != 0,
                right: m & 8 != 0,
                jump: m & 16 != 0,
                sneak: m & 32 != 0,
                sprint: m & 64 != 0,
                ..Default::default()
            };
            game.update_with_app_state(
                &mut world,
                &camera,
                &input,
                dt,
                1. / dt,
                &mut state,
                &keys,
                false,
                false,
                false,
                8,
                false,
            );
            clicks.push_back((game.elapsed_secs, left, right));
            expected[0] += left as usize;
            expected[1] += right as usize;
            while clicks
                .front()
                .is_some_and(|(then, _, _)| game.elapsed_secs - then > 1.)
            {
                let (_, a, b) = clicks.pop_front().unwrap();
                expected[0] -= a as usize;
                expected[1] -= b as usize;
            }
            counter = state.overlay.prune_clicks(game.elapsed_secs);
        }
        assert_eq!(game.tick_count - before, 1, "{seed} {tick}");
        let act = super::sword_fuzz::events(&rx);
        let p = &game.physics;
        assert!(
            [
                p.pos_x, p.pos_y, p.pos_z, p.motion_x, p.motion_y, p.motion_z
            ]
            .into_iter()
            .all(f64::is_finite)
        );
        writeln!(out,"{seed} {tick} {side} {frames} {contact} {act} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            game.is_using_item(),game.left_click_counter,game.right_click_delay,
            p.pos_x,p.pos_y,p.pos_z,p.motion_x,p.motion_y,p.motion_z,p.on_ground,p.sprinting,
            counter.0,counter.1,expected[0],expected[1],game.overlay_combo_count,
            game.overlay_last_reach_blocks).unwrap();
    }
}

#[test]
#[ignore = "reads generated 1.8.9 sparring fixtures"]
fn offline_duel_fuzz() {
    let dir = PathBuf::from(std::env::var_os("VALK_SWORD_FUZZ_DIR").unwrap());
    let data = std::fs::read_to_string(dir.join("duel.tsv")).unwrap();
    let all: Vec<_> = data.lines().collect();
    let bouts = all
        .chunk_by(|a, b| a.split_once(' ').unwrap().0 == b.split_once(' ').unwrap().0)
        .collect::<Vec<_>>();
    assert!(!bouts.is_empty());
    let mut results = String::new();
    std::thread::scope(|scope| {
        let mut jobs = Vec::new();
        for slice in bouts.chunks(bouts.len().div_ceil(5)) {
            jobs.push(
                std::thread::Builder::new()
                    .stack_size(12 * 1024 * 1024)
                    .spawn_scoped(scope, move || {
                        let mut out = String::new();
                        for bout in slice {
                            for side in [0, 1] {
                                for frames in [1, 4] {
                                    run(bout, side, frames, &mut out);
                                }
                            }
                        }
                        out
                    })
                    .unwrap(),
            );
        }
        for job in jobs {
            results.push_str(&job.join().unwrap())
        }
    });
    println!(
        "{} bouts, {} side-ticks replayed at two frame rates",
        bouts.len(),
        all.len()
    );
    std::fs::write(dir.join("rust-duel.tsv"), results).unwrap();
}
