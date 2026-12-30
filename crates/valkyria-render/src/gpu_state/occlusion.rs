//! Conservative rejection behind an actual, already-submitted opaque wall.
//! A blocker is a single quad or two coplanar quads sharing an entire edge
//! in one draw. Filter terrain and fully covered dynamic opaque model boxes.
//! Retained meshes, labels, glint, translucency and shadow draws stay separate.
use super::GpuState;
use crate::gpu_buffers::{DrawIndexedIndirectArgs, chunk_coord_f32, pack_terrain_instance};
use crate::hiz::GpuCullBounds;
use crate::mesher::ChunkMeshData;
use glam::{Mat4, Vec3, Vec4};
use valkyria_models::GpuEntityBoxInstance;

// An opaque vertical rectangle, stored as a direct reference to the source
// quad. Position bits 0..15 are the cell and face from GpuQuadAtom.
// Bits 16..24 carry the section index.
#[derive(Clone, Copy, Default)]
pub(crate) struct Wall {
    q: u32,
    pos: u32,
    width: u8,
    height: u8,
    /// Difference between the two source indices, zero for a single quad.
    span: u16,
}

const MAX_WALLS: usize = 8;
// Includes up to 0.18 blocks of cached motion plus 0.20 of camera FX.
const EYE: f32 = 0.5;
const MARGIN: f32 = 0.25;

pub(super) fn walls(mesh: &ChunkMeshData) -> Box<[Wall]> {
    if mesh.greedy_opaque_quads.is_empty() {
        return Box::default();
    }
    let mut list = [Wall::default(); MAX_WALLS];
    let mut n = 0;
    for (sy, s) in mesh.sections.iter().enumerate() {
        // Vertical buckets only (-Z, -X, +Z/+X). An opaque face from
        // another pipeline could have a different displacement or cutout.
        let edges = &s.greedy_opaque_dir_bounds;
        for (start, end) in [(edges[0], edges[1]), (edges[2], edges[3]), (edges[5], edges[7])] {
            let Some(quads) = mesh.greedy_opaque_quads.get(start as usize..end as usize) else {
                continue;
            };
            for (i, &q) in quads.iter().enumerate() {
                if q.width() < 2
                    || q.height() < 2
                    || q.width() * q.height() < 12
                    || !(2..=5).contains(&q.face())
                {
                    continue;
                }
                let at = if n < MAX_WALLS {
                    n += 1;
                    n - 1
                } else {
                    let j = (0..MAX_WALLS)
                        .min_by_key(|&j| list[j].width as u32 * list[j].height as u32)
                        .unwrap();
                    if q.width() * q.height() <= list[j].width as u32 * list[j].height as u32 {
                        continue;
                    }
                    j
                };
                list[at] = Wall {
                    q: start + i as u32,
                    pos: q.w0 & 0x7fff | ((sy as u32) << 16),
                    width: q.width() as u8,
                    height: q.height() as u8,
                    span: 0,
                };
            }
        }
    }
    for wall in &mut list[..n] {
        wall.join_full_edge(mesh);
    }
    list[..n].into()
}

impl Wall {
    /// AO often splits off the bottom row of a large wall as a separate
    /// smooth quad. Only join *one* vertical neighbor with exactly equal
    /// horizontal endpoints, plane and normal. No holes or T-junctions.
    fn join_full_edge(&mut self, mesh: &ChunkMeshData) {
        let sy = (self.pos >> 16) as usize;
        let sec = &mesh.sections[sy];
        let q = self.q;
        let y = (self.pos >> 4) & 15;
        let height = u32::from(self.height);
        // Keep upload work bounded even for geometry-heavy sections.
        let lo = sec.greedy_opaque_start.max(q.saturating_sub(16));
        let hi = sec.greedy_opaque_end.min(q + 17);
        let Some(neighbors) = mesh.greedy_opaque_quads.get(lo as usize..hi as usize) else {
            return;
        };
        let mut extension = 0;
        for (i, face) in neighbors.iter().enumerate() {
            // Bits 0..4, 8..12 and 12..15 encode X, Z and face.
            if (self.pos ^ face.w0) & 0x7f0f != 0 || face.width() != u32::from(self.width) {
                continue;
            }
            if face.height() > extension && (face.ly() + face.height() == y || y + height == face.ly()) {
                let other = lo + i as u32;
                extension = face.height();
                self.q = q.min(other);
                self.span = q.abs_diff(other) as u16;
                self.height = (height + extension) as u8;
                self.pos = (self.pos & !0xf0) | (y.min(face.ly()) << 4);
            }
        }
    }
}

