//! Size the upload ring before writing anything that references its Vulkan buffer.
//! All dynamic vertex and index offsets use the same 16-byte alignment.

use super::retained::{FrameLinearArena, write_frame_slot_descriptors};
use super::{MAX_ENTITY_BOX_SSBO_WINDOW, VkFastRenderer, VkHotFrame};
use crate::{CameraUniform, EntityVertex, GlintUniform, NametagGlobalsUniform, ParticleGlobalsUniform, ParticleVertex};
use ash::vk;

type BufferOffset = (vk::Buffer, u64);

/// Each visibility rebuild advances `draws`, including camera-only changes.
/// The byte offset can still move between frames when optional camera uniforms
/// precede this allocation. Hi-Z may overwrite the commands in place.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct TerrainUpload {
    chunks: u64,
    draws: u64,
    offset: u64,
    bytes: u64,
}

impl TerrainUpload {
    fn reusable(self, previous: Option<Self>, writable: bool) -> bool {
        !writable && previous == Some(self)
    }
}

#[test]
fn terrain_upload_reuse_requires_the_same_read_only_range() {
    let key = TerrainUpload { chunks: 7, draws: 19, offset: 256, bytes: 320 };
    assert!(key.reusable(Some(key), false));
    assert!(!key.reusable(None, false));
    assert!(!key.reusable(Some(key), true));
    for changed in [
        TerrainUpload { chunks: 8, ..key },
        TerrainUpload { draws: 20, ..key },
        TerrainUpload { offset: 512, ..key },
        TerrainUpload { bytes: 300, ..key },
    ] {
        assert!(!key.reusable(Some(changed), false));
    }
}

#[cold]
pub(super) fn arena_full() -> String {
    "Vulkan frame exceeded its reserved upload arena".to_owned()
}

/// Only the previous use of this retired frame slot can supply unchanged
/// bytes. An intervening non-UI frame or arena growth drops this proof.
pub(super) struct UiUpload {
    offset: u64,
    runs: Vec<crate::ui_batcher::UiRun>,
}

impl FrameLinearArena {
    pub(super) fn alloc_ui(
        &mut self,
        frame: &VkHotFrame<'_>,
        previous: Option<UiUpload>,
    ) -> Result<Option<(BufferOffset, BufferOffset)>, String> {
        let vertices = frame.ui_dynamic_verts;
        let indices = frame.ui_dynamic_indices;
        if vertices.is_empty() || indices.is_empty() || frame.ui_runs.is_empty() {
            return self.alloc_mesh(vertices, indices);
        }
        let offset = super::align_up(self.cursor, 16);
        let mut upload = previous.unwrap_or_else(|| UiUpload { offset, runs: Vec::new() });
        if upload.offset != offset {
            upload.offset = offset;
            upload.runs.clear();
        }
        // Every run begins on a 16-byte boundary. Reserve unchanged runs in
        // place, without reading mapped memory or touching the next stream.
        const { assert!(size_of::<valkyria_ui::UiVertex>().is_multiple_of(16)) };
        let mut covered = 0;
        for (i, &run) in frame.ui_runs.iter().enumerate() {
            debug_assert_eq!(run.start, covered);
            let slice = &vertices[run.start..run.end];
            if run.unchanged(upload.runs.get(i)) {
                self.alloc_uninit(size_of_val(slice) as u64, 16)
            } else {
                self.alloc_slice(slice, 16)
            }.ok_or_else(arena_full)?;
            covered = run.end;
        }
        debug_assert_eq!(covered, vertices.len());
        let index = self.alloc_slice(indices, 16).ok_or_else(arena_full)?;
        upload.runs.clear();
        upload.runs.extend_from_slice(frame.ui_runs);
        self.ui_upload = Some(upload);
        Ok(Some(((self.buffer, offset), index)))
    }

    #[inline]
    pub(super) fn alloc_terrain_commands(
        &mut self,
        frame: &VkHotFrame<'_>,
        align: u64,
        previous: Option<TerrainUpload>,
        writable: bool,
    ) -> Result<Option<BufferOffset>, String> {
        if frame.indirect_cmds.is_empty() {
            return Ok(None);
        }
        let next = TerrainUpload {
            chunks: frame.chunks_version,
            draws: frame.terrain_draw_version,
            offset: super::align_up(self.cursor, align.max(16)),
            bytes: size_of_val(frame.indirect_cmds) as u64,
        };
        let loc = if next.reusable(previous, writable) {
            // Advance past the retained bytes so later streams cannot overlap.
            self.alloc_uninit(next.bytes, align)
        } else {
            self.alloc_slice(frame.indirect_cmds, align)
        }
        .ok_or_else(arena_full)?;
        debug_assert_eq!(loc.1, next.offset);
        self.terrain_upload = (!writable).then_some(next);
        Ok(Some(loc))
    }

