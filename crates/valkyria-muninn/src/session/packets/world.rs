//! Chunk and block updates, signs, tile entities and maps.

use crate::session::SessionScreen;
use crate::session::GameSession;
use crate::session::render_items::extract_skull_te_profile;
use valkyria_chat::spans_to_legacy_formatted;
use valkyria_core::{BlockPos, ChunkPos};
use valkyria_models::map_and_banner::{ClientMapState, MapDecoration};
use valkyria_nbt::NbtCompound;
use valkyria_protocol::packets::{BlockChangeRecord, BulkChunkData};
use valkyria_ui::nametags_and_signs::SignEditorState;
use valkyria_world::lighting::{apply_lit_edits, relight_at};
use valkyria_world::tile_entity_store::TileEntityData;
use valkyria_world::{ClientWorld, blocks};

impl GameSession {
    pub(super) fn apply_map_patch(&mut self, map_id: i32, scale: i8, raw_tail: Vec<u8>) -> bool {
        // Decode vanilla S34PacketMaps tail: VarInt icon_count + icons + u8 cols [+ u8 rows, u8 x, u8 z, VarInt len, bytes]
        let mut idx = 0usize;
        let read_vi = |buf: &[u8], i: &mut usize| -> Option<i32> {
            let mut res = 0i32;
            let mut shift = 0u32;
            loop {
                let b = *buf.get(*i)?;
                *i += 1;
                res |= ((b & 0x7F) as i32) << shift;
                if (b & 0x80) == 0 {
                    return Some(res);
                }
                shift += 7;
                if shift >= 35 {
                    return None;
                }
            }
        };
        if let Some(icon_count) = read_vi(&raw_tail, &mut idx) {
            let icon_count = icon_count.clamp(0, 1024) as usize;
            let mut decos = Vec::with_capacity(icon_count);
            for _ in 0..icon_count {
                let Some(chunk) = raw_tail.get(idx..idx.saturating_add(3)) else {
                    break;
                };
                let dir_type = chunk[0];
                let map_x = chunk[1] as i8;
                let map_z = chunk[2] as i8;
                idx += 3;
                decos.push(MapDecoration {
                    icon_type: (dir_type >> 4) & 0x0F,
                    x: map_x,
                    z: map_z,
                    rotation: dir_type & 0x0F,
                });
            }
            let cols = if let Some(&c) = raw_tail.get(idx) {
                idx += 1;
                c
            } else {
                0
            };
            let (rows, x_off, z_off, pixels): (u8, u8, u8, &[u8]) = if cols > 0
                && let Some(hdr) = raw_tail.get(idx..idx.saturating_add(3))
            {
                let r = hdr[0];
                let xo = hdr[1];
                let zo = hdr[2];
                idx += 3;
                let len = read_vi(&raw_tail, &mut idx).unwrap_or(0).max(0) as usize;
                let end = idx.saturating_add(len).min(raw_tail.len());
                (r, xo, zo, raw_tail.get(idx..end).unwrap_or(&[]))
            } else {
                (0, 0, 0, &[])
            };
            let map_state = self
                .client_maps
                .entry(map_id)
                .or_insert_with(|| ClientMapState::new(map_id));
            map_state.apply_s34_update(scale.max(0) as u8, cols, rows, x_off, z_off, pixels, decos);
            true
        } else {
            false
        }
    }

    pub(super) fn queue_map_texture(&mut self, map_id: i32) {
        let Some(map_state) = self.client_maps.get_mut(&map_id) else { return };
        // Icons are separate geometry. Marker-only packets don't change either
        // texture. Once IDs exceed the renderer's capacity a past upload may
        // already be evicted, so keep refreshing on those sessions.
        let held = self.inventory.held_item().is_some_and(|st| {
            st.item_id == 358 && i32::from(st.damage) == map_id
        });
        let keyed = map_state.dirty
            || self.uploaded_map_ids.len() > valkyria_render::MAX_MAP_CACHE_ENTRIES
            || !self.uploaded_map_ids.contains(&map_id);
        let update_held = held && (map_state.dirty || self.last_uploaded_map_id != Some(map_id));
        if !keyed && !update_held {
            return;
        }
        let rgba = map_state.take_upload();
        if update_held {
            self.last_uploaded_map_id = Some(map_id);
            if !keyed {
                self.pending_filled_map_rgba = Some(rgba);
                return;
            }
            self.pending_filled_map_rgba = Some(rgba.clone());
        }
        self.uploaded_map_ids.insert(map_id);
        self.pending_keyed_map_uploads.push((map_id, rgba));
    }

    pub(super) fn handle_sign_editor_open_packet(&mut self, world: &mut ClientWorld, pos: BlockPos) {
        let is_standing = blocks::block_id(world.get_block(pos.x, pos.y, pos.z)) == 63;
        self.sign_editor = Some(SignEditorState::new([pos.x, pos.y, pos.z], is_standing));
        if self.screen.window_id().is_none() {
            self.set_screen(SessionScreen::None);
        }
    }

