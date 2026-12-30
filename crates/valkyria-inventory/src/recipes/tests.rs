use super::*;

fn stack(item_id: i16) -> Option<ItemStack> {
    Some(ItemStack::new(item_id, 1, 0))
}

fn stack_dmg(item_id: i16, damage: i16) -> Option<ItemStack> {
    Some(ItemStack::new(item_id, 1, damage))
}

#[test]
fn ingredient_matching_exact_and_wildcard() {
    let oak_plank = ItemStack::new(5, 64, 0);
    let dark_oak_plank = ItemStack::new(5, 1, 5);
    let empty = ItemStack::new(5, 0, 0);

    let exact_oak = Ingredient::exact(5, 0);
    assert!(exact_oak.matches(&oak_plank));
    assert!(!exact_oak.matches(&dark_oak_plank));
    assert!(!exact_oak.matches(&empty));

    let any_plank = Ingredient::any(5);
    assert!(any_plank.matches(&oak_plank));
    assert!(any_plank.matches(&dark_oak_plank));
    assert!(!any_plank.matches(&empty));

    let raw_wild = Ingredient::from_raw(5, WILDCARD_DAMAGE);
    assert_eq!(raw_wild.damage, None);
    assert!(raw_wild.matches(&dark_oak_plank));

    // Explicit Some(32767) also behaves as wildcard.
    let explicit_wild = Ingredient {
        item_id: 5,
        damage: Some(32767),
    };
    assert!(explicit_wild.matches(&dark_oak_plank));
}

#[test]
fn shaped_2x2_and_3x3_shifted_matching() {
    let book = RecipeBook189::new();

    // All 6 log types -> 4 matching planks at every shifted position in 2×2 and 3×3
    let log_to_plank = [
        (17, 0, 0),
        (17, 1, 1),
        (17, 2, 2),
        (17, 3, 3),
        (162, 0, 4),
        (162, 1, 5),
    ];
    for (log_id, log_meta, plank_meta) in log_to_plank {
        for pos in 0..4 {
            let mut g2 = [None, None, None, None];
            g2[pos] = stack_dmg(log_id, log_meta);
            assert_eq!(
                book.match_2x2(&g2),
                Some(ItemStack::new(5, 4, plank_meta)),
                "2x2 log {log_id}:{log_meta} at slot {pos}"
            );
        }
        for pos in 0..9 {
            let mut g3: [Option<ItemStack>; 9] = std::array::from_fn(|_| None);
            g3[pos] = stack_dmg(log_id, log_meta);
            assert_eq!(
                book.match_3x3(&g3),
                Some(ItemStack::new(5, 4, plank_meta)),
                "3x3 log {log_id}:{log_meta} at slot {pos}"
            );
        }
    }

    // Sticks (1×2) shifted left/right in 2×2 with mixed wood plank subtypes (wildcard!)
    let sticks_left = [stack_dmg(5, 0), None, stack_dmg(5, 4), None];
    let sticks_right = [None, stack_dmg(5, 2), None, stack_dmg(5, 5)];
    assert_eq!(book.match_2x2(&sticks_left), Some(ItemStack::new(280, 4, 0)));
    assert_eq!(book.match_2x2(&sticks_right), Some(ItemStack::new(280, 4, 0)));

    // Crafting table (2×2) in 2×2 and shifted to bottom-right of 3×3 with mixed planks
    let table_2x2 = [
        stack_dmg(5, 0),
        stack_dmg(5, 1),
        stack_dmg(5, 2),
        stack_dmg(5, 3),
    ];
    assert_eq!(book.match_2x2(&table_2x2), Some(ItemStack::new(58, 1, 0)));

    let table_3x3_br = [
        None,
        None,
        None,
        None,
        stack_dmg(5, 4),
        stack_dmg(5, 5),
        None,
        stack_dmg(5, 0),
        stack_dmg(5, 1),
    ];
    assert_eq!(book.match_3x3(&table_3x3_br), Some(ItemStack::new(58, 1, 0)));

    // Extra stray item must prevent matching
    let mut table_with_extra = table_3x3_br;
    table_with_extra[0] = stack(280);
    assert_eq!(book.match_3x3(&table_with_extra), None);

    // Torches from coal (263:0) and charcoal (263:1) in 2×2
    let torch_coal = [stack_dmg(263, 0), None, stack(280), None];
    let torch_charcoal = [None, stack_dmg(263, 1), None, stack(280)];
    assert_eq!(book.match_2x2(&torch_coal), Some(ItemStack::new(50, 4, 0)));
    assert_eq!(
        book.match_2x2(&torch_charcoal),
        Some(ItemStack::new(50, 4, 0))
    );
}

#[test]
fn shaped_mirrored_matching_axes_hoes_stairs_bow_fishing_rod_shears() {
    let book = RecipeBook189::new();

    // Diamond Axe: left-facing and mirrored right-facing, plus shifted right
    let axe_left = [
        stack(264), stack(264), None,
        stack(264), stack(280), None,
        None,       stack(280), None,
    ];
    let axe_mirrored = [
        stack(264), stack(264), None,
        stack(280), stack(264), None,
        stack(280), None,       None,
    ];
    let axe_mirrored_shifted = [
        None, stack(264), stack(264),
        None, stack(280), stack(264),
        None, stack(280), None,
    ];
    let expected_axe = Some(ItemStack::new(279, 1, 0));
    assert_eq!(book.match_3x3(&axe_left), expected_axe);
    assert_eq!(book.match_3x3(&axe_mirrored), expected_axe);
    assert_eq!(book.match_3x3(&axe_mirrored_shifted), expected_axe);

    // Cobblestone Stairs: normal and horizontally mirrored
    let stairs_left = [
        stack(4), None,     None,
        stack(4), stack(4), None,
        stack(4), stack(4), stack(4),
    ];
    let stairs_right = [
        None,     None,     stack(4),
        None,     stack(4), stack(4),
        stack(4), stack(4), stack(4),
    ];
    assert_eq!(book.match_3x3(&stairs_left), Some(ItemStack::new(67, 4, 0)));
    assert_eq!(book.match_3x3(&stairs_right), Some(ItemStack::new(67, 4, 0)));

    // Bow: normal and mirrored
    let bow_normal = [
        None,       stack(280), stack(287),
        stack(280), None,       stack(287),
        None,       stack(280), stack(287),
    ];
    let bow_mirrored = [
        stack(287), stack(280), None,
        stack(287), None,       stack(280),
        stack(287), stack(280), None,
    ];
    assert_eq!(book.match_3x3(&bow_normal), Some(ItemStack::new(261, 1, 0)));
    assert_eq!(book.match_3x3(&bow_mirrored), Some(ItemStack::new(261, 1, 0)));

    // Fishing rod: normal and mirrored
    let rod_normal = [
        None,       None,       stack(280),
        None,       stack(280), stack(287),
        stack(280), None,       stack(287),
    ];
    let rod_mirrored = [
        stack(280), None,       None,
        stack(287), stack(280), None,
        stack(287), None,       stack(280),
    ];
    assert_eq!(book.match_3x3(&rod_normal), Some(ItemStack::new(346, 1, 0)));
    assert_eq!(book.match_3x3(&rod_mirrored), Some(ItemStack::new(346, 1, 0)));

    // Shears in 2×2: both diagonals
    let shears_a = [None, stack(265), stack(265), None];
    let shears_b = [stack(265), None, None, stack(265)];
    assert_eq!(book.match_2x2(&shears_a), Some(ItemStack::new(359, 1, 0)));
    assert_eq!(book.match_2x2(&shears_b), Some(ItemStack::new(359, 1, 0)));
}

