//! Retained player and entity labels. A mesh contains local-space glyphs,
//! while each anchor carries the interpolated position and visibility.
use super::*;

impl GameSession {
    /// Build GPU-projected nametags, retaining glyphs and visibility data by entity.
    #[cfg(test)]
    pub fn build_gpu_nametag_frame(
        &self,
        world: &ClientWorld,
        res: ScaledResolution,
        cam_pos: [f64; 3],
        entity_hit: Option<i32>,
        partial_ticks: f32,
    ) -> Option<valkyria_render::GpuNametagFrame> {
        self.build_gpu_nametag_frame_with_reuse(
            world,
            res,
            cam_pos,
            entity_hit,
            partial_ticks,
            Vec::new(),
            [0.; 3],
        )
    }

    pub(crate) fn build_gpu_nametag_frame_with_reuse(
        &self,
        world: &ClientWorld,
        res: ScaledResolution,
        cam_pos: [f64; 3],
        entity_hit: Option<i32>,
        partial_ticks: f32,
        mut anchors: Vec<[f32; 4]>,
        base: [f32; 3],
    ) -> Option<valkyria_render::GpuNametagFrame> {
        anchors.clear();
        let eye = cam_pos.map(|v| v.floor() as i32);
        let mut air = (self.entities.non_item_count() >= 32).then(|| self.caches.tag_air.borrow_mut());
        let mut prepared = false;
        let mut is_line_occluded = |target: [f64; 3]| -> bool {
            let dx = target[0] - cam_pos[0];
            let dy = target[1] - cam_pos[1];
            let dz = target[2] - cam_pos[2];
            if dx * dx + dy * dy + dz * dz <= 0.35 * 0.35 {
                return false;
            }
            let start_x = cam_pos[0].floor() as i32;
            let start_y = cam_pos[1].floor() as i32;
            let start_z = cam_pos[2].floor() as i32;
            let end_x = target[0].floor() as i32;
            let end_y = target[1].floor() as i32;
            let end_z = target[2].floor() as i32;
            if start_x == end_x && start_y == end_y && start_z == end_z {
                return false;
            }
            let step_x = if dx > 0.0 {
                1
            } else if dx < 0.0 {
                -1
            } else {
                0
            };
            let step_y = if dy > 0.0 {
                1
            } else if dy < 0.0 {
                -1
            } else {
                0
            };
            let step_z = if dz > 0.0 {
                1
            } else if dz < 0.0 {
                -1
            } else {
                0
            };
            if let Some(grid) = air.as_deref_mut() {
                if !prepared {
                    grid.prepare(world, eye);
                    prepared = true;
                }
                // Conservative extra cell for rays ending on voxel boundaries.
                let end = [
                    end_x.saturating_add(step_x),
                    end_y.saturating_add(step_y),
                    end_z.saturating_add(step_z),
                ];
                if grid.clear(world, eye, end) {
                    return false;
                }
            }
            let t_delta_x = if step_x != 0 {
                (1.0 / dx).abs()
            } else {
                f64::INFINITY
            };
            let t_delta_y = if step_y != 0 {
                (1.0 / dy).abs()
            } else {
                f64::INFINITY
            };
            let t_delta_z = if step_z != 0 {
                (1.0 / dz).abs()
            } else {
                f64::INFINITY
            };
            let mut t_max_x = if step_x > 0 {
                ((start_x as f64 + 1.0) - cam_pos[0]) * t_delta_x
            } else if step_x < 0 {
                (cam_pos[0] - start_x as f64) * t_delta_x
            } else {
                f64::INFINITY
            };
            let mut t_max_y = if step_y > 0 {
                ((start_y as f64 + 1.0) - cam_pos[1]) * t_delta_y
            } else if step_y < 0 {
                (cam_pos[1] - start_y as f64) * t_delta_y
            } else {
                f64::INFINITY
            };
            let mut t_max_z = if step_z > 0 {
                ((start_z as f64 + 1.0) - cam_pos[2]) * t_delta_z
            } else if step_z < 0 {
                (cam_pos[2] - start_z as f64) * t_delta_z
            } else {
                f64::INFINITY
            };
            let mut world_x = start_x;
            let mut world_y = start_y;
            let mut world_z = start_z;
            let mut cached_cp = ChunkPos::new(i32::MIN, i32::MIN);
            let mut cached_col: Option<&valkyria_world::ChunkColumn> = None;
            for _ in 0..192 {
                if t_max_x < t_max_y {
                    if t_max_x < t_max_z {
                        if t_max_x >= 1.0 {
                            break;
                        }
                        world_x += step_x;
                        t_max_x += t_delta_x;
                    } else {
                        if t_max_z >= 1.0 {
                            break;
                        }
                        world_z += step_z;
                        t_max_z += t_delta_z;
                    }
                } else if t_max_y < t_max_z {
                    if t_max_y >= 1.0 {
                        break;
                    }
                    world_y += step_y;
                    t_max_y += t_delta_y;
                } else {
                    if t_max_z >= 1.0 {
                        break;
                    }
                    world_z += step_z;
                    t_max_z += t_delta_z;
                }
                if world_x == end_x && world_y == end_y && world_z == end_z {
                    break;
                }
                if (0..256).contains(&world_y) {
                    let cp = ChunkPos::new(world_x >> 4, world_z >> 4);
                    if cp != cached_cp {
                        cached_cp = cp;
                        cached_col = world.chunks.get(&cp);
                    }
                    if let Some(col) = cached_col {
                        let st = col.get_block(
                            (world_x & 15) as usize,
                            world_y as usize,
                            (world_z & 15) as usize,
                        );
                        if st != 0 && valkyria_world::block_props(st).opaque {
                            return true;
                        }
                    }
                }
            }
            false
        };

        if self.entities.is_empty()
            && !(self.extras.chat_tools.own_tag && self.camera_fx.third_person_mode != 0)
        {
            return None;
        }
        let cam_qx = (cam_pos[0] * 2.0).floor() as i32;
        let cam_qy = (cam_pos[1] * 2.0).floor() as i32;
        let cam_qz = (cam_pos[2] * 2.0).floor() as i32;
        let cam_cell = [cam_qx, cam_qy, cam_qz];
        let gui_scale = res.scale_factor.max(1) as f32;
        let mut cache = self.caches.gpu_nametags.borrow_mut();
        // The text mesh is independent of the model-space origin. Retained
        // anchor coordinates are not, even for stationary players.
        if cache.origin != base {
            cache.last_anchors.clear();
            cache.origin = base;
        }
        let cur_los_world_key = (
            world as *const ClientWorld as usize,
            world.content_version,
            world.chunks.len(),
        );
        let los_world_changed = cache.los_world_key != cur_los_world_key;
        if los_world_changed {
            cache.los_world_key = cur_los_world_key;
            cache.los_cache.clear();
            for s in &mut cache.slots {
                s.los_cache = None;
            }
        } else if cache.los_cache.len() > 512 {
            cache.los_cache.clear();
        }

        let force_unicode = valkyria_ui::quad::force_unicode_font();
        let cur_obf_tick = valkyria_ui::quad::obfuscation_tick();
        if anchors.capacity() < cache.slots.len() {
            anchors.reserve(cache.slots.len() - anchors.len());
        }
        let own = if self.extras.chat_tools.own_tag
            && self.camera_fx.third_person_mode != 0
            && self.spawned
            && self.gamemode != 3
            && !self.sleeping
            && !self.dead_screen
            && !self.is_self_invisible()
            && !self.username.is_empty()
            && self
                .scoreboard
                .can_viewer_see_nametag(&self.username, &self.username)
        {
            let [x, y, z] = self.self_interpolated_render_pos(partial_ticks);
            let above = [x, y + if self.physics.is_sneaking() { 1.86 } else { 2.08 }, z];
            // Some networks render their own nameplate on an invisible armor stand.
            let version = self.entities.nametag_version();
            let duplicate = if let Some((v, t, found)) = cache.own_probe
                && v == version
                && t == self.tick_count
            {
                found
            } else {
                let found = self.entities.iter().any(|(_, ent)| {
                    matches!(ent.kind, EntityKind::Object(78))
                        && ent.custom_name_visible
                        && (ent.x - x).abs() < 0.8
                        && (ent.z - z).abs() < 0.8
                        && (ent.y - y).abs() < 3.0
                        && ent.custom_name.as_deref().is_some_and(|s| {
                            valkyria_chat::strip_formatting(s)
                                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                                .any(|n| n.eq_ignore_ascii_case(&self.username))
                        })
                });
                cache.own_probe = Some((version, self.tick_count, found));
                found
            };
            (!duplicate && !is_line_occluded(above)).then(|| {
                let [lx, ly, lz] = crate::session::model_space::local(above, base);
                [lx, ly, lz, 1.]
            })
        } else {
            None
        };
        let ping_revision = self
            .extras
            .chat_tools
            .ping
            .then_some(self.extras.chat_tools.roster_revision);
        let wing_revision = (!self.pause_layout.private_mode()).then_some(self.badges.revision);
        let same_options = cache.self_tag == own.is_some()
            && cache.ping_revision == ping_revision
            && cache.wing_revision == wing_revision;
        let mut cache_matches = same_options
            && cache.mesh_version != 0
            && cache.style == self.tuning.tags
            && cache.force_unicode == force_unicode
            && (!cache.any_obfuscated || cache.obf_tick_key == cur_obf_tick);
        let mut new_slots: Vec<CachedNametagSlotKey> = Vec::new();
        let mut slot_idx = 0usize;

        let has_teams = !self.scoreboard.teams.is_empty();
        let has_below_name = self
            .scoreboard
            .objective_in_slot(DisplaySlot::BelowName)
            .is_some();
        let cur_entities_ver = self.entities.nametag_version();
        let cur_pos_ver = self.entities.pos_version();
        let cur_scoreboard_ver = self.scoreboard.version();
        let cur_ext_meta_ver = self.extended_entities.metadata_version();
        let versions_unchanged = same_options
            && cur_entities_ver == cache.entities_ver
            && cur_scoreboard_ver == cache.scoreboard_ver
            && cur_ext_meta_ver == cache.ext_meta_ver;
        let fast_text_unchanged = cache_matches && versions_unchanged;

        let env_dx = cam_pos[0] - cache.envelope_cam_pos[0];
        let env_dy = cam_pos[1] - cache.envelope_cam_pos[1];
        let env_dz = cam_pos[2] - cache.envelope_cam_pos[2];
        let env_move_sq = env_dx * env_dx + env_dy * env_dy + env_dz * env_dz;
        let within_envelope = env_move_sq == 0.0
            || (cache.envelope_margin > 0.0 && env_move_sq < cache.envelope_margin * cache.envelope_margin);

        // Avoid rescanning item-only scenes while the roster stays unchanged.
        if versions_unchanged
            && cur_pos_ver == cache.last_pos_ver
            && self.self_entity_id == cache.last_self_entity_id
            && entity_hit == cache.last_entity_hit
            && cache.slots.is_empty()
            && cache.last_anchors.is_empty()
            && within_envelope
        {
            return None;
        }

        // Stationary labels depend on the camera only through the existing half-block
        // LOS key and the 10/32/64m thresholds. The triangle inequality bounds how
        // far we can move from the last *rebuild* without crossing any threshold.
        // Keep the 72m slot envelope independent, as it can have an older origin.
        if fast_text_unchanged
            && !los_world_changed
            && cur_pos_ver == cache.last_pos_ver
            && self.self_entity_id == cache.last_self_entity_id
            && entity_hit == cache.last_entity_hit
            && cam_cell == cache.anchor_cam_cell
            && within_envelope
            && !cache.any_moving
            && !cache.last_anchors.is_empty()
            && cache.last_anchors.len() == cache.slots.len()
        {
            let dx = cam_pos[0] - cache.anchor_cam_pos[0];
            let dy = cam_pos[1] - cache.anchor_cam_pos[1];
            let dz = cam_pos[2] - cache.anchor_cam_pos[2];
            let move_sq = dx * dx + dy * dy + dz * dz;
            if move_sq == 0.0 || move_sq < cache.anchor_radius * cache.anchor_radius {
                anchors.extend_from_slice(&cache.last_anchors);
                if let Some(pos) = own {
                    *anchors.last_mut().unwrap() = pos;
                }
                return Some(valkyria_render::GpuNametagFrame {
                    mesh_version: cache.mesh_version,
                    verts: Vec::new(),
                    indices: Vec::new(),
                    cmds: Vec::new(),
                    anchors,
                    gui_scale,
                });
            }
        }

        // Within one LOS cell movement is < 1m. Near a crossing, the sum of
        // old and new distances is <= 2 * 64 + 1. Dividing the squared-distance
        // gap by 130 gives a conservative radius without a square root per tag.
        let mut anchor_radius = 1.0_f64;
        let mut record_range = |dist_sq: f64, max_dist: f64| {
            let mut gap = (dist_sq - max_dist * max_dist).abs();
            if has_below_name {
                gap = gap.min((dist_sq - 100.0).abs());
            }
            anchor_radius = anchor_radius.min((gap - 1e-8).max(0.0) / 130.0);
        };

        // A slot hit and a full roster rebuild must use identical interpolation,
        // distance thresholds and half-block line-of-sight keys.
        let mut project_anchor = |cache: &mut CachedGpuNametags,
                                  index: usize,
                                  ent: &valkyria_entities::TrackedEntity,
                                  is_sneaking: bool,
                                  label_off: [f32; 3],
                                  any_moving: &mut bool| {
            let pos = if ent.x == ent.prev_x && ent.y == ent.prev_y && ent.z == ent.prev_z {
                [ent.x, ent.y, ent.z]
            } else {
                *any_moving = true;
                ent.interpolated_pos(partial_ticks)
            };
            let label_world = [
                pos[0] + f64::from(label_off[0]),
                pos[1] + f64::from(label_off[1]),
                pos[2] + f64::from(label_off[2]),
            ];
            let dx = pos[0] - cam_pos[0];
            let dy = (pos[1] + f64::from(ent.height)) - cam_pos[1];
            let dz = pos[2] - cam_pos[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            let max_dist = if is_sneaking { 32.0_f64 } else { 64.0_f64 };
            record_range(dist_sq, max_dist);

            let mut los_slot_entry: Option<([i32; 6], bool)> = None;
            let text_alpha = if dist_sq >= max_dist * max_dist {
                -1.0_f32
            } else {
                let q = [
                    cam_qx,
                    cam_qy,
                    cam_qz,
                    (label_world[0] * 2.0).floor() as i32,
                    (label_world[1] * 2.0).floor() as i32,
                    (label_world[2] * 2.0).floor() as i32,
                ];
                let slot = cache.slots.get_mut(index).filter(|s| s.entity_id == ent.id);
                let cached = slot.as_ref().and_then(|s| s.los_cache);
                let occluded = if let Some((key, occ)) = cached
                    && key == q
                {
                    occ
                } else {
                    let occ = match cache.los_cache.get(&ent.id) {
                        Some(&(key, occ)) if key == q => occ,
                        _ => {
                            let occ = is_line_occluded(label_world);
                            cache.los_cache.insert(ent.id, (q, occ));
                            occ
                        }
                    };
                    if let Some(slot) = slot {
                        slot.los_cache = Some((q, occ));
                    }
                    occ
                };
                los_slot_entry = Some((q, occluded));
                if occluded && is_sneaking {
                    -1.0_f32
                } else if is_sneaking || occluded {
                    32.0 / 255.0
                } else {
                    1.0_f32
                }
            };

            let [x, y, z] = crate::session::model_space::local(label_world, base);
            ([x, y, z, text_alpha], los_slot_entry)
        };

        // Inside the 72m envelope only existing slots need updating.
        if fast_text_unchanged
            && cur_pos_ver == cache.last_pos_ver
            && self.self_entity_id == cache.last_self_entity_id
            && entity_hit == cache.last_entity_hit
            && !cache.slots.is_empty()
            && within_envelope
        {
            let mut fast_b_ok = true;
            let mut fast_b_any_moving = false;
            for i in 0..cache.slots.len() {
                let entity_id = cache.slots[i].entity_id;
                if entity_id == self.self_entity_id
                    && let Some(pos) = own
                {
                    anchors.push(pos);
                    continue;
                }
                let Some(ent) = self.entities.get(entity_id) else {
                    fast_b_ok = false;
                    break;
                };
                let is_sneaking = cache.slots[i].is_sneaking;
                let label_off = cache.slots[i].label_off;
                if has_below_name && matches!(ent.kind, EntityKind::Player { .. }) && !is_sneaking {
                    let dx_r = ent.x - cam_pos[0];
                    let dyh = (ent.y + f64::from(ent.height)) - cam_pos[1];
                    let dz_r = ent.z - cam_pos[2];
                    if (dx_r * dx_r + dyh * dyh + dz_r * dz_r < 100.0) != cache.slots[i].within_10m {
                        fast_b_ok = false;
                        break;
                    }
                }
                let (anchor, _) =
                    project_anchor(&mut cache, i, ent, is_sneaking, label_off, &mut fast_b_any_moving);
                anchors.push(anchor);
            }
            if fast_b_ok {
                cache.anchor_cam_pos = cam_pos;
                cache.anchor_cam_cell = cam_cell;
                cache.anchor_radius = anchor_radius;
                cache.any_moving = fast_b_any_moving;
                cache.last_anchors.clear();
                cache.last_anchors.extend_from_slice(&anchors);
                return Some(valkyria_render::GpuNametagFrame {
                    mesh_version: cache.mesh_version,
                    verts: Vec::new(),
                    indices: Vec::new(),
                    cmds: Vec::new(),
                    anchors,
                    gui_scale,
                });
            }
            anchors.clear();
        }

        let has_small_armor_stands = self.extended_entities.has_small_armor_stands();
        let mut max_inside_dist_sq = 0.0_f64;
        let mut min_outside_dist_sq = f64::INFINITY;
        let mut any_moving = false;
        for (_, ent) in self.entities.iter() {
            // Filter before querying teams and visibility.
            match &ent.kind {
                EntityKind::Player { .. } => {
                    if ent.is_ridden || ent.is_spectator {
                        continue;
                    }
                }
                EntityKind::Object(78) => {
                    if !ent.custom_name_visible || ent.custom_name.as_deref().is_none_or(str::is_empty) {
                        continue;
                    }
                }
                EntityKind::Mob(_) => {
                    if ent.is_ridden
                        || ent.invisible
                        || ent.custom_name.as_deref().is_none_or(str::is_empty)
                        || (!ent.custom_name_visible && entity_hit != Some(ent.id))
                    {
                        continue;
                    }
                }
                EntityKind::Object(71) => {
                    if ent.is_ridden || entity_hit != Some(ent.id) {
                        continue;
                    }
                }
                _ => continue,
            }
            if ent.id == self.self_entity_id {
                continue;
            }
            // Retain a margin beyond the 64m visibility limit.
            let dx_r = ent.x - cam_pos[0];
            let dy_r = ent.y - cam_pos[1];
            let dz_r = ent.z - cam_pos[2];
            let d_env_sq = dx_r * dx_r + dy_r * dy_r + dz_r * dz_r;
            if d_env_sq > 72.0 * 72.0 {
                if d_env_sq < min_outside_dist_sq {
                    min_outside_dist_sq = d_env_sq;
                }
                continue;
            }
            if d_env_sq > max_inside_dist_sq {
                max_inside_dist_sq = d_env_sq;
            }

            // Reuse labels only when this slot still belongs to the same entity and its
            // metadata, team and score are unchanged.
            if fast_text_unchanged
                && cache_matches
                && let Some(slot) = cache.slots.get(slot_idx)
                && slot.entity_id == ent.id
            {
                let below_ok =
                    if has_below_name && matches!(ent.kind, EntityKind::Player { .. }) && !slot.is_sneaking
                    {
                        let dyh = (ent.y + f64::from(ent.height)) - cam_pos[1];
                        (dx_r * dx_r + dyh * dyh + dz_r * dz_r < 100.0) == slot.within_10m
                    } else {
                        true
                    };
                if below_ok {
                    let is_sneaking = slot.is_sneaking;
                    let label_off = slot.label_off;
                    let (anchor, _) =
                        project_anchor(&mut cache, slot_idx, ent, is_sneaking, label_off, &mut any_moving);
                    anchors.push(anchor);
                    slot_idx += 1;
                    continue;
                }
            }

            let mut within_10m = false;
            let (base_text, team_prefix, team_suffix, below_name_owned, is_sneaking, label_off): (
                &str,
                Option<&str>,
                Option<&str>,
                Option<String>,
                bool,
                [f32; 3],
            ) = match &ent.kind {
                EntityKind::Player { name, .. } => {
                    if ent.invisible {
                        if !has_teams
                            || !self
                                .scoreboard
                                .can_viewer_see_invisible_teammate(&self.username, name)
                        {
                            continue;
                        }
                    }
                    let (prefix, suffix) = if has_teams {
                        if !self.scoreboard.can_viewer_see_nametag(&self.username, name) {
                            continue;
                        }
                        let team = self.scoreboard.get_player_team(name);
                        (
                            team.and_then(|t| (!t.prefix.is_empty()).then_some(t.prefix.as_str())),
                            team.and_then(|t| (!t.suffix.is_empty()).then_some(t.suffix.as_str())),
                        )
                    } else {
                        (None, None)
                    };
                    let deadmau5_lift = if name == "deadmau5" {
                        10.0 * 0.026_666_668
                    } else {
                        0.0
                    };
                    let lift = ent.height + 0.30 + deadmau5_lift - if ent.sneaking { 0.25 } else { 0.0 };
                    // Only compute `below_name` when BelowName objective exists, within 10m & standing.
                    let below = if has_below_name && !ent.sneaking {
                        let dyh = (ent.y + f64::from(ent.height)) - cam_pos[1];
                        within_10m = dx_r * dx_r + dyh * dyh + dz_r * dz_r < 100.0;
                        if within_10m {
                            self.scoreboard.below_name_text_for_player(name)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    (
                        name.as_str(),
                        prefix,
                        suffix,
                        below,
                        ent.sneaking,
                        [0.0, lift, 0.0],
                    )
                }
                EntityKind::Object(71) => {
                    if ent.is_ridden || entity_hit != Some(ent.id) {
                        continue;
                    }
                    let Some(disp_name) = self
                        .extended_entities
                        .item_frame_item(ent.id)
                        .and_then(|st| st.nbt.as_ref())
                        .and_then(|n| n.get_compound("display"))
                        .and_then(|d| d.get_string("Name"))
                        .filter(|s| !s.is_empty())
                    else {
                        continue;
                    };
                    let (fx, fz) = match ent.object_data & 0x03 {
                        1 => (-0.3_f32, 0.0_f32),
                        2 => (0.0_f32, -0.3_f32),
                        3 => (0.3_f32, 0.0_f32),
                        _ => (0.0_f32, 0.3_f32),
                    };
                    (disp_name, None, None, None, false, [fx, ent.height + 0.25, fz])
                }
                EntityKind::Object(78) => {
                    let Some(cname) = ent.custom_name.as_deref().filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    if !ent.custom_name_visible {
                        continue;
                    }
                    let is_small = has_small_armor_stands
                        && self
                            .extended_entities
                            .state(ent.id)
                            .and_then(|s| s.armor_stand())
                            .is_some_and(|st| st.is_small);
                    let lift = if is_small {
                        ent.height * 0.5 + 0.5
                    } else {
                        ent.height + 0.5
                    };
                    (cname, None, None, None, false, [0.0, lift, 0.0])
                }
                EntityKind::Mob(_) => {
                    if ent.is_ridden || ent.invisible {
                        continue;
                    }
                    let Some(cname) = ent.custom_name.as_deref().filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    if !ent.custom_name_visible && entity_hit != Some(ent.id) {
                        continue;
                    }
                    let lift = if ent.is_baby {
                        ent.height * 0.5 + 0.5
                    } else {
                        ent.height + 0.5
                    };
                    (cname, None, None, None, false, [0.0, lift, 0.0])
                }
                _ => continue,
            };

            let (anchor, los_slot_entry) =
                project_anchor(&mut cache, slot_idx, ent, is_sneaking, label_off, &mut any_moving);
            anchors.push(anchor);

            if cache_matches {
                let matches_slot = cache.slots.get(slot_idx).is_some_and(|s| {
                    s.entity_id == ent.id
                        && s.base_text == base_text
                        && s.prefix.as_deref() == team_prefix
                        && s.suffix.as_deref() == team_suffix
                        && s.below_name == below_name_owned
                        && s.label_off == label_off
                        && s.is_sneaking == is_sneaking
                        && s.within_10m == within_10m
                });
                if !matches_slot {
                    cache_matches = false;
                    new_slots.reserve(cache.slots.len().max(16));
                    new_slots.extend(cache.slots[..slot_idx].iter().cloned());
                }
            }
            if !cache_matches {
                new_slots.push(CachedNametagSlotKey {
                    entity_id: ent.id,
                    base_text: base_text.to_owned(),
                    prefix: team_prefix.map(str::to_owned),
                    suffix: team_suffix.map(str::to_owned),
                    below_name: below_name_owned,
                    los_cache: los_slot_entry,
                    label_off,
                    is_sneaking,
                    within_10m,
                });
            }
            slot_idx += 1;
        }

        if let Some(pos) = own {
            anchors.push(pos);
            if cache_matches
                && !cache
                    .slots
                    .get(slot_idx)
                    .is_some_and(|s| s.entity_id == self.self_entity_id && s.base_text == self.username)
            {
                cache_matches = false;
                new_slots.extend(cache.slots[..slot_idx].iter().cloned());
            }
            if !cache_matches {
                new_slots.push(CachedNametagSlotKey {
                    entity_id: self.self_entity_id,
                    base_text: self.username.clone(),
                    prefix: None,
                    suffix: None,
                    below_name: None,
                    los_cache: None,
                    label_off: [0., 2.08, 0.],
                    is_sneaking: false,
                    within_10m: true,
                });
            }
            slot_idx += 1;
        }
        cache.self_tag = own.is_some();
        cache.ping_revision = ping_revision;
        cache.wing_revision = wing_revision;
        let max_in = max_inside_dist_sq.sqrt();
        let min_out = if min_outside_dist_sq.is_finite() {
            min_outside_dist_sq.sqrt()
        } else {
            f64::INFINITY
        };
        let env_margin = (72.0 - max_in).min(min_out - 72.0).max(0.0);

        if anchors.is_empty() {
            cache.mesh_version = 0;
            cache.entities_ver = cur_entities_ver;
            cache.scoreboard_ver = cur_scoreboard_ver;
            cache.ext_meta_ver = cur_ext_meta_ver;
            cache.last_pos_ver = cur_pos_ver;
            cache.last_self_entity_id = self.self_entity_id;
            cache.last_entity_hit = entity_hit;
            cache.envelope_cam_pos = cam_pos;
            cache.envelope_margin = env_margin;
            cache.any_moving = false;
            cache.last_anchors.clear();
            cache.slots.clear();
            return None;
        }
        if cache_matches && slot_idx != cache.slots.len() {
            cache_matches = false;
            new_slots.extend(cache.slots[..slot_idx].iter().cloned());
        }

        cache.entities_ver = cur_entities_ver;
        cache.scoreboard_ver = cur_scoreboard_ver;
        cache.ext_meta_ver = cur_ext_meta_ver;
        cache.last_pos_ver = cur_pos_ver;
        cache.last_self_entity_id = self.self_entity_id;
        cache.last_entity_hit = entity_hit;
        cache.anchor_cam_pos = cam_pos;
        cache.anchor_cam_cell = cam_cell;
        cache.anchor_radius = anchor_radius;
        cache.envelope_cam_pos = cam_pos;
        cache.envelope_margin = env_margin;
        cache.any_moving = any_moving;
        cache.last_anchors.clear();
        cache.last_anchors.extend_from_slice(&anchors);
        if cache_matches {
            return Some(valkyria_render::GpuNametagFrame {
                mesh_version: cache.mesh_version,
                verts: Vec::new(),
                indices: Vec::new(),
                cmds: Vec::new(),
                anchors,
                gui_scale,
            });
        }

        // A slot changed. Rebuild local-space glyphs grouped by texture.
        let mut by_tex: Vec<(ScreenTexture, Vec<valkyria_render::GpuNametagVertex>, Vec<u32>)> =
            Vec::with_capacity(4);
        let mut single_tmp = ScreenDrawBatches::new();
        let mut full_buf = String::with_capacity(64);
        let mut any_obf = false;

        for (tag_idx, slot) in new_slots.iter().enumerate() {
            full_buf.clear();
            if self.tuning.tags.is_some_and(|(_, _, bold)| bold) {
                full_buf.push_str("§l");
            }
            if let Some(p) = slot.prefix.as_deref() {
                full_buf.push_str(p);
            }
            if self.tuning.tags.is_some_and(|(_, _, bold)| bold) {
                full_buf.push_str("§l");
                // Team colors reset font style in 1.8. Restore bold after a formatting code.
                let mut control = false;
                for ch in slot.base_text.chars() {
                    full_buf.push(ch);
                    if control && (ch.is_ascii_hexdigit() || matches!(ch, 'r' | 'R')) {
                        full_buf.push_str("§l");
                    }
                    control = ch == '§';
                }
            } else {
                full_buf.push_str(&slot.base_text);
            }
            if let Some(s) = slot.suffix.as_deref() {
                full_buf.push_str(s);
            }
            if ping_revision.is_some() {
                let ms = if slot.entity_id == self.self_entity_id {
                    self.local_ping_ms()
                } else {
                    self.entities
                        .get(slot.entity_id)
                        .and_then(|e| match &e.kind {
                            EntityKind::Player { uuid, .. } => {
                                self.tab_players.get(uuid).map(|p| p.ping_ms)
                            }
                            _ => None,
                        })
                        .unwrap_or(0)
                };
                if ms > 1 {
                    full_buf.push_str(&format!(" §r§7{}ms", ms.min(9999)));
                }
            }
            if !any_obf
                && (full_buf.contains("§k")
                    || full_buf.contains("§K")
                    || slot
                        .below_name
                        .as_deref()
                        .is_some_and(|b| b.contains("§k") || b.contains("§K")))
            {
                any_obf = true;
            }
            single_tmp.batches.clear();
            let local = slot.entity_id == self.self_entity_id;
            let player = self.entities.get(slot.entity_id).and_then(|e| match &e.kind {
                EntityKind::Player { uuid, .. } => Some(*uuid),
                _ => None,
            });
            if local || player.is_some() {
                let wing =
                    wing_revision.is_some() && (local || player.is_some_and(|id| self.badges.contains(id)));
                valkyria_ui::nametags_and_signs::build_player_plate(
                    &full_buf,
                    slot.below_name.as_deref(),
                    wing,
                    &mut single_tmp,
                );
            } else {
                valkyria_ui::nametags_and_signs::build_single_nametag_local(
                    &full_buf,
                    slot.below_name.as_deref(),
                    &mut single_tmp,
                );
            }
            for (tex, list) in single_tmp.batches.drain(..) {
                if list.is_empty() {
                    continue;
                }
                let entry = if let Some(pos) = by_tex.iter().position(|(t, _, _)| *t == tex) {
                    &mut by_tex[pos]
                } else {
                    by_tex.push((tex, Vec::with_capacity(256), Vec::with_capacity(384)));
                    by_tex.last_mut().expect("just pushed")
                };
                let base_v = entry.1.len() as u32;
                let tag_u32 = tag_idx as u32;
                entry.1.extend(list.vertices.iter().map(|v| {
                    valkyria_render::GpuNametagVertex {
                        local_px: self
                            .tuning
                            .tags
                            .map_or(v.pos, |(size, _, _)| v.pos.map(|x| x * (1. + size as f32 * 0.01))),
                        uv: v.uv,
                        color: match (tex, self.tuning.tags) {
                            (ScreenTexture::Solid, Some((_, bg, _))) => bg.map(|x| x as f32 / 255.),
                            _ => v.color,
                        },
                        tag_index: tag_u32,
                    }
                }));
                entry.2.extend(list.indices.iter().map(|&idx| base_v + idx));
            }
        }
        // Ensure `ScreenTexture::Solid` plates draw strictly BEFORE font glyphs!
        if let Some(solid_pos) = by_tex.iter().position(|(t, _, _)| *t == ScreenTexture::Solid)
            && solid_pos != 0
        {
            by_tex.swap(0, solid_pos);
        }

        let mut verts = Vec::with_capacity(by_tex.iter().map(|(_, v, _)| v.len()).sum());
        let mut indices = Vec::with_capacity(by_tex.iter().map(|(_, _, i)| i.len()).sum());
        let mut cmds = Vec::with_capacity(by_tex.len());
        for (tex, tv, ti) in by_tex {
            if ti.is_empty() {
                continue;
            }
            let base_v = verts.len() as u32;
            let start_i = indices.len() as u32;
            verts.extend_from_slice(&tv);
            indices.extend(ti.iter().map(|&idx| base_v + idx));
            let end_i = indices.len() as u32;
            cmds.push(valkyria_render::GpuNametagCmd {
                texture: tex,
                index_range: start_i..end_i,
            });
        }

        // An empty scene invalidates the CPU mesh, but the GPU can still
        // hold the previous lobby's buffers. Never recycle that version on
        // return, including after a resource reload or world transition.
        static NEXT_TAG_MESH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        cache.mesh_version = NEXT_TAG_MESH
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .max(1);
        cache.style = self.tuning.tags;
        cache.force_unicode = force_unicode;
        cache.obf_tick_key = cur_obf_tick;
        cache.any_obfuscated = any_obf;
        cache.slots = new_slots;

        Some(valkyria_render::GpuNametagFrame {
            mesh_version: cache.mesh_version,
            verts,
            indices,
            cmds,
            anchors,
            gui_scale,
        })
    }
}
