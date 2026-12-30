//! Segmented feather fans in skin pixels. The two sides share a palette.
use glam::{Quat, Vec2, Vec3, vec3};
use valkyria_ui::overlay_ui::wardrobe::Item;
use std::sync::OnceLock;
pub(super) fn texture() -> &'static [u8] {
    static PIXELS: OnceLock<Vec<u8>> = OnceLock::new();
    PIXELS.get_or_init(|| {
        let mut pixels = vec![0; 64 * 64 * 4];
        for (i, c) in [
            0x85859au32,
            0xb6b8cf,
            0xd5d7e8,
            0xebecf8,
            0xffffff,
            0x0b0b10,
            0x242431,
            0x343542,
            0x464957,
            0x626678,
        ]
        .into_iter()
        .enumerate()
        {
            let k = (i + 6) * 256 + 8;
            pixels[k..k + 4].copy_from_slice(&((c << 8) | 255).to_be_bytes());
        }
        pixels
    })
}
pub(super) fn wings(item: Item, t: f32, mut emit: impl FnMut([Vec3; 4], [Vec2; 4])) {
    let small = item != Item::Heaven;
    let base = if item == Item::NightCherub { 5 } else { 0 };
    for sign in [-1., 1.] {
        let phase = t * if small { 3.4 } else { 1.95 };
        let root = vec3(2., -1.6, -1.7);
        let hinge = vec3(3.9, -1.5, -3.3);
        let pose = Quat::from_rotation_y(0.27 + 0.18 * phase.sin())
            * Quat::from_rotation_z(0.14 * (phase - 0.67).sin());
        let mut block = |a: Vec3, b: Vec3, width: f32, depth: f32, shade: usize| {
            let u = (b - a).cross(Vec3::Z).normalize_or_zero() * (width * 0.5);
            let d = Vec3::Z * (depth * 0.5);
            let pts = [
                a - u - d,
                a + u - d,
                b + u - d,
                b - u - d,
                a - u + d,
                a + u + d,
                b + u + d,
                b - u + d,
            ];
            for (face, col) in [
                ([0, 1, 2, 3], shade),
                ([4, 7, 6, 5], shade),
                ([0, 4, 5, 1], 1),
                ([2, 6, 7, 3], 4),
                ([1, 5, 6, 2], 1),
                ([0, 3, 7, 4], 2),
            ] {
                let p = face.map(|i| {
                    let v = pts[i];
                    vec3(v.x * sign, v.y, v.z)
                });
                emit(
                    p,
                    [Vec2::new(2.5 / 64., (6.5 + (base + col) as f32) / 64.); 4],
                );
            }
        };
        block(root, hinge, 1.3, 1.12, 3);
        let unit = if small { 0.40 } else { 0.94 };
        let at = |x, y, z| hinge + pose * (vec3(x, y, z) * unit);
        let line = if small {
            [
                (0., 0.),
                (2.5, 0.2),
                (6., 1.),
                (9.2, 2.1),
                (12.3, 3.8),
                (15.2, 5.3),
                (17., 6.4),
            ]
        } else {
            [
                (0., 0.),
                (3., 1.),
                (5.1, 3.8),
                (6.1, 7.1),
                (8.2, 10.5),
                (11.3, 13.3),
                (15.5, 16.),
            ]
        };
        for j in 0..6 {
            let (x, y) = line[j];
            let (nx, ny) = line[j + 1];
            let flex = 0.94 * (phase - 0.19 * j as f32).sin();
            let z = -0.8 - j as f32 * 0.26;
            let a = at(x, y, z);
            let b = at(nx, ny, z);
            block(a, b, unit * 2.7, unit * 1.6, 3);
            let length = if small {
                [8.1, 11., 11.6, 11.6, 10.1, 8.9][j]
            } else {
                [3.9, 5.8, 7.4, 8.3, 8.0, 7.1][j]
            };
            let angle = if small {
                0.15 + j as f32 * 0.095
            } else {
                0.18 + j as f32 * 0.285
            };
            let dir = pose * vec3(angle.sin(), -angle.cos(), flex * 0.11).normalize();
            for k in 0..3 {
                let v = a.lerp(b, (k as f32 + 0.5) / 3.);
                let v = v - Vec3::Z * (unit * k as f32 * 0.24);
                let arc = Quat::from_rotation_z((k as f32 - 1.) * 0.09);
                let end = v + arc * dir * unit * (length - k as f32 * 0.39);
                block(
                    v,
                    v.lerp(end, 0.74),
                    unit * 2.46,
                    unit * 1.03,
                    if k == 0 { 2 } else { 3 },
                );
                block(
                    v.lerp(end, 0.71),
                    end,
                    unit * 1.66,
                    unit * 0.94,
                    if k == 0 { 3 } else { 4 },
                );
                let tip = v - Vec3::Z * (unit * 0.7);
                block(tip, tip.lerp(end, 0.44), unit * 1.42, unit * 0.84, 4);
            }
            block(
                a + pose * Vec3::Y * unit,
                b + pose * Vec3::Y * unit,
                unit * 0.91,
                unit * 1.02,
                4,
            );
        }
    }
}
