//! Recipes whose output depends on the input's durability, color or NBT.
use super::*;

/// Vanilla 1.8.9 item IDs used by special dynamic crafting recipes.
pub const ITEM_ID_DIAMOND: i16 = 264;
pub const ITEM_ID_FEATHER: i16 = 288;
pub const ITEM_ID_GUNPOWDER: i16 = 289;
pub const ITEM_ID_PAPER: i16 = 339;
pub const ITEM_ID_GLOWSTONE_DUST: i16 = 348;
pub const ITEM_ID_DYE: i16 = 351;
pub const ITEM_ID_FILLED_MAP: i16 = 358;
pub const ITEM_ID_GOLD_NUGGET: i16 = 371;
pub const ITEM_ID_FIRE_CHARGE: i16 = 385;
pub const ITEM_ID_WRITABLE_BOOK: i16 = 386;
pub const ITEM_ID_WRITTEN_BOOK: i16 = 387;
pub const ITEM_ID_EMPTY_MAP: i16 = 395;
pub const ITEM_ID_SKULL: i16 = 397;
pub const ITEM_ID_FIREWORKS: i16 = 401;
pub const ITEM_ID_FIREWORK_CHARGE: i16 = 402;
pub const ITEM_ID_BANNER: i16 = 425;

/// `EntitySheep.DYE_TO_RGB` normalized RGB table indexed by dye damage (`0..=15`),
/// used by `RecipesArmorDyes.getCraftingResult`.
pub const SHEEP_DYE_RGB_189: [[f32; 3]; 16] = [
    [0.1, 0.1, 0.1],    // 0: Black
    [0.6, 0.2, 0.2],    // 1: Red
    [0.4, 0.5, 0.2],    // 2: Green
    [0.4, 0.3, 0.2],    // 3: Brown
    [0.2, 0.3, 0.7],    // 4: Blue
    [0.5, 0.25, 0.7],   // 5: Purple
    [0.3, 0.5, 0.6],    // 6: Cyan
    [0.6, 0.6, 0.6],    // 7: Light Gray (Silver)
    [0.3, 0.3, 0.3],    // 8: Gray
    [0.95, 0.5, 0.65],  // 9: Pink
    [0.5, 0.8, 0.1],    // 10: Lime
    [0.9, 0.9, 0.2],    // 11: Yellow
    [0.4, 0.6, 0.85],   // 12: Light Blue
    [0.7, 0.3, 0.85],   // 13: Magenta
    [0.85, 0.5, 0.2],   // 14: Orange
    [1.0, 1.0, 1.0],    // 15: White
];

/// `ItemDye.dyeColors` packed RGB table indexed by dye metadata (`0..=15`).
pub const DYE_COLORS_189: [i32; 16] = [
    1_973_019,  // 0: Black (Ink Sac)
    11_743_532, // 1: Red (Rose Red)
    3_887_386,  // 2: Green (Cactus Green)
    5_320_730,  // 3: Brown (Cocoa Beans)
    2_437_522,  // 4: Blue (Lapis Lazuli)
    8_073_150,  // 5: Purple
    2_651_799,  // 6: Cyan
    11_250_603, // 7: Light Gray
    4_408_131,  // 8: Gray
    14_188_952, // 9: Pink
    4_312_372,  // 10: Lime
    14_602_026, // 11: Yellow (Dandelion)
    6_719_955,  // 12: Light Blue
    12_801_229, // 13: Magenta
    15_435_844, // 14: Orange
    15_790_320, // 15: White (Bone Meal)
];

