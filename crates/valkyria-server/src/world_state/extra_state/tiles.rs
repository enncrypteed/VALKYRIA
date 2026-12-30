//! Tile records in world_state.dat use a byte dimension and integer block
//! coordinates. Keep the legacy inventory's numeric item IDs distinct from
//! the namespaced IDs in Anvil chunks.

use super::*;
use std::collections::HashMap;

type TileKey = (i8, BlockPos);

fn tiles<'a>(root: &'a NbtCompound, name: &str) -> impl Iterator<Item = (TileKey, &'a NbtCompound)> {
    root.get_list(name).unwrap_or_default().iter().filter_map(|tag| {
        let NbtTag::Compound(c) = tag else { return None };
        let pos = BlockPos::new(c.get_int("x")?, c.get_int("y")?, c.get_int("z")?);
        Some(((c.get_byte("dim").unwrap_or(0), pos), c))
    })
}

fn tile_record((dim, pos): TileKey) -> NbtCompound {
    let mut record = NbtCompound::new();
    record.set_byte("dim", dim);
    record.set_int("x", pos.x);
    record.set_int("y", pos.y);
    record.set_int("z", pos.z);
    record
}

fn write_tiles<T>(
    root: &mut NbtCompound,
    name: &str,
    entries: &HashMap<TileKey, T>,
    write: impl Fn(&mut NbtCompound, &T),
) {
    let mut list = Vec::with_capacity(entries.len());
    for (&key, value) in entries {
        let mut record = tile_record(key);
        write(&mut record, value);
        list.push(NbtTag::Compound(record));
    }
    root.set_list(name, list);
}

fn write_positions(root: &mut NbtCompound, name: &str, positions: &HashSet<TileKey>) {
    let records = positions.iter().map(|&key| NbtTag::Compound(tile_record(key))).collect();
    root.set_list(name, records);
}

pub(super) fn load_containers(world: &mut ServerWorld, root: &NbtCompound) {
    for (key, c) in tiles(root, "TileInventories") {
        let size = c.get_int("size").unwrap_or(27).clamp(1, 54) as usize;
        let mut slots = vec![None; size];
        if let Some(items) = c.get_list("Items") {
            for itag in items {
                let NbtTag::Compound(ic) = itag else { continue };
                let Some(slot_idx) = ic.get_byte("Slot").map(|b| b as usize) else {
                    continue;
                };
                let Some(item_id) = ic.get_short("id") else {
                    continue;
                };
                let count = ic.get_byte("Count").unwrap_or(1).max(1) as u8;
                let damage = ic.get_short("Damage").unwrap_or(0);
                let nbt = ic.get_compound("tag").cloned();
                if slot_idx < slots.len() {
                    let mut st = ItemStack::new(item_id, count, damage);
                    st.nbt = nbt;
                    slots[slot_idx] = Some(st);
                }
            }
        }
        world.tile_inventories.insert(key, slots);
        world.populated_structure_containers.insert(key);
    }
    for (key, c) in tiles(root, "Furnaces") {
        world.furnaces.insert(
            key,
            FurnaceState {
                burn_time: c.get_short("BurnTime").unwrap_or(0),
                burn_duration: c.get_short("BurnDuration").unwrap_or(0),
                cook_time: c.get_short("CookTime").unwrap_or(0),
                total_cook_time: c.get_short("TotalCookTime").unwrap_or(200),
            },
        );
    }
    for (key, c) in tiles(root, "BrewingStands") {
        world.brewing_stands.insert(
            key,
            BrewingStandState {
                brew_time: c.get_short("BrewTime").unwrap_or(0),
                ingredient_id: c.get_short("IngredientId").unwrap_or(0),
            },
        );
    }
    for (key, c) in tiles(root, "Beacons") {
        world.beacons.insert(
            key,
            BeaconState {
                levels: c.get_short("Levels").unwrap_or(0),
                primary: c.get_int("Primary").unwrap_or(0),
                secondary: c.get_int("Secondary").unwrap_or(0),
            },
        );
    }
    for (key, c) in tiles(root, "Jukeboxes") {
        let Some(rec) = c.get_short("Record") else { continue };
        world.jukeboxes.insert(key, rec);
    }
    for (key, c) in tiles(root, "Signs") {
        let lines = [
            c.get_string("Text1").unwrap_or("").to_string(),
            c.get_string("Text2").unwrap_or("").to_string(),
            c.get_string("Text3").unwrap_or("").to_string(),
            c.get_string("Text4").unwrap_or("").to_string(),
        ];
        world.sign_lines.insert(key, lines);
    }
    for (key, c) in tiles(root, "CommandBlocks") {
        let cmd = c.get_string("Command").unwrap_or("").to_string();
        let track = c.get_bool("TrackOutput").unwrap_or(true);
        world.command_blocks
            .insert(key, (cmd, track));
    }
    for (key, c) in tiles(root, "NoteBlocks") {
        let Some(note) = c.get_byte("Note") else { continue };
        world.note_pitches
            .insert(key, (note as u8) % 25);
    }
    for (key, _) in tiles(root, "Hoppers") {
        world.hopper_positions.insert(key);
    }
    for (key, _) in tiles(root, "DaylightDetectors") {
        world.daylight_detectors.insert(key);
    }
}

