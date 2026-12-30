//! Shared geometry for containers with fixed slot positions.
use super::point_in_rect;
use crate::screens::is_point_in_region;
use crate::{CONTAINER_WIDTH, INVENTORY_HEIGHT};
use crate::{OUTSIDE_CONTAINER_SLOT, ScaledResolution, SlotItem, mouse_to_gui};

#[inline]
pub(crate) const fn is_point_in_slot(rel_x: i32, rel_y: i32, slot_x: i32, slot_y: i32) -> bool {
    is_point_in_region(slot_x, slot_y, 16, 16, rel_x, rel_y)
}

#[inline]
pub(crate) const fn centered_origin(res: ScaledResolution, width: i32, height: i32) -> (i32, i32) {
    ((res.scaled_width as i32 - width) / 2, (res.scaled_height as i32 - height) / 2)
}

pub(crate) fn hit_test_fixed_container(
    res: ScaledResolution,
    width: i32,
    height: i32,
    positions: &[(i32, i32)],
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<i16> {
    hit_test_slots(
        mouse_to_gui(res, mouse_x_px, mouse_y_px)?,
        centered_origin(res, width, height),
        width,
        height,
        positions,
    )
}

/// Outside clicks drop the carried item. Padding inside the panel has no target.
pub(crate) fn hit_test_slots(
    (mouse_gui_x, mouse_gui_y): (i32, i32),
    (gui_left, gui_top): (i32, i32),
    width: i32,
    height: i32,
    positions: &[(i32, i32)],
) -> Option<i16> {
    if !point_in_rect(mouse_gui_x, mouse_gui_y, gui_left, gui_top, width, height) {
        return Some(OUTSIDE_CONTAINER_SLOT);
    }

    let rel_x = mouse_gui_x - gui_left;
    let rel_y = mouse_gui_y - gui_top;
    for (idx, &(slot_x, slot_y)) in positions.iter().enumerate() {
        if is_point_in_slot(rel_x, rel_y, slot_x, slot_y) {
            return Some(idx as i16);
        }
    }
    None
}

pub(crate) fn item_tooltip_lines(item: &SlotItem) -> Vec<String> {
    let mut lines = Vec::with_capacity(1 + item.lore.len());
    if item.display_name.is_empty() {
        lines.push(format!("Item #{}", item.item_id));
    } else {
        lines.push(item.display_name.clone());
    }
    lines.extend(item.lore.iter().cloned());
    lines
}

/// Standard 176×166 containers append 27 inventory slots and the nine-slot
/// hotbar after their own inputs and outputs, in network slot order.
pub(crate) const fn standard_slots<const N: usize>(prefix: &[(i32, i32)]) -> [(i32, i32); N] {
    assert!(prefix.len() + 36 == N);
    let mut out = [(0, 0); N];
    let mut i = 0;
    while i < prefix.len() {
        out[i] = prefix[i];
        i += 1;
    }
    fill_player_slots(&mut out, i, 8, 84, 142);
    out
}

/// The protocol lists grid slots left to right, then top to bottom.
pub(crate) const fn fill_slot_grid<const N: usize>(
    slots: &mut [(i32, i32); N],
    start: usize,
    (left, top): (i32, i32),
    columns: usize,
    rows: usize,
) {
    let mut i = 0;
    while i < columns * rows {
        let row = (i / columns) as i32;
        let col = (i % columns) as i32;
        slots[start + i] = (left + col * 18, top + row * 18);
        i += 1;
    }
}

pub(crate) const fn fill_player_slots<const N: usize>(
    slots: &mut [(i32, i32); N],
    start: usize,
    left: i32,
    inventory_y: i32,
    hotbar_y: i32,
) {
    fill_slot_grid(slots, start, (left, inventory_y), 9, 3);
    fill_slot_grid(slots, start + 27, (left, hotbar_y), 9, 1);
}

// Keep each panel's origin, slot hit test and test lookup tied to one
// position table. These functions are also re-exported by the preview UI.
macro_rules! fixed_layout {
    ($origin:ident, $hit:ident, $position:ident, $slots:ident, $width:expr, $height:expr) => {
        #[inline]
        pub const fn $origin(res: $crate::ScaledResolution) -> (i32, i32) {
            $crate::components::slots::centered_origin(res, $width, $height)
        }

        /// Returns a slot index, the outside-drop sentinel or None for panel padding.
        pub fn $hit(res: $crate::ScaledResolution, x_px: f32, y_px: f32) -> Option<i16> {
            $crate::components::slots::hit_test_fixed_container(
                res, $width, $height, &$slots, x_px, y_px,
            )
        }

        #[cfg(test)]
        pub(crate) const fn $position(slot: usize) -> Option<(i32, i32)> {
            if slot < $slots.len() { Some($slots[slot]) } else { None }
        }
    };
}

pub(crate) use fixed_layout;

/// Vanilla `GuiRepair` (Anvil) slot count (`3` anvil + `27` main + `9` hotbar = `39`).
pub const ANVIL_SLOT_COUNT: usize = 39;
/// Left input, right input and output, then the player inventory (ContainerRepair.java:44–47).
pub const ANVIL_SLOT_POSITIONS: [(i32, i32); ANVIL_SLOT_COUNT] =
    standard_slots(&[(27, 47), (76, 47), (134, 47)]);

fixed_layout!(
    anvil_origin, anvil_slot_at, anvil_slot_pos,
    ANVIL_SLOT_POSITIONS, CONTAINER_WIDTH, INVENTORY_HEIGHT
);

/// Vanilla `GuiBrewingStand` slot count (`4` stand + `27` main + `9` hotbar = `40`).
pub const BREWING_SLOT_COUNT: usize = 40;
/// Three bottles and the ingredient, then player slots (ContainerBrewingStand.java:16–19).
pub const BREWING_SLOT_POSITIONS: [(i32, i32); BREWING_SLOT_COUNT] =
    standard_slots(&[(56, 46), (79, 53), (102, 46), (79, 17)]);

fixed_layout!(
    brewing_origin, brewing_slot_at, brewing_slot_pos,
    BREWING_SLOT_POSITIONS, CONTAINER_WIDTH, INVENTORY_HEIGHT
);

/// Vanilla `GuiDispenser` / Dropper slot count (`9` grid + `27` main + `9` hotbar = `45`).
pub const DISPENSER_SLOT_COUNT: usize = 45;
/// The dispenser and dropper share a 3×3 grid before the player slots.
pub const DISPENSER_SLOT_POSITIONS: [(i32, i32); DISPENSER_SLOT_COUNT] = build_dispenser_positions();

const fn build_dispenser_positions() -> [(i32, i32); DISPENSER_SLOT_COUNT] {
    let mut out = [(0, 0); DISPENSER_SLOT_COUNT];
    fill_slot_grid(&mut out, 0, (62, 17), 3, 3);
    fill_player_slots(&mut out, 9, 8, 84, 142);
    out
}

fixed_layout!(
    dispenser_origin, dispenser_slot_at, dispenser_slot_pos,
    DISPENSER_SLOT_POSITIONS, CONTAINER_WIDTH, INVENTORY_HEIGHT
);

/// Vanilla `GuiEnchantment` slot count (`2` table + `27` main + `9` hotbar = `38`).
pub const ENCHANTING_SLOT_COUNT: usize = 38;
/// Item and lapis slots precede the player inventory (ContainerEnchantment.java:45, 56).
pub const ENCHANTING_SLOT_POSITIONS: [(i32, i32); ENCHANTING_SLOT_COUNT] =
    standard_slots(&[(15, 47), (35, 47)]);

fixed_layout!(
    enchanting_origin, enchanting_slot_at, enchanting_slot_pos,
    ENCHANTING_SLOT_POSITIONS, CONTAINER_WIDTH, INVENTORY_HEIGHT
);

/// Vanilla `GuiHopper.ySize` (`133`, `GuiHopper.java:21`).
pub const HOPPER_HEIGHT: i32 = 133;
/// Vanilla `GuiHopper` slot count (`5` hopper + `27` main + `9` hotbar = `41`).
pub const HOPPER_SLOT_COUNT: usize = 41;
/// The five hopper slots precede the player inventory on a shorter panel.
pub const HOPPER_SLOT_POSITIONS: [(i32, i32); HOPPER_SLOT_COUNT] = build_hopper_positions();

const fn build_hopper_positions() -> [(i32, i32); HOPPER_SLOT_COUNT] {
    let mut out = [(0, 0); HOPPER_SLOT_COUNT];
    fill_slot_grid(&mut out, 0, (44, 20), 5, 1);
    fill_player_slots(&mut out, 5, 8, 51, 109);
    out
}

fixed_layout!(
    hopper_origin, hopper_slot_at, hopper_slot_pos,
    HOPPER_SLOT_POSITIONS, CONTAINER_WIDTH, HOPPER_HEIGHT
);
