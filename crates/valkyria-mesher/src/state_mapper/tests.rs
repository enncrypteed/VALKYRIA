use super::*;

#[test]
fn maps_all_13_stairs_with_exact_facing_and_half() {
    let stair_ids: [(u16, &str); 13] = [
        (53, "oak_stairs"),
        (67, "stone_stairs"),
        (108, "brick_stairs"),
        (109, "stone_brick_stairs"),
        (114, "nether_brick_stairs"),
        (128, "sandstone_stairs"),
        (134, "spruce_stairs"),
        (135, "birch_stairs"),
        (136, "jungle_stairs"),
        (156, "quartz_stairs"),
        (163, "acacia_stairs"),
        (164, "dark_oak_stairs"),
        (180, "red_sandstone_stairs"),
    ];

    for (id, expected_name) in stair_ids {
        for meta in 0..8 {
            let facing = ["east", "west", "south", "north"][(meta & 3) as usize];
            let half = if meta & 4 == 0 { "bottom" } else { "top" };
            let key = format!("facing={facing},half={half},shape=straight");
            assert_eq!(block_state_to_vanilla_key((id << 4) | meta, 0), Some((expected_name, key.as_str())));
        }
    }
}

#[test]
fn maps_fences_with_cardinal_neighbor_mask() {
    let oak_fence = 85u16 << 4;
    assert_eq!(
        block_state_to_vanilla_key(oak_fence, 0),
        Some(("fence", "east=false,north=false,south=false,west=false"))
    );
    assert_eq!(
        block_state_to_vanilla_key(oak_fence, NEIGHBOR_NORTH | NEIGHBOR_EAST),
        Some(("fence", "east=true,north=true,south=false,west=false"))
    );
    assert_eq!(
        block_state_to_vanilla_key(
            oak_fence,
            NEIGHBOR_NORTH | NEIGHBOR_SOUTH | NEIGHBOR_WEST | NEIGHBOR_EAST
        ),
        Some(("fence", "east=true,north=true,south=true,west=true"))
    );
    assert_eq!(
        block_state_to_vanilla_key(113u16 << 4, NEIGHBOR_SOUTH | NEIGHBOR_WEST),
        Some((
            "nether_brick_fence",
            "east=false,north=false,south=true,west=true"
        ))
    );
}

#[test]
fn maps_cobblestone_wall_up_post_flag() {
    let wall = 139u16 << 4;
    // Vanilla 1.8.9 BlockWall.getActualState: UP = !isAirBlock(pos.up()).
    assert_eq!(
        block_state_to_vanilla_key(wall, NEIGHBOR_NORTH | NEIGHBOR_SOUTH),
        Some((
            "cobblestone_wall",
            "east=false,north=true,south=true,up=false,west=false"
        ))
    );
    assert_eq!(
        block_state_to_vanilla_key(wall, NEIGHBOR_WEST | NEIGHBOR_EAST),
        Some((
            "cobblestone_wall",
            "east=true,north=false,south=false,up=false,west=true"
        ))
    );
    // With air above, up=false (cobblestone_wall.json itself picks post/corner models for non-straight masks).
    assert_eq!(
        block_state_to_vanilla_key(wall, NEIGHBOR_NORTH | NEIGHBOR_EAST),
        Some((
            "cobblestone_wall",
            "east=true,north=true,south=false,up=false,west=false"
        ))
    );
    // With any non-air block above, up=true.
    assert_eq!(
        block_state_to_vanilla_key_with_neighbors((139u16 << 4) | 1, 0, 0, (50 << 4) | 5),
        Some((
            "mossy_cobblestone_wall",
            "east=false,north=false,south=false,up=true,west=false"
        ))
    );
}