// Four edge planes define the intersection of shadow volumes from every eye
// within half a block of the reference pose, including view bob and the
// conservative visibility cache's sub-block movement. Shrink the blocker
// before projecting to stay clear of clip-space and rasterization rounding.
#[derive(Debug)]
struct Occluder {
    x_plane: bool,
    sign: f32,
    plane: f32,
    edges: Vec4,
    pos: Vec4,
    neg: Vec4,
}

impl Occluder {
    fn new(x_plane: bool, sign: f32, plane: f32, d: f32, edges: Vec4, cam: Vec3) -> Self {
        let u = if x_plane { cam.z } else { cam.x };
        let eye = Vec4::new(u, cam.y, -u, -cam.y);
        let edges = edges + Vec4::splat(MARGIN);
        let slopes = edges - eye + Vec4::splat(EYE);
        Self {
            x_plane,
            sign,
            plane,
            edges,
            pos: slopes.max(Vec4::ZERO) / (d - EYE),
            neg: slopes.min(Vec4::ZERO) / (d + EYE),
        }
    }

    #[inline]
    fn rejects(&self, b: &GpuCullBounds) -> bool {
        if b.always_visible != 0 {
            return false;
        }
        let (a, t) = if self.x_plane { (0, 2) } else { (2, 0) };
        let d0 = (b.bmin[a] - self.plane) * self.sign;
        let d1 = (b.bmax[a] - self.plane) * self.sign;
        let near = d0.min(d1);
        if near < 1.0 {
            return false;
        }
        // A target distance t behind the wall must clear each lower
        // edge e by t * (e - eye) / distance_to_wall. The same test with
        // negated coordinates covers each upper edge. Positive slopes are
        // most restrictive at the far corner, negative ones at the near.
        let required = self.edges + self.pos * d0.max(d1) + self.neg * near;
        Vec4::new(b.bmin[t], b.bmin[1], -b.bmax[t], -b.bmax[1])
            .cmpgt(required)
            .all()
    }

    fn remove_occluded(
        &self,
        cmds: &mut Vec<DrawIndexedIndirectArgs>,
        bounds: &mut Vec<GpuCullBounds>,
    ) -> u64 {
        debug_assert_eq!(cmds.len(), bounds.len());
        let mut removed = 0;
        let mut keep = 0;
        for i in 0..cmds.len() {
            if self.rejects(&bounds[i]) {
                removed += u64::from(cmds[i].index_count);
                continue;
            }
            if keep != i {
                cmds[keep] = cmds[i];
                bounds[keep] = bounds[i];
            }
            keep += 1;
        }
        cmds.truncate(keep);
        bounds.truncate(keep);
        removed / 3
    }
}

/// The terrain visibility key already bounds camera movement and accounts
/// for scene revisions. Reuse its wall, never a previous entity decision.
#[derive(Default)]
pub(super) struct EntityVisibility {
    wall: Option<Occluder>,
    visible: Vec<GpuEntityBoxInstance>,
    filtered: bool,
    #[cfg(test)]
    disabled: bool,
}

impl EntityVisibility {
    pub(super) fn clear_wall(&mut self) {
        self.wall = None;
    }

    pub(super) fn prepare(&mut self, boxes: &[GpuEntityBoxInstance]) {
        self.filtered = false;
        #[cfg(test)]
        if self.disabled { return; }
        let Some(wall) = &self.wall else { return };
        // A player normally occupies twelve consecutive box instances.
        // Groups can straddle models: rejecting their union is still safe.
        // Copy only surviving runs and leave the input untouched if all pass.
        let mut start = 0;
        for (i, group) in boxes.chunks(12).enumerate() {
            if wall.covers_group(group) {
                if start == 0 { self.visible.clear(); }
                let index = i * 12;
                self.visible.extend_from_slice(&boxes[start..index]);
                start = index + group.len();
            }
        }
        if start > 0 {
            self.filtered = true;
            self.visible.extend_from_slice(&boxes[start..]);
        }
    }

