//! Protocol 47 packet dispatch and the shared wire format.

mod entities;
mod metadata;
mod players;
mod world;
#[cfg(test)]
mod packet_decode_tests;

pub(crate) use entities::*;
pub(crate) use metadata::*;
pub(crate) use players::*;
pub(crate) use world::*;

use std::io::{Cursor, Read};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc;

use valkyria_core::BlockPos;
use valkyria_nbt::{
    ItemStack, NbtCompound, read_item_stack, write_item_stack, write_optional_nbt,
};
use valkyria_protocol::{
    ProtoError, read_varint, write_string, write_varint,
};

use crate::*;

#[derive(Debug, Clone)]
pub(crate) struct WirePacket {
    pub(crate) id: i32,
    pub(crate) payload: Vec<u8>,
}

impl WirePacket {
    pub(crate) fn new(id: i32, payload: Vec<u8>) -> Self {
        Self { id, payload }
    }
}

pub(crate) enum ServerEvent {
    PlayerJoined {
        conn_id: u64,
        username: String,
        uuid_str: String,
        uuid_bytes: [u8; 16],
        tx: mpsc::Sender<WriterCmd>,
    },
    PacketReceived {
        conn_id: u64,
        packet: DecodedClientPacket,
    },
    PlayerDisconnected {
        conn_id: u64,
    },
    UpdateLanSettings {
        gamemode: u8,
        allow_cheats: bool,
    },
    SetDifficulty(u8),
    LockDifficulty,
    SaveWorld,
    Shutdown,
}

pub(crate) enum WriterCmd {
    Send(WirePacket),
    DisconnectAndClose(WirePacket),
}

// Handshake, status and login

pub(crate) static NEXT_CONN_ID: AtomicU64 = AtomicU64::new(1);


// Decode serverbound play packets (protocol 47)

#[derive(Debug)]
pub(crate) enum DecodedClientPacket {
    KeepAlive(i32),
    ChatMessage(String),
    UseEntity {
        target_id: i32,
        action: i32,
        hit_vec: Option<[f32; 3]>,
    },
    PlayerOnGround(bool),
    PlayerPosition {
        x: f64,
        y: f64,
        z: f64,
        on_ground: bool,
    },
    PlayerLook {
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    PlayerPosLook {
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    PlayerDigging {
        status: i32,
        pos: BlockPos,
        #[allow(dead_code)]
        face: i8,
    },
    PlayerBlockPlacement {
        pos: BlockPos,
        face: i8,
        held_item: Option<ItemStack>,
        cursor_x: u8,
        cursor_y: u8,
        cursor_z: u8,
    },
    HeldItemChange(i16),
    Animation,
    EntityAction {
        action_id: i32,
        action_param: i32,
    },
    SteerVehicle {
        sideways: f32,
        forward: f32,
        flags: u8,
    },
    CloseWindow(u8),
    ClickWindow {
        window_id: u8,
        slot: i16,
        button: i8,
        action_number: i16,
        mode: i8,
        #[allow(dead_code)]
        clicked_item: Option<ItemStack>,
    },
    ConfirmTransaction {
        window_id: i8,
        action_number: i16,
        accepted: bool,
    },
    CreativeInventoryAction {
        slot: i16,
        item: Option<ItemStack>,
    },
    EnchantItem {
        window_id: u8,
        enchantment: i8,
    },
    UpdateSign {
        pos: BlockPos,
        lines_json: [String; 4],
    },
    PlayerAbilities {
        flags: u8,
    },
    TabComplete {
        text: String,
        #[allow(dead_code)]
        looked_at_block: Option<BlockPos>,
    },
    ClientSettings {
        view_distance: i8,
        #[allow(dead_code)]
        chat_mode: i8,
        skin_parts: u8,
    },
    ClientStatus(i32),
    CustomPayload {
        channel: String,
        data: Vec<u8>,
    },
    Spectate {
        target_uuid: [u8; 16],
    },
    ResourcePackStatus {
        hash: String,
        status: i32,
    },
}

/// `ChatAllowedCharacters.isAllowedCharacter` (delegated to `valkyria-core`).
#[inline]
pub(crate) const fn is_chat_allowed_char(c: char) -> bool {
    valkyria_core::is_chat_allowed_char(c)
}

/// `ChatAllowedCharacters.filterAllowedCharacters` (delegated to `valkyria-core`).
#[inline]
pub(crate) fn filter_chat_allowed_chars(s: &str) -> String {
    valkyria_core::filter_chat_allowed_chars(s)
}

/// Read a Protocol 47 string and enforce exact vanilla `PacketBuffer.readStringFromBuffer(maxLen)`
/// (`PacketBuffer.java:191-205`): reject `byte_len < 0` or `byte_len > max_chars * 4` BEFORE
/// allocating, check `byte_len <= remaining`, lossy UTF-8 decode, and enforce Java UTF-16
/// `String.length() <= max_chars`.
pub(crate) fn read_string_max(
    cur: &mut Cursor<&[u8]>,
    max_chars: usize,
) -> Result<String, ProtoError> {
    let byte_len = read_varint(cur)?;
    let max_bytes = (max_chars as i64).saturating_mul(4).min(i32::MAX as i64) as i32;
    if byte_len < 0 || byte_len > max_bytes {
        return Err(ProtoError::InvalidLength(byte_len));
    }
    let byte_len_usize = byte_len as usize;
    let remaining = cur.get_ref().len().saturating_sub(cur.position() as usize);
    if byte_len_usize > remaining {
        return Err(ProtoError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "unexpected EOF while reading string",
        )));
    }
    let mut buf = vec![0u8; byte_len_usize];
    cur.read_exact(&mut buf)?;
    let s = String::from_utf8_lossy(&buf).into_owned();
    let utf16_len = s.encode_utf16().count();
    if utf16_len > max_chars {
        return Err(ProtoError::InvalidPacket(format!(
            "string length {utf16_len} exceeds max {max_chars}",
        )));
    }
    Ok(s)
}

