//! Serverless knockback and contact tests. Pair the game session with a memory queue.
//! The fixture contains synthetic worlds, inputs, impulses and authoritative positions.
use super::{
    ClientWorld, ItemStack, PlayerInput, PlayerPhysicsState, ServerPacket, SessionScreen,
    make_test_session,
};
use valkyria_physics::{Aabb, PhysicsWorld};
use valkyria_protocol::WorldBorderEvent;
use std::fmt::Write as _;
use std::path::PathBuf;

fn overlap(world: &ClientWorld, p: &PlayerPhysicsState) -> bool {
    let b = p.bb;
    let e = 1e-7;
    let inner = Aabb::from_raw(
        b.min_x + e,
        b.min_y + e,
        b.min_z + e,
        b.max_x - e,
        b.max_y - e,
        b.max_z - e,
    );
    let mut boxes = Vec::new();
    world.collect_block_aabbs(inner, &mut boxes);
    !boxes.is_empty()
}

fn run(row: &str, out: &mut String) {
    let (mut game, tx, rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    let mut fields = row.split_whitespace();
    let case = fields.next().unwrap();
    let [cx, cz] = std::array::from_fn(|_| fields.next().unwrap().parse::<i32>().unwrap());
    let floor: u16 = fields.next().unwrap().parse().unwrap();
    let ledge = fields.next().unwrap() == "1";
    let size: f64 = fields.next().unwrap().parse().unwrap();
    let [x, y, z] = std::array::from_fn(|_| fields.next().unwrap().parse::<f64>().unwrap());
    let yaw: f32 = fields.next().unwrap().parse().unwrap();
    for x in cx - 12..=cx + 12 {
        for z in cz - 12..=cz + 12 {
            world.set_block(x, 63, z, if ledge && x >= cx + 2 { 0 } else { floor });
        }
    }
    game.spawned = true;
    game.gamemode = 0;
    game.physics = PlayerPhysicsState::new(x, y, z, yaw, 0.);
    game.physics.on_ground = y == 64.;
    game.inventory.slots[36] = Some(ItemStack::new(276, 1, 0));
    game.item_to_render = game.inventory.slots[36].clone();
    game.equipped_item_slot = 0;
    game.set_screen(SessionScreen::None);
    game.world_border.apply(
        WorldBorderEvent::SetCenter {
            x: cx as f64,
            z: cz as f64,
        },
        0.,
    );
    game.world_border
        .apply(WorldBorderEvent::SetSize { diameter: size }, 0.);
    let mut tick = 0;
    let mut pending_corrections = 0;
    for op in fields {
        let mut f = op.split(',');
        match f.next().unwrap() {
            "B" => {
                let [x, y, z] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
                world.set_block(x, y, z, f.next().unwrap().parse().unwrap());
            }
            "V" => {
                let [vx, vy, vz] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
                tx.send(ServerPacket::EntityVelocity {
                    entity_id: game.self_entity_id,
                    vx,
                    vy,
                    vz,
                })
                .unwrap();
            }
            "C" => {
                let [x, y, z] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
                tx.send(ServerPacket::PlayerPosLook {
                    x,
                    y,
                    z,
                    yaw: 0.,
                    pitch: 0.,
                    flags: 24,
                })
                .unwrap();
                pending_corrections += 1;
            }
            "S" => {
                let diameter = f.next().unwrap().parse().unwrap();
                game.world_border
                    .apply(WorldBorderEvent::SetSize { diameter }, 0.);
            }
            "T" => {
                let m: u8 = f.next().unwrap().parse().unwrap();
                game.pump_packets(&mut world);
                let replies = rx
                    .try_iter()
                    .filter(|v| matches!(v, super::ClientPacket::PlayerPosLook { .. }))
                    .count();
                assert_eq!(replies, pending_corrections, "case {case}, step {tick}");
                pending_corrections = 0;
                let held = m & 128 != 0;
                if held && !game.is_using_item() {
                    game.handle_right_click_ex(&mut world, None, None);
                }
                let was = overlap(&world, &game.physics);
                let input = PlayerInput {
                    forward: m & 1 != 0,
                    backward: m & 2 != 0,
                    left: m & 4 != 0,
                    right: m & 8 != 0,
                    jump: m & 16 != 0,
                    sneak: m & 32 != 0,
                    sprint: m & 64 != 0,
                    using_item: held,
                };
                game.tick_20tps(&mut world, input, yaw, 0., None, false, held);
                assert_eq!(
                    held,
                    game.is_using_item(),
                    "mismatched sword state {case}, step {tick}"
                );
                let p = &game.physics;
                let now = overlap(&world, p);
                assert!(
                    [
                        p.pos_x, p.pos_y, p.pos_z, p.motion_x, p.motion_y, p.motion_z
                    ]
                    .into_iter()
                    .all(f64::is_finite)
                );
                writeln!(
                    out,
                    "{case} {tick} {} {} {} {} {} {} {} {} {} {was} {now}",
                    p.pos_x,
                    p.pos_y,
                    p.pos_z,
                    p.motion_x,
                    p.motion_y,
                    p.motion_z,
                    p.on_ground,
                    p.is_collided_horizontally,
                    p.is_collided_vertically
                )
                .unwrap();
                tick += 1;
                // Movement output belongs to this tick. Count acknowledgements separately.
                for _ in rx.try_iter() {}
            }
            other => panic!("unknown fixture {other}"),
        }
        assert!(f.next().is_none());
    }
    assert!(tick > 0 && pending_corrections == 0);
}

#[test]
#[ignore = "reads offline generated knockback and terrain fixtures"]
fn offline_collision_fuzz() {
    let dir = PathBuf::from(std::env::var_os("VALK_SWORD_FUZZ_DIR").unwrap());
    let cases = std::fs::read_to_string(dir.join("physics.txt")).unwrap();
    let all: Vec<_> = cases.lines().collect();
    assert!(!all.is_empty());
    let mut trace = String::new();
    std::thread::scope(|scope| {
        let mut jobs = Vec::new();
        for slice in all.chunks(all.len().div_ceil(4)) {
            jobs.push(
                std::thread::Builder::new()
                    .stack_size(12 * 1024 * 1024)
                    .spawn_scoped(scope, move || {
                        let mut out = String::new();
                        for line in slice {
                            run(line, &mut out)
                        }
                        out
                    })
                    .unwrap(),
            );
        }
        for job in jobs {
            trace.push_str(&job.join().unwrap())
        }
    });
    println!(
        "{} cases, {} observed ticks",
        all.len(),
        trace.lines().count()
    );
    std::fs::write(dir.join("rust-motion.tsv"), trace).unwrap();
}
