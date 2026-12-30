use std::collections::HashMap;

use valkyria_core::BlockPos;
use valkyria_nbt::{ItemStack, NbtCompound, NbtTag};

use crate::*;

pub(crate) use valkyria_nbt::snbt::parse_snbt_compound;

/// Apply parsed TileEntity NBT (`NbtCompound`) to block `bid` at `(dim, pos)` for `/blockdata` and `/setblock`.
/// Returns `true` if `bid` is a valid vanilla 1.8.9 TileEntity data holder block.
pub(super) fn apply_tile_entity_nbt(
    dimension: i32,
    pos: BlockPos,
    block_id: u16,
    tag: &NbtCompound,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
    next_entity_id: &mut i32,
) -> bool {
    let key = (dimension as i8, pos);
    let apply_items = |world: &mut ServerWorld, size: usize| {
        if let Some(items_list) = tag.get_list("Items") {
            let inv = world.get_or_init_tile_inventory_in_dim(dimension, pos, size);
            for itag in items_list {
                let NbtTag::Compound(ic) = itag else {
                    continue;
                };
                let Some(slot_idx) = nbt_get_number(ic, "Slot").map(|v| v as usize) else {
                    continue;
                };
                if slot_idx < inv.len()
                    && let Some(stack) = parse_item_stack_from_nbt(ic)
                {
                    inv[slot_idx] = Some(stack);
                }
            }
        }
    };

    let ok = match block_id {
        137 => {
            if let Some(cmd_str) = tag.get_string("Command") {
                let track = nbt_get_bool(tag, "TrackOutput").unwrap_or(true);
                world.command_blocks.insert(key, (cmd_str.to_string(), track));
            }
            if let Some(sc) = nbt_get_number(tag, "SuccessCount") {
                let entry = world
                    .command_block_meta
                    .entry(key)
                    .or_insert_with(|| (0, String::new()));
                entry.0 = sc as i32;
            }
            if let Some(lo) = tag.get_string("LastOutput") {
                let entry = world
                    .command_block_meta
                    .entry(key)
                    .or_insert_with(|| (0, String::new()));
                entry.1 = lo.to_string();
            }
            true
        }
        63 | 68 => {
            let entry = world.sign_lines.entry(key).or_insert_with(|| {
                [
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                ]
            });
            for (i, key_name) in ["Text1", "Text2", "Text3", "Text4"].iter().enumerate() {
                if let Some(t) = tag.get_string(key_name) {
                    entry[i] = t.to_string();
                }
            }
            let lines = entry.clone();
            broadcast_dim(players, dimension, &pkt_update_sign(pos, &lines));
            true
        }
        61 | 62 => {
            {
                let fst = world.furnaces.entry(key).or_default();
                if let Some(bt) = nbt_get_number(tag, "BurnTime") {
                    fst.burn_time = bt as i16;
                }
                if let Some(ct) = nbt_get_number(tag, "CookTime") {
                    fst.cook_time = ct as i16;
                }
                if let Some(ctt) = nbt_get_number(tag, "CookTimeTotal") {
                    fst.total_cook_time = (ctt as i16).max(1);
                }
            }
            apply_items(world, 3);
            true
        }
        84 => {
            if let Some(rc) = tag.get_compound("RecordItem")
                && let Some(stack) = parse_item_stack_from_nbt(rc)
            {
                world.jukeboxes.insert(key, stack.item_id);
                world.jukebox_record_items.insert(key, stack);
                propagate_redstone_in_dim(dimension, pos, world, players, next_entity_id);
            } else if let Some(rec) = nbt_get_number(tag, "Record") {
                let rec_id = rec as i16;
                world.jukeboxes.insert(key, rec_id);
                world
                    .jukebox_record_items
                    .insert(key, ItemStack::new(rec_id, 1, 0));
                propagate_redstone_in_dim(dimension, pos, world, players, next_entity_id);
            }
            true
        }
        54 | 146 => {
            apply_items(world, 27);
            update_comparators_around_in_dim(dimension, pos, world, players);
            true
        }
        23 | 158 => {
            apply_items(world, 9);
            update_comparators_around_in_dim(dimension, pos, world, players);
            true
        }
        154 => {
            apply_items(world, 5);
            update_comparators_around_in_dim(dimension, pos, world, players);
            true
        }
        117 => {
            apply_items(world, 4);
            if let Some(bt) = nbt_get_number(tag, "BrewTime") {
                let ing_id = world
                    .tile_inventories
                    .get(&key)
                    .and_then(|inv| inv.get(3))
                    .and_then(|s| s.as_ref())
                    .map(|s| (s.item_id << 4) | (s.damage & 0x0F))
                    .unwrap_or(0);
                let bst = world.brewing_stands.entry(key).or_default();
                bst.brew_time = bt as i16;
                if bst.brew_time > 0 && ing_id != 0 {
                    bst.ingredient_id = ing_id;
                }
            }
            true
        }
        138 => {
            let b = world.beacons.entry(key).or_default();
            if let Some(lvl) = nbt_get_number(tag, "Levels") {
                b.levels = lvl as i16;
            }
            if let Some(p) = nbt_get_number(tag, "Primary") {
                b.primary = p as i32;
            }
            if let Some(s) = nbt_get_number(tag, "Secondary") {
                b.secondary = s as i32;
            }
            true
        }
        25 => {
            if let Some(note) = nbt_get_number(tag, "note") {
                world.note_pitches.insert(key, (note as u8) % 25);
            }
            true
        }
        // Other valid vanilla 1.8.9 TileEntity holder blocks
        52 | 116 | 119 | 130 | 140 | 144 | 149 | 150 | 151 | 176 | 177 | 178 => true,
        _ => false,
    };
    if ok {
        if matches!(
            block_id,
            23 | 54 | 61 | 62 | 116 | 117 | 137 | 138 | 146 | 154 | 158
        ) && let Some(cname) = tag.get_string("CustomName")
        {
            if cname.is_empty() {
                world.tile_custom_names.remove(&key);
            } else {
                world.tile_custom_names.insert(key, cname.to_string());
            }
        }
        if matches!(block_id, 23 | 54 | 61 | 62 | 117 | 138 | 146 | 154 | 158)
            && let Some(lock) = tag.get_string("Lock")
        {
            if lock.is_empty() {
                world.tile_locks.remove(&key);
            } else {
                world.tile_locks.insert(key, lock.to_string());
            }
        }
        world.mark_chunk_dirty_at(dimension as i8, pos);
    }
    ok
}

