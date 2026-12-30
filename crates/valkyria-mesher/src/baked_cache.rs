//! Weighted block models shared by chunk meshes. Cache both successful bakes
//! and missing variants, so a failed resource lookup is only attempted once.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use valkyria_assets::models::bake_model;
use valkyria_assets::resource_packs::ResourcePackStack;
use valkyria_assets::{BakedQuad, ModelResolver};

use crate::state_mapper::{
    AGE_0_7, ALL_DOOR_BLOCKSTATES, ALL_DOOR_VARIANTS, ALL_FENCE_BLOCKSTATES,
    ALL_FENCE_GATE_BLOCKSTATES, ALL_SLAB_BLOCKSTATES, ALL_STAIR_BLOCKSTATES, ALL_TORCH_BLOCKSTATES,
    ANVIL_VARIANTS, BED_VARIANTS, BREWING_STAND_VARIANTS, BUTTON_VARIANTS, BlockNeighbors,
    CAKE_BITES, CARPET_BLOCKSTATES, CAULDRON_VARIANTS, COCOA_VARIANTS, COMPARATOR_VARIANTS,
    DOUBLE_PLANT_BLOCKSTATES, END_PORTAL_FRAME_VARIANTS, FENCE_GATE_VARIANTS, FIRE_VARIANTS,
    FLOWER_BLOCKSTATES, FLOWER_POT_VARIANTS, HOPPER_VARIANTS, LADDER_VARIANTS, LEVER_VARIANTS,
    MOISTURE_0_7, NETHER_WART_AGES, NSEW_VARIANTS, PISTON_HEAD_VARIANTS, PISTON_VARIANTS,
    PORTAL_VARIANTS, POWER_0_15, POWERED_RAIL_VARIANTS, RAIL_VARIANTS, REDSTONE_WIRE_VARIANTS,
    REPEATER_VARIANTS, SAPLING_BLOCKSTATES, SLAB_VARIANTS, SNOW_LAYERS,
    STAINED_GLASS_PANE_BLOCKSTATES, STAIR_VARIANTS, STEM_VARIANTS, TORCH_VARIANTS,
    TRAPDOOR_VARIANTS, TRIPWIRE_HOOK_VARIANTS, TRIPWIRE_VARIANTS, VINE_VARIANTS, WALL_VARIANTS,
    block_state_to_vanilla_key, block_state_to_vanilla_key_full_at,
    block_state_to_vanilla_key_with_neighbors,
};

/// Borrowable trait object key enabling zero-allocation `(&str, &str)` lookups into
/// [`HashMap<CacheKey, ...>`].
trait KeyPair {
    fn parts(&self) -> (&str, &str);
}

impl PartialEq for dyn KeyPair + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.parts() == other.parts()
    }
}

impl Eq for dyn KeyPair + '_ {}

impl Hash for dyn KeyPair + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.parts().hash(state);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CacheKey {
    blockstate: String,
    variant: String,
}

impl Hash for CacheKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.blockstate.as_str(), self.variant.as_str()).hash(state);
    }
}

impl KeyPair for CacheKey {
    fn parts(&self) -> (&str, &str) {
        (self.blockstate.as_str(), self.variant.as_str())
    }
}

impl<'a> Borrow<dyn KeyPair + 'a> for CacheKey {
    fn borrow(&self) -> &(dyn KeyPair + 'a) {
        self
    }
}

struct BorrowedKey<'a>(&'a str, &'a str);

impl KeyPair for BorrowedKey<'_> {
    fn parts(&self) -> (&str, &str) {
        (self.0, self.1)
    }
}

/// `MathHelper.getCoordinateRandom(x, y, z)` / `getPositionRandom`.
#[inline]
pub const fn get_position_random(wx: i32, wy: i32, wz: i32) -> i64 {
    let x = wx.wrapping_mul(3_129_871) as i64;
    let z = (wz as i64).wrapping_mul(116_129_781);
    let v = x ^ z ^ (wy as i64);
    v.wrapping_mul(v)
        .wrapping_mul(42_317_861)
        .wrapping_add(v.wrapping_mul(11))
}

/// One or more weighted candidate baked models for a single `(blockstate_name, variant_key)`.
#[derive(Debug, Clone)]
struct BakedVariantEntry {
    variants: Vec<(u32, Vec<BakedQuad>)>,
    total_weight: u32,
}

