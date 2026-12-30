//! Hi-Z visibility history. Consume each completed slot once and reject stale depth
//! when the scene, camera or pipeline has changed.

use super::{VkFastRenderer, VkHotFrame};

impl VkHotFrame<'_> {
    pub(super) fn terrain_depth_key(
        &self,
        has_hand: bool,
        separate_world: bool,
    ) -> Option<crate::hiz::TerrainDepthKey> {
        // Only opaque and cutout terrain may write to the cached depth.
        // On the resolve path the hand draws into a separate attachment.
        if (has_hand && !separate_world)
            || self.retained_entity_box_count != 0
            || self.gpu_box_total_count != 0
            || self.dropped_block_total_count != 0
            || !self.extruded_draws.is_empty()
            || !self.lit_entity_cmds.is_empty()
            || self.cloud_index_count != 0
            || !self.cloud_dynamic_indices.is_empty()
            || !self.tex_copies.is_empty()
            || !self.buf_copies.is_empty()
        {
            return None;
        }
        let [x, y, z, _] = self.camera_uniform.camera_pos;
        Some(crate::hiz::TerrainDepthKey {
            view_proj: self.camera_uniform.view_proj,
            camera: [x, y, z],
            chunks: self.chunks_version,
            draws: self.terrain_draw_version,
            min_section_y: self.world_min_section_y,
            hand_depth_range: has_hand,
        })
    }
}

impl VkFastRenderer {
    pub(super) fn consume_hiz_feedback(&mut self, slot_idx: usize) {
        // Self-tuning Hi-Z feedback: read ONE cached u32 (`culled_tris`) from `HOST_CACHED` RAM
        // (~2 ns, zero PCIe WC readback stall!). If Hi-Z culled below the break-even fraction
        // (15% vanilla / lightweight packs, 8% heavy forward-lit shaderpacks where depth STORE
        // is already free!), back off for 600 frames.
        if let Some((slot_vis_tris, was_cull)) = self.slot_hiz_cull_meta[slot_idx].take()
            && was_cull
            && !self.test_force_hiz
            && slot_vis_tris > 0
        {
            let min_pct: u64 = if self
                .shader_pack
                .as_ref()
                .is_some_and(|sp| sp.has_heavy_gbuffer())
            {
                8
            } else {
                15
            };
            if let Some(ref hiz_arc) = self.hiz
                && let Ok(mut h) = hiz_arc.lock()
            {
                let (_culled_cmds, culled_tris) = h.read_slot_cull_stats(slot_idx);
                if (culled_tris as u64) * 100 < slot_vis_tris * min_pct {
                    self.hiz_backoff_frames = 600;
                    self.hiz_active = false;
                    self.hiz_has_prev_frame = false;
                    h.invalidate();
                }
            }
        }
    }

