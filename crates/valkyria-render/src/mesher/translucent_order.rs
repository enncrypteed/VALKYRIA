//! Sort mirrored liquid faces as one unit while preserving both windings.
use super::{TerrainVertex, sort_translucent_quads_by_camera};
use crate::gpu_buffers::TranslucentCpuCache;

type Quad = ([f32; 3], [u32; 6]);

/// Check the actual geometry once, at upload. Both triangles of a planar
/// strip have the same facing, so the two windings are mutually exclusive.
/// A custom, twisted, unpaired or single-sided mesh keeps the general path.
pub(crate) fn paired_faces(verts: &[TerrainVertex], quads: &[Quad]) -> bool {
    let (pairs, rest) = quads.as_chunks::<2>();
    rest.is_empty()
        && pairs.len() >= 4
        && pairs.iter().all(|[(a, first), (b, second)]| {
            let [i, j, k, i2, k2, l] = *first;
            if a != b || i != i2 || k != k2 || *second != [i, k, j, i, l, k] {
                return false;
            }
            let [Some(a), Some(b), Some(c), Some(d)] =
                [i, j, k, l].map(|idx| verts.get(idx as usize))
            else {
                return false;
            };
            let [a, b, c, d] = [a, b, c, d].map(|v| v.pos);
            // Two opposite edges are parallel to one axis and run in the same
            // direction when traversed from the same side of the strip.
            (0..3).any(|axis| {
                let parallel = |p: [f32; 3], q: [f32; 3]| (0..3).all(|n| n == axis || p[n] == q[n]);
                (parallel(a, b) && parallel(d, c) && (b[axis] - a[axis]) * (c[axis] - d[axis]) > 0.)
                    || (parallel(a, d)
                        && parallel(b, c)
                        && (d[axis] - a[axis]) * (c[axis] - b[axis]) > 0.)
            })
        })
}

/// Most motion only exchanges neighbors in last frame's order. Bound the
/// work on sudden turns. Do not touch the live stream until the plan is valid.
fn insertion_order(quads: &[Quad], camera: [f32; 3], order: &mut Vec<(f32, u32)>) -> Option<bool> {
    order.clear();
    let count = quads.len() / 2;
    order.reserve(count);
    let mut budget = 3 * count;
    let mut changed = false;
    for (i, pair) in quads.as_chunks::<2>().0.iter().enumerate() {
        let [x, y, z] = pair[0].0;
        let dx = x - camera[0];
        let dy = y - camera[1];
        let dz = z - camera[2];
        let dist = dx * dx + dy * dy + dz * dz;
        let entry = (dist, i as u32);
        let mut j = i;
        order.push(entry);
        while j > 0 && order[j - 1].0 < dist {
            order[j] = order[j - 1];
            j -= 1;
        }
        if j < i {
            changed = true;
            budget = budget.checked_sub(i - j)?;
            order[j] = entry;
        }
        if !dist.is_finite() || (j > 0 && order[j - 1].0 == dist) {
            return None;
        }
    }
    Some(changed)
}

pub(crate) fn resort_translucent(
    cache: &mut TranslucentCpuCache,
    camera: [f32; 3],
    order: &mut Vec<(f32, u32)>,
    tmp: &mut Vec<Quad>,
) -> bool {
    if cache.paired
        && let Some(changed) = insertion_order(&cache.quads, camera, order)
    {
        if !changed {
            return false;
        }
        tmp.clear();
        tmp.reserve(cache.quads.len());
        let pairs = cache.quads.as_chunks::<2>().0;
        for (dest, &(_, src)) in cache
            .indices
            .as_chunks_mut::<12>()
            .0
            .iter_mut()
            .zip(order.iter())
        {
            let pair = &pairs[src as usize];
            dest[..6].copy_from_slice(&pair[0].1);
            dest[6..].copy_from_slice(&pair[1].1);
            tmp.extend_from_slice(pair);
        }
        cache.quads.copy_from_slice(tmp);
        return true;
    }
    // Distinct surfaces at equal distance use the original ordering rule.
    let changed =
        sort_translucent_quads_by_camera(&mut cache.quads, &mut cache.indices, camera, order, tmp);
    if changed && cache.paired {
        // The general unstable sort can interleave equal keys.
        cache.paired = cache.quads.as_chunks::<2>().0.iter().all(|[a, b]| {
            let [i, j, k, _, m, l] = a.1;
            b.1 == [i, k, j, i, l, m]
        });
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    fn pool(n: u32) -> (Vec<TerrainVertex>, TranslucentCpuCache) {
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        for i in 0..n {
            let x = i as f32;
            for pos in [[x, 1., 2.], [x + 1., 1., 2.], [x + 1., 0., 2.], [x, 0., 2.]] {
                verts.push(TerrainVertex {
                    pos,
                    ..TerrainVertex::zeroed()
                });
            }
            let k = i * 4;
            indices.extend([0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2].map(|v| v + k));
        }
        let quads = super::super::build_translucent_quad_centroids(&verts, &indices);
        let paired = paired_faces(&verts, &quads);
        (
            verts,
            TranslucentCpuCache {
                quads,
                indices,
                paired,
                needs_initial_sort: false,
            },
        )
    }

    #[test]
    fn resort_checks_winding_and_rejects_twists() {
        let (mut vertices, mut cache) = pool(16);
        assert!(cache.paired);
        vertices[0].pos[2] += 0.5;
        assert!(!paired_faces(&vertices, &cache.quads));
        vertices[0].pos[2] = 2.;
        cache.quads[1].1.swap(1, 2);
        assert!(!paired_faces(&vertices, &cache.quads));
        assert!(!paired_faces(&vertices, &cache.quads[1..]));
    }

    #[test]
    fn resort_keeps_surface_order_and_uses_reference_for_ties_and_jumps() {
        let (_, mut cache) = pool(192);
        let mut order = vec![];
        let mut tmp = vec![];
        let mut taken = 0;
        for x in (0..360)
            .map(|i| 210.25 - i as f32 * 0.57)
            .chain([96., -1000., 2000., 0., 0.])
        {
            let camera = [x, 0., 0.];
            let mut reference = cache.quads.clone();
            let mut indices = cache.indices.clone();
            let fast = cache.paired && insertion_order(&cache.quads, camera, &mut order).is_some();
            taken += usize::from(fast);
            let dirty = sort_translucent_quads_by_camera(
                &mut reference,
                &mut indices,
                camera,
                &mut order,
                &mut tmp,
            );
            assert_eq!(
                dirty,
                resort_translucent(&mut cache, camera, &mut order, &mut tmp)
            );
            if !fast {
                assert_eq!(cache.indices, indices);
            }
            for (i, (a, b)) in cache.quads.iter().zip(&reference).enumerate() {
                assert_eq!(a.0, b.0);
                assert_eq!(a.1[0], b.1[0]);
                assert_eq!(a.1, cache.indices[6 * i..6 * i + 6]);
            }
        }
        assert!(taken > 10);
    }
}
