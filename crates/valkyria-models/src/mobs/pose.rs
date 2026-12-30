//! Pose and texture helpers shared by living entities, equipment and GPU instances.

use super::{MOB_TEX_HEIGHT_32, MOB_TEX_HEIGHT_64, MOB_TEX_WIDTH, death_tip_angle_max_deg};
use crate::biped::{DEFAULT_COLOR, HURT_FLASH_COLOR, LIVING_ENTITY_Y_OFFSET, PlayerAnimState, wrap_degrees};
use crate::box_mesh::{ModelBoxPart, upside_down_world_matrix};
use glam::{Mat4, Vec3};

#[inline]
pub(crate) fn vertex_color(anim: &PlayerAnimState) -> [f32; 4] {
    if anim.hurt_flash {
        HURT_FLASH_COLOR
    } else {
        DEFAULT_COLOR
    }
}

#[inline]
pub(crate) fn head_angles_rad(anim: &PlayerAnimState) -> (f32, f32) {
    let rx = anim.head_pitch_deg.to_radians();
    let ry = wrap_degrees(anim.head_yaw_deg - anim.body_yaw_deg).to_radians();
    (rx, ry)
}

#[inline]
pub(crate) const fn box64x32(
    tex_u: u32,
    tex_v: u32,
    origin: [f32; 3],
    size: [u32; 3],
    inflate: f32,
    pivot: [f32; 3],
) -> ModelBoxPart {
    ModelBoxPart::new(tex_u, tex_v, origin, size, inflate, pivot)
        .with_texture_size(MOB_TEX_WIDTH, MOB_TEX_HEIGHT_32)
}

#[inline]
pub(crate) const fn box64x64(
    tex_u: u32,
    tex_v: u32,
    origin: [f32; 3],
    size: [u32; 3],
    inflate: f32,
    pivot: [f32; 3],
) -> ModelBoxPart {
    ModelBoxPart::new(tex_u, tex_v, origin, size, inflate, pivot)
        .with_texture_size(MOB_TEX_WIDTH, MOB_TEX_HEIGHT_64)
}

#[inline]
pub(crate) fn mob_world_transform(world_pos: [f32; 3], anim: &PlayerAnimState, scale: f32) -> Mat4 {
    mob_world_transform_death(world_pos, anim, scale, 0.0)
}

#[inline]
pub(crate) fn mob_world_transform_death(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    scale: f32,
    death_time: f32,
) -> Mat4 {
    mob_world_transform_variant(world_pos, anim, Vec3::splat(scale), death_time)
}

#[inline]
pub(super) fn mob_world_transform_variant(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    scale: Vec3,
    death_time: f32,
) -> Mat4 {
    mob_root(world_pos, anim, scale, death_time, 90.0, None)
}

/// Convert Y-down model pixels to world space, keeping the feet at the entity origin.
/// The death rotation precedes the axis flip. An upside-down name tag affects the whole pose.
#[inline]
pub(crate) fn mob_root(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    scale_vec: Vec3,
    death_time: f32,
    max_death_deg: f32,
    upside_down_height: Option<f32>,
) -> Mat4 {
    let death_deg = death_tip_angle_max_deg(death_time, max_death_deg);
    if death_deg <= 0.0 && upside_down_height.is_none() {
        let (s, c) = crate::box_mesh::fast_sin_cos_f32((180.0 - anim.body_yaw_deg).to_radians());
        return Mat4::from_cols(
            glam::Vec4::new(-scale_vec.x * c, 0.0, scale_vec.x * s, 0.0),
            glam::Vec4::new(0.0, -scale_vec.y, 0.0, 0.0),
            glam::Vec4::new(scale_vec.z * s, 0.0, scale_vec.z * c, 0.0),
            glam::Vec4::new(
                world_pos[0],
                world_pos[1] - scale_vec.y * LIVING_ENTITY_Y_OFFSET,
                world_pos[2],
                1.0,
            ),
        );
    }
    let mut m = Mat4::from_translation(Vec3::from(world_pos))
        * crate::box_mesh::fast_rot_y((180.0 - anim.body_yaw_deg).to_radians());
    if death_deg > 0.0 {
        m *= crate::box_mesh::fast_rot_z(death_deg.to_radians());
    }
    let m = m
        * Mat4::from_scale(Vec3::new(-1.0, -1.0, 1.0))
        * Mat4::from_scale(scale_vec)
        * Mat4::from_translation(Vec3::new(0.0, LIVING_ENTITY_Y_OFFSET, 0.0));
    if let Some(h) = upside_down_height {
        upside_down_world_matrix(world_pos, h, anim.body_yaw_deg) * m
    } else {
        m
    }
}