#[test]
fn returns_none_for_air_and_full_cubes() {
    assert_eq!(block_state_to_vanilla_key(0, 0), None);
    assert_eq!(block_state_to_vanilla_key(1 << 4, 0), None); // stone
    assert_eq!(block_state_to_vanilla_key(2 << 4, 0), None); // grass
    assert_eq!(block_state_to_vanilla_key(4 << 4, 0), None); // cobblestone
}

#[test]
fn corner_stairs_map_inner_and_outer_left_right_matching_vanilla() {
    let oak_east_bot = (53u16 << 4) | 0; // facing=east, half=bottom
    let oak_north_bot = (53u16 << 4) | 3; // facing=north, half=bottom
    let oak_south_bot = (53u16 << 4) | 2; // facing=south, half=bottom
    let oak_north_top = (53u16 << 4) | 7; // facing=north, half=top

    // East bottom stair with North bottom stair in front (east) -> outer_left.
    let nb_outer_l = BlockNeighbors { east: oak_north_bot, ..Default::default() };
    assert_eq!(
        block_state_to_vanilla_key_full(oak_east_bot, &nb_outer_l),
        Some(("oak_stairs", "facing=east,half=bottom,shape=outer_left"))
    );

    // East bottom stair with South bottom stair in front (east) -> outer_right.
    let nb_outer_r = BlockNeighbors { east: oak_south_bot, ..Default::default() };
    assert_eq!(
        block_state_to_vanilla_key_full(oak_east_bot, &nb_outer_r),
        Some(("oak_stairs", "facing=east,half=bottom,shape=outer_right"))
    );

    // East bottom stair with North bottom stair behind (west) -> inner_left.
    let nb_inner_l = BlockNeighbors { west: oak_north_bot, ..Default::default() };
    assert_eq!(
        block_state_to_vanilla_key_full(oak_east_bot, &nb_inner_l),
        Some(("oak_stairs", "facing=east,half=bottom,shape=inner_left"))
    );

    // East bottom stair with South bottom stair behind (west) -> inner_right.
    let nb_inner_r = BlockNeighbors { west: oak_south_bot, ..Default::default() };
    assert_eq!(
        block_state_to_vanilla_key_full(oak_east_bot, &nb_inner_r),
        Some(("oak_stairs", "facing=east,half=bottom,shape=inner_right"))
    );

    // Mismatched half (top vs bottom) does NOT form a corner.
    let nb_mismatch = BlockNeighbors { east: oak_north_top, ..Default::default() };
    assert_eq!(
        block_state_to_vanilla_key_full(oak_east_bot, &nb_mismatch),
        Some(("oak_stairs", "facing=east,half=bottom,shape=straight"))
    );
}