#[test]
fn shapeless_recipes_any_order() {
    let book = RecipeBook189::new();

    // Flint & Steel in 2×2 (different orders)
    assert_eq!(
        book.match_2x2(&[stack(265), None, None, stack(318)]),
        Some(ItemStack::new(259, 1, 0))
    );
    assert_eq!(
        book.match_2x2(&[None, stack(318), stack(265), None]),
        Some(ItemStack::new(259, 1, 0))
    );

    // Book (3 paper + 1 leather) in 2×2 and 3×3
    assert_eq!(
        book.match_2x2(&[stack(339), stack(334), stack(339), stack(339)]),
        Some(ItemStack::new(340, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(334), None,       stack(339),
            None,       stack(339), None,
            stack(339), None,       None,
        ]),
        Some(ItemStack::new(340, 1, 0))
    );
    // Wrong count (only 2 paper + 1 leather) must not match
    assert_eq!(
        book.match_2x2(&[stack(339), stack(334), stack(339), None]),
        None
    );

    // Mushroom Stew (brown mushroom + red mushroom + bowl) in arbitrary slots
    assert_eq!(
        book.match_2x2(&[stack(281), stack(40), None, stack(39)]),
        Some(ItemStack::new(282, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            None,       None,      stack(39),
            None,       stack(281), None,
            stack(40),  None,      None,
        ]),
        Some(ItemStack::new(282, 1, 0))
    );
}

#[test]
fn wildcard_vs_exact_wood_planks() {
    let book = RecipeBook189::new();

    // Chest accepts mixed wood planks (wildcard)
    let mixed_chest = [
        stack_dmg(5, 0), stack_dmg(5, 1), stack_dmg(5, 2),
        stack_dmg(5, 3), None,            stack_dmg(5, 4),
        stack_dmg(5, 5), stack_dmg(5, 0), stack_dmg(5, 2),
    ];
    assert_eq!(book.match_3x3(&mixed_chest), Some(ItemStack::new(54, 1, 0)));

    // Wooden Pickaxe accepts mixed planks (wildcard)
    let mixed_pick = [
        stack_dmg(5, 0), stack_dmg(5, 3), stack_dmg(5, 5),
        None,            stack(280),      None,
        None,            stack(280),      None,
    ];
    assert_eq!(book.match_3x3(&mixed_pick), Some(ItemStack::new(270, 1, 0)));

    // Doors, fences, fence gates, slabs, stairs require matching wood type
    let birch_door = [
        stack_dmg(5, 2), stack_dmg(5, 2), None,
        stack_dmg(5, 2), stack_dmg(5, 2), None,
        stack_dmg(5, 2), stack_dmg(5, 2), None,
    ];
    assert_eq!(book.match_3x3(&birch_door), Some(ItemStack::new(428, 3, 0)));

    let mixed_door = [
        stack_dmg(5, 0), stack_dmg(5, 2), None,
        stack_dmg(5, 2), stack_dmg(5, 2), None,
        stack_dmg(5, 2), stack_dmg(5, 2), None,
    ];
    assert_eq!(book.match_3x3(&mixed_door), None);

    // Dark Oak Fence (191) & Acacia Fence (192)
    let dark_oak_fence = [
        stack_dmg(5, 5), stack(280), stack_dmg(5, 5),
        stack_dmg(5, 5), stack(280), stack_dmg(5, 5),
        None,            None,       None,
    ];
    assert_eq!(
        book.match_3x3(&dark_oak_fence),
        Some(ItemStack::new(191, 3, 0))
    );
    let acacia_gate = [
        stack(280), stack_dmg(5, 4), stack(280),
        stack(280), stack_dmg(5, 4), stack(280),
        None,       None,            None,
    ];
    assert_eq!(
        book.match_3x3(&acacia_gate),
        Some(ItemStack::new(187, 1, 0))
    );
}

#[test]
fn all_five_tool_and_sword_tiers() {
    let book = RecipeBook189::new();
    let tiers = [
        (stack_dmg(5, 3), 268, 270, 271, 269, 290), // Wood (jungle planks)
        (stack(4), 272, 274, 275, 273, 291),        // Stone
        (stack(265), 267, 257, 258, 256, 292),      // Iron
        (stack(266), 283, 285, 286, 284, 294),      // Gold
        (stack(264), 276, 278, 279, 277, 293),      // Diamond
    ];

    for (mat, sword, pick, axe, shovel, hoe) in tiers {
        assert_eq!(
            book.match_3x3(&[
                None, mat.clone(), None,
                None, mat.clone(), None,
                None, stack(280),  None,
            ]),
            Some(ItemStack::new(sword, 1, 0))
        );
        assert_eq!(
            book.match_3x3(&[
                mat.clone(), mat.clone(), mat.clone(),
                None,        stack(280),  None,
                None,        stack(280),  None,
            ]),
            Some(ItemStack::new(pick, 1, 0))
        );
        assert_eq!(
            book.match_3x3(&[
                mat.clone(), mat.clone(), None,
                mat.clone(), stack(280),  None,
                None,        stack(280),  None,
            ]),
            Some(ItemStack::new(axe, 1, 0))
        );
        assert_eq!(
            book.match_3x3(&[
                None, mat.clone(), None,
                None, stack(280),  None,
                None, stack(280),  None,
            ]),
            Some(ItemStack::new(shovel, 1, 0))
        );
        assert_eq!(
            book.match_3x3(&[
                mat.clone(), mat.clone(), None,
                None,        stack(280),  None,
                None,        stack(280),  None,
            ]),
            Some(ItemStack::new(hoe, 1, 0))
        );
    }
}

