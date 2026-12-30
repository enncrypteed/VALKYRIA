//! Posed boxes for farm animals, saddle and wool layers, and creepers.
//! Models list head pieces first so baby scaling can use a separate head transform.

use super::*;

fn walk_angle(anim: &PlayerAnimState) -> f32 {
    if anim.limb_swing_amount == 0.0 {
        0.0
    } else {
        crate::box_mesh::fast_cos_f32(anim.limb_swing * 0.6662) * 1.4 * anim.limb_swing_amount
    }
}

fn looking(mut part: ModelBoxPart, (pitch, yaw): (f32, f32)) -> ModelBoxPart {
    part.rotate_x = pitch;
    part.rotate_y = yaw;
    part
}

// Back right, back left, front right, front left. Opposite corners swing together.
fn legs(
    anim: &PlayerAnimState,
    height: u32,
    inflate: f32,
    [x, y, back, front]: [f32; 4],
) -> [ModelBoxPart; 4] {
    let a = walk_angle(anim);
    [(-x, back, a), (x, back, -a), (-x, front, -a), (x, front, a)].map(|(x, z, angle)| {
        let mut leg = box64x32(0, 16, [-2.0, 0.0, -2.0], [4, height, 4], inflate, [x, y, z]);
        leg.rotate_x = angle;
        leg
    })
}

pub(crate) fn pig_parts(anim: &PlayerAnimState, inflate: f32) -> [ModelBoxPart; 7] {
    let angles = head_angles_rad(anim);
    let pivot = [0.0, 12.0, -6.0];
    let head = box64x32(0, 0, [-4.0, -4.0, -8.0], [8, 8, 8], inflate, pivot);
    let snout = box64x32(16, 16, [-2.0, 0.0, -9.0], [4, 3, 1], inflate, pivot);
    let mut body = box64x32(28, 8, [-5.0, -10.0, -7.0], [10, 16, 8], inflate, [0.0, 11.0, 2.0]);
    body.rotate_x = FRAC_PI_2;
    let [a, b, c, d] = legs(anim, 6, inflate, [3.0, 18.0, 7.0, -5.0]);
    [looking(head, angles), looking(snout, angles), body, a, b, c, d]
}

fn cow_parts(anim: &PlayerAnimState) -> [ModelBoxPart; 9] {
    let angles = head_angles_rad(anim);
    let pivot = [0.0, 4.0, -8.0];
    let head = box64x32(0, 0, [-4.0, -4.0, -6.0], [8, 8, 6], 0.0, pivot);
    let right = box64x32(22, 0, [-5.0, -5.0, -4.0], [1, 3, 1], 0.0, pivot);
    let left = box64x32(22, 0, [4.0, -5.0, -4.0], [1, 3, 1], 0.0, pivot);
    let mut body = box64x32(18, 4, [-6.0, -10.0, -7.0], [12, 18, 10], 0.0, [0.0, 5.0, 2.0]);
    let mut udder = box64x32(52, 0, [-2.0, 2.0, -8.0], [4, 6, 1], 0.0, [0.0, 5.0, 2.0]);
    body.rotate_x = FRAC_PI_2;
    udder.rotate_x = FRAC_PI_2;
    let [a, b, c, d] = legs(anim, 12, 0.0, [4.0, 12.0, 7.0, -6.0]);
    [looking(head, angles), looking(right, angles), looking(left, angles), body, udder, a, b, c, d]
}

pub(super) fn sheep_parts(anim: &PlayerAnimState, head_drop: f32, wool: bool) -> [ModelBoxPart; 6] {
    let pivot = [0.0, 6.0 + head_drop * 9.0, -8.0];
    let head = if wool {
        box64x32(0, 0, [-3.0, -4.0, -4.0], [6, 6, 6], 0.6, pivot)
    } else {
        box64x32(0, 0, [-3.0, -4.0, -6.0], [6, 6, 8], 0.0, pivot)
    };
    let inflate = if wool { 1.75 } else { 0.0 };
    let mut body = box64x32(28, 8, [-4.0, -10.0, -7.0], [8, 16, 6], inflate, [0.0, 5.0, 2.0]);
    body.rotate_x = FRAC_PI_2;
    let (height, padding) = if wool { (6, 0.5) } else { (12, 0.0) };
    let [a, b, c, d] = legs(anim, height, padding, [3.0, 12.0, 7.0, -5.0]);
    [looking(head, head_angles_rad(anim)), body, a, b, c, d]
}