pub(crate) fn decode_client_packet(id: i32, payload: &[u8]) -> Result<DecodedClientPacket, ProtoError> {
    let mut cur = Cursor::new(payload);
    match id {
        0x00 => Ok(DecodedClientPacket::KeepAlive(read_varint(&mut cur)?)),
        0x01 => Ok(DecodedClientPacket::ChatMessage(read_string_max(&mut cur, 100)?)),
        0x02 => {
            let target_id = read_varint(&mut cur)?;
            let action = read_varint(&mut cur)?;
            let hit_vec = if action == 2 {
                Some([
                    read_f32(&mut cur)?,
                    read_f32(&mut cur)?,
                    read_f32(&mut cur)?,
                ])
            } else {
                None
            };
            Ok(DecodedClientPacket::UseEntity {
                target_id,
                action,
                hit_vec,
            })
        }
        0x03 => Ok(DecodedClientPacket::PlayerOnGround(read_bool(&mut cur)?)),
        0x04 => {
            let x = read_f64(&mut cur)?;
            let y = read_f64(&mut cur)?;
            let z = read_f64(&mut cur)?;
            let on_ground = read_bool(&mut cur)?;
            Ok(DecodedClientPacket::PlayerPosition { x, y, z, on_ground })
        }
        0x05 => {
            let yaw = read_f32(&mut cur)?;
            let pitch = read_f32(&mut cur)?;
            let on_ground = read_bool(&mut cur)?;
            Ok(DecodedClientPacket::PlayerLook {
                yaw,
                pitch,
                on_ground,
            })
        }
        0x06 => {
            let x = read_f64(&mut cur)?;
            let y = read_f64(&mut cur)?;
            let z = read_f64(&mut cur)?;
            let yaw = read_f32(&mut cur)?;
            let pitch = read_f32(&mut cur)?;
            let on_ground = read_bool(&mut cur)?;
            Ok(DecodedClientPacket::PlayerPosLook {
                x,
                y,
                z,
                yaw,
                pitch,
                on_ground,
            })
        }
        0x07 => {
            let status = read_varint(&mut cur)?;
            let pos = BlockPos::from_long_189(read_i64(&mut cur)?);
            let face = read_i8(&mut cur)?;
            Ok(DecodedClientPacket::PlayerDigging { status, pos, face })
        }
        0x08 => {
            let pos = BlockPos::from_long_189(read_i64(&mut cur)?);
            let face = read_i8(&mut cur)?;
            let held_item = read_item_stack(&mut cur)?;
            let cursor_x = read_u8(&mut cur)?;
            let cursor_y = read_u8(&mut cur)?;
            let cursor_z = read_u8(&mut cur)?;
            Ok(DecodedClientPacket::PlayerBlockPlacement {
                pos,
                face,
                held_item,
                cursor_x,
                cursor_y,
                cursor_z,
            })
        }
        0x09 => Ok(DecodedClientPacket::HeldItemChange(read_i16(&mut cur)?)),
        0x0A => Ok(DecodedClientPacket::Animation),
        0x0B => {
            let _entity_id = read_varint(&mut cur)?;
            let action_id = read_varint(&mut cur)?;
            let action_param = read_varint(&mut cur)?;
            Ok(DecodedClientPacket::EntityAction {
                action_id,
                action_param,
            })
        }
        0x0C => {
            let sideways = read_f32(&mut cur)?;
            let forward = read_f32(&mut cur)?;
            let flags = read_u8(&mut cur)?;
            Ok(DecodedClientPacket::SteerVehicle {
                sideways,
                forward,
                flags,
            })
        }
        0x0D => Ok(DecodedClientPacket::CloseWindow(read_u8(&mut cur)?)),
        0x0E => {
            let window_id = read_u8(&mut cur)?;
            let slot = read_i16(&mut cur)?;
            let button = read_i8(&mut cur)?;
            let action_number = read_i16(&mut cur)?;
            let mode = read_i8(&mut cur)?;
            let clicked_item = read_item_stack(&mut cur)?;
            Ok(DecodedClientPacket::ClickWindow {
                window_id,
                slot,
                button,
                action_number,
                mode,
                clicked_item,
            })
        }
        0x0F => {
            let window_id = read_i8(&mut cur)?;
            let action_number = read_i16(&mut cur)?;
            let accepted = read_bool(&mut cur)?;
            Ok(DecodedClientPacket::ConfirmTransaction {
                window_id,
                action_number,
                accepted,
            })
        }
        0x10 => {
            let slot = read_i16(&mut cur)?;
            let item = read_item_stack(&mut cur)?;
            Ok(DecodedClientPacket::CreativeInventoryAction { slot, item })
        }
        0x11 => {
            let window_id = read_u8(&mut cur)?;
            let enchantment = read_i8(&mut cur)?;
            Ok(DecodedClientPacket::EnchantItem {
                window_id,
                enchantment,
            })
        }
        0x12 => {
            let pos = BlockPos::from_long_189(read_i64(&mut cur)?);
            let lines_json = [
                read_string_max(&mut cur, 384)?,
                read_string_max(&mut cur, 384)?,
                read_string_max(&mut cur, 384)?,
                read_string_max(&mut cur, 384)?,
            ];
            Ok(DecodedClientPacket::UpdateSign { pos, lines_json })
        }
        0x13 => {
            let flags = read_u8(&mut cur)?;
            let _fly_speed = read_f32(&mut cur)?;
            let _walk_speed = read_f32(&mut cur)?;
            Ok(DecodedClientPacket::PlayerAbilities { flags })
        }
        0x14 => {
            let text = read_string_max(&mut cur, 32767)?;
            let has_pos = read_bool(&mut cur)?;
            let looked_at_block = if has_pos {
                Some(BlockPos::from_long_189(read_i64(&mut cur)?))
            } else {
                None
            };
            Ok(DecodedClientPacket::TabComplete {
                text,
                looked_at_block,
            })
        }
        0x15 => {
            let _locale = read_string_max(&mut cur, 7)?;
            let view_distance = read_i8(&mut cur)?;
            let chat_mode = read_i8(&mut cur)?;
            let _chat_colors = read_bool(&mut cur)?;
            let skin_parts = read_u8(&mut cur)?;
            Ok(DecodedClientPacket::ClientSettings {
                view_distance,
                chat_mode,
                skin_parts,
            })
        }
        0x16 => Ok(DecodedClientPacket::ClientStatus(read_varint(&mut cur)?)),
        0x17 => {
            let channel = read_string_max(&mut cur, 20)?;
            let pos = cur.position() as usize;
            let data = payload.get(pos..).unwrap_or(&[]).to_vec();
            if data.len() > 32767 {
                return Err(ProtoError::InvalidPacket(format!(
                    "custom payload length {} exceeds max 32767",
                    data.len()
                )));
            }
            Ok(DecodedClientPacket::CustomPayload { channel, data })
        }
        0x18 => {
            let mut target_uuid = [0u8; 16];
            cur.read_exact(&mut target_uuid)?;
            Ok(DecodedClientPacket::Spectate { target_uuid })
        }
        0x19 => {
            let hash = read_string_max(&mut cur, 40)?;
            let status = read_varint(&mut cur)?;
            Ok(DecodedClientPacket::ResourcePackStatus { hash, status })
        }
        _ => Err(ProtoError::UnexpectedPacket(id)),
    }
}

