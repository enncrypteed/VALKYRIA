//! Persistent working set for section visibility traversal and the compact draw list.
//! A new grid always forces the first traversal to populate the chunk indices.

use super::culling::{BfsNode, BfsVisibleSec, CompactBfsSection, CompactCutoutSection, CompactTransChunk};
use crate::gpu_buffers::DrawIndexedIndirectArgs;
use crate::hiz;

/// Cache key for the omnidirectional 360° `VisGraph` reachability list (`reach_cols` /
/// `reach_sec_indices`). Because 3D `VisGraph` reachability from `(cam_cx, cam_sy, cam_cz)`
/// depends ONLY on world chunks and the player's 16×16×16 section coordinate (NEVER on yaw/pitch/FOV!),
/// mouse rotation skips the entire 3D BFS and sweeps only L1-cached reachable columns.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ReachCacheKey {
    pub(super) chunks_version: u64,
    pub(super) cam_cx: i32,
    pub(super) cam_sy: i32,
    pub(super) cam_cz: i32,
    pub(super) min_section_y: i32,
    pub(super) grid_min_x: i32,
    pub(super) grid_min_z: i32,
    pub(super) grid_w: u16,
    pub(super) grid_d: u16,
    pub(super) sky_ceiling_sy: u8,
    pub(super) floor_sy: u8,
}

/// Draws depend on the cached traversal and the padded or exact face selection margin.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct BakedDrawKey {
    pub(super) reach_key: ReachCacheKey,
    pub(super) dir_margin_bits: u32,
}

pub(super) const BAKED_COL_MULTI_SLAB: u8 = 1 << 0;
pub(super) const BAKED_COL_HAS_TR: u8 = 1 << 1;
pub(super) const BAKED_COL_HAS_GT: u8 = 1 << 2;
pub(super) const BAKED_COL_HAS_GS: u8 = 1 << 3;
pub(super) const BAKED_COL_HAS_S: u8 = 1 << 4;
pub(super) const BAKED_COL_HAS_GC: u8 = 1 << 5;
pub(super) const BAKED_COL_HAS_C: u8 = 1 << 6;

/// Compact 40-byte column descriptor for O(1) `memcpy` draw emission when `cv == 2` (fully inside
/// frustum) and single-slab, falling back to `baked_secs[sec_start..sec_start+sec_count]` on `cv == 1`.
#[derive(Clone, Copy, Default)]
pub(super) struct BakedCol {
    pub(super) sec_start: u32,
    pub(super) col_tris: u32,
    pub(super) gs_start: u32,
    pub(super) s_start: u32,
    pub(super) gc_start: u32,
    pub(super) c_start: u32,
    pub(super) gt_start: u32,
    pub(super) b_idx: u16,
    pub(super) gx: u8,
    pub(super) gz: u8,
    pub(super) sec_count: u8,
    pub(super) flags: u8,
    pub(super) gs_len: u8,
    pub(super) gs_slab: u8,
    pub(super) s_len: u8,
    pub(super) s_slab: u8,
    pub(super) gc_len: u8,
    pub(super) gc_slab: u8,
    pub(super) c_len: u8,
    pub(super) c_slab: u8,
    pub(super) gt_len: u8,
    pub(super) _pad: u8,
}

/// Compact pre-baked section record used for `cv == 1` frustum-edge columns and multi-slab columns.
/// Bounds are pre-padded by `±0.5` blocks for zero-arithmetic frustum AABB tests.
#[derive(Clone, Copy)]
pub(super) struct BakedSec {
    pub(super) pad_min: [f32; 3],
    pub(super) pad_max: [f32; 3],
    pub(super) tris: u32,
    pub(super) gs_start: u32,
    pub(super) s_start: u32,
    pub(super) gc_start: u32,
    pub(super) c_start: u32,
    pub(super) gt_sec_idx: u32,
    pub(super) gs_slab: u16,
    pub(super) s_slab: u16,
    pub(super) gc_slab: u16,
    pub(super) c_slab: u16,
    pub(super) gs_len: u8,
    pub(super) s_len: u8,
    pub(super) gc_len: u8,
    pub(super) c_len: u8,
}

/// Pre-baked greedy flat-water section draws so sorting & emitting 200+ ocean water sections
/// copies pre-built `DrawIndexedIndirectArgs` with ZERO `compact_secs`/`DIR_RUN_TABLE` lookups.
#[derive(Clone, Copy)]
pub(super) struct BakedGtSec {
    pub(super) cmd_start: u32,
    pub(super) tris: u32,
    pub(super) slab: u16,
    pub(super) cmd_len: u8,
    pub(super) _pad: u8,
}