/// Return the exact vanilla 1.8.9 maximum durability (`Item.getMaxDamage()`) for damageable items
/// (`Item.isDamageable() == true`), or `None` if `item_id` is not damageable.
///
/// Verified directly against `Item.ToolMaterial`, `ItemArmor.ArmorMaterial`, `ItemBow`,
/// `ItemFlintAndSteel`, `ItemFishingRod`, `ItemShears`, and `ItemCarrotOnAStick`.
#[inline]
pub const fn item_max_durability(item_id: i16) -> Option<i16> {
    match item_id {
        // Wood tools, sword, hoe (`ToolMaterial.WOOD`: 59)
        268 | 269 | 270 | 271 | 290 => Some(59),
        // Stone tools, sword, hoe (`ToolMaterial.STONE`: 131)
        272 | 273 | 274 | 275 | 291 => Some(131),
        // Iron tools, sword, hoe (`ToolMaterial.IRON`: 250)
        256 | 257 | 258 | 267 | 292 => Some(250),
        // Diamond tools, sword, hoe (`ToolMaterial.EMERALD`: 1561)
        276 | 277 | 278 | 279 | 293 => Some(1561),
        // Gold tools, sword, hoe (`ToolMaterial.GOLD`: 32)
        283 | 284 | 285 | 286 | 294 => Some(32),

        // Utility & ranged tools
        259 => Some(64),  // flint_and_steel
        261 => Some(384), // bow
        346 => Some(64),  // fishing_rod
        359 => Some(238), // shears
        398 => Some(25),  // carrot_on_a_stick

        // Leather armor (`maxDamageArray = [11, 16, 15, 13]` * 5)
        298 => Some(55), // leather_helmet
        299 => Some(80), // leather_chestplate
        300 => Some(75), // leather_leggings
        301 => Some(65), // leather_boots

        // Chainmail armor (`[11, 16, 15, 13]` * 15)
        302 => Some(165), // chainmail_helmet
        303 => Some(240), // chainmail_chestplate
        304 => Some(225), // chainmail_leggings
        305 => Some(195), // chainmail_boots

        // Iron armor (`[11, 16, 15, 13]` * 15)
        306 => Some(165), // iron_helmet
        307 => Some(240), // iron_chestplate
        308 => Some(225), // iron_leggings
        309 => Some(195), // iron_boots

        // Diamond armor (`[11, 16, 15, 13]` * 33)
        310 => Some(363), // diamond_helmet
        311 => Some(528), // diamond_chestplate
        312 => Some(495), // diamond_leggings
        313 => Some(429), // diamond_boots

        // Gold armor (`[11, 16, 15, 13]` * 7)
        314 => Some(77),  // golden_helmet
        315 => Some(112), // golden_chestplate
        316 => Some(105), // golden_leggings
        317 => Some(91),  // golden_boots

        _ => None,
    }
}

/// Vanilla 1.8.9 `RecipeRepairItem`: combines two identical damageable items (`stackSize == 1`)
/// into a single repaired item with a `+5%` max-durability bonus, stripping enchantments/NBT.
pub fn match_repair_item(grid: &[Option<ItemStack>]) -> Option<ItemStack> {
    let mut first: Option<&ItemStack> = None;
    let mut second: Option<&ItemStack> = None;

    for slot in grid {
        let Some(stack) = slot_item(slot) else {
            continue;
        };
        if first.is_none() {
            first = Some(stack);
        } else if second.is_none() {
            second = Some(stack);
        } else {
            return None;
        }
    }

    let (a, b) = (first?, second?);
    if a.item_id != b.item_id || a.count != 1 || b.count != 1 {
        return None;
    }

    let max_dur = item_max_durability(a.item_id)? as i32;
    let rem_a = max_dur - a.damage as i32;
    let rem_b = max_dur - b.damage as i32;
    let combined = (rem_a + rem_b + max_dur * 5 / 100).min(max_dur);
    let new_damage = (max_dur - combined).max(0) as i16;

    // `new ItemStack(item, 1, new_damage)` strips enchantments and all NBT, matching vanilla.
    Some(ItemStack::new(a.item_id, 1, new_damage))
}

