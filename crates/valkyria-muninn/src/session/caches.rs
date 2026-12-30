//! Session caches, scratch buffers, spatial snapshots, and frustum culling helpers.

mod batches;
mod state;
pub(super) use batches::*;
pub(super) use state::SessionCaches;

use valkyria_core::BlockPos;
use valkyria_models::{EntityVertex, GpuEntityBoxInstance, GpuExtrudedItemInstance};
use valkyria_models::held_item_3d::{HeldBlockFaceUvs, HeldItemTextureKind};
use valkyria_models::item_entities::{
    GpuDroppedBlockInstance, GpuDroppedBlockUvSet, build_item_frame_border_local_mesh,
};
use valkyria_nbt::ItemStack;
use valkyria_particles::ParticleVertex;
use valkyria_physics::projectiles_and_items::{RaycastBlockKind, RaycastWorld};
use valkyria_physics::vehicles::{RailShape, RailWorld};
use valkyria_render::{
    EntityBatchTexture, ExtraEntityTexture, LineVertex, LitEntityBatch, PaperDollRender,
};
use valkyria_ui::{ScreenDrawBatches, VanillaHudState};
use valkyria_world::{ClientWorld, blocks};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingServerResourcePack {
    pub url: String,
    pub hash: String,
    pub generation: u64,
}

/// Edge-triggered gameplay actions latched per frame and executed inside the exact 20 TPS
/// simulation tick BEFORE `physics.tick` / `build_walking_packets()` (vanilla `Minecraft.runTick`).
#[derive(Copy, Clone, Debug, Default)]
pub struct TickActions {
    pub lmb_pressed: bool,
    pub rmb_pressed: bool,
    pub mmb_pressed: bool,
    pub drop_item: bool,
    pub drop_stack: bool,
    /// Additional discrete LMB clicks queued within the same 50ms tick (`while (Mouse.next())`, >20 CPS).
    pub extra_lmb_clicks: u8,
    /// Additional discrete RMB clicks queued within the same 50ms tick (`while (Mouse.next())`).
    pub extra_rmb_clicks: u8,
}

/// Read-only `RailWorld` adapter over `ClientWorld` for exact vanilla 1.8.9
/// `MinecartClientState::compute_render_pose` sloped/curved rail alignment (`RenderMinecart.java:32-58`).
pub(super) struct WorldRailAdapter<'a>(pub(super) &'a ClientWorld);

impl RailWorld for WorldRailAdapter<'_> {
    #[inline]
    fn rail_shape_at(&self, x: i32, y: i32, z: i32) -> Option<RailShape> {
        if !(0..256).contains(&y) {
            return None;
        }
        let state = self.0.get_block(x, y, z);
        let id = blocks::block_id(state);
        let raw_meta = blocks::meta(state);
        let shape_meta = match id {
            66 => raw_meta,
            27 | 28 | 157 => {
                let s = raw_meta & 0x07;
                if s <= 5 { s } else { 0 }
            }
            _ => return None,
        };
        RailShape::from_metadata(shape_meta)
    }
}

/// Visual snapshot of a collected item or XP orb for the 3-tick vanilla 1.8.9 `EntityPickupFX`
/// (`ItemTake` / `ServerPacket::CollectItem`) flight animation (`EntityPickupFX.java:19-63`).
#[derive(Clone, Debug)]
pub enum PickupFxVisual {
    Item {
        stack: ItemStack,
        age_ticks: f32,
        hover_start: f32,
    },
    XpOrb {
        xp_value: i16,
        age_ticks: f32,
    },
}

/// Active 3-tick flying pickup animation (`EntityPickupFX.java:29-57`) interpolating along `t * t`
/// from the collected entity's position toward the collector entity's `(x, y + 0.5, z)`.
#[derive(Clone, Debug)]
pub struct PickupFx {
    pub start_pos: [f64; 3],
    pub collector_eid: i32,
    pub fallback_target: [f64; 3],
    pub y_offset: f64,
    pub age: u8,
    pub max_age: u8,
    pub visual: PickupFxVisual,
}

impl PickupFx {
    /// Computes the exact vanilla `EntityPickupFX` quadratic (`t * t`) world position at `partial_ticks`.
    #[inline]
    #[cfg(test)]
    pub fn interpolated_pos(&self, collector_pos: [f64; 3], partial_ticks: f32) -> [f32; 3] {
        self.render_position(collector_pos,partial_ticks,[0.;3])
    }

    pub(super) fn render_position(&self,collector_pos:[f64;3],partial_ticks:f32,base:[f32;3])->[f32;3] {
        let t_lin = ((self.age as f32 + partial_ticks.clamp(0.0, 1.0))
            / (self.max_age.max(1) as f32))
            .clamp(0.0, 1.0);
        let t = f64::from(t_lin * t_lin);
        let tx = collector_pos[0];
        let ty = collector_pos[1] + self.y_offset;
        let tz = collector_pos[2];
        super::model_space::local([
            self.start_pos[0] + (tx - self.start_pos[0]) * t,
            self.start_pos[1] + (ty - self.start_pos[1]) * t,
            self.start_pos[2] + (tz - self.start_pos[2]) * t,
        ],base)
    }
}

/// Optional sprite override for third-person player held items (`RenderItem.java:233-244`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ThirdPersonItemVariant {
    #[default]
    Default,
    /// Bow pulling stage (`0`, `1`, or `2` -> `bow_pulling_0..2`).
    BowPulling(u8),
    /// Cast fishing rod (`fishing_rod_cast`).
    FishingRodCast,
}

/// Cached local-grid 3D Fancy Cloud metadata so `GameSession` only rebuilds cloud geometry when
/// the integer 12-block cloud cell `(center_gx, center_gz)` or `clouds.png` texture changes.
#[derive(Default)]
pub struct CachedFancyCloudsState {
    pub key: Option<(i32, i32, u32, u32, u32)>,
    pub version: u64,
}

/// Share one 16×16 gamma-corrected lightmap across particle passes.
pub struct CachedLightmapCpu {
    pub key: Option<[u32; 8]>,
    pub table: valkyria_render::glint_and_fb_capture::LightmapTexture189,
}

/// Reuse sorted scores, visible chat and resolved hotbar icons until the HUD changes.
#[derive(Default)]
pub struct CachedHudState {
    pub key_hash: u64,
    pub version: u64,
    pub state: Option<Arc<VanillaHudState>>,
}

/// Reuse shaped text and uploaded batches for unchanged action bars, titles and tooltips.
#[derive(Default)]
pub struct CachedOverlayBatches {
    pub key_hash: u64,
    pub version: u64,
    pub batches: Option<Arc<ScreenDrawBatches>>,
    pub(super) tab: CachedTabRoster,
}