/// Apply parsed Entity NBT (`NbtCompound`) to a [`ServerMob`] for `/entitydata` and `/summon`.
pub(super) fn apply_mob_nbt(
    mob: &mut ServerMob,
    extra: &mut MobExtraState,
    tag: &NbtCompound,
    players: &HashMap<u64, ConnectedPlayer>,
) {
    let meid = mob.entity_id;
    if let Some(disabled) = nbt_get_bool(tag, "NoAI") {
        mob.no_ai = disabled;
        broadcast_dim(players, mob.dimension, &pkt_entity_metadata_byte(meid, 15, u8::from(disabled)));
    }
    if let Some(hp) = nbt_get_number(tag, "HealF").or_else(|| nbt_get_number(tag, "Health")) {
        mob.hp = (hp as f32).max(1.0);
        broadcast_dim(players, mob.dimension, &pkt_entity_metadata_health(meid, mob.hp));
    }
    if let Some(age) = nbt_get_number(tag, "Age") {
        let age_i = age as i32;
        if age_i < 0 {
            mob.growth_ticks = age_i;
            mob.is_baby = true;
            mob.breed_cooldown = 0;
        } else {
            mob.growth_ticks = 0;
            mob.is_baby = false;
            mob.breed_cooldown = age_i.min(i32::from(u16::MAX)) as u16;
        }
        let age_byte = if mob.is_baby {
            if mob.mob_type == 54 || mob.mob_type == 57 {
                1
            } else {
                -1
            }
        } else {
            0
        };
        broadcast_dim(players, mob.dimension, &pkt_entity_metadata_age(meid, age_byte));
    } else if let Some(is_baby) = nbt_get_bool(tag, "IsBaby") {
        mob.is_baby = is_baby;
        mob.growth_ticks = if is_baby { -24_000 } else { 0 };
        let age_byte = if is_baby {
            if mob.mob_type == 54 || mob.mob_type == 57 {
                1
            } else {
                -1
            }
        } else {
            0
        };
        broadcast_dim(players, mob.dimension, &pkt_entity_metadata_age(meid, age_byte));
    }
    if let Some(in_love) = nbt_get_number(tag, "InLove") {
        mob.in_love_ticks = (in_love as i32).clamp(0, i32::from(u16::MAX)) as u16;
    }
    if let Some(rt) = nbt_get_number(tag, "RabbitType")
        && mob.mob_type == 101
    {
        mob.rabbit_type = (rt as i32).clamp(0, 99) as u8;
        broadcast_dim(
            players,
            mob.dimension,
            &pkt_entity_metadata_byte(meid, 18, mob.rabbit_type),
        );
    }
    if let Some(sit) = nbt_get_bool(tag, "Sitting") {
        mob.sitting = sit;
        if mob.mob_type == 95 || mob.mob_type == 98 {
            broadcast_dim(
                players,
                mob.dimension,
                &pkt_entity_metadata_tameable(
                    meid,
                    mob.tamed,
                    mob.sitting,
                    mob.owner_uuid.as_deref(),
                ),
            );
        }
    }
    if let Some(chunk) = nbt_get_number(tag, "CollarColor") {
        mob.collar_color = (chunk as u8) & 0x0F;
        if mob.mob_type == 95 {
            broadcast_dim(
                players,
                mob.dimension,
                &pkt_entity_metadata_wolf_collar(meid, mob.collar_color),
            );
        }
    }
    if let Some(always_show) = nbt_get_bool(tag, "CustomNameVisible") {
        mob.custom_name_visible = always_show;
    }
    if let Some(cname) = tag.get_string("CustomName") {
        mob.custom_name = Some(cname.to_string());
        broadcast_dim(
            players,
            mob.dimension,
            &pkt_entity_metadata_custom_name_visible(meid, cname, mob.custom_name_visible),
        );
    } else if tag.get("CustomNameVisible").is_some()
        && let Some(ref cname) = mob.custom_name
    {
        broadcast_dim(
            players,
            mob.dimension,
            &pkt_entity_metadata_custom_name_visible(meid, cname, mob.custom_name_visible),
        );
    }
    if let Some(fire) = nbt_get_number(tag, "Fire") {
        mob.fire_ticks = fire as i16;
        mob.burning_synced = mob.fire_ticks > 0;
        let flags = compute_mob_entity_flags(mob, Some(extra));
        extra.entity_flags_synced = flags;
        broadcast_dim(
            players,
            mob.dimension,
            &pkt_entity_metadata_flags(meid, flags),
        );
    }
    if let Some(persist) = nbt_get_bool(tag, "PersistenceRequired") {
        mob.persistent = persist;
    }
    let send = |packet: WirePacket| broadcast_dim(players, mob.dimension, &packet);
    match mob.mob_type {
        50 => {
            if let Some(charged) = nbt_get_bool(tag, "powered") {
                extra.creeper_charged = charged;
                send(pkt_entity_metadata_byte(meid, 17, u8::from(charged)));
            }
        }
        51 => {
            if let Some(kind) = nbt_get_number(tag, "SkeletonType") {
                let wither = kind as i32 == 1;
                extra.skeleton_type_explicit = true;
                extra.is_wither_skeleton = wither;
                mob.kind = if wither {
                    valkyria_nbt::commands_and_loot::MobKind::WitherSkeleton
                } else {
                    valkyria_nbt::commands_and_loot::MobKind::Skeleton
                };
                send(pkt_entity_metadata_byte(meid, 13, u8::from(wither)));
                // Replace a default weapon, never a custom item or enchantment.
                let (old, new) = if wither { (261, 272) } else { (272, 261) };
                if extra.equipment[0].as_ref() == Some(&ItemStack::new(old, 1, 0)) {
                    extra.equipment[0] = Some(ItemStack::new(new, 1, 0));
                    send(pkt_entity_equipment(meid, 0, extra.equipment[0].as_ref()));
                }
            }
        }
        54 => {
            if let Some(villager) = nbt_get_bool(tag, "IsVillager") {
                extra.is_zombie_villager = villager;
                send(pkt_entity_metadata_byte(meid, 13, u8::from(villager)));
            }
        }
        90 | 100 => {
            if let Some(saddle) = nbt_get_bool(tag, "Saddle") {
                mob.saddled = saddle;
                if mob.mob_type == 90 {
                    send(pkt_entity_metadata_pig_saddled(meid, saddle));
                }
            }
        }
        91 => {
            let color = nbt_get_number(tag, "Color");
            let sheared = nbt_get_bool(tag, "Sheared");
            if let Some(value) = color {
                mob.sheep_color = (value as u8) & 15;
            }
            if let Some(value) = sheared {
                mob.sheared = value;
            }
            if color.is_some() || sheared.is_some() {
                send(pkt_entity_metadata_sheep(meid, mob.sheep_color, mob.sheared));
            }
        }
        98 => {
            if let Some(cat) = nbt_get_number(tag, "CatType") {
                mob.cat_type = (cat as u8).min(3);
                send(pkt_entity_metadata_byte(meid, 18, mob.cat_type));
            }
        }
        120 => {
            if let Some(profession) = nbt_get_number(tag, "Profession") {
                extra.horse_variant = (profession as i32).rem_euclid(5);
                send(pkt_md_int(meid, 16, extra.horse_variant));
            }
        }
        _ => {}
    }
}