/// Vanilla 1.8.9 `RecipeBookCloning`: 1 Written Book (`387`, `generation < 2`) + `1..=8`
/// Book and Quill (`386`) -> `k` copies of Written Book (`387`) with `generation + 1`
/// and preserved `title`, `author`, `pages`, and other NBT tags.
pub fn match_book_cloning(grid: &[Option<ItemStack>]) -> Option<ItemStack> {
    let mut written: Option<&ItemStack> = None;
    let mut writable_count: usize = 0;

    for slot in grid {
        let Some(stack) = slot_item(slot) else {
            continue;
        };
        match stack.item_id {
            ITEM_ID_WRITTEN_BOOK => {
                if written.is_some() {
                    return None;
                }
                written = Some(stack);
            }
            ITEM_ID_WRITABLE_BOOK => {
                writable_count += 1;
            }
            _ => return None,
        }
    }

    let src = written?;
    if !(1..=8).contains(&writable_count) {
        return None;
    }

    let src_generation = src
        .nbt
        .as_ref()
        .and_then(|nbt| nbt.get("generation"))
        .and_then(NbtTag::as_i32_lossy)
        .unwrap_or(0);
    if src_generation >= 2 {
        return None;
    }

    let mut out_nbt = src.nbt.clone().unwrap_or_default();
    out_nbt.set_int("generation", src_generation + 1);

    Some(ItemStack::with_nbt(
        ITEM_ID_WRITTEN_BOOK,
        writable_count as u8,
        0,
        out_nbt,
    ))
}

/// Vanilla 1.8.9 `RecipesMapCloning`: 1 Filled Map (`358`) + `1..=8` Empty Map (`395`)
/// -> `k + 1` copies of Filled Map (`358`) with identical `damage` (map ID) and custom name.
pub fn match_map_cloning(grid: &[Option<ItemStack>]) -> Option<ItemStack> {
    let mut filled: Option<&ItemStack> = None;
    let mut empty_count: usize = 0;

    for slot in grid {
        let Some(stack) = slot_item(slot) else {
            continue;
        };
        match stack.item_id {
            ITEM_ID_FILLED_MAP => {
                if filled.is_some() {
                    return None;
                }
                filled = Some(stack);
            }
            ITEM_ID_EMPTY_MAP => {
                empty_count += 1;
            }
            _ => return None,
        }
    }

    let src = filled?;
    if !(1..=8).contains(&empty_count) {
        return None;
    }

    let mut out = ItemStack::new(ITEM_ID_FILLED_MAP, (empty_count + 1) as u8, src.damage);
    if let Some(name) = src.display_name() {
        let mut display = NbtCompound::new();
        display.set_string("Name", name);
        let mut root = NbtCompound::new();
        root.set_compound("display", display);
        out.nbt = Some(root);
    }
    Some(out)
}

/// Vanilla 1.8.9 `RecipesMapExtending`: exact 3×3 grid with 1 Filled Map (`358`) in the center
/// `(1, 1)` surrounded by 8 Paper (`339`) -> 1 Filled Map (`358`) with `map_is_scaling: 1i8`.
pub fn match_map_extending(
    width: usize,
    height: usize,
    grid: &[Option<ItemStack>],
) -> Option<ItemStack> {
    if width != 3 || height != 3 || grid.len() != 9 {
        return None;
    }

    let center = slot_item(&grid[4])?;
    if center.item_id != ITEM_ID_FILLED_MAP {
        return None;
    }

    for (idx, slot) in grid.iter().enumerate() {
        if idx == 4 {
            continue;
        }
        let stack = slot_item(slot)?;
        if stack.item_id != ITEM_ID_PAPER || stack.damage != 0 {
            return None;
        }
    }

    let mut out = center.clone();
    out.count = 1;
    let nbt = out.nbt.get_or_insert_with(NbtCompound::new);
    nbt.set_byte("map_is_scaling", 1);
    Some(out)
}