#[test]
fn all_four_armor_tiers() {
    let book = RecipeBook189::new();
    let tiers = [
        (334, 298, 299, 300, 301), // Leather
        (265, 306, 307, 308, 309), // Iron
        (266, 314, 315, 316, 317), // Gold
        (264, 310, 311, 312, 313), // Diamond
    ];

    for (mat_id, helm, chest, legs, boots) in tiers {
        let m = stack(mat_id);
        // Helmet (bottom-shifted too)
        assert_eq!(
            book.match_3x3(&[
                None,      None, None,
                m.clone(), m.clone(), m.clone(),
                m.clone(), None, m.clone(),
            ]),
            Some(ItemStack::new(helm, 1, 0))
        );
        // Chestplate
        assert_eq!(
            book.match_3x3(&[
                m.clone(), None,      m.clone(),
                m.clone(), m.clone(), m.clone(),
                m.clone(), m.clone(), m.clone(),
            ]),
            Some(ItemStack::new(chest, 1, 0))
        );
        // Leggings
        assert_eq!(
            book.match_3x3(&[
                m.clone(), m.clone(), m.clone(),
                m.clone(), None,      m.clone(),
                m.clone(), None,      m.clone(),
            ]),
            Some(ItemStack::new(legs, 1, 0))
        );
        // Boots
        assert_eq!(
            book.match_3x3(&[
                m.clone(), None, m.clone(),
                m.clone(), None, m.clone(),
                None,      None, None,
            ]),
            Some(ItemStack::new(boots, 1, 0))
        );
    }
}

#[test]
fn storage_blocks_and_special_recipes() {
    let book = RecipeBook189::new();

    // Reversible 3×3 storage blocks
    let reversible = [
        (173, 263, 0), // Coal block <-> coal
        (42, 265, 0),  // Iron block <-> iron ingot
        (41, 266, 0),  // Gold block <-> gold ingot
        (57, 264, 0),  // Diamond block <-> diamond
        (133, 388, 0), // Emerald block <-> emerald
        (152, 331, 0), // Redstone block <-> redstone
        (22, 351, 4),  // Lapis block <-> lapis lazuli
        (170, 296, 0), // Hay bale <-> wheat
        (165, 341, 0), // Slime block <-> slimeball
    ];
    for (block_id, item_id, item_dmg) in reversible {
        let full: [Option<ItemStack>; 9] =
            std::array::from_fn(|_| stack_dmg(item_id, item_dmg));
        assert_eq!(book.match_3x3(&full), Some(ItemStack::new(block_id, 1, 0)));

        let unpack = [stack(block_id), None, None, None];
        assert_eq!(
            book.match_2x2(&unpack),
            Some(ItemStack::new(item_id, 9, item_dmg))
        );
    }
    // Charcoal (263:1) must NOT craft a coal block.
    let charcoal_full: [Option<ItemStack>; 9] = std::array::from_fn(|_| stack_dmg(263, 1));
    assert_eq!(book.match_3x3(&charcoal_full), None);

    // 2×2 storage blocks: Glowstone, Snow, Brick, Quartz
    assert_eq!(
        book.match_2x2(&[stack(348), stack(348), stack(348), stack(348)]),
        Some(ItemStack::new(89, 1, 0))
    );
    assert_eq!(
        book.match_2x2(&[stack(332), stack(332), stack(332), stack(332)]),
        Some(ItemStack::new(80, 1, 0))
    );
    assert_eq!(
        book.match_2x2(&[stack(336), stack(336), stack(336), stack(336)]),
        Some(ItemStack::new(45, 1, 0))
    );
    assert_eq!(
        book.match_2x2(&[stack(406), stack(406), stack(406), stack(406)]),
        Some(ItemStack::new(155, 1, 0))
    );

    // Enchanting Table, Anvil, Brewing Stand, Beacon, Ender Chest, Golden Apple, Cake, Cookie
    assert_eq!(
        book.match_3x3(&[
            None,      stack(340), None,
            stack(264), stack(49), stack(264),
            stack(49), stack(49),  stack(49),
        ]),
        Some(ItemStack::new(116, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(42),  stack(42),  stack(42),
            None,       stack(265), None,
            stack(265), stack(265), stack(265),
        ]),
        Some(ItemStack::new(145, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            None,     stack(369), None,
            stack(4), stack(4),   stack(4),
            None,     None,       None,
        ]),
        Some(ItemStack::new(379, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(20), stack(20),  stack(20),
            stack(20), stack(399), stack(20),
            stack(49), stack(49),  stack(49),
        ]),
        Some(ItemStack::new(138, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(49), stack(49),  stack(49),
            stack(49), stack(381), stack(49),
            stack(49), stack(49),  stack(49),
        ]),
        Some(ItemStack::new(130, 1, 0))
    );
    // Regular Golden Apple & Enchanted (Notch) Golden Apple
    assert_eq!(
        book.match_3x3(&[
            stack(266), stack(266), stack(266),
            stack(266), stack(260), stack(266),
            stack(266), stack(266), stack(266),
        ]),
        Some(ItemStack::new(322, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(41), stack(41),  stack(41),
            stack(41), stack(260), stack(41),
            stack(41), stack(41),  stack(41),
        ]),
        Some(ItemStack::new(322, 1, 1))
    );
    // Cake & Cookie
    assert_eq!(
        book.match_3x3(&[
            stack(335), stack(335), stack(335),
            stack(353), stack(344), stack(353),
            stack(296), stack(296), stack(296),
        ]),
        Some(ItemStack::new(354, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            None,       None,            None,
            stack(296), stack_dmg(351, 3), stack(296),
            None,       None,            None,
        ]),
        Some(ItemStack::new(357, 8, 0))
    );
    // Arrows (4), TNT, Bookshelf, Bed, Iron Bars (16), Glass Panes (16), Cobble Wall (6)
    assert_eq!(
        book.match_3x3(&[
            None, stack(318), None,
            None, stack(280), None,
            None, stack(288), None,
        ]),
        Some(ItemStack::new(262, 4, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(289), stack_dmg(12, 1), stack(289),
            stack(12),  stack(289),       stack(12),
            stack(289), stack(12),        stack(289),
        ]),
        Some(ItemStack::new(46, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack_dmg(35, 14), stack_dmg(35, 0), stack_dmg(35, 11),
            stack_dmg(5, 0),   stack_dmg(5, 2),  stack_dmg(5, 5),
            None,              None,             None,
        ]),
        Some(ItemStack::new(355, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(265), stack(265), stack(265),
            stack(265), stack(265), stack(265),
            None,       None,       None,
        ]),
        Some(ItemStack::new(101, 16, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(20), stack(20), stack(20),
            stack(20), stack(20), stack(20),
            None,      None,      None,
        ]),
        Some(ItemStack::new(102, 16, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(4), stack(4), stack(4),
            stack(4), stack(4), stack(4),
            None,     None,     None,
        ]),
        Some(ItemStack::new(139, 6, 0))
    );
}

