//! Place, copy and compare blocks in the command sender’s dimension.
use super::*;
use valkyria_nbt::commands_and_loot::{BlockLootContext, compute_block_drops};
use valkyria_nbt::{ItemStack, NbtCompound, NbtTag};
use super::super::nbt_helpers::{apply_tile_entity_nbt, snapshot_tile_entity_nbt};

pub(super) fn set_block(
    input: CommandInput<'_>,
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
    next_entity_id: &mut i32,
) -> Result<(), String> {
    let CommandInput { args, exec_dim, .. } = input;
    input.require_cheats(world)?;
    if args.len() < 4 {
        return Err("Usage: /setblock <x> <y> <z> <block> [data] [replace|destroy|keep]".into());
    }
    let pos = input.block_pos(0)?;
    if !(0..256).contains(&pos.y) {
        return Err("Cannot place blocks outside of the world".into());
    }
    let Some(block_id) = parse_block_id(args[3]) else {
        return Err(format!("Unknown block: {}", args[3]));
    };
    let data = args
        .get(4)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0)
        & 0x0F;
    let mode = args.get(5).copied().unwrap_or("replace");
    let parsed_nbt = if args.len() >= 7 {
        let raw_snbt = args[6..].join(" ");
        match parse_snbt_compound(&raw_snbt) {
            Ok(tag) => Some(tag),
            Err(e) => {
                return Err(format!("Data tag parsing failed: {e}"));
            }
        }
    } else {
        None
    };

    let old = world.get_block_in_dim(exec_dim, pos);
    if mode.eq_ignore_ascii_case("keep") && (old >> 4) != 0 {
        return Err("The block couldn't be placed".into());
    }
    if mode.eq_ignore_ascii_case("destroy") && (old >> 4) != 0 {
        broadcast_effect_near(
            players,
            exec_dim,
            EFFECT_BLOCK_BREAK,
            pos,
            i32::from(old >> 4) | (i32::from(old & 0x0F) << 12),
        );
        if world.gamerules.do_tile_drops {
            let ctx = BlockLootContext::new(old >> 4, (old & 0x0F) as u8).with_tool(278);
            let drops = compute_block_drops(&ctx, &mut world.rng);
            for d in drops.items {
                DropSite::block(exec_dim, pos).scatter(
                    ItemStack::new(d.item_id, d.count, d.metadata),
                    world,
                    players,
                    next_entity_id,
                );
            }
        }
    }
    let state = if block_id == 151 || block_id == 178 {
        let pwr = compute_daylight_power(world.time_of_day, world.weather, block_id == 178);
        (block_id << 4) | u16::from(pwr & 0x0F)
    } else {
        (block_id << 4) | data
    };
    if (world.get_block_in_dim(exec_dim, pos) >> 4) == 84 && block_id != 84 {
        world.jukeboxes.remove(&(exec_dim as i8, pos));
        broadcast_effect_near(players, exec_dim, 1005, pos, 0);
    }
    world.set_block_in_dim(exec_dim, pos, state);
    if block_id == 54 {
        world.tile_inventories.insert((exec_dim as i8, pos), vec![None; 27]);
    }
    if let Some(ref tag) = parsed_nbt {
        let _ = apply_tile_entity_nbt(
            exec_dim,
            pos,
            block_id,
            tag,
            world,
            players,
            next_entity_id,
        );
    }
    if is_rail_block_id(block_id) && args.get(4).is_none() {
        update_rail_placement_in_dim(exec_dim, pos, world, players);
    }
    if matches!(block_id, 8 | 9) {
        enqueue_fluid_pos_in_dim(exec_dim, pos, 5, world);
    } else if matches!(block_id, 10 | 11) {
        enqueue_fluid_pos_in_dim(exec_dim, pos, 30, world);
    }
    if matches!(block_id, 70 | 72 | 131 | 132 | 147 | 148) {
        tick_redstone_sensors(world, players, next_entity_id);
    }
    on_block_changed_in_dim(exec_dim, pos, world, players, next_entity_id);
    // Match vanilla 1.8.9 `PlayerManager` same-tick coalescing: if `on_block_changed_in_dim`
    // (e.g. adjacent Dry Sponge absorption) or rail auto-shape already mutated & broadcast
    // `pos`, skip sending the stale intermediate `state`.
    if world.get_block_in_dim(exec_dim, pos) == state {
        broadcast_dim(players, exec_dim, &pkt_block_change(pos, state));
    }
    world.last_command_success_count = 1;
    world.last_command_affected_blocks = 1;
    input.reply(players, "Block placed");
    Ok(())
}