    pub(super) fn plan_hiz(&mut self, frame: &VkHotFrame<'_>) -> (bool, bool) {
        // Adaptive Self-Tuning GPU Hi-Z Occlusion Culling auto-gate:
        // - Vanilla: engages on dense/occluded worlds (>= 750k tris, hysteresis >= 550k tris).
        // - OptiFine/Iris shaderpacks: `depthtex0` is ALREADY stored to `SHADER_READ_ONLY_OPTIMAL`
        //   every frame (`0 us` extra depth STORE cost!), so heavy forward-lit packs (Complementary,
        //   BSL, SEUS) engage at >= 150k tris and lightweight packs at >= 400k tris.
        // - Automatically backs off for 600 frames on open-sky / flat terrain with low cull ratio.
        // Oversized streams still draw normally, without a compute dispatch.
        let has_hiz_inputs = !frame.indirect_cmds.is_empty()
            && frame.indirect_bounds.len() == frame.indirect_cmds.len()
            && frame.indirect_cmds.len() <= self.max_hiz_commands as usize;
        let hiz_allowed_by_backoff = if self.test_force_hiz {
            true
        } else if self.hiz_backoff_frames > 0 {
            self.hiz_backoff_frames -= 1;
            false
        } else {
            true
        };
        #[cfg(test)]
        let hiz_not_disabled = !self.test_disable_hiz;
        #[cfg(not(test))]
        let hiz_not_disabled = true;
        let shader_active = self.shader_pack.is_some() && frame.shader_state.is_some();
        let heavy_shader = shader_active
            && self
                .shader_pack
                .as_ref()
                .is_some_and(|sp| sp.has_heavy_gbuffer());
        let (engage_tris, keep_tris) = if heavy_shader {
            (150_000u64, 100_000u64)
        } else if shader_active {
            (400_000u64, 300_000u64)
        } else {
            (750_000u64, 550_000u64)
        };
        // Hi-Z tests absolute world-space bounds against a previous matrix.
        // Never feed it a camera-local projection or reuse its old depth on return.
        let want_hiz = hiz_not_disabled
            && frame.camera_uniform.world_params[1..] == [0.;3]
            && self.hiz.is_some()
            && (shader_active || (frame.shader_state.is_none() && self.shader_pack.is_none()))
            && frame.paper_doll.is_none()
            && frame.gui_3d_book.is_none()
            && frame.supports_mdi
            && self.device_supports_mdi
            && has_hiz_inputs
            && hiz_allowed_by_backoff
            && (self.test_force_hiz
                || if self.hiz_active {
                    frame.visible_tris >= keep_tris
                } else {
                    frame.visible_tris >= engage_tris
                });
        if !want_hiz && self.hiz_active {
            self.hiz_has_prev_frame = false;
            if let Some(ref hiz_arc) = self.hiz
                && let Ok(mut h) = hiz_arc.lock()
            {
                h.invalidate();
            }
        }
        self.hiz_active = want_hiz;
        let cur_cam = frame.camera_uniform.camera_pos;
        let cur_vp = frame.camera_uniform.view_proj;
        let hiz_moved_or_rotated_fast = {
            let dx = cur_cam[0] - self.hiz_prev_cam_pos[0];
            let dy = cur_cam[1] - self.hiz_prev_cam_pos[1];
            let dz = cur_cam[2] - self.hiz_prev_cam_pos[2];
            let mut max_rot_d = 0.0f32;
            for c in 0..3 {
                for r in 0..3 {
                    let d = (cur_vp[c][r] - self.hiz_prev_cam_vp[c][r]).abs();
                    if d > max_rot_d {
                        max_rot_d = d;
                    }
                }
            }
            (dx * dx + dy * dy + dz * dz) > 0.0625 || max_rot_d > 0.035
        };
        let hiz_can_cull = want_hiz
            && self.hiz_has_prev_frame
            && !hiz_moved_or_rotated_fast
            && self.hiz_prev_chunks_version == frame.chunks_version;
        // A fast turn invalidates the previous view. Avoid paying to generate
        // depth on every unusable frame. Re-prime on the next eligible frame.
        if want_hiz && self.hiz_has_prev_frame && hiz_moved_or_rotated_fast
            && !self.test_force_hiz && !shader_active
        {
            return (false, false);
        }
        (want_hiz, hiz_can_cull)
    }
}

