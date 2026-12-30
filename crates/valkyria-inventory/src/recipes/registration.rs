//! Keep registration order stable. Sorting preserves the first match
//! between recipes with equal size and kind.
use super::{Ingredient, ItemStack, Recipe, RecipeBook189, ShapelessRecipe, shaped_pattern};

const STONE: Ingredient = Ingredient::exact(1, 0);
const COBBLE: Ingredient = Ingredient::any(4);
const PLANKS_ANY: Ingredient = Ingredient::any(5);
const SAND_ANY: Ingredient = Ingredient::any(12);
const GLASS: Ingredient = Ingredient::any(20);
const SANDSTONE_ANY: Ingredient = Ingredient::any(24);
const WOOL_ANY: Ingredient = Ingredient::any(35);
const BRICK_BLOCK: Ingredient = Ingredient::any(45);
const MOSSY_COBBLE: Ingredient = Ingredient::any(48);
const OBSIDIAN: Ingredient = Ingredient::any(49);
const TORCH: Ingredient = Ingredient::any(50);
const CHEST: Ingredient = Ingredient::any(54);
const FURNACE: Ingredient = Ingredient::any(61);
const REDSTONE_TORCH: Ingredient = Ingredient::any(76);
const SNOW_BLOCK: Ingredient = Ingredient::any(80);
const PUMPKIN: Ingredient = Ingredient::any(86);
const GLOWSTONE: Ingredient = Ingredient::any(89);
const STONEBRICK_ANY: Ingredient = Ingredient::any(98);
const NETHER_BRICK_BLOCK: Ingredient = Ingredient::any(112);
const WOODEN_SLAB_ANY: Ingredient = Ingredient::any(126);
const TRIPWIRE_HOOK: Ingredient = Ingredient::any(131);
const QUARTZ_BLOCK: Ingredient = Ingredient::any(155);
const RED_SANDSTONE_ANY: Ingredient = Ingredient::any(179);

const APPLE: Ingredient = Ingredient::item(260);
const BOW: Ingredient = Ingredient::item(261);
const COAL: Ingredient = Ingredient::exact(263, 0);
const CHARCOAL: Ingredient = Ingredient::exact(263, 1);
const DIAMOND: Ingredient = Ingredient::item(264);
const IRON_INGOT: Ingredient = Ingredient::item(265);
const GOLD_INGOT: Ingredient = Ingredient::item(266);
const STICK: Ingredient = Ingredient::item(280);
const BOWL: Ingredient = Ingredient::item(281);
const STRING: Ingredient = Ingredient::item(287);
const FEATHER: Ingredient = Ingredient::item(288);
const GUNPOWDER: Ingredient = Ingredient::item(289);
const WHEAT: Ingredient = Ingredient::item(296);
const FLINT: Ingredient = Ingredient::item(318);
const MINECART: Ingredient = Ingredient::item(328);
const REDSTONE: Ingredient = Ingredient::item(331);
const SNOWBALL: Ingredient = Ingredient::item(332);
const LEATHER: Ingredient = Ingredient::item(334);
const MILK_BUCKET: Ingredient = Ingredient::item(335);
const BRICK_ITEM: Ingredient = Ingredient::item(336);
const CLAY_BALL: Ingredient = Ingredient::item(337);
const REEDS: Ingredient = Ingredient::item(338);
const PAPER: Ingredient = Ingredient::item(339);
const BOOK: Ingredient = Ingredient::item(340);
const SLIME_BALL: Ingredient = Ingredient::item(341);
const EGG: Ingredient = Ingredient::item(344);
const COMPASS: Ingredient = Ingredient::item(345);
const FISHING_ROD: Ingredient = Ingredient::item(346);
const GLOWSTONE_DUST: Ingredient = Ingredient::item(348);
const INK_SAC: Ingredient = Ingredient::exact(351, 0);
const COCOA_BEANS: Ingredient = Ingredient::exact(351, 3);
const LAPIS: Ingredient = Ingredient::exact(351, 4);
const BONE: Ingredient = Ingredient::item(352);
const SUGAR: Ingredient = Ingredient::item(353);
const MELON: Ingredient = Ingredient::item(360);
const ENDER_PEARL: Ingredient = Ingredient::item(368);
const BLAZE_ROD: Ingredient = Ingredient::item(369);
const GOLD_NUGGET: Ingredient = Ingredient::item(371);
const SPIDER_EYE: Ingredient = Ingredient::item(375);
const BLAZE_POWDER: Ingredient = Ingredient::item(377);
const ENDER_EYE: Ingredient = Ingredient::item(381);
const EMERALD: Ingredient = Ingredient::item(388);
const CARROT: Ingredient = Ingredient::item(391);
const BAKED_POTATO: Ingredient = Ingredient::item(393);
const NETHER_STAR: Ingredient = Ingredient::item(399);
const NETHER_BRICK_ITEM: Ingredient = Ingredient::item(405);
const QUARTZ: Ingredient = Ingredient::item(406);
const PRISMARINE_SHARD: Ingredient = Ingredient::item(409);
const PRISMARINE_CRYSTALS: Ingredient = Ingredient::item(410);
const COOKED_RABBIT: Ingredient = Ingredient::item(412);
const RABBIT_HIDE: Ingredient = Ingredient::item(415);

