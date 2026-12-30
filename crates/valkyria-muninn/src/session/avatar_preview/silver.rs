//! Ink, pewter and ivory accessories, in player-model pixels relative to the neck.
use super::{Item, Model, Quat, Vec3, vec3};
use Item::*;

const INK: u32 = 0x101014;
const COAL: u32 = 0x222228;
const SLATE: u32 = 0x404048;
const GREY: u32 = 0x83838d;
const SILVER: u32 = 0xc4c5cc;
const MILK: u32 = 0xf5f5f2;
const BOTH: [f32; 2] = [-1., 1.];

impl<F: FnMut([Vec3; 4], [f32; 3])> Model<F> {
    pub(super) fn silver(&mut self, item: Item, t: f32) {
        match item {
            TapePlayer => self.boombox(t),
            RookWing => self.rook(t),
            PaperFlight => self.paper(t),
            PilotCap => self.goggles(),
            SaucerHat => self.ufo(t),
            KittenCap => self.kitten(t),
            TwinSteel => self.twins(),
            PenguinBag => self.penguin(),
            CrescentStaff => self.staff(t),
            _ => {}
        }
    }

    // Concentric cone sections give the speaker rims a visible lip at grazing angles.
    fn driver(&mut self, x: f32, y: f32) {
        let sections = [
            (2.07, -5.62),
            (1.96, -5.94),
            (1.79, -5.94),
            (1.64, -6.02),
            (1.39, -5.90),
            (0.61, -5.76),
            (0.42, -6.08),
        ];
        let cols = [SLATE, SILVER, INK, SLATE, COAL, GREY];
        for i in 0..16 {
            let at = |j: usize, k: usize| {
                let a = std::f32::consts::TAU * j as f32 / 16.;
                let (r, z) = sections[k];
                vec3(x + r * a.cos(), y + r * a.sin(), z)
            };
            for k in 0..cols.len() {
                self.quad(
                    [at(i, k), at(i, k + 1), at(i + 1, k + 1), at(i + 1, k)],
                    cols[k],
                    0.88 + 0.14 * (i as f32 * 0.393).sin(),
                );
            }
        }
        self.shell(x - 0.44, y - 0.44, -6.14, 0.88, 0.88, 0.47, 0.26, MILK);
    }

    fn boombox(&mut self, t: f32) {
        for a in BOTH {
            self.block(2.84 * a - 0.26, -3.66, -4.26, 0.52, 2.52, 0.66, SILVER);
            self.block(a * 3.59 - 0.51, -3.56, -4.55, 1.02, 0.54, 1.14, SLATE);
        }
        self.shell(-3.12, -1.7, -4.5, 6.24, 0.88, 1.04, 0.35, INK);
        for side in BOTH {
            for j in 0..6 {
                self.block(
                    side * 6.48 - 0.06,
                    -9.65 + j as f32 * 0.55,
                    -4.6,
                    0.12,
                    0.24,
                    1.96,
                    SLATE,
                );
            }
        }
        self.block(-0.17, -3.96, -5.7, 0.34, 0.24, 0.13, 0xee4b52);
        self.shell(-6.48, -10.65, -5.25, 12.96, 7.15, 3.3, 0.67, INK);
        self.shell(-6.21, -10.32, -5.64, 12.42, 6.48, 1.02, 0.46, SLATE);
        self.block(-5.83, -5.54, -5.73, 11.66, 1.35, 0.23, INK);
        self.block(-1.51, -9.61, -5.79, 3.02, 2.36, 0.27, INK);
        self.block(-1.31, -8.92, -5.85, 2.62, 1.28, 0.19, SILVER);
        for a in BOTH {
            self.driver(a * 3.86, -7.96);
            self.block(a * 0.69 - 0.31, -8.62, -5.96, 0.62, 0.65, 0.23, COAL);
            for j in 0..3 {
                self.block(
                    a * (2.85 + j as f32 * 1.02) - 0.33,
                    -5.14,
                    -5.94,
                    0.66,
                    0.62,
                    0.34,
                    if j == 0 { GREY } else { MILK },
                );
            }
        }
        for i in 0..8 {
            let h = 0.2 + 0.87 * (t * 3.1 + i as f32 * 1.38).sin().abs();
            self.block(-2.01 + 0.51 * i as f32, -5.41, -5.88, 0.32, h, 0.17, MILK);
        }
        for i in 0..4 {
            self.block(
                -1.39 + 0.72 * i as f32,
                -6.86,
                -5.87,
                0.56,
                0.77,
                0.38,
                if i == 0 { MILK } else { GREY },
            );
        }
    }