impl BakedVariantEntry {
    #[inline]
    fn primary(&self) -> &[BakedQuad] {
        &self.variants[0].1
    }

    #[inline]
    fn select_for_pos(&self, wx: i32, wy: i32, wz: i32) -> &[BakedQuad] {
        if self.variants.len() <= 1 || self.total_weight == 0 {
            return self.primary();
        }
        // `WeightedBakedModel.getAlternativeModel(long posRand)`:
        // `WeightedRandom.getRandomItem(models, Math.abs((int)posRand >> 16) % totalWeight)`.
        let pos_rand = get_position_random(wx, wy, wz);
        let mut pick = ((pos_rand as i32) >> 16).unsigned_abs() % self.total_weight;
        for (weight, quads) in &self.variants {
            if pick < *weight {
                return quads.as_slice();
            }
            pick -= *weight;
        }
        self.primary()
    }
}

/// Baked quads by blockstate and variant. [`Self::get_model_for_pos`] selects a
/// weighted model from the world coordinates.
#[derive(Debug, Default)]
pub struct BakedBlockCache {
    entries: HashMap<CacheKey, Option<BakedVariantEntry>>,
    valid_count: usize,
}

impl BakedBlockCache {
    /// Create an empty baked block model cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of successfully baked (non-empty) blockstate variants stored in this cache.
    #[inline]
    pub fn len(&self) -> usize {
        self.valid_count
    }