#[test]
fn split_connection_predicates_and_wall_in_wall_gates_match_vanilla() {
    let oak_fence = 85u16 << 4;
    let nether_fence = 113u16 << 4;
    let glass = 20u16 << 4;
    let pane = 102u16 << 4;
    let bars = 101u16 << 4;
    let wall = 139u16 << 4;
    let stone = 1u16 << 4;
    let pumpkin = 86u16 << 4;
    let melon = 103u16 << 4;
    let gate_south = 107u16 << 4; // faces S -> spans E-W (aligns with W/E)
    let gate_west = (107u16 << 4) | 1; // faces W -> spans N-S (aligns with N/S)

    // Wooden fence connects to wooden fence, stone, ANY fence gate (vanilla 1.8.9 BlockFence.canConnectTo);
    // NOT nether fence/glass/pane/bars/wall/gourds.
    assert!(is_wood_fence_connectable(oak_fence, Face::East));
    assert!(is_wood_fence_connectable(stone, Face::East));
    assert!(is_wood_fence_connectable(gate_south, Face::East));
    assert!(is_wood_fence_connectable(gate_west, Face::East));
    assert!(!is_wood_fence_connectable(nether_fence, Face::East));
    assert!(!is_wood_fence_connectable(glass, Face::East));
    assert!(!is_wood_fence_connectable(pane, Face::East));
    assert!(!is_wood_fence_connectable(bars, Face::East));
    assert!(!is_wood_fence_connectable(wall, Face::East));
    assert!(!is_wood_fence_connectable(pumpkin, Face::East));
    assert!(!is_wood_fence_connectable(melon, Face::East));

    // Nether brick fence connects ONLY to nether brick fence, stone, ANY fence gate.
    assert!(is_nether_brick_fence_connectable(nether_fence, Face::North));
    assert!(is_nether_brick_fence_connectable(stone, Face::North));
    assert!(is_nether_brick_fence_connectable(gate_west, Face::North));
    assert!(is_nether_brick_fence_connectable(gate_south, Face::North));
    assert!(!is_nether_brick_fence_connectable(oak_fence, Face::North));

    // Panes/bars connect to glass/panes/bars/stone, NOT fences/gates/walls.
    assert!(is_pane_connectable(glass));
    assert!(is_pane_connectable(pane));
    assert!(is_pane_connectable(bars));
    assert!(is_pane_connectable(stone));
    assert!(!is_pane_connectable(oak_fence));
    assert!(!is_pane_connectable(gate_south));
    assert!(!is_pane_connectable(wall));

    // Wall raises central post (`up=true`) when non-air is above even on straight N-S.
    let straight_wall_with_torch = BlockNeighbors {
        north: wall,
        south: wall,
        above: (50u16 << 4) | 5,
        ..Default::default()
    };
    assert_eq!(
        block_state_to_vanilla_key_full(wall, &straight_wall_with_torch),
        Some((
            "cobblestone_wall",
            "east=false,north=true,south=true,up=true,west=false"
        ))
    );

    // Fence gate sets `in_wall=true` when flanked by cobblestone wall on its perpendicular sides.
    let gate_in_wall_nb = BlockNeighbors { west: wall, ..Default::default() };
    assert_eq!(
        block_state_to_vanilla_key_full(gate_south, &gate_in_wall_nb),
        Some(("fence_gate", "facing=south,in_wall=true,open=false"))
    );
    let gate_not_in_wall_nb = BlockNeighbors { north: wall, ..Default::default() };
    assert_eq!(
        block_state_to_vanilla_key_full(gate_south, &gate_not_in_wall_nb),
        Some(("fence_gate", "facing=south,in_wall=false,open=false"))
    );
}

#[test]
fn comparator_model_uses_powered_property_for_both_ids() {
    let neighbors = BlockNeighbors::default();
    for (id, name) in [(149u16, "unpowered_comparator"), (150, "powered_comparator")] {
        for meta in 0..16 {
            let (model, variant) =
                block_state_to_vanilla_key_full((id << 4) | meta, &neighbors).unwrap();
            assert_eq!(model, name);
            assert_eq!(variant.ends_with("powered=true"), meta & 8 != 0);
            assert_eq!(variant.contains("mode=subtract"), meta & 4 != 0);
        }
    }
}