    // Down-swept primary feathers, shorter overlapping coverts and pale shaft edges.
    fn rook(&mut self, t: f32) {
        let phase = t * 1.72;
        for side in BOTH {
            let root = vec3(side * 2.15, -1.64, -2.16);
            let sweep = Quat::from_rotation_y(side * (0.39 + 0.18 * phase.sin()))
                * Quat::from_rotation_z(side * 0.095 * (phase - 0.44).sin());
            let arch = |u: f32| {
                root + sweep
                    * vec3(
                        side * (u * 14.1),
                        5.4 * (u * 2.48).sin() - 5.9 * u * u,
                        -1.46 - u * 2.42,
                    )
            };
            self.pivot(Vec3::ZERO, Quat::IDENTITY);
            self.rail(root, arch(0.), 1.81, 1.31, COAL);
            for j in 0..10 {
                self.rail(
                    arch(j as f32 / 10.),
                    arch((j + 1) as f32 / 10.),
                    1.86,
                    1.18,
                    INK,
                );
            }
            for row in 0..3 {
                let count = [11, 10, 9][row];
                for j in 0..count {
                    let u = j as f32 / (count - 1) as f32;
                    let len = (6.5 + 9.5 * u + 2.2 * (u * 3.65).sin()) * [1., 0.65, 0.36][row];
                    let tilt = -0.13 + 0.48 * u + 0.105 * (phase - 1.35 * u).sin();
                    self.pivot(
                        arch(u) + vec3(0., row as f32 * 0.49, -0.47 - 0.78 * row as f32),
                        sweep * Quat::from_rotation_z(side * tilt),
                    );
                    let mut prev = None;
                    for (v, w) in [
                        (0., 0.46),
                        (0.22, 1.34),
                        (0.62, 1.2),
                        (0.89, 0.78),
                        (1., 0.01),
                    ] {
                        let p = vec3(side * 1.51 * v * v, -v * len, -0.63 * v);
                        let x = Vec3::X * w;
                        let z = Vec3::Z * w * 0.36;
                        let ring = [p - x, p - z, p + x, p + z];
                        if let Some(last) = prev {
                            let last: [Vec3; 4] = last;
                            for k in 0..4 {
                                let next = (k + 1) % 4;
                                let c = if k == 0 || k == 3 {
                                    [0x111115, 0x19191e, 0x23232b][row]
                                } else {
                                    [0x26262d, 0x34343b, 0x43434c][row]
                                };
                                self.quad(
                                    [last[k], last[next], ring[next], ring[k]],
                                    c,
                                    0.86 + 0.14 * v,
                                );
                            }
                        }
                        prev = Some(ring);
                    }
                }
            }
        }
    }

    fn paper(&mut self, t: f32) {
        for side in BOTH {
            let phase = t * 2.4;
            let turn = Quat::from_rotation_y(
                side * (0.41 + 0.26 * (phase.sin() + 0.12 * (phase * 2.).sin())),
            ) * Quat::from_rotation_z(side * 0.14 * (phase - 0.7).sin());
            self.pivot(vec3(side * 2., -2.6, -2.35), turn);
            let fold = (phase - 0.94).sin() * 1.62;
            let verts = [
                (0., 0., 0.),
                (5., 2.8, -1.),
                (18.9, 8.6, -3.3 + fold),
                (12.3, 1.5, -2.63),
                (15.8, 0.61, -2.47 + fold),
                (9.8, -1.71, -4.26),
                (12.8, -5.24, -3.6 + fold),
                (5.4, -3.62, -2.46),
                (6.1, -8.13, -1.68),
                (2., -2., -1.71),
            ]
            .map(|(x, y, z)| vec3(side * x, y, z));
            for (p, c) in [
                ([0, 1, 3], 0xd0d0d5),
                ([1, 2, 3], MILK),
                ([3, 4, 5], 0xfdfdfc),
                ([0, 3, 5], 0x9898a5),
                ([5, 6, 7], 0xe9e9ee),
                ([0, 5, 7], MILK),
                ([7, 8, 9], SILVER),
                ([0, 7, 9], 0xaaabb3),
            ] {
                let [a, b, corn] = p.map(|i| verts[i]);
                let mid = (b + corn) * 0.5;
                self.quad([a, b, mid, corn], c, 1.);
                self.quad([corn, mid, b, a], c, 0.94);
            }
        }
    }