impl RecipeBook189 {
    pub(super) fn register_vanilla_189_recipes(&mut self) {
        self.woodwork();
        self.building_materials();
        self.tools_and_armor();
        self.equipment_food_and_stations();
        self.storage_blocks();
        self.decorative_blocks();
        self.redstone_and_transport();
        self.colors_and_banners();
    }

    fn push_shaped(&mut self, rows: &[&str], legend: &[(char, Ingredient)], output: ItemStack) {
        self.recipes
            .push(Recipe::Shaped(shaped_pattern(rows, legend, output)));
    }

    fn push_shapeless(&mut self, ingredients: &[Ingredient], output: ItemStack) {
        self.recipes
            .push(Recipe::Shapeless(ShapelessRecipe::new(ingredients.to_vec(), output)));
    }

    fn single_material(&mut self, rows: &[&str], material: Ingredient, output: ItemStack) {
        self.push_shaped(rows, &[('#', material)], output);
    }

    fn surround(&mut self, edge: Ingredient, center: Ingredient, output: ItemStack) {
        self.push_shaped(&["###", "#X#", "###"], &[('#', edge), ('X', center)], output);
    }

    fn woodwork(&mut self) {
        // Wood Planks (all 6 log types -> 4 matching planks)
        // log (17): 0=Oak, 1=Spruce, 2=Birch, 3=Jungle
        for meta in 0..=3i16 {
            self.single_material(&["#"], Ingredient::exact(17, meta), ItemStack::new(5, 4, meta));
        }
        // log2 (162): 0=Acacia -> planks 4, 1=Dark Oak -> planks 5
        self.single_material(&["#"], Ingredient::exact(162, 0), ItemStack::new(5, 4, 4));
        self.single_material(&["#"], Ingredient::exact(162, 1), ItemStack::new(5, 4, 5));

        // Basic Essentials & Woodwork
        // Sticks (4)
        self.single_material(&["#", "#"], PLANKS_ANY, ItemStack::new(280, 4, 0));
        // Crafting Table
        self.single_material(&["##", "##"], PLANKS_ANY, ItemStack::new(58, 1, 0));
        // Torches (4) from coal OR charcoal
        self.push_shaped(
            &["X", "#"],
            &[('X', COAL), ('#', STICK)],
            ItemStack::new(50, 4, 0),
        );
        self.push_shaped(
            &["X", "#"],
            &[('X', CHARCOAL), ('#', STICK)],
            ItemStack::new(50, 4, 0),
        );
        // Chest & Trapped Chest & Ender Chest
        self.single_material(&["###", "# #", "###"], PLANKS_ANY, ItemStack::new(54, 1, 0));
        // `RecipesCrafting.java:21`: Trapped Chest is SHAPED `"#-"`
        // (`'#'` = Chest, `'-'` = Tripwire Hook; horizontally adjacent, mirroring allowed).
        self.push_shaped(
            &["#-"],
            &[('#', CHEST), ('-', TRIPWIRE_HOOK)],
            ItemStack::new(146, 1, 0),
        );
        self.push_shaped(
            &["###", "#E#", "###"],
            &[('#', OBSIDIAN), ('E', ENDER_EYE)],
            ItemStack::new(130, 1, 0),
        );
        // Furnace
        self.single_material(&["###", "# #", "###"], COBBLE, ItemStack::new(61, 1, 0));
        // Ladders (3)
        self.single_material(&["# #", "###", "# #"], STICK, ItemStack::new(65, 3, 0));
        // Wooden Fences (3), Fence Gates (1), Doors (3), Slabs (6), Stairs (4) for all 6 wood types
        // (planks_meta, fence_id, fence_gate_id, door_item_id, stairs_id)
        const WOOD_VARIANTS: [(i16, i16, i16, i16, i16); 6] = [
            (0, 85, 107, 324, 53),   // Oak
            (1, 188, 183, 427, 134), // Spruce
            (2, 189, 184, 428, 135), // Birch
            (3, 190, 185, 429, 136), // Jungle
            (4, 192, 187, 430, 163), // Acacia
            (5, 191, 186, 431, 164), // Dark Oak
        ];
        for (meta, fence_id, gate_id, door_id, stairs_id) in WOOD_VARIANTS {
            let wood = Ingredient::exact(5, meta);
            // Fence (3)
            self.push_shaped(
                &["W#W", "W#W"],
                &[('W', wood), ('#', STICK)],
                ItemStack::new(fence_id, 3, 0),
            );
            // Fence Gate (1)
            self.push_shaped(
                &["#W#", "#W#"],
                &[('W', wood), ('#', STICK)],
                ItemStack::new(gate_id, 1, 0),
            );
            // Door (3)
            self.single_material(&["##", "##", "##"], wood, ItemStack::new(door_id, 3, 0));
            // Wooden Slab (6)
            self.single_material(&["###"], wood, ItemStack::new(126, 6, meta));
            // Wooden Stairs (4)
            self.single_material(&["#  ", "## ", "###"], wood, ItemStack::new(stairs_id, 4, 0));
        }
        // Iron Door (3)
        self.single_material(&["##", "##", "##"], IRON_INGOT, ItemStack::new(330, 3, 0));
        // Wooden Trapdoor (2) & Iron Trapdoor (1)
        self.single_material(&["###", "###"], PLANKS_ANY, ItemStack::new(96, 2, 0));
        self.single_material(&["##", "##"], IRON_INGOT, ItemStack::new(167, 1, 0));
        // Bed (1)
        self.push_shaped(
            &["###", "XXX"],
            &[('#', WOOL_ANY), ('X', PLANKS_ANY)],
            ItemStack::new(355, 1, 0),
        );
        // Boat (1)
        self.single_material(&["# #", "###"], PLANKS_ANY, ItemStack::new(333, 1, 0));
        // Signs (3)
        self.push_shaped(
            &["###", "###", " X "],
            &[('#', PLANKS_ANY), ('X', STICK)],
            ItemStack::new(323, 3, 0),
        );
        // Bowls (4)
        self.single_material(&["# #", " # "], PLANKS_ANY, ItemStack::new(281, 4, 0));
        // Bookshelf (1)
        self.push_shaped(
            &["###", "XXX", "###"],
            &[('#', PLANKS_ANY), ('X', BOOK)],
            ItemStack::new(47, 1, 0),
        );
        // TNT (1)
        self.push_shaped(
            &["X#X", "#X#", "X#X"],
            &[('X', GUNPOWDER), ('#', SAND_ANY)],
            ItemStack::new(46, 1, 0),
        );
    }