    #[inline]
    pub(super) fn alloc_mesh<V: bytemuck::Pod>(
        &mut self,
        vertices: &[V],
        indices: &[u32],
    ) -> Result<Option<(BufferOffset, BufferOffset)>, String> {
        if vertices.is_empty() || indices.is_empty() {
            return Ok(None);
        }
        let v = self.alloc_slice(vertices, 16).ok_or_else(arena_full)?;
        let i = self.alloc_slice(indices, 16).ok_or_else(arena_full)?;
        Ok(Some((v, i)))
    }
}

// Fixed upper bound on the number of aligned writes, independent of geometry size.
// Includes both compact and in-place Hi-Z, and one upload per staging buffer.
fn fixed_bytes(ubo: u64, ssbo: u64, light_stride: u64) -> u64 {
    let uniforms = 7 * size_of::<CameraUniform>() + 4 * GlintUniform::BYTE_SIZE
        + size_of::<ParticleGlobalsUniform>() + size_of::<NametagGlobalsUniform>()
        + size_of::<crate::hiz::HizCullUniform>();
    let counts = size_of::<[u32; crate::hiz::MAX_HIZ_COMPACT_RANGES]>();
    // 14 uniforms + lights, 4 indirect/cull buffers + 5 instance buffers.
    // 32 vertex/index pairs cover the world, hand, overlays, book and doll.
    (uniforms + counts) as u64 + 14 * (ubo - 1) + (ubo.max(light_stride) - 1)
        + 9 * (ssbo - 1) + (32 * 2 + 5) * 15
}

#[inline]
fn stream_bytes(
    selection: Option<&[crate::LineVertex]>,
    texture_uploads: &[u8],
    index_resorts: &[u8],
) -> u64 {
    selection.map_or(0, |lines| size_of_val(lines) as u64)
        + texture_uploads.len() as u64 + index_resorts.len() as u64
}

#[test]
fn arena_covers_large_translucent_resort_with_shadows_and_selection() {
    use bytemuck::Zeroable;
    let shadows = vec![crate::DrawIndexedIndirectArgs::zeroed(); 32_769];
    let lines = [crate::LineVertex::zeroed(); 24];
    let pixels = [0; 1028];
    // Interleaved updates for 16- and 32-bit index slabs, far beyond the old 256 KiB slack.
    let indices = vec![0; 48 * 4097 * 6 * (2 + 4)];
    let prefix = fixed_bytes(256, 256, 256) + size_of_val(&shadows[..]) as u64;
    let streams = stream_bytes(Some(&lines), &pixels, &indices);
    let mut cursor = 0u64;
    for bytes in [size_of_val(&shadows[..]), size_of_val(&lines), pixels.len(), indices.len()] {
        cursor = cursor.next_multiple_of(16) + bytes as u64;
    }
    assert!(cursor > 7 * 1024 * 1024);
    assert!(required_bytes(prefix, streams) >= cursor);
    assert_eq!(stream_bytes(None, &[], &[]), 0);
}

// Dynamic descriptors are written once per buffer lifetime. Their ranges
// overlap in address space. Vulkan requires offset + range <= buffer size for
// each binding, so adding *all* four maxima wasted 7.25 MiB per frame slot.
// The prefix bounds the last dynamic storage write. Reserve enough to cover
// it twice (up to the largest supported range), letting the later mesh and
// staging streams reuse that space. A larger recycled arena also satisfies
// prefix + storage_window(capacity) <= capacity.
#[inline]
pub(super) fn storage_window(capacity: u64) -> u64 {
    (capacity / 2).min(MAX_ENTITY_BOX_SSBO_WINDOW)
}

#[inline]
fn required_bytes(prefix: u64, tail: u64) -> u64 {
    prefix + tail.max(prefix.min(MAX_ENTITY_BOX_SSBO_WINDOW))
}

