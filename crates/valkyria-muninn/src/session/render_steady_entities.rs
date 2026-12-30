//! Reuse stationary entity meshes across camera movement between simulation ticks.
//! Keep opaque boxes before glint armor. Breathing arms, held items and moving
//! entities still update every frame.

use super::GameSession;
use super::caches::*;
use super::render_entities::EntityLightSampler;
use valkyria_entities::EntityKind;
use valkyria_models::{
    EntityVertex, GpuEntityBoxInstance, GpuExtrudedItemInstance, pack_rgba8_unorm,
};
use valkyria_render::{
    EntityBatchTexture, ExtraEntityTexture, LitEntityBatch, RetainedEntityBoxPack, RetainedLitDraw,
    RetainedLitEntityPack, entity_box_layers,
};
use valkyria_world::FastHashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_STEADY_BOX_VER: AtomicU64 = AtomicU64::new(0x4000_0000_0000_0001);
static NEXT_STEADY_LIT_VER: AtomicU64 = AtomicU64::new(0x4000_0000_0000_0001);
static NEXT_MERGED_BOX_VER: AtomicU64 = AtomicU64::new(0x8000_0000_0000_0001);
static NEXT_MERGED_LIT_VER: AtomicU64 = AtomicU64::new(0x8000_0000_0000_0001);

// Animation still advances every tick. Only keep the previous GPU buffer and
// its merge key when the newly classified static geometry is unchanged.
fn update_static_boxes(
    pack: &mut Option<RetainedEntityBoxPack>,
    mut plain: Vec<GpuEntityBoxInstance>,
    glint: &[GpuEntityBoxInstance],
    skin_keys: Vec<u64>,
) {
    if plain.is_empty() && glint.is_empty() {
        *pack = None;
        return;
    }
    if let Some(old) = pack.as_ref()
        && old.glint_count as usize == glint.len()
        && old.boxes.len() == plain.len() + glint.len()
        && old.skin_keys.as_slice() == skin_keys.as_slice()
        && old.boxes[..plain.len()] == plain[..]
        && old.boxes[plain.len()..] == glint[..]
    {
        return;
    }
    plain.extend_from_slice(glint);
    *pack = Some(RetainedEntityBoxPack {
        version: NEXT_STEADY_BOX_VER.fetch_add(1, Ordering::Relaxed),
        boxes: Arc::new(plain),
        glint_count: glint.len() as u32,
        skin_keys: Arc::new(skin_keys),
    });
}

#[test]
fn unchanged_static_boxes_keep_their_gpu_version() {
    let mut pack = None;
    let mut body = GpuEntityBoxInstance::default();
    let armor = GpuEntityBoxInstance::default();
    update_static_boxes(&mut pack, vec![body], &[armor], vec![1]);
    let original = pack.clone().unwrap();
    update_static_boxes(&mut pack, vec![body], &[armor], vec![1]);
    let same = pack.as_ref().unwrap();
    assert_eq!(same.version, original.version);
    assert!(Arc::ptr_eq(&same.boxes, &original.boxes));

    update_static_boxes(&mut pack, vec![body], &[armor], vec![2]);
    let changed_skin = pack.as_ref().unwrap().version;
    assert_ne!(changed_skin, original.version);
    update_static_boxes(&mut pack, vec![body, armor], &[], vec![2]);
    let changed_glint = pack.as_ref().unwrap().version;
    assert_ne!(changed_glint, changed_skin);
    body.row0[3] = 1.0;
    update_static_boxes(&mut pack, vec![body, armor], &[], vec![2]);
    assert_ne!(pack.as_ref().unwrap().version, changed_glint);
    assert_eq!(original.boxes[0].row0[3], 0.0);
    update_static_boxes(&mut pack, vec![], &[], vec![]);
    assert!(pack.is_none());
}

impl GameSession {
    /// Return a comparable pose only for stationary actors whose only
    /// free-running animation in the retained path is arm breathing.
    fn rest_pose(&self, e: &valkyria_entities::TrackedEntity) -> Option<RestPose> {
        if !matches!(
            e.kind,
            EntityKind::Player { .. }
            | EntityKind::Object(71 | 78)
            | EntityKind::Mob(50 | 51 | 52 | 54 | 57 | 59 | 90 | 91 | 92 | 96 | 99 | 101 | 120)
        ) || !e.has_static_position()
            || e.yaw != e.prev_yaw || e.head_yaw != e.prev_head_yaw
            || e.pitch != e.prev_pitch || e.render_yaw_offset != e.prev_render_yaw_offset
            || e.limb_swing_amount != 0.0 || e.prev_limb_swing_amount != 0.0
            || e.swing_progress != 0.0 || e.prev_swing_progress != 0.0
            || e.burning || e.hurt_time != 0 || e.is_dead || e.is_riding || e.is_ridden
        {
            return None;
        }
        let state = self.extended_entities.state(e.id);
        if state.is_some_and(|s| s.death_ticks > 0 || s.sheep_eat_timer > 0 || s.rabbit_jump_duration > 0
            || s.iron_golem_attack_timer > 0 || s.iron_golem_rose_timer > 0) {
            return None;
        }
        Some(RestPose {
            yaw: e.yaw.to_bits(),
            head_yaw: e.head_yaw.to_bits(),
            body_yaw: e.render_yaw_offset.to_bits(),
            pitch: e.pitch.to_bits(),
            limb: e.limb_swing.to_bits(),
            generation: e.meta_gen,
            metadata: state.map_or(0, |s| s.rev()),
        })
    }

