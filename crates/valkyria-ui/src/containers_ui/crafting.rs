//! Crafting Table 3×3 (`GuiCrafting` / `ContainerWorkbench`)

use super::CRAFTING_SLOT_COUNT;
use crate::extra_containers_ui::storage::Storage;
use crate::components::slots::{fill_player_slots, fill_slot_grid, fixed_layout};
use crate::screens::{CONTAINER_WIDTH, INVENTORY_HEIGHT, ScreenDrawBatches, SlotItem};
use crate::vanilla_hud::ScaledResolution;

/// Crafting output, 3×3 inputs, then player inventory and hotbar.
pub const CRAFTING_SLOT_POSITIONS: [(i32, i32); CRAFTING_SLOT_COUNT] = build_crafting_positions();

const fn build_crafting_positions() -> [(i32, i32); CRAFTING_SLOT_COUNT] {
    let mut out = [(0, 0); CRAFTING_SLOT_COUNT];
    out[0] = (124, 35);
    fill_slot_grid(&mut out, 1, (30, 17), 3, 3);
    fill_player_slots(&mut out, 10, 8, 84, 142);
    out
}

fixed_layout!(
    crafting_origin, crafting_slot_at, crafting_slot_pos,
    CRAFTING_SLOT_POSITIONS, CONTAINER_WIDTH, INVENTORY_HEIGHT
);

/// Builds `GuiCrafting` (3×3 Crafting Table) draw batches.
pub fn build_crafting_screen(
    res: ScaledResolution,
    slots: &[SlotItem],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    Storage::Crafting.draw(res, slots, cursor_item, mouse_x_px, mouse_y_px)
}