    fn building_materials(&mut self) {
        // Stone Slabs (6), Stone/Mineral Stairs (4), Walls (6), Bars & Panes (16)
        // Stone Slabs (block 44, count 6)
        self.single_material(&["###"], STONE, ItemStack::new(44, 6, 0));
        self.single_material(&["###"], SANDSTONE_ANY, ItemStack::new(44, 6, 1));
        self.single_material(&["###"], COBBLE, ItemStack::new(44, 6, 3));
        self.single_material(&["###"], BRICK_BLOCK, ItemStack::new(44, 6, 4));
        self.single_material(&["###"], STONEBRICK_ANY, ItemStack::new(44, 6, 5));
        self.single_material(&["###"], NETHER_BRICK_BLOCK, ItemStack::new(44, 6, 6));
        self.single_material(&["###"], QUARTZ_BLOCK, ItemStack::new(44, 6, 7));
        // Red Sandstone Slab (block 182, count 6)
        self.single_material(&["###"], RED_SANDSTONE_ANY, ItemStack::new(182, 6, 0));

        // Non-wood Stairs (4)
        let stone_stairs_defs = [
            (COBBLE, 67),             // Cobblestone stairs (stone_stairs)
            (BRICK_BLOCK, 108),       // Brick stairs
            (STONEBRICK_ANY, 109),    // Stone brick stairs
            (NETHER_BRICK_BLOCK, 114),// Nether brick stairs
            (SANDSTONE_ANY, 128),     // Sandstone stairs
            (QUARTZ_BLOCK, 156),      // Quartz stairs
            (RED_SANDSTONE_ANY, 180), // Red sandstone stairs
        ];
        for (mat, stairs_id) in stone_stairs_defs {
            self.single_material(&["#  ", "## ", "###"], mat, ItemStack::new(stairs_id, 4, 0));
        }

        // Cobblestone Walls (6: normal & mossy) & Nether Brick Fence (6)
        self.single_material(&["###", "###"], COBBLE, ItemStack::new(139, 6, 0));
        self.single_material(&["###", "###"], MOSSY_COBBLE, ItemStack::new(139, 6, 1));
        self.single_material(&["###", "###"], NETHER_BRICK_BLOCK, ItemStack::new(113, 6, 0));
        // Iron Bars (16) & Glass Panes (16)
        self.single_material(&["###", "###"], IRON_INGOT, ItemStack::new(101, 16, 0));
        self.single_material(&["###", "###"], GLASS, ItemStack::new(102, 16, 0));
    }

    fn tools_and_armor(&mut self) {
        // All 5 Tiers of Swords & Tools (Wood, Stone, Iron, Gold, Diamond)
        // (material, sword, pickaxe, axe, shovel, hoe)
        let tool_tiers = [
            (PLANKS_ANY, 268, 270, 271, 269, 290), // Wood
            (COBBLE, 272, 274, 275, 273, 291),     // Stone
            (IRON_INGOT, 267, 257, 258, 256, 292), // Iron
            (GOLD_INGOT, 283, 285, 286, 284, 294), // Gold
            (DIAMOND, 276, 278, 279, 277, 293),    // Diamond
        ];
        for (mat, sword, pickaxe, axe, shovel, hoe) in tool_tiers {
            // Sword
            self.push_shaped(
                &["X", "X", "#"],
                &[('X', mat), ('#', STICK)],
                ItemStack::new(sword, 1, 0),
            );
            // Pickaxe
            self.push_shaped(
                &["XXX", " # ", " # "],
                &[('X', mat), ('#', STICK)],
                ItemStack::new(pickaxe, 1, 0),
            );
            // Axe (mirrored variant matches automatically)
            self.push_shaped(
                &["XX", "X#", " #"],
                &[('X', mat), ('#', STICK)],
                ItemStack::new(axe, 1, 0),
            );
            // Shovel
            self.push_shaped(
                &["X", "#", "#"],
                &[('X', mat), ('#', STICK)],
                ItemStack::new(shovel, 1, 0),
            );
            // Hoe (mirrored variant matches automatically)
            self.push_shaped(
                &["XX", " #", " #"],
                &[('X', mat), ('#', STICK)],
                ItemStack::new(hoe, 1, 0),
            );
        }

        // All 4 Craftable Armor Tiers (Leather, Iron, Gold, Diamond)
        // (material, helmet, chestplate, leggings, boots)
        let armor_tiers = [
            (LEATHER, 298, 299, 300, 301),    // Leather
            (IRON_INGOT, 306, 307, 308, 309), // Iron
            (GOLD_INGOT, 314, 315, 316, 317), // Gold
            (DIAMOND, 310, 311, 312, 313),    // Diamond
        ];
        for (mat, helmet, chestplate, leggings, boots) in armor_tiers {
            self.single_material(&["###", "# #"], mat, ItemStack::new(helmet, 1, 0));
            self.single_material(&["# #", "###", "###"], mat, ItemStack::new(chestplate, 1, 0));
            self.single_material(&["###", "# #", "# #"], mat, ItemStack::new(leggings, 1, 0));
            self.single_material(&["# #", "# #"], mat, ItemStack::new(boots, 1, 0));
        }
    }