    pub(super) fn handle_block_action_packet(
        &mut self,
        world: &mut ClientWorld,
        pos: BlockPos,
        byte1: u8,
        byte2: u8,
        block_id: i32,
    ) {
        self.tile_entities
            .apply_block_action_in_world(world, pos, block_id as u16, byte1, byte2);
        if block_id == 25 {
            // Exact vanilla `BlockNote.onBlockEventReceived`: on client, `RenderGlobal.playSound`
            // is a no-op because server sends `S29PacketSoundEffect` separately. Spawn the
            // colored NOTE particle only so Note Blocks never double-play audio!
            if self.should_spawn_ambient_particle() {
                self.vanilla_particles.handle_s2a_packet(
                    23, // NOTE
                    false,
                    [pos.x as f32 + 0.5, pos.y as f32 + 1.2, pos.z as f32 + 0.5],
                    [byte2 as f32 / 24.0, 0.0, 0.0],
                    1.0,
                    0,
                    &[],
                );
            }
        } else if matches!(block_id, 29 | 33) {
            world.handle_piston_block_action(pos, byte1, byte2 & 0x07, block_id as u16);
        }
    }

    pub(super) fn handle_update_sign_packet(&mut self, pos: BlockPos, lines_json: [String; 4]) {
        // Preserve vanilla `§0..§f` formatting codes on signs (`TileEntitySignRenderer.java`).
        let lines = std::array::from_fn(|i| spans_to_legacy_formatted(&self.parse_chat_json_localized(&lines_json[i])));
        self.tile_entities.apply_update_sign(pos, lines);
    }

    pub(super) fn handle_update_tile_entity_packet(
        &mut self,
        world: &mut ClientWorld,
        pos: BlockPos,
        action: u8,
        nbt: Option<NbtCompound>,
    ) {
        if let Some(compound) = nbt {
            if action == 9 {
                let lines = std::array::from_fn(|i| {
                    let key = match i {
                        0 => "Text1",
                        1 => "Text2",
                        2 => "Text3",
                        _ => "Text4",
                    };
                    let raw = compound.get_string(key).unwrap_or("");
                    if raw.starts_with('{') || raw.starts_with('"') {
                        spans_to_legacy_formatted(&self.parse_chat_json_localized(raw))
                    } else {
                        raw.to_string()
                    }
                });
                self.tile_entities.apply_update_sign(pos, lines);
            } else {
                self.tile_entities
                    .apply_update_tile_entity_compound(pos, action, &compound);
                if action == 3 {
                    self.tile_entities.refresh_beacon(world, pos);
                }
                if action == 4
                    && let Some(TileEntityData::Skull {
                        skull_type: 3,
                        owner_id,
                        owner_textures_b64,
                        ..
                    }) = self.tile_entities.get(pos)
                {
                    let prof = extract_skull_te_profile(owner_id.as_deref(), owner_textures_b64.as_deref());
                    self.request_skull_profile(prof);
                }
                if let Some(TileEntityData::FlowerPot { item_id, meta }) = self.tile_entities.get(pos) {
                    world.set_flower_pot(pos.x, pos.y, pos.z, (*item_id).max(0) as u16, *meta);
                }
            }
        }
    }

    pub(super) fn handle_block_break_anim_packet(&mut self, breaker_id: i32, pos: BlockPos, destroy_stage: i8) {
        if (0..=9).contains(&destroy_stage) {
            self.remote_cracks
                .insert(breaker_id, (pos, destroy_stage as u8, self.tick_count));
        } else {
            self.remote_cracks.remove(&breaker_id);
        }
    }

    pub(super) fn handle_chunk_data_packet(
        &mut self,
        world: &mut ClientWorld,
        chunk_x: i32,
        chunk_z: i32,
        ground_up: bool,
        bitmask: u16,
        data: Vec<u8>,
    ) {
        if let Err(e) = world.apply_chunk_data(chunk_x, chunk_z, ground_up, bitmask, self.has_sky, &data) {
            log::warn!("Chunk ({},{}) decode error: {}", chunk_x, chunk_z, e);
        } else if bitmask != 0 {
            self.sync_loaded_chunk(world, chunk_x, chunk_z);
        } else if ground_up {
            // Floating labels are marker armor stands, not block entities.
            // Retire only invisible labels from this explicitly unloaded column.
            // Use the last server position, not a partially interpolated pose.
            let labels:Vec<_>=self.entities.iter().filter_map(|(_,e)| {
                (matches!(e.kind,valkyria_entities::EntityKind::Object(78))
                    && e.invisible && e.custom_name_visible && e.custom_name.is_some()
                    && e.server_pos_fixed[0] >> 9 == chunk_x
                    && e.server_pos_fixed[2] >> 9 == chunk_z).then_some(e.id)
            }).collect();
            if !labels.is_empty(){self.handle_destroy_entities_packet(labels);}
            self.audio.stop_records_in_chunk(chunk_x, chunk_z);
            self.tile_entities.remove_chunk(ChunkPos::new(chunk_x, chunk_z));
            self.remove_end_portals_in_chunk(chunk_x, chunk_z);
        }
    }

