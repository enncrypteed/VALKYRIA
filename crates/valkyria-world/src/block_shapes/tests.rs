use super::*;

fn state(id: u16, meta: u8) -> u16 {
    (id << 4) | ((meta & 0xF) as u16)
}

#[test]
fn air_and_liquids_have_no_selection_bounds() {
    let world = ClientWorld::new();
    assert_eq!(selection_bounds_for_block(&world, 0, 64, 0, blocks::AIR), None);
    assert_eq!(selection_bounds_for_block(&world, 0, 64, 0, state(8, 0)), None);
    assert_eq!(selection_bounds_for_block(&world, 0, 64, 0, state(9, 0)), None);
    assert_eq!(selection_bounds_for_block(&world, 0, 64, 0, state(10, 0)), None);
    assert_eq!(selection_bounds_for_block(&world, 0, 64, 0, state(11, 0)), None);
}

#[test]
fn chest_single_double_and_ender_bounds() {
    let mut world = ClientWorld::new();
    let chest = state(54, 2);
    let trapped = state(146, 2);
    let ender = state(130, 2);

    // Isolated single chest: 0.0625..0.9375, 0..0.875, 0.0625..0.9375.
    world.set_block(0, 64, 0, chest);
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, chest),
        Some(Aabb::from_raw(0.0625, 64.0, 0.0625, 0.9375, 64.875, 0.9375))
    );

    // Adjacent chest on East (+X) connects both halves along X.
    world.set_block(1, 64, 0, chest);
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, chest),
        Some(Aabb::from_raw(0.0625, 64.0, 0.0625, 1.0, 64.875, 0.9375))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 1, 64, 0, chest),
        Some(Aabb::from_raw(1.0, 64.0, 0.0625, 1.9375, 64.875, 0.9375))
    );

    // Trapped chest next to normal chest does NOT connect (different block ID).
    world.set_block(5, 64, 0, chest);
    world.set_block(6, 64, 0, trapped);
    assert_eq!(
        selection_bounds_for_block(&world, 5, 64, 0, chest),
        Some(Aabb::from_raw(5.0625, 64.0, 0.0625, 5.9375, 64.875, 0.9375))
    );

    // Ender chest never connects.
    world.set_block(10, 64, 0, ender);
    world.set_block(11, 64, 0, ender);
    assert_eq!(
        selection_bounds_for_block(&world, 10, 64, 0, ender),
        Some(Aabb::from_raw(10.0625, 64.0, 0.0625, 10.9375, 64.875, 0.9375))
    );
}

#[test]
fn door_closed_open_left_and_right_hinge_bounds() {
    let mut world = ClientWorld::new();

    // Lower half facing EAST (meta=0, closed), upper half left hinge (meta=8).
    world.set_block(0, 64, 0, state(64, 0));
    world.set_block(0, 65, 0, state(64, 8));
    // Both halves share exact 0.1875-thick West wall bounds.
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(64, 0)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 0.1875, 65.0, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 65, 0, state(64, 8)),
        Some(Aabb::from_raw(0.0, 65.0, 0.0, 0.1875, 66.0, 1.0))
    );

    // Open same door (lower meta |= 4 -> 4) with left hinge (upper meta=8): swings to North wall (z=0..0.1875).
    world.set_block(0, 64, 0, state(64, 4));
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(64, 4)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 65.0, 0.1875))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 65, 0, state(64, 8)),
        Some(Aabb::from_raw(0.0, 65.0, 0.0, 1.0, 66.0, 0.1875))
    );

    // Right hinge (upper meta=9): swings to South wall (z=0.8125..1.0).
    world.set_block(0, 65, 0, state(64, 9));
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(64, 4)),
        Some(Aabb::from_raw(0.0, 64.0, 0.8125, 1.0, 65.0, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 65, 0, state(64, 9)),
        Some(Aabb::from_raw(0.0, 65.0, 0.8125, 1.0, 66.0, 1.0))
    );
}

#[test]
fn trapdoor_closed_bottom_top_and_open_bounds() {
    let world = ClientWorld::new();
    // Closed bottom (meta=0): y = 0..0.1875
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(96, 0)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 64.1875, 1.0))
    );
    // Closed top (meta=8): y = 0.8125..1.0
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(96, 8)),
        Some(Aabb::from_raw(0.0, 64.8125, 0.0, 1.0, 65.0, 1.0))
    );
    // Open facing North (meta=4): z = 0.8125..1.0
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(96, 4)),
        Some(Aabb::from_raw(0.0, 64.0, 0.8125, 1.0, 65.0, 1.0))
    );
    // Open iron trapdoor facing East (meta = 3 | 4 | 8 = 15): x = 0..0.1875
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(167, 15)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 0.1875, 65.0, 1.0))
    );
}

