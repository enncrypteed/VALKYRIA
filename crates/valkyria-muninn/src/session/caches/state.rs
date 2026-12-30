//! Session-local GPU, UI and mesh caches and reusable per-frame scratch space.
//! Each field keeps its own borrow so independent render passes can overlap.
use super::*;
use crate::session::inventory_screens::CachedContainerScreen;
use valkyria_models::held_item_3d::ThirdPersonHeldItem;
use valkyria_world::FastHashMap;
use std::cell::RefCell;

#[derive(Default)]
pub(in crate::session) struct SessionCaches {
    pub(in crate::session) fancy_clouds: RefCell<CachedFancyCloudsState>,
    pub(in crate::session) lightmap_cpu: RefCell<CachedLightmapCpu>,
    pub(in crate::session) f3_overlay: RefCell<CachedF3Overlay>,
    pub(in crate::session) gpu_nametags: RefCell<CachedGpuNametags>,
    pub(in crate::session) tag_air: RefCell<crate::session::render_world_fx::TagAirGrid>,
    pub(in crate::session) shadow_blocks: RefCell<CachedShadowBlocks>,
    pub(in crate::session) particle_light_blocks: RefCell<CachedParticleLightBlocks>,
    pub(in crate::session) gpu_particles: RefCell<CachedGpuParticles>,
    pub(in crate::session) entity_light_blocks: RefCell<CachedEntityLightBlocks>,
    pub(in crate::session) inventory_screen: RefCell<CachedContainerScreen>,
    pub(in crate::session) chest_screen: RefCell<CachedContainerScreen>,
    pub(in crate::session) pause_screen: RefCell<CachedPauseScreen>,
    pub(in crate::session) creative_screen: RefCell<CachedContainerScreen>,
    pub(in crate::session) chat_screen: RefCell<CachedChatScreen>,
    pub(in crate::session) crafting_screen: RefCell<CachedContainerScreen>,
    pub(in crate::session) paper_doll: RefCell<CachedPaperDoll>,
    pub(in crate::session) hud_state: RefCell<CachedHudState>,
    pub(in crate::session) overlay_batches: RefCell<CachedOverlayBatches>,
    /// Map the FNV-1a hash of the encoded skull texture property to its skin UUID.
    pub(in crate::session) skull_b64_uuid: RefCell<FastHashMap<u64, Option<[u8; 16]>>>,
    /// Extruded sprite meshes keyed by atlas and base/overlay UVs.
    pub(in crate::session) extruded_items: RefCell<ExtrudedItemMeshCache>,
    /// Group instances by mesh, atlas and enchantment before flattening each frame.
    pub(in crate::session) scratch_extruded_buckets: RefCell<ExtrudedBucketScratch>,
    /// Atlas UVs and tint by item ID and damage.
    pub(in crate::session) third_person_item_visuals: RefCell<FastHashMap<(i16, i16), ThirdPersonHeldItem>>,
    /// Packed block state to dropped-block UVs, side tint and top tint.
    pub(in crate::session) dropped_block_uvs: RefCell<FastHashMap<u16, (GpuDroppedBlockUvSet, [f32; 4], [f32; 4])>>,
    /// Packed block state to six face UVs, top tint and side tint.
    pub(in crate::session) all_six_block_face_uvs: RefCell<FastHashMap<u16, (HeldBlockFaceUvs, [f32; 4], [f32; 4])>>,
    /// Dropped sprite UVs and tints. Dyed leather also depends on stack NBT.
    pub(in crate::session) dropped_item_visuals:
        RefCell<FastHashMap<(i16, i16), ([f32; 4], [f32; 4], Option<[f32; 4]>, [f32; 4])>>,
    /// Dropped mesh, atlas flag and layer colors by item ID and damage.
    pub(in crate::session) dropped_flat_gpu: RefCell<FastHashMap<(i16, i16), (u32, bool, [f32; 4], [f32; 4])>>,
    /// Held meshes also include the animation variant in the key.
    pub(in crate::session) tp_extruded_gpu: RefCell<FastHashMap<(i16, i16, u8), (u32, bool, [f32; 4], [f32; 4])>>,
    /// Map skin keys to their slots in this frame.
    pub(in crate::session) scratch_skin_key_to_slot: RefCell<FastHashMap<u64, u32>>,
    /// Deduplicate dropped block UVs and packed side/top colors by block state.
    pub(in crate::session) scratch_dropped_uv_palette_map: RefCell<FastHashMap<u16, (u16, u32, u32)>>,
    pub(in crate::session) scratch_dropped_fast: RefCell<DroppedFastScratch>,
    /// Scratch storage for coalescing opaque entity batches.
    pub(in crate::session) scratch_entity_batch_slots: RefCell<FastHashMap<OpaqueEntityBatchKey, usize>>,
    pub(in crate::session) scratch_unmerged_entity_batches: RefCell<Vec<LitEntityBatch>>,
    /// Static tile meshes keyed by block position and signature.
    pub(in crate::session) static_te_meshes: RefCell<FastHashMap<BlockPos, CachedStaticTeMesh>>,
    /// Group static tile entities by chunk for spatial culling.
    pub(in crate::session) te_spatial: RefCell<CachedTeSpatialSnapshot>,
    /// Frame borders and mounted meshes by entity ID.
    pub(in crate::session) item_frame_meshes: RefCell<FastHashMap<i32, CachedItemFrameMesh>>,
    /// Steady armor stand boxes and equipment by entity ID.
    pub(in crate::session) armor_stand_gpu: RefCell<FastHashMap<i32, CachedArmorStandGpu>>,
    /// Retain stationary players' bodies while interpolating arms and held items.
    pub(in crate::session) player_gpu: RefCell<FastHashMap<i32, CachedPlayerGpu>>,
    /// Retained mob boxes and additional lit features.
    pub(in crate::session) mob_gpu: RefCell<FastHashMap<i32, CachedMobGpu>>,
    /// Sky, sunset, void, sun and moon geometry.
    pub(in crate::session) static_sky: RefCell<CachedStaticSkyState>,
    /// Shadow geometry depends on entity and world revisions and camera position.
    pub(in crate::session) entity_shadows: RefCell<CachedEntityShadows>,
    /// Dropped items animated on the GPU between ticks.
    pub(in crate::session) dropped_items: RefCell<CachedDroppedItemsState>,
    /// Retained boxes and lit batches for stationary entities.
    pub(in crate::session) steady_entities: RefCell<CachedSteadyEntitiesState>,
    pub(in crate::session) merged_retained_boxes: RefCell<MergedRetainedBoxCache>,
    pub(in crate::session) merged_retained_lit: RefCell<MergedRetainedLitCache>,
    /// First-person mesh and sway state.
    pub(in crate::session) first_person_mesh: RefCell<CachedFirstPersonMesh>,
    /// Last raycast and lazily refreshed entity grid.
    pub(in crate::session) raycast: RefCell<CachedRaycastState>,
}