    /// Returns `true` if no baked blockstate variants are cached yet.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.valid_count == 0
    }

    /// Total number of [`BakedQuad`]s across all cached variants.
    pub fn baked_quad_count(&self) -> usize {
        self.entries
            .values()
            .filter_map(|v| v.as_ref())
            .flat_map(|e| e.variants.iter())
            .map(|(_, q)| q.len())
            .sum()
    }

    #[inline]
    fn lookup(&self, name: &str, variant: &str) -> Option<&BakedVariantEntry> {
        let key = BorrowedKey(name, variant);
        self.entries.get(&key as &dyn KeyPair)?.as_ref()
    }

    /// The primary candidate for a cached blockstate variant.
    #[inline]
    pub fn get(&self, blockstate_name: &str, variant_key: &str) -> Option<&[BakedQuad]> {
        self.lookup(blockstate_name, variant_key).map(BakedVariantEntry::primary)
    }

    /// Alias for [`Self::get`] kept for callers expecting `get_model`.
    #[inline]
    pub fn get_model(&self, blockstate_name: &str, variant_key: &str) -> Option<&[BakedQuad]> {
        self.get(blockstate_name, variant_key)
    }

    /// O(1) read-only lookup selecting a weighted random variant for world position `(wx, wy, wz)`
    /// using exact vanilla 1.8.9 `MathHelper.getPositionRandom(wx, wy, wz)` + `WeightedBakedModel`.
    #[inline]
    pub fn get_model_for_pos(
        &self,
        blockstate_name: &str,
        variant_key: &str,
        wx: i32,
        wy: i32,
        wz: i32,
    ) -> Option<&[BakedQuad]> {
        self.lookup(blockstate_name, variant_key).map(|entry| entry.select_for_pos(wx, wy, wz))
    }

    /// Number of weighted candidate models cached for `(blockstate_name, variant_key)`.
    #[inline]
    pub fn variant_candidate_count(&self, blockstate_name: &str, variant_key: &str) -> usize {
        self.lookup(blockstate_name, variant_key).map_or(0, |e| e.variants.len())
    }

    /// O(1) read-only lookup for a Minecraft 1.8.9 16-bit block state and 4-bit cardinal
    /// neighbor mask (`N=1, S=2, W=4, E=8`).
    #[inline]
    pub fn get_for_state(&self, state: u16, neighbors_solid: u8) -> Option<&[BakedQuad]> {
        let (bs_name, variant_key) = block_state_to_vanilla_key(state, neighbors_solid)?;
        self.get(bs_name, variant_key)
    }

    /// O(1) read-only neighbor-aware lookup including vertical neighbors `(below_state, above_state)`
    /// for two-block doors, double plants, and ceiling vines.
    #[inline]
    pub fn get_for_state_with_neighbors(
        &self,
        state: u16,
        neighbors_solid: u8,
        below_state: u16,
        above_state: u16,
    ) -> Option<&[BakedQuad]> {
        let (bs_name, variant_key) = block_state_to_vanilla_key_with_neighbors(
            state,
            neighbors_solid,
            below_state,
            above_state,
        )?;
        self.get(bs_name, variant_key)
    }

    /// O(1) read-only lookup using full 3D neighbor context and position-seeded weighted variant selection.
    #[inline]
    pub fn get_for_state_full_at(
        &self,
        state: u16,
        nb: &BlockNeighbors,
        wx: i32,
        wy: i32,
        wz: i32,
    ) -> Option<&[BakedQuad]> {
        self.get_for_state_full_at_with_alternatives(state, nb, wx, wy, wz, true)
    }

    /// Disabling block alternatives selects the primary model at every position.
    #[inline]
    pub fn get_for_state_full_at_with_alternatives(
        &self,
        state: u16,
        nb: &BlockNeighbors,
        wx: i32,
        wy: i32,
        wz: i32,
        block_alternatives: bool,
    ) -> Option<&[BakedQuad]> {
        let (bs_name, variant_key) = block_state_to_vanilla_key_full_at(state, nb, wx, wy, wz)?;
        if block_alternatives {
            self.get_model_for_pos(bs_name, variant_key, wx, wy, wz)
        } else {
            self.get(bs_name, variant_key)
        }
    }

    /// Bake all candidates on first use and return the primary model.
    /// Missing and invalid variants remain cached until the cache is replaced.
    pub fn get_or_bake(
        &mut self,
        resolver: &mut ModelResolver<'_>,
        blockstate_name: &str,
        variant_key: &str,
    ) -> Option<&[BakedQuad]> {
        let lookup = BorrowedKey(blockstate_name, variant_key);
        if !self.entries.contains_key(&lookup as &dyn KeyPair) {
            let baked = bake_candidates(resolver, blockstate_name, variant_key);
            if baked.is_some() {
                self.valid_count += 1;
            }
            let key = CacheKey {
                blockstate: blockstate_name.to_owned(),
                variant: variant_key.to_owned(),
            };
            self.entries.insert(key, baked);
        }
        self.get(blockstate_name, variant_key)
    }

    /// Resolve, bake (if needed), and return [`BakedQuad`]s for a 1.8.9 block state and 4-bit
    /// cardinal neighbor mask (`N=1, S=2, W=4, E=8`).
    pub fn get_or_bake_state(
        &mut self,
        resolver: &mut ModelResolver<'_>,
        state: u16,
        neighbors_solid: u8,
    ) -> Option<&[BakedQuad]> {
        let (bs_name, variant_key) = block_state_to_vanilla_key(state, neighbors_solid)?;
        self.get_or_bake(resolver, bs_name, variant_key)
    }

    /// Counts all available common variants, including those already cached.
    pub fn preload_common(&mut self, resolver: &mut ModelResolver<'_>) -> usize {
        let mut baked = 0;
        for &(names, variants) in COMMON_VARIANTS {
            for &name in names {
                for &variant in variants {
                    if self.get_or_bake(resolver, name, variant).is_some() {
                        baked += 1;
                    }
                }
            }
        }
        baked
    }

    /// Preload common variants with model overrides from the active pack stack.
    pub fn preload_common_from_stack(&mut self, stack: &ResourcePackStack) -> usize {
        let mut resolver = ModelResolver::from_stack(stack);
        self.preload_common(&mut resolver)
    }
}

