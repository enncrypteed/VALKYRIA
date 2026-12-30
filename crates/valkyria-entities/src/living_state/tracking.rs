//! Track revisions and equipment separately so dropped items can use a compact lookup.
use super::*;

/// Renderer-facing summary kept alongside the complete entity state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DroppedItemFast {
    pub item_id: i16,
    pub damage: i16,
    pub count: u8,
    pub has_glint: bool,
    pub has_visual_nbt: bool,
}

const DROPPED_FAST_DENSE_WINDOW: usize = 8192;

/// Unified client-side container storing per-entity [`EntityExtendedState`],
/// [`EntityEquipment`], and [`RidingTracker`] links with renderer-ready getters.
#[derive(Debug, Clone)]
pub struct ExtendedEntityMap {
    states: FastIntMap<i32, EntityExtendedState>,
    /// 512-byte (4,096-bit) L1-resident exact-presence Bloom filter for `states`:
    /// rejects entities without extended metadata in 1 cycle with zero HashMap probe.
    states_bloom: [u64; 64],
    /// Flat 8-byte/entry L1-resident table for dense entity-ID clusters `[base, base + 8192)`
    /// (zero hashing / zero HashMap probing on 1,750-item TNT craters!).
    dropped_fast_base: i32,
    dropped_fast_dense_count: usize,
    dropped_fast_dense: Vec<Option<DroppedItemFast>>,
    /// Overflow map for outlier entity IDs outside `[dropped_fast_base, +8192)`.
    dropped_items_fast: FastIntMap<i32, DroppedItemFast>,
    equipment: FastIntMap<i32, EntityEquipment>,
    /// 512-byte (4,096-bit) L1-resident exact-presence Bloom filter for `equipment`:
    /// rejects 97%+ of unequipped hub hologram ArmorStands & mobs in 1 cycle with zero HashMap probe.
    equipment_bloom: [u64; 64],
    riding: RidingTracker,
    small_armor_stand_count: u32,
    metadata_version: u64,
    equipment_version: u64,
    next_entity_rev: u32,
}

impl Default for ExtendedEntityMap {
    fn default() -> Self {
        Self {
            states: FastIntMap::default(),
            states_bloom: [0u64; 64],
            dropped_fast_base: 0,
            dropped_fast_dense_count: 0,
            dropped_fast_dense: Vec::new(),
            dropped_items_fast: FastIntMap::default(),
            equipment: FastIntMap::default(),
            equipment_bloom: [0u64; 64],
            riding: RidingTracker::default(),
            small_armor_stand_count: 0,
            metadata_version: 0,
            equipment_version: 0,
            next_entity_rev: 1,
        }
    }
}

impl ExtendedEntityMap {
    /// Create an empty `ExtendedEntityMap`.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of entities with extended state entries.
    #[inline]
    pub fn len(&self) -> usize {
        self.states.len()
    }