#[test]
fn furnace_smelting_all_vanilla_189_recipes() {
    for (input, meta, output, damage) in [
        (15, 0, 265, 0),
        (14, 0, 266, 0),
        (56, 0, 264, 0),
        (129, 0, 388, 0),
        (16, 0, 263, 0),
        (73, 0, 331, 0),
        (21, 0, 351, 4),
        (153, 0, 406, 0),
        (4, 0, 1, 0),
        (12, 0, 20, 0),
        (12, 1, 20, 0), // red sand -> glass
        (337, 0, 336, 0),
        (82, 0, 172, 0),
        (98, 0, 98, 2), // stonebrick -> cracked
        (17, 2, 263, 1), // birch log -> charcoal
        (162, 1, 263, 1), // dark oak log -> charcoal
        (19, 1, 19, 0), // wet sponge -> dry sponge
        (87, 0, 405, 0), // netherrack -> nether brick
        (81, 0, 351, 2), // cactus -> green dye (351:2)
        (319, 0, 320, 0),
        (363, 0, 364, 0),
        (365, 0, 366, 0),
        (411, 0, 412, 0),
        (423, 0, 424, 0),
        (392, 0, 393, 0),
        (349, 0, 350, 0), // cod
        (349, 1, 350, 1), // salmon
    ] {
        assert_eq!(
            smelting_result(&ItemStack::new(input, 1, meta)),
            Some(ItemStack::new(output, 1, damage)),
            "smelting {input} with metadata {meta}",
        );
    }
    assert_eq!(smelting_result(&ItemStack::new(98, 1, 1)), None); // mossy cannot smelt
    assert_eq!(smelting_result(&ItemStack::new(19, 1, 0)), None); // dry sponge cannot smelt
    assert_eq!(smelting_result(&ItemStack::new(349, 1, 2)), None); // clownfish
    assert_eq!(smelting_result(&ItemStack::new(349, 1, 3)), None); // pufferfish

    // Empty or non-smeltable inputs
    assert_eq!(smelting_result(&ItemStack::new(15, 0, 0)), None);
    assert_eq!(smelting_result(&ItemStack::new(3, 1, 0)), None); // dirt

    // Experience spot checks
    assert_eq!(smelting_experience(&ItemStack::new(265, 1, 0)), 0.7);
    assert_eq!(smelting_experience(&ItemStack::new(266, 1, 0)), 1.0);
    assert_eq!(smelting_experience(&ItemStack::new(320, 1, 0)), 0.35);
    assert_eq!(smelting_experience(&ItemStack::new(263, 1, 1)), 0.15);
}

#[test]
fn handles_invalid_and_empty_grids_cleanly() {
    let book = RecipeBook189::new();
    assert_eq!(book.match_grid(0, 0, &[]), None);
    assert_eq!(book.match_grid(2, 2, &[None, None, None]), None);
    assert_eq!(book.match_2x2(&[None, None, None, None]), None);
    assert_eq!(
        book.match_2x2(&[Some(ItemStack::new(17, 0, 0)), None, None, None]),
        None
    );
}

#[test]
fn core_utility_blocks_slabs_stairs_and_items() {
    let book = RecipeBook189::new();

    // Furnace
    assert_eq!(
        book.match_3x3(&[
            stack(4), stack(4), stack(4),
            stack(4), None,     stack(4),
            stack(4), stack(4), stack(4),
        ]),
        Some(ItemStack::new(61, 1, 0))
    );
    // Ladders (3)
    assert_eq!(
        book.match_3x3(&[
            stack(280), None,       stack(280),
            stack(280), stack(280), stack(280),
            stack(280), None,       stack(280),
        ]),
        Some(ItemStack::new(65, 3, 0))
    );
    // Wooden trapdoor (2) & Iron trapdoor (1)
    assert_eq!(
        book.match_3x3(&[
            stack_dmg(5, 0), stack_dmg(5, 3), stack_dmg(5, 5),
            stack_dmg(5, 1), stack_dmg(5, 2), stack_dmg(5, 4),
            None,            None,            None,
        ]),
        Some(ItemStack::new(96, 2, 0))
    );
    assert_eq!(
        book.match_2x2(&[stack(265), stack(265), stack(265), stack(265)]),
        Some(ItemStack::new(167, 1, 0))
    );
    // Boat (1), Signs (3), Bowls (4), Bookshelf (1)
    assert_eq!(
        book.match_3x3(&[
            stack_dmg(5, 1), None,            stack_dmg(5, 2),
            stack_dmg(5, 3), stack_dmg(5, 4), stack_dmg(5, 5),
            None,            None,            None,
        ]),
        Some(ItemStack::new(333, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack_dmg(5, 0), stack_dmg(5, 0), stack_dmg(5, 0),
            stack_dmg(5, 1), stack_dmg(5, 1), stack_dmg(5, 1),
            None,            stack(280),      None,
        ]),
        Some(ItemStack::new(323, 3, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack_dmg(5, 2), None,            stack_dmg(5, 4),
            None,            stack_dmg(5, 5), None,
            None,            None,            None,
        ]),
        Some(ItemStack::new(281, 4, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack_dmg(5, 0), stack_dmg(5, 0), stack_dmg(5, 0),
            stack(340),      stack(340),      stack(340),
            stack_dmg(5, 3), stack_dmg(5, 3), stack_dmg(5, 3),
        ]),
        Some(ItemStack::new(47, 1, 0))
    );
    // Slabs (6): stone (44:0), cobblestone (44:3), spruce wooden slab (126:1)
    assert_eq!(
        book.match_3x3(&[
            None,     None,     None,
            None,     None,     None,
            stack(1), stack(1), stack(1),
        ]),
        Some(ItemStack::new(44, 6, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(4), stack(4), stack(4),
            None,     None,     None,
            None,     None,     None,
        ]),
        Some(ItemStack::new(44, 6, 3))
    );
    assert_eq!(
        book.match_3x3(&[
            None,            None,            None,
            stack_dmg(5, 1), stack_dmg(5, 1), stack_dmg(5, 1),
            None,            None,            None,
        ]),
        Some(ItemStack::new(126, 6, 1))
    );
    // Bucket, Compass, Clock, Bread, Paper (3), Mossy Cobble Wall (6), Iron Door (3)
    assert_eq!(
        book.match_3x3(&[
            stack(265), None,       stack(265),
            None,       stack(265), None,
            None,       None,       None,
        ]),
        Some(ItemStack::new(325, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            None,       stack(265), None,
            stack(265), stack(331), stack(265),
            None,       stack(265), None,
        ]),
        Some(ItemStack::new(345, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            None,       stack(266), None,
            stack(266), stack(331), stack(266),
            None,       stack(266), None,
        ]),
        Some(ItemStack::new(347, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(296), stack(296), stack(296),
            None,       None,       None,
            None,       None,       None,
        ]),
        Some(ItemStack::new(297, 1, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            None,       None,       None,
            stack(338), stack(338), stack(338),
            None,       None,       None,
        ]),
        Some(ItemStack::new(339, 3, 0))
    );
    assert_eq!(
        book.match_3x3(&[
            stack(48), stack(48), stack(48),
            stack(48), stack(48), stack(48),
            None,      None,      None,
        ]),
        Some(ItemStack::new(139, 6, 1))
    );
    assert_eq!(
        book.match_3x3(&[
            None, stack(265), stack(265),
            None, stack(265), stack(265),
            None, stack(265), stack(265),
        ]),
        Some(ItemStack::new(330, 3, 0))
    );
}