#[test]
fn cake_bites_shrink_min_x_by_eighth_per_bite() {
    let world = ClientWorld::new();
    for bites in 0u8..=6 {
        let bb = selection_bounds_for_block(&world, 2, 64, 3, state(92, bites)).unwrap();
        let expected_min_x = 2.0 + 0.0625 + (bites as f64) * 0.125;
        assert_eq!(
            bb,
            Aabb::from_raw(expected_min_x, 64.0, 3.0625, 2.9375, 64.5, 3.9375)
        );
    }
}

#[test]
fn glass_pane_and_iron_bars_nsew_connections() {
    let mut world = ClientWorld::new();
    let pane = state(102, 0);
    let bars = state(101, 0);

    // Isolated pane in 1.8.9 spans full 0..1 cross on both X and Z.
    world.set_block(0, 64, 0, pane);
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, pane),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 65.0, 1.0))
    );

    // Connect only North to stone -> thin X strip (0.4375..0.5625), Z from 0.0..0.5625.
    world.set_block(0, 64, -1, blocks::STONE);
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, pane),
        Some(Aabb::from_raw(0.4375, 64.0, 0.0, 0.5625, 65.0, 0.5625))
    );

    // Connect South to iron bars -> spans full Z (0..1), thin X (0.4375..0.5625).
    world.set_block(0, 64, 1, bars);
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, pane),
        Some(Aabb::from_raw(0.4375, 64.0, 0.0, 0.5625, 65.0, 1.0))
    );

    // Connect East to glass -> X expands to 0.4375..1.0, Z stays 0..1.
    world.set_block(1, 64, 0, blocks::GLASS);
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, pane),
        Some(Aabb::from_raw(0.4375, 64.0, 0.0, 1.0, 65.0, 1.0))
    );
}

