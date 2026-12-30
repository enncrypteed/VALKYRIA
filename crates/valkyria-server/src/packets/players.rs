//! Player state, windows, lists and scoreboard updates.
use super::*;

pub(crate) fn pkt_set_experience(bar: f32, level: i32, total_exp: i32) -> WirePacket {
    let mut buf = Vec::with_capacity(14);
    buf.extend_from_slice(&bar.to_be_bytes());
    let _ = write_varint(&mut buf, level);
    let _ = write_varint(&mut buf, total_exp);
    WirePacket::new(0x1F, buf)
}

pub(crate) fn pkt_window_property(window_id: u8, property: i16, value: i16) -> WirePacket {
    let mut buf = Vec::with_capacity(5);
    buf.push(window_id);
    buf.extend_from_slice(&property.to_be_bytes());
    buf.extend_from_slice(&value.to_be_bytes());
    WirePacket::new(0x31, buf)
}

pub(crate) fn pkt_title_text(action: i32, text_json: &str) -> WirePacket {
    let mut buf = Vec::with_capacity(text_json.len() + 8);
    let _ = write_varint(&mut buf, action);
    let _ = write_string(&mut buf, text_json);
    WirePacket::new(0x45, buf)
}

pub(crate) fn pkt_title_times(fade_in: i32, stay: i32, fade_out: i32) -> WirePacket {
    let mut buf = Vec::with_capacity(14);
    let _ = write_varint(&mut buf, 2);
    buf.extend_from_slice(&fade_in.to_be_bytes());
    buf.extend_from_slice(&stay.to_be_bytes());
    buf.extend_from_slice(&fade_out.to_be_bytes());
    WirePacket::new(0x45, buf)
}

pub(crate) fn pkt_title_action(action: i32) -> WirePacket {
    let mut buf = Vec::with_capacity(4);
    let _ = write_varint(&mut buf, action);
    WirePacket::new(0x45, buf)
}

/// Encode `S43PacketCamera` (`0x43`) setting the spectator's camera target entity ID.
pub(crate) fn pkt_camera(camera_entity_id: i32) -> WirePacket {
    let mut buf = Vec::with_capacity(5);
    let _ = write_varint(&mut buf, camera_entity_id);
    WirePacket::new(0x43, buf)
}

/// Encode `S3FPacketCustomPayload` (`0x3F`).
pub(crate) fn pkt_custom_payload(channel: &str, data: &[u8]) -> WirePacket {
    let mut buf = Vec::with_capacity(channel.len() + 5 + data.len());
    let _ = write_string(&mut buf, channel);
    buf.extend_from_slice(data);
    WirePacket::new(0x3F, buf)
}

/// Encode `S3FPacketCustomPayload` (`MC|TrList`) matching `decode_s3f_trade_list` in `packets.rs`.
pub(crate) fn pkt_trade_list(window_id: i32, offers: &[MerchantTrade]) -> WirePacket {
    let mut data = Vec::with_capacity(16 + offers.len() * 32);
    data.extend_from_slice(&window_id.to_be_bytes());
    data.push(offers.len().min(255) as u8);
    for offer in offers.iter().take(255) {
        let _ = write_item_stack(&mut data, Some(&offer.buy_a));
        let _ = write_item_stack(&mut data, Some(&offer.sell));
        if let Some(ref buy_b) = offer.buy_b {
            data.push(1u8);
            let _ = write_item_stack(&mut data, Some(buy_b));
        } else {
            data.push(0u8);
        }
        data.push(u8::from(offer.uses >= offer.max_uses));
        data.extend_from_slice(&offer.uses.to_be_bytes());
        data.extend_from_slice(&offer.max_uses.to_be_bytes());
    }
    pkt_custom_payload("MC|TrList", &data)
}

pub(crate) fn pkt_open_window(
    window_id: u8,
    window_type: &str,
    title_json: &str,
    slot_count: u8,
) -> WirePacket {
    let mut buf = Vec::with_capacity(window_type.len() + title_json.len() + 8);
    buf.push(window_id);
    let _ = write_string(&mut buf, window_type);
    let _ = write_string(&mut buf, title_json);
    buf.push(slot_count);
    WirePacket::new(0x2D, buf)
}

/// Encode `S2DPacketOpenWindow` (`0x2D`) for `"EntityHorse"` with trailing `entity_id: i32` (C-P0-3).
pub(crate) fn pkt_open_window_horse(
    window_id: u8,
    title_json: &str,
    slot_count: u8,
    entity_id: i32,
) -> WirePacket {
    let mut pkt = pkt_open_window(window_id, "EntityHorse", title_json, slot_count);
    pkt.payload.extend_from_slice(&entity_id.to_be_bytes());
    pkt
}

/// Encode `S2EPacketCloseWindow` (`0x2E`).
pub(crate) fn pkt_close_window(window_id: u8) -> WirePacket {
    WirePacket::new(0x2E, vec![window_id])
}