    fn goggles(&mut self) {
        self.band(7.21, 1.66, 4.87, 4.7, 0.88, COAL);
        self.band(8.87, 1.09, 4.68, 3.98, 1.37, SLATE);
        self.band(9.96, 0.53, 3.98, 3.28, 1.56, COAL);
        self.band(7.31, 1.14, 4.94, 4.82, 1., SILVER);
        self.shell(-4.42, 6.51, 4.45, 8.84, 3.34, 1.41, 0.84, INK);
        self.shell(-4.23, 6.68, 5.51, 8.46, 3.02, 0.54, 0.82, MILK);
        for a in BOTH {
            self.shell(1.94 * a - 1.91, 6.98, 5.92, 3.82, 2.4, 0.37, 0.61, INK);
            self.block(a * 4.86 - 0.18, 7.14, -1., 0.36, 1.56, 2., INK);
            self.block(a * 5.01 - 0.11, 7.44, -0.65, 0.22, 0.94, 1.3, GREY);
            self.block(a * 3.48 - 0.12, 7.77, 6.24, 0.24, 0.26, 0.16, SILVER);
            for (dx, w) in [(-0.74, 0.52), (0.11, 0.19)] {
                let x = 1.94 * a + dx;
                self.rail(
                    vec3(x - 0.49, 7.22, 6.34),
                    vec3(x + 0.52, 9.12, 6.34),
                    w,
                    0.08,
                    if w > 0.3 { GREY } else { SILVER },
                );
            }
        }
        for sign in BOTH {
            for j in 0..3 {
                self.block(
                    sign * 4.93 - 0.08,
                    7.58,
                    1.48 + j as f32 * 0.63,
                    0.16,
                    0.64,
                    0.33,
                    SLATE,
                );
            }
            self.rail(
                vec3(1.94 * sign - 1.11, 7.18, 6.32),
                vec3(1.94 * sign + 0.97, 7.18, 6.32),
                0.16,
                0.1,
                0x54647e,
            );
        }
        self.shell(-0.87, 7.89, 6.06, 1.74, 1.49, 0.25, 0.39, INK);
    }