    fn equipment_food_and_stations(&mut self) {
        // Combat, Utility, Food, Paper/Books & Crafting Stations
        // Bow
        self.push_shaped(
            &[" #X", "# X", " #X"],
            &[('#', STICK), ('X', STRING)],
            ItemStack::new(261, 1, 0),
        );
        // Arrows (4)
        self.push_shaped(
            &["X", "#", "Y"],
            &[('X', FLINT), ('#', STICK), ('Y', FEATHER)],
            ItemStack::new(262, 4, 0),
        );
        // Fishing Rod & Carrot on a Stick
        self.push_shaped(
            &["  #", " #X", "# X"],
            &[('#', STICK), ('X', STRING)],
            ItemStack::new(346, 1, 0),
        );
        self.push_shaped(
            &["# ", " X"],
            &[('#', FISHING_ROD), ('X', CARROT)],
            ItemStack::new(398, 1, 0),
        );
        // Flint & Steel (shapeless)
        self.push_shapeless(&[IRON_INGOT, FLINT], ItemStack::new(259, 1, 0));
        // Shears
        self.single_material(&[" #", "# "], IRON_INGOT, ItemStack::new(359, 1, 0));
        // Bucket
        self.single_material(&["# #", " # "], IRON_INGOT, ItemStack::new(325, 1, 0));
        // Compass & Clock & Empty Map
        self.push_shaped(
            &[" # ", "#X#", " # "],
            &[('#', IRON_INGOT), ('X', REDSTONE)],
            ItemStack::new(345, 1, 0),
        );
        self.push_shaped(
            &[" # ", "#X#", " # "],
            &[('#', GOLD_INGOT), ('X', REDSTONE)],
            ItemStack::new(347, 1, 0),
        );
        self.surround(PAPER, COMPASS, ItemStack::new(395, 1, 0));
        // Golden Apple (regular dmg 0, Enchanted/Notch apple dmg 1)
        self.surround(GOLD_INGOT, APPLE, ItemStack::new(322, 1, 0));
        self.push_shaped(
            &["###", "#X#", "###"],
            &[('#', Ingredient::any(41)), ('X', APPLE)],
            ItemStack::new(322, 1, 1),
        );
        // Golden Carrot & Glistering Melon
        self.surround(GOLD_NUGGET, CARROT, ItemStack::new(396, 1, 0));
        self.surround(GOLD_NUGGET, MELON, ItemStack::new(382, 1, 0));
        // Bread
        self.single_material(&["###"], WHEAT, ItemStack::new(297, 1, 0));
        // Cake
        self.push_shaped(
            &["AAA", "BEB", "CCC"],
            &[('A', MILK_BUCKET), ('B', SUGAR), ('E', EGG), ('C', WHEAT)],
            ItemStack::new(354, 1, 0),
        );
        // Cookie (8)
        self.push_shaped(
            &["#X#"],
            &[('#', WHEAT), ('X', COCOA_BEANS)],
            ItemStack::new(357, 8, 0),
        );
        // Mushroom Stew (shapeless)
        self.push_shapeless(
            &[Ingredient::exact(39, 0), Ingredient::exact(40, 0), BOWL],
            ItemStack::new(282, 1, 0),
        );
        // Rabbit Stew (brown or red mushroom)
        self.push_shaped(
            &[" R ", "CPM", " B "],
            &[
                ('R', COOKED_RABBIT),
                ('C', CARROT),
                ('P', BAKED_POTATO),
                ('M', Ingredient::any(39)),
                ('B', BOWL),
            ],
            ItemStack::new(413, 1, 0),
        );
        self.push_shaped(
            &[" R ", "CPD", " B "],
            &[
                ('R', COOKED_RABBIT),
                ('C', CARROT),
                ('P', BAKED_POTATO),
                ('D', Ingredient::any(40)),
                ('B', BOWL),
            ],
            ItemStack::new(413, 1, 0),
        );
        // Sugar, Pumpkin Pie, Melon/Pumpkin Seeds, Fermented Spider Eye, Blaze Powder, Magma Cream, Eye of Ender
        self.single_material(&["#"], REEDS, ItemStack::new(353, 1, 0));
        self.push_shapeless(
            &[Ingredient::exact(86, 0), SUGAR, EGG],
            ItemStack::new(400, 1, 0),
        );
        self.single_material(&["#"], MELON, ItemStack::new(362, 1, 0));
        self.single_material(&["#"], PUMPKIN, ItemStack::new(361, 4, 0));
        self.push_shapeless(
            &[SPIDER_EYE, Ingredient::exact(39, 0), SUGAR],
            ItemStack::new(376, 1, 0),
        );
        self.push_shapeless(&[BLAZE_ROD], ItemStack::new(377, 2, 0));
        self.push_shapeless(&[BLAZE_POWDER, SLIME_BALL], ItemStack::new(378, 1, 0));
        self.push_shapeless(&[ENDER_PEARL, BLAZE_POWDER], ItemStack::new(381, 1, 0));
        // Fire Charge (3) with coal or charcoal
        self.push_shapeless(
            &[GUNPOWDER, BLAZE_POWDER, COAL],
            ItemStack::new(385, 3, 0),
        );
        self.push_shapeless(
            &[GUNPOWDER, BLAZE_POWDER, CHARCOAL],
            ItemStack::new(385, 3, 0),
        );
        // Bone Meal (3) from Bone
        self.push_shapeless(&[BONE], ItemStack::new(351, 3, 15));

        // Paper (3), Book (1, shapeless), Book and Quill (1, shapeless)
        self.single_material(&["###"], REEDS, ItemStack::new(339, 3, 0));
        self.push_shapeless(&[PAPER, PAPER, PAPER, LEATHER], ItemStack::new(340, 1, 0));
        self.push_shapeless(&[BOOK, INK_SAC, FEATHER], ItemStack::new(386, 1, 0));

        // Enchanting Table
        self.push_shaped(
            &[" B ", "D#D", "###"],
            &[('B', BOOK), ('D', DIAMOND), ('#', OBSIDIAN)],
            ItemStack::new(116, 1, 0),
        );
        // Anvil
        self.push_shaped(
            &["III", " i ", "iii"],
            &[('I', Ingredient::any(42)), ('i', IRON_INGOT)],
            ItemStack::new(145, 1, 0),
        );
        // Brewing Stand (item 379)
        self.push_shaped(
            &[" B ", "###"],
            &[('B', BLAZE_ROD), ('#', COBBLE)],
            ItemStack::new(379, 1, 0),
        );
        // Beacon
        self.push_shaped(
            &["GGG", "GSG", "OOO"],
            &[('G', GLASS), ('S', NETHER_STAR), ('O', OBSIDIAN)],
            ItemStack::new(138, 1, 0),
        );
    }