/// Build an NBT snapshot of a TileEntity at `(dim, pos)` for `/testforblock ... <dataTag>`.
pub(super) fn snapshot_tile_entity_nbt(dimension: i32, pos: BlockPos, block_id: u16, world: &ServerWorld) -> NbtCompound {
    let mut compound = NbtCompound::new();
    let key = (dimension as i8, pos);
    compound.set_int("x", pos.x);
    compound.set_int("y", pos.y);
    compound.set_int("z", pos.z);
    if let Some(name) = world.tile_custom_names.get(&key) {
        compound.set_string("CustomName", name);
    }
    if let Some(lock) = world.tile_locks.get(&key) {
        compound.set_string("Lock", lock);
    }
    if let Some(inv) = world.tile_inventories.get(&key) {
        let mut items = Vec::new();
        for (idx, slot) in inv.iter().enumerate() {
            if let Some(st) = slot {
                let mut item_tag = NbtCompound::new();
                item_tag.set_byte("Slot", idx as i8);
                item_tag.set_short("id", st.item_id);
                item_tag.set_byte("Count", st.count as i8);
                item_tag.set_short("Damage", st.damage);
                if let Some(ref tag) = st.nbt {
                    item_tag.set_compound("tag", tag.clone());
                }
                items.push(NbtTag::Compound(item_tag));
            }
        }
        compound.set_list("Items", items);
    }
    match block_id {
        137 => {
            if let Some((cmd, track)) = world.command_blocks.get(&key) {
                compound.set_string("Command", cmd);
                compound.set_bool("TrackOutput", *track);
            }
            if let Some((sc, lo)) = world.command_block_meta.get(&key) {
                compound.set_int("SuccessCount", *sc);
                compound.set_string("LastOutput", lo);
            }
        }
        63 | 68 => {
            if let Some(lines) = world.sign_lines.get(&key) {
                compound.set_string("Text1", &lines[0]);
                compound.set_string("Text2", &lines[1]);
                compound.set_string("Text3", &lines[2]);
                compound.set_string("Text4", &lines[3]);
            }
        }
        61 | 62 => {
            if let Some(f) = world.furnaces.get(&key) {
                compound.set_short("BurnTime", f.burn_time);
                compound.set_short("CookTime", f.cook_time);
                compound.set_short("CookTimeTotal", f.total_cook_time);
            }
        }
        117 => {
            if let Some(b) = world.brewing_stands.get(&key) {
                compound.set_short("BrewTime", b.brew_time);
            }
        }
        138 => {
            if let Some(b) = world.beacons.get(&key) {
                compound.set_int("Levels", i32::from(b.levels));
                compound.set_int("Primary", i32::from(b.primary));
                compound.set_int("Secondary", i32::from(b.secondary));
            }
        }
        84 => {
            if let Some(&rec) = world.jukeboxes.get(&key) {
                compound.set_int("Record", i32::from(rec));
            }
        }
        _ => {}
    }
    compound
}

