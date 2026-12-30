use super::*;
use crate::block_shapes::can_wall_connect;
use valkyria_physics::{
    DEFAULT_SLIPPERINESS, ICE_SLIPPERINESS, PlayerInput, PlayerPhysicsState, SLIME_SLIPPERINESS,
};

fn flat_stone_world(y: i32, radius: i32) -> ClientWorld {
    let mut world = ClientWorld::new();
    for z in -radius..=radius {
        for x in -radius..=radius {
            world.set_block(x, y, z, blocks::STONE);
        }
    }
    world
}

#[test]
fn player_walk_and_jump_on_client_world() {
    let world = flat_stone_world(63, 16);
    let mut player = PlayerPhysicsState::new(0.5, 64.0, 0.5, 0.0, 0.0);

    // Settle onto ground.
    for _ in 0..3 {
        player.tick(PlayerInput::default(), &world);
    }
    assert!(player.on_ground);
    assert!((player.pos_y - 64.0).abs() < 1e-9);

    // Walk forward (+Z at yaw = 0) for 10 ticks.
    let walk = PlayerInput {
        forward: true,
        ..Default::default()
    };
    let start_z = player.pos_z;
    for _ in 0..10 {
        player.tick(walk, &world);
    }
    assert!(player.on_ground);
    assert!((player.pos_y - 64.0).abs() < 1e-9);
    assert!(
        player.pos_z > start_z + 1.0,
        "expected forward walking displacement, got z={}",
        player.pos_z
    );

    // Jump and verify apex ~1.2522 above ground and clean landing back at 64.0.
    let mut max_y = player.pos_y;
    player.tick(
        PlayerInput {
            jump: true,
            ..Default::default()
        },
        &world,
    );
    assert!(!player.on_ground);
    for _ in 0..20 {
        player.tick(PlayerInput::default(), &world);
        if player.pos_y > max_y {
            max_y = player.pos_y;
        }
    }
    assert!(
        (max_y - 65.2522).abs() < 0.01,
        "expected vanilla 1.8.9 jump apex ~65.2522, got {max_y}"
    );
    assert!(player.on_ground);
    assert!((player.pos_y - 64.0).abs() < 1e-9);
}

#[test]
fn slab_step_up_and_top_slab_collision() {
    let mut world = flat_stone_world(63, 8);
    // Bottom stone slab at (0, 64, 2) -> height 0.5 (within player 0.6 step_height).
    world.set_block(0, 64, 2, 44 << 4);
    // Top stone slab at (0, 64, 5) -> y in 64.5..65.0 (cannot step up 1.0 directly).
    world.set_block(0, 64, 5, (44 << 4) | 8);

    let mut player = PlayerPhysicsState::new(0.5, 64.0, 0.5, 0.0, 0.0);
    for _ in 0..3 {
        player.tick(PlayerInput::default(), &world);
    }
    assert!(player.on_ground);

    // Walk forward (+Z) onto the bottom slab.
    let walk = PlayerInput {
        forward: true,
        ..Default::default()
    };
    for _ in 0..12 {
        player.tick(walk, &world);
    }
    assert!(player.on_ground);
    assert!(
        (player.pos_y - 64.5).abs() < 1e-9,
        "expected player to step onto 0.5-tall bottom slab, pos_y={}",
        player.pos_y
    );

    // Verify top slab AABB is strictly 64.5..65.0.
    let mut boxes = Vec::new();
    world.collect_block_aabbs(Aabb::from_raw(0.1, 64.0, 5.1, 0.9, 65.5, 5.9), &mut boxes);
    let top_slab = boxes
        .iter()
        .find(|b| b.min_z == 5.0 && b.max_z == 6.0)
        .expect("expected top slab AABB");
    assert_eq!(top_slab.min_y, 64.5);
    assert_eq!(top_slab.max_y, 65.0);
}

#[test]
fn soul_sand_carpet_and_snow_layer_heights() {
    let mut world = flat_stone_world(63, 8);
    // Soul sand at (0, 64, 0) -> top at 64.875.
    world.set_block(0, 64, 0, 88 << 4);
    // Carpet at (2, 64, 0) -> top at 64.0625.
    world.set_block(2, 64, 0, 171 << 4);
    // Snow layer meta 0 (no collision) at (4, 64, 0).
    world.set_block(4, 64, 0, 78 << 4);
    // Snow layer meta 3 (height 3 * 0.125 = 0.375) at (6, 64, 0).
    world.set_block(6, 64, 0, (78 << 4) | 3);

    // Player drops onto soul sand -> settles at y = 64.875.
    let mut p_soul = PlayerPhysicsState::new(0.5, 65.5, 0.5, 0.0, 0.0);
    for _ in 0..15 {
        p_soul.tick(PlayerInput::default(), &world);
    }
    assert!(p_soul.on_ground);
    assert!((p_soul.pos_y - 64.875).abs() < 1e-9, "got {}", p_soul.pos_y);

    // Player drops onto carpet -> settles at y = 64.0625.
    let mut p_carpet = PlayerPhysicsState::new(2.5, 65.0, 0.5, 0.0, 0.0);
    for _ in 0..15 {
        p_carpet.tick(PlayerInput::default(), &world);
    }
    assert!(p_carpet.on_ground);
    assert!(
        (p_carpet.pos_y - 64.0625).abs() < 1e-9,
        "got {}",
        p_carpet.pos_y
    );

    // Player drops through meta-0 snow layer onto stone below -> settles at y = 64.0.
    let mut p_snow0 = PlayerPhysicsState::new(4.5, 65.0, 0.5, 0.0, 0.0);
    for _ in 0..15 {
        p_snow0.tick(PlayerInput::default(), &world);
    }
    assert!(p_snow0.on_ground);
    assert!((p_snow0.pos_y - 64.0).abs() < 1e-9, "got {}", p_snow0.pos_y);

    // Player drops onto meta-3 snow layer -> settles at y = 64.375.
    let mut p_snow3 = PlayerPhysicsState::new(6.5, 65.0, 0.5, 0.0, 0.0);
    for _ in 0..15 {
        p_snow3.tick(PlayerInput::default(), &world);
    }
    assert!(p_snow3.on_ground);
    assert!(
        (p_snow3.pos_y - 64.375).abs() < 1e-9,
        "got {}",
        p_snow3.pos_y
    );
}

