use super::EntityRev;
use valkyria_nbt::{ItemStack, item::stack_has_glint};

/// Vanilla 1.8.9 leather dye RGB (`display.color`), pre-computed once on `S04` equipment update.
#[inline]
fn compute_leather_dye_rgb(stack: &ItemStack) -> Option<u32> {
    if !matches!(stack.item_id, 298..=301) {
        return None;
    }
    stack
        .nbt
        .as_ref()
        .and_then(|n| n.get_compound("display"))
        .and_then(|d| d.get_int("color"))
        .map(|c| (c as u32) & 0x00FF_FFFF)
}

/// S04 equipment slots in wire order, from the held item through boots,
/// leggings, chestplate and helmet. Cache appearance when each slot changes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EntityEquipment {
    pub slots: [Option<ItemStack>; 5],
    slot_glint: [bool; 5],
    slot_leather_dye: [Option<u32>; 5],
    pub(crate) rev: EntityRev,
}

impl EntityEquipment {
    pub const SLOT_HELD: usize = 0;
    pub const SLOT_BOOTS: usize = 1;
    pub const SLOT_LEGGINGS: usize = 2;
    pub const SLOT_CHESTPLATE: usize = 3;
    pub const SLOT_HELMET: usize = 4;

    /// Construct an empty equipment array.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply a `S04PacketEntityEquipment` update (`slot` in `0..=4`).
    ///
    /// Returns `true` if `slot` was valid (`0..=4`), or `false` if out of range.
    pub fn set_slot(&mut self, slot: i16, item: Option<ItemStack>) -> bool {
        if !(0..5).contains(&slot) {
            return false;
        }
        let idx = slot as usize;
        let filtered = item.filter(|s| !s.is_empty());
        self.slot_glint[idx] = filtered.as_ref().is_some_and(stack_has_glint);
        self.slot_leather_dye[idx] = filtered.as_ref().and_then(compute_leather_dye_rgb);
        self.slots[idx] = filtered;
        true
    }

    /// Pre-decoded vanilla enchantment glint flag for `slot` (`0..=4`), zero NBT lookup at render time.
    #[inline]
    pub fn slot_glint(&self, slot: usize) -> bool {
        self.slot_glint.get(slot).copied().unwrap_or(false)
    }

    /// Pre-decoded vanilla leather dye RGB for `slot` (`0..=4`), zero NBT lookup at render time.
    #[inline]
    pub fn slot_leather_dye(&self, slot: usize) -> Option<u32> {
        self.slot_leather_dye.get(slot).copied().flatten()
    }

    /// Per-entity monotonic equipment revision stamped by [`ExtendedEntityMap::set_equipment`].
    #[inline]
    pub fn rev(&self) -> u32 {
        self.rev.0
    }

    /// Look up any slot by index (`0..=4`).
    #[inline]
    pub fn get_slot(&self, slot: usize) -> Option<&ItemStack> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    /// Held item (slot `0`).
    #[inline]
    pub fn held_item(&self) -> Option<&ItemStack> {
        self.slots[Self::SLOT_HELD].as_ref()
    }

    /// Boots (slot `1`).
    #[inline]
    pub fn boots(&self) -> Option<&ItemStack> {
        self.slots[Self::SLOT_BOOTS].as_ref()
    }

    /// Leggings (slot `2`).
    #[inline]
    pub fn leggings(&self) -> Option<&ItemStack> {
        self.slots[Self::SLOT_LEGGINGS].as_ref()
    }

    /// Chestplate (slot `3`).
    #[inline]
    pub fn chestplate(&self) -> Option<&ItemStack> {
        self.slots[Self::SLOT_CHESTPLATE].as_ref()
    }

    /// Helmet (slot `4`).
    #[inline]
    pub fn helmet(&self) -> Option<&ItemStack> {
        self.slots[Self::SLOT_HELMET].as_ref()
    }

    /// Return the 4 armor slots in exact vanilla 1.8.9 order: `[boots, leggings, chestplate, helmet]`.
    #[inline]
    pub fn armor_slots(&self) -> [Option<&ItemStack>; 4] {
        [
            self.slots[Self::SLOT_BOOTS].as_ref(),
            self.slots[Self::SLOT_LEGGINGS].as_ref(),
            self.slots[Self::SLOT_CHESTPLATE].as_ref(),
            self.slots[Self::SLOT_HELMET].as_ref(),
        ]
    }

    /// Returns `true` if all 5 equipment slots are empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    /// Clear all 5 equipment slots.
    #[inline]
    pub fn clear(&mut self) {
        self.slots = Default::default();
    }
}
