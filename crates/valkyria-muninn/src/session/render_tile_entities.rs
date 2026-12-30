//! Retained and dynamic tile entities, moving pistons and world effects.

use valkyria_core::{BlockPos, ChunkPos};
use valkyria_entities::EntityKind;
use valkyria_models::{EntityVertex, GpuEntityBoxInstance, MobTextureKey, PlayerAnimState};
use valkyria_models::extra_mobs::{build_guardian_mesh_full, build_xp_orb_mesh};
use valkyria_models::held_item_3d::HeldBlockFaceUvs;
use valkyria_models::mob_layers::{
    Face as PistonFace, MovingPistonPart, build_moving_piston_mesh, build_spawner_mini_mob_mesh,
};
use valkyria_models::mobs::sheep_dye_rgb;
use valkyria_models::tile_entities::{
    append_sign_box_instances, append_single_chest_box_instances,
    append_skull_tile_entity_box_instances, build_banner_tile_entity_mesh, build_chest_mesh_eased,
    build_enchanting_book_mesh_ex, build_end_portal_parallax_mesh, build_sign_mesh,
    build_skull_tile_entity_mesh,
};
use valkyria_models::wave5_layers::{build_leash_rope_mesh, build_sign_text_mesh};
use valkyria_models::world_effects::{
    BeaconBeamSegment as ModelBeaconSegment, build_beacon_beam_mesh_scaled,
};
use valkyria_render::{EntityBatchTexture, ExtraEntityTexture, LitEntityBatch, entity_box_layers};
use valkyria_world::{ClientWorld, blocks};
use valkyria_world::tile_entity_store::{TileEntityData, TileEntityStore};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use super::GameSession;
use super::render_entities::EntityLightSampler;
use super::render_objects::xp_orb_render_light;

use super::caches::*;
use super::render_items::*;

mod chests;
mod retained;
use chests::Chest;
pub(super) use retained::RetainedTiles;

fn sign_pose(block_id: u16, meta: u8) -> (bool, f32) {
    if block_id != 68 {
        return (true, (meta & 0x0F) as f32 * (360.0 / 16.0));
    }
    let rotation = match meta {
        2 => 180.0,
        4 => 90.0,
        5 => -90.0,
        _ => 0.0,
    };
    (false, rotation)
}

impl CachedStaticTeMesh {
    fn append_boxes(
        &mut self,
        key: (u64, u64),
        dst: &mut Vec<GpuEntityBoxInstance>,
        build: impl FnOnce(&mut Vec<GpuEntityBoxInstance>),
    ) {
        if self.gpu_box_sig != key {
            self.gpu_boxes.clear();
            build(&mut self.gpu_boxes);
            self.gpu_box_sig = key;
        }
        dst.extend_from_slice(&self.gpu_boxes);
    }

    fn primary(
        &mut self,
        key: (u64, u64),
        build: impl FnOnce(&mut Vec<EntityVertex>, &mut Vec<u32>),
    ) -> (&[EntityVertex], &[u32]) {
        if self.signature != key {
            self.primary_verts.clear();
            self.primary_indices.clear();
            build(&mut self.primary_verts, &mut self.primary_indices);
            self.signature = key;
        }
        (&self.primary_verts, &self.primary_indices)
    }
}

/// World-dependent inputs shared by the retained and dynamic tile paths.
/// Read neighbor light through the same accessor even across chunk borders.
fn tile_world_input(
    world: &ClientWorld,
    column: Option<&valkyria_world::ChunkColumn>,
    pos: BlockPos,
) -> (u16, (u8, u8)) {
    let Some(column) = column else { return (0, (0, 15)); };
    let x = (pos.x & 15) as usize;
    let z = (pos.z & 15) as usize;
    let y = pos.y.clamp(0, 255);
    let state = if pos.y == y { column.get_block(x, y as usize, z) } else { 0 };
    let light = if valkyria_mesher::smooth_light::uses_neighbor_brightness(blocks::block_id(state)) {
        world.get_light_from_neighbors(pos.x, y, pos.z)
    } else {
        let sky = if world.has_sky { column.get_sky_light(x, y as usize, z) } else { 0 };
        (column.get_block_light(x, y as usize, z), sky)
    };
    (state, light)
}

/// Ordinary block updates and chunk streaming often change no tile data.
/// Validate just the sampled state and light instead of flattening all signs,
/// banners and chests again. Inputs are already grouped by chunk.
fn tile_world_inputs_match(world: &ClientWorld, inputs: &[(BlockPos, u16, (u8, u8))]) -> bool {
    let mut previous = None;
    let mut column = None;
    for &(pos, state, light) in inputs {
        let chunk = pos.chunk_pos();
        if previous != Some(chunk) {
            previous = Some(chunk);
            column = world.chunks.get(&chunk);
        }
        if tile_world_input(world, column, pos) != (state, light) {
            return false;
        }
    }
    true
}

#[inline]
pub(crate) fn chest_tile_entity_texture(
    is_double: bool,
    is_trapped: bool,
    is_christmas: bool,
) -> EntityBatchTexture {
    match (is_double, is_trapped, is_christmas) {
        (true, false, true) => EntityBatchTexture::Extra(ExtraEntityTexture::ChestChristmasDouble),
        (false, false, true) => EntityBatchTexture::Extra(ExtraEntityTexture::ChestChristmas),
        (true, true, _) => EntityBatchTexture::Extra(ExtraEntityTexture::TrappedDoubleChest),
        (true, false, false) => EntityBatchTexture::Extra(ExtraEntityTexture::DoubleChest),
        (false, true, _) => EntityBatchTexture::Extra(ExtraEntityTexture::TrappedChest),
        (false, false, false) => EntityBatchTexture::Mob(MobTextureKey::ChestNormal),
    }
}


/// Exact vanilla 1.8.9 `TileEntityBeacon.shouldBeamRender()` (`TileEntityBeacon.java:172-192`):
/// advances per-beacon `(prev_scale, cur_scale)` by `+0.025/tick` (40 ticks) when transitioning
/// inactive -> active, while defaulting already-active chunk-loaded beacons directly to `1.0`.
pub(super) fn step_beacon_beam_scales(
    scales: &mut HashMap<BlockPos, (f32, f32)>,
    tile_entities: &TileEntityStore,
) {
    for (&pos, te) in tile_entities.iter() {
        if let TileEntityData::Beacon { active, .. } = te {
            match scales.get_mut(&pos) {
                Some((prev, cur)) => {
                    *prev = *cur;
                    *cur = if *active { (*cur + 0.025).min(1.0) } else { 0.0 };
                }
                None => {
                    let init = if *active { 1.0 } else { 0.0 };
                    scales.insert(pos, (init, init));
                }
            }
        }
    }
    scales.retain(|pos, _| matches!(tile_entities.get(*pos), Some(TileEntityData::Beacon { .. })));
}


/// Shared 64-block distance + frustum AABB visibility predicate for End Portal (`119`) tiles,
/// deduplicated between the GPU-retained static pack path and the non-retained fallback path.
#[inline]
fn is_end_portal_visible(
    pos: BlockPos,
    cam_pos: [f32; 3],
    view_frustum: Option<&EntityCullFrustum>,
) -> bool {
    let block_origin = [pos.x as f32, pos.y as f32, pos.z as f32];
    let dx = block_origin[0] + 0.5 - cam_pos[0];
    let dy = block_origin[1] + 0.5 - cam_pos[1];
    let dz = block_origin[2] + 0.5 - cam_pos[2];
    let d2 = dx * dx + dy * dy + dz * dz;
    if d2 > 4_096.0 {
        return false;
    }
    if d2 > 16.0
        && let Some(f) = view_frustum
        && !f.intersects_aabb(block_origin, [block_origin[0] + 1.0, block_origin[1] + 1.0, block_origin[2] + 1.0])
    {
        return false;
    }
    true
}