#[test]
fn fence_height_1_5_blocks_jump_and_supports_standing_from_above() {
    let mut world = flat_stone_world(63, 8);
    // Row of oak fences (85) at y = 64, z = 2 (top at y = 65.5).
    for x in -2..=2 {
        world.set_block(x, 64, 2, 85 << 4);
    }

    // Player standing directly above fence at y = 66.0 falls and lands at y = 65.5.
    // This exercises the `min_y = floor(query.min_y - 1.0)` 1.8.9 bounds check because
    // once standing at y = 65.5, the fence block itself is at y = 64.
    let mut on_fence = PlayerPhysicsState::new(0.5, 66.0, 2.5, 0.0, 0.0);
    for _ in 0..15 {
        on_fence.tick(PlayerInput::default(), &world);
    }
    assert!(on_fence.on_ground);
    assert!(
        (on_fence.pos_y - 65.5).abs() < 1e-9,
        "expected player to stand on 1.5-tall fence at y=65.5, got {}",
        on_fence.pos_y
    );

    // Player trying to jump over the fence from y = 64.0 cannot clear 1.5 height.
    let mut jumper = PlayerPhysicsState::new(0.5, 64.0, 1.2, 0.0, 0.0);
    for _ in 0..3 {
        jumper.tick(PlayerInput::default(), &world);
    }
    for _ in 0..20 {
        jumper.tick(
            PlayerInput {
                forward: true,
                jump: true,
                ..Default::default()
            },
            &world,
        );
    }
    // Thin fence bar occupies z in 2.375..2.625, so player (half-width 0.3) presses up to
    // 2.075 without ever clearing the 1.5-tall fence.
    assert!(
        jumper.pos_z <= 2.075 + 1e-6 && jumper.pos_z > 1.9,
        "1.5-tall thin fence must allow approaching to ~2.075 while blocking jump-over, got pos_z={}",
        jumper.pos_z
    );
}

#[test]
fn stairs_bottom_and_upside_down_collision_boxes() {
    let mut world = ClientWorld::new();
    // Normal oak stairs facing East (meta = 0): base 0..0.5, upper step on +X (0.5..1.0).
    world.set_block(0, 64, 0, 53 << 4);
    // Upside-down oak stairs facing North (meta = 4 | 3 = 7): base 0.5..1.0, lower step on -Z (0.0..0.5).
    world.set_block(2, 64, 0, (53 << 4) | 7);

    let mut boxes = Vec::new();
    world.collect_block_aabbs(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 65.0, 1.0), &mut boxes);
    assert_eq!(boxes.len(), 2);
    assert!(boxes.contains(&Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 64.5, 1.0)));
    assert!(boxes.contains(&Aabb::from_raw(0.5, 64.5, 0.0, 1.0, 65.0, 1.0)));

    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(2.0, 64.0, 0.0, 3.0, 65.0, 1.0), &mut boxes);
    assert_eq!(boxes.len(), 2);
    assert!(boxes.contains(&Aabb::from_raw(2.0, 64.5, 0.0, 3.0, 65.0, 1.0)));
    assert!(boxes.contains(&Aabb::from_raw(2.0, 64.0, 0.0, 3.0, 64.5, 0.5)));
}

#[test]
fn water_lava_web_ladder_slipperiness_and_chunk_loaded() {
    let mut world = flat_stone_world(63, 4);
    world.set_block(0, 64, 0, 9 << 4); // water
    world.set_block(0, 65, 0, 8 << 4); // flowing water
    world.set_block(2, 64, 0, 11 << 4); // lava
    world.set_block(4, 64, 0, 30 << 4); // cobweb
    world.set_block(6, 64, 0, (65 << 4) | 2); // ladder
    world.set_block(6, 65, 0, 106 << 4); // vine
    world.set_block(1, 63, 0, 79 << 4); // ice
    world.set_block(3, 63, 0, 165 << 4); // slime

    // Water detection (both direct and via PlayerPhysicsState::tick).
    let water_query = Aabb::from_raw(0.2, 64.1, 0.2, 0.8, 64.9, 0.8);
    assert!(world.is_in_water(water_query));
    assert!(!world.is_in_lava(water_query));
    assert!(!world.is_in_water(Aabb::from_raw(1.0, 64.0, 0.0, 2.0, 65.0, 1.0)));

    let mut swimmer = PlayerPhysicsState::new(0.5, 64.0, 0.5, 0.0, 0.0);
    swimmer.tick(PlayerInput::default(), &world);
    assert!(swimmer.in_water);

    // Lava detection.
    assert!(world.is_in_lava(Aabb::from_raw(2.2, 64.1, 0.2, 2.8, 64.9, 0.8)));

    // Cobweb detection.
    assert!(world.is_in_web(Aabb::from_raw(4.2, 64.1, 0.2, 4.8, 64.9, 0.8)));
    assert!(!world.is_in_web(Aabb::from_raw(0.2, 64.1, 0.2, 0.8, 64.9, 0.8)));

    // Ladder & vine detection.
    assert!(world.is_on_ladder(6, 64, 0));
    assert!(world.is_on_ladder(6, 65, 0));
    assert!(!world.is_on_ladder(0, 64, 0));

    // Slipperiness.
    assert_eq!(world.block_slipperiness(0, 63, 0), DEFAULT_SLIPPERINESS);
    assert_eq!(world.block_slipperiness(1, 63, 0), ICE_SLIPPERINESS);
    assert_eq!(world.block_slipperiness(3, 63, 0), SLIME_SLIPPERINESS);

    // Chunk loaded check.
    assert!(world.is_chunk_loaded(0, 0));
    assert!(!world.is_chunk_loaded(1024, -1024));
}