#[test]
fn crafting_container_items_and_furnace_fuels_match_vanilla_189() {
    // Milk, water, and lava buckets leave an empty bucket (325) behind when crafted.
    assert_eq!(crafting_container_item(ITEM_ID_MILK_BUCKET), Some(ItemStack::new(325, 1, 0)));
    assert_eq!(crafting_container_item(ITEM_ID_WATER_BUCKET), Some(ItemStack::new(325, 1, 0)));
    assert_eq!(crafting_container_item(ITEM_ID_LAVA_BUCKET), Some(ItemStack::new(325, 1, 0)));
    assert_eq!(crafting_container_item(ITEM_ID_BUCKET), None);
    assert_eq!(crafting_container_item(296), None); // wheat

    // Vanilla 1.8.9 TileEntityFurnace.getItemBurnTime exact ticks
    assert_eq!(furnace_fuel_burn_time(126), 150);   // wooden_slab
    assert_eq!(furnace_fuel_burn_time(5), 300);     // planks
    assert_eq!(furnace_fuel_burn_time(17), 300);    // log
    assert_eq!(furnace_fuel_burn_time(162), 300);   // log2
    assert_eq!(furnace_fuel_burn_time(58), 300);    // crafting_table
    assert_eq!(furnace_fuel_burn_time(173), 16000); // coal_block
    assert_eq!(furnace_fuel_burn_time(270), 200);   // wooden_pickaxe
    assert_eq!(furnace_fuel_burn_time(280), 100);   // stick
    assert_eq!(furnace_fuel_burn_time(6), 100);     // sapling
    assert_eq!(furnace_fuel_burn_time(263), 1600);  // coal / charcoal
    assert_eq!(furnace_fuel_burn_time(327), 20000); // lava_bucket
    assert_eq!(furnace_fuel_burn_time(369), 2400);  // blaze_rod
    assert_eq!(furnace_fuel_burn_time(4), 0);       // cobblestone
    assert_eq!(furnace_fuel_burn_time(325), 0);     // empty bucket is NOT fuel

    assert!(is_furnace_fuel(&ItemStack::new(263, 1, 0)));
    assert!(is_furnace_fuel(&ItemStack::new(263, 1, 1)));
    assert!(!is_furnace_fuel(&ItemStack::new(263, 0, 0)));
    assert!(!is_furnace_fuel(&ItemStack::new(325, 1, 0)));
}

#[test]
fn special_recipe_repair_item_durability_bonus_and_enchant_stripping() {
    let book = RecipeBook189::new();

    // Verify exact 1.8.9 durability table spot checks across tools, armor, and utility items
    assert_eq!(item_max_durability(268), Some(59));   // wooden_sword
    assert_eq!(item_max_durability(274), Some(131));  // stone_pickaxe
    assert_eq!(item_max_durability(257), Some(250));  // iron_pickaxe
    assert_eq!(item_max_durability(276), Some(1561)); // diamond_sword
    assert_eq!(item_max_durability(285), Some(32));   // golden_pickaxe
    assert_eq!(item_max_durability(259), Some(64));   // flint_and_steel
    assert_eq!(item_max_durability(261), Some(384));  // bow
    assert_eq!(item_max_durability(346), Some(64));   // fishing_rod
    assert_eq!(item_max_durability(359), Some(238));  // shears
    assert_eq!(item_max_durability(398), Some(25));   // carrot_on_a_stick
    assert_eq!(item_max_durability(298), Some(55));   // leather_helmet
    assert_eq!(item_max_durability(303), Some(240));  // chainmail_chestplate
    assert_eq!(item_max_durability(308), Some(225));  // iron_leggings
    assert_eq!(item_max_durability(311), Some(528));  // diamond_chestplate
    assert_eq!(item_max_durability(317), Some(91));   // golden_boots
    assert_eq!(item_max_durability(264), None);       // diamond is not damageable

    // Two damaged iron pickaxes (max_dur = 250):
    // rem_a = 250 - 200 = 50, rem_b = 250 - 150 = 100, bonus = 250 * 5 / 100 = 12
    // combined = 162 -> damage = 250 - 162 = 88
    let mut sharp = NbtCompound::new();
    sharp.set_short("id", 32); // Efficiency
    sharp.set_short("lvl", 4);
    let mut ench_nbt = NbtCompound::new();
    ench_nbt.set_list("ench", vec![NbtTag::Compound(sharp)]);
    let ench_pick = Some(ItemStack::with_nbt(257, 1, 200, ench_nbt));
    let plain_pick = Some(ItemStack::new(257, 1, 150));

    let repaired = book
        .match_2x2(&[ench_pick, None, None, plain_pick])
        .expect("repair iron pickaxes");
    assert_eq!(repaired, ItemStack::new(257, 1, 88));
    assert_eq!(repaired.nbt, None, "repair must strip enchantments/NBT");

    // Clamps to damage = 0 when combined remaining + 5% bonus exceeds max durability
    let bow_a = Some(ItemStack::new(261, 1, 100)); // rem 284
    let bow_b = Some(ItemStack::new(261, 1, 100)); // rem 284
    let repaired_bow = book.match_2x2(&[bow_a, bow_b, None, None]).unwrap();
    assert_eq!(repaired_bow, ItemStack::new(261, 1, 0));

    // Diamond chestplate repair (max_dur = 528, bonus = 26)
    // rem_a = 528 - 400 = 128, rem_b = 528 - 428 = 100 -> combined = 254 -> damage = 274
    let armor_repaired = book
        .match_2x2(&[stack_dmg(311, 400), stack_dmg(311, 428), None, None])
        .unwrap();
    assert_eq!(armor_repaired, ItemStack::new(311, 1, 274));

    // Rejects mismatched items, 3 items, stack_size > 1, or non-damageable items
    assert_eq!(book.match_2x2(&[stack_dmg(257, 10), stack_dmg(258, 10), None, None]), None);
    assert_eq!(
        book.match_2x2(&[stack_dmg(257, 10), stack_dmg(257, 10), stack_dmg(257, 10), None]),
        None
    );
    assert_eq!(
        book.match_2x2(&[Some(ItemStack::new(257, 2, 10)), stack_dmg(257, 10), None, None]),
        None
    );
    assert_eq!(book.match_2x2(&[stack(264), stack(264), None, None]), None);
}