    fn storage_blocks(&mut self) {
        // Storage Block Compression & Decompression (RecipesIngots & CraftingManager)
        // 3×3 <-> 9 items (reversible)
        let reversible_blocks = [
            (173, COAL, ItemStack::new(263, 9, 0)),       // Coal Block <-> 9 Coal (not charcoal!)
            (42, IRON_INGOT, ItemStack::new(265, 9, 0)),  // Iron Block <-> 9 Iron Ingots
            (41, GOLD_INGOT, ItemStack::new(266, 9, 0)),  // Gold Block <-> 9 Gold Ingots
            (57, DIAMOND, ItemStack::new(264, 9, 0)),     // Diamond Block <-> 9 Diamonds
            (133, EMERALD, ItemStack::new(388, 9, 0)),    // Emerald Block <-> 9 Emeralds
            (152, REDSTONE, ItemStack::new(331, 9, 0)),   // Redstone Block <-> 9 Redstone
            (22, LAPIS, ItemStack::new(351, 9, 4)),       // Lapis Block <-> 9 Lapis Lazuli
            (170, WHEAT, ItemStack::new(296, 9, 0)),      // Hay Bale <-> 9 Wheat
            (165, SLIME_BALL, ItemStack::new(341, 9, 0)), // Slime Block <-> 9 Slimeballs
        ];
        for (block_id, item_ing, unpacked_stack) in reversible_blocks {
            // Compress 3×3 -> 1 block
            self.single_material(&["###", "###", "###"], item_ing, ItemStack::new(block_id, 1, 0));
            // Decompress 1 block -> 9 items
            self.push_shaped(&["#"], &[('#', Ingredient::any(block_id))], unpacked_stack);
        }
        // Gold Nuggets <-> Gold Ingot (reversible)
        self.single_material(&["###", "###", "###"], GOLD_NUGGET, ItemStack::new(266, 1, 0));
        self.single_material(&["#"], GOLD_INGOT, ItemStack::new(371, 9, 0));

        // 2×2 compression blocks (vanilla 1.8.9 one-way)
        self.single_material(&["##", "##"], GLOWSTONE_DUST, ItemStack::new(89, 1, 0));
        self.single_material(&["##", "##"], SNOWBALL, ItemStack::new(80, 1, 0));
        self.single_material(&["###"], SNOW_BLOCK, ItemStack::new(78, 6, 0));
        self.single_material(&["##", "##"], CLAY_BALL, ItemStack::new(82, 1, 0));
        self.single_material(&["##", "##"], BRICK_ITEM, ItemStack::new(45, 1, 0));
        self.single_material(&["##", "##"], QUARTZ, ItemStack::new(155, 1, 0));
        self.single_material(&["##", "##"], NETHER_BRICK_ITEM, ItemStack::new(112, 1, 0));
        self.single_material(&["##", "##"], STRING, ItemStack::new(35, 1, 0));
        self.single_material(&["###", "###", "###"], MELON, ItemStack::new(103, 1, 0));
        self.single_material(&["##", "##"], RABBIT_HIDE, ItemStack::new(334, 1, 0));
    }

