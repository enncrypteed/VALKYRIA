//! Apply DataWatcher updates, including the side effects of mob-specific entries.
use super::*;

// A mismatched DataWatcher type must leave the previous value in place.
fn assign<T>(target: &mut T, decoded: Option<T>) {
    if let Some(value) = decoded {
        *target = value;
    }
}

fn owner_name(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

impl EntityExtendedState {
    /// Decode and apply `DataWatcher` index `0` flags byte.
    #[inline]
    pub fn apply_flags(&mut self, raw: i8) {
        let b = raw as u8;
        self.on_fire = (b & 0x01) != 0;
        self.sneaking = (b & 0x02) != 0;
        self.sprinting = (b & 0x08) != 0;
        self.using_item = (b & 0x10) != 0;
        self.invisible = (b & 0x20) != 0;
    }

    // Only skip fields whose decode consists solely of these assignments.
    // Kind-specific entries may also trigger timers, flags and animation transitions.
    pub(super) fn already_applied(&self, entry: &MetadataEntry) -> bool {
        match (entry.index, &entry.value) {
            (0, MetadataValue::Byte(b)) => {
                self.on_fire == (b & 1 != 0)
                    && self.sneaking == (b & 2 != 0)
                    && self.sprinting == (b & 8 != 0)
                    && self.using_item == (b & 16 != 0)
                    && self.invisible == (b & 32 != 0)
            }
            (1, MetadataValue::Short(air)) => self.air_ticks == *air,
            (2, MetadataValue::String(name)) => {
                self.custom_name.as_deref() == (!name.is_empty()).then_some(name.as_str())
            }
            (3, MetadataValue::Byte(show)) => self.always_show_name_tag == (*show != 0),
            (4, MetadataValue::Byte(silent)) => self.silent == (*silent != 0),
            (6, MetadataValue::Float(hp)) if self.kind.as_ref().is_some_and(is_living_entity_kind) => {
                self.health_received && self.health.to_bits() == hp.to_bits()
            }
            _ => false,
        }
    }

    /// Apply a slice of `DataWatcher` entries using the state's currently known [`EntityKind`].
    pub fn apply_metadata(&mut self, entries: &[MetadataEntry]) {
        for entry in entries {
            self.apply_entry(entry);
        }
    }

    /// Apply a slice of `DataWatcher` entries with an explicit [`EntityKind`].
    pub fn apply_metadata_for_kind(&mut self, kind: &EntityKind, entries: &[MetadataEntry]) {
        self.set_kind(kind.clone());
        self.apply_metadata(entries);
    }

    /// Apply a single `DataWatcher` entry according to vanilla 1.8.9 index semantics.
    pub fn apply_entry(&mut self, entry: &MetadataEntry) {
        // Universal base `Entity` indices (`0..=4`) shared by every entity class.
        match entry.index {
            0 => {
                if let Some(flags) = entry.value.as_byte() {
                    self.apply_flags(flags);
                }
                return;
            }
            1 => {
                if let Some(air) = entry.value.as_short() {
                    self.air_ticks = air;
                }
                return;
            }
            2 => {
                if let Some(name) = entry.value.as_str() {
                    self.custom_name = if name.is_empty() {
                        None
                    } else {
                        Some(name.to_owned())
                    };
                }
                return;
            }
            3 => {
                if let Some(v) = entry.value.as_byte() {
                    self.always_show_name_tag = v != 0;
                }
                return;
            }
            4 => {
                if let Some(v) = entry.value.as_byte() {
                    self.silent = v != 0;
                }
                return;
            }
            _ => {}
        }

        // `EntityLivingBase` indices (`6..=9`): ONLY apply to living entities
        // (`EntityPlayer`, `EntityLiving` mobs, and `EntityArmorStand`).
        // Non-living objects reuse indices `8` and `9` for different types/meanings
        // (ItemFrame item/rotation, EnderCrystal health, FireworkRocket item).
        if (6..=9).contains(&entry.index) && self.kind.as_ref().is_some_and(is_living_entity_kind) {
            match entry.index {
                6 => {
                    if let Some(hp) = entry.value.as_float() {
                        self.health = hp;
                        self.health_received = true;
                    }
                }
                7 => assign(
                    &mut self.potion_effect_color,
                    entry.value.as_int().map(|color| (color as u32) & 0x00FF_FFFF),
                ),
                8 => assign(&mut self.ambient_potion, entry.value.as_byte().map(|ambient| ambient != 0)),
                9 => assign(
                    &mut self.stuck_arrow_count,
                    entry.value.as_byte().map(|arrows| arrows.max(0) as u8),
                ),
                _ => {}
            }
            return;
        }

        // Polymorphic indices (`8..=22`), dispatched by EntityKind
        match self.kind.as_ref() {
            Some(EntityKind::Item | EntityKind::Object(OBJECT_ID_ITEM)) => {
                if entry.index == 10
                    && let MetadataValue::ItemStack(stack) = &entry.value
                {
                    self.dropped_item_glint = stack.as_ref().is_some_and(stack_has_glint);
                    self.dropped_item = stack.clone();
                }
            }
            Some(EntityKind::Object(OBJECT_ID_ITEM_FRAME)) => match entry.index {
                8 => {
                    if let MetadataValue::ItemStack(stack) = &entry.value {
                        self.item_frame_glint = stack.as_ref().is_some_and(stack_has_glint);
                        self.item_frame_item = stack.clone();
                    }
                }
                9 => assign(
                    &mut self.item_frame_rotation,
                    entry.value.as_byte().map(|rot| rot.rem_euclid(8) as u8),
                ),
                _ => {}
            },
            Some(EntityKind::Object(OBJECT_ID_ENDER_CRYSTAL)) => {
                if entry.index == 8
                    && let Some(hp) = entry.value.as_int()
                {
                    self.ender_crystal_health = hp;
                }
            }
            Some(EntityKind::Object(OBJECT_ID_FIREWORK_ROCKET)) => {
                if entry.index == 8
                    && let MetadataValue::ItemStack(stack) = &entry.value
                {
                    self.firework_item = stack.clone();
                }
            }
            Some(EntityKind::Object(OBJECT_ID_ARMOR_STAND) | EntityKind::Mob(mob_id::ARMOR_STAND)) => {
                self.apply_armor_stand_entry(entry);
            }
            Some(EntityKind::Object(OBJECT_ID_ARROW)) => {
                if entry.index == 16
                    && let Some(flags) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::Arrow(ArrowMetadata {
                        critical: (flags & 0x01) != 0,
                    });
                }
            }
            Some(EntityKind::Object(OBJECT_ID_WITHER_SKULL)) => {
                if entry.index == 10
                    && let Some(flag) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::WitherSkull(WitherSkullMetadata {
                        invulnerable: flag == 1,
                    });
                }
            }
            Some(EntityKind::Object(OBJECT_ID_BOAT)) => {
                if !matches!(self.mob_data, MobMetadata::Boat(_)) {
                    self.mob_data = MobMetadata::Boat(BoatMetadata::default());
                }
                if let MobMetadata::Boat(b) = &mut self.mob_data {
                    match entry.index {
                        17 => assign(&mut b.time_since_hit, entry.value.as_int()),
                        18 => assign(&mut b.forward_direction, entry.value.as_int()),
                        19 => assign(&mut b.damage_taken, entry.value.as_float()),
                        _ => {}
                    }
                }
            }
            Some(EntityKind::Object(OBJECT_ID_MINECART)) => {
                if !matches!(self.mob_data, MobMetadata::Minecart(_)) {
                    self.mob_data = MobMetadata::Minecart(MinecartMetadata::default());
                }
                if let MobMetadata::Minecart(m) = &mut self.mob_data {
                    match entry.index {
                        16 => assign(&mut m.furnace_powered, entry.value.as_byte().map(|v| v != 0)),
                        17 => assign(&mut m.shaking_power, entry.value.as_int()),
                        18 => assign(&mut m.shaking_direction, entry.value.as_int()),
                        19 => assign(&mut m.damage_taken, entry.value.as_float()),
                        20 => assign(&mut m.display_block_state, entry.value.as_int()),
                        21 => assign(&mut m.display_block_offset, entry.value.as_int()),
                        22 => assign(&mut m.show_display_block, entry.value.as_byte().map(|v| v != 0)),
                        23 => assign(&mut m.command, entry.value.as_str().map(str::to_owned)),
                        24 => assign(&mut m.last_output, entry.value.as_str().map(str::to_owned)),
                        _ => {}
                    }
                }
            }
            Some(EntityKind::Player { .. }) => {
                self.apply_player_entry(entry);
            }
            Some(EntityKind::Mob(mob_type)) => {
                let mob_type = *mob_type;
                self.apply_mob_entry(mob_type, entry);
            }
            // Fallback when metadata arrives without a registered EntityKind:
            // handle unambiguous value-typed entries (ItemStack on 10, Rotations on 11..=16,
            // negative age byte on 12).
            None
            | Some(EntityKind::Object(_))
            | Some(EntityKind::XpOrb)
            | Some(EntityKind::Painting { .. })
            | Some(EntityKind::Lightning) => {
                match (entry.index, &entry.value) {
                    (10, MetadataValue::ItemStack(stack)) => {
                        self.dropped_item_glint = stack.as_ref().is_some_and(stack_has_glint);
                        self.dropped_item = stack.clone();
                    }
                    (11..=16, MetadataValue::Rotations(_)) => {
                        self.apply_armor_stand_entry(entry);
                    }
                    (12, MetadataValue::Byte(age)) => {
                        self.age_raw = *age;
                        self.is_baby = *age < 0;
                    }
                    _ => {}
                }
            }
        }
    }

    fn apply_armor_stand_entry(&mut self, entry: &MetadataEntry) {
        if !matches!(self.mob_data, MobMetadata::ArmorStand(_)) {
            self.mob_data = MobMetadata::ArmorStand(ArmorStandMetadata::default());
        }
        let MobMetadata::ArmorStand(stand) = &mut self.mob_data else {
            return;
        };
        match entry.index {
            10 => {
                if let Some(flags) = entry.value.as_byte() {
                    stand.apply_flags(flags);
                }
            }
            11 => assign(&mut stand.head_rotation, entry.value.as_rotations()),
            12 => assign(&mut stand.body_rotation, entry.value.as_rotations()),
            13 => assign(&mut stand.left_arm_rotation, entry.value.as_rotations()),
            14 => assign(&mut stand.right_arm_rotation, entry.value.as_rotations()),
            15 => assign(&mut stand.left_leg_rotation, entry.value.as_rotations()),
            16 => assign(&mut stand.right_leg_rotation, entry.value.as_rotations()),
            _ => {}
        }
    }

    fn apply_player_entry(&mut self, entry: &MetadataEntry) {
        if !matches!(self.mob_data, MobMetadata::Player(_)) {
            self.mob_data = MobMetadata::Player(PlayerMetadata::default());
        }
        let MobMetadata::Player(player) = &mut self.mob_data else {
            return;
        };
        match entry.index {
            10 => assign(&mut player.skin_parts, entry.value.as_byte().map(|mask| mask as u8)),
            17 => assign(&mut player.absorption_hearts, entry.value.as_float()),
            18 => assign(&mut player.score, entry.value.as_int()),
            _ => {}
        }
    }

    fn apply_mob_entry(&mut self, mob_type: u8, entry: &MetadataEntry) {
        // EntityLiving.entityInit(): index 15 = NoAI byte (`EntityLiving.java:123`)
        if entry.index == 15 {
            if let Some(v) = entry.value.as_byte() {
                self.no_ai = v != 0;
            }
            return;
        }

        // Ageable mobs: index 12 < 0 -> baby (scale 0.5)
        if entry.index == 12 && is_ageable_mob(mob_type) {
            if let Some(age) = entry.value.as_byte() {
                self.age_raw = age;
                self.is_baby = age < 0;
            }
            return;
        }

        // Zombie & Zombie Pigman: index 12 == 1 -> baby (scale 0.5)
        if matches!(mob_type, mob_id::ZOMBIE | mob_id::PIG_ZOMBIE) {
            if !matches!(self.mob_data, MobMetadata::Zombie(_)) {
                self.mob_data = MobMetadata::Zombie(ZombieMetadata::default());
            }
            match entry.index {
                12 => {
                    if let Some(v) = entry.value.as_byte() {
                        self.age_raw = v;
                        self.is_baby = v != 0;
                    }
                }
                13 => {
                    if let Some(v) = entry.value.as_byte()
                        && let MobMetadata::Zombie(z) = &mut self.mob_data
                    {
                        z.is_villager = v != 0;
                    }
                }
                14 => {
                    if let Some(v) = entry.value.as_byte()
                        && let MobMetadata::Zombie(z) = &mut self.mob_data
                    {
                        z.is_converting = v != 0;
                    }
                }
                _ => {}
            }
            return;
        }

        match mob_type {
            mob_id::SHEEP => {
                if entry.index == 16
                    && let Some(raw) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::Sheep(SheepMetadata::from_byte(raw));
                }
            }
            mob_id::CREEPER => {
                if !matches!(self.mob_data, MobMetadata::Creeper(_)) {
                    self.mob_data = MobMetadata::Creeper(CreeperMetadata::default());
                }
                if let MobMetadata::Creeper(c) = &mut self.mob_data {
                    match entry.index {
                        16 => assign(&mut c.state, entry.value.as_byte()),
                        17 => assign(&mut c.powered, entry.value.as_byte().map(|powered| powered == 1)),
                        18 => assign(&mut c.ignited, entry.value.as_byte().map(|ignited| ignited != 0)),
                        _ => {}
                    }
                }
            }
            mob_id::SLIME | mob_id::MAGMA_CUBE => {
                if entry.index == 16
                    && let Some(size) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::Slime(SlimeMetadata {
                        size: size.max(1) as u8,
                    });
                }
            }
            mob_id::VILLAGER => {
                if entry.index == 16
                    && let Some(prof) = entry.value.as_int()
                {
                    self.mob_data = MobMetadata::Villager(VillagerMetadata {
                        profession: prof.clamp(0, 4) as u8,
                    });
                }
            }
            mob_id::WOLF => {
                if !matches!(self.mob_data, MobMetadata::Wolf(_)) {
                    self.mob_data = MobMetadata::Wolf(WolfMetadata::default());
                }
                if let MobMetadata::Wolf(w) = &mut self.mob_data {
                    match entry.index {
                        16 => {
                            if let Some(raw) = entry.value.as_byte() {
                                let b = raw as u8;
                                w.sitting = (b & 0x01) != 0;
                                w.angry = (b & 0x02) != 0;
                                w.tamed = (b & 0x04) != 0;
                            }
                        }
                        17 => assign(&mut w.owner, entry.value.as_str().map(owner_name)),
                        18 => assign(&mut w.wolf_health, entry.value.as_float()),
                        19 => assign(&mut w.begging, entry.value.as_byte().map(|beg| beg == 1)),
                        20 => assign(
                            &mut w.collar_color,
                            entry.value.as_byte().map(|color| (color as u8) & 0x0F),
                        ),
                        _ => {}
                    }
                }
            }
            mob_id::HORSE => {
                if !matches!(self.mob_data, MobMetadata::Horse(_)) {
                    self.mob_data = MobMetadata::Horse(HorseMetadata::default());
                }
                if let MobMetadata::Horse(h) = &mut self.mob_data {
                    match entry.index {
                        16 => assign(&mut h.flags, entry.value.as_int().map(|flags| flags as u32)),
                        19 => {
                            if let Some(ty) =
                                entry.value.as_byte().or_else(|| entry.value.as_int().map(|v| v as i8))
                            {
                                h.horse_type = HorseType::from_id(ty as u8);
                            }
                        }
                        20 => assign(&mut h.variant, entry.value.as_int()),
                        21 => assign(&mut h.owner, entry.value.as_str().map(owner_name)),
                        22 => assign(&mut h.armor, entry.value.as_int().map(HorseArmor::from_id)),
                        _ => {}
                    }
                }
            }
            mob_id::ENDERMAN => {
                if !matches!(self.mob_data, MobMetadata::Enderman(_)) {
                    self.mob_data = MobMetadata::Enderman(EndermanMetadata::default());
                }
                if let MobMetadata::Enderman(e) = &mut self.mob_data {
                    match entry.index {
                        16 => assign(&mut e.carried_block_id, entry.value.as_short()),
                        17 => assign(
                            &mut e.carried_block_data,
                            entry.value.as_byte().map(|data| data as u8),
                        ),
                        18 => assign(
                            &mut e.screaming,
                            entry.value.as_byte().map(|screaming| screaming != 0),
                        ),
                        _ => {}
                    }
                }
            }
            mob_id::SKELETON => {
                if !matches!(self.mob_data, MobMetadata::Skeleton(_)) {
                    self.mob_data = MobMetadata::Skeleton(SkeletonMetadata::default());
                }
                if entry.index == 13
                    && let Some(ty) = entry.value.as_byte()
                    && let MobMetadata::Skeleton(s) = &mut self.mob_data
                {
                    s.skeleton_type = ty.max(0) as u8;
                }
            }
            mob_id::GUARDIAN => {
                if !matches!(self.mob_data, MobMetadata::Guardian(_)) {
                    self.mob_data = MobMetadata::Guardian(GuardianMetadata::default());
                }
                let mut reset_target_id = None;
                if let MobMetadata::Guardian(g) = &mut self.mob_data {
                    match entry.index {
                        16 => assign(&mut g.flags, entry.value.as_int()),
                        17 => {
                            if let Some(target_id) = entry.value.as_int() {
                                g.targeted_entity_id = target_id;
                                reset_target_id = Some(target_id);
                            }
                        }
                        _ => {}
                    }
                }
                // Exact `EntityGuardian.onDataWatcherUpdate(17)` (`EntityGuardian.java:183-186`):
                // reset beam charge timer whenever DW 17 updates.
                if let Some(target_id) = reset_target_id {
                    self.guardian_attack_time = 0;
                    self.guardian_last_target_id = target_id;
                }
            }
            mob_id::PIG => {
                if entry.index == 16
                    && let Some(v) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::Pig(PigMetadata { saddled: v != 0 });
                }
            }
            mob_id::OCELOT => {
                if !matches!(self.mob_data, MobMetadata::Ocelot(_)) {
                    self.mob_data = MobMetadata::Ocelot(OcelotMetadata::default());
                }
                if let MobMetadata::Ocelot(o) = &mut self.mob_data {
                    match entry.index {
                        16 => {
                            if let Some(raw) = entry.value.as_byte() {
                                let b = raw as u8;
                                o.sitting = (b & 0x01) != 0;
                                o.tamed = (b & 0x04) != 0;
                            }
                        }
                        17 => assign(&mut o.owner, entry.value.as_str().map(owner_name)),
                        18 => assign(&mut o.cat_type, entry.value.as_byte().map(|ty| ty as u8)),
                        _ => {}
                    }
                }
            }
            mob_id::RABBIT => {
                if entry.index == 18
                    && let Some(ty) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::Rabbit(RabbitMetadata {
                        rabbit_type: ty as u8,
                    });
                }
            }
            mob_id::BAT => {
                if entry.index == 16
                    && let Some(v) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::Bat(BatMetadata {
                        hanging: (v & 0x01) != 0,
                    });
                }
            }
            mob_id::BLAZE => {
                if entry.index == 16
                    && let Some(v) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::Blaze(BlazeMetadata {
                        on_fire_attack: (v & 0x01) != 0,
                    });
                }
            }
            mob_id::GHAST => {
                if entry.index == 16
                    && let Some(v) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::Ghast(GhastMetadata { attacking: v != 0 });
                }
            }
            mob_id::SPIDER | mob_id::CAVE_SPIDER => {
                if entry.index == 16
                    && let Some(v) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::Spider(SpiderMetadata {
                        climbing: (v & 0x01) != 0,
                    });
                }
            }
            mob_id::WITCH => {
                if entry.index == 21
                    && let Some(v) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::Witch(WitchMetadata {
                        aggressive: v == 1,
                    });
                }
            }
            mob_id::IRON_GOLEM => {
                if entry.index == 16
                    && let Some(v) = entry.value.as_byte()
                {
                    self.mob_data = MobMetadata::IronGolem(IronGolemMetadata {
                        player_created: (v & 0x01) != 0,
                    });
                }
            }
            mob_id::WITHER => {
                if !matches!(self.mob_data, MobMetadata::Wither(_)) {
                    self.mob_data = MobMetadata::Wither(WitherMetadata::default());
                }
                if let MobMetadata::Wither(w) = &mut self.mob_data {
                    match entry.index {
                        17 => {
                            if let Some(id) = entry.value.as_int() {
                                w.watched_targets[0] = id;
                            }
                        }
                        18 => {
                            if let Some(id) = entry.value.as_int() {
                                w.watched_targets[1] = id;
                            }
                        }
                        19 => {
                            if let Some(id) = entry.value.as_int() {
                                w.watched_targets[2] = id;
                            }
                        }
                        20 => assign(&mut w.invul_time, entry.value.as_int()),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}