/// Compact column record in front-to-back BFS order pointing to its reachable sections.
#[derive(Clone, Copy)]
pub(super) struct ReachableCol {
    /// Includes reached open air for later mesh changes that leave visibility unchanged.
    pub(super) reached: u32,
    pub(super) sec_start: u32,
    pub(super) col_idx: u16,
    pub(super) b_idx: u16,
    pub(super) gx: u8,
    pub(super) gz: u8,
    pub(super) sec_count: u8,
    pub(super) _pad: u8,
}

/// Cartesian interval for which a column emits the same draw commands.
/// A collection of columns takes the intersection of camera intervals and
/// the union of vertical bounds for the broad-phase frustum test.
#[derive(Clone, Copy)]
pub(super) struct DrawBounds {
    pub(super) min: [f32; 3],
    pub(super) max: [f32; 3],
    pub(super) y_lo: f32,
    pub(super) y_hi: f32,
}

impl DrawBounds {
    pub(super) const EMPTY: Self = Self {
        min: [f32::NEG_INFINITY; 3],
        max: [f32::INFINITY; 3],
        y_lo: f32::INFINITY,
        y_hi: f32::NEG_INFINITY,
    };

    #[inline]
    pub(super) fn include(&mut self, other: Self) {
        for a in 0..3 {
            self.min[a] = self.min[a].max(other.min[a]);
            self.max[a] = self.max[a].min(other.max[a]);
        }
        self.y_lo = self.y_lo.min(other.y_lo);
        self.y_hi = self.y_hi.max(other.y_hi);
    }

    #[inline]
    fn contains(&self, cam: [f32; 3], previous: [f32; 3], same_traversal: bool) -> bool {
        (0..3).all(|a| {
            (same_traversal && cam[a] == previous[a]) || (cam[a] > self.min[a] && cam[a] < self.max[a])
        })
    }