    fn decorative_blocks(&mut self) {
        // Additional Core Vanilla 1.8.9 Blocks, Redstone & Mechanisms
        // Sandstone, Red Sandstone, Stone Bricks, Quartz Pillar/Chiseled, Diorite/Granite/Andesite
        self.single_material(&["##", "##"], Ingredient::exact(12, 0), ItemStack::new(24, 1, 0));
        self.single_material(&["##", "##"], Ingredient::exact(12, 1), ItemStack::new(179, 1, 0));
        self.single_material(&["##", "##"], Ingredient::exact(24, 0), ItemStack::new(24, 4, 2));
        self.single_material(&["##", "##"], Ingredient::exact(179, 0), ItemStack::new(179, 4, 2));
        // Chiseled Sandstone, Chiseled Red Sandstone, Chiseled Quartz, Chiseled Stone Brick
        // (RecipesCrafting.java lines 41-76)
        self.single_material(&["#", "#"], Ingredient::exact(44, 1), ItemStack::new(24, 1, 1));
        self.single_material(&["#", "#"], Ingredient::exact(182, 0), ItemStack::new(179, 1, 1));
        self.single_material(&["#", "#"], Ingredient::exact(44, 7), ItemStack::new(155, 1, 1));
        self.single_material(&["##", "##"], STONE, ItemStack::new(98, 4, 0));
        self.single_material(&["#", "#"], Ingredient::exact(44, 5), ItemStack::new(98, 1, 3));
        self.single_material(&["#", "#"], Ingredient::exact(155, 0), ItemStack::new(155, 2, 2));
        self.push_shapeless(
            &[Ingredient::exact(98, 0), Ingredient::exact(106, 0)],
            ItemStack::new(98, 1, 1),
        );
        self.push_shapeless(
            &[Ingredient::exact(4, 0), Ingredient::exact(106, 0)],
            ItemStack::new(48, 1, 0),
        );
        self.push_shaped(
            &["CQ", "QC"],
            &[('C', COBBLE), ('Q', QUARTZ)],
            ItemStack::new(1, 2, 3), // Diorite
        );
        self.push_shapeless(&[Ingredient::exact(1, 3), QUARTZ], ItemStack::new(1, 1, 1)); // Granite
        self.push_shapeless(
            &[Ingredient::exact(1, 3), Ingredient::exact(4, 0)],
            ItemStack::new(1, 2, 5), // Andesite
        );
        self.single_material(&["##", "##"], Ingredient::exact(1, 1), ItemStack::new(1, 4, 2));
        self.single_material(&["##", "##"], Ingredient::exact(1, 3), ItemStack::new(1, 4, 4));
        self.single_material(&["##", "##"], Ingredient::exact(1, 5), ItemStack::new(1, 4, 6));
        self.push_shaped(
            &["DG", "GD"],
            &[('D', Ingredient::exact(3, 0)), ('G', Ingredient::any(13))],
            ItemStack::new(3, 4, 1), // Coarse Dirt
        );
        // Prismarine & Sea Lantern
        self.single_material(&["##", "##"], PRISMARINE_SHARD, ItemStack::new(168, 1, 0));
        self.single_material(&["###", "###", "###"], PRISMARINE_SHARD, ItemStack::new(168, 1, 1));
        self.push_shaped(
            &["SSS", "SIS", "SSS"],
            &[('S', PRISMARINE_SHARD), ('I', INK_SAC)],
            ItemStack::new(168, 1, 2),
        );
        self.push_shaped(
            &["SCS", "CCC", "SCS"],
            &[('S', PRISMARINE_SHARD), ('C', PRISMARINE_CRYSTALS)],
            ItemStack::new(169, 1, 0),
        );

        // Glass Bottle, Cauldron, Flower Pot, Painting, Item Frame, Lead, Jukebox, Note Block, Jack o'Lantern
        self.single_material(&["# #", " # "], GLASS, ItemStack::new(374, 3, 0));
        self.single_material(&["# #", "# #", "###"], IRON_INGOT, ItemStack::new(380, 1, 0));
        self.single_material(&["# #", " # "], BRICK_ITEM, ItemStack::new(390, 1, 0));
        self.surround(STICK, WOOL_ANY, ItemStack::new(321, 1, 0));
        self.surround(STICK, LEATHER, ItemStack::new(389, 1, 0));
        self.push_shaped(
            &["~~ ", "~O ", "  ~"],
            &[('~', STRING), ('O', SLIME_BALL)],
            ItemStack::new(420, 2, 0),
        );
        self.surround(PLANKS_ANY, DIAMOND, ItemStack::new(84, 1, 0));
        self.surround(PLANKS_ANY, REDSTONE, ItemStack::new(25, 1, 0));
        self.push_shaped(
            &["A", "B"],
            &[('A', PUMPKIN), ('B', TORCH)],
            ItemStack::new(91, 1, 0),
        );
        self.push_shaped(
            &["///", " / ", "/_/"],
            &[('/', STICK), ('_', Ingredient::exact(44, 0))],
            ItemStack::new(416, 1, 0), // Armor Stand
        );
    }

