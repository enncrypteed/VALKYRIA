//! Crafting and smelting for Minecraft 1.8.9.
//! Keep recipe search order stable when multiple recipes match the same grid.

use std::sync::OnceLock;

use valkyria_nbt::{ItemStack, NbtCompound, NbtTag};

mod registration;
mod smelting;
mod special;
#[cfg(test)]
mod tests;

pub use smelting::*;
pub use special::*;

/// Vanilla 1.8.9 item ID for an empty bucket (`Items.bucket`), left behind when crafting with
/// water/lava/milk buckets.
pub const ITEM_ID_BUCKET: i16 = 325;
/// Vanilla 1.8.9 item ID for a water bucket (`Items.water_bucket`).
pub const ITEM_ID_WATER_BUCKET: i16 = 326;
/// Vanilla 1.8.9 item ID for a lava bucket (`Items.lava_bucket`).
pub const ITEM_ID_LAVA_BUCKET: i16 = 327;
/// Vanilla 1.8.9 item ID for a milk bucket (`Items.milk_bucket`).
pub const ITEM_ID_MILK_BUCKET: i16 = 335;

/// Lazily initialized global vanilla 1.8.9 crafting recipe registry (`CraftingManager.getInstance()`).
pub fn crafting_manager() -> &'static RecipeBook189 {
    static INSTANCE: OnceLock<RecipeBook189> = OnceLock::new();
    INSTANCE.get_or_init(RecipeBook189::new)
}

/// Return the vanilla 1.8.9 crafting container item ID (`Item.getContainerItem()`) left behind
/// in the crafting grid after consuming `item_id`, or `None` if the item has no container item.
///
/// Exact match to `net.minecraft.item.Item.registerItems()` lines 605–616:
/// - `water_bucket` (`326`) -> `bucket` (`325`)
/// - `lava_bucket` (`327`) -> `bucket` (`325`)
/// - `milk_bucket` (`335`) -> `bucket` (`325`)
#[inline]
pub const fn crafting_container_item_id(item_id: i16) -> Option<i16> {
    match item_id {
        ITEM_ID_WATER_BUCKET | ITEM_ID_LAVA_BUCKET | ITEM_ID_MILK_BUCKET => Some(ITEM_ID_BUCKET),
        _ => None,
    }
}

/// Return the remaining [`ItemStack`] (`count = 1, damage = 0`) left behind when crafting
/// consumes `item_id`, matching `ShapedRecipes.getRemainingItems` / `ShapelessRecipes.getRemainingItems`.
#[inline]
pub const fn crafting_container_item(item_id: i16) -> Option<ItemStack> {
    match crafting_container_item_id(item_id) {
        Some(container_id) => Some(ItemStack::new(container_id, 1, 0)),
        None => None,
    }
}

/// Vanilla 1.8.9 wildcard damage/metadata sentinel (`OreDictionary.WILDCARD_VALUE` / `32767`).
pub const WILDCARD_DAMAGE: i16 = 32767;

/// A single crafting or smelting ingredient matcher.
///
/// - `damage: None` matches any damage/metadata value (equivalent to vanilla `32767`).
/// - `damage: Some(d)` matches only stacks with `stack.damage == d` (or any damage if `d == 32767`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ingredient {
    /// Vanilla 1.8.9 numeric item or block ID.
    pub item_id: i16,
    /// Required damage/metadata value, or `None` for wildcard (`32767`).
    pub damage: Option<i16>,
}

impl Ingredient {
    /// Match `item_id` with exact damage/metadata `damage`.
    #[inline]
    pub const fn exact(item_id: i16, damage: i16) -> Self {
        Self {
            item_id,
            damage: Some(damage),
        }
    }

    /// Match `item_id` with exact damage `0` (standard vanilla `Item` ingredient).
    #[inline]
    pub const fn item(item_id: i16) -> Self {
        Self {
            item_id,
            damage: Some(0),
        }
    }

    /// Match `item_id` with any damage/metadata value (`damage = None`, vanilla `32767`).
    #[inline]
    pub const fn any(item_id: i16) -> Self {
        Self {
            item_id,
            damage: None,
        }
    }

