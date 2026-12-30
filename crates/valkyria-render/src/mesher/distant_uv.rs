//! Experimental far terrain. A normal draw always keeps its original quads.
//! Only uniformly lit distant faces with enough room in the texture array
//! get an additional representation with a 4×4 grid of UV orientations.

use super::GpuQuadAtom;
use valkyria_assets::BlockAtlas;
use std::sync::OnceLock;

pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        // Fast block filtering routes even close surfaces to the far shader.
        std::env::var("VALK_DISTANT_UV").is_ok_and(|s| s == "1")
            && !crate::hardware::fast_block_filtering()
    })
}

pub(crate) fn shader_source(use_variants: bool) -> &'static str {
    if use_variants {
        concat!(
            include_str!("../terrain_array.wgsl"),
            "\n",
            include_str!("../terrain_distant.wgsl")
        )
    } else {
        include_str!("../terrain_array.wgsl")
    }
}

// Use four spare layers per eligible tile. Original layer numbers and device
// limits are unchanged even when only part of the list fits.
pub(super) fn variants(
    atlas: &BlockAtlas,
    tile_to_layer: &[u16],
    count: usize,
    capacity: usize,
) -> (Vec<[u16; 2]>, u32) {
    if count + 4 > capacity {
        return (Vec::new(), 0);
    }
    let mut groups = vec![[u16::MAX; 2]; count];
    let mut next = count;
    for (name, mode) in [
        ("stone", 1),
        ("bedrock", 1),
        ("grass_top", 0),
        ("dirt", 0),
        ("sand", 0),
        ("red_sand", 0),
        ("tnt_top", 0),
        ("tnt_bottom", 0),
        ("netherrack", 0),
    ] {
        if next + 4 > capacity {
            break;
        }
        if let Some(tile) = atlas.get_opt(name)
            && let Some(&layer) = tile_to_layer.get(tile.tile_index as usize)
            && let Some(group) = groups.get_mut(layer as usize)
            && group[mode] == u16::MAX
        {
            group[mode] = next as u16;
            next += 4;
        }
    }
    (groups, (next - count) as u32)
}

#[derive(Debug, Clone, Default)]
pub(crate) struct DistantFaces {
    pub(crate) quads: Vec<GpuQuadAtom>,
    pub(crate) ranges: Vec<(usize, [u32; 8])>,
    pub(crate) base_layers: u32,
    pub(crate) variants: u32,
}

impl DistantFaces {
    pub(crate) fn payload(&self) -> usize {
        std::mem::size_of_val(self.quads.as_slice()) + std::mem::size_of_val(self.ranges.as_slice())
    }
}

#[test]
fn validate_both_array_shaders() {
    for active in [false, true] {
        let module = naga::front::wgsl::parse_str(shader_source(active)).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
        assert_eq!(
            module.entry_points.iter().any(|ep| ep.name == "vs_distant"),
            active
        );
    }
}

// On uniformly lit opaque terrain, only orientation often differs between
// neighboring blocks. Carry a 4x4 grid of two-bit transforms in the spare word.
// Every material and lighting bit must still match. No quad is split when its
// original rectangle covers more cells than this compact representation.
pub(super) fn oriented_rect(
    grid: &[u64; 256],
    occupancy: &[u16; 16],
    face: usize,
    u: usize,
    v: usize,
    min_area: usize,
    layers: &[u16; 2],
) -> Option<(usize, usize, u32, u32)> {
    let key = grid[v * 16 + u];
    const TRANSFORM: u64 = 7 << 11;
    let mut limit = 4;
    let mut best = min_area;
    let mut w = 0;
    let mut h = 0;
    for dv in 0..4.min(16 - v) {
        limit = limit.min((occupancy[v + dv] >> u).trailing_ones() as usize);
        for du in 0..limit {
            if (grid[(v + dv) * 16 + u + du] ^ key) & !TRANSFORM != 0 {
                limit = du;
                break;
            }
        }
        if limit == 0 {
            break;
        }
        if limit * (dv + 1) > best {
            h = dv + 1;
            w = limit;
            best = w * h;
        }
    }
    if best <= min_area {
        return None;
    }
    let mut mask = 0u32;
    let mut rot = 0u32;
    let mut flip = 0u32;
    let mut changed = false;
    for dv in 0..h {
        let y = if face == 1 { dv } else { h - dv - 1 };
        for du in 0..w {
            let x = if face == 2 || face == 5 {
                w - du - 1
            } else {
                du
            };
            let value = grid[(v + dv) * 16 + u + du];
            let t = (value >> 11) as u32 & 7;
            let shift = 2 * (y * 4 + x);
            mask |= t;
            rot |= (t & 3) << shift;
            flip |= (t >> 1) << shift;
            changed |= value != key;
        }
    }
    if !changed || mask & 5 == 5 {
        // A custom pack may alias mirrored stone with quarter-turn sand.
        return None;
    }
    if mask & 4 == 0 && layers[0] != u16::MAX {
        Some((w, h, rot, u32::from(layers[0])))
    } else if mask & 1 == 0 && layers[1] != u16::MAX {
        Some((w, h, flip, u32::from(layers[1])))
    } else {
        None
    }
}

/// The compact and original streams carry the same seven directional
/// buckets. Empty buckets remain empty, so duplicate boundaries are harmless.
pub(crate) fn restore_near(
    cmd: &mut crate::gpu_buffers::DrawIndexedIndirectArgs,
    offset: u32,
    far: &[u32; 8],
    near: &[u32; 8],
) {
    let Some(first) = (cmd.base_vertex as u32 / 4).checked_sub(offset) else {
        return;
    };
    let end = first + cmd.index_count / 6;
    if let Some(a) = far.iter().position(|&x| x == first)
        && let Some(b) = far.iter().position(|&x| x == end)
    {
        cmd.base_vertex = ((offset + near[a]) * 4) as i32;
        cmd.index_count = (near[b] - near[a]) * 6;
    }
}

#[test]
fn restoration_covers_every_direction_run_with_empty_buckets() {
    let near = [30, 30, 200, 220, 220, 220, 431, 437];
    let far = [3100, 3100, 3120, 3121, 3121, 3121, 3150, 3156];
    let offset = 123;
    for a in 0..7 {
        for b in a + 1..8 {
            if far[b] == far[a] {
                continue;
            }
            let mut cmd = crate::gpu_buffers::DrawIndexedIndirectArgs {
                instance_count: 1,
                first_instance: 17,
                index_count: (far[b] - far[a]) * 6,
                first_index: 0,
                base_vertex: ((offset + far[a]) * 4) as i32,
            };
            restore_near(&mut cmd, offset, &far, &near);
            assert_eq!(cmd.base_vertex, ((offset + near[a]) * 4) as i32);
            assert_eq!(cmd.index_count, (near[b] - near[a]) * 6);
            assert_eq!(cmd.first_instance, 17);
        }
    }
}
