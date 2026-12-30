//! Spawning, movement, attributes and equipment.
use super::*;

#[allow(clippy::too_many_arguments)]
/// Encode `S0CPacketSpawnPlayer` (`0x0C`) for LAN multiplayer visibility.
pub(crate) fn pkt_spawn_player(
    entity_id: i32,
    uuid_bytes: &[u8; 16],
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
    current_item: i16,
    health: f32,
) -> WirePacket {
    let mut buf = Vec::with_capacity(42);
    let _ = write_varint(&mut buf, entity_id);
    buf.extend_from_slice(uuid_bytes);
    buf.extend_from_slice(&encode_fixed_pos(x).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_pos(y).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_pos(z).to_be_bytes());
    buf.push(encode_angle_byte(yaw) as u8);
    buf.push(encode_angle_byte(pitch) as u8);
    buf.extend_from_slice(&current_item.to_be_bytes());
    // DataWatcher index 6 (float): Health, then 0x7F terminator
    buf.push((3u8 << 5) | 6u8);
    buf.extend_from_slice(&health.to_be_bytes());
    buf.push(0x7F);
    WirePacket::new(0x0C, buf)
}

pub(crate) fn pkt_spawn_object(
    entity_id: i32,
    obj_type: u8,
    x: f64,
    y: f64,
    z: f64,
    pitch: f32,
    yaw: f32,
    data: i32,
    vx: f64,
    vy: f64,
    vz: f64,
) -> WirePacket {
    let mut buf = Vec::with_capacity(32);
    let _ = write_varint(&mut buf, entity_id);
    buf.push(obj_type);
    buf.extend_from_slice(&encode_fixed_pos(x).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_pos(y).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_pos(z).to_be_bytes());
    buf.push(encode_angle_byte(pitch) as u8);
    buf.push(encode_angle_byte(yaw) as u8);
    buf.extend_from_slice(&data.to_be_bytes());
    if data > 0 {
        buf.extend_from_slice(&encode_fixed_vel(vx).to_be_bytes());
        buf.extend_from_slice(&encode_fixed_vel(vy).to_be_bytes());
        buf.extend_from_slice(&encode_fixed_vel(vz).to_be_bytes());
    }
    WirePacket::new(0x0E, buf)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn pkt_spawn_mob(
    entity_id: i32,
    mob_type: u8,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
    head_yaw: f32,
    vx: f64,
    vy: f64,
    vz: f64,
    health: f32,
    sheep_color: Option<u8>,
) -> WirePacket {
    let mut buf = Vec::with_capacity(48);
    let _ = write_varint(&mut buf, entity_id);
    buf.push(mob_type);
    buf.extend_from_slice(&encode_fixed_pos(x).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_pos(y).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_pos(z).to_be_bytes());
    buf.push(encode_angle_byte(yaw) as u8);
    buf.push(encode_angle_byte(pitch) as u8);
    buf.push(encode_angle_byte(head_yaw) as u8);
    buf.extend_from_slice(&encode_fixed_vel(vx).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_vel(vy).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_vel(vz).to_be_bytes());
    // DataWatcher: index 0 (Byte entity flags = 0), index 6 (Float health)
    buf.push((0u8 << 5) | 0u8);
    buf.push(0u8);
    buf.push((3u8 << 5) | 6u8);
    buf.extend_from_slice(&health.to_be_bytes());
    if let Some(color) = sheep_color {
        buf.push((0u8 << 5) | 16u8);
        buf.push(color & 0x1F);
    }
    buf.push(127u8); // DataWatcher end marker
    WirePacket::new(0x0F, buf)
}

/// Encode `S10PacketSpawnPainting` (`0x10`) with VarInt EID, Motive title, packed `BlockPos`, and horizontal facing `0..=3`.
pub(crate) fn pkt_spawn_painting(
    entity_id: i32,
    title: &str,
    pos: BlockPos,
    direction: u8,
) -> WirePacket {
    let mut buf = Vec::with_capacity(16 + title.len());
    let _ = write_varint(&mut buf, entity_id);
    let _ = write_string(&mut buf, title);
    buf.extend_from_slice(&pos.to_long_189().to_be_bytes());
    buf.push(direction & 3);
    WirePacket::new(0x10, buf)
}

pub(crate) fn pkt_spawn_xp_orb(entity_id: i32, x: f64, y: f64, z: f64, count: i16) -> WirePacket {
    let mut buf = Vec::with_capacity(20);
    let _ = write_varint(&mut buf, entity_id);
    buf.extend_from_slice(&encode_fixed_pos(x).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_pos(y).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_pos(z).to_be_bytes());
    buf.extend_from_slice(&count.to_be_bytes());
    WirePacket::new(0x11, buf)
}

pub(crate) fn pkt_entity_head_look(entity_id: i32, head_yaw: f32) -> WirePacket {
    let mut buf = Vec::with_capacity(6);
    let _ = write_varint(&mut buf, entity_id);
    buf.push(encode_angle_byte(head_yaw) as u8);
    WirePacket::new(0x19, buf)
}

/// Encode `S19PacketEntityStatus` (Protocol 47 wire ID `0x1A`).
pub(crate) fn pkt_entity_status(entity_id: i32, status: i8) -> WirePacket {
    let mut buf = Vec::with_capacity(5);
    buf.extend_from_slice(&entity_id.to_be_bytes());
    buf.push(status as u8);
    WirePacket::new(0x1A, buf)
}

pub(crate) fn pkt_entity_effect(
    entity_id: i32,
    effect_id: i8,
    amplifier: i8,
    duration: i32,
    hide_particles: bool,
) -> WirePacket {
    let mut buf = Vec::with_capacity(14);
    let _ = write_varint(&mut buf, entity_id);
    buf.push(effect_id as u8);
    buf.push(amplifier as u8);
    let _ = write_varint(&mut buf, duration.min(32767));
    // `S1DPacketEntityEffect.java:29`: wire byte `1` = show particles, `0` = hide particles.
    buf.push(u8::from(!hide_particles));
    WirePacket::new(0x1D, buf)
}

pub(crate) fn pkt_remove_entity_effect(entity_id: i32, effect_id: i8) -> WirePacket {
    let mut buf = Vec::with_capacity(6);
    let _ = write_varint(&mut buf, entity_id);
    buf.push(effect_id as u8);
    WirePacket::new(0x1E, buf)
}

pub(crate) fn pkt_entity_velocity(entity_id: i32, vx: f64, vy: f64, vz: f64) -> WirePacket {
    let mut buf = Vec::with_capacity(11);
    let _ = write_varint(&mut buf, entity_id);
    buf.extend_from_slice(&encode_fixed_vel(vx).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_vel(vy).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_vel(vz).to_be_bytes());
    WirePacket::new(0x12, buf)
}

/// Encode `S20PacketEntityProperties` (`0x20`) updating `generic.maxHealth` (e.g. Health Boost effect 21).
pub(crate) fn pkt_entity_max_health(entity_id: i32, max_health: f64) -> WirePacket {
    let mut buf = Vec::with_capacity(40);
    let _ = write_varint(&mut buf, entity_id);
    buf.extend_from_slice(&1i32.to_be_bytes()); // property count = 1
    let _ = write_string(&mut buf, "generic.maxHealth");
    buf.extend_from_slice(&max_health.to_be_bytes());
    let _ = write_varint(&mut buf, 0); // 0 modifiers (base value already includes Health Boost)
    WirePacket::new(0x20, buf)
}

/// `Potion.moveSpeed` (`1`) attribute modifier UUID (`91AEAA56-376B-4498-935B-2F7F68070635`).
pub(crate) const SPEED_MODIFIER_UUID: [u8; 16] = [
    0x91, 0xAE, 0xAA, 0x56, 0x37, 0x6B, 0x44, 0x98,
    0x93, 0x5B, 0x2F, 0x7F, 0x68, 0x07, 0x06, 0x35,
];

/// `Potion.moveSlowdown` (`2`) attribute modifier UUID (`7107DE5E-7CE8-4030-940E-514C1F160890`).
pub(crate) const SLOWNESS_MODIFIER_UUID: [u8; 16] = [
    0x71, 0x07, 0xDE, 0x5E, 0x7C, 0xE8, 0x40, 0x30,
    0x94, 0x0E, 0x51, 0x4C, 0x1F, 0x16, 0x08, 0x90,
];

/// Encode `S20PacketEntityProperties` (`0x20`) updating `generic.movementSpeed`
/// with exact vanilla 1.8.9 Speed (`1`) and Slowness (`2`) modifiers (`Potion.java:26,30`).
pub(crate) fn pkt_entity_movement_speed(
    entity_id: i32,
    base_speed: f64,
    speed_amp_opt: Option<u8>,
    slow_amp_opt: Option<u8>,
    sprinting: bool,
) -> WirePacket {
    let mod_count = i32::from(speed_amp_opt.is_some()) + i32::from(slow_amp_opt.is_some()) + i32::from(sprinting);
    let mut buf = Vec::with_capacity(48 + (mod_count as usize) * 25);
    let _ = write_varint(&mut buf, entity_id);
    buf.extend_from_slice(&1i32.to_be_bytes()); // property count = 1
    let _ = write_string(&mut buf, "generic.movementSpeed");
    buf.extend_from_slice(&base_speed.to_be_bytes());
    let _ = write_varint(&mut buf, mod_count);
    if sprinting {
        buf.extend_from_slice(&valkyria_physics::PlayerPhysicsState::SPRINT_SPEED_UUID);
        buf.extend_from_slice(&f64::from(0.3_f32).to_be_bytes());
        buf.push(2u8);
    }
    if let Some(amp) = speed_amp_opt {
        let amount = f64::from(0.2_f32) * (f64::from(amp) + 1.0);
        buf.extend_from_slice(&SPEED_MODIFIER_UUID);
        buf.extend_from_slice(&amount.to_be_bytes());
        buf.push(2u8); // operation 2: multiply total
    }
    if let Some(amp) = slow_amp_opt {
        let amount = f64::from(-0.15_f32) * (f64::from(amp) + 1.0);
        buf.extend_from_slice(&SLOWNESS_MODIFIER_UUID);
        buf.extend_from_slice(&amount.to_be_bytes());
        buf.push(2u8); // operation 2: multiply total
    }
    WirePacket::new(0x20, buf)
}

pub(crate) fn pkt_destroy_entities(ids: &[i32]) -> WirePacket {
    let mut buf = Vec::with_capacity(5 + ids.len() * 5);
    let _ = write_varint(&mut buf, ids.len() as i32);
    for &id in ids {
        let _ = write_varint(&mut buf, id);
    }
    WirePacket::new(0x13, buf)
}

pub(crate) fn pkt_entity_rel_move(
    entity_id: i32,
    dx: i8,
    dy: i8,
    dz: i8,
    on_ground: bool,
) -> WirePacket {
    let mut buf = Vec::with_capacity(9);
    let _ = write_varint(&mut buf, entity_id);
    buf.push(dx as u8);
    buf.push(dy as u8);
    buf.push(dz as u8);
    buf.push(u8::from(on_ground));
    WirePacket::new(0x15, buf)
}

pub(crate) fn pkt_entity_look(
    entity_id: i32,
    yaw: f32,
    pitch: f32,
    on_ground: bool,
) -> WirePacket {
    let mut buf = Vec::with_capacity(8);
    let _ = write_varint(&mut buf, entity_id);
    buf.push(encode_angle_byte(yaw) as u8);
    buf.push(encode_angle_byte(pitch) as u8);
    buf.push(u8::from(on_ground));
    WirePacket::new(0x16, buf)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn pkt_entity_look_move(
    entity_id: i32,
    dx: i8,
    dy: i8,
    dz: i8,
    yaw: f32,
    pitch: f32,
    on_ground: bool,
) -> WirePacket {
    let mut buf = Vec::with_capacity(11);
    let _ = write_varint(&mut buf, entity_id);
    buf.push(dx as u8);
    buf.push(dy as u8);
    buf.push(dz as u8);
    buf.push(encode_angle_byte(yaw) as u8);
    buf.push(encode_angle_byte(pitch) as u8);
    buf.push(u8::from(on_ground));
    WirePacket::new(0x17, buf)
}

pub(crate) fn pkt_entity_teleport(
    entity_id: i32,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
    on_ground: bool,
) -> WirePacket {
    let mut buf = Vec::with_capacity(20);
    let _ = write_varint(&mut buf, entity_id);
    buf.extend_from_slice(&encode_fixed_pos(x).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_pos(y).to_be_bytes());
    buf.extend_from_slice(&encode_fixed_pos(z).to_be_bytes());
    buf.push(encode_angle_byte(yaw) as u8);
    buf.push(encode_angle_byte(pitch) as u8);
    buf.push(u8::from(on_ground));
    WirePacket::new(0x18, buf)
}

/// Encode `S04PacketEntityEquipment` (`0x04`): slot 0 = held item, 1..=4 = boots..helmet.
pub(crate) fn pkt_entity_equipment(entity_id: i32, slot: i16, item: Option<&ItemStack>) -> WirePacket {
    let mut buf = Vec::with_capacity(16);
    let _ = write_varint(&mut buf, entity_id);
    buf.extend_from_slice(&slot.to_be_bytes());
    let _ = write_item_stack(&mut buf, item);
    WirePacket::new(0x04, buf)
}

/// Encode `S0APacketUseBed` (`0x0A`).
pub(crate) fn pkt_use_bed(entity_id: i32, pos: BlockPos) -> WirePacket {
    let mut buf = Vec::with_capacity(13);
    let _ = write_varint(&mut buf, entity_id);
    buf.extend_from_slice(&pos.to_long_189().to_be_bytes());
    WirePacket::new(0x0A, buf)
}

/// Encode `S1BPacketEntityAttach` (`0x1B`): `vehicle_id == -1` dismounts.
pub(crate) fn pkt_entity_attach(entity_id: i32, vehicle_id: i32, leash: bool) -> WirePacket {
    let mut buf = Vec::with_capacity(9);
    buf.extend_from_slice(&entity_id.to_be_bytes());
    buf.extend_from_slice(&vehicle_id.to_be_bytes());
    buf.push(u8::from(leash));
    WirePacket::new(0x1B, buf)
}