    /// The world, appearance, equipment and positions have matching versions.
    /// Guard the remaining animation inputs exactly before advancing the ages.
    pub(super) fn advance_steady_snapshot(
        &self,
        cache: &mut CachedSteadyEntitiesState,
        key: CachedSteadyEntitiesKey,
    ) -> bool {
        let Some(old) = cache.key else { return false };
        let Some(ticks) = key.entities_tick_ver.checked_sub(old.entities_tick_ver)
            .and_then(|n| u32::try_from(n).ok()) else { return false; };
        if ticks == 0 || cache.rest_poses.is_empty() || cache.rest_poses.len() != self.entities.len()
            || cache.observed != cache.classified
            || (CachedSteadyEntitiesKey { entities_tick_ver: key.entities_tick_ver, ..old }) != key
            || !self.entities.dense_slice().iter().zip(&cache.rest_poses)
                .all(|(e, &pose)| self.rest_pose(e) == Some(pose))
        {
            return false;
        }
        for player in &mut cache.breathing_players {
            player.age_ticks = player.age_ticks.saturating_add(ticks);
        }
        for (age, _) in &mut cache.breathing_undead {
            *age = age.saturating_add(ticks);
        }
        cache.key = Some(key);
        cache.last_seen_key = Some(key);
        true
    }

