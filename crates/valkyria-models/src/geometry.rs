//! Common primitives for entity layers, armor and world effects. Counterclockwise
//! corner order determines the normal after transforming the face.
use crate::box_mesh::{BOX_INDEX_COUNT, BOX_VERTEX_COUNT, EntityVertex};
use crate::held_item_3d::HeldBlockFaceUvs;
use glam::{Mat4, Vec3};

/// Counterclockwise UVs starting at the lower left of the texture.
pub(crate) fn rect_uv([u0, v0, u1, v1]: [f32; 4]) -> [[f32; 2]; 4] {
    [[u0, v1], [u1, v1], [u1, v0], [u0, v0]]
}

pub(crate) fn append_quad(
    world_mat: Mat4,
    corners: [Vec3; 4],
    uvs: [[f32; 2]; 4],
    color: [f32; 4],
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let points = corners.map(|point| world_mat.transform_point3(point));
    let normal = (points[1] - points[0]).cross(points[2] - points[0]).normalize_or_zero().to_array();
    let base = vertices.len() as u32;
    for (point, uv) in points.into_iter().zip(uvs) {
        vertices.push(EntityVertex {
            pos: point.to_array(),
            uv,
            normal,
            color,
        });
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Build a six-sided box with an independent UV rectangle per face.
pub(crate) fn append_shaded_box(
    world_mat: Mat4,
    min: Vec3,
    max: Vec3,
    face_uvs: &HeldBlockFaceUvs,
    base_color: [f32; 4],
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    append_box_with_inset_sides(world_mat, min, max, 0.0, face_uvs, base_color, vertices, indices);
}

/// The cactus model offsets each side along its normal without shrinking its width or caps.
#[allow(clippy::too_many_arguments)]
pub(crate) fn append_box_with_inset_sides(
    world_mat: Mat4,
    min: Vec3,
    max: Vec3,
    inset: f32,
    face_uvs: &HeldBlockFaceUvs,
    base_color: [f32; 4],
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    vertices.reserve(BOX_VERTEX_COUNT);
    indices.reserve(BOX_INDEX_COUNT);

    let faces: [([Vec3; 4], [f32; 4]); 6] = [
        // +Y Top
        (
            [
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(min.x, max.y, max.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(max.x, max.y, min.z),
            ],
            face_uvs.top,
        ),
        // -Y Bottom
        (
            [
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, min.y, max.z),
            ],
            face_uvs.bottom,
        ),
        // -Z North
        (
            [
                Vec3::new(max.x, max.y, min.z + inset),
                Vec3::new(max.x, min.y, min.z + inset),
                Vec3::new(min.x, min.y, min.z + inset),
                Vec3::new(min.x, max.y, min.z + inset),
            ],
            face_uvs.north,
        ),
        // +Z South
        (
            [
                Vec3::new(min.x, max.y, max.z - inset),
                Vec3::new(min.x, min.y, max.z - inset),
                Vec3::new(max.x, min.y, max.z - inset),
                Vec3::new(max.x, max.y, max.z - inset),
            ],
            face_uvs.south,
        ),
        // +X East
        (
            [
                Vec3::new(max.x - inset, max.y, max.z),
                Vec3::new(max.x - inset, min.y, max.z),
                Vec3::new(max.x - inset, min.y, min.z),
                Vec3::new(max.x - inset, max.y, min.z),
            ],
            face_uvs.east,
        ),
        // -X West
        (
            [
                Vec3::new(min.x + inset, max.y, min.z),
                Vec3::new(min.x + inset, min.y, min.z),
                Vec3::new(min.x + inset, min.y, max.z),
                Vec3::new(min.x + inset, max.y, max.z),
            ],
            face_uvs.west,
        ),
    ];

    for (corners, [u0, v0, u1, v1]) in faces {
        append_quad(
            world_mat,
            corners,
            [[u0, v0], [u0, v1], [u1, v1], [u1, v0]],
            base_color,
            vertices,
            indices,
        );
    }
}
