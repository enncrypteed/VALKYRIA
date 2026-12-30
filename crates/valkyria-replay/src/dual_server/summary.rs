//! Reduce incoming packets to the observations compared at the end of a scenario.
use std::collections::{BTreeMap, BTreeSet};
use valkyria_nbt::ItemStack;
use valkyria_protocol::{ServerPacket, WorldBorderEvent, decode_world_border_tail};
use serde::{Deserialize, Serialize};

/// Compact item representation for deterministic lockstep diffing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotItemSummary {
    pub id: i16,
    pub count: u8,
    pub damage: i16,
}

impl SlotItemSummary {
    fn from_opt(item: Option<&ItemStack>) -> Option<Self> {
        item.filter(|s| !s.is_empty()).map(|s| Self {
            id: s.item_id,
            count: s.count,
            damage: s.damage,
        })
    }
}

/// Recorded `S2FPacketSetSlot` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetSlotEvent {
    pub window_id: i8,
    pub slot: i16,
    pub item: Option<SlotItemSummary>,
}

/// Recorded `S32PacketConfirmTransaction` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmTxEvent {
    pub window_id: u8,
    pub action_number: i16,
    pub accepted: bool,
}

/// Recorded `S2DPacketOpenWindow` (0x2D) event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenWindowEvent {
    pub window_id: u8,
    pub window_type: String,
    pub slot_count: u8,
    pub entity_id_present: bool,
}

/// Recorded `S31PacketWindowProperty` (0x31) event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPropertyEvent {
    pub window_id: u8,
    pub property: i16,
    pub value: i16,
}

/// Recorded `S1FPacketSetExperience` (0x1F) snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExperienceSnapshot {
    pub bar: f32,
    pub level: i32,
    pub total_exp: i32,
}

/// Recorded `S35PacketUpdateTileEntity` (0x35) block entity data update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockEntityDataEvent {
    pub rel_pos: Option<String>,
    pub action: u8,
    pub has_nbt: bool,
}

/// Recorded `S33PacketUpdateSign` (0x33) sign text broadcast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignUpdateEvent {
    pub rel_pos: Option<String>,
    pub lines_json: [String; 4],
}

/// Verified inventory checkpoint snapshot captured from tracked `S2F`/`S30` player slots (`0..45`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryCheckpoint {
    pub name: String,
    pub slots: BTreeMap<i16, Option<SlotItemSummary>>,
}

/// Recorded `S3BPacketScoreboardObjective` (`0x3B`) event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreboardObjectiveEvent {
    pub name: String,
    pub mode: i8,
    pub value: Option<String>,
    pub render_type: Option<String>,
}

/// Recorded `S3CPacketUpdateScore` (`0x3C`) event (with own player username normalized to `"<SELF>"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreboardScoreEvent {
    pub item_name: String,
    pub action: i8,
    pub objective_name: String,
    pub value: i32,
}

/// Recorded `S3DPacketDisplayScoreboard` (`0x3D`) event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreboardDisplayEvent {
    pub position: i8,
    pub score_name: String,
}

/// Recorded `S3EPacketTeams` (`0x3E`) event (with own player username normalized to `"<SELF>"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreboardTeamEvent {
    pub name: String,
    pub mode: i8,
    pub display_name: Option<String>,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub friendly_flags: u8,
    pub name_tag_visibility: Option<String>,
    pub color: i8,
    pub players: Vec<String>,
}

/// Recorded `S44PacketWorldBorder` (`0x44`) event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WorldBorderEventSummary {
    SetSize {
        diameter: f64,
    },
    LerpSize {
        old_diameter: f64,
        new_diameter: f64,
        speed: i64,
    },
    SetCenter {
        x: f64,
        z: f64,
    },
    Initialize {
        x: f64,
        z: f64,
        old_diameter: f64,
        new_diameter: f64,
        speed: i64,
        portal_boundary: i32,
        warning_blocks: i32,
        warning_time: i32,
    },
    SetWarningTime {
        warning_time: i32,
    },
    SetWarningBlocks {
        warning_blocks: i32,
    },
    Raw {
        action: i32,
        len: usize,
    },
}

