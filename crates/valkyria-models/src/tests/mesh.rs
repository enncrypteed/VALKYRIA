//! Shared invariants for generated entity meshes.
use crate::{EntityVertex, BOX_INDEX_COUNT, BOX_VERTEX_COUNT};
use glam::Vec3;

pub(crate) fn assert_mesh(label: &str, vertices: &[EntityVertex], indices: &[u32], unit_uv: bool) {
    assert!(!vertices.is_empty(), "{label} has no vertices");
    assert!(!indices.is_empty(), "{label} has no indices");
    assert_eq!(indices.len() % 3, 0, "{label} has incomplete triangles");
    for &index in indices {
        assert!((index as usize) < vertices.len(), "{label} index {index} out of bounds");
    }
    for (i, v) in vertices.iter().enumerate() {
        assert!(v.pos.iter().all(|c| c.is_finite()), "{label} invalid position at {i}");
        assert!(v.uv.iter().all(|c| c.is_finite()), "{label} invalid UV at {i}");
        assert!(v.normal.iter().all(|c| c.is_finite()), "{label} invalid normal at {i}");
        assert!(v.color.iter().all(|c| c.is_finite()), "{label} invalid color at {i}");
        if unit_uv {
            assert!(v.uv.iter().all(|c| (0.0..=1.0).contains(c)), "{label} UV at {i} is {:?}", v.uv);
        }
        let length = Vec3::from(v.normal).length();
        assert!((length - 1.0).abs() < 1e-4, "{label} normal at {i} has length {length}");
    }
}

pub(crate) fn assert_unit_mesh(label: &str, vertices: &[EntityVertex], indices: &[u32]) {
    assert_mesh(label, vertices, indices, true);
}

pub(crate) fn assert_quads(label: &str, vertices: &[EntityVertex], indices: &[u32], unit_uv: bool) {
    assert_mesh(label, vertices, indices, unit_uv);
    assert_eq!(vertices.len() % 4, 0, "{label} incomplete quad");
    assert_eq!(indices.len(), vertices.len() / 4 * 6, "{label} quad index count");
}

pub(crate) fn assert_cuboids(label: &str, vertices: &[EntityVertex], indices: &[u32]) {
    assert_unit_mesh(label, vertices, indices);
    assert_eq!(indices.len() % BOX_INDEX_COUNT, 0, "{label} incomplete box indices");
    assert_outward(label, vertices);
}

pub(crate) fn assert_outward(label: &str, vertices: &[EntityVertex]) {
    assert_eq!(vertices.len() % BOX_VERTEX_COUNT, 0, "{label} incomplete box");
    for (i, cube) in vertices.chunks_exact(BOX_VERTEX_COUNT).enumerate() {
        let center = cube.iter().map(|v| Vec3::from(v.pos)).sum::<Vec3>() / BOX_VERTEX_COUNT as f32;
        for (face, quad) in cube.chunks_exact(4).enumerate() {
            let middle = quad.iter().map(|v| Vec3::from(v.pos)).sum::<Vec3>() * 0.25;
            assert!(
                Vec3::from(quad[0].normal).dot(middle - center) > 0.0,
                "{label} box {i} face {face} points inward"
            );
        }
    }
}

pub(crate) fn assert_winding(label: &str, vertices: &[EntityVertex]) {
    for (i, q) in vertices.chunks_exact(4).enumerate() {
        let p = Vec3::from(q[0].pos);
        let normal = (Vec3::from(q[1].pos) - p).cross(Vec3::from(q[2].pos) - p).normalize();
        assert!(normal.dot(Vec3::from(q[0].normal)) > 0.999, "{label} quad {i} winding");
    }
}

pub(crate) fn mesh_bounds(verts: &[EntityVertex]) -> (Vec3, Vec3) {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for v in verts {
        let p = Vec3::from(v.pos);
        min = min.min(p);
        max = max.max(p);
    }
    (min, max)
}
