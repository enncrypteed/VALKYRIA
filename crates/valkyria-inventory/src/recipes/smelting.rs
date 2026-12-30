//! Furnace outputs, XP and fuel duration.
use super::*;

/// Return the vanilla 1.8.9 furnace smelting output for `input`, matching
/// `net.minecraft.item.crafting.FurnaceRecipes.getSmeltingResult(ItemStack)` verbatim.
///
/// Returns `None` if `input` is empty or cannot be smelted.
pub fn smelting_result(input: &ItemStack) -> Option<ItemStack> {
    if input.is_empty() {
        return None;
    }

    match (input.item_id, input.damage) {
        // Ores -> ingots / gems / dust
        (15, _) => Some(ItemStack::new(265, 1, 0)),  // iron_ore -> iron_ingot
        (14, _) => Some(ItemStack::new(266, 1, 0)),  // gold_ore -> gold_ingot
        (56, _) => Some(ItemStack::new(264, 1, 0)),  // diamond_ore -> diamond
        (129, _) => Some(ItemStack::new(388, 1, 0)), // emerald_ore -> emerald
        (16, _) => Some(ItemStack::new(263, 1, 0)),  // coal_ore -> coal
        (73, _) => Some(ItemStack::new(331, 1, 0)),  // redstone_ore -> redstone
        (21, _) => Some(ItemStack::new(351, 1, 4)),  // lapis_ore -> lapis lazuli (dye dmg 4)
        (153, _) => Some(ItemStack::new(406, 1, 0)), // quartz_ore -> quartz

        // Blocks & raw materials
        (4, _) => Some(ItemStack::new(1, 1, 0)),     // cobblestone -> stone
        (12, _) => Some(ItemStack::new(20, 1, 0)),   // sand / red_sand -> glass
        (98, 0) => Some(ItemStack::new(98, 1, 2)),   // stonebrick (default) -> cracked stonebrick
        (337, _) => Some(ItemStack::new(336, 1, 0)), // clay_ball -> brick
        (82, _) => Some(ItemStack::new(172, 1, 0)),  // clay block -> hardened_clay
        (81, _) => Some(ItemStack::new(351, 1, 2)),  // cactus -> cactus green dye (dmg 2)
        (17, _) => Some(ItemStack::new(263, 1, 1)),  // log (oak/spruce/birch/jungle) -> charcoal
        (162, _) => Some(ItemStack::new(263, 1, 1)), // log2 (acacia/dark_oak) -> charcoal
        (87, _) => Some(ItemStack::new(405, 1, 0)),  // netherrack -> netherbrick item
        (19, 1) => Some(ItemStack::new(19, 1, 0)),   // wet sponge (19:1) -> dry sponge (19:0)

        // Raw meats, fish & potato -> cooked food
        (319, _) => Some(ItemStack::new(320, 1, 0)), // porkchop -> cooked_porkchop
        (363, _) => Some(ItemStack::new(364, 1, 0)), // beef -> cooked_beef
        (365, _) => Some(ItemStack::new(366, 1, 0)), // chicken -> cooked_chicken
        (411, _) => Some(ItemStack::new(412, 1, 0)), // rabbit -> cooked_rabbit
        (423, _) => Some(ItemStack::new(424, 1, 0)), // mutton -> cooked_mutton
        (392, _) => Some(ItemStack::new(393, 1, 0)), // potato -> baked_potato
        // Only Cod (0) and Salmon (1) can cook; Clownfish (2) and Pufferfish (3) cannot.
        (349, 0) => Some(ItemStack::new(350, 1, 0)), // raw cod -> cooked cod
        (349, 1) => Some(ItemStack::new(350, 1, 1)), // raw salmon -> cooked salmon

        _ => None,
    }
}

/// Return the vanilla 1.8.9 furnace smelting experience reward per output item,
/// matching `FurnaceRecipes.getSmeltingExperience(ItemStack)`.
pub fn smelting_experience(output: &ItemStack) -> f32 {
    if output.is_empty() {
        return 0.0;
    }

    match (output.item_id, output.damage) {
        (266, 0) | (264, 0) | (388, 0) => 1.0, // gold_ingot, diamond, emerald
        (265, 0) | (331, 0) => 0.7,            // iron_ingot, redstone
        (320, 0) | (364, 0) | (366, 0) | (412, 0) | (424, 0) | (393, 0) | (172, 0)
        | (350, 0) | (350, 1) => 0.35,         // cooked foods & hardened_clay
        (336, 0) => 0.3,                       // brick
        (351, 2) | (351, 4) | (406, 0) => 0.2, // green dye, lapis, quartz
        (263, 1) | (19, 0) => 0.15,            // charcoal, dry sponge
        (20, 0) | (1, 0) | (98, 2) | (405, 0) | (263, 0) => 0.1, // glass, stone, cracked brick, netherbrick, coal
        _ => 0.0,
    }
}

/// Return the vanilla 1.8.9 furnace fuel burn time in ticks for `item_id`, matching
/// `net.minecraft.tileentity.TileEntityFurnace.getItemBurnTime(ItemStack)` verbatim.
///
/// Returns `0` if `item_id` is not a furnace fuel.
#[inline]
pub const fn furnace_fuel_burn_time(item_id: i16) -> u16 {
    match item_id {
        // Blocks.wooden_slab (126) -> 150 ticks
        126 => 150,
        // Material.wood ItemBlocks -> 300 ticks:
        // planks (5), log (17), noteblock (25), bookshelf (47), oak_stairs (53), chest (54),
        // crafting_table (58), wooden_pressure_plate (72), jukebox (84), oak_fence (85),
        // trapdoor (96), brown/red_mushroom_block (99, 100), oak_fence_gate (107),
        // spruce/birch/jungle_stairs (134..=136), trapped_chest (146), daylight_detector (151),
        // log2 (162), acacia/dark_oak_stairs (163, 164), spruce..acacia fence gates & fences (183..=192),
        // banner (425, ItemBanner extends ItemBlock(Blocks.standing_banner) which is Material.wood)
        5 | 17 | 25 | 47 | 53 | 54 | 58 | 72 | 84 | 85 | 96 | 99 | 100 | 107 | 134..=136 | 146
        | 151 | 162 | 163 | 164 | 183..=192 | 425 => 300,
        // Blocks.coal_block (173) -> 16000 ticks
        173 => 16000,
        // Wooden tools / sword / hoe -> 200 ticks
        268 | 269 | 270 | 271 | 290 => 200,
        // Items.stick (280), Blocks.sapling (6) -> 100 ticks
        280 | 6 => 100,
        // Items.coal (263, both coal and charcoal) -> 1600 ticks
        263 => 1600,
        // Items.lava_bucket (327) -> 20000 ticks
        327 => 20000,
        // Items.blaze_rod (369) -> 2400 ticks
        369 => 2400,
        _ => 0,
    }
}

/// Return `true` if `stack` is a valid vanilla 1.8.9 furnace fuel (`TileEntityFurnace.isItemFuel`).
#[inline]
pub const fn is_furnace_fuel(stack: &ItemStack) -> bool {
    !stack.is_empty() && furnace_fuel_burn_time(stack.item_id) > 0
}