#[test]
fn stems_fire_redstone_wire_repeaters_and_tripwire_hook_full_states() {
    let stone = 1u16 << 4;
    let planks = 5u16 << 4;
    let wire = 55u16 << 4;

    // Pumpkin stem age 5 upright vs attached to East pumpkin (86).
    assert_eq!(
        block_state_to_vanilla_key_full((104 << 4) | 5, &BlockNeighbors::default()),
        Some(("pumpkin_stem", "age=5,facing=up"))
    );
    assert_eq!(
        block_state_to_vanilla_key_full(
            (104 << 4) | 7,
            &BlockNeighbors { east: 86 << 4, ..Default::default() }
        ),
        Some(("pumpkin_stem", "facing=east"))
    );
    // Melon stem attached to South melon (103).
    assert_eq!(
        block_state_to_vanilla_key_full(
            (105 << 4) | 7,
            &BlockNeighbors { south: 103 << 4, ..Default::default() }
        ),
        Some(("melon_stem", "facing=south"))
    );

    // Fire: floor fire on solid stone vs side/ceiling fire touching planks.
    assert_eq!(
        block_state_to_vanilla_key_full_at(
            51 << 4,
            &BlockNeighbors { below: stone, ..Default::default() },
            0, 64, 0
        ),
        Some((
            "fire",
            "alt=false,east=false,flip=false,north=false,south=false,upper=0,west=false"
        ))
    );
    assert_eq!(
        block_state_to_vanilla_key_full_at(
            51 << 4,
            &BlockNeighbors { north: planks, above: planks, ..Default::default() },
            1, 64, 0
        ),
        Some((
            "fire",
            "alt=true,east=false,flip=false,north=true,south=false,upper=1,west=false"
        ))
    );

    // Redstone wire climbing north (`up`) and descending south (`side`).
    let wire_nb = BlockNeighbors {
        north: stone,
        north_up: wire,
        south: 0,
        south_down: wire,
        above: 0,
        ..Default::default()
    };
    assert_eq!(
        block_state_to_vanilla_key_full(wire, &wire_nb),
        Some(("redstone_wire", "east=none,north=up,south=side,west=none"))
    );
    // Opaque block above blocks climbing `up`.
    let wire_blocked = BlockNeighbors { above: stone, ..wire_nb };
    assert_eq!(
        block_state_to_vanilla_key_full(wire, &wire_blocked),
        Some(("redstone_wire", "east=none,north=none,south=side,west=none"))
    );

    // Repeater facing South (0) locked by powered repeater on West facing West (1 -> outputs East).
    let rep_nb = BlockNeighbors { west: (94 << 4) | 1, ..Default::default() };
    assert_eq!(
        block_state_to_vanilla_key_full((93 << 4) | 0, &rep_nb),
        Some(("unpowered_repeater", "delay=1,facing=south,locked=true"))
    );
    // Unpowered repeater on West does NOT lock.
    let rep_unlocked = BlockNeighbors { west: (93 << 4) | 1, ..Default::default() };
    assert_eq!(
        block_state_to_vanilla_key_full((93 << 4) | 0, &rep_unlocked),
        Some(("unpowered_repeater", "delay=1,facing=south,locked=false"))
    );

    // Tripwire hook suspended when air below, grounded when stone below.
    assert_eq!(
        block_state_to_vanilla_key_with_neighbors((131 << 4) | 2, 0, 0, 0),
        Some((
            "tripwire_hook",
            "attached=false,facing=north,powered=false,suspended=true"
        ))
    );
    assert_eq!(
        block_state_to_vanilla_key_with_neighbors((131 << 4) | 2, 0, stone, 0),
        Some((
            "tripwire_hook",
            "attached=false,facing=north,powered=false,suspended=false"
        ))
    );
}