#[test]
fn raycast_hits_all_six_faces_accurately() {
    let mut world = ClientWorld::new();
    let target = BlockPos::new(10, 64, -5);
    world.set_block(target.x, target.y, target.z, blocks::STONE);

    // Put water in front of the West face to ensure liquids are skipped.
    world.set_block(target.x - 1, target.y, target.z, blocks::WATER);
    world.set_block(target.x - 2, target.y, target.z, 10 << 4); // flowing lava

    let cases = [
        // (origin, dir, expected_face, expected_hit_pos, expected_dist)
        (
            [6.5, 64.5, -4.5],
            [1.0, 0.0, 0.0],
            Face::West,
            [10.0, 64.5, -4.5],
            3.5,
        ),
        (
            [14.5, 64.5, -4.5],
            [-1.0, 0.0, 0.0],
            Face::East,
            [11.0, 64.5, -4.5],
            3.5,
        ),
        (
            [10.5, 60.5, -4.5],
            [0.0, 1.0, 0.0],
            Face::Down,
            [10.5, 64.0, -4.5],
            3.5,
        ),
        (
            [10.5, 68.5, -4.5],
            [0.0, -1.0, 0.0],
            Face::Up,
            [10.5, 65.0, -4.5],
            3.5,
        ),
        (
            [10.5, 64.5, -8.5],
            [0.0, 0.0, 1.0],
            Face::North,
            [10.5, 64.5, -5.0],
            3.5,
        ),
        (
            [10.5, 64.5, -0.5],
            [0.0, 0.0, -1.0],
            Face::South,
            [10.5, 64.5, -4.0],
            3.5,
        ),
    ];

    for (origin, dir, expected_face, expected_hit, expected_dist) in cases {
        let hit = raycast_blocks(&world, origin, dir, 6.0)
            .unwrap_or_else(|| panic!("expected hit on {expected_face:?}"));
        assert_eq!(hit.pos, target);
        assert_eq!(hit.face, expected_face);
        assert!(
            (hit.distance - expected_dist).abs() < 1e-9,
            "face={expected_face:?}: got dist={}, expected {expected_dist}",
            hit.distance
        );
        for i in 0..3 {
            assert!(
                (hit.hit_pos[i] - expected_hit[i]).abs() < 1e-9,
                "face={expected_face:?} axis={i}: got {}, expected {}",
                hit.hit_pos[i],
                expected_hit[i]
            );
        }
    }

    // Max distance too short misses.
    assert!(raycast_blocks(&world, [6.5, 64.5, -4.5], [1.0, 0.0, 0.0], 3.49).is_none());

    // Diagonal unnormalized ray hits expected face and reports true Euclidean distance.
    let diag_origin = [7.5, 64.5, -7.5];
    let diag_dir = [3.0, 0.0, 3.0]; // unnormalized 45-deg toward (10.5, 64.5, -4.5)
    let diag_hit = raycast_blocks(&world, diag_origin, diag_dir, 10.0)
        .expect("expected diagonal ray hit");
    assert_eq!(diag_hit.pos, target);
    assert!(matches!(diag_hit.face, Face::West | Face::North));
    let expected_diag_dist = (2.5_f64 * 2.5 + 2.5 * 2.5).sqrt();
    assert!((diag_hit.distance - expected_diag_dist).abs() < 1e-9);

    // Zero direction and non-positive max_dist return None.
    assert!(raycast_blocks(&world, [0.5, 64.5, 0.5], [0.0, 0.0, 0.0], 5.0).is_none());
    assert!(raycast_blocks(&world, [6.5, 64.5, -4.5], [1.0, 0.0, 0.0], 0.0).is_none());
}

#[test]
fn non_solid_blocks_skipped_in_collision_and_ladder_climb_works() {
    let mut world = flat_stone_world(63, 6);
    // Place torch (50), tallgrass (31), water (9), and open fence gate (107 | 4).
    world.set_block(1, 64, 0, 50 << 4);
    world.set_block(2, 64, 0, (31 << 4) | 1);
    world.set_block(3, 64, 0, blocks::WATER);
    world.set_block(4, 64, 0, (107 << 4) | 4);

    let mut boxes = Vec::new();
    world.collect_block_aabbs(Aabb::from_raw(0.5, 64.0, -0.5, 4.5, 65.5, 0.5), &mut boxes);
    assert!(
        boxes.is_empty(),
        "non-solid blocks should yield no collision AABBs, got {boxes:?}"
    );

    // Torch is still selectable by block raycast.
    let torch_hit = raycast_blocks(&world, [0.5, 64.5, 0.5], [1.0, 0.0, 0.0], 5.0)
        .expect("torch should be raycast-selectable");
    assert_eq!(torch_hit.pos, BlockPos::new(1, 64, 0));
    assert_eq!(torch_hit.face, Face::West);

    // Ladder climbing: stone wall at z = 3, ladders facing North (meta = 2, attached to +Z wall) at z = 2.
    for y in 64..=67 {
        world.set_block(0, y, 3, blocks::STONE);
        world.set_block(0, y, 2, (65 << 4) | 2);
    }
    let mut climber = PlayerPhysicsState::new(0.5, 64.0, 2.5, 0.0, 0.0);
    for _ in 0..15 {
        climber.tick(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &world,
        );
    }
    assert!(
        climber.pos_y > 65.2,
        "expected player pushing into ladder to climb upward, pos_y={}",
        climber.pos_y
    );
}

#[test]
fn exact_189_non_full_block_collision_aabbs() {
    let mut world = ClientWorld::new();
    // Repeater (93): height 0.125
    world.set_block(0, 64, 0, 93 << 4);
    // Chest (54): 0.0625..0.9375, height 0.875
    world.set_block(2, 64, 0, 54 << 4);
    // End portal frame with eye (120 | 4): 2 AABBs
    world.set_block(4, 64, 0, (120 << 4) | 4);
    // Trapdoor closed bottom (96 | 0) and open North (96 | 4)
    world.set_block(6, 64, 0, 96 << 4);
    world.set_block(8, 64, 0, (96 << 4) | 4);
    // Cake with 2 bites (92 | 2): min_x = 5/16 = 0.3125
    world.set_block(10, 64, 0, (92 << 4) | 2);

    let mut boxes = Vec::new();
    world.collect_block_aabbs(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 65.0, 1.0), &mut boxes);
    assert_eq!(boxes, vec![Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 64.125, 1.0)]);

    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(2.0, 64.0, 0.0, 3.0, 65.0, 1.0), &mut boxes);
    assert_eq!(
        boxes,
        vec![Aabb::from_raw(2.0625, 64.0, 0.0625, 2.9375, 64.875, 0.9375)]
    );

    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(4.0, 64.0, 0.0, 5.0, 65.0, 1.0), &mut boxes);
    assert_eq!(boxes.len(), 2);
    assert!(boxes.contains(&Aabb::from_raw(4.0, 64.0, 0.0, 5.0, 64.8125, 1.0)));
    assert!(boxes.contains(&Aabb::from_raw(4.3125, 64.8125, 0.3125, 4.6875, 65.0, 0.6875)));

    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(6.0, 64.0, 0.0, 7.0, 65.0, 1.0), &mut boxes);
    assert_eq!(boxes, vec![Aabb::from_raw(6.0, 64.0, 0.0, 7.0, 64.1875, 1.0)]);

    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(8.0, 64.0, 0.0, 9.0, 65.0, 1.0), &mut boxes);
    assert_eq!(boxes, vec![Aabb::from_raw(8.0, 64.0, 0.8125, 9.0, 65.0, 1.0)]);

    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(10.0, 64.0, 0.0, 11.0, 65.0, 1.0), &mut boxes);
    assert_eq!(
        boxes,
        vec![Aabb::from_raw(10.3125, 64.0, 0.0625, 10.9375, 64.5, 0.9375)]
    );
}