/// Vanilla 1.8.9 `RecipeFireworks` (`net.minecraft.item.crafting.RecipeFireworks`):
/// - **Firework Rocket (`401`, count 1):** 1 Paper (`339`) + `1..=3` Gunpowder (`289`) + `0+`
///   Firework Stars (`402`). When `star_count > 0`, attaches
///   `Fireworks { Flight: i8, Explosions: List<Compound> }` (`RecipeFireworks.java:61-78`).
/// - **Firework Star (`402`, count 1):** 1 Gunpowder (`289`) + `>= 1` Dye (`351:0..=15`) +
///   optional 1 shape modifier (Fire Charge `385` -> `1`, Gold Nugget `371` -> `2`,
///   Mob Head `397` -> `3`, Feather `288` -> `4`, default `0`) + optional effect modifiers
///   (Diamond `264` -> `Trail: 1i8`, Glowstone Dust `348` -> `Flicker: 1i8`).
/// - **Firework Star Fade (`402`, count 1):** 1 existing Firework Star (`402` with `Explosion` NBT)
///   + `>= 1` Dye (`351:0..=15`) -> copies `Explosion` NBT and sets `FadeColors: IntArray`.
pub fn match_fireworks(grid: &[Option<ItemStack>]) -> Option<ItemStack> {
    let mut paper_count = 0usize;
    let mut gunpowder_count = 0usize;
    let mut dye_count = 0usize;
    let mut star_count = 0usize;
    let mut effect_count = 0usize;
    let mut shape_count = 0usize;

    for slot in grid {
        let Some(stack) = slot_item(slot) else {
            continue;
        };
        match stack.item_id {
            ITEM_ID_GUNPOWDER => gunpowder_count += 1,
            ITEM_ID_FIREWORK_CHARGE => star_count += 1,
            ITEM_ID_DYE => dye_count += 1,
            ITEM_ID_PAPER => paper_count += 1,
            ITEM_ID_GLOWSTONE_DUST | ITEM_ID_DIAMOND => effect_count += 1,
            ITEM_ID_FIRE_CHARGE | ITEM_ID_FEATHER | ITEM_ID_GOLD_NUGGET | ITEM_ID_SKULL => {
                shape_count += 1;
            }
            _ => return None,
        }
    }

    if gunpowder_count > 3 || paper_count > 1 {
        return None;
    }

    // 1. Firework Rocket (401, count 1): 1 Paper + 1..=3 Gunpowder + 0+ Stars
    //    Matches RecipeFireworks.java lines 60-80 verbatim.
    if gunpowder_count >= 1
        && paper_count == 1
        && dye_count == 0
        && effect_count == 0
        && shape_count == 0
    {
        if star_count > 0 {
            let mut explosions = Vec::new();
            for slot in grid {
                if let Some(stack) = slot_item(slot)
                    && stack.item_id == ITEM_ID_FIREWORK_CHARGE
                    && let Some(explosion) = stack
                        .nbt
                        .as_ref()
                        .and_then(|nbt| nbt.get_compound("Explosion"))
                {
                    explosions.push(NbtTag::Compound(explosion.clone()));
                }
            }

            let mut fireworks = NbtCompound::new();
            fireworks.set_list("Explosions", explosions);
            fireworks.set_byte("Flight", gunpowder_count as i8);

            let mut root = NbtCompound::new();
            root.set_compound("Fireworks", fireworks);
            return Some(ItemStack::with_nbt(ITEM_ID_FIREWORKS, 1, 0, root));
        }

        return Some(ItemStack::new(ITEM_ID_FIREWORKS, 1, 0));
    }

    // 2. Firework Star (402): 1 Gunpowder + >=1 Dye + <=1 Shape + optional Trail/Flicker
    if gunpowder_count == 1
        && paper_count == 0
        && star_count == 0
        && dye_count > 0
        && shape_count <= 1
    {
        let mut explosion = NbtCompound::new();
        let mut shape_type: i8 = 0;
        let mut colors = Vec::with_capacity(dye_count);

        for slot in grid {
            let Some(stack) = slot_item(slot) else {
                continue;
            };
            match stack.item_id {
                ITEM_ID_DYE => {
                    colors.push(DYE_COLORS_189[(stack.damage & 15) as usize]);
                }
                ITEM_ID_GLOWSTONE_DUST => {
                    explosion.set_byte("Flicker", 1);
                }
                ITEM_ID_DIAMOND => {
                    explosion.set_byte("Trail", 1);
                }
                ITEM_ID_FIRE_CHARGE => shape_type = 1,
                ITEM_ID_GOLD_NUGGET => shape_type = 2,
                ITEM_ID_SKULL => shape_type = 3,
                ITEM_ID_FEATHER => shape_type = 4,
                _ => {}
            }
        }

        explosion.set_int_array("Colors", colors);
        explosion.set_byte("Type", shape_type);

        let mut root = NbtCompound::new();
        root.set_compound("Explosion", explosion);
        return Some(ItemStack::with_nbt(ITEM_ID_FIREWORK_CHARGE, 1, 0, root));
    }

    // 3. Firework Star Fade (402): 1 existing Firework Star + >=1 Dye (no other modifiers)
    if gunpowder_count == 0
        && paper_count == 0
        && star_count == 1
        && dye_count > 0
        && effect_count == 0
        && shape_count == 0
    {
        let mut fade_colors = Vec::with_capacity(dye_count);
        let mut out_star: Option<ItemStack> = None;

        for slot in grid {
            let Some(stack) = slot_item(slot) else {
                continue;
            };
            match stack.item_id {
                ITEM_ID_DYE => {
                    fade_colors.push(DYE_COLORS_189[(stack.damage & 15) as usize]);
                }
                ITEM_ID_FIREWORK_CHARGE => {
                    let mut copy = stack.clone();
                    copy.count = 1;
                    out_star = Some(copy);
                }
                _ => {}
            }
        }

        let mut star = out_star?;
        let nbt = star.nbt.as_mut()?;
        let Some(NbtTag::Compound(explosion)) = nbt.get_mut("Explosion") else {
            return None;
        };
        explosion.set_int_array("FadeColors", fade_colors);
        return Some(star);
    }

    None
}