// Connection, chat and basic player updates.

pub(crate) fn pkt_keep_alive(id: i32) -> WirePacket {
    let mut buf = Vec::with_capacity(5);
    let _ = write_varint(&mut buf, id);
    WirePacket::new(0x00, buf)
}

pub(crate) fn pkt_join_game(
    entity_id: i32,
    gamemode: u8,
    dimension: i8,
    difficulty: u8,
    max_players: u8,
    level_type: &str,
    reduced_debug_info: bool,
) -> WirePacket {
    let mut buf = Vec::with_capacity(32);
    buf.extend_from_slice(&entity_id.to_be_bytes());
    buf.push(gamemode & 0x0B); // Preserve gamemode (0x03) + hardcore flag (0x08) (S01PacketJoinGame.java:56-59)
    buf.push(dimension as u8);
    buf.push(difficulty & 0x03);
    buf.push(max_players);
    let _ = write_string(&mut buf, level_type);
    buf.push(u8::from(reduced_debug_info));
    WirePacket::new(0x01, buf)
}

pub(crate) fn pkt_chat(json: &str, position: i8) -> WirePacket {
    let mut buf = Vec::with_capacity(json.len() + 6);
    let _ = write_string(&mut buf, json);
    buf.push(position as u8);
    WirePacket::new(0x02, buf)
}