/// Changing titles and animated text must not trigger another player/entity scan.
/// S38 updates invalidate this explicitly, including changes with the same list size.
#[derive(Default)]
pub(super) struct CachedTabRoster {
    pub key: Option<TabRosterKey>,
    pub hash: u64,
    pub obfuscated: bool,
    pub local_uuid: Option<[u8; 16]>,
    pub skin_parts: valkyria_world::FastHashMap<[u8; 16], u8>,
    #[cfg(test)]
    pub scans: usize,
}

#[derive(PartialEq, Eq)]
pub(super) struct TabRosterKey {
    pub entities: u64,
    pub metadata: u64,
    pub scoreboard: u64,
    pub players: usize,
    pub icons: usize,
    pub local: u64,
}

impl Default for CachedLightmapCpu {
    fn default() -> Self {
        Self {
            key: None,
            table: valkyria_render::glint_and_fb_capture::LightmapTexture189::default(),
        }
    }
}

/// Refresh the F3 mesh at 20 Hz or immediately when the targeted block or entity changes.
#[derive(Default)]
pub struct CachedF3Overlay {
    pub last_built: Option<std::time::Instant>,
    pub key: Option<(u32, u32, u32, Option<BlockPos>, bool, valkyria_ui::screens::PauseLayout, bool)>,
    pub version: u64,
    pub batches: Arc<ScreenDrawBatches>,
    pub merged_key: Option<(u64, u64)>,
    pub merged_version: u64,
    pub merged_batches: Arc<ScreenDrawBatches>,
}

/// Compare borrowed labels against these slots before rebuilding glyphs.
#[derive(Clone, Debug, PartialEq)]
pub struct CachedNametagSlotKey {
    pub entity_id: i32,
    pub base_text: String,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub below_name: Option<String>,
    pub los_cache: Option<([i32; 6], bool)>,
    pub label_off: [f32; 3],
    pub is_sneaking: bool,
    pub within_10m: bool,
}

/// Keep projected glyphs resident across camera movement. Per-slot visibility checks
/// include the world content version so block edits invalidate line-of-sight results.
#[derive(Default)]
pub struct CachedGpuNametags {
    pub(super) overlap: super::render_world_fx::tag_overlap::TagOverlap,
    pub origin: [f32;3],
    pub self_tag: bool,
    pub own_probe: Option<(u64,u64,bool)>,
    pub ping_revision: Option<u64>,
    pub wing_revision: Option<u64>,
    pub style: Option<(i16, [u8;4], bool)>,
    pub mesh_version: u64,
    pub force_unicode: bool,
    pub obf_tick_key: u32,
    pub any_obfuscated: bool,
    pub entities_ver: u64,
    pub scoreboard_ver: u64,
    pub ext_meta_ver: u64,
    pub los_world_key: (usize, u64, usize),
    pub last_pos_ver: u64,
    pub last_self_entity_id: i32,
    pub last_entity_hit: Option<i32>,
    pub anchor_cam_pos: [f64; 3],
    pub anchor_cam_cell: [i32; 3],
    pub anchor_radius: f64,
    pub envelope_cam_pos: [f64; 3],
    pub envelope_margin: f64,
    pub any_moving: bool,
    pub last_anchors: Vec<[f32; 4]>,
    pub slots: Vec<CachedNametagSlotKey>,
    pub los_cache: valkyria_world::FastHashMap<i32, ([i32; 6], bool)>,
}

/// Advance the generation to invalidate all light samples without clearing the table.
pub struct CachedEntityLightBlocks {
    pub gen_id: u32,
    pub last_key: (usize, u64, usize, bool),
    pub entries: Box<[([i32; 3], u32, u8, u8); 1024]>,
}

impl Default for CachedEntityLightBlocks {
    fn default() -> Self {
        Self {
            gen_id: 0,
            last_key: (0, 0, 0, false),
            entries: Box::new([([i32::MIN; 3], 0, 0, 15); 1024]),
        }
    }
}

/// Generation-tagged 1024-entry collision-free spatial shadow block cache (`24 KB`, L1-resident)
/// that persists across steady frames and invalidates in O(1) ONLY when world content or sky changes.
pub struct CachedShadowBlocks {
    pub gen_id: u32,
    pub last_key: (usize, u64, usize, bool, u8),
    pub entries: Box<[([i32; 3], u32, f32, bool); 1024]>,
}

impl Default for CachedShadowBlocks {
    fn default() -> Self {
        Self {
            gen_id: 0,
            last_key: (0, 0, 0, false, 0),
            entries: Box::new([([i32::MIN; 3], 0, 0.0, false); 1024]),
        }
    }
}

/// Rebuild GPU particle instances at tick boundaries.
#[derive(Default)]
pub struct CachedGpuParticles {
    pub last_key: (u64, u64, usize, u64, usize, bool, i32, u64, u32, u32, usize),
    pub version: u64,
    pub instances: Arc<Vec<valkyria_particles::GpuParticleInstance>>,
    pub layer_ranges: [(u32, u32); 5],
    pub scratch_terrain: Vec<valkyria_particles::GpuParticleInstance>,
    pub scratch_sheet: Vec<valkyria_particles::GpuParticleInstance>,
    pub scratch_item: Vec<valkyria_particles::GpuParticleInstance>,
    pub scratch_exp: Vec<valkyria_particles::GpuParticleInstance>,
    pub scratch_foot: Vec<valkyria_particles::GpuParticleInstance>,
}

/// Generation-tagged 128-entry spatial particle RGB lightmap cache (`O(1)` reset via `gen_id += 1`)
/// that persists across steady frames and invalidates in O(1) when world or lightmap changes.
pub struct CachedParticleLightBlocks {
    pub gen_id: u32,
    pub last_key: (usize, u64, usize, bool, [u32; 8]),
    pub entries: Box<[([i32; 3], u32, [f32; 3]); 128]>,
}

impl Default for CachedParticleLightBlocks {
    fn default() -> Self {
        Self {
            gen_id: 0,
            last_key: (0, 0, 0, false, [0; 8]),
            entries: Box::new([([i32::MIN; 3], 0, [1.0; 3]); 128]),
        }
    }
}

/// Retain the pause menu mesh between input changes.
#[derive(Default)]
pub struct CachedPauseScreen {
    pub key: Option<(valkyria_ui::screens::PauseLayout, u32, u32, u32, bool, u32, u32, bool, bool, bool, Option<valkyria_ui::options_view::ButtonStyle>)>,
    pub version: u64,
    pub batches: Option<std::sync::Arc<ScreenDrawBatches>>,
}

/// Reuse chat input and hover tooltips between cursor blinks.
#[derive(Default)]
pub struct CachedChatScreen {
    pub selection:Option<(usize,usize)>,
    pub first:usize,
    pub key: Option<(u32, u32, u32, bool, u32, u32, usize, bool, bool, (u64, usize, u64))>,
    pub text: String,
    pub version: u64,
    pub batches: Option<std::sync::Arc<ScreenDrawBatches>>,
}