#[test]
fn special_blocks_misc_bounds() {
    let mut world = ClientWorld::new();

    // Bed, enchanting table, brewing stand, repeater, flower pot, skull, anvil, snow, carpet, fence.
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(26, 0)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 64.5625, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(116, 0)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 64.75, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(117, 0)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 64.125, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(93, 0)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 64.125, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(140, 0)),
        Some(Aabb::from_raw(0.3125, 64.0, 0.3125, 0.6875, 64.375, 0.6875))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(144, 1)),
        Some(Aabb::from_raw(0.25, 64.0, 0.25, 0.75, 64.5, 0.75))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(145, 0)),
        Some(Aabb::from_raw(0.125, 64.0, 0.0, 0.875, 65.0, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(145, 1)),
        Some(Aabb::from_raw(0.0, 64.0, 0.125, 1.0, 65.0, 0.875))
    );
    // Snow layer meta 0 (1 layer) -> 0.125; meta 7 (8 layers) -> 1.0.
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(78, 0)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 64.125, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(78, 7)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 65.0, 1.0))
    );
    // Pressure plate unpowered vs powered.
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(70, 0)),
        Some(Aabb::from_raw(0.0625, 64.0, 0.0625, 0.9375, 64.0625, 0.9375))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(70, 1)),
        Some(Aabb::from_raw(0.0625, 64.0, 0.0625, 0.9375, 64.03125, 0.9375))
    );
    // Fence isolated vs connected East to stone.
    world.set_block(0, 64, 0, state(85, 0));
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(85, 0)),
        Some(Aabb::from_raw(0.375, 64.0, 0.375, 0.625, 65.0, 0.625))
    );
    world.set_block(1, 64, 0, blocks::STONE);
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(85, 0)),
        Some(Aabb::from_raw(0.375, 64.0, 0.375, 1.0, 65.0, 0.625))
    );

    // Torches: floor (meta=5) vs wall East (meta=1).
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(50, 5)),
        Some(Aabb::from_raw(0.4, 64.0, 0.4, 0.6, 64.6, 0.6))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(50, 1)),
        Some(Aabb::from_raw(0.0, 64.2, 0.35, 0.3, 64.8, 0.65))
    );

    // Lever: floor (meta=5) vs ceiling (meta=0) vs wall North (meta=4).
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(69, 5)),
        Some(Aabb::from_raw(0.25, 64.0, 0.25, 0.75, 64.6, 0.75))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(69, 0)),
        Some(Aabb::from_raw(0.25, 64.4, 0.25, 0.75, 65.0, 0.75))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(69, 4)),
        Some(Aabb::from_raw(0.3125, 64.2, 0.625, 0.6875, 64.8, 1.0))
    );

    // Button: East unpowered (meta=1, depth 0.125) vs powered (meta=9, depth 0.0625).
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(77, 1)),
        Some(Aabb::from_raw(0.0, 64.375, 0.3125, 0.125, 64.625, 0.6875))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(77, 9)),
        Some(Aabb::from_raw(0.0, 64.375, 0.3125, 0.0625, 64.625, 0.6875))
    );

    // Slabs (bottom & top), carpet, soul sand, stairs, cauldron, hopper.
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(44, 0)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 64.5, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(44, 8)),
        Some(Aabb::from_raw(0.0, 64.5, 0.0, 1.0, 65.0, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(171, 0)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 64.0625, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(88, 0)),
        Some(Aabb::unit_block(0, 64, 0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(53, 0)),
        Some(Aabb::unit_block(0, 64, 0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(118, 0)),
        Some(Aabb::unit_block(0, 64, 0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(154, 0)),
        Some(Aabb::unit_block(0, 64, 0))
    );

    // Cobblestone wall straight N-S line drops height to 0.8125 and narrows X to 0.3125..0.6875.
    world.set_block(5, 64, 5, state(139, 0));
    world.set_block(5, 64, 4, state(139, 0));
    world.set_block(5, 64, 6, state(139, 0));
    assert_eq!(
        selection_bounds_for_block(&world, 5, 64, 5, state(139, 0)),
        Some(Aabb::from_raw(5.3125, 64.0, 5.0, 5.6875, 64.8125, 6.0))
    );
}

#[test]
fn water_step_down_flow_and_lava_push_isolation() {
    let mut world = ClientWorld::new();
    // Water source at (0, 64, 0), air at (1, 64, 0), falling water (meta=8) at (1, 63, 0).
    // Effective decay at (1, 63, 0) is 0 -> diff = 0 - (0 - 8) = +8 toward +X.
    world.set_block(0, 63, 0, blocks::STONE);
    world.set_block(0, 64, 0, state(9, 0));
    world.set_block(1, 63, 0, state(8, 8));

    let flow = compute_liquid_flow_vector(&world, 0, 64, 0, false);
    assert!((flow[0] - 1.0).abs() < 1e-9, "expected +X flow into dropoff, got {flow:?}");

    // Blocking (1, 64, 0) with stone prevents the step-down check -> zero flow.
    world.set_block(1, 64, 0, blocks::STONE);
    assert_eq!(compute_liquid_flow_vector(&world, 0, 64, 0, false), [0.0, 0.0, 0.0]);

    // Flowing lava channel toward +Z (South) at (10, 64, 0..=2).
    world.set_block(10, 64, 0, state(11, 0));
    world.set_block(10, 64, 1, state(10, 2));
    world.set_block(10, 64, 2, state(10, 4));
    // Adjacent water at (11, 64, 1) must not affect lava flow decay.
    world.set_block(11, 64, 1, state(8, 7));

    let bb = Aabb::for_entity(10.5, 64.0, 1.5, 0.6, 1.8);
    let (accel, in_lava) = compute_fluid_push_acceleration(&world, bb, true);
    assert!(in_lava);
    assert!(accel[0].abs() < 1e-9, "got {accel:?}");
    assert!(accel[1].abs() < 1e-9, "got {accel:?}");
    assert!((accel[2] - FLUID_PUSH_ACCELERATION).abs() < 1e-9, "got {accel:?}");
}

#[test]
fn liquid_height_percent_matches_189() {
    assert!((liquid_height_percent(0) - (1.0 / 9.0)).abs() < 1e-6);
    assert!((liquid_height_percent(1) - (2.0 / 9.0)).abs() < 1e-6);
    assert!((liquid_height_percent(7) - (8.0 / 9.0)).abs() < 1e-6);
    // Falling liquid (meta >= 8) clamps to 0 -> 1/9.
    assert!((liquid_height_percent(8) - (1.0 / 9.0)).abs() < 1e-6);
    assert!((liquid_height_percent(15) - (1.0 / 9.0)).abs() < 1e-6);
}

#[test]
fn flowing_water_push_direction_and_acceleration() {
    let mut world = ClientWorld::new();
    // Water channel flowing East (+X) from x=0 (source, level 0) to x=3 (level 3).
    for x in 0..=3 {
        world.set_block(x, 63, 0, blocks::STONE);
        world.set_block(x, 64, 0, state(8, x as u8));
    }

    // Flow vector at x=1 points strictly +X (1.0, 0.0, 0.0).
    let flow = compute_liquid_flow_vector(&world, 1, 64, 0, false);
    assert!((flow[0] - 1.0).abs() < 1e-9, "got {flow:?}");
    assert!(flow[1].abs() < 1e-9, "got {flow:?}");
    assert!(flow[2].abs() < 1e-9, "got {flow:?}");

    // Entity standing in the flowing stream at x=1.5 gets pushed +X by exact 0.014 blocks/tick^2.
    let entity_bb = Aabb::for_entity(1.5, 64.0, 0.5, 0.6, 1.8);
    let (accel, in_water) = compute_fluid_push_acceleration(&world, entity_bb, false);
    assert!(in_water);
    assert!((accel[0] - FLUID_PUSH_ACCELERATION).abs() < 1e-9, "got {accel:?}");
    assert!(accel[1].abs() < 1e-9, "got {accel:?}");
    assert!(accel[2].abs() < 1e-9, "got {accel:?}");

    // Same entity is NOT in lava.
    let (lava_accel, in_lava) = compute_fluid_push_acceleration(&world, entity_bb, true);
    assert!(!in_lava);
    assert_eq!(lava_accel, [0.0, 0.0, 0.0]);
}

#[test]
fn falling_water_against_wall_pushes_downward() {
    let mut world = ClientWorld::new();
    // Falling water (meta = 8) at (0, 64, 0) adjacent to a solid stone wall at (-1, 64, 0).
    world.set_block(-1, 64, 0, blocks::STONE);
    world.set_block(0, 64, 0, state(8, 8));

    let flow = compute_liquid_flow_vector(&world, 0, 64, 0, false);
    assert!(flow[0].abs() < 1e-9, "got {flow:?}");
    assert!((flow[1] - (-1.0)).abs() < 1e-9, "got {flow:?}");
    assert!(flow[2].abs() < 1e-9, "got {flow:?}");

    let entity_bb = Aabb::for_entity(0.5, 64.0, 0.5, 0.6, 1.8);
    let (accel, in_water) = compute_fluid_push_acceleration(&world, entity_bb, false);
    assert!(in_water);
    assert!((accel[1] - (-FLUID_PUSH_ACCELERATION)).abs() < 1e-9, "got {accel:?}");
}

#[test]
fn still_water_pool_has_zero_push_acceleration() {
    let mut world = ClientWorld::new();
    for z in -1..=1 {
        for x in -1..=1 {
            world.set_block(x, 63, z, blocks::STONE);
            world.set_block(x, 64, z, blocks::WATER);
        }
    }
    let entity_bb = Aabb::for_entity(0.5, 64.0, 0.5, 0.6, 1.8);
    let (accel, in_water) = compute_fluid_push_acceleration(&world, entity_bb, false);
    assert!(in_water);
    assert_eq!(accel, [0.0, 0.0, 0.0]);
}

#[test]
fn end_portal_frame_selection_and_collision_boxes_and_pane_fence_189_connections() {
    let mut world = ClientWorld::new();

    // BlockEndPortalFrame (120): selection bounds always 0..0.8125 (`setBlockBoundsForItemRender`).
    assert_eq!(
        selection_bounds_for_block(&world, 3, 64, 5, state(120, 0)),
        Some(Aabb::from_raw(3.0, 64.0, 5.0, 4.0, 64.8125, 6.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 3, 64, 5, state(120, 4)),
        Some(Aabb::from_raw(3.0, 64.0, 5.0, 4.0, 64.8125, 6.0))
    );

    // BlockEndPortalFrame.addCollisionBoxesToList: base [0..1, 0..0.8125, 0..1],
    // plus eye [0.3125..0.6875, 0.8125..1.0, 0.3125..0.6875] ONLY when `(meta & 4) != 0`.
    let (base_empty, eye_empty) = end_portal_frame_collision_boxes(3, 64, 5, 2);
    assert_eq!(base_empty, Aabb::from_raw(3.0, 64.0, 5.0, 4.0, 64.8125, 6.0));
    assert_eq!(eye_empty, None);

    let (base_filled, eye_filled) = end_portal_frame_collision_boxes(3, 64, 5, 2 | 4);
    assert_eq!(base_filled, Aabb::from_raw(3.0, 64.0, 5.0, 4.0, 64.8125, 6.0));
    assert_eq!(
        eye_filled,
        Some(Aabb::from_raw(3.3125, 64.8125, 5.3125, 3.6875, 65.0, 5.6875))
    );

    // Glass pane connects to Glowstone (89), TNT (46), Sea Lantern (169) (`Block.isFullBlock() == true`).
    world.set_block(10, 64, 10, state(102, 0));
    world.set_block(11, 64, 10, state(89, 0));
    assert_eq!(
        selection_bounds_for_block(&world, 10, 64, 10, state(102, 0)),
        Some(Aabb::from_raw(10.4375, 64.0, 10.4375, 11.0, 65.0, 10.5625))
    );

    // Fence connects to Slime block (165: `Material.clay.isOpaque() && isFullCube()`)
    // and does NOT connect to Glowstone (89: `Material.glass.isOpaque() == false`).
    world.set_block(20, 64, 20, state(85, 0));
    world.set_block(21, 64, 20, state(165, 0));
    world.set_block(19, 64, 20, state(89, 0));
    assert_eq!(
        selection_bounds_for_block(&world, 20, 64, 20, state(85, 0)),
        Some(Aabb::from_raw(20.375, 64.0, 20.375, 21.0, 65.0, 20.625))
    );
}

#[test]
fn vanilla_189_ladder_mod6_portal_axis_vine_empty_and_piston36_selection_bounds() {
    let mut world = ClientWorld::new();

    // Ladder (65), Wall Sign (68), Wall Banner (177) use `EnumFacing.getFront(meta)` (`meta % 6`):
    // meta=9 -> 9%6=3 (SOUTH), meta=10 -> 4 (WEST), meta=11 -> 5 (EAST), meta=15 -> 3 (SOUTH).
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(65, 9)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 65.0, 0.125))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(65, 10)),
        Some(Aabb::from_raw(0.875, 64.0, 0.0, 1.0, 65.0, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(68, 11)),
        Some(Aabb::from_raw(0.0, 64.28125, 0.0, 0.125, 64.78125, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(177, 15)),
        Some(Aabb::from_raw(0.0, 64.0, 0.0, 1.0, 64.78125, 0.125))
    );

    // Portal (90): `(meta & 3) == 2` is Axis Z; metas 0, 1, 3 are all Axis X.
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(90, 0)),
        Some(Aabb::from_raw(0.0, 64.0, 0.375, 1.0, 65.0, 0.625))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(90, 2)),
        Some(Aabb::from_raw(0.375, 64.0, 0.0, 0.625, 65.0, 1.0))
    );
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(90, 3)),
        Some(Aabb::from_raw(0.0, 64.0, 0.375, 1.0, 65.0, 0.625))
    );

    // Vine (106) meta 0 with air above leaves inverted `[1,1,1,0,0,0]` bounds.
    assert_eq!(
        selection_bounds_for_block(&world, 0, 64, 0, state(106, 0)),
        Some(Aabb::from_raw(1.0, 65.0, 1.0, 0.0, 64.0, 0.0))
    );

    // Moving piston (36): `BlockPistonMoving.setBlockBoundsBasedOnState` shifts stored bounds
    // by `-facing * factor` using `prev_progress` (`getProgress(0.0F)`).
    let pos = BlockPos::new(5, 64, 5);
    world.set_block(pos.x, pos.y, pos.z, state(36, 2));
    world.moving_pistons.insert(
        pos,
        crate::MovingPistonClient {
            pos,
            stored_state: blocks::STONE,
            facing: 5, // EAST (+X)
            extending: true,
            is_head: false,
            progress: 1.0,
            prev_progress: 0.5,
        },
    );
    // factor = 1.0 - 0.5 = 0.5 -> shifted by -0.5 on X -> [4.5..5.5]
    assert_eq!(
        selection_bounds_for_block(&world, 5, 64, 5, state(36, 2)),
        Some(Aabb::from_raw(4.5, 64.0, 5.0, 5.5, 65.0, 6.0))
    );
}