#[test]
fn end_portal_frame_eye_and_facing_plus_tripwire_and_vine_189_parity() {
    // Exact BlockEndPortalFrame.getStateFromMeta: facing = meta & 3 (0=S,1=W,2=N,3=E), eye = (meta & 4) != 0.
    let expected_epf = [
        (0u16, "eye=false,facing=south"),
        (1, "eye=false,facing=west"),
        (2, "eye=false,facing=north"),
        (3, "eye=false,facing=east"),
        (4, "eye=true,facing=south"),
        (5, "eye=true,facing=west"),
        (6, "eye=true,facing=north"),
        (7, "eye=true,facing=east"),
    ];
    for (meta, expected_var) in expected_epf {
        assert_eq!(
            block_state_to_vanilla_key((120 << 4) | meta, 0),
            Some(("end_portal_frame", expected_var))
        );
        assert_eq!(
            block_state_to_vanilla_key_full((120 << 4) | meta, &BlockNeighbors::default()),
            Some(("end_portal_frame", expected_var))
        );
    }

    // Exact BlockTripWire.isConnectedTo:
    // Hook to the North must face South (meta 0) to connect; facing North (meta 2) must NOT connect.
    let wire_grounded = 132u16 << 4; // suspended=false
    let wire_suspended = (132u16 << 4) | 2; // suspended=true
    let hook_south = 131u16 << 4; // facing=south (0)
    let hook_north = (131u16 << 4) | 2; // facing=north (2)
    assert_eq!(
        block_state_to_vanilla_key_full(
            wire_grounded,
            &BlockNeighbors {
                north: hook_south,
                south: wire_grounded,
                east: wire_suspended, // mismatched suspended -> no connect!
                west: hook_north,     // wrong facing -> no connect!
                ..Default::default()
            }
        ),
        Some((
            "tripwire",
            "attached=false,east=false,north=true,south=true,suspended=false,west=false"
        ))
    );

    // Exact BlockVine.getActualState: UP = above.isBlockNormalCube() -> true under oak leaves (18).
    assert_eq!(
        block_state_to_vanilla_key_with_neighbors((106 << 4) | 1, 0, 0, 18 << 4),
        Some((
            "vine",
            "east=false,north=false,south=true,up=true,west=false"
        ))
    );

    // Exact World.doesBlockHaveSolidTopSurface (`World.java:1694-1708`):
    // Glowstone (89) and Sea Lantern (169) are non-opaque -> false;
    // Snow layer (78) is true ONLY for LAYERS==7 (`(meta & 7) == 6`).
    assert!(!is_solid_top_surface(89 << 4));
    assert!(!is_solid_top_surface(169 << 4));
    assert!(is_solid_top_surface((78 << 4) | 6));
    assert!(!is_solid_top_surface((78 << 4) | 7));
    assert!(is_solid_top_surface(154 << 4));

    // Exact BlockFlowerPot.getActualState (`BlockFlowerPot.java:251-333`):
    assert_eq!(flower_pot_variant_from_te(6, 0), "contents=oak_sapling");
    assert_eq!(flower_pot_variant_from_te(6, 5), "contents=dark_oak_sapling");
    assert_eq!(flower_pot_variant_from_te(31, 0), "contents=dead_bush");
    assert_eq!(flower_pot_variant_from_te(31, 2), "contents=fern");
    assert_eq!(flower_pot_variant_from_te(37, 0), "contents=dandelion");
    assert_eq!(flower_pot_variant_from_te(38, 0), "contents=rose");
    assert_eq!(flower_pot_variant_from_te(38, 8), "contents=oxeye_daisy");
    assert_eq!(flower_pot_variant_from_te(81, 0), "contents=cactus");
    assert_eq!(flower_pot_variant_from_te(0, 0), "contents=empty");
}

#[test]
fn cardinal_properties_match_blockstate_key_order() {
    for mask in 0..16 {
        let east = mask & 8 != 0;
        let north = mask & 1 != 0;
        let south = mask & 2 != 0;
        let west = mask & 4 != 0;
        let sides = format!("east={east},north={north},south={south}");
        assert_eq!(NSEW_VARIANTS[mask], format!("{sides},west={west}"));
        for up in [false, true] {
            let index = (usize::from(up) << 4) | mask;
            assert_eq!(WALL_VARIANTS[index], format!("{sides},up={up},west={west}"));
        }
        for group in 0..4 {
            let attached = group & 2 != 0;
            let suspended = group & 1 != 0;
            assert_eq!(
                TRIPWIRE_VARIANTS[group * 16 + mask],
                format!("attached={attached},{sides},suspended={suspended},west={west}")
            );
        }
        for group in 0..12 {
            let alt = group >= 6;
            let flip = group % 6 >= 3;
            let upper = group % 3;
            assert_eq!(
                FIRE_VARIANTS[group * 16 + mask],
                format!("alt={alt},east={east},flip={flip},north={north},south={south},upper={upper},west={west}")
            );
        }
    }
}
