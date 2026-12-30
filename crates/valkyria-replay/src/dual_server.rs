//! Run identical actions against the integrated server and a reference.
//! The default reference is a second local harness. Live comparisons are optional.

mod compare;
mod live;
mod scenarios;
mod summary;
#[cfg(test)]
mod tests;

pub use compare::{DualServerDiffReport, compare_lockstep_summaries, has_vanilla_chat_type_text};
pub use live::{ManagedVanillaServer, run_on_live_vanilla_server, run_on_live_vanilla_server_with_hook};
pub use scenarios::*;
pub use summary::*;

use valkyria_core::BlockPos;
use valkyria_nbt::ItemStack;
use valkyria_protocol::ClientPacket;
use valkyria_server::{DirectServerHarness, IntegratedServerConfig};

fn face_offset(face: i8) -> Option<(i32, i32, i32)> {
    match face {
        0 => Some((0, -1, 0)),
        1 => Some((0, 1, 0)),
        2 => Some((0, 0, -1)),
        3 => Some((0, 0, 1)),
        4 => Some((-1, 0, 0)),
        5 => Some((1, 0, 0)),
        _ => None,
    }
}

fn is_block_placing_item(item: Option<&ItemStack>) -> bool {
    item.is_some_and(|st| {
        st.item_id < 256
            || matches!(
                st.item_id,
                323 | 324 | 331 | 355 | 356 | 379 | 380 | 397 | 404 | 425 | 427..=431
            )
    })
}

fn register_scripted_blocks(summary: &mut ServerLockstepSummary, actions: &[LockstepAction]) {
    for act in actions {
        match act {
            LockstepAction::PlaceBlockRelative {
                dx,
                dy,
                dz,
                face,
                held_item,
            } => {
                if is_block_placing_item(held_item.as_ref()) {
                    if let Some((fx, fy, fz)) = face_offset(*face) {
                        summary
                            .scripted_rel_blocks
                            .insert(format!("{},{},{}", dx + fx, dy + fy, dz + fz));
                    }
                } else {
                    summary.scripted_rel_blocks.insert(format!("{dx},{dy},{dz}"));
                }
            }
            LockstepAction::DigBlockRelative { dx, dy, dz, .. }
            | LockstepAction::SetBlockRelative { dx, dy, dz, .. }
            | LockstepAction::UpdateSignRelative { dx, dy, dz, .. }
            | LockstepAction::WatchRelBlock { dx, dy, dz } => {
                summary.scripted_rel_blocks.insert(format!("{dx},{dy},{dz}"));
            }
            _ => {}
        }
    }
}

fn materialize_action(act: &LockstepAction, summary: &ServerLockstepSummary) -> Option<ClientPacket> {
    let spawn = summary.spawn_pos.unwrap_or([0.5, 64.0, 0.5]);
    let bx = spawn[0].floor() as i32;
    let by = spawn[1].floor() as i32;
    let bz = spawn[2].floor() as i32;
    match act {
        LockstepAction::Packet(pkt) => Some(pkt.clone()),
        LockstepAction::StepTicks(_)
        | LockstepAction::WatchRelBlock { .. }
        | LockstepAction::VerifySlotsCheckpoint { .. } => None,
        LockstepAction::MoveRelative {
            dx,
            dy,
            dz,
            yaw,
            pitch,
            on_ground,
        } => Some(ClientPacket::PlayerPosLook {
            x: spawn[0] + *dx,
            y: spawn[1] + *dy,
            z: spawn[2] + *dz,
            yaw: *yaw,
            pitch: *pitch,
            on_ground: *on_ground,
        }),
        LockstepAction::PlaceBlockRelative {
            dx,
            dy,
            dz,
            face,
            held_item,
        } => Some(ClientPacket::PlayerBlockPlacementStack {
            pos: BlockPos::new(bx + *dx, by + *dy, bz + *dz),
            face: *face,
            held_item: held_item.clone(),
            cursor_x: 8,
            cursor_y: 16,
            cursor_z: 8,
        }),
        LockstepAction::DigBlockRelative {
            status,
            dx,
            dy,
            dz,
            face,
        } => Some(ClientPacket::PlayerDigging {
            status: *status,
            pos: BlockPos::new(bx + *dx, by + *dy, bz + *dz),
            face: *face,
        }),
        LockstepAction::SetBlockRelative { dx, dy, dz, block } => Some(ClientPacket::ChatMessage(format!(
            "/setblock {} {} {} {}",
            bx + *dx,
            by + *dy,
            bz + *dz,
            block
        ))),
        LockstepAction::SummonRelative {
            entity,
            dx,
            dy,
            dz,
            nbt,
        } => {
            let x = spawn[0] + *dx;
            let y = spawn[1] + *dy;
            let z = spawn[2] + *dz;
            let cmd = match nbt {
                Some(tag) => format!("/summon {entity} {x:.2} {y:.2} {z:.2} {tag}"),
                None => format!("/summon {entity} {x:.2} {y:.2} {z:.2}"),
            };
            Some(ClientPacket::ChatMessage(cmd))
        }
        LockstepAction::UseLastSpawnedMob { mob_type, action } => {
            let target_id = mob_type
                .and_then(|t| summary.last_spawned_mob_by_type.get(&t).copied())
                .or(summary.last_spawned_mob_id)?;
            Some(ClientPacket::UseEntity {
                target_id,
                action: *action,
            })
        }
        LockstepAction::UseLastSpawnedObject { obj_type, action } => {
            let target_id = obj_type
                .and_then(|t| summary.last_spawned_object_by_type.get(&t).copied())
                .or(summary.last_spawned_object_id)?;
            Some(ClientPacket::UseEntity {
                target_id,
                action: *action,
            })
        }
        LockstepAction::ClickOpenWindow {
            slot,
            button,
            action_number,
            mode,
            clicked_item,
        } => Some(ClientPacket::ClickWindow {
            window_id: summary.current_open_window_id.unwrap_or(0),
            slot: *slot,
            button: *button,
            action_number: *action_number,
            mode: *mode,
            clicked_item: clicked_item.clone(),
        }),
        LockstepAction::CloseOpenWindow => Some(ClientPacket::CloseWindow(
            summary.current_open_window_id.unwrap_or(0),
        )),
        LockstepAction::EnchantOpenWindow { enchantment } => Some(ClientPacket::EnchantItem {
            window_id: summary.current_open_window_id.unwrap_or(0),
            enchantment: *enchantment,
        }),
        LockstepAction::UpdateSignRelative {
            dx,
            dy,
            dz,
            lines_json,
        } => Some(ClientPacket::UpdateSign {
            pos: BlockPos::new(bx + *dx, by + *dy, bz + *dz),
            lines_json: lines_json.clone(),
        }),
        LockstepAction::PlayerEntityAction {
            action_id,
            action_param,
        } => Some(ClientPacket::EntityAction {
            entity_id: summary.player_entity_id.unwrap_or(1),
            action_id: *action_id,
            action_param: *action_param,
        }),
    }
}