    pub(super) fn handle_map_chunk_bulk_packet(
        &mut self,
        world: &mut ClientWorld,
        has_sky: bool,
        chunks: Vec<BulkChunkData>,
    ) {
        // Vanilla `Chunk.fillChunk`: S26 `isOverworld` slices only this packet; never corrupt `self.has_sky`!
        for c in chunks {
            if let Err(e) = world.apply_chunk_bulk_column(c.chunk_x, c.chunk_z, c.bitmask, has_sky, &c.data) {
                log::warn!("Bulk chunk ({},{}) decode error: {}", c.chunk_x, c.chunk_z, e);
            } else {
                self.sync_loaded_chunk(world, c.chunk_x, c.chunk_z);
            }
        }
    }

    fn sync_loaded_chunk(&mut self, world: &ClientWorld, chunk_x: i32, chunk_z: i32) {
        self.chunks_received += 1;
        self.remove_end_portals_in_chunk(chunk_x, chunk_z);
        self.tile_entities.sync_chunk_blocks_with_portals(
            world,
            ChunkPos::new(chunk_x, chunk_z),
            |pos| {
                if self.end_portals.insert(pos) {
                    self.end_portals_version = self.end_portals_version.wrapping_add(1);
                }
            },
        );
    }

    pub(super) fn handle_block_change_packet(&mut self, world: &mut ClientWorld, pos: BlockPos, state_id: u16) {
        // Vanilla 1.8.9: S23 BlockChange does NOT spawn break particles (only S28(2001) & local FinishDig do!)
        let prev_state = world.get_block(pos.x, pos.y, pos.z);
        world.apply_block_change(pos.x, pos.y, pos.z, state_id);
        if blocks::block_id(state_id) != 36 {
            world.clear_moving_piston(pos);
        }
        if blocks::block_id(state_id) != 140 {
            world.clear_flower_pot(pos.x, pos.y, pos.z);
        }
        self.record_block_change(pos, prev_state, state_id);
        self.tile_entities.refresh_beacons_near(world, pos);
        relight_at(world, pos.x, pos.y, pos.z);
    }

    fn record_block_change(&mut self, pos: BlockPos, prev_state: u16, state_id: u16) {
        if blocks::block_id(prev_state) == 84 && blocks::block_id(state_id) != 84 {
            self.audio.stop_record_at([pos.x, pos.y, pos.z]);
        }
        self.tile_entities.on_block_change(pos, state_id);
        if blocks::block_id(state_id) == 119 {
            if self.end_portals.insert(pos) {
                self.end_portals_version = self.end_portals_version.wrapping_add(1);
            }
        } else if self.end_portals.remove(&pos) {
            self.end_portals_version = self.end_portals_version.wrapping_add(1);
        }
    }

    pub(super) fn handle_multi_block_change_packet(
        &mut self,
        world: &mut ClientWorld,
        chunk_x: i32,
        chunk_z: i32,
        records: Vec<BlockChangeRecord>,
    ) {
        // A beacon can inspect a four-block radius after each individual
        // change. Preserve that path, and the cleanup of cached pot/piston data.
        let cp = ChunkPos::new(chunk_x, chunk_z);
        let batch = records.len() >= 4
            && world.moving_pistons.is_empty()
            && world.chunks.get(&cp).is_none_or(|c| c.flower_pots.is_empty())
            && records.iter().all(|r| r.local_x < 16 && r.local_z < 16 && blocks::block_id(r.state_id) != 138)
            && (self.tile_entities.is_empty() || !(-1..=1).any(|dx| {
                (-1..=1).any(|dz| {
                    let neighbor = ChunkPos::new(chunk_x + dx, chunk_z + dz);
                    self.tile_entities.iter_in_chunk(neighbor)
                        .any(|(_, te)| matches!(te, TileEntityData::Beacon { .. }))
                })
            }));
        let changes = records.into_iter().map(|rec| {
            let pos = BlockPos::new(chunk_x * 16 + rec.local_x as i32, rec.y as i32, chunk_z * 16 + rec.local_z as i32);
            (pos, rec.state_id)
        });
        if batch {
            apply_lit_edits(world, changes, |pos, old, new| {
                self.record_block_change(pos, old, new);
                true
            });
        } else {
            for (pos, state) in changes {
                self.handle_block_change_packet(world, pos, state);
            }
        }
    }
}
