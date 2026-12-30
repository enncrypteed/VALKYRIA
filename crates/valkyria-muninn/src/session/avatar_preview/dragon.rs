//! Duskwing. All lengths are skin pixels. The three sails share the same
//! articulated spars in the fitting room, thumbnails and world mesh.
use glam::{Quat, Vec2, Vec3, vec3};
use std::sync::OnceLock;
type Emit<'a> = dyn FnMut([Vec3; 4], [Vec2; 4]) + 'a;

const BONE: [u32; 12] = [
    0x110e21, 0x211836, 0x3e3057, 0x665281, 0xad8db0, 0x894026, 0xe88e44, 0xffdb87, 0xfff3cf,
    0x0c4653, 0x23dad4, 0xc0fff0,
];

pub(super) fn texture() -> &'static [u8] {
    static ART: OnceLock<Vec<u8>> = OnceLock::new();
    ART.get_or_init(|| {
        let mut img = vec![0; 64 * 64 * 4];
        let mut paint = |x: usize, y: usize, color: u32| {
            let k = (y * 64 + x) * 4;
            img[k..k + 4].copy_from_slice(&((color << 8) | 255).to_be_bytes());
        };
        for (i, c) in BONE.into_iter().enumerate() {
            paint(1, 5 + i, c);
        }
        // Indigo at the wrist, peacock blue across the membrane, luminous
        // sea-green threads along the scalloped lower edge.
        let ramp = [
            0x110e25, 0x201944, 0x282563, 0x2a397c, 0x17538b, 0x117d98, 0x12aaac, 0x5cdec9,
            0xc1ffdf,
        ];
        for panel in 0..3 {
            for y in 0..32usize {
                for x in 0..20usize {
                    let edge = x.min(19 - x);
                    let fold = [0, 1, 1, 2, 2, 2, 2, 2, 1, 1, 0, 0, 0, 1, 1, 2, 2, 1, 1, 0][x];
                    let mut tone = (y * 4 / 30 + fold + usize::from(panel == 0)).min(7);
                    if edge == 0 || y < 3 {
                        tone = 1;
                    } else if y == 31 {
                        tone = 0;
                    } else if y == 30 {
                        tone = 3;
                    } else if y == 29 || (y == 28 && (x + panel) % 5 < 3) {
                        tone = 7;
                    } else if (x == 4 || x == 14) && (9..27).contains(&y) {
                        tone = (tone + 1).min(7);
                    } else if y > 22 && (x * 7 + y * 13 + panel * 3) % 17 == 0 {
                        tone = 6;
                    }
                    paint(4 + panel * 20 + x, y, ramp[tone]);
                }
            }
            for (x, y) in [
                [(7, 18), (14, 11), (13, 24)],
                [(13, 16), (5, 23), (8, 9)],
                [(9, 21), (14, 26), (5, 16)],
            ][panel]
            {
                let x = 4 + 20 * panel + x;
                paint(x, y, ramp[8]);
                if y == 18 || y == 16 || y == 21 {
                    for (a, b) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                        paint(a, b, ramp[7]);
                    }
                }
            }
        }
        img
    })
}

fn pigment(i: usize) -> [Vec2; 4] {
    [Vec2::new(1.5 / 64., (5.5 + i as f32) / 64.); 4]
}

// Tapered, bevelled spar with different values on its four facets.
fn spar(a: Vec3, b: Vec3, r: f32, s: f32, colors: [usize; 4], emit: &mut Emit<'_>) {
    let axis = (b - a).normalize_or_zero();
    let across = axis.cross(Vec3::Z).normalize_or_zero();
    let deep = axis.cross(across);
    let dirs = [across, deep, -across, -deep];
    let begin = dirs.map(|v| a + v * r);
    let end = dirs.map(|v| b + v * s);
    for k in 0..4 {
        let j = (k + 1) % 4;
        emit([begin[k], begin[j], end[j], end[k]], pigment(colors[k]));
    }
    emit(begin, pigment(colors[0]));
    emit(end, pigment(colors[2]));
}