    /// The caller accumulates directional masks across all material layers.
    /// Empty face buckets cannot change a command range. Use the actual face
    /// test result to avoid reversing the camera margin across a rounding tie.
    #[inline]
    pub(super) fn restrict(
        &mut self,
        sec: &CompactBfsSection,
        selected: u8,
        margin: f32,
        outside_column: bool,
        cam: [f32; 3],
    ) {
        self.y_lo = self.y_lo.min(sec.bounds_min[1]);
        self.y_hi = self.y_hi.max(sec.bounds_max[1]);
        // Bucket order is -Z, -Y, -X, unaligned, +Y, +Z, +X.
        for a in 0..3 {
            let neg = [4, 2, 1][a];
            let pos = [64, 16, 32][a];
            let lo = sec.bounds_min[a];
            let hi = sec.bounds_max[a];
            if sec.used_dirs & neg != 0 {
                if selected & neg != 0 {
                    let end = if margin == 0. { hi } else { hi.next_down() + margin };
                    self.max[a] = self.max[a].min(end);
                } else {
                    self.min[a] = self.min[a].max(hi + margin);
                }
            }
            if sec.used_dirs & pos != 0 {
                if selected & pos != 0 {
                    let start = if margin == 0. { lo } else { lo.next_up() - margin };
                    self.min[a] = self.min[a].max(start);
                } else {
                    self.max[a] = self.max[a].min(lo - margin);
                }
            }
            // Only synthetic or oversized sections can enter the extra Hi-Z
            // proximity guard from outside the 3x3 camera neighborhood.
            if outside_column {
                let (low, high) = (lo - 1.5, hi + 1.5);
                if cam[a] < low {
                    self.max[a] = self.max[a].min(low);
                } else if cam[a] > high {
                    self.min[a] = self.min[a].max(high);
                } else {
                    self.min[a] = self.min[a].max(low);
                    self.max[a] = self.max[a].min(high);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct ColumnValidity {
    pub(super) bounds: DrawBounds,
    pub(super) mask: u32,
    pub(super) near: bool,
}

impl ColumnValidity {
    // Every reachable column has at least one reached geometry section.
    pub(super) const INVALID: Self = Self {
        bounds: DrawBounds::EMPTY,
        mask: 0,
        near: false,
    };
}

pub(super) struct WindowColumn {
    pub(super) index: u16,
    pub(super) gx: u8,
    pub(super) gz: u8,
    pub(super) x: f32,
    pub(super) z: f32,
}

pub(crate) struct VisibilityGrid {
    pub(super) window_map: Vec<(u16, u8, u8)>,
    pub(super) window_anchor: Option<[i32; 3]>,
    pub(super) window_cols: Vec<WindowColumn>,
    pub(super) window_order: Vec<(f32, u32)>,
    pub(super) has_walls: Vec<bool>,
    pub(super) wall_culling: bool,
    pub(super) entity_visibility: super::occlusion::EntityVisibility,
    #[cfg(test)]
    pub(super) test_disable_wall: bool,
    pub(super) grid_version: u64,
    pub(crate) min_section_y: i32,
    pub(crate) section_count: usize,
    pub(super) grid_min_x: i32,
    pub(super) grid_min_z: i32,
    pub(super) grid_w: usize,
    pub(super) grid_d: usize,
    pub(super) chunk_slots: Vec<u32>,
    /// L1-resident per-column bitmask (bit `sy` = `1` iff section `sy` has draw geometry).
    pub(crate) has_geom_mask: Vec<u32>,
    /// L1-resident per-column bitmask (bit `sy` = `1` iff section `sy` has NO geometry AND
    /// `SectionVisibility::NONE` — pre-loaded into `visited_col` so BFS rejects already-visited,
    /// out-of-frustum, and sealed-underground sections in ONE single bit-test!).
    pub(super) dead_sec_mask: Vec<u32>,
    /// L1-resident per-column 2-bit-per-section `VisGraph` classification
    /// (`0` = `ALL`, `1` = `NONE`, `2` = partial -> read `CompactBfsSection::visibility`, up to 32 sections).
    pub(crate) vis_kind: Vec<u64>,
    /// Per-column starting offset into `compact_sections` for non-empty sections.
    pub(super) col_sec_base: Vec<u32>,
    /// Packed draw and visibility records for sections carrying geometry.
    pub(super) compact_sections: Vec<CompactBfsSection>,
    /// Contiguous packed cutout records ONLY for sections that have cutout geometry (44 B each).
    pub(super) compact_cutouts: Vec<CompactCutoutSection>,
    /// Contiguous packed greedy-solid records ONLY for sections with greedy opaque quads.
    pub(super) compact_greedy_solids: Vec<CompactCutoutSection>,
    /// Contiguous packed greedy-cutout records ONLY for sections with greedy cutout quads.
    pub(super) compact_greedy_cutouts: Vec<CompactCutoutSection>,
    /// Contiguous packed greedy-translucent records ONLY for sections with flat still water quads.
    pub(super) compact_greedy_trans: Vec<CompactCutoutSection>,
    /// Per-column compact translucent slice (`idx_count == 0` if none), indexed by `b_idx`.
    pub(super) col_trans: Vec<CompactTransChunk>,
    pub(crate) queue: Vec<BfsNode>,
    /// Front-to-back visible section indices collected by Pass 1 BFS for Pass 2 MDI emission.
    pub(super) visible_secs: Vec<BfsVisibleSec>,
    /// L1-resident per-column 32-bit visited bitset (bit `sy` = section `(gx, sy, gz)` visited).
    pub(crate) visited_col: Vec<u32>,
    /// L1-resident per-column pre-classified frustum+distance state (`0/1/2` in bits 0..2,
    /// bit 2 = `1` iff column is in the 3×3 camera neighborhood).
    pub(super) col_vis_u8: Vec<u8>,
    /// L1-resident 1-bit-per-column seen bitset for chunk & translucent deduplication (`20 u64`s for 1,225 chunks!).
    pub(crate) col_seen_bits: Vec<u64>,
    /// Omnidirectional 360° `VisGraph` reachability cache (rebuilt ONLY on chunk edit or 16-block section cross!).
    pub(super) reach_key: Option<ReachCacheKey>,
    traversal: TraversalGraph,
    pub(super) reach_cols: Vec<ReachableCol>,
    pub(super) sampled_top: u8,
    pub(super) stale_sections: usize,
    pub(super) live_sections: usize,
    pub(super) dirty_columns: Vec<u16>,
    pub(super) reach_sec_indices: Vec<u32>,
    /// Scratch per-column bitmask of reached geometry sections during omnidirectional BFS rebuild.
    pub(super) reach_col_geom_mask: Vec<u32>,
    /// Scratch column discovery order (`(col_idx, b_idx, gx, gz)`) during omnidirectional BFS rebuild.
    pub(super) reach_col_order: Vec<(u16, u16, u8, u8)>,
    /// Per-column draw records, shared by the camera sweep and Hi-Z culling.
    pub(super) baked_key: Option<BakedDrawKey>,
    pub(super) baked_validity: Vec<ColumnValidity>,
    pub(super) baked_dirty: bool,
    pub(super) baked_cam_pos: [f32; 3],
    pub(super) baked_bounds: DrawBounds,
    /// (frustum grid, resident grid) in front-to-back traversal order.
    pub(super) baked_col_vis_idx: Vec<(u16, u16)>,
    pub(super) baked_cols: Vec<BakedCol>,
    /// Retired, disjoint slices of these same arrays, never additional draw data.
    pub(super) baked_spare: Vec<BakedCol>,
    pub(super) baked_secs: Vec<BakedSec>,
    pub(super) baked_gt_secs: Vec<BakedGtSec>,
    pub(super) baked_gt_cmds: Vec<DrawIndexedIndirectArgs>,
    pub(super) baked_gs_cmds: Vec<DrawIndexedIndirectArgs>,
    pub(super) baked_gs_bounds: Vec<hiz::GpuCullBounds>,
    pub(super) baked_s_cmds: Vec<DrawIndexedIndirectArgs>,
    pub(super) baked_s_bounds: Vec<hiz::GpuCullBounds>,
    pub(super) baked_gc_cmds: Vec<DrawIndexedIndirectArgs>,
    pub(super) baked_gc_bounds: Vec<hiz::GpuCullBounds>,
    pub(super) baked_c_cmds: Vec<DrawIndexedIndirectArgs>,
    pub(super) baked_c_bounds: Vec<hiz::GpuCullBounds>,
}

impl Default for VisibilityGrid {
    fn default() -> Self {
        Self {
            window_map: Vec::new(),
            window_anchor: None,
            window_cols: Vec::new(),
            window_order: Vec::new(),
            has_walls: Vec::new(),
            wall_culling: false,
            entity_visibility: Default::default(),
            #[cfg(test)]
            test_disable_wall: false,
            grid_version: u64::MAX,
            min_section_y: 0,
            section_count: 16,
            grid_min_x: 0,
            grid_min_z: 0,
            grid_w: 0,
            grid_d: 0,
            chunk_slots: Vec::new(),
            has_geom_mask: Vec::new(),
            dead_sec_mask: Vec::new(),
            vis_kind: Vec::new(),
            col_sec_base: Vec::new(),
            compact_sections: Vec::new(),
            compact_cutouts: Vec::new(),
            compact_greedy_solids: Vec::new(),
            compact_greedy_cutouts: Vec::new(),
            compact_greedy_trans: Vec::new(),
            col_trans: Vec::new(),
            queue: Vec::with_capacity(4096),
            visible_secs: Vec::with_capacity(2048),
            visited_col: Vec::new(),
            col_vis_u8: Vec::new(),
            col_seen_bits: Vec::new(),
            reach_key: None,
            traversal: TraversalGraph::default(),
            reach_cols: Vec::with_capacity(1024),
            sampled_top: 0,
            stale_sections: 0,
            live_sections: 0,
            dirty_columns: Vec::new(),
            reach_sec_indices: Vec::with_capacity(4096),
            reach_col_geom_mask: Vec::new(),
            reach_col_order: Vec::with_capacity(1024),
            baked_key: None,
            baked_validity: Vec::new(),
            baked_dirty: false,
            baked_cam_pos: [0.0; 3],
            baked_bounds: DrawBounds::EMPTY,
            baked_col_vis_idx: Vec::with_capacity(1024),
            baked_cols: Vec::with_capacity(1024),
            baked_spare: Vec::new(),
            baked_secs: Vec::with_capacity(4096),
            baked_gt_secs: Vec::with_capacity(1024),
            baked_gt_cmds: Vec::with_capacity(1024),
            baked_gs_cmds: Vec::with_capacity(4096),
            baked_gs_bounds: Vec::with_capacity(4096),
            baked_s_cmds: Vec::with_capacity(4096),
            baked_s_bounds: Vec::with_capacity(4096),
            baked_gc_cmds: Vec::with_capacity(1024),
            baked_gc_bounds: Vec::with_capacity(1024),
            baked_c_cmds: Vec::with_capacity(1024),
            baked_c_bounds: Vec::with_capacity(1024),
        }
    }
}

impl VisibilityGrid {
    /// Return the camera-domain intersection of the reusable draws. A patch
    /// appends replacement ranges only for the invalid columns. A cache hit
    /// needs no work at all, including on rotation and FOV changes.
    pub(super) fn plan_draw_update(
        &mut self,
        key: BakedDrawKey,
        cam: [f32; 3],
    ) -> Option<(bool, DrawBounds)> {
        let same = self.baked_key == Some(key);
        if same && !self.baked_dirty && self.baked_bounds.contains(cam, self.baked_cam_pos, true) {
            return None;
        }
        let current = key.reach_key;
        // A new BFS can still refer to the same resident column addresses.
        // Keep only records with matching reached sections and Hi-Z guards.
        if let Some(old) = self.baked_key
            && old.dir_margin_bits == key.dir_margin_bits
            && old.reach_key.chunks_version == current.chunks_version
            && old.reach_key.min_section_y == current.min_section_y
            && old.reach_key.grid_min_x == current.grid_min_x
            && old.reach_key.grid_min_z == current.grid_min_z
            && old.reach_key.grid_w == current.grid_w
            && old.reach_key.grid_d == current.grid_d
            && let Some(bounds) = self.find_dirty_columns(current, cam, same)
        {
            let dx = old.reach_key.cam_cx - current.cam_cx;
            let dz = old.reach_key.cam_cz - current.cam_cz;
            if dx != 0 || dz != 0 {
                self.rebase_draws(dx, dz);
            }
            return Some((true, bounds));
        }

        let count = self.grid_w * self.grid_d;
        self.baked_validity.clear();
        self.baked_validity.resize(count, ColumnValidity::INVALID);
        self.baked_cols.resize(count, BakedCol::default());
        self.baked_spare.clear();
        self.baked_secs.clear();
        self.baked_gt_secs.clear();
        self.baked_gt_cmds.clear();
        self.baked_gs_cmds.clear();
        self.baked_gs_bounds.clear();
        self.baked_s_cmds.clear();
        self.baked_s_bounds.clear();
        self.baked_gc_cmds.clear();
        self.baked_gc_bounds.clear();
        self.baked_c_cmds.clear();
        self.baked_c_bounds.clear();
        Some((false, DrawBounds::EMPTY))
    }

    pub(super) fn section_limit(&self) -> usize {
        self.live_sections + self.live_sections / 4
    }

    fn find_dirty_columns(&mut self, key: ReachCacheKey, cam: [f32; 3], same: bool) -> Option<DrawBounds> {
        // Check the budget before extending any of the command arrays. Large
        // changes compact the cache instead of leaving unused ranges behind.
        let mut budget = self.section_limit().checked_sub(self.baked_secs.len())?;
        let mut bounds = DrawBounds::EMPTY;
        self.dirty_columns.clear();
        for (i, col) in self.reach_cols.iter().enumerate() {
            let bi = col.b_idx as usize;
            let valid = &self.baked_validity[bi];
            let near = (key.grid_min_x + col.gx as i32 - key.cam_cx).abs() <= 1
                && (key.grid_min_z + col.gz as i32 - key.cam_cz).abs() <= 1;
            if valid.mask == (col.reached & self.has_geom_mask[bi])
                && valid.near == near
                && valid.bounds.contains(cam, self.baked_cam_pos, same)
            {
                bounds.include(valid.bounds);
            } else {
                budget = budget.checked_sub(col.sec_count as usize)?;
                // A traversal contains at most 128*128 columns.
                self.dirty_columns.push(i as u16);
            }
        }
        Some(bounds)
    }

    fn rebase_draws(&mut self, dx: i32, dz: i32) {
        // pack_terrain_instance stores two biased 11-bit chunk offsets.
        // With the same <=128x128 grid, old and new values are both within
        // 1024 +/- 127, so one addition cannot carry into adjacent fields.
        let delta = dx + dz * 2048;
        for cmds in [
            &mut self.baked_gs_cmds,
            &mut self.baked_gc_cmds,
            &mut self.baked_s_cmds,
            &mut self.baked_c_cmds,
            &mut self.baked_gt_cmds,
        ] {
            for cmd in cmds {
                cmd.first_instance = cmd.first_instance.wrapping_add_signed(delta);
            }
        }
    }
}

type DrawLayer<'a> = (
    &'a mut Vec<DrawIndexedIndirectArgs>,
    &'a mut Vec<hiz::GpuCullBounds>,
);

/// Redirect a just-baked column into an old range of exactly the same shape.
/// All layers retain their original ordering within the column, including
/// Hi-Z bounds and the secondary array of sorted water commands.
#[allow(clippy::too_many_arguments)]
#[inline]
pub(super) fn recycle_column(
    col: &mut BakedCol,
    old: BakedCol,
    spare: &mut Vec<BakedCol>,
    secs: &mut Vec<BakedSec>,
    gts: &mut Vec<BakedGtSec>,
    gt: &mut Vec<DrawIndexedIndirectArgs>,
    gs: DrawLayer<'_>,
    s: DrawLayer<'_>,
    gc: DrawLayer<'_>,
    c: DrawLayer<'_>,
) {
    if col.flags & BAKED_COL_MULTI_SLAB != 0 || old.flags & BAKED_COL_MULTI_SLAB != 0 {
        return;
    }
    // Each material has one contiguous range for the column. Water also
    // indexes a second range of commands through BakedGtSec. Multi-slab
    // descriptors can have truncated u8 totals, so leave those on the full path.
    let shapes_match = |a: &BakedCol| {
        [a.sec_count, a.gs_len, a.s_len, a.gc_len, a.c_len, a.gt_len]
            == [
                col.sec_count,
                col.gs_len,
                col.s_len,
                col.gc_len,
                col.c_len,
                col.gt_len,
            ]
            && (a.gt_len == 0 || {
                let first = gts[a.gt_start as usize].cmd_start;
                let last = &gts[(a.gt_start + a.gt_len as u32 - 1) as usize];
                last.cmd_start + last.cmd_len as u32 - first
                    == gt.len() as u32 - gts[col.gt_start as usize].cmd_start
            })
    };
    let slot = if shapes_match(&old) {
        old
    } else if let Some(i) = spare.iter().rposition(shapes_match) {
        std::mem::replace(&mut spare[i], old)
    } else {
        // Limit search cost and storage even when every material mix differs.
        // Overwriting the descriptor below retires the old slice permanently.
        if spare.len() < 64 {
            spare.push(old);
        }
        return;
    };
    // All appended rows lie after every live or retired range. These moves
    // replace exactly the old lengths and leave all other offsets unchanged.
    #[inline]
    fn move_tail<T: Copy>(rows: &mut Vec<T>, start: u32, dest: u32) {
        debug_assert!(dest <= start);
        debug_assert!(rows.len() - start as usize <= (start - dest) as usize);
        rows.copy_within(start as usize.., dest as usize);
        rows.truncate(start as usize);
    }
    // Shift section-local offsets to refer to the recycled material ranges.
    for bs in &mut secs[col.sec_start as usize..] {
        bs.gs_start -= col.gs_start - slot.gs_start;
        bs.s_start -= col.s_start - slot.s_start;
        bs.gc_start -= col.gc_start - slot.gc_start;
        bs.c_start -= col.c_start - slot.c_start;
        if bs.gt_sec_idx != u32::MAX {
            bs.gt_sec_idx -= col.gt_start - slot.gt_start;
        }
    }
    if col.gt_len != 0 {
        let start = gts[col.gt_start as usize].cmd_start;
        let dest = gts[slot.gt_start as usize].cmd_start;
        for water in &mut gts[col.gt_start as usize..] {
            water.cmd_start -= start - dest;
        }
        move_tail(gt, start, dest);
        move_tail(gts, col.gt_start, slot.gt_start);
    }
    macro_rules! copy_layer {
        ($layer:ident, $start:ident, $len:ident) => {
            if col.$len != 0 {
                move_tail($layer.0, col.$start, slot.$start);
                move_tail($layer.1, col.$start, slot.$start);
            }
            col.$start = slot.$start;
        };
    }
    copy_layer!(gs, gs_start, gs_len);
    copy_layer!(s, s_start, s_len);
    copy_layer!(gc, gc_start, gc_len);
    copy_layer!(c, c_start, c_len);
    move_tail(secs, col.sec_start, slot.sec_start);
    col.sec_start = slot.sec_start;
    col.gt_start = slot.gt_start;
}

#[test]
fn recycled_column_preserves_water_addresses_and_neighbor_bounds() {
    // All three columns have one terrain section. The middle column needs
    // fewer water commands, so it cannot hold the new tail. Only the retired
    // first column can. No host-side renderer or assets are required.
    let col = |i| BakedCol {
        sec_start: i,
        sec_count: 1,
        gs_start: i,
        gs_len: 1,
        gt_start: i,
        gt_len: 1,
        ..BakedCol::default()
    };
    let section = |i| BakedSec {
        pad_min: [i as f32; 3],
        pad_max: [0.; 3],
        tris: 2,
        gs_start: i,
        s_start: 0,
        gc_start: 0,
        c_start: 0,
        gt_sec_idx: i,
        gs_slab: 0,
        s_slab: 0,
        gc_slab: 0,
        c_slab: 0,
        gs_len: 1,
        s_len: 0,
        gc_len: 0,
        c_len: 0,
    };
    let water = |start, len| BakedGtSec {
        cmd_start: start,
        cmd_len: len,
        tris: 2,
        slab: 0,
        _pad: 0,
    };
    let cmd = |i| DrawIndexedIndirectArgs {
        first_index: i,
        index_count: 6,
        instance_count: 1,
        base_vertex: 0,
        first_instance: 0,
    };
    let bounds = |i| hiz::GpuCullBounds {
        bmin: [i as f32; 3],
        bmax: [0.; 3],
        always_visible: 0,
        _pad: 0,
    };
    let mut sections = vec![section(0), section(1), section(2)];
    let mut groups = vec![water(0, 2), water(2, 1), water(3, 2)];
    let mut commands = vec![cmd(10), cmd(11), cmd(20), cmd(30), cmd(31)];
    let mut solid = vec![cmd(1), cmd(2), cmd(3)];
    let mut hiz = vec![bounds(1), bounds(2), bounds(3)];
    let mut spare = vec![col(0)];
    let mut tail = col(2);
    recycle_column(
        &mut tail,
        col(1),
        &mut spare,
        &mut sections,
        &mut groups,
        &mut commands,
        (&mut solid, &mut hiz),
        (&mut vec![], &mut vec![]),
        (&mut vec![], &mut vec![]),
        (&mut vec![], &mut vec![]),
    );
    assert_eq!((tail.sec_start, tail.gs_start, tail.gt_start), (0, 0, 0));
    assert_eq!(spare[0].sec_start, 1);
    assert_eq!(
        (
            sections.len(),
            groups.len(),
            commands.len(),
            solid.len(),
            hiz.len()
        ),
        (2, 2, 3, 2, 2)
    );
    assert_eq!(
        (
            sections[0].gs_start,
            sections[0].gt_sec_idx,
            groups[0].cmd_start
        ),
        (0, 0, 0)
    );
    assert_eq!(
        (
            sections[1].gs_start,
            sections[1].gt_sec_idx,
            groups[1].cmd_start
        ),
        (1, 1, 2)
    );
    assert_eq!(
        commands.iter().map(|a| a.first_index).collect::<Vec<_>>(),
        [30, 31, 20]
    );
    assert_eq!((solid[0].first_index, solid[1].first_index), (3, 2));
    assert_eq!((hiz[0].bmin, hiz[1].bmin), ([3.; 3], [2.; 3]));
}

/// A traversal layout is independent of the starting column. Reuse it for any
/// direction of travel until the resident data or the vertical bounds change.
#[derive(Clone, Copy, PartialEq, Eq)]
struct TraversalLayout {
    version: u64,
    width: u16,
    depth: u16,
    floor: u8,
    ceiling: u8,
    min_section_y: i32,
}

/// Each cell stores the six exits for each possible entry face, already
/// intersected with world bounds. The frontier still visits sections in the
/// original down, up, north, south, west, east order. Only the topology is
/// cached. A camera entering a new section always gets its own fresh walk.
#[derive(Default)]
struct TraversalGraph {
    layout: Option<TraversalLayout>,
    unsupported: bool,
    cells: Vec<u64>,
    frontier: Vec<u32>,
}

impl VisibilityGrid {
    /// Caller has seeded visited_col, including sealed empty sections, and
    /// cleared the reachability output. Only use the direct column addressing
    /// when the resident and traversal rectangles are identical.
    pub(super) fn walk_resident_grid(&mut self, key: ReachCacheKey, seed: usize) -> bool {
        const MAX_CELLS: usize = 128 * 1024;
        const COLUMN_BITS: u32 = 14; // 128 * 128 columns
        const ENTRY: u32 = COLUMN_BITS + 5; // up to 32 vertical sections
        const BLOCKED: u32 = ENTRY + 6;
        const GEOMETRY: u64 = 1 << 36;
        const SEED_SHIFT: u32 = 37;
        const X_SHIFT: u32 = SEED_SHIFT + 6;
        const Z_SHIFT: u32 = X_SHIFT + 8;

        let w = usize::from(key.grid_w);
        let h = usize::from(key.grid_d);
        let n = w * h;
        let floor = usize::from(key.floor_sy);
        let top = usize::from(key.sky_ceiling_sy);
        let cells = n * (top + 1);
        if cells > MAX_CELLS || w > 128 || h > 128 || top >= 32 {
            return false;
        }
        let layout = TraversalLayout {
            version: key.chunks_version,
            width: key.grid_w,
            depth: key.grid_d,
            floor: key.floor_sy,
            ceiling: key.sky_ceiling_sy,
            min_section_y: key.min_section_y,
        };
        let graph = &mut self.traversal;
        if graph.layout != Some(layout) {
            // A grid under construction may change on every frame. Wait for
            // another walk on this layout before paying for the graph.
            graph.layout = Some(layout);
            graph.cells.clear();
            graph.unsupported = false;
            return false;
        }
        if graph.unsupported {
            return false;
        }
        if graph.cells.is_empty() {
            graph.cells.reserve_exact(cells);
            graph.cells.resize(cells, 0);
            for c in 0..n {
                let x = c % w;
                let z = c / w;
                let horizontal = (u64::from(z > 0) << 2)
                    | (u64::from(z + 1 < h) << 3)
                    | (u64::from(x > 0) << 4)
                    | (u64::from(x + 1 < w) << 5);
                let mut next = self.col_sec_base[c] as usize;
                let geom = self.has_geom_mask[c];
                for y in 0..=top {
                    let has_geometry = geom & (1 << y) != 0;
                    let kind = (self.vis_kind[c] >> (2 * y)) & 3;
                    let edges = match kind {
                        0 => (1u64 << 36) - 1,
                        1 => 0,
                        _ if has_geometry => self.compact_sections[next].visibility,
                        // A partial section with no draw geometry stores its
                        // visibility only on the source mesh. Use the full walk.
                        _ => {
                            graph.unsupported = true;
                            return false;
                        }
                    };
                    let exits = horizontal | u64::from(y > floor) | (u64::from(y < top) << 1);
                    // Broadcast the boundary mask to all six 6-bit face rows.
                    // A seed has no entry face and ignores internal visibility.
                    graph.cells[c + y * n] = (edges & (exits * 0x4104_1041))
                        | (u64::from(has_geometry) * GEOMETRY)
                        | (exits << SEED_SHIFT)
                        | ((x as u64) << X_SHIFT)
                        | ((z as u64) << Z_SHIFT);
                    next += usize::from(has_geometry);
                }
            }
        }

        let queue = &mut graph.frontier;
        queue.clear();
        queue.reserve_exact(n * (top - floor + 1));
        queue.push(seed as u32 | ((key.cam_sy as u32) << COLUMN_BITS) | (SEED_SHIFT << ENTRY));
        let visited = &mut self.visited_col[..n];
        let mask = &mut self.reach_col_geom_mask[..n];
        let mut head = 0;
        while head < queue.len() {
            let node = queue[head];
            head += 1;
            let col = (node & ((1 << COLUMN_BITS) - 1)) as usize;
            let y = (node >> COLUMN_BITS) & 31;
            let bit = 1u32 << y;
            let record = graph.cells[col + n * y as usize];
            if record & GEOMETRY != 0 {
                if mask[col] == 0 {
                    self.reach_col_order.push((
                        col as u16,
                        col as u16,
                        (record >> X_SHIFT) as u8,
                        (record >> Z_SHIFT) as u8,
                    ));
                }
                mask[col] |= bit;
            }
            let blocked = node >> BLOCKED;
            let out = ((record >> ((node >> ENTRY) & 63)) as u32) & !blocked & 63;
            let cell = node & ((1 << ENTRY) - 1);
            macro_rules! visit {
                ($face:expr, $column:expr, $address:expr, $bit:expr, $opposite:expr) => {
                    if out & (1 << $face) != 0 {
                        let seen = &mut visited[$column];
                        let candidate = $bit;
                        if *seen & candidate == 0 {
                            *seen |= candidate;
                            queue.push(
                                ($address)
                                    | ((6 * $opposite) << ENTRY)
                                    | ((blocked | (1 << $opposite)) << BLOCKED),
                            );
                        }
                    }
                };
            }
            visit!(0, col, cell - (1 << COLUMN_BITS), bit >> 1, 1);
            visit!(1, col, cell + (1 << COLUMN_BITS), bit << 1, 0);
            visit!(2, col - w, cell - w as u32, bit, 3);
            visit!(3, col + w, cell + w as u32, bit, 2);
            visit!(4, col - 1, cell - 1, bit, 5);
            visit!(5, col + 1, cell + 1, bit, 4);
        }
        true
    }
}
#[test]
fn traversal_graph_preserves_order_and_rejects_stale_edges() {
    let mut grid = VisibilityGrid::default();
    grid.vis_kind = vec![0; 4];
    grid.has_geom_mask = vec![3; 4];
    grid.col_sec_base = vec![0; 4];
    let mut key = ReachCacheKey {
        chunks_version: 1,
        cam_cx: 0,
        cam_cz: 0,
        cam_sy: 1,
        min_section_y: 0,
        grid_min_x: 0,
        grid_min_z: 0,
        grid_w: 2,
        grid_d: 2,
        floor_sy: 0,
        sky_ceiling_sy: 1,
    };
    let walk = |g: &mut VisibilityGrid, key: ReachCacheKey| {
        let seed = (key.cam_cx + 2 * key.cam_cz) as usize;
        g.visited_col = vec![0; 4];
        g.visited_col[seed] = 1 << key.cam_sy;
        g.reach_col_geom_mask = vec![0; 4];
        g.reach_col_order.clear();
        g.walk_resident_grid(key, seed)
    };
    assert!(!walk(&mut grid, key));
    assert!(walk(&mut grid, key));
    assert_eq!(grid.reach_col_geom_mask, [3, 3, 3, 3]);
    assert_eq!(
        grid.reach_col_order,
        [(0, 0, 0, 0), (2, 2, 0, 1), (1, 1, 1, 0), (3, 3, 1, 1)]
    );
    key.cam_cx = 1;
    key.cam_cz = 1;
    key.cam_sy = 0;
    assert!(walk(&mut grid, key));
    assert_eq!(
        grid.reach_col_order,
        [(3, 3, 1, 1), (1, 1, 1, 0), (2, 2, 0, 1), (0, 0, 0, 0)]
    );
    key.chunks_version += 1;
    grid.vis_kind.fill(0b0101);
    assert!(!walk(&mut grid, key));
    assert!(walk(&mut grid, key));
    assert_eq!(grid.reach_col_geom_mask, [0, 1, 1, 3]);
    key.chunks_version += 1;
    grid.vis_kind[0] = 2;
    grid.has_geom_mask[0] = 0;
    assert!(!walk(&mut grid, key));
    assert!(!walk(&mut grid, key));
}