pub(super) fn save_containers(world: &ServerWorld, root: &mut NbtCompound) {
    write_tiles(root, "TileInventories", &world.tile_inventories, |compound, slots| {
        compound.set_int("size", slots.len() as i32);
        let mut items_list = Vec::new();
        for (idx, slot) in slots.iter().enumerate() {
            if let Some(st) = slot {
                let mut item_tag = NbtCompound::new();
                item_tag.set_byte("Slot", idx as i8);
                item_tag.set_short("id", st.item_id);
                item_tag.set_byte("Count", st.count as i8);
                item_tag.set_short("Damage", st.damage);
                if let Some(ref tag) = st.nbt {
                    item_tag.set_compound("tag", tag.clone());
                }
                items_list.push(NbtTag::Compound(item_tag));
            }
        }
        compound.set_list("Items", items_list);
    });
    write_tiles(root, "Furnaces", &world.furnaces, |compound, fst| {
        compound.set_short("BurnTime", fst.burn_time);
        compound.set_short("BurnDuration", fst.burn_duration);
        compound.set_short("CookTime", fst.cook_time);
        compound.set_short("TotalCookTime", fst.total_cook_time);
    });
    write_tiles(root, "BrewingStands", &world.brewing_stands, |compound, bst| {
        compound.set_short("BrewTime", bst.brew_time);
        compound.set_short("IngredientId", bst.ingredient_id);
    });
    write_tiles(root, "Beacons", &world.beacons, |compound, bst| {
        compound.set_short("Levels", bst.levels);
        compound.set_int("Primary", bst.primary);
        compound.set_int("Secondary", bst.secondary);
    });
    write_tiles(root, "Jukeboxes", &world.jukeboxes, |compound, &rec| {
        compound.set_short("Record", rec);
    });
    write_tiles(root, "Signs", &world.sign_lines, |compound, lines| {
        compound.set_string("Text1", &lines[0]);
        compound.set_string("Text2", &lines[1]);
        compound.set_string("Text3", &lines[2]);
        compound.set_string("Text4", &lines[3]);
    });
    write_tiles(root, "CommandBlocks", &world.command_blocks, |compound, (cmd, track)| {
        compound.set_string("Command", cmd);
        compound.set_bool("TrackOutput", *track);
    });
    write_tiles(root, "NoteBlocks", &world.note_pitches, |compound, &note| {
        compound.set_byte("Note", note as i8);
    });
    write_positions(root, "Hoppers", &world.hopper_positions);
    write_positions(root, "DaylightDetectors", &world.daylight_detectors);
}

pub(super) fn load_blocks(world: &mut ServerWorld, root: &NbtCompound) {
    for (key, c) in tiles(root, "FlowerPots") {
        let Some(item_id) = c.get_short("Item") else { continue };
        let data = c.get_short("Data").unwrap_or(0);
        if item_id > 0 {
            world.flower_pots
                .insert(key, (item_id, data));
        }
    }
    for (key, c) in tiles(root, "MobSpawners") {
        world.mob_spawners.insert(
            key,
            MobSpawnerState {
                entity_id: c
                    .get_string("EntityId")
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Pig")
                    .to_string(),
                delay: c.get_short("Delay").unwrap_or(20),
                min_spawn_delay: c.get_short("MinSpawnDelay").unwrap_or(200),
                max_spawn_delay: c.get_short("MaxSpawnDelay").unwrap_or(800),
                spawn_count: c.get_short("SpawnCount").unwrap_or(4),
                max_nearby_entities: c.get_short("MaxNearbyEntities").unwrap_or(6),
                required_player_range: c.get_short("RequiredPlayerRange").unwrap_or(16),
                spawn_range: c.get_short("SpawnRange").unwrap_or(4),
                spawn_data: c.get_compound("SpawnData").cloned(),
                spawn_potentials: c.get_list("SpawnPotentials").map(|l| l.to_vec()),
            },
        );
    }
    for (key, c) in tiles(root, "Banners") {
        world.banners.insert(
            key,
            BannerState {
                base_color: c.get_int("Base").unwrap_or(0),
                patterns: c
                    .get_list("Patterns")
                    .map(|l| l.to_vec())
                    .unwrap_or_default(),
            },
        );
    }
    for (key, c) in tiles(root, "Skulls") {
        world.skulls.insert(
            key,
            SkullState {
                skull_type: c.get_byte("SkullType").unwrap_or(0),
                rot: c.get_byte("Rot").unwrap_or(0),
                owner: c.get_compound("Owner").cloned(),
                extra_type: c
                    .get_string("ExtraType")
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
            },
        );
    }
    for (key, c) in tiles(root, "Comparators") {
        let sig = c.get_int("OutputSignal").unwrap_or(0).clamp(0, 15) as u8;
        world.comparator_outputs
            .insert(key, sig);
    }
}

