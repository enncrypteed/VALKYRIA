//! Clientbound play packets, ordered by their 1.8.9 wire IDs.
use super::*;

impl ServerPacket {
    /// Decode a clientbound play packet. Read fields in wire order.
    pub fn decode(packet_id: i32, payload: &[u8]) -> Result<Self, ProtoError> {
        let mut cur = Cursor::new(payload);
        match packet_id {
            0x00 => Ok(Self::KeepAlive(read_varint(&mut cur)?)),
            0x01 => Ok(Self::JoinGame {
                entity_id: read_i32(&mut cur)?,
                gamemode: read_u8(&mut cur)?,
                dimension: read_i8(&mut cur)?,
                difficulty: read_u8(&mut cur)?,
                max_players: read_u8(&mut cur)?,
                level_type: read_string_cur(&mut cur)?,
                reduced_debug_info: read_bool(&mut cur)?,
            }),
            0x02 => Ok(Self::Chat {
                json: read_string_cur(&mut cur)?,
                position: read_i8(&mut cur)?,
            }),
            0x03 => Ok(Self::TimeUpdate {
                world_age: read_i64(&mut cur)?,
                time_of_day: read_i64(&mut cur)?,
            }),
            0x04 => Ok(Self::EntityEquipment {
                entity_id: read_varint(&mut cur)?,
                slot: read_i16(&mut cur)?,
                item: read_item_stack(&mut cur)?,
            }),
            0x05 => Ok(Self::SpawnPosition(read_block_pos(&mut cur)?)),
            0x06 => Ok(Self::UpdateHealth {
                health: read_f32(&mut cur)?,
                food: read_varint(&mut cur)?,
                saturation: read_f32(&mut cur)?,
            }),
            0x07 => Ok(Self::Respawn {
                dimension: read_i32(&mut cur)?,
                difficulty: read_u8(&mut cur)?,
                gamemode: read_u8(&mut cur)?,
                level_type: read_string_cur(&mut cur)?,
            }),
            0x08 => Ok(Self::PlayerPosLook {
                x: read_f64(&mut cur)?,
                y: read_f64(&mut cur)?,
                z: read_f64(&mut cur)?,
                yaw: read_f32(&mut cur)?,
                pitch: read_f32(&mut cur)?,
                flags: read_u8(&mut cur)?,
            }),
            0x09 => Ok(Self::HeldItemChange(read_i8(&mut cur)?)),
            0x0A => Ok(Self::UseBed {
                entity_id: read_varint(&mut cur)?,
                pos: read_block_pos(&mut cur)?,
            }),
            0x0B => Ok(Self::EntityAnimation {
                entity_id: read_varint(&mut cur)?,
                animation: read_u8(&mut cur)?,
            }),
            0x0C => Ok(Self::SpawnPlayer {
                entity_id: read_varint(&mut cur)?,
                uuid: read_uuid(&mut cur)?,
                x_fixed: read_i32(&mut cur)?,
                y_fixed: read_i32(&mut cur)?,
                z_fixed: read_i32(&mut cur)?,
                yaw: read_i8(&mut cur)?,
                pitch: read_i8(&mut cur)?,
                current_item: read_i16(&mut cur)?,
                metadata: read_entity_metadata(&mut cur)?,
            }),
            0x0D => Ok(Self::CollectItem {
                collected_eid: read_varint(&mut cur)?,
                collector_eid: read_varint(&mut cur)?,
            }),
            0x0E => {
                let entity_id = read_varint(&mut cur)?;
                let obj_type = read_u8(&mut cur)?;
                let x_fixed = read_i32(&mut cur)?;
                let y_fixed = read_i32(&mut cur)?;
                let z_fixed = read_i32(&mut cur)?;
                let pitch = read_i8(&mut cur)?;
                let yaw = read_i8(&mut cur)?;
                let data = read_i32(&mut cur)?;
                let (vx, vy, vz) = if data > 0 {
                    (read_i16(&mut cur)?, read_i16(&mut cur)?, read_i16(&mut cur)?)
                } else {
                    (0, 0, 0)
                };
                Ok(Self::SpawnObject {
                    entity_id,
                    obj_type,
                    x_fixed,
                    y_fixed,
                    z_fixed,
                    pitch,
                    yaw,
                    data,
                    vx,
                    vy,
                    vz,
                })
            }
            0x0F => Ok(Self::SpawnMob {
                entity_id: read_varint(&mut cur)?,
                mob_type: read_u8(&mut cur)?,
                x_fixed: read_i32(&mut cur)?,
                y_fixed: read_i32(&mut cur)?,
                z_fixed: read_i32(&mut cur)?,
                yaw: read_i8(&mut cur)?,
                pitch: read_i8(&mut cur)?,
                head_pitch: read_i8(&mut cur)?,
                vx: read_i16(&mut cur)?,
                vy: read_i16(&mut cur)?,
                vz: read_i16(&mut cur)?,
                metadata: read_entity_metadata(&mut cur)?,
            }),
            0x10 => Ok(Self::SpawnPainting {
                entity_id: read_varint(&mut cur)?,
                title: read_string_cur(&mut cur)?,
                pos: read_block_pos(&mut cur)?,
                direction: read_u8(&mut cur)?,
            }),
            0x11 => Ok(Self::SpawnXpOrb {
                entity_id: read_varint(&mut cur)?,
                x_fixed: read_i32(&mut cur)?,
                y_fixed: read_i32(&mut cur)?,
                z_fixed: read_i32(&mut cur)?,
                count: read_i16(&mut cur)?,
            }),
            0x12 => Ok(Self::EntityVelocity {
                entity_id: read_varint(&mut cur)?,
                vx: read_i16(&mut cur)?,
                vy: read_i16(&mut cur)?,
                vz: read_i16(&mut cur)?,
            }),
            0x13 => {
                let count = read_varint(&mut cur)?;
                if !(0..=1_048_576).contains(&count) {
                    return Err(ProtoError::InvalidLength(count));
                }
                let cap = (count as usize).min(remaining_bytes(&cur));
                let mut ids = Vec::with_capacity(cap);
                for _ in 0..count {
                    ids.push(read_varint(&mut cur)?);
                }
                Ok(Self::DestroyEntities(ids))
            }
            0x14 => {
                let entity_id = read_varint(&mut cur)?;
                Ok(Self::EntityIdle { entity_id })
            }
            0x15 => Ok(Self::EntityRelMove {
                entity_id: read_varint(&mut cur)?,
                dx: read_i8(&mut cur)?,
                dy: read_i8(&mut cur)?,
                dz: read_i8(&mut cur)?,
                on_ground: read_bool(&mut cur)?,
            }),
            0x16 => Ok(Self::EntityLook {
                entity_id: read_varint(&mut cur)?,
                yaw: read_i8(&mut cur)?,
                pitch: read_i8(&mut cur)?,
                on_ground: read_bool(&mut cur)?,
            }),
            0x17 => Ok(Self::EntityLookMove {
                entity_id: read_varint(&mut cur)?,
                dx: read_i8(&mut cur)?,
                dy: read_i8(&mut cur)?,
                dz: read_i8(&mut cur)?,
                yaw: read_i8(&mut cur)?,
                pitch: read_i8(&mut cur)?,
                on_ground: read_bool(&mut cur)?,
            }),
            0x18 => Ok(Self::EntityTeleport {
                entity_id: read_varint(&mut cur)?,
                x_fixed: read_i32(&mut cur)?,
                y_fixed: read_i32(&mut cur)?,
                z_fixed: read_i32(&mut cur)?,
                yaw: read_i8(&mut cur)?,
                pitch: read_i8(&mut cur)?,
                on_ground: read_bool(&mut cur)?,
            }),
            0x19 => Ok(Self::EntityHeadLook {
                entity_id: read_varint(&mut cur)?,
                head_yaw: read_i8(&mut cur)?,
            }),
            0x1A => Ok(Self::EntityStatus {
                entity_id: read_i32(&mut cur)?,
                status: read_i8(&mut cur)?,
            }),
            0x1B => Ok(Self::EntityAttach {
                entity_id: read_i32(&mut cur)?,
                vehicle_id: read_i32(&mut cur)?,
                leash: read_bool(&mut cur)?,
            }),
            0x1C => Ok(Self::EntityMetadata {
                entity_id: read_varint(&mut cur)?,
                entries: read_entity_metadata(&mut cur)?,
            }),
            0x1D => {
                let entity_id = read_varint(&mut cur)?;
                let effect_id = read_i8(&mut cur)?;
                let amplifier = read_i8(&mut cur)?;
                let duration = read_varint(&mut cur)?;
                // S1DPacketEntityEffect.java:29 writes `(byte)(isShowParticles ? 1 : 0)`.
                // Therefore `1` on the wire means SHOW particles (`hide_particles = false`) and
                // `0` means HIDE particles (`hide_particles = true`).
                let hide_particles = !read_bool(&mut cur)?;
                Ok(Self::EntityEffect {
                    entity_id,
                    effect_id,
                    amplifier,
                    duration,
                    hide_particles,
                })
            }
            0x1E => {
                let entity_id = read_varint(&mut cur)?;
                // S1EPacketRemoveEntityEffect.java:24 reads an unsigned byte (`0..=255`).
                // Stored in `i8` for backwards compatibility; use `ServerPacket::effect_id_u8()`
                // to read the full unsigned `0..=255` value.
                let effect_id = read_u8(&mut cur)? as i8;
                Ok(Self::RemoveEntityEffect {
                    entity_id,
                    effect_id,
                })
            }
            0x1F => Ok(Self::SetExperience {
                bar: read_f32(&mut cur)?,
                level: read_varint(&mut cur)?,
                total_exp: read_varint(&mut cur)?,
            }),
            0x20 => {
                let entity_id = read_varint(&mut cur)?;
                let prop_count = read_i32(&mut cur)?;
                if !(0..=65_536).contains(&prop_count) {
                    return Err(ProtoError::InvalidLength(prop_count));
                }
                // Minimum wire size per property: 1 (empty key len) + 8 (f64) + 1 (mod_count=0) = 10 bytes.
                let prop_cap = (prop_count as usize).min(remaining_bytes(&cur) / 10);
                let mut properties = Vec::with_capacity(prop_cap);
                for _ in 0..prop_count {
                    let key = read_string_cur(&mut cur)?;
                    let base_value = read_f64(&mut cur)?;
                    let mod_count = read_varint(&mut cur)?;
                    if !(0..=65_536).contains(&mod_count) {
                        return Err(ProtoError::InvalidLength(mod_count));
                    }
                    // Each modifier is 16 (UUID) + 8 (f64) + 1 (i8) = 25 bytes.
                    let mod_cap = (mod_count as usize).min(remaining_bytes(&cur) / 25);
                    let mut modifiers = Vec::with_capacity(mod_cap);
                    for _ in 0..mod_count {
                        let uuid = read_uuid(&mut cur)?;
                        let amount = read_f64(&mut cur)?;
                        let operation = read_i8(&mut cur)?;
                        modifiers.push(EntityAttributeModifier {
                            uuid,
                            amount,
                            operation,
                        });
                    }
                    properties.push(EntityProperty {
                        key,
                        base_value,
                        modifiers,
                    });
                }
                Ok(Self::EntityProperties {
                    entity_id,
                    properties,
                })
            }
            0x21 => Ok(Self::ChunkData {
                chunk_x: read_i32(&mut cur)?,
                chunk_z: read_i32(&mut cur)?,
                ground_up: read_bool(&mut cur)?,
                bitmask: read_u16(&mut cur)?,
                data: read_byte_array(&mut cur)?,
            }),
            0x22 => {
                let chunk_x = read_i32(&mut cur)?;
                let chunk_z = read_i32(&mut cur)?;
                let count = read_varint(&mut cur)?;
                if !(0..=65_536).contains(&count) {
                    return Err(ProtoError::InvalidLength(count));
                }
                // Each record is at least 3 bytes (u16 crammed + 1-byte VarInt state).
                let cap = (count as usize).min(remaining_bytes(&cur) / 3);
                let mut records = Vec::with_capacity(cap);
                for _ in 0..count {
                    let crammed = read_u16(&mut cur)?;
                    let state_id = read_varint(&mut cur)? as u16;
                    let local_x = ((crammed >> 12) & 0x0F) as u8;
                    let local_z = ((crammed >> 8) & 0x0F) as u8;
                    let y = (crammed & 0xFF) as u8;
                    records.push(BlockChangeRecord {
                        local_x,
                        y,
                        local_z,
                        state_id,
                    });
                }
                Ok(Self::MultiBlockChange {
                    chunk_x,
                    chunk_z,
                    records,
                })
            }
            0x23 => Ok(Self::BlockChange {
                pos: read_block_pos(&mut cur)?,
                state_id: read_varint(&mut cur)? as u16,
            }),
            0x24 => {
                let pos = read_block_pos(&mut cur)?;
                let byte1 = read_u8(&mut cur)?;
                let byte2 = read_u8(&mut cur)?;
                let block_id = read_varint(&mut cur)? & 0x0FFF;
                Ok(Self::BlockAction {
                    pos,
                    byte1,
                    byte2,
                    block_id,
                })
            }
            0x25 => {
                let breaker_id = read_varint(&mut cur)?;
                let pos = read_block_pos(&mut cur)?;
                // S25PacketBlockBreakAnim.java:27 reads an unsigned byte (`0..=255`).
                // Stored in `i8` for backwards compatibility; use `ServerPacket::destroy_stage_u8()`
                // to read the full unsigned `0..=255` value.
                let destroy_stage = read_u8(&mut cur)? as i8;
                Ok(Self::BlockBreakAnim {
                    breaker_id,
                    pos,
                    destroy_stage,
                })
            }
            0x26 => {
                let has_sky = read_bool(&mut cur)?;
                let count = read_varint(&mut cur)?;
                if !(0..=4_096).contains(&count) {
                    return Err(ProtoError::InvalidLength(count));
                }
                // Headers are already contiguous in the frame. Walk them in place
                // while the main cursor advances through the column data.
                let count = count as usize;
                if count > remaining_bytes(&cur) / (10 + 256) {
                    return Err(ProtoError::Io(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "truncated S26PacketMapChunkBulk columns",
                    )));
                }
                let headers = take_checked(&mut cur, count * 10);
                let mut chunks = Vec::with_capacity(count);
                for header in headers.as_chunks::<10>().0 {
                    let mut fields = Cursor::new(header.as_slice());
                    let chunk_x = read_i32(&mut fields)?;
                    let chunk_z = read_i32(&mut fields)?;
                    let bitmask = read_u16(&mut fields)?;
                    let sections = bitmask.count_ones() as usize;
                    let data_len = chunk_data_byte_len(sections, has_sky, true);
                    if data_len > remaining_bytes(&cur) {
                        return Err(ProtoError::Io(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "truncated S26PacketMapChunkBulk chunk column data",
                        )));
                    }
                    let data = take_checked(&mut cur, data_len).to_vec();
                    chunks.push(BulkChunkData {
                        chunk_x,
                        chunk_z,
                        bitmask,
                        data,
                    });
                }
                Ok(Self::MapChunkBulk { has_sky, chunks })
            }
            0x27 => {
                let x = read_f32(&mut cur)?;
                let y = read_f32(&mut cur)?;
                let z = read_f32(&mut cur)?;
                let radius = read_f32(&mut cur)?;
                let count = read_i32(&mut cur)?;
                if !(0..=1_048_576).contains(&count) {
                    return Err(ProtoError::InvalidLength(count));
                }
                let cap = (count as usize).min(remaining_bytes(&cur) / 3);
                let mut affected_blocks = Vec::with_capacity(cap);
                for _ in 0..count {
                    let dx = read_i8(&mut cur)?;
                    let dy = read_i8(&mut cur)?;
                    let dz = read_i8(&mut cur)?;
                    affected_blocks.push((dx, dy, dz));
                }
                let player_motion = [
                    read_f32(&mut cur)?,
                    read_f32(&mut cur)?,
                    read_f32(&mut cur)?,
                ];
                Ok(Self::Explosion {
                    x,
                    y,
                    z,
                    radius,
                    affected_blocks,
                    player_motion,
                })
            }
            0x28 => Ok(Self::Effect {
                effect_id: read_i32(&mut cur)?,
                pos: read_block_pos(&mut cur)?,
                data: read_i32(&mut cur)?,
                disable_relative_volume: read_bool(&mut cur)?,
            }),
            0x29 => Ok(Self::SoundEffect {
                sound_name: read_string_cur(&mut cur)?,
                x_fixed8: read_i32(&mut cur)?,
                y_fixed8: read_i32(&mut cur)?,
                z_fixed8: read_i32(&mut cur)?,
                volume: read_f32(&mut cur)?,
                pitch: read_u8(&mut cur)?,
            }),
            0x2A => {
                let particle_id = read_i32(&mut cur)?;
                let long_distance = read_bool(&mut cur)?;
                let x = read_f32(&mut cur)?;
                let y = read_f32(&mut cur)?;
                let z = read_f32(&mut cur)?;
                let offset_x = read_f32(&mut cur)?;
                let offset_y = read_f32(&mut cur)?;
                let offset_z = read_f32(&mut cur)?;
                let particle_data = read_f32(&mut cur)?;
                let count = read_i32(&mut cur)?;
                let arg_count = match particle_id {
                    36 => 2,
                    37 | 38 => 1,
                    _ => 0,
                };
                let mut extra_args = Vec::with_capacity(arg_count);
                for _ in 0..arg_count {
                    extra_args.push(read_varint(&mut cur)?);
                }
                Ok(Self::Particles {
                    particle_id,
                    long_distance,
                    x,
                    y,
                    z,
                    offset_x,
                    offset_y,
                    offset_z,
                    particle_data,
                    count,
                    extra_args,
                })
            }
            0x2B => Ok(Self::ChangeGameState {
                reason: read_u8(&mut cur)?,
                value: read_f32(&mut cur)?,
            }),
            0x2C => Ok(Self::SpawnGlobalEntity {
                entity_id: read_varint(&mut cur)?,
                kind: read_i8(&mut cur)?,
                x_fixed: read_i32(&mut cur)?,
                y_fixed: read_i32(&mut cur)?,
                z_fixed: read_i32(&mut cur)?,
            }),
            0x2D => {
                let window_id = read_u8(&mut cur)?;
                let window_type = read_string_cur(&mut cur)?;
                let title_json = read_string_cur(&mut cur)?;
                let slot_count = read_u8(&mut cur)?;
                let entity_id = if window_type == "EntityHorse" {
                    Some(read_i32(&mut cur)?)
                } else {
                    None
                };
                Ok(Self::OpenWindow {
                    window_id,
                    window_type,
                    title_json,
                    slot_count,
                    entity_id,
                })
            }
            0x2E => Ok(Self::CloseWindow(read_u8(&mut cur)?)),
            0x2F => Ok(Self::SetSlot {
                window_id: read_i8(&mut cur)?,
                slot: read_i16(&mut cur)?,
                item: read_item_stack(&mut cur)?,
            }),
            0x30 => {
                let window_id = read_u8(&mut cur)?;
                let count = read_i16(&mut cur)?;
                if count < 0 {
                    return Err(ProtoError::InvalidLength(i32::from(count)));
                }
                // Minimum wire size per slot is 2 bytes (-1i16 empty slot).
                let cap = (count as usize).min(remaining_bytes(&cur) / 2);
                let mut items = Vec::with_capacity(cap);
                for _ in 0..count {
                    items.push(read_item_stack(&mut cur)?);
                }
                Ok(Self::WindowItems { window_id, items })
            }
            0x31 => Ok(Self::WindowProperty {
                window_id: read_u8(&mut cur)?,
                property: read_i16(&mut cur)?,
                value: read_i16(&mut cur)?,
            }),
            0x32 => Ok(Self::ConfirmTransaction {
                window_id: read_u8(&mut cur)?,
                action_number: read_i16(&mut cur)?,
                accepted: read_bool(&mut cur)?,
            }),
            0x33 => {
                let pos = read_block_pos(&mut cur)?;
                let lines_json = [
                    read_string_cur(&mut cur)?,
                    read_string_cur(&mut cur)?,
                    read_string_cur(&mut cur)?,
                    read_string_cur(&mut cur)?,
                ];
                Ok(Self::UpdateSign { pos, lines_json })
            }
            0x34 => {
                let map_id = read_varint(&mut cur)?;
                let scale = read_i8(&mut cur)?;
                let pos = cur.position() as usize;
                let raw_tail = payload.get(pos..).unwrap_or(&[]).to_vec();
                Ok(Self::MapData {
                    map_id,
                    scale,
                    raw_tail,
                })
            }
            0x35 => Ok(Self::UpdateTileEntity {
                pos: read_block_pos(&mut cur)?,
                action: read_u8(&mut cur)?,
                nbt: read_optional_nbt(&mut cur)?,
            }),
            0x36 => Ok(Self::SignEditorOpen(read_block_pos(&mut cur)?)),
            0x37 => {
                let count = read_varint(&mut cur)?;
                if !(0..=65_536).contains(&count) {
                    return Err(ProtoError::InvalidLength(count));
                }
                let cap = (count as usize).min(remaining_bytes(&cur) / 2);
                let mut stats = Vec::with_capacity(cap);
                for _ in 0..count {
                    let name = read_string_cur(&mut cur)?;
                    let value = read_varint(&mut cur)?;
                    stats.push((name, value));
                }
                Ok(Self::Statistics(stats))
            }
            0x38 => {
                let action = read_varint(&mut cur)?;
                let count = read_varint(&mut cur)?;
                if !(0..=65_536).contains(&count) {
                    return Err(ProtoError::InvalidLength(count));
                }
                // Each entry starts with a 16-byte UUID.
                let cap = (count as usize).min(remaining_bytes(&cur) / 16);
                let mut entries = Vec::with_capacity(cap);
                for _ in 0..count {
                    let uuid = read_uuid(&mut cur)?;
                    let mut name = None;
                    let mut properties = Vec::new();
                    let mut gamemode = None;
                    let mut ping = None;
                    let mut display_name = None;
                    match action {
                        0 => {
                            name = Some(read_string_cur(&mut cur)?);
                            let prop_count = read_varint(&mut cur)?;
                            if !(0..=65_536).contains(&prop_count) {
                                return Err(ProtoError::InvalidLength(prop_count));
                            }
                            // Minimum wire size per property: 1 (name len) + 1 (val len) + 1 (signed bool) = 3 bytes.
                            let prop_cap = (prop_count as usize).min(remaining_bytes(&cur) / 3);
                            properties.reserve(prop_cap);
                            for _ in 0..prop_count {
                                let prop_name = read_string_cur(&mut cur)?;
                                let prop_val = read_string_cur(&mut cur)?;
                                let sig = if read_bool(&mut cur)? {
                                    Some(read_string_cur(&mut cur)?)
                                } else {
                                    None
                                };
                                properties.push((prop_name, prop_val, sig));
                            }
                            gamemode = Some(read_varint(&mut cur)?);
                            ping = Some(read_varint(&mut cur)?);
                            if read_bool(&mut cur)? {
                                display_name = Some(read_string_cur(&mut cur)?);
                            }
                        }
                        1 => {
                            gamemode = Some(read_varint(&mut cur)?);
                        }
                        2 => {
                            ping = Some(read_varint(&mut cur)?);
                        }
                        3 => {
                            if read_bool(&mut cur)? {
                                display_name = Some(read_string_cur(&mut cur)?);
                            }
                        }
                        4 => {}
                        other => {
                            return Err(ProtoError::InvalidPacket(format!(
                                "unknown S38PacketPlayerListItem action: {other}"
                            )));
                        }
                    }
                    entries.push(PlayerListEntry {
                        uuid,
                        name,
                        properties,
                        gamemode,
                        ping,
                        display_name,
                    });
                }
                Ok(Self::PlayerListUpdate { action, entries })
            }
            0x39 => Ok(Self::PlayerAbilities {
                flags: read_u8(&mut cur)?,
                fly_speed: read_f32(&mut cur)?,
                walk_speed: read_f32(&mut cur)?,
            }),
            0x3A => {
                let count = read_varint(&mut cur)?;
                if !(0..=65_536).contains(&count) {
                    return Err(ProtoError::InvalidLength(count));
                }
                let cap = (count as usize).min(remaining_bytes(&cur));
                let mut matches = Vec::with_capacity(cap);
                for _ in 0..count {
                    matches.push(read_string_cur(&mut cur)?);
                }
                Ok(Self::TabComplete(matches))
            }
            0x3B => {
                let name = read_string_cur(&mut cur)?;
                let mode = read_i8(&mut cur)?;
                let (value, render_type) = if mode == 0 || mode == 2 {
                    (
                        Some(read_string_cur(&mut cur)?),
                        Some(read_string_cur(&mut cur)?),
                    )
                } else {
                    (None, None)
                };
                Ok(Self::ScoreboardObjective {
                    name,
                    mode,
                    value,
                    render_type,
                })
            }
            0x3C => {
                let item_name = read_string_cur(&mut cur)?;
                let action_raw = read_varint(&mut cur)?;
                if !(0..=1).contains(&action_raw) {
                    return Err(ProtoError::InvalidPacket(format!(
                        "unknown S3CPacketUpdateScore action: {action_raw}"
                    )));
                }
                let action = action_raw as i8;
                let objective_name = read_string_cur(&mut cur)?;
                let value = if action != 1 {
                    read_varint(&mut cur)?
                } else {
                    0
                };
                Ok(Self::UpdateScore {
                    item_name,
                    action,
                    objective_name,
                    value,
                })
            }
            0x3D => Ok(Self::DisplayScoreboard {
                position: read_i8(&mut cur)?,
                score_name: read_string_cur(&mut cur)?,
            }),
            0x3E => {
                let name = read_string_cur(&mut cur)?;
                let mode = read_i8(&mut cur)?;
                let (display_name, prefix, suffix, friendly_flags, name_tag_visibility, color) =
                    if mode == 0 || mode == 2 {
                        let display_name = Some(read_string_cur(&mut cur)?);
                        let prefix = Some(read_string_cur(&mut cur)?);
                        let suffix = Some(read_string_cur(&mut cur)?);
                        let friendly_flags = read_u8(&mut cur)?;
                        let name_tag_visibility = Some(read_string_cur(&mut cur)?);
                        let color = read_i8(&mut cur)?;
                        (
                            display_name,
                            prefix,
                            suffix,
                            friendly_flags,
                            name_tag_visibility,
                            color,
                        )
                    } else {
                        (None, None, None, 0, None, -1)
                    };
                let players = if mode == 0 || mode == 3 || mode == 4 {
                    let count = read_varint(&mut cur)?;
                    if !(0..=65_536).contains(&count) {
                        return Err(ProtoError::InvalidLength(count));
                    }
                    let cap = (count as usize).min(remaining_bytes(&cur));
                    let mut list = Vec::with_capacity(cap);
                    for _ in 0..count {
                        list.push(read_string_cur(&mut cur)?);
                    }
                    list
                } else {
                    Vec::new()
                };
                Ok(Self::Teams {
                    name,
                    mode,
                    display_name,
                    prefix,
                    suffix,
                    friendly_flags,
                    name_tag_visibility,
                    color,
                    players,
                })
            }
            0x3F => {
                let channel = read_string_cur(&mut cur)?;
                let pos = cur.position() as usize;
                let remaining = payload.len().saturating_sub(pos);
                if remaining > 1_048_576 {
                    return Err(ProtoError::InvalidLength(
                        remaining.min(i32::MAX as usize) as i32,
                    ));
                }
                let data = payload.get(pos..).unwrap_or(&[]).to_vec();
                Ok(Self::CustomPayload { channel, data })
            }
            0x40 => Ok(Self::Disconnect(read_string_cur(&mut cur)?)),
            0x41 => Ok(Self::ServerDifficulty(read_u8(&mut cur)?)),
            0x42 => {
                let event = read_varint(&mut cur)?;
                let pos = cur.position() as usize;
                let raw_tail = payload.get(pos..).unwrap_or(&[]).to_vec();
                Ok(Self::CombatEvent { event, raw_tail })
            }
            0x43 => Ok(Self::Camera(read_varint(&mut cur)?)),
            0x44 => {
                let action = read_varint(&mut cur)?;
                let pos = cur.position() as usize;
                let raw_tail = payload.get(pos..).unwrap_or(&[]).to_vec();
                Ok(Self::WorldBorder { action, raw_tail })
            }
            0x45 => {
                let action = read_varint(&mut cur)?;
                match action {
                    0 | 1 => {
                        let text_json = Some(read_string_cur(&mut cur)?);
                        Ok(Self::Title {
                            action,
                            text_json,
                            fade_in: 0,
                            stay: 0,
                            fade_out: 0,
                        })
                    }
                    2 => {
                        let fade_in = read_i32(&mut cur)?;
                        let stay = read_i32(&mut cur)?;
                        let fade_out = read_i32(&mut cur)?;
                        Ok(Self::Title {
                            action,
                            text_json: None,
                            fade_in,
                            stay,
                            fade_out,
                        })
                    }
                    3 | 4 => Ok(Self::Title {
                        action,
                        text_json: None,
                        fade_in: 0,
                        stay: 0,
                        fade_out: 0,
                    }),
                    other => Err(ProtoError::InvalidPacket(format!(
                        "unknown S45PacketTitle action: {other}"
                    ))),
                }
            }
            0x46 => Ok(Self::SetCompression(read_varint(&mut cur)?)),
            0x47 => Ok(Self::PlayerListHeaderFooter {
                header_json: read_string_cur(&mut cur)?,
                footer_json: read_string_cur(&mut cur)?,
            }),
            0x48 => Ok(Self::ResourcePackSend {
                url: read_string_cur(&mut cur)?,
                hash: read_string_cur(&mut cur)?,
            }),
            0x49 => Ok(Self::UpdateEntityNbt {
                entity_id: read_varint(&mut cur)?,
                nbt: read_optional_nbt(&mut cur)?,
            }),
            id => Ok(Self::Unknown {
                id,
                len: payload.len(),
            }),
        }
    }
}