    fn redstone_and_transport(&mut self) {
        // Redstone, Rails & Minecarts
        self.push_shaped(&["X", "#"], &[('X', REDSTONE), ('#', STICK)], ItemStack::new(76, 1, 0));
        self.push_shaped(&["X", "#"], &[('X', STICK), ('#', COBBLE)], ItemStack::new(69, 1, 0));
        self.push_shaped(
            &["I", "S", "#"],
            &[('I', IRON_INGOT), ('S', STICK), ('#', PLANKS_ANY)],
            ItemStack::new(131, 2, 0),
        );
        self.push_shaped(
            &["#X#", "III"],
            &[('#', REDSTONE_TORCH), ('X', REDSTONE), ('I', STONE)],
            ItemStack::new(356, 1, 0),
        );
        self.push_shaped(
            &[" # ", "#X#", "III"],
            &[('#', REDSTONE_TORCH), ('X', QUARTZ), ('I', STONE)],
            ItemStack::new(404, 1, 0),
        );
        self.single_material(&["#"], STONE, ItemStack::new(77, 1, 0));
        self.single_material(&["#"], PLANKS_ANY, ItemStack::new(143, 1, 0));
        self.single_material(&["##"], STONE, ItemStack::new(70, 1, 0));
        self.single_material(&["##"], PLANKS_ANY, ItemStack::new(72, 1, 0));
        self.single_material(&["##"], IRON_INGOT, ItemStack::new(148, 1, 0));
        self.single_material(&["##"], GOLD_INGOT, ItemStack::new(147, 1, 0));
        self.push_shaped(
            &["###", "#X#", "#R#"],
            &[('#', COBBLE), ('X', BOW), ('R', REDSTONE)],
            ItemStack::new(23, 1, 0), // Dispenser
        );
        self.push_shaped(
            &["###", "# #", "#R#"],
            &[('#', COBBLE), ('R', REDSTONE)],
            ItemStack::new(158, 1, 0), // Dropper
        );
        self.push_shaped(
            &["TTT", "#X#", "#R#"],
            &[('T', PLANKS_ANY), ('#', COBBLE), ('X', IRON_INGOT), ('R', REDSTONE)],
            ItemStack::new(33, 1, 0), // Piston
        );
        self.push_shaped(
            &["S", "P"],
            &[('S', SLIME_BALL), ('P', Ingredient::any(33))],
            ItemStack::new(29, 1, 0), // Sticky Piston
        );
        self.push_shaped(
            &[" R ", "RGR", " R "],
            &[('R', REDSTONE), ('G', GLOWSTONE)],
            ItemStack::new(123, 1, 0), // Redstone Lamp
        );
        self.push_shaped(
            &["GGG", "QQQ", "WWW"],
            &[('G', GLASS), ('Q', QUARTZ), ('W', WOODEN_SLAB_ANY)],
            ItemStack::new(151, 1, 0), // Daylight Detector
        );
        self.push_shaped(
            &["I I", "ICI", " I "],
            &[('I', IRON_INGOT), ('C', CHEST)],
            ItemStack::new(154, 1, 0), // Hopper
        );
        self.push_shaped(
            &["X X", "X#X", "X X"],
            &[('X', IRON_INGOT), ('#', STICK)],
            ItemStack::new(66, 16, 0), // Rail
        );
        self.push_shaped(
            &["X X", "X#X", "XRX"],
            &[('X', GOLD_INGOT), ('#', STICK), ('R', REDSTONE)],
            ItemStack::new(27, 6, 0), // Powered Rail
        );
        self.push_shaped(
            &["XSX", "X#X", "XSX"],
            &[('X', IRON_INGOT), ('S', STICK), ('#', REDSTONE_TORCH)],
            ItemStack::new(157, 6, 0), // Activator Rail
        );
        self.push_shaped(
            &["X X", "X#X", "XRX"],
            &[('X', IRON_INGOT), ('#', Ingredient::any(70)), ('R', REDSTONE)],
            ItemStack::new(28, 6, 0), // Detector Rail
        );
        self.push_shaped(
            &["# #", "###"],
            &[('#', IRON_INGOT)],
            ItemStack::new(328, 1, 0), // Minecart
        );
        self.push_shaped(
            &["A", "B"],
            &[('A', CHEST), ('B', MINECART)],
            ItemStack::new(342, 1, 0),
        );
        self.push_shaped(
            &["A", "B"],
            &[('A', FURNACE), ('B', MINECART)],
            ItemStack::new(343, 1, 0),
        );
        self.push_shaped(
            &["A", "B"],
            &[('A', Ingredient::any(46)), ('B', MINECART)],
            ItemStack::new(407, 1, 0),
        );
        self.push_shaped(
            &["A", "B"],
            &[('A', Ingredient::any(154)), ('B', MINECART)],
            ItemStack::new(408, 1, 0),
        );
    }