/// Return the base color of a Banner item (`TileEntityBanner.getBaseColor`).
fn banner_base_color(stack: &ItemStack) -> i32 {
    if let Some(be) = stack.nbt.as_ref().and_then(|n| n.get_compound("BlockEntityTag"))
        && let Some(base) = be.get("Base").and_then(NbtTag::as_i32_lossy)
    {
        return base;
    }
    i32::from(stack.damage)
}

/// Return the number of pattern layers on a Banner item (`TileEntityBanner.getPatterns`).
pub(super) fn banner_pattern_count(stack: &ItemStack) -> usize {
    stack
        .nbt
        .as_ref()
        .and_then(|n| n.get_compound("BlockEntityTag"))
        .and_then(|be| be.get_list("Patterns"))
        .map_or(0, <[NbtTag]>::len)
}

/// Vanilla 1.8.9 `RecipesArmorDyes`: 1 Leather Armor piece (`298..=301`) + `>= 1` Dye (`351:0..=15`)
/// -> dyed leather armor with `display.color` computed using exact `EntitySheep.getDyeRgb`
/// RGB averaging & brightness scaling (`RecipesArmorDyes.java:43-106`).
pub fn match_armor_dyes(grid: &[Option<ItemStack>]) -> Option<ItemStack> {
    let mut armor: Option<ItemStack> = None;
    let mut rgb = [0i32; 3];
    let mut max_sum = 0i32;
    let mut color_count = 0i32;
    let mut dye_count = 0usize;

    for slot in grid {
        let Some(stack) = slot_item(slot) else {
            continue;
        };
        if matches!(stack.item_id, 298..=301) {
            if armor.is_some() {
                return None;
            }
            let mut copy = stack.clone();
            copy.count = 1;
            // ItemArmor.hasColor / getColor: display.color (TAG_Int)
            if let Some(existing_color) = copy
                .nbt
                .as_ref()
                .and_then(|n| n.get_compound("display"))
                .and_then(|d| d.get_int("color"))
            {
                let r = ((existing_color >> 16) & 0xFF) as f32 / 255.0;
                let g = ((existing_color >> 8) & 0xFF) as f32 / 255.0;
                let b = (existing_color & 0xFF) as f32 / 255.0;
                max_sum = (max_sum as f32 + r.max(g.max(b)) * 255.0) as i32;
                rgb[0] = (rgb[0] as f32 + r * 255.0) as i32;
                rgb[1] = (rgb[1] as f32 + g * 255.0) as i32;
                rgb[2] = (rgb[2] as f32 + b * 255.0) as i32;
                color_count += 1;
            }
            armor = Some(copy);
        } else if stack.item_id == ITEM_ID_DYE {
            let dye_idx = if (0..16).contains(&stack.damage) {
                stack.damage as usize
            } else {
                0
            };
            let dye_rgb = SHEEP_DYE_RGB_189[dye_idx];
            let r = (dye_rgb[0] * 255.0) as i32;
            let g = (dye_rgb[1] * 255.0) as i32;
            let b = (dye_rgb[2] * 255.0) as i32;
            max_sum += r.max(g.max(b));
            rgb[0] += r;
            rgb[1] += g;
            rgb[2] += b;
            color_count += 1;
            dye_count += 1;
        } else {
            return None;
        }
    }

    let mut out = armor?;
    if dye_count == 0 || color_count == 0 {
        return None;
    }

    let mut r = rgb[0] / color_count;
    let mut g = rgb[1] / color_count;
    let mut b = rgb[2] / color_count;
    let avg_max = max_sum as f32 / color_count as f32;
    let channel_max = r.max(g.max(b)) as f32;
    if channel_max > 0.0 {
        r = (r as f32 * avg_max / channel_max) as i32;
        g = (g as f32 * avg_max / channel_max) as i32;
        b = (b as f32 * avg_max / channel_max) as i32;
    }
    let packed = (((r << 8) + g) << 8) + b;

    let root = out.nbt.get_or_insert_with(NbtCompound::new);
    match root.get_mut("display") {
        Some(NbtTag::Compound(display)) => {
            display.set_int("color", packed);
        }
        _ => {
            let mut display = NbtCompound::new();
            display.set_int("color", packed);
            root.set_compound("display", display);
        }
    }
    Some(out)
}