impl WorldBorderEventSummary {
    fn from_wire(action: i32, raw_tail: &[u8]) -> Self {
        match decode_world_border_tail(action, raw_tail) {
            Some(WorldBorderEvent::SetSize { diameter }) => Self::SetSize { diameter },
            Some(WorldBorderEvent::LerpSize {
                old_diameter,
                new_diameter,
                speed,
            }) => Self::LerpSize {
                old_diameter,
                new_diameter,
                speed,
            },
            Some(WorldBorderEvent::SetCenter { x, z }) => Self::SetCenter { x, z },
            Some(WorldBorderEvent::Initialize {
                x,
                z,
                old_diameter,
                new_diameter,
                speed,
                portal_boundary,
                warning_blocks,
                warning_time,
            }) => Self::Initialize {
                x,
                z,
                old_diameter,
                new_diameter,
                speed,
                portal_boundary,
                warning_blocks,
                warning_time,
            },
            Some(WorldBorderEvent::SetWarningTime { warning_time }) => {
                Self::SetWarningTime { warning_time }
            }
            Some(WorldBorderEvent::SetWarningBlocks { warning_blocks }) => {
                Self::SetWarningBlocks { warning_blocks }
            }
            None => Self::Raw {
                action,
                len: raw_tail.len(),
            },
        }
    }
}

/// Recorded `S1DPacketEntityEffect` (`0x1D`) event scoped to the player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityEffectEvent {
    pub effect_id: u8,
    pub amplifier: i8,
    pub duration: i32,
    pub hide_particles: bool,
}

/// Recorded attribute modifier inside `S20PacketEntityProperties` (`0x20`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttributeModifierSummary {
    pub uuid: String,
    pub amount: f64,
    pub operation: i8,
}

/// Recorded `generic.movementSpeed` update inside `S20PacketEntityProperties` (`0x20`) for the player.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MovementSpeedPropertyEvent {
    pub base_value: f64,
    pub modifiers: Vec<AttributeModifierSummary>,
}

fn format_uuid_bytes(u: [u8; 16]) -> String {
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        u[0], u[1], u[2], u[3], u[4], u[5], u[6], u[7], u[8], u[9], u[10], u[11], u[12], u[13],
        u[14], u[15]
    )
}

fn container_upper_len(window_type: &str, slot_count: u8) -> usize {
    match window_type {
        "minecraft:crafting_table" => 10,
        "minecraft:enchanting_table" => 2,
        "minecraft:anvil" => 3,
        "minecraft:furnace" => 3,
        "minecraft:brewing_stand" => 4,
        "minecraft:hopper" => 5,
        "minecraft:dispenser" | "minecraft:dropper" => 9,
        "minecraft:beacon" => 1,
        "minecraft:villager" => 3,
        _ => usize::from(slot_count),
    }
}