    fn colors_and_banners(&mut self) {
        // Dyes, Dyed Wool, Stained Clay, Stained Glass & Panes, Carpets (RecipesDyes.java)
        //    and Base Banners (RecipesBanners.java)
        let hardened_clay = Ingredient::exact(172, 0);
        let glass_exact = Ingredient::exact(20, 0);
        let white_wool = Ingredient::exact(35, 0);
        for color_idx in 0..16i16 {
            let inv = 15 - color_idx;
            let dye_for_wool = Ingredient::exact(351, inv);
            let dye_exact = Ingredient::exact(351, color_idx);

            // Dyed Wool (1): white wool (35:0) + dye (351:(15 - meta)) -> wool (35:meta)
            self.push_shapeless(&[dye_for_wool, white_wool], ItemStack::new(35, 1, color_idx));

            // Stained Hardened Clay (8): 8 hardened_clay (172:0) + 1 dye (351:c) -> 159:(15 - c)
            self.surround(hardened_clay, dye_exact, ItemStack::new(159, 8, inv));

            // Stained Glass (8): 8 glass (20:0) + 1 dye (351:c) -> 95:(15 - c)
            self.surround(glass_exact, dye_exact, ItemStack::new(95, 8, inv));

            // Stained Glass Pane (16): 6 stained_glass (95:meta) -> 160:meta
            self.single_material(&["###", "###"], Ingredient::exact(95, color_idx), ItemStack::new(160, 16, color_idx));

            // Carpet (3): 2 wool (35:meta) -> 171:meta
            self.single_material(&["##"], Ingredient::exact(35, color_idx), ItemStack::new(171, 3, color_idx));

            // Base Banner (1): 6 wool (35:meta) + 1 stick -> banner (425:(15 - meta))
            // (RecipesBanners.java lines 15-19)
            self.push_shaped(
                &["###", "###", " | "],
                &[('#', Ingredient::exact(35, color_idx)), ('|', STICK)],
                ItemStack::new(425, 1, inv),
            );
        }

        // Flowers -> Dyes (RecipesDyes.java lines 33-39, 105-144)
        // yellow_flower (37): 0=Dandelion
        self.push_shapeless(&[Ingredient::exact(37, 0)], ItemStack::new(351, 1, 11));
        // red_flower (38): 0=Poppy, 1=Blue Orchid, 2=Allium, 3=Azure Bluet, 4..=7=Tulips, 8=Oxeye Daisy
        let red_flower_dyes: [(i16, i16); 9] = [
            (0, 1),  // Poppy -> Red
            (1, 12), // Blue Orchid -> Light Blue
            (2, 13), // Allium -> Magenta
            (3, 7),  // Azure Bluet (Houstonia) -> Light Gray
            (4, 1),  // Red Tulip -> Red
            (5, 14), // Orange Tulip -> Orange
            (6, 7),  // White Tulip -> Light Gray
            (7, 9),  // Pink Tulip -> Pink
            (8, 7),  // Oxeye Daisy -> Light Gray
        ];
        for (flower_meta, dye_dmg) in red_flower_dyes {
            self.push_shapeless(
                &[Ingredient::exact(38, flower_meta)],
                ItemStack::new(351, 1, dye_dmg),
            );
        }
        // double_plant (175): 0=Sunflower, 1=Lilac (Syringa), 4=Rose Bush, 5=Peony (Paeonia) -> 2 dye
        let double_plant_dyes: [(i16, i16); 4] = [
            (0, 11), // Sunflower -> 2 Yellow
            (1, 13), // Lilac -> 2 Magenta
            (4, 1),  // Rose Bush -> 2 Red
            (5, 9),  // Peony -> 2 Pink
        ];
        for (plant_meta, dye_dmg) in double_plant_dyes {
            self.push_shapeless(
                &[Ingredient::exact(175, plant_meta)],
                ItemStack::new(351, 2, dye_dmg),
            );
        }

        // Dye Mixing (RecipesDyes.java lines 41-104)
        let dye_red = Ingredient::exact(351, 1);
        let dye_green = Ingredient::exact(351, 2);
        let dye_blue = Ingredient::exact(351, 4);
        let dye_purple = Ingredient::exact(351, 5);
        let dye_gray = Ingredient::exact(351, 8);
        let dye_pink = Ingredient::exact(351, 9);
        let dye_yellow = Ingredient::exact(351, 11);
        let dye_white = Ingredient::exact(351, 15);
        self.push_shapeless(&[dye_red, dye_white], ItemStack::new(351, 2, 9)); // Pink
        self.push_shapeless(&[dye_red, dye_yellow], ItemStack::new(351, 2, 14)); // Orange
        self.push_shapeless(&[dye_green, dye_white], ItemStack::new(351, 2, 10)); // Lime
        self.push_shapeless(&[INK_SAC, dye_white], ItemStack::new(351, 2, 8)); // Gray
        self.push_shapeless(&[dye_gray, dye_white], ItemStack::new(351, 2, 7)); // Light Gray
        self.push_shapeless(&[INK_SAC, dye_white, dye_white], ItemStack::new(351, 3, 7)); // Light Gray (3)
        self.push_shapeless(&[dye_blue, dye_white], ItemStack::new(351, 2, 12)); // Light Blue
        self.push_shapeless(&[dye_blue, dye_green], ItemStack::new(351, 2, 6)); // Cyan
        self.push_shapeless(&[dye_blue, dye_red], ItemStack::new(351, 2, 5)); // Purple
        self.push_shapeless(&[dye_purple, dye_pink], ItemStack::new(351, 2, 13)); // Magenta (2)
        self.push_shapeless(&[dye_blue, dye_red, dye_pink], ItemStack::new(351, 3, 13)); // Magenta (3)
        self.push_shapeless(
            &[dye_blue, dye_red, dye_red, dye_white],
            ItemStack::new(351, 4, 13),
        ); // Magenta (4)
    }
}