    /// Construct from a raw vanilla `(item_id, damage)` pair, mapping `32767` to `None`.
    #[inline]
    pub const fn from_raw(item_id: i16, damage: i16) -> Self {
        Self {
            item_id,
            damage: if damage == WILDCARD_DAMAGE {
                None
            } else {
                Some(damage)
            },
        }
    }

    /// Return `true` if `stack` is non-empty and satisfies this ingredient's ID and damage constraint.
    #[inline]
    pub const fn matches(&self, stack: &ItemStack) -> bool {
        if stack.is_empty() || stack.item_id != self.item_id {
            return false;
        }
        match self.damage {
            None => true,
            Some(WILDCARD_DAMAGE) => true,
            Some(expected) => stack.damage == expected,
        }
    }
}

/// Normalize an optional grid slot, treating empty stacks (`item_id < 0 || count == 0`) as `None`.
#[inline]
fn slot_item(slot: &Option<ItemStack>) -> Option<&ItemStack> {
    slot.as_ref().filter(|s| !s.is_empty())
}

/// A vanilla 1.8.9 shaped crafting recipe (`net.minecraft.item.crafting.ShapedRecipes`).
///
/// Supports patterns of size `1..=3` × `1..=3` and matches both shifted and horizontally
/// mirrored placements inside any crafting grid (e.g. 2×2 player crafting or 3×3 workbench).
#[derive(Debug, Clone, PartialEq)]
pub struct ShapedRecipe {
    /// Pattern width (`1..=3`).
    pub width: usize,
    /// Pattern height (`1..=3`).
    pub height: usize,
    /// Row-major pattern of length `width * height` (`None` = required empty slot).
    pub pattern: Vec<Option<Ingredient>>,
    /// Output stack produced when this recipe matches.
    pub output: ItemStack,
}

impl ShapedRecipe {
    /// Create a new [`ShapedRecipe`].
    ///
    /// # Panics
    /// Panics if `width` or `height` is outside `1..=3` or `pattern.len() != width * height`.
    pub fn new(
        width: usize,
        height: usize,
        pattern: Vec<Option<Ingredient>>,
        output: ItemStack,
    ) -> Self {
        assert!(
            (1..=3).contains(&width),
            "shaped recipe width must be in 1..=3, got {width}"
        );
        assert!(
            (1..=3).contains(&height),
            "shaped recipe height must be in 1..=3, got {height}"
        );
        assert_eq!(
            pattern.len(),
            width * height,
            "shaped recipe pattern length must equal width * height"
        );
        Self {
            width,
            height,
            pattern,
            output,
        }
    }

    /// Return `width * height`, matching `ShapedRecipes.getRecipeSize()`.
    #[inline]
    pub fn recipe_size(&self) -> usize {
        self.width * self.height
    }

    /// Return `true` if `grid` (`grid_width × grid_height`, row-major) matches this recipe
    /// at any valid shifted offset, either normal or horizontally mirrored.
    ///
    /// Matches `ShapedRecipes.matches()` / `ShapedRecipes.checkMatch()` verbatim.
    pub fn matches(
        &self,
        grid_width: usize,
        grid_height: usize,
        grid: &[Option<ItemStack>],
    ) -> bool {
        if grid_width == 0
            || grid_height == 0
            || grid.len() != grid_width.saturating_mul(grid_height)
            || self.width > grid_width
            || self.height > grid_height
        {
            return false;
        }

        for offset_x in 0..=(grid_width - self.width) {
            for offset_y in 0..=(grid_height - self.height) {
                if self.check_match(grid_width, grid_height, grid, offset_x, offset_y, true) {
                    return true;
                }
                if self.check_match(grid_width, grid_height, grid, offset_x, offset_y, false) {
                    return true;
                }
            }
        }
        false
    }

    /// Return a cloned output stack if `grid` matches this recipe.
    pub fn craft(
        &self,
        grid_width: usize,
        grid_height: usize,
        grid: &[Option<ItemStack>],
    ) -> Option<ItemStack> {
        if self.matches(grid_width, grid_height, grid) {
            Some(self.output.clone())
        } else {
            None
        }
    }

