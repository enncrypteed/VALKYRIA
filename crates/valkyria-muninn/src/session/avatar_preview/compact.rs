//! Shoulder wings use narrow spars, three scalloped sails and a delayed outer joint.
use glam::{Vec2, Vec3, vec3};
use valkyria_ui::overlay_ui::wardrobe::Item::{self, *};
use std::sync::OnceLock;

pub(super) fn texture(item: Item) -> &'static [u8] {
    static SKINS: [OnceLock<Vec<u8>>; 5] = [const { OnceLock::new() }; 5];
    SKINS[if item == Obsidian {
        0
    } else {
        item as usize - Pitch as usize
    }]
    .get_or_init(|| {
        let mut pixels = vec![0; 64 * 64 * 4];
        let mut paint = |x: usize, y: usize, color: u32| {
            let p = (y * 64 + x) * 4;
            pixels[p..p + 4].copy_from_slice(&((color << 8) | 255).to_be_bytes());
        };
        for (i, c) in [
            0x050609, 0x15151e, 0x2d2c38, 0x625b78, 0x9ca5c5, 0xe2edff, 0xfffffd, 0x534060,
        ]
        .into_iter()
        .enumerate()
        {
            paint(1, 6 + i, c)
        }
        for side in 0..2 {
            let ivory = item == Fledgling || item == Duplex && side == 1;
            for x in 0..30usize {
                for y in 0..32usize {
                    let fold = x.min(29 - x);
                    let noise = (x * 41 + y * 17 + x * y * 3) % 23;
                    let level = if y >= 30 || fold < 2 {
                        0
                    } else if fold < 5 || y < 5 {
                        1
                    } else if fold < 10 || noise < 4 {
                        2
                    } else {
                        3
                    };
                    let mut c = if ivory {
                        [0x858597, 0xb8bdcf, 0xdbe0eb, 0xf5f2ee]
                    } else {
                        [0x060609, 0x0b0b10, 0x13131b, 0x1b1b25]
                    }[level];
                    if item == Blackout {
                        let d =
                            (y as f32 - 9. - x as f32 * 0.49 - 2. * (x as f32 * 0.24).sin()).abs();
                        c = if noise == 2 && (x + y) % 3 == 0 {
                            0xc6c0ff
                        } else if d < 1.6 && level > 0 {
                            0x865ad4
                        } else if d < 3.3 {
                            0x52318c
                        } else if d < 6. && level > 0 {
                            0x271f59
                        } else {
                            0x0c0a1c
                        };
                        if (x == 12 && y == 16) || (x == 19 && y == 9) || (x == 22 && y == 22) {
                            c = 0xfffaff;
                        }
                    }
                    paint(4 + side * 30 + x, y, c);
                }
            }
        }
        pixels
    })
}

pub(super) fn wings(item: Item, t: f32, mut emit: impl FnMut([Vec3; 4], [Vec2; 4])) {
    let web = item == Gossamer;
    let small = matches!(item, Fledgling | Obsidian);
    let phase = t * if small {
        2.76
    } else if web {
        1.92
    } else {
        2.24
    };
    for side in 0..2 {
        let sign = if side == 0 { -1. } else { 1. };
        let pale = web || item == Fledgling || item == Duplex && side == 1;
        let root = vec3(1.65, -1.7, -1.72);
        let joint = vec3(
            if small { 5.8 } else { 7.1 },
            if small { 1.35 } else { -0.45 } + 0.82 * phase.sin(),
            -4.55,
        );
        let sweep = (phase - 0.58).sin();
        let tips = if small {
            [
                vec3(10., -1., -5.8),
                vec3(10.3, -4.9, -6.8),
                vec3(8.3, -7.3, -7.5),
                vec3(5., -8.6, -7.2),
            ]
        } else {
            [
                vec3(16., -2.7, -7.1),
                vec3(13.7, -5.7, -9.),
                vec3(9.8, -7., -10.4),
                vec3(4., -7.9, -8.4),
            ]
        }
        .map(|mut p| {
            p.y += (phase - 0.43 - 0.046 * p.x).sin() * (p.x - 3.) * 0.21;
            p.z -= sweep * (0.18 + p.x * 0.062);
            p
        });
        let flip = |p: Vec3| vec3(p.x * sign, p.y, p.z);
        let beam = |a: Vec3,
                    b: Vec3,
                    r: f32,
                    end: f32,
                    col: usize,
                    emit: &mut dyn FnMut([Vec3; 4], [Vec2; 4])| {
            let d = (b - a).normalize_or_zero();
            let u = d.cross(Vec3::Y).normalize_or_zero();
            let v = d.cross(u);
            let axes = [u, v, -u, -v];
            for i in 0..4 {
                let j = (i + 1) % 4;
                let uv = Vec2::new(1.5 / 64., (6.5 + (col + [0, 1, 1, 0][i]) as f32) / 64.);
                emit(
                    [
                        a + axes[i] * r,
                        b + axes[i] * end,
                        b + axes[j] * end,
                        a + axes[j] * r,
                    ]
                    .map(flip),
                    [uv; 4],
                );
            }
        };
        let line = if pale { 4 } else { 0 };
        let anchor = vec3(3.55, -1.52, -3.04);
        beam(root, anchor, 0.44, 0.41, line, &mut emit);
        beam(anchor, joint, 0.41, 0.34, line, &mut emit);
        for (i, tip) in tips.iter().enumerate() {
            let w = if i == 0 {
                0.36
            } else if web {
                0.09
            } else {
                0.19
            };
            beam(joint, *tip, w, w * 0.52, line, &mut emit);
        }
        for i in 0..3 {
            let at = |u: f32, v: f32| {
                let sag = 4. * u * (1. - u);
                let p = joint.lerp(tips[i].lerp(tips[i + 1], u), v * (1. - 0.16 * sag * v));
                let p = p + Vec3::Y * (0.24 * v * sag);
                (
                    flip(p),
                    Vec2::new(
                        (4.1 + side as f32 * 30. + 29.8 * u) / 64.,
                        (0.1 + 31.8 * v) / 64.,
                    ),
                )
            };
            for x in 0..6 {
                let a = x as f32 / 6.;
                let b = (x + 1) as f32 / 6.;
                for y in 0..4 {
                    let c = y as f32 / 4.;
                    let d = (y + 1) as f32 / 4.;
                    if web {
                        beam(
                            flip(at(a, d).0),
                            flip(at(b, d).0),
                            0.097,
                            0.097,
                            5,
                            &mut emit,
                        );
                    } else {
                        let q = [at(a, c), at(b, c), at(b, d), at(a, d)];
                        emit(q.map(|q| q.0), q.map(|q| q.1));
                    }
                }
            }
        }
    }
}