#[test]
fn special_recipe_book_cloning_generations_and_nbt_preservation() {
    let book = RecipeBook189::new();

    let mut book_nbt = NbtCompound::new();
    book_nbt.set_string("title", "Crafting Guide");
    book_nbt.set_string("author", "Notch");
    book_nbt.set_list(
        "pages",
        vec![
            NbtTag::String("Page 1".to_owned()),
            NbtTag::String("Page 2".to_owned()),
        ],
    );
    // Original (generation 0)
    book_nbt.set_int("generation", 0);

    let orig = Some(ItemStack::with_nbt(387, 1, 0, book_nbt.clone()));

    // 1 Written Book + 3 Book and Quill -> 3 copies with generation = 1
    let cloned_gen1 = book
        .match_3x3(&[
            orig.clone(), stack(386), stack(386),
            stack(386),   None,       None,
            None,         None,       None,
        ])
        .expect("clone generation 0 book");
    assert_eq!(cloned_gen1.item_id, 387);
    assert_eq!(cloned_gen1.count, 3);
    let nbt1 = cloned_gen1.nbt.as_ref().expect("cloned book NBT");
    assert_eq!(nbt1.get_int("generation"), Some(1));
    assert_eq!(nbt1.get_string("title"), Some("Crafting Guide"));
    assert_eq!(nbt1.get_string("author"), Some("Notch"));
    assert_eq!(
        nbt1.get_list("pages"),
        Some(
            &[
                NbtTag::String("Page 1".to_owned()),
                NbtTag::String("Page 2".to_owned()),
            ][..]
        )
    );

    // Clone generation 1 book + 1 Book and Quill -> 1 copy with generation = 2
    let mut gen1_stack = cloned_gen1.clone();
    gen1_stack.count = 1;
    let cloned_gen2 = book
        .match_2x2(&[Some(gen1_stack), stack(386), None, None])
        .expect("clone generation 1 book");
    assert_eq!(cloned_gen2.count, 1);
    assert_eq!(cloned_gen2.nbt.as_ref().unwrap().get_int("generation"), Some(2));

    // Generation 2 ("Copy of a copy") MUST NOT be cloneable (RecipeBookCloning.java:62)
    assert_eq!(book.match_2x2(&[Some(cloned_gen2), stack(386), None, None]), None);

    // 2 Written Books or missing Book and Quill must not match
    assert_eq!(book.match_2x2(&[orig.clone(), orig.clone(), stack(386), None]), None);
    assert_eq!(book.match_2x2(&[orig, None, None, None]), None);
}

#[test]
fn special_recipe_map_cloning_and_map_extending() {
    let book = RecipeBook189::new();

    // Map Cloning: 1 Filled Map (358:42) + 3 Empty Maps (395) -> 4 Filled Maps (358:42)
    let mut display = NbtCompound::new();
    display.set_string("Name", "Spawn Map");
    let mut map_nbt = NbtCompound::new();
    map_nbt.set_compound("display", display);
    let filled = Some(ItemStack::with_nbt(358, 1, 42, map_nbt));

    let cloned_maps = book
        .match_3x3(&[
            filled.clone(), stack(395), None,
            stack(395),     stack(395), None,
            None,           None,       None,
        ])
        .expect("map cloning");
    assert_eq!(cloned_maps.item_id, 358);
    assert_eq!(cloned_maps.count, 4);
    assert_eq!(cloned_maps.damage, 42);
    assert_eq!(cloned_maps.display_name(), Some("Spawn Map"));

    // Max 8 empty maps -> 9 filled maps
    let mut full_clone_grid: [Option<ItemStack>; 9] = std::array::from_fn(|_| stack(395));
    full_clone_grid[4] = stack_dmg(358, 7);
    let cloned_9 = book.match_3x3(&full_clone_grid).unwrap();
    assert_eq!(cloned_9, ItemStack::new(358, 9, 7));

    // Rejects 2 filled maps or 0 empty maps
    assert_eq!(book.match_2x2(&[stack_dmg(358, 1), stack_dmg(358, 1), stack(395), None]), None);
    assert_eq!(book.match_2x2(&[stack_dmg(358, 1), None, None, None]), None);

    // Map Extending: 8 Paper (339) around 1 Filled Map (358:19) in exact 3×3 grid
    let extend_grid = [
        stack(339), stack(339),        stack(339),
        stack(339), stack_dmg(358, 19), stack(339),
        stack(339), stack(339),        stack(339),
    ];
    let extended = book.match_3x3(&extend_grid).expect("map extending");
    assert_eq!(extended.item_id, 358);
    assert_eq!(extended.count, 1);
    assert_eq!(extended.damage, 19);
    assert_eq!(
        extended.nbt.as_ref().and_then(|n| n.get_byte("map_is_scaling")),
        Some(1i8)
    );

    // Map extending must fail if missing any paper or map is not in center
    let mut bad_extend = extend_grid;
    bad_extend[0] = None;
    assert_eq!(book.match_3x3(&bad_extend), None);
}