#[test]
fn doors_open_and_closed_collision_all_7_types() {
    for door_id in [64u16, 71, 193, 194, 195, 196, 197] {
        let mut world = flat_stone_world(63, 6);
        // Place door at (0, 64..=65, 2) facing South (lower meta = 1), left hinge (upper meta = 8).
        // Closed: thin slab at z in 2.0..2.1875 blocks walking +Z.
        world.set_block(0, 64, 2, (door_id << 4) | 1);
        world.set_block(0, 65, 2, (door_id << 4) | 8);

        let mut boxes = Vec::new();
        world.collect_block_aabbs(Aabb::from_raw(0.0, 64.0, 2.0, 1.0, 66.0, 3.0), &mut boxes);
        assert_eq!(boxes.len(), 2, "door_id={door_id}");
        assert!(boxes.contains(&Aabb::from_raw(0.0, 64.0, 2.0, 1.0, 65.0, 2.1875)));
        assert!(boxes.contains(&Aabb::from_raw(0.0, 65.0, 2.0, 1.0, 66.0, 2.1875)));

        // Open the door (lower meta = 1 | 4 = 5): swings to East side x in 0.8125..1.0.
        world.set_block(0, 64, 2, (door_id << 4) | 5);
        boxes.clear();
        world.collect_block_aabbs(Aabb::from_raw(0.0, 64.0, 2.0, 1.0, 66.0, 3.0), &mut boxes);
        assert!(boxes.contains(&Aabb::from_raw(0.8125, 64.0, 2.0, 1.0, 65.0, 3.0)));
        assert!(boxes.contains(&Aabb::from_raw(0.8125, 65.0, 2.0, 1.0, 66.0, 3.0)));

        // Player walks straight through the open door from z=1.5 to z>3.0.
        let mut player = PlayerPhysicsState::new(0.45, 64.0, 1.5, 0.0, 0.0);
        for _ in 0..3 {
            player.tick(PlayerInput::default(), &world);
        }
        for _ in 0..20 {
            player.tick(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &world,
            );
        }
        assert!(
            player.pos_z > 3.0,
            "open door id={door_id} must not block player, stuck at z={}",
            player.pos_z
        );
    }
}

#[test]
fn panes_fences_walls_pistons_cocoa_and_double_chest_collision() {
    let mut world = ClientWorld::new();

    // Isolated oak fence (85): thin 0.375..0.625 post, height 1.5.
    world.set_block(0, 64, 0, 85 << 4);
    let mut boxes = Vec::new();
    world.collect_block_aabbs(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 66.0, 1.0), &mut boxes);
    assert_eq!(
        boxes,
        vec![Aabb::from_raw(0.375, 64.0, 0.375, 0.625, 65.5, 0.625)]
    );

    // Connected fence corner (stone on North + stone on East).
    world.set_block(0, 64, -1, blocks::STONE);
    world.set_block(1, 64, 0, blocks::STONE);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 66.0, 1.0), &mut boxes);
    assert_eq!(boxes.len(), 2);
    assert!(boxes.contains(&Aabb::from_raw(0.375, 64.0, 0.0, 0.625, 65.5, 0.625)));
    assert!(boxes.contains(&Aabb::from_raw(0.375, 64.0, 0.375, 1.0, 65.5, 0.625)));

    // Isolated cobblestone wall (139): 0.25..0.75, height 1.5.
    world.set_block(5, 64, 5, 139 << 4);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(5.0, 64.0, 5.0, 6.0, 66.0, 6.0), &mut boxes);
    assert_eq!(
        boxes,
        vec![Aabb::from_raw(5.25, 64.0, 5.25, 5.75, 65.5, 5.75)]
    );

    // Iron bars (101) & glass panes (102, 160) connected along X only -> single thin Z bar 0.4375..0.5625.
    for pane_id in [101u16, 102, 160] {
        world.set_block(10, 64, 10, pane_id << 4);
        world.set_block(9, 64, 10, blocks::STONE);
        world.set_block(11, 64, 10, blocks::STONE);
        boxes.clear();
        world.collect_block_aabbs(Aabb::from_raw(10.0, 64.0, 10.0, 11.0, 65.0, 11.0), &mut boxes);
        assert_eq!(
            boxes,
            vec![Aabb::from_raw(10.0, 64.0, 10.4375, 11.0, 65.0, 10.5625)],
            "pane id={pane_id}"
        );
    }

    // Extended piston (33, facing UP=1 | EXTENDED=8 = 9) -> height 0.75; head (34, facing UP=1) -> plate + shaft.
    world.set_block(15, 64, 15, (33 << 4) | 9);
    world.set_block(15, 65, 15, (34 << 4) | 1);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(15.0, 64.0, 15.0, 16.0, 65.0, 16.0), &mut boxes);
    assert_eq!(boxes, vec![Aabb::from_raw(15.0, 64.0, 15.0, 16.0, 64.75, 16.0)]);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(15.0, 65.0, 15.0, 16.0, 66.0, 16.0), &mut boxes);
    assert_eq!(boxes.len(), 2);
    assert!(boxes.contains(&Aabb::from_raw(15.0, 65.75, 15.0, 16.0, 66.0, 16.0)));
    assert!(boxes.contains(&Aabb::from_raw(15.375, 65.0, 15.375, 15.625, 65.75, 15.625)));

    // Cocoa (127): age 0 facing North (meta = 2) -> width 4, height 5 -> x 0.375..0.625, y 0.4375..0.75, z 0.0625..0.3125.
    world.set_block(20, 64, 20, (127 << 4) | 2);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(20.0, 64.0, 20.0, 21.0, 65.0, 21.0), &mut boxes);
    assert_eq!(
        boxes,
        vec![Aabb::from_raw(20.375, 64.4375, 20.0625, 20.625, 64.75, 20.3125)]
    );

    // Double chest (54): pair at (25,64,25) and (26,64,25) merge across x=26.0 seam.
    world.set_block(25, 64, 25, (54 << 4) | 2);
    world.set_block(26, 64, 25, (54 << 4) | 2);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(25.0, 64.0, 25.0, 26.0, 65.0, 26.0), &mut boxes);
    assert_eq!(
        boxes,
        vec![Aabb::from_raw(25.0625, 64.0, 25.0625, 26.0, 64.875, 25.9375)]
    );
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(26.0, 64.0, 25.0, 27.0, 65.0, 26.0), &mut boxes);
    assert_eq!(
        boxes,
        vec![Aabb::from_raw(26.0, 64.0, 25.0625, 26.9375, 64.875, 25.9375)]
    );
}