/// Vanilla 1.8.9 `RecipesBanners.RecipeDuplicatePattern`: 1 patterned Banner (`425`, `patterns > 0`)
/// + 1 blank Banner (`425`, `patterns == 0`) with identical base color -> 1 copy of the patterned banner.
pub fn match_banner_duplicate(grid: &[Option<ItemStack>]) -> Option<ItemStack> {
    let mut patterned: Option<&ItemStack> = None;
    let mut blank: Option<&ItemStack> = None;

    for slot in grid {
        let Some(stack) = slot_item(slot) else {
            continue;
        };
        if stack.item_id != ITEM_ID_BANNER {
            return None;
        }
        if patterned.is_some() && blank.is_some() {
            return None;
        }

        let base = banner_base_color(stack);
        let has_patterns = banner_pattern_count(stack) > 0;
        if let Some(p) = patterned {
            if has_patterns || base != banner_base_color(p) {
                return None;
            }
            blank = Some(stack);
        } else if let Some(b) = blank {
            if !has_patterns || base != banner_base_color(b) {
                return None;
            }
            patterned = Some(stack);
        } else if has_patterns {
            patterned = Some(stack);
        } else {
            blank = Some(stack);
        }
    }

    let src = patterned?;
    blank?;
    let mut out = src.clone();
    out.count = 1;
    Some(out)
}

/// Vanilla 1.8.9 `TileEntityBanner.EnumBannerPattern` crafting definitions in exact enum order.
enum BannerPatternSpec {
    Grid(&'static str, [&'static str; 3]),
    Item(&'static str, i16, i16),
}