#[test]
fn special_recipe_fireworks_star_fade_and_rocket() {
    let book = RecipeBook189::new();

    // 1. Firework Star (402): 1 Gunpowder + Red (1) & Blue (4) Dye + Star shape (Gold Nugget 371)
    //    + Diamond (Trail) + Glowstone Dust (Flicker)
    let star_grid = [
        stack(289),      stack_dmg(351, 1), stack_dmg(351, 4),
        stack(371),      stack(264),        stack(348),
        None,            None,              None,
    ];
    let star = book.match_3x3(&star_grid).expect("firework star");
    assert_eq!(star.item_id, 402);
    assert_eq!(star.count, 1);
    let exp = star
        .nbt
        .as_ref()
        .and_then(|n| n.get_compound("Explosion"))
        .expect("Explosion compound");
    assert_eq!(exp.get_byte("Type"), Some(2)); // Star
    assert_eq!(exp.get_byte("Trail"), Some(1));
    assert_eq!(exp.get_byte("Flicker"), Some(1));
    assert_eq!(
        exp.get_int_array("Colors"),
        Some(&[DYE_COLORS_189[1], DYE_COLORS_189[4]][..])
    );

    // Verify all 5 firework shapes: default(0), Fire Charge(1), Gold Nugget(2), Skull(3), Feather(4)
    let shape_cases = [
        (None, 0i8),
        (stack(385), 1i8),
        (stack(371), 2i8),
        (stack_dmg(397, 4), 3i8), // Creeper head (397:4)
        (stack(288), 4i8),
    ];
    for (mod_item, expected_type) in shape_cases {
        let s = book
            .match_2x2(&[stack(289), stack_dmg(351, 15), mod_item, None])
            .expect("shape star");
        let e = s.nbt.as_ref().unwrap().get_compound("Explosion").unwrap();
        assert_eq!(e.get_byte("Type"), Some(expected_type));
        assert_eq!(e.get_byte("Trail"), None);
        assert_eq!(e.get_byte("Flicker"), None);
    }

    // Multiple shape modifiers must fail
    assert_eq!(
        book.match_2x2(&[stack(289), stack_dmg(351, 1), stack(385), stack(288)]),
        None
    );

    // 2. Firework Star Fade (402): existing Firework Star + Yellow (11) & White (15) Dye
    let faded_star = book
        .match_2x2(&[Some(star.clone()), stack_dmg(351, 11), stack_dmg(351, 15), None])
        .expect("firework star fade");
    assert_eq!(faded_star.item_id, 402);
    assert_eq!(faded_star.count, 1);
    let faded_exp = faded_star.nbt.as_ref().unwrap().get_compound("Explosion").unwrap();
    assert_eq!(faded_exp.get_byte("Type"), Some(2));
    assert_eq!(
        faded_exp.get_int_array("Colors"),
        Some(&[DYE_COLORS_189[1], DYE_COLORS_189[4]][..])
    );
    assert_eq!(
        faded_exp.get_int_array("FadeColors"),
        Some(&[DYE_COLORS_189[11], DYE_COLORS_189[15]][..])
    );

    // Fade fails if star has no Explosion NBT
    assert_eq!(
        book.match_2x2(&[stack(402), stack_dmg(351, 1), None, None]),
        None
    );

    // 3. Firework Rocket (401): 1 Paper + 3 Gunpowder + 2 Firework Stars -> 1 rocket, Flight=3
    //    (RecipeFireworks.java lines 61-78: count is 1 in vanilla 1.8.9!)
    let rocket_grid = [
        stack(339),        stack(289),              stack(289),
        stack(289),        Some(star.clone()),      Some(faded_star.clone()),
        None,              None,                    None,
    ];
    let rocket = book.match_3x3(&rocket_grid).expect("firework rocket");
    assert_eq!(rocket.item_id, 401);
    assert_eq!(rocket.count, 1);
    let fw = rocket
        .nbt
        .as_ref()
        .and_then(|n| n.get_compound("Fireworks"))
        .expect("Fireworks compound");
    assert_eq!(fw.get_byte("Flight"), Some(3));
    let explosions = fw.get_list("Explosions").expect("Explosions list");
    assert_eq!(explosions.len(), 2);
    assert_eq!(
        explosions[0],
        NbtTag::Compound(star.nbt.as_ref().unwrap().get_compound("Explosion").unwrap().clone())
    );
    assert_eq!(
        explosions[1],
        NbtTag::Compound(faded_exp.clone())
    );

    // Plain rocket with 0 stars (1 Paper + 1 Gunpowder) -> 1 rocket, no NBT in vanilla 1.8.9
    // (RecipeFireworks.java:62 `if (var6 > 0)`)
    let plain_rocket = book
        .match_2x2(&[stack(339), stack(289), None, None])
        .expect("plain rocket");
    assert_eq!(plain_rocket, ItemStack::new(401, 1, 0));

    // 4 gunpowder must fail
    assert_eq!(
        book.match_3x3(&[
            stack(339), stack(289), stack(289),
            stack(289), stack(289), None,
            None,       None,       None,
        ]),
        None
    );
}

#[test]
fn recipes_dyes_stained_blocks_carpet_flowers_and_chiseled_blocks() {
    let book = RecipeBook189::new();

    // Eye of Ender (381) = Ender Pearl (368) + Blaze Powder (377) shapeless; Blaze Rod -> 2 Blaze Powder
    assert_eq!(
        book.match_2x2(&[stack(369), None, None, None]),
        Some(ItemStack::new(377, 2, 0))
    );
    assert_eq!(
        book.match_2x2(&[stack(377), None, None, stack(368)]),
        Some(ItemStack::new(381, 1, 0))
    );

    // Dyed Wool: White Wool (35:0) + Red Dye (351:1) -> Red Wool (35:14)
    assert_eq!(
        book.match_2x2(&[stack_dmg(35, 0), stack_dmg(351, 1), None, None]),
        Some(ItemStack::new(35, 1, 14))
    );
    // Non-white wool cannot be re-dyed in 1.8.9
    assert_eq!(
        book.match_2x2(&[stack_dmg(35, 14), stack_dmg(351, 4), None, None]),
        None
    );

    // Stained Hardened Clay (8): 8 Hardened Clay (172) + Lapis (351:4) -> Blue Clay (159:11)
    assert_eq!(
        book.match_3x3(&[
            stack(172), stack(172),        stack(172),
            stack(172), stack_dmg(351, 4), stack(172),
            stack(172), stack(172),        stack(172),
        ]),
        Some(ItemStack::new(159, 8, 11))
    );

    // Stained Glass (8) & Stained Glass Panes (16)
    assert_eq!(
        book.match_3x3(&[
            stack(20), stack(20),         stack(20),
            stack(20), stack_dmg(351, 1), stack(20),
            stack(20), stack(20),         stack(20),
        ]),
        Some(ItemStack::new(95, 8, 14))
    );
    assert_eq!(
        book.match_3x3(&[
            stack_dmg(95, 14), stack_dmg(95, 14), stack_dmg(95, 14),
            stack_dmg(95, 14), stack_dmg(95, 14), stack_dmg(95, 14),
            None,              None,              None,
        ]),
        Some(ItemStack::new(160, 16, 14))
    );

    // Carpet (3): 2 Blue Wool (35:11) -> 3 Blue Carpet (171:11)
    assert_eq!(
        book.match_2x2(&[stack_dmg(35, 11), stack_dmg(35, 11), None, None]),
        Some(ItemStack::new(171, 3, 11))
    );

    // Flowers -> Dyes & Dye Mixing
    assert_eq!(
        book.match_2x2(&[stack_dmg(37, 0), None, None, None]),
        Some(ItemStack::new(351, 1, 11))
    ); // Dandelion -> Yellow
    assert_eq!(
        book.match_2x2(&[stack_dmg(38, 1), None, None, None]),
        Some(ItemStack::new(351, 1, 12))
    ); // Blue Orchid -> Light Blue
    assert_eq!(
        book.match_2x2(&[stack_dmg(175, 4), None, None, None]),
        Some(ItemStack::new(351, 2, 1))
    ); // Rose Bush -> 2 Red
    assert_eq!(
        book.match_2x2(&[stack_dmg(351, 1), stack_dmg(351, 4), None, None]),
        Some(ItemStack::new(351, 2, 5))
    ); // Red + Blue -> 2 Purple
    assert_eq!(
        book.match_2x2(&[
            stack_dmg(351, 4),
            stack_dmg(351, 1),
            stack_dmg(351, 1),
            stack_dmg(351, 15),
        ]),
        Some(ItemStack::new(351, 4, 13))
    ); // Blue + 2 Red + White -> 4 Magenta

    // Chiseled blocks (RecipesCrafting.java:41-76)
    assert_eq!(
        book.match_2x2(&[stack_dmg(44, 1), None, stack_dmg(44, 1), None]),
        Some(ItemStack::new(24, 1, 1))
    ); // Chiseled Sandstone
    assert_eq!(
        book.match_2x2(&[stack_dmg(182, 0), None, stack_dmg(182, 0), None]),
        Some(ItemStack::new(179, 1, 1))
    ); // Chiseled Red Sandstone
    assert_eq!(
        book.match_2x2(&[stack_dmg(44, 7), None, stack_dmg(44, 7), None]),
        Some(ItemStack::new(155, 1, 1))
    ); // Chiseled Quartz
    assert_eq!(
        book.match_2x2(&[stack_dmg(44, 5), None, stack_dmg(44, 5), None]),
        Some(ItemStack::new(98, 1, 3))
    ); // Chiseled Stone Brick
}