/// Cold non-retained fallback for static TileEntity lit batches and swaying banners when
/// GPU-retained static TE packs are disabled (e.g. shaderpacks or non-retained callers).
#[cold]
#[allow(clippy::too_many_arguments)]
fn append_non_retained_bucket_lit(
    bucket: &mut CachedTeChunkBucket,
    sway_step: i64,
    sway_ticks: f32,
    entity_batches: &mut Vec<LitEntityBatch>,
    recycled_bufs: &mut Option<&mut Vec<(Vec<EntityVertex>, Vec<u32>)>>,
) {
    for b in &bucket.static_lit {
        CachedLayer::new(b.tex, b.bl, b.sl)
            .translucent(b.translucent)
            .append(entity_batches, recycled_bufs, &b.verts, &b.indices);
    }
    if !bucket.banners.is_empty() {
        if bucket.banner_sway_step != sway_step {
            bucket.banner_cached_lit.clear();
            let mut bv = Vec::with_capacity(72);
            let mut bi = Vec::with_capacity(108);
            for bs in &bucket.banners {
                bv.clear();
                bi.clear();
                build_banner_tile_entity_mesh(
                    bs.block_origin, bs.is_wall, bs.meta, bs.rgb, sway_ticks, &mut bv, &mut bi,
                );
                if !bv.is_empty() {
                    if let Some(dst) = bucket
                        .banner_cached_lit
                        .iter_mut()
                        .find(|x| x.tex == bs.tex && x.bl == bs.bl && x.sl == bs.sl)
                    {
                        let base = dst.verts.len() as u32;
                        dst.verts.extend_from_slice(&bv);
                        dst.indices.extend(bi.iter().map(|&idx| idx + base));
                    } else {
                        bucket.banner_cached_lit.push(CachedTeLitChunkBatch {
                            tex: bs.tex,
                            bl: bs.bl,
                            sl: bs.sl,
                            translucent: false,
                            verts: bv.clone(),
                            indices: bi.clone(),
                        });
                    }
                }
            }
            bucket.banner_sway_step = sway_step;
        }
        for b in &bucket.banner_cached_lit {
            CachedLayer::new(b.tex, b.bl, b.sl)
                .append(entity_batches, recycled_bufs, &b.verts, &b.indices);
        }
    }
}

/// Cold fallback End Portal parallax builder when GPU-retained static packs are unavailable.
#[cold]
fn append_fallback_end_portals(
    end_portals: &HashSet<BlockPos>,
    cam_pos: [f32; 3],
    view_frustum: Option<&EntityCullFrustum>,
    time_secs: f64,
    entity_batches: &mut Vec<LitEntityBatch>,
    recycled_bufs: &mut Option<&mut Vec<(Vec<EntityVertex>, Vec<u32>)>>,
) {
    let (mut base_verts, mut base_indices) = recycled_bufs.take_mesh(0, 0);
    let (mut layer_verts, mut layer_indices) = recycled_bufs.take_mesh(0, 0);
    for &pos in end_portals {
        if !is_end_portal_visible(pos, cam_pos, view_frustum) {
            continue;
        }
        let block_origin = [pos.x as f32, pos.y as f32, pos.z as f32];
        build_end_portal_parallax_mesh(
            block_origin,
            cam_pos,
            time_secs,
            &mut base_verts,
            &mut base_indices,
            &mut layer_verts,
            &mut layer_indices,
        );
    }
    if !base_verts.is_empty() {
        let mut sky_batch = LitEntityBatch::opaque(
            EntityBatchTexture::Extra(ExtraEntityTexture::EndPortalSky),
            base_verts,
            base_indices,
            15,
            15,
        )
        .with_unshaded(true);
        sky_batch.fullbright = true;
        entity_batches.push(sky_batch);
    } else {
        recycled_bufs.recycle_mesh(base_verts, base_indices);
    }
    if !layer_verts.is_empty() {
        entity_batches.push(
            LitEntityBatch::translucent(
                EntityBatchTexture::Extra(ExtraEntityTexture::EndPortal),
                layer_verts,
                layer_indices,
                15,
                15,
                true,
            )
            .with_additive(true),
        );
    } else {
        recycled_bufs.recycle_mesh(layer_verts, layer_indices);
    }
}

/// Cold Elder Guardian `MobAppearance` (particle ID `41`) 30-tick translucent curse swoop.
#[cold]
fn append_mob_appearance_overlay(
    age: u8,
    partial_ticks: f32,
    time_ticks: f32,
    sp: [f64; 3],
    self_yaw_deg: f32,
    self_pitch_deg: f32,
    entity_batches: &mut Vec<LitEntityBatch>,
) {
    let progress = ((f32::from(age) + partial_ticks) / 30.0).clamp(0.0, 1.0);
    let alpha = (0.05 + 0.5 * (progress * std::f32::consts::PI).sin()).clamp(0.0, 1.0);
    let anim = PlayerAnimState {
        age_in_ticks: time_ticks,
        body_yaw_deg: 0.0,
        head_yaw_deg: 0.0,
        ..PlayerAnimState::default()
    };
    let mut gv = Vec::new();
    let mut gi = Vec::new();
    build_guardian_mesh_full(
        [0.0, 0.0, 0.0],
        &anim,
        true,
        progress * std::f32::consts::TAU,
        0.5,
        None,
        0.0,
        &mut gv,
        &mut gi,
    );
    if !gv.is_empty() {
        const SCALE: f32 = 0.42553192;
        let mat = glam::Mat4::from_translation(glam::Vec3::new(
            sp[0] as f32,
            sp[1] as f32 + 1.8,
            sp[2] as f32,
        )) * glam::Mat4::from_rotation_y((180.0 - self_yaw_deg).to_radians())
            * glam::Mat4::from_rotation_x((60.0 - 150.0 * progress - self_pitch_deg).to_radians())
            * glam::Mat4::from_translation(glam::Vec3::new(0.0, -0.4, -1.5))
            * glam::Mat4::from_scale(glam::Vec3::splat(SCALE));
        let rot = glam::Mat3::from_mat4(mat);
        for v in &mut gv {
            v.pos = mat.transform_point3(glam::Vec3::from(v.pos)).to_array();
            v.normal = (rot * glam::Vec3::from(v.normal))
                .normalize_or_zero()
                .to_array();
            v.color[3] = alpha;
        }
        entity_batches.push(LitEntityBatch::translucent(
            EntityBatchTexture::Extra(ExtraEntityTexture::GuardianElder),
            gv,
            gi,
            15,
            15,
            true,
        ));
    }
}