pub(crate) fn pkt_set_slot(window_id: i8, slot: i16, item: Option<&ItemStack>) -> WirePacket {
    let mut buf = Vec::with_capacity(16);
    buf.push(window_id as u8);
    buf.extend_from_slice(&slot.to_be_bytes());
    let _ = write_item_stack(&mut buf, item);
    WirePacket::new(0x2F, buf)
}

pub(crate) fn pkt_window_items(window_id: u8, items: &[Option<ItemStack>]) -> WirePacket {
    let mut buf = Vec::with_capacity(3 + items.len() * 4);
    buf.push(window_id);
    buf.extend_from_slice(&(items.len() as i16).to_be_bytes());
    for slot in items {
        let _ = write_item_stack(&mut buf, slot.as_ref());
    }
    WirePacket::new(0x30, buf)
}

pub(crate) fn pkt_confirm_transaction(window_id: u8, action_number: i16, accepted: bool) -> WirePacket {
    let mut buf = Vec::with_capacity(4);
    buf.push(window_id);
    buf.extend_from_slice(&action_number.to_be_bytes());
    buf.push(u8::from(accepted));
    WirePacket::new(0x32, buf)
}

pub(crate) fn pkt_statistics(stats: &[(&str, i32)]) -> WirePacket {
    let mut buf = Vec::with_capacity(32);
    let _ = write_varint(&mut buf, stats.len() as i32);
    for &(name, value) in stats {
        let _ = write_string(&mut buf, name);
        let _ = write_varint(&mut buf, value);
    }
    WirePacket::new(0x37, buf)
}

pub(crate) fn pkt_player_list_add(players: &[(&[u8; 16], &str, u8, i32)]) -> WirePacket {
    let mut buf = Vec::with_capacity(32 * players.len() + 8);
    let _ = write_varint(&mut buf, 0); // ADD_PLAYER
    let _ = write_varint(&mut buf, players.len() as i32);
    for &(uuid, name, gamemode, ping) in players {
        buf.extend_from_slice(uuid);
        let _ = write_string(&mut buf, name);
        let _ = write_varint(&mut buf, 0); // 0 profile properties
        let _ = write_varint(&mut buf, i32::from(gamemode & 0x03));
        let _ = write_varint(&mut buf, ping);
        buf.push(0); // no custom display name
    }
    WirePacket::new(0x38, buf)
}

pub(crate) fn pkt_player_list_gamemode(uuid: &[u8; 16], gamemode: u8) -> WirePacket {
    let mut buf = Vec::with_capacity(24);
    let _ = write_varint(&mut buf, 1); // UPDATE_GAMEMODE
    let _ = write_varint(&mut buf, 1);
    buf.extend_from_slice(uuid);
    let _ = write_varint(&mut buf, i32::from(gamemode & 0x03));
    WirePacket::new(0x38, buf)
}

/// Encode `S38PacketPlayerListItem` (`0x38`) action `2` (`UPDATE_LATENCY`, `ServerConfigurationManager.java:499`).
pub(crate) fn pkt_player_list_latency(players: &[(&[u8; 16], i32)]) -> WirePacket {
    let mut buf = Vec::with_capacity(24 * players.len() + 8);
    let _ = write_varint(&mut buf, 2); // UPDATE_LATENCY
    let _ = write_varint(&mut buf, players.len() as i32);
    for &(uuid, ping) in players {
        buf.extend_from_slice(uuid);
        let _ = write_varint(&mut buf, ping.max(0));
    }
    WirePacket::new(0x38, buf)
}

pub(crate) fn pkt_player_list_remove(uuid: &[u8; 16]) -> WirePacket {
    let mut buf = Vec::with_capacity(20);
    let _ = write_varint(&mut buf, 4); // REMOVE_PLAYER
    let _ = write_varint(&mut buf, 1);
    buf.extend_from_slice(uuid);
    WirePacket::new(0x38, buf)
}

pub(crate) fn pkt_player_abilities(gamemode: u8, is_flying: bool) -> WirePacket {
    pkt_player_abilities_full(gamemode, is_flying, 0.05, 0.1)
}

pub(crate) fn pkt_player_abilities_full(
    gamemode: u8,
    is_flying: bool,
    fly_speed: f32,
    walk_speed: f32,
) -> WirePacket {
    let flags = abilities_flags_for_gamemode(gamemode, is_flying);
    let mut buf = Vec::with_capacity(9);
    buf.push(flags);
    buf.extend_from_slice(&fly_speed.to_be_bytes());
    buf.extend_from_slice(&walk_speed.to_be_bytes());
    WirePacket::new(0x39, buf)
}

pub(crate) fn pkt_tab_complete(matches: &[String]) -> WirePacket {
    let mut buf = Vec::with_capacity(16 + matches.len() * 12);
    let _ = write_varint(&mut buf, matches.len() as i32);
    for m in matches {
        let _ = write_string(&mut buf, m);
    }
    WirePacket::new(0x3A, buf)
}