#[test]
fn special_recipe_leather_armor_dyes_and_banners() {
    let book = RecipeBook189::new();

    // RecipesArmorDyes: Leather Helmet (298) + Red Dye (351:1, RGB=[0.6,0.2,0.2] -> 153,51,51 -> 0x993333)
    let red_helmet = book
        .match_2x2(&[stack(298), stack_dmg(351, 1), None, None])
        .expect("dye leather helmet red");
    assert_eq!(red_helmet.item_id, 298);
    assert_eq!(red_helmet.count, 1);
    let red_color = red_helmet
        .nbt
        .as_ref()
        .and_then(|n| n.get_compound("display"))
        .and_then(|d| d.get_int("color"));
    assert_eq!(red_color, Some(0x993333));

    // Re-dyeing already dyed helmet mixes existing color with White Dye (351:15)
    let pink_helmet = book
        .match_2x2(&[Some(red_helmet), stack_dmg(351, 15), None, None])
        .expect("re-dye helmet");
    let pink_color = pink_helmet
        .nbt
        .as_ref()
        .and_then(|n| n.get_compound("display"))
        .and_then(|d| d.get_int("color"))
        .unwrap();
    assert_ne!(pink_color, 0x993333);
    // Iron helmet cannot be dyed
    assert_eq!(book.match_2x2(&[stack(306), stack_dmg(351, 1), None, None]), None);

    // Base Banner: 6 White Wool (35:0) + 1 Stick -> White Banner (425:15)
    let white_banner = book
        .match_3x3(&[
            stack_dmg(35, 0), stack_dmg(35, 0), stack_dmg(35, 0),
            stack_dmg(35, 0), stack_dmg(35, 0), stack_dmg(35, 0),
            None,             stack(280),       None,
        ])
        .expect("white banner");
    assert_eq!(white_banner, ItemStack::new(425, 1, 15));

    // RecipeAddPattern (Grid): Stripe Center ("cs") with Red Dye (351:1)
    let patterned = book
        .match_3x3(&[
            Some(white_banner.clone()), stack_dmg(351, 1), None,
            None,                       stack_dmg(351, 1), None,
            None,                       stack_dmg(351, 1), None,
        ])
        .expect("add center stripe pattern");
    let patterns = patterned
        .nbt
        .as_ref()
        .and_then(|n| n.get_compound("BlockEntityTag"))
        .and_then(|b| b.get_list("Patterns"))
        .expect("Patterns list");
    assert_eq!(patterns.len(), 1);
    let NbtTag::Compound(layer0) = &patterns[0] else {
        panic!("expected compound");
    };
    assert_eq!(layer0.get_string("Pattern"), Some("cs"));
    assert_eq!(layer0.get_int("Color"), Some(1));

    // RecipeAddPattern (Item): Mojang Logo ("moj") with Enchanted Golden Apple (322:1) + Blue Dye (351:4)
    let mojang_banner = book
        .match_2x2(&[Some(patterned.clone()), stack_dmg(322, 1), stack_dmg(351, 4), None])
        .expect("add mojang pattern");
    let mojang_patterns = mojang_banner
        .nbt
        .as_ref()
        .unwrap()
        .get_compound("BlockEntityTag")
        .unwrap()
        .get_list("Patterns")
        .unwrap();
    assert_eq!(mojang_patterns.len(), 2);

    // RecipeDuplicatePattern: patterned banner + blank banner of same base color (15)
    let dup_grid = [Some(patterned.clone()), Some(white_banner), None, None];
    let dup = book.match_2x2(&dup_grid).expect("duplicate banner");
    assert_eq!(dup, patterned);
    // remaining_items keeps the original patterned banner in slot 0.
    let rem = book.remaining_items(2, 2, &dup_grid);
    assert_eq!(rem[0], Some(patterned));
    assert_eq!(rem[1], None);
}

#[test]
fn wave6b1_trapped_chest_is_shaped_horizontal_adjacent_only() {
    // `RecipesCrafting.java:21`:
    // `addRecipe(new ItemStack(Blocks.trapped_chest), "#-", '#', Blocks.chest, '-', Blocks.tripwire_hook)`
    let book = RecipeBook189::new();
    let expected = Some(ItemStack::new(146, 1, 0));

    // 1. Horizontal `[Chest, TripwireHook]` and horizontally mirrored `[TripwireHook, Chest]` in 2x2 & 3x3
    assert_eq!(
        book.match_2x2(&[stack(54), stack(131), None, None]),
        expected
    );
    assert_eq!(
        book.match_2x2(&[stack(131), stack(54), None, None]),
        expected
    );
    assert_eq!(
        book.match_2x2(&[None, None, stack(54), stack(131)]),
        expected
    );
    assert_eq!(
        book.match_3x3(&[
            None, None, None,
            None, stack(131), stack(54),
            None, None, None,
        ]),
        expected
    );

    // 2. Vertical, diagonal, or gapped placements MUST NOT match (shaped `"#-"` != shapeless!)
    assert_eq!(
        book.match_2x2(&[stack(54), None, stack(131), None]),
        None,
        "vertical chest + tripwire hook must not craft Trapped Chest in 1.8.9"
    );
    assert_eq!(
        book.match_2x2(&[stack(54), None, None, stack(131)]),
        None,
        "diagonal chest + tripwire hook must not craft Trapped Chest in 1.8.9"
    );
    assert_eq!(
        book.match_3x3(&[
            stack(54), None, stack(131),
            None, None, None,
            None, None, None,
        ]),
        None,
        "non-adjacent horizontal chest + tripwire hook must not craft Trapped Chest in 1.8.9"
    );
}