/// Reuse the inventory player mesh and equipment between ticks.
#[derive(Default)]
pub struct CachedPaperDoll {
    pub key: Option<(u32, u32, u32, u32, u32, u64, u16, Option<[u32; 4]>)>,
    pub armor: [Option<ItemStack>; 4],
    pub held: Option<ItemStack>,
    pub result: Option<std::sync::Arc<(PaperDollRender, Option<EntityBatchTexture>, Vec<LitEntityBatch>)>>,
}

pub(super) type FirstPersonBaseKey = (i16, i16, u32, u32, bool, u32, bool, bool, bool, bool);

/// An exact match reuses the final mesh. If only sway changes, transform the
/// cached base mesh instead of extruding the item again.
#[derive(Default)]
pub(super) struct CachedFirstPersonMesh {
    pub(super) base_key: Option<FirstPersonBaseKey>,
    pub(super) pending_pose: Option<FirstPersonBaseKey>,
    pub(super) sway_bits: [u32; 16],
    pub(super) tex_kind: Option<HeldItemTextureKind>,
    pub(super) extra_tex: Option<ExtraEntityTexture>,
    pub(super) base_verts: Vec<EntityVertex>,
    pub(super) final_verts: Vec<EntityVertex>,
    pub(super) indices: Vec<u32>,
}

/// World block-query adapter bridging `ClientWorld` into `valkyria_physics::RaycastWorld`
/// for vanilla 1.8.9 bucket liquid raycasting and lily-pad placement.
pub(super) struct ClientWorldRaycast<'a>(pub(super) &'a ClientWorld);

impl RaycastWorld for ClientWorldRaycast<'_> {
    fn block_id_and_meta(&self, x: i32, y: i32, z: i32) -> Option<(u16, u8)> {
        let st = self.0.get_block(x, y, z);
        Some((blocks::block_id(st), blocks::meta(st)))
    }

    fn block_at(&self, x: i32, y: i32, z: i32) -> RaycastBlockKind {
        let st = self.0.get_block(x, y, z);
        let id = blocks::block_id(st);
        let meta = blocks::meta(st);
        match id {
            0 => RaycastBlockKind::Air,
            8 | 9 => {
                // BlockLiquid.canCollideCheck only accepts source blocks (metadata 0). Metadata 8 is falling water.
                if meta == 0 {
                    RaycastBlockKind::WaterSource
                } else {
                    RaycastBlockKind::WaterFlowing
                }
            }
            10 | 11 => {
                if meta == 0 {
                    RaycastBlockKind::LavaSource
                } else {
                    RaycastBlockKind::LavaFlowing
                }
            }
            6 | 27 | 28 | 30 | 31 | 32 | 37 | 38 | 39 | 40 | 50 | 51 | 55 | 59 | 63 | 66 | 68
            | 69 | 70 | 72 | 75 | 76 | 77 | 83 | 90 | 104 | 105 | 106 | 115 | 119 | 131 | 132
            | 141 | 142 | 143 | 147 | 148 | 157 | 175 | 176 | 177 => {
                RaycastBlockKind::NonSolidSelectable
            }
            78 if (meta & 7) == 0 => RaycastBlockKind::NonSolidSelectable,
            107 | 183..=187 if (meta & 4) != 0 => RaycastBlockKind::NonSolidSelectable,
            _ => RaycastBlockKind::Solid,
        }
    }
}

/// Output buffers filled by [`GameSession::build_lit_entity_batches_culled_with_gpu_boxes`]
/// for single-draw GPU-instanced `ModelBox`, dropped block, and extruded 2D item rendering.
pub struct GpuEntityBoxOut<'a> {
    pub opaque: &'a mut Vec<GpuEntityBoxInstance>,
    pub glint_armor: &'a mut Vec<GpuEntityBoxInstance>,
    pub translucent: &'a mut Vec<GpuEntityBoxInstance>,
    pub skin_keys: &'a mut Vec<u64>,
    pub dropped_block_uvs: &'a mut Vec<GpuDroppedBlockUvSet>,
    pub dropped_blocks: &'a mut Vec<GpuDroppedBlockInstance>,
    pub dropped_block_glint: &'a mut Vec<GpuDroppedBlockInstance>,
    pub extruded_mesh_snapshot: &'a mut Option<Arc<valkyria_render::GpuExtrudedMeshSnapshot>>,
    pub extruded_draws: &'a mut Vec<valkyria_render::GpuExtrudedItemDraw>,
    pub extruded_instances: &'a mut Vec<GpuExtrudedItemInstance>,
    /// Shader packs bypass the retained lit mesh for static tile entities.
    pub retained_lit_entities: Option<&'a mut Option<valkyria_render::RetainedLitEntityPack>>,
    /// Keep tile entity boxes in a reusable Vulkan storage buffer slot.
    pub retained_entity_boxes: Option<&'a mut Option<valkyria_render::RetainedEntityBoxPack>>,
}

pub(super) type ExtrudedSpriteKey = (bool, [u32; 4], Option<[u32; 4]>);

pub(super) struct ExtrudedItemMeshCache {
    pub(super) epoch: u64,
    pub(super) key_to_id: valkyria_world::FastHashMap<ExtrudedSpriteKey, u32>,
    pub(super) held_block_ids: valkyria_world::FastHashMap<u16, u32>,
    pub(super) worn_block_ids: valkyria_world::FastHashMap<u16, u32>,
    pub(super) cpu_meshes: Vec<valkyria_models::held_item_3d::CachedExtrudedSpriteMesh>,
    pub(super) gpu_snapshot: Arc<valkyria_render::GpuExtrudedMeshSnapshot>,
    pub(super) item_frame_border_id: Option<u32>,
    pub(super) item_frame_map_border_id: Option<u32>,
}

impl Default for ExtrudedItemMeshCache {
    fn default() -> Self {
        Self {
            epoch: 1,
            key_to_id: valkyria_world::FastHashMap::default(),
            held_block_ids: valkyria_world::FastHashMap::default(),
            worn_block_ids: valkyria_world::FastHashMap::default(),
            cpu_meshes: Vec::new(),
            gpu_snapshot: Arc::new(valkyria_render::GpuExtrudedMeshSnapshot {
                epoch: 1,
                meshes: Vec::new(),
            }),
            item_frame_border_id: None,
            item_frame_map_border_id: None,
        }
    }
}

impl ExtrudedItemMeshCache {
    pub(super) fn clear_for_reload(&mut self) {
        self.epoch = self.epoch.wrapping_add(1).max(1);
        self.key_to_id.clear();
        self.held_block_ids.clear();
        self.worn_block_ids.clear();
        self.cpu_meshes.clear();
        self.item_frame_border_id = None;
        self.item_frame_map_border_id = None;
        self.gpu_snapshot = Arc::new(valkyria_render::GpuExtrudedMeshSnapshot {
            epoch: self.epoch,
            meshes: Vec::new(),
        });
    }