#[test]
fn resolved_world_keeps_hiz_history_and_feedback() {
    use crate::texture_upload::{fallback_gui_textures, fallback_render_resources};
    use crate::{Camera, FrameExtras, GpuState, LightmapParams, mc_yaw_pitch_to_camera, mesher};
    use valkyria_assets::BlockAtlas;
    use valkyria_core::ChunkPos;
    use valkyria_world::{ChunkColumn, ClientWorld};

    // FXAA takes the same world-depth path as F11 scaling while allowing readback.
    let atlas = BlockAtlas {
        rules: Default::default(),
        width: 64, height: 64, tile_size: 16, grid_cols: 4,
        rgba: vec![255; 64 * 64 * 4], tiles: Default::default(),
    };
    let resources = fallback_render_resources(atlas.clone(), fallback_gui_textures());
    let mut gpu = GpuState::new_offscreen(256, 144, &resources);
    let Some(vk) = gpu.vk_fast.as_mut() else { return };
    if vk.hiz.is_none() || !vk.device_supports_mdi || !gpu.supports_mdi || crate::hardware::weak_gpu_mode_env() {
        return;
    }
    vk.test_force_hiz = true;
    let supports_compaction = vk.device_supports_mdi_count;
    let mut world = ClientWorld::new();
    for z in [1, 3] {
        let pos = ChunkPos::new(0, z);
        let mut col = ChunkColumn::new(pos);
        for x in 0..16 {
            for y in 64..80 {
                col.set_block(x, y, 2, 1 << 4);
            }
        }
        world.chunks.insert(pos, col);
        gpu.upload_chunk(pos, &mesher::mesh_chunk(&world, pos, &atlas));
    }

    let (yaw, pitch) = mc_yaw_pitch_to_camera(0., 0.);
    let camera = Camera {
        pos: glam::DVec3::new(8., 72., 4.), yaw, pitch, fov_deg: 70.,
    };
    let mut frame = FrameExtras::default();
    frame.set_world_fxaa(true);
    gpu.fixed_elapsed_ms = Some(42_000);
    let mut first = None;
    // Exercise both layouts, including changing the layout on a retired slot.
    for (i, cull) in [false, true, true, true, true].into_iter().enumerate() {
        gpu.vk_fast.as_mut().unwrap().device_supports_mdi_count = supports_compaction && i < 3;
        let (_, pixels) = gpu.render_to_rgba_vk_fast(
            &camera, &frame, &atlas, Some(LightmapParams::overworld_noon(0.5)), [0., 1.], &[],
        ).unwrap();
        let vk = gpu.vk_fast.as_ref().unwrap();
        let (slot, _, _) = vk.last_hiz_cmds_loc.expect("Hi-Z commands");
        assert!(vk.hiz_has_prev_frame && vk.world_aa[slot].is_some());
        assert_eq!(vk.slot_hiz_cull_meta[slot], Some((gpu.last_vis_tris, cull)));
        assert_eq!(vk.hiz_prev_cam_pos, [8., 72., 4.]);
        if let Some(ref previous) = first {
            assert!(previous == &pixels, "Hi-Z changed visible pixels after the resolve");
        }
        first = Some(pixels);
    }
    gpu.vk_fast.as_mut().unwrap().device_supports_mdi_count = supports_compaction;
    let count = |gpu: &GpuState| {
        gpu.vk_fast.as_ref().unwrap().hiz.as_ref().unwrap().lock().unwrap().depth_builds
    };
    let builds = count(&gpu);
    assert!(builds > 0 && builds < 4, "static depth was rebuilt {builds} times");
    // A sub-threshold camera change can keep the visibility list but must
    // regenerate the depth pyramid. Compare against a fresh unculled frame.
    let moved = Camera { pos: camera.pos + glam::DVec3::new(0.01, 0., 0.), ..camera };
    let (_, pixels) = gpu.render_to_rgba_vk_fast(
        &moved, &frame, &atlas, Some(LightmapParams::overworld_noon(0.5)), [0., 1.], &[],
    ).unwrap();
    assert_eq!(count(&gpu), builds + 1);
    gpu.vk_fast.as_mut().unwrap().reset_world();
    let (_, reference) = gpu.render_to_rgba_vk_fast(
        &moved, &frame, &atlas, Some(LightmapParams::overworld_noon(0.5)), [0., 1.], &[],
    ).unwrap();
    assert_eq!(count(&gpu), builds + 2);
    assert!(pixels == reference, "stale depth after camera motion");
}