/// Build an NBT snapshot of an entity for `/testfor <selector> [dataTag]`.
pub(super) fn snapshot_entity_nbt(
    ent: ResolvedEntity,
    world: &ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) -> NbtCompound {
    let mut compound = NbtCompound::new();
    match ent {
        ResolvedEntity::Player(cid) => {
            if let Some(p) = players.get(&cid) {
                compound.set_int("playerGameType", i32::from(p.gamemode));
                compound.set_float("Health", p.health);
                compound.set_int("foodLevel", p.food);
                compound.set_int("XpLevel", p.xp_level);
                compound.set_int("SelectedItemSlot", i32::from(p.held_slot));
                compound.set_bool("OnGround", p.on_ground);
                compound.set_int("Dimension", p.dimension);
                let mut inv_list = Vec::new();
                for (idx, slot) in p.inventory.iter().enumerate() {
                    if let Some(st) = slot {
                        let inv_slot: Option<i8> = match idx {
                            36..=44 => Some((idx - 36) as i8),
                            9..=35 => Some(idx as i8),
                            8 => Some(100),
                            7 => Some(101),
                            6 => Some(102),
                            5 => Some(103),
                            _ => None,
                        };
                        if let Some(snum) = inv_slot {
                            let mut item_tag = NbtCompound::new();
                            item_tag.set_byte("Slot", snum);
                            item_tag.set_short("id", st.item_id);
                            item_tag.set_byte("Count", st.count as i8);
                            item_tag.set_short("Damage", st.damage);
                            if let Some(ref tag) = st.nbt {
                                item_tag.set_compound("tag", tag.clone());
                            }
                            inv_list.push(NbtTag::Compound(item_tag));
                        }
                    }
                }
                compound.set_list("Inventory", inv_list);
            }
        }
        ResolvedEntity::Mob(eid) => {
            if let Some(m) = world.mobs.iter().find(|m| m.entity_id == eid) {
                compound.set_float("Health", m.hp);
                compound.set_bool("OnGround", m.on_ground);
                compound.set_bool("NoAI", m.no_ai);
                compound.set_int("Dimension", m.dimension);
                if let Some(ref cn) = m.custom_name {
                    compound.set_string("CustomName", cn);
                }
                compound.set_bool("CustomNameVisible", m.custom_name_visible);
                compound.set_bool("PersistenceRequired", m.persistent);
                compound.set_bool("Saddle", m.saddled);
                compound.set_bool("Sheared", m.sheared);
                compound.set_byte("Color", m.sheep_color as i8);
                compound.set_int("CatType", i32::from(m.cat_type));
                compound.set_int("RabbitType", i32::from(m.rabbit_type));
                compound.set_int("Age", if m.is_baby { -24000 } else { 0 });
                if let Some(ex) = world.mob_extra.get(&eid) {
                    compound.set_bool("powered", ex.creeper_charged);
                    compound.set_byte("SkeletonType", i8::from(ex.is_wither_skeleton));
                    compound.set_bool("IsVillager", ex.is_zombie_villager);
                    if m.mob_type == 120 {
                        compound.set_int("Profession", ex.horse_variant);
                    }
                    compound.set_int("Size", i32::from(ex.slime_size));
                    compound.set_bool("CanPickUpLoot", ex.can_pick_up_loot);
                    compound.set_bool("Elder", ex.is_elder);
                }
            }
        }
        ResolvedEntity::ArmorStand(eid) => {
            if let Some(a) = world.armor_stands.iter().find(|a| a.entity_id == eid) {
                compound.set_bool("Small", a.small);
                compound.set_bool("ShowArms", a.show_arms);
                compound.set_bool("NoBasePlate", a.no_base_plate);
                compound.set_bool("Marker", a.marker);
                compound.set_bool("Invisible", a.invisible);
                compound.set_bool("NoGravity", a.no_gravity);
                compound.set_int("DisabledSlots", a.disabled_slots);
            }
        }
        ResolvedEntity::Item(eid) => {
            if let Some(it) = world.dropped_items.iter().find(|i| i.entity_id == eid) {
                let mut item_tag = NbtCompound::new();
                item_tag.set_short("id", it.stack.item_id);
                item_tag.set_byte("Count", it.stack.count as i8);
                item_tag.set_short("Damage", it.stack.damage);
                if let Some(ref tag) = it.stack.nbt {
                    item_tag.set_compound("tag", tag.clone());
                }
                compound.set_compound("Item", item_tag);
                compound.set_short("PickupDelay", it.pickup_delay as i16);
            }
        }
        ResolvedEntity::PrimedTnt(eid) => {
            if let Some(t) = world.primed_tnts.iter().find(|t| t.entity_id == eid) {
                compound.set_byte("Fuse", t.fuse as i8);
            }
        }
        _ => {}
    }
    compound
}