pub(crate) fn pkt_brand(brand: &str) -> WirePacket {
    let mut buf = Vec::with_capacity(32);
    let _ = write_string(&mut buf, "MC|Brand");
    let _ = write_string(&mut buf, brand);
    WirePacket::new(0x3F, buf)
}

pub(crate) fn pkt_disconnect(reason_json: &str) -> WirePacket {
    let mut buf = Vec::with_capacity(reason_json.len() + 5);
    let _ = write_string(&mut buf, reason_json);
    WirePacket::new(0x40, buf)
}

pub(crate) fn pkt_server_difficulty(difficulty: u8) -> WirePacket {
    WirePacket::new(0x41, vec![difficulty & 0x03])
}

/// Encode `S42PacketCombatEvent` (`0x42`) `ENTITY_DIED` (`S42PacketCombatEvent.java:54-58`).
pub(crate) fn pkt_combat_event_died(
    player_entity_id: i32,
    killer_entity_id: i32,
    message: &str,
) -> WirePacket {
    let mut buf = Vec::with_capacity(16 + message.len());
    let _ = write_varint(&mut buf, 2); // Event.ENTITY_DIED
    let _ = write_varint(&mut buf, player_entity_id);
    buf.extend_from_slice(&killer_entity_id.to_be_bytes());
    let _ = write_string(&mut buf, message);
    WirePacket::new(0x42, buf)
}

/// Encode `S3BPacketScoreboardObjective` (`0x3B`): mode `0`=create, `1`=remove, `2`=update.
pub(crate) fn pkt_scoreboard_objective(
    name: &str,
    mode: i8,
    display_name: Option<&str>,
    render_type: Option<&str>,
) -> WirePacket {
    let mut buf = Vec::with_capacity(name.len() + 32);
    let _ = write_string(&mut buf, name);
    buf.push(mode as u8);
    if mode == 0 || mode == 2 {
        let _ = write_string(&mut buf, display_name.unwrap_or(name));
        let _ = write_string(&mut buf, render_type.unwrap_or("integer"));
    }
    WirePacket::new(0x3B, buf)
}

/// Encode `S3CPacketUpdateScore` (`0x3C`): action `0`=create/update, `1`=remove.
pub(crate) fn pkt_update_score(
    item_name: &str,
    action: i8,
    objective_name: &str,
    value: i32,
) -> WirePacket {
    let mut buf = Vec::with_capacity(item_name.len() + objective_name.len() + 12);
    let _ = write_string(&mut buf, item_name);
    let _ = write_varint(&mut buf, i32::from(action));
    let _ = write_string(&mut buf, objective_name);
    if action != 1 {
        let _ = write_varint(&mut buf, value);
    }
    WirePacket::new(0x3C, buf)
}

/// Encode `S3DPacketDisplayScoreboard` (`0x3D`): position `0`=list, `1`=sidebar, `2`=belowName.
pub(crate) fn pkt_display_scoreboard(position: i8, score_name: &str) -> WirePacket {
    let mut buf = Vec::with_capacity(score_name.len() + 5);
    buf.push(position as u8);
    let _ = write_string(&mut buf, score_name);
    WirePacket::new(0x3D, buf)
}

/// Encode `S3EPacketTeams` (`0x3E`): mode `0`=create, `1`=remove, `2`=update, `3`=add players, `4`=remove players.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pkt_teams(
    name: &str,
    mode: i8,
    team_info: Option<(&str, &str, &str, u8, &str, i8)>,
    members: &[String],
) -> WirePacket {
    let mut buf = Vec::with_capacity(name.len() + 64);
    let _ = write_string(&mut buf, name);
    buf.push(mode as u8);
    if (mode == 0 || mode == 2)
        && let Some((disp, prefix, suffix, friendly_flags, vis, color)) = team_info
    {
        let _ = write_string(&mut buf, disp);
        let _ = write_string(&mut buf, prefix);
        let _ = write_string(&mut buf, suffix);
        buf.push(friendly_flags);
        let _ = write_string(&mut buf, vis);
        buf.push(color as u8);
    }
    if mode == 0 || mode == 3 || mode == 4 {
        let _ = write_varint(&mut buf, members.len() as i32);
        for m in members {
            let _ = write_string(&mut buf, m);
        }
    }
    WirePacket::new(0x3E, buf)
}

#[inline]
pub(crate) fn abilities_flags_for_gamemode(gamemode: u8, is_flying: bool) -> u8 {
    match gamemode & 0x03 {
        // Creative: invulnerable (0x01) | allow_flying (0x04) | creative (0x08) [+ flying (0x02)]
        1 => 0x01 | 0x04 | 0x08 | if is_flying { 0x02 } else { 0 },
        // Spectator: invulnerable (0x01) | flying (0x02) | allow_flying (0x04)
        3 => 0x01 | 0x02 | 0x04,
        // Survival / Adventure
        _ => 0x00,
    }
}