#[test]
fn collision_ray_selects_single_snow_layer_but_ignores_web() {
    let mut world = ClientWorld::new();
    world.set_block(3, 64, 0, 30 << 4);
    world.set_block(4, 64, 0, 78 << 4);
    let trace = |y| raycast_blocks_with_mode(
        &world, [2.5, y, 0.5], [1.0, 0.0, 0.0], 4.0, BlockRayMode::CollisionOnly,
    );
    let hit = trace(64.04).unwrap();
    assert_eq!(hit.pos, BlockPos::new(4, 64, 0));
    assert_eq!(hit.face, Face::West);
    assert!(trace(64.13).is_none());
}

#[test]
fn raycast_sub_block_bounds_and_excludes_fire() {
    let mut world = ClientWorld::new();
    // Stone backstop at (4, 64, 0)
    world.set_block(4, 64, 0, blocks::STONE);

    // Fire (51) at (2, 64, 0) must be completely ignored by raycast.
    world.set_block(2, 64, 0, 51 << 4);
    let through_fire = raycast_blocks(&world, [0.5, 64.5, 0.5], [1.0, 0.0, 0.0], 6.0).unwrap();
    assert_eq!(through_fire.pos, BlockPos::new(4, 64, 0));

    // Bottom slab at (2, 64, 0): aiming at y=64.75 passes over slab to stone behind;
    // aiming downward at slab hits exact top at y=64.5 with Face::Up.
    world.set_block(2, 64, 0, 44 << 4);
    let over_slab = raycast_blocks(&world, [0.5, 64.75, 0.5], [1.0, 0.0, 0.0], 6.0).unwrap();
    assert_eq!(over_slab.pos, BlockPos::new(4, 64, 0));

    let top_of_slab = raycast_blocks(&world, [2.5, 65.5, 0.5], [0.0, -1.0, 0.0], 5.0).unwrap();
    assert_eq!(top_of_slab.pos, BlockPos::new(2, 64, 0));
    assert_eq!(top_of_slab.face, Face::Up);
    assert!((top_of_slab.hit_pos[1] - 64.5).abs() < 1e-9);

    // Stairs facing East (53 | 0): upper-west half (x in 2.0..2.5, y in 64.5..65.0) is empty.
    // Aiming along +Z through (2.25, 64.75, -1.5) passes through stair cutout to stone at (2, 64, 2).
    world.set_block(2, 64, 0, 53 << 4);
    world.set_block(2, 64, 2, blocks::STONE);
    let through_stair =
        raycast_blocks(&world, [2.25, 64.75, -1.5], [0.0, 0.0, 1.0], 6.0).unwrap();
    assert_eq!(through_stair.pos, BlockPos::new(2, 64, 2));
    // Aiming at raised East step (2.75, 64.75) hits the stair.
    let hit_stair = raycast_blocks(&world, [2.75, 64.75, -1.5], [0.0, 0.0, 1.0], 6.0).unwrap();
    assert_eq!(hit_stair.pos, BlockPos::new(2, 64, 0));
    assert_eq!(hit_stair.face, Face::North);

    // Open door at (2, 64, 0) facing East (meta = 0 | 4 = 4, left hinge): open slab is at z in 0.0..0.1875.
    // Aiming at z=0.5 passes straight through open doorway to stone at (4, 64, 0).
    world.set_block(2, 64, 0, (64 << 4) | 4);
    world.set_block(2, 65, 0, (64 << 4) | 8);
    let through_open_door =
        raycast_blocks(&world, [0.5, 64.5, 0.5], [1.0, 0.0, 0.0], 6.0).unwrap();
    assert_eq!(through_open_door.pos, BlockPos::new(4, 64, 0));
    // Aiming at z=0.1 hits the open door panel.
    let hit_open_door = raycast_blocks(&world, [0.5, 64.5, 0.1], [1.0, 0.0, 0.0], 6.0).unwrap();
    assert_eq!(hit_open_door.pos, BlockPos::new(2, 64, 0));

    // Flower (38) at (2, 64, 0): bounds 0.3..0.7, 0..0.6 -> aiming at y=0.8 passes through.
    world.set_block(2, 64, 0, 38 << 4);
    let over_flower = raycast_blocks(&world, [0.5, 64.8, 0.5], [1.0, 0.0, 0.0], 6.0).unwrap();
    assert_eq!(over_flower.pos, BlockPos::new(4, 64, 0));
    let hit_flower = raycast_blocks(&world, [0.5, 64.3, 0.5], [1.0, 0.0, 0.0], 6.0).unwrap();
    assert_eq!(hit_flower.pos, BlockPos::new(2, 64, 0));
    assert!((hit_flower.hit_pos[0] - 2.3).abs() < 1e-9);
}