pub(super) fn save_blocks(world: &ServerWorld, root: &mut NbtCompound) {
    write_tiles(root, "FlowerPots", &world.flower_pots, |compound, &(item_id, data)| {
        compound.set_short("Item", item_id);
        compound.set_short("Data", data);
    });
    write_tiles(root, "MobSpawners", &world.mob_spawners, |compound, sp| {
        compound.set_string("EntityId", &sp.entity_id);
        compound.set_short("Delay", sp.delay);
        compound.set_short("MinSpawnDelay", sp.min_spawn_delay);
        compound.set_short("MaxSpawnDelay", sp.max_spawn_delay);
        compound.set_short("SpawnCount", sp.spawn_count);
        compound.set_short("MaxNearbyEntities", sp.max_nearby_entities);
        compound.set_short("RequiredPlayerRange", sp.required_player_range);
        compound.set_short("SpawnRange", sp.spawn_range);
        if let Some(ref sd) = sp.spawn_data {
            compound.set_compound("SpawnData", sd.clone());
        }
        if let Some(ref pots) = sp.spawn_potentials {
            compound.set_list("SpawnPotentials", pots.clone());
        }
    });
    write_tiles(root, "Banners", &world.banners, |compound, b| {
        compound.set_int("Base", b.base_color);
        compound.set_list("Patterns", b.patterns.clone());
    });
    write_tiles(root, "Skulls", &world.skulls, |compound, s| {
        compound.set_byte("SkullType", s.skull_type);
        compound.set_byte("Rot", s.rot);
        if let Some(ref owner) = s.owner {
            compound.set_compound("Owner", owner.clone());
        } else if let Some(ref et) = s.extra_type {
            compound.set_string("ExtraType", et);
        }
    });
    write_tiles(root, "Comparators", &world.comparator_outputs, |compound, &sig| {
        compound.set_int("OutputSignal", i32::from(sig));
    });
}

pub(super) fn load_metadata(world: &mut ServerWorld, root: &NbtCompound) {
    for (key, c) in tiles(root, "TileCustomNames") {
        if let Some(value) = c.get_string("CustomName").filter(|s| !s.is_empty()) {
            world.tile_custom_names.insert(key, value.to_string());
        }
    }
    for (key, c) in tiles(root, "TileLocks") {
        if let Some(value) = c.get_string("Lock").filter(|s| !s.is_empty()) {
            world.tile_locks.insert(key, value.to_string());
        }
    }
    for (key, c) in tiles(root, "CommandBlockMeta") {
        let count = c.get_int("SuccessCount").unwrap_or(0);
        let last = c.get_string("LastOutput").unwrap_or("").to_string();
        world.command_block_meta.insert(key, (count, last));
    }
    for (key, c) in tiles(root, "JukeboxRecordItems") {
        if let Some(item) = c.get_compound("RecordItem").and_then(item_stack_from_nbt) {
            world.jukeboxes.entry(key).or_insert(item.item_id);
            world.jukebox_record_items.insert(key, item);
        }
    }
}

pub(super) fn save_metadata(world: &ServerWorld, root: &mut NbtCompound) {
    if !world.tile_custom_names.is_empty() {
        write_tiles(root, "TileCustomNames", &world.tile_custom_names, |compound, name| {
            compound.set_string("CustomName", name);
        });
    }
    if !world.tile_locks.is_empty() {
        write_tiles(root, "TileLocks", &world.tile_locks, |compound, lock| {
            compound.set_string("Lock", lock);
        });
    }
    if !world.command_block_meta.is_empty() {
        write_tiles(root, "CommandBlockMeta", &world.command_block_meta, |compound, (sc, lo)| {
            compound.set_int("SuccessCount", *sc);
            compound.set_string("LastOutput", lo);
        });
    }
    if !world.jukebox_record_items.is_empty() {
        write_tiles(root, "JukeboxRecordItems", &world.jukebox_record_items, |compound, st| {
            compound.set_compound("RecordItem", item_stack_to_nbt(st));
        });
    }
}
