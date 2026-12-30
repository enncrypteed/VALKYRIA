//! Monochrome gear. Distances are skin pixels, the origin is at the neck.
use super::{Item, Model, Quat, Vec3, vec3};
use Item::*;

const BLACK: u32 = 0x101014;
const CHARCOAL: u32 = 0x242429;
const EDGE: u32 = 0x414149;
const STEEL: u32 = 0x97979f;
const SILVER: u32 = 0xc6c6ca;
const WHITE: u32 = 0xf5f4ee;
const SIDES: [f32; 2] = [-1., 1.];

impl<F: FnMut([Vec3; 4], [f32; 3])> Model<F> {
    // A solid spar with a rectangular cross section in the local drawing plane.
    pub(super) fn rail(&mut self, a: Vec3, b: Vec3, w: f32, d: f32, c: u32) {
        let s = (b - a).cross(Vec3::Z).normalize_or_zero() * (w * 0.5);
        let z = Vec3::Z * (d * 0.5);
        let r = [s - z, s + z, -s + z, -s - z];
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.quad(
                [a + r[i], b + r[i], b + r[j], a + r[j]],
                c,
                [0.78, 0.94, 1.08, 1.][i],
            );
        }
        self.quad(r.map(|v| a + v), c, 0.78);
        self.quad([3, 2, 1, 0].map(|i| b + r[i]), c, 1.03);
    }
    pub(super) fn monochrome(&mut self, item: Item, t: f32) {
        match item {
            PandaPack => self.panda(),
            IvoryFan => self.dove(t),
            Swallowtail => self.moth(t),
            BucketHat | Lapin | CardHat => self.headpiece(item, t),
            CourierBag => self.courier(t),
            Longbow => self.archer(),
            Parasol => self.umbrella(),
            _ => {}
        }
    }
    fn panda(&mut self) {
        self.trim_pack(CHARCOAL, STEEL, -5.7);
        // Black canvas pocket, padded ears, and a single contrasting zip pull.
        self.shell(-3.85, -11.24, -5.7, 7.7, 9.42, 3.8, 1.22, BLACK);
        for a in SIDES {
            self.shell(
                2.53 * a - 0.57,
                -3.3,
                -4.58,
                1.14,
                3.02,
                2.52,
                0.51,
                CHARCOAL,
            );
            self.shell(3.13 * a - 1.36, -3.26, -6.32, 2.72, 2.8, 1.75, 1.01, BLACK);
            self.shell(3.13 * a - 0.87, -2.35, -6.49, 1.74, 1.46, 0.66, 0.57, EDGE);
            self.shell(
                3.69 * a - 0.59,
                -10.48,
                -5.33,
                1.18,
                3.,
                2.34,
                0.54,
                CHARCOAL,
            );
        }
        self.shell(-3.78, -7.78, -6.69, 7.56, 6.45, 3.42, 1.52, SILVER);
        self.shell(-3.61, -7.46, -6.91, 7.22, 5.93, 2.35, 1.52, WHITE);
        self.shell(-3.25, -10.94, -6.93, 6.5, 3.31, 1.81, 0.76, CHARCOAL);
        self.block(-2.87, -8.70, -7.03, 5.74, 0.25, 0.22, BLACK);
        for i in 0..14 {
            self.block(-2.75 + i as f32 * 0.4, -8.68, -7.09, 0.22, 0.2, 0.08, STEEL);
        }
        self.shell(-2.12, -9.62, -7.23, 0.66, 1.14, 0.29, 0.18, SILVER);
        self.block(-1.95, -9.42, -7.27, 0.32, 0.34, 0.09, BLACK);
        self.shell(-0.94, -6.63, -7.19, 1.88, 1.38, 0.49, 0.55, 0xe6e1d8);
        self.shell(-0.42, -5.92, -7.35, 0.84, 0.5, 0.26, 0.2, BLACK);
        self.block(-0.1, -6.20, -7.31, 0.2, 0.44, 0.18, CHARCOAL);
        for a in SIDES {
            self.pivot(vec3(1.75 * a, -4.4, -7.12), Quat::from_rotation_z(a * 0.51));
            self.shell(-0.84, -1.23, -0.05, 1.68, 2.46, 0.48, 0.69, BLACK);
            self.shell(-0.38 - a * 0.13, -0.26, -0.15, 0.76, 0.88, 0.26, 0.31, EDGE);
            self.block(-0.24 - a * 0.18, 0.14, -0.25, 0.37, 0.37, 0.17, WHITE);
        }
    }

    // Each plume bends up slightly towards its end and has a narrow raised spine.
    fn plume(&mut self, side: f32, length: f32, width: f32, row: usize) {
        let mut last = None;
        for (u, r) in [
            (0., 0.38),
            (0.29, 1.),
            (0.65, 0.93),
            (0.86, 0.64),
            (0.98, 0.23),
            (1., 0.01),
        ] {
            let at = vec3(side * length * u, u * u * length * 0.095, -u * u * 0.28);
            let across = Vec3::Y * r * width;
            let relief = Vec3::Z * r * 0.39;
            let ring = [at - across, at - relief, at + across, at + relief];
            if let Some(prev) = last {
                let prev: [Vec3; 4] = prev;
                for i in 0..4 {
                    let j = (i + 1) % 4;
                    let mut face = [prev[i], ring[i], ring[j], prev[j]];
                    if side > 0. {
                        face.reverse();
                    }
                    let light = if i == 0 || i == 3 { 0.88 } else { 1. };
                    self.quad(
                        face,
                        [0xc5c6ce, 0xe1e1e4, 0xf5f5f3][row],
                        light * (0.86 + u * 0.2),
                    );
                }
            }
            last = Some(ring);
        }
    }

    fn dove(&mut self, t: f32) {
        let beat = t * 1.88;
        for a in SIDES {
            let turn = Quat::from_rotation_y(a * (0.34 + 0.21 * beat.sin()))
                * Quat::from_rotation_z(a * 0.10 * (beat - 0.65).sin());
            let hinge = vec3(3.12 * a, -2.62, -3.38);
            self.pivot(Vec3::ZERO, Quat::IDENTITY);
            self.rail(vec3(a * 1.9, -2., -1.6), hinge, 1.3, 1.16, STEEL);
            let ridge =
                |u: f32| hinge + turn * vec3(a * (u * 11.4), 6.2 * u * u - 1.8 * u, -u * 2.7);
            for j in 0..8 {
                let u = j as f32 / 8.;
                self.rail(ridge(u), ridge(u + 0.125), 1.95, 1.28, 0xe2e1de);
            }
            for row in 0..3 {
                let count = [11, 9, 7][row];
                for j in 0..count {
                    let u = j as f32 / (count - 1) as f32;
                    let flex = (beat - u * 1.27).sin() * 0.093;
                    let angle = -1.32 + u * 1.73 + row as f32 * 0.13 + flex;
                    let len = (8.45 + 3.45 * (u * 3.1).sin() + 0.31 * (u * 27.).cos())
                        * [1., 0.69, 0.39][row];
                    let pos = ridge(u)
                        + vec3(0., row as f32 * 0.44, -0.47 - 0.64 * row as f32 - u * 0.37);
                    self.pivot(pos, turn * Quat::from_rotation_z(a * angle));
                    self.plume(a, len, 1.54 - row as f32 * 0.11, row);
                }
            }
        }
    }

    fn moth(&mut self, t: f32) {
        // A thin dark rim surrounds pearl windowpanes on each articulated lobe.
        for a in SIDES {
            let hinge = vec3(a * 2.33, -2.82, -2.79);
            for lower in [true, false] {
                let phase = 3.12 * t - if lower { 0.55 } else { 0. };
                let swing = Quat::from_rotation_y(
                    a * (0.49 + (phase.sin() + 0.12 * (phase * 2.).sin()) * 0.32),
                ) * Quat::from_rotation_z(a * 0.075 * phase.cos());
                self.pivot(hinge, swing);
                let points: &[(f32, f32)] = if lower {
                    &[
                        (0., -2.),
                        (7., -1.8),
                        (13.2, -2.2),
                        (13.6, -4.5),
                        (12.3, -7.2),
                        (10.2, -8.6),
                        (8.4, -8.9),
                        (7.7, -12.1),
                        (6.8, -12.6),
                        (6.9, -8.7),
                        (4.9, -8.3),
                        (2.8, -6.2),
                    ]
                } else {
                    &[
                        (0., -2.),
                        (0.6, 1.),
                        (3.1, 4.14),
                        (7.4, 7.8),
                        (12.8, 10.06),
                        (16.42, 10.6),
                        (16.22, 7.7),
                        (15.6, 4.1),
                        (14.6, 0.8),
                        (12.75, -1.7),
                        (8.4, -2.8),
                    ]
                };
                let hub = vec3(
                    a * 3.7,
                    if lower { -3.7 } else { 0.28 },
                    if lower { 0.2 } else { -0.57 },
                );
                let at = |i: usize| {
                    let (x, y) = points[i % points.len()];
                    vec3(a * x, y, if lower { 0.54 } else { -0.18 } - x * x * 0.004)
                };
                for i in 0..points.len() {
                    let p = at(i);
                    let q = at(i + 1);
                    let uv = |x: f32, y: f32| hub.lerp(p.lerp(q, x), y);
                    for (bottom, top, color) in [
                        (0., 0.56, 0x353540),
                        (0.56, 0.78, 0x1e1e27),
                        (0.78, 1., BLACK),
                    ] {
                        let face = [uv(0., bottom), uv(1., bottom), uv(1., top), uv(0., top)];
                        self.quad(face, color, 1.);
                        self.quad([face[3], face[2], face[1], face[0]], color, 1.);
                    }
                    self.rail(hub, p, 0.15, 0.23, BLACK);
                    self.rail(p, q, 0.22, 0.26, CHARCOAL);
                    if (lower && (2..=5).contains(&i)) || (!lower && (2..=8).contains(&i)) {
                        for z in [-0.12, 0.12] {
                            let draw = |u, v| uv(u, v) + Vec3::Z * z;
                            let mut patch = [
                                draw(0.5, 0.16),
                                draw(0.83, 0.59),
                                draw(0.59, 0.73),
                                draw(0.21, 0.58),
                            ];
                            if z * a < 0. {
                                patch.reverse();
                            }
                            self.quad(patch, if i % 3 == 0 { WHITE } else { SILVER }, 1.);
                        }
                        let v = uv(0.5, 0.875);
                        self.block(v.x - 0.27, v.y - 0.27, v.z - 0.17, 0.54, 0.54, 0.34, WHITE);
                    }
                }
            }
        }
    }

    // Stacked octagonal bands fit over the second skin layer.
    pub(super) fn band(&mut self, y: f32, h: f32, lower: f32, upper: f32, chamfer: f32, c: u32) {
        let ring = |r: f32, v: f32| {
            let k = r - chamfer;
            [
                (-k, -r),
                (k, -r),
                (r, -k),
                (r, k),
                (k, r),
                (-k, r),
                (-r, k),
                (-r, -k),
            ]
            .map(|(x, z)| vec3(x, v, z))
        };
        let b = ring(lower, y);
        let t = ring(upper, y + h);
        for i in 0..8 {
            let j = (i + 1) % 8;
            self.quad(
                [b[i], t[i], t[j], b[j]],
                c,
                [0.84, 0.87, 0.91, 1.05, 1., 0.88, 0.79, 0.8][i],
            );
        }
        for f in [[0, 1, 2, 7], [7, 2, 3, 6], [6, 3, 4, 5]] {
            self.quad(f.map(|i| b[i]), c, 0.66);
            let mut top = f.map(|i| t[i]);
            top.reverse();
            self.quad(top, c, 1.05);
        }
    }

    fn headpiece(&mut self, item: Item, t: f32) {
        match item {
            BucketHat => {
                self.band(6.11, 0.26, 5.72, 5.69, 1.28, BLACK);
                self.band(6.37, 0.87, 5.69, 4.76, 1.27, CHARCOAL);
                self.band(7.24, 2.64, 4.76, 4.32, 0.93, BLACK);
                self.band(9.88, 0.22, 4.32, 4.03, 0.85, CHARCOAL);
                self.band(7.28, 0.19, 4.78, 4.76, 0.94, EDGE);
                for i in -5..=5 {
                    self.block(i as f32 * 0.72 - 0.19, 6.51, 5.45, 0.38, 0.09, 0.18, STEEL);
                }
                // Small woven cross label.
                self.block(-0.96, 7.44, 4.58, 1.92, 1.93, 0.19, WHITE);
                for a in SIDES {
                    self.rail(
                        vec3(-0.54, 8.4 + a * 0.56, 4.83),
                        vec3(0.54, 8.4 - a * 0.56, 4.83),
                        0.29,
                        0.08,
                        BLACK,
                    );
                    for i in [-1., 1.] {
                        self.block(
                            a * 4.51 - 0.18,
                            8.43,
                            i * 1.52 - 0.28,
                            0.37,
                            0.56,
                            0.56,
                            STEEL,
                        );
                        self.block(
                            a * 4.6 - 0.16,
                            8.55,
                            i * 1.52 - 0.16,
                            0.32,
                            0.32,
                            0.32,
                            BLACK,
                        );
                    }
                }
            }
            Lapin => {
                self.band(7.16, 1.65, 4.85, 4.88, 0.94, WHITE);
                self.band(8.81, 0.36, 4.72, 4.5, 1.16, SILVER);
                self.band(9.17, 0.97, 4.48, 3.98, 1.43, WHITE);
                self.band(10.14, 0.51, 3.98, 3.35, 1.54, 0xe3e2e0);
                for i in -5..=5 {
                    for a in SIDES {
                        self.block(
                            i as f32 * 0.68 - 0.09,
                            7.32,
                            a * 4.86 - 0.055,
                            0.18,
                            1.31,
                            0.11,
                            0xd7d6d4,
                        );
                    }
                }
                // Long ears slump over the sides. The ends lag slightly.
                for a in SIDES {
                    let pivot = vec3(2.74 * a, 10.38, 1.3);
                    self.pivot(pivot, Quat::from_rotation_z(-a * 0.45));
                    self.shell(-0.88, -0.61, -1., 1.76, 2.89, 2., 0.7, 0xe4e3e3);
                    self.pivot(
                        pivot + vec3(a * 2.15, 1.49, 0.),
                        Quat::from_rotation_z(a * (0.14 + 0.07 * (t * 2.1).sin())),
                    );
                    self.shell(-1.04, -6.85, -0.79, 2.08, 7.04, 1.64, 0.97, WHITE);
                    self.shell(-0.52, -6.1, 0.79, 1.04, 4.8, 0.2, 0.43, 0xbeb9c4);
                    self.shell(-0.31, -5.7, 0.97, 0.62, 3.98, 0.09, 0.21, 0xe9dfe9);
                    self.shell(-1.8 * a - 1.28, -1.43, -0.81, 2.56, 1.74, 1.68, 0.82, WHITE);
                }
            }
            CardHat => {
                self.band(7.85, 0.44, 5.72, 5.67, 1.45, BLACK);
                self.band(8.29, 4.15, 4.17, 4.55, 1.19, CHARCOAL);
                self.band(9.49, 0.14, 4.39, 4.38, 1.16, EDGE);
                self.band(12.44, 0.3, 4.58, 4.52, 1.21, BLACK);
                self.band(8.3, 1.23, 4.24, 4.34, 1.17, SILVER);
                self.pivot(vec3(2.04, 9.12, 4.57), Quat::from_rotation_z(-0.22));
                self.shell(-1.21, 0., 0., 2.42, 3.41, 0.18, 0.19, WHITE);
                for (i, w) in [0.71, 0.32, 1.35, 1.16, 0.72, 0.35].into_iter().enumerate() {
                    self.block(-w / 2., 0.7 + i as f32 * 0.33, 0.18, w, 0.34, 0.11, BLACK);
                }
            }
            _ => {}
        }
    }

    fn courier(&mut self, t: f32) {
        self.rail(
            vec3(-3.3, -0.55, -2.52),
            vec3(2.94, -7., -3.78),
            1.31,
            0.65,
            BLACK,
        );
        for i in 0..3 {
            self.block(
                -2.87 + i as f32 * 0.49,
                -1.4 - i as f32 * 0.53,
                -3.39,
                0.58,
                0.27,
                0.19,
                SILVER,
            );
        }
        self.pivot(vec3(0.5, -8.32, -3.94), Quat::from_rotation_z(-0.15));
        for i in 0..17 {
            self.block(
                -4.22 + 0.51 * i as f32,
                2.58,
                -2.28,
                0.27,
                0.12,
                0.11,
                STEEL,
            );
        }
        self.shell(-4.95, -3.14, -1.61, 9.9, 6.28, 3.54, 0.84, BLACK);
        self.shell(-4.77, -2.8, -1.85, 9.54, 5.55, 0.94, 0.61, CHARCOAL);
        self.shell(-4.85, -0.45, -2.12, 9.7, 3.5, 1.27, 0.66, EDGE);
        self.shell(-4.63, -0.16, -2.23, 9.26, 3.03, 0.55, 0.49, CHARCOAL);
        for a in SIDES {
            self.block(a * 3.19 - 0.44, -2.24, -2.36, 0.88, 5.08, 0.75, BLACK);
            self.shell(
                a * 3.19 - 0.72,
                -1.37,
                -2.64,
                1.44,
                1.58,
                0.57,
                0.21,
                SILVER,
            );
            self.block(a * 3.19 - 0.43, -1.11, -2.76, 0.86, 0.99, 0.27, BLACK);
            self.block(a * 3.19 - 0.62, -0.67, -2.86, 1.24, 0.21, 0.25, STEEL);
        }
        // A stitched envelope and a swinging little ghost key charm.
        self.block(-1.28, 0.44, -2.31, 2.56, 1.69, 0.18, WHITE);
        for a in SIDES {
            self.rail(
                vec3(a * 1.17, 2., -2.44),
                vec3(0., 1.16, -2.44),
                0.17,
                0.1,
                BLACK,
            );
        }
        self.pivot(
            vec3(-3.98, -8.65, -6.69),
            Quat::from_rotation_z(0.14 * (t * 2.7).sin()),
        );
        self.block(-0.12, -1.47, -0.1, 0.24, 1.57, 0.21, STEEL);
        self.shell(-0.95, -3.32, -0.43, 1.9, 2.13, 0.9, 0.64, WHITE);
        for a in SIDES {
            self.block(a * 0.38 - 0.13, -2.46, -0.52, 0.26, 0.51, 0.11, BLACK);
            self.block(a * 0.65 - 0.29, -3.53, -0.37, 0.58, 0.78, 0.76, WHITE);
        }
    }

    fn archer(&mut self) {
        self.pivot(vec3(0., -5.8, -3.54), Quat::from_rotation_z(0.39));
        self.shell(-1.94, -7., -1.42, 3.88, 10.43, 2.88, 0.55, CHARCOAL);
        // Rolled leather edges and two inlaid chevrons on the quiver.
        for a in SIDES {
            self.block(a * 1.57 - 0.11, -6.1, -1.49, 0.22, 8.86, 0.21, EDGE);
            for y in [0.35, -0.55] {
                self.rail(
                    vec3(a * 1.04, y + 0.69, -1.5),
                    vec3(0., y, -1.5),
                    0.28,
                    0.16,
                    SILVER,
                );
            }
            for j in 0..7 {
                self.block(
                    a * 1.31 - 0.07,
                    -5.7 + j as f32 * 0.58,
                    -1.47,
                    0.14,
                    0.27,
                    0.09,
                    STEEL,
                );
            }
        }
        for y in [-6.65, 2.68] {
            self.block(-2.06, y, -1.51, 4.12, 0.62, 3.02, STEEL);
        }
        for i in -1..=1 {
            let x = i as f32 * 1.1;
            let y = if i == 0 { 10.39 } else { 9.04 };
            self.block(x - 0.14, 3.23, -0.93, 0.28, y - 3.23, 0.42, STEEL);
            for j in 0..3 {
                self.rail(
                    vec3(x - 0.36, y - j as f32 * 0.56, -1.03),
                    vec3(x + 0.36, y + 0.29 - j as f32 * 0.56, -1.03),
                    0.44,
                    0.4,
                    WHITE,
                );
            }
        }
        self.pivot(vec3(0., -6., -5.66), Quat::from_rotation_z(-0.49));
        let path = [
            (-2.6, 0.),
            (-2.59, 2.),
            (-3.14, 3.57),
            (-2.55, 5.94),
            (-1.12, 7.56),
            (1.52, 9.1),
            (2.93, 9.26),
            (3.67, 10.32),
        ];
        self.rail(vec3(3.21, -9.6, 0.), vec3(3.21, 9.6, 0.), 0.15, 0.14, WHITE);
        for a in SIDES {
            for (j, p) in path.windows(2).enumerate() {
                let v = |i: usize| vec3(p[i].0, p[i].1 * a, 0.);
                let c = if j == 0 {
                    BLACK
                } else if j == 1 || j == 5 {
                    STEEL
                } else {
                    WHITE
                };
                self.rail(v(0), v(1), if j > 4 { 0.6 } else { 1.13 }, 0.84, c);
                self.block(p[1].0 - 0.31, p[1].1 * a - 0.31, -0.43, 0.62, 0.62, 0.86, c);
            }
            for i in 0..3 {
                self.block(
                    -3.24,
                    a * (0.62 + i as f32 * 0.52),
                    -0.51,
                    1.28,
                    0.19,
                    1.02,
                    EDGE,
                );
            }
        }
    }

    fn umbrella(&mut self) {
        self.pivot(
            vec3(0., -5.4, -4.39),
            Quat::from_rotation_z(0.43) * Quat::from_rotation_x(-0.085),
        );
        self.block(-0.29, -11.89, -0.32, 0.58, 21.8, 0.64, BLACK);
        // Polished tip and hooked handle.
        self.shell(-0.47, -11.91, -0.46, 0.94, 1.04, 0.92, 0.21, STEEL);
        let hook = [
            (0., 9.67),
            (0.45, 10.47),
            (1.29, 10.87),
            (2.27, 10.67),
            (2.91, 9.81),
            (2.91, 8.69),
        ];
        for p in hook.windows(2) {
            let v = |i: usize| vec3(p[i].0, p[i].1, 0.);
            self.rail(v(0), v(1), 0.82, 0.79, CHARCOAL);
            self.block(
                p[1].0 - 0.29,
                p[1].1 - 0.32,
                -0.41,
                0.58,
                0.64,
                0.82,
                CHARCOAL,
            );
        }
        self.block(2.48, 8.24, -0.44, 0.86, 0.5, 0.88, SILVER);
        // Pleated canopy. Alternating high and low edges retain the folded profile.
        let point = |i: usize, y: f32, r: f32| {
            let ang = std::f32::consts::TAU * i as f32 / 16.;
            let r = if i % 2 == 0 { r } else { 0.72 * r };
            vec3(ang.cos() * r, y, ang.sin() * r)
        };
        let levels = [
            (-10.6, 0.37),
            (-4.1, 1.38),
            (0.85, 1.59),
            (1.57, 1.72),
            (3.4, 2.26),
            (3.94, 2.45),
            (4.5, 2.6),
        ];
        for (j, p) in levels.windows(2).enumerate() {
            for i in 0..16 {
                let v = |n: usize, k: usize| point(n, p[k].0, p[k].1);
                let face = [v(i, 0), v(i, 1), v(i + 1, 1), v(i + 1, 0)];
                let c = if j == 2 || j == 4 {
                    BLACK
                } else if i % 2 == 0 {
                    WHITE
                } else {
                    SILVER
                };
                self.quad(face, c, 1.);
                self.quad([face[3], face[2], face[1], face[0]], c, 0.73);
            }
        }
        self.shell(-0.45, 0.83, -1.92, 0.9, 0.88, 0.62, 0.25, STEEL);
        for a in SIDES {
            self.rail(
                vec3(a * 0.13, 1.27, -1.86),
                vec3(a * 1.44, 1.73, -1.86),
                0.83,
                0.38,
                BLACK,
            );
            self.rail(
                vec3(a * 0.1, 1.1, -1.81),
                vec3(a * 0.86, -1.34, -1.81),
                0.46,
                0.32,
                CHARCOAL,
            );
        }
    }
}