#[test]
fn stairs_outer_and_inner_corner_collision_and_raycast() {
    let mut world = ClientWorld::new();
    // Outer corner: East-facing stair (meta=0) at (5,64,5), with North-facing stair (meta=3) at East neighbor (6,64,5).
    // `func_176306_h` shrinks step_bb to [5.5..6.0, 64.5..65.0, 5.0..5.5] (1/4 block in NE quadrant).
    world.set_block(5, 64, 5, 53 << 4);
    world.set_block(6, 64, 5, (53 << 4) | 3);

    let mut boxes = Vec::new();
    world.collect_block_aabbs(Aabb::from_raw(5.0, 64.0, 5.0, 6.0, 65.0, 6.0), &mut boxes);
    assert_eq!(boxes.len(), 2);
    assert!(boxes.contains(&Aabb::from_raw(5.0, 64.0, 5.0, 6.0, 64.5, 6.0)));
    assert!(boxes.contains(&Aabb::from_raw(5.5, 64.5, 5.0, 6.0, 65.0, 5.5)));

    // Unlike physical movement, the Java stair ray uses six fixed octants.
    world.set_block(5, 64, 7, blocks::STONE);
    let through_outer =
        raycast_blocks(&world, [5.75, 64.75, 3.5], [0.0, 0.0, 1.0], 6.0).unwrap();
    assert_eq!(through_outer.pos, BlockPos::new(5, 64, 5));
    assert_eq!(through_outer.face, Face::North);
    // The SE quarter is empty for collision but selectable from inside.
    world.set_block(3, 64, 5, blocks::STONE);
    let pass_se = raycast_blocks(&world, [5.9, 64.75, 5.75], [-1.0, 0.0, 0.0], 6.0).unwrap();
    assert_eq!(pass_se.pos, BlockPos::new(5, 64, 5));
    assert_eq!(pass_se.face, Face::West);
    assert!((pass_se.hit_pos[0] - 5.5).abs() < 1e-9);
    // Aim into NE quarter (z=5.25) hits the outer corner stair.
    let hit_ne = raycast_blocks(&world, [5.9, 64.75, 5.25], [-1.0, 0.0, 0.0], 6.0).unwrap();
    assert_eq!(hit_ne.pos, BlockPos::new(5, 64, 5));

    // Inner corner: East-facing stair (meta=0) at (15,64,5), with North-facing stair (meta=3) at West neighbor (14,64,5).
    // `func_176304_i` adds a 3rd 1/4-block step at [15.0..15.5, 64.5..65.0, 5.0..5.5] (NW quadrant).
    world.set_block(15, 64, 5, 53 << 4);
    world.set_block(14, 64, 5, (53 << 4) | 3);

    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(15.0, 64.0, 5.0, 16.0, 65.0, 6.0), &mut boxes);
    assert_eq!(boxes.len(), 3);
    assert!(boxes.contains(&Aabb::from_raw(15.0, 64.0, 5.0, 16.0, 64.5, 6.0)));
    assert!(boxes.contains(&Aabb::from_raw(15.5, 64.5, 5.0, 16.0, 65.0, 6.0)));
    assert!(boxes.contains(&Aabb::from_raw(15.0, 64.5, 5.0, 15.5, 65.0, 5.5)));

    // The NW inner-corner collision box does not add a selectable octant.
    let hit_inner = raycast_blocks(&world, [15.25, 65.5, 5.25], [0.0, -1.0, 0.0], 4.0).unwrap();
    assert_eq!(hit_inner.pos, BlockPos::new(15, 64, 5));
    assert_eq!(hit_inner.face, Face::Up);
    assert!((hit_inner.hit_pos[1] - 64.5).abs() < 1e-9);
    let hit_base = raycast_blocks(&world, [15.25, 65.5, 5.75], [0.0, -1.0, 0.0], 4.0).unwrap();
    assert_eq!(hit_base.pos, BlockPos::new(15, 64, 5));
    assert!((hit_base.hit_pos[1] - 64.5).abs() < 1e-9);
}

#[test]
fn aabb_voxel_loop_uses_floor_max_plus_one() {
    let mut world = ClientWorld::new();
    // Water at x=1, y=64, z=0. Query AABB has exact integer max_x = 1.0 -> floor(1.0 + 1.0) = 2 includes x=1.
    world.set_block(1, 64, 0, blocks::WATER);
    assert!(world.is_in_water(Aabb::from_raw(0.2, 64.1, 0.2, 1.0, 64.9, 0.8)));
    // Exact max_x = 0.9999 -> floor(1.9999) = 1 -> does NOT include x=1.
    assert!(!world.is_in_water(Aabb::from_raw(0.2, 64.1, 0.2, 0.9999, 64.9, 0.8)));
}

#[test]
fn raycast_origin_inside_selectable_block_returns_positive_exit_distance() {
    let mut world = ClientWorld::new();
    // Cobweb (30) at (0, 64, 0): full cube selection [0..1, 64..65, 0..1].
    // Standing inside at (0.5, 64.5, 0.5) looking +X -> hits East exit face at distance 0.5 > 0.0.
    world.set_block(0, 64, 0, 30 << 4);
    let web_hit = raycast_blocks(&world, [0.5, 64.5, 0.5], [1.0, 0.0, 0.0], 4.5).unwrap();
    assert_eq!(web_hit.pos, BlockPos::new(0, 64, 0));
    assert_eq!(web_hit.face, Face::East);
    assert!((web_hit.distance - 0.5).abs() < 1e-9);
    assert!((web_hit.hit_pos[0] - 1.0).abs() < 1e-9);

    // Tallgrass (31) at (3, 64, 0): bounds 0.1..0.9, 0.0..0.8, 0.1..0.9.
    // Origin at (3.5, 64.4, 0.5) looking -Z -> hits North exit face at z=0.1, distance = 0.4 > 0.0.
    world.set_block(3, 64, 0, (31 << 4) | 1);
    let grass_hit = raycast_blocks(&world, [3.5, 64.4, 0.5], [0.0, 0.0, -1.0], 4.5).unwrap();
    assert_eq!(grass_hit.pos, BlockPos::new(3, 64, 0));
    assert_eq!(grass_hit.face, Face::North);
    assert!((grass_hit.distance - 0.4).abs() < 1e-9);
}

#[test]
fn piston_moving_36_not_selectable_and_snow_layer_0_emits_zero_height_aabb() {
    let mut world = ClientWorld::new();
    // Block 36 (piston_extension / BlockPistonMoving) at (2, 64, 0), stone at (4, 64, 0).
    world.set_block(2, 64, 0, 36 << 4);
    world.set_block(4, 64, 0, blocks::STONE);
    let hit = raycast_blocks(&world, [0.5, 64.5, 0.5], [1.0, 0.0, 0.0], 6.0).unwrap();
    assert_eq!(hit.pos, BlockPos::new(4, 64, 0));

    // 1-layer snow (78:0) at (8, 64, 0): emits [8..9, 64..64, 0..1] when query spans y=64.
    world.set_block(8, 64, 0, 78 << 4);
    let mut boxes = Vec::new();
    world.collect_block_aabbs(Aabb::from_raw(8.1, 63.5, 0.1, 8.9, 64.5, 0.9), &mut boxes);
    assert_eq!(boxes, vec![Aabb::from_raw(8.0, 64.0, 0.0, 9.0, 64.0, 1.0)]);
}