pub(super) fn wings(t: f32, mut emit: impl FnMut([Vec3; 4], [Vec2; 4])) {
    let phase = t * 2.35;
    let beat = phase.sin() + 0.105 * (2. * phase).sin();
    let follow = (phase - 0.86).sin();
    for sign in [-1., 1.] {
        let mut out = |p: [Vec3; 4], uv| emit(p.map(|v| vec3(v.x * sign, v.y, v.z)), uv);
        let root = vec3(2., -2., -1.6);
        let hinge = vec3(5.6, -3.3, -4.5);
        let sweep = Quat::from_rotation_y(0.35 + 0.19 * beat) * Quat::from_rotation_z(0.08 * beat);
        let wrist = hinge + sweep * vec3(4.2, 11.3, -0.5);
        let fan = sweep
            * Quat::from_rotation_y(0.13 + 0.22 * follow)
            * Quat::from_rotation_z(0.10 * follow);
        let tips = [
            vec3(10., -5., -1.5),
            vec3(10.3, -13.7, -2.),
            vec3(5.9, -19.5, -1.),
            vec3(-1.6, -21.5, 0.),
        ]
        .map(|p| wrist + fan * p);
        let elbow = hinge + sweep * vec3(1., 6.5, -0.3);
        // The wrist leads the outer knuckles. Each spar has a distinct bend.
        let bend = |i: usize, v: f32| {
            let p = wrist.lerp(tips[i], v);
            let lift = 4. * v * (1. - v);
            p + fan * vec3([1.2, 1.9, 1.35, -0.6][i], 1.3, 0.65 + 0.5 * follow) * lift
        };
        for i in 0..3 {
            let at = |u: f32, v: f32| {
                let scallop = 4. * u * (1. - u);
                let d = v * (1. - scallop * 0.19 * v * v);
                let p = bend(i, d).lerp(bend(i + 1, d), u);
                (
                    p + fan * Vec3::Z * (scallop * d * (0.8 + 0.35 * follow)),
                    Vec2::new(
                        (4.1 + 20. * i as f32 + 19.8 * u) / 64.,
                        (0.1 + 31.8 * v) / 64.,
                    ),
                )
            };
            for y in 0..8 {
                for x in 0..6 {
                    let a = x as f32 / 6.;
                    let b = y as f32 / 8.;
                    let c = (x + 1) as f32 / 6.;
                    let d = (y + 1) as f32 / 8.;
                    let q = [at(a, b), at(c, b), at(c, d), at(a, d)];
                    out(q.map(|q| q.0), q.map(|q| q.1));
                }
            }
        }
        let bone = [3, 2, 0, 1];
        let gold = [8, 7, 5, 6];
        spar(root, hinge, 1.05, 0.77, bone, &mut out);
        spar(root, root.lerp(hinge, 0.23), 1.18, 1.12, gold, &mut out);
        spar(hinge, elbow, 0.85, 0.67, bone, &mut out);
        spar(elbow, wrist, 0.72, 0.97, bone, &mut out);
        for i in 0..4 {
            let width = if i == 0 { 0.92 } else { 0.56 };
            for j in 0..8 {
                let a = j as f32 / 8.;
                let b = (j + 1) as f32 / 8.;
                spar(
                    bend(i, a),
                    bend(i, b),
                    width * (1. - 0.66 * a),
                    width * (1. - 0.66 * b),
                    bone,
                    &mut out,
                );
            }
            let end = tips[i];
            spar(
                end,
                end + (end - bend(i, 0.85)).normalize() * 1.7,
                0.38,
                0.025,
                gold,
                &mut out,
            );
        }
        let horn = wrist + sweep * vec3(0.4, 1.9, 0.);
        spar(wrist, horn, 1.1, 0.72, gold, &mut out);
        spar(
            horn,
            horn + sweep * vec3(1.35, 1.7, -0.3),
            0.73,
            0.04,
            [8, 7, 6, 7],
            &mut out,
        );
        for (center, r) in [(wrist, 1.45), (hinge, 0.94)] {
            let y = Vec3::Y * r;
            spar(center - y, center, 0.14, r, gold, &mut out);
            spar(center, center + y, r, 0.14, gold, &mut out);
            for z in [-1., 1.] {
                let mount = center + Vec3::Z * z * r * 0.83;
                spar(
                    mount - y * 0.65,
                    mount,
                    0.05,
                    0.65 * r,
                    [11, 10, 9, 10],
                    &mut out,
                );
                spar(
                    mount,
                    mount + y * 0.65,
                    0.65 * r,
                    0.05,
                    [11, 10, 9, 10],
                    &mut out,
                );
            }
        }
    }
}