/// Semantic summary extracted from one server's S2C output during a lockstep scenario.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServerLockstepSummary {
    pub label: String,
    pub join_game_received: bool,
    pub join_game_gamemode: Option<u8>,
    pub join_game_difficulty: Option<u8>,
    #[serde(default)]
    pub player_entity_id: Option<i32>,
    pub spawn_pos: Option<[f64; 3]>,
    pub spawn_yaw: f32,
    pub spawn_pitch: f32,
    #[serde(default)]
    pub rubberband_count: usize,
    #[serde(default)]
    pub attach_pos_sync_count: usize,
    #[serde(default)]
    pub respawn_count: usize,
    pub chunks_received: usize,
    pub bulk_chunk_packets: usize,
    pub window_items_received: bool,
    pub window_items_count: usize,
    pub block_changes: BTreeMap<String, u16>,
    /// Ordered history of block state transitions relative to initial spawn block
    /// `"dx,dy,dz"` where `dx = x - floor(spawn_x)`, etc.
    pub relative_block_history: BTreeMap<String, Vec<u16>>,
    /// Relative block coordinates `"dx,dy,dz"` explicitly targeted or watched by scenario actions.
    #[serde(default)]
    pub scripted_rel_blocks: BTreeSet<String>,
    pub explosions: usize,
    pub chat_messages: Vec<String>,
    pub set_slots: Vec<SetSlotEvent>,
    /// Exact latest `S2F SetSlot` value per touched player inventory/hotbar slot (`0..45`),
    /// including player slots updated while an external container window is open.
    #[serde(default)]
    pub final_s2f_slots: BTreeMap<i16, Option<SlotItemSummary>>,
    /// Named verified checkpoints capturing exact player inventory/hotbar slot item IDs & counts.
    #[serde(default)]
    pub slot_checkpoints: Vec<InventoryCheckpoint>,
    pub confirm_transactions: Vec<ConfirmTxEvent>,
    #[serde(default)]
    pub open_windows: Vec<OpenWindowEvent>,
    #[serde(default)]
    pub window_properties: Vec<WindowPropertyEvent>,
    pub gamemode_changes: Vec<u8>,
    pub last_health: Option<f32>,
    pub last_food: Option<i32>,
    /// Scoped `S19 EntityStatus` opcodes emitted for `player_entity_id` or `scenario_entity_ids`.
    #[serde(default)]
    pub entity_status_opcodes: BTreeMap<i8, usize>,
    /// Out-of-scope ambient `S19 EntityStatus` opcodes emitted for background world entities.
    #[serde(default)]
    pub ambient_entity_status_opcodes: BTreeMap<i8, usize>,
    /// Entity IDs spawned by scenario actions (within scenario proximity after actions start).
    #[serde(default)]
    pub scenario_entity_ids: BTreeSet<i32>,
    #[serde(default)]
    pub entity_velocity_count: usize,
    #[serde(default)]
    pub entity_attach_count: usize,
    #[serde(default)]
    pub global_entity_spawns: usize,
    #[serde(default)]
    pub set_experience_count: usize,
    #[serde(default)]
    pub saw_nonzero_experience: bool,
    #[serde(default)]
    pub last_experience: Option<ExperienceSnapshot>,
    #[serde(default)]
    pub block_entity_data_events: Vec<BlockEntityDataEvent>,
    #[serde(default)]
    pub sign_updates: Vec<SignUpdateEvent>,
    #[serde(default)]
    pub sign_editor_opens: usize,
    #[serde(default)]
    pub disconnect_reason: Option<String>,
    #[serde(default)]
    pub scoreboard_objectives: Vec<ScoreboardObjectiveEvent>,
    #[serde(default)]
    pub scoreboard_scores: Vec<ScoreboardScoreEvent>,
    #[serde(default)]
    pub scoreboard_displays: Vec<ScoreboardDisplayEvent>,
    #[serde(default)]
    pub scoreboard_teams: Vec<ScoreboardTeamEvent>,
    #[serde(default)]
    pub world_border_events: Vec<WorldBorderEventSummary>,
    #[serde(default)]
    pub player_effects_added: Vec<EntityEffectEvent>,
    #[serde(default)]
    pub player_effects_removed: Vec<u8>,
    #[serde(default)]
    pub player_movement_speed_updates: Vec<MovementSpeedPropertyEvent>,
    pub spawned_entities: usize,
    pub dropped_item_spawns: usize,
    #[serde(default)]
    pub spawned_mob_types: BTreeSet<u8>,
    #[serde(default)]
    pub spawned_object_types: BTreeSet<u8>,
    #[serde(default)]
    pub scenario_object_types: BTreeSet<u8>,
    pub s2c_histogram: BTreeMap<String, usize>,
    pub unknown_s2c_count: usize,
    pub decode_errors: Vec<String>,
    #[serde(skip)]
    pub(super) player_username: String,
    #[serde(skip)]
    pub(super) current_open_window_id: Option<u8>,
    #[serde(skip)]
    pub(super) window_upper_lens: BTreeMap<u8, usize>,
    #[serde(skip)]
    pub(super) current_player_slots: BTreeMap<i16, Option<SlotItemSummary>>,
    #[serde(skip)]
    pub(super) last_spawned_mob_id: Option<i32>,
    #[serde(skip)]
    pub(super) last_spawned_mob_by_type: BTreeMap<u8, i32>,
    #[serde(skip)]
    pub(super) last_spawned_object_id: Option<i32>,
    #[serde(skip)]
    pub(super) last_spawned_object_by_type: BTreeMap<u8, i32>,
    #[serde(skip)]
    pub(super) scenario_actions_started: bool,
    #[serde(skip)]
    pub(super) player_mounted: bool,
    #[serde(skip)]
    pub(super) pending_attach_pos_sync: bool,
    #[serde(skip)]
    pub(super) pending_dismount_s08_before_s1b: bool,
    #[serde(skip)]
    pub(super) last_player_pos: Option<[f64; 3]>,
    #[serde(skip)]
    pub(super) last_player_rot: (f32, f32),
    #[serde(skip)]
    pub(super) pending_s08_confirm: Option<(f64, f64, f64, f32, f32)>,
}