const BANNER_PATTERN_SPECS: &[BannerPatternSpec] = &[
    BannerPatternSpec::Grid("bl", ["   ", "   ", "#  "]),
    BannerPatternSpec::Grid("br", ["   ", "   ", "  #"]),
    BannerPatternSpec::Grid("tl", ["#  ", "   ", "   "]),
    BannerPatternSpec::Grid("tr", ["  #", "   ", "   "]),
    BannerPatternSpec::Grid("bs", ["   ", "   ", "###"]),
    BannerPatternSpec::Grid("ts", ["###", "   ", "   "]),
    BannerPatternSpec::Grid("ls", ["#  ", "#  ", "#  "]),
    BannerPatternSpec::Grid("rs", ["  #", "  #", "  #"]),
    BannerPatternSpec::Grid("cs", [" # ", " # ", " # "]),
    BannerPatternSpec::Grid("ms", ["   ", "###", "   "]),
    BannerPatternSpec::Grid("drs", ["#  ", " # ", "  #"]),
    BannerPatternSpec::Grid("dls", ["  #", " # ", "#  "]),
    BannerPatternSpec::Grid("ss", ["# #", "# #", "   "]),
    BannerPatternSpec::Grid("cr", ["# #", " # ", "# #"]),
    BannerPatternSpec::Grid("sc", [" # ", "###", " # "]),
    BannerPatternSpec::Grid("bt", ["   ", " # ", "# #"]),
    BannerPatternSpec::Grid("tt", ["# #", " # ", "   "]),
    BannerPatternSpec::Grid("bts", ["   ", "# #", " # "]),
    BannerPatternSpec::Grid("tts", [" # ", "# #", "   "]),
    BannerPatternSpec::Grid("ld", ["## ", "#  ", "   "]),
    BannerPatternSpec::Grid("rd", ["   ", "  #", " ##"]),
    BannerPatternSpec::Grid("lud", ["   ", "#  ", "## "]),
    BannerPatternSpec::Grid("rud", [" ##", "  #", "   "]),
    BannerPatternSpec::Grid("mc", ["   ", " # ", "   "]),
    BannerPatternSpec::Grid("mr", [" # ", "# #", " # "]),
    BannerPatternSpec::Grid("vh", ["## ", "## ", "## "]),
    BannerPatternSpec::Grid("hh", ["###", "###", "   "]),
    BannerPatternSpec::Grid("vhr", [" ##", " ##", " ##"]),
    BannerPatternSpec::Grid("hhb", ["   ", "###", "###"]),
    BannerPatternSpec::Grid("bo", ["###", "# #", "###"]),
    BannerPatternSpec::Item("cbo", 106, 0), // Vine
    BannerPatternSpec::Item("cre", 397, 4), // Creeper Head
    BannerPatternSpec::Grid("gra", ["# #", " # ", " # "]),
    BannerPatternSpec::Grid("gru", [" # ", " # ", "# #"]),
    BannerPatternSpec::Item("bri", 45, 0),  // Brick Block
    BannerPatternSpec::Item("sku", 397, 1), // Wither Skeleton Skull
    BannerPatternSpec::Item("flo", 38, 8),  // Oxeye Daisy
    BannerPatternSpec::Item("moj", 322, 1), // Enchanted Golden Apple
];