pub(super) fn fill(
    input: CommandInput<'_>,
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
    next_entity_id: &mut i32,
) -> Result<(), String> {
    let CommandInput { args, exec_dim, .. } = input;
    input.require_cheats(world)?;
    if args.len() < 7 {
        return Err("Usage: /fill <x1> <y1> <z1> <x2> <y2> <z2> <block> [data] [replace|destroy|keep|hollow|outline]".into());
    }
    let (min, max) = input.block_bounds()?;
    let Some(block_id) = parse_block_id(args[6]) else {
        return Err(format!("Unknown block: {}", args[6]));
    };
    let data = args
        .get(7)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0)
        & 0x0F;
    let mode = args.get(8).copied().unwrap_or("replace").to_ascii_lowercase();

    // `CommandFill.java:63`: reject out-of-world Y bounds.
    if min.y < 0 || max.y >= 256 {
        return Err("Cannot place blocks outside of the world".into());
    }

    let volume = i64::from(max.x - min.x + 1)
        * i64::from(max.y - min.y + 1)
        * i64::from(max.z - min.z + 1);
    if volume > 32_768 {
        return Err(format!("Too many blocks in the specified area ({volume} > 32768)"));
    }

    let (replace_filter, fill_nbt): (Option<(u16, Option<u16>)>, Option<NbtCompound>) =
        if args.len() >= 10 && args[9].starts_with('{') {
            let raw_snbt = args[9..].join(" ");
            match parse_snbt_compound(&raw_snbt) {
                Ok(tag) => (None, Some(tag)),
                Err(e) => {
                    return Err(format!("Data tag parsing failed: {e}"));
                }
            }
        } else if mode == "replace"
            && let Some(&fblk) = args.get(9)
        {
            let Some(fbid) = parse_block_id(fblk) else {
                return Err(format!("Unknown filter block: {fblk}"));
            };
            let fdata = args
                .get(10)
                .and_then(|s| s.parse::<i16>().ok())
                .filter(|&d| d >= 0)
                .map(|d| (d as u16) & 0x0F);
            (Some((fbid, fdata)), None)
        } else {
            (None, None)
        };
    let target_state = (block_id << 4) | data;
    let mut filled = 0usize;
    for y in min.y..=max.y {
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                let block_pos = BlockPos::new(x, y, z);
                let old_st = world.get_block_in_dim(exec_dim, block_pos);
                let old_block_id = old_st >> 4;
                let is_shell = x == min.x
                    || x == max.x
                    || y == min.y
                    || y == max.y
                    || z == min.z
                    || z == max.z;
                let st = match mode.as_str() {
                    "keep" => {
                        if old_block_id != 0 {
                            continue;
                        }
                        target_state
                    }
                    "outline" => {
                        if !is_shell {
                            continue;
                        }
                        target_state
                    }
                    "hollow" => {
                        if is_shell {
                            target_state
                        } else {
                            block_states::AIR
                        }
                    }
                    "replace" => {
                        if let Some((fbid, fdata)) = replace_filter {
                            if old_block_id != fbid
                                || fdata.is_some_and(|fd| (old_st & 0x0F) != fd)
                            {
                                continue;
                            }
                        }
                        target_state
                    }
                    "destroy" => {
                        if old_block_id != 0 {
                            broadcast_effect_near(
                                players,
                                exec_dim,
                                EFFECT_BLOCK_BREAK,
                                block_pos,
                                i32::from(old_block_id) | (i32::from(old_st & 0x0F) << 12),
                            );
                            if world.gamerules.do_tile_drops {
                                let ctx = BlockLootContext::new(old_block_id, (old_st & 0x0F) as u8)
                                    .with_tool(278);
                                let drops = compute_block_drops(&ctx, &mut world.rng);
                                for d in drops.items {
                                    DropSite::block(exec_dim, block_pos).scatter(
                                        ItemStack::new(d.item_id, d.count, d.metadata),
                                        world,
                                        players,
                                        next_entity_id,
                                    );
                                }
                            }
                        }
                        target_state
                    }
                    _ => target_state,
                };
                if old_block_id == 84 && (st >> 4) != 84 {
                    world.jukeboxes.remove(&(exec_dim as i8, block_pos));
                    broadcast_effect_near(players, exec_dim, 1005, block_pos, 0);
                }
                world.set_block_in_dim(exec_dim, block_pos, st);
                if (st >> 4) == 54 {
                    world.tile_inventories.insert((exec_dim as i8, block_pos), vec![None; 27]);
                }
                if let Some(ref tag) = fill_nbt {
                    let _ = apply_tile_entity_nbt(
                        exec_dim,
                        block_pos,
                        st >> 4,
                        tag,
                        world,
                        players,
                        next_entity_id,
                    );
                }
                broadcast_dim(players, exec_dim, &pkt_block_change(block_pos, st));
                filled += 1;
            }
        }
    }
    if filled == 0 {
        return Err("No blocks filled".into());
    }
    world.last_command_affected_blocks = filled as i32;
    world.last_command_success_count = filled as i32;
    input.reply(players, &format!("{filled} blocks filled"));
    Ok(())
}