impl ServerLockstepSummary {
    fn is_near_spawn_fixed(&self, x_fixed: i32, y_fixed: i32, z_fixed: i32) -> bool {
        let Some(spawn) = self.spawn_pos else {
            return true;
        };
        let dx = f64::from(x_fixed) / 32.0 - spawn[0];
        let dy = f64::from(y_fixed) / 32.0 - spawn[1];
        let dz = f64::from(z_fixed) / 32.0 - spawn[2];
        dx * dx + dy * dy + dz * dz <= 12.0 * 12.0
    }
    fn spawn_block(&self) -> Option<(i32, i32, i32)> {
        self.spawn_pos.map(|p| {
            (
                p[0].floor() as i32,
                p[1].floor() as i32,
                p[2].floor() as i32,
            )
        })
    }

    fn rel_coord_key(&self, pos: (i32, i32, i32)) -> Option<String> {
        self.spawn_block()
            .map(|(sx, sy, sz)| format!("{},{},{}", pos.0 - sx, pos.1 - sy, pos.2 - sz))
    }

    fn normalize_player_entry(&self, name: String) -> String {
        if !self.player_username.is_empty() && name == self.player_username {
            "<SELF>".to_owned()
        } else {
            name
        }
    }

    fn record_block_change(&mut self, pos: (i32, i32, i32), state_id: u16) {
        self.block_changes
            .insert(format!("{},{},{}", pos.0, pos.1, pos.2), state_id);
        if let Some(rel) = self.rel_coord_key(pos) {
            self.relative_block_history
                .entry(rel)
                .or_default()
                .push(state_id);
        }
    }

    /// Record a named checkpoint of exact tracked `S2F`/`S30` player slots (`0..45`).
    pub fn capture_slot_checkpoint(&mut self, name: impl Into<String>, slots: &[i16]) {
        let mut snap = BTreeMap::new();
        for &slot in slots {
            let val = self
                .current_player_slots
                .get(&slot)
                .cloned()
                .or_else(|| self.final_s2f_slots.get(&slot).cloned())
                .unwrap_or(None);
            snap.insert(slot, val);
        }
        self.slot_checkpoints.push(InventoryCheckpoint {
            name: name.into(),
            slots: snap,
        });
    }