pub(crate) fn parse_gamemode(s: &str) -> Option<u8> {
    match s.to_ascii_lowercase().as_str() {
        "0" | "s" | "survival" => Some(0),
        "1" | "c" | "creative" => Some(1),
        "2" | "a" | "adventure" => Some(2),
        "3" | "sp" | "spectator" => Some(3),
        _ => None,
    }
}

pub(crate) fn gamemode_name(gm: u8) -> &'static str {
    match gm & 0x03 {
        0 => "Survival Mode",
        1 => "Creative Mode",
        2 => "Adventure Mode",
        3 => "Spectator Mode",
        _ => "Survival Mode",
    }
}

pub(crate) fn parse_time_value(s: &str) -> Option<i64> {
    match s.to_ascii_lowercase().as_str() {
        "day" => Some(1_000),
        "noon" => Some(6_000),
        "night" => Some(13_000),
        "midnight" => Some(18_000),
        other => other.parse::<i64>().ok().filter(|&v| v >= 0),
    }
}

pub(crate) fn parse_coord(s: &str, current: f64) -> Option<f64> {
    if let Some(rest) = s.strip_prefix('~') {
        if rest.is_empty() {
            Some(current)
        } else {
            rest.parse::<f64>().ok().map(|d| current + d)
        }
    } else {
        s.parse::<f64>().ok()
    }
}