pub(super) fn clone_region(
    input: CommandInput<'_>,
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
) -> Result<(), String> {
    let CommandInput { args, exec_dim, .. } = input;
    input.require_cheats(world)?;
    if args.len() < 9 {
        return Err("Usage: /clone <x1> <y1> <z1> <x2> <y2> <z2> <dx> <dy> <dz> [maskMode] [cloneMode]".into());
    }
    let (min, max) = input.block_bounds()?;
    let dest = input.block_pos(6)?;
    let vol = (max.x - min.x + 1) as i64
        * (max.y - min.y + 1) as i64
        * (max.z - min.z + 1) as i64;
    if vol > 32_768 {
        return Err("Too many blocks in the specified area (> 32768)".into());
    }
    let dest_max_x = dest.x + (max.x - min.x);
    let dest_max_y = dest.y + (max.y - min.y);
    let dest_max_z = dest.z + (max.z - min.z);
    // `CommandClone.java:81`: reject out-of-world source OR destination Y bounds.
    if min.y < 0 || max.y >= 256 || dest.y < 0 || dest_max_y >= 256 {
        return Err("Cannot access blocks outside of the world".into());
    }
    let force_mode = args.get(10).is_some_and(|s| s.eq_ignore_ascii_case("force"));
    let move_mode = args.get(10).is_some_and(|s| s.eq_ignore_ascii_case("move"));
    // `CommandClone.java:52-53`: reject overlapping source/dest AABBs unless `force` or `move`.
    let overlaps = max.x >= dest.x
        && min.x <= dest_max_x
        && max.y >= dest.y
        && min.y <= dest_max_y
        && max.z >= dest.z
        && min.z <= dest_max_z;
    if !force_mode && !move_mode && overlaps {
        return Err("Source and destination can not overlap".into());
    }
    let masked = args.get(9).is_some_and(|s| s.eq_ignore_ascii_case("masked"));
    let filtered = args.get(9).is_some_and(|s| s.eq_ignore_ascii_case("filtered"));
    // `CommandClone.java:66-76`: `filtered <cloneMode> <tileName> [dataValue]`.
    let (filter_block, filter_meta): (Option<u16>, Option<u16>) = if filtered {
        let Some(tile_name) = args.get(11) else {
            return Err("Usage: /clone <x1> <y1> <z1> <x2> <y2> <z2> <x> <y> <z> filtered <cloneMode> <tileName> [dataValue]".into());
        };
        let Some(fbid) = parse_block_id(tile_name) else {
            return Err(format!("Unknown block '{tile_name}'"));
        };
        let fmeta = if let Some(ds) = args.get(12) {
            match ds.parse::<i32>() {
                Ok(m) if (0..=15).contains(&m) => Some(m as u16),
                _ => {
                    return Err(format!("Invalid data value '{ds}' (must be 0..15)"));
                }
            }
        } else {
            None
        };
        (Some(fbid), fmeta)
    } else {
        (None, None)
    };
    let dim_i8 = exec_dim as i8;

    // Snapshot BOTH blocks AND all TileEntities BEFORE clearing source region so overlapping `/clone ... move`
    // never corrupts chests, furnaces, signs, or command blocks (K-P0-19).
    struct CloneEntry {
        sp: BlockPos,
        dp: BlockPos,
        st: u16,
        inv: Option<Vec<Option<ItemStack>>>,
        furnace: Option<FurnaceState>,
        brewing: Option<BrewingStandState>,
        beacon: Option<BeaconState>,
        jukebox: Option<i16>,
        sign: Option<[String; 4]>,
        cmd_block: Option<(String, bool)>,
        note_pitch: Option<u8>,
    }
    let mut snapshot: Vec<CloneEntry> = Vec::with_capacity(vol as usize);
    for bx in min.x..=max.x {
        for by in min.y..=max.y {
            for bz in min.z..=max.z {
                let sp = BlockPos::new(bx, by, bz);
                let st = world.get_block_in_dim(exec_dim, sp);
                if masked && (st >> 4) == 0 {
                    continue;
                }
                if let Some(fbid) = filter_block {
                    if (st >> 4) != fbid {
                        continue;
                    }
                    if let Some(fmeta) = filter_meta
                        && (st & 0x0F) != fmeta
                    {
                        continue;
                    }
                }
                let dp = BlockPos::new(
                    dest.x + (bx - min.x),
                    dest.y + (by - min.y),
                    dest.z + (bz - min.z),
                );
                if (0..256).contains(&dp.y) {
                    let sk = (dim_i8, sp);
                    snapshot.push(CloneEntry {
                        sp,
                        dp,
                        st,
                        inv: world.tile_inventories.get(&sk).cloned(),
                        furnace: world.furnaces.get(&sk).cloned(),
                        brewing: world.brewing_stands.get(&sk).cloned(),
                        beacon: world.beacons.get(&sk).cloned(),
                        jukebox: world.jukeboxes.get(&sk).copied(),
                        sign: world.sign_lines.get(&sk).cloned(),
                        cmd_block: world.command_blocks.get(&sk).cloned(),
                        note_pitch: world.note_pitches.get(&sk).copied(),
                    });
                }
            }
        }
    }
    if move_mode {
        for e in &snapshot {
            let sk = (dim_i8, e.sp);
            if world.jukeboxes.remove(&sk).is_some() {
                broadcast_effect_near(players, exec_dim, 1005, e.sp, 0);
            }
            world.set_block_in_dim(exec_dim, e.sp, block_states::AIR);
            world.tile_inventories.remove(&sk);
            world.furnaces.remove(&sk);
            world.brewing_stands.remove(&sk);
            world.beacons.remove(&sk);
            world.sign_lines.remove(&sk);
            world.command_blocks.remove(&sk);
            world.note_pitches.remove(&sk);
            broadcast_dim(players, exec_dim, &pkt_block_change(e.sp, block_states::AIR));
        }
    }
    let count = snapshot.len();
    if count == 0 {
        return Err("No blocks cloned".into());
    }
    for e in snapshot {
        let dk = (dim_i8, e.dp);
        if (world.get_block_in_dim(exec_dim, e.dp) >> 4) == 84 && (e.st >> 4) != 84 {
            world.jukeboxes.remove(&dk);
            broadcast_effect_near(players, exec_dim, 1005, e.dp, 0);
        }
        world.set_block_in_dim(exec_dim, e.dp, e.st);
        if let Some(inv) = e.inv {
            world.tile_inventories.insert(dk, inv);
        }
        if let Some(f) = e.furnace {
            world.furnaces.insert(dk, f);
        }
        if let Some(b) = e.brewing {
            world.brewing_stands.insert(dk, b);
        }
        if let Some(b) = e.beacon {
            world.beacons.insert(dk, b);
        }
        if let Some(j) = e.jukebox {
            world.jukeboxes.insert(dk, j);
        }
        if let Some(lines) = e.sign {
            world.sign_lines.insert(dk, lines.clone());
            broadcast_dim(players, exec_dim, &pkt_update_sign(e.dp, &lines));
        }
        if let Some(cb) = e.cmd_block {
            world.command_blocks.insert(dk, cb);
        }
        if let Some(np) = e.note_pitch {
            world.note_pitches.insert(dk, np);
        }
        broadcast_dim(players, exec_dim, &pkt_block_change(e.dp, e.st));
    }
    world.last_command_affected_blocks = count as i32;
    world.last_command_success_count = count as i32;
    input.reply(players, &format!("{count} blocks cloned"));
    Ok(())
}