pub(crate) fn pkt_chat_text(text: &str, color: Option<&str>, position: i8) -> WirePacket {
    let json = match color {
        Some(c) => format!(
            r#"{{"text":"{}","color":"{}"}}"#,
            escape_json_str(text),
            escape_json_str(c)
        ),
        None => format!(r#"{{"text":"{}"}}"#, escape_json_str(text)),
    };
    pkt_chat(&json, position)
}

/// Encode vanilla 1.8.9 player chat `S02PacketChat` (`NetHandlerPlayServer.java:669` +
/// `EntityPlayer.getDisplayName()` + `Entity.getHoverEvent()`):
/// `{"translate":"chat.type.text","with":[{"insertion":"<name>","clickEvent":{"action":"suggest_command","value":"/msg <name> "},"hoverEvent":{"action":"show_entity","value":"{id:\"<uuid>\",name:\"<name>\"}"},"text":"<name>"},"<message>"]}`
pub(crate) fn pkt_chat_player(username: &str, uuid_str: &str, message: &str) -> WirePacket {
    let name_json = escape_json_str(username);
    let msg_json = escape_json_str(message);
    let nbt_uuid = uuid_str.replace('"', r#"\""#);
    let nbt_name = username.replace('"', r#"\""#);
    let hover_val = format!(r#"{{id:"{nbt_uuid}",name:"{nbt_name}"}}"#);
    let hover_val_json = escape_json_str(&hover_val);
    let json = format!(
        r#"{{"translate":"chat.type.text","with":[{{"insertion":"{name_json}","clickEvent":{{"action":"suggest_command","value":"/msg {name_json} "}},"hoverEvent":{{"action":"show_entity","value":"{hover_val_json}"}},"text":"{name_json}"}},"{msg_json}"]}}"#,
    );
    pkt_chat(&json, 0)
}

pub(crate) fn pkt_time_update(world_age: i64, time_of_day: i64) -> WirePacket {
    let mut buf = Vec::with_capacity(16);
    buf.extend_from_slice(&world_age.to_be_bytes());
    buf.extend_from_slice(&time_of_day.to_be_bytes());
    WirePacket::new(0x03, buf)
}

/// Encode `S03PacketTimeUpdate` (`0x03`) honoring `doDaylightCycle` (`S03PacketTimeUpdate.java:15-24`):
/// when `do_daylight_cycle == false`, `time_of_day` is negated (with `0 -> -1`) so the client freezes sun/moon.
pub(crate) fn pkt_time_update_with_cycle(
    world_age: i64,
    time_of_day: i64,
    do_daylight_cycle: bool,
) -> WirePacket {
    let encoded_time = if do_daylight_cycle {
        time_of_day
    } else {
        let neg = -time_of_day;
        if neg == 0 { -1 } else { neg }
    };
    pkt_time_update(world_age, encoded_time)
}

pub(crate) fn pkt_spawn_position(pos: BlockPos) -> WirePacket {
    WirePacket::new(0x05, pos.to_long_189().to_be_bytes().to_vec())
}

pub(crate) fn pkt_update_health(health: f32, food: i32, saturation: f32) -> WirePacket {
    let mut buf = Vec::with_capacity(13);
    buf.extend_from_slice(&health.to_be_bytes());
    let _ = write_varint(&mut buf, food);
    buf.extend_from_slice(&saturation.to_be_bytes());
    WirePacket::new(0x06, buf)
}

pub(crate) fn pkt_respawn(dimension: i32, difficulty: u8, gamemode: u8, level_type: &str) -> WirePacket {
    let mut buf = Vec::with_capacity(24);
    buf.extend_from_slice(&dimension.to_be_bytes());
    buf.push(difficulty & 0x03);
    buf.push(gamemode & 0x03);
    let _ = write_string(&mut buf, level_type);
    WirePacket::new(0x07, buf)
}

pub(crate) fn pkt_player_pos_look(x: f64, y: f64, z: f64, yaw: f32, pitch: f32, flags: u8) -> WirePacket {
    let mut buf = Vec::with_capacity(33);
    buf.extend_from_slice(&x.to_be_bytes());
    buf.extend_from_slice(&y.to_be_bytes());
    buf.extend_from_slice(&z.to_be_bytes());
    buf.extend_from_slice(&yaw.to_be_bytes());
    buf.extend_from_slice(&pitch.to_be_bytes());
    buf.push(flags);
    WirePacket::new(0x08, buf)
}

pub(crate) fn pkt_held_item_change(slot: i8) -> WirePacket {
    WirePacket::new(0x09, vec![slot as u8])
}

pub(crate) fn pkt_entity_animation(entity_id: i32, animation: u8) -> WirePacket {
    let mut buf = Vec::with_capacity(6);
    let _ = write_varint(&mut buf, entity_id);
    buf.push(animation);
    WirePacket::new(0x0B, buf)
}

#[inline]
pub(crate) fn encode_fixed_vel(v: f64) -> i16 {
    (v.clamp(-3.9, 3.9) * 8000.0) as i16
}

#[inline]
pub(crate) fn encode_fixed_pos(v: f64) -> i32 {
    (v * 32.0).floor() as i32
}

#[inline]
pub(crate) fn encode_angle_byte(deg: f32) -> i8 {
    ((deg * 256.0 / 360.0).floor() as i32) as i8
}

pub(crate) fn pkt_collect_item(collected_eid: i32, collector_eid: i32) -> WirePacket {
    let mut buf = Vec::with_capacity(10);
    let _ = write_varint(&mut buf, collected_eid);
    let _ = write_varint(&mut buf, collector_eid);
    WirePacket::new(0x0D, buf)
}

// Binary and JSON helpers

pub(crate) fn read_u8<R: Read>(r: &mut R) -> Result<u8, ProtoError> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

pub(crate) fn read_i8<R: Read>(r: &mut R) -> Result<i8, ProtoError> {
    Ok(read_u8(r)? as i8)
}

pub(crate) fn read_bool<R: Read>(r: &mut R) -> Result<bool, ProtoError> {
    Ok(read_u8(r)? != 0)
}

pub(crate) fn read_i16<R: Read>(r: &mut R) -> Result<i16, ProtoError> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)?;
    Ok(i16::from_be_bytes(b))
}

pub(crate) fn read_i32<R: Read>(r: &mut R) -> Result<i32, ProtoError> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(i32::from_be_bytes(b))
}

pub(crate) fn read_i64<R: Read>(r: &mut R) -> Result<i64, ProtoError> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(i64::from_be_bytes(b))
}

pub(crate) fn read_f32<R: Read>(r: &mut R) -> Result<f32, ProtoError> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(f32::from_be_bytes(b))
}

pub(crate) fn read_f64<R: Read>(r: &mut R) -> Result<f64, ProtoError> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(f64::from_be_bytes(b))
}

pub(crate) fn parse_uuid_bytes(uuid: &str) -> [u8; 16] {
    let mut out = [0u8; 16];
    let hex: Vec<u8> = uuid.bytes().filter(|&b| b != b'-').collect();
    if hex.len() != 32 {
        return out;
    }
    for i in 0..16 {
        let hi = hex_nibble(hex[i * 2]);
        let lo = hex_nibble(hex[i * 2 + 1]);
        out[i] = (hi << 4) | lo;
    }
    out
}

#[inline]
pub(crate) fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => 0,
    }
}

pub(crate) fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str(r#"\""#),
            '\\' => out.push_str(r#"\\"#),
            '\n' => out.push_str(r#"\n"#),
            '\r' => out.push_str(r#"\r"#),
            '\t' => out.push_str(r#"\t"#),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!(r#"\u{:04x}"#, c as u32));
            }
            c => out.push(c),
        }
    }
    out
}