fn chicken_parts(anim: &PlayerAnimState, flap: f32) -> [ModelBoxPart; 8] {
    let angles = head_angles_rad(anim);
    let pivot = [0.0, 15.0, -4.0];
    let head = box64x32(0, 0, [-2.0, -6.0, -2.0], [4, 6, 3], 0.0, pivot);
    let bill = box64x32(14, 0, [-2.0, -4.0, -4.0], [4, 2, 2], 0.0, pivot);
    let chin = box64x32(14, 4, [-1.0, -2.0, -3.0], [2, 2, 2], 0.0, pivot);
    let mut body = box64x32(0, 9, [-3.0, -4.0, -3.0], [6, 8, 6], 0.0, [0.0, 16.0, 0.0]);
    body.rotate_x = FRAC_PI_2;
    let mut right_leg = box64x32(26, 0, [-1.0, 0.0, -3.0], [3, 5, 3], 0.0, [-2.0, 19.0, 1.0]);
    let mut left_leg = box64x32(26, 0, [-1.0, 0.0, -3.0], [3, 5, 3], 0.0, [1.0, 19.0, 1.0]);
    right_leg.rotate_x = walk_angle(anim);
    left_leg.rotate_x = -right_leg.rotate_x;
    let mut right_wing = box64x32(24, 13, [0.0, 0.0, -3.0], [1, 4, 6], 0.0, [-4.0, 13.0, 0.0]);
    let mut left_wing = box64x32(24, 13, [-1.0, 0.0, -3.0], [1, 4, 6], 0.0, [4.0, 13.0, 0.0]);
    right_wing.rotate_z = flap;
    left_wing.rotate_z = -flap;
    [
        looking(head, angles), looking(bill, angles), looking(chin, angles),
        body, right_leg, left_leg, right_wing, left_wing,
    ]
}

pub(super) fn creeper_parts(anim: &PlayerAnimState, inflate: f32) -> [ModelBoxPart; 6] {
    let head = box64x32(0, 0, [-4.0, -8.0, -4.0], [8, 8, 8], inflate, [0.0, 6.0, 0.0]);
    let body = box64x32(16, 16, [-4.0, 0.0, -2.0], [8, 12, 4], inflate, [0.0, 6.0, 0.0]);
    let [a, b, c, d] = legs(anim, 6, inflate, [2.0, 18.0, 4.0, -4.0]);
    [looking(head, head_angles_rad(anim)), body, a, b, c, d]
}

pub(super) fn append(
    mob_type: u8,
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    variant: &MobVariantVisual,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let base = mob_world_transform_variant(world_pos, anim, Vec3::ONE, variant.death_time);
    let color = vertex_color(anim);
    let mut draw = |parts: &[ModelBoxPart], head_count, y, z| {
        let (head, body) = parts.split_at(head_count);
        append_parts_baby_aware(head, body, base, variant.is_baby, false, y, z, color, vertices, indices);
    };
    match mob_type {
        MOB_ID_PIG => draw(&pig_parts(anim, 0.0), 2, 4.0, 4.0),
        MOB_ID_COW | MOB_ID_MOOSHROOM => draw(&cow_parts(anim), 3, 8.0, 6.0),
        MOB_ID_SHEEP => draw(&sheep_parts(anim, variant.sheep_head_y_drop, false), 1, 8.0, 4.0),
        MOB_ID_CHICKEN => draw(&chicken_parts(anim, variant.chicken_wing_flap.unwrap_or(0.0)), 3, 5.0, 2.0),
        _ => unreachable!("unsupported farm animal"),
    }
}
