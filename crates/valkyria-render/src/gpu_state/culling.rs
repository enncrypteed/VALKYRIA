//! Visibility BFS grid, conservative frustum/occlusion culling, shadow terrain culling, and translucent sorting.

use glam::{Vec3, Vec4};
use valkyria_core::ChunkPos;

use crate::camera::Frustum;
use crate::gpu_buffers::{
    ArenaSlice, ChunkGpuMesh, DrawIndexedIndirectArgs, QuadArenaSlice, SHARED_QUAD_IBUF_MAX_QUADS,
    VisibilityCacheKey, Y_MODE_COLUMN_LOCAL, camera_moved_past_threshold, chunk_coord_f32,
    pack_terrain_instance, select_nearest_visible_translucent_chunks_in_y_range,
};
use crate::hiz;
use crate::mesher::{self, MAX_TERRAIN_SECTIONS, SectionDrawMeta, SectionVisibility};
use crate::types::{MAX_RESORT_TRANSLUCENT_CHUNKS, TRANSLUCENT_RESORT_DIST_SQ};
use crate::vk_fast;

use super::GpuState;
use super::visibility_grid::{
    BAKED_COL_HAS_C, BAKED_COL_HAS_GC, BAKED_COL_HAS_GS, BAKED_COL_HAS_GT, BAKED_COL_HAS_S,
    BAKED_COL_HAS_TR, BAKED_COL_MULTI_SLAB, BakedCol, BakedDrawKey, BakedGtSec, BakedSec,
    ColumnValidity, DrawBounds, ReachCacheKey, ReachableCol, WindowColumn,
};

/// Compact 8-byte BFS queue node for `collect_visible_terrain_sections` (half the memory bandwidth
/// of unpacked `(i32, i32, i32, u8, u8)`, enabling zero-multiply neighbor stepping via `col_idx`).
#[derive(Clone, Copy)]
pub(crate) struct BfsNode {
    pub(crate) col_idx: u16,
    pub(crate) gx: u8,
    pub(crate) gz: u8,
    pub(crate) sy: u8,
    pub(crate) enter_raw: u8,
    pub(crate) dir_flags: u8,
    pub(crate) _pad: u8,
}