/// `CommandBase.parseCoordinate(base, arg, centerBlock)`:
/// integer absolute X/Z coordinates without a decimal point are centered by `+0.5`.
pub(crate) fn parse_tp_coord(s: &str, current: f64, center_int: bool) -> Option<f64> {
    let val = parse_coord(s, current)?;
    if center_int && !s.starts_with('~') && !s.contains('.') {
        Some(val + 0.5)
    } else {
        Some(val)
    }
}

/// Reverse the 1.8.9 registry once. Item names take precedence over their
/// block equivalents (bed, wheat, doors) except for the legacy brick alias.
struct CommandNames {
    blocks: std::collections::BTreeMap<&'static str, u16>,
    items: std::collections::BTreeMap<&'static str, i16>,
}

static COMMAND_NAMES: std::sync::LazyLock<CommandNames> = std::sync::LazyLock::new(|| {
    use valkyria_nbt::item_name;

    let mut names = CommandNames {
        blocks: Default::default(),
        items: Default::default(),
    };
    for id in 0i16..=197 {
        let name = item_name(id);
        names.blocks.insert(name, id as u16);
        // Block-only command names, including technical and powered states.
        if !matches!(
            id,
            0 | 34 | 36 | 55 | 60 | 62 | 63 | 68 | 74 | 75 | 90 | 93 | 94 | 104 | 105
                | 119 | 124 | 132 | 141 | 142 | 149 | 150 | 176 | 177
        ) {
            names.items.insert(name, id);
        }
    }
    // ID 426 is unassigned. The music discs occupy a separate range.
    for id in (256..=425).chain(427..=431).chain(2256..=2267) {
        names.items.insert(item_name(id), id);
    }
    for (alias, id) in [
        ("oak_planks", 5),
        ("oak_log", 17),
        ("oak_leaves", 18),
        ("powered_rail", 27),
        ("dandelion", 37),
        ("poppy", 38),
        ("brick", 45),
        ("oak_fence", 85),
        ("oak_fence_gate", 107),
        ("slime_block", 165),
    ] {
        names.blocks.insert(alias, id as u16);
        names.items.insert(alias, id);
    }
    names.blocks.extend([
        ("oak_door", 64),
        ("repeater", 93),
        ("comparator", 149),
    ]);
    names.items.extend([
        ("brick_item", 336),
        ("clay_brick", 336),
        ("steak", 364),
        ("empty_map", 395),
        ("firework_rocket", 401),
    ]);
    names
});