    fn ufo(&mut self, t: f32) {
        self.pivot(
            vec3(0., 10.79 + 0.25 * (t * 2.7).sin(), 0.),
            Quat::from_rotation_y(t * 0.68) * Quat::from_rotation_z(0.11),
        );
        for i in 0..8 {
            let angle = i as f32 * std::f32::consts::FRAC_PI_4;
            self.block(
                4.53 * angle.cos() - 0.17,
                -0.12,
                4.53 * angle.sin() - 0.17,
                0.34,
                0.23,
                0.34,
                0xc0edf2,
            );
        }
        self.block(-0.49, -1.29, -0.49, 0.98, 0.24, 0.98, MILK);
        let lathe = [
            (-1.22, 0.63),
            (-1., 1.4),
            (-0.62, 2.78),
            (-0.26, 4.58),
            (0.21, 4.58),
            (0.61, 2.53),
            (1.41, 1.98),
            (1.85, 1.23),
            (1.88, 0.),
        ];
        let colors = [MILK, GREY, SILVER, INK, SILVER, COAL, SLATE, GREY];
        for i in 0..24 {
            let at = |n: usize, j: usize| {
                let a = std::f32::consts::TAU * n as f32 / 24.;
                let (y, r) = lathe[j];
                vec3(r * a.cos(), y, r * a.sin())
            };
            for j in 0..colors.len() {
                let c = if j == 5 && i % 4 < 2 {
                    0x7d93ad
                } else if j == 3 && i % 3 == 0 || j == 6 && i == 4 {
                    MILK
                } else {
                    colors[j]
                };
                self.quad(
                    [at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)],
                    c,
                    0.92 + 0.13 * (i as f32 * 0.26).sin(),
                );
            }
        }
    }

    fn kitten(&mut self, t: f32) {
        self.shell(-3.39, 8.32, -3.15, 6.78, 2.43, 5.32, 0.91, COAL);
        self.shell(-0.36, 9.12, 4.31, 0.72, 1.94, 0.16, 0.22, MILK);
        self.shell(-2.44, 8.59, 0.65, 4.88, 3.53, 3.76, 0.69, INK);
        for a in BOTH {
            self.shell(a * 1.56 - 0.66, 8.07, 3.45, 1.32, 0.98, 1.49, 0.34, MILK);
            self.shell(a * 0.48 - 0.64, 8.91, 4.27, 1.28, 1.01, 0.49, 0.45, MILK);
            for i in 0..2 {
                self.rail(
                    vec3(a * 0.84, 9.52, 4.72),
                    vec3(a * 2.17, 9.38 + i as f32 * 0.45, 4.45),
                    0.105,
                    0.12,
                    SILVER,
                );
            }
            self.block(a * 1.19 - 0.39, 10.36, 4.36, 0.78, 0.79, 0.14, MILK);
            self.block(a * 1.23 - 0.18, 10.42, 4.47, 0.36, 0.66, 0.1, INK);
            for i in 0..3 {
                let w = 1.52 - 0.45 * i as f32;
                self.block(
                    a * (1.55 + i as f32 * 0.12) - w / 2.,
                    11.84 + 0.52 * i as f32,
                    2.7,
                    w,
                    0.57,
                    1.27,
                    INK,
                );
            }
            self.block(a * 1.65 - 0.34, 12.15, 3.93, 0.68, 0.59, 0.11, GREY);
            for j in [0., 0.36] {
                self.rail(
                    vec3(a * 1.13, 9.48 + j, 4.45),
                    vec3(a * 2.91, 9.13 + j * 1.78, 4.47),
                    0.105,
                    0.09,
                    SILVER,
                );
            }
        }
        self.block(-0.26, 9.68, 4.71, 0.52, 0.33, 0.12, SLATE);
        self.pivot(
            vec3(2.84, 9.28, -1.47),
            Quat::from_rotation_z(0.17 * (t * 2.1).sin()),
        );
        self.rail(Vec3::ZERO, vec3(1.81, 0.8, 0.), 0.86, 0.94, INK);
        self.rail(vec3(1.68, 0.59, 0.), vec3(1.9, 2.61, 0.), 0.86, 0.94, COAL);
        self.rail(vec3(1.91, 2.47, 0.), vec3(1.23, 3.29, 0.), 0.86, 0.94, MILK);
    }

    fn twins(&mut self) {
        for a in BOTH {
            self.pivot(
                vec3(0., -6.59, -3.25 - a * 0.55),
                Quat::from_rotation_z(a * 0.68),
            );
            self.shell(
                -0.88,
                -9.98,
                -0.41,
                1.76,
                16.02,
                0.82,
                0.47,
                if a > 0. { MILK } else { SLATE },
            );
            self.block(
                -0.51,
                -9.27,
                -0.49,
                1.02,
                14.18,
                0.17,
                if a > 0. { SILVER } else { INK },
            );
            for i in 0..3 {
                self.block(
                    -0.9,
                    -8.93 + 0.46 * i as f32,
                    -0.55,
                    1.8,
                    0.19,
                    1.1,
                    if a > 0. { INK } else { SILVER },
                );
            }
            self.shell(
                -2.17,
                4.83,
                -0.71,
                4.34,
                0.76,
                1.42,
                0.26,
                if a > 0. { COAL } else { SILVER },
            );
            self.block(-0.55, 5.55, -0.42, 1.1, 4.68, 0.84, INK);
            for j in 0..4 {
                let y = 5.84 + j as f32 * 1.04;
                self.rail(
                    vec3(-0.53, y, -0.44),
                    vec3(0.53, y + 0.52, -0.44),
                    0.32,
                    0.15,
                    if a > 0. { SILVER } else { GREY },
                );
            }
            self.shell(-0.72, 10.02, -0.56, 1.44, 0.79, 1.12, 0.23, SILVER);
            self.block(-0.91, -10.07, -0.45, 1.82, 0.54, 0.9, GREY);
        }
    }

    fn penguin(&mut self) {
        self.trim_pack(COAL, GREY, -6.27);
        self.shell(-3.53, -10.88, -6.27, 7.06, 9.73, 4.36, 1.37, INK);
        self.shell(-2.79, -10.44, -6.68, 5.58, 5.64, 1.51, 1.45, MILK);
        for a in BOTH {
            self.shell(a * 1.16 - 1.42, -5.49, -6.82, 2.84, 3.43, 1.23, 1.02, MILK);
            self.block(a * 1.42 - 0.38, -4.26, -6.96, 0.76, 1.04, 0.23, INK);
            self.block(a * 1.42 - 0.23, -3.62, -7., 0.27, 0.29, 0.1, MILK);
            self.shell(a * 1.63 - 0.92, -11.36, -6.47, 1.84, 1.16, 2.26, 0.46, GREY);
            self.rail(
                vec3(a * 3.1, -5.38, -4.88),
                vec3(a * 4.49, -8.98, -5.67),
                1.44,
                2.,
                COAL,
            );
        }
        self.shell(-0.68, -5., -7.52, 1.36, 0.78, 1.25, 0.27, SLATE);
        self.shell(-3.69, -6.64, -7.19, 7.38, 1.33, 3.99, 0.49, SLATE);
        for j in 0..9 {
            self.block(-3.03 + j as f32 * 0.7, -6.21, -7.26, 0.42, 0.48, 0.13, MILK);
        }
        self.pivot(vec3(-2., -6.02, -7.25), Quat::from_rotation_z(-0.19));
        self.block(-0.72, -3.49, -0.18, 1.44, 3.69, 0.41, SLATE);
        for i in 0..3 {
            self.block(-0.74, -0.8 - i as f32 * 0.98, -0.25, 1.48, 0.38, 0.58, MILK);
            self.block(-0.65 + 0.5 * i as f32, -4.07, -0.14, 0.3, 0.66, 0.36, SLATE);
        }
    }

    fn staff(&mut self, t: f32) {
        let turn = Quat::from_rotation_z(0.74) * Quat::from_rotation_x(-0.176);
        let start = vec3(0., -6., -3.55);
        self.pivot(start, turn);
        self.block(-0.42, -11., -0.39, 0.84, 17.42, 0.78, INK);
        self.block(-0.31, -10.74, -0.44, 0.19, 16.71, 0.13, GREY);
        for y in [-11., -4.9, -4.27, 0., 0.66, 5.14, 5.73] {
            self.block(-0.57, y, -0.51, 1.14, 0.39, 1.02, SILVER);
        }
        let center = vec3(0.05, 9., 0.);
        let at = |u: f32| {
            let angle = 0.67 + u * 5.01;
            center + vec3(3.43 * angle.cos(), 3.43 * angle.sin(), 0.)
        };
        for j in 0..18 {
            let u = j as f32 / 18.;
            let h = 0.19 + 1.12 * (u * std::f32::consts::PI).sin();
            let a = at(u);
            let b = at(u + 1. / 18.);
            self.rail(
                a.lerp(b, -0.14),
                a.lerp(b, 1.14),
                h,
                0.84,
                if j < 12 { MILK } else { SILVER },
            );
        }
        let anchor = start + turn * at(0.093);
        self.pivot(anchor, Quat::from_rotation_z(0.14 * (t * 2.35).sin()));
        self.block(-0.1, -2.61, -0.21, 0.2, 2.61, 0.42, GREY);
        for a in BOTH {
            self.rail(
                vec3(0., -1.97, -0.16),
                vec3(a * 0.96, -3.31, -0.16),
                0.37,
                0.44,
                MILK,
            );
            self.rail(
                vec3(a * 0.96, -3.31, -0.16),
                vec3(0., -4.86, -0.16),
                0.37,
                0.44,
                MILK,
            );
        }
        self.block(-0.23, -3.66, -0.47, 0.46, 0.73, 0.7, MILK);
    }
}
