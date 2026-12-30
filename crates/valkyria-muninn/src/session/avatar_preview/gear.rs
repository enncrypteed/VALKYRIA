//! Solid accessories in skin pixels. Coordinates are relative to the neck.
//! The same shaded faces feed the wardrobe portrait, tiles and world mesh.
use glam::{Quat, Vec3, vec3};
use valkyria_ui::overlay_ui::wardrobe::Item::{self, *};

#[path = "coupe.rs"]
mod coupe;
#[path = "monochrome.rs"]
mod monochrome;
#[path = "silver.rs"]
mod silver;

struct Model<F> {
    emit: F,
    rotation: Quat,
    origin: Vec3,
}
impl<F: FnMut([Vec3; 4], [f32; 3])> Model<F> {
    fn pivot(&mut self, origin: Vec3, rotation: Quat) {
        self.origin = origin;
        self.rotation = rotation;
    }
    fn quad(&mut self, p: [Vec3; 4], color: u32, gain: f32) {
        let [_, r, g, b] = color.to_be_bytes();
        (self.emit)(
            p.map(|v| self.origin + self.rotation * v),
            [r, g, b].map(|c| (gain * c as f32 / 255.).min(1.)),
        );
    }
    // Each finger bends in three dimensions. Neighbouring sails sample the
    // same finger positions so the membrane cannot separate during a flap.
    fn nocturne(&mut self, time: f32) {
        let phase = time * 2.15;
        let bone = |model: &mut Self, a: Vec3, b: Vec3, r: f32, s: f32| {
            let axis = (b - a).normalize_or_zero();
            let tangent = axis.cross(Vec3::Z).normalize_or_zero();
            let normal = axis.cross(tangent);
            let dir = [tangent, normal, -tangent, -normal];
            for i in 0..4 {
                let j = (i + 1) % 4;
                let p = [
                    a + dir[i] * r,
                    a + dir[j] * r,
                    b + dir[j] * s,
                    b + dir[i] * s,
                ];
                model.quad(p, [0x15151a, 0x0b0b0f, 0x242429, 0x38383c][i], 1.);
            }
        };
        for sign in [-1., 1.] {
            let at = |x, y, z| vec3(sign * x, y, z);
            let base = at(1.65, -2.5, -1.84);
            let elbow = at(4.15, -3.15, -4.05);
            let turn = Quat::from_rotation_y(
                sign * (0.39 + 0.227 * (phase.sin() + 0.115 * (2. * phase).sin())),
            ) * Quat::from_rotation_z(sign * 0.13 * (phase - 0.25).sin());
            let wrist = elbow + turn * at(6.65, 7.15, -0.65);
            let sweep = turn
                * Quat::from_rotation_y(sign * 0.18 * (phase - 0.75).sin())
                * Quat::from_rotation_z(sign * 0.09 * (phase - 0.63).sin());
            let tips = [
                wrist + sweep * at(10.3, 1.4, -1.7),
                wrist + sweep * at(10.1, -7.72, -2.2),
                wrist + sweep * at(5.9, -14.2, -1.4),
                wrist + sweep * at(-1.6, -16.2, -0.76),
                elbow + turn * at(-0.88, -4.2, -0.3),
                elbow,
            ];
            let finger = |i: usize, v: f32| {
                let arc = 4. * v * (1. - v);
                let lag = 0.55 * (phase - 1.15 * v).sin();
                wrist.lerp(tips[i], v)
                    + sweep
                        * at(
                            [0.2, 0.82, 1.05, 0.63, -0.34, -0.72][i],
                            [-0.69, 1.54, 1.08, 0.32, -0.63, 0.94][i],
                            lag - 0.45,
                        )
                        * arc
            };
            for i in 0..5 {
                let point = |u: f32, v: f32| {
                    let arch = 4. * u * (1. - u);
                    let d = v * (1. - arch * v * v * [0.24, 0.224, 0.202, 0.21, 0.08][i]);
                    finger(i, d).lerp(finger(i + 1, d), u)
                        + sweep * Vec3::Z * (arch * d * (0.92 + 0.17 * (phase - 0.45).sin()))
                };
                for y in 0..9 {
                    for x in 0..7 {
                        let u = x as f32 / 7.;
                        let v = y as f32 / 9.;
                        let a = u + 1. / 7.;
                        let b = v + 1. / 9.;
                        let p = [point(u, v), point(a, v), point(a, b), point(u, b)];
                        let grain = ((x * 7 + y * 13 + i * 5) % 11) as f32 * 0.011;
                        let shade = [0.58, 0.78, 0.88, 0.95, 0.93, 0.78, 0.62][x]
                            * (0.68 + 0.38 * v + grain);
                        let col = if y == 8 {
                            0x171719
                        } else {
                            [0x41414a, 0x353540, 0x32323b, 0x2a2a35, 0x25252d][i]
                        };
                        self.quad(p, col, shade);
                        self.quad([p[3], p[2], p[1], p[0]], col, shade);
                    }
                }
            }
            for i in 0..6 {
                let width = if i == 5 {
                    0.87
                } else if i == 0 {
                    0.57
                } else {
                    0.38
                };
                for k in 0..7 {
                    let u = k as f32 / 7.;
                    let v = (k + 1) as f32 / 7.;
                    let taper = |d: f32| width * (1. - 0.74 * d);
                    bone(self, finger(i, u), finger(i, v), taper(u), taper(v));
                }
                if i < 5 {
                    let end = finger(i, 1.);
                    bone(self, end, end + (end - finger(i, 0.9)) * 0.54, 0.15, 0.008);
                }
            }
            bone(self, base, elbow, 0.75, 0.87);
            let claw = wrist + sweep * at(0.82, 1.89, -0.1);
            bone(self, wrist, claw, 1., 0.63);
            bone(self, claw, claw + sweep * at(1.94, 1.11, -0.2), 0.65, 0.018);
            for k in [0.26, 0.55] {
                let p = finger(5, k);
                bone(self, p, p + sweep * at(-0.36, 1.9, -0.17), 0.54, 0.018);
            }
        }
    }
    // Hardware on the side gussets, visible at the three-quarter angle.
    fn trim_pack(&mut self, canvas: u32, thread: u32, z: f32) {
        for s in [-1., 1.] {
            self.shell(
                3.79 * s - 0.46,
                -10.65,
                z + 0.38,
                0.92,
                3.8,
                2.5,
                0.3,
                canvas,
            );
            self.block(3.81 * s - 0.47, -7.42, z + 0.31, 0.94, 0.33, 2.64, thread);
            for k in 0..5 {
                self.block(
                    4.23 * s - 0.06,
                    -10.09 + k as f32 * 0.48,
                    z + 0.79,
                    0.12,
                    0.23,
                    0.13,
                    thread,
                );
            }
        }
        self.shell(-1.48, -2.68, -4.24, 2.96, 1.1, 0.74, 0.32, canvas);
        self.block(-0.94, -2.42, -4.26, 1.88, 0.43, 0.08, thread);
    }
    // Chamfer the corners and roll the edge of a hard case or fabric panel.
    #[allow(clippy::too_many_arguments)]
    fn shell(&mut self, x: f32, y: f32, z: f32, w: f32, h: f32, d: f32, r: f32, c: u32) {
        let ring = |inset: f32, depth: f32| {
            let l = x + inset;
            let b = y + inset;
            let t = y + h - inset;
            let e = x + w - inset;
            let k = r - inset * 0.5;
            [
                (l + k, b),
                (e - k, b),
                (e, b + k),
                (e, t - k),
                (e - k, t),
                (l + k, t),
                (l, t - k),
                (l, b + k),
            ]
            .map(|(px, py)| vec3(px, py, z + depth))
        };
        let edge = (r * 0.53).min(d * 0.42);
        let rings = [
            ring(edge, 0.),
            ring(0., edge),
            ring(0., d - edge),
            ring(edge, d),
        ];
        for j in 0..3 {
            for i in 0..8 {
                let k = (i + 1) % 8;
                let gain = [0.6, 0.73, 0.87, 1.01, 1.14, 1.06, 0.8, 0.64][i];
                self.quad(
                    [rings[j][i], rings[j][k], rings[j + 1][k], rings[j + 1][i]],
                    c,
                    if j == 1 { gain } else { 0.25 + gain * 0.77 },
                );
            }
        }
        for face in [[0, 1, 2, 7], [7, 2, 3, 6], [6, 3, 4, 5]] {
            let mut p = face.map(|i| rings[0][i]);
            p.reverse();
            self.quad(p, c, 1.);
            self.quad(face.map(|i| rings[3][i]), c, 0.89);
        }
    }
    fn wheel(&mut self, x: f32, y: f32, z: f32, r: f32, w: f32, c: u32) {
        let at = |i: usize, side: f32, scale: f32| {
            let angle = i as f32 * std::f32::consts::TAU / 12.;
            vec3(
                x + side * w * 0.5,
                y + r * scale * angle.cos(),
                z + r * scale * angle.sin(),
            )
        };
        for i in 0..12 {
            let j = (i + 1) % 12;
            self.quad(
                [at(i, -1., 1.), at(j, -1., 1.), at(j, 1., 1.), at(i, 1., 1.)],
                c,
                0.85 + 0.2 * (i as f32 * 0.52).cos(),
            );
            for a in [-1., 1.] {
                let mut p = [at(i, a, 1.), at(j, a, 1.), at(j, a, 0.38), at(i, a, 0.38)];
                if a < 0. {
                    p.reverse();
                }
                self.quad(p, c, 0.89);
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn block(&mut self, x: f32, y: f32, z: f32, w: f32, h: f32, d: f32, color: u32) {
        let v: [Vec3; 8] = std::array::from_fn(|i| {
            let p = vec3(
                x + if i & 1 != 0 { w } else { 0. },
                y + if i & 2 != 0 { h } else { 0. },
                z + if i & 4 != 0 { d } else { 0. },
            );
            self.origin + self.rotation * p
        });
        let [_, r, g, b] = color.to_be_bytes();
        for (face, gain) in [
            ([4, 5, 7, 6], 0.94),
            ([1, 0, 2, 3], 1.),
            ([0, 4, 6, 2], 0.8),
            ([5, 1, 3, 7], 0.87),
            ([6, 7, 3, 2], 1.1),
            ([0, 1, 5, 4], 0.64),
        ] {
            (self.emit)(
                face.map(|i| v[i]),
                [r, g, b].map(|c| (c as f32 * gain / 255.).min(1.)),
            );
        }
    }
}
pub(crate) fn faces(item: Item, t: f32, mut emit: impl FnMut([Vec3; 4], [f32; 3])) {
    // Measured from the inner gusset, in skin pixels. Keep these translations
    // outside local pivots so moving decorations travel with the entire pack.
    let inset = match item {
        PandaPack => -0.10,
        PenguinBag => -0.09,
        BunnyPack => 0.15,
        TrailPack => 0.16,
        TapePlayer => -0.05,
        Parasol => 0.16,
        _ => 0.,
    };
    let emit = |points: [Vec3; 4], color| {
        let points = if inset != 0. {
            points.map(|p| p + Vec3::Z * inset)
        } else {
            points
        };
        emit(points, color)
    };
    let mut m = Model {
        emit,
        origin: Vec3::ZERO,
        rotation: Quat::IDENTITY,
    };
    let ink = 0x141418;
    let cream = 0xfff4dd;
    let gold = if item == Rotor { 0xb7b8bf } else { 0xc59250 };
    let steel = 0xabbad2;
    let rose = 0xd9989f;
    let red = 0x26262a;
    let mint = 0xb9bec5;
    let pair = [-1., 1.];
    match item {
        BunnyPack => {
            // Piped canvas shell, zip pocket and rabbit flap.
            m.trim_pack(0xd9989f, 0xffe6d9, -5.7);
            m.shell(-3.85, -11.32, -5.7, 7.7, 8.94, 3.55, 0.96, 0xa96970);
            m.shell(-3.66, -11.04, -6., 7.32, 8.44, 2.4, 0.88, rose);
            m.shell(-3.19, -10.84, -6.8, 6.38, 2.9, 1.21, 0.48, 0xe8aeb0);
            m.block(-2.87, -9.02, -6.93, 5.74, 0.19, 0.17, 0xab486e);
            for i in 0..14 {
                m.block(-2.74 + i as f32 * 0.39, -8.99, -7., 0.22, 0.16, 0.08, cream);
                m.block(
                    -2.74 + i as f32 * 0.39,
                    -10.51,
                    -6.88,
                    0.25,
                    0.11,
                    0.12,
                    0xffdfce,
                );
            }
            m.shell(1.34, -10.02, -7.16, 0.77, 1.24, 0.3, 0.2, gold);
            m.block(1.56, -9.83, -7.19, 0.33, 0.35, 0.06, 0xb0553f);
            m.shell(-3.66, -8.25, -6.38, 7.32, 5.68, 1.91, 1.2, 0xe8c5bb);
            m.shell(-3.53, -7.92, -6.66, 7.06, 5.23, 1.58, 1.22, cream);
            m.shell(-1.09, -7.13, -6.89, 2.18, 1.42, 0.46, 0.48, 0xfff9f1);
            // Strawberry bow with a bright knot.
            for a in pair {
                m.shell(
                    2.24 + a * 0.61 - 0.44,
                    -4.12,
                    -6.94,
                    0.88,
                    1.12,
                    0.64,
                    0.21,
                    0xe95178,
                );
                m.block(2.12 + a * 0.59, -3.84, -7., 0.25, 0.49, 0.14, 0xab345b);
            }
            m.shell(1.89, -3.89, -7.17, 0.7, 0.74, 0.7, 0.19, 0xff91a9);
            for a in pair {
                m.block(a * 3.86 - 0.42, -10., -5., 0.84, 3., 2.34, 0xfda6bd);
                m.block(a * 1.52 - 0.36, -5.97, -6.82, 0.72, 1.1, 0.24, 0x462e43);
                m.block(a * 2.35 - 0.54, -6.47, -6.77, 1.08, 0.56, 0.17, rose);
                m.block(a * 1.52 - 0.23, -5.27, -6.89, 0.26, 0.29, 0.1, 0xffffff);
            }
            m.block(-0.4, -6.3, -7.02, 0.8, 0.49, 0.4, 0xba5668);
            m.block(-0.12, -6.7, -6.98, 0.24, 0.55, 0.24, 0x623343);
            for a in pair {
                m.pivot(
                    vec3(a * 1.88, -3.39, -5.21),
                    Quat::from_rotation_z(-a * (0.14 + 0.07 * (t * 2.5).sin())),
                );
                let h = if a < 0. { 4.7 } else { 4. };
                m.shell(-1., 0., -0.75, 2., h + 0.48, 1.52, 0.74, cream);
                m.shell(-0.55, 0.6, -0.87, 1.1, h - 0.48, 0.36, 0.44, 0xf38bac);
                m.block(-0.33, 0.8, -0.91, 0.47, h - 1.09, 0.13, 0xffb7ca);
            }
        }
        TrailPack => {
            m.trim_pack(0x653f2d, 0xc49863, -5.96);
            let leather = 0x793f2a;
            m.shell(-3.8, -11.25, -5.96, 7.6, 9., 3.8, 0.79, 0x2d372e);
            m.block(-3.9, -11.48, -6.08, 7.8, 1., 3.9, leather);
            m.shell(-3.95, -5.56, -6.5, 7.9, 3.18, 2., 0.72, 0x556249);
            m.shell(-2.85, -10.3, -7.22, 5.7, 3.52, 1.45, 0.49, 0x825944);
            m.shell(-2.97, -8.18, -7.45, 5.94, 1.49, 1.32, 0.39, 0xaa784b);
            m.block(-0.45, -8.85, -7.55, 0.9, 1.56, 0.36, leather);
            m.block(-0.28, -8.52, -7.76, 0.56, 0.58, 0.26, gold);
            // Sewn mountain patch and leather binding.
            m.shell(-1.59, -5.26, -6.64, 3.18, 2.25, 0.46, 0.48, 0x163446);
            for (i, h) in [0.4, 0.82, 1.28, 0.71, 1., 0.55].into_iter().enumerate() {
                m.block(
                    -1.22 + i as f32 * 0.4,
                    -4.98,
                    -6.72,
                    0.41,
                    h,
                    0.12,
                    if i == 2 { cream } else { 0x5dc4be },
                );
            }
            m.block(0.36, -3.93, -6.76, 0.51, 0.51, 0.18, gold);
            for i in 0..12 {
                m.block(
                    -2.67 + i as f32 * 0.46,
                    -7.97,
                    -7.51,
                    0.28,
                    0.13,
                    0.1,
                    cream,
                );
            }
            for a in pair {
                for y in [-9.88, -9.47, -9.06] {
                    m.block(a * 1.94 - 0.37, y, -7.27, 0.74, 0.18, 0.11, 0x924329);
                }
                m.block(a * 2.42 - 0.13, -5.84, -7., 0.26, 0.7, 0.27, 0xffffac);
            }
            // Rolled bedroll and brass loops.
            m.block(-4.85, -2.62, -6.18, 9.7, 2.32, 2.6, 0xa58b68);
            m.block(-4.94, -2.22, -6.42, 9.88, 1.52, 3.08, 0xb39974);
            for a in pair {
                m.block(a * 2.45 - 0.43, -6.26, -6.66, 0.86, 6.1, 3.5, leather);
                m.block(a * 2.45 - 0.65, -5.72, -6.84, 1.3, 1., 0.22, gold);
                m.block(a * 2.45 - 0.36, -5.45, -6.94, 0.72, 0.46, 0.2, leather);
                m.block(a * 4.18 - 0.65, -10.42, -5.37, 1.3, 3.7, 2.54, 0x576453);
            }
            m.block(-4.59, -6.93, -4.76, 0.84, 1.85, 1.45, 0xbce7ea);
            m.block(-4.68, -5.26, -4.87, 1., 0.65, 1.65, 0xe3492c);
            m.block(3.96, -6.8, -4.92, 0.94, 3.45, 1.4, cream);
        }
        Kickflip => {
            m.pivot(
                vec3(0., -6.9, -2.64),
                Quat::from_rotation_z(0.86) * Quat::from_rotation_x(-0.05),
            );
            m.shell(-2.52, -9.6, -0.38, 5.04, 19.2, 0.58, 1.37, 0x80654c);
            m.shell(-2.43, -9.48, -0.49, 4.86, 18.96, 0.23, 1.34, ink);
            for a in pair {
                let y = a * 6.14;
                m.block(-0.87, y - 1., -0.89, 1.74, 2., 0.49, 0x48576a);
                m.block(-2.32, y - 0.23, -1.34, 4.64, 0.46, 0.57, steel);
                m.block(-0.42, y - 0.48, -1.47, 0.84, 0.96, 0.44, 0xe2edff);
                m.block(-0.22, y - 0.24, -1.53, 0.44, 0.48, 0.17, 0x465577);
                for b in pair {
                    m.wheel(b * 2.02, y, -1.38, 0.82, 1., cream);
                    m.wheel(b * 2.02, y, -1.38, 0.842, 0.39, mint);
                    for q in pair {
                        m.block(
                            b * 0.61 - 0.12,
                            y + q * 0.71 - 0.12,
                            -0.97,
                            0.24,
                            0.24,
                            0.13,
                            cream,
                        );
                    }
                }
                for j in 0..2 {
                    for i in 0..6 {
                        if (i + j) % 2 == 0 {
                            m.block(
                                -1.92 + i as f32 * 0.64,
                                a * (7.58 + j as f32 * 0.64) - 0.32,
                                -0.55,
                                0.64,
                                0.64,
                                0.1,
                                if a > 0. { mint } else { 0xefeeea },
                            );
                        }
                    }
                }
            }
            // Edge laminations, recessed truck pads and rivets.
            for sign in pair {
                m.block(sign * 2.50 - 0.045, -8.12, -0.23, 0.09, 16.24, 0.12, cream);
                for y in [-4.6, 4.6] {
                    m.block(sign * 1.72 - 0.14, y, -0.6, 0.28, 0.28, 0.14, steel);
                }
            }
            // Stair-stepped lightning screen print.
            for (i, (x, w)) in [
                (-0.1, 1.95),
                (-0.65, 2.),
                (-1.17, 2.),
                (-1.73, 2.),
                (-2., 3.97),
                (-0.35, 2.),
                (-0.82, 1.85),
                (-1.18, 1.45),
                (-1.6, 1.),
            ]
            .into_iter()
            .enumerate()
            {
                m.block(
                    x,
                    3.64 - i as f32 * 0.91,
                    -0.58,
                    w,
                    0.92,
                    0.14,
                    if i < 5 { mint } else { 0xffffff },
                );
            }
        }
        Amp => {
            m.pivot(
                vec3(0.22, -6.72, -3.25),
                Quat::from_rotation_x(0.09)
                    * Quat::from_rotation_z(0.76)
                    * Quat::from_rotation_x(-0.105),
            );
            // Double-cut guitar, ivory pickguard, pickups, frets and tuners.
            m.block(-3., -9., -0.64, 6., 6.2, 1.6, 0x101014);
            m.shell(-3.8, -8.15, -0.78, 7.6, 4.11, 1.56, 1.31, red);
            m.shell(-2.44, -9.26, -0.79, 4.88, 6.9, 1.36, 0.84, red);
            m.shell(-3.11, -4.42, -0.72, 6.22, 2.94, 1.57, 0.71, red);
            m.shell(-3.23, -1.6, -0.69, 1.4, 2.44, 1.42, 0.55, red);
            m.shell(2., -1.6, -0.69, 1.27, 1.54, 1.46, 0.46, red);
            m.shell(-1.93, -7.18, -0.93, 3.86, 5.58, 0.35, 0.95, cream);
            m.block(-2.6, -5.94, -0.92, 1., 3.5, 0.29, cream);
            m.block(-0.89, -2.4, -0.99, 1.78, 11.3, 1.03, 0x362134);
            for fret in [3, 5, 7, 9] {
                m.block(
                    -0.12,
                    -2.16 + fret as f32 * 0.96,
                    -1.13,
                    0.24,
                    0.24,
                    0.13,
                    cream,
                );
            }
            for i in 0..11 {
                m.block(
                    -0.86,
                    -1.76 + i as f32 * 0.96,
                    -1.1,
                    1.72,
                    0.13,
                    0.16,
                    steel,
                );
            }
            m.shell(-1., 8.81, -0.83, 2., 3.24, 0.93, 0.48, 0xb89362);
            for a in pair {
                for y in [9.18, 10.23, 11.28] {
                    m.block(a * 1.16 - 0.3, y, -0.7, 0.6, 0.56, 0.6, steel);
                }
            }
            for y in [-7.1, -5.42, -3.66] {
                m.block(-1.25, y, -1.11, 2.5, 0.69, 0.23, ink);
            }
            for i in 0..6 {
                m.block(
                    -0.68 + i as f32 * 0.26,
                    -7.28,
                    -1.31,
                    0.065,
                    17.1,
                    0.08,
                    steel,
                );
                m.block(-0.78 + i as f32 * 0.27, -7., -1.24, 0.19, 0.5, 0.13, gold);
            }
            for y in [-7.52, -6.34] {
                m.block(-2.86, y, -1., 0.6, 0.65, 0.37, gold);
            }
        }
        NightBlade => {
            m.pivot(
                vec3(0.03, -6.15, -3.62),
                Quat::from_rotation_z(0.70) * Quat::from_rotation_x(-0.156),
            );
            // Stepped lacquer sheath with a pale cutting edge.
            for (x, y) in [(0.752, -9.9), (0.752, -9.41), (0., 1.18), (0., 1.68)] {
                m.block(x - 0.71, y, -0.69, 1.45, 0.17, 0.19, gold);
            }
            for i in 0..5 {
                let y = 4. - i as f32 * 3.13;
                let x = 0.047 * (i * i) as f32;
                m.block(x - 0.72, y - 3.13, -0.57, 1.44, 3.15, 1.14, ink);
                m.block(x - 0.54, y - 3.13, -0.62, 0.82, 3.15, 0.1, 0x36343c);
                m.block(x - 0.72, y - 3.13, -0.66, 0.23, 3.15, 0.16, 0xc0eaff);
            }
            m.block(0.1, -12.1, -0.62, 1.4, 0.68, 1.24, gold);
            m.shell(-2., 3.84, -1.34, 4., 0.58, 2.68, 0.27, gold);
            m.block(-0.61, 4.42, -0.55, 1.22, 5.84, 1.1, ink);
            for i in 0..4 {
                let y = 4.78 + i as f32 * 1.32;
                m.block(-0.23, y, -0.64, 0.46, 0.84, 1.28, 0xece7df);
                m.block(-0.44, y + 0.22, -0.66, 0.88, 0.4, 1.32, 0xece7df);
            }
            for j in 0..4 {
                let y = 4.8 + j as f32 * 1.32;
                for a in pair {
                    m.block(a * 0.51 - 0.14, y - 0.38, -0.63, 0.28, 0.34, 1.26, 0x8c2c32);
                }
                m.block(
                    -0.74,
                    2.76 - j as f32 * 0.52,
                    -0.69,
                    1.48,
                    0.24,
                    1.38,
                    if j == 0 { gold } else { 0x97333c },
                );
            }
            m.block(-0.68, 10.22, -0.65, 1.36, 0.61, 1.3, gold);
            for (x, y) in [
                (0.8, 2.8),
                (1.2, 2.4),
                (1.6, 2.),
                (2., 1.4),
                (2.3, 0.8),
                (2.44, 0.2),
            ] {
                m.block(x, y, -0.64, 0.55, 0.83, 0.58, 0x851d29);
            }
            m.block(2.22, -1.32, -0.79, 1., 1.64, 0.98, 0xb93138);
        }
        Reaper => {
            m.pivot(
                vec3(-0.06, -6.24, -3.88),
                Quat::from_rotation_z(-0.63) * Quat::from_rotation_x(-0.199),
            );
            m.block(-0.58, -11., -0.5, 1.16, 21., 1., 0x211e21);
            m.block(0.14, -10.65, -0.6, 0.26, 20.2, 0.14, 0x614f49);
            for i in 0..6 {
                m.block(
                    -0.69,
                    -5. + i as f32 * 1.3,
                    -0.64,
                    1.38,
                    0.6,
                    1.28,
                    0x4c3a32,
                );
            }
            for y in [-5.37, 2.52, 7.33] {
                m.shell(-0.72, y, -0.71, 1.44, 0.36, 1.42, 0.14, steel);
            }
            m.block(-0.74, -11.6, -0.66, 1.48, 1., 1.32, steel);
            for (i, h) in [2., 2.8, 3.24, 3.28, 3.14, 3.06, 2.78, 2.48, 1.91, 1.42, 0.9]
                .into_iter()
                .enumerate()
            {
                let x = i as f32 - 1.6;
                let y = 9.4 - 0.062 * x * x;
                m.block(x, y - h, -0.4, 1.01, h, 0.8, 0x797d82);
                m.block(x, y - h, -0.45, 1.01, 0.62, 0.9, 0xe0f9ff);
                if h > 1.3 {
                    m.block(x, y - 0.52, -0.46, 1.01, 0.52, 0.92, 0x323234);
                }
            }
            for i in 0..6 {
                let x = 0.3 + i as f32 * 1.17;
                let y = 8.04 - 0.06 * x * x;
                m.block(x, y, -0.5, 0.68, 0.28, 0.99, 0xb7d2ef);
            }
            for j in 0..3 {
                m.block(
                    -0.69,
                    4.18 + j as f32 * 0.48,
                    -0.67,
                    1.38,
                    0.22,
                    1.34,
                    0x968473,
                );
            }
            m.block(-1.43, 6.45, -0.96, 2.86, 2.47, 1.92, ink);
            m.block(-0.81, 6.82, -1.11, 1.62, 1.7, 2.22, 0x4a4b50);
            m.block(-0.45, 7.27, -1.18, 0.9, 0.79, 2.36, 0xd3c5a6);
        }
        Rotor => {
            // Four cotton panels, turned-up brim, bearing and balanced twin blades.
            let blue = 0x37373b;
            for (x, z, c) in [
                (-4.57, -4.57, red),
                (0., -4.57, blue),
                (-4.57, 0., 0x16161b),
                (0., 0., gold),
            ] {
                m.block(x, 7.13, z, 4.57, 1.89, 4.57, c);
                m.block(x * 0.84, 9.02, z * 0.84, 3.84, 0.77, 3.84, c);
                m.block(x * 0.59, 9.79, z * 0.59, 2.697, 0.48, 2.697, c);
            }
            m.block(-4.62, 7., -4.62, 9.24, 0.45, 9.24, 0x111113);
            m.shell(-4., 7.08, 4.6, 8., 0.5, 1.65, 0.2, blue);
            m.block(-3.23, 7.08, 6.25, 6.46, 0.5, 0.91, blue);
            m.block(-0.91, 10.27, -0.91, 1.82, 0.63, 1.82, gold);
            m.block(-0.28, 10.9, -0.28, 0.56, 1.45, 0.56, ink);
            for a in pair {
                m.block(a * 2.33 - 0.38, 8., 4.51, 0.76, 0.62, 0.15, cream);
                m.block(a * 2.33 - 0.19, 8.14, 4.62, 0.38, 0.33, 0.16, ink);
                for i in 0..6 {
                    m.block(
                        -3.02 + i as f32 * 1.05,
                        7.24,
                        a * 4.63 - 0.06,
                        0.52,
                        0.1,
                        0.12,
                        cream,
                    );
                }
            }
            m.pivot(vec3(0., 12.42, 0.), Quat::from_rotation_y(0.23 + t * 5.2));
            m.shell(-0.49, 0.65, -0.49, 0.98, 0.31, 0.98, 0.15, steel);
            m.block(-0.68, -0.51, -0.68, 1.36, 1.21, 1.36, cream);
            for a in pair {
                m.block(
                    a * 2.8 - 2.28,
                    -0.23,
                    -0.74,
                    4.56,
                    0.34,
                    1.48,
                    if a > 0. { red } else { blue },
                );
                m.block(a * 4.32 - 0.12, -0.27, -0.75, 0.24, 0.40, 1.50, cream);
                m.block(a * 5.12 - 0.45, -0.26, -0.72, 0.9, 0.52, 1.44, gold);
            }
        }
        SleepFox => {
            let ginger = 0xeb7028;
            // Lift only the rib cage. The muzzle and the front paws stay planted.
            let breath = 0.085 * (t * 1.95).sin();
            for a in pair {
                for k in 0..2 {
                    m.block(
                        -1.22 + a * 1.23 + k as f32 * 0.42,
                        8.24,
                        5.01,
                        0.12,
                        0.28,
                        0.09,
                        0xb87a61,
                    );
                }
                m.rail(
                    vec3(-0.96 + a * 1.69, 9.81, 4.42),
                    vec3(-0.96 + a * 2.08, 10.06, 4.38),
                    0.18,
                    0.24,
                    ink,
                );
            }
            m.shell(-3.78, 8.35, -3.3, 7.56, 2.32, 5.2, 0.79, ginger);
            m.shell(-3., 9.85, -2.62, 6., 1.37 + breath, 4.3, 0.45, 0xff9439);
            m.shell(-3.34, 8.36, 0.63, 4.75, 3.16, 3.72, 0.61, ginger);
            m.shell(-3.69, 8.3, 3.09, 5.45, 1.25, 1.5, 0.41, cream);
            for a in pair {
                let x = -0.96 + a * 1.51;
                m.block(x - 0.71, 11.38, 1.39, 1.42, 1.19, 1.44, ginger);
                m.block(x - 0.51, 12.49, 1.74, 1.02, 0.73, 1., ink);
                m.block(x - 0.41, 11.57, 2.76, 0.82, 0.72, 0.19, rose);
                m.block(x - 0.49, 9.75, 4.28, 0.98, 0.29, 0.28, ink);
            }
            for a in pair {
                m.block(
                    -0.96 + a * 1.55 - 0.4,
                    9.21,
                    4.59,
                    0.8,
                    0.23,
                    0.09,
                    0xf69779,
                );
                m.block(-0.96 + a * 1.48 - 0.45, 10.36, 4.31, 0.9, 0.28, 0.18, cream);
                m.shell(
                    -0.96 + a * 1.23 - 0.59,
                    8.13,
                    4.33,
                    1.18,
                    0.87,
                    0.69,
                    0.38,
                    0xffdfc5,
                );
            }
            m.block(-1.72, 8.47, 4.47, 1.52, 1.12, 0.92, cream);
            m.block(-1.29, 9.2, 5.35, 0.66, 0.46, 0.27, ink);
            m.pivot(vec3(0., 0., -0.15 * (t * 1.95).sin()), Quat::IDENTITY);
            m.block(1.33, 8.34, -1.52, 2.88, 2.05, 5.18, 0xb94822);
            m.shell(1.92, 8.44, 0.28, 2.38, 2.39, 3.61, 0.58, ginger);
            m.block(1.73, 8.37, 3.26, 2.18, 1.8, 1.04, cream);
            m.block(1.02, 8.37, 3.96, 1.94, 1.25, 0.82, cream);
        }
        PandaPack | Swallowtail | BucketHat | Longbow | IvoryFan | Lapin | CourierBag | Parasol
        | CardHat => m.monochrome(item, t),
        TapePlayer | RookWing | PilotCap | TwinSteel | PaperFlight | SaucerHat | PenguinBag
        | CrescentStaff | KittenCap => m.silver(item, t),
        Nocturne => m.nocturne(t),
        NineEleven => coupe::draw(m.emit),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wardrobe_gear_mesh_and_motion() {
        for item in valkyria_ui::overlay_ui::wardrobe::GEAR {
            let frame = |time| {
                let mut points = Vec::new();
                faces(item, time, |p, rgb| {
                    assert!(p.iter().all(|v| v.is_finite() && v.length() < 40.));
                    assert!(rgb.iter().all(|v| (0.0..=1.0).contains(v)));
                    points.extend(p);
                });
                points
            };
            let rest = frame(0.);
            assert!(!rest.is_empty());
            assert_eq!(rest, frame(0.));
            if matches!(
                item,
                Nocturne
                    | SleepFox
                    | BunnyPack
                    | Rotor
                    | Swallowtail
                    | IvoryFan
                    | Lapin
                    | CourierBag
                    | TapePlayer
                    | RookWing
                    | PaperFlight
                    | SaucerHat
                    | KittenCap
                    | CrescentStaff
            ) {
                for time in [0.19, 0.35, 0.84, 1.45, 2.6] {
                    let moving = frame(time);
                    assert_eq!(rest.len(), moving.len());
                    assert_ne!(rest, moving);
                }
            }
        }
    }
}