    pub fn record_packet(&mut self, id: i32, payload: &[u8]) {
        *self
            .s2c_histogram
            .entry(format!("0x{id:02X}"))
            .or_insert(0) += 1;
        // `EntityLivingBase.dismountEntity` (`EntityLivingBase.java:1034,1049`) emits `S08`
        // immediately before `EntityPlayerMP.mountEntity` (`EntityPlayerMP.java:521`) emits
        // `S1B(player, -1)` with zero intervening packets; clear the candidate flag on any other packet.
        if id != 0x1B && id != 0x08 {
            self.pending_dismount_s08_before_s1b = false;
        }
        match ServerPacket::decode(id, payload) {
            Ok(ServerPacket::JoinGame {
                entity_id,
                gamemode,
                difficulty,
                ..
            }) => {
                self.join_game_received = true;
                self.player_entity_id = Some(entity_id);
                self.join_game_gamemode = Some(gamemode);
                self.join_game_difficulty = Some(difficulty);
            }
            Ok(ServerPacket::Respawn { .. }) => {
                self.respawn_count += 1;
            }
            Ok(ServerPacket::PlayerPosLook {
                x,
                y,
                z,
                yaw,
                pitch,
                flags,
            }) => {
                let prev_pos = self.last_player_pos.unwrap_or([0.0, 0.0, 0.0]);
                let (prev_yaw, prev_pitch) = self.last_player_rot;
                let abs_x = if (flags & 0x01) != 0 { prev_pos[0] + x } else { x };
                let abs_y = if (flags & 0x02) != 0 { prev_pos[1] + y } else { y };
                let abs_z = if (flags & 0x04) != 0 { prev_pos[2] + z } else { z };
                let abs_yaw = if (flags & 0x08) != 0 { prev_yaw + yaw } else { yaw };
                let abs_pitch = if (flags & 0x10) != 0 {
                    prev_pitch + pitch
                } else {
                    pitch
                };
                self.last_player_pos = Some([abs_x, abs_y, abs_z]);
                self.last_player_rot = (abs_yaw, abs_pitch);
                if self.spawn_pos.is_none() {
                    self.spawn_pos = Some([abs_x, abs_y, abs_z]);
                    self.spawn_yaw = abs_yaw;
                    self.spawn_pitch = abs_pitch;
                } else {
                    self.pending_s08_confirm = Some((abs_x, abs_y, abs_z, abs_yaw, abs_pitch));
                    if self.pending_attach_pos_sync {
                        // Vanilla `EntityPlayerMP.mountEntity` (`EntityPlayerMP.java:522`) always
                        // emits an authoritative `S08` right after `S1B` on mount/dismount.
                        self.pending_attach_pos_sync = false;
                        self.pending_dismount_s08_before_s1b = false;
                        self.attach_pos_sync_count += 1;
                    } else {
                        self.rubberband_count += 1;
                        self.pending_dismount_s08_before_s1b = self.player_mounted;
                    }
                }
            }
            Ok(ServerPacket::ChunkData { .. }) => {
                self.chunks_received += 1;
            }
            Ok(ServerPacket::MapChunkBulk { chunks, .. }) => {
                self.bulk_chunk_packets += 1;
                self.chunks_received += chunks.len();
            }
            Ok(ServerPacket::BlockChange { pos, state_id }) => {
                self.record_block_change((pos.x, pos.y, pos.z), state_id);
            }
            Ok(ServerPacket::MultiBlockChange {
                chunk_x,
                chunk_z,
                records,
            }) => {
                for r in records {
                    let wx = chunk_x * 16 + i32::from(r.local_x);
                    let wz = chunk_z * 16 + i32::from(r.local_z);
                    self.record_block_change((wx, i32::from(r.y), wz), r.state_id);
                }
            }
            Ok(ServerPacket::Explosion { .. }) => {
                self.explosions += 1;
            }
            Ok(ServerPacket::Chat { json, .. }) => {
                self.chat_messages.push(json);
            }
            Ok(ServerPacket::OpenWindow {
                window_id,
                window_type,
                slot_count,
                entity_id,
                ..
            }) => {
                let upper = container_upper_len(&window_type, slot_count);
                self.current_open_window_id = Some(window_id);
                self.window_upper_lens.insert(window_id, upper);
                self.open_windows.push(OpenWindowEvent {
                    window_id,
                    window_type,
                    slot_count,
                    entity_id_present: entity_id.is_some(),
                });
            }
            Ok(ServerPacket::CloseWindow(wid)) => {
                if self.current_open_window_id == Some(wid) {
                    self.current_open_window_id = None;
                }
            }
            Ok(ServerPacket::SetSlot {
                window_id,
                slot,
                item,
            }) => {
                let summary_item = SlotItemSummary::from_opt(item.as_ref());
                if window_id == 0 && (0..45).contains(&slot) {
                    self.current_player_slots.insert(slot, summary_item.clone());
                    self.final_s2f_slots.insert(slot, summary_item.clone());
                } else if window_id > 0
                    && let Some(&upper) = self.window_upper_lens.get(&(window_id as u8))
                    && slot >= upper as i16
                {
                    let player_slot = 9 + (slot - upper as i16);
                    if (9..45).contains(&player_slot) {
                        self.current_player_slots
                            .insert(player_slot, summary_item.clone());
                        self.final_s2f_slots
                            .insert(player_slot, summary_item.clone());
                    }
                }
                self.set_slots.push(SetSlotEvent {
                    window_id,
                    slot,
                    item: summary_item,
                });
            }
            Ok(ServerPacket::WindowItems { window_id, items }) => {
                self.window_items_received = true;
                self.window_items_count += 1;
                if window_id == 0 {
                    for (idx, it) in items.iter().enumerate().take(45) {
                        let s = SlotItemSummary::from_opt(it.as_ref());
                        self.current_player_slots.insert(idx as i16, s);
                    }
                } else if items.len() >= 36 {
                    let upper = items.len() - 36;
                    self.window_upper_lens.insert(window_id, upper);
                    for (offset, it) in items[upper..].iter().enumerate().take(36) {
                        let player_slot = (9 + offset) as i16;
                        let s = SlotItemSummary::from_opt(it.as_ref());
                        self.current_player_slots.insert(player_slot, s);
                    }
                }
            }
            Ok(ServerPacket::WindowProperty {
                window_id,
                property,
                value,
            }) => {
                self.window_properties.push(WindowPropertyEvent {
                    window_id,
                    property,
                    value,
                });
            }
            Ok(ServerPacket::ChangeGameState { reason: 3, value }) => {
                self.gamemode_changes.push(value.round() as u8);
            }
            Ok(ServerPacket::ConfirmTransaction {
                window_id,
                action_number,
                accepted,
            }) => {
                self.confirm_transactions.push(ConfirmTxEvent {
                    window_id,
                    action_number,
                    accepted,
                });
            }
            Ok(ServerPacket::UpdateHealth { health, food, .. }) => {
                self.last_health = Some(health);
                self.last_food = Some(food);
            }
            Ok(ServerPacket::EntityStatus { entity_id, status }) => {
                let is_player = self.player_entity_id == Some(entity_id);
                let is_scenario = self.scenario_entity_ids.contains(&entity_id);
                if is_player || is_scenario {
                    *self.entity_status_opcodes.entry(status).or_insert(0) += 1;
                } else {
                    *self.ambient_entity_status_opcodes.entry(status).or_insert(0) += 1;
                }
            }
            Ok(ServerPacket::EntityVelocity { .. }) => {
                self.entity_velocity_count += 1;
            }
            Ok(ServerPacket::EntityAttach {
                entity_id,
                vehicle_id,
                leash,
            }) => {
                self.entity_attach_count += 1;
                if !leash && self.player_entity_id == Some(entity_id) {
                    if vehicle_id < 0 {
                        if self.pending_dismount_s08_before_s1b {
                            self.rubberband_count = self.rubberband_count.saturating_sub(1);
                            self.attach_pos_sync_count += 1;
                            self.pending_dismount_s08_before_s1b = false;
                        }
                        self.player_mounted = false;
                    } else {
                        self.player_mounted = true;
                        self.pending_dismount_s08_before_s1b = false;
                    }
                    self.pending_attach_pos_sync = true;
                } else {
                    self.pending_dismount_s08_before_s1b = false;
                }
            }
            Ok(ServerPacket::SpawnGlobalEntity { .. }) => {
                self.global_entity_spawns += 1;
            }
            Ok(ServerPacket::SetExperience {
                bar,
                level,
                total_exp,
            }) => {
                self.set_experience_count += 1;
                if total_exp > 0 || level > 0 || bar > 0.0 {
                    self.saw_nonzero_experience = true;
                }
                self.last_experience = Some(ExperienceSnapshot {
                    bar,
                    level,
                    total_exp,
                });
            }
            Ok(ServerPacket::UpdateTileEntity { pos, action, nbt }) => {
                let rel_pos = self.rel_coord_key((pos.x, pos.y, pos.z));
                self.block_entity_data_events.push(BlockEntityDataEvent {
                    rel_pos,
                    action,
                    has_nbt: nbt.is_some(),
                });
            }
            Ok(ServerPacket::UpdateSign { pos, lines_json }) => {
                let rel_pos = self.rel_coord_key((pos.x, pos.y, pos.z));
                self.sign_updates.push(SignUpdateEvent {
                    rel_pos,
                    lines_json,
                });
            }
            Ok(ServerPacket::SignEditorOpen(_)) => {
                self.sign_editor_opens += 1;
            }
            Ok(ServerPacket::Disconnect(reason)) => {
                self.disconnect_reason = Some(reason);
            }
            Ok(ServerPacket::ScoreboardObjective {
                name,
                mode,
                value,
                render_type,
            }) => {
                self.scoreboard_objectives.push(ScoreboardObjectiveEvent {
                    name,
                    mode,
                    value,
                    render_type,
                });
            }
            Ok(ServerPacket::UpdateScore {
                item_name,
                action,
                objective_name,
                value,
            }) => {
                let norm = self.normalize_player_entry(item_name);
                self.scoreboard_scores.push(ScoreboardScoreEvent {
                    item_name: norm,
                    action,
                    objective_name,
                    value,
                });
            }
            Ok(ServerPacket::DisplayScoreboard {
                position,
                score_name,
            }) => {
                self.scoreboard_displays.push(ScoreboardDisplayEvent {
                    position,
                    score_name,
                });
            }
            Ok(ServerPacket::Teams {
                name,
                mode,
                display_name,
                prefix,
                suffix,
                friendly_flags,
                name_tag_visibility,
                color,
                players,
            }) => {
                let norm_players = players
                    .into_iter()
                    .map(|p| self.normalize_player_entry(p))
                    .collect();
                self.scoreboard_teams.push(ScoreboardTeamEvent {
                    name,
                    mode,
                    display_name,
                    prefix,
                    suffix,
                    friendly_flags,
                    name_tag_visibility,
                    color,
                    players: norm_players,
                });
            }
            Ok(ServerPacket::WorldBorder { action, raw_tail }) => {
                self.world_border_events
                    .push(WorldBorderEventSummary::from_wire(action, &raw_tail));
            }
            Ok(ServerPacket::EntityEffect {
                entity_id,
                effect_id,
                amplifier,
                duration,
                hide_particles,
            }) => {
                if self.player_entity_id == Some(entity_id) {
                    self.player_effects_added.push(EntityEffectEvent {
                        effect_id: effect_id as u8,
                        amplifier,
                        duration,
                        hide_particles,
                    });
                }
            }
            Ok(ServerPacket::RemoveEntityEffect {
                entity_id,
                effect_id,
            }) => {
                if self.player_entity_id == Some(entity_id) {
                    self.player_effects_removed.push(effect_id as u8);
                }
            }
            Ok(ServerPacket::EntityProperties {
                entity_id,
                properties,
            }) => {
                if self.player_entity_id == Some(entity_id) {
                    for prop in properties {
                        if prop.key == "generic.movementSpeed" {
                            let modifiers = prop
                                .modifiers
                                .into_iter()
                                .map(|m| AttributeModifierSummary {
                                    uuid: format_uuid_bytes(m.uuid),
                                    amount: m.amount,
                                    operation: m.operation,
                                })
                                .collect();
                            self.player_movement_speed_updates
                                .push(MovementSpeedPropertyEvent {
                                    base_value: prop.base_value,
                                    modifiers,
                                });
                        }
                    }
                }
            }
            Ok(ServerPacket::SpawnObject {
                entity_id,
                obj_type,
                x_fixed,
                y_fixed,
                z_fixed,
                ..
            }) => {
                self.spawned_entities += 1;
                self.last_spawned_object_id = Some(entity_id);
                self.last_spawned_object_by_type.insert(obj_type, entity_id);
                self.spawned_object_types.insert(obj_type);
                if self.scenario_actions_started
                    && self.is_near_spawn_fixed(x_fixed, y_fixed, z_fixed)
                {
                    self.scenario_entity_ids.insert(entity_id);
                    self.scenario_object_types.insert(obj_type);
                    if obj_type == 2 {
                        self.dropped_item_spawns += 1;
                    }
                }
            }
            Ok(ServerPacket::SpawnMob {
                entity_id,
                mob_type,
                x_fixed,
                y_fixed,
                z_fixed,
                ..
            }) => {
                self.spawned_entities += 1;
                self.last_spawned_mob_id = Some(entity_id);
                self.last_spawned_mob_by_type.insert(mob_type, entity_id);
                self.spawned_mob_types.insert(mob_type);
                if self.scenario_actions_started
                    && self.is_near_spawn_fixed(x_fixed, y_fixed, z_fixed)
                {
                    self.scenario_entity_ids.insert(entity_id);
                }
            }
            Ok(ServerPacket::SpawnPlayer { .. }) => {
                self.spawned_entities += 1;
            }
            Ok(ServerPacket::Unknown { .. }) => {
                self.unknown_s2c_count += 1;
            }
            Ok(_) => {}
            Err(e) => {
                if self.decode_errors.len() < 16 {
                    self.decode_errors
                        .push(format!("S2C 0x{id:02X} ({} bytes): {e}", payload.len()));
                }
            }
        }
    }
}