    /// Builds `scache` once (after 1 warmup frame so per-entity caches are already populated) by
    /// classifying all non-item entities within exact vanilla `isInRangeToRenderDist` distance.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_steady_entities_snapshot(
        &self,
        scache: &mut CachedSteadyEntitiesState,
        skey: CachedSteadyEntitiesKey,
        active_cam_pos: [f32; 3],
        has_riding: bool,
        has_creeper_swell: bool,
        has_golem_rose: bool,
        has_saddled_pigs: bool,
        uploaded_skins_len: u32,
        uploaded_capes_len: u32,
        light_sampler: &mut EntityLightSampler<'_>,
        armor_stand_cache: &FastHashMap<i32, CachedArmorStandGpu>,
        frame_cache: &FastHashMap<i32, CachedItemFrameMesh>,
        mob_cache: &FastHashMap<i32, CachedMobGpu>,
        player_cache: &FastHashMap<i32, CachedPlayerGpu>,
    ) {
        scache.static_translucent.clear();
        scache.static_extruded.clear_instances();
        scache.static_extruded.active_order.clear();
        scache.static_lit_dynamic.clear();
        scache.breathing_undead.clear();
        scache.breathing_players.clear();
        scache.breathing_skin_keys.clear();
        scache.dynamic_slots.clear();

        let mut static_opaque: Vec<GpuEntityBoxInstance> = Vec::with_capacity(512);
        let mut static_glint: Vec<GpuEntityBoxInstance> = Vec::new();
        let mut pack_skin_keys: Vec<u64> = Vec::new();
        let mut pack_skin_map: FastHashMap<u64, u32> = FastHashMap::default();
        let mut breathing_skin_map: FastHashMap<u64, u32> = FastHashMap::default();
        let mut intern_pack_skin = |sk: u64| -> u32 {
            *pack_skin_map.entry(sk).or_insert_with(|| {
                let idx = pack_skin_keys.len() as u32;
                pack_skin_keys.push(sk);
                idx
            })
        };

        // Group static, unenchanted meshes by texture, light and blend state.
        #[allow(clippy::type_complexity)]
        let mut lit_groups: Vec<(
            EntityBatchTexture,
            u8,
            u8,
            bool,
            bool,
            bool,
            bool,
            Vec<EntityVertex>,
            Vec<u32>,
        )> = Vec::new();
        let mut push_static_lit = |tex: EntityBatchTexture,
                                   bl: u8,
                                   sl: u8,
                                   translucent: bool,
                                   additive: bool,
                                   fullbright: bool,
                                   unshaded: bool,
                                   verts: &[EntityVertex],
                                   indices: &[u32]| {
            if verts.is_empty() || indices.is_empty() {
                return;
            }
            if let Some(g) = lit_groups.iter_mut().find(|g| {
                g.0 == tex
                    && g.1 == bl
                    && g.2 == sl
                    && g.3 == translucent
                    && g.4 == additive
                    && g.5 == fullbright
                    && g.6 == unshaded
            }) {
                let base = g.7.len() as u32;
                g.7.extend_from_slice(verts);
                g.8.extend(indices.iter().map(|&idx| idx + base));
            } else {
                lit_groups.push((
                    tex,
                    bl,
                    sl,
                    translucent,
                    additive,
                    fullbright,
                    unshaded,
                    verts.to_vec(),
                    indices.to_vec(),
                ));
            }
        };

        let mut min_margin = f32::INFINITY;
        for (slot, ent) in self.entities.dense_slice().iter().enumerate() {
            if ent.id == self.self_entity_id {
                continue;
            }
            if matches!(ent.kind, EntityKind::Item) {
                if !skey.items_handled_by_cache {
                    scache.dynamic_slots.push(slot as u32);
                }
                continue;
            }
            // Invisible, unequipped armor stands produce no geometry.
            if matches!(ent.kind, EntityKind::Object(78))
                && ent.invisible
                && !ent.burning
                && self.extended_entities.equipment(ent.id).is_none()
            {
                continue;
            }
            // Only spectators can see other spectators.
            if matches!(ent.kind, EntityKind::Player { .. })
                && ent.is_spectator
                && self.gamemode != 3
            {
                continue;
            }

            let stationary_pos = ent.has_static_position();
            let p = [ent.x as f32, ent.y as f32, ent.z as f32];
            let dx = p[0] - active_cam_pos[0];
            let dy = p[1] - active_cam_pos[1];
            let dz = p[2] - active_cam_pos[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            let ignore_frustum = matches!(
                ent.kind,
                EntityKind::Mob(53 | 63 | 64) | EntityKind::Object(200) | EntityKind::Lightning
            );
            let max_dist = if ignore_frustum || matches!(ent.kind, EntityKind::Mob(56)) {
                256.0_f32
            } else if matches!(ent.kind, EntityKind::Player { .. }) {
                128.0_f32
            } else {
                let avg_edge = ((ent.width * 2.0 + ent.height) * (1.0 / 3.0)).max(1.0);
                (avg_edge * 64.0).clamp(64.0, 192.0)
            };
            let max_render_dist_sq = max_dist * max_dist;
            if !stationary_pos {
                // Moving entity: pad distance margin slightly so it stays in `dynamic_slots` safely.
                let pad_dist = max_dist + 4.0;
                min_margin = min_margin.min((dist_sq.sqrt() - pad_dist).abs());
                if dist_sq <= pad_dist * pad_dist {
                    scache.dynamic_slots.push(slot as u32);
                }
                continue;
            }
            min_margin = min_margin.min((dist_sq.sqrt() - max_dist).abs());
            if dist_sq > max_render_dist_sq {
                continue;
            }

            if scache.observed[slot] != Some(ent.id) && matches!(
                ent.kind, EntityKind::Player { .. } | EntityKind::Mob(_) | EntityKind::Object(78)
            ) {
                scache.dynamic_slots.push(slot as u32);
                continue;
            }

            let ext_opt = if matches!(ent.kind, EntityKind::Object(78)) {
                None
            } else {
                self.extended_entities.state(ent.id)
            };
            let ent_death = ext_opt.map_or(0, |s| s.death_ticks);
            if ent.burning || ent.hurt_time > 0 || ent_death > 0 {
                scache.dynamic_slots.push(slot as u32);
                continue;
            }

            match &ent.kind {
                EntityKind::Object(78) => {
                    if ent.yaw != ent.prev_yaw {
                        scache.dynamic_slots.push(slot as u32);
                        continue;
                    }
                    let (bl, sl) = light_sampler.sample(p, ent.height.max(0.4), false);
                    let key = CachedArmorStandKey {
                        origin:[0;3],
                        pos: [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()],
                        yaw: ent.yaw.to_bits(),
                        invisible: ent.invisible,
                        bl,
                        sl,
                        ent_gen: ent.meta_gen,
                        meta_rev: self.extended_entities.entity_meta_rev(ent.id),
                        equip_rev: self.extended_entities.entity_equip_rev(ent.id),
                        uploaded_skins_len,
                    };
                    if let Some(entry) = armor_stand_cache.get(&ent.id)
                        && entry.key == key
                    {
                        if !entry.opaque_boxes.is_empty() {
                            static_opaque.extend_from_slice(&entry.opaque_boxes);
                        }
                        for &(skin_key, fallback_alex, mut skin_box) in &entry.custom_skin_boxes {
                            let idx = intern_pack_skin(skin_key);
                            skin_box.set_tex_layer(entity_box_layers::encode_remote_skin(
                                idx,
                                fallback_alex,
                            ));
                            static_opaque.push(skin_box);
                        }
                        if !entry.glint_boxes.is_empty() {
                            static_glint.extend_from_slice(&entry.glint_boxes);
                        }
                        for &(bucket_key, inst) in &entry.extruded {
                            scache.static_extruded.push_instance(bucket_key, inst);
                        }
                        continue;
                    }
                    scache.dynamic_slots.push(slot as u32);
                }
                EntityKind::Object(71) => {
                    let (signature, _) = self.item_frame_key(ent.object_data, p, ext_opt, true);
                    if let Some(key) = signature
                        && let Some(entry) = frame_cache.get(&ent.id)
                        && entry.signature == key
                    {
                        let (bl, sl) = light_sampler.sample(p, ent.height.max(0.4), false);
                        if let Some((border_mesh_id, mut inst)) = entry.border_gpu_mesh {
                            inst.light_meta[0] = f32::from(bl.min(15));
                            inst.light_meta[1] = f32::from(sl.min(15));
                            scache
                                .static_extruded
                                .push_instance((border_mesh_id, true, false), inst);
                        } else if !entry.border_verts.is_empty() {
                            push_static_lit(
                                EntityBatchTexture::Extra(ExtraEntityTexture::BlockAtlas),
                                bl,
                                sl,
                                false,
                                false,
                                false,
                                false,
                                &entry.border_verts,
                                &entry.border_indices,
                            );
                        }
                        if let Some((bucket_key, mut inst)) = entry.mounted_gpu_extruded {
                            inst.light_meta[0] = f32::from(bl.min(15));
                            inst.light_meta[1] = f32::from(sl.min(15));
                            scache.static_extruded.push_instance(bucket_key, inst);
                        } else if let Some((tex, ref mv, ref mi, unshaded, enchanted)) =
                            entry.mounted
                        {
                            if enchanted {
                                scache.static_lit_dynamic.push(CachedSteadyLitDynamic {
                                    texture: tex,
                                    verts: mv.clone(),
                                    indices: mi.clone(),
                                    bl,
                                    sl,
                                    unshaded,
                                    enchanted,
                                });
                            } else {
                                push_static_lit(
                                    tex, bl, sl, false, false, false, unshaded, mv, mi,
                                );
                            }
                        }
                        continue;
                    }
                    scache.dynamic_slots.push(slot as u32);
                }
                EntityKind::Mob(mob_type) => {
                    let stationary_pose = ent.yaw == ent.prev_yaw
                        && ent.pitch == ent.prev_pitch
                        && ent.head_yaw == ent.prev_head_yaw
                        && ent.render_yaw_offset == ent.prev_render_yaw_offset
                        && ent.limb_swing_amount == 0.0
                        && ent.prev_limb_swing_amount == 0.0
                        && ent.swing_progress == 0.0
                        && ent.prev_swing_progress == 0.0
                        && (*mob_type != 55
                            || ext_opt.is_none_or(|e| {
                                e.slime_squish_factor == e.slime_prev_squish_factor
                            }))
                        && (*mob_type != 91
                            || ext_opt.is_none_or(|e| e.sheep_eat_timer == 0))
                        && (*mob_type != 93
                            || ext_opt.is_none_or(|e| {
                                e.chicken_wing_rotation == e.chicken_prev_wing_rotation
                                    && e.chicken_dest_pos == e.chicken_prev_dest_pos
                            }));
                    let is_cacheable_mob = stationary_pose
                        && self.cacheable_mob_pose(
                            ent, *mob_type, ext_opt, has_riding, has_creeper_swell, has_golem_rose,
                        );
                    if is_cacheable_mob {
                        let (bl, sl) = light_sampler.sample(p, ent.height.max(0.4), false);
                        let body_yaw_deg = ent.render_yaw_offset;
                        let head_yaw_deg = ent.head_yaw;
                        let head_pitch_deg = ent.pitch;
                        let limb_swing = ent.interpolated_limb_swing_for_age(0.0, ent.is_baby);
                        let extra_f32 = match *mob_type {
                            55 => ext_opt.map_or(0.0, |e| e.slime_squish_factor).to_bits(),
                            93 => ext_opt.map_or(0.0, |e| e.chicken_wing_flap(0.0)).to_bits(),
                            _ => 0,
                        };
                        let is_saddled = *mob_type == 90
                            && (ext_opt.and_then(|e| e.pig()).is_some_and(|pig| pig.saddled)
                                || (has_saddled_pigs && self.saddled_pigs.contains(&ent.id)));
                        let m_key = CachedMobKey {
                            origin:[0;3],
                            mob_type: *mob_type,
                            pos: [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()],
                            body_yaw: body_yaw_deg.to_bits(),
                            head_yaw: head_yaw_deg.to_bits(),
                            head_pitch: head_pitch_deg.to_bits(),
                            limb_swing: limb_swing.to_bits(),
                            limb_swing_amt: 0.0f32.to_bits(),
                            swing_progress: 0.0f32.to_bits(),
                            extra_f32,
                            flags: (ent.is_baby as u8)
                                | ((is_saddled as u8) << 1)
                                | ((ent.sneaking as u8) << 2),
                            bl,
                            sl,
                            ent_gen: ent.meta_gen,
                            meta_rev: ext_opt.map_or(0, |s| s.rev()),
                            equip_rev: self.extended_entities.entity_equip_rev(ent.id),
                        };
                        if let Some(entry) = mob_cache.get(&ent.id)
                            && entry.key == m_key
                        {
                            if !entry.opaque_boxes.is_empty() {
                                static_opaque.extend_from_slice(&entry.opaque_boxes);
                            }
                            if !entry.translucent_boxes.is_empty() {
                                scache
                                    .static_translucent
                                    .extend_from_slice(&entry.translucent_boxes);
                            }
                            if let Some(arms) = entry.undead_arms {
                                scache.breathing_undead.push((ent.age_ticks, arms));
                            }
                            for cb in &entry.cpu_batches {
                                push_static_lit(
                                    cb.texture,
                                    cb.bl,
                                    cb.sl,
                                    cb.translucent,
                                    cb.additive,
                                    cb.fullbright,
                                    cb.unshaded,
                                    &cb.verts,
                                    &cb.indices,
                                );
                            }
                            continue;
                        }
                    }
                    scache.dynamic_slots.push(slot as u32);
                }
                EntityKind::Player { uuid, .. } => {
                    // Animated capes and distance-dependent skin layers must follow the dynamic path.
                    let key = super::render_items::skin_key_from_uuid(*uuid);
                    let dynamic = self.uploaded_cape_keys.contains(&key) ||
                        (self.extras.skin_depth > 0. && !self.extras.local_layers_only && self.uploaded_skin_keys.contains(&key));
                    let stationary_player = !dynamic && !ent.invisible
                        && !ent.is_spectator
                        && ent.sleeping_bed_pos.is_none()
                        && !ent.using_item
                        && ent.yaw == ent.prev_yaw
                        && ent.pitch == ent.prev_pitch
                        && ent.head_yaw == ent.prev_head_yaw
                        && ent.render_yaw_offset == ent.prev_render_yaw_offset
                        && ent.limb_swing_amount == 0.0
                        && ent.prev_limb_swing_amount == 0.0
                        && ent.swing_progress == 0.0
                        && ent.prev_swing_progress == 0.0
                        && (!has_riding
                            || self.extended_entities.riding().vehicle_of(ent.id).is_none())
                        && ext_opt.is_none_or(|s| s.stuck_arrow_count == 0);
                    if stationary_player {
                        let (bl, sl) = light_sampler.sample(p, ent.height.max(0.4), false);
                        let p_eff = if ent.sneaking {
                            [p[0], p[1] - 0.125, p[2]]
                        } else {
                            p
                        };
                        let p_key = CachedPlayerKey {
                            origin: [0;3],
                            flash: pack_rgba8_unorm([0.0; 4]),
                            pos: [p_eff[0].to_bits(), p_eff[1].to_bits(), p_eff[2].to_bits()],
                            body_yaw: ent.render_yaw_offset.to_bits(),
                            head_yaw: ent.head_yaw.to_bits(),
                            head_pitch: ent.pitch.to_bits(),
                            limb_swing: ent.limb_swing.to_bits(),
                            limb_swing_amt: 0.0f32.to_bits(),
                            flags: ent.sneaking as u8,
                            bl,
                            sl,
                            ent_gen: ent.meta_gen,
                            meta_rev: ext_opt.map_or(0, |s| s.rev()),
                            equip_rev: self.extended_entities.entity_equip_rev(ent.id),
                            uploaded_skins_len,
                            uploaded_capes_len,
                        };
                        if let Some(entry) = player_cache.get(&ent.id)
                            && entry.key == p_key
                        {
                            let start_idx = static_opaque.len();
                            static_opaque.extend_from_slice(&entry.static_opaque);
                            if let Some((sk, slim)) = entry.remote_skin {
                                let idx = intern_pack_skin(sk);
                                let layer = entity_box_layers::encode_remote_skin(idx, slim);
                                for inst in &mut static_opaque
                                    [start_idx..start_idx + entry.static_body_box_count as usize]
                                {
                                    inst.set_tex_layer(layer);
                                }
                            }
                            for &(skin_key, fallback_alex, mut skin_box) in &entry.custom_head_boxes
                            {
                                let idx = intern_pack_skin(skin_key);
                                skin_box.set_tex_layer(entity_box_layers::encode_remote_skin(
                                    idx,
                                    fallback_alex,
                                ));
                                static_opaque.push(skin_box);
                            }
                            if !entry.static_glint.is_empty() {
                                static_glint.extend_from_slice(&entry.static_glint);
                            }
                            let mut arm_pose = entry.arm_pose;
                            if let Some((sk, slim)) = entry.remote_skin {
                                let b_idx = *breathing_skin_map.entry(sk).or_insert_with(|| {
                                    let i = scache.breathing_skin_keys.len() as u32;
                                    scache.breathing_skin_keys.push(sk);
                                    i
                                });
                                arm_pose.tex_layer =
                                    entity_box_layers::encode_remote_skin(b_idx, slim);
                            }
                            scache.breathing_players.push(CachedSteadyBreathingPlayer {
                                age_ticks: ent.age_ticks,
                                bl,
                                sl,
                                arm_pose,
                                chestplate_arms: entry.chestplate_arms,
                                held_item: entry.held_item,
                            });
                            continue;
                        }
                    }
                    scache.dynamic_slots.push(slot as u32);
                }
                _ => {
                    scache.dynamic_slots.push(slot as u32);
                }
            }
        }

        // Group by age so consecutive actors can share the last computed arm sway.
        if scache.breathing_undead.len() > 1 {
            scache.breathing_undead.sort_unstable_by_key(|&(age, _)| age);
        }
        if scache.breathing_players.len() > 1 {
            scache.breathing_players.sort_unstable_by_key(|bp| {
                (bp.age_ticks, bp.held_item.map(|h| h.bucket_key))
            });
        }

        for (i, (_, insts)) in scache.static_extruded.buckets.iter().enumerate() {
            if !insts.is_empty() {
                scache.static_extruded.active_order.push(i as u16);
            }
        }

        // Opaque boxes must precede glint armor.
        update_static_boxes(&mut scache.static_box_pack, static_opaque, &static_glint, pack_skin_keys);

        if !lit_groups.is_empty() {
            let total_v: usize = lit_groups.iter().map(|g| g.7.len()).sum();
            let total_i: usize = lit_groups.iter().map(|g| g.8.len()).sum();
            let mut flat_verts = Vec::with_capacity(total_v);
            let mut flat_indices = Vec::with_capacity(total_i);
            let mut draws = Vec::with_capacity(lit_groups.len());
            for (tex, bl, sl, translucent, additive, fullbright, unshaded, gv, gi) in lit_groups {
                let v_off = flat_verts.len() as i32;
                let first_index = flat_indices.len() as u32;
                let index_count = gi.len() as u32;
                flat_verts.extend_from_slice(&gv);
                flat_indices.extend_from_slice(&gi);
                draws.push(RetainedLitDraw {
                    texture: tex,
                    block_light: bl,
                    sky_light: sl,
                    translucent,
                    additive,
                    fullbright,
                    unshaded,
                    first_index,
                    index_count,
                    vertex_offset: v_off,
                });
            }
            if !scache.static_lit_pack.as_ref().is_some_and(|old| {
                *old.verts == flat_verts && *old.indices == flat_indices && *old.draws == draws
            }) {
                scache.static_lit_pack = Some(RetainedLitEntityPack {
                    layout: None,
                    version: NEXT_STEADY_LIT_VER.fetch_add(1, Ordering::Relaxed),
                    verts: Arc::new(flat_verts),
                    indices: Arc::new(flat_indices),
                    draws: Arc::new(draws),
                });
            }
        } else {
            scache.static_lit_pack = None;
        }

        scache.classified.clone_from(&scache.observed);
        scache.rest_poses.clear();
        if !has_riding && !has_golem_rose && !has_saddled_pigs {
            for e in self.entities.dense_slice() {
                let Some(pose) = self.rest_pose(e) else {
                    scache.rest_poses.clear();
                    break;
                };
                scache.rest_poses.push(pose);
            }
        }
        scache.key = Some(skey);
        scache.built_cam_pos = active_cam_pos;
        scache.valid_radius_sq = if min_margin.is_finite() {
            min_margin * min_margin
        } else {
            f32::INFINITY
        };
    }

    /// Replay breathing arms, held items, translucent overlays and other dynamic
    /// features without scanning the entity map again.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn replay_steady_entities_snapshot(
        scache: &CachedSteadyEntitiesState,
        partial_ticks: f32,
        gb: &mut GpuEntityBoxOut<'_>,
        skin_key_to_slot: &mut FastHashMap<u64, u32>,
        extruded_buckets: &mut ExtrudedBucketScratch,
        recycled_bufs: &mut Option<&mut Vec<(Vec<EntityVertex>, Vec<u32>)>>,
        entity_batches: &mut Vec<LitEntityBatch>,
    ) {
        if !scache.static_translucent.is_empty() {
            gb.translucent.extend_from_slice(&scache.static_translucent);
        }
        for &idx in &scache.static_extruded.active_order {
            let (bkey, ref insts) = scache.static_extruded.buckets[idx as usize];
            extruded_buckets.bucket_vec_mut(bkey).extend_from_slice(insts);
        }
        for dl in &scache.static_lit_dynamic {
            CachedLayer::new(dl.texture, dl.bl, dl.sl)
                .unshaded(dl.unshaded)
                .enchanted(dl.enchanted)
                .append(entity_batches, recycled_bufs, &dl.verts, &dl.indices);
        }
        let mut last_sway: Option<(u32, f32, f32, f32)> = None;
        let mut get_sway = |age_ticks: u32| -> (f32, f32, f32) {
            if let Some((prev_age, sz, cz, sx)) = last_sway
                && prev_age == age_ticks
            {
                return (sz, cz, sx);
            }
            let (sz, cz, sx) = valkyria_models::mobs::player::CachedPlayerArmPose::compute_arm_sway(
                age_ticks as f32 + partial_ticks,
            );
            last_sway = Some((age_ticks, sz, cz, sx));
            (sz, cz, sx)
        };
        if !scache.breathing_undead.is_empty() {
            gb.opaque.reserve(scache.breathing_undead.len() * 2);
            for &(age_ticks, arms) in &scache.breathing_undead {
                let (sz, cz, sx) = get_sway(age_ticks);
                arms.append_dynamic_arms_with_sway(sz, cz, sx, gb.opaque);
            }
        }
        if !scache.breathing_players.is_empty() {
            let skin_base_off = gb.skin_keys.len() as u32;
            if !scache.breathing_skin_keys.is_empty() {
                gb.skin_keys.extend_from_slice(&scache.breathing_skin_keys);
                if !scache.dynamic_slots.is_empty() {
                    for (i, &sk) in scache.breathing_skin_keys.iter().enumerate() {
                        skin_key_to_slot.entry(sk).or_insert(skin_base_off + i as u32);
                    }
                }
            }
            gb.opaque.reserve(scache.breathing_players.len() * 4);
            for bp in &scache.breathing_players {
                let (sz, cz, sx) = get_sway(bp.age_ticks);
                let mut arm_pose = bp.arm_pose;
                if skin_base_off > 0
                    && (arm_pose.tex_layer & entity_box_layers::SKIN_KEY_FLAG) != 0
                {
                    let idx = (arm_pose.tex_layer & entity_box_layers::SKIN_INDEX_MASK)
                        + skin_base_off;
                    let slim =
                        (arm_pose.tex_layer & entity_box_layers::SKIN_FALLBACK_ALEX_FLAG) != 0;
                    arm_pose.tex_layer = entity_box_layers::encode_remote_skin(idx, slim);
                }
                let (right_arm, armor_rarm, armor_larm) =
                    arm_pose.append_dynamic_arms_with_sway(sz, cz, sx, gb.opaque);
                if let Some(ca) = bp.chestplate_arms {
                    gb.chestplate_arms(ca, armor_rarm, armor_larm, bp.bl, bp.sl);
                }
                if let Some(held) = bp.held_item {
                    let full_mat = arm_pose.held_item_layer_matrix(right_arm) * held.local_mat;
                    extruded_buckets.push_instance(
                        held.bucket_key,
                        GpuExtrudedItemInstance::from_transform(
                            full_mat,
                            held.base_color,
                            held.overlay_color,
                            bp.bl,
                            bp.sl,
                        ),
                    );
                }
            }
        }
    }

    /// Reuse the merged entity and tile boxes when both versions match.
    /// Callers without retained storage receive expanded dynamic slices.
    pub(super) fn merge_or_expand_steady_retained_boxes(
        &self,
        steady_pack: RetainedEntityBoxPack,
        gb: &mut GpuEntityBoxOut<'_>,
        skin_key_to_slot: &mut FastHashMap<u64, u32>,
    ) {
        if let Some(ret_slot) = gb.retained_entity_boxes.as_deref_mut() {
            match ret_slot.take() {
                None => {
                    *ret_slot = Some(steady_pack);
                }
                Some(te_pack) => {
                    let key = (te_pack.version, steady_pack.version);
                    let mut cache = self.caches.merged_retained_boxes.borrow_mut();
                    if cache.versions == key
                        && let Some(ref merged) = cache.pack
                    {
                        *ret_slot = Some(merged.clone());
                        return;
                    }
                    let te_glint = te_pack.glint_count.min(te_pack.boxes.len() as u32) as usize;
                    let te_plain = te_pack.boxes.len() - te_glint;
                    let st_glint =
                        steady_pack.glint_count.min(steady_pack.boxes.len() as u32) as usize;
                    let st_plain = steady_pack.boxes.len() - st_glint;
                    let mut boxes = Vec::with_capacity(te_pack.boxes.len() + steady_pack.boxes.len());
                    let mut skin_keys =
                        Vec::with_capacity(te_pack.skin_keys.len() + steady_pack.skin_keys.len());
                    skin_keys.extend_from_slice(&te_pack.skin_keys);
                    let skin_off = skin_keys.len() as u32;
                    skin_keys.extend_from_slice(&steady_pack.skin_keys);

                    let push_with_skin_off = |dst: &mut Vec<GpuEntityBoxInstance>,
                                              src: &[GpuEntityBoxInstance],
                                              off: u32| {
                        let start = dst.len();
                        dst.extend_from_slice(src);
                        if off > 0 {
                            for b in &mut dst[start..] {
                                let raw = b.tex_layer();
                                if (raw & entity_box_layers::SKIN_KEY_FLAG) != 0 {
                                    let idx = (raw & entity_box_layers::SKIN_INDEX_MASK) + off;
                                    let alex =
                                        (raw & entity_box_layers::SKIN_FALLBACK_ALEX_FLAG) != 0;
                                    b.set_tex_layer(entity_box_layers::encode_remote_skin(
                                        idx, alex,
                                    ));
                                }
                            }
                        }
                    };
                    // Layout: `[te_plain..., steady_plain..., te_glint..., steady_glint...]`
                    boxes.extend_from_slice(&te_pack.boxes[..te_plain]);
                    push_with_skin_off(&mut boxes, &steady_pack.boxes[..st_plain], skin_off);
                    boxes.extend_from_slice(&te_pack.boxes[te_plain..]);
                    push_with_skin_off(&mut boxes, &steady_pack.boxes[st_plain..], skin_off);
                    let merged = RetainedEntityBoxPack {
                        version: NEXT_MERGED_BOX_VER.fetch_add(1, Ordering::Relaxed),
                        boxes: Arc::new(boxes),
                        glint_count: (te_glint + st_glint) as u32,
                        skin_keys: Arc::new(skin_keys),
                    };
                    cache.versions = key;
                    cache.pack = Some(merged.clone());
                    *ret_slot = Some(merged);
                }
            }
        } else {
            // Non-retained caller fallback: expand straight into dynamic `gb.opaque` / `gb.glint_armor`.
            let st_glint = steady_pack.glint_count.min(steady_pack.boxes.len() as u32) as usize;
            let st_plain = steady_pack.boxes.len() - st_glint;
            let remapped_start = gb.opaque.len();
            gb.opaque.extend_from_slice(&steady_pack.boxes[..st_plain]);
            if !steady_pack.skin_keys.is_empty() {
                for b in &mut gb.opaque[remapped_start..] {
                    let raw = b.tex_layer();
                    if (raw & entity_box_layers::SKIN_KEY_FLAG) != 0 {
                        let old_idx = (raw & entity_box_layers::SKIN_INDEX_MASK) as usize;
                        if let Some(&sk) = steady_pack.skin_keys.get(old_idx) {
                            let alex = (raw & entity_box_layers::SKIN_FALLBACK_ALEX_FLAG) != 0;
                            let new_idx = *skin_key_to_slot.entry(sk).or_insert_with(|| {
                                let i = gb.skin_keys.len() as u32;
                                gb.skin_keys.push(sk);
                                i
                            });
                            b.set_tex_layer(entity_box_layers::encode_remote_skin(new_idx, alex));
                        }
                    }
                }
            }
            if st_glint > 0 {
                gb.glint_armor
                    .extend_from_slice(&steady_pack.boxes[st_plain..]);
            }
        }
    }

    /// Reuse merged lit packs when both versions match. Callers without retained
    /// storage receive expanded entity batches.
    pub(super) fn merge_or_expand_steady_retained_lit(
        &self,
        steady_lit: RetainedLitEntityPack,
        gb: &mut GpuEntityBoxOut<'_>,
        recycled_bufs: &mut Option<&mut Vec<(Vec<EntityVertex>, Vec<u32>)>>,
        entity_batches: &mut Vec<LitEntityBatch>,
    ) {
        if let Some(ret_slot) = gb.retained_lit_entities.as_deref_mut() {
            match ret_slot.take() {
                None => {
                    *ret_slot = Some(steady_lit);
                }
                Some(te_lit) => {
                    let key = (te_lit.version, steady_lit.version);
                    let mut cache = self.caches.merged_retained_lit.borrow_mut();
                    if cache.versions == key
                        && let Some(ref merged) = cache.pack
                    {
                        *ret_slot = Some(merged.clone());
                        return;
                    }
                    let mut verts = Vec::with_capacity(te_lit.verts.len() + steady_lit.verts.len());
                    let mut indices =
                        Vec::with_capacity(te_lit.indices.len() + steady_lit.indices.len());
                    let mut draws = Vec::with_capacity(te_lit.draws.len() + steady_lit.draws.len());
                    verts.extend_from_slice(&te_lit.verts);
                    indices.extend_from_slice(&te_lit.indices);
                    draws.extend_from_slice(&te_lit.draws);
                    let v_base = te_lit.verts.len() as i32;
                    let i_base = te_lit.indices.len() as u32;
                    verts.extend_from_slice(&steady_lit.verts);
                    indices.extend_from_slice(&steady_lit.indices);
                    for d in steady_lit.draws.iter() {
                        draws.push(RetainedLitDraw {
                            first_index: d.first_index + i_base,
                            vertex_offset: d.vertex_offset + v_base,
                            ..*d
                        });
                    }
                    let merged = RetainedLitEntityPack {
                        layout: None,
                        version: NEXT_MERGED_LIT_VER.fetch_add(1, Ordering::Relaxed),
                        verts: Arc::new(verts),
                        indices: Arc::new(indices),
                        draws: Arc::new(draws),
                    };
                    cache.versions = key;
                    cache.pack = Some(merged.clone());
                    *ret_slot = Some(merged);
                }
            }
        } else {
            // Non-retained caller fallback: expand each draw into `entity_batches`.
            for d in steady_lit.draws.iter() {
                let i_start = d.first_index as usize;
                let i_end = i_start + d.index_count as usize;
                let v_off = d.vertex_offset as usize;
                let max_local = steady_lit.indices[i_start..i_end]
                    .iter()
                    .copied()
                    .max()
                    .map_or(0, |m| m as usize + 1);
                let v_slice = &steady_lit.verts[v_off..v_off + max_local];
                let i_slice = &steady_lit.indices[i_start..i_end];
                if !d.translucent && !d.additive && !d.fullbright {
                    CachedLayer::new(d.texture, d.block_light, d.sky_light)
                        .unshaded(d.unshaded)
                        .append(entity_batches, recycled_bufs, v_slice, i_slice);
                } else {
                    let mut batch = if d.translucent {
                        LitEntityBatch::translucent(
                            d.texture,
                            v_slice.to_vec(),
                            i_slice.to_vec(),
                            d.block_light,
                            d.sky_light,
                            d.fullbright,
                        )
                    } else {
                        let mut b = LitEntityBatch::opaque(
                            d.texture,
                            v_slice.to_vec(),
                            i_slice.to_vec(),
                            d.block_light,
                            d.sky_light,
                        );
                        b.fullbright = d.fullbright;
                        b
                    };
                    batch = batch.with_additive(d.additive).with_unshaded(d.unshaded);
                    entity_batches.push(batch);
                }
            }
        }
    }
}