    #[inline]
    pub(super) fn push_mesh(&mut self, mesh: valkyria_models::held_item_3d::CachedExtrudedSpriteMesh) -> u32 {
        let gpu_data = Arc::new(mesh.to_gpu_mesh_data());
        let id = self.cpu_meshes.len() as u32;
        self.cpu_meshes.push(mesh);
        let mut next_meshes = self.gpu_snapshot.meshes.clone();
        next_meshes.push(gpu_data);
        self.gpu_snapshot = Arc::new(valkyria_render::GpuExtrudedMeshSnapshot {
            epoch: self.epoch,
            meshes: next_meshes,
        });
        id
    }

    #[inline]
    pub(super) fn get_or_insert_held_block(
        &mut self,
        block_state: u16,
        item_id: i16,
        uvs: &HeldBlockFaceUvs,
    ) -> u32 {
        if let Some(&id) = self.held_block_ids.get(&block_state) {
            return id;
        }
        let mesh =
            valkyria_models::held_item_3d::CachedExtrudedSpriteMesh::build_held_block_local(
                item_id, uvs,
            );
        let id = self.push_mesh(mesh);
        self.held_block_ids.insert(block_state, id);
        id
    }

    #[inline]
    pub(super) fn get_or_insert_worn_block<F>(&mut self, block_state: u16, fetch_uvs: F) -> u32
    where
        F: FnOnce() -> HeldBlockFaceUvs,
    {
        if let Some(&id) = self.worn_block_ids.get(&block_state) {
            return id;
        }
        let uvs = fetch_uvs();
        let mesh =
            valkyria_models::held_item_3d::CachedExtrudedSpriteMesh::build_worn_block_local(&uvs);
        let id = self.push_mesh(mesh);
        self.worn_block_ids.insert(block_state, id);
        id
    }

    #[inline]
    pub(super) fn get_or_insert_item_frame_border(
        &mut self,
        is_map: bool,
        wood_uv: [f32; 4],
        backdrop_uv: [f32; 4],
    ) -> u32 {
        let slot = if is_map {
            &mut self.item_frame_map_border_id
        } else {
            &mut self.item_frame_border_id
        };
        if let Some(id) = *slot {
            return id;
        }
        let mesh = build_item_frame_border_local_mesh(is_map, wood_uv, backdrop_uv);
        let gpu_data = Arc::new(mesh.to_gpu_mesh_data());
        let id = self.cpu_meshes.len() as u32;
        self.cpu_meshes.push(mesh);
        let mut next_meshes = self.gpu_snapshot.meshes.clone();
        next_meshes.push(gpu_data);
        self.gpu_snapshot = Arc::new(valkyria_render::GpuExtrudedMeshSnapshot {
            epoch: self.epoch,
            meshes: next_meshes,
        });
        if is_map {
            self.item_frame_map_border_id = Some(id);
        } else {
            self.item_frame_border_id = Some(id);
        }
        id
    }

    #[inline]
    pub(super) fn get_or_insert_id<F>(&mut self, key: ExtrudedSpriteKey, build: F) -> u32
    where
        F: FnOnce() -> valkyria_models::held_item_3d::CachedExtrudedSpriteMesh,
    {
        if let Some(&id) = self.key_to_id.get(&key) {
            return id;
        }
        let mesh = build();
        let gpu_data = Arc::new(mesh.to_gpu_mesh_data());
        let id = self.cpu_meshes.len() as u32;
        self.cpu_meshes.push(mesh);
        let mut next_meshes = self.gpu_snapshot.meshes.clone();
        next_meshes.push(gpu_data);
        self.gpu_snapshot = Arc::new(valkyria_render::GpuExtrudedMeshSnapshot {
            epoch: self.epoch,
            meshes: next_meshes,
        });
        self.key_to_id.insert(key, id);
        id
    }
}

/// Map mesh ID, atlas and enchantment to a dense bucket index shared by
/// dropped, framed and held sprites.
#[derive(Default)]
pub(super) struct ExtrudedBucketScratch {
    pub(super) buckets: Vec<((u32, bool, bool), Vec<GpuExtrudedItemInstance>)>,
    pub(super) lut: Vec<u16>,
    pub(super) active_order: Vec<u16>,
    pub(super) recording: bool,
    pub(super) recorded: Vec<((u32, bool, bool), GpuExtrudedItemInstance)>,
}

impl ExtrudedBucketScratch {
    #[inline]
    pub(super) fn clear_instances(&mut self) {
        for (_, v) in &mut self.buckets {
            v.clear();
        }
        self.recording = false;
        self.recorded.clear();
    }

    #[inline]
    pub(super) fn clear_all(&mut self) {
        self.buckets.clear();
        self.lut.clear();
        self.active_order.clear();
        self.recording = false;
        self.recorded.clear();
    }

    #[inline]
    pub(super) fn begin_recording(&mut self) {
        self.recorded.clear();
        self.recording = true;
    }

    #[inline]
    pub(super) fn end_recording(&mut self) -> Vec<((u32, bool, bool), GpuExtrudedItemInstance)> {
        self.recording = false;
        std::mem::take(&mut self.recorded)
    }

    #[inline]
    pub(super) fn bucket_vec_mut(&mut self, key: (u32, bool, bool)) -> &mut Vec<GpuExtrudedItemInstance> {
        let slot = ((key.0 as usize) << 2) | ((key.1 as usize) << 1) | (key.2 as usize);
        if slot < self.lut.len() {
            let entry = self.lut[slot];
            if entry != 0 {
                return &mut self.buckets[(entry - 1) as usize].1;
            }
        } else if slot < 16384 {
            self.lut.resize(slot + 1, 0);
        } else {
            if let Some(idx) = self.buckets.iter().position(|(k, _)| *k == key) {
                return &mut self.buckets[idx].1;
            }
            self.buckets.push((key, Vec::with_capacity(16)));
            return &mut self.buckets.last_mut().unwrap().1;
        }
        let idx = self.buckets.len();
        self.buckets.push((key, Vec::with_capacity(16)));
        if idx < u16::MAX as usize {
            self.lut[slot] = (idx + 1) as u16;
        }
        &mut self.buckets[idx].1
    }

    #[inline]
    pub(super) fn push_instance(&mut self, key: (u32, bool, bool), inst: GpuExtrudedItemInstance) {
        if self.recording {
            self.recorded.push((key, inst));
        }
        self.bucket_vec_mut(key).push(inst);
    }
}

/// Conservative world-space 6-plane camera frustum used for Pass 3 entity and TileEntity (TESR)
/// culling before tessellating 3D mob/chest/sign/banner geometry.
#[derive(Debug, Clone, Copy)]
pub struct EntityCullFrustum {
    origin: [f32;3],
    nx0: glam::Vec4,
    ny0: glam::Vec4,
    nz0: glam::Vec4,
    nw0: glam::Vec4,
    ax0: glam::Vec4,
    ay0: glam::Vec4,
    az0: glam::Vec4,
    nx1: glam::Vec4,
    ny1: glam::Vec4,
    nz1: glam::Vec4,
    nw1: glam::Vec4,
    ax1: glam::Vec4,
    ay1: glam::Vec4,
    az1: glam::Vec4,
}