    /// Returns `true` if no entity states, equipment, or attachment links are tracked.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
            && self.equipment.is_empty()
            && self.riding.riding_count() == 0
            && self.riding.leash_count() == 0
    }

    /// Clear all state, equipment, and attachment links (e.g. on dimension change / respawn).
    pub fn clear(&mut self) {
        self.states.clear();
        self.states_bloom = [0u64; 64];
        self.dropped_fast_base = 0;
        self.dropped_fast_dense_count = 0;
        self.dropped_fast_dense.clear();
        self.dropped_items_fast.clear();
        self.equipment.clear();
        self.equipment_bloom = [0u64; 64];
        self.riding.clear();
        self.small_armor_stand_count = 0;
        self.metadata_version = self.metadata_version.wrapping_add(1);
        self.equipment_version = self.equipment_version.wrapping_add(1);
    }

    /// Monotonic counter incremented on every extended metadata mutation (`S1C`, spawn, destroy, clear)
    /// so retained nametag caches can skip per-ArmorStand / ItemFrame extended-state lookups in O(1).
    #[inline]
    pub fn metadata_version(&self) -> u64 {
        self.metadata_version
    }

    /// Monotonic counter incremented on every `S04` equipment mutation, destroy, or clear so
    /// stationary ArmorStand/Player/Mob GPU instance caches can validate in O(1).
    #[inline]
    pub fn equipment_version(&self) -> u64 {
        self.equipment_version
    }

    #[inline]
    fn bump_entity_rev(&mut self) -> EntityRev {
        self.next_entity_rev = self.next_entity_rev.wrapping_add(1).max(1);
        EntityRev(self.next_entity_rev)
    }

    /// O(1) Bloom-guarded per-entity metadata revision (`0` when entity has no extended state).
    #[inline]
    pub fn entity_meta_rev(&self, entity_id: i32) -> u32 {
        self.state(entity_id).map_or(0, EntityExtendedState::rev)
    }

    /// O(1) Bloom-guarded per-entity equipment revision (`0` when entity has no equipment).
    #[inline]
    pub fn entity_equip_rev(&self, entity_id: i32) -> u32 {
        self.equipment(entity_id).map_or(0, EntityEquipment::rev)
    }

    #[inline]
    fn rebuild_equipment_bloom(&mut self) {
        self.equipment_bloom = [0u64; 64];
        for &id in self.equipment.keys() {
            let idx = (id as u32) & 4095;
            self.equipment_bloom[(idx >> 6) as usize] |= 1u64 << (idx & 63);
        }
    }

    #[inline]
    fn rebuild_states_bloom(&mut self) {
        self.states_bloom = [0u64; 64];
        for &id in self.states.keys() {
            let idx = (id as u32) & 4095;
            self.states_bloom[(idx >> 6) as usize] |= 1u64 << (idx & 63);
        }
    }

    #[inline]
    fn mark_state_bloom(&mut self, entity_id: i32) {
        let idx = (entity_id as u32) & 4095;
        self.states_bloom[(idx >> 6) as usize] |= 1u64 << (idx & 63);
    }

    #[inline]
    fn remove_dropped_item_fast(&mut self, entity_id: i32) {
        let off = entity_id.wrapping_sub(self.dropped_fast_base) as u32 as usize;
        if off < self.dropped_fast_dense.len()
            && self.dropped_fast_dense[off].take().is_some()
        {
            self.dropped_fast_dense_count = self.dropped_fast_dense_count.saturating_sub(1);
            if self.dropped_fast_dense_count == 0 {
                self.dropped_fast_dense.clear();
            }
        }
        if !self.dropped_items_fast.is_empty() {
            self.dropped_items_fast.remove(&entity_id);
        }
    }

    #[inline]
    fn set_dropped_item_fast_entry(&mut self, entity_id: i32, fast: Option<DroppedItemFast>) {
        let Some(df) = fast else {
            self.remove_dropped_item_fast(entity_id);
            return;
        };
        if self.dropped_fast_dense_count == 0 {
            self.dropped_fast_dense.clear();
            self.dropped_fast_base = entity_id;
        }
        let off = entity_id.wrapping_sub(self.dropped_fast_base) as u32 as usize;
        if off < DROPPED_FAST_DENSE_WINDOW {
            if off >= self.dropped_fast_dense.len() {
                self.dropped_fast_dense.resize(off + 1, None);
            }
            if self.dropped_fast_dense[off].replace(df).is_none() {
                self.dropped_fast_dense_count += 1;
            }
            if !self.dropped_items_fast.is_empty() {
                self.dropped_items_fast.remove(&entity_id);
            }
        } else {
            self.dropped_items_fast.insert(entity_id, df);
        }
    }

    #[inline]
    fn extract_dropped_item_fast(state: &EntityExtendedState) -> Option<DroppedItemFast> {
        let st = state.dropped_item.as_ref()?;
        let has_visual_nbt = st.nbt.is_some()
            && matches!(st.item_id, 298..=301 | 373 | 397 | 401 | 402 | 425);
        Some(DroppedItemFast {
            item_id: st.item_id,
            damage: st.damage,
            count: st.count.max(1),
            has_glint: state.dropped_item_glint,
            has_visual_nbt,
        })
    }

    #[inline]
    fn is_state_small_armor_stand(state: &EntityExtendedState) -> bool {
        state.armor_stand().is_some_and(|st| st.is_small)
    }

    /// Returns `true` if at least one tracked ArmorStand currently has `is_small == true`.
    ///
    /// Allows O(1) bypass of `state(entity_id)` lookups across hundreds of lobby hologram
    /// ArmorStands when no small ArmorStands exist in the world.
    #[inline]
    pub fn has_small_armor_stands(&self) -> bool {
        self.small_armor_stand_count > 0
    }

    /// Register (or reset) an entity with its [`EntityKind`] on spawn
    /// (`S0C`, `S0E`, `S0F`, `S11`), initializing vanilla mob defaults.
    pub fn register_entity(&mut self, entity_id: i32, kind: EntityKind) -> &mut EntityExtendedState {
        let rev = self.bump_entity_rev();
        let mut state = EntityExtendedState::for_kind(kind);
        state.rev = rev;
        state.horse_rng = JavaLcg::new(1i64 + i64::from(entity_id));
        self.remove_dropped_item_fast(entity_id);
        if let Some(prev) = self.states.insert(entity_id, state)
            && Self::is_state_small_armor_stand(&prev)
        {
            self.small_armor_stand_count = self.small_armor_stand_count.saturating_sub(1);
        }
        self.mark_state_bloom(entity_id);
        self.metadata_version = self.metadata_version.wrapping_add(1);
        self.states.get_mut(&entity_id).expect("just inserted")
    }

    /// Remove all extended state, equipment, and riding/leash references for destroyed entities
    /// (`S13PacketDestroyEntities`).
    pub fn destroy_entities(&mut self, ids: &[i32]) {
        let mut equip_removed = false;
        let mut state_removed = false;
        for &id in ids {
            if let Some(prev) = self.states.remove(&id) {
                state_removed = true;
                if Self::is_state_small_armor_stand(&prev) {
                    self.small_armor_stand_count = self.small_armor_stand_count.saturating_sub(1);
                }
            }
            self.remove_dropped_item_fast(id);
            if self.equipment.remove(&id).is_some() {
                equip_removed = true;
            }
            self.riding.remove_entity(id);
        }
        if equip_removed {
            self.rebuild_equipment_bloom();
            self.equipment_version = self.equipment_version.wrapping_add(1);
        }
        if state_removed {
            self.rebuild_states_bloom();
            self.metadata_version = self.metadata_version.wrapping_add(1);
        }
    }

    /// Apply a batch of `S1CPacketEntityMetadata` entries to `entity_id`.
    ///
    /// Creates a default [`EntityExtendedState`] if `entity_id` was not previously registered.
    pub fn apply_metadata(&mut self, entity_id: i32, entries: &[MetadataEntry]) {
        if self.state(entity_id).is_some_and(|s| entries.iter().all(|e| s.already_applied(e))) {
            return;
        }
        let rev = self.bump_entity_rev();
        let fast = {
            let state = self.states.entry(entity_id).or_default();
            state.rev = rev;
            let was_small = Self::is_state_small_armor_stand(state);
            state.apply_metadata(entries);
            let now_small = Self::is_state_small_armor_stand(state);
            if now_small != was_small {
                if now_small {
                    self.small_armor_stand_count = self.small_armor_stand_count.saturating_add(1);
                } else {
                    self.small_armor_stand_count = self.small_armor_stand_count.saturating_sub(1);
                }
            }
            Self::extract_dropped_item_fast(state)
        };
        self.mark_state_bloom(entity_id);
        self.metadata_version = self.metadata_version.wrapping_add(1);
        self.set_dropped_item_fast_entry(entity_id, fast);
    }

    /// Apply a batch of `S1CPacketEntityMetadata` entries with an explicit [`EntityKind`].
    pub fn apply_metadata_with_kind(
        &mut self,
        entity_id: i32,
        kind: &EntityKind,
        entries: &[MetadataEntry],
    ) {
        let rev = self.bump_entity_rev();
        let fast_opt = {
            let state = self.states.entry(entity_id).or_insert_with(|| {
                let mut s = EntityExtendedState::for_kind(kind.clone());
                s.horse_rng = JavaLcg::new(1i64 + i64::from(entity_id));
                s
            });
            state.rev = rev;
            let was_small = Self::is_state_small_armor_stand(state);
            state.apply_metadata_for_kind(kind, entries);
            let now_small = Self::is_state_small_armor_stand(state);
            if now_small != was_small {
                if now_small {
                    self.small_armor_stand_count = self.small_armor_stand_count.saturating_add(1);
                } else {
                    self.small_armor_stand_count = self.small_armor_stand_count.saturating_sub(1);
                }
            }
            matches!(kind, EntityKind::Item).then(|| Self::extract_dropped_item_fast(state))
        };
        self.mark_state_bloom(entity_id);
        self.metadata_version = self.metadata_version.wrapping_add(1);
        if let Some(fast) = fast_opt {
            self.set_dropped_item_fast_entry(entity_id, fast);
        }
    }

    /// Apply a `S04PacketEntityEquipment` update (`slot` in `0..=4`).
    ///
    /// Returns `false` if `slot` is outside `0..=4`.
    pub fn set_equipment(&mut self, entity_id: i32, slot: i16, item: Option<ItemStack>) -> bool {
        if !(0..5).contains(&slot) {
            return false;
        }
        let rev = self.bump_entity_rev();
        let equip = self.equipment.entry(entity_id).or_default();
        equip.rev = rev;
        let ok = equip.set_slot(slot, item);
        if equip.is_empty() {
            self.equipment.remove(&entity_id);
            self.rebuild_equipment_bloom();
        } else {
            let idx = (entity_id as u32) & 4095;
            self.equipment_bloom[(idx >> 6) as usize] |= 1u64 << (idx & 63);
        }
        self.equipment_version = self.equipment_version.wrapping_add(1);
        ok
    }

    /// Decode and apply a `S19PacketEntityStatus` packet, returning the decoded [`EntityStatusEvent`]
    /// for downstream particle and sound systems.
    pub fn apply_status(&mut self, entity_id: i32, status: i8) -> EntityStatusEvent {
        let event = EntityStatusEvent::from_status_byte(status);
        let rev = self.bump_entity_rev();
        let state = self.states.entry(entity_id).or_default();
        state.rev = rev;
        state.apply_status_event(event);
        // A hop can begin between ticks while the previous pose is retained.
        if event == EntityStatusEvent::RabbitJump {
            self.metadata_version = self.metadata_version.wrapping_add(1);
        }
        self.mark_state_bloom(entity_id);
        event
    }

    /// Apply a `S1BPacketEntityAttach` packet (`leash = false` for riding, `leash = true` for lead).
    #[inline]
    pub fn apply_attach(&mut self, entity_id: i32, vehicle_id: i32, leash: bool) {
        self.riding.apply_attach(entity_id, vehicle_id, leash);
    }

    /// Advance all tracked entities' status animation timers by one 20 Hz tick.
    pub fn tick_all(&mut self) {
        for state in self.states.values_mut() {
            state.tick();
        }
    }

    // Direct state / sub-structure lookups

    #[inline]
    pub fn state(&self, entity_id: i32) -> Option<&EntityExtendedState> {
        let idx = (entity_id as u32) & 4095;
        if (self.states_bloom[(idx >> 6) as usize] & (1u64 << (idx & 63))) == 0 {
            return None;
        }
        self.states.get(&entity_id)
    }

    #[inline]
    pub fn state_mut(&mut self, entity_id: i32) -> Option<&mut EntityExtendedState> {
        let idx = (entity_id as u32) & 4095;
        if (self.states_bloom[(idx >> 6) as usize] & (1u64 << (idx & 63))) == 0 {
            return None;
        }
        let rev = self.bump_entity_rev();
        let state = self.states.get_mut(&entity_id)?;
        state.rev = rev;
        Some(state)
    }

    #[inline]
    pub fn equipment(&self, entity_id: i32) -> Option<&EntityEquipment> {
        let idx = (entity_id as u32) & 4095;
        if (self.equipment_bloom[(idx >> 6) as usize] & (1u64 << (idx & 63))) == 0 {
            return None;
        }
        self.equipment.get(&entity_id)
    }

    #[inline]
    pub fn riding(&self) -> &RidingTracker {
        &self.riding
    }

    // Clean renderer-facing getters

    /// Effective visual scale for `entity_id` (`0.5` for babies & small armor stands,
    /// `slime_size` for slimes & magma cubes, `1.0` otherwise).
    #[inline]
    pub fn effective_scale(&self, entity_id: i32) -> f32 {
        self.states
            .get(&entity_id)
            .map(EntityExtendedState::effective_scale)
            .unwrap_or(1.0)
    }

    /// Effective `(width, height)` hitbox dimensions for `entity_id`, accounting for baby `0.5x`,
    /// Slime/MagmaCube `0.51000005 * size`, Wither Skeleton, Elder Guardian, and small/marker ArmorStand.
    #[inline]
    pub fn effective_dimensions(&self, entity_id: i32) -> Option<(f32, f32)> {
        self.states
            .get(&entity_id)
            .and_then(EntityExtendedState::effective_dimensions)
    }

    /// Custom name tag for `entity_id`, if set and non-empty.
    #[inline]
    pub fn custom_name(&self, entity_id: i32) -> Option<&str> {
        self.states
            .get(&entity_id)
            .and_then(EntityExtendedState::custom_name)
    }

    /// Returns `true` if `entity_id`'s name tag should always render.
    #[inline]
    pub fn always_show_name_tag(&self, entity_id: i32) -> bool {
        self.states
            .get(&entity_id)
            .is_some_and(|s| s.always_show_name_tag)
    }

    /// Held item (`S04PacketEntityEquipment` slot `0`) for `entity_id`.
    #[inline]
    pub fn held_item(&self, entity_id: i32) -> Option<&ItemStack> {
        self.equipment
            .get(&entity_id)
            .and_then(EntityEquipment::held_item)
    }

    /// Armor slots `[boots, leggings, chestplate, helmet]` (`S04` slots `1..=4`) for `entity_id`.
    #[inline]
    pub fn armor_slots(&self, entity_id: i32) -> [Option<&ItemStack>; 4] {
        self.equipment
            .get(&entity_id)
            .map(EntityEquipment::armor_slots)
            .unwrap_or([None, None, None, None])
    }

    /// Returns `true` if `entity_id` has the `DataWatcher` invisible flag (`0x20`) set.
    #[inline]
    pub fn is_invisible(&self, entity_id: i32) -> bool {
        self.states.get(&entity_id).is_some_and(|s| s.invisible)
    }

    /// Returns `true` if `entity_id` has the `DataWatcher` on-fire flag (`0x01`) set.
    #[inline]
    pub fn is_on_fire(&self, entity_id: i32) -> bool {
        self.states.get(&entity_id).is_some_and(|s| s.on_fire)
    }

    /// Returns `true` if `entity_id` has the `DataWatcher` sneaking flag (`0x02`) set.
    #[inline]
    pub fn is_sneaking(&self, entity_id: i32) -> bool {
        self.states.get(&entity_id).is_some_and(|s| s.sneaking)
    }

    /// Returns `true` if `entity_id` has the `DataWatcher` sprinting flag (`0x08`) set.
    #[inline]
    pub fn is_sprinting(&self, entity_id: i32) -> bool {
        self.states.get(&entity_id).is_some_and(|s| s.sprinting)
    }

    /// Returns `true` if `entity_id` has the `DataWatcher` using-item flag (`0x10`) set.
    #[inline]
    pub fn is_using_item(&self, entity_id: i32) -> bool {
        self.states.get(&entity_id).is_some_and(|s| s.using_item)
    }

    /// O(1) L1-resident dropped-item summary lookup (`8` bytes/entry flat dense slab for
    /// clustered entity IDs, seamlessly falling back to `dropped_items_fast` for outlier IDs!).
    #[inline]
    pub fn dropped_item_fast(&self, entity_id: i32) -> Option<DroppedItemFast> {
        let off = entity_id.wrapping_sub(self.dropped_fast_base) as u32 as usize;
        if off < self.dropped_fast_dense.len()
            && let Some(df) = self.dropped_fast_dense[off]
        {
            return Some(df);
        }
        if self.dropped_items_fast.is_empty() {
            return None;
        }
        self.dropped_items_fast.get(&entity_id).copied()
    }

    /// Dropped `ItemStack` for an `EntityItem` (`DataWatcher` index `10`).
    #[inline]
    pub fn dropped_item(&self, entity_id: i32) -> Option<&ItemStack> {
        self.states
            .get(&entity_id)
            .and_then(|s| s.dropped_item.as_ref())
    }

    /// Displayed `ItemStack` inside an `EntityItemFrame` (`Object(71)`, `DataWatcher` index `8`).
    #[inline]
    pub fn item_frame_item(&self, entity_id: i32) -> Option<&ItemStack> {
        self.states
            .get(&entity_id)
            .and_then(|s| s.item_frame_item.as_ref())
    }

    /// Item rotation `0..=7` inside an `EntityItemFrame` (`Object(71)`, `DataWatcher` index `9`).
    #[inline]
    pub fn item_frame_rotation(&self, entity_id: i32) -> u8 {
        self.states
            .get(&entity_id)
            .map(|s| s.item_frame_rotation)
            .unwrap_or(0)
    }

    /// Health integer of an `EntityEnderCrystal` (`Object(51)`, `DataWatcher` index `8`).
    #[inline]
    pub fn ender_crystal_health(&self, entity_id: i32) -> Option<i32> {
        self.states
            .get(&entity_id)
            .map(|s| s.ender_crystal_health)
    }

    /// Firework `ItemStack` payload of an `EntityFireworkRocket` (`Object(76)`, `DataWatcher` index `8`).
    #[inline]
    pub fn firework_item(&self, entity_id: i32) -> Option<&ItemStack> {
        self.states
            .get(&entity_id)
            .and_then(|s| s.firework_item.as_ref())
    }

    /// Vehicle entity ID that `entity_id` is currently riding, if any.
    #[inline]
    pub fn vehicle_of(&self, entity_id: i32) -> Option<i32> {
        self.riding.vehicle_of(entity_id)
    }

    /// Leash holder entity ID for `entity_id`, if leashed.
    #[inline]
    pub fn leash_holder_of(&self, entity_id: i32) -> Option<i32> {
        self.riding.leash_holder_of(entity_id)
    }

    /// Synced health value for `entity_id`, if tracked.
    #[inline]
    pub fn health(&self, entity_id: i32) -> Option<f32> {
        self.states.get(&entity_id).map(|s| s.health)
    }

    /// Active potion swirl color (`0x00RRGGBB`, `0` if none).
    #[inline]
    pub fn potion_effect_color(&self, entity_id: i32) -> u32 {
        self.states
            .get(&entity_id)
            .map(|s| s.potion_effect_color)
            .unwrap_or(0)
    }

    /// Number of arrows stuck in `entity_id`'s model.
    #[inline]
    pub fn stuck_arrow_count(&self, entity_id: i32) -> u8 {
        self.states
            .get(&entity_id)
            .map(|s| s.stuck_arrow_count)
            .unwrap_or(0)
    }

    /// Decoded `EntityHorse` metadata (`DW 16/19/20/21/22`) for `entity_id`, if it is a horse.
    #[inline]
    pub fn horse(&self, entity_id: i32) -> Option<&HorseMetadata> {
        self.states
            .get(&entity_id)
            .and_then(EntityExtendedState::horse)
    }

    /// Propagate decoded `DataWatcher` flags (`burning`, `invisible`, `sneaking`, `sprinting`,
    /// `using_item`, `custom_name`, `custom_name_visible`, `is_baby`), synced held item ID,
    /// and resized `(width, height)` hitboxes (baby `0.5x`, Slime/MagmaCube `0.51000005 * size`,
    /// small/marker ArmorStand, Wither Skeleton, Elder Guardian) onto every matching
    /// [`crate::TrackedEntity`] in `store`.
    pub fn sync_to_entity_store(&self, store: &mut crate::EntityStore) {
        store.sync_all_metadata(|entity| self.sync_fields(entity));
    }

    /// S1C and S49 affect a single tracked entity. Keep the full pass for
    /// ticking animations and callers that directly mutate extended states.
    pub fn sync_entity(&self, store: &mut crate::EntityStore, id: i32) {
        store.sync_metadata(id, |entity| self.sync_fields(entity));
    }

    /// Update attachment flags without overwriting fields supplied by NBT.
    pub fn sync_attachment(&self, store: &mut crate::EntityStore, id: i32) {
        store.sync_metadata(id, |entity| self.sync_attachment_flags(entity));
    }

    fn sync_attachment_flags(&self, entity: &mut crate::TrackedEntity) -> bool {
        let riding = self.riding.is_riding(entity.id);
        let ridden = self.riding.is_ridden(entity.id);
        let changed = entity.is_riding != riding || entity.is_ridden != ridden;
        entity.is_riding = riding;
        entity.is_ridden = ridden;
        changed
    }

    fn sync_fields(&self, entity: &mut crate::TrackedEntity) -> bool {
        let mut changed = self.sync_attachment_flags(entity);
        if let Some(state) = self.state(entity.id) {
            changed |= entity.burning != state.on_fire
                || entity.sneaking != state.sneaking
                || entity.sprinting != state.sprinting
                || entity.using_item != state.using_item
                || entity.invisible != state.invisible
                || entity.custom_name_visible != state.always_show_name_tag
                || entity.is_baby != state.is_baby
                || entity.is_dead != state.dead;
            entity.burning = state.on_fire;
            entity.sneaking = state.sneaking;
            entity.sprinting = state.sprinting;
            entity.using_item = state.using_item;
            entity.invisible = state.invisible;
            if entity.custom_name != state.custom_name {
                entity.custom_name.clone_from(&state.custom_name);
                changed = true;
            }
            entity.custom_name_visible = state.always_show_name_tag;
            entity.is_baby = state.is_baby;
            entity.is_dead = state.dead;
            if let Some(dragon) = &mut entity.dragon {
                changed |= dragon.no_ai != state.no_ai;
                dragon.no_ai = state.no_ai;
            }
            if let MobMetadata::WitherSkull(ws) = &state.mob_data {
                changed |= entity.wither_skull_invulnerable != ws.invulnerable;
                entity.wither_skull_invulnerable = ws.invulnerable;
            }

            let dims = state.effective_dimensions().unwrap_or_else(|| {
                match &state.mob_data {
                    MobMetadata::Slime(slime) => {
                        let s = slime.hitbox_size();
                        (s, s)
                    }
                    MobMetadata::Skeleton(skeleton) if skeleton.is_wither() => (0.72, 2.535),
                    MobMetadata::Guardian(guardian) if guardian.is_elder() => (1.9975, 1.9975),
                    MobMetadata::ArmorStand(stand) => {
                        if stand.is_marker {
                            (0.0, 0.0)
                        } else {
                            default_dimensions(&entity.kind)
                        }
                    }
                    _ => {
                        let (w, h) = default_dimensions(&entity.kind);
                        if state.is_baby {
                            (w * 0.5, h * 0.5)
                        } else {
                            (w, h)
                        }
                    }
                }
            });
            if (entity.width, entity.height) != dims {
                entity.set_size(dims.0, dims.1);
                changed = true;
            }
        }

        if let Some(equip) = self.equipment(entity.id) {
            let held = equip.held_item().map(|s| s.item_id).unwrap_or(0);
            changed |= entity.held_item_id != held;
            entity.held_item_id = held;
        }
        changed
    }
}