/// Packed section metadata avoids following pointers into chunk meshes during culling.
#[repr(C)]
#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct CompactBfsSection {
    pub(crate) bounds_min: [f32; 3],
    pub(crate) bounds_max: [f32; 3],
    pub(crate) visibility: u64,
    pub(crate) opaque_dir_bounds: [u32; 8],
    pub(crate) opaque_idx_off: u32,
    pub(crate) opaque_vert_off: i32,
    /// Index into `bfs_compact_cutouts`, or `u32::MAX` if this section has no cutout geometry.
    pub(crate) cutout_idx: u32,
    /// Index into `bfs_compact_greedy_solids`, or `u32::MAX` if none.
    pub(crate) greedy_solid_idx: u32,
    /// Index into `bfs_compact_greedy_cutouts`, or `u32::MAX` if none.
    pub(crate) greedy_cutout_idx: u32,
    /// Index into `bfs_compact_greedy_trans`, or `u32::MAX` if none.
    pub(crate) greedy_trans_idx: u32,
    /// Terrain arena slab index for opaque geometry, or `u16::MAX` if none.
    pub(crate) opaque_slab: u16,
    /// 7-bit mask of non-empty directional buckets (`opaque_dir_bounds[d + 1] > opaque_dir_bounds[d]`).
    pub(crate) opaque_nonempty_dirs: u8,
    /// `0..MAX_TERRAIN_SECTIONS` for section-local `1/2048`-block Y quantization;
    /// `Y_MODE_COLUMN_LOCAL` (`31`) for column-local `1/128`-block Y.
    pub(crate) y_mode: u8,
    /// Union of directional buckets contributing to any material pass.
    pub(super) used_dirs: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct CompactCutoutSection {
    pub(crate) dir_bounds: [u32; 8],
    pub(crate) idx_off: u32,
    pub(crate) vert_off: i32,
    pub(crate) slab: u16,
    pub(crate) nonempty_dirs: u8,
    pub(crate) _pad: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct CompactTransChunk {
    pub(crate) idx_count: u32,
    pub(crate) idx_offset: u32,
    pub(crate) vert_offset: i32,
    pub(crate) slab: u32,
    pub(crate) cx: i32,
    pub(crate) cz: i32,
}

/// Compact 8-byte record emitted by Pass 1 (pure L1 BFS) for Pass 2 (sequential MDI draw emission).
#[derive(Clone, Copy)]
pub(crate) struct BfsVisibleSec {
    pub(crate) sec_idx: u32,
    pub(crate) b_idx: u16,
    pub(crate) gx: u8,
    pub(crate) gz: u8,
}

/// Compile-time 128-entry lookup table mapping any 7-bit bridged directional mask (`0..128`)
/// directly to its maximally-coalesced `(lo, hi)` bucket runs (at most 4 runs, 512 bytes total!).
pub(crate) const DIR_RUN_TABLE: [(u8, [(u8, u8); 4]); 128] = {
    let mut tbl = [(0u8, [(0u8, 0u8); 4]); 128];
    let mut mask = 0usize;
    while mask < 128 {
        let mut m = mask as u32;
        let mut count = 0usize;
        let mut runs = [(0u8, 0u8); 4];
        while m != 0 {
            let lo = m.trailing_zeros() as usize;
            let run_len = (!(m >> lo)).trailing_zeros() as usize;
            let hi = lo + run_len;
            m &= !(((1u32 << run_len) - 1) << lo);
            runs[count] = (lo as u8, hi as u8);
            count += 1;
        }
        tbl[mask] = (count as u8, runs);
        mask += 1;
    }
    tbl
};

/// The visibility sweep emits adjacent draws from the same column. Copy each
/// near run straight into the upload lists, then append the deferred far runs
/// in source order. The Hi-Z bounds and draw commands must stay paired.
#[inline]
fn append_greedy_partition(
    cmds: &[DrawIndexedIndirectArgs],
    bounds: &[hiz::GpuCullBounds],
    out_cmds: &mut Vec<DrawIndexedIndirectArgs>,
    out_bounds: &mut Vec<hiz::GpuCullBounds>,
    far_runs: &mut Vec<std::ops::Range<usize>>,
    is_far: impl Fn(&hiz::GpuCullBounds) -> bool,
) -> usize {
    debug_assert_eq!(cmds.len(), bounds.len());
    debug_assert_eq!(out_cmds.len(), out_bounds.len());
    let start = out_cmds.len();
    far_runs.clear();
    let mut i = 0;
    while i < bounds.len() {
        let near_start = i;
        while i < bounds.len() && !is_far(&bounds[i]) {
            i += 1;
        }
        if i > near_start {
            out_cmds.extend_from_slice(&cmds[near_start..i]);
            out_bounds.extend_from_slice(&bounds[near_start..i]);
        }
        if i == bounds.len() {
            break;
        }
        let far_start = i;
        i += 1;
        while i < bounds.len() && is_far(&bounds[i]) {
            i += 1;
        }
        far_runs.push(far_start..i);
    }
    let near_count = out_cmds.len() - start;
    for run in far_runs.iter() {
        out_cmds.extend_from_slice(&cmds[run.clone()]);
        out_bounds.extend_from_slice(&bounds[run.clone()]);
    }
    near_count
}

#[test]
fn greedy_partition_preserves_draw_order_and_hiz_pairs() {
    let mut scratch = Vec::new();
    for len in 0..=10 {
        let cmds: Vec<_> = (0..len)
            .map(|i| DrawIndexedIndirectArgs {
                index_count: (i + 1) * 6,
                instance_count: 1,
                first_index: i * 6,
                base_vertex: i as i32 * 4,
                first_instance: i,
            })
            .collect();
        for mask in 0u32..1 << len {
            let bounds: Vec<_> = (0..len)
                .map(|i| hiz::GpuCullBounds {
                    bmin: [i as f32, 0.0, ((mask >> i) & 1) as f32],
                    bmax: [i as f32 + 1.0, 1.0, 2.0],
                    always_visible: i & 1,
                    _pad: 0,
                })
                .collect();
            // A previous slab already occupies the upload prefix.
            let mut out_cmds = cmds.clone();
            let mut out_bounds = bounds.clone();
            let near = append_greedy_partition(
                &cmds,
                &bounds,
                &mut out_cmds,
                &mut out_bounds,
                &mut scratch,
                |b| b.bmin[2] >= 1.0,
            );
            assert_eq!(near as u32, len - mask.count_ones());
            let mut order: Vec<_> = (0..len as usize).collect();
            order.sort_by_key(|i| (mask >> i) & 1);
            let expected = (0..len as usize).chain(order).collect::<Vec<_>>();
            assert_eq!(out_cmds.len(), expected.len());
            assert_eq!(out_bounds.len(), expected.len());
            for (dst, src) in expected.into_iter().enumerate() {
                assert_eq!(bytemuck::bytes_of(&out_cmds[dst]), bytemuck::bytes_of(&cmds[src]));
                assert_eq!(bytemuck::bytes_of(&out_bounds[dst]), bytemuck::bytes_of(&bounds[src]));
            }
        }
    }
}

impl super::visibility_grid::VisibilityGrid {
    /// A server may stream many more chunks than the chosen view distance.
    /// Keep a small moving disk in the original sparse traversal order, then
    /// sort just the visible candidates. Input order matters for distance ties.
    fn collect_window(
        &mut self,
        slots: &valkyria_world::FastHashMap<ChunkPos, u32>,
        origin: [i32; 2],
        cam: Vec3,
        frustum: &Frustum,
        max_dist_sq: f32,
        radius: i32,
    ) {
        let cam_x = chunk_coord_f32(cam.x);
        let cam_z = chunk_coord_f32(cam.z);
        if self.window_anchor.is_none() {
            self.window_map.clear();
            for cp in slots.keys() {
                let gx = (cp.x - self.grid_min_x) as usize;
                let gz = (cp.z - self.grid_min_z) as usize;
                self.window_map
                    .push(((gz * self.grid_w + gx) as u16, gx as u8, gz as u8));
            }
        }
        let covered = self
            .window_anchor
            .is_some_and(|[x, z, r]| cam_x.abs_diff(x) <= 1 && cam_z.abs_diff(z) <= 1 && r == radius);
        if !covered {
            self.window_cols.clear();
            for &(index, gx, gz) in &self.window_map {
                let x = self.grid_min_x + i32::from(gx);
                let z = self.grid_min_z + i32::from(gz);
                let dx = x.abs_diff(cam_x);
                let dz = z.abs_diff(cam_z);
                if dx.max(dz) > radius as u32 + 1 {
                    continue;
                }
                // Allow the eye anywhere in the anchor chunk and its eight
                // neighbors. Each axis can move 1.5 * 16 from the center.
                let a = (dx as i32 * 16 - 24).max(0);
                let b = (dz as i32 * 16 - 24).max(0);
                if a * a + b * b > radius * radius * 256 {
                    continue;
                }
                self.window_cols.push(WindowColumn {
                    index,
                    gx,
                    gz,
                    x: (x * 16 + 8) as f32,
                    z: (z * 16 + 8) as f32,
                });
            }
            self.window_anchor = Some([cam_x, cam_z, radius]);
        }
        let cy = Vec4::splat((self.min_section_y * 16 + self.section_count as i32 * 8) as f32);
        let ey = Vec4::splat((self.section_count * 8) as f32);
        self.window_order.clear();
        // Keep the arithmetic order of Frustum::intersects_aabb, with the
        // full-height column extents constant across every candidate.
        for (i, col) in self.window_cols.iter().enumerate() {
            let dx = col.x - cam.x;
            let dz = col.z - cam.z;
            let d2 = dx * dx + dz * dz;
            if d2 > max_dist_sq {
                continue;
            }
            let x = Vec4::splat(col.x);
            let z = Vec4::splat(col.z);
            let d0 = frustum.nx0 * x
                + frustum.ny0 * cy
                + frustum.nz0 * z
                + frustum.nw0
                + frustum.ax0 * 8.
                + frustum.ay0 * ey
                + frustum.az0 * 8.;
            if d0.cmplt(Vec4::ZERO).any() {
                continue;
            }
            let d1 = frustum.nx1 * x
                + frustum.ny1 * cy
                + frustum.nz1 * z
                + frustum.nw1
                + frustum.ax1 * 8.
                + frustum.ay1 * ey
                + frustum.az1 * 8.;
            if d1.cmplt(Vec4::ZERO).any() {
                continue;
            }
            self.window_order.push((d2, i as u32));
        }
        self.window_order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        self.visible_secs.clear();
        for &(_, i) in &self.window_order {
            let col = &self.window_cols[i as usize];
            let gx = (i32::from(col.gx) + self.grid_min_x - origin[0]) as u8;
            let gz = (i32::from(col.gz) + self.grid_min_z - origin[1]) as u8;
            let base = self.col_sec_base[col.index as usize];
            let count = self.has_geom_mask[col.index as usize].count_ones();
            for sec_idx in base..base + count {
                let sec = &self.compact_sections[sec_idx as usize];
                if frustum.intersects_aabb(Vec3::from(sec.bounds_min), Vec3::from(sec.bounds_max)) {
                    self.visible_secs.push(BfsVisibleSec {
                        sec_idx,
                        b_idx: col.index,
                        gx,
                        gz,
                    });
                }
            }
        }
    }

    /// Update a column without moving the packed records for every other chunk.
    /// Reuse the cached traversal only if connectivity and BFS order are unchanged.
    pub(super) fn try_replace_column(
        &mut self,
        version: u64,
        slot: u32,
        ch: &ChunkGpuMesh,
        min_sy: i32,
        max_sy: &mut i32,
    ) {
        if self.grid_version != version || self.grid_w == 0 || self.grid_d == 0 {
            return;
        }
        let x = ch.pos.x.wrapping_sub(self.grid_min_x) as usize;
        let z = ch.pos.z.wrapping_sub(self.grid_min_z) as usize;
        if x >= self.grid_w || z >= self.grid_d {
            return;
        }
        let idx = z * self.grid_w + x;
        let legacy_trans = ch.translucent.is_some() && ch.translucent_cpu.is_some();
        if self.chunk_slots[idx] != slot || legacy_trans != (self.col_trans[idx].idx_count != 0) {
            return;
        }
        let old_mask = self.has_geom_mask[idx];
        let mut new_mask = 0u32;
        let mut row = self.col_sec_base[idx] as usize;
        for (sy, sec) in ch.sections.iter().enumerate() {
            let was_present = old_mask & (1 << sy) != 0;
            new_mask |= (sec.has_geometry as u32) << sy;
            if sec.has_geometry != was_present {
                // Inserting or removing geometry within open air does not change any BFS path.
                if sec.visibility != SectionVisibility::ALL || (self.vis_kind[idx] >> (sy * 2)) & 3 != 0 {
                    return;
                }
                row += usize::from(was_present);
                continue;
            }
            if !sec.has_geometry {
                let kind = if sec.visibility == SectionVisibility::ALL {
                    0
                } else if sec.visibility == SectionVisibility::NONE {
                    1
                } else {
                    2
                };
                if kind > 1 || ((self.vis_kind[idx] >> (sy * 2)) & 3) != kind {
                    return;
                }
                continue;
            }
            let old = &self.compact_sections[row];
            if sec.visibility.0 != old.visibility
                || (sec.cutout_end > sec.cutout_start && ch.cutout.is_some())
                    != (old.cutout_idx != u32::MAX)
                || (sec.greedy_opaque_end > sec.greedy_opaque_start && ch.greedy_opaque.is_some())
                    != (old.greedy_solid_idx != u32::MAX)
                || (sec.greedy_cutout_end > sec.greedy_cutout_start && ch.greedy_cutout.is_some())
                    != (old.greedy_cutout_idx != u32::MAX)
                || (sec.greedy_trans_end > sec.greedy_trans_start && ch.greedy_trans.is_some())
                    != (old.greedy_trans_idx != u32::MAX)
            {
                return;
            }
            row += 1;
        }
        if new_mask == old_mask {
            self.store_column::<true>(idx, ch);
        } else if !self.patch_open_column(idx, ch, old_mask, new_mask, min_sy, max_sy) {
            return;
        }
        self.grid_version = version.wrapping_add(1);
        // Preserve the traversal. The replaced column still needs new draws
        // because its buffer addresses or face buckets can differ.
        if let Some(key) = &mut self.reach_key {
            key.chunks_version = self.grid_version;
        }
        if let (Some(key), Some(reach)) = (&mut self.baked_key, self.reach_key) {
            key.reach_key = reach;
            self.baked_validity[idx] = ColumnValidity::INVALID;
            self.baked_dirty = true;
        }
    }

    /// Repoint a column whose number of active sections changed without
    /// disturbing the order used by opaque draws and translucent tie breaking.
    fn patch_open_column(
        &mut self,
        idx: usize,
        ch: &ChunkGpuMesh,
        old_mask: u32,
        new_mask: u32,
        min_sy: i32,
        max_sy: &mut i32,
    ) -> bool {
        let Some(key) = self.reach_key else { return false };
        // A full grid rebuild reclaims the old compact rows and their material
        // records once stale rows are a fifth of the packed storage.
        if self.stale_sections * 5 >= self.compact_sections.len()
            || ch.max_nonempty_sy > i32::from(self.sampled_top)
            || ch.min_nonempty_sy < min_sy
        {
            return false;
        }
        let Some(ci) = self.reach_cols.iter().position(|c| usize::from(c.b_idx) == idx) else {
            return false;
        };
        let reached = self.reach_cols[ci].reached;
        // The traversal advances only outwards. A reached section at camera
        // height is therefore the first possible visit to this column.
        if (reached & old_mask & new_mask) & (1 << key.cam_sy) == 0 {
            return false;
        }
        // Recompute exact world heights from compact masks, avoiding a scan
        // through the heavyweight chunk and draw metadata.
        let mut world = new_mask;
        for m in [&self.has_geom_mask[..idx], &self.has_geom_mask[idx + 1..]] {
            world |= m.iter().copied().fold(0, |a, b| a | b);
        }
        if world.trailing_zeros() as i32 != min_sy {
            return false;
        }
        let top = 31 - world.leading_zeros() as i32;
        if self.min_section_y == 0 && (top < 16) != (*max_sy < 16) {
            return false;
        }
        *max_sy = top;
        // Any additional sky row lies above both the camera and all geometry.
        // Monotonic traversal cannot return from that row. Restrict later edits
        // to the original sampled band until the next complete traversal.
        let ceiling = (top + 1).max(key.cam_sy).min(self.section_count as i32 - 1);
        self.reach_key = Some(ReachCacheKey {
            sky_ceiling_sy: ceiling as u8,
            ..key
        });
        self.stale_sections += old_mask.count_ones() as usize;
        self.store_column::<false>(idx, ch);
        let rc = &mut self.reach_cols[ci];
        rc.sec_start = self.reach_sec_indices.len() as u32;
        let mut active = reached & new_mask;
        self.live_sections -= rc.sec_count as usize;
        rc.sec_count = active.count_ones() as u8;
        self.live_sections += rc.sec_count as usize;
        while active != 0 {
            let below = (1 << active.trailing_zeros()) - 1;
            self.reach_sec_indices
                .push(self.col_sec_base[idx] + (new_mask & below).count_ones());
            active &= active - 1;
        }
        true
    }

    fn store_column<const REPLACE: bool>(&mut self, idx: usize, ch: &ChunkGpuMesh) {
        fn store_layer(
            v: &mut Vec<CompactCutoutSection>,
            old: Option<u32>,
            item: CompactCutoutSection,
        ) -> u32 {
            if let Some(i) = old {
                v[i as usize] = item;
                i
            } else {
                let idx = v.len() as u32;
                v.push(item);
                idx
            }
        }
        #[inline]
        fn compute_nonempty_dirs(bounds: &[u32; 8]) -> u8 {
            let mut m = 0u8;
            for d in 0..7usize {
                if bounds[d + 1] > bounds[d] {
                    m |= 1u8 << d;
                }
            }
            m
        }
        if let Some(tr) = ch.translucent {
            self.col_trans[idx] = CompactTransChunk {
                idx_count: tr.idx_count,
                idx_offset: tr.idx_offset,
                vert_offset: tr.vert_offset as i32,
                slab: tr.slab as u32,
                cx: ch.pos.x,
                cz: ch.pos.z,
            };
        } else {
            self.col_trans[idx] = CompactTransChunk::default();
        }
        if !REPLACE {
            self.col_sec_base[idx] = self.compact_sections.len() as u32;
        }
        let mut section_idx = self.col_sec_base[idx] as usize;
        let mut geom_mask = 0u32;
        let mut dead_mask = 0u32;
        let mut vkind = 0u64;
        for (sy, sec) in ch.sections.iter().enumerate() {
            let k = if sec.visibility == SectionVisibility::ALL {
                0u64
            } else if sec.visibility == SectionVisibility::NONE {
                1u64
            } else {
                2u64
            };
            vkind |= k << (sy * 2);
            if sec.has_geometry {
                geom_mask |= 1u32 << sy;
                let old = REPLACE.then(|| self.compact_sections[section_idx]);
                let mut used_dirs = 0u8;
                let mut record_dirs = |bounds: &[u32; 8]| {
                    let dirs = compute_nonempty_dirs(bounds);
                    used_dirs |= dirs;
                    dirs
                };
                let (opaque_slab, opaque_idx_off, opaque_vert_off, opaque_nonempty_dirs) =
                    if sec.opaque_end > sec.opaque_start
                        && let Some(op) = ch.opaque
                    {
                        (
                            op.slab as u16,
                            op.idx_offset,
                            op.vert_offset as i32,
                            record_dirs(&sec.opaque_dir_bounds),
                        )
                    } else {
                        (u16::MAX, 0, 0, 0)
                    };
                let cutout_idx = if sec.cutout_end > sec.cutout_start
                    && let Some(cu) = ch.cutout
                {
                    store_layer(
                        &mut self.compact_cutouts,
                        old.map(|prev| prev.cutout_idx),
                        CompactCutoutSection {
                            dir_bounds: sec.cutout_dir_bounds,
                            idx_off: cu.idx_offset,
                            vert_off: cu.vert_offset as i32,
                            slab: cu.slab as u16,
                            nonempty_dirs: record_dirs(&sec.cutout_dir_bounds),
                            _pad: 0,
                        },
                    )
                } else {
                    u32::MAX
                };
                let greedy_solid_idx = if sec.greedy_opaque_end > sec.greedy_opaque_start
                    && let Some(gop) = ch.greedy_opaque
                {
                    store_layer(
                        &mut self.compact_greedy_solids,
                        old.map(|prev| prev.greedy_solid_idx),
                        CompactCutoutSection {
                            dir_bounds: sec.greedy_opaque_dir_bounds,
                            idx_off: gop.quad_offset,
                            vert_off: 0,
                            slab: gop.slab,
                            nonempty_dirs: record_dirs(&sec.greedy_opaque_dir_bounds),
                            _pad: 0,
                        },
                    )
                } else {
                    u32::MAX
                };
                let greedy_cutout_idx = if sec.greedy_cutout_end > sec.greedy_cutout_start
                    && let Some(gcu) = ch.greedy_cutout
                {
                    store_layer(
                        &mut self.compact_greedy_cutouts,
                        old.map(|prev| prev.greedy_cutout_idx),
                        CompactCutoutSection {
                            dir_bounds: sec.greedy_cutout_dir_bounds,
                            idx_off: gcu.quad_offset,
                            vert_off: 0,
                            slab: gcu.slab,
                            nonempty_dirs: record_dirs(&sec.greedy_cutout_dir_bounds),
                            _pad: 0,
                        },
                    )
                } else {
                    u32::MAX
                };
                let greedy_trans_idx = if sec.greedy_trans_end > sec.greedy_trans_start
                    && let Some(gtr) = ch.greedy_trans
                {
                    store_layer(
                        &mut self.compact_greedy_trans,
                        old.map(|prev| prev.greedy_trans_idx),
                        CompactCutoutSection {
                            dir_bounds: sec.greedy_trans_dir_bounds,
                            idx_off: gtr.quad_offset,
                            vert_off: 0,
                            slab: gtr.slab,
                            nonempty_dirs: record_dirs(&sec.greedy_trans_dir_bounds),
                            _pad: 0,
                        },
                    )
                } else {
                    u32::MAX
                };
                let section = CompactBfsSection {
                    bounds_min: sec.bounds_min,
                    bounds_max: sec.bounds_max,
                    visibility: sec.visibility.0,
                    opaque_dir_bounds: sec.opaque_dir_bounds,
                    opaque_idx_off,
                    opaque_vert_off,
                    cutout_idx,
                    greedy_solid_idx,
                    greedy_cutout_idx,
                    greedy_trans_idx,
                    opaque_slab,
                    opaque_nonempty_dirs,
                    used_dirs,
                    y_mode: if ch.has_populated_sections {
                        sy as u8
                    } else {
                        Y_MODE_COLUMN_LOCAL
                    },
                };
                if REPLACE {
                    self.compact_sections[section_idx] = section;
                } else {
                    self.compact_sections.push(section);
                }
                section_idx += 1;
            } else if k == 1 {
                dead_mask |= 1u32 << sy;
            }
        }
        self.has_walls[idx] = !ch.walls.is_empty();
        self.has_geom_mask[idx] = geom_mask;
        self.dead_sec_mask[idx] = dead_mask;
        self.vis_kind[idx] = vkind;
    }
}

impl GpuState {
    /// Rebuilds the cached flat 2D chunk-slot grid, world AABB chunk bounds, translucent slot list,
    /// and global `world_max_nonempty_sy` ONLY when chunks were loaded/unloaded/edited (`chunks_version`).
    pub(crate) fn rebuild_bfs_grid_if_needed(&mut self) {
        if self.visibility_grid.grid_version == self.chunks_version {
            return;
        }
        self.visibility_grid.grid_version = self.chunks_version;
        self.visibility_grid.window_anchor = None;
        self.visibility_grid.reach_key = None;
        self.visibility_grid.baked_key = None;
        self.translucent_slots.clear();
        if self.chunk_slot_map.is_empty() {
            self.visibility_grid.grid_w = 0;
            self.visibility_grid.grid_d = 0;
            self.world_max_nonempty_sy = -1;
            self.world_min_nonempty_sy = 0;
            return;
        }
        let mut min_cx = i32::MAX;
        let mut max_cx = i32::MIN;
        let mut min_cz = i32::MAX;
        let mut max_cz = i32::MIN;
        let mut max_sy = -1i32;
        let mut min_sy = MAX_TERRAIN_SECTIONS as i32;
        for (&cp, &slot) in &self.chunk_slot_map {
            min_cx = min_cx.min(cp.x);
            max_cx = max_cx.max(cp.x);
            min_cz = min_cz.min(cp.z);
            max_cz = max_cz.max(cp.z);
            if let Some(ch) = self.chunk_slots[slot as usize].as_ref() {
                max_sy = max_sy.max(ch.max_nonempty_sy);
                min_sy = min_sy.min(ch.min_nonempty_sy);
                if ch.translucent.is_some() && ch.translucent_cpu.is_some() {
                    self.translucent_slots.push(slot);
                }
            }
        }
        self.chunks_min_cx = min_cx;
        self.chunks_max_cx = max_cx;
        self.chunks_min_cz = min_cz;
        self.chunks_max_cz = max_cz;
        self.world_max_nonempty_sy = max_sy;
        self.world_min_nonempty_sy = if min_sy < MAX_TERRAIN_SECTIONS as i32 { min_sy } else { 0 };
        self.visibility_grid.min_section_y = self.world_min_section_y;
        self.visibility_grid.section_count =
            if self.world_min_section_y == 0 && max_sy < 16 {
                16
            } else {
                MAX_TERRAIN_SECTIONS
            };

        let span_x = (max_cx as i64 - min_cx as i64 + 1).max(0) as usize;
        let span_z = (max_cz as i64 - min_cz as i64 + 1).max(0) as usize;
        if span_x > 0 && span_z > 0 && span_x <= 128 && span_z <= 128 {
            let total = span_x * span_z;
            self.visibility_grid.chunk_slots.resize(total, u32::MAX);
            self.visibility_grid.chunk_slots[..total].fill(u32::MAX);
            self.visibility_grid.has_walls.clear();
            self.visibility_grid.has_walls.resize(total, false);
            self.visibility_grid.has_geom_mask.resize(total, 0);
            self.visibility_grid.has_geom_mask[..total].fill(0);
            self.visibility_grid.dead_sec_mask.resize(total, 0);
            self.visibility_grid.dead_sec_mask[..total].fill(0);
            self.visibility_grid.vis_kind.resize(total, 0);
            self.visibility_grid.vis_kind[..total].fill(0);
            self.visibility_grid.col_sec_base.resize(total, 0);
            self.visibility_grid.col_sec_base[..total].fill(0);
            self.visibility_grid.col_trans.resize(total, CompactTransChunk::default());
            self.visibility_grid.col_trans[..total].fill(CompactTransChunk::default());
            self.visibility_grid.compact_sections.clear();
            self.visibility_grid.stale_sections = 0;
            self.visibility_grid.compact_cutouts.clear();
            self.visibility_grid.compact_greedy_solids.clear();
            self.visibility_grid.compact_greedy_cutouts.clear();
            self.visibility_grid.compact_greedy_trans.clear();

            for (&cp, &slot) in &self.chunk_slot_map {
                let gx = (cp.x - min_cx) as usize;
                let gz = (cp.z - min_cz) as usize;
                let idx = gz * span_x + gx;
                self.visibility_grid.chunk_slots[idx] = slot;
            }
            // Pack compact sections in row-major `(gz, gx)` spatial order for optimal L2 prefetching.
            for idx in 0..total {
                let slot = self.visibility_grid.chunk_slots[idx];
                if slot == u32::MAX {
                    continue;
                }
                let Some(ch) = self.chunk_slots[slot as usize].as_ref() else {
                    continue;
                };
                self.visibility_grid.store_column::<false>(idx, ch);
            }
            self.visibility_grid.grid_min_x = min_cx;
            self.visibility_grid.grid_min_z = min_cz;
            self.visibility_grid.grid_w = span_x;
            self.visibility_grid.grid_d = span_z;
        } else {
            self.visibility_grid.grid_w = 0;
            self.visibility_grid.grid_d = 0;
        }
    }

    /// Traverse visible chunk sections and combine adjacent ranges per slab.
    /// Reuse the result while the camera and world visibility are unchanged.
    #[cfg(test)]
    pub(crate) fn collect_visible_terrain_sections(
        &mut self,
        cam_pos: Vec3,
        frustum: &Frustum,
        max_render_dist_blocks: Option<f32>,
    ) -> (usize, u64) {
        self.collect_visible_terrain_sections_inner(
            cam_pos,
            frustum,
            None,
            70.0,
            max_render_dist_blocks,
        )
    }

    pub(crate) fn collect_visible_terrain_sections_conservative(
        &mut self,
        cam_pos: Vec3,
        render_frustum: &Frustum,
        build_padded: impl FnOnce() -> Frustum,
        eff_fov: f32,
        max_render_dist_blocks: Option<f32>,
    ) -> (usize, u64) {
        if self.chunk_slot_map.is_empty() {
            return self.collect_visible_terrain_sections_inner(
                cam_pos,
                render_frustum,
                None,
                eff_fov,
                max_render_dist_blocks,
            );
        }
        let cam_sec = [
            chunk_coord_f32(cam_pos.x),
            chunk_coord_f32(cam_pos.y),
            chunk_coord_f32(cam_pos.z),
        ];
        let cull_dist_bits = max_render_dist_blocks.map_or(u32::MAX, f32::to_bits);
        let z_far_depth = self.compute_greedy_z_far_depth(eff_fov);
        let z_far_bits = z_far_depth.to_bits();
        if let Some(ref cached) = self.last_vis_cache
            && cached.matches_conservative(
                self.chunks_version,
                cam_sec,
                cam_pos,
                &render_frustum.planes,
                cull_dist_bits,
                z_far_bits,
                eff_fov,
            )
        {
            return (self.last_vis_chunks, self.last_vis_tris);
        }
        let padded = build_padded();
        self.collect_visible_terrain_sections_inner(
            cam_pos,
            render_frustum,
            Some(&padded),
            eff_fov,
            max_render_dist_blocks,
        )
    }

    #[inline]
    fn compute_greedy_z_far_depth(&self, eff_fov: f32) -> f32 {
        let tile_size = self.atlas_array_lut.tile_size;
        if tile_size == 0 || self.config.height == 0 {
            return f32::INFINITY;
        }
        let tan_half_y = (eff_fov.clamp(5.0, 170.0) * 0.5).to_radians().tan().max(0.01);
        let focal_px = (self.config.height as f32) * 0.5 / tan_half_y;
        let aspect = (self.config.width.max(1) as f32) / (self.config.height as f32);
        let edge_scale = (tan_half_y * aspect.max(1.0)).max(1.0);
        // Quantize to 0.5-block steps so tiny floating jitter never churns `z_far_bits`.
        ((focal_px * edge_scale / (tile_size as f32) + 4.0) * 2.0).ceil() * 0.5
    }

    pub(crate) fn collect_visible_terrain_sections_inner(
        &mut self,
        cam_pos: Vec3,
        render_frustum: &Frustum,
        padded_frustum: Option<&Frustum>,
        eff_fov: f32,
        max_render_dist_blocks: Option<f32>,
    ) -> (usize, u64) {
        if self.chunk_slot_map.is_empty() {
            self.visibility_grid.entity_visibility.clear_wall();
            self.indirect_cpu.clear();
            self.indirect_bounds_cpu.clear();
            self.greedy_solid_slab_draws.clear();
            self.greedy_solid_far_slab_draws.clear();
            self.solid_slab_draws.clear();
            self.greedy_cutout_slab_draws.clear();
            self.greedy_cutout_far_slab_draws.clear();
            self.cutout_slab_draws.clear();
            self.greedy_trans_slab_draws.clear();
            self.trans_slab_draws.clear();
            self.visible_trans_chunks.clear();
            self.visible_greedy_trans_secs.clear();
            self.last_vis_cache = None;
            self.last_vis_chunks = 0;
            self.last_vis_tris = 0;
            return (0, 0);
        }

        let is_padded = padded_frustum.is_some();
        let frustum = padded_frustum.unwrap_or(render_frustum);
        let dir_margin = if is_padded { 0.25_f32 } else { 0.0_f32 };
        let z_far_depth = self.compute_greedy_z_far_depth(eff_fov);
        let cam_sec = [
            chunk_coord_f32(cam_pos.x),
            chunk_coord_f32(cam_pos.y),
            chunk_coord_f32(cam_pos.z),
        ];
        let cache_key = VisibilityCacheKey {
            chunks_version: self.chunks_version,
            cam_sec,
            cam_pos: cam_pos.to_array(),
            cam_bits: [cam_pos.x.to_bits(), cam_pos.y.to_bits(), cam_pos.z.to_bits()],
            ref_planes: render_frustum.planes,
            plane_bits: std::array::from_fn(|i| {
                let p = render_frustum.planes[i];
                [p.x.to_bits(), p.y.to_bits(), p.z.to_bits(), p.w.to_bits()]
            }),
            cull_dist_bits: max_render_dist_blocks.map_or(u32::MAX, f32::to_bits),
            z_far_bits: z_far_depth.to_bits(),
            eff_fov,
            padded: is_padded,
        };
        if !is_padded
            && let Some(ref cached) = self.last_vis_cache
            && cached.matches_exact(&cache_key)
        {
            return (self.last_vis_chunks, self.last_vis_tris);
        }

        // A wall is valid only for the exact draw list that proved it.
        self.visibility_grid.entity_visibility.clear_wall();
        self.rebuild_bfs_grid_if_needed();

        let num_slabs = self.terrain_arena.slabs.len();
        let num_quad_slabs = self.quad_arena.slabs.len();
        if self.slab_solid_cmds.len() < num_slabs {
            self.slab_solid_cmds
                .resize_with(num_slabs, || Vec::with_capacity(512));
            self.slab_cutout_cmds
                .resize_with(num_slabs, || Vec::with_capacity(256));
            self.slab_solid_bounds
                .resize_with(num_slabs, || Vec::with_capacity(512));
            self.slab_cutout_bounds
                .resize_with(num_slabs, || Vec::with_capacity(256));
        }
        if self.slab_greedy_solid_cmds.len() < num_quad_slabs {
            self.slab_greedy_solid_cmds
                .resize_with(num_quad_slabs, || Vec::with_capacity(512));
            self.slab_greedy_cutout_cmds
                .resize_with(num_quad_slabs, || Vec::with_capacity(256));
            self.slab_greedy_solid_bounds
                .resize_with(num_quad_slabs, || Vec::with_capacity(512));
            self.slab_greedy_cutout_bounds
                .resize_with(num_quad_slabs, || Vec::with_capacity(256));
        }
        for s in 0..num_slabs {
            self.slab_solid_cmds[s].clear();
            self.slab_cutout_cmds[s].clear();
            self.slab_solid_bounds[s].clear();
            self.slab_cutout_bounds[s].clear();
        }
        for s in 0..num_quad_slabs {
            self.slab_greedy_solid_cmds[s].clear();
            self.slab_greedy_cutout_cmds[s].clear();
            self.slab_greedy_solid_bounds[s].clear();
            self.slab_greedy_cutout_bounds[s].clear();
        }
        self.indirect_cpu.clear();
        self.indirect_bounds_cpu.clear();
        self.greedy_solid_slab_draws.clear();
        self.greedy_solid_far_slab_draws.clear();
        self.solid_slab_draws.clear();
        self.greedy_cutout_slab_draws.clear();
        self.greedy_cutout_far_slab_draws.clear();
        self.cutout_slab_draws.clear();
        self.greedy_trans_slab_draws.clear();
        self.trans_slab_draws.clear();
        self.visible_trans_chunks.clear();
        self.visible_greedy_trans_secs.clear();
        self.visibility_grid.queue.clear();

        let min_sec_y = self.world_min_section_y;
        let sec_count = self.visibility_grid.section_count;
        let max_sec_idx = (sec_count as i32) - 1;
        let world_min_y = (min_sec_y * 16) as f32;
        let world_max_y = ((min_sec_y + sec_count as i32) * 16) as f32;

        let cam_cx = chunk_coord_f32(cam_pos.x);
        let cam_world_sy = chunk_coord_f32(cam_pos.y);
        let cam_sy = cam_world_sy - min_sec_y;
        let cam_cz = chunk_coord_f32(cam_pos.z);

        let max_dist_sq = max_render_dist_blocks.map(|d| {
            let padded = d + 32.0;
            padded * padded
        });
        let radius_chunks = max_render_dist_blocks
            .map(|d| ((d / 16.0).ceil() as i32 + 2).clamp(4, 62))
            .unwrap_or(62);

        let min_cx = self.chunks_min_cx.min(cam_cx);
        let max_cx = self.chunks_max_cx.max(cam_cx);
        let min_cz = self.chunks_min_cz.min(cam_cz);
        let max_cz = self.chunks_max_cz.max(cam_cz);
        let grid_min_x = min_cx.max(cam_cx - radius_chunks);
        let grid_max_x = max_cx.min(cam_cx + radius_chunks);
        let grid_min_z = min_cz.max(cam_cz - radius_chunks);
        let grid_max_z = max_cz.min(cam_cz + radius_chunks);

        let grid_w = (grid_max_x - grid_min_x + 1).max(0) as usize;
        let grid_d = (grid_max_z - grid_min_z + 1).max(0) as usize;
        let fits_bfs_grid = self.visibility_grid.grid_w > 0
            && grid_w > 0
            && grid_d > 0
            && grid_w <= 128
            && grid_d <= 128
            && min_cx >= grid_min_x
            && max_cx <= grid_max_x
            && min_cz >= grid_min_z
            && max_cz <= grid_max_z;

        // The clipped square includes every center inside the padded
        // distance circle. Leave unsupported radii and sparse maps on
        // the general scan. Chunk centers must be exactly representable.
        let window_dist = max_dist_sq.filter(|_| {
            !fits_bfs_grid
                && self.visibility_grid.grid_w > 0
                && max_render_dist_blocks.is_some_and(|d| (32.0..=960.0).contains(&d))
                && cam_pos.is_finite()
                && cam_pos.abs().max_element() < 33_554_432.0
        });
        let compact_grid = fits_bfs_grid || window_dist.is_some();

        let mut visible_chunks = 0usize;
        let mut visible_tris = 0u64;
        let mut used_baked_gt = false;

        #[inline(always)]
        fn make_section_cull_bounds(
            cam_pos: Vec3,
            cx: i32,
            cz: i32,
            _sy_i: i32,
            cam_cx: i32,
            _cam_sy: i32,
            cam_cz: i32,
            bmin: [f32; 3],
            bmax: [f32; 3],
            force_visible: bool,
        ) -> hiz::GpuCullBounds {
            // Protect the entire `3×16×3` vertical column neighborhood around the player (not just
            // `±1` in Y!) so flying high and looking steeply down never falsely Hi-Z culls ground
            // sections right beneath the camera.
            let always = force_visible
                || ((cx - cam_cx).abs() <= 1 && (cz - cam_cz).abs() <= 1)
                || (cam_pos.x >= bmin[0] - 1.5
                    && cam_pos.x <= bmax[0] + 1.5
                    && cam_pos.y >= bmin[1] - 1.5
                    && cam_pos.y <= bmax[1] + 1.5
                    && cam_pos.z >= bmin[2] - 1.5
                    && cam_pos.z <= bmax[2] + 1.5);
            hiz::GpuCullBounds {
                bmin,
                always_visible: u32::from(always),
                bmax,
                _pad: 0,
            }
        }

        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        fn push_indirect_span_raw(
            cmds: &mut Vec<DrawIndexedIndirectArgs>,
            bounds_out: &mut Vec<hiz::GpuCullBounds>,
            bounds: hiz::GpuCullBounds,
            idx_offset: u32,
            base_vertex: i32,
            first_instance: u32,
            local_start: u32,
            local_end: u32,
        ) {
            let first_index = idx_offset + local_start;
            let count = local_end - local_start;
            if let Some(last) = cmds.last_mut()
                && last.base_vertex == base_vertex
                && last.first_instance == first_instance
                && last.first_index + last.index_count == first_index
            {
                last.index_count += count;
            } else {
                cmds.push(DrawIndexedIndirectArgs {
                    index_count: count,
                    instance_count: 1,
                    first_index,
                    base_vertex,
                    first_instance,
                });
                bounds_out.push(bounds);
            }
        }

        #[inline]
        fn push_indirect_span(
            cmds: &mut Vec<DrawIndexedIndirectArgs>,
            bounds_out: &mut Vec<hiz::GpuCullBounds>,
            bounds: hiz::GpuCullBounds,
            slice: ArenaSlice,
            first_instance: u32,
            local_start: u32,
            local_end: u32,
        ) {
            push_indirect_span_raw(
                cmds,
                bounds_out,
                bounds,
                slice.idx_offset,
                slice.vert_offset as i32,
                first_instance,
                local_start,
                local_end,
            );
        }

        #[inline(always)]
        fn bounds_dir_mask(cam_pos: Vec3, bmin: [f32; 3], bmax: [f32; 3], margin: f32) -> u8 {
            // Slot order: 0=-Z, 1=-Y, 2=-X, 3=Unaligned, 4=+Y, 5=+Z, 6=+X
            u8::from(cam_pos.z - margin < bmax[2])
                | (u8::from(cam_pos.y - margin < bmax[1]) << 1)
                | (u8::from(cam_pos.x - margin < bmax[0]) << 2)
                | (1u8 << 3)
                | (u8::from(cam_pos.y + margin > bmin[1]) << 4)
                | (u8::from(cam_pos.z + margin > bmin[2]) << 5)
                | (u8::from(cam_pos.x + margin > bmin[0]) << 6)
        }

        #[inline]
        fn section_dir_mask(cam_pos: Vec3, sec: &SectionDrawMeta, margin: f32) -> u8 {
            bounds_dir_mask(cam_pos, sec.bounds_min, sec.bounds_max, margin)
        }

        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        fn push_directional_spans_fast(
            cmds: &mut Vec<DrawIndexedIndirectArgs>,
            bounds_out: &mut Vec<hiz::GpuCullBounds>,
            bounds: hiz::GpuCullBounds,
            idx_offset: u32,
            base_vertex: i32,
            first_instance: u32,
            dir_bounds: &[u32; 8],
            nonempty_dirs: u8,
            dir_mask: u8,
        ) -> u64 {
            if (dir_mask & nonempty_dirs) == 0 {
                return 0;
            }
            let bridged = (dir_mask | (!nonempty_dirs & 0x7F)) as usize;
            if bridged == 0x7F {
                let s = dir_bounds[0];
                let e = dir_bounds[7];
                if e > s {
                    push_indirect_span_raw(
                        cmds,
                        bounds_out,
                        bounds,
                        idx_offset,
                        base_vertex,
                        first_instance,
                        s,
                        e,
                    );
                    return ((e - s) / 3) as u64;
                }
                return 0;
            }
            let (run_count, runs) = DIR_RUN_TABLE[bridged];
            let mut tris = 0u64;
            let mut emitted_first = false;
            for i in 0..run_count as usize {
                let (lo, hi) = runs[i];
                let s = dir_bounds[lo as usize];
                let e = dir_bounds[hi as usize];
                if e > s {
                    let count = e - s;
                    tris += (count / 3) as u64;
                    if !emitted_first {
                        emitted_first = true;
                        push_indirect_span_raw(
                            cmds,
                            bounds_out,
                            bounds,
                            idx_offset,
                            base_vertex,
                            first_instance,
                            s,
                            e,
                        );
                    } else {
                        // Subsequent non-contiguous runs within the same section can never
                        // coalesce with the previous run: push directly with zero branches.
                        cmds.push(DrawIndexedIndirectArgs {
                            index_count: count,
                            instance_count: 1,
                            first_index: idx_offset + s,
                            base_vertex,
                            first_instance,
                        });
                        bounds_out.push(bounds);
                    }
                }
            }
            tris
        }

        #[inline]
        fn push_directional_spans(
            cmds: &mut Vec<DrawIndexedIndirectArgs>,
            bounds_out: &mut Vec<hiz::GpuCullBounds>,
            bounds: hiz::GpuCullBounds,
            slice: ArenaSlice,
            first_instance: u32,
            dir_bounds: &[u32; 8],
            dir_mask: u8,
        ) -> u64 {
            let mut tris = 0u64;
            let mut span_start = 0u32;
            let mut span_end = 0u32;
            for d in 0..7usize {
                if (dir_mask & (1u8 << d)) != 0 {
                    let s = dir_bounds[d];
                    let e = dir_bounds[d + 1];
                    if e > s {
                        if span_end == s && span_end > span_start {
                            span_end = e;
                        } else {
                            if span_end > span_start {
                                tris += ((span_end - span_start) / 3) as u64;
                                push_indirect_span(
                                    cmds,
                                    bounds_out,
                                    bounds,
                                    slice,
                                    first_instance,
                                    span_start,
                                    span_end,
                                );
                            }
                            span_start = s;
                            span_end = e;
                        }
                    }
                }
            }
            if span_end > span_start {
                tris += ((span_end - span_start) / 3) as u64;
                push_indirect_span(
                    cmds,
                    bounds_out,
                    bounds,
                    slice,
                    first_instance,
                    span_start,
                    span_end,
                );
            }
            tris
        }

        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        fn push_quad_span_raw(
            cmds: &mut Vec<DrawIndexedIndirectArgs>,
            bounds_out: &mut Vec<hiz::GpuCullBounds>,
            bounds: hiz::GpuCullBounds,
            quad_offset: u32,
            first_instance: u32,
            q_start: u32,
            q_end: u32,
            try_coalesce: bool,
        ) {
            let mut cur = q_start;
            let mut allow_merge = try_coalesce;
            while cur < q_end {
                let chunk = (q_end - cur).min(SHARED_QUAD_IBUF_MAX_QUADS);
                let base_vertex = ((quad_offset + cur) * 4) as i32;
                let count = chunk * 6;
                if allow_merge
                    && let Some(last) = cmds.last_mut()
                    && last.first_instance == first_instance
                    && {
                        let last_q = last.index_count / 6;
                        last.base_vertex + (last_q * 4) as i32 == base_vertex
                            && last_q + chunk <= SHARED_QUAD_IBUF_MAX_QUADS
                    }
                {
                    last.index_count += count;
                } else {
                    cmds.push(DrawIndexedIndirectArgs {
                        index_count: count,
                        instance_count: 1,
                        first_index: 0,
                        base_vertex,
                        first_instance,
                    });
                    bounds_out.push(bounds);
                }
                allow_merge = false;
                cur += chunk;
            }
        }

        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        fn push_directional_quad_spans_fast(
            cmds: &mut Vec<DrawIndexedIndirectArgs>,
            bounds_out: &mut Vec<hiz::GpuCullBounds>,
            bounds: hiz::GpuCullBounds,
            quad_offset: u32,
            first_instance: u32,
            dir_bounds: &[u32; 8],
            nonempty_dirs: u8,
            dir_mask: u8,
        ) -> u64 {
            if (dir_mask & nonempty_dirs) == 0 {
                return 0;
            }
            let bridged = (dir_mask | (!nonempty_dirs & 0x7F)) as usize;
            if bridged == 0x7F {
                let s = dir_bounds[0];
                let e = dir_bounds[7];
                if e > s {
                    push_quad_span_raw(cmds, bounds_out, bounds, quad_offset, first_instance, s, e, true);
                    return ((e - s) as u64) * 2;
                }
                return 0;
            }
            let (run_count, runs) = DIR_RUN_TABLE[bridged];
            let mut tris = 0u64;
            let mut emitted_first = false;
            for i in 0..run_count as usize {
                let (lo, hi) = runs[i];
                let s = dir_bounds[lo as usize];
                let e = dir_bounds[hi as usize];
                if e > s {
                    tris += ((e - s) as u64) * 2;
                    push_quad_span_raw(
                        cmds,
                        bounds_out,
                        bounds,
                        quad_offset,
                        first_instance,
                        s,
                        e,
                        !emitted_first,
                    );
                    emitted_first = true;
                }
            }
            tris
        }

        #[inline]
        fn push_directional_quad_spans(
            cmds: &mut Vec<DrawIndexedIndirectArgs>,
            bounds_out: &mut Vec<hiz::GpuCullBounds>,
            bounds: hiz::GpuCullBounds,
            slice: QuadArenaSlice,
            first_instance: u32,
            dir_bounds: &[u32; 8],
            dir_mask: u8,
        ) -> u64 {
            let mut tris = 0u64;
            let mut span_start = 0u32;
            let mut span_end = 0u32;
            for d in 0..7usize {
                if (dir_mask & (1u8 << d)) != 0 {
                    let s = dir_bounds[d];
                    let e = dir_bounds[d + 1];
                    if e > s {
                        if span_end == s && span_end > span_start {
                            span_end = e;
                        } else {
                            if span_end > span_start {
                                tris += ((span_end - span_start) as u64) * 2;
                                push_quad_span_raw(
                                    cmds,
                                    bounds_out,
                                    bounds,
                                    slice.quad_offset,
                                    first_instance,
                                    span_start,
                                    span_end,
                                    true,
                                );
                            }
                            span_start = s;
                            span_end = e;
                        }
                    }
                }
            }
            if span_end > span_start {
                tris += ((span_end - span_start) as u64) * 2;
                push_quad_span_raw(
                    cmds,
                    bounds_out,
                    bounds,
                    slice.quad_offset,
                    first_instance,
                    span_start,
                    span_end,
                    true,
                );
            }
            tris
        }

        if compact_grid {
            let total_cols = grid_w * grid_d;
            if self.visibility_grid.visited_col.len() < total_cols {
                self.visibility_grid.visited_col.resize(total_cols, 0);
            }
            if self.visibility_grid.col_vis_u8.len() < total_cols {
                self.visibility_grid.col_vis_u8.resize(total_cols, 0);
            }
            let bfs_total_cols = self.visibility_grid.grid_w * self.visibility_grid.grid_d;
            let seen_words = (bfs_total_cols + 63) >> 6;
            if self.visibility_grid.col_seen_bits.len() < seen_words {
                self.visibility_grid.col_seen_bits.resize(seen_words, 0);
            }

            let bfs_min_x = self.visibility_grid.grid_min_x;
            let bfs_min_z = self.visibility_grid.grid_min_z;
            let bfs_w = self.visibility_grid.grid_w;
            let bfs_d = self.visibility_grid.grid_d;
            let grid_matches_bfs = grid_min_x == bfs_min_x
                && grid_min_z == bfs_min_z
                && grid_w == bfs_w
                && grid_d == bfs_d;
            let world_max_sy = self.world_max_nonempty_sy;
            let world_min_sy = self.world_min_nonempty_sy;
            // Exact vertical sky-ceiling & void-floor bounds:
            // - Keep 1 open-air ceiling band above `world_max_sy` when camera is at/below peaks so
            //   rays can always pass over mountain ridges;
            // - When flying above `world_max_sy`, cap strictly at `cam_sy` (NOT `15`!) so BFS never
            //   wastes ~20 us/frame walking empty sky sections at Y = 128..255!
            let sky_ceiling_sy = if cam_sy <= world_max_sy {
                (world_max_sy + 1).clamp(0, max_sec_idx)
            } else {
                cam_sy.clamp(0, max_sec_idx)
            };
            let floor_sy = if cam_sy >= world_min_sy {
                world_min_sy.clamp(0, sky_ceiling_sy)
            } else {
                0
            };
            let sky_ceiling_u8 = sky_ceiling_sy as u8;
            let floor_sy_u8 = floor_sy as u8;
            let cam_gx_i = cam_cx - grid_min_x;
            let cam_gz_i = cam_cz - grid_min_z;

            let bfs_idx_for = |col_idx: usize, gx: u8, gz: u8| -> usize {
                if grid_matches_bfs {
                    col_idx
                } else {
                    let ox = grid_min_x + gx as i32 - bfs_min_x;
                    let oz = grid_min_z + gz as i32 - bfs_min_z;
                    if ox >= 0 && oz >= 0 && (ox as usize) < bfs_w && (oz as usize) < bfs_d {
                        (oz as usize) * bfs_w + (ox as usize)
                    } else {
                        usize::MAX
                    }
                }
            };

            if window_dist.is_none() && (0..sec_count as i32).contains(&cam_sy) {
                used_baked_gt = true;
                // FAST PATH (99.9% of gameplay & 100% of mouse-look rotation frames!):
                // Omnidirectional 360° `VisGraph` reachability from `(cam_cx, cam_sy, cam_cz)`
                // ONLY changes when the player crosses a 16-block section boundary or chunks edit,
                // NEVER on camera rotation/FOV change! Cache the front-to-back reachable column
                // list once, then every rotation frame is a ~2 µs AVX2 column sweep with ZERO BFS.
                let r_key = ReachCacheKey {
                    chunks_version: self.chunks_version,
                    cam_cx,
                    cam_sy,
                    cam_cz,
                    min_section_y: min_sec_y,
                    grid_min_x,
                    grid_min_z,
                    grid_w: grid_w as u16,
                    grid_d: grid_d as u16,
                    sky_ceiling_sy: sky_ceiling_u8,
                    floor_sy: floor_sy_u8,
                };
                if self.visibility_grid.reach_key != Some(r_key) {
                    if grid_matches_bfs {
                        self.visibility_grid.visited_col[..total_cols]
                            .copy_from_slice(&self.visibility_grid.dead_sec_mask[..total_cols]);
                    } else {
                        let vis_dst = &mut self.visibility_grid.visited_col[..total_cols];
                        for gz in 0..grid_d {
                            let oz = grid_min_z + gz as i32 - bfs_min_z;
                            let z_ok = oz >= 0 && (oz as usize) < bfs_d;
                            let row = gz * grid_w;
                            let bfs_row = (oz as usize).wrapping_mul(bfs_w);
                            for gx in 0..grid_w {
                                let c = row + gx;
                                vis_dst[c] = if z_ok {
                                    let ox = grid_min_x + gx as i32 - bfs_min_x;
                                    if ox >= 0 && (ox as usize) < bfs_w {
                                        self.visibility_grid.dead_sec_mask[bfs_row + ox as usize]
                                    } else {
                                        0
                                    }
                                } else {
                                    0
                                };
                            }
                        }
                    }
                    if self.visibility_grid.reach_col_geom_mask.len() < bfs_total_cols {
                        self.visibility_grid.reach_col_geom_mask.resize(bfs_total_cols, 0);
                    }
                    self.visibility_grid.reach_col_geom_mask[..bfs_total_cols].fill(0);
                    self.visibility_grid.reach_col_order.clear();
                    self.visibility_grid.reach_cols.clear();
                    self.visibility_grid.reach_sec_indices.clear();

                    let gx0 = cam_gx_i as usize;
                    let gz0 = cam_gz_i as usize;
                    let start_col = gz0 * grid_w + gx0;
                    self.visibility_grid.visited_col[start_col] |= 1u32 << (cam_sy as u32);
                    // The resident walk fills the same reach masks and discovery order
                    // directly. Leave the general queue empty if it succeeds.
                    if !grid_matches_bfs || !self.visibility_grid.walk_resident_grid(r_key, start_col) {
                        let max_bfs_nodes = total_cols * ((sky_ceiling_sy as usize) + 1);
                        if self.visibility_grid.queue.capacity() < max_bfs_nodes {
                            self.visibility_grid
                                .queue
                                .reserve(max_bfs_nodes - self.visibility_grid.queue.len());
                        }
                        self.visibility_grid.queue.push(BfsNode {
                            col_idx: start_col as u16,
                            gx: gx0 as u8,
                            gz: gz0 as u8,
                            sy: cam_sy as u8,
                            enter_raw: 0,
                            dir_flags: 0,
                            _pad: 0,
                        });
                    }

                    let max_gx = (grid_w - 1) as u8;
                    let max_gz = (grid_d - 1) as u8;
                    let visited: &mut [u32] = &mut self.visibility_grid.visited_col[..total_cols];
                    let has_geom_arr: &[u32] = &self.visibility_grid.has_geom_mask[..bfs_total_cols];
                    let vis_kind_arr: &[u64] = &self.visibility_grid.vis_kind[..bfs_total_cols];
                    let sec_base_arr: &[u32] = &self.visibility_grid.col_sec_base[..bfs_total_cols];
                    let compact_secs: &[CompactBfsSection] = &self.visibility_grid.compact_sections;
                    let chunk_slots_ref: &[Option<ChunkGpuMesh>] = &self.chunk_slots;
                    let bfs_slots_ref: &[u32] = &self.visibility_grid.chunk_slots;
                    let queue = &mut self.visibility_grid.queue;
                    let col_gmask = &mut self.visibility_grid.reach_col_geom_mask[..bfs_total_cols];
                    let col_order = &mut self.visibility_grid.reach_col_order;

                    macro_rules! push_omni_neighbor {
                        ($out_face:expr, $opp_p1:expr, $n_col:expr, $ngx:expr, $ngz:expr, $ny:expr, $n_ybit:expr, $dir_flags:expr) => {{
                            let nc: usize = $n_col;
                            let nyb: u32 = $n_ybit;
                            if (visited[nc] & nyb) == 0 {
                                visited[nc] |= nyb;
                                queue.push(BfsNode {
                                    col_idx: nc as u16,
                                    gx: $ngx,
                                    gz: $ngz,
                                    sy: $ny,
                                    enter_raw: $opp_p1,
                                    dir_flags: $dir_flags | (1u8 << $out_face),
                                    _pad: 0,
                                });
                            }
                        }};
                    }

                    let mut q_head = 0usize;
                    while q_head < queue.len() {
                        let node = queue[q_head];
                        q_head += 1;
                        let col_idx = node.col_idx as usize;
                        let gx = node.gx;
                        let gz = node.gz;
                        let sy = node.sy;
                        let enter_face_p1 = node.enter_raw;
                        let dir_flags = node.dir_flags;

                        let b_idx = bfs_idx_for(col_idx, gx, gz);
                        let (geom_mask, vkind) = if b_idx != usize::MAX {
                            (
                                has_geom_arr[b_idx],
                                (vis_kind_arr[b_idx] >> ((sy as u32) * 2)) & 3,
                            )
                        } else {
                            (0u32, 0u64)
                        };
                        let ybit = 1u32 << (sy as u32);
                        let has_geom = (geom_mask & ybit) != 0;

                        let vis_6: u8 = if has_geom {
                            if col_gmask[b_idx] == 0 {
                                col_order.push((col_idx as u16, b_idx as u16, gx, gz));
                            }
                            col_gmask[b_idx] |= ybit;
                            if enter_face_p1 == 0 || vkind == 0 {
                                0x3F
                            } else if vkind == 1 {
                                0
                            } else {
                                let sec_idx = sec_base_arr[b_idx] as usize
                                    + (geom_mask & (ybit - 1)).count_ones() as usize;
                                ((compact_secs[sec_idx].visibility
                                    >> (((enter_face_p1 - 1) as u32) * 6))
                                    as u8)
                                    & 0x3F
                            }
                        } else if enter_face_p1 == 0 || vkind == 0 {
                            0x3F
                        } else if vkind == 1 {
                            continue;
                        } else {
                            let slot = bfs_slots_ref[b_idx];
                            if let Some(chunk_gpu) = chunk_slots_ref[slot as usize].as_ref() {
                                let v = chunk_gpu.sections[sy as usize].visibility.0;
                                ((v >> (((enter_face_p1 - 1) as u32) * 6)) as u8) & 0x3F
                            } else {
                                0x3F
                            }
                        };

                        let blocked_by_dir = ((dir_flags & 0x15) << 1) | ((dir_flags & 0x2A) >> 1);
                        let mut bound_mask = 0x3Fu8;
                        if sy <= floor_sy_u8 {
                            bound_mask &= !0x01;
                        }
                        if sy >= sky_ceiling_u8 {
                            bound_mask &= !0x02;
                        }
                        if gz == 0 {
                            bound_mask &= !0x04;
                        }
                        if gz == max_gz {
                            bound_mask &= !0x08;
                        }
                        if gx == 0 {
                            bound_mask &= !0x10;
                        }
                        if gx == max_gx {
                            bound_mask &= !0x20;
                        }
                        let out_mask = vis_6 & !blocked_by_dir & bound_mask;
                        if out_mask == 0 {
                            continue;
                        }
                        if (out_mask & 0x01) != 0 {
                            push_omni_neighbor!(0u8, 2u8, col_idx, gx, gz, sy - 1, ybit >> 1, dir_flags);
                        }
                        if (out_mask & 0x02) != 0 {
                            push_omni_neighbor!(1u8, 1u8, col_idx, gx, gz, sy + 1, ybit << 1, dir_flags);
                        }
                        if (out_mask & 0x04) != 0 {
                            push_omni_neighbor!(2u8, 4u8, col_idx - grid_w, gx, gz - 1, sy, ybit, dir_flags);
                        }
                        if (out_mask & 0x08) != 0 {
                            push_omni_neighbor!(3u8, 3u8, col_idx + grid_w, gx, gz + 1, sy, ybit, dir_flags);
                        }
                        if (out_mask & 0x10) != 0 {
                            push_omni_neighbor!(4u8, 6u8, col_idx - 1, gx - 1, gz, sy, ybit, dir_flags);
                        }
                        if (out_mask & 0x20) != 0 {
                            push_omni_neighbor!(5u8, 5u8, col_idx + 1, gx + 1, gz, sy, ybit, dir_flags);
                        }
                    }

                    let reach_cols = &mut self.visibility_grid.reach_cols;
                    let reach_secs = &mut self.visibility_grid.reach_sec_indices;
                    for &(col_idx, b_idx, gx, gz) in col_order.iter() {
                        let bi = b_idx as usize;
                        let mut rmask = col_gmask[bi];
                        let geom_mask = has_geom_arr[bi];
                        let base = sec_base_arr[bi];
                        let sec_start = reach_secs.len() as u32;
                        while rmask != 0 {
                            let sy_i = rmask.trailing_zeros();
                            rmask &= rmask - 1;
                            let yb = 1u32 << sy_i;
                            let sidx = base + (geom_mask & (yb - 1)).count_ones();
                            reach_secs.push(sidx);
                        }
                        let sec_count = (reach_secs.len() as u32 - sec_start) as u8;
                        reach_cols.push(ReachableCol {
                            reached: visited[col_idx as usize],
                            sec_start,
                            col_idx,
                            b_idx,
                            gx,
                            gz,
                            sec_count,
                            _pad: 0,
                        });
                    }
                    self.visibility_grid.live_sections = reach_secs.len();
                    self.visibility_grid.sampled_top = sky_ceiling_u8;
                    self.visibility_grid.reach_key = Some(r_key);
                    self.visibility_grid.baked_col_vis_idx.clear();
                    self.visibility_grid.baked_col_vis_idx.extend(
                        reach_cols.iter().map(|rc| (rc.col_idx, rc.b_idx)),
                    );
                }

                // First check the intersection of valid camera positions across
                // reachable columns. Only a miss needs a per-column check.
                let b_key = BakedDrawKey {
                    reach_key: r_key,
                    dir_margin_bits: dir_margin.to_bits(),
                };
                let cam_arr = cam_pos.to_array();
                if let Some((patch, mut bounds)) =
                    self.visibility_grid.plan_draw_update(b_key, cam_arr)
                {
                    let dirty = &self.visibility_grid.dirty_columns;
                    let compact_secs: &[CompactBfsSection] = &self.visibility_grid.compact_sections;
                    let compact_cutouts: &[CompactCutoutSection] =
                        &self.visibility_grid.compact_cutouts;
                    let compact_greedy_solids: &[CompactCutoutSection] =
                        &self.visibility_grid.compact_greedy_solids;
                    let compact_greedy_cutouts: &[CompactCutoutSection] =
                        &self.visibility_grid.compact_greedy_cutouts;
                    let compact_greedy_trans: &[CompactCutoutSection] =
                        &self.visibility_grid.compact_greedy_trans;
                    let col_trans: &[CompactTransChunk] =
                        &self.visibility_grid.col_trans[..bfs_total_cols];
                    let reach_cols: &[ReachableCol] = &self.visibility_grid.reach_cols;
                    let reach_secs: &[u32] = &self.visibility_grid.reach_sec_indices;

                    #[inline(always)]
                    fn bake_quad_cmds_only(
                        cmds: &mut Vec<DrawIndexedIndirectArgs>,
                        quad_offset: u32,
                        first_instance: u32,
                        dir_bounds: &[u32; 8],
                        nonempty_dirs: u8,
                        dir_mask: u8,
                    ) -> u32 {
                        if (dir_mask & nonempty_dirs) == 0 {
                            return 0;
                        }
                        let mut push_range = |s: u32, e: u32| {
                            let mut cur = s;
                            while cur < e {
                                let chunk = (e - cur).min(SHARED_QUAD_IBUF_MAX_QUADS);
                                cmds.push(DrawIndexedIndirectArgs {
                                    index_count: chunk * 6,
                                    instance_count: 1,
                                    first_index: 0,
                                    base_vertex: ((quad_offset + cur) * 4) as i32,
                                    first_instance,
                                });
                                cur += chunk;
                            }
                        };
                        let bridged = (dir_mask | (!nonempty_dirs & 0x7F)) as usize;
                        if bridged == 0x7F {
                            let s = dir_bounds[0];
                            let e = dir_bounds[7];
                            if e > s {
                                push_range(s, e);
                                return (e - s) * 2;
                            }
                            return 0;
                        }
                        let (run_count, runs) = DIR_RUN_TABLE[bridged];
                        let mut tris = 0u32;
                        for i in 0..run_count as usize {
                            let (lo, hi) = runs[i];
                            let s = dir_bounds[lo as usize];
                            let e = dir_bounds[hi as usize];
                            if e > s {
                                tris += (e - s) * 2;
                                push_range(s, e);
                            }
                        }
                        tris
                    }

                    #[inline(always)]
                    #[allow(clippy::too_many_arguments)]
                    fn bake_quad_spans(
                        cmds: &mut Vec<DrawIndexedIndirectArgs>,
                        bounds_out: &mut Vec<hiz::GpuCullBounds>,
                        bounds: hiz::GpuCullBounds,
                        quad_offset: u32,
                        first_instance: u32,
                        dir_bounds: &[u32; 8],
                        nonempty_dirs: u8,
                        dir_mask: u8,
                    ) -> u32 {
                        if (dir_mask & nonempty_dirs) == 0 {
                            return 0;
                        }
                        let bridged = (dir_mask | (!nonempty_dirs & 0x7F)) as usize;
                        if bridged == 0x7F {
                            let s = dir_bounds[0];
                            let e = dir_bounds[7];
                            if e > s {
                                push_quad_span_raw(
                                    cmds,
                                    bounds_out,
                                    bounds,
                                    quad_offset,
                                    first_instance,
                                    s,
                                    e,
                                    false,
                                );
                                return (e - s) * 2;
                            }
                            return 0;
                        }
                        let (run_count, runs) = DIR_RUN_TABLE[bridged];
                        let mut tris = 0u32;
                        for i in 0..run_count as usize {
                            let (lo, hi) = runs[i];
                            let s = dir_bounds[lo as usize];
                            let e = dir_bounds[hi as usize];
                            if e > s {
                                tris += (e - s) * 2;
                                push_quad_span_raw(
                                    cmds,
                                    bounds_out,
                                    bounds,
                                    quad_offset,
                                    first_instance,
                                    s,
                                    e,
                                    false,
                                );
                            }
                        }
                        tris
                    }

                    #[inline(always)]
                    #[allow(clippy::too_many_arguments)]
                    fn bake_legacy_spans(
                        cmds: &mut Vec<DrawIndexedIndirectArgs>,
                        bounds_out: &mut Vec<hiz::GpuCullBounds>,
                        bounds: hiz::GpuCullBounds,
                        idx_offset: u32,
                        base_vertex: i32,
                        first_instance: u32,
                        dir_bounds: &[u32; 8],
                        nonempty_dirs: u8,
                        dir_mask: u8,
                    ) -> u32 {
                        if (dir_mask & nonempty_dirs) == 0 {
                            return 0;
                        }
                        let bridged = (dir_mask | (!nonempty_dirs & 0x7F)) as usize;
                        if bridged == 0x7F {
                            let s = dir_bounds[0];
                            let e = dir_bounds[7];
                            if e > s {
                                let count = e - s;
                                cmds.push(DrawIndexedIndirectArgs {
                                    index_count: count,
                                    instance_count: 1,
                                    first_index: idx_offset + s,
                                    base_vertex,
                                    first_instance,
                                });
                                bounds_out.push(bounds);
                                return count / 3;
                            }
                            return 0;
                        }
                        let (run_count, runs) = DIR_RUN_TABLE[bridged];
                        let mut idx_sum = 0u32;
                        for i in 0..run_count as usize {
                            let (lo, hi) = runs[i];
                            let s = dir_bounds[lo as usize];
                            let e = dir_bounds[hi as usize];
                            if e > s {
                                let count = e - s;
                                idx_sum += count;
                                cmds.push(DrawIndexedIndirectArgs {
                                    index_count: count,
                                    instance_count: 1,
                                    first_index: idx_offset + s,
                                    base_vertex,
                                    first_instance,
                                });
                                bounds_out.push(bounds);
                            }
                        }
                        idx_sum / 3
                    }

                    let count = if patch { dirty.len() } else { reach_cols.len() };
                    let columns = (0..count).map(|i| if patch { dirty[i] as usize } else { i });
                    for ci in columns {
                        let rc = reach_cols[ci];
                        let cx = grid_min_x + rc.gx as i32;
                        let cz = grid_min_z + rc.gz as i32;
                        let near_col = (cx - cam_cx).abs() <= 1 && (cz - cam_cz).abs() <= 1;
                        let mask = rc.reached & self.visibility_grid.has_geom_mask[rc.b_idx as usize];
                        let validity = &mut self.visibility_grid.baked_validity[rc.b_idx as usize];
                        let mut column_bounds = DrawBounds::EMPTY;
                        let s0 = rc.sec_start as usize;
                        let s1 = s0 + rc.sec_count as usize;
                        let sec_start = self.visibility_grid.baked_secs.len() as u32;
                        let col_gs_start = self.visibility_grid.baked_gs_cmds.len() as u32;
                        let col_s_start = self.visibility_grid.baked_s_cmds.len() as u32;
                        let col_gc_start = self.visibility_grid.baked_gc_cmds.len() as u32;
                        let col_c_start = self.visibility_grid.baked_c_cmds.len() as u32;
                        let col_gt_start = self.visibility_grid.baked_gt_secs.len() as u32;
                        let mut col_gs_slab: u16 = u16::MAX;
                        let mut col_s_slab: u16 = u16::MAX;
                        let mut col_gc_slab: u16 = u16::MAX;
                        let mut col_c_slab: u16 = u16::MAX;
                        let mut multi_slab = false;
                        let mut col_tris = 0u32;

                        for &sec_idx in &reach_secs[s0..s1] {
                            let sec = &compact_secs[sec_idx as usize];
                            let maybe_close = !near_col
                                && sec.y_mode < Y_MODE_COLUMN_LOCAL
                                && (sec.bounds_min[0] - 1.5 < ((cx - 1) * 16) as f32
                                    || sec.bounds_max[0] + 1.5 >= ((cx + 2) * 16) as f32
                                    || sec.bounds_min[2] - 1.5 < ((cz - 1) * 16) as f32
                                    || sec.bounds_max[2] + 1.5 >= ((cz + 2) * 16) as f32);
                            let first_instance =
                                pack_terrain_instance(cx, cz, cam_cx, cam_cz, sec.y_mode);
                            let dir_mask = bounds_dir_mask(
                                cam_pos,
                                sec.bounds_min,
                                sec.bounds_max,
                                dir_margin,
                            );
                            column_bounds.restrict(sec, dir_mask, dir_margin, maybe_close, cam_arr);
                            let cull_bounds = make_section_cull_bounds(
                                cam_pos,
                                cx,
                                cz,
                                if sec.y_mode < Y_MODE_COLUMN_LOCAL {
                                    sec.y_mode as i32
                                } else {
                                    cam_sy
                                },
                                cam_cx,
                                cam_sy,
                                cam_cz,
                                sec.bounds_min,
                                sec.bounds_max,
                                sec.y_mode >= Y_MODE_COLUMN_LOCAL,
                            );
                            let mut sec_tris = 0u32;

                            let gs_start = self.visibility_grid.baked_gs_cmds.len() as u32;
                            let mut gs_slab = u16::MAX;
                            if sec.greedy_solid_idx != u32::MAX {
                                let gop = &compact_greedy_solids[sec.greedy_solid_idx as usize];
                                sec_tris += bake_quad_spans(
                                    &mut self.visibility_grid.baked_gs_cmds,
                                    &mut self.visibility_grid.baked_gs_bounds,
                                    cull_bounds,
                                    gop.idx_off,
                                    first_instance,
                                    &gop.dir_bounds,
                                    gop.nonempty_dirs,
                                    dir_mask,
                                );
                                if self.visibility_grid.baked_gs_cmds.len() as u32 > gs_start {
                                    gs_slab = gop.slab;
                                    if col_gs_slab == u16::MAX {
                                        col_gs_slab = gs_slab;
                                    } else if col_gs_slab != gs_slab {
                                        multi_slab = true;
                                    }
                                    if gs_slab >= 254 {
                                        multi_slab = true;
                                    }
                                }
                            }
                            let gs_len = (self.visibility_grid.baked_gs_cmds.len() as u32 - gs_start) as u8;

                            let s_start = self.visibility_grid.baked_s_cmds.len() as u32;
                            let mut s_slab = u16::MAX;
                            if sec.opaque_slab != u16::MAX {
                                sec_tris += bake_legacy_spans(
                                    &mut self.visibility_grid.baked_s_cmds,
                                    &mut self.visibility_grid.baked_s_bounds,
                                    cull_bounds,
                                    sec.opaque_idx_off,
                                    sec.opaque_vert_off,
                                    first_instance,
                                    &sec.opaque_dir_bounds,
                                    sec.opaque_nonempty_dirs,
                                    dir_mask,
                                );
                                if self.visibility_grid.baked_s_cmds.len() as u32 > s_start {
                                    s_slab = sec.opaque_slab;
                                    if col_s_slab == u16::MAX {
                                        col_s_slab = s_slab;
                                    } else if col_s_slab != s_slab {
                                        multi_slab = true;
                                    }
                                    if s_slab >= 254 {
                                        multi_slab = true;
                                    }
                                }
                            }
                            let s_len = (self.visibility_grid.baked_s_cmds.len() as u32 - s_start) as u8;

                            let gc_start = self.visibility_grid.baked_gc_cmds.len() as u32;
                            let mut gc_slab = u16::MAX;
                            if sec.greedy_cutout_idx != u32::MAX {
                                let gcu = &compact_greedy_cutouts[sec.greedy_cutout_idx as usize];
                                sec_tris += bake_quad_spans(
                                    &mut self.visibility_grid.baked_gc_cmds,
                                    &mut self.visibility_grid.baked_gc_bounds,
                                    cull_bounds,
                                    gcu.idx_off,
                                    first_instance,
                                    &gcu.dir_bounds,
                                    gcu.nonempty_dirs,
                                    dir_mask,
                                );
                                if self.visibility_grid.baked_gc_cmds.len() as u32 > gc_start {
                                    gc_slab = gcu.slab;
                                    if col_gc_slab == u16::MAX {
                                        col_gc_slab = gc_slab;
                                    } else if col_gc_slab != gc_slab {
                                        multi_slab = true;
                                    }
                                    if gc_slab >= 254 {
                                        multi_slab = true;
                                    }
                                }
                            }
                            let gc_len = (self.visibility_grid.baked_gc_cmds.len() as u32 - gc_start) as u8;

                            let c_start = self.visibility_grid.baked_c_cmds.len() as u32;
                            let mut c_slab = u16::MAX;
                            if sec.cutout_idx != u32::MAX {
                                let cu = &compact_cutouts[sec.cutout_idx as usize];
                                sec_tris += bake_legacy_spans(
                                    &mut self.visibility_grid.baked_c_cmds,
                                    &mut self.visibility_grid.baked_c_bounds,
                                    cull_bounds,
                                    cu.idx_off,
                                    cu.vert_off,
                                    first_instance,
                                    &cu.dir_bounds,
                                    cu.nonempty_dirs,
                                    dir_mask,
                                );
                                if self.visibility_grid.baked_c_cmds.len() as u32 > c_start {
                                    c_slab = cu.slab;
                                    if col_c_slab == u16::MAX {
                                        col_c_slab = c_slab;
                                    } else if col_c_slab != c_slab {
                                        multi_slab = true;
                                    }
                                    if c_slab >= 254 {
                                        multi_slab = true;
                                    }
                                }
                            }
                            let c_len = (self.visibility_grid.baked_c_cmds.len() as u32 - c_start) as u8;

                            let gt_sec_idx = if sec.greedy_trans_idx != u32::MAX {
                                let gtr = &compact_greedy_trans[sec.greedy_trans_idx as usize];
                                let gt_cmd_start = self.visibility_grid.baked_gt_cmds.len() as u32;
                                let gt_tris = bake_quad_cmds_only(
                                    &mut self.visibility_grid.baked_gt_cmds,
                                    gtr.idx_off,
                                    first_instance,
                                    &gtr.dir_bounds,
                                    gtr.nonempty_dirs,
                                    dir_mask,
                                );
                                let gt_cmd_len =
                                    (self.visibility_grid.baked_gt_cmds.len() as u32 - gt_cmd_start)
                                        as u8;
                                if gt_cmd_len > 0 {
                                    let idx = self.visibility_grid.baked_gt_secs.len() as u32;
                                    self.visibility_grid.baked_gt_secs.push(BakedGtSec {
                                        cmd_start: gt_cmd_start,
                                        tris: gt_tris,
                                        slab: gtr.slab,
                                        cmd_len: gt_cmd_len,
                                        _pad: 0,
                                    });
                                    idx
                                } else {
                                    u32::MAX
                                }
                            } else {
                                u32::MAX
                            };

                            let pad_min = [
                                sec.bounds_min[0] - 0.5,
                                sec.bounds_min[1] - 0.5,
                                sec.bounds_min[2] - 0.5,
                            ];
                            let pad_max = [
                                sec.bounds_max[0] + 0.5,
                                sec.bounds_max[1] + 0.5,
                                sec.bounds_max[2] + 0.5,
                            ];
                            col_tris += sec_tris;
                            self.visibility_grid.baked_secs.push(BakedSec {
                                pad_min,
                                pad_max,
                                tris: sec_tris,
                                gs_start,
                                s_start,
                                gc_start,
                                c_start,
                                gt_sec_idx,
                                gs_slab,
                                s_slab,
                                gc_slab,
                                c_slab,
                                gs_len,
                                s_len,
                                gc_len,
                                c_len,
                            });
                        }

                        let col_gs_cnt =
                            self.visibility_grid.baked_gs_cmds.len() as u32 - col_gs_start;
                        let col_s_cnt =
                            self.visibility_grid.baked_s_cmds.len() as u32 - col_s_start;
                        let col_gc_cnt =
                            self.visibility_grid.baked_gc_cmds.len() as u32 - col_gc_start;
                        let col_c_cnt =
                            self.visibility_grid.baked_c_cmds.len() as u32 - col_c_start;
                        let col_gt_cnt =
                            self.visibility_grid.baked_gt_secs.len() as u32 - col_gt_start;
                        if col_gs_cnt > 255
                            || col_s_cnt > 255
                            || col_gc_cnt > 255
                            || col_c_cnt > 255
                            || col_gt_cnt > 255
                        {
                            multi_slab = true;
                        }
                        let tr = col_trans[rc.b_idx as usize];
                        let mut flags = 0u8;
                        if multi_slab {
                            flags |= BAKED_COL_MULTI_SLAB;
                        }
                        if tr.idx_count > 0 {
                            flags |= BAKED_COL_HAS_TR;
                        }
                        if col_gt_cnt > 0 {
                            flags |= BAKED_COL_HAS_GT;
                        }
                        if col_gs_cnt > 0 {
                            flags |= BAKED_COL_HAS_GS;
                        }
                        if col_s_cnt > 0 {
                            flags |= BAKED_COL_HAS_S;
                        }
                        if col_gc_cnt > 0 {
                            flags |= BAKED_COL_HAS_GC;
                        }
                        if col_c_cnt > 0 {
                            flags |= BAKED_COL_HAS_C;
                        }
                        let had_draw = validity.mask != 0;
                        *validity = ColumnValidity {
                            bounds: column_bounds,
                            mask,
                            near: near_col,
                        };
                        bounds.include(column_bounds);
                        let mut baked = BakedCol {
                            sec_start,
                            col_tris,
                            gs_start: col_gs_start,
                            s_start: col_s_start,
                            gc_start: col_gc_start,
                            c_start: col_c_start,
                            gt_start: col_gt_start,
                            b_idx: rc.b_idx,
                            gx: rc.gx,
                            gz: rc.gz,
                            sec_count: rc.sec_count,
                            flags,
                            gs_len: col_gs_cnt as u8,
                            gs_slab: col_gs_slab as u8,
                            s_len: col_s_cnt as u8,
                            s_slab: col_s_slab as u8,
                            gc_len: col_gc_cnt as u8,
                            gc_slab: col_gc_slab as u8,
                            c_len: col_c_cnt as u8,
                            c_slab: col_c_slab as u8,
                            gt_len: col_gt_cnt as u8,
                            _pad: 0,
                        };
                        if patch && had_draw {
                            let old = self.visibility_grid.baked_cols[rc.b_idx as usize];
                            super::visibility_grid::recycle_column(
                                &mut baked,
                                old,
                                &mut self.visibility_grid.baked_spare,
                                &mut self.visibility_grid.baked_secs,
                                &mut self.visibility_grid.baked_gt_secs,
                                &mut self.visibility_grid.baked_gt_cmds,
                                (
                                    &mut self.visibility_grid.baked_gs_cmds,
                                    &mut self.visibility_grid.baked_gs_bounds,
                                ),
                                (
                                    &mut self.visibility_grid.baked_s_cmds,
                                    &mut self.visibility_grid.baked_s_bounds,
                                ),
                                (
                                    &mut self.visibility_grid.baked_gc_cmds,
                                    &mut self.visibility_grid.baked_gc_bounds,
                                ),
                                (
                                    &mut self.visibility_grid.baked_c_cmds,
                                    &mut self.visibility_grid.baked_c_bounds,
                                ),
                            );
                        }
                        self.visibility_grid.baked_cols[rc.b_idx as usize] = baked;
                    }

                    debug_assert!(
                        self.visibility_grid.baked_secs.len() <= self.visibility_grid.section_limit()
                    );
                    if bounds.y_lo > bounds.y_hi {
                        bounds.y_lo = ((floor_sy + min_sec_y) * 16) as f32;
                        bounds.y_hi = ((sky_ceiling_sy + min_sec_y + 1) * 16) as f32;
                    }
                    self.visibility_grid.baked_key = Some(b_key);
                    self.visibility_grid.baked_cam_pos = cam_arr;
                    self.visibility_grid.baked_bounds = bounds;
                    self.visibility_grid.baked_dirty = false;
                }

                // Classify only the vertical span of geometry reached by the traversal.
                let col_y_lo = self.visibility_grid.baked_bounds.y_lo;
                let col_y_hi = self.visibility_grid.baked_bounds.y_hi;
                let col_ey = (col_y_hi - col_y_lo) * 0.5;
                let col_cy = col_y_lo + col_ey;
                frustum.classify_columns_grid(
                    grid_min_x,
                    grid_min_z,
                    grid_w,
                    grid_d,
                    col_cy,
                    col_ey,
                    cam_pos,
                    max_dist_sq,
                    &mut self.visibility_grid.col_vis_u8[..total_cols],
                );

                // Pre-reserve per-slab command & bounds buffers ONCE so the hot loop writes
                // inline without `call memcpy`, capacity checks, or bounds checks.
                let cap_gs = self.visibility_grid.baked_gs_cmds.len();
                let cap_gc = self.visibility_grid.baked_gc_cmds.len();
                let cap_s = self.visibility_grid.baked_s_cmds.len();
                let cap_c = self.visibility_grid.baked_c_cmds.len();
                if cap_gs > 0 {
                    for s in 0..num_quad_slabs {
                        if self.slab_greedy_solid_cmds[s].capacity() < cap_gs {
                            self.slab_greedy_solid_cmds[s].reserve(cap_gs);
                            self.slab_greedy_solid_bounds[s].reserve(cap_gs);
                        }
                    }
                }
                if cap_gc > 0 {
                    for s in 0..num_quad_slabs {
                        if self.slab_greedy_cutout_cmds[s].capacity() < cap_gc {
                            self.slab_greedy_cutout_cmds[s].reserve(cap_gc);
                            self.slab_greedy_cutout_bounds[s].reserve(cap_gc);
                        }
                    }
                }
                if cap_s > 0 {
                    for s in 0..num_slabs {
                        if self.slab_solid_cmds[s].capacity() < cap_s {
                            self.slab_solid_cmds[s].reserve(cap_s);
                            self.slab_solid_bounds[s].reserve(cap_s);
                        }
                    }
                }
                if cap_c > 0 {
                    for s in 0..num_slabs {
                        if self.slab_cutout_cmds[s].capacity() < cap_c {
                            self.slab_cutout_cmds[s].reserve(cap_c);
                            self.slab_cutout_bounds[s].reserve(cap_c);
                        }
                    }
                }

                #[inline(always)]
                unsafe fn append_small_pair_unchecked(
                    dst_c: &mut Vec<DrawIndexedIndirectArgs>,
                    dst_b: &mut Vec<hiz::GpuCullBounds>,
                    src_c: &[DrawIndexedIndirectArgs],
                    src_b: &[hiz::GpuCullBounds],
                    a: usize,
                    len: usize,
                ) {
                    let cur = dst_c.len();
                    unsafe {
                        let dc = dst_c.as_mut_ptr().add(cur);
                        let db = dst_b.as_mut_ptr().add(cur);
                        let sc = src_c.as_ptr().add(a);
                        let sb = src_b.as_ptr().add(a);
                        for k in 0..len {
                            dc.add(k).write(sc.add(k).read());
                            db.add(k).write(sb.add(k).read());
                        }
                        dst_c.set_len(cur + len);
                        dst_b.set_len(cur + len);
                    }
                }

                // 2) Sweep in BFS order. Skip culled columns before fetching their draw ranges.
                let col_vis: &[u8] = &self.visibility_grid.col_vis_u8[..total_cols];
                let col_trans: &[CompactTransChunk] =
                    &self.visibility_grid.col_trans[..bfs_total_cols];
                let baked_vis_idx: &[(u16, u16)] = &self.visibility_grid.baked_col_vis_idx;
                let baked_cols: &[BakedCol] = &self.visibility_grid.baked_cols;
                let baked_secs: &[BakedSec] = &self.visibility_grid.baked_secs;
                let baked_gs_cmds: &[DrawIndexedIndirectArgs] = &self.visibility_grid.baked_gs_cmds;
                let baked_gs_bounds: &[hiz::GpuCullBounds] = &self.visibility_grid.baked_gs_bounds;
                let baked_s_cmds: &[DrawIndexedIndirectArgs] = &self.visibility_grid.baked_s_cmds;
                let baked_s_bounds: &[hiz::GpuCullBounds] = &self.visibility_grid.baked_s_bounds;
                let baked_gc_cmds: &[DrawIndexedIndirectArgs] = &self.visibility_grid.baked_gc_cmds;
                let baked_gc_bounds: &[hiz::GpuCullBounds] = &self.visibility_grid.baked_gc_bounds;
                let baked_c_cmds: &[DrawIndexedIndirectArgs] = &self.visibility_grid.baked_c_cmds;
                let baked_c_bounds: &[hiz::GpuCullBounds] = &self.visibility_grid.baked_c_bounds;

                for &(col_idx, bi) in baked_vis_idx {
                    let cv = col_vis[col_idx as usize];
                    if cv == 0 {
                        continue;
                    }
                    let bc = &baked_cols[bi as usize];
                    let flags = bc.flags;
                    if cv == 2 && (flags & BAKED_COL_MULTI_SLAB) == 0 {
                        visible_chunks += 1;
                        visible_tris += bc.col_tris as u64;
                        if (flags & BAKED_COL_HAS_GS) != 0 {
                            let s = bc.gs_slab as usize;
                            // SAFETY: Every slab reserved `>= baked_gs_cmds.len()` and each baked range is emitted <= 1x.
                            unsafe {
                                append_small_pair_unchecked(
                                    &mut self.slab_greedy_solid_cmds[s],
                                    &mut self.slab_greedy_solid_bounds[s],
                                    baked_gs_cmds,
                                    baked_gs_bounds,
                                    bc.gs_start as usize,
                                    bc.gs_len as usize,
                                );
                            }
                        }
                        if (flags & BAKED_COL_HAS_S) != 0 {
                            let s = bc.s_slab as usize;
                            unsafe {
                                append_small_pair_unchecked(
                                    &mut self.slab_solid_cmds[s],
                                    &mut self.slab_solid_bounds[s],
                                    baked_s_cmds,
                                    baked_s_bounds,
                                    bc.s_start as usize,
                                    bc.s_len as usize,
                                );
                            }
                        }
                        if (flags & BAKED_COL_HAS_GC) != 0 {
                            let s = bc.gc_slab as usize;
                            unsafe {
                                append_small_pair_unchecked(
                                    &mut self.slab_greedy_cutout_cmds[s],
                                    &mut self.slab_greedy_cutout_bounds[s],
                                    baked_gc_cmds,
                                    baked_gc_bounds,
                                    bc.gc_start as usize,
                                    bc.gc_len as usize,
                                );
                            }
                        }
                        if (flags & BAKED_COL_HAS_C) != 0 {
                            let s = bc.c_slab as usize;
                            unsafe {
                                append_small_pair_unchecked(
                                    &mut self.slab_cutout_cmds[s],
                                    &mut self.slab_cutout_bounds[s],
                                    baked_c_cmds,
                                    baked_c_bounds,
                                    bc.c_start as usize,
                                    bc.c_len as usize,
                                );
                            }
                        }
                        if (flags & (BAKED_COL_HAS_TR | BAKED_COL_HAS_GT)) != 0 {
                            let cx = grid_min_x + bc.gx as i32;
                            let cz = grid_min_z + bc.gz as i32;
                            let dcx = (cx * 16 + 8) as f32 - cam_pos.x;
                            let dcz = (cz * 16 + 8) as f32 - cam_pos.z;
                            let d2_key = u32::MAX - (dcx * dcx + dcz * dcz).to_bits();
                            if (flags & BAKED_COL_HAS_TR) != 0 {
                                let bi = bc.b_idx as usize;
                                visible_tris += (col_trans[bi].idx_count / 3) as u64;
                                self.visible_trans_chunks.push((d2_key, bc.b_idx as u32));
                            }
                            if (flags & BAKED_COL_HAS_GT) != 0 {
                                let a = bc.gt_start;
                                let b = a + bc.gt_len as u32;
                                for gt_idx in a..b {
                                    self.visible_greedy_trans_secs.push((d2_key, gt_idx, 0, 0));
                                }
                            }
                        }
                    } else {
                        let need_aabb = cv != 2;
                        let cx = grid_min_x + bc.gx as i32;
                        let cz = grid_min_z + bc.gz as i32;
                        let mut col_emitted = false;
                        let mut d2_key = 0u32;
                        let mut d2_computed = false;
                        let s0 = bc.sec_start as usize;
                        let s1 = s0 + bc.sec_count as usize;
                        for bs in &baked_secs[s0..s1] {
                            if need_aabb
                                && !frustum.intersects_aabb(
                                    Vec3::from(bs.pad_min),
                                    Vec3::from(bs.pad_max),
                                )
                            {
                                continue;
                            }
                            if !col_emitted {
                                col_emitted = true;
                                visible_chunks += 1;
                                if (flags & BAKED_COL_HAS_TR) != 0 {
                                    let dcx = (cx * 16 + 8) as f32 - cam_pos.x;
                                    let dcz = (cz * 16 + 8) as f32 - cam_pos.z;
                                    d2_key = u32::MAX - (dcx * dcx + dcz * dcz).to_bits();
                                    d2_computed = true;
                                    let bi = bc.b_idx as usize;
                                    visible_tris += (col_trans[bi].idx_count / 3) as u64;
                                    self.visible_trans_chunks.push((d2_key, bc.b_idx as u32));
                                }
                            }
                            visible_tris += bs.tris as u64;
                            if bs.gs_len > 0 {
                                let s = bs.gs_slab as usize;
                                unsafe {
                                    append_small_pair_unchecked(
                                        &mut self.slab_greedy_solid_cmds[s],
                                        &mut self.slab_greedy_solid_bounds[s],
                                        baked_gs_cmds,
                                        baked_gs_bounds,
                                        bs.gs_start as usize,
                                        bs.gs_len as usize,
                                    );
                                }
                            }
                            if bs.s_len > 0 {
                                let s = bs.s_slab as usize;
                                unsafe {
                                    append_small_pair_unchecked(
                                        &mut self.slab_solid_cmds[s],
                                        &mut self.slab_solid_bounds[s],
                                        baked_s_cmds,
                                        baked_s_bounds,
                                        bs.s_start as usize,
                                        bs.s_len as usize,
                                    );
                                }
                            }
                            if bs.gc_len > 0 {
                                let s = bs.gc_slab as usize;
                                unsafe {
                                    append_small_pair_unchecked(
                                        &mut self.slab_greedy_cutout_cmds[s],
                                        &mut self.slab_greedy_cutout_bounds[s],
                                        baked_gc_cmds,
                                        baked_gc_bounds,
                                        bs.gc_start as usize,
                                        bs.gc_len as usize,
                                    );
                                }
                            }
                            if bs.c_len > 0 {
                                let s = bs.c_slab as usize;
                                unsafe {
                                    append_small_pair_unchecked(
                                        &mut self.slab_cutout_cmds[s],
                                        &mut self.slab_cutout_bounds[s],
                                        baked_c_cmds,
                                        baked_c_bounds,
                                        bs.c_start as usize,
                                        bs.c_len as usize,
                                    );
                                }
                            }
                            if bs.gt_sec_idx != u32::MAX {
                                if !d2_computed {
                                    let dcx = (cx * 16 + 8) as f32 - cam_pos.x;
                                    let dcz = (cz * 16 + 8) as f32 - cam_pos.z;
                                    d2_key = u32::MAX - (dcx * dcx + dcz * dcz).to_bits();
                                    d2_computed = true;
                                }
                                self.visible_greedy_trans_secs.push((
                                    d2_key,
                                    bs.gt_sec_idx,
                                    0,
                                    0,
                                ));
                            }
                        }
                    }
                }
            } else {
            if let Some(distance) = window_dist {
                self.visibility_grid.col_seen_bits[..seen_words].fill(0);
                self.visibility_grid.collect_window(
                    &self.chunk_slot_map,
                    [grid_min_x, grid_min_z],
                    cam_pos,
                    frustum,
                    distance,
                    radius_chunks,
                );
            } else {
            let col_y_lo = ((floor_sy + min_sec_y) * 16) as f32;
            let col_y_hi = ((sky_ceiling_sy + min_sec_y + 1) * 16) as f32;
            let col_ey = (col_y_hi - col_y_lo) * 0.5;
            let col_cy = col_y_lo + col_ey;
            frustum.classify_columns_grid(
                grid_min_x,
                grid_min_z,
                grid_w,
                grid_d,
                col_cy,
                col_ey,
                cam_pos,
                max_dist_sq,
                &mut self.visibility_grid.col_vis_u8[..total_cols],
            );
            self.visibility_grid.col_seen_bits[..seen_words].fill(0);
            let near_x0 = (cam_gx_i - 1).max(0);
            let near_x1 = (cam_gx_i + 1).min(grid_w as i32 - 1);
            let near_z0 = (cam_gz_i - 1).max(0);
            let near_z1 = (cam_gz_i + 1).min(grid_d as i32 - 1);
            if near_x0 <= near_x1 && near_z0 <= near_z1 {
                for ngz in near_z0..=near_z1 {
                    let row = (ngz as usize) * grid_w;
                    for ngx in near_x0..=near_x1 {
                        self.visibility_grid.col_vis_u8[row + ngx as usize] |= 0x04;
                    }
                }
            }

            // Pre-seed `bfs_visited_col` with BOTH out-of-frustum columns (`u32::MAX`) AND sealed
            // underground dead-end sections (`bfs_dead_sec_mask`) so the hot BFS inner loop rejects
            // already-visited, out-of-frustum, out-of-range, and dead-end cells in ONE bit-test.
            if grid_matches_bfs {
                let vis_dst = &mut self.visibility_grid.visited_col[..total_cols];
                let col_src = &self.visibility_grid.col_vis_u8[..total_cols];
                let dead_src = &self.visibility_grid.dead_sec_mask[..total_cols];
                for i in 0..total_cols {
                    let out_mask = 0u32.wrapping_sub(u32::from(col_src[i] == 0));
                    vis_dst[i] = out_mask | dead_src[i];
                }
            } else {
                let vis_dst = &mut self.visibility_grid.visited_col[..total_cols];
                let col_src = &self.visibility_grid.col_vis_u8[..total_cols];
                for gz in 0..grid_d {
                    let oz = grid_min_z + gz as i32 - bfs_min_z;
                    let z_ok = oz >= 0 && (oz as usize) < bfs_d;
                    let row = gz * grid_w;
                    let bfs_row = (oz as usize).wrapping_mul(bfs_w);
                    for gx in 0..grid_w {
                        let c = row + gx;
                        if col_src[c] == 0 {
                            vis_dst[c] = u32::MAX;
                        } else if z_ok {
                            let ox = grid_min_x + gx as i32 - bfs_min_x;
                            vis_dst[c] = if ox >= 0 && (ox as usize) < bfs_w {
                                self.visibility_grid.dead_sec_mask[bfs_row + ox as usize]
                            } else {
                                0
                            };
                        } else {
                            vis_dst[c] = 0;
                        }
                    }
                }
            }

            // Bit 7 of `enter_raw` encodes whether push-time frustum check ALREADY passed
            // for this section's exact bounds (eliminating duplicate frustum intersection tests!).
            const FRUSTUM_TESTED_BIT: u8 = 0x80;

            {
                let seed_sy = if cam_sy >= sec_count as i32 {
                    world_max_sy.clamp(0, max_sec_idx) as u8
                } else {
                    world_min_sy.clamp(0, max_sec_idx) as u8
                };
                let seed_bit = 1u32 << (seed_sy as u32);
                let mut seeds: Vec<(f32, ChunkPos)> = Vec::with_capacity(self.chunk_slot_map.len());
                for &cp in self.chunk_slot_map.keys() {
                    if cp.x < grid_min_x
                        || cp.x > grid_max_x
                        || cp.z < grid_min_z
                        || cp.z > grid_max_z
                    {
                        continue;
                    }
                    let dx = (cp.x * 16 + 8) as f32 - cam_pos.x;
                    let dz = (cp.z * 16 + 8) as f32 - cam_pos.z;
                    let d2 = dx * dx + dz * dz;
                    if max_dist_sq.is_some_and(|lim| d2 > lim) {
                        continue;
                    }
                    let bmin = Vec3::new((cp.x * 16) as f32, world_min_y, (cp.z * 16) as f32);
                    let bmax = Vec3::new((cp.x * 16 + 16) as f32, world_max_y, (cp.z * 16 + 16) as f32);
                    if frustum.intersects_aabb(bmin, bmax) {
                        seeds.push((d2, cp));
                    }
                }
                seeds.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                for (_, cp) in seeds {
                    let gx = (cp.x - grid_min_x) as usize;
                    let gz = (cp.z - grid_min_z) as usize;
                    let col = gz * grid_w + gx;
                    if (self.visibility_grid.visited_col[col] & seed_bit) == 0 {
                        self.visibility_grid.visited_col[col] |= seed_bit;
                        self.visibility_grid.queue.push(BfsNode {
                            col_idx: col as u16,
                            gx: gx as u8,
                            gz: gz as u8,
                            sy: seed_sy,
                            enter_raw: 0,
                            dir_flags: 0,
                            _pad: 0,
                        });
                    }
                }
            }

            let max_gx = (grid_w - 1) as u8;
            let max_gz = (grid_d - 1) as u8;
            self.visibility_grid.visible_secs.clear();
            let max_bfs_nodes = total_cols * ((sky_ceiling_sy as usize) + 1);
            if self.visibility_grid.queue.capacity() < max_bfs_nodes {
                self.visibility_grid.queue.reserve(max_bfs_nodes - self.visibility_grid.queue.len());
            }
            if self.visibility_grid.visible_secs.capacity() < self.visibility_grid.compact_sections.len() {
                self.visibility_grid.visible_secs
                    .reserve(self.visibility_grid.compact_sections.len());
            }

            // Hoist all L1/L2 slices out of `&mut self` so Pass 1 (pure unrolled 6-dir BFS) has
            // zero pointer-aliasing reloads, zero register spills, and dedicated per-direction
            // branch predictor history.
            let col_vis: &[u8] = &self.visibility_grid.col_vis_u8[..total_cols];
            let visited: &mut [u32] = &mut self.visibility_grid.visited_col[..total_cols];
            let has_geom_arr: &[u32] = &self.visibility_grid.has_geom_mask[..bfs_total_cols];
            let vis_kind_arr: &[u64] = &self.visibility_grid.vis_kind[..bfs_total_cols];
            let sec_base_arr: &[u32] = &self.visibility_grid.col_sec_base[..bfs_total_cols];
            let compact_secs: &[CompactBfsSection] = &self.visibility_grid.compact_sections;
            let chunk_slots_ref: &[Option<ChunkGpuMesh>] = &self.chunk_slots;
            let bfs_slots_ref: &[u32] = &self.visibility_grid.chunk_slots;
            let queue = &mut self.visibility_grid.queue;
            let vis_secs = &mut self.visibility_grid.visible_secs;

            // Helper closure for cold partial-frustum / 3×16×3-camera neighbor validation.
            // CRITICAL: BFS traversal MUST test the full padded `16×16×16` cell (NEVER tight
            // geometry `bounds_min..bounds_max`!) so rays passing through the empty air portion of
            // a partially-filled ground section still expand to visible chunks behind/below it.
            #[inline(never)]
            #[allow(clippy::too_many_arguments)]
            fn validate_cold_neighbor(
                cv: u8,
                ngx: u8,
                ngz: u8,
                ny: u8,
                min_sec_y: i32,
                grid_min_x: i32,
                grid_min_z: i32,
                frustum: &Frustum,
            ) -> Option<u8> {
                // Protect the entire `3×16×3` vertical column neighborhood around the player so
                // flying high looking steeply down ALWAYS descends cleanly to the ground below.
                if (cv & 0x04) != 0 {
                    return Some(0);
                }
                let col_state = cv & 0x03;
                if col_state == 0 {
                    return None;
                }
                if col_state == 1 {
                    if !frustum.intersects_cell_16(
                        grid_min_x + ngx as i32,
                        ny as i32 + min_sec_y,
                        grid_min_z + ngz as i32,
                    ) {
                        return None;
                    }
                    // Cell passed padded 16×16×16 traversal check; let Pass 1 still check tight
                    // padded geometry bounds when emitting draw commands.
                    return Some(0);
                }
                Some(FRUSTUM_TESTED_BIT)
            }

            macro_rules! try_push_neighbor {
                ($out_face:expr, $opp_p1:expr, $n_col:expr, $ngx:expr, $ngz:expr, $ny:expr, $n_ybit:expr, $dir_flags:expr) => {{
                    let nc: usize = $n_col;
                    let nyb: u32 = $n_ybit;
                    if (visited[nc] & nyb) == 0 {
                        let cv = col_vis[nc];
                        if cv == 2 {
                            visited[nc] |= nyb;
                            queue.push(BfsNode {
                                col_idx: nc as u16,
                                gx: $ngx,
                                gz: $ngz,
                                sy: $ny,
                                enter_raw: $opp_p1 | FRUSTUM_TESTED_BIT,
                                dir_flags: $dir_flags | (1u8 << $out_face),
                                _pad: 0,
                            });
                        } else if cv != 0 {
                            if let Some(tb) = validate_cold_neighbor(
                                cv,
                                $ngx,
                                $ngz,
                                $ny,
                                min_sec_y,
                                grid_min_x,
                                grid_min_z,
                                frustum,
                            ) {
                                visited[nc] |= nyb;
                                queue.push(BfsNode {
                                    col_idx: nc as u16,
                                    gx: $ngx,
                                    gz: $ngz,
                                    sy: $ny,
                                    enter_raw: $opp_p1 | tb,
                                    dir_flags: $dir_flags | (1u8 << $out_face),
                                    _pad: 0,
                                });
                            } else if (cv & 0x03) == 1 {
                                visited[nc] |= nyb;
                            }
                        }
                    }
                }};
            }

            // Pass 1: Pure L1-resident unrolled 6-direction VisGraph BFS.
            let mut q_head = 0usize;
            while q_head < queue.len() {
                let node = queue[q_head];
                q_head += 1;
                let col_idx = node.col_idx as usize;
                let gx = node.gx;
                let gz = node.gz;
                let sy = node.sy;
                let enter_raw = node.enter_raw;
                let dir_flags = node.dir_flags;
                let enter_face_p1 = enter_raw & !FRUSTUM_TESTED_BIT;

                let b_idx = bfs_idx_for(col_idx, gx, gz);
                let (geom_mask, vkind) = if b_idx != usize::MAX {
                    (
                        has_geom_arr[b_idx],
                        (vis_kind_arr[b_idx] >> ((sy as u32) * 2)) & 3,
                    )
                } else {
                    (0u32, 0u64)
                };
                let ybit = 1u32 << (sy as u32);
                let has_geom = (geom_mask & ybit) != 0;

                let vis_6: u8 = if has_geom {
                    let sec_idx = sec_base_arr[b_idx] as usize
                        + (geom_mask & (ybit - 1)).count_ones() as usize;
                    if (enter_raw & FRUSTUM_TESTED_BIT) != 0 {
                        vis_secs.push(BfsVisibleSec {
                            sec_idx: sec_idx as u32,
                            b_idx: b_idx as u16,
                            gx,
                            gz,
                        });
                        // Only load 80-byte `compact_secs[sec_idx]` in Pass 1 when `vkind == 2`
                        // (partial VisGraph); `ALL`/`NONE` sections never touch `compact_secs` here.
                        if enter_face_p1 == 0 || vkind == 0 {
                            0x3F
                        } else if vkind == 1 {
                            0
                        } else {
                            ((compact_secs[sec_idx].visibility >> (((enter_face_p1 - 1) as u32) * 6))
                                as u8)
                                & 0x3F
                        }
                    } else {
                        let sec = &compact_secs[sec_idx];
                        if frustum.intersects_aabb(
                            Vec3::from(sec.bounds_min) - Vec3::splat(0.5),
                            Vec3::from(sec.bounds_max) + Vec3::splat(0.5),
                        ) {
                            vis_secs.push(BfsVisibleSec {
                                sec_idx: sec_idx as u32,
                                b_idx: b_idx as u16,
                                gx,
                                gz,
                            });
                        }
                        if enter_face_p1 == 0 || vkind == 0 {
                            0x3F
                        } else if vkind == 1 {
                            0
                        } else {
                            ((sec.visibility >> (((enter_face_p1 - 1) as u32) * 6)) as u8) & 0x3F
                        }
                    }
                } else if enter_face_p1 == 0 || vkind == 0 {
                    0x3F
                } else if vkind == 1 {
                    continue;
                } else {
                    let slot = bfs_slots_ref[b_idx];
                    if let Some(chunk_gpu) = chunk_slots_ref[slot as usize].as_ref() {
                        let v = chunk_gpu.sections[sy as usize].visibility.0;
                        ((v >> (((enter_face_p1 - 1) as u32) * 6)) as u8) & 0x3F
                    } else {
                        0x3F
                    }
                };

                let blocked_by_dir = ((dir_flags & 0x15) << 1) | ((dir_flags & 0x2A) >> 1);
                let mut bound_mask = 0x3Fu8;
                if sy <= floor_sy_u8 {
                    bound_mask &= !0x01;
                }
                if sy >= sky_ceiling_u8 {
                    bound_mask &= !0x02;
                }
                if gz == 0 {
                    bound_mask &= !0x04;
                }
                if gz == max_gz {
                    bound_mask &= !0x08;
                }
                if gx == 0 {
                    bound_mask &= !0x10;
                }
                if gx == max_gx {
                    bound_mask &= !0x20;
                }
                let out_mask = vis_6 & !blocked_by_dir & bound_mask;
                if out_mask == 0 {
                    continue;
                }
                // Unrolled 6-direction neighbor steps: each direction gets its own dedicated branch
                // predictor slot (highly correlated by octant!) and compile-time offsets.
                if (out_mask & 0x01) != 0 {
                    try_push_neighbor!(0u8, 2u8, col_idx, gx, gz, sy - 1, ybit >> 1, dir_flags);
                }
                if (out_mask & 0x02) != 0 {
                    try_push_neighbor!(1u8, 1u8, col_idx, gx, gz, sy + 1, ybit << 1, dir_flags);
                }
                if (out_mask & 0x04) != 0 {
                    try_push_neighbor!(2u8, 4u8, col_idx - grid_w, gx, gz - 1, sy, ybit, dir_flags);
                }
                if (out_mask & 0x08) != 0 {
                    try_push_neighbor!(3u8, 3u8, col_idx + grid_w, gx, gz + 1, sy, ybit, dir_flags);
                }
                if (out_mask & 0x10) != 0 {
                    try_push_neighbor!(4u8, 6u8, col_idx - 1, gx - 1, gz, sy, ybit, dir_flags);
                }
                if (out_mask & 0x20) != 0 {
                    try_push_neighbor!(5u8, 5u8, col_idx + 1, gx + 1, gz, sy, ybit, dir_flags);
                }
            }

            }
            // Pass 2: Tight sequential MDI command emission over front-to-back visible sections.
            let compact_secs: &[CompactBfsSection] = &self.visibility_grid.compact_sections;
            let compact_cutouts: &[CompactCutoutSection] = &self.visibility_grid.compact_cutouts;
            let compact_greedy_solids: &[CompactCutoutSection] = &self.visibility_grid.compact_greedy_solids;
            let compact_greedy_cutouts: &[CompactCutoutSection] = &self.visibility_grid.compact_greedy_cutouts;
            let col_trans: &[CompactTransChunk] = &self.visibility_grid.col_trans[..bfs_total_cols];
            let seen_bits: &mut [u64] = &mut self.visibility_grid.col_seen_bits[..seen_words];
            for &vs in &self.visibility_grid.visible_secs {
                let b_idx = vs.b_idx as usize;
                let sw = b_idx >> 6;
                let sb = 1u64 << (b_idx & 63);
                let cx = grid_min_x + vs.gx as i32;
                let cz = grid_min_z + vs.gz as i32;
                if (seen_bits[sw] & sb) == 0 {
                    seen_bits[sw] |= sb;
                    visible_chunks += 1;
                    let tr = col_trans[b_idx];
                    if tr.idx_count > 0 {
                        visible_tris += (tr.idx_count / 3) as u64;
                        let dcx = (cx * 16 + 8) as f32 - cam_pos.x;
                        let dcz = (cz * 16 + 8) as f32 - cam_pos.z;
                        let d2 = dcx * dcx + dcz * dcz;
                        self.visible_trans_chunks
                            .push((u32::MAX - d2.to_bits(), b_idx as u32));
                    }
                }
                let sec = &compact_secs[vs.sec_idx as usize];
                let first_instance = pack_terrain_instance(cx, cz, cam_cx, cam_cz, sec.y_mode);
                let dir_mask = bounds_dir_mask(cam_pos, sec.bounds_min, sec.bounds_max, dir_margin);
                let cull_bounds = make_section_cull_bounds(
                    cam_pos,
                    cx,
                    cz,
                    if sec.y_mode < Y_MODE_COLUMN_LOCAL {
                        sec.y_mode as i32
                    } else {
                        cam_sy
                    },
                    cam_cx,
                    cam_sy,
                    cam_cz,
                    sec.bounds_min,
                    sec.bounds_max,
                    sec.y_mode >= Y_MODE_COLUMN_LOCAL,
                );
                if sec.greedy_solid_idx != u32::MAX {
                    let gop = &compact_greedy_solids[sec.greedy_solid_idx as usize];
                    let slab = gop.slab as usize;
                    visible_tris += push_directional_quad_spans_fast(
                        &mut self.slab_greedy_solid_cmds[slab],
                        &mut self.slab_greedy_solid_bounds[slab],
                        cull_bounds,
                        gop.idx_off,
                        first_instance,
                        &gop.dir_bounds,
                        gop.nonempty_dirs,
                        dir_mask,
                    );
                }
                if sec.opaque_slab != u16::MAX {
                    let slab = sec.opaque_slab as usize;
                    visible_tris += push_directional_spans_fast(
                        &mut self.slab_solid_cmds[slab],
                        &mut self.slab_solid_bounds[slab],
                        cull_bounds,
                        sec.opaque_idx_off,
                        sec.opaque_vert_off,
                        first_instance,
                        &sec.opaque_dir_bounds,
                        sec.opaque_nonempty_dirs,
                        dir_mask,
                    );
                }
                if sec.greedy_cutout_idx != u32::MAX {
                    let gcu = &compact_greedy_cutouts[sec.greedy_cutout_idx as usize];
                    let slab = gcu.slab as usize;
                    visible_tris += push_directional_quad_spans_fast(
                        &mut self.slab_greedy_cutout_cmds[slab],
                        &mut self.slab_greedy_cutout_bounds[slab],
                        cull_bounds,
                        gcu.idx_off,
                        first_instance,
                        &gcu.dir_bounds,
                        gcu.nonempty_dirs,
                        dir_mask,
                    );
                }
                if sec.cutout_idx != u32::MAX {
                    let cu = &compact_cutouts[sec.cutout_idx as usize];
                    let slab = cu.slab as usize;
                    visible_tris += push_directional_spans_fast(
                        &mut self.slab_cutout_cmds[slab],
                        &mut self.slab_cutout_bounds[slab],
                        cull_bounds,
                        cu.idx_off,
                        cu.vert_off,
                        first_instance,
                        &cu.dir_bounds,
                        cu.nonempty_dirs,
                        dir_mask,
                    );
                }
                if sec.greedy_trans_idx != u32::MAX {
                    let dcx = (cx * 16 + 8) as f32 - cam_pos.x;
                    let dcz = (cz * 16 + 8) as f32 - cam_pos.z;
                    let d2 = dcx * dcx + dcz * dcz;
                    self.visible_greedy_trans_secs.push((
                        u32::MAX - d2.to_bits(),
                        vs.sec_idx,
                        cx,
                        cz,
                    ));
                }
            }
            }
        } else {
            // Fallback for very wide / sparse synthetic chunk layouts outside BFS grid radius:
            let mut ordered: Vec<(f32, u32)> = Vec::with_capacity(self.chunk_slot_map.len());
            for (&pos, &slot) in &self.chunk_slot_map {
                let dcx = (pos.x * 16 + 8) as f32 - cam_pos.x;
                let dcz = (pos.z * 16 + 8) as f32 - cam_pos.z;
                let d2 = dcx * dcx + dcz * dcz;
                if max_dist_sq.is_some_and(|lim| d2 > lim) {
                    continue;
                }
                let cmin = Vec3::new((pos.x * 16) as f32, world_min_y, (pos.z * 16) as f32);
                let cmax = Vec3::new((pos.x * 16 + 16) as f32, world_max_y, (pos.z * 16 + 16) as f32);
                if frustum.intersects_aabb(cmin, cmax) {
                    ordered.push((d2, slot));
                }
            }
            ordered.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            for (d2, slot) in ordered {
                let Some(chunk_gpu) = self.chunk_slots[slot as usize].as_ref() else {
                    continue;
                };
                let mut col_visible = false;
                for (sy, sec) in chunk_gpu.sections.iter().enumerate() {
                    if !sec.has_geometry
                        || !frustum
                            .intersects_aabb(Vec3::from(sec.bounds_min), Vec3::from(sec.bounds_max))
                    {
                        continue;
                    }
                    col_visible = true;
                    let y_mode = if chunk_gpu.has_populated_sections {
                        sy as u8
                    } else {
                        Y_MODE_COLUMN_LOCAL
                    };
                    let first_instance = pack_terrain_instance(
                        chunk_gpu.pos.x,
                        chunk_gpu.pos.z,
                        cam_cx,
                        cam_cz,
                        y_mode,
                    );
                    let dir_mask = section_dir_mask(cam_pos, sec, dir_margin);
                    let cull_bounds = make_section_cull_bounds(
                        cam_pos,
                        chunk_gpu.pos.x,
                        chunk_gpu.pos.z,
                        sy as i32,
                        cam_cx,
                        cam_sy,
                        cam_cz,
                        sec.bounds_min,
                        sec.bounds_max,
                        !chunk_gpu.has_populated_sections,
                    );
                    if sec.greedy_opaque_end > sec.greedy_opaque_start
                        && let Some(gop) = chunk_gpu.greedy_opaque
                    {
                        let slab = gop.slab as usize;
                        visible_tris += push_directional_quad_spans(
                            &mut self.slab_greedy_solid_cmds[slab],
                            &mut self.slab_greedy_solid_bounds[slab],
                            cull_bounds,
                            gop,
                            first_instance,
                            &sec.greedy_opaque_dir_bounds,
                            dir_mask,
                        );
                    }
                    if sec.opaque_end > sec.opaque_start
                        && let Some(op) = chunk_gpu.opaque
                    {
                        let slab = op.slab as usize;
                        visible_tris += push_directional_spans(
                            &mut self.slab_solid_cmds[slab],
                            &mut self.slab_solid_bounds[slab],
                            cull_bounds,
                            op,
                            first_instance,
                            &sec.opaque_dir_bounds,
                            dir_mask,
                        );
                    }
                    if sec.greedy_cutout_end > sec.greedy_cutout_start
                        && let Some(gcu) = chunk_gpu.greedy_cutout
                    {
                        let slab = gcu.slab as usize;
                        visible_tris += push_directional_quad_spans(
                            &mut self.slab_greedy_cutout_cmds[slab],
                            &mut self.slab_greedy_cutout_bounds[slab],
                            cull_bounds,
                            gcu,
                            first_instance,
                            &sec.greedy_cutout_dir_bounds,
                            dir_mask,
                        );
                    }
                    if sec.cutout_end > sec.cutout_start
                        && let Some(cu) = chunk_gpu.cutout
                    {
                        let slab = cu.slab as usize;
                        visible_tris += push_directional_spans(
                            &mut self.slab_cutout_cmds[slab],
                            &mut self.slab_cutout_bounds[slab],
                            cull_bounds,
                            cu,
                            first_instance,
                            &sec.cutout_dir_bounds,
                            dir_mask,
                        );
                    }
                    if sec.greedy_trans_end > sec.greedy_trans_start
                        && chunk_gpu.greedy_trans.is_some()
                    {
                        self.visible_greedy_trans_secs.push((
                            u32::MAX - d2.to_bits(),
                            slot,
                            sy as i32,
                            0,
                        ));
                    }
                }
                if col_visible {
                    visible_chunks += 1;
                    if let Some(tr) = chunk_gpu.translucent {
                        visible_tris += (tr.idx_count / 3) as u64;
                        self.visible_trans_chunks
                            .push((u32::MAX - d2.to_bits(), slot));
                    }
                }
            }
        }

        // Flatten per-slab indirect commands & parallel Hi-Z cull bounds into contiguous upload slices,
        // partitioning greedy solid/cutout sections into Near (`Z_min < z_far_depth`, close-up crisp
        // `sample_terrain_array`) and Far (`Z_min >= z_far_depth`, guaranteed minified native HW
        // `textureSample` with 8× AF — shared identically between `wgpu` and `VkFast`!).
        let stride = std::mem::size_of::<DrawIndexedIndirectArgs>() as u64;
        let fwd = render_frustum.planes[4].truncate();
        let fwd_neg_x = fwd.x < 0.0;
        let fwd_neg_y = fwd.y < 0.0;
        let fwd_neg_z = fwd.z < 0.0;
        let cam_dot_fwd = cam_pos.dot(fwd);
        let z_far_abs = cam_dot_fwd + z_far_depth;
        // The far shader already samples directly in hardware. With nearest
        // magnification we can use it for the whole slab, preserving draw order.
        let fast_blocks = crate::hardware::fast_block_filtering();
        let can_split_far = !fast_blocks && z_far_depth.is_finite();
        #[inline(always)]
        fn aabb_is_far(
            bmin: [f32; 3],
            bmax: [f32; 3],
            fwd: Vec3,
            neg_x: bool,
            neg_y: bool,
            neg_z: bool,
            z_far_abs: f32,
        ) -> bool {
            let nx = if neg_x { bmax[0] } else { bmin[0] };
            let ny = if neg_y { bmax[1] } else { bmin[1] };
            let nz = if neg_z { bmax[2] } else { bmin[2] };
            nx * fwd.x + ny * fwd.y + nz * fwd.z >= z_far_abs
        }
        let is_far = |b: &hiz::GpuCullBounds| {
            aabb_is_far(b.bmin, b.bmax, fwd, fwd_neg_x, fwd_neg_y, fwd_neg_z, z_far_abs)
        };
        if (used_baked_gt || window_dist.is_some())
            && self.visibility_grid.wall_culling
            && visible_tris >= 16_000
        {
            let walls_can_restore = |b: &hiz::GpuCullBounds| {
                can_split_far && crate::mesher::distant_uv::enabled() && !is_far(b)
            };
            visible_tris -= self.cull_behind_wall(cam_pos, fwd, walls_can_restore);
        }
        for s in 0..num_quad_slabs {
            let cmds = &self.slab_greedy_solid_cmds[s];
            if !cmds.is_empty() {
                let bounds = &self.slab_greedy_solid_bounds[s];
                if can_split_far {
                    let start = self.indirect_cpu.len();
                    let near = append_greedy_partition(
                        cmds,
                        bounds,
                        &mut self.indirect_cpu,
                        &mut self.indirect_bounds_cpu,
                        &mut self.far_runs_scratch,
                        is_far,
                    );
                    if near > 0 && crate::mesher::distant_uv::enabled() {
                        // Only the small near partition needs replacement. Every
                        // command spans whole direction buckets within one section.
                        for cmd in &mut self.indirect_cpu[start..start + near] {
                            let instance = cmd.first_instance;
                            let cx = cam_cx + (instance & 2047) as i32 - 1024;
                            let cz = cam_cz + ((instance >> 11) & 2047) as i32 - 1024;
                            let sy = ((instance >> 22) & 31) as usize;
                            if let Some(&slot) = self.chunk_slot_map.get(&ChunkPos::new(cx, cz))
                                && let Some(chunk) = &self.chunk_slots[slot as usize]
                                && let Some(ranges) = &chunk.near_greedy
                                && let Some(&(_, near_bounds)) = ranges.iter().find(|r| r.0 == sy)
                                && let Some(slice) = chunk.greedy_opaque
                                && slice.slab as usize == s
                            {
                                let far_bounds = &chunk.sections[sy].greedy_opaque_dir_bounds;
                                let old = cmd.index_count / 3;
                                crate::mesher::distant_uv::restore_near(
                                    cmd, slice.quad_offset, far_bounds, &near_bounds,
                                );
                                visible_tris = visible_tris - u64::from(old)
                                    + u64::from(cmd.index_count / 3);
                            }
                        }
                    }
                    if near > 0 {
                        self.greedy_solid_slab_draws.push((s, start as u64 * stride, near as u32));
                    }
                    if near < cmds.len() {
                        let off = (start + near) as u64 * stride;
                        self.greedy_solid_far_slab_draws.push((s, off, (cmds.len() - near) as u32));
                    }
                } else {
                    let byte_off = (self.indirect_cpu.len() as u64) * stride;
                    self.indirect_cpu.extend_from_slice(cmds);
                    self.indirect_bounds_cpu.extend_from_slice(bounds);
                    let draws = if fast_blocks {
                        &mut self.greedy_solid_far_slab_draws
                    } else {
                        &mut self.greedy_solid_slab_draws
                    };
                    draws.push((s, byte_off, cmds.len() as u32));
                }
            }
        }
        for s in 0..num_slabs {
            let cmds = &self.slab_solid_cmds[s];
            if !cmds.is_empty() {
                let byte_off = (self.indirect_cpu.len() as u64) * stride;
                self.indirect_cpu.extend_from_slice(cmds);
                self.indirect_bounds_cpu
                    .extend_from_slice(&self.slab_solid_bounds[s]);
                self.solid_slab_draws.push((s, byte_off, cmds.len() as u32));
            }
        }
        for s in 0..num_quad_slabs {
            let cmds = &self.slab_greedy_cutout_cmds[s];
            if !cmds.is_empty() {
                let bounds = &self.slab_greedy_cutout_bounds[s];
                if can_split_far {
                    let start = self.indirect_cpu.len();
                    let near = append_greedy_partition(
                        cmds,
                        bounds,
                        &mut self.indirect_cpu,
                        &mut self.indirect_bounds_cpu,
                        &mut self.far_runs_scratch,
                        is_far,
                    );
                    if near > 0 {
                        self.greedy_cutout_slab_draws.push((s, start as u64 * stride, near as u32));
                    }
                    if near < cmds.len() {
                        let off = (start + near) as u64 * stride;
                        self.greedy_cutout_far_slab_draws.push((s, off, (cmds.len() - near) as u32));
                    }
                } else {
                    let byte_off = (self.indirect_cpu.len() as u64) * stride;
                    self.indirect_cpu.extend_from_slice(cmds);
                    self.indirect_bounds_cpu.extend_from_slice(bounds);
                    let draws = if fast_blocks {
                        &mut self.greedy_cutout_far_slab_draws
                    } else {
                        &mut self.greedy_cutout_slab_draws
                    };
                    draws.push((s, byte_off, cmds.len() as u32));
                }
            }
        }
        for s in 0..num_slabs {
            let cmds = &self.slab_cutout_cmds[s];
            if !cmds.is_empty() {
                let byte_off = (self.indirect_cpu.len() as u64) * stride;
                self.indirect_cpu.extend_from_slice(cmds);
                self.indirect_bounds_cpu
                    .extend_from_slice(&self.slab_cutout_bounds[s]);
                self.cutout_slab_draws.push((s, byte_off, cmds.len() as u32));
            }
        }
        // Sort greedy flat-water sections back-to-front via descending IEEE-754 integer key, then
        // emit directionally-culled `QuadAtom` MDI spans (culls 100% of underside water above water!).
        let trans_always_vis = hiz::GpuCullBounds {
            bmin: [0.0; 3],
            always_visible: 1,
            bmax: [0.0; 3],
            _pad: 0,
        };
        if !self.visible_greedy_trans_secs.is_empty() {
            self.visible_greedy_trans_secs.sort_unstable_by_key(|&(k, _, _, _)| k);
            let cam_cx_f = cam_cx as f32;
            let cam_cz_f = cam_cz as f32;
            let inst_is_far = |first_instance: u32| -> bool {
                if !can_split_far {
                    return fast_blocks;
                }
                let sy = (first_instance >> 22) & 0x1F;
                if sy >= u32::from(Y_MODE_COLUMN_LOCAL) {
                    return false;
                }
                let bx = (cam_cx_f + ((first_instance & 0x7FF) as i32 - 1024) as f32) * 16.0;
                let bz = (cam_cz_f + (((first_instance >> 11) & 0x7FF) as i32 - 1024) as f32) * 16.0;
                let by = ((sy as i32 + min_sec_y) * 16) as f32;
                aabb_is_far(
                    [bx, by, bz],
                    [bx + 16.0, by + 16.0, bz + 16.0],
                    fwd,
                    fwd_neg_x,
                    fwd_neg_y,
                    fwd_neg_z,
                    z_far_abs,
                )
            };
            if used_baked_gt {
                let baked_gt_secs = &self.visibility_grid.baked_gt_secs;
                let baked_gt_cmds = &self.visibility_grid.baked_gt_cmds;
                for &(_, gt_idx, _, _) in &self.visible_greedy_trans_secs {
                    let gt = &baked_gt_secs[gt_idx as usize];
                    let a = gt.cmd_start as usize;
                    let added = gt.cmd_len as u32;
                    let is_far = added > 0 && inst_is_far(baked_gt_cmds[a].first_instance);
                    let before = self.indirect_cpu.len();
                    self.indirect_cpu
                        .extend_from_slice(&baked_gt_cmds[a..a + added as usize]);
                    for _ in 0..added {
                        self.indirect_bounds_cpu.push(trans_always_vis);
                    }
                    visible_tris += gt.tris as u64;
                    let slab_idx = gt.slab as usize;
                    let byte_off = (before as u64) * stride;
                    if let Some(last) = self.greedy_trans_slab_draws.last_mut()
                        && last.0 == slab_idx
                        && last.3 == is_far
                    {
                        last.2 += added;
                    } else {
                        self.greedy_trans_slab_draws.push((slab_idx, byte_off, added, is_far));
                    }
                }
            } else if compact_grid {
                let compact_secs = &self.visibility_grid.compact_sections;
                let compact_gtr = &self.visibility_grid.compact_greedy_trans;
                for &(_, sec_idx, cx, cz) in &self.visible_greedy_trans_secs {
                    let sec = &compact_secs[sec_idx as usize];
                    let gtr = &compact_gtr[sec.greedy_trans_idx as usize];
                    let first_instance = pack_terrain_instance(cx, cz, cam_cx, cam_cz, sec.y_mode);
                    let dir_mask = bounds_dir_mask(cam_pos, sec.bounds_min, sec.bounds_max, dir_margin);
                    let before = self.indirect_cpu.len();
                    visible_tris += push_directional_quad_spans_fast(
                        &mut self.indirect_cpu,
                        &mut self.indirect_bounds_cpu,
                        trans_always_vis,
                        gtr.idx_off,
                        first_instance,
                        &gtr.dir_bounds,
                        gtr.nonempty_dirs,
                        dir_mask,
                    );
                    let added = (self.indirect_cpu.len() - before) as u32;
                    if added > 0 {
                        let is_far = fast_blocks || can_split_far
                            && aabb_is_far(
                                sec.bounds_min,
                                sec.bounds_max,
                                fwd,
                                fwd_neg_x,
                                fwd_neg_y,
                                fwd_neg_z,
                                z_far_abs,
                            );
                        let slab_idx = gtr.slab as usize;
                        let byte_off = (before as u64) * stride;
                        if let Some(last) = self.greedy_trans_slab_draws.last_mut()
                            && last.0 == slab_idx
                            && last.3 == is_far
                        {
                            last.2 += added;
                        } else {
                            self.greedy_trans_slab_draws.push((slab_idx, byte_off, added, is_far));
                        }
                    }
                }
            } else {
                for &(_, slot, sy_i, _) in &self.visible_greedy_trans_secs {
                    if let Some(ch) = self.chunk_slots[slot as usize].as_ref()
                        && let Some(gtr) = ch.greedy_trans
                    {
                        let sec = &ch.sections[sy_i as usize];
                        let y_mode = if ch.has_populated_sections { sy_i as u8 } else { Y_MODE_COLUMN_LOCAL };
                        let first_instance =
                            pack_terrain_instance(ch.pos.x, ch.pos.z, cam_cx, cam_cz, y_mode);
                        let dir_mask = section_dir_mask(cam_pos, sec, dir_margin);
                        let before = self.indirect_cpu.len();
                        visible_tris += push_directional_quad_spans(
                            &mut self.indirect_cpu,
                            &mut self.indirect_bounds_cpu,
                            trans_always_vis,
                            gtr,
                            first_instance,
                            &sec.greedy_trans_dir_bounds,
                            dir_mask,
                        );
                        let added = (self.indirect_cpu.len() - before) as u32;
                        if added > 0 {
                            let is_far = fast_blocks || can_split_far
                                && aabb_is_far(
                                    sec.bounds_min,
                                    sec.bounds_max,
                                    fwd,
                                    fwd_neg_x,
                                    fwd_neg_y,
                                    fwd_neg_z,
                                    z_far_abs,
                                );
                            let slab_idx = gtr.slab as usize;
                            let byte_off = (before as u64) * stride;
                            if let Some(last) = self.greedy_trans_slab_draws.last_mut()
                                && last.0 == slab_idx
                                && last.3 == is_far
                            {
                                last.2 += added;
                            } else {
                                self.greedy_trans_slab_draws.push((slab_idx, byte_off, added, is_far));
                            }
                        }
                    }
                }
            }
        }
        // Sort translucent chunks back-to-front via descending IEEE-754 integer key, then pack into
        // consecutive per-slab MULTI_DRAW_INDIRECT runs inside `indirect_cpu` (330+ water chunks -> 1 MDI call!).
        self.visible_trans_chunks.sort_unstable_by_key(|&(k, _)| k);
        if compact_grid {
            for &(_, b_idx) in &self.visible_trans_chunks {
                let bi = b_idx as usize;
                let tr = self.visibility_grid.col_trans[bi];
                if tr.idx_count > 0 {
                    let first_instance =
                        pack_terrain_instance(tr.cx, tr.cz, cam_cx, cam_cz, Y_MODE_COLUMN_LOCAL);
                    let slab_idx = tr.slab as usize;
                    let byte_off = (self.indirect_cpu.len() as u64) * stride;
                    self.indirect_cpu.push(DrawIndexedIndirectArgs {
                        index_count: tr.idx_count,
                        instance_count: 1,
                        first_index: tr.idx_offset,
                        base_vertex: tr.vert_offset,
                        first_instance,
                    });
                    self.indirect_bounds_cpu.push(trans_always_vis);
                    if let Some(last) = self.trans_slab_draws.last_mut()
                        && last.0 == slab_idx
                    {
                        last.2 += 1;
                    } else {
                        self.trans_slab_draws.push((slab_idx, byte_off, 1));
                    }
                }
            }
        } else {
            for &(_, slot) in &self.visible_trans_chunks {
                if let Some(ch) = self.chunk_slots[slot as usize].as_ref()
                    && let Some(tr) = ch.translucent
                {
                    let first_instance = pack_terrain_instance(
                        ch.pos.x,
                        ch.pos.z,
                        cam_cx,
                        cam_cz,
                        Y_MODE_COLUMN_LOCAL,
                    );
                    let slab_idx = tr.slab as usize;
                    let byte_off = (self.indirect_cpu.len() as u64) * stride;
                    self.indirect_cpu.push(DrawIndexedIndirectArgs {
                        index_count: tr.idx_count,
                        instance_count: 1,
                        first_index: tr.idx_offset,
                        base_vertex: tr.vert_offset as i32,
                        first_instance,
                    });
                    self.indirect_bounds_cpu.push(trans_always_vis);
                    if let Some(last) = self.trans_slab_draws.last_mut()
                        && last.0 == slab_idx
                    {
                        last.2 += 1;
                    } else {
                        self.trans_slab_draws.push((slab_idx, byte_off, 1));
                    }
                }
            }
        }
        debug_assert_eq!(self.indirect_cpu.len(), self.indirect_bounds_cpu.len());
        self.terrain_draw_version = self.terrain_draw_version.wrapping_add(1);
        self.indirect_dirty = true;

        self.last_vis_cache = Some(cache_key);
        self.last_vis_chunks = visible_chunks;
        self.last_vis_tris = visible_tris;
        (visible_chunks, visible_tris)
    }

    /// Collect shadow casters within the light bounds, including off-screen sections.
    ///
    /// For a plane with inward normal n and light direction L, if dot(n, L) >= 0,
    /// a point outside the plane stays outside along X - tL for all t >= 0.
    /// That plane can safely reject the section even for the shadow pass.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn collect_shadow_terrain_draws(
        &mut self,
        cam_pos: Vec3,
        frustum: &Frustum,
        shadow_dist: f32,
        shadow_light_world: Vec3,
        cam_yaw: f32,
        cam_pitch: f32,
    ) {
        if self.chunk_slot_map.is_empty() {
            self.shadow_indirect_cpu.clear();
            self.shadow_solid_slab_draws.clear();
            self.shadow_cutout_slab_draws.clear();
            self.last_shadow_vis_cache = None;
            return;
        }
        let cam_cx = chunk_coord_f32(cam_pos.x);
        let cam_cz = chunk_coord_f32(cam_pos.z);
        // Quantize yaw/pitch to 0.025 rad (~1.43 deg) paired with +8.0 block conservative frustum
        // margin (>4x max 1.43 deg displacement at shadowDistance!) -> 85%+ cache hits on camera turn.
        let yaw_q = (cam_yaw * 40.0).round() as i32;
        let pitch_q = (cam_pitch * 40.0).round() as i32;
        let lx_q = (shadow_light_world.x * 256.0).round() as i32;
        let ly_q = (shadow_light_world.y * 256.0).round() as i32;
        let lz_q = (shadow_light_world.z * 256.0).round() as i32;
        let key = (
            self.chunks_version,
            shadow_dist.to_bits(),
            cam_cx,
            cam_cz,
            yaw_q,
            pitch_q,
            lx_q,
            ly_q,
            lz_q,
        );
        if self.last_shadow_vis_cache == Some(key) {
            return;
        }

        self.rebuild_bfs_grid_if_needed();
        let num_slabs = self.terrain_arena.slabs.len();
        if self.slab_solid_cmds.len() < num_slabs {
            self.slab_solid_cmds
                .resize_with(num_slabs, || Vec::with_capacity(512));
            self.slab_cutout_cmds
                .resize_with(num_slabs, || Vec::with_capacity(256));
        }
        for s in 0..num_slabs {
            self.slab_solid_cmds[s].clear();
            self.slab_cutout_cmds[s].clear();
        }
        self.shadow_indirect_cpu.clear();
        self.shadow_solid_slab_draws.clear();
        self.shadow_cutout_slab_draws.clear();

        #[inline(always)]
        fn push_coalesced(
            cmds: &mut Vec<DrawIndexedIndirectArgs>,
            idx_offset: u32,
            base_vertex: i32,
            first_instance: u32,
            local_start: u32,
            local_end: u32,
        ) {
            if local_end <= local_start {
                return;
            }
            let first_index = idx_offset + local_start;
            let count = local_end - local_start;
            if let Some(last) = cmds.last_mut()
                && last.base_vertex == base_vertex
                && last.first_instance == first_instance
                && last.first_index + last.index_count == first_index
            {
                last.index_count += count;
            } else {
                cmds.push(DrawIndexedIndirectArgs {
                    index_count: count,
                    instance_count: 1,
                    first_index,
                    base_vertex,
                    first_instance,
                });
            }
        }

        // Active downwind camera frustum planes (`dot(n, shadow_light_world) >= 0`), padded outward
        // by +16.0 blocks so tall tree canopies just outside the view frustum, PCF taps, waving
        // leaves, and rotation buckets NEVER clip cast shadows.
        let mut cull_planes = [Vec4::ZERO; 6];
        let mut cull_plane_cnt = 0usize;
        for &p in &frustum.planes {
            let n = Vec3::new(p.x, p.y, p.z);
            if n.dot(shadow_light_world) >= -1e-4 {
                cull_planes[cull_plane_cnt] = Vec4::new(p.x, p.y, p.z, p.w + 16.0);
                cull_plane_cnt += 1;
            }
        }
        // Light-space orthographic shadow box side axes (`[-sdist, +sdist]` around `cam_pos`)
        let s_up = if shadow_light_world.y.abs() > 0.96 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let s_right = s_up.cross(shadow_light_world).normalize_or_zero();
        let s_true_up = shadow_light_world.cross(s_right).normalize_or_zero();
        let s_pad = shadow_dist + 16.0;

        #[inline(always)]
        fn aabb_may_cast_visible_shadow(
            bmin: [f32; 3],
            bmax: [f32; 3],
            cam_pos: Vec3,
            s_right: Vec3,
            s_true_up: Vec3,
            s_pad: f32,
            cull_planes: &[Vec4; 6],
            cull_plane_cnt: usize,
        ) -> bool {
            let cx = 0.5 * (bmin[0] + bmax[0]);
            let cy = 0.5 * (bmin[1] + bmax[1]);
            let cz = 0.5 * (bmin[2] + bmax[2]);
            let hx = 0.5 * (bmax[0] - bmin[0]);
            let hy = 0.5 * (bmax[1] - bmin[1]);
            let hz = 0.5 * (bmax[2] - bmin[2]);
            // 1. Light-space orthographic side clip
            let dx = cx - cam_pos.x;
            let dy = cy - cam_pos.y;
            let dz = cz - cam_pos.z;
            let rx = (dx * s_right.x + dy * s_right.y + dz * s_right.z).abs();
            let rr = hx * s_right.x.abs() + hy * s_right.y.abs() + hz * s_right.z.abs();
            if rx > s_pad + rr {
                return false;
            }
            let ux = (dx * s_true_up.x + dy * s_true_up.y + dz * s_true_up.z).abs();
            let ur = hx * s_true_up.x.abs() + hy * s_true_up.y.abs() + hz * s_true_up.z.abs();
            if ux > s_pad + ur {
                return false;
            }
            // 2. Exact downwind camera frustum half-spaces
            for p in &cull_planes[..cull_plane_cnt] {
                let dist = p.x * cx + p.y * cy + p.z * cz + p.w;
                let r = hx * p.x.abs() + hy * p.y.abs() + hz * p.z.abs();
                if dist + r < 0.0 {
                    return false;
                }
            }
            true
        }

        // Exact orthographic sun-facing directional face mask for closed opaque solid terrain:
        // for any sun direction `shadow_light_world`, the 3 opposite axis-aligned solid face buckets
        // face away from the sun across the ENTIRE world (margin `0.01 > 1/256` cache quantizer).
        // Cuts shadow-pass solid terrain vertex & rasterizer workload by ~50% with zero light leaks.
        // Slot order: 0=-Z, 1=-Y, 2=-X, 3=Unaligned, 4=+Y, 5=+Z, 6=+X
        let shadow_solid_dir_mask: u8 = u8::from(shadow_light_world.z <= 0.01)
            | (u8::from(shadow_light_world.y <= 0.01) << 1)
            | (u8::from(shadow_light_world.x <= 0.01) << 2)
            | (1u8 << 3)
            | (u8::from(shadow_light_world.y >= -0.01) << 4)
            | (u8::from(shadow_light_world.z >= -0.01) << 5)
            | (u8::from(shadow_light_world.x >= -0.01) << 6);

        let r_chunks = ((shadow_dist + 20.0) / 16.0).ceil() as i32;
        let max_r = shadow_dist + 24.0;
        let max_r2 = max_r * max_r;
        let center_x = cam_pos.x;
        let center_z = cam_pos.z;

        /// 3-state shadow column classifier: `0 = OUT` (skip entire column),
        /// `1 = PARTIAL` (test sections), `2 = FULL_IN` (all sections pass without per-section test!).
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        fn classify_shadow_col(
            cx: f32,
            cy: f32,
            cz: f32,
            hy: f32,
            cam_pos: Vec3,
            s_right: Vec3,
            s_true_up: Vec3,
            s_pad: f32,
            cull_planes: &[Vec4; 6],
            cull_plane_cnt: usize,
        ) -> u8 {
            let dx = cx - cam_pos.x;
            let dy = cy - cam_pos.y;
            let dz = cz - cam_pos.z;
            let mut full_in = true;
            let rx = (dx * s_right.x + dy * s_right.y + dz * s_right.z).abs();
            let rr = 8.0 * s_right.x.abs() + hy * s_right.y.abs() + 8.0 * s_right.z.abs();
            if rx > s_pad + rr {
                return 0;
            }
            if rx + rr > s_pad {
                full_in = false;
            }
            let ux = (dx * s_true_up.x + dy * s_true_up.y + dz * s_true_up.z).abs();
            let ur = 8.0 * s_true_up.x.abs() + hy * s_true_up.y.abs() + 8.0 * s_true_up.z.abs();
            if ux > s_pad + ur {
                return 0;
            }
            if ux + ur > s_pad {
                full_in = false;
            }
            for p in &cull_planes[..cull_plane_cnt] {
                let dist = p.x * cx + p.y * cy + p.z * cz + p.w;
                let r = 8.0 * p.x.abs() + hy * p.y.abs() + 8.0 * p.z.abs();
                if dist + r < 0.0 {
                    return 0;
                }
                if dist - r < 0.0 {
                    full_in = false;
                }
            }
            if full_in { 2 } else { 1 }
        }

        if self.visibility_grid.grid_w > 0 && self.visibility_grid.grid_d > 0 {
            let min_x = (cam_cx - r_chunks).max(self.visibility_grid.grid_min_x);
            let max_x = (cam_cx + r_chunks).min(self.visibility_grid.grid_min_x + self.visibility_grid.grid_w as i32 - 1);
            let min_z = (cam_cz - r_chunks).max(self.visibility_grid.grid_min_z);
            let max_z = (cam_cz + r_chunks).min(self.visibility_grid.grid_min_z + self.visibility_grid.grid_d as i32 - 1);
            let compact_secs = &self.visibility_grid.compact_sections;
            let compact_cutouts = &self.visibility_grid.compact_cutouts;
            if min_x <= max_x && min_z <= max_z {
                // Front-to-back sun-ray ordering: draw high-Y surface/canopy sections and sunward
                // hills FIRST so GPU Early-Z rejects deep underground caves & shadowed valleys.
                let rev_z = shadow_light_world.z > 0.0;
                let rev_x = shadow_light_world.x > 0.0;
                let rev_y = shadow_light_world.y >= 0.0;
                let z_cnt = (max_z - min_z + 1) as usize;
                let x_cnt = (max_x - min_x + 1) as usize;
                for zi in 0..z_cnt {
                    let cz = if rev_z {
                        max_z - zi as i32
                    } else {
                        min_z + zi as i32
                    };
                    let row = (cz - self.visibility_grid.grid_min_z) as usize * self.visibility_grid.grid_w;
                    let cz_f = (cz * 16 + 8) as f32;
                    let dz = cz_f - center_z;
                    let dz2 = dz * dz;
                    for xi in 0..x_cnt {
                        let cx = if rev_x {
                            max_x - xi as i32
                        } else {
                            min_x + xi as i32
                        };
                        let cx_f = (cx * 16 + 8) as f32;
                        let dx = cx_f - center_x;
                        if dx * dx + dz2 > max_r2 {
                            continue;
                        }
                        let b_idx = row + (cx - self.visibility_grid.grid_min_x) as usize;
                        let gmask = self.visibility_grid.has_geom_mask[b_idx];
                        if gmask == 0 {
                            continue;
                        }
                        let min_sy_c = gmask.trailing_zeros() as i32 + self.world_min_section_y;
                        let max_sy_c =
                            (31 - gmask.leading_zeros() as i32) + self.world_min_section_y;
                        let col_y0 = (min_sy_c * 16) as f32;
                        let col_y1 = ((max_sy_c + 1) * 16) as f32;
                        let col_hy = 0.5 * (col_y1 - col_y0);
                        let col_cy = col_y0 + col_hy;
                        let col_state = classify_shadow_col(
                            cx_f,
                            col_cy,
                            cz_f,
                            col_hy,
                            cam_pos,
                            s_right,
                            s_true_up,
                            s_pad,
                            &cull_planes,
                            cull_plane_cnt,
                        );
                        if col_state == 0 {
                            continue;
                        }
                        let base = self.visibility_grid.col_sec_base[b_idx] as usize;
                        let count = gmask.count_ones() as usize;
                        for si in 0..count {
                            let sec = &compact_secs[if rev_y {
                                base + count - 1 - si
                            } else {
                                base + si
                            }];
                            if col_state == 1
                                && !aabb_may_cast_visible_shadow(
                                    sec.bounds_min,
                                    sec.bounds_max,
                                    cam_pos,
                                    s_right,
                                    s_true_up,
                                    s_pad,
                                    &cull_planes,
                                    cull_plane_cnt,
                                )
                            {
                                continue;
                            }
                            let first_instance =
                                pack_terrain_instance(cx, cz, cam_cx, cam_cz, sec.y_mode);
                            if sec.opaque_slab != u16::MAX
                                && (shadow_solid_dir_mask & sec.opaque_nonempty_dirs) != 0
                            {
                                let bridged = (shadow_solid_dir_mask
                                    | (!sec.opaque_nonempty_dirs & 0x7F))
                                    as usize;
                                let cmds = &mut self.slab_solid_cmds[sec.opaque_slab as usize];
                                if bridged == 0x7F {
                                    push_coalesced(
                                        cmds,
                                        sec.opaque_idx_off,
                                        sec.opaque_vert_off,
                                        first_instance,
                                        sec.opaque_dir_bounds[0],
                                        sec.opaque_dir_bounds[7],
                                    );
                                } else {
                                    let (run_count, runs) = DIR_RUN_TABLE[bridged];
                                    for i in 0..run_count as usize {
                                        let (lo, hi) = runs[i];
                                        let s = sec.opaque_dir_bounds[lo as usize];
                                        let e = sec.opaque_dir_bounds[hi as usize];
                                        if e > s {
                                            if i == 0 {
                                                push_coalesced(
                                                    cmds,
                                                    sec.opaque_idx_off,
                                                    sec.opaque_vert_off,
                                                    first_instance,
                                                    s,
                                                    e,
                                                );
                                            } else {
                                                cmds.push(DrawIndexedIndirectArgs {
                                                    index_count: e - s,
                                                    instance_count: 1,
                                                    first_index: sec.opaque_idx_off + s,
                                                    base_vertex: sec.opaque_vert_off,
                                                    first_instance,
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                            if sec.cutout_idx != u32::MAX {
                                let cu = &compact_cutouts[sec.cutout_idx as usize];
                                push_coalesced(
                                    &mut self.slab_cutout_cmds[cu.slab as usize],
                                    cu.idx_off,
                                    cu.vert_off,
                                    first_instance,
                                    cu.dir_bounds[0],
                                    cu.dir_bounds[7],
                                );
                            }
                        }
                    }
                }
            }
        } else {
            for (&pos, &slot) in &self.chunk_slot_map {
                let dx = (pos.x * 16 + 8) as f32 - center_x;
                let dz = (pos.z * 16 + 8) as f32 - center_z;
                if dx * dx + dz * dz > max_r2 {
                    continue;
                }
                let Some(ch) = self.chunk_slots[slot as usize].as_ref() else {
                    continue;
                };
                for (sy, sec) in ch.sections.iter().enumerate() {
                    if !sec.has_geometry {
                        continue;
                    }
                    let y_mode = if ch.has_populated_sections {
                        sy as u8
                    } else {
                        Y_MODE_COLUMN_LOCAL
                    };
                    let first_instance =
                        pack_terrain_instance(pos.x, pos.z, cam_cx, cam_cz, y_mode);
                    if sec.opaque_end > sec.opaque_start
                        && let Some(op) = ch.opaque
                    {
                        push_coalesced(
                            &mut self.slab_solid_cmds[op.slab as usize],
                            op.idx_offset,
                            op.vert_offset as i32,
                            first_instance,
                            sec.opaque_start,
                            sec.opaque_end,
                        );
                    }
                    if sec.cutout_end > sec.cutout_start
                        && let Some(cu) = ch.cutout
                    {
                        push_coalesced(
                            &mut self.slab_cutout_cmds[cu.slab as usize],
                            cu.idx_offset,
                            cu.vert_offset as i32,
                            first_instance,
                            sec.cutout_start,
                            sec.cutout_end,
                        );
                    }
                }
            }
        }

        let stride = std::mem::size_of::<DrawIndexedIndirectArgs>() as u64;
        for s in 0..num_slabs {
            let cmds = &self.slab_solid_cmds[s];
            if !cmds.is_empty() {
                let byte_off = (self.shadow_indirect_cpu.len() as u64) * stride;
                self.shadow_indirect_cpu.extend_from_slice(cmds);
                self.shadow_solid_slab_draws
                    .push((s, byte_off, cmds.len() as u32));
            }
        }
        for s in 0..num_slabs {
            let cmds = &self.slab_cutout_cmds[s];
            if !cmds.is_empty() {
                let byte_off = (self.shadow_indirect_cpu.len() as u64) * stride;
                self.shadow_indirect_cpu.extend_from_slice(cmds);
                self.shadow_cutout_slab_draws
                    .push((s, byte_off, cmds.len() as u32));
            }
        }
        self.last_shadow_vis_cache = Some(key);
    }

    /// Sort newly uploaded translucent chunks (so chunks beyond the nearest 15 are NEVER left
    /// permanently unsorted, matching `RenderChunk.java:250-255`), and whenever the camera moves
    /// more than `1.0` block, re-sort up to `MAX_RESORT_TRANSLUCENT_CHUNKS` (`15`) nearest
    /// frustum-visible translucent chunks matching `RenderGlobal.java:856-875`.
    #[cfg(test)]
    pub(crate) fn resort_nearest_translucent_chunks(
        &mut self,
        cam_pos: [f32; 3],
        frustum: &Frustum,
    ) -> usize {
        self.resort_nearest_translucent_chunks_ex(cam_pos, frustum, false)
    }

    pub(crate) fn resort_nearest_translucent_chunks_ex(
        &mut self,
        cam_pos: [f32; 3],
        frustum: &Frustum,
        use_vk_fast: bool,
    ) -> usize {
        // O(1) fast path on ~99.9% of frames: skip scanning chunks when no unsorted translucent
        // chunks exist AND the camera hasn't moved past the 1.0-block re-sort threshold.
        let moved = camera_moved_past_threshold(
            self.last_trans_sort_cam_pos,
            cam_pos,
            TRANSLUCENT_RESORT_DIST_SQ,
        );
        if !self.has_unsorted_translucent && !moved {
            return 0;
        }
        self.rebuild_bfs_grid_if_needed();
        if self.translucent_slots.is_empty() {
            self.has_unsorted_translucent = false;
            if moved {
                self.last_trans_sort_cam_pos = Some(cam_pos);
            }
            return 0;
        }

        let mut resorted = 0usize;
        self.initially_sorted_scratch.clear();
        if self.has_unsorted_translucent {
            for &slot in &self.translucent_slots {
                if let Some(chunk) = self.chunk_slots[slot as usize].as_mut()
                    && let (Some(tr_slice), Some(tr_cpu)) =
                        (chunk.translucent, chunk.translucent_cpu.as_mut())
                    && tr_cpu.needs_initial_sort
                {
                    let changed = mesher::resort_translucent(
                        tr_cpu,
                        cam_pos,
                        &mut self.trans_sort_order_scratch,
                        &mut self.trans_sort_reorder_scratch,
                    );
                    tr_cpu.needs_initial_sort = false;
                    if changed {
                        let (dst_vk, is_u16) = self
                            .terrain_arena
                            .slabs
                            .get(tr_slice.slab as usize)
                            .map(|s| (s.index_buf.raw_vk, s.is_u16))
                            .unwrap_or((ash::vk::Buffer::null(), false));
                        if use_vk_fast && dst_vk != ash::vk::Buffer::null() {
                            let byte_offset = self.vk_buf_copy_staging.len();
                            let (dst_off, byte_len) = if is_u16 {
                                self.terrain_arena.u16_scratch.clear();
                                self.terrain_arena
                                    .u16_scratch
                                    .extend(tr_cpu.indices.iter().map(|&i| i as u16));
                                let bytes: &[u8] =
                                    bytemuck::cast_slice(&self.terrain_arena.u16_scratch);
                                self.vk_buf_copy_staging.extend_from_slice(bytes);
                                ((tr_slice.idx_offset as u64) * 2, bytes.len())
                            } else {
                                let bytes: &[u8] = bytemuck::cast_slice(&tr_cpu.indices);
                                self.vk_buf_copy_staging.extend_from_slice(bytes);
                                ((tr_slice.idx_offset as u64) * 4, bytes.len())
                            };
                            self.vk_buf_copy_ops.push(vk_fast::VkBufCopySpec {
                                dst_buf: dst_vk,
                                dst_off,
                                byte_offset,
                                byte_len,
                            });
                        } else if self
                            .terrain_arena
                            .update_indices(&self.frame_writes, tr_slice, &tr_cpu.indices)
                        {
                            self.pending_vk_wgpu_queue_flush = true;
                        }
                    }
                    self.initially_sorted_scratch.push((chunk.pos, slot));
                    resorted += 1;
                }
            }
            self.has_unsorted_translucent = false;
        }

        if !moved {
            return resorted;
        }
        self.last_trans_sort_cam_pos = Some(cam_pos);

        self.initially_sorted_scratch
            .sort_unstable_by_key(|(cp, _)| (cp.x, cp.z));
        let world_min_y = (self.world_min_section_y * 16) as f32;
        let world_max_y =
            ((self.world_min_section_y + self.visibility_grid.section_count as i32) * 16) as f32;
        let nearest = select_nearest_visible_translucent_chunks_in_y_range(
            self.translucent_slots
                .iter()
                .filter_map(|&slot| self.chunk_slots[slot as usize].as_ref().map(|c| c.pos))
                .filter(|cp| {
                    self.initially_sorted_scratch
                        .binary_search_by_key(&(cp.x, cp.z), |(p, _)| (p.x, p.z))
                        .is_err()
                }),
            cam_pos,
            frustum,
            MAX_RESORT_TRANSLUCENT_CHUNKS,
            world_min_y,
            world_max_y,
        );

        for cp in nearest {
            if let Some(&slot) = self.chunk_slot_map.get(&cp)
                && let Some(chunk) = self.chunk_slots[slot as usize].as_mut()
                && let (Some(tr_slice), Some(tr_cpu)) =
                    (chunk.translucent, chunk.translucent_cpu.as_mut())
            {
                let changed = mesher::resort_translucent(
                    tr_cpu,
                    cam_pos,
                    &mut self.trans_sort_order_scratch,
                    &mut self.trans_sort_reorder_scratch,
                );
                if changed {
                    let (dst_vk, is_u16) = self
                        .terrain_arena
                        .slabs
                        .get(tr_slice.slab as usize)
                        .map(|s| (s.index_buf.raw_vk, s.is_u16))
                        .unwrap_or((ash::vk::Buffer::null(), false));
                    if use_vk_fast && dst_vk != ash::vk::Buffer::null() {
                        let byte_offset = self.vk_buf_copy_staging.len();
                        let (dst_off, byte_len) = if is_u16 {
                            self.terrain_arena.u16_scratch.clear();
                            self.terrain_arena
                                .u16_scratch
                                .extend(tr_cpu.indices.iter().map(|&i| i as u16));
                            let bytes: &[u8] =
                                bytemuck::cast_slice(&self.terrain_arena.u16_scratch);
                            self.vk_buf_copy_staging.extend_from_slice(bytes);
                            ((tr_slice.idx_offset as u64) * 2, bytes.len())
                        } else {
                            let bytes: &[u8] = bytemuck::cast_slice(&tr_cpu.indices);
                            self.vk_buf_copy_staging.extend_from_slice(bytes);
                            ((tr_slice.idx_offset as u64) * 4, bytes.len())
                        };
                        self.vk_buf_copy_ops.push(vk_fast::VkBufCopySpec {
                            dst_buf: dst_vk,
                            dst_off,
                            byte_offset,
                            byte_len,
                        });
                    } else if self
                        .terrain_arena
                        .update_indices(&self.frame_writes, tr_slice, &tr_cpu.indices)
                    {
                        self.pending_vk_wgpu_queue_flush = true;
                    }
                }
                resorted += 1;
            }
        }
        resorted
    }
}

#[cfg(test)]
mod column_tests {
    use super::*;
    use crate::{
        camera::Camera,
        mesher::{MesherOptions, mesh_chunk_with_settings},
        types::RenderResources,
    };
    use valkyria_world::ClientWorld;
    use std::time::Instant;

    fn atlas() -> Option<RenderResources> {
        let path = std::env::var_os("VALK_BENCH_ASSETS")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client.zip")
            });
        if !path.is_file() {
            return None;
        }
        let snap = valkyria_assets::reload_snapshot::build_resource_reload_snapshot(
            &path,
            &[],
            None,
            "en_US",
            4,
        )
        .unwrap();
        Some(RenderResources::from_reload_snapshot(&snap, None))
    }

    fn camera(yaw: f32) -> Camera {
        Camera {
            pos: glam::DVec3::new(8., 83., -2.),
            yaw,
            pitch: -0.35,
            fov_deg: 70.,
        }
    }

    fn collect(gpu: &mut GpuState, cam: &Camera) -> (usize, u64) {
        let f = Frustum::from_view_proj(cam.view_proj(16.0 / 9.0, 512.));
        gpu.collect_visible_terrain_sections(cam.pos.as_vec3(), &f, Some(256.))
    }

    #[test]
    fn updated_column_and_full_rebuild_give_the_same_draws() {
        let Some(resources) = atlas() else { return };
        let mut gpu = GpuState::new_offscreen(640, 360, &resources);
        let mut world = ClientWorld::generate_showcase(3);
        let cp = ChunkPos::new(0, 0);
        let cam = camera(0.45);
        for greedy_enabled in [true, false] {
            let opts = MesherOptions {
                greedy_enabled,
                ..Default::default()
            };
            gpu.clear_chunks();
            for pos in world.chunks.keys().copied() {
                let mesh =
                    mesh_chunk_with_settings(&world, pos, &resources.block_atlas, None, opts);
                gpu.upload_chunk(pos, &mesh);
            }
            collect(&mut gpu, &cam);
            let mut updates = 0;
            let mut full = 0;
            let edits = [
                (74, 1),
                (74, 3),
                (74, 2),
                (75, 1),
                (75, 3),
                (120, 1),
                (120, 0),
                (74, 18),
                (74, 20),
                (74, 9),
                (74, 0),
                (75, 0),
                (74, 4),
                (74, 1),
                (74, 3),
            ];
            for (i, (y, id)) in edits.into_iter().enumerate() {
                world.apply_block_change(8, y, 9, id << 4);
                let mesh = mesh_chunk_with_settings(&world, cp, &resources.block_atlas, None, opts);
                gpu.upload_chunk(cp, &mesh);
                if gpu.chunks_version == gpu.visibility_grid.grid_version {
                    updates += 1;
                } else {
                    full += 1;
                }
                let view = camera(i as f32 * 0.032);
                let a = collect(&mut gpu, &view);
                let commands = bytemuck::cast_slice::<_, u8>(&gpu.indirect_cpu).to_vec();
                let bounds = bytemuck::cast_slice::<_, u8>(&gpu.indirect_bounds_cpu).to_vec();
                let grid = &gpu.visibility_grid;
                let before = (
                    grid.compact_sections.clone(),
                    grid.compact_cutouts.clone(),
                    grid.compact_greedy_solids.clone(),
                    grid.compact_greedy_cutouts.clone(),
                    grid.compact_greedy_trans.clone(),
                    grid.col_trans.clone(),
                );
                gpu.visibility_grid.grid_version = u64::MAX;
                gpu.last_vis_cache = None;
                assert_eq!(a, collect(&mut gpu, &view));
                assert_eq!(commands, bytemuck::cast_slice::<_, u8>(&gpu.indirect_cpu));
                assert_eq!(
                    bounds,
                    bytemuck::cast_slice::<_, u8>(&gpu.indirect_bounds_cpu)
                );
                let grid = &gpu.visibility_grid;
                assert_eq!(before.0, grid.compact_sections);
                assert_eq!(before.1, grid.compact_cutouts);
                assert_eq!(before.2, grid.compact_greedy_solids);
                assert_eq!(before.3, grid.compact_greedy_cutouts);
                assert_eq!(before.4, grid.compact_greedy_trans);
                assert_eq!(before.5, grid.col_trans);
            }
            assert!(
                updates >= 3 && full >= 2,
                "{updates} updates, {full} rebuilds"
            );
            gpu.remove_chunk(cp);
            collect(&mut gpu, &cam);
            let mesh = mesh_chunk_with_settings(&world, cp, &resources.block_atlas, None, opts);
            gpu.upload_chunk(cp, &mesh);
            assert_ne!(gpu.visibility_grid.grid_version, gpu.chunks_version);
        }
    }

    #[test]
    #[ignore = "local CPU cost of editing a resident column"]
    fn measure_resident_column_edits() {
        let resources = atlas().expect("needs vanilla textures");
        let mut gpu = GpuState::new_offscreen(1920, 1080, &resources);
        let cp = ChunkPos::new(0, 0);
        let cam = camera(0.35);
        let opts = MesherOptions {
            greedy_enabled: true,
            ..Default::default()
        };
        for radius in [4, 8, 16, 24, 32] {
            gpu.clear_chunks();
            let mut world = ClientWorld::generate_showcase(radius);
            for pos in world.chunks.keys().copied() {
                gpu.upload_chunk(
                    pos,
                    &mesh_chunk_with_settings(&world, pos, &resources.block_atlas, None, opts),
                );
            }
            let variants = [1, 3].map(|id| {
                world.apply_block_change(8, 74, 9, id << 4);
                mesh_chunk_with_settings(&world, cp, &resources.block_atlas, None, opts)
            });
            collect(&mut gpu, &cam);
            let mut ref_draws = None;
            for force in [true, false, false, true] {
                let mut times = Vec::new();
                let mut hit = 0;
                for i in 0..256 {
                    if force {
                        gpu.visibility_grid.grid_version = u64::MAX;
                    }
                    let t = Instant::now();
                    gpu.upload_chunk(cp, &variants[i % 2]);
                    if gpu.visibility_grid.grid_version == gpu.chunks_version {
                        hit += 1;
                    }
                    let count = collect(&mut gpu, &cam);
                    let ns = t.elapsed().as_nanos();
                    if i >= 32 {
                        times.push(ns);
                    }
                    assert_eq!(*ref_draws.get_or_insert(count), count);
                }
                times.sort_unstable();
                eprintln!(
                    "COLUMN rd={radius} n={} force={force} hit={hit} p50={} p95={}",
                    times.len(),
                    times[112],
                    times[212]
                );
            }
        }
    }

    /// Compare the exact command buffers that go to the renderer against a
    /// fresh traversal. Restore the incremental cache afterwards so the next
    /// iteration continues from precisely the state being tested.
    fn compare_fresh(gpu: &mut GpuState, cam: &Camera, padded: bool) -> (usize, u64) {
        let f = Frustum::from_view_proj(cam.view_proj(16.0 / 9.0, 512.));
        let p = Frustum::from_view_proj_padded(cam.view_proj(16.0 / 9.0, 528.), 0.5);
        let collect = |state: &mut GpuState| {
            state.last_vis_cache = None;
            let stats = state.collect_visible_terrain_sections_inner(
                cam.pos.as_vec3(),
                &f,
                padded.then_some(&p),
                70.,
                Some(256.),
            );
            state.last_shadow_vis_cache = None;
            state.collect_shadow_terrain_draws(
                cam.pos.as_vec3(),
                &f,
                160.,
                Vec3::new(0.6, 0.8, 0.),
                cam.yaw,
                cam.pitch,
            );
            (
                stats,
                bytemuck::cast_slice::<_, u8>(&state.indirect_cpu).to_vec(),
                bytemuck::cast_slice::<_, u8>(&state.indirect_bounds_cpu).to_vec(),
                state.greedy_solid_slab_draws.clone(),
                state.greedy_solid_far_slab_draws.clone(),
                state.greedy_cutout_slab_draws.clone(),
                state.greedy_cutout_far_slab_draws.clone(),
                state.greedy_trans_slab_draws.clone(),
                state.solid_slab_draws.clone(),
                state.cutout_slab_draws.clone(),
                state.trans_slab_draws.clone(),
                (
                    state.world_min_nonempty_sy,
                    state.world_max_nonempty_sy,
                    bytemuck::cast_slice::<_, u8>(&state.shadow_indirect_cpu).to_vec(),
                    state.shadow_solid_slab_draws.clone(),
                    state.shadow_cutout_slab_draws.clone(),
                ),
            )
        };
        let current = collect(gpu);
        let cache = std::mem::take(&mut gpu.visibility_grid);
        let rebuilt = collect(gpu);
        assert_eq!(current.0, rebuilt.0, "visibility totals at {:?}", cam.pos);
        assert!(current.1 == rebuilt.1, "terrain commands at {:?}", cam.pos);
        assert!(current.2 == rebuilt.2, "Hi-Z bounds at {:?}", cam.pos);
        assert!(
            current == rebuilt,
            "draw ranges or shadow data at {:?}, padded={padded}",
            cam.pos
        );
        assert!(cache.baked_secs.len() <= cache.section_limit());
        gpu.visibility_grid = cache;
        current.0
    }

    #[test]
    fn cached_draws_match_rebuild_on_motion_churn_and_reopened_visibility() {
        use crate::mesher::{ChunkMeshData, GpuQuadAtom};
        use crate::texture_upload::{fallback_gui_textures, fallback_render_resources};
        let atlas = valkyria_assets::BlockAtlas {
            rules: Default::default(),
            width: 64,
            height: 64,
            tile_size: 16,
            grid_cols: 4,
            rgba: vec![220; 64 * 64 * 4],
            tiles: Default::default(),
        };
        let resources = fallback_render_resources(atlas, fallback_gui_textures());
        let mut gpu = GpuState::new_offscreen(128, 72, &resources);
        let build = |cp: ChunkPos,
                     layers: std::ops::RangeInclusive<usize>,
                     min_sy: i32,
                     blocked: bool,
                     legacy: bool| {
            let mut m = ChunkMeshData::default();
            let atom = GpuQuadAtom {
                w0: 0,
                w1: 0,
                w2: 0,
                w3: 0,
            };
            for sy in layers {
                let x = (cp.x * 16) as f32;
                let z = (cp.z * 16) as f32;
                let y = ((sy as i32 + min_sy) * 16) as f32;
                let bounds_min = [x + 3.0, y + 1.25, z + 2.25];
                let bounds_max = [x + 14.5, y + 9.0, z + 13.5];
                let visibility = if blocked {
                    SectionVisibility::NONE
                } else {
                    SectionVisibility::ALL
                };
                if legacy {
                    let start = m.opaque_indices.len() as u32;
                    let dirs = std::array::from_fn(|i| start + i as u32 * 3);
                    let v = mesher::TerrainVertex {
                        pos: bounds_min,
                        uv: [0.; 2],
                        color_shade: [1.; 4],
                        light_uv: [0.; 2],
                    };
                    m.opaque_verts.extend([v; 21]);
                    m.opaque_indices.extend(start..start + 21);
                    m.cutout_verts.extend([v; 21]);
                    m.cutout_indices.extend(start..start + 21);
                    m.sections[sy] = SectionDrawMeta {
                        bounds_min,
                        bounds_max,
                        has_geometry: true,
                        visibility,
                        opaque_start: start,
                        opaque_end: start + 21,
                        opaque_dir_bounds: dirs,
                        cutout_start: start,
                        cutout_end: start + 21,
                        cutout_dir_bounds: dirs,
                        ..SectionDrawMeta::default()
                    };
                    continue;
                }
                let start = m.greedy_opaque_quads.len() as u32;
                m.greedy_opaque_quads.extend([atom; 7]);
                m.greedy_cutout_quads.extend([atom; 7]);
                m.greedy_trans_quads.extend([atom; 7]);
                let dirs = std::array::from_fn(|i| start + i as u32);
                m.sections[sy] = SectionDrawMeta {
                    bounds_min,
                    bounds_max,
                    has_geometry: true,
                    visibility,
                    greedy_opaque_start: start,
                    greedy_opaque_end: start + 7,
                    greedy_cutout_start: start,
                    greedy_cutout_end: start + 7,
                    greedy_trans_start: start,
                    greedy_trans_end: start + 7,
                    greedy_opaque_dir_bounds: dirs,
                    greedy_cutout_dir_bounds: dirs,
                    greedy_trans_dir_bounds: dirs,
                    ..Default::default()
                };
            }
            m
        };
        let mesh = |cp, upper, blocked| build(cp, 4..=4 + usize::from(upper), 0, blocked, false);
        for z in -4..=4 {
            for x in -4..=4 {
                let cp = ChunkPos::new(x, z);
                gpu.upload_chunk(cp, &mesh(cp, false, false));
            }
        }
        let mut cam = camera(0.);
        cam.pos = glam::DVec3::new(8., 70., 8.);
        (cam.yaw, cam.pitch) = crate::mc_yaw_pitch_to_camera(0., 0.);
        compare_fresh(&mut gpu, &cam, true);
        let origin = ChunkPos::new(0, 0);
        let wall = ChunkPos::new(0, 1);
        let hidden = ChunkPos::new(0, 2);
        // Rounding just above a padded face threshold. At x=1e-10 the
        // padded camera still rounds to 0.25, so the subsequent x=0.1
        // motion must not inherit the previously suppressed +X direction.
        let mut edge = mesh(hidden, false, false);
        edge.sections[4].bounds_min[0] = 0.25;
        gpu.upload_chunk(hidden, &edge);
        cam.pos.x = 1e-10;
        let edge_closed = compare_fresh(&mut gpu, &cam, true);
        cam.pos.x = 0.1;
        let edge_open = compare_fresh(&mut gpu, &cam, true);
        assert!(edge_open.1 > edge_closed.1);
        cam.pos.x = 8.;
        gpu.upload_chunk(hidden, &mesh(hidden, false, false));
        compare_fresh(&mut gpu, &cam, true);
        // Add and drop a previously empty upper section many times. Exercise
        // both local repairs and periodic retirement of stale records.
        let mut repairs = 0;
        for i in 0..96 {
            gpu.upload_chunk(origin, &mesh(origin, i % 2 == 0, false));
            if gpu.visibility_grid.grid_version == gpu.chunks_version {
                repairs += 1;
            }
            compare_fresh(&mut gpu, &cam, true);
        }
        assert!(
            repairs > 70 && repairs < 96,
            "expected local repairs and compaction, got {repairs} repairs"
        );
        gpu.upload_chunk(wall, &mesh(wall, false, true));
        compare_fresh(&mut gpu, &cam, true);
        gpu.upload_chunk(hidden, &mesh(hidden, true, false));
        let closed = compare_fresh(&mut gpu, &cam, true);
        gpu.upload_chunk(wall, &mesh(wall, false, false));
        let open = compare_fresh(&mut gpu, &cam, true);
        assert!(open.1 > closed.1);
        // Multiple dirty columns before a frame, exact axis crossings, jumps
        // across the origin and a camera temporarily outside the vertical grid.
        for padded in [false, true] {
            for i in 0..240 {
                if i % 23 == 0 {
                    for cp in [origin, wall, hidden] {
                        gpu.upload_chunk(cp, &mesh(cp, i % 46 == 0, false));
                    }
                }
                let x = match i % 48 {
                    0 => -15.0,
                    1 => 65.0,
                    2 => 0.0,
                    _ => (i % 32) as f64 * 0.5,
                };
                let y = if i % 61 == 0 {
                    310.0
                } else {
                    64. + (i % 31) as f64 * 0.5
                };
                cam.pos = glam::DVec3::new(x, y, (i % 25) as f64 * 0.625);
                cam.yaw = i as f32 * 0.17;
                compare_fresh(&mut gpu, &cam, padded);
            }
        }
        // Toggle greedy and shader-pack layout at the 24-section limit,
        // with disjoint directional groups in every layer. Exercise all axes.
        gpu.clear_chunks();
        gpu.set_world_min_section_y(-4);
        for legacy in [false, true, false] {
            for z in -3..=3 {
                for x in -3..=3 {
                    let cp = ChunkPos::new(x, z);
                    gpu.upload_chunk(cp, &build(cp, 0..=23, -4, false, legacy));
                }
            }
            for y in [-63., -1., 0., 310., 319.9, 325., 80.] {
                for (yaw, pitch) in [
                    (0., 0.),
                    (90., 0.),
                    (-90., 0.),
                    (180., 0.),
                    (0., 89.99),
                    (0., -89.99),
                ] {
                    for x in [15.99, 16., 8., -0.01] {
                        cam.pos = glam::DVec3::new(x, y, -x);
                        (cam.yaw, cam.pitch) = crate::mc_yaw_pitch_to_camera(yaw, pitch);
                        compare_fresh(&mut gpu, &cam, true);
                    }
                }
            }
        }
    }

    #[test]
    fn shorter_client_view_matches_sparse_scan() {
        let resources = atlas().unwrap_or_else(|| {
            let atlas = valkyria_assets::BlockAtlas {
                rules: Default::default(),
                width: 64,
                height: 64,
                tile_size: 16,
                grid_cols: 4,
                rgba: vec![220; 64 * 64 * 4],
                tiles: Default::default(),
            };
            crate::texture_upload::fallback_render_resources(
                atlas,
                crate::texture_upload::fallback_gui_textures(),
            )
        });
        let mut gpu = GpuState::new_offscreen(1280, 720, &resources);
        let mut world = ClientWorld::generate_showcase(9);
        let mesh = |world: &ClientWorld, cp, opts| {
            mesh_chunk_with_settings(world, cp, &resources.block_atlas, None, opts)
        };
        let capture = |gpu: &mut GpuState, cam: &Camera, distance: f32, padded: bool| {
            gpu.last_vis_cache = None;
            let f = Frustum::from_view_proj(cam.view_proj(16.0 / 9.0, 512.));
            let wider = Frustum::from_view_proj_padded(
                cam.view_proj_with_fx(16.0 / 9.0, 528., cam.fov_deg + 2., None),
                0.5,
            );
            let result = gpu.collect_visible_terrain_sections_inner(
                cam.pos.as_vec3(),
                &f,
                padded.then_some(&wider),
                cam.fov_deg,
                Some(distance),
            );
            (
                result,
                bytemuck::cast_slice::<_, u8>(&gpu.indirect_cpu).to_vec(),
                bytemuck::cast_slice::<_, u8>(&gpu.indirect_bounds_cpu).to_vec(),
                gpu.greedy_solid_slab_draws.clone(),
                gpu.greedy_solid_far_slab_draws.clone(),
                gpu.greedy_cutout_slab_draws.clone(),
                gpu.greedy_cutout_far_slab_draws.clone(),
                gpu.greedy_trans_slab_draws.clone(),
                gpu.solid_slab_draws.clone(),
                gpu.cutout_slab_draws.clone(),
                gpu.trans_slab_draws.clone(),
            )
        };
        for greedy_enabled in [false, true] {
            let opts = MesherOptions {
                greedy_enabled,
                ..Default::default()
            };
            gpu.clear_chunks();
            for cp in world.chunks.keys().copied() {
                gpu.upload_chunk(cp, &mesh(&world, cp, opts));
            }
            for i in 0..192 {
                let cp = ChunkPos::new(1, -2);
                if i % 31 == 1 {
                    gpu.remove_chunk(cp);
                } else if i % 31 == 7 {
                    gpu.upload_chunk(cp, &mesh(&world, cp, opts));
                }
                if i % 13 == 0 {
                    world.apply_block_change(8, 80, 8, if i % 26 == 0 { 16 } else { 0 });
                    let cp = ChunkPos::new(0, 0);
                    gpu.upload_chunk(cp, &mesh(&world, cp, opts));
                }
                let mut cam = camera(i as f32 * 0.1);
                let d = [32., 64., 95., 96.][(i / 24) % 4];
                let padded = i % 2 == 0;
                let x = [-48., -0.01, 0., 0.125, 8., 15.99, 16., 70., 160., -220., 8., 8.][i % 12];
                cam.pos = glam::DVec3::new(x, if i % 23 == 1 { 280. } else { 68. }, -x);
                let actual = capture(&mut gpu, &cam, d, padded);
                let w = gpu.visibility_grid.grid_w;
                assert!(w > 0);
                // Force the reference traversal without changing resident slots.
                gpu.visibility_grid.grid_w = 0;
                let expected = capture(&mut gpu, &cam, d, padded);
                gpu.visibility_grid.grid_w = w;
                assert_eq!(actual.0, expected.0, "totals i={i}");
                assert!(actual.1 == expected.1, "commands i={i}");
                assert!(actual.2 == expected.2, "Hi-Z i={i}");
                assert!(actual == expected, "slabs i={i}");
            }
        }
    }
}