impl EntityCullFrustum {
    /// A frame can contain local entity coordinates and absolute tile coordinates.
    pub(super) fn relative_to(mut self,base:[f32;3])->Self {
        self.origin[0]-=base[0];
        self.origin[2]-=base[2];
        self
    }

    /// Builds a conservative SOA-SIMD frustum from Minecraft 1.8.9 camera eye position,
    /// `(yaw_deg, pitch_deg)`, vertical FOV, and viewport aspect ratio (expanded by `+12°` FOV
    /// margin to safely absorb view bobbing, hurt-camera roll, and nausea wobble).
    pub fn from_mc_camera(
        eye: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        fov_deg: f32,
        aspect: f32,
    ) -> Self {
        let yaw_rad = yaw_deg.to_radians();
        let pitch_rad = pitch_deg.to_radians();
        let fwd = glam::Vec3::new(
            -yaw_rad.sin() * pitch_rad.cos(),
            -pitch_rad.sin(),
            yaw_rad.cos() * pitch_rad.cos(),
        )
        .normalize_or(glam::Vec3::Z);
        // The near/far plane subtraction must happen in local space as well.
        // Otherwise large translations can cancel the depth term entirely.
        let origin=super::model_space::origin(eye,false);
        let pos=glam::Vec3::from_array(super::model_space::local(eye,origin));
        let view = glam::Mat4::look_to_rh(pos, fwd, glam::Vec3::Y);
        let safe_fov = (fov_deg + 12.0).clamp(45.0, 140.0).to_radians();
        let proj = glam::Mat4::perspective_rh(safe_fov, aspect.clamp(0.5, 4.0), 0.05, 1024.0);
        let vp = proj * view;
        let r0 = vp.row(0);
        let r1 = vp.row(1);
        let r2 = vp.row(2);
        let r3 = vp.row(3);
        let raw = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2];
        let mut planes = [glam::Vec4::ZERO; 6];
        for (i, p) in raw.into_iter().enumerate() {
            let len = glam::Vec3::new(p.x, p.y, p.z).length();
            planes[i] = if len > 1e-6 { p / len } else { p };
        }
        let nx0 = glam::Vec4::new(planes[0].x, planes[1].x, planes[2].x, planes[3].x);
        let ny0 = glam::Vec4::new(planes[0].y, planes[1].y, planes[2].y, planes[3].y);
        let nz0 = glam::Vec4::new(planes[0].z, planes[1].z, planes[2].z, planes[3].z);
        let nw0 = glam::Vec4::new(planes[0].w, planes[1].w, planes[2].w, planes[3].w);
        let nx1 = glam::Vec4::new(planes[4].x, planes[5].x, planes[4].x, planes[5].x);
        let ny1 = glam::Vec4::new(planes[4].y, planes[5].y, planes[4].y, planes[5].y);
        let nz1 = glam::Vec4::new(planes[4].z, planes[5].z, planes[4].z, planes[5].z);
        let nw1 = glam::Vec4::new(planes[4].w, planes[5].w, planes[4].w, planes[5].w);
        Self {
            origin,
            nx0,
            ny0,
            nz0,
            nw0,
            ax0: nx0.abs(),
            ay0: ny0.abs(),
            az0: nz0.abs(),
            nx1,
            ny1,
            nz1,
            nw1,
            ax1: nx1.abs(),
            ay1: ny1.abs(),
            az1: nz1.abs(),
        }
    }

    #[inline(always)]
    pub fn intersects_aabb(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        let cx = glam::Vec4::splat(((min[0]-self.origin[0]) + (max[0]-self.origin[0])) * 0.5);
        let cy = glam::Vec4::splat((min[1] + max[1]) * 0.5);
        let cz = glam::Vec4::splat(((min[2]-self.origin[2]) + (max[2]-self.origin[2])) * 0.5);
        let ex = glam::Vec4::splat((max[0] - min[0]) * 0.5);
        let ey = glam::Vec4::splat((max[1] - min[1]) * 0.5);
        let ez = glam::Vec4::splat((max[2] - min[2]) * 0.5);
        let d0 = self.nx0 * cx
            + self.ny0 * cy
            + self.nz0 * cz
            + self.nw0
            + self.ax0 * ex
            + self.ay0 * ey
            + self.az0 * ez;
        if d0.cmplt(glam::Vec4::ZERO).any() {
            return false;
        }
        let d1 = self.nx1 * cx
            + self.ny1 * cy
            + self.nz1 * cz
            + self.nw1
            + self.ax1 * ex
            + self.ay1 * ey
            + self.az1 * ez;
        !d1.cmplt(glam::Vec4::ZERO).any()
    }

    /// 3-state AABB vs 6-plane frustum test: `-1` = fully outside, `0` = straddling, `+1` = fully inside.
    #[inline(always)]
    pub fn classify_aabb(&self, min: [f32; 3], max: [f32; 3]) -> i8 {
        let cx = glam::Vec4::splat(((min[0]-self.origin[0]) + (max[0]-self.origin[0])) * 0.5);
        let cy = glam::Vec4::splat((min[1] + max[1]) * 0.5);
        let cz = glam::Vec4::splat(((min[2]-self.origin[2]) + (max[2]-self.origin[2])) * 0.5);
        let ex = glam::Vec4::splat((max[0] - min[0]) * 0.5);
        let ey = glam::Vec4::splat((max[1] - min[1]) * 0.5);
        let ez = glam::Vec4::splat((max[2] - min[2]) * 0.5);
        let c0 = self.nx0 * cx + self.ny0 * cy + self.nz0 * cz + self.nw0;
        let r0 = self.ax0 * ex + self.ay0 * ey + self.az0 * ez;
        if (c0 + r0).cmplt(glam::Vec4::ZERO).any() {
            return -1;
        }
        let c1 = self.nx1 * cx + self.ny1 * cy + self.nz1 * cz + self.nw1;
        let r1 = self.ax1 * ex + self.ay1 * ey + self.az1 * ez;
        if (c1 + r1).cmplt(glam::Vec4::ZERO).any() {
            return -1;
        }
        if !(c0 - r0).cmplt(glam::Vec4::ZERO).any() && !(c1 - r1).cmplt(glam::Vec4::ZERO).any() {
            1
        } else {
            0
        }
    }

    /// Conservative sphere test against all six frustum planes.
    #[inline(always)]
    pub fn intersects_sphere(&self, center: [f32; 3], radius: f32) -> bool {
        let cx = glam::Vec4::splat(center[0]-self.origin[0]);
        let cy = glam::Vec4::splat(center[1]);
        let cz = glam::Vec4::splat(center[2]-self.origin[2]);
        let r = glam::Vec4::splat(radius);
        let d0 = self.nx0 * cx + self.ny0 * cy + self.nz0 * cz + self.nw0 + r;
        if d0.cmplt(glam::Vec4::ZERO).any() {
            return false;
        }
        let d1 = self.nx1 * cx + self.ny1 * cy + self.nz1 * cz + self.nw1 + r;
        !d1.cmplt(glam::Vec4::ZERO).any()
    }
}

