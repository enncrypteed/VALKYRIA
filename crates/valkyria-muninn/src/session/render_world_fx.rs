//! First-person pass, maps, CPU/GPU particles, textured sky & shadows, nametags, hitboxes, world border, and lightmap.

mod particles;
mod nametags;
mod contact;
pub(super) use contact::ContactPatch;
mod tag_air;
pub(super) mod tag_overlap;
pub(super) use tag_air::TagAirGrid;

use crate::item_icons::resolve_item_visual_uv;
use valkyria_assets::flipbook::calculate_celestial_angle;
use valkyria_chat::DisplaySlot;
use valkyria_core::{BlockPos, ChunkPos, Face};
use valkyria_entities::EntityKind;
use valkyria_mesher::smooth_light::SmoothLightSource;
use valkyria_models::EntityVertex;
use valkyria_models::first_person::{FirstPersonState, build_first_person_arm_with_options};
use valkyria_models::held_item_3d::{
    BuiltInTileEntity, FirstPersonHeldItemState, HeldItemTextureKind, build_first_person_held_item,
    build_first_person_banner_mesh, build_held_chest_mesh, build_first_person_skull_mesh,
    builtin_tile_entity_for_item, first_person_held_item_transform, item_uses_item_atlas,
};
use valkyria_models::mobs::sheep_dye_rgb;
use valkyria_models::world_effects::emit_entity_shadow_quads_full_cube;
use valkyria_nbt::is_sword;
use valkyria_particles::{
    ParticleVertex, SkyColors, compute_sky_189_interpolated, compute_sky_189_with_view_and_temp,
};
use valkyria_particles::sky::{
    FogDimension, FogInput, FogMedium, calc_sunrise_sunset_colors, compute_fog_params,
    get_cloud_colour, get_sun_brightness,
};
use valkyria_particles::sky_mesh::{
    BiomePrecipitation, WEATHER_RADIUS_FANCY, WEATHER_RADIUS_FAST, biome_precipitation,
    biome_precipitation_at_height, build_end_skybox_mesh, build_fancy_clouds_mesh,
    build_fast_clouds_mesh_colored, build_moon_mesh_with_alpha, build_sky_upper_dome_mesh,
    build_sky_void_hemisphere_mesh, build_sun_mesh_with_alpha, build_sunset_fan_mesh,
    build_weather_mesh_vanilla, celestial_alpha_for_rain, fancy_cloud_grid_coords,
    weather_light_rgb,
};
use valkyria_physics::projectiles_and_items::{CONTINUOUS_USE_DURATION, is_food_item};
use valkyria_render::{ExtraEntityTexture, LightmapDimension, LightmapParams, LineVertex};
use valkyria_render::client_extras::{
    EntityHitboxInput, build_entity_hitbox_lines, build_world_border_mesh,
};
use valkyria_ui::{ScaledResolution, ScreenDrawBatches, ScreenTexture};
use valkyria_world::{ClientWorld, blocks};
use valkyria_world::block_shapes::selection_bounds_for_block;
use std::sync::Arc;
use super::GameSession;

use super::caches::*;
use super::render_items::*;

/// Exact vanilla 1.8.9 `WorldProvider.generateLightBrightnessTable()` Overworld curve:
/// `f = 1.0 - light / 15.0; (1.0 - f) / (3.0 * f + 1.0)`.
#[inline]
pub fn light_brightness_table_189(light_level: u8) -> f32 {
    let f = 1.0 - (light_level.min(15) as f32) / 15.0;
    (1.0 - f) / (3.0 * f + 1.0)
}

/// Exact vanilla 1.8.9 `EntityRenderer.updateRenderer` (`EntityRenderer.java:289-299`)
/// smooth boss/Wither sky darkening step (`+0.05/tick` when Wither present, `-0.0125/tick` otherwise).
#[inline]
pub fn step_boss_darken_sky(current: f32, has_wither: bool) -> f32 {
    if has_wither {
        (current + 0.05).min(1.0)
    } else {
        (current - 0.0125).max(0.0)
    }
}

pub(super) fn arm_yaw_delta(from: f32, to: f32) -> f32 {
    let d = to - from;
    if d.abs() <= 180. { d } else { (d + 180.).rem_euclid(360.) - 180. }
}

/// Exact vanilla 1.8.9 `EntityPlayerSP.updateEntityActionState` (`EntityPlayerSP.java:483-486`)
/// first-person arm pitch/yaw lag damping step: `current + (target - current) * 0.5`.
#[inline]
pub fn step_render_arm_angle(current: f32, target: f32) -> f32 {
    current + (target - current) * 0.5
}

/// Exact vanilla 1.8.9 `Block.getParticleIcon` / JSON `"particle"` overrides where breaking/sprinting
/// debris uses an untinted base texture instead of the top face (Grass/Mycelium/Podzol/Farmland ->
/// untinted `"dirt"`, Chests/Signs/Banners -> `"planks_oak"`, Ender Chest -> `"obsidian"`, Skull -> `"soul_sand"`).
#[inline]
pub fn block_particle_texture_override(block_id: u16, meta: u8) -> Option<&'static str> {
    match block_id {
        2 | 60 | 110 => Some("dirt"),
        3 if (meta & 0x03) == 2 => Some("dirt"), // Podzol
        54 | 63 | 68 | 146 | 176 | 177 => Some("planks_oak"),
        130 => Some("obsidian"),
        144 => Some("soul_sand"),
        _ => None,
    }
}

/// Exact vanilla 1.8.9 `Block.isFullCube()` predicate for `Render.renderShadowBlock`
/// (`Render.java:178`): only full 1×1×1 solid cubes receive entity drop shadows (skipping slabs,
/// stairs, fences, walls, snow layers, carpets, chests, enchantment tables, etc.).
#[inline]
pub fn is_full_cube_for_shadow(block_id: u16, solid_collision: bool) -> bool {
    if !solid_collision || block_id == 0 {
        return false;
    }
    !matches!(
        block_id,
        // Liquids, beds, webs, pistons, slabs, stairs, chests, signs, doors, ladders, plates, snow, cactus, fences, cake
        8..=11
            | 26
            | 30
            | 34
            | 36
            | 44
            | 53
            | 54
            | 60
            | 63
            | 64
            | 65
            | 67
            | 68
            | 70
            | 71
            | 72
            | 78
            | 81
            | 85
            | 92
            | 93
            | 94
            | 96
            | 101
            | 102
            | 106
            | 107
            | 108
            | 109
            | 111
            | 113
            | 114
            | 116
            | 117
            | 118
            | 119
            | 120
            | 122
            | 126
            | 127
            | 128
            | 130
            | 134
            | 135
            | 136
            | 139
            | 140
            | 144
            | 145
            | 146
            | 147
            | 148
            | 149
            | 150
            | 151
            | 154
            | 156
            | 160
            | 163
            | 164
            | 167
            | 171
            | 176
            | 177
            | 178
            | 180
            | 182
            | 183..=197
    )
}


/// Returns `true` for high-priority gameplay particles (explosions, crits, block/item cracks,
/// Elder Guardian mob appearance) that remain visible even when `particle_setting == 2` (Minimal).
#[inline]
pub(super) fn is_critical_particle_id(particle_id: i32) -> bool {
    matches!(particle_id, 0 | 1 | 2 | 9 | 10 | 36 | 37 | 38 | 41)
}


/// Convert renderer camera `(yaw_rad, pitch_rad)` into exact Minecraft 1.8.9 `(yaw_deg, pitch_deg)`.
#[inline]
pub fn camera_to_mc_yaw_pitch(yaw_rad: f32, pitch_rad: f32) -> (f32, f32) {
    let yaw_deg = (yaw_rad - std::f32::consts::FRAC_PI_2).to_degrees();
    let pitch_deg = (-pitch_rad).to_degrees();
    (yaw_deg, pitch_deg)
}


impl GameSession {
    /// Vanilla 1.8.9 `Entity.getBrightness(partialTicks)` light brightness (`0.05..=1.0`) at eye.
    pub fn player_eye_light_brightness(&self, world: &ClientWorld, eye_pos: [f64; 3]) -> f32 {
        let block_x = eye_pos[0].floor() as i32;
        let block_y = eye_pos[1].floor().clamp(0.0, 255.0) as i32;
        let block_z = eye_pos[2].floor() as i32;
        let (bl, sl) = world.get_light_from_neighbors(block_x, block_y, block_z);
        let level = bl.max(sl).min(15) as f32;
        let f1 = 1.0 - (level / 15.0);
        ((1.0 - f1) / (f1 * 3.0 + 1.0)).clamp(0.05, 1.0)
    }

    /// Vanilla 1.8.9 `ItemRenderer.renderOverlays` suffocating-in-block UV check (`ItemRenderer.java:312-330`).
    /// Iterates all 8 head-box corners so the LAST visually opaque block wins (matching `var2 = var12`)
    /// and skips non-rendered blocks (`renderType == -1`, e.g. Barrier `166`).
    pub fn first_person_suffocate_uv(&self, world: &ClientWorld, eye_pos: [f64; 3]) -> Option<[f32; 4]> {
        if self.gamemode == 3 || self.physics.no_clip {
            return None;
        }
        let mut chosen_state: Option<u16> = None;
        for i in 0..8 {
            let ox = ((i & 1) as f64 - 0.5) * (self.physics.width as f64) * 0.8;
            let oy = (((i >> 1) & 1) as f64 - 0.5) * 0.1;
            let oz = (((i >> 2) & 1) as f64 - 0.5) * (self.physics.width as f64) * 0.8;
            let block_x = (eye_pos[0] + ox).floor() as i32;
            let block_y = (eye_pos[1] + oy).floor() as i32;
            let block_z = (eye_pos[2] + oz).floor() as i32;
            let st = world.get_block(block_x, block_y, block_z);
            let block_id = blocks::block_id(st);
            if block_id != 0 && !matches!(block_id, 8..=11 | 18 | 20 | 95 | 161 | 166) {
                let props = valkyria_world::block_props(st);
                if props.opaque && props.solid_collision {
                    chosen_state = Some(st);
                }
            }
        }
        chosen_state.map(|st| self.block_tile_uv_and_tint(st, Face::North).0)
    }

