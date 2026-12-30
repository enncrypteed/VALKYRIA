//! Horse Inventory (`GuiScreenHorseInventory` / `ContainerHorseInventory`)

use super::{
    HORSE_ARMOR_SLOT_POS, HORSE_BASE_SLOT_COUNT, HORSE_CHESTED_SLOT_COUNT, HORSE_CHEST_SLOT_COUNT,
    HORSE_SADDLE_SLOT_POS, WHITE, storage::Storage,
};
use crate::components::push_scaled_textured_rect;
use crate::components::slots::{fill_player_slots, fill_slot_grid, hit_test_fixed_container};
use crate::quad::UiDrawList;
use crate::screens::{CONTAINER_WIDTH, INVENTORY_HEIGHT, ScreenDrawBatches, SlotItem};
use crate::vanilla_hud::{ScaledResolution, sprite_uv};

/// Interactive UI state for vanilla 1.8.9 `GuiScreenHorseInventory` (`176×166`).
///
/// - Slot `0`: Saddle `(8, 18)`
/// - Slot `1`: Armor `(8, 36)` (active when `can_wear_armor` is `true`)
/// - Optional 3×5 donkey/mule chest slots `2..=16` at `(80 + col*18, 18 + row*18)` when `has_chest`
/// - Player main inventory 3×9 at `(8 + col*18, 84 + row*18)`
/// - Player hotbar 1×9 at `(8 + col*18, 142)`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HorseInventoryState {
    /// Container title (default `"Horse"`, e.g. `"Donkey"` or `"Mule"`).
    pub title: String,
    /// Whether this donkey/mule has a chest attached, exposing the 3×5 grid at `(80, 18)`.
    pub has_chest: bool,
    /// Whether this horse can equip horse armor in slot `1` at `(8, 36)`.
    pub can_wear_armor: bool,
}

impl Default for HorseInventoryState {
    fn default() -> Self {
        Self {
            title: "Horse".to_string(),
            has_chest: false,
            can_wear_armor: true,
        }
    }
}

impl HorseInventoryState {
    /// Creates a standard horse inventory state (saddle + armor, no chest).
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a donkey/mule inventory state (no armor slot, optional 3×5 chest).
    pub fn donkey(has_chest: bool) -> Self {
        Self {
            title: "Donkey".to_string(),
            has_chest,
            can_wear_armor: false,
        }
    }

    /// Total number of slots in this horse container (`38` without chest, `53` with chest).
    #[inline]
    pub const fn slot_count(&self) -> usize {
        horse_slot_count(self.has_chest)
    }
}

pub use crate::inventory_origin as horse_origin;

// The optional chest inserts three rows before the player inventory. Slot 1
// keeps its network index even on mounts that cannot wear armor.
const fn positions<const N: usize>(has_chest: bool) -> [(i32, i32); N] {
    let mut slots = [(0, 0); N];
    slots[0] = HORSE_SADDLE_SLOT_POS;
    slots[1] = HORSE_ARMOR_SLOT_POS;
    let mut player_start = 2;
    if has_chest {
        fill_slot_grid(&mut slots, 2, (80, 18), 5, 3);
        player_start += HORSE_CHEST_SLOT_COUNT;
    }
    fill_player_slots(&mut slots, player_start, 8, 84, 142);
    slots
}

const fn layout(has_chest: bool) -> &'static [(i32, i32)] {
    const PLAIN: [(i32, i32); HORSE_BASE_SLOT_COUNT] = positions(false);
    const CHESTED: [(i32, i32); HORSE_CHESTED_SLOT_COUNT] = positions(true);
    if has_chest { &CHESTED } else { &PLAIN }
}

pub const fn horse_slot_count(has_chest: bool) -> usize {
    layout(has_chest).len()
}

pub const fn horse_slot_pos(has_chest: bool, slot: usize) -> Option<(i32, i32)> {
    let slots = layout(has_chest);
    if slot < slots.len() { Some(slots[slot]) } else { None }
}

impl HorseInventoryState {
    pub(super) fn positions(&self) -> &'static [(i32, i32)] {
        layout(self.has_chest)
    }

    pub(super) fn draw_equipment(&self, panel: &mut UiDrawList, x: i32, y: i32, scale: f32) {
        if self.has_chest {
            push_scaled_textured_rect(
                panel, x + 79, y + 17, 90, 54, sprite_uv(0, 166, 90, 54), WHITE, scale,
            );
        }
        if self.can_wear_armor {
            push_scaled_textured_rect(
                panel, x + 7, y + 35, 18, 18, sprite_uv(0, 220, 18, 18), WHITE, scale,
            );
        }
    }
}

/// Hit-tests `GuiScreenHorseInventory` slots (`Some(-999)` outside, `Some(slot)` on slot, `None` in padding).
///
/// Honors `state.has_chest` (15 extra donkey/mule chest slots) and `state.can_wear_armor`
/// (slot 1 is skipped when `false`, matching `ContainerHorseInventory.java:33`).
pub fn horse_slot_at(
    res: ScaledResolution,
    state: &HorseInventoryState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<i16> {
    hit_test_fixed_container(
        res, CONTAINER_WIDTH, INVENTORY_HEIGHT, state.positions(), mouse_x_px, mouse_y_px,
    ).filter(|&slot| slot != 1 || state.can_wear_armor)
}

/// Builds `GuiScreenHorseInventory` (`176×166`) draw batches.
pub fn build_horse_inventory_screen(
    res: ScaledResolution,
    state: &HorseInventoryState,
    slots: &[SlotItem],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    let mut masked;
    let visible_slots = if !state.can_wear_armor && slots.len() > 1 {
        masked = slots[..state.slot_count().min(slots.len())].to_vec();
        masked[1] = SlotItem::default();
        masked.as_slice()
    } else {
        slots
    };
    Storage::Horse(state).draw(res, visible_slots, cursor_item, mouse_x_px, mouse_y_px)
}