#[derive(Clone, Default)]
pub(super) struct CachedStaticTeMesh {
    pub(super) signature: (u64, u64),
    pub(super) primary_verts: Vec<EntityVertex>,
    pub(super) primary_indices: Vec<u32>,
    pub(super) secondary_verts: Vec<EntityVertex>,
    pub(super) secondary_indices: Vec<u32>,
    pub(super) gpu_box_sig: (u64, u64),
    pub(super) gpu_boxes: Vec<GpuEntityBoxInstance>,
}

pub(super) struct CachedTeLitChunkBatch {
    pub(super) tex: EntityBatchTexture,
    pub(super) bl: u8,
    pub(super) sl: u8,
    pub(super) translucent: bool,
    pub(super) verts: Vec<EntityVertex>,
    pub(super) indices: Vec<u32>,
}

pub(super) struct CachedBannerSpec {
    pub(super) block_origin: [f32; 3],
    pub(super) is_wall: bool,
    pub(super) meta: u8,
    pub(super) rgb: [f32; 3],
    pub(super) bl: u8,
    pub(super) sl: u8,
    pub(super) tex: EntityBatchTexture,
}

pub(super) struct CachedTeChunkBucket {
    pub(super) bmin: [f32; 3],
    pub(super) bmax: [f32; 3],
    pub(super) has_static: bool,
    pub(super) static_boxes: Vec<GpuEntityBoxInstance>,
    pub(super) custom_skulls: Vec<(u64, GpuEntityBoxInstance)>,
    pub(super) static_lit: Vec<CachedTeLitChunkBatch>,
    pub(super) banners: Vec<CachedBannerSpec>,
    pub(super) banner_sway_step: i64,
    pub(super) banner_cached_lit: Vec<CachedTeLitChunkBatch>,
    pub(super) dynamic_pos: Vec<BlockPos>,
}

pub(super) struct CachedEndPortalBucket {
    pub(super) bmin: [f32; 3],
    pub(super) bmax: [f32; 3],
    pub(super) packed_hash: u64,
    pub(super) portals: Vec<BlockPos>,
}

#[derive(Default)]
pub(super) struct CachedTeSpatialSnapshot {
    pub(super) key: (u64, usize, bool, usize, usize, bool),
    pub(super) world_revision: (u64, usize),
    pub(super) world_inputs: Vec<(BlockPos, u16, (u8, u8))>,
    pub(super) valid: bool,
    pub(super) buckets: Vec<CachedTeChunkBucket>,
    pub(super) lit: Option<super::render_tile_entities::RetainedTiles>,
    pub(super) retained_boxes_vis_key: u64,
    pub(super) retained_boxes_pack: Option<valkyria_render::RetainedEntityBoxPack>,
    pub(super) vis_bucket_scratch: Vec<usize>,
    pub(super) vis_box_bucket_scratch: Vec<usize>,
    pub(super) end_portal_buckets_sig: (usize, u64),
    pub(super) end_portal_buckets: Vec<CachedEndPortalBucket>,
    pub(super) vis_ep_full_buckets: Vec<usize>,
    pub(super) vis_end_portals_scratch: Vec<BlockPos>,
}

impl CachedTeSpatialSnapshot {
    pub(super) fn clear(&mut self) {
        self.valid = false;
        self.world_inputs.clear();
        self.buckets.clear();
        self.lit = None;
        self.retained_boxes_vis_key = 0;
        self.retained_boxes_pack = None;
        self.vis_bucket_scratch.clear();
        self.vis_box_bucket_scratch.clear();
        self.end_portal_buckets_sig = (usize::MAX, 0);
        self.end_portal_buckets.clear();
        self.vis_ep_full_buckets.clear();
        self.vis_end_portals_scratch.clear();
    }
}