    fn check_match(
        &self,
        grid_width: usize,
        grid_height: usize,
        grid: &[Option<ItemStack>],
        offset_x: usize,
        offset_y: usize,
        mirrored: bool,
    ) -> bool {
        for y in 0..grid_height {
            for x in 0..grid_width {
                let expected = if x >= offset_x
                    && y >= offset_y
                    && (x - offset_x) < self.width
                    && (y - offset_y) < self.height
                {
                    let rx = x - offset_x;
                    let ry = y - offset_y;
                    let px = if mirrored { self.width - rx - 1 } else { rx };
                    self.pattern[ry * self.width + px]
                } else {
                    None
                };

                let actual = slot_item(&grid[y * grid_width + x]);
                match (expected, actual) {
                    (None, None) => {}
                    (Some(ing), Some(stack)) if ing.matches(stack) => {}
                    _ => return false,
                }
            }
        }
        true
    }
}

/// A vanilla 1.8.9 shapeless crafting recipe (`net.minecraft.item.crafting.ShapelessRecipes`).
///
/// Performs order-independent multiset matching across all non-empty cells in the crafting grid.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapelessRecipe {
    /// Required ingredients (order-independent multiset).
    pub ingredients: Vec<Ingredient>,
    /// Output stack produced when this recipe matches.
    pub output: ItemStack,
}

impl ShapelessRecipe {
    /// Create a new [`ShapelessRecipe`].
    pub fn new(ingredients: Vec<Ingredient>, output: ItemStack) -> Self {
        Self {
            ingredients,
            output,
        }
    }

    /// Return the number of ingredients, matching `ShapelessRecipes.getRecipeSize()`.
    #[inline]
    pub fn recipe_size(&self) -> usize {
        self.ingredients.len()
    }

    /// Return `true` if the non-empty items in `grid` form the exact multiset required by
    /// `self.ingredients`, regardless of slot order.
    pub fn matches(
        &self,
        grid_width: usize,
        grid_height: usize,
        grid: &[Option<ItemStack>],
    ) -> bool {
        if grid_width == 0
            || grid_height == 0
            || grid.len() != grid_width.saturating_mul(grid_height)
        {
            return false;
        }

        let required = self.ingredients.len();
        if required == 0 || required > grid.len() {
            return false;
        }

        let mut used = [false; 9];
        let mut used_heap;
        let used_slice: &mut [bool] = if required <= used.len() {
            &mut used[..required]
        } else {
            used_heap = vec![false; required];
            &mut used_heap
        };

        let mut matched_count = 0usize;
        for slot in grid {
            let Some(stack) = slot_item(slot) else {
                continue;
            };

            // Prefer exact-damage ingredients before wildcard ingredients to avoid greedy misses.
            let found = self
                .ingredients
                .iter()
                .enumerate()
                .find(|(idx, ing)| {
                    !used_slice[*idx]
                        && ing.damage.is_some_and(|d| d != WILDCARD_DAMAGE)
                        && ing.matches(stack)
                })
                .or_else(|| {
                    self.ingredients
                        .iter()
                        .enumerate()
                        .find(|(idx, ing)| !used_slice[*idx] && ing.matches(stack))
                });

            if let Some((idx, _)) = found {
                used_slice[idx] = true;
                matched_count += 1;
            } else {
                return false;
            }
        }

        matched_count == required
    }

    /// Return a cloned output stack if `grid` matches this recipe.
    pub fn craft(
        &self,
        grid_width: usize,
        grid_height: usize,
        grid: &[Option<ItemStack>],
    ) -> Option<ItemStack> {
        if self.matches(grid_width, grid_height, grid) {
            Some(self.output.clone())
        } else {
            None
        }
    }
}

/// A crafting recipe entry stored inside [`RecipeBook189`].
#[derive(Debug, Clone, PartialEq)]
pub enum Recipe {
    Shaped(ShapedRecipe),
    Shapeless(ShapelessRecipe),
}