/// Run `actions` against our synchronous [`DirectServerHarness`] with default config.
pub fn run_on_direct_harness(username: &str, actions: &[LockstepAction]) -> ServerLockstepSummary {
    run_on_direct_harness_with_config(IntegratedServerConfig::default(), username, actions)
}

fn action_on_ground(act: &LockstepAction) -> Option<bool> {
    match act {
        LockstepAction::MoveRelative { on_ground, .. } => Some(*on_ground),
        LockstepAction::Packet(
            ClientPacket::PlayerOnGround(g)
            | ClientPacket::PlayerPosition { on_ground: g, .. }
            | ClientPacket::PlayerLook { on_ground: g, .. }
            | ClientPacket::PlayerPosLook { on_ground: g, .. },
        ) => Some(*g),
        _ => None,
    }
}

/// Run `actions` against our synchronous [`DirectServerHarness`] with explicit `config`.
pub fn run_on_direct_harness_with_config(
    config: IntegratedServerConfig,
    username: &str,
    actions: &[LockstepAction],
) -> ServerLockstepSummary {
    let mut harness = DirectServerHarness::new(config);
    let pid = harness.add_player(username);
    let mut summary = ServerLockstepSummary {
        label: "VALKYRIA (DirectServerHarness)".to_owned(),
        player_username: username.to_owned(),
        ..Default::default()
    };
    register_scripted_blocks(&mut summary, actions);
    harness.step_ticks(2);
    for pkt in harness.drain_s2c_raw(pid) {
        summary.record_packet(pkt.id, &pkt.payload);
    }
    summary.scenario_actions_started = true;
    let mut last_on_ground = true;
    let mut has_confirmed_spawn = false;
    for act in actions {
        if let Some(g) = action_on_ground(act) {
            last_on_ground = g;
            has_confirmed_spawn = true;
        }
        match act {
            LockstepAction::StepTicks(n) => {
                for _ in 0..*n {
                    if has_confirmed_spawn {
                        let _ = harness
                            .inject_client_packet(pid, &ClientPacket::PlayerOnGround(last_on_ground));
                    }
                    harness.step_tick();
                }
            }
            LockstepAction::WatchRelBlock { .. } => {}
            LockstepAction::VerifySlotsCheckpoint { name, slots } => {
                summary.capture_slot_checkpoint(name.clone(), slots);
            }
            LockstepAction::CloseOpenWindow => {
                if let Some(pkt) = materialize_action(act, &summary) {
                    summary.current_open_window_id = None;
                    let _ = harness.inject_client_packet(pid, &pkt);
                    harness.step_tick();
                }
            }
            other => {
                if let Some(pkt) = materialize_action(other, &summary) {
                    let _ = harness.inject_client_packet(pid, &pkt);
                    harness.step_tick();
                }
            }
        }
        for pkt in harness.drain_s2c_raw(pid) {
            summary.record_packet(pkt.id, &pkt.payload);
        }
        summary.pending_s08_confirm = None;
    }
    summary
}