fn command_name(s: &str) -> String {
    s.strip_prefix("minecraft:").unwrap_or(s).to_ascii_lowercase()
}

pub(crate) fn parse_item_id(s: &str) -> Option<i16> {
    if let Ok(num) = s.parse::<i16>()
        && num > 0
    {
        return Some(num);
    }
    COMMAND_NAMES.items.get(command_name(s).as_str()).copied()
}

pub(crate) fn parse_block_id(s: &str) -> Option<u16> {
    if let Ok(num) = s.parse::<u16>()
        && num <= 255
    {
        return Some(num);
    }
    COMMAND_NAMES.blocks.get(command_name(s).as_str()).copied()
}

pub(crate) fn parse_difficulty(s: &str) -> Option<u8> {
    match s.to_ascii_lowercase().as_str() {
        "0" | "p" | "peaceful" => Some(0),
        "1" | "e" | "easy" => Some(1),
        "2" | "n" | "normal" => Some(2),
        "3" | "h" | "hard" => Some(3),
        _ => None,
    }
}

pub(crate) fn difficulty_name(diff: u8) -> &'static str {
    match diff & 0x03 {
        0 => "Peaceful",
        1 => "Easy",
        2 => "Normal",
        3 => "Hard",
        _ => "Normal",
    }
}

