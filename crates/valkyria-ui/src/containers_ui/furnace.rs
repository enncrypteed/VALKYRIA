//! Furnace (`GuiFurnace` / `ContainerFurnace`)

use super::{FURNACE_SLOT_COUNT, WHITE};
use crate::components::push_scaled_textured_rect;
use crate::extra_containers_ui::storage::Storage;
use crate::components::slots::{fixed_layout, standard_slots};
use crate::quad::UiDrawList;
use crate::screens::{CONTAINER_WIDTH, INVENTORY_HEIGHT, ScreenDrawBatches, SlotItem};
use crate::vanilla_hud::{ScaledResolution, sprite_uv};

/// Input, fuel and output, followed by the player inventory.
pub const FURNACE_SLOT_POSITIONS: [(i32, i32); FURNACE_SLOT_COUNT] =
    standard_slots(&[(56, 17), (56, 53), (116, 35)]);

/// Live animation state for a vanilla 1.8.9 `GuiFurnace`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FurnaceState {
    pub title: String,
    /// Remaining fuel burn ticks (`TileEntityFurnace.furnaceBurnTime`).
    pub burn_time: u16,
    /// Total burn duration of the current fuel item (`TileEntityFurnace.currentItemBurnTime`).
    pub burn_duration: u16,
    /// Elapsed cook ticks on current item (`TileEntityFurnace.cookTime`).
    pub cook_time: u16,
    /// Total cook ticks required (`TileEntityFurnace.totalCookTime`, vanilla default `200`).
    pub total_cook_time: u16,
}

impl Default for FurnaceState {
    fn default() -> Self {
        Self {
            title: "Furnace".to_string(),
            burn_time: 0,
            burn_duration: 200,
            cook_time: 0,
            total_cook_time: 200,
        }
    }
}

impl FurnaceState {
    /// Returns normalized fuel burn progress (`0.0..=1.0`).
    #[inline]
    pub fn burn_ratio(&self) -> f32 {
        if self.burn_time == 0 {
            return 0.0;
        }
        let denom = if self.burn_duration == 0 {
            200
        } else {
            self.burn_duration
        };
        (self.burn_time as f32 / denom as f32).clamp(0.0, 1.0)
    }

    /// Returns normalized cook arrow progress (`0.0..=1.0`).
    #[inline]
    pub fn cook_ratio(&self) -> f32 {
        if self.cook_time == 0 || self.total_cook_time == 0 {
            return 0.0;
        }
        (self.cook_time as f32 / self.total_cook_time as f32).clamp(0.0, 1.0)
    }

    /// Exact `GuiFurnace.getBurnLeftScaled(13)` lit flame height in GUI pixels (`0..=14`).
    #[inline]
    pub fn burn_flame_px(&self) -> i32 {
        if self.burn_time == 0 {
            return 0;
        }
        let denom = if self.burn_duration == 0 {
            200
        } else {
            self.burn_duration as i32
        };
        let k = ((self.burn_time as i32) * 13 / denom).clamp(0, 13);
        k + 1
    }

    /// Exact `GuiFurnace.getCookProgressScaled(24)` filled arrow width in GUI pixels (`0..=24`).
    #[inline]
    pub fn cook_arrow_px(&self) -> i32 {
        if self.cook_time == 0 || self.total_cook_time == 0 {
            return 0;
        }
        ((self.cook_time as i32) * 24 / (self.total_cook_time as i32)).clamp(0, 24)
    }
}

fixed_layout!(
    furnace_origin, furnace_slot_at, furnace_slot_pos,
    FURNACE_SLOT_POSITIONS, CONTAINER_WIDTH, INVENTORY_HEIGHT
);

/// Builds `GuiFurnace` draw batches with animated flame and cook arrow.
pub fn build_furnace_screen(
    res: ScaledResolution,
    state: &FurnaceState,
    slots: &[SlotItem],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    Storage::Furnace(state).draw(res, slots, cursor_item, mouse_x_px, mouse_y_px)
}

impl FurnaceState {
    pub(crate) fn draw_progress(&self, furnace: &mut UiDrawList, gui_left: i32, gui_top: i32, gui_scale: f32) {
        // Crop the flame from the top so its bottom edge stays fixed.
        let flame_h = self.burn_flame_px().clamp(0, 14);
        if flame_h > 0 {
            let v_off = (13 - flame_h).max(0);
            push_scaled_textured_rect(
                furnace,
                gui_left + 56,
                gui_top + 36 + v_off,
                14,
                flame_h,
                sprite_uv(176, v_off as u32, 14, flame_h as u32),
                WHITE,
                gui_scale,
            );
        }

        let arrow_w = self.cook_arrow_px();
        if arrow_w > 0 {
            let draw_w = (arrow_w + 1).min(24);
            push_scaled_textured_rect(
                furnace,
                gui_left + 79,
                gui_top + 34,
                draw_w,
                16,
                sprite_uv(176, 14, draw_w as u32, 16),
                WHITE,
                gui_scale,
            );
        }
    }
}
