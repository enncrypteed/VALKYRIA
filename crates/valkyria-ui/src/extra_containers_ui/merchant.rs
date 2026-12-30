//! Villager Trade (`GuiMerchant` / `ContainerMerchant`)

use super::{
    MERCHANT_ARROW_HEIGHT, MERCHANT_ARROW_WIDTH, MERCHANT_SLOT_COUNT, WHITE, is_point_in_region,
    storage::Storage,
};
use crate::components::{point_in_rect, push_scaled_textured_rect};
use crate::components::items::draw_positioned_items;
use crate::components::slots::{fixed_layout, is_point_in_slot, item_tooltip_lines, standard_slots};
use crate::i18n_bridge::tr;
use crate::screens::{
    CONTAINER_WIDTH, INVENTORY_HEIGHT, ScreenDrawBatches, ScreenTexture, SlotItem, mouse_to_gui,
};
use crate::vanilla_hud::{ScaledResolution, sprite_uv};

/// The two buy slots and sell slot precede the player inventory (ContainerMerchant.java:18–20).
pub const MERCHANT_SLOT_POSITIONS: [(i32, i32); MERCHANT_SLOT_COUNT] =
    standard_slots(&[(36, 53), (62, 53), (120, 53)]);

/// Exact `GuiMerchant.java:44`: previous recipe button `(36 - 19, 24 - 1, 12, 19)` = `(17, 23, 12, 19)`.
pub const MERCHANT_PREV_BUTTON_RECT: (i32, i32, i32, i32) =
    (17, 23, MERCHANT_ARROW_WIDTH, MERCHANT_ARROW_HEIGHT);
/// Exact `GuiMerchant.java:43`: next recipe button `(120 + 27, 24 - 1, 12, 19)` = `(147, 23, 12, 19)`.
pub const MERCHANT_NEXT_BUTTON_RECT: (i32, i32, i32, i32) =
    (147, 23, MERCHANT_ARROW_WIDTH, MERCHANT_ARROW_HEIGHT);
/// Exact `GuiMerchant.java:113`: upper recipe preview arrow / locked red X rect `(83, 21, 28, 21)`.
pub const MERCHANT_TOP_ARROW_RECT: (i32, i32, i32, i32) = (83, 21, 28, 21);
/// Exact `GuiMerchant.java:114`: lower active trade arrow / locked red X rect `(83, 51, 28, 21)`.
pub const MERCHANT_BOTTOM_ARROW_RECT: (i32, i32, i32, i32) = (83, 51, 28, 21);

/// Single villager trade offer shown in `GuiMerchant`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MerchantRecipeUi {
    /// Primary cost item (e.g., Emeralds), previewed at `(36, 24)`.
    pub buy_first: SlotItem,
    /// Optional secondary cost item, previewed at `(62, 24)`.
    pub buy_second: Option<SlotItem>,
    /// Output item offered by the villager, previewed at `(120, 24)`.
    pub sell: SlotItem,
    /// Number of times this trade has been used.
    pub uses: u32,
    /// Maximum allowed uses before locking (`0` = unlimited unless `is_disabled` is set).
    pub max_uses: u32,
    /// Explicit locked flag (draws red crossed arrows at `(83, 21)` and `(83, 51)`).
    pub is_disabled: bool,
}

impl MerchantRecipeUi {
    /// Returns `true` when this recipe is locked (`MerchantRecipe.isRecipeDisabled`).
    #[inline]
    pub const fn is_locked(&self) -> bool {
        self.is_disabled || (self.max_uses > 0 && self.uses >= self.max_uses)
    }
}

/// Interactive UI state for vanilla 1.8.9 `GuiMerchant` (Villager Trade).
#[derive(Clone, Debug, PartialEq)]
pub struct MerchantUiState {
    /// Villager profession / display name (default `"Villager"`).
    pub title: String,
    /// Available villager trade recipes.
    pub recipes: Vec<MerchantRecipeUi>,
    /// Index of the currently selected recipe (`0..recipes.len()`).
    pub selected_recipe: usize,
}

impl Default for MerchantUiState {
    fn default() -> Self {
        Self {
            title: "Villager".to_string(),
            recipes: Vec::new(),
            selected_recipe: 0,
        }
    }
}

impl MerchantUiState {
    /// Returns the currently selected recipe, if valid.
    #[inline]
    pub fn current_recipe(&self) -> Option<&MerchantRecipeUi> {
        self.recipes.get(self.selected_recipe)
    }

    /// Returns `true` when the Previous Recipe (`<`) button is enabled (`GuiMerchant.java:62`).
    #[inline]
    pub fn can_select_prev(&self) -> bool {
        !self.recipes.is_empty() && self.selected_recipe > 0
    }

    /// Returns `true` when the Next Recipe (`>`) button is enabled (`GuiMerchant.java:61`).
    #[inline]
    pub fn can_select_next(&self) -> bool {
        !self.recipes.is_empty() && self.selected_recipe + 1 < self.recipes.len()
    }

    /// Applies a [`MerchantAction`] to `selected_recipe` (matching `GuiMerchant.actionPerformed`).
    pub fn apply_action(&mut self, action: MerchantAction) {
        match action {
            MerchantAction::PreviousRecipe => {
                self.selected_recipe = self.selected_recipe.saturating_sub(1);
            }
            MerchantAction::NextRecipe => {
                if !self.recipes.is_empty() {
                    self.selected_recipe = (self.selected_recipe + 1).min(self.recipes.len() - 1);
                }
            }
            MerchantAction::ClickSlot(_) | MerchantAction::ClickOutside => {}
        }
    }
}