    pub(super) fn boxes<'a>(&'a self, original: &'a [GpuEntityBoxInstance]) -> &'a [GpuEntityBoxInstance] {
        if self.filtered { &self.visible } else { original }
    }
}

impl Occluder {
    #[inline]
    fn covers_group(&self, boxes: &[GpuEntityBoxInstance]) -> bool {
        // The translation component is itself one corner of the unit cube.
        // Avoid scanning an entire group when that corner is in front.
        let corner = if self.x_plane { boxes[0].row0[3] } else { boxes[0].row2[3] };
        if (corner - self.plane) * self.sign < 1.0 {
            return false;
        }
        // entity_box.wgsl maps [0,1]^3 by these affine rows. Componentwise
        // min/max across the group encloses every rotated and mirrored box.
        let mut lo = [Vec4::splat(f32::INFINITY);3];
        let mut hi = [Vec4::splat(f32::NEG_INFINITY);3];
        let mut sum = Vec4::ZERO;
        for b in boxes {
            for (i, row) in [b.row0, b.row1, b.row2].into_iter().enumerate() {
                let v = Vec4::from_array(row);
                lo[i] = lo[i].min(v);
                hi[i] = hi[i].max(v);
                sum += v;
            }
        }
        if !sum.is_finite() { return false; }
        let min = |v: Vec4| v.w + v.truncate().min(Vec3::ZERO).element_sum() - 0.03125;
        let max = |v: Vec4| v.w + v.truncate().max(Vec3::ZERO).element_sum() + 0.03125;
        let [x0, y0, z0] = lo.map(min);
        let [x1, y1, z1] = hi.map(max);
        // Keep malformed/extreme models and bound floating point error.
        if !(x0 > -32768. && x1 < 32768. && y0 > -32768. && y1 < 32768.
            && z0 > -32768. && z1 < 32768.)
        {
            return false;
        }
        self.rejects(&GpuCullBounds {
            bmin: [x0, y0, z0], bmax: [x1, y1, z1], always_visible: 0, _pad: 0,
        })
    }
}

pub(super) fn compatible(cam: Vec3, aspect: f32, fov: f32, fx: Option<Mat4>) -> bool {
    if !(cam.is_finite()
        && cam.abs().max_element() < 16384.
        && (0.5..=3.0).contains(&aspect)
        && (15.0..=115.0).contains(&fov))
    {
        return false;
    }
    if let Some(m) = fx
        && m != Mat4::IDENTITY
    {
        if !m.is_finite()
            || m.row(3) != Vec4::W
            || m.determinant() < 0.85
            || m.x_axis.length_squared() > 1.1
            || m.y_axis.length_squared() > 1.1
            || m.z_axis.length_squared() > 1.1
        {
            return false;
        }
        let inv = m.inverse();
        if !(inv.w_axis.truncate().length_squared() <= 0.04
            && inv.x_axis.length_squared() <= 1.1
            && inv.y_axis.length_squared() <= 1.1
            && inv.z_axis.length_squared() <= 1.1)
        {
            return false;
        }
    }
    true
}

