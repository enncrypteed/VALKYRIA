//! Chunks, block changes, sounds, particles and world borders.
use super::*;

/// Encode `S25PacketBlockBreakAnim` (`0x25`): broadcast block break crack stage (`0..=9`, or `-1` to clear).
pub(crate) fn pkt_block_break_anim(entity_id: i32, pos: BlockPos, stage: i8) -> WirePacket {
    let mut buf = Vec::with_capacity(14);
    let _ = write_varint(&mut buf, entity_id);
    buf.extend_from_slice(&pos.to_long_189().to_be_bytes());
    buf.push(stage as u8);
    WirePacket::new(0x25, buf)
}

pub(crate) fn pkt_chunk_data(chunk: &ChunkColumnData, has_sky: bool) -> WirePacket {
    let (bitmask, data_len) = chunk.s21_bitmask_and_len(has_sky);
    let mut buf = Vec::with_capacity(16 + data_len);
    buf.extend_from_slice(&chunk.chunk_x.to_be_bytes());
    buf.extend_from_slice(&chunk.chunk_z.to_be_bytes());
    buf.push(1u8); // ground_up = true
    buf.extend_from_slice(&bitmask.to_be_bytes());
    let _ = write_varint(&mut buf, data_len as i32);
    let encoded_mask = chunk.encode_s21_into(has_sky, &mut buf);
    debug_assert_eq!(encoded_mask, bitmask);
    WirePacket::new(0x21, buf)
}

/// Encode vanilla 1.8.9 `S26PacketMapChunkBulk` (`0x26`, `S26PacketMapChunkBulk.java:57-70`)
/// directly from loaded chunks into a single pre-sized payload buffer (zero per-chunk `Vec<u8>`
/// allocations and zero redundant copy).
pub(crate) fn pkt_map_chunk_bulk_chunks(chunks: &[&ChunkColumnData], has_sky: bool) -> WirePacket {
    let mut data_bytes = 0usize;
    let mut meta: Vec<(i32, i32, u16)> = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        let (bitmask, len) = chunk.s21_bitmask_and_len(has_sky);
        meta.push((chunk.chunk_x, chunk.chunk_z, bitmask));
        data_bytes += len;
    }
    let mut buf = Vec::with_capacity(6 + chunks.len() * 10 + data_bytes);
    buf.push(u8::from(has_sky));
    let _ = write_varint(&mut buf, chunks.len() as i32);
    for &(cx, cz, bitmask) in &meta {
        buf.extend_from_slice(&cx.to_be_bytes());
        buf.extend_from_slice(&cz.to_be_bytes());
        buf.extend_from_slice(&bitmask.to_be_bytes());
    }
    for chunk in chunks {
        let _ = chunk.encode_s21_into(has_sky, &mut buf);
    }
    WirePacket::new(0x26, buf)
}

/// Encode vanilla 1.8.9 `S26PacketMapChunkBulk` (`0x26`, `S26PacketMapChunkBulk.java:57-70`):
/// `skyLightSent: bool`, `count: VarInt`, per-column `(cx: i32, cz: i32, bitmask: u16)`,
/// followed by raw concatenated `S21` chunk column payloads (`ground_up = true`).
#[cfg(test)]
pub(crate) fn pkt_map_chunk_bulk(chunks: &[(i32, i32, u16, Vec<u8>)], has_sky: bool) -> WirePacket {
    let data_bytes: usize = chunks.iter().map(|(_, _, _, d)| d.len()).sum();
    let mut buf = Vec::with_capacity(6 + chunks.len() * 10 + data_bytes);
    buf.push(u8::from(has_sky));
    let _ = write_varint(&mut buf, chunks.len() as i32);
    for &(cx, cz, bitmask, _) in chunks {
        buf.extend_from_slice(&cx.to_be_bytes());
        buf.extend_from_slice(&cz.to_be_bytes());
        buf.extend_from_slice(&bitmask.to_be_bytes());
    }
    for (_, _, _, data) in chunks {
        buf.extend_from_slice(data);
    }
    WirePacket::new(0x26, buf)
}

pub(crate) fn pkt_chunk_unload(chunk_x: i32, chunk_z: i32) -> WirePacket {
    let mut buf = Vec::with_capacity(12);
    buf.extend_from_slice(&chunk_x.to_be_bytes());
    buf.extend_from_slice(&chunk_z.to_be_bytes());
    buf.push(1u8); // ground_up = true
    buf.extend_from_slice(&0u16.to_be_bytes()); // bitmask = 0 signals unload in 1.8.9
    let _ = write_varint(&mut buf, 0);
    WirePacket::new(0x21, buf)
}

pub(crate) fn pkt_block_change(pos: BlockPos, state_id: u16) -> WirePacket {
    let mut buf = Vec::with_capacity(13);
    buf.extend_from_slice(&pos.to_long_189().to_be_bytes());
    let _ = write_varint(&mut buf, i32::from(state_id));
    WirePacket::new(0x23, buf)
}