impl Recipe {
    /// Return `true` if `grid` (`width × height`) matches this recipe.
    pub fn matches(&self, width: usize, height: usize, grid: &[Option<ItemStack>]) -> bool {
        match self {
            Self::Shaped(r) => r.matches(width, height, grid),
            Self::Shapeless(r) => r.matches(width, height, grid),
        }
    }

    /// Return a reference to the recipe's output stack.
    pub fn output(&self) -> &ItemStack {
        match self {
            Self::Shaped(r) => &r.output,
            Self::Shapeless(r) => &r.output,
        }
    }

    /// Return the recipe's size (`width * height` for shaped, ingredient count for shapeless).
    pub fn recipe_size(&self) -> usize {
        match self {
            Self::Shaped(r) => r.recipe_size(),
            Self::Shapeless(r) => r.recipe_size(),
        }
    }

    #[inline]
    fn is_shapeless(&self) -> bool {
        matches!(self, Self::Shapeless(_))
    }
}

/// Helper to construct a [`ShapedRecipe`] from ASCII pattern rows and a character legend,
/// mirroring `CraftingManager.addRecipe(ItemStack, Object...)`.
fn shaped_pattern(
    rows: &[&str],
    legend: &[(char, Ingredient)],
    output: ItemStack,
) -> ShapedRecipe {
    let height = rows.len();
    assert!((1..=3).contains(&height), "recipe height must be 1..=3");
    let width = rows[0].len();
    assert!((1..=3).contains(&width), "recipe width must be 1..=3");

    let mut pattern = Vec::with_capacity(width * height);
    for row in rows {
        assert_eq!(row.len(), width, "all pattern rows must have equal width");
        for ch in row.chars() {
            if ch == ' ' {
                pattern.push(None);
            } else {
                let ing = legend
                    .iter()
                    .find(|(k, _)| *k == ch)
                    .map(|(_, v)| *v)
                    .unwrap_or_else(|| panic!("missing legend entry for '{ch}'"));
                pattern.push(Some(ing));
            }
        }
    }

    ShapedRecipe::new(width, height, pattern, output)
}

/// Preloaded Minecraft 1.8.9 crafting recipe registry (`net.minecraft.item.crafting.CraftingManager`).
///
/// Works identically for both the 2×2 player inventory crafting grid (`ContainerPlayer`) and the
/// 3×3 crafting table grid (`ContainerWorkbench`).
#[derive(Debug, Clone)]
pub struct RecipeBook189 {
    recipes: Vec<Recipe>,
}

impl Default for RecipeBook189 {
    fn default() -> Self {
        Self::new()
    }
}

impl RecipeBook189 {
    /// Construct a [`RecipeBook189`] preloaded with all core vanilla 1.8.9 crafting recipes,
    /// sorted in vanilla `CraftingManager` priority order (shaped before shapeless, largest first).
    pub fn new() -> Self {
        let mut book = Self {
            recipes: Vec::with_capacity(380),
        };
        book.register_vanilla_189_recipes();
        book.sort_vanilla_order();
        book
    }