impl GpuState {
    fn select_wall(
        &self,
        cam: Vec3,
        fwd: Vec3,
        restored_near: impl Fn(&GpuCullBounds) -> bool,
    ) -> Option<Occluder> {
        let grid = &self.visibility_grid;
        let cx = chunk_coord_f32(cam.x);
        let cz = chunk_coord_f32(cam.z);
        let mut best = None;
        let mut top = 0.16;
        for dz in -1..=1 {
            let gz = (cz + dz - grid.grid_min_z) as usize;
            if gz >= grid.grid_d {
                continue;
            }
            for dx in -1..=1 {
                let gx = (cx + dx - grid.grid_min_x) as usize;
                if gx >= grid.grid_w {
                    continue;
                }
                let idx = gz * grid.grid_w + gx;
                if !grid.has_walls[idx] {
                    continue;
                }
                let slot = grid.chunk_slots[idx] as usize;
                let Some(ch) = self.chunk_slots.get(slot).and_then(|c| c.as_ref()) else {
                    continue;
                };
                let Some(g) = ch.greedy_opaque else {
                    continue;
                };
                let cmds = &self.slab_greedy_solid_cmds[usize::from(g.slab)];
                let bounds = &self.slab_greedy_solid_bounds[usize::from(g.slab)];
                for wall in &ch.walls {
                    let face = (wall.pos >> 12) & 7;
                    let x_plane = face >= 4;
                    let x = ((cx + dx) * 16) as f32 + (wall.pos & 15) as f32;
                    let z = ((cz + dz) * 16) as f32 + ((wall.pos >> 8) & 15) as f32;
                    let y = (((wall.pos >> 16) as i32 + self.world_min_section_y) * 16) as f32
                        + ((wall.pos >> 4) & 15) as f32;
                    let plane = (if x_plane { x } else { z }) + (face & 1) as f32;
                    let sign = if face & 1 == 0 { 1. } else { -1. };
                    let d = sign * (plane - if x_plane { cam.x } else { cam.z });
                    // Even at maximum allowed FOV and bob, a face this far
                    // from the eye cannot be lost to the near plane.
                    if !(1.5..=20.).contains(&d) {
                        continue;
                    }
                    let (u, w, h) = (
                        if x_plane { z } else { x },
                        f32::from(wall.width),
                        f32::from(wall.height),
                    );
                    let mid = if x_plane {
                        Vec3::new(plane, y + h * 0.5, u + w * 0.5)
                    } else {
                        Vec3::new(u + w * 0.5, y + h * 0.5, plane)
                    };
                    let offset = mid - cam;
                    let r2 = offset.length_squared();
                    // Approximate solid angle weighted toward screen center.
                    // This only ranks candidates, it never discards geometry.
                    let score = w * h * d * offset.dot(fwd) / (r2 * r2);
                    if score <= top {
                        continue;
                    }
                    let q = g.quad_offset + wall.q;
                    let inst = pack_terrain_instance(cx + dx, cz + dz, cx, cz, (wall.pos >> 16) as u8);
                    // Require the real draw in this frame, including the
                    // near-neighbor exemption from Hi-Z.
                    let present = cmds.iter().zip(bounds).take(256).any(|(c, b)| {
                        if c.first_index != 0
                            || c.first_instance != inst
                            || c.instance_count != 1
                            || b.always_visible == 0
                        {
                            return false;
                        }
                        // A distant-UV section initially names its appended
                        // representation. Reproduce the exact near conversion
                        // on a copy before trusting either source quad.
                        let mut draw = *c;
                        let sy = (wall.pos >> 16) as usize;
                        if let Some(ranges) = &ch.near_greedy
                            && let Some((_, near)) = ranges.iter().find(|r| r.0 == sy)
                        {
                            if !restored_near(b) {
                                return false;
                            }
                            crate::mesher::distant_uv::restore_near(
                                &mut draw,
                                g.quad_offset,
                                &ch.sections[sy].greedy_opaque_dir_bounds,
                                near,
                            );
                        }
                        q.wrapping_sub(draw.base_vertex as u32 / 4)
                            < (draw.index_count / 6).saturating_sub(u32::from(wall.span))
                    });
                    if !present {
                        continue;
                    }
                    top = score;
                    best = Some(Occluder::new(
                        x_plane,
                        sign,
                        plane,
                        d,
                        Vec4::new(u, y, -u - w, -y - h),
                        cam,
                    ));
                }
            }
        }
        best
    }