#[test]
fn end_portal_frame_cauldron_hopper_brewing_stand_bed_enchanting_lily_cactus_collisions() {
    let mut world = flat_stone_world(63, 12);

    // End Portal Frame empty (120:0) vs filled (120:4): player lands at 64.8125 vs 65.0.
    world.set_block(0, 64, 0, 120 << 4);
    world.set_block(2, 64, 0, (120 << 4) | 4);
    let mut p_empty = PlayerPhysicsState::new(0.5, 65.5, 0.5, 0.0, 0.0);
    let mut p_filled = PlayerPhysicsState::new(2.5, 65.5, 0.5, 0.0, 0.0);
    for _ in 0..15 {
        p_empty.tick(PlayerInput::default(), &world);
        p_filled.tick(PlayerInput::default(), &world);
    }
    assert!(p_empty.on_ground && (p_empty.pos_y - 64.8125).abs() < 1e-9);
    assert!(p_filled.on_ground && (p_filled.pos_y - 65.0).abs() < 1e-9);

    // Cauldron (118): 5-box hollow interior (floor 0.3125 + 4 walls of thickness 0.125).
    world.set_block(4, 64, 0, 118 << 4);
    let mut boxes = Vec::new();
    world.collect_block_aabbs(Aabb::from_raw(4.0, 64.0, 0.0, 5.0, 65.0, 1.0), &mut boxes);
    assert_eq!(boxes.len(), 5);
    // Player centered inside cauldron stands on the 0.3125 interior floor.
    let mut p_caul = PlayerPhysicsState::new(4.5, 65.5, 0.5, 0.0, 0.0);
    for _ in 0..20 {
        p_caul.tick(PlayerInput::default(), &world);
    }
    assert!(p_caul.on_ground && (p_caul.pos_y - 64.3125).abs() < 1e-9);

    // Hopper (154): 5-box hollow interior (floor 0.625 + 4 walls of thickness 0.125).
    world.set_block(6, 64, 0, 154 << 4);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(6.0, 64.0, 0.0, 7.0, 65.0, 1.0), &mut boxes);
    assert_eq!(boxes.len(), 5);
    let mut p_hop = PlayerPhysicsState::new(6.5, 65.5, 0.5, 0.0, 0.0);
    for _ in 0..20 {
        p_hop.tick(PlayerInput::default(), &world);
    }
    assert!(p_hop.on_ground && (p_hop.pos_y - 64.625).abs() < 1e-9);

    // Brewing stand (117): 2 boxes (rod 0.4375..0.5625 h=0.875 + base plate h=0.125).
    world.set_block(8, 64, 0, 117 << 4);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(8.0, 64.0, 0.0, 9.0, 65.0, 1.0), &mut boxes);
    assert_eq!(boxes.len(), 2);
    assert!(boxes.contains(&Aabb::from_raw(8.4375, 64.0, 0.4375, 8.5625, 64.875, 0.5625)));
    assert!(boxes.contains(&Aabb::from_raw(8.0, 64.0, 0.0, 9.0, 64.125, 1.0)));

    // Bed (26: 0.5625), Enchanting table (116: 0.75), Lily pad (111: 0.015625), Cactus (81: 1/16 inset).
    world.set_block(0, 64, 3, 26 << 4);
    world.set_block(2, 64, 3, 116 << 4);
    world.set_block(4, 64, 3, 111 << 4);
    world.set_block(6, 64, 3, 81 << 4);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(0.0, 64.0, 3.0, 1.0, 65.0, 4.0), &mut boxes);
    assert_eq!(boxes, vec![Aabb::from_raw(0.0, 64.0, 3.0, 1.0, 64.5625, 4.0)]);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(2.0, 64.0, 3.0, 3.0, 65.0, 4.0), &mut boxes);
    assert_eq!(boxes, vec![Aabb::from_raw(2.0, 64.0, 3.0, 3.0, 64.75, 4.0)]);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(4.0, 64.0, 3.0, 5.0, 65.0, 4.0), &mut boxes);
    assert_eq!(boxes, vec![Aabb::from_raw(4.0, 64.0, 3.0, 5.0, 64.015625, 4.0)]);
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(6.0, 64.0, 3.0, 7.0, 65.0, 4.0), &mut boxes);
    assert_eq!(
        boxes,
        vec![Aabb::from_raw(6.0625, 64.0, 3.0625, 6.9375, 64.9375, 3.9375)]
    );
}

#[test]
fn wave1b_water_height_ice_exclusion_and_glowstone_fence_wall_disconnect() {
    let mut world = ClientWorld::new();
    // `World.handleMaterialAcceleration` (`World.java:1480`):
    // standing in shallow flowing water `meta = 7` (`surface_y = 64.111`) with contracted
    // `handleWaterMovement` AABB (`min_y = 64.401, max_y = 65.399`) MUST return `in_water == true`,
    // while an AABB strictly in the air block above (`min_y = 65.2`) returns `false`.
    world.set_block(0, 64, 0, (8 << 4) | 7);
    assert!(world.is_in_water(Aabb::from_raw(0.2, 64.401, 0.2, 0.8, 65.399, 0.8)));
    assert!(
        !world.is_in_water(Aabb::from_raw(0.2, 65.2, 0.2, 0.8, 66.2, 0.8)),
        "AABB strictly in block above water must not be in water"
    );

    // Fence (85) and Cobblestone Wall (139) must NOT connect to Glowstone (89) or Sea Lantern (169).
    assert!(!can_fence_connect(85, 89 << 4));
    assert!(!can_fence_connect(85, 169 << 4));
    assert!(!can_wall_connect(89 << 4));
    assert!(!can_wall_connect(169 << 4));
}