    pub(super) fn perspective_residual(&self) -> f64 {
        self.extras.perspective_changed_at.map_or(0., |start| {
            (1. - (self.elapsed_secs - start) / 0.12).clamp(0., 1.).powi(3)
        })
    }

    // Preserve vanilla equip ticks and the swap threshold. Soften only the
    // endpoints of the visual travel, including maps and the empty hand.
    pub(super) fn hand_height(&self, partial_ticks: f32) -> f32 {
        let t = partial_ticks.clamp(0., 1.);
        let h = self.prev_equip_progress + (self.equip_progress - self.prev_equip_progress) * t;
        if self.extras.reduce_motion { return h; }
        let smooth = h * h * (3. - 2. * h);
        let settle = if self.camera_fx.third_person_mode == 0 { self.perspective_residual() as f32 } else { 0. };
        (h + 0.25 * (smooth - h)) * (1. - 0.055 * settle)
    }

    /// Pass 5 view-space Held Filled Map (`358`) batches: parchment frame (`MapBackground`) + 128x128 live canvas (`FilledMap`).
    pub fn build_first_person_map_batches(
        &self,
        partial_ticks: f32,
        self_pitch_deg: f32,
    ) -> Vec<(ExtraEntityTexture, Vec<EntityVertex>, Vec<u32>)> {
        if !self.spawned {
            return Vec::new();
        }
        let Some(held) = self.first_person_rendered_item() else {
            return Vec::new();
        };
        if held.item_id != 358 {
            return Vec::new();
        }
        let swing = self.first_person_swing(partial_ticks);
        let equip = self.hand_height(partial_ticks);
        let mut all_verts = Vec::with_capacity(8);
        let mut all_indices = Vec::with_capacity(12);
        let parts = valkyria_models::map_and_banner::build_first_person_map_mesh_parts(
            self_pitch_deg,
            swing,
            equip,
            [0.0, 0.0, 1.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
            &mut all_verts,
            &mut all_indices,
        );
        let mut out = Vec::with_capacity(4);
        // Vanilla `ItemRenderer.renderPlayerArms` (`ItemRenderer.java:123`):
        // hide holding arms when locally invisible, while keeping the map parchment + canvas visible!
        if !self.is_self_invisible() {
            let mut arm_v = Vec::new();
            let mut arm_i = Vec::new();
            valkyria_models::map_and_banner::build_first_person_map_arms_with_sleeves(
                self_pitch_deg,
                swing,
                equip,
                self.self_slim_arms,
                self.self_skin_parts,
                self.inventory.held_item().is_some(),
                &mut arm_v,
                &mut arm_i,
            );
            if !arm_i.is_empty() {
                let arm_tex = if self.self_has_custom_skin {
                    ExtraEntityTexture::CustomPlayerSkin
                } else if self.self_slim_arms {
                    ExtraEntityTexture::Alex
                } else {
                    ExtraEntityTexture::CustomPlayerSkin
                };
                out.push((arm_tex, arm_v, arm_i));
            }
        }
        let p_idx = all_indices
            .get(parts.parchment_index_range)
            .unwrap_or(&[])
            .to_vec();
        if !p_idx.is_empty() {
            out.push((ExtraEntityTexture::MapBackground, all_verts.clone(), p_idx));
        }
        let c_idx = all_indices
            .get(parts.canvas_index_range)
            .unwrap_or(&[])
            .to_vec();
        if !c_idx.is_empty() {
            out.push((ExtraEntityTexture::FilledMap, all_verts, c_idx));
        }
        let held_map_id = i32::from(held.damage);
        if let Some(ms) = self.client_maps.get(&held_map_id)
            && !ms.decorations.is_empty()
        {
            let mut dv = Vec::new();
            let mut di = Vec::new();
            let xform = valkyria_models::map_and_banner::first_person_map_transform(
                self_pitch_deg,
                swing,
                equip,
            );
            valkyria_models::map_and_banner::build_map_decorations_mesh(
                xform,
                &ms.decorations,
                false,
                &mut dv,
                &mut di,
            );
            if !di.is_empty() {
                out.push((ExtraEntityTexture::MapIcons, dv, di));
            }
        }
        out
    }

    /// Borrows the cached 16×16 CPU lightmap table, updating it ONLY when `LightmapParams` change
    /// (typically 20 TPS torch flicker) instead of recomputing 256 `powf`s 3–4 times per frame.
    #[inline]
    pub(super) fn with_cached_lightmap_cpu<R>(
        &self,
        f: impl FnOnce(&valkyria_render::glint_and_fb_capture::LightmapTexture189, [u32; 8]) -> R,
    ) -> R {
        let params = self.current_lightmap_params();
        let key = params.cache_key();
        let mut cache = self.caches.lightmap_cpu.borrow_mut();
        if cache.key != Some(key) {
            cache.table.update(&params);
            cache.key = Some(key);
        }
        f(&cache.table, key)
    }

    pub fn build_debug_hitbox_lines(
        &self,
        partial_ticks: f32,
        include_self: bool,
        self_yaw_deg: f32,
        self_pitch_deg: f32,
    ) -> Vec<LineVertex> {
        if !self.ui_toggles.show_entity_hitboxes {
            return Vec::new();
        }
        let mut out = Vec::new();
        // Exact vanilla `RenderGlobal.renderEntities` (`RenderGlobal.java:668`) +
        // `RenderManager.doRenderEntity` (`RenderManager.java:328`):
        // render local player's F3+B hitbox in F5/sleeping unless invisible.
        if include_self && self.spawned && self.gamemode != 3 && !self.is_self_invisible() {
            let sp = self.self_interpolated_render_pos(partial_ticks);
            let half_w = f64::from(self.physics.width) * 0.5;
            let eye_height = if self.sleeping {
                0.2
            } else if self.physics.is_sneaking() {
                1.54
            } else {
                1.62
            };
            let hb = EntityHitboxInput {
                pos: sp,
                aabb: [
                    sp[0] - half_w,
                    sp[1],
                    sp[2] - half_w,
                    sp[0] + half_w,
                    sp[1] + f64::from(self.physics.height),
                    sp[2] + half_w,
                ],
                width: self.physics.width,
                eye_height,
                yaw_deg: self_yaw_deg,
                pitch_deg: self_pitch_deg,
                is_living: true,
            };
            for v in build_entity_hitbox_lines(&hb) {
                out.push(LineVertex {
                    pos: v.pos,
                    color: v.color,
                });
            }
        }
        for (_, ent) in self.entities.iter() {
            if ent.id == self.self_entity_id {
                continue;
            }
            // Exact vanilla `RenderManager.doRenderEntity` (`RenderManager.java:328`):
            // NEVER draw F3+B debug hitboxes for invisible entities or spectators!
            if ent.invisible || ent.is_spectator {
                continue;
            }
            let pos = ent.interpolated_pos(partial_ticks);
            // `EntityArmorStand` (`Object(78)`) extends `EntityLivingBase` so it draws the red eye-height box!
            let is_living = matches!(
                ent.kind,
                EntityKind::Player { .. } | EntityKind::Mob(_) | EntityKind::Object(78)
            );
            let bb = ent.bounding_box_at(pos);
            let hb = EntityHitboxInput {
                pos,
                aabb: [bb.min_x, bb.min_y, bb.min_z, bb.max_x, bb.max_y, bb.max_z],
                width: ent.width,
                eye_height: ent.eye_height(),
                yaw_deg: ent.interpolated_head_yaw(partial_ticks),
                pitch_deg: ent.interpolated_pitch(partial_ticks),
                is_living,
            };
            for v in build_entity_hitbox_lines(&hb) {
                out.push(LineVertex {
                    pos: v.pos,
                    color: v.color,
                });
            }
        }
        out
    }

    pub fn build_world_border_geometry(
        &self,
        cam_pos: [f64; 3],
        render_distance: u8,
    ) -> (Vec<ParticleVertex>, Vec<u32>) {
        let border = self.world_border.params;
        if border.radius >= 29_500_000.0 && border.world_size >= 29_500_000.0 {
            return (Vec::new(), Vec::new());
        }
        let mesh = build_world_border_mesh(
            &border,
            cam_pos,
            render_distance.max(2) as u32,
            (self.elapsed_secs * 1000.0) as u64,
        );
        if mesh.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let verts = mesh
            .vertices
            .into_iter()
            .map(|v| ParticleVertex {
                pos: v.pos,
                uv: v.uv,
                color: v.color,
            })
            .collect();
        (verts, mesh.indices)
    }

    /// Use the sprite's alpha boundary, including the edges of transparent holes.
    /// The cache is shared with dropped items and cleared on resource reload.
    fn append_first_person_sprite(
        &self,
        state: &FirstPersonHeldItemState,
        vertices: &mut Vec<EntityVertex>,
        indices: &mut Vec<u32>,
    ) -> HeldItemTextureKind {
        use valkyria_models::held_item_3d::CachedExtrudedSpriteMesh;

        let block = !item_uses_item_atlas(state.item_id);
        let (kind, atlas, uv, tint) = if block {
            (HeldItemTextureKind::BlockAtlas, &self.block_atlas, state.block_uvs.north,
             state.top_face_tint.unwrap_or(state.tint))
        } else {
            (HeldItemTextureKind::ItemAtlas, &self.item_atlas, state.item_uv, state.tint)
        };
        let transform = first_person_held_item_transform(state);
        let mut cache = self.caches.extruded_items.borrow_mut();
        let mut layer = |uv: [f32; 4], color: [f32; 3]| {
            let key = (block, uv.map(f32::to_bits), None);
            let id = cache.get_or_insert_id(key, || {
                CachedExtrudedSpriteMesh::build_from_rgba(
                    &atlas.rgba, atlas.width as usize, atlas.height as usize, uv, None,
                )
            });
            let color = [tint[0] * color[0], tint[1] * color[1], tint[2] * color[2], tint[3]];
            cache.cpu_meshes[id as usize].append_transformed(transform, color, color, vertices, indices);
        };
        // The entity pass writes depth with Less. Draw the cutout overlay first:
        // its opaque pixels win equal-depth ties without inflating the bottle.
        if let Some(overlay) = state.overlay_uv {
            layer(overlay, state.overlay_tint_rgb);
        }
        layer(uv, state.tint_rgb);
        kind
    }

    #[cfg(test)]
    pub fn build_first_person_pass(
        &self,
        partial_ticks: f32,
        self_yaw_deg: f32,
        self_pitch_deg: f32,
    ) -> (
        Vec<EntityVertex>,
        Vec<u32>,
        Option<HeldItemTextureKind>,
        Option<ExtraEntityTexture>,
        Vec<(ExtraEntityTexture, Vec<EntityVertex>, Vec<u32>)>,
    ) {
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        let mut extra_batches = Vec::new();
        let (tex, extra_tex) = self.build_first_person_pass_into(
            partial_ticks,
            self_yaw_deg,
            self_pitch_deg,
            &mut verts,
            &mut indices,
            &mut extra_batches,
        );
        (verts, indices, tex, extra_tex, extra_batches)
    }

    /// Reuse the frame's buffers for the first-person arm, held items and extra layers.
    pub fn build_first_person_pass_into(
        &self,
        partial_ticks: f32,
        self_yaw_deg: f32,
        self_pitch_deg: f32,
        out_verts: &mut Vec<EntityVertex>,
        out_indices: &mut Vec<u32>,
        out_extra_batches: &mut Vec<(ExtraEntityTexture, Vec<EntityVertex>, Vec<u32>)>,
    ) -> (Option<HeldItemTextureKind>, Option<ExtraEntityTexture>) {
        out_verts.clear();
        out_indices.clear();
        out_extra_batches.clear();
        if !self.spawned {
            return (None, None);
        }
        let sway = self.first_person_hand_sway_matrix(self_yaw_deg, self_pitch_deg, partial_ticks);
        let sway_bits = sway.to_cols_array().map(f32::to_bits);
        let apply_sway = |verts: &mut [EntityVertex]| {
            if sway == glam::Mat4::IDENTITY {
                return;
            }
            let rot = glam::Mat3::from_mat4(sway);
            // All first-person generators emit independent textured faces.
            // Their four corners share a normal, including the cutout edges
            // of extruded sleeves and items.
            let (quads, tail) = verts.as_chunks_mut::<4>();
            for face in quads {
                let base_normal = face[0].normal;
                let normal = (rot * glam::Vec3::from(base_normal))
                    .normalize_or_zero()
                    .to_array();
                for v in face {
                    v.pos = sway.transform_point3(glam::Vec3::from(v.pos)).to_array();
                    v.normal = if v.normal == base_normal {
                        normal
                    } else {
                        (rot * glam::Vec3::from(v.normal))
                            .normalize_or_zero()
                            .to_array()
                    };
                }
            }
            for v in tail {
                v.pos = sway.transform_point3(glam::Vec3::from(v.pos)).to_array();
                v.normal = (rot * glam::Vec3::from(v.normal))
                    .normalize_or_zero()
                    .to_array();
            }
        };
        let draw_cached =
            |cache: &mut CachedFirstPersonMesh, out: &mut Vec<EntityVertex>, ix: &mut Vec<u32>| {
                ix.extend_from_slice(&cache.indices);
                let same = cache.sway_bits == sway_bits;
                if same && !cache.final_verts.is_empty() {
                    out.extend_from_slice(&cache.final_verts);
                    return;
                }
                out.extend_from_slice(&cache.base_verts);
                apply_sway(out);
                // During a continuous turn the final transform changes every
                // frame. Save it when the same view is requested twice.
                cache.sway_bits = sway_bits;
                cache.final_verts.clear();
                if same {
                    cache.final_verts.extend_from_slice(out);
                }
            };
        let store_pose = |cache: &mut CachedFirstPersonMesh,
                          key: FirstPersonBaseKey,
                          moving: bool,
                          texture,
                          extra,
                          out: &mut Vec<EntityVertex>,
                          ix: &[u32]| {
            // A one-frame animated pose is cheaper to emit directly than
            // to duplicate in both caches. A paused pose still becomes hot.
            if moving && cache.pending_pose != Some(key) {
                cache.pending_pose = Some(key);
                apply_sway(out);
                return;
            }
            cache.pending_pose = None;
            cache.base_key = Some(key);
            cache.tex_kind = Some(texture);
            cache.extra_tex = extra;
            cache.base_verts.clear();
            cache.base_verts.extend_from_slice(out);
            cache.indices.clear();
            cache.indices.extend_from_slice(ix);
            apply_sway(out);
            cache.sway_bits = sway_bits;
            cache.final_verts.clear();
            cache.final_verts.extend_from_slice(out);
        };
        let held = self.first_person_rendered_item();
        let held_id = held.map(|s| s.item_id).unwrap_or(-1);
        let held_dmg = held.map(|s| s.damage).unwrap_or(0);

        // Filled Map (`358`): dual-batch parchment + live 128×128 canvas (with hand sway lag!)
        if held_id == 358 {
            let mut map_batches =
                self.build_first_person_map_batches(partial_ticks, self_pitch_deg);
            for (_, v, _) in &mut map_batches {
                apply_sway(v);
            }
            out_extra_batches.extend(map_batches);
            return (None, None);
        }

        let swing = self.first_person_swing(partial_ticks);
        let equip = self.hand_height(partial_ticks);

        // Bare first-person arm (`held_id <= 0`): hidden when locally invisible (`ItemRenderer.java:301`)!
        if held_id <= 0 {
            if self.is_self_invisible() {
                return (None, None);
            }
            let sleeve_vis = (self.self_skin_parts & 0x08) != 0;
            let base_key: FirstPersonBaseKey = (
                -1,
                0,
                swing.to_bits(),
                equip.to_bits(),
                false,
                0,
                false,
                self.self_slim_arms,
                sleeve_vis,
                self.self_has_custom_skin,
            );
            {
                let mut cache = self.caches.first_person_mesh.borrow_mut();
                if cache.base_key == Some(base_key) {
                    draw_cached(&mut cache, out_verts, out_indices);
                    return (cache.tex_kind, cache.extra_tex);
                }
            }
            let fp_state = FirstPersonState {
                swing_progress: swing,
                equip_progress: equip,
                is_blocking_sword: false,
                held_block_or_item: false,
            };
            build_first_person_arm_with_options(
                &fp_state,
                self.self_slim_arms,
                sleeve_vis,
                out_verts,
                out_indices,
            );
            if sleeve_vis && let Some(pixels) = self.extras.local_mask.as_ref() {
                valkyria_models::cosmetics::extrude_mask(out_verts,out_indices,24,pixels,self.extras.skin_depth);
            }
            let extra_tex = if self.self_has_custom_skin {
                Some(ExtraEntityTexture::CustomPlayerSkin)
            } else if self.self_slim_arms {
                Some(ExtraEntityTexture::Alex)
            } else {
                None
            };
            {
                let mut cache = self.caches.first_person_mesh.borrow_mut();
                let moving = swing != 0.0 || self.equip_progress != self.prev_equip_progress;
                store_pose(&mut cache, base_key, moving, HeldItemTextureKind::SteveArm,
                    extra_tex, out_verts, out_indices);
            }
            return (Some(HeldItemTextureKind::SteveArm), extra_tex);
        }

        // ItemRenderer uses the player's countdown but asks itemToRender for
        // its action. A lowering stack can still be visible after a slot change.
        let remaining = self.usable_items.remaining_ticks().max(0);
        let using = remaining > 0;
        let consumable = is_food_item(held_id) || matches!(held_id, 335 | 373);
        let eat_ticks = if using && consumable {
            remaining as f32 - partial_ticks + 1.0
        } else {
            0.0
        };
        let sword = is_sword(held_id);
        let is_blocking_sword = using && sword;
        let drawing = using && held_id == 261;
        // RenderItem uses the integer count for the texture, while ItemRenderer
        // interpolates it in single precision for the bow's pose.
        let bow_ticks = CONTINUOUS_USE_DURATION - remaining;
        let draw_ticks = CONTINUOUS_USE_DURATION as f32 - (remaining as f32 - partial_ticks + 1.0);
        let bow_pull_progress = if drawing {
            (draw_ticks / 20.0).clamp(f32::EPSILON, 1.0)
        } else {
            0.0
        };
        let classic = &self.visuals.classic;
        // Keep the same grip when starting and ending use. Only the matching
        // action may swing while using an item (the lowering stack can differ).
        let classic_pose = match held_id {
            261 => classic.bow,
            346 | 398 => classic.rod,
            _ if sword => classic.block,
            _ if consumable => classic.eat,
            _ => classic.other_items && valkyria_models::held_item_3d::is_flat_item(held_id)
                && builtin_tile_entity_for_item(held_id).is_none(),
        };
        // The old renderer samples equip height linearly, before applying
        // its action rotations. Keep the optional 1.8 easing out of this path.
        let equip = if classic_pose {
            self.prev_equip_progress + (self.equip_progress - self.prev_equip_progress) * partial_ticks
        } else {
            equip
        };
        let swing = if using && !(classic_pose && (is_blocking_sword || eat_ticks > 0.0 || drawing)) {
            0.0
        } else {
            swing
        };
        // Pure render effect. Never generate a click, a mining effect or an
        // attack packet for a bite. Actual attacks retain the original swing.
        let auto_eat = eat_ticks > 0.0 && swing == 0.0 && self.automatic_eating_swing(held_id, held_dmg);
        let mut state = FirstPersonHeldItemState {
            classic_pose,
            auto_eat,
            item_id: held_id,
            swing_progress: swing,
            equip_progress: equip,
            is_blocking_sword,
            eat_ticks_remaining: eat_ticks,
            bow_pull_progress,
            age_in_ticks: if drawing { draw_ticks } else { 0.0 },
            ..FirstPersonHeldItemState::default()
        };

        // Built-in 3D TileEntity items (`54` Chest, `146` Trapped Chest, `130` Ender Chest, `397` Skull, `425` Banner)
        if let Some(te_kind) = builtin_tile_entity_for_item(held_id) {
            // Use block-like first-person transform (not flat sprite transform) for 3D chests/skulls/banners.
            let mut te_state = state;
            te_state.item_id = 1;
            let transform = sway * first_person_held_item_transform(&te_state);
            let mut verts = Vec::with_capacity(72);
            let mut indices = Vec::with_capacity(108);
            match te_kind {
                BuiltInTileEntity::Chest => {
                    build_held_chest_mesh(transform, &mut verts, &mut indices);
                    out_extra_batches.push((ExtraEntityTexture::ChestNormal, verts, indices));
                    return (None, None);
                }
                BuiltInTileEntity::TrappedChest => {
                    build_held_chest_mesh(transform, &mut verts, &mut indices);
                    out_extra_batches.push((ExtraEntityTexture::TrappedChest, verts, indices));
                    return (None, None);
                }
                BuiltInTileEntity::EnderChest => {
                    build_held_chest_mesh(transform, &mut verts, &mut indices);
                    out_extra_batches.push((ExtraEntityTexture::ChestEnder, verts, indices));
                    return (None, None);
                }
                BuiltInTileEntity::Skull => {
                    let skull_type = (held_dmg.max(0) as u8).min(4);
                    build_first_person_skull_mesh(transform, skull_type, &mut verts, &mut indices);
                    let extra_tex = match skull_type {
                        0 => ExtraEntityTexture::SkullSkeleton,
                        1 => ExtraEntityTexture::SkullWitherSkeleton,
                        2 => ExtraEntityTexture::SkullZombie,
                        3 => ExtraEntityTexture::SkullPlayer,
                        4 => ExtraEntityTexture::SkullCreeper,
                        _ => ExtraEntityTexture::SkullSkeleton,
                    };
                    out_extra_batches.push((extra_tex, verts, indices));
                    return (None, None);
                }
                BuiltInTileEntity::Banner => {
                    let (base_color, patterns) = held
                        .map(banner_item_base_and_patterns)
                        .unwrap_or(((held_dmg & 0x0F) as u8, Vec::new()));
                    let hash = banner_spec_hash(base_color, &patterns);
                    // When `DynamicBanner` already holds the composed base+pattern texture, use white
                    // vertex color to avoid double-tinting; otherwise tint directly with the base dye RGB.
                    let color = if self.last_uploaded_banner_hash == Some(hash) {
                        [1.0, 1.0, 1.0, 1.0]
                    } else {
                        let rgb = sheep_dye_rgb(15u8.saturating_sub(base_color & 0x0F));
                        [rgb[0], rgb[1], rgb[2], 1.0]
                    };
                    build_first_person_banner_mesh(transform, color, &mut verts, &mut indices);
                    out_extra_batches.push((ExtraEntityTexture::DynamicBanner, verts, indices));
                    return (None, None);
                }
            }
        }

        // 2-level first-person held block / extruded 2D item cache: eliminates 264-528 vertex
        // prism re-extrusion (`~4.5 µs`) on every steady/rotating frame (Compass, Sword, Rod, etc.).
        let has_nbt_tint = held.is_some_and(|st| {
            st.nbt.is_some() && (self.item_atlas.rules.has_items() || matches!(held_id, 298..=301 | 373 | 176 | 177 | 425 | 402))
        });
        let rod_cast = held_id == 346 && self.has_active_fishing_bobber(self.self_entity_id);
        let cache_key = (bow_pull_progress == 0.0 && !has_nbt_tint).then_some((
            held_id,
            held_dmg,
            swing.to_bits(),
            equip.to_bits(),
            is_blocking_sword,
            eat_ticks.to_bits(),
            rod_cast,
            classic_pose,
            auto_eat,
            false,
        ));
        if let Some(base_key) = cache_key {
            let mut cache = self.caches.first_person_mesh.borrow_mut();
            if cache.base_key == Some(base_key) {
                draw_cached(&mut cache, out_verts, out_indices);
                return (cache.tex_kind, None);
            }
        }

        if (1..=255).contains(&held_id) && !item_uses_item_atlas(held_id) {
            let block_state = ((held_id as u16) << 4) | ((held_dmg as u16) & 0x0F);
            let (uvs, tint_top, tint_side) = self.item_block_face_uvs(block_state);
            state.block_uvs = uvs;
            if held_id == 2 {
                let overlay = self.block_atlas.get("grass_side_overlay");
                state.overlay_uv = Some([overlay.u0, overlay.v0, overlay.u1, overlay.v1]);
            }
            state.tint = tint_side;
            state.top_face_tint = Some(tint_top);
        } else if held_id > 0 {
            if let Some(st) = held {
                let (_, uv, color, overlay_uv, overlay_color) =
                    resolve_item_visual_uv(st, &self.block_atlas, &self.item_atlas, None);
                if drawing && bow_ticks > 0 {
                    let bow_name = if bow_ticks >= 18 {
                        "bow_pulling_2"
                    } else if bow_ticks > 13 {
                        "bow_pulling_1"
                    } else {
                        "bow_pulling_0"
                    };
                    let tile = self.item_atlas.get(bow_name);
                    state.item_uv = [tile.u0, tile.v0, tile.u1, tile.v1];
                } else if rod_cast {
                    let tile = self.item_atlas.get("fishing_rod_cast");
                    state.item_uv = [tile.u0, tile.v0, tile.u1, tile.v1];
                } else {
                    state.item_uv = uv;
                }
                state.tint_rgb = [color[0], color[1], color[2]];
                state.overlay_uv = overlay_uv;
                state.overlay_tint_rgb = [overlay_color[0], overlay_color[1], overlay_color[2]];
            }
        }
        let tex_kind = if valkyria_models::held_item_3d::is_flat_item(state.item_id) {
            self.append_first_person_sprite(&state, out_verts, out_indices)
        } else {
            build_first_person_held_item(&state, out_verts, out_indices)
        };
        if let Some(base_key) = cache_key {
            let mut cache = self.caches.first_person_mesh.borrow_mut();
            let moving = swing != 0.0 || eat_ticks != 0.0
                || self.equip_progress != self.prev_equip_progress;
            store_pose(&mut cache, base_key, moving, tex_kind, None, out_verts, out_indices);
        } else {
            apply_sway(out_verts);
        }
        (Some(tex_kind), None)
    }

    /// Builds live vanilla 1.8.9 `LightmapParams` for the dynamic 16×16 GPU lightmap texture.
    pub fn current_lightmap_params(&self) -> LightmapParams {
        let partial_ticks = (self.tick_accum / 0.05).clamp(0.0, 1.0) as f32;
        let sky = self.current_sky(partial_ticks);
        let rain = self.visual_rain(partial_ticks);
        let thunder = self.visual_thunder(partial_ticks);
        let sun_brightness = if self.dimension == 0 {
            get_sun_brightness(sky.celestial_angle, rain, thunder).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let nv_ticks = self
            .potions
            .get(16)
            .map(|e| e.duration_ticks)
            .unwrap_or(0);
        let night_vision_brightness =
            valkyria_render::glint_and_fb_capture::night_vision_brightness(nv_ticks, partial_ticks);
        let boss_darken_sky = self.interpolated_boss_darken_sky(partial_ticks);
        LightmapParams {
            dimension: LightmapDimension::from_dimension_id(self.dimension),
            sun_brightness,
            torch_flicker: self.torch_flicker.value(),
            lightning_flash: self.extras.weather.is_none() && self.last_lightning_bolt_ticks > 0,
            gamma_setting: self.gamma_setting.clamp(0.,1.),
            fullbright_strength: self.fullbright_strength,
            night_vision_brightness,
            boss_darken_sky,
        }
    }

    /// Returns interpolated smooth Wither/boss sky & fog darkening (`EntityRenderer.bossColorModifier`,
    /// `0.0..=1.0`).
    #[inline]
    pub fn interpolated_boss_darken_sky(&self, partial_ticks: f32) -> f32 {
        (self.prev_boss_darken_sky
            + (self.boss_darken_sky - self.prev_boss_darken_sky) * partial_ticks.clamp(0.0, 1.0))
        .clamp(0.0, 1.0)
    }

    /// Returns interpolated smooth underground cave fog brightness multiplier
    /// (`EntityRenderer.fogColor2..fogColor1`).
    #[inline]
    pub fn interpolated_cave_fog_multiplier(&self, partial_ticks: f32) -> f32 {
        (self.fog_color_2 + (self.fog_color_1 - self.fog_color_2) * partial_ticks.clamp(0.0, 1.0))
            .clamp(0.0, 1.0)
    }

    /// Computes exact vanilla `World.skylightSubtracted` (`0..=11`) from current Overworld sun brightness.
    #[inline]
    pub(super) fn current_skylight_subtracted(&self, partial_ticks: f32) -> u8 {
        if !self.has_sky {
            return 15;
        }
        let sun_b = get_sun_brightness(
            calculate_celestial_angle(self.visual_time(), partial_ticks),
            self.visual_rain(partial_ticks),
            self.visual_thunder(partial_ticks),
        );
        ((1.0 - sun_b).clamp(0.0, 1.0) * 11.0).round() as u8
    }

    /// Exact vanilla `World.getLightBrightness(pos)` (`lightBrightnessTable[max(bl, sl - skylightSub)]`).
    #[inline]
    pub(super) fn world_light_brightness_at(
        &self,
        world: &ClientWorld,
        block_x: i32,
        block_y: i32,
        block_z: i32,
        partial_ticks: f32,
    ) -> f32 {
        let (bl, sl) = world.get_light_from_neighbors(block_x, block_y.clamp(0, 255), block_z);
        let eff_sl = if self.has_sky {
            sl.saturating_sub(self.current_skylight_subtracted(partial_ticks))
        } else {
            0
        };
        let base_b = light_brightness_table_189(bl.max(eff_sl));
        if self.dimension == -1 {
            // Exact `WorldProviderHell.generateLightBrightnessTable()` (`ambient = 0.1F`)
            base_b * 0.9 + 0.1
        } else {
            base_b
        }
    }

    /// Returns `true` if `owner_eid` currently has an active fishing bobber (`EntityKind::Object(90)`).
    #[inline]
    pub(super) fn has_active_fishing_bobber(&self, owner_eid: i32) -> bool {
        if owner_eid == self.self_entity_id && self.local_fishing_bobber_id.is_some() {
            return true;
        }
        self.entities
            .iter()
            .any(|(_, e)| matches!(e.kind, EntityKind::Object(90)) && e.object_data == owner_eid)
    }

    /// Exact vanilla 1.8.9 `ItemRenderer.rotateWithPlayerRotations` (`ItemRenderer.java:86-91`)
    /// first-person hand sway lag rotation matrix.
    #[inline]
    pub fn first_person_hand_sway_matrix(
        &self,
        yaw_deg: f32,
        pitch_deg: f32,
        partial_ticks: f32,
    ) -> glam::Mat4 {
        if !self.render_arm_initialized {
            return glam::Mat4::IDENTITY;
        }
        let t = partial_ticks.clamp(0.0, 1.0);
        let interp_pitch = self.prev_render_arm_pitch
            + (self.render_arm_pitch - self.prev_render_arm_pitch) * t;
        let interp_yaw =
            self.prev_render_arm_yaw + (self.render_arm_yaw - self.prev_render_arm_yaw) * t;
        let rot_x = ((pitch_deg - interp_pitch) * 0.1).to_radians();
        let rot_y = (arm_yaw_delta(interp_yaw, yaw_deg) * 0.1).to_radians();
        glam::Mat4::from_rotation_x(rot_x) * glam::Mat4::from_rotation_y(rot_y)
    }

    pub fn current_sky(&self, partial_ticks: f32) -> SkyColors {
        let rain = self.visual_rain(partial_ticks);
        let thunder = self.visual_thunder(partial_ticks);
        let mut sky = compute_sky_189_interpolated(self.visual_time(), partial_ticks, rain);
        if self.dimension == -1 {
            // Vanilla `WorldProviderHell.getFogColor`: warm dark crimson Nether fog/sky
            sky.sky_rgb = [0.20, 0.03, 0.03];
            sky.fog_rgb = [0.20, 0.03, 0.03];
            sky.sun_brightness = 0.0;
        } else if self.dimension == 1 {
            // Exact vanilla `WorldProviderEnd.getFogColor`: `0xA080A0 * 0.15` blended with black End sky!
            sky.sky_rgb = [0.0, 0.0, 0.0];
            sky.fog_rgb = [
                (160.0 / 255.0) * 0.15,
                (128.0 / 255.0) * 0.15,
                (160.0 / 255.0) * 0.15,
            ];
            sky.sun_brightness = 0.0;
        } else {
            sky.sun_brightness = get_sun_brightness(sky.celestial_angle, rain, thunder);
            if self.extras.weather.is_none() && self.last_lightning_bolt_ticks > 0 {
                let f = ((self.last_lightning_bolt_ticks as f32 - partial_ticks).clamp(0.0, 1.0)) * 0.45;
                sky.sky_rgb[0] = sky.sky_rgb[0] * (1.0 - f) + 0.8 * f;
                sky.sky_rgb[1] = sky.sky_rgb[1] * (1.0 - f) + 0.8 * f;
                sky.sky_rgb[2] = sky.sky_rgb[2] * (1.0 - f) + 1.0 * f;
            }
        }
        sky
    }

    /// Exact vanilla 1.8.9 view-directional Overworld sky & fog (`World.getSkyColor` using live
    /// player biome temperature + `EntityRenderer.updateFogColor` directional sunrise/sunset glow,
    /// render-distance sky blend, rain & thunder darkening, and sub-tick smooth celestial motion).
    pub fn current_sky_for_view(
        &self,
        world: &ClientWorld,
        cam_pos: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        render_distance: u8,
        partial_ticks: f32,
    ) -> SkyColors {
        if self.dimension == -1 || self.dimension == 1 {
            return self.current_sky(partial_ticks);
        }
        let yaw_rad = yaw_deg.to_radians();
        let pitch_rad = pitch_deg.to_radians();
        let look_dir = [
            -yaw_rad.sin() * pitch_rad.cos(),
            -pitch_rad.sin(),
            yaw_rad.cos() * pitch_rad.cos(),
        ];
        let biome_id = world.get_biome_id(cam_pos[0].floor() as i32, cam_pos[2].floor() as i32);
        let biome_temp = valkyria_render::mesher::biome_climate_189(biome_id).temperature;
        let rain = self.visual_rain(partial_ticks);
        let thunder = self.visual_thunder(partial_ticks);
        let mut sky = compute_sky_189_with_view_and_temp(
            self.visual_time(),
            partial_ticks,
            rain,
            thunder,
            look_dir,
            render_distance,
            biome_temp,
        );
        if self.extras.weather.is_none() && self.last_lightning_bolt_ticks > 0 {
            let f =
                ((self.last_lightning_bolt_ticks as f32 - partial_ticks).clamp(0.0, 1.0)) * 0.45;
            sky.sky_rgb[0] = sky.sky_rgb[0] * (1.0 - f) + 0.8 * f;
            sky.sky_rgb[1] = sky.sky_rgb[1] * (1.0 - f) + 0.8 * f;
            sky.sky_rgb[2] = sky.sky_rgb[2] * (1.0 - f) + 1.0 * f;
            // Exact `EntityRenderer.updateFogColor` order (`World.getSkyColor` lightning flash
            // feeds directly into fog-to-sky blend BEFORE rain/thunder darkening!).
            let fog = compute_fog_params(&FogInput {
                dimension: FogDimension::Overworld,
                medium: FogMedium::Air,
                far_plane: (render_distance.max(2) as f32) * 16.0,
                render_distance_chunks: render_distance,
                celestial_angle: sky.celestial_angle,
                look_dir,
                sky_rgb: sky.sky_rgb,
                rain_strength: rain,
                thunder_strength: thunder,
                blindness_ticks: 0,
                water_breathing: false,
                respiration_level: 0,
                is_sky_pass: false,
            });
            sky.fog_rgb = fog.rgb;
        }
        sky
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub fn build_textured_sky_and_shadows(
        &self,
        world: &ClientWorld,
        cam_pos: [f32; 3],
        sky: &SkyColors,
        partial_ticks: f32,
        include_self: bool,
        entity_shadows: bool,
        render_distance: u8,
    ) -> valkyria_render::FrameExtras {
        let mut tmp = valkyria_render::FrameExtras::default();
        self.build_textured_sky_and_shadows_into(
            world,
            cam_pos,
            sky,
            partial_ticks,
            include_self,
            entity_shadows,
            render_distance,
            None,
            &mut tmp,
        );
        tmp
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_textured_sky_and_shadows_into(
        &self,
        world: &ClientWorld,
        cam_pos: [f32; 3],
        sky: &SkyColors,
        partial_ticks: f32,
        include_self: bool,
        entity_shadows: bool,
        render_distance: u8,
        _view_frustum: Option<&EntityCullFrustum>,
        frame_extras: &mut valkyria_render::FrameExtras,
    ) {
        frame_extras.sky_backdrop_verts.clear();
        frame_extras.sky_backdrop_indices.clear();
        frame_extras.sky_void_verts.clear();
        frame_extras.sky_void_indices.clear();
        frame_extras.starfield_verts.clear();
        frame_extras.starfield_indices.clear();
        frame_extras.gpu_starfield = None;
        frame_extras.sun_verts.clear();
        frame_extras.sun_indices.clear();
        frame_extras.moon_verts.clear();
        frame_extras.moon_indices.clear();
        frame_extras.cloud_verts.clear();
        frame_extras.cloud_indices.clear();
        frame_extras.cloud_mesh_version = 0;
        frame_extras.cloud_offset = [0.0; 3];
        frame_extras.cloud_tint_rgb = [1.0; 3];
        frame_extras.weather_verts.clear();
        frame_extras.weather_indices.clear();
        frame_extras.snow_verts.clear();
        frame_extras.snow_indices.clear();
        frame_extras.panorama = None;
        frame_extras.end_sky_verts.clear();
        frame_extras.end_sky_indices.clear();
        frame_extras.shadow_verts.clear();
        frame_extras.shadow_indices.clear();

        if self.dimension == 1 {
            build_end_skybox_mesh(cam_pos, &mut frame_extras.end_sky_verts, &mut frame_extras.end_sky_indices);
        } else if self.has_sky {
            let rain = self.visual_rain(partial_ticks);
            let thunder = self.visual_thunder(partial_ticks);
            let cel_alpha = celestial_alpha_for_rain(rain);
            let custom_sky = self.tuning.sky.enabled && self.tuning.sky.texture.is_some();
            if render_distance >= 4 && (!custom_sky || self.tuning.sky.celestial) {
                let horizon_y = if self.level_type.eq_ignore_ascii_case("flat") {
                    0.0_f32
                } else {
                    63.0_f32
                };
                let moon_phase = ((self.visual_time().max(0) / 24_000) % 8) as u8;
                // Route Stars, Sun, and Moon inside `render_distance >= 4` (`EntityRenderer.java:1058-1072`)!
                // Static GPU-resident 1,500-star constellation rotates in the vertex shader (`0` CPU verts!).
                if sky.star_brightness > 0.0 {
                    frame_extras.gpu_starfield = Some((sky.celestial_angle, sky.star_brightness));
                }
                let cam_bits = [
                    cam_pos[0].to_bits(),
                    cam_pos[1].to_bits(),
                    cam_pos[2].to_bits(),
                ];
                let has_sunset = !custom_sky && calc_sunrise_sunset_colors(sky.celestial_angle).is_some();
                let dome_key = CachedSkyDomeKey {
                    cam_pos: cam_bits,
                    sky_rgb: [
                        sky.sky_rgb[0].to_bits(),
                        sky.sky_rgb[1].to_bits(),
                        sky.sky_rgb[2].to_bits(),
                    ],
                    fog_rgb: [
                        sky.fog_rgb[0].to_bits(),
                        sky.fog_rgb[1].to_bits(),
                        sky.fog_rgb[2].to_bits(),
                    ],
                    horizon_y: horizon_y.to_bits(),
                    custom_sky,
                    sunset_cel_bits: has_sunset.then_some(sky.celestial_angle.to_bits()),
                };
                let cel_key = CachedSkyCelKey {
                    cam_pos: cam_bits,
                    celestial_angle: sky.celestial_angle.to_bits(),
                    cel_alpha: cel_alpha.to_bits(),
                    moon_phase,
                };
                let mut sky_cache_guard = self.caches.static_sky.borrow_mut();
                let sky_cache = &mut *sky_cache_guard;
                if sky_cache.dome_key != Some(dome_key) {
                    sky_cache.bg_verts.clear();
                    sky_cache.bg_idx.clear();
                    sky_cache.sky_void_verts.clear();
                    sky_cache.sky_void_idx.clear();
                    if !custom_sky {
                        sky_cache.bg_pv_scratch.clear();
                        build_sky_upper_dome_mesh(
                            cam_pos,
                            sky,
                            &mut sky_cache.bg_pv_scratch,
                            &mut sky_cache.bg_idx,
                        );
                        if has_sunset {
                            build_sunset_fan_mesh(
                                cam_pos,
                                sky.celestial_angle,
                                &mut sky_cache.bg_pv_scratch,
                                &mut sky_cache.bg_idx,
                            );
                        }
                        sky_cache.bg_verts.reserve(sky_cache.bg_pv_scratch.len());
                        for v in &sky_cache.bg_pv_scratch {
                            sky_cache.bg_verts.push(LineVertex {
                                pos: v.pos,
                                color: v.color,
                            });
                        }
                        build_sky_void_hemisphere_mesh(
                            cam_pos,
                            sky,
                            horizon_y,
                            &mut sky_cache.sky_void_verts,
                            &mut sky_cache.sky_void_idx,
                        );
                    }
                    sky_cache.dome_key = Some(dome_key);
                }
                if sky_cache.cel_key != Some(cel_key) {
                    sky_cache.sun_verts.clear();
                    sky_cache.sun_idx.clear();
                    sky_cache.moon_verts.clear();
                    sky_cache.moon_idx.clear();
                    build_sun_mesh_with_alpha(
                        cam_pos,
                        sky.celestial_angle,
                        cel_alpha,
                        &mut sky_cache.sun_verts,
                        &mut sky_cache.sun_idx,
                    );
                    build_moon_mesh_with_alpha(
                        cam_pos,
                        sky.celestial_angle,
                        moon_phase,
                        cel_alpha,
                        &mut sky_cache.moon_verts,
                        &mut sky_cache.moon_idx,
                    );
                    sky_cache.cel_key = Some(cel_key);
                }
                if !custom_sky {
                    frame_extras.sky_backdrop_verts.extend_from_slice(&sky_cache.bg_verts);
                    frame_extras.sky_backdrop_indices.extend_from_slice(&sky_cache.bg_idx);
                    frame_extras.sky_void_verts.extend_from_slice(&sky_cache.sky_void_verts);
                    frame_extras.sky_void_indices.extend_from_slice(&sky_cache.sky_void_idx);
                }
                frame_extras.sun_verts.extend_from_slice(&sky_cache.sun_verts);
                frame_extras.sun_indices.extend_from_slice(&sky_cache.sun_idx);
                frame_extras.moon_verts.extend_from_slice(&sky_cache.moon_verts);
                frame_extras.moon_indices.extend_from_slice(&sky_cache.moon_idx);
            }

            let panorama = &self.tuning.sky;
            if panorama.enabled && let Some(image) = &panorama.texture {
                frame_extras.panorama = Some(Arc::clone(image));
                frame_extras.sky_backdrop_verts.clear();
                frame_extras.sky_backdrop_indices.clear();
                frame_extras.sky_void_verts.clear();
                frame_extras.sky_void_indices.clear();
                if !panorama.celestial {
                    frame_extras.gpu_starfield = None;
                    frame_extras.sun_verts.clear();
                    frame_extras.sun_indices.clear();
                    frame_extras.moon_verts.clear();
                    frame_extras.moon_indices.clear();
                }
                build_end_skybox_mesh(cam_pos, &mut frame_extras.end_sky_verts, &mut frame_extras.end_sky_indices);
                let (sin,cos) = panorama.angle.sin_cos();
                for v in &mut frame_extras.end_sky_verts {
                    v.color = [cos,sin,panorama.brightness,2.];
                }
            }
            let world_ticks = self.tick_count as f32 + partial_ticks;
            if self.clouds_enabled && !(frame_extras.panorama.is_some() && panorama.hide_clouds) {
                let cloud_rgb = get_cloud_colour(sky.celestial_angle, rain, thunder);
                if self.fancy_clouds
                    && let Some((ref rgba, cw, ch)) = self.cloud_rgba
                {
                    let cloud_y = 128.33_f32;
                    let (wrapped_gx, wrapped_gz, base_x, base_z, off) = fancy_cloud_grid_coords(
                        cam_pos[0] as f64,
                        cam_pos[2] as f64,
                        world_ticks as f64,
                        cw,
                        ch,
                    );
                    let cache_key = (wrapped_gx, wrapped_gz, cloud_y.to_bits(), cw, ch);
                    let mut cache = self.caches.fancy_clouds.borrow_mut();
                    if cache.key != Some(cache_key) {
                        let (fv, fi) = build_fancy_clouds_mesh(
                            rgba,
                            cw,
                            ch,
                            base_x,
                            base_z,
                            0.0,
                            cloud_y,
                            [1.0, 1.0, 1.0],
                        );
                        cache.version = cache.version.wrapping_add(1).max(1);
                        cache.key = Some(cache_key);
                        frame_extras.cloud_verts.extend_from_slice(&fv);
                        frame_extras.cloud_indices.extend_from_slice(&fi);
                    }
                    frame_extras.cloud_mesh_version = cache.version;
                    frame_extras.cloud_offset = off;
                    frame_extras.cloud_tint_rgb = cloud_rgb;
                } else {
                    let (wrapped_gx, wrapped_gz, base_x, base_z, off) =
                        valkyria_particles::sky_mesh::fast_cloud_grid_coords(
                            cam_pos[0] as f64,
                            cam_pos[2] as f64,
                            world_ticks as f64,
                        );
                    // Sentinel `(cw=0, ch=0)` cleanly distinguishes Fast Clouds from Fancy Clouds!
                    let cache_key = (wrapped_gx, wrapped_gz, 0u32, 0u32, 0u32);
                    let mut cache = self.caches.fancy_clouds.borrow_mut();
                    if cache.key != Some(cache_key) {
                        build_fast_clouds_mesh_colored(
                            [base_x, cam_pos[1], base_z],
                            0.0,
                            [1.0, 1.0, 1.0],
                            &mut frame_extras.cloud_verts,
                            &mut frame_extras.cloud_indices,
                        );
                        cache.version = cache.version.wrapping_add(1).max(1);
                        cache.key = Some(cache_key);
                    }
                    frame_extras.cloud_mesh_version = cache.version;
                    frame_extras.cloud_offset = off;
                    frame_extras.cloud_tint_rgb = cloud_rgb;
                }
            }
            if rain > 0.01 {
                let weather_radius = if self.fancy_clouds {
                    WEATHER_RADIUS_FANCY
                } else {
                    WEATHER_RADIUS_FAST
                };
                // Cache precipitation heights per chunk as in vanilla Chunk.precipitationHeightMap.
                let last_top = std::cell::Cell::new((i32::MIN, i32::MIN, 0i32));
                let precip_top_y = |block_x: i32, block_z: i32| -> i32 {
                    let cached = last_top.get();
                    if cached.0 == block_x && cached.1 == block_z {
                        return cached.2;
                    }
                    let top_y = world.get_precipitation_height(block_x, block_z);
                    last_top.set((block_x, block_z, top_y));
                    top_y
                };
                build_weather_mesh_vanilla(
                    cam_pos,
                    rain,
                    world_ticks,
                    weather_radius,
                    |block_x, block_z| {
                        match self.extras.weather {
                            Some(1) => return BiomePrecipitation::Rain,
                            Some(2) => return BiomePrecipitation::Snow,
                            _ => {}
                        }
                        let biome_id = world.get_biome_id(block_x, block_z);
                        if matches!(biome_precipitation(biome_id), BiomePrecipitation::None) {
                            return BiomePrecipitation::None;
                        }
                        // Exact `EntityRenderer.renderRainSnow` (`EntityRenderer.java:1326, 1345-1346`):
                        // evaluate altitude temperature lapse at column `top_y`, NOT `cam_y_i`!
                        let top_y = precip_top_y(block_x, block_z);
                        biome_precipitation_at_height(biome_id, top_y)
                    },
                    precip_top_y,
                    |block_x, block_y, block_z, is_snow| {
                        let (bl, sl) = world.get_light_from_neighbors(block_x, block_y.clamp(0, 255), block_z);
                        weather_light_rgb(sl, bl, sky.sun_brightness, is_snow)
                    },
                    &mut frame_extras.weather_verts,
                    &mut frame_extras.weather_indices,
                    &mut frame_extras.snow_verts,
                    &mut frame_extras.snow_indices,
                );
            }
        }

        // Textured entity ground drop shadows (`textures/misc/shadow.png`, gated by `entity_shadows`,
        // skipped when OptiFine/Iris shaderpacks are active because shaders render real 3D shadow maps!)
        if entity_shadows && !self.shaders_active {
            // Compute shadow UVs in the same precise space as the player's
            // feet. Only whole-block sampling and quad corners need world X/Z.
            let base=frame_extras.entity_origin;
            let local_eye=[cam_pos[0]-base[0],cam_pos[1],cam_pos[2]-base[2]];
            let show_self =
                include_self && self.spawned && self.gamemode != 3 && !self.is_self_invisible();
            if !show_self && self.entities.is_empty() {
                return;
            }
            // Keep nearby contact shadows. In UMA mode fade out at eight blocks,
            // before doing the block/light lookups or emitting projected quads.
            let weak_gpu = valkyria_render::hardware::weak_gpu_mode_env();
            let shadow_scale = if weak_gpu { 0.25_f32 } else { 1.0 };
            let inverse_shadow_range_sq = 1.0 / (256.0 * shadow_scale);
            let moving_cutoff_sq = if weak_gpu { 100.0 } else { 324.0 };
            let skylight_sub = self.current_skylight_subtracted(partial_ticks);
            let self_p = if show_self {
                let sp = self.self_interpolated_render_pos(partial_ticks);
                super::model_space::local(sp,base)
            } else {
                [0.0; 3]
            };
            let geom_key = CachedEntityShadowsKey {
                origin: base.map(f32::to_bits),
                world_ptr: world as *const ClientWorld as usize,
                content_version: world.content_version,
                chunks_len: world.chunks.len(),
                has_sky: self.has_sky,
                skylight_sub,
                entities_pos_ver: self.entities.pos_version(),
                meta_ver: self.extended_entities.metadata_version(),
                self_entity_id: self.self_entity_id,
                show_self,
                self_pos: [self_p[0].to_bits(), self_p[1].to_bits(), self_p[2].to_bits()],
                cam_pos: [cam_pos[0].to_bits(), cam_pos[1].to_bits(), cam_pos[2].to_bits()],
            };
            let mut shadow_geom_guard = self.caches.entity_shadows.borrow_mut();
            if shadow_geom_guard.key.is_some_and(|k|k.origin!=geom_key.origin) {
                shadow_geom_guard.patches.clear();
            }
            let pt_bits = partial_ticks.to_bits();
            if shadow_geom_guard.key.as_ref() == Some(&geom_key)
                && (!shadow_geom_guard.any_moving || shadow_geom_guard.last_partial_ticks == pt_bits)
            {
                frame_extras.shadow_verts.extend_from_slice(&shadow_geom_guard.verts);
            } else {
            // Keep the original block lookup for moving casters and gaps in
            // the ground. Stationary, fully supported casters share its light generation.
            let mut chunk_cache: [(ChunkPos, Option<&valkyria_world::ChunkColumn>); 16] =
                [(ChunkPos::new(i32::MIN, i32::MIN), None); 16];
            let mut shadow_cache_guard = self.caches.shadow_blocks.borrow_mut();
            let shadow_world_key = (
                world as *const ClientWorld as usize,
                world.content_version,
                world.chunks.len(),
                self.has_sky,
                skylight_sub,
            );
            if shadow_cache_guard.last_key != shadow_world_key || shadow_cache_guard.gen_id == 0 {
                shadow_cache_guard.last_key = shadow_world_key;
                shadow_cache_guard.gen_id = shadow_cache_guard.gen_id.wrapping_add(1);
                if shadow_cache_guard.gen_id == 0 {
                    shadow_cache_guard.gen_id = 1;
                    shadow_geom_guard.patches.clear();
                    shadow_cache_guard.entries.fill(([i32::MIN; 3], 0, 0.0, false));
                }
            }
            let gen_id = shadow_cache_guard.gen_id;
            let block_cache = &mut shadow_cache_guard.entries;
            let has_sky = self.has_sky;
            #[cold]
            #[inline(never)]
            #[allow(clippy::too_many_arguments)]
            fn sample_shadow_block_miss<'a>(
                world: &'a ClientWorld,
                chunk_cache: &mut [(ChunkPos, Option<&'a valkyria_world::ChunkColumn>); 16],
                block_cache: &mut [([i32; 3], u32, f32, bool); 1024],
                bslot: usize,
                bkey: [i32; 3],
                gen_id: u32,
                has_sky: bool,
                skylight_sub: u8,
            ) -> (Option<f32>, bool) {
                let [block_x, block_y, block_z] = bkey;
                let (light_opt, is_opaque) = (|| -> (Option<f32>, bool) {
                    let cx = block_x >> 4;
                    let cz = block_z >> 4;
                    let cpos = ChunkPos::new(cx, cz);
                    let cslot = (((cx.wrapping_mul(7)) ^ cz) & 15) as usize;
                    let ch_opt = if chunk_cache[cslot].0 == cpos {
                        chunk_cache[cslot].1
                    } else {
                        let fetched = world.chunks.get(&cpos);
                        chunk_cache[cslot] = (cpos, fetched);
                        fetched
                    };
                    let Some(chunk) = ch_opt else {
                        return (None, false);
                    };
                    let local_x = (block_x & 15) as usize;
                    let local_z = (block_z & 15) as usize;
                    let st = if (0..=255).contains(&block_y) {
                        chunk.get_block(local_x, block_y as usize, local_z)
                    } else {
                        0
                    };
                    if st == 0 {
                        return (None, false);
                    }
                    let props = valkyria_world::block_props(st);
                    let opaque = props.opaque;
                    let block_id = blocks::block_id(st);
                    // Exact vanilla `Render.renderShadowBlock` (`Render.java:178`): `if (block.isFullCube())`
                    if !is_full_cube_for_shadow(block_id, props.solid_collision) {
                        return (None, opaque);
                    }
                    let above_y = (block_y + 1).clamp(0, 255) as usize;
                    let above = if block_y + 1 <= 255 && block_y + 1 >= 0 {
                        chunk.get_block(local_x, above_y, local_z)
                    } else {
                        0
                    };
                    if above != 0 && valkyria_world::block_props(above).opaque {
                        return (None, opaque);
                    }
                    // Exact vanilla `Render.renderShadowSingle` light > 3 cutoff & `lightBrightnessTable[light]`
                    let (bl, sl) = if valkyria_mesher::smooth_light::uses_neighbor_brightness(
                        blocks::block_id(above),
                    ) {
                        world.get_light_from_neighbors(block_x, above_y as i32, block_z)
                    } else {
                        chunk.get_light(local_x, above_y, local_z)
                    };
                    let eff_sl = if has_sky {
                        sl.saturating_sub(skylight_sub)
                    } else {
                        0
                    };
                    let light_lvl = bl.max(eff_sl);
                    if light_lvl <= 3 {
                        return (None, opaque);
                    }
                    (Some(light_brightness_table_189(light_lvl)), opaque)
                })();
                block_cache[bslot] = (bkey, gen_id, light_opt.unwrap_or(0.0), is_opaque);
                (light_opt, is_opaque)
            }
            let mut append_entity_shadow_with_alpha = |p: [f32; 3],
                                                       radius: f32,
                                                       shadow_alpha: f32,
                                                       patch: Option<&mut ContactPatch>,
                                                       verts: &mut Vec<ParticleVertex>| {
                if radius <= 0.0 || shadow_alpha <= 0.01 {
                    return;
                }
                let mut sample = |block_x: i32, block_y: i32, block_z: i32| {
                    let block_x=block_x+base[0] as i32;
                    let block_z=block_z+base[2] as i32;
                    let bkey = [block_x, block_y, block_z];
                    let bslot =
                        ((((block_x & 31) | ((block_z & 31) << 5)) ^ block_y.wrapping_mul(37)) & 1023) as usize;
                    let entry = &block_cache[bslot];
                    if entry.1 == gen_id && entry.0 == bkey {
                        return (if entry.2 > 0.0 { Some(entry.2) } else { None }, entry.3);
                    }
                    sample_shadow_block_miss(
                        world,
                        &mut chunk_cache,
                        block_cache,
                        bslot,
                        bkey,
                        gen_id,
                        has_sky,
                        skylight_sub,
                    )
                };
                let mut emit = |x0, x1, y, z0, z1, u0, u1, v0, v1, alpha| {
                    let (x0,x1,z0,z1)=(x0+base[0],x1+base[0],z0+base[2],z1+base[2]);
                    let color = [1.0, 1.0, 1.0, alpha];
                    verts.extend_from_slice(&[
                        ParticleVertex { pos: [x0, y, z0], uv: [u0, v0], color },
                        ParticleVertex { pos: [x0, y, z1], uv: [u0, v1], color },
                        ParticleVertex { pos: [x1, y, z1], uv: [u1, v1], color },
                        ParticleVertex { pos: [x1, y, z0], uv: [u1, v0], color },
                    ]);
                };
                if let Some(patch) = patch
                    && patch.draw(gen_id, p, radius, shadow_alpha, &mut sample, &mut emit)
                {
                    return;
                }
                emit_entity_shadow_quads_full_cube(p, radius, shadow_alpha, sample, emit);
            };

            if show_self {
                let p = self_p;
                let sdx = p[0] - local_eye[0];
                let sdy = p[1] - cam_pos[1];
                let sdz = p[2] - local_eye[2];
                let dist_sq = sdx * sdx + sdy * sdy + sdz * sdz;
                let sa = (1.0 - dist_sq * inverse_shadow_range_sq).clamp(0.0, 1.0);
                append_entity_shadow_with_alpha(
                    p,
                    0.5,
                    sa,
                    None,
                    &mut frame_extras.shadow_verts,
                );
            }
            let est_shadow_quads = (self.entities.len() * 2).min(4096);
            frame_extras.shadow_verts.reserve(est_shadow_quads * 4);

            let mut any_moving = false;
            let patch_count = self.entities.len().min(ContactPatch::LIMIT);
            for (slot, ent) in self.entities.dense_slice().iter().enumerate() {
                if ent.id == self.self_entity_id || ent.invisible || ent.is_spectator {
                    continue;
                }
                // Single-pass shadow classification & early shadowless reject (`shadowSize == 0`,
                // e.g. ArmorStands, ItemFrames, Arrows, Paintings, Lightning) BEFORE distance/frustum!
                let (shadow_radius, shadow_opaque, is_small_item) = match ent.kind {
                    EntityKind::Item | EntityKind::XpOrb => (0.15_f32, 0.75_f32, true),
                    EntityKind::Player { .. } => (0.5, 1.0, false),
                    EntityKind::Object(
                        60 | 61 | 62 | 63 | 64 | 65 | 66 | 71 | 72 | 73 | 75 | 76 | 77 | 78 | 90,
                    )
                    | EntityKind::Painting { .. }
                    | EntityKind::Lightning => continue,
                    EntityKind::Object(_) => (0.5, 1.0, false),
                    EntityKind::Mob(mtype) => {
                        let base_r = match mtype {
                            53 => 3.0,                              // Giant
                            55 | 62 => 0.25 * (ent.width / 0.51).clamp(1.0, 8.0), // Slime / MagmaCube
                            56 | 63 | 99 => 0.5,                    // Ghast / EnderDragon / IronGolem
                            52 | 64 => 1.0,                         // Spider / Wither
                            59 | 90 | 91 | 92 | 94 | 96 => 0.7,     // CaveSpider / Pig / Sheep / Cow / Squid / Mooshroom (`RenderManager.java:130-151`)
                            68 if self
                                .extended_entities
                                .state(ent.id)
                                .and_then(|e| e.guardian())
                                .is_some_and(|g| g.is_elder()) =>
                            {
                                0.5 * 2.35 // Elder Guardian (`RenderGuardian` 2.35x scale)
                            }
                            65 => 0.25,                             // Bat
                            60 | 67 | 93 | 101 => 0.3,              // Silverfish / Endermite / Chicken / Rabbit
                            98 => 0.4,                              // Ocelot
                            100 => 0.75,                            // Horse
                            _ => 0.5,                               // Bipeds / Guardian / Wolf / Villager
                        };
                        let r = if ent.is_baby { base_r * 0.5 } else { base_r };
                        (r, 1.0, false)
                    }
                };
                if shadow_radius <= 0.0 {
                    continue;
                }
                // Moving entities keep two blocks of padding until interpolation.
                let dx_raw = ent.x as f32 - cam_pos[0];
                let dy_raw = ent.y as f32 - cam_pos[1];
                let dz_raw = ent.z as f32 - cam_pos[2];
                let dist_sq_raw = dx_raw * dx_raw + dy_raw * dy_raw + dz_raw * dz_raw;
                let stationary = ent.x == ent.prev_x && ent.y == ent.prev_y && ent.z == ent.prev_z;
                let cutoff_sq = if stationary {
                    (if is_small_item { 252.59 } else { 253.44 }) * shadow_scale
                } else {
                    moving_cutoff_sq
                };
                if dist_sq_raw > cutoff_sq {
                    continue;
                }
                if !stationary {
                    any_moving = true;
                }
                let (p, dist_sq) = if stationary {
                    (super::model_space::local([ent.x,ent.y,ent.z],base), dist_sq_raw)
                } else {
                    let pos = ent.interpolated_pos(partial_ticks);
                    let p = super::model_space::local(pos,base);
                    let sdx = p[0] - local_eye[0];
                    let sdy = p[1] - cam_pos[1];
                    let sdz = p[2] - local_eye[2];
                    (p, sdx * sdx + sdy * sdy + sdz * sdz)
                };
                let shadow_alpha =
                    ((1.0 - dist_sq * inverse_shadow_range_sq) * shadow_opaque).clamp(0.0, 1.0);
                if shadow_alpha <= 0.01 {
                    continue;
                }
                append_entity_shadow_with_alpha(
                    p,
                    shadow_radius,
                    shadow_alpha,
                    if stationary && shadow_radius <= 0.5 && slot < patch_count {
                        if shadow_geom_guard.patches.len() <= slot {
                            shadow_geom_guard.patches.resize(patch_count, ContactPatch::default());
                        }
                        Some(&mut shadow_geom_guard.patches[slot])
                    } else { None },
                    &mut frame_extras.shadow_verts,
                );
            }
            // The moving camera changes every shadow alpha. Keep a second
            // copy only after seeing the same eye twice or on initial load.
            if shadow_geom_guard.previous_eye.is_none_or(|eye| eye == geom_key.cam_pos)
                && (!any_moving || shadow_geom_guard.last_partial_ticks == pt_bits)
            {
                shadow_geom_guard.verts.clear();
                shadow_geom_guard.verts.extend_from_slice(&frame_extras.shadow_verts);
                shadow_geom_guard.key = Some(geom_key);
                shadow_geom_guard.any_moving = any_moving;
            } else {
                shadow_geom_guard.key = None;
            }
            shadow_geom_guard.last_partial_ticks = pt_bits;
            shadow_geom_guard.previous_eye = Some(geom_key.cam_pos);
            }
            // Every receiver uses the same winding and local corner order.
            // Reuse a canonical prefix rather than interleaving six index
            // writes with each four-vertex projection.
            let indices = &mut shadow_geom_guard.indices;
            let quads = frame_extras.shadow_verts.len() / 4;
            if indices.len() < quads * 6 {
                indices.reserve(quads * 6 - indices.len());
                for i in indices.len() / 6..quads {
                    let v = (i * 4) as u32;
                    indices.extend_from_slice(&[v, v + 1, v + 2, v, v + 2, v + 3]);
                }
            }
            frame_extras.shadow_indices.extend_from_slice(&indices[..quads * 6]);
        }
    }

    /// Exact vanilla 1.8.9 `ActiveRenderInfo.getBlockAtEntityViewpoint` (`ActiveRenderInfo.java:57-75`):
    /// checks the liquid height at `(bx, by, bz)`; if `eye_pos[1] >= surface_y`, falls through to
    /// inspecting the block directly above `(bx, by + 1, bz)` so flowing water/lava under another
    /// liquid block stays submerged instead of flickering to air.
    pub fn eye_fluid_state(&self, world: &ClientWorld, eye_pos: [f64; 3]) -> (bool, bool) {
        let block_x = eye_pos[0].floor() as i32;
        let block_y = eye_pos[1].floor() as i32;
        let block_z = eye_pos[2].floor() as i32;
        let st = world.get_block(block_x, block_y, block_z);
        let mut id = blocks::block_id(st);
        if matches!(id, 8 | 9 | 10 | 11) {
            let raw_meta = blocks::meta(st);
            let level = if raw_meta >= 8 { 0 } else { raw_meta };
            let height_pct = (level as f64 + 1.0) / 9.0;
            let surface_y = (block_y + 1) as f64 - (height_pct - 1.0 / 9.0);
            if eye_pos[1] >= surface_y {
                id = blocks::block_id(world.get_block(block_x, block_y + 1, block_z));
            }
        }
        (matches!(id, 8 | 9), matches!(id, 10 | 11))
    }

    pub fn selection_bounds(&self, world: &ClientWorld, pos: BlockPos) -> Option<[f32; 6]> {
        let state = world.get_block(pos.x, pos.y, pos.z);
        selection_bounds_for_block(world, pos.x, pos.y, pos.z, state).map(|bb| {
            [
                bb.min_x as f32,
                bb.min_y as f32,
                bb.min_z as f32,
                bb.max_x as f32,
                bb.max_y as f32,
                bb.max_z as f32,
            ]
        })
    }

}