impl SessionCaches {
    pub(in crate::session) fn new() -> Self {
        Self {
            scratch_unmerged_entity_batches: RefCell::new(Vec::with_capacity(64)),
            ..Default::default()
        }
    }

    /// Rebuild meshes on either a world or atlas change.
    pub(in crate::session) fn invalidate_world_meshes(&mut self) {
        // Respawn replaces both entity stores and restarts their version counters.
        self.overlay_batches.get_mut().tab.key = None;
        self.static_te_meshes.get_mut().clear();
        self.te_spatial.get_mut().clear();
        *self.tag_air.get_mut() = Default::default();
        // Replacement worlds can reuse the address and restart revisions.
        // Invalidate the lookup keys, keeping the entry-generation counters.
        self.entity_light_blocks.get_mut().last_key = Default::default();
        self.particle_light_blocks.get_mut().last_key = Default::default();
        self.shadow_blocks.get_mut().last_key = Default::default();
        self.item_frame_meshes.get_mut().clear();
        self.armor_stand_gpu.get_mut().clear();
        self.player_gpu.get_mut().clear();
        self.mob_gpu.get_mut().clear();
        let sky = self.static_sky.get_mut();
        sky.dome_key = None;
        sky.cel_key = None;
        let rc = self.raycast.get_mut();
        rc.last_key = None;
        rc.grid_pos_ver = 0;
        let shadows = self.entity_shadows.get_mut();
        shadows.key = None;
        shadows.previous_eye = None;
        shadows.patches.clear();
        self.dropped_items.get_mut().key = None;
        self.steady_entities.get_mut().clear();
        let mb = self.merged_retained_boxes.get_mut();
        mb.versions = (0, 0);
        mb.pack = None;
        let ml = self.merged_retained_lit.get_mut();
        ml.versions = (0, 0);
        ml.pack = None;
    }

    /// A pack reload also invalidates cached texture coordinates, styled text and item models.
    pub(in crate::session) fn invalidate_resources(&mut self) {
        self.invalidate_world_meshes();
        {
            let h = self.hud_state.get_mut();
            h.key_hash = 0;
            h.state = None;
        }
        {
            let o = self.overlay_batches.get_mut();
            o.key_hash = 0;
            o.batches = None;
        }
        self.extruded_items.get_mut().clear_for_reload();
        self.scratch_extruded_buckets.get_mut().clear_all();
        self.third_person_item_visuals.get_mut().clear();
        self.dropped_block_uvs.get_mut().clear();
        self.all_six_block_face_uvs.get_mut().clear();
        self.dropped_item_visuals.get_mut().clear();
        self.dropped_flat_gpu.get_mut().clear();
        self.scratch_dropped_fast.get_mut().reset_flat();
        self.tp_extruded_gpu.get_mut().clear();
        self.inventory_screen.get_mut().key = None;
        self.chest_screen.get_mut().key = None;
        self.pause_screen.get_mut().key = None;
        self.creative_screen.get_mut().key = None;
        self.chat_screen.get_mut().key = None;
        self.crafting_screen.get_mut().key = None;
        self.first_person_mesh.get_mut().base_key = None;
    }
}