#[derive(Clone)]
pub(super) struct CachedItemFrameMesh {
    pub(super) signature: u64,
    pub(super) border_verts: Vec<EntityVertex>,
    pub(super) border_indices: Vec<u32>,
    /// Prebuilt GPU-instanced static ItemFrame border `(mesh_id, instance)` (rendered via `extruded_item.wgsl` `BlockAtlas`).
    pub(super) border_gpu_mesh: Option<(u32, GpuExtrudedItemInstance)>,
    pub(super) mounted: Option<(EntityBatchTexture, Vec<EntityVertex>, Vec<u32>, bool, bool)>,
    /// Prebuilt GPU-instanced flat 2D mounted item `((mesh_id, is_block_atlas, enchanted), instance)`.
    pub(super) mounted_gpu_extruded: Option<((u32, bool, bool), GpuExtrudedItemInstance)>,
    pub(super) resolved_map_id: Option<i32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedArmorStandKey {
    pub(super) origin:[u32;3],
    pub(super) pos: [u32; 3],
    pub(super) yaw: u32,
    pub(super) invisible: bool,
    pub(super) bl: u8,
    pub(super) sl: u8,
    pub(super) ent_gen: u32,
    pub(super) meta_rev: u32,
    pub(super) equip_rev: u32,
    pub(super) uploaded_skins_len: u32,
}

#[derive(Clone)]
pub(super) struct CachedArmorStandGpu {
    pub(super) key: CachedArmorStandKey,
    pub(super) opaque_boxes: Vec<GpuEntityBoxInstance>,
    pub(super) custom_skin_boxes: Vec<(u64, bool, GpuEntityBoxInstance)>,
    pub(super) glint_boxes: Vec<GpuEntityBoxInstance>,
    pub(super) extruded: Vec<((u32, bool, bool), GpuExtrudedItemInstance)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedPlayerKey {
    pub(super) origin: [u32;3],
    pub(super) flash: u32,
    pub(super) pos: [u32; 3],
    pub(super) body_yaw: u32,
    pub(super) head_yaw: u32,
    pub(super) head_pitch: u32,
    pub(super) limb_swing: u32,
    pub(super) limb_swing_amt: u32,
    pub(super) flags: u8,
    pub(super) bl: u8,
    pub(super) sl: u8,
    pub(super) ent_gen: u32,
    pub(super) meta_rev: u32,
    pub(super) equip_rev: u32,
    pub(super) uploaded_skins_len: u32,
    pub(super) uploaded_capes_len: u32,
}

#[derive(Clone, Copy)]
pub(super) struct CachedChestplateArms {
    pub(super) color_u32: u32,
    pub(super) overlay_u32: u32,
    pub(super) tex_layer: u32,
    pub(super) leather_overlay_layer: Option<u32>,
    pub(super) has_glint: bool,
}

#[derive(Clone, Copy)]
pub(super) struct CachedPlayerHeldGpu {
    pub(super) bucket_key: (u32, bool, bool),
    pub(super) local_mat: glam::Mat4,
    pub(super) base_color: [f32; 4],
    pub(super) overlay_color: [f32; 4],
}

#[derive(Clone)]
pub(super) struct CachedPlayerGpu {
    pub(super) key: CachedPlayerKey,
    pub(super) static_opaque: Vec<GpuEntityBoxInstance>,
    pub(super) custom_head_boxes: Vec<(u64, bool, GpuEntityBoxInstance)>,
    pub(super) static_glint: Vec<GpuEntityBoxInstance>,
    pub(super) static_body_box_count: u8,
    pub(super) remote_skin: Option<(u64, bool)>,
    pub(super) arm_pose: valkyria_models::mobs::player::CachedPlayerArmPose,
    pub(super) chestplate_arms: Option<CachedChestplateArms>,
    pub(super) held_item: Option<CachedPlayerHeldGpu>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedMobKey {
    pub(super) origin:[u32;3],
    pub(super) mob_type: u8,
    pub(super) pos: [u32; 3],
    pub(super) body_yaw: u32,
    pub(super) head_yaw: u32,
    pub(super) head_pitch: u32,
    pub(super) limb_swing: u32,
    pub(super) limb_swing_amt: u32,
    pub(super) swing_progress: u32,
    pub(super) extra_f32: u32,
    pub(super) flags: u8, // bit 0: is_baby, bit 1: is_saddled
    pub(super) bl: u8,
    pub(super) sl: u8,
    pub(super) ent_gen: u32,
    pub(super) meta_rev: u32,
    pub(super) equip_rev: u32,
}

#[derive(Clone)]
pub(super) struct CachedMobCpuBatch {
    pub(super) texture: EntityBatchTexture,
    pub(super) verts: Vec<EntityVertex>,
    pub(super) indices: Vec<u32>,
    pub(super) bl: u8,
    pub(super) sl: u8,
    pub(super) translucent: bool,
    pub(super) fullbright: bool,
    pub(super) unshaded: bool,
    pub(super) additive: bool,
}

#[derive(Clone)]
pub(super) struct CachedMobGpu {
    pub(super) key: CachedMobKey,
    pub(super) opaque_boxes: Vec<GpuEntityBoxInstance>,
    pub(super) translucent_boxes: Vec<GpuEntityBoxInstance>,
    pub(super) cpu_batches: Vec<CachedMobCpuBatch>,
    pub(super) undead_arms: Option<valkyria_models::mobs::CachedUndeadArmPose>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedEntityShadowsKey {
    pub(super) origin:[u32;3],
    pub(super) world_ptr: usize,
    pub(super) content_version: u64,
    pub(super) chunks_len: usize,
    pub(super) has_sky: bool,
    pub(super) skylight_sub: u8,
    pub(super) entities_pos_ver: u64,
    pub(super) meta_ver: u64,
    pub(super) self_entity_id: i32,
    pub(super) show_self: bool,
    pub(super) self_pos: [u32; 3],
    pub(super) cam_pos: [u32; 3],
}

#[derive(Default)]
pub(super) struct CachedEntityShadows {
    pub(super) previous_eye: Option<[u32; 3]>,
    pub(super) patches: Vec<super::render_world_fx::ContactPatch>,
    pub(super) key: Option<CachedEntityShadowsKey>,
    pub(super) any_moving: bool,
    pub(super) last_partial_ticks: u32,
    pub(super) verts: Vec<ParticleVertex>,
    pub(super) indices: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedSkyDomeKey {
    pub(super) cam_pos: [u32; 3],
    pub(super) sky_rgb: [u32; 3],
    pub(super) fog_rgb: [u32; 3],
    pub(super) horizon_y: u32,
    pub(super) custom_sky: bool,
    pub(super) sunset_cel_bits: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedSkyCelKey {
    pub(super) cam_pos: [u32; 3],
    pub(super) celestial_angle: u32,
    pub(super) cel_alpha: u32,
    pub(super) moon_phase: u8,
}

#[derive(Default)]
pub(super) struct CachedStaticSkyState {
    pub(super) dome_key: Option<CachedSkyDomeKey>,
    pub(super) cel_key: Option<CachedSkyCelKey>,
    pub(super) bg_pv_scratch: Vec<ParticleVertex>,
    pub(super) bg_verts: Vec<LineVertex>,
    pub(super) bg_idx: Vec<u32>,
    pub(super) sky_void_verts: Vec<ParticleVertex>,
    pub(super) sky_void_idx: Vec<u32>,
    pub(super) sun_verts: Vec<ParticleVertex>,
    pub(super) sun_idx: Vec<u32>,
    pub(super) moon_verts: Vec<ParticleVertex>,
    pub(super) moon_idx: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedRaycastKey {
    pub(super) world_ptr: usize,
    pub(super) content_version: u64,
    pub(super) chunks_len: usize,
    pub(super) entities_pos_ver: u64,
    pub(super) gamemode: u8,
    pub(super) self_entity_id: i32,
    pub(super) mounted_vehicle: Option<i32>,
    pub(super) eye_bits: [u64; 3],
    pub(super) yaw_bits: u32,
    pub(super) pitch_bits: u32,
}

#[derive(Default)]
pub(super) struct CachedRaycastState {
    pub(super) last_key: Option<CachedRaycastKey>,
    pub(super) last_result: (
        Option<valkyria_world::BlockHit>,
        Option<valkyria_entities::EntityHit>,
    ),
    pub(super) grid_pos_ver: u64,
    pub(super) max_half_w: f64,
    pub(super) grid_buckets: valkyria_world::FastHashMap<(i32, i32), Vec<u32>>,
    pub(super) candidates_scratch: Vec<u32>,
}

/// Exact world + entity tick snapshot key for omnidirectional GPU-animated dropped items.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedDroppedItemsKey {
    pub(super) origin:[u32;3],
    pub(super) world_ptr: usize,
    pub(super) content_version: u64,
    pub(super) chunks_len: usize,
    pub(super) has_sky: bool,
    pub(super) entities_pos_ver: u64,
    pub(super) entities_tick_ver: u64,
    pub(super) meta_ver: u64,
}

/// Only tick-invariant inputs. Palette indices and lighting belong to the current frame.
#[derive(Clone, Copy)]
pub(super) struct MovingCube {
    pub(super) state: u16,
    pub(super) count: u8,
    pub(super) glint: bool,
    pub(super) hover: f32,
}

/// Static GPU instances and the ordered subset that still needs per-frame interpolation.
#[derive(Default)]
pub(super) struct CachedDroppedItemsState {
    pub(super) key: Option<CachedDroppedItemsKey>,
    pub(super) built_cam_pos: [f32; 3],
    pub(super) valid_radius_sq: f32,
    pub(super) uvs: Vec<GpuDroppedBlockUvSet>,
    pub(super) blocks: Vec<GpuDroppedBlockInstance>,
    pub(super) glint: Vec<GpuDroppedBlockInstance>,
    pub(super) uv_map: valkyria_world::FastHashMap<u16, (u16, u32, u32)>,
    pub(super) flat_scratch: ExtrudedBucketScratch,
    /// Dense slots in iteration order. Any insert, swap-remove or clear
    /// advances entities_pos_ver, and world replacement clears the cache key.
    pub(super) dynamic_item_slots: Vec<u32>,
    // Same order as dynamic_item_slots. Only data invariant through this tick.
    pub(super) dynamic_cubes: Vec<Option<MovingCube>>,
}

/// Invalidate stationary geometry on entity changes, resource uploads and world lighting updates.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedSteadyEntitiesKey {
    pub(super) world_ptr: usize,
    pub(super) content_version: u64,
    pub(super) chunks_len: usize,
    pub(super) has_sky: bool,
    pub(super) entities_pos_ver: u64,
    pub(super) entities_tick_ver: u64,
    pub(super) meta_ver: u64,
    pub(super) equip_ver: u64,
    pub(super) uploaded_skins_len: u32,
    pub(super) uploaded_capes_len: u32,
    pub(super) uploaded_maps_len: u32,
    pub(super) remote_skin_layers: bool,
    pub(super) gamemode: u8,
    pub(super) self_entity_id: i32,
    pub(super) has_riding: bool,
    pub(super) has_creeper_swell: bool,
    pub(super) has_golem_rose: bool,
    pub(super) has_saddled_pigs: bool,
    pub(super) items_handled_by_cache: bool,
}

#[derive(Clone, Copy)]
pub(super) struct CachedSteadyBreathingPlayer {
    pub(super) age_ticks: u32,
    pub(super) bl: u8,
    pub(super) sl: u8,
    pub(super) arm_pose: valkyria_models::mobs::player::CachedPlayerArmPose,
    pub(super) chestplate_arms: Option<CachedChestplateArms>,
    pub(super) held_item: Option<CachedPlayerHeldGpu>,
}

/// Reusable direct-mapped 64-slot dropped-item scratch tables stored in [`SessionCaches`]
/// to eliminate 4.1 KB of per-frame stack initialization when no dynamic dropped items exist.
pub(super) struct DroppedFastScratch {
    pub(super) uv_fast: [(u16, (u16, u32, u32)); 64],
    pub(super) flat_fast: [((i16, i16), (u32, bool, [f32; 4], [f32; 4])); 64],
}

impl Default for DroppedFastScratch {
    fn default() -> Self {
        Self {
            uv_fast: [(u16::MAX, (0, 0, 0)); 64],
            flat_fast: [((i16::MIN, i16::MIN), (0, false, [1.0; 4], [1.0; 4])); 64],
        }
    }
}

impl DroppedFastScratch {
    #[inline]
    pub(super) fn reset_uv(&mut self) {
        self.uv_fast.fill((u16::MAX, (0, 0, 0)));
    }