/// Vanilla 1.8.9 `RecipesBanners.RecipeAddPattern`: adds a single pattern layer to a Banner (`425`)
/// that currently has `< 6` pattern layers (`RecipesBanners.java:25-191`).
pub fn match_banner_add_pattern(
    width: usize,
    height: usize,
    grid: &[Option<ItemStack>],
) -> Option<ItemStack> {
    let mut banner: Option<&ItemStack> = None;
    for slot in grid {
        if let Some(stack) = slot_item(slot)
            && stack.item_id == ITEM_ID_BANNER
        {
            if banner.is_some() || banner_pattern_count(stack) >= 6 {
                return None;
            }
            banner = Some(stack);
        }
    }
    let src_banner = banner?;

    let mut matched_pattern_id: Option<&'static str> = None;
    for spec in BANNER_PATTERN_SPECS {
        match *spec {
            BannerPatternSpec::Item(id, req_item, req_dmg) => {
                let mut found_item = false;
                let mut found_dye = false;
                let mut ok = true;
                for slot in grid {
                    let Some(stack) = slot_item(slot) else {
                        continue;
                    };
                    if stack.item_id == ITEM_ID_BANNER {
                        continue;
                    }
                    if stack.item_id == ITEM_ID_DYE {
                        if found_dye {
                            ok = false;
                            break;
                        }
                        found_dye = true;
                    } else if found_item || stack.item_id != req_item || stack.damage != req_dmg {
                        ok = false;
                        break;
                    } else {
                        found_item = true;
                    }
                }
                if ok && found_item {
                    matched_pattern_id = Some(id);
                    break;
                }
            }
            BannerPatternSpec::Grid(id, rows) => {
                if width != 3 || height != 3 || grid.len() != 9 {
                    continue;
                }
                let mut dye_meta: Option<i16> = None;
                let mut ok = true;
                for (idx, slot) in grid.iter().enumerate() {
                    let row = idx / 3;
                    let col = idx % 3;
                    let expects_dye = rows[row].as_bytes()[col] != b' ';
                    match slot_item(slot) {
                        Some(stack) if stack.item_id != ITEM_ID_BANNER => {
                            if stack.item_id != ITEM_ID_DYE || !expects_dye {
                                ok = false;
                                break;
                            }
                            if let Some(prev) = dye_meta
                                && prev != stack.damage
                            {
                                ok = false;
                                break;
                            }
                            dye_meta = Some(stack.damage);
                        }
                        _ => {
                            if expects_dye {
                                ok = false;
                                break;
                            }
                        }
                    }
                }
                if ok {
                    matched_pattern_id = Some(id);
                    break;
                }
            }
        }
    }

    let pattern_id = matched_pattern_id?;
    let mut dye_color = 0i32;
    for slot in grid {
        if let Some(stack) = slot_item(slot)
            && stack.item_id == ITEM_ID_DYE
        {
            dye_color = i32::from(stack.damage);
            break;
        }
    }

    let mut out = src_banner.clone();
    out.count = 1;
    let root = out.nbt.get_or_insert_with(NbtCompound::new);
    let mut entry = NbtCompound::new();
    entry.set_string("Pattern", pattern_id);
    entry.set_int("Color", dye_color);

    if let Some(NbtTag::Compound(be)) = root.get_mut("BlockEntityTag") {
        match be.get_mut("Patterns") {
            Some(NbtTag::List(list)) => list.push(NbtTag::Compound(entry)),
            _ => be.set_list("Patterns", vec![NbtTag::Compound(entry)]),
        }
    } else {
        let mut be = NbtCompound::new();
        be.set_list("Patterns", vec![NbtTag::Compound(entry)]);
        root.set_compound("BlockEntityTag", be);
    }

    Some(out)
}

/// Evaluate all 8 vanilla 1.8.9 dynamic special crafting recipes (`RecipesArmorDyes`,
/// `RecipeFireworks`, `RecipesMapExtending`, `RecipeBookCloning`, `RecipesMapCloning`,
/// `RecipesBanners.RecipeDuplicatePattern`, `RecipesBanners.RecipeAddPattern`, `RecipeRepairItem`).
pub fn match_special_recipes(
    width: usize,
    height: usize,
    grid: &[Option<ItemStack>],
) -> Option<ItemStack> {
    if width == 0 || height == 0 || grid.len() != width.saturating_mul(height) {
        return None;
    }

    match_armor_dyes(grid)
        .or_else(|| match_fireworks(grid))
        .or_else(|| match_map_extending(width, height, grid))
        .or_else(|| match_book_cloning(grid))
        .or_else(|| match_map_cloning(grid))
        .or_else(|| match_banner_duplicate(grid))
        .or_else(|| match_banner_add_pattern(width, height, grid))
        .or_else(|| match_repair_item(grid))
}