impl GameSession {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn append_tile_entities_and_world_extras(
        &self,
        world: &ClientWorld,
        base: [f32;3],
        partial_ticks: f32,
        time_ticks: f32,
        self_yaw_deg: f32,
        self_pitch_deg: f32,
        cam_right: [f32; 3],
        cam_up: [f32; 3],
        active_cam_pos: [f32; 3],
        view_frustum: Option<&EntityCullFrustum>,
        has_gpu_boxes: bool,
        steady_lit: &mut Option<valkyria_render::RetainedLitEntityPack>,
        gpu_boxes: &mut Option<&mut GpuEntityBoxOut<'_>>,
        light_sampler: &mut EntityLightSampler<'_>,
        dropped_uv_fast: &mut [(u16, (u16, u32, u32)); 64],
        dropped_uv_map: &mut valkyria_world::FastHashMap<u16, (u16, u32, u32)>,
        dropped_flat_fast: &mut [((i16, i16), (u32, bool, [f32; 4], [f32; 4])); 64],
        dropped_flat_gpu_cache: &mut valkyria_world::FastHashMap<(i16, i16), (u32, bool, [f32; 4], [f32; 4])>,
        skin_key_to_slot: &mut valkyria_world::FastHashMap<u64, u32>,
        extruded_buckets: &mut ExtrudedBucketScratch,
        recycled_bufs: &mut Option<&mut Vec<(Vec<EntityVertex>, Vec<u32>)>>,
        entity_batches: &mut Vec<LitEntityBatch>,
    ) {
        let mut tiles=super::model_space::Runs::default();
        tiles.switch(true,base,entity_batches,gpu_boxes.as_deref_mut(),extruded_buckets);
        // 3. Placed Tile Entities — reading ACTUAL block ID & metadata from `world.get_block(pos)`!
        let has_cracks =
            self.mining.active_crack().is_some() || !self.remote_cracks.is_empty();
        let active_cracks = if has_cracks {
            self.active_block_cracks()
        } else {
            Vec::new()
        };
        let find_crack = |p: BlockPos| -> Option<u8> {
            if active_cracks.is_empty() {
                None
            } else {
                active_cracks.iter().find(|&&(cp, _)| cp == p).map(|&(_, s)| s)
            }
        };
        let has_te_cracks = !active_cracks.is_empty()
            && active_cracks
                .iter()
                .any(|&(cp, _)| self.tile_entities.get(cp).is_some());
        let is_xmas = valkyria_render::is_christmas_season();
        let mut te_chunk_pos = ChunkPos::new(i32::MIN, i32::MIN);
        let mut te_chunk_ref: Option<&valkyria_world::ChunkColumn> = None;
        let mut dynamic_te_only: Option<Vec<BlockPos>> = None;
        let mut end_portals_handled_retained = false;

        if (!self.tile_entities.is_empty() || !self.end_portals.is_empty())
            && !has_te_cracks
            && let Some(gb) = gpu_boxes.as_deref_mut()
        {
            let te_snap_key = (
                self.tile_entities.store_version(),
                world as *const ClientWorld as usize,
                world.has_sky,
                self.uploaded_banner_keys.len(),
                self.uploaded_skin_keys.len(),
                is_xmas,
            );
            let mut snap = self.caches.te_spatial.borrow_mut();
            let revision = (world.content_version, world.chunks.len());
            if !snap.valid || snap.key != te_snap_key
                || (snap.world_revision != revision && !tile_world_inputs_match(world, &snap.world_inputs))
            {
                snap.world_inputs.clear();
                snap.buckets.clear();
                let mut skull_tmp: Vec<GpuEntityBoxInstance> = Vec::with_capacity(4);
                let mut tmp_v: Vec<EntityVertex> = Vec::with_capacity(128);
                let mut tmp_i: Vec<u32> = Vec::with_capacity(192);
                let merge_lit = |dst: &mut Vec<CachedTeLitChunkBatch>,
                                 tex: EntityBatchTexture,
                                 bl: u8,
                                 sl: u8,
                                 translucent: bool,
                                 verts: &[EntityVertex],
                                 indices: &[u32]| {
                    if verts.is_empty() || indices.is_empty() {
                        return;
                    }
                    if let Some(b) = dst.iter_mut().find(|b| {
                        b.tex == tex && b.bl == bl && b.sl == sl && b.translucent == translucent
                    }) {
                        let base = b.verts.len() as u32;
                        b.verts.extend_from_slice(verts);
                        b.indices.extend(indices.iter().map(|&idx| idx + base));
                    } else {
                        dst.push(CachedTeLitChunkBatch {
                            tex,
                            bl,
                            sl,
                            translucent,
                            verts: verts.to_vec(),
                            indices: indices.to_vec(),
                        });
                    }
                };
                for (&cpos, positions) in self.tile_entities.chunks_iter() {
                    if positions.is_empty() {
                        continue;
                    }
                    let ch_opt = world.chunks.get(&cpos);
                    let mut bmin = [f32::INFINITY; 3];
                    let mut bmax = [f32::NEG_INFINITY; 3];
                    let mut static_boxes = Vec::new();
                    let mut custom_skulls = Vec::new();
                    let mut static_lit = Vec::new();
                    let mut banners = Vec::new();
                    let mut dynamic_pos = Vec::new();
                    for &pos in positions {
                        let Some(te) = self.tile_entities.get(pos) else {
                            continue;
                        };
                        let block_origin = [pos.x as f32, pos.y as f32, pos.z as f32];
                        let (block_state, (bl, sl)) = tile_world_input(world, ch_opt, pos);
                        snap.world_inputs.push((pos, block_state, (bl, sl)));
                        let block_id = blocks::block_id(block_state);
                        let meta = blocks::meta(block_state);
                        let mut expand_static_bounds = |p: [f32; 3]| {
                            bmin[0] = bmin[0].min(p[0] - 0.75);
                            bmin[1] = bmin[1].min(p[1] - 0.75);
                            bmin[2] = bmin[2].min(p[2] - 0.75);
                            bmax[0] = bmax[0].max(p[0] + 2.25);
                            bmax[1] = bmax[1].max(p[1] + 2.25);
                            bmax[2] = bmax[2].max(p[2] + 2.25);
                        };
                        match te {
                            TileEntityData::Chest { .. } | TileEntityData::EnderChest { .. } => {
                                let Some(chest) = Chest::resolve(
                                    &self.tile_entities, pos, te, meta, is_xmas, partial_ticks,
                                ) else {
                                    continue;
                                };
                                if chest.moving {
                                    dynamic_pos.push(pos);
                                    continue;
                                }
                                expand_static_bounds(block_origin);
                                if chest.other.is_none() {
                                    append_single_chest_box_instances(
                                        block_origin, chest.facing, 0.0, bl, sl, chest.layer, &mut static_boxes,
                                    );
                                } else {
                                    tmp_v.clear();
                                    tmp_i.clear();
                                    build_chest_mesh_eased(
                                        block_origin, chest.facing, 0.0, true, &mut tmp_v, &mut tmp_i,
                                    );
                                    merge_lit(&mut static_lit, chest.texture, bl, sl, false, &tmp_v, &tmp_i);
                                }
                            }
                            TileEntityData::Sign { lines } => {
                                if lines.iter().any(|l| l.contains("§k")) {
                                    dynamic_pos.push(pos);
                                    continue;
                                }
                                expand_static_bounds(block_origin);
                                let (is_standing, rot_deg) = sign_pose(block_id, meta);
                                append_sign_box_instances(
                                    block_origin,
                                    is_standing,
                                    rot_deg,
                                    bl,
                                    sl,
                                    entity_box_layers::SIGN,
                                    &mut static_boxes,
                                );
                                if lines.iter().any(|l| !l.is_empty()) {
                                    tmp_v.clear();
                                    tmp_i.clear();
                                    build_sign_text_mesh(
                                        block_origin,
                                        is_standing,
                                        rot_deg,
                                        lines,
                                        &mut tmp_v,
                                        &mut tmp_i,
                                    );
                                    merge_lit(
                                        &mut static_lit,
                                        EntityBatchTexture::Extra(ExtraEntityTexture::SignFont),
                                        bl,
                                        sl,
                                        true,
                                        &tmp_v,
                                        &tmp_i,
                                    );
                                }
                            }
                            TileEntityData::Skull {
                                skull_type,
                                rotation,
                                owner_id,
                                owner_textures_b64,
                                ..
                            } => {
                                expand_static_bounds(block_origin);
                                let block_meta = if block_id == 144 { meta & 0x07 } else { 1 };
                                let tex = self.resolve_skull_te_texture_cached(
                                    *skull_type,
                                    owner_id.as_deref(),
                                    owner_textures_b64.as_deref(),
                                );
                                match tex {
                                    EntityBatchTexture::CachedPlayerSkin(skin_key) => {
                                        skull_tmp.clear();
                                        append_skull_tile_entity_box_instances(
                                            block_origin,
                                            block_meta,
                                            *rotation,
                                            *skull_type,
                                            bl,
                                            sl,
                                            entity_box_layers::STEVE,
                                            &mut skull_tmp,
                                        );
                                        for skin_box in skull_tmp.drain(..) {
                                            custom_skulls.push((skin_key, skin_box));
                                        }
                                    }
                                    other => {
                                        let static_layer = match other {
                                            EntityBatchTexture::Mob(MobTextureKey::Skeleton) => {
                                                Some(entity_box_layers::SKELETON)
                                            }
                                            EntityBatchTexture::Extra(
                                                ExtraEntityTexture::WitherSkeleton,
                                            ) => Some(entity_box_layers::WITHER_SKELETON),
                                            EntityBatchTexture::Mob(MobTextureKey::Zombie) => {
                                                Some(entity_box_layers::ZOMBIE)
                                            }
                                            EntityBatchTexture::Mob(MobTextureKey::Creeper) => {
                                                Some(entity_box_layers::CREEPER)
                                            }
                                            EntityBatchTexture::Extra(
                                                ExtraEntityTexture::SkullPlayer,
                                            )
                                            | EntityBatchTexture::Mob(MobTextureKey::Steve) => {
                                                Some(entity_box_layers::STEVE)
                                            }
                                            EntityBatchTexture::Extra(ExtraEntityTexture::Alex) => {
                                                Some(entity_box_layers::ALEX)
                                            }
                                            _ => None,
                                        };
                                        if let Some(layer) = static_layer {
                                            append_skull_tile_entity_box_instances(
                                                block_origin,
                                                block_meta,
                                                *rotation,
                                                *skull_type,
                                                bl,
                                                sl,
                                                layer,
                                                &mut static_boxes,
                                            );
                                        } else {
                                            tmp_v.clear();
                                            tmp_i.clear();
                                            build_skull_tile_entity_mesh(
                                                block_origin,
                                                block_meta,
                                                *rotation,
                                                *skull_type,
                                                &mut tmp_v,
                                                &mut tmp_i,
                                            );
                                            merge_lit(
                                                &mut static_lit,
                                                other,
                                                bl,
                                                sl,
                                                false,
                                                &tmp_v,
                                                &tmp_i,
                                            );
                                        }
                                    }
                                }
                            }
                            TileEntityData::Banner {
                                base_color,
                                patterns,
                            } => {
                                expand_static_bounds(block_origin);
                                let is_wall = block_id == 177;
                                let rgb =
                                    sheep_dye_rgb(15u8.saturating_sub(*base_color & 0x0F));
                                let tex = if !self.uploaded_banner_keys.is_empty() {
                                    let bh = banner_spec_hash(*base_color, patterns);
                                    if self.uploaded_banner_keys.contains(&bh) {
                                        EntityBatchTexture::CachedBanner(bh)
                                    } else {
                                        EntityBatchTexture::Extra(ExtraEntityTexture::DynamicBanner)
                                    }
                                } else {
                                    EntityBatchTexture::Extra(ExtraEntityTexture::DynamicBanner)
                                };
                                banners.push(CachedBannerSpec {
                                    block_origin,
                                    is_wall,
                                    meta,
                                    rgb,
                                    bl,
                                    sl,
                                    tex,
                                });
                            }
                            TileEntityData::Beacon { active: true, .. }
                            | TileEntityData::EnchantingTable { .. }
                            | TileEntityData::MobSpawner { .. } => {
                                dynamic_pos.push(pos);
                            }
                            _ => {}
                        }
                    }
                    let has_static = !static_boxes.is_empty()
                        || !custom_skulls.is_empty()
                        || !static_lit.is_empty()
                        || !banners.is_empty();
                    if has_static || !dynamic_pos.is_empty() {
                        snap.buckets.push(CachedTeChunkBucket {
                            bmin,
                            bmax,
                            has_static,
                            static_boxes,
                            custom_skulls,
                            static_lit,
                            banners,
                            banner_sway_step: i64::MIN,
                            banner_cached_lit: Vec::new(),
                            dynamic_pos,
                        });
                    }
                }
                snap.key = te_snap_key;
                snap.valid = true;
                // Rebuilt buckets can have identical indices but new sign
                // text, banner textures, block models or light levels.
                snap.lit = None;
                snap.retained_boxes_vis_key = 0;
                snap.retained_boxes_pack = None;
            }

            snap.world_revision = revision;
            let sway_step = (time_ticks * 3.0).floor() as i64;
            let sway_ticks = (sway_step as f32) * (1.0 / 3.0);
            let use_retained_lit = gb.retained_lit_entities.is_some();
            let use_retained_boxes = gb.retained_entity_boxes.is_some();
            let mut dyn_list: Vec<BlockPos> = Vec::new();
            let mut vis_box_hash: u64 = 0xcbf2_9ce4_8422_2325;
            let mut vis_box_count: usize = 0;
            let snap_ref = &mut *snap;
            snap_ref.vis_bucket_scratch.clear();
            snap_ref.vis_box_bucket_scratch.clear();
            for (b_idx, bucket) in snap_ref.buckets.iter_mut().enumerate() {
                if bucket.has_static {
                    let dx = (bucket.bmin[0] - active_cam_pos[0])
                        .max(0.0)
                        .max(active_cam_pos[0] - bucket.bmax[0]);
                    let dy = (bucket.bmin[1] - active_cam_pos[1])
                        .max(0.0)
                        .max(active_cam_pos[1] - bucket.bmax[1]);
                    let dz = (bucket.bmin[2] - active_cam_pos[2])
                        .max(0.0)
                        .max(active_cam_pos[2] - bucket.bmax[2]);
                    let dist_sq = dx * dx + dy * dy + dz * dz;
                    if dist_sq <= 4_096.0
                        && (dist_sq <= 16.0
                            || view_frustum
                                .is_none_or(|f| f.intersects_aabb(bucket.bmin, bucket.bmax)))
                    {
                        if use_retained_boxes {
                            if !bucket.static_boxes.is_empty() || !bucket.custom_skulls.is_empty() {
                                snap_ref.vis_box_bucket_scratch.push(b_idx);
                                vis_box_count += 1;
                                vis_box_hash ^= (b_idx as u64).wrapping_add(1);
                                vis_box_hash = vis_box_hash.wrapping_mul(0x0000_0100_0000_01b3);
                            }
                        } else {
                            if !bucket.static_boxes.is_empty() {
                                gb.opaque.extend_from_slice(&bucket.static_boxes);
                            }
                            if !bucket.custom_skulls.is_empty() {
                                gb.opaque.reserve(bucket.custom_skulls.len());
                                let mut last_skin: Option<(u64, u32)> = None;
                                for &(skin_key, mut skin_box) in &bucket.custom_skulls {
                                    let idx = if let Some((lk, li)) = last_skin
                                        && lk == skin_key
                                    {
                                        li
                                    } else {
                                        let i = *skin_key_to_slot.entry(skin_key).or_insert_with(|| {
                                            let slot = gb.skin_keys.len() as u32;
                                            gb.skin_keys.push(skin_key);
                                            slot
                                        });
                                        last_skin = Some((skin_key, i));
                                        i
                                    };
                                    skin_box.set_tex_layer(entity_box_layers::encode_remote_skin(idx, false));
                                    gb.opaque.push(skin_box);
                                }
                            }
                        }
                        if use_retained_lit {
                            if !bucket.static_lit.is_empty() || !bucket.banners.is_empty() {
                                snap_ref.vis_bucket_scratch.push(b_idx);
                            }
                        } else {
                            append_non_retained_bucket_lit(
                                bucket,
                                sway_step,
                                sway_ticks,
                                entity_batches,
                                recycled_bufs,
                            );
                        }
                    }
                }
                if !bucket.dynamic_pos.is_empty() {
                    dyn_list.extend_from_slice(&bucket.dynamic_pos);
                }
            }
            if let Some(ret_box_slot) = gb.retained_entity_boxes.as_deref_mut() {
                if vis_box_count == 0 {
                    *ret_box_slot = None;
                } else {
                    let box_vis_key = (vis_box_hash ^ ((vis_box_count as u64) << 32)).max(1);
                    if snap_ref.retained_boxes_vis_key == box_vis_key
                        && let Some(ref pack) = snap_ref.retained_boxes_pack
                    {
                        *ret_box_slot = Some(pack.clone());
                    } else {
                        let total_boxes: usize = snap_ref
                            .vis_box_bucket_scratch
                            .iter()
                            .map(|&bi| {
                                let b = &snap_ref.buckets[bi];
                                b.static_boxes.len() + b.custom_skulls.len()
                            })
                            .sum();
                        let mut flat_boxes = Vec::with_capacity(total_boxes);
                        let mut pack_skin_keys = Vec::new();
                        let mut pack_skin_map: valkyria_world::FastHashMap<u64, u32> =
                            valkyria_world::FastHashMap::default();
                        let mut last_skin: Option<(u64, u32)> = None;
                        for &bi in &snap_ref.vis_box_bucket_scratch {
                            let bucket = &snap_ref.buckets[bi];
                            if !bucket.static_boxes.is_empty() {
                                flat_boxes.extend_from_slice(&bucket.static_boxes);
                            }
                            for &(skin_key, mut skin_box) in &bucket.custom_skulls {
                                let idx = if let Some((lk, li)) = last_skin
                                    && lk == skin_key
                                {
                                    li
                                } else {
                                    let i = *pack_skin_map.entry(skin_key).or_insert_with(|| {
                                        let slot = pack_skin_keys.len() as u32;
                                        pack_skin_keys.push(skin_key);
                                        slot
                                    });
                                    last_skin = Some((skin_key, i));
                                    i
                                };
                                skin_box.set_tex_layer(entity_box_layers::encode_remote_skin(
                                    idx, false,
                                ));
                                flat_boxes.push(skin_box);
                            }
                        }
                        static NEXT_RETAINED_BOX_VER: std::sync::atomic::AtomicU64 =
                            std::sync::atomic::AtomicU64::new(1);
                        let ver = NEXT_RETAINED_BOX_VER
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let pack = valkyria_render::RetainedEntityBoxPack {
                            version: ver,
                            boxes: Arc::new(flat_boxes),
                            glint_count: 0,
                            skin_keys: Arc::new(pack_skin_keys),
                        };
                        snap_ref.retained_boxes_vis_key = box_vis_key;
                        snap_ref.retained_boxes_pack = Some(pack.clone());
                        *ret_box_slot = Some(pack);
                    }
                }
            }
            if let Some(ret_slot) = gb.retained_lit_entities.as_deref_mut() {
                // Chunk-bucketed 64m distance + 3-state frustum culling for End Portals:
                // collapses 100+ HashSet probes & AABB tests into ~2 chunk checks per steady frame!
                snap_ref.vis_ep_full_buckets.clear();
                snap_ref.vis_end_portals_scratch.clear();
                let mut ep_vis_hash: u64 = 0xcbf2_9ce4_8422_2325;
                let mut ep_count: usize = 0;
                if !self.end_portals.is_empty() {
                    end_portals_handled_retained = true;
                    let ep_sig = (self.end_portals.len(), self.end_portals_version);
                    if snap_ref.end_portal_buckets_sig != ep_sig {
                        snap_ref.end_portal_buckets.clear();
                        let mut by_chunk: valkyria_world::FastHashMap<ChunkPos, Vec<BlockPos>> =
                            valkyria_world::FastHashMap::default();
                        for &pos in &self.end_portals {
                            by_chunk
                                .entry(ChunkPos::new(pos.x.div_euclid(16), pos.z.div_euclid(16)))
                                .or_default()
                                .push(pos);
                        }
                        for (_, mut portals) in by_chunk {
                            portals.sort_unstable_by_key(|p| (p.y, p.z, p.x));
                            let mut bmin = [f32::INFINITY; 3];
                            let mut bmax = [f32::NEG_INFINITY; 3];
                            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
                            for &pos in &portals {
                                let x = pos.x as f32;
                                let y = pos.y as f32;
                                let z = pos.z as f32;
                                bmin[0] = bmin[0].min(x);
                                bmin[1] = bmin[1].min(y);
                                bmin[2] = bmin[2].min(z);
                                bmax[0] = bmax[0].max(x + 1.0);
                                bmax[1] = bmax[1].max(y + 1.0);
                                bmax[2] = bmax[2].max(z + 1.0);
                                let packed = ((pos.x as i64 as u64) & 0x3FF_FFFF)
                                    | (((pos.z as i64 as u64) & 0x3FF_FFFF) << 26)
                                    | (((pos.y as i64 as u64) & 0xFFF) << 52);
                                h ^= packed.wrapping_add(1);
                                h = h.wrapping_mul(0x0000_0100_0000_01b3);
                            }
                            snap_ref.end_portal_buckets.push(CachedEndPortalBucket {
                                bmin,
                                bmax,
                                packed_hash: h,
                                portals,
                            });
                        }
                        snap_ref.end_portal_buckets_sig = ep_sig;
                    }
                    for (epb_idx, epb) in snap_ref.end_portal_buckets.iter().enumerate() {
                        let dx = (epb.bmin[0] - active_cam_pos[0])
                            .max(0.0)
                            .max(active_cam_pos[0] - epb.bmax[0]);
                        let dy = (epb.bmin[1] - active_cam_pos[1])
                            .max(0.0)
                            .max(active_cam_pos[1] - epb.bmax[1]);
                        let dz = (epb.bmin[2] - active_cam_pos[2])
                            .max(0.0)
                            .max(active_cam_pos[2] - epb.bmax[2]);
                        let min_d2 = dx * dx + dy * dy + dz * dz;
                        if min_d2 > 4_096.0 {
                            continue;
                        }
                        let cls = view_frustum.map_or(1, |f| f.classify_aabb(epb.bmin, epb.bmax));
                        if min_d2 > 16.0 && cls < 0 {
                            continue;
                        }
                        let mx = (active_cam_pos[0] - epb.bmin[0])
                            .abs()
                            .max((epb.bmax[0] - active_cam_pos[0]).abs());
                        let my = (active_cam_pos[1] - epb.bmin[1])
                            .abs()
                            .max((epb.bmax[1] - active_cam_pos[1]).abs());
                        let mz = (active_cam_pos[2] - epb.bmin[2])
                            .abs()
                            .max((epb.bmax[2] - active_cam_pos[2]).abs());
                        let max_d2 = mx * mx + my * my + mz * mz;
                        if max_d2 <= 4_096.0 && (cls > 0 || max_d2 <= 16.0) {
                            snap_ref.vis_ep_full_buckets.push(epb_idx);
                            ep_count += epb.portals.len();
                            ep_vis_hash ^= epb
                                .packed_hash
                                .wrapping_add((epb_idx as u64).wrapping_mul(0x9e37_79b9));
                            ep_vis_hash = ep_vis_hash.wrapping_mul(0x0000_0100_0000_01b3);
                        } else {
                            for &pos in &epb.portals {
                                if !is_end_portal_visible(pos, active_cam_pos, view_frustum) {
                                    continue;
                                }
                                snap_ref.vis_end_portals_scratch.push(pos);
                                ep_count += 1;
                                let packed = ((pos.x as i64 as u64) & 0x3FF_FFFF)
                                    | (((pos.z as i64 as u64) & 0x3FF_FFFF) << 26)
                                    | (((pos.y as i64 as u64) & 0xFFF) << 52);
                                ep_vis_hash ^= packed.wrapping_add(1);
                                ep_vis_hash = ep_vis_hash.wrapping_mul(0x0000_0100_0000_01b3);
                            }
                        }
                    }
                }
                let visible = &snap_ref.vis_bucket_scratch;
                if visible.is_empty() && ep_count == 0 {
                    *ret_slot = None;
                } else {
                    let ep_time_secs = if self.elapsed_secs > 0.0 {
                        self.elapsed_secs
                    } else {
                        (time_ticks as f64) / 20.0
                    };
                    let portals = snap_ref.vis_ep_full_buckets.iter()
                        .flat_map(|&i| snap_ref.end_portal_buckets[i].portals.iter())
                        .chain(&snap_ref.vis_end_portals_scratch)
                        .copied();
                    // External shader packs can depend on the original gl_VertexID.
                    let share_corners = !self.shaders_active && ep_count > 1;
                    // A static mob overlay or item frame can live in the
                    // same prefix. Keep the legacy merge for external packs.
                    let steady = if self.shaders_active { None } else { steady_lit.take() };
                    let lit = RetainedTiles::for_view(
                        &mut snap_ref.lit, &snap_ref.buckets, visible, steady.as_ref(),
                        ep_count, ep_vis_hash, share_corners, portals,
                    );
                    *ret_slot = Some(lit.snapshot(
                        sway_step, active_cam_pos, (ep_time_secs * 60.0).floor() as i64,
                    ));
                }
            }
            dynamic_te_only = Some(dyn_list);
        }

        let mut te_mesh_cache = self.caches.static_te_meshes.borrow_mut();
        let te_iter_all = dynamic_te_only.is_none();
        let dyn_slice: &[BlockPos] = dynamic_te_only.as_deref().unwrap_or(&[]);
        let mut te_all_iter = if te_iter_all {
            Some(self.tile_entities.iter())
        } else {
            None
        };
        let mut dyn_idx = 0usize;
        while let Some((pos, te)) = if let Some(ref mut it) = te_all_iter {
            it.next().map(|(&p, t)| (p, t))
        } else {
            let mut found = None;
            while dyn_idx < dyn_slice.len() {
                let p = dyn_slice[dyn_idx];
                dyn_idx += 1;
                if let Some(t) = self.tile_entities.get(p) {
                    found = Some((p, t));
                    break;
                }
            }
            found
        } {
            let block_origin = [pos.x as f32, pos.y as f32, pos.z as f32];
            // Exact vanilla 1.8.9 `TileEntity.getMaxRenderDistanceSquared()`:
            // Beacon = 256^2 (65536), all other TESRs = 64^2 (4096) + live frustum culling!
            let tdx = block_origin[0] + 0.5 - active_cam_pos[0];
            let tdy = block_origin[1] + 0.5 - active_cam_pos[1];
            let tdz = block_origin[2] + 0.5 - active_cam_pos[2];
            let te_dist_sq = tdx * tdx + tdy * tdy + tdz * tdz;
            let is_beacon = matches!(te, TileEntityData::Beacon { .. });
            let max_te_dist_sq = if is_beacon { 65_536.0_f32 } else { 4_096.0_f32 };
            if te_dist_sq > max_te_dist_sq {
                continue;
            }
            if let Some(frustum) = view_frustum
                && te_dist_sq > 16.0
            {
                let (bmin, bmax) = if is_beacon {
                    (
                        [block_origin[0] - 0.5, block_origin[1] - 0.5, block_origin[2] - 0.5],
                        [block_origin[0] + 1.5, 256.0, block_origin[2] + 1.5],
                    )
                } else {
                    // Pad +1.25 on +X/+Z to safely cover double chests and hanging banners.
                    (
                        [block_origin[0] - 0.75, block_origin[1] - 0.75, block_origin[2] - 0.75],
                        [block_origin[0] + 2.25, block_origin[1] + 2.25, block_origin[2] + 2.25],
                    )
                };
                if !frustum.intersects_aabb(bmin, bmax) {
                    continue;
                }
            }
            let cpos = ChunkPos::new(pos.x >> 4, pos.z >> 4);
            if cpos != te_chunk_pos {
                te_chunk_pos = cpos;
                te_chunk_ref = world.chunks.get(&cpos);
            }
            let (block_state, (bl, sl)) = tile_world_input(world, te_chunk_ref, pos);
            let block_id = blocks::block_id(block_state);
            let meta = blocks::meta(block_state);
            match te {
                TileEntityData::Chest { .. } | TileEntityData::EnderChest { .. } => {
                    let Some(chest) = Chest::resolve(
                        &self.tile_entities, pos, te, meta, is_xmas, partial_ticks,
                    ) else {
                        continue;
                    };
                    let crack = find_crack(pos).max(chest.other.and_then(&find_crack));
                    let double = chest.other.is_some();
                    if !double && crack.is_none() && let Some(gb) = gpu_boxes.as_deref_mut() {
                        let emit = |dst: &mut Vec<GpuEntityBoxInstance>| {
                            append_single_chest_box_instances(
                                block_origin, chest.facing, chest.lid, bl, sl, chest.layer, dst,
                            );
                        };
                        if chest.lid == 0.0 {
                            te_mesh_cache.entry(pos).or_default().append_boxes(
                                chest.box_key(bl, sl), gb.opaque, emit,
                            );
                        } else {
                            emit(gb.opaque);
                        }
                    } else if chest.lid == 0.0 {
                        let (verts, indices) = te_mesh_cache.entry(pos).or_default().primary(
                            chest.mesh_key(),
                            |verts, indices| {
                                build_chest_mesh_eased(block_origin, chest.facing, 0.0, double, verts, indices);
                            },
                        );
                        CachedLayer::new(chest.texture, bl, sl)
                            .destroy_stage(crack)
                            .append(entity_batches, recycled_bufs, verts, indices);
                    } else {
                        let mut verts = Vec::new();
                        let mut indices = Vec::new();
                        build_chest_mesh_eased(
                            block_origin, chest.facing, chest.lid, double, &mut verts, &mut indices,
                        );
                        if !verts.is_empty() {
                            entity_batches.push(
                                LitEntityBatch::opaque(chest.texture, verts, indices, bl, sl)
                                    .with_destroy_stage(crack),
                            );
                        }
                    }
                    if chest.lid == 0.0 && te_mesh_cache.len() > 2048 {
                        te_mesh_cache.clear();
                    }
                }
                TileEntityData::Sign { lines } => {
                    // Block `63` = standing sign (16 rotations), Block `68` = wall sign (facing `2..=5`)
                    let (is_standing, rot_deg) = sign_pose(block_id, meta);
                    let sign_crack = find_crack(pos);
                    let use_gpu_board = sign_crack.is_none() && gpu_boxes.is_some();
                    // O(1) revision signature from `TileEntityStore::revision(pos)` (skips byte-hashing
                    // all 4 sign strings every frame while still tracking live `§k` obfuscation ticks).
                    let te_rev = self.tile_entities.revision(pos);
                    let has_obf = lines.iter().any(|l| l.contains("§k"));
                    let obf_salt = if has_obf {
                        u64::from(valkyria_models::sign_obfuscation_tick())
                    } else {
                        0
                    };
                    let sig = (
                        (3u64 << 56) ^ te_rev,
                        (is_standing as u64)
                            | ((use_gpu_board as u64) << 1)
                            | ((rot_deg.to_bits() as u64) << 8)
                            | (obf_salt << 40),
                    );
                    {
                        let entry = te_mesh_cache.entry(pos).or_default();
                        if use_gpu_board
                            && let Some(gb) = gpu_boxes.as_deref_mut()
                        {
                            let g_sig = (
                                12u64,
                                (is_standing as u64)
                                    | ((bl as u64) << 4)
                                    | ((sl as u64) << 8)
                                    | ((rot_deg.to_bits() as u64) << 16),
                            );
                            entry.append_boxes(g_sig, gb.opaque, |out| {
                                append_sign_box_instances(
                                    block_origin, is_standing, rot_deg, bl, sl, entity_box_layers::SIGN, out,
                                );
                            });
                        }
                        if entry.signature != sig {
                            entry.primary_verts.clear();
                            entry.primary_indices.clear();
                            entry.secondary_verts.clear();
                            entry.secondary_indices.clear();
                            if !use_gpu_board {
                                build_sign_mesh(
                                    block_origin,
                                    is_standing,
                                    rot_deg,
                                    &mut entry.primary_verts,
                                    &mut entry.primary_indices,
                                );
                            }
                            if lines.iter().any(|l| !l.is_empty()) {
                                build_sign_text_mesh(
                                    block_origin,
                                    is_standing,
                                    rot_deg,
                                    lines,
                                    &mut entry.secondary_verts,
                                    &mut entry.secondary_indices,
                                );
                            }
                            entry.signature = sig;
                        }
                        if !use_gpu_board {
                            CachedLayer::new(EntityBatchTexture::Mob(MobTextureKey::Sign), bl, sl)
                                .destroy_stage(sign_crack)
                                .append(
                                    entity_batches,
                                    recycled_bufs,
                                    &entry.primary_verts,
                                    &entry.primary_indices,
                                );
                        }
                        // Vanilla `TileEntitySignRenderer.java:108`: `GlStateManager.depthMask(false)`
                        // prevents z-fighting between sign text and the wood board.
                        CachedLayer::new(EntityBatchTexture::Extra(ExtraEntityTexture::SignFont), bl, sl)
                            .translucent(true)
                            .append(
                                entity_batches,
                                recycled_bufs,
                                &entry.secondary_verts,
                                &entry.secondary_indices,
                            );
                        if te_mesh_cache.len() > 2048 {
                            te_mesh_cache.clear();
                        }
                    }
                }
                TileEntityData::Skull {
                    skull_type,
                    rotation,
                    owner_id,
                    owner_textures_b64,
                    ..
                } => {
                    let block_meta = if block_id == 144 { meta & 0x07 } else { 1 };
                    let sig = (
                        4u64,
                        ((block_meta as u64) << 16)
                            | ((*rotation as u64) << 8)
                            | (*skull_type as u64),
                    );
                    let tex = self.resolve_skull_te_texture_cached(
                        *skull_type,
                        owner_id.as_deref(),
                        owner_textures_b64.as_deref(),
                    );
                    let skull_crack = find_crack(pos);
                    if skull_crack.is_none()
                        && let Some(gb) = gpu_boxes.as_deref_mut()
                        && let Some(layer) = Self::skull_batch_tex_to_box_layer(
                            tex,
                            gb.skin_keys,
                            Some(&mut *skin_key_to_slot),
                        )
                    {
                        let emit = |out: &mut Vec<GpuEntityBoxInstance>| {
                            append_skull_tile_entity_box_instances(
                                block_origin, block_meta, *rotation, *skull_type, bl, sl, layer, out,
                            );
                        };
                        if (layer & entity_box_layers::SKIN_KEY_FLAG) == 0 {
                            let key = (
                                13,
                                (u64::from(block_meta) << 40)
                                    | (u64::from(*rotation) << 32)
                                    | (u64::from(*skull_type) << 24)
                                    | (u64::from(layer) << 8)
                                    | (u64::from(bl) << 4)
                                    | u64::from(sl),
                            );
                            te_mesh_cache.entry(pos).or_default().append_boxes(key, gb.opaque, emit);
                        } else {
                            // A custom skin layer indexes this frame's texture table.
                            emit(gb.opaque);
                            continue;
                        }
                    } else {
                        let (verts, indices) = te_mesh_cache.entry(pos).or_default().primary(
                            sig,
                            |verts, indices| {
                                build_skull_tile_entity_mesh(
                                    block_origin, block_meta, *rotation, *skull_type, verts, indices,
                                );
                            },
                        );
                        CachedLayer::new(tex, bl, sl)
                            .destroy_stage(skull_crack)
                            .append(entity_batches, recycled_bufs, verts, indices);
                    }
                    if te_mesh_cache.len() > 2048 {
                        te_mesh_cache.clear();
                    }
                }
                TileEntityData::Banner {
                    base_color,
                    patterns,
                } => {
                    // Block `176` = standing banner, Block `177` = wall banner
                    let is_wall = block_id == 177;
                    let rgb = sheep_dye_rgb(15u8.saturating_sub(*base_color & 0x0F));
                    let (mut bv, mut bi) = recycled_bufs.take_mesh(72, 108);
                    build_banner_tile_entity_mesh(block_origin, is_wall, meta, rgb, time_ticks, &mut bv, &mut bi);
                    if !bv.is_empty() {
                        let tex = if !self.uploaded_banner_keys.is_empty() {
                            let bh = banner_spec_hash(*base_color, patterns);
                            if self.uploaded_banner_keys.contains(&bh) {
                                EntityBatchTexture::CachedBanner(bh)
                            } else {
                                EntityBatchTexture::Extra(ExtraEntityTexture::DynamicBanner)
                            }
                        } else {
                            EntityBatchTexture::Extra(ExtraEntityTexture::DynamicBanner)
                        };
                        CachedLayer::new(tex, bl, sl)
                            .destroy_stage(find_crack(pos))
                            .append(entity_batches, recycled_bufs, &bv, &bi);
                    }
                    recycled_bufs.recycle_mesh(bv, bi);
                }
                TileEntityData::Beacon {
                    active: true,
                    beam_color,
                    ..
                } => {
                    let stored_segs = self.tile_entities.beacon_beam_segments(pos);
                    let mut model_segs = Vec::new();
                    if stored_segs.is_empty() {
                        model_segs.push(ModelBeaconSegment::new(
                            0.0,
                            (256.0 - block_origin[1]).max(1.0),
                            *beam_color,
                        ));
                    } else {
                        let mut y_off = 0.0f32;
                        for (idx, seg) in stored_segs.iter().enumerate() {
                            // Topmost segment extends to sky (+256 like TileEntityBeaconRenderer.java:25)
                            let h = if idx + 1 == stored_segs.len() {
                                (256.0 - block_origin[1] - y_off).max(seg.height as f32)
                            } else {
                                seg.height as f32
                            };
                            model_segs.push(ModelBeaconSegment::new(y_off, h, seg.color));
                            y_off += seg.height as f32;
                        }
                    }
                    let beam_scale = self
                        .beacon_beam_scale
                        .get(&pos)
                        .map(|&(prev, cur)| (prev + (cur - prev) * partial_ticks).clamp(0.0, 1.0))
                        .unwrap_or(1.0);
                    let (mut core_v, mut core_i) = recycled_bufs.take_mesh(64, 96);
                    let (mut aura_v, mut aura_i) = recycled_bufs.take_mesh(64, 96);
                    build_beacon_beam_mesh_scaled(
                        block_origin,
                        &model_segs,
                        time_ticks,
                        beam_scale,
                        &mut core_v,
                        &mut core_i,
                        &mut aura_v,
                        &mut aura_i,
                    );
                    // Exact vanilla `TileEntityBeaconRenderer.java:22, 32-36, 74-76`:
                    // opaque no-blend core + translucent 0.125 aura, BOTH fullbright, unshaded, no-fog!
                    if !core_v.is_empty() {
                        entity_batches.push(
                            LitEntityBatch::opaque(
                                EntityBatchTexture::Extra(ExtraEntityTexture::BeaconBeam),
                                core_v,
                                core_i,
                                15,
                                15,
                            )
                            .with_fullbright(true)
                            .with_unshaded(true)
                            .with_no_fog(true),
                        );
                    } else {
                        recycled_bufs.recycle_mesh(core_v, core_i);
                    }
                    if !aura_v.is_empty() {
                        entity_batches.push(
                            LitEntityBatch::translucent(
                                EntityBatchTexture::Extra(ExtraEntityTexture::BeaconBeam),
                                aura_v,
                                aura_i,
                                15,
                                15,
                                true,
                            )
                            .with_unshaded(true)
                            .with_no_fog(true),
                        );
                    } else {
                        recycled_bufs.recycle_mesh(aura_v, aura_i);
                    }
                }
                TileEntityData::EnchantingTable { .. } => {
                    let (spread, rot, page_flip) = te
                        .interpolated_book_state(partial_ticks)
                        .unwrap_or((0.0, 0.0, time_ticks * 0.01));
                    let (mut bv, mut bi) = recycled_bufs.take_mesh(144, 216);
                    build_enchanting_book_mesh_ex(
                        block_origin,
                        time_ticks,
                        spread,
                        rot,
                        page_flip,
                        &mut bv,
                        &mut bi,
                    );
                    if !bv.is_empty() {
                        CachedLayer::new(EntityBatchTexture::Extra(ExtraEntityTexture::EnchantingBook), bl, sl)
                            .append(entity_batches, recycled_bufs, &bv, &bi);
                    }
                    recycled_bufs.recycle_mesh(bv, bi);
                }
                TileEntityData::MobSpawner { entity_id, .. } => {
                    let mob_type = valkyria_core::entities::mob_id(entity_id)
                        .unwrap_or(valkyria_core::entities::MOB_ID_ZOMBIE);
                    let interp_spin = te.interpolated_spawner_spin(partial_ticks).unwrap_or(0.0) as f32;
                    let (mut mv, mut mi) = recycled_bufs.take_mesh(144, 216);
                    let tex_key = build_spawner_mini_mob_mesh(
                        block_origin, mob_type, interp_spin, time_ticks, &mut mv, &mut mi,
                    );
                    if !mv.is_empty() {
                        let batch_tex = match mob_type {
                            57 => EntityBatchTexture::Extra(ExtraEntityTexture::PigZombie),
                            59 => EntityBatchTexture::Extra(ExtraEntityTexture::CaveSpider),
                            62 => EntityBatchTexture::Extra(ExtraEntityTexture::MagmaCube),
                            67 => EntityBatchTexture::Extra(ExtraEntityTexture::Endermite),
                            96 => EntityBatchTexture::Extra(ExtraEntityTexture::Mooshroom),
                            _ => EntityBatchTexture::Mob(tex_key),
                        };
                        CachedLayer::new(batch_tex, bl, sl)
                            .append(entity_batches, recycled_bufs, &mv, &mi);
                    }
                    recycled_bufs.recycle_mesh(mv, mi);
                }
                _ => {}
            }
        }

        drop(te_mesh_cache);

        // 4. Moving Piston animations (`TileEntityPistonRenderer` / `Block 36` from `ClientWorld::moving_pistons`)
        for mp in world.moving_pistons.values() {
            let pface = PistonFace::from_index(mp.facing).unwrap_or(PistonFace::Up);
            let interp_progress =
                (mp.prev_progress + (mp.progress - mp.prev_progress) * partial_ticks).clamp(0.0, 1.0);
            let mut pv = Vec::new();
            let mut pi = Vec::new();
            let dest_pos = [mp.pos.x as f32, mp.pos.y as f32, mp.pos.z as f32];
            if mp.is_head {
                let stored_bid = blocks::block_id(mp.stored_state);
                let sticky = if mp.extending {
                    (blocks::meta(mp.stored_state) & 8) != 0
                } else {
                    stored_bid == 29 || (stored_bid == 34 && (blocks::meta(mp.stored_state) & 8) != 0)
                };
                let top_name = if sticky {
                    "piston_top_sticky"
                } else {
                    "piston_top_normal"
                };
                let t_top = self.block_atlas.get(top_name);
                let t_unsticky = self.block_atlas.get("piston_top_normal");
                let t_side = self.block_atlas.get("piston_side");
                let face_uvs = HeldBlockFaceUvs::top_bottom_side(
                    [t_top.u0, t_top.v0, t_top.u1, t_top.v1],
                    [t_unsticky.u0, t_unsticky.v0, t_unsticky.u1, t_unsticky.v1],
                    [t_side.u0, t_side.v0, t_side.u1, t_side.v1],
                );
                build_moving_piston_mesh(
                    dest_pos,
                    pface,
                    interp_progress,
                    mp.extending,
                    MovingPistonPart::PistonHead { sticky },
                    &face_uvs,
                    &mut pv,
                    &mut pi,
                );
                // When retracting back into a Block 36 base cell (`TileEntityPistonRenderer.java:54-70`),
                // render the recessed 12px extended piston body (`piston_inner` cavity open) instead
                // of a closed 16px cube so the retracting head + arm slide smoothly into the cavity!
                if !mp.extending
                    && blocks::block_id(world.get_block(mp.pos.x, mp.pos.y, mp.pos.z)) == 36
                {
                    let t_inner = self.block_atlas.get("piston_inner");
                    let t_bot = self.block_atlas.get("piston_bottom");
                    let base_uvs = HeldBlockFaceUvs::top_bottom_side(
                        [t_inner.u0, t_inner.v0, t_inner.u1, t_inner.v1],
                        [t_bot.u0, t_bot.v0, t_bot.u1, t_bot.v1],
                        [t_side.u0, t_side.v0, t_side.u1, t_side.v1],
                    );
                    build_moving_piston_mesh(
                        dest_pos,
                        pface,
                        1.0,
                        false,
                        MovingPistonPart::ExtendedBase,
                        &base_uvs,
                        &mut pv,
                        &mut pi,
                    );
                }
            } else if mp.stored_state != 0 {
                // Smoothly sliding pushed/pulled block (`MovingPistonPart::PushedBlock`)!
                let (block_uvs, _, _) = self.all_six_block_face_uvs(mp.stored_state);
                build_moving_piston_mesh(
                    dest_pos,
                    pface,
                    interp_progress,
                    mp.extending,
                    MovingPistonPart::PushedBlock,
                    &block_uvs,
                    &mut pv,
                    &mut pi,
                );
            }
            if !pv.is_empty() {
                let (bl, sl) =
                    world.get_light_from_neighbors(mp.pos.x, mp.pos.y.clamp(0, 255), mp.pos.z);
                entity_batches.push(LitEntityBatch::opaque(
                    EntityBatchTexture::Extra(ExtraEntityTexture::BlockAtlas),
                    pv,
                    pi,
                    bl,
                    sl,
                ));
            }
        }

        // 5. End Portals (opaque EndPortalSky layer 0 + additive fullbright EndPortal parallax layers 1..=15)
        // Cold fallback path when OptiFine/Iris shaders are active or `retained_lit_entities` is None.
        if !end_portals_handled_retained && !self.end_portals.is_empty() {
            let time_secs = if self.elapsed_secs > 0.0 {
                self.elapsed_secs
            } else {
                (time_ticks as f64) / 20.0
            };
            append_fallback_end_portals(
                &self.end_portals,
                active_cam_pos,
                view_frustum,
                time_secs,
                entity_batches,
                recycled_bufs,
            );
        }

        tiles.switch(false,base,entity_batches,gpu_boxes.as_deref_mut(),extruded_buckets);
        // 6. Hanging Leash Ropes (`RenderLiving.renderLeash`)
        if !self.leashed_entities.is_empty() {
            let mut rv = Vec::new();
            let mut ri = Vec::new();
            let sp = super::model_space::local(self.self_interpolated_render_pos(partial_ticks),base);
            for (&mob_id, &holder_id) in &self.leashed_entities {
                let Some(mob) = self.entities.get(mob_id) else {
                    continue;
                };
                let mp = super::model_space::local(mob.interpolated_pos(partial_ticks),base);
                let start = [mp[0], mp[1] + mob.height * 0.65, mp[2]];
                let end = if holder_id == self.self_entity_id {
                    [sp[0], sp[1] + 1.1, sp[2]]
                } else if let Some(h) = self.entities.get(holder_id) {
                    let hp = super::model_space::local(h.interpolated_pos(partial_ticks),base);
                    let y_off = if matches!(h.kind, EntityKind::Object(77)) {
                        // Exact vanilla `RenderLiving.java:61-69`: `EntityLeashKnot` spawns at `y + 0.5`,
                        // so the rope attaches at `posY + 0.20625`.
                        0.20625
                    } else {
                        0.5
                    };
                    [hp[0], hp[1] + y_off, hp[2]]
                } else {
                    continue;
                };
                build_leash_rope_mesh(start, end, &mut rv, &mut ri);
            }
            if !rv.is_empty() {
                // Sample solid white texel center (`wool_colored_white`) so vertex-colored leash
                // segments render smoothly without BlockAtlas tile-0 transparency holes!
                let wt = self.block_atlas.get("wool_colored_white");
                let solid_uv = [0.5 * (wt.u0 + wt.u1), 0.5 * (wt.v0 + wt.v1)];
                for v in &mut rv {
                    v.uv = solid_uv;
                }
                let (bl, sl) = light_sampler.sample_local(sp,1.,false,base);
                entity_batches.push(LitEntityBatch::opaque(
                    EntityBatchTexture::Extra(ExtraEntityTexture::BlockAtlas),
                    rv,
                    ri,
                    bl,
                    sl,
                ));
            }
        }

        // 7. Active 3-tick `EntityPickupFX` (`CollectItem` / `ItemTake` 40) flying item & XP orb arcs!
        for fx in &self.pickup_fx {
            let collector_pos = if fx.collector_eid == self.self_entity_id {
                self.self_interpolated_render_pos(partial_ticks)
            } else if let Some(ce) = self.entities.get(fx.collector_eid) {
                ce.interpolated_pos(partial_ticks)
            } else {
                fx.fallback_target
            };
            let p = fx.render_position(collector_pos, partial_ticks,base);
            let (bl, sl) = light_sampler.sample_local(p,0.25,false,base);
            match &fx.visual {
                PickupFxVisual::Item {
                    stack,
                    age_ticks,
                    hover_start,
                } => {
                    self.append_dropped_item_lit(
                        p,
                        Some(stack),
                        None,
                        *age_ticks + f32::from(fx.age),
                        partial_ticks,
                        *hover_start,
                        None,
                        bl,
                        sl,
                        None,
                        gpu_boxes.as_deref_mut(),
                        dropped_uv_fast,
                        dropped_uv_map,
                        dropped_flat_fast,
                        dropped_flat_gpu_cache,
                        has_gpu_boxes.then_some(&mut *extruded_buckets),
                        recycled_bufs,
                        entity_batches,
                    );
                }
                PickupFxVisual::XpOrb {
                    xp_value,
                    age_ticks,
                } => {
                    let mut xv = Vec::new();
                    let mut xi = Vec::new();
                    build_xp_orb_mesh(
                        p,
                        cam_right,
                        cam_up,
                        *xp_value,
                        *age_ticks + f32::from(fx.age) + partial_ticks,
                        &mut xv,
                        &mut xi,
                    );
                    if !xv.is_empty() {
                        // Exact vanilla `EntityXPOrb.java:47-59`: `+120` (+7 nibble) block-light boost
                        // clamped to 15, real world sky light `sl`, unshaded vibrant billboard.
                        let (xp_bl, xp_sl) = xp_orb_render_light(bl, sl);
                        entity_batches.push(
                            LitEntityBatch::translucent(
                                EntityBatchTexture::Extra(ExtraEntityTexture::ExperienceOrb),
                                xv,
                                xi,
                                xp_bl,
                                xp_sl,
                                false,
                            )
                            .with_unshaded(true),
                        );
                    }
                }
            }
        }

        // 8. Active 30-tick `MobAppearance` (particle ID `41` / Elder Guardian curse)
        if let Some(age) = self.mob_appearance_age
            && self.spawned
        {
            let sp = super::model_space::relative(self.self_interpolated_render_pos(partial_ticks),base);
            append_mob_appearance_overlay(
                age,
                partial_ticks,
                time_ticks,
                sp,
                self_yaw_deg,
                self_pitch_deg,
                entity_batches,
            );
        }
    }
}
