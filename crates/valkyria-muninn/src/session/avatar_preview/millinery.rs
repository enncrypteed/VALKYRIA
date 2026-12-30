//! Hat details in head-local skin pixels. Both the atlas and the live player
//! consume these faces. Thin pixel-art inlays deliberately keep square corners.
use super::{Item, Quat, Vec3, vec3};
use Item::*;

pub(super) fn edge(
    item: Item,
    lo: [f32; 3],
    hi: [f32; 3],
    pose: Quat,
    rgb: [u8; 3],
    emit: &mut impl FnMut([Vec3; 4], [f32; 3]),
) -> bool {
    let [x, y, z] = lo;
    let [r, t, f] = hi;
    let w = r - x;
    let depth = f - z;
    let fraction = match item {
        Wizard | Detour | Egg => 0.225,
        Crown | Headphones => 0.095,
        Axolotl | Sardine => 0.15,
        _ => 0.12,
    };
    if w.min(depth) < 0.95 || t - y < 0.24 {
        return false;
    }
    let cut = (w.min(depth) * fraction).min(1.38);
    let at = |h| {
        [
            (x + cut, z),
            (r - cut, z),
            (r, z + cut),
            (r, f - cut),
            (r - cut, f),
            (x + cut, f),
            (x, f - cut),
            (x, z + cut),
        ]
        .map(|(a, b)| pose * vec3(a, h + 4., b))
    };
    let bottom = at(y);
    let top = at(t);
    let color = |k: f32| rgb.map(|c| (c as f32 * k / 255.).min(1.));
    for (i, k) in [0.83, 0.86, 0.9, 0.97, 1., 0.92, 0.77, 0.74]
        .into_iter()
        .enumerate()
    {
        let j = (i + 1) % 8;
        emit([bottom[i], top[i], top[j], bottom[j]], color(k));
    }
    for ids in [[0, 1, 2, 7], [7, 2, 3, 6], [6, 3, 4, 5]] {
        emit(ids.map(|i| bottom[i]), color(0.65));
        let mut cap = ids.map(|i| top[i]);
        cap.reverse();
        emit(cap, color(1.1));
    }
    true
}

pub(super) fn halo(t: f32, pose: Quat, mut emit: impl FnMut([Vec3; 4], [f32; 3])) {
    let center = vec3(0., 10.42 + 0.21 * (t * 2.15).sin(), 0.);
    let tilt = Quat::from_rotation_z(0.105 + 0.04 * (t * 1.7).sin()) * Quat::from_rotation_x(0.08);
    let at = |p| pose * (center + tilt * p);
    let section = [
        (4.05, -0.23),
        (4.55, -0.23),
        (4.75, -0.12),
        (4.75, 0.12),
        (4.55, 0.25),
        (4.05, 0.25),
        (3.86, 0.1),
        (3.86, -0.1),
    ];
    let ring = |i: usize| {
        let a = i as f32 * std::f32::consts::TAU / 32.;
        section.map(|(r, y)| at(vec3(r * a.cos(), y, r * a.sin())))
    };
    let mut a = ring(0);
    for i in 1..=32 {
        let b = ring(i);
        let glint = (i as f32 * std::f32::consts::TAU / 32. - t * 1.1)
            .cos()
            .max(0.)
            .powi(14);
        for (k, v) in [0.51, 0.69, 0.87, 1., 0.98, 0.87, 0.68, 0.55]
            .into_iter()
            .enumerate()
        {
            let j = (k + 1) % 8;
            let light = (v + 0.22 * glint).min(1.);
            emit(
                [a[k], a[j], b[j], b[k]],
                [1., 0.44 + 0.54 * light, 0.12 + 0.69 * light],
            );
        }
        a = b;
    }
    for (i, (x, y, z)) in [(-3.1, 0.73, 3.55), (2.6, -0.55, 3.95), (4.7, 0.58, -0.65)]
        .into_iter()
        .enumerate()
    {
        let size = 0.66 + 0.26 * (t * 2.8 + 2.1 * i as f32).sin();
        for sign in [-1., 1.] {
            let p = vec3(x, y, z);
            let u = Vec3::X * size * sign;
            let v = Vec3::Y * size * 1.25 * sign;
            for (l, r) in [(u, v), (v, -u)] {
                let q = [p, p + l, p + (l + r) * 0.20, p + r].map(at);
                emit(q, [1., 1., 0.92]);
                emit([q[3], q[2], q[1], q[0]], [1., 1., 0.92]);
            }
        }
    }
}