/// Interactive click action on a vanilla 1.8.9 `GuiMerchant` (Villager Trade) screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MerchantAction {
    /// Clicked the enabled Previous Recipe (`<`) button at `(17, 23, 12, 19)`.
    PreviousRecipe,
    /// Clicked the enabled Next Recipe (`>`) button at `(147, 23, 12, 19)`.
    NextRecipe,
    /// Clicked one of the 39 container slots (`0..=2` trade slots, `3..=38` player inventory).
    ClickSlot(i16),
    /// Clicked outside the `176×166` container rectangle.
    ClickOutside,
}

fixed_layout!(
    merchant_origin, merchant_slot_at, merchant_slot_pos,
    MERCHANT_SLOT_POSITIONS, CONTAINER_WIDTH, INVENTORY_HEIGHT
);

/// Hit-tests `GuiMerchant` prev/next recipe arrow buttons, trade/inventory slots, and outside area.
pub fn merchant_click_at(
    res: ScaledResolution,
    state: &MerchantUiState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<MerchantAction> {
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;
    let (gui_left, gui_top) = merchant_origin(res);
    if !point_in_rect(mouse_gui_x, mouse_gui_y, gui_left, gui_top, CONTAINER_WIDTH, INVENTORY_HEIGHT) {
        return Some(MerchantAction::ClickOutside);
    }

    let rel_x = mouse_gui_x - gui_left;
    let rel_y = mouse_gui_y - gui_top;

    let (px, py, pw, ph) = MERCHANT_PREV_BUTTON_RECT;
    if point_in_rect(rel_x, rel_y, px, py, pw, ph) {
        return state.can_select_prev().then_some(MerchantAction::PreviousRecipe);
    }

    let (nx, ny, nw, nh) = MERCHANT_NEXT_BUTTON_RECT;
    if point_in_rect(rel_x, rel_y, nx, ny, nw, nh) {
        return state.can_select_next().then_some(MerchantAction::NextRecipe);
    }

    for (idx, &(sx, sy)) in MERCHANT_SLOT_POSITIONS.iter().enumerate() {
        if is_point_in_slot(rel_x, rel_y, sx, sy) {
            return Some(MerchantAction::ClickSlot(idx as i16));
        }
    }
    None
}

/// Builds `GuiMerchant` (Villager Trade, `176×166`) draw batches.
pub fn build_merchant_screen(
    res: ScaledResolution,
    state: &MerchantUiState,
    slots: &[SlotItem],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    Storage::Merchant(state).draw(res, slots, cursor_item, mouse_x_px, mouse_y_px)
}

impl MerchantUiState {
    pub(super) fn draw_recipe(
        &self,
        out: &mut ScreenDrawBatches,
        gui_left: i32,
        gui_top: i32,
        gui_scale: f32,
        mouse_gui: Option<(i32, i32)>,
    ) -> Option<Vec<String>> {
        // The sprite columns encode normal, hovered and disabled states.
        let villager = out.batch_mut(ScreenTexture::Villager);
        for ((x, y, w, h), enabled, v) in [
            (MERCHANT_PREV_BUTTON_RECT, self.can_select_prev(), 19),
            (MERCHANT_NEXT_BUTTON_RECT, self.can_select_next(), 0),
        ] {
            let (left, top) = (gui_left + x, gui_top + y);
            let hovered = mouse_gui.is_some_and(|(mx, my)| point_in_rect(mx, my, left, top, w, h));
            let column = if !enabled { 2 } else { u32::from(hovered) };
            let uv = sprite_uv(176 + column * 12, v, 12, 19);
            push_scaled_textured_rect(villager, left, top, w, h, uv, WHITE, gui_scale);
        }

        let mut recipe_tooltip = None;
        if let Some(recipe) = self.current_recipe() {
            let arrows = [MERCHANT_TOP_ARROW_RECT, MERCHANT_BOTTOM_ARROW_RECT];
            if recipe.is_locked() {
                let cross = out.batch_mut(ScreenTexture::Villager);
                for (x, y, w, h) in arrows {
                    push_scaled_textured_rect(
                        cross, gui_left + x, gui_top + y, w, h, sprite_uv(212, 0, 28, 21), WHITE, gui_scale,
                    );
                }
            }

            // Align each preview with its trading slot and use the same rectangle
            // for its tooltip. Recipes with one input leave the center empty.
            let preview = [Some(&recipe.buy_first), recipe.buy_second.as_ref(), Some(&recipe.sell)]
                .into_iter()
                .zip(MERCHANT_SLOT_POSITIONS.iter())
                .filter_map(|(item, &(x, _))| Some(((x, 24), item?)));
            draw_positioned_items(out, [gui_left, gui_top], preview.clone(), gui_scale, false);

            if let Some((mx, my)) = mouse_gui {
                let (rx, ry) = (mx - gui_left, my - gui_top);
                if let Some((_, item)) = preview.into_iter().find(|&((x, y), item)| {
                    !item.is_empty() && is_point_in_region(rx, ry, x, y, 16, 16)
                }) {
                    recipe_tooltip = Some(item_tooltip_lines(item));
                } else if recipe.is_locked()
                    && arrows.into_iter().any(|(x, y, w, h)| is_point_in_region(rx, ry, x, y, w, h))
                {
                    recipe_tooltip = Some(vec![
                        tr("merchant.deprecated", "Trade something else to unlock!").into_owned(),
                    ]);
                }
            }
        }
        recipe_tooltip
    }
}