pub(crate) fn parse_effect_id(s: &str) -> Option<u8> {
    if let Ok(num) = s.parse::<u8>()
        && (1..=23).contains(&num)
    {
        return Some(num);
    }
    let trimmed = s
        .strip_prefix("minecraft:")
        .unwrap_or(s)
        .to_ascii_lowercase();
    match trimmed.as_str() {
        "speed" => Some(1),
        "slowness" => Some(2),
        "haste" => Some(3),
        "mining_fatigue" => Some(4),
        "strength" => Some(5),
        "instant_health" => Some(6),
        "instant_damage" => Some(7),
        "jump_boost" => Some(8),
        "nausea" => Some(9),
        "regeneration" => Some(10),
        "resistance" => Some(11),
        "fire_resistance" => Some(12),
        "water_breathing" => Some(13),
        "invisibility" => Some(14),
        "blindness" => Some(15),
        "night_vision" => Some(16),
        "hunger" => Some(17),
        "weakness" => Some(18),
        "poison" => Some(19),
        "wither" => Some(20),
        "health_boost" => Some(21),
        "absorption" => Some(22),
        "saturation" => Some(23),
        _ => None,
    }
}

pub(crate) fn parse_enchantment_id(s: &str) -> Option<i16> {
    if let Ok(num) = s.parse::<i16>()
        && num >= 0
    {
        return Some(num);
    }
    let trimmed = s
        .strip_prefix("minecraft:")
        .unwrap_or(s)
        .to_ascii_lowercase();
    match trimmed.as_str() {
        "protection" => Some(0),
        "fire_protection" => Some(1),
        "feather_falling" => Some(2),
        "blast_protection" => Some(3),
        "projectile_protection" => Some(4),
        "respiration" => Some(5),
        "aqua_affinity" => Some(6),
        "thorns" => Some(7),
        "depth_strider" => Some(8),
        "sharpness" => Some(16),
        "smite" => Some(17),
        "bane_of_arthropods" => Some(18),
        "knockback" => Some(19),
        "fire_aspect" => Some(20),
        "looting" => Some(21),
        "efficiency" => Some(32),
        "silk_touch" => Some(33),
        "unbreaking" => Some(34),
        "fortune" => Some(35),
        "power" => Some(48),
        "punch" => Some(49),
        "flame" => Some(50),
        "infinity" => Some(51),
        "luck_of_the_sea" => Some(61),
        "lure" => Some(62),
        _ => None,
    }
}

pub(crate) fn parse_particle_id(s: &str) -> Option<i32> {
    if let Ok(num) = s.parse::<i32>()
        && (0..=41).contains(&num)
    {
        return Some(num);
    }
    match s.to_ascii_lowercase().as_str() {
        "explode" => Some(0),
        "largeexplode" => Some(1),
        "hugeexplosion" => Some(2),
        "fireworksspark" => Some(3),
        "bubble" => Some(4),
        "splash" => Some(5),
        "wake" => Some(6),
        "suspended" => Some(7),
        "depthsuspend" => Some(8),
        "crit" => Some(9),
        "magiccrit" => Some(10),
        "smoke" => Some(11),
        "largesmoke" => Some(12),
        "spell" => Some(13),
        "instantspell" => Some(14),
        "mobspell" => Some(15),
        "mobspellambient" => Some(16),
        "witchmagic" => Some(17),
        "dripwater" => Some(18),
        "driplava" => Some(19),
        "angryvillager" => Some(20),
        "happyvillager" => Some(21),
        "townaura" => Some(22),
        "note" => Some(23),
        "portal" => Some(24),
        "enchantmenttable" => Some(25),
        "flame" => Some(26),
        "lava" => Some(27),
        "footstep" => Some(28),
        "cloud" => Some(29),
        "reddust" => Some(30),
        "snowballpoof" => Some(31),
        "snowshovel" => Some(32),
        "slime" => Some(33),
        "heart" => Some(34),
        "barrier" => Some(35),
        "iconcrack" => Some(36),
        "blockcrack" => Some(37),
        "blockdust" => Some(38),
        "droplet" => Some(39),
        "take" => Some(40),
        "mobappearance" => Some(41),
        _ => None,
    }
}