pub(super) fn block_data(
    input: CommandInput<'_>,
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
    next_entity_id: &mut i32,
) -> Result<(), String> {
    let CommandInput { args, exec_dim, .. } = input;
    input.require_cheats(world)?;
    if args.len() < 4 {
        return Err("Usage: /blockdata <x> <y> <z> <dataTag>".into());
    }
    let pos = input.block_pos(0)?;
    let snbt = args[3..].join(" ");
    let tag = match parse_snbt_compound(&snbt) {
        Ok(t) => t,
        Err(e) => {
            return Err(format!("Data tag parsing failed: {e}"));
        }
    };
    let bid = world.get_block_in_dim(exec_dim, pos) >> 4;
    if !apply_tile_entity_nbt(exec_dim, pos, bid, &tag, world, players, next_entity_id) {
        return Err("The target block is not a data holder block".into());
    }
    input.reply(players, &format!("The data tag did update: {snbt}"));
    Ok(())
}

pub(super) fn test_block(
    input: CommandInput<'_>,
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
) -> Result<(), String> {
    let CommandInput { conn_id, args, exec_dim, .. } = input;
    input.require_cheats(world)?;
    if args.len() < 4 {
        return Err("Usage: /testforblock <x> <y> <z> <TileName> [dataValue] [dataTag]".into());
    }
    let pos = input.block_pos(0)?;
    let Some(want_id) = parse_block_id(args[3]) else {
        return Err(format!("Unknown block: {}", args[3]));
    };
    let want_meta = args.get(4).and_then(|s| s.parse::<i32>().ok()).unwrap_or(-1);
    let nbt_filter = if args.len() >= 6 {
        let raw_snbt = args[5..].join(" ");
        match parse_snbt_compound(&raw_snbt) {
            Ok(tag) => Some(tag),
            Err(e) => {
                return Err(format!("Data tag parsing failed: {e}"));
            }
        }
    } else {
        None
    };
    if !(0..256).contains(&pos.y) {
        return Err("Cannot test blocks outside of the world".into());
    }
    let st = world.get_block_in_dim(exec_dim, pos);
    let actual_id = st >> 4;
    let actual_meta = i32::from(st & 0x0F);
    if actual_id == want_id && (want_meta < 0 || actual_meta == (want_meta & 0x0F)) {
        if let Some(ref want_tag) = nbt_filter {
            let actual_tag = snapshot_tile_entity_nbt(exec_dim, pos, actual_id, world);
            if !nbt_tag_matches_subset(
                &NbtTag::Compound(want_tag.clone()),
                &NbtTag::Compound(actual_tag),
                true,
            ) {
                return Err(format!(
                    "The block at {},{},{} did not have the required NBT keys.",
                    pos.x, pos.y, pos.z
                ));
            }
        }
        world.last_command_success_count = 1;
        input.reply(players, &format!(
            "Successfully found the block at {},{},{}.",
            pos.x, pos.y, pos.z
        ));
    } else {
        send_error(
            conn_id,
            players,
            &format!(
                "The block at {},{},{} is {actual_id}:{actual_meta} (expected: {want_id}).",
                pos.x, pos.y, pos.z
            ),
        );
    }
    Ok(())
}