    pub(super) fn cull_behind_wall(
        &mut self,
        cam: Vec3,
        fwd: Vec3,
        restored_near: impl Fn(&GpuCullBounds) -> bool,
    ) -> u64 {
        let Some(blocker) = self.select_wall(cam, fwd, restored_near) else {
            return 0;
        };
        let mut saved = 0;
        for (cmds, bounds) in self
            .slab_greedy_solid_cmds
            .iter_mut()
            .zip(&mut self.slab_greedy_solid_bounds)
            .chain(
                self.slab_greedy_cutout_cmds
                    .iter_mut()
                    .zip(&mut self.slab_greedy_cutout_bounds),
            )
        {
            saved += blocker.remove_occluded(cmds, bounds);
        }
        self.visibility_grid.entity_visibility.wall = Some(blocker);
        saved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wall_extension_only_uses_exact_adjacent_edges() {
        use crate::mesher::GpuQuadAtom;
        let make = |x, y, z, face, w, h| {
            GpuQuadAtom::pack_uniform(x, y, z, face, 0, false, 1, w, h, [255; 3], 0, [240, 240])
        };
        let body = make(1, 3, 13, 2, 14, 13);
        for (strip, expected) in [
            (make(1, 2, 13, 2, 14, 1), true),
            (make(1, 2, 13, 2, 13, 1), false),
            (make(2, 2, 13, 2, 14, 1), false),
            (make(1, 2, 14, 2, 14, 1), false),
            (make(1, 1, 13, 2, 14, 1), false),
            (make(1, 2, 13, 3, 14, 1), false),
        ] {
            let mut mesh = ChunkMeshData::default();
            mesh.greedy_opaque_quads.extend([strip, body]);
            mesh.sections[4].greedy_opaque_end = 2;
            mesh.sections[4].greedy_opaque_dir_bounds = [0, 2, 2, 2, 2, 2, 2, 2];
            let rectangles = walls(&mesh);
            assert_eq!(rectangles.len(), 1);
            let wall = rectangles[0];
            assert_eq!(wall.span, u16::from(expected));
            assert_eq!(wall.height, if expected { 14 } else { 13 });
            assert_eq!((wall.pos >> 4) & 15, if expected { 2 } else { 3 });
        }
    }

    #[test]
    fn occlusion_requires_full_coverage_for_entire_camera_envelope() {
        let edges = Vec4::new(1.0, 66.0, -15.0, -77.0);
        let mut accepted = 0;
        for plane_x in [false, true] {
            for sign in [1.0, -1.] {
                for d in [1.5, 2.1, 4.0, 7.5, 20.] {
                    for eye_height in [65., 67., 70., 78.] {
                        let eye = Vec3::new(8., eye_height, 8.);
                        let plane = 8. + d * sign;
                        let blocker = Occluder::new(plane_x, sign, plane, d, edges, eye);
                        let (a, t) = if plane_x { (0, 2) } else { (2, 0) };
                        for depth in [-1., 0., 0.9, 1., 2., 8., 38., 94., 300.] {
                            for x in [-120., -32., 0., 8., 44., 110.] {
                                for y in [10., 30., 61., 68., 75., 91., 152.] {
                                    let mut min = [0., y, 0.];
                                    min[a] = plane + depth * sign - if sign < 0. { 16. } else { 0. };
                                    min[t] = x;
                                    let max = min.map(|v| v + 16.);
                                    let bounds = GpuCullBounds {
                                        bmin: min,
                                        bmax: max,
                                        always_visible: 0,
                                        _pad: 0,
                                    };
                                    assert!(!blocker.rejects(&GpuCullBounds {
                                        always_visible: 1,
                                        ..bounds
                                    }));
                                    if !blocker.rejects(&bounds) {
                                        continue;
                                    }
                                    accepted += 1;
                                    assert!(depth >= 1.);
                                    for i in 0..8 {
                                        let e: [f64; 3] = std::array::from_fn(|j| {
                                            f64::from(eye[j]) + if i & (1 << j) == 0 { -0.5 } else { 0.5 }
                                        });
                                        for k in 0..8 {
                                            let p: [f64; 3] = std::array::from_fn(|j| {
                                                f64::from(if k & (1 << j) == 0 { min[j] } else { max[j] })
                                            });
                                            let fraction = (f64::from(plane) - e[a]) / (p[a] - e[a]);
                                            assert!(fraction > 0. && fraction < 1.);
                                            let u = e[t] + fraction * (p[t] - e[t]);
                                            let v = e[1] + fraction * (p[1] - e[1]);
                                            assert!(u > 1.24 && u < 14.76 && v > 66.24 && v < 76.76);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(accepted > 100);
    }

    #[test]
    fn entity_occlusion_preserves_crossing_mirrored_and_invalid_boxes() {
        let wall = Occluder::new(false, 1., 4., 4., Vec4::splat(-3.), Vec3::ZERO);
        let mut visibility = EntityVisibility { wall: Some(wall), ..Default::default() };
        let b = GpuEntityBoxInstance {
            row0: [-0.5, 0.3, -0.2, 0.25],
            row1: [0., 1.8, 0., -0.9],
            row2: [0.2, 0., 0.3, 10.],
            ..Default::default()
        };
        let mut edge = b;
        edge.row0 = [2., 2., 2., 1.];
        let mut front = b;
        front.row2[3] = 3.;
        let mut bad = b;
        bad.row2[0] = f32::NAN;
        let mut boxes = [b; 37];
        boxes[0] = front;
        boxes[26] = edge;
        visibility.prepare(&boxes);
        let expected = [&boxes[..12], &boxes[24..36]].concat();
        assert_eq!(visibility.boxes(&boxes), &expected);
        assert!(!visibility.wall.as_ref().unwrap().covers_group(&[b, bad, b]));
        // A stationary camera does not mean stationary players.
        boxes.fill(front);
        visibility.prepare(&boxes);
        assert!(std::ptr::eq(visibility.boxes(&boxes), boxes.as_slice()));
        boxes.fill(b);
        visibility.prepare(&boxes);
        assert!(visibility.boxes(&boxes).is_empty());
        visibility.clear_wall();
        visibility.prepare(&boxes);
        assert_eq!(visibility.boxes(&boxes), &boxes);
    }

    #[test]
    fn wall_culling_rejects_unusual_camera_transforms() {
        assert!(compatible(Vec3::ZERO, 1.77, 70., None));
        assert!(compatible(
            Vec3::ZERO,
            1.77,
            70.,
            Some(Mat4::from_translation(Vec3::new(0.06, 0.09, 0.)))
        ));
        assert!(!compatible(
            Vec3::ZERO,
            1.77,
            70.,
            Some(Mat4::from_translation(Vec3::Y))
        ));
        assert!(!compatible(
            Vec3::ZERO,
            1.77,
            70.,
            Some(Mat4::from_scale(-Vec3::ONE))
        ));
        assert!(!compatible(
            Vec3::ZERO,
            1.77,
            70.,
            Some(Mat4::from_scale(Vec3::splat(1.8)))
        ));
        assert!(!compatible(
            Vec3::ZERO,
            1.77,
            70.,
            Some(Mat4::perspective_rh(0.8, 1.7, 0.05, 512.0))
        ));
        assert!(!compatible(Vec3::new(0., 0., 1.0e6), 1.77, 70., None));
        assert!(!compatible(Vec3::ZERO, 1.77, 140., None));
    }

    #[test]
    #[ignore = "measures completed frame time, requires VALK_BENCH_ASSETS and Vulkan Fast"]
    fn bench_entity_wall() {
        use crate::camera::Camera;
        use crate::mesher::{MesherOptions, mesh_chunk_with_settings};
        use crate::{FrameExtras, LightmapParams, RenderResources, mc_yaw_pitch_to_camera};
        use valkyria_world::{ClientWorld, blocks};
        let path = std::env::var_os("VALK_BENCH_ASSETS").unwrap();
        let snapshot = valkyria_assets::reload_snapshot::build_resource_reload_snapshot(
            std::path::Path::new(&path), &[], None, "en_US", 4,
        ).unwrap();
        let resources = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut gpu = GpuState::new_offscreen(1280, 720, &resources);
        gpu.fixed_elapsed_ms = Some(42_000);
        let mut world = ClientWorld::generate_showcase(8);
        for z in -16..32 {
            for x in -16..32 {
                for y in 64..86 {
                    let wall = z == 12 && (1..=14).contains(&x) && y < 80;
                    world.set_block(x, y, z, if wall { blocks::COBBLESTONE } else { blocks::AIR });
                }
            }
        }
        let opts = MesherOptions { greedy_enabled: true, ..Default::default() };
        for cp in world.chunks.keys().copied() {
            gpu.upload_chunk(cp, &mesh_chunk_with_settings(&world, cp, &resources.block_atlas, None, opts));
        }
        let (yaw, pitch) = mc_yaw_pitch_to_camera(0., 4.);
        let cam = Camera { pos: glam::DVec3::new(8., 69.6, 8.), yaw, pitch, fov_deg: 70. };
        let light = Some(LightmapParams::overworld_noon(0.5));
        let uv = [0.5 / 16., 15.5 / 16.];
        let pose = valkyria_models::mobs::player::PlayerAnimState::from(
            valkyria_models::PlayerAnimState { body_yaw_deg: 140., swing_progress: 0.4, ..Default::default() }
        );
        for (case, hidden, total) in [("front",0,16),("mixed",96,112),("hidden",192,192)] {
            let mut frame = FrameExtras::default();
            for index in 0..total {
                let x = 4. + (index % 12) as f32 * 0.7;
                let z = if index < hidden { 15. + (index / 12) as f32 * 0.8 } else { 11. };
                valkyria_models::mobs::player::append_player_box_instances(
                    [x, 68., z], &pose, None, [1.;4], [0.;4], 13, 15, crate::types::entity_box_layers::STEVE,
                    &mut frame.gpu_entity_boxes,
                );
            }
            let mut picture = |disable| {
                gpu.visibility_grid.entity_visibility.disabled = disable;
                gpu.render_to_rgba_vk_fast(&cam,&frame,&resources.block_atlas,light,uv,&[]).unwrap().1
            };
            assert!(picture(true) == picture(false), "changed pixels in {case}");
            let mut measure = |disable| {
                gpu.visibility_grid.entity_visibility.disabled = disable;
                for _ in 0..16 {
                    gpu.render_offscreen_vk_fast(&cam,&frame,&resources.block_atlas,light,uv,&[]);
                }
                gpu.vk_fast.as_ref().unwrap().wait_idle();
                let start = std::time::Instant::now();
                let mut cull = 0u64;
                let mut wait = 0u64;
                for _ in 0..160 {
                    gpu.render_offscreen_vk_fast(&cam,&frame,&resources.block_atlas,light,uv,&[]);
                    cull += gpu.last_perf.cull_ns;
                    wait += gpu.last_perf.wait_ns;
                }
                gpu.vk_fast.as_ref().unwrap().wait_idle();
                (start.elapsed().as_secs_f64()*1e6/160., gpu.last_perf.gpu_boxes,
                    cull as f64 / 160000., wait as f64 / 160000.)
            };
            for pair in 0..10 {
                let (a,b) = if pair%2==0 { (measure(true),measure(false)) }
                    else { let b=measure(false); (measure(true),b) };
                if hidden>0 {assert!(a.1>b.1, "wall inactive in {case}");}
                if hidden==0 {assert_eq!(a.1,b.1);}
                eprintln!("BOX,{case},{pair},{:.3},{:.3},{},{},{:.3},{:.3},{:.3},{:.3}",
                    a.0,b.0,a.1,b.1,a.2,b.2,a.3,b.3);
            }
        }
    }

    #[test]
    #[ignore = "requires VALK_BENCH_ASSETS and Vulkan Fast"]
    fn wall_gate_and_glass_match_unfiltered_frames() {
        use crate::camera::Camera;
        use crate::mesher::{MesherOptions, mesh_chunk_with_settings};
        use crate::{FrameExtras, LightmapParams, RenderResources, mc_yaw_pitch_to_camera};
        use valkyria_core::ChunkPos;
        use valkyria_world::{ClientWorld, blocks};
        let path = std::env::var_os("VALK_BENCH_ASSETS").expect("point VALK_BENCH_ASSETS at 1.8.9.jar");
        let snapshot = valkyria_assets::reload_snapshot::build_resource_reload_snapshot(
            std::path::Path::new(&path),
            &[],
            None,
            "en_US",
            4,
        )
        .unwrap();
        let resources = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut gpu = GpuState::new_offscreen(640, 360, &resources);
        gpu.fixed_elapsed_ms = Some(42_000);
        let mut world = ClientWorld::generate_showcase(8);
        for z in -16..32 {
            for x in -16..32 {
                for y in 64..86 {
                    world.set_block(x, y, z, blocks::AIR);
                }
            }
        }
        let opts = MesherOptions {
            greedy_enabled: true,
            ..Default::default()
        };
        let mesh =
            |w: &ClientWorld, cp| mesh_chunk_with_settings(w, cp, &resources.block_atlas, None, opts);
        for cp in world.chunks.keys().copied() {
            gpu.upload_chunk(cp, &mesh(&world, cp));
        }
        let cp = ChunkPos::new(0, 0);
        let mut frame = FrameExtras::default();
        let pose = valkyria_models::mobs::player::PlayerAnimState::from(
            valkyria_models::PlayerAnimState { body_yaw_deg: 140., swing_progress: 0.4, ..Default::default() }
        );
        for p in [[8., 68., 17.], [5., 68., 16.], [12., 68., 18.], [7., 68., 10.]] {
            valkyria_models::mobs::player::append_player_box_instances(
                p, &pose, None, [1.;4], [0.;4], 13, 15, crate::types::entity_box_layers::STEVE,
                &mut frame.gpu_entity_boxes,
            );
        }
        let mut rejected = [0; 2];
        for (mat, opening) in [
            (blocks::COBBLESTONE, false),
            (blocks::COBBLESTONE, true),
            (blocks::GLASS, false),
            (blocks::AIR, false),
        ] {
            for x in 1..=14 {
                for y in 64..=79 {
                    let door = opening && (7..=9).contains(&x) && y < 70;
                    world.set_block(x, y, 12, if door { blocks::AIR } else { mat });
                }
            }
            gpu.upload_chunk(cp, &mesh(&world, cp));
            let mut reduced = false;
            for (x, z, rot) in [
                (8., 8., 0.),
                (4., 8., -10.),
                (10., 7., 30.),
                (6., 10.4, -45.),
                (8., 13.4, 180.),
            ] {
                let (yaw, pitch) = mc_yaw_pitch_to_camera(rot, 4.);
                let cam = Camera {
                    pos: glam::DVec3::new(x, 69.6, z),
                    yaw,
                    pitch,
                    fov_deg: 70.,
                };
                frame.view_fx_matrix = Some(Mat4::from_translation(Vec3::new(0.1, 0.12, 0.)));
                for (idx, fast) in [true, false].into_iter().enumerate() {
                    let mut draw = |disable| {
                        gpu.visibility_grid.test_disable_wall = disable;
                        let render = if fast { GpuState::render_to_rgba_vk_fast } else { GpuState::render_to_rgba };
                        let result = render(&mut gpu, &cam, &frame, &resources.block_atlas,
                            Some(LightmapParams::overworld_noon(0.5)), [0.5 / 16., 15.5 / 16.], &[]).unwrap();
                        let count = gpu.visibility_grid.entity_visibility.boxes(&frame.gpu_entity_boxes).len();
                        (result, count)
                    };
                    let ((control, ref_pixels), before) = draw(true);
                    let ((actual, pixels), after) = draw(false);
                    assert_eq!(before, frame.gpu_entity_boxes.len());
                    assert!(pixels == ref_pixels,
                        "pixel change for fast={fast}, mat={mat}, opening={opening}, cam={:?}", cam.pos);
                    if mat != blocks::COBBLESTONE { assert_eq!(before, after); }
                    if mat == blocks::COBBLESTONE && !opening { rejected[idx] += before - after; }
                    reduced |= actual.visible_tris < control.visible_tris;
                }
            }
            if mat != blocks::COBBLESTONE {
                assert!(!reduced);
            }
            if mat == blocks::COBBLESTONE && !opening {
                assert!(reduced);
            }
        }
        eprintln!("Opaque-wall model boxes removed over 5 cameras [VK Fast, wgpu]: {rejected:?}");
        assert!(rejected.iter().all(|n| *n > 0));
    }
}