#[test]
fn block_36_moving_piston_aabb_pane_leaves_connect_lilypad_boat_and_ladder_mod6_189() {
    // 1. Leaves (18, 161) have `Block.isFullBlock() == true` permanently in 1.8.9
    //    (`BlockPane.java:138`, `Block.java:202`, `BlockLeaves.java:214-222`) -> panes connect!
    assert!(can_pane_connect(18 << 4));
    assert!(can_pane_connect(161 << 4));
    assert!(can_pane_connect(20 << 4)); // Glass also connects

    // 2. Block 36 (`BlockPistonMoving.getCollisionBoundingBox`) uses `prev_progress`
    //    (`getProgress(0.0F)`) and shifts ONE side along `facing` before normalizing.
    let mut world = ClientWorld::new();
    let pos = BlockPos::new(1, 64, 0);
    world.set_block(pos.x, pos.y, pos.z, 36 << 4);

    // Without MovingPistonClient TE, Block 36 has no collision box.
    let mut boxes = Vec::new();
    world.collect_block_aabbs(Aabb::from_raw(0.0, 64.0, 0.0, 2.0, 65.0, 1.0), &mut boxes);
    assert!(boxes.is_empty());

    // Extending East (+X) stone block at prev_progress = 0.5 -> factor = 0.5 ->
    // max_x -= 0.5 -> AABB [1.0..1.5] (one-sided clamp, NOT [0.5..1.5]!).
    world.moving_pistons.insert(
        pos,
        crate::MovingPistonClient {
            pos,
            stored_state: blocks::STONE,
            facing: 5, // East (+X)
            extending: true,
            is_head: false,
            progress: 1.0,
            prev_progress: 0.5,
        },
    );
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(1.0, 64.0, 0.0, 2.0, 65.0, 1.0), &mut boxes);
    assert_eq!(boxes, vec![Aabb::from_raw(1.0, 64.0, 0.0, 1.5, 65.0, 1.0)]);

    // Extending West (-X) stone block at prev_progress = 0.5 -> factor = 0.5 ->
    // dx = -1 < 0 -> min_x -= (-0.5) = +0.5 -> AABB [1.5..2.0].
    world.moving_pistons.get_mut(&pos).unwrap().facing = 4; // West (-X)
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(1.0, 64.0, 0.0, 2.0, 65.0, 1.0), &mut boxes);
    assert_eq!(boxes, vec![Aabb::from_raw(1.5, 64.0, 0.0, 2.0, 65.0, 1.0)]);

    // Top slab (44:8) moving Down (-Y) at prev_progress = 0.0 (factor = 1.0) ->
    // min_y = 64.5 - (-1.0) = 65.5, max_y = 65.0 -> normalized [65.0..65.5] protruding into y=65.
    world.moving_pistons.insert(
        pos,
        crate::MovingPistonClient {
            pos,
            stored_state: (44 << 4) | 8,
            facing: 0, // Down (-Y)
            extending: true,
            is_head: false,
            progress: 0.5,
            prev_progress: 0.0,
        },
    );
    boxes.clear();
    world.collect_block_aabbs(Aabb::from_raw(1.0, 65.0, 0.0, 2.0, 66.0, 1.0), &mut boxes);
    assert_eq!(boxes, vec![Aabb::from_raw(1.0, 65.0, 0.0, 2.0, 65.5, 1.0)]);

    // 3. Lily Pad (111): height 0.015625 for normal entities, empty for Boat.
    let lily_q = Aabb::from_raw(2.0, 63.5, 2.0, 3.0, 65.0, 3.0);
    let mut normal_boxes = Vec::new();
    push_block_collision_aabbs_for_entity(&world, 2, 64, 2, 111 << 4, lily_q, false, &mut normal_boxes);
    assert_eq!(
        normal_boxes,
        vec![Aabb::from_raw(2.0, 64.0, 2.0, 3.0, 64.015625, 3.0)]
    );
    let mut boat_boxes = Vec::new();
    push_block_collision_aabbs_for_entity(&world, 2, 64, 2, 111 << 4, lily_q, true, &mut boat_boxes);
    assert!(boat_boxes.is_empty(), "EntityBoat must have null collision against BlockLilyPad");

    // 4. Ladder (65) uses `EnumFacing.getFront(meta)` (`meta % 6`), e.g. meta 9 -> SOUTH, meta 10 -> WEST.
    let lad_q = Aabb::from_raw(-1.0, 63.0, -1.0, 2.0, 66.0, 2.0);
    let mut lad_boxes = Vec::new();
    push_block_collision_aabbs(&world, 0, 64, 0, (65 << 4) | 9, lad_q, &mut lad_boxes);
    assert_eq!(lad_boxes, vec![Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 65.0, 0.125)]);
    lad_boxes.clear();
    push_block_collision_aabbs(&world, 0, 64, 0, (65 << 4) | 10, lad_q, &mut lad_boxes);
    assert_eq!(lad_boxes, vec![Aabb::from_raw(0.875, 64.0, 0.0, 1.0, 65.0, 1.0)]);
}

#[test]
fn wave10_client_world_physics_is_air_at_and_is_fence_like_at() {
    let mut world = ClientWorld::new();
    world.set_block(1, 64, 1, blocks::STONE);
    world.set_block(2, 64, 1, (50 << 4) | 5); // Torch
    world.set_block(3, 64, 1, blocks::WATER); // Water
    world.set_block(4, 64, 1, (106 << 4) | 1); // Vine
    world.set_block(5, 64, 1, 85 << 4); // Oak Fence
    world.set_block(6, 64, 1, 113 << 4); // Nether Brick Fence
    world.set_block(7, 64, 1, 107 << 4); // Oak Fence Gate
    world.set_block(8, 64, 1, 139 << 4); // Cobblestone Wall
    world.set_block(9, 64, 1, 188 << 4); // Spruce Fence
    world.set_block(10, 64, 1, 187 << 4); // Acacia Fence Gate

    // `is_air_at`: true ONLY for AIR (0), false for torches/water/vines/stone.
    assert_eq!(world.is_air_at(0, 64, 1), Some(true));
    assert_eq!(world.is_air_at(1, 64, 1), Some(false));
    assert_eq!(world.is_air_at(2, 64, 1), Some(false), "torch must NOT be treated as air");
    assert_eq!(world.is_air_at(3, 64, 1), Some(false), "water must NOT be treated as air");
    assert_eq!(world.is_air_at(4, 64, 1), Some(false), "vine must NOT be treated as air");

    // `is_fence_like_at`: true for all fences, nether brick fence, fence gates, and cobble walls.
    assert_eq!(world.is_fence_like_at(0, 64, 1), Some(false));
    assert_eq!(world.is_fence_like_at(1, 64, 1), Some(false));
    assert_eq!(world.is_fence_like_at(5, 64, 1), Some(true));
    assert_eq!(world.is_fence_like_at(6, 64, 1), Some(true));
    assert_eq!(world.is_fence_like_at(7, 64, 1), Some(true));
    assert_eq!(world.is_fence_like_at(8, 64, 1), Some(true));
    assert_eq!(world.is_fence_like_at(9, 64, 1), Some(true));
    assert_eq!(world.is_fence_like_at(10, 64, 1), Some(true));
}

#[test]
fn door_hinges_rotate_the_same_panel_for_selection_and_collision() {
    // Closed, open on the left hinge, open on the right hinge.
    let edges = [[0, 1, 2, 3], [1, 2, 3, 0], [3, 0, 1, 2]];
    let mut world = ClientWorld::new();
    for (mode, sides) in edges.iter().enumerate() {
        for (facing, &side) in sides.iter().enumerate() {
            let lower = (64 << 4) | facing as u16 | if mode == 0 { 0 } else { 4 };
            let upper = (64 << 4) | if mode == 2 { 9 } else { 8 };
            world.set_block(0, 64, 0, lower);
            world.set_block(0, 65, 0, upper);
            for (y, state) in [(64, lower), (65, upper)] {
                let mut expected = Aabb::unit_block(0, y, 0);
                match side {
                    0 => expected.max_x = 0.1875,
                    1 => expected.max_z = 0.1875,
                    2 => expected.min_x = 0.8125,
                    _ => expected.min_z = 0.8125,
                }
                let mut pieces = Vec::new();
                push_block_collision_aabbs(&world, 0, y, 0, state, Aabb::unit_block(0, y, 0), &mut pieces);
                assert_eq!(pieces, [expected]);
                assert_eq!(selection_bounds_for_block(&world, 0, y, 0, state), Some(expected));
            }
        }
    }
}