pub(super) fn test_region(
    input: CommandInput<'_>,
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
) -> Result<(), String> {
    let CommandInput { conn_id, args, exec_dim, .. } = input;
    input.require_cheats(world)?;
    if args.len() < 9 {
        return Err("Usage: /testforblocks <x1> <y1> <z1> <x2> <y2> <z2> <dx> <dy> <dz> [mode]".into());
    }
    let (min, max) = input.block_bounds()?;
    let dest = input.block_pos(6)?;
    let dest_max_y = dest.y + (max.y - min.y);
    // `CommandCompare.java:40-44`: cap is `524_288`, and reject out-of-world Y.
    let dx_len = i64::from(max.x) - i64::from(min.x) + 1;
    let dy_len = i64::from(max.y) - i64::from(min.y) + 1;
    let dz_len = i64::from(max.z) - i64::from(min.z) + 1;
    let vol = dx_len.saturating_mul(dy_len).saturating_mul(dz_len);
    if vol > 524_288 {
        return Err(format!("Too many blocks in the specified area ({vol} > 524288)"));
    }
    if min.y < 0 || max.y >= 256 || dest.y < 0 || dest_max_y >= 256 {
        return Err("Cannot access blocks outside of the world".into());
    }
    let masked = args.get(9).is_some_and(|s| s.eq_ignore_ascii_case("masked"));
    let dim = exec_dim;

    let mut compared = 0i32;
    let mut identical = true;
    'cmp: for bx in min.x..=max.x {
        for by in min.y..=max.y {
            for bz in min.z..=max.z {
                let s = world.get_block_in_dim(dim, BlockPos::new(bx, by, bz));
                if masked && (s >> 4) == 0 {
                    continue;
                }
                let d = world.get_block_in_dim(
                    dim,
                    BlockPos::new(
                        dest.x + (bx - min.x),
                        dest.y + (by - min.y),
                        dest.z + (bz - min.z),
                    ),
                );
                if s != d {
                    identical = false;
                    break 'cmp;
                }
                compared += 1;
            }
        }
    }
    if identical {
        world.last_command_affected_blocks = compared;
        world.last_command_success_count = compared;
        input.reply(players, &format!("{compared} blocks compared"));
    } else {
        send_error(conn_id, players, "Source and destination are not identical");
    }
    Ok(())
}