pub(crate) fn pkt_block_action(pos: BlockPos, byte1: u8, byte2: u8, block_id: i32) -> WirePacket {
    let mut buf = Vec::with_capacity(14);
    buf.extend_from_slice(&pos.to_long_189().to_be_bytes());
    buf.push(byte1);
    buf.push(byte2);
    let _ = write_varint(&mut buf, block_id & 4095);
    WirePacket::new(0x24, buf)
}

pub(crate) fn pkt_effect(effect_id: i32, pos: BlockPos, data: i32, disable_relative_volume: bool) -> WirePacket {
    let mut buf = Vec::with_capacity(17);
    buf.extend_from_slice(&effect_id.to_be_bytes());
    buf.extend_from_slice(&pos.to_long_189().to_be_bytes());
    buf.extend_from_slice(&data.to_be_bytes());
    buf.push(u8::from(disable_relative_volume));
    WirePacket::new(0x28, buf)
}

pub(crate) fn pkt_sound_effect(
    sound_name: &str,
    x: f64,
    y: f64,
    z: f64,
    volume: f32,
    pitch: f32,
) -> WirePacket {
    let mut buf = Vec::with_capacity(sound_name.len() + 24);
    let _ = write_string(&mut buf, sound_name);
    buf.extend_from_slice(&((x * 8.0) as i32).to_be_bytes());
    buf.extend_from_slice(&((y * 8.0) as i32).to_be_bytes());
    buf.extend_from_slice(&((z * 8.0) as i32).to_be_bytes());
    buf.extend_from_slice(&volume.to_be_bytes());
    buf.push((pitch * 63.0).clamp(0.0, 255.0) as u8);
    WirePacket::new(0x29, buf)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn pkt_particles(
    particle_id: i32,
    long_distance: bool,
    x: f32,
    y: f32,
    z: f32,
    offset_x: f32,
    offset_y: f32,
    offset_z: f32,
    particle_data: f32,
    count: i32,
    extra_args: &[i32],
) -> WirePacket {
    let mut buf = Vec::with_capacity(40 + extra_args.len() * 5);
    buf.extend_from_slice(&particle_id.to_be_bytes());
    buf.push(u8::from(long_distance));
    buf.extend_from_slice(&x.to_be_bytes());
    buf.extend_from_slice(&y.to_be_bytes());
    buf.extend_from_slice(&z.to_be_bytes());
    buf.extend_from_slice(&offset_x.to_be_bytes());
    buf.extend_from_slice(&offset_y.to_be_bytes());
    buf.extend_from_slice(&offset_z.to_be_bytes());
    buf.extend_from_slice(&particle_data.to_be_bytes());
    buf.extend_from_slice(&count.to_be_bytes());
    for &arg in extra_args {
        let _ = write_varint(&mut buf, arg);
    }
    WirePacket::new(0x2A, buf)
}

pub(crate) fn pkt_change_game_state(reason: u8, value: f32) -> WirePacket {
    let mut buf = Vec::with_capacity(5);
    buf.push(reason);
    buf.extend_from_slice(&value.to_be_bytes());
    WirePacket::new(0x2B, buf)
}

pub(crate) fn pkt_update_sign(pos: BlockPos, lines_json: &[String; 4]) -> WirePacket {
    let mut buf = Vec::with_capacity(64);
    buf.extend_from_slice(&pos.to_long_189().to_be_bytes());
    for line in lines_json {
        let _ = write_string(&mut buf, line);
    }
    WirePacket::new(0x33, buf)
}

/// Encode `S34PacketMaps` (`0x34`) with a full 128×128 sampled surface color grid.
pub(crate) fn pkt_map_data(
    map_id: i32,
    scale: i8,
    icons: &[(u8, i8, i8)],
    columns: u8,
    rows: u8,
    x: u8,
    z: u8,
    colors: &[u8],
) -> WirePacket {
    let mut buf = Vec::with_capacity(16 + icons.len() * 3 + colors.len());
    let _ = write_varint(&mut buf, map_id);
    buf.push(scale as u8);
    let _ = write_varint(&mut buf, icons.len() as i32);
    for &(dir_type, ix, iz) in icons {
        buf.push(dir_type);
        buf.push(ix as u8);
        buf.push(iz as u8);
    }
    buf.push(columns);
    if columns > 0 {
        buf.push(rows);
        buf.push(x);
        buf.push(z);
        let _ = write_varint(&mut buf, colors.len() as i32);
        buf.extend_from_slice(colors);
    }
    WirePacket::new(0x34, buf)
}

pub(crate) fn pkt_update_tile_entity(pos: BlockPos, action: u8, nbt: Option<&NbtCompound>) -> WirePacket {
    let mut buf = Vec::with_capacity(32);
    buf.extend_from_slice(&pos.to_long_189().to_be_bytes());
    buf.push(action);
    let _ = write_optional_nbt(&mut buf, nbt);
    WirePacket::new(0x35, buf)
}

pub(crate) fn pkt_sign_editor_open(pos: BlockPos) -> WirePacket {
    WirePacket::new(0x36, pos.to_long_189().to_be_bytes().to_vec())
}

pub(crate) fn write_varlong(buf: &mut Vec<u8>, mut value: i64) {
    loop {
        let mut temp = (value & 0x7F) as u8;
        value = ((value as u64) >> 7) as i64;
        if value != 0 {
            temp |= 0x80;
        }
        buf.push(temp);
        if value == 0 {
            break;
        }
    }
}

/// Encode `S44PacketWorldBorder` (`0x44`) SET_SIZE (action 0).
pub(crate) fn pkt_world_border_set_size(diameter: f64) -> WirePacket {
    let mut buf = Vec::with_capacity(10);
    let _ = write_varint(&mut buf, 0);
    buf.extend_from_slice(&diameter.to_be_bytes());
    WirePacket::new(0x44, buf)
}

/// Encode `S44PacketWorldBorder` (`0x44`) LERP_SIZE (action 1).
pub(crate) fn pkt_world_border_lerp_size(old_diameter: f64, new_diameter: f64, speed_ms: i64) -> WirePacket {
    let mut buf = Vec::with_capacity(28);
    let _ = write_varint(&mut buf, 1);
    buf.extend_from_slice(&old_diameter.to_be_bytes());
    buf.extend_from_slice(&new_diameter.to_be_bytes());
    write_varlong(&mut buf, speed_ms.max(0));
    WirePacket::new(0x44, buf)
}

/// Encode `S44PacketWorldBorder` (`0x44`) SET_CENTER (action 2).
pub(crate) fn pkt_world_border_set_center(x: f64, z: f64) -> WirePacket {
    let mut buf = Vec::with_capacity(18);
    let _ = write_varint(&mut buf, 2);
    buf.extend_from_slice(&x.to_be_bytes());
    buf.extend_from_slice(&z.to_be_bytes());
    WirePacket::new(0x44, buf)
}

/// Encode `S44PacketWorldBorder` (`0x44`) INITIALIZE (action 3) for dimension `dim`
/// (dividing center X/Z by `8.0` in Nether `dim == -1` and reporting live interpolated `(current, target, remaining_ms)`).
pub(crate) fn pkt_world_border_initialize_for_dim(wb: &WorldBorderState, dimension: i32) -> WirePacket {
    let (cx, cz) = wb.center_for_dim(dimension);
    let cur = wb.current_diameter();
    let target = wb.target_diameter();
    let rem_ms = wb.lerp_remaining_ms.max(0);
    let mut buf = Vec::with_capacity(48);
    let _ = write_varint(&mut buf, 3);
    buf.extend_from_slice(&cx.to_be_bytes());
    buf.extend_from_slice(&cz.to_be_bytes());
    buf.extend_from_slice(&cur.to_be_bytes());
    buf.extend_from_slice(&target.to_be_bytes());
    write_varlong(&mut buf, rem_ms);
    let _ = write_varint(&mut buf, 29_999_984);
    let _ = write_varint(&mut buf, wb.warning_blocks);
    let _ = write_varint(&mut buf, wb.warning_time);
    WirePacket::new(0x44, buf)
}

/// Encode `S44PacketWorldBorder` (`0x44`) INITIALIZE (action 3) in Overworld coordinates.
#[cfg(test)]
pub(crate) fn pkt_world_border_initialize(wb: &WorldBorderState) -> WirePacket {
    pkt_world_border_initialize_for_dim(wb, 0)
}

/// Encode `S44PacketWorldBorder` (`0x44`) SET_WARNING_TIME (action 4).
pub(crate) fn pkt_world_border_warning_time(seconds: i32) -> WirePacket {
    let mut buf = Vec::with_capacity(8);
    let _ = write_varint(&mut buf, 4);
    let _ = write_varint(&mut buf, seconds);
    WirePacket::new(0x44, buf)
}

/// Encode `S44PacketWorldBorder` (`0x44`) SET_WARNING_BLOCKS (action 5).
pub(crate) fn pkt_world_border_warning_blocks(blocks: i32) -> WirePacket {
    let mut buf = Vec::with_capacity(8);
    let _ = write_varint(&mut buf, 5);
    let _ = write_varint(&mut buf, blocks);
    WirePacket::new(0x44, buf)
}

pub(crate) fn pkt_explosion(
    x: f32,
    y: f32,
    z: f32,
    radius: f32,
    affected_blocks: &[(i8, i8, i8)],
    player_motion: [f32; 3],
) -> WirePacket {
    let mut buf = Vec::with_capacity(32 + affected_blocks.len() * 3);
    buf.extend_from_slice(&x.to_be_bytes());
    buf.extend_from_slice(&y.to_be_bytes());
    buf.extend_from_slice(&z.to_be_bytes());
    buf.extend_from_slice(&radius.to_be_bytes());
    buf.extend_from_slice(&(affected_blocks.len() as i32).to_be_bytes());
    for &(dx, dy, dz) in affected_blocks {
        buf.push(dx as u8);
        buf.push(dy as u8);
        buf.push(dz as u8);
    }
    for m in player_motion {
        buf.extend_from_slice(&m.to_be_bytes());
    }
    WirePacket::new(0x27, buf)
}