#[test]
fn dynamic_windows_cover_instances_and_fit_at_every_slot_size() {
    use super::{MAX_DROPPED_BLOCK_SSBO_WINDOW, MAX_DROPPED_UV_SSBO_WINDOW, MAX_NAMETAG_SSBO_WINDOW};
    let mib = 1 << 20;
    for prefix in [1, 257, mib / 2, mib / 2 + 1, mib, 4 * mib, 4 * mib + 1, 13 * mib] {
        for tail in [0, 3 * mib, 19 * mib] {
            let need = required_bytes(prefix, tail);
            assert!(need >= prefix + tail);
            for capacity in [need, need.next_power_of_two(), 64 * mib] {
                let window = storage_window(capacity);
                assert!(prefix + window <= capacity);
                for limit in [MAX_ENTITY_BOX_SSBO_WINDOW, MAX_DROPPED_BLOCK_SSBO_WINDOW,
                    MAX_DROPPED_UV_SSBO_WINDOW, MAX_NAMETAG_SSBO_WINDOW] {
                    assert!(window.min(limit) >= prefix.min(limit));
                }
            }
        }
    }
    assert_eq!(required_bytes(128 * 1024, 8 * mib), 128 * 1024 + 8 * mib);
}

fn frame_bytes(frame: &VkHotFrame<'_>, ubo: u64, ssbo: u64) -> u64 {
    let mut box_and_tag_bytes = 0u64;
    if frame.gpu_box_total_count > 0 {
        box_and_tag_bytes += std::mem::size_of_val(frame.entity_boxes) as u64
            + std::mem::size_of_val(frame.entity_boxes_glint) as u64
            + std::mem::size_of_val(frame.entity_boxes_translucent) as u64;
    }
    if frame.dropped_block_total_count > 0 {
        box_and_tag_bytes += std::mem::size_of_val(frame.dropped_blocks) as u64
            + std::mem::size_of_val(frame.dropped_blocks_glint) as u64;
        box_and_tag_bytes += std::mem::size_of_val(frame.dropped_block_uvs) as u64;
    }
    if !frame.extruded_instances.is_empty() {
        box_and_tag_bytes += std::mem::size_of_val(frame.extruded_instances) as u64;
    }
    if !frame.nametag_anchors.is_empty() {
        box_and_tag_bytes += std::mem::size_of_val(frame.nametag_anchors) as u64;
    }
    // Keep in sync with record.rs through the last nametag anchor allocation.
    let prefix = fixed_bytes(ubo, ssbo, frame.entity_light_stride as u64)
        + box_and_tag_bytes
        + (std::mem::size_of_val(frame.indirect_cmds) as u64) * 2
        + std::mem::size_of_val(frame.shadow_indirect_cmds) as u64
        + frame.entity_light_bytes.len() as u64
        + std::mem::size_of_val(frame.indirect_bounds) as u64;
    let tail = stream_bytes(frame.selection_lines,
            frame.tex_copy_staging, frame.buf_copy_staging)
        + std::mem::size_of_val(frame.end_sky_verts) as u64
        + std::mem::size_of_val(frame.end_sky_indices) as u64
        + std::mem::size_of_val(frame.sky_backdrop_verts) as u64
        + std::mem::size_of_val(frame.sky_backdrop_indices) as u64
        + std::mem::size_of_val(frame.sun_verts) as u64
        + std::mem::size_of_val(frame.sun_indices) as u64
        + std::mem::size_of_val(frame.moon_verts) as u64
        + std::mem::size_of_val(frame.moon_indices) as u64
        + std::mem::size_of_val(frame.starfield_verts) as u64
        + std::mem::size_of_val(frame.starfield_indices) as u64
        + std::mem::size_of_val(frame.sky_void_verts) as u64
        + std::mem::size_of_val(frame.sky_void_indices) as u64
        + std::mem::size_of_val(frame.sky_world_verts) as u64
        + std::mem::size_of_val(frame.sky_world_indices) as u64
        + std::mem::size_of_val(frame.crack_verts) as u64
        + std::mem::size_of_val(frame.crack_indices) as u64
        // Shader packs also draw cracks through the particle pipeline.
        + (frame.crack_verts.len() * size_of::<ParticleVertex>()) as u64
        + std::mem::size_of_val(frame.crack_indices) as u64
        + (frame.lit_entity_total_verts * std::mem::size_of::<EntityVertex>()) as u64
        + (frame.lit_entity_total_indices * std::mem::size_of::<u32>()) as u64
        + std::mem::size_of_val(frame.cloud_dynamic_verts) as u64
        + std::mem::size_of_val(frame.cloud_dynamic_indices) as u64
        + std::mem::size_of_val(frame.particle_verts) as u64
        + std::mem::size_of_val(frame.particle_indices) as u64
        + std::mem::size_of_val(frame.particle_sheet_verts) as u64
        + std::mem::size_of_val(frame.particle_sheet_indices) as u64
        + std::mem::size_of_val(frame.particle_item_verts) as u64
        + std::mem::size_of_val(frame.particle_item_indices) as u64
        + std::mem::size_of_val(frame.particle_explosion_verts) as u64
        + std::mem::size_of_val(frame.particle_explosion_indices) as u64
        + std::mem::size_of_val(frame.particle_footstep_verts) as u64
        + std::mem::size_of_val(frame.particle_footstep_indices) as u64
        + std::mem::size_of_val(frame.shadow_verts) as u64
        + std::mem::size_of_val(frame.shadow_indices) as u64
        + std::mem::size_of_val(frame.weather_verts) as u64
        + std::mem::size_of_val(frame.weather_indices) as u64
        + std::mem::size_of_val(frame.snow_verts) as u64
        + std::mem::size_of_val(frame.snow_indices) as u64
        + std::mem::size_of_val(frame.world_border_verts) as u64
        + std::mem::size_of_val(frame.world_border_indices) as u64
        + std::mem::size_of_val(frame.debug_lines) as u64
        + std::mem::size_of_val(frame.fp_verts) as u64
        + std::mem::size_of_val(frame.fp_indices) as u64
        + std::mem::size_of_val(frame.fp_extra_verts) as u64
        + std::mem::size_of_val(frame.fp_extra_indices) as u64
        + std::mem::size_of_val(frame.fp_overlay_verts) as u64
        + std::mem::size_of_val(frame.fp_overlay_indices) as u64
        + std::mem::size_of_val(frame.pre_hud_dynamic_verts) as u64
        + std::mem::size_of_val(frame.pre_hud_dynamic_indices) as u64
        + std::mem::size_of_val(frame.ui_dynamic_verts) as u64
        + std::mem::size_of_val(frame.ui_dynamic_indices) as u64
        + frame.paper_doll.as_ref().map_or(0, |pd| {
            std::mem::size_of_val(pd.verts) as u64 + std::mem::size_of_val(pd.indices) as u64
        })
        + frame.gui_3d_book.as_ref().map_or(0, |bk| {
            std::mem::size_of_val(bk.verts) as u64 + std::mem::size_of_val(bk.indices) as u64
        })
        + std::mem::size_of_val(frame.post_doll_verts) as u64
        + std::mem::size_of_val(frame.post_doll_indices) as u64;
    required_bytes(prefix, tail)
}