    /// Return all registered recipes.
    #[inline]
    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }

    /// Return the total number of registered recipes.
    #[inline]
    pub fn len(&self) -> usize {
        self.recipes.len()
    }

    /// Return `true` if no recipes are registered.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.recipes.is_empty()
    }

    /// Register an additional [`ShapedRecipe`].
    pub fn add_shaped(&mut self, recipe: ShapedRecipe) {
        self.recipes.push(Recipe::Shaped(recipe));
    }

    /// Register an additional [`ShapelessRecipe`].
    pub fn add_shapeless(&mut self, recipe: ShapelessRecipe) {
        self.recipes.push(Recipe::Shapeless(recipe));
    }

    /// Find the first matching crafting recipe for a `width × height` row-major grid
    /// and return its crafted output [`ItemStack`], or `None` if no recipe matches.
    ///
    /// Supports both 2×2 player crafting grids (`width = 2, height = 2, grid.len() == 4`)
    /// and 3×3 crafting table grids (`width = 3, height = 3, grid.len() == 9`).
    pub fn match_grid(
        &self,
        width: usize,
        height: usize,
        grid: &[Option<ItemStack>],
    ) -> Option<ItemStack> {
        if width == 0 || height == 0 || grid.len() != width.saturating_mul(height) {
            return None;
        }
        // Fast reject completely empty crafting grids.
        if !grid.iter().any(|s| slot_item(s).is_some()) {
            return None;
        }

        for recipe in &self.recipes {
            if recipe.matches(width, height, grid) {
                return Some(recipe.output().clone());
            }
        }
        match_special_recipes(width, height, grid)
    }

    /// Convenience wrapper for matching a 2×2 player inventory crafting grid.
    #[inline]
    pub fn match_2x2(&self, grid: &[Option<ItemStack>; 4]) -> Option<ItemStack> {
        self.match_grid(2, 2, grid)
    }

    /// Convenience wrapper for matching a 3×3 crafting table grid.
    #[inline]
    pub fn match_3x3(&self, grid: &[Option<ItemStack>; 9]) -> Option<ItemStack> {
        self.match_grid(3, 3, grid)
    }

    /// Return the per-slot remaining items left in the crafting grid after taking the crafted
    /// output, matching vanilla 1.8.9 `CraftingManager.func_180303_b(InventoryCrafting, World)`:
    /// - `RecipeBookCloning`: preserves the original Written Book (`387`) in its slot.
    /// - `RecipesBanners.RecipeDuplicatePattern`: preserves a single copy of the patterned
    ///   Banner (`425`) in its slot.
    /// - All other matching recipes: leaves container items (`water_bucket`/`lava_bucket`/
    ///   `milk_bucket` -> empty `bucket` `325`).
    pub fn remaining_items(
        &self,
        width: usize,
        height: usize,
        grid: &[Option<ItemStack>],
    ) -> Vec<Option<ItemStack>> {
        if width == 0 || height == 0 || grid.len() != width.saturating_mul(height) {
            return Vec::new();
        }

        let mut remaining = vec![None; grid.len()];

        // Check special recipes with custom getRemainingItems overrides first.
        if match_book_cloning(grid).is_some() {
            // RecipeBookCloning.java lines 87-99: returns the original written book.
            for (idx, slot) in grid.iter().enumerate() {
                if let Some(stack) = slot_item(slot)
                    && stack.item_id == ITEM_ID_WRITTEN_BOOK
                {
                    let mut kept = stack.clone();
                    kept.count = 1;
                    remaining[idx] = Some(kept);
                    break;
                }
            }
            return remaining;
        }

        if match_banner_duplicate(grid).is_some() {
            // RecipesBanners.RecipeDuplicatePattern.java lines 271-287:
            // preserves a single copy of the patterned banner (patterns > 0).
            for (idx, slot) in grid.iter().enumerate() {
                if let Some(stack) = slot_item(slot) {
                    if let Some(rem) = crafting_container_item(stack.item_id) {
                        remaining[idx] = Some(rem);
                    } else if stack.item_id == ITEM_ID_BANNER && special::banner_pattern_count(stack) > 0 {
                        let mut kept = stack.clone();
                        kept.count = 1;
                        remaining[idx] = Some(kept);
                    }
                }
            }
            return remaining;
        }

        // Standard ShapedRecipes / ShapelessRecipes / other special recipes:
        // leave container items (e.g. empty bucket 325 for milk/water/lava buckets).
        for (idx, slot) in grid.iter().enumerate() {
            if let Some(stack) = slot_item(slot) {
                remaining[idx] = crafting_container_item(stack.item_id);
            }
        }
        remaining
    }

    /// Sort recipes in exact `CraftingManager` comparator order:
    /// shaped recipes before shapeless recipes, and larger `recipe_size()` before smaller.
    fn sort_vanilla_order(&mut self) {
        self.recipes.sort_by(|a, b| {
            a.is_shapeless()
                .cmp(&b.is_shapeless())
                .then_with(|| b.recipe_size().cmp(&a.recipe_size()))
        });
    }
}