    #[inline]
    pub(super) fn reset_flat(&mut self) {
        self.flat_fast
            .fill(((i16::MIN, i16::MIN), (0, false, [1.0; 4], [1.0; 4])));
    }
}

#[derive(Clone)]
pub(super) struct CachedSteadyLitDynamic {
    pub(super) texture: EntityBatchTexture,
    pub(super) verts: Vec<EntityVertex>,
    pub(super) indices: Vec<u32>,
    pub(super) bl: u8,
    pub(super) sl: u8,
    pub(super) unshaded: bool,
    pub(super) enchanted: bool,
}

/// Exact pose inputs which can change during normal ticking without a
/// movement, metadata or equipment packet.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct RestPose {
    pub(super) yaw: u32,
    pub(super) head_yaw: u32,
    pub(super) body_yaw: u32,
    pub(super) pitch: u32,
    pub(super) limb: u32,
    pub(super) generation: u32,
    pub(super) metadata: u32,
}

/// Retain static boxes and lit meshes in separate packs across camera rotations.
/// Breathing arms and moving entities still update every frame.
#[derive(Default)]
pub(super) struct CachedSteadyEntitiesState {
    pub(super) rest_poses: Vec<RestPose>,
    // Model caches may now outlive their first visible frame. Only promote
    // models actually encountered by this tick's culled entity loop.
    pub(super) observed_at: (u64, u64),
    pub(super) observed: Vec<Option<i32>>,
    pub(super) classified: Vec<Option<i32>>,
    pub(super) last_seen_key: Option<CachedSteadyEntitiesKey>,
    pub(super) key: Option<CachedSteadyEntitiesKey>,
    pub(super) built_cam_pos: [f32; 3],
    pub(super) valid_radius_sq: f32,
    pub(super) static_box_pack: Option<valkyria_render::RetainedEntityBoxPack>,
    pub(super) static_translucent: Vec<GpuEntityBoxInstance>,
    pub(super) static_extruded: ExtrudedBucketScratch,
    pub(super) static_lit_pack: Option<valkyria_render::RetainedLitEntityPack>,
    pub(super) static_lit_dynamic: Vec<CachedSteadyLitDynamic>,
    pub(super) breathing_undead: Vec<(u32, valkyria_models::mobs::CachedUndeadArmPose)>,
    pub(super) breathing_players: Vec<CachedSteadyBreathingPlayer>,
    pub(super) breathing_skin_keys: Vec<u64>,
    /// Valid only for the entity store revision in the snapshot key.
    pub(super) dynamic_slots: Vec<u32>,
}

impl CachedSteadyEntitiesState {
    pub(super) fn clear(&mut self) {
        self.last_seen_key = None;
        self.rest_poses.clear();
        self.observed_at = (0, 0);
        self.observed.clear();
        self.classified.clear();
        self.key = None;
        self.static_box_pack = None;
        self.static_translucent.clear();
        self.static_extruded.clear_instances();
        self.static_extruded.active_order.clear();
        self.static_lit_pack = None;
        self.static_lit_dynamic.clear();
        self.breathing_undead.clear();
        self.breathing_players.clear();
        self.breathing_skin_keys.clear();
        self.dynamic_slots.clear();
    }
}

#[derive(Default)]
pub(super) struct MergedRetainedBoxCache {
    pub(super) versions: (u64, u64),
    pub(super) pack: Option<valkyria_render::RetainedEntityBoxPack>,
}

#[derive(Default)]
pub(super) struct MergedRetainedLitCache {
    pub(super) versions: (u64, u64),
    pub(super) pack: Option<valkyria_render::RetainedLitEntityPack>,
}