impl VkFastRenderer {
    pub(super) fn reserve_frame_arena(&mut self, slot_idx: usize, frame: &VkHotFrame<'_>) -> Result<(), String> {
        let est_bytes = frame_bytes(frame, self.min_ubo_align, self.min_ssbo_align);
        if est_bytes > u32::MAX as u64 {
            return Err(format!("Vulkan frame needs {est_bytes} bytes, exceeding dynamic offset limits"));
        }
        if est_bytes > self.frames[slot_idx].arena.capacity {
            let new_cap = est_bytes.next_power_of_two();
            let new_arena = FrameLinearArena::new(&self.device, &self.mem_props, new_cap)?;
            // This slot's fence has retired. Invalidate even when Vulkan recycles
            // the numeric buffer handle after several resizes without culling.
            if let Some(hiz) = &self.hiz && let Ok(mut h) = hiz.lock() {
                h.forget_arena(slot_idx);
            }
            let slot = &mut self.frames[slot_idx];
            slot.foreground.invalidate();
            slot.arena = new_arena;
            write_frame_slot_descriptors(
                &self.device,
                &slot.arena,
                [
                    slot.camera_set, slot.entity_light_set, slot.glint_set,
                    slot.entity_box_set, slot.dropped_block_set, slot.nametag_set,
                ],
            );
            let g_info = [vk::DescriptorBufferInfo::default()
                .buffer(slot.arena.buffer)
                .offset(0)
                .range(std::mem::size_of::<ParticleGlobalsUniform>() as u64)];
            for &pset in &slot.particle_inst_sets {
                let write = [vk::WriteDescriptorSet::default()
                    .dst_set(pset)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                    .buffer_info(&g_info)];
                unsafe {
                    self.device.update_descriptor_sets(&write, &[]);
                }
            }
        }
        Ok(())
    }
}