// Each group is a Cartesian product in preload order. Chests are rendered
// by the tile entity renderer and have no corresponding blockstate JSON.
const COMMON_VARIANTS: &[(&[&str], &[&str])] = &[
    (&ALL_STAIR_BLOCKSTATES, &STAIR_VARIANTS),
    (&ALL_SLAB_BLOCKSTATES, &SLAB_VARIANTS),
    (&ALL_TORCH_BLOCKSTATES, &TORCH_VARIANTS),
    (&ALL_FENCE_BLOCKSTATES, &NSEW_VARIANTS),
    (&ALL_FENCE_GATE_BLOCKSTATES, &FENCE_GATE_VARIANTS),
    (&ALL_DOOR_BLOCKSTATES, &ALL_DOOR_VARIANTS),
    (&["trapdoor", "iron_trapdoor"], &TRAPDOOR_VARIANTS),
    (&["ladder"], &LADDER_VARIANTS),
    (&["bed"], &BED_VARIANTS),
    (&["rail"], &RAIL_VARIANTS),
    (&["golden_rail", "detector_rail", "activator_rail"], &POWERED_RAIL_VARIANTS),

    (&FLOWER_BLOCKSTATES, &["normal"]),
    (&["tall_grass", "fern", "dead_bush", "brown_mushroom", "red_mushroom", "web", "reeds", "waterlily"], &["normal"]),
    (&DOUBLE_PLANT_BLOCKSTATES, &["half=lower", "half=upper"]),
    (&SAPLING_BLOCKSTATES, &["stage=0", "stage=1"]),
    (&["glass_pane", "iron_bars"], &NSEW_VARIANTS),
    (&["cobblestone_wall", "mossy_cobblestone_wall"], &WALL_VARIANTS),
    (&["stone_button", "wooden_button"], &BUTTON_VARIANTS),
    (&["lever"], &LEVER_VARIANTS),
    (&["stone_pressure_plate", "wooden_pressure_plate"], &["powered=false", "powered=true"]),
    (&["light_weighted_pressure_plate", "heavy_weighted_pressure_plate"], &POWER_0_15),

    (&["enchanting_table", "cactus", "dragon_egg"], &["normal"]),
    (&["brewing_stand"], &BREWING_STAND_VARIANTS),
    (&["anvil"], &ANVIL_VARIANTS),
    (&["cauldron"], &CAULDRON_VARIANTS),
    (&["snow_layer"], &SNOW_LAYERS),
    (&["cake"], &CAKE_BITES),
    (&["hopper"], &HOPPER_VARIANTS),
    (&["end_portal_frame"], &END_PORTAL_FRAME_VARIANTS),
    (&["farmland"], &MOISTURE_0_7),
    (&STAINED_GLASS_PANE_BLOCKSTATES, &NSEW_VARIANTS),
    (&CARPET_BLOCKSTATES, &["normal"]),
    (&["wheat", "carrots", "potatoes"], &AGE_0_7),
    (&["nether_wart"], &NETHER_WART_AGES),
    (&["flower_pot"], &FLOWER_POT_VARIANTS),

    (&["daylight_detector", "daylight_detector_inverted"], &POWER_0_15),
    (&["piston", "sticky_piston"], &PISTON_VARIANTS),
    (&["piston_head"], &PISTON_HEAD_VARIANTS),
    (&["vine"], &VINE_VARIANTS),
    (&["cocoa"], &COCOA_VARIANTS),
    (&["redstone_wire"], &REDSTONE_WIRE_VARIANTS),
    (&["unpowered_repeater", "powered_repeater"], &REPEATER_VARIANTS),
    (&["unpowered_comparator", "powered_comparator"], &COMPARATOR_VARIANTS),
    (&["portal"], &PORTAL_VARIANTS),
    (&["tripwire_hook"], &TRIPWIRE_HOOK_VARIANTS),
    (&["tripwire"], &TRIPWIRE_VARIANTS),
    (&["beacon", "slime"], &["normal"]),
    (&["pumpkin_stem", "melon_stem"], &STEM_VARIANTS),
    (&["fire"], &FIRE_VARIANTS),
];

fn bake_candidates(
    resolver: &mut ModelResolver<'_>,
    blockstate_name: &str,
    variant_key: &str,
) -> Option<BakedVariantEntry> {
    let variants = resolver
        .resolve_blockstate_variant(blockstate_name, variant_key)
        .ok()?;
    let mut baked_list = Vec::with_capacity(variants.len());
    let mut total_weight = 0u32;
    for candidate in &variants {
        let quads = bake_model(&candidate.model, &candidate.variant);
        if !quads.is_empty() {
            let weight = candidate.variant.weight.max(1);
            total_weight = total_weight.saturating_add(weight);
            baked_list.push((weight, quads));
        }
    }
    if baked_list.is_empty() {
        None
    } else {
        // `WeightedBakedModel.Builder.build()` ordering:
        // sort by weight descending, then quad count ascending (`MyWeighedRandomItem.compareTo`).
        baked_list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.len().cmp(&b.1.len())));
        Some(BakedVariantEntry {
            variants: baked_list,
            total_weight,
        })
    }
}

#[cfg(test)]
mod tests;
