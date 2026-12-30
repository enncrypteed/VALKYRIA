//! The studio and world use the same normalized animation time and geometry.
//! All positions here are relative to the defeated player's feet.
mod collection;
use glam::{Quat, Vec2, Vec3};
use valkyria_models::{
    EntityVertex,
    mobs::player::{self, PlayerAnimState},
};
use valkyria_ui::overlay_state::config::Finisher;
use std::f32::consts::{PI, TAU};

#[derive(Default)]
pub(in crate::session) struct Mesh {
    pub verts: Vec<EntityVertex>,
    pub indices: Vec<u32>,
}
#[derive(Default)]
pub(in crate::session) struct Scene {
    pub skin: Mesh,
    pub props: Mesh,
}
fn noise(i: u32) -> f32 {
    let n = i
        .wrapping_mul(2654435761)
        .rotate_left(13)
        .wrapping_mul(2246822519);
    (n >> 8) as f32 / 16777216.
}
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn color(c: Vec3) -> [f32; 4] {
    [c.x, c.y, c.z, 1.]
}

impl Mesh {
    fn quad(&mut self, q: [Vec3; 4], tint: Vec3) {
        let start = self.verts.len() as u32;
        let normal = (q[1] - q[0])
            .cross(q[2] - q[0])
            .normalize_or_zero()
            .to_array();
        self.verts.extend(q.map(|p| EntityVertex {
            pos: p.to_array(),
            normal,
            uv: [0.5; 2],
            color: color(tint),
        }));
        self.indices
            .extend([start, start + 1, start + 2, start, start + 2, start + 3]);
    }
    fn cube(&mut self, pos: Vec3, scale: Vec3, rot: Quat, tint: Vec3) {
        let [a, b, c] = [Vec3::X, Vec3::Y, Vec3::Z].map(|v| rot * (v * scale * 0.5));
        for (u, v, n) in [(a, b, c), (b, c, a), (c, a, b)] {
            for sign in [-1., 1.] {
                let p = pos + n * sign;
                let v = v * sign;
                self.quad([p - u - v, p + u - v, p + u + v, p - u + v], tint);
            }
        }
    }
    fn line(&mut self, a: Vec3, b: Vec3, width: f32, c: Vec3) {
        let span = b - a;
        if span.length_squared() < 1e-8 || width <= 0. {
            return;
        }
        self.cube(
            (a + b) * 0.5,
            Vec3::new(width, width, span.length() + width),
            Quat::from_rotation_arc(Vec3::Z, span.normalize()),
            c,
        );
    }
    // Taper both ends so a streak stays sharp from any viewing direction.
    fn streak(&mut self, tail: Vec3, tip: Vec3, width: f32, tint: Vec3) {
        let span = tip - tail;
        if width <= 0. || span.length_squared() < 1e-8 {
            return;
        }
        let (u, v) = span.normalize().any_orthonormal_pair();
        let mid = tail.lerp(tip, 0.76);
        let ring = [u, v, -u, -v].map(|d| mid + d * width * 0.5);
        for i in 0..4 {
            let a = ring[i];
            let b = ring[(i + 1) % 4];
            self.facet([a, b, tip], tint.lerp(Vec3::splat(1.18), 0.6));
            self.facet([b, a, tail], tint);
        }
    }

    fn sparks(&mut self, p: Vec3, t: f32, c: Vec3, n: usize) {
        self.spark_cloud(p, t, c, n, false);
    }

    fn spark_cloud(&mut self, p: Vec3, t: f32, c: Vec3, n: usize, wide: bool) {
        let (radius, spread, gravity, base_width, variation) = if wide {
            (0.55, 1.58, 1.46, 0.032, 0.038)
        } else {
            (0.52, 0.86, 0.92, 0.053, 0.026)
        };
        if t <= 0. || t >= 1. {
            return;
        }
        for i in 0..n as u32 {
            let seed = 7 * i;
            let u = (t - noise(seed + 1) * 0.08) / (0.64 + noise(seed + 2) * 0.28);
            if !(0. ..1.).contains(&u) {
                continue;
            }
            let (s, co) = (i as f32 * 2.4).sin_cos();
            let velocity = Vec3::new(co, noise(seed + 3) * 1.48 - 0.38, s)
                * (radius + noise(seed + 4) * spread);
            let at = |age: f32| {
                p + velocity * (1. - (1. - age).powi(3)) - Vec3::Y * (gravity * age * age)
            };
            let width = (base_width + variation * noise(seed + 5)) * (1. - u * u);
            let tint = c.lerp(Vec3::ONE, noise(seed + 6) * 0.65 * (1. - u));
            self.streak(
                at((u - 0.045 - 0.072 * noise(seed + 7)).max(0.)),
                at(u),
                width,
                tint,
            );
        }
    }
    // The local cosmetic mesh is shared by the studio and world passes.
    // Its forward direction is +Z. Apply the animation after shaping it so
    // mirrored panels and their normals stay together during the bank.
    fn drone(&mut self, t: f32, accent: Vec3) {
        if t >= 1. {
            return;
        }
        let first = self.verts.len();
        let shell = Vec3::new(0.915, 0.90, 0.87);
        let underside = Vec3::new(0.66, 0.70, 0.76);
        let graphite = Vec3::new(0.16, 0.18, 0.23);
        let trim = accent.lerp(shell, 0.16);

        // A continuous center fairing with a rounded nose, a narrow painted
        // collar and a dark rear hub. Each pair of rings shares a boundary.
        let rings = [
            (-0.82, 0.008, graphite),
            (-0.80, 0.035, graphite),
            (-0.745, 0.035, graphite),
            (-0.732, 0.050, underside),
            (-0.675, 0.061, graphite),
            (-0.641, 0.067, graphite),
            (-0.632, 0.092, underside),
            (-0.575, 0.097, shell),
            (-0.265, 0.100, shell),
            (0.328, 0.103, shell),
            (0.473, 0.112, shell),
            (0.496, 0.112, graphite),
            (0.532, 0.114, trim),
            (0.720, 0.112, shell),
            (0.815, 0.099, shell),
            (0.884, 0.074, shell),
            (0.925, 0.040, shell),
            (0.938, 0.010, shell),
        ];
        const SIDES: usize = 20;
        let section: [Vec2; SIDES] = std::array::from_fn(|i| {
            let (s, c) = (TAU * i as f32 / SIDES as f32).sin_cos();
            Vec2::new(c, s * 0.94)
        });
        let at = |idx: usize, (z, r, _): (f32, f32, Vec3)| (section[idx % SIDES] * r).extend(z);
        self.verts.reserve(2800);
        self.indices.reserve(4200);
        for i in 0..SIDES {
            for pair in rings.windows(2) {
                let [a, b] = [pair[0], pair[1]];
                self.quad([at(i, a), at(i + 1, a), at(i + 1, b), at(i, b)], b.2);
            }
            for (end, next) in [(rings[0], false), (rings[rings.len() - 1], true)] {
                let [a, b] = [at(i, end), at(i + 1, end)];
                let center = Vec3::Z * end.0;
                let (l, r) = if next { (a, b) } else { (b, a) };
                self.facet([center, l, r], end.2);
            }
        }

        // Continuous upper and lower surfaces, including the leading edge
        // radius. Narrow bands of color are part of the skin, not decals.
        let spans = [0., 0.12, 0.18, 0.36, 0.38, 0.90, 0.97, 1.];
        let chord = [
            (0., 0.),
            (0.032, 0.58),
            (0.14, 0.93),
            (0.34, 1.),
            (0.68, 0.58),
            (0.805, 0.33),
            (0.824, 0.30),
            (0.989, 0.07),
            (1., 0.),
        ];
        for side in [-1., 1.] {
            let point = |span: f32, (along, camber): (f32, f32), face: f32| {
                let front = 0.53 - 0.944 * span;
                let back = -0.596 - 0.04 * ((span - 0.36) / 0.02).clamp(0., 1.);
                let bulge = if face > 0. { 0.064 } else { -0.039 };
                Vec3::new(
                    side * span * 0.82,
                    0.006 * span + bulge * camber * (1. - 0.73 * span),
                    front + (back - front) * along,
                )
            };
            for face in [-1., 1.] {
                for (n, x) in spans.windows(2).enumerate() {
                    for (j, p) in chord.windows(2).enumerate() {
                        let mut q = [
                            point(x[0], p[0], face),
                            point(x[1], p[0], face),
                            point(x[1], p[1], face),
                            point(x[0], p[1], face),
                        ];
                        if side * face < 0. {
                            q.swap(1, 3);
                        }
                        let base = if face > 0. { shell } else { underside };
                        let paint = match (n, j) {
                            (_, 0) => base * 0.89,
                            (3..=5, 5) => base * 0.56,
                            (3..=5, 6..) => base * 0.88,
                            (1, _) => base * 0.93,
                            (0, _) => base * 0.82,
                            _ => base,
                        };
                        self.quad(q, paint);
                    }
                }
            }

            // Thin swept fins extend above and below each wingtip.
            let sections = [
                (-0.163, -0.679, -0.500),
                (-0.142, -0.678, -0.490),
                (0.006, -0.674, -0.400),
                (0.128, -0.675, -0.472),
                (0.152, -0.676, -0.486),
                (0.187, -0.678, -0.505),
            ];
            let fin = |s: (f32, f32, f32), front: bool, outer: f32| {
                Vec3::new(
                    side * (0.819 + outer * 0.009),
                    s.0,
                    if front { s.2 } else { s.1 },
                )
            };
            for (i, pair) in sections.windows(2).enumerate() {
                let (a, b) = (pair[0], pair[1]);
                for f in [-1., 1.] {
                    let mut q = [
                        fin(a, false, f),
                        fin(b, false, f),
                        fin(b, true, f),
                        fin(a, true, f),
                    ];
                    if f * side < 0. {
                        q.swap(1, 3);
                    }
                    self.quad(
                        q,
                        match i {
                            3 => trim,
                            0 | 4 => underside,
                            _ => shell * 0.93,
                        },
                    );
                }
                for edge in [false, true] {
                    self.quad(
                        [
                            fin(a, edge, -1.),
                            fin(a, edge, 1.),
                            fin(b, edge, 1.),
                            fin(b, edge, -1.),
                        ],
                        underside,
                    );
                }
            }
            for s in [sections[0], sections[sections.len() - 1]] {
                self.quad(
                    [
                        fin(s, false, -1.),
                        fin(s, true, -1.),
                        fin(s, true, 1.),
                        fin(s, false, 1.),
                    ],
                    underside,
                );
            }

            // A slim, tapered propeller replaces the rectangular spinning bar.
            let spin = Quat::from_rotation_z(30. * t);
            let blade = |r: f32, w: f32, z: f32| {
                Vec3::Z * (-0.772 + z) + spin * Vec3::new(side * r, side * w, 0.)
            };
            let shape = [
                (0.025, -0.015, 0.014),
                (0.12, -0.021, 0.044),
                (0.205, 0.006, 0.051),
                (0.255, 0.035, 0.048),
            ];
            for (i, pair) in shape.windows(2).enumerate() {
                let (a, b) = (pair[0], pair[1]);
                self.quad(
                    [
                        blade(a.0, a.1, 0.009),
                        blade(b.0, b.1, 0.009),
                        blade(b.0, b.2, -0.009),
                        blade(a.0, a.2, -0.009),
                    ],
                    if i == 2 {
                        trim
                    } else {
                        graphite.lerp(underside, 0.28)
                    },
                );
            }
        }

        let sweep = 1. - t;
        let pos = Vec3::new(
            -2.6 * sweep,
            1.16 + 1.48 * sweep + 0.9 * sweep * sweep,
            -1.25 * sweep,
        );
        let heading = Vec3::new(2.6, -1.48 - 1.8 * sweep, 1.25).normalize();
        let rot = Quat::from_rotation_arc(Vec3::Z, heading) * Quat::from_rotation_z(-0.4 * sweep);
        for vertex in &mut self.verts[first..] {
            vertex.pos = (pos + rot * Vec3::from(vertex.pos)).to_array();
            vertex.normal = (rot * Vec3::from(vertex.normal)).to_array();
        }
    }

    fn facet(&mut self, q: [Vec3; 3], tint: Vec3) {
        let start = self.verts.len() as u32;
        let normal = (q[1] - q[0])
            .cross(q[2] - q[0])
            .normalize_or_zero()
            .to_array();
        self.verts.extend(q.map(|p| EntityVertex {
            pos: p.to_array(),
            normal,
            uv: [0.5; 2],
            color: color(tint),
        }));
        self.indices.extend([start, start + 1, start + 2]);
    }
    fn balloons(&mut self, root: Vec3, t: f32, s: f32, c: Vec3) {
        if s < 0.001 {
            return;
        }
        let cord = Vec3::new(0.82, 0.87, 0.94);
        for (i, (x, y, z, tint)) in [
            (-0.49, 0., -0.19, c.lerp(Vec3::new(0.16, 0.22, 0.31), 0.56)),
            (0.49, 0.1, -0.15, c.lerp(Vec3::ONE, 0.73)),
            (0., 0.48, 0.27, c),
        ]
        .into_iter()
        .enumerate()
        {
            let phase = t * 8. + i as f32 * 2.;
            let wave = 0.07 * phase.sin();
            let tilt = Quat::from_rotation_z(-0.25 * x + 0.07 * phase.cos());
            let center = root + Vec3::new(x + wave, 1.51 + y + 0.05 * phase.cos(), z) * s;
            let local = |v: Vec3| center + tilt * v * s;
            let knot = local(-0.50 * Vec3::Y);
            // Slack bows out before the cables pull tight.
            let mut last = root;
            for step in 1..=6 {
                let k = step as f32 / 6.;
                let next = root.lerp(knot, k)
                    + Vec3::new(wave + x * (1. - ease(t * 4.)), 0., 0.05)
                        * (PI * k).sin()
                        * s
                        * 0.45;
                self.line(last, next, 0.024 * s, cord);
                last = next;
            }
            // Round shoulders taper into a pinched neck and a flared tied end.
            let profile = [
                (-0.57, 0.062),
                (-0.50, 0.02),
                (-0.477, 0.045),
                (-0.45, 0.032),
                (-0.37, 0.142),
                (-0.24, 0.25),
                (-0.08, 0.32),
                (0.06, 0.347),
                (0.19, 0.33),
                (0.31, 0.27),
                (0.40, 0.172),
                (0.438, 0.09),
                (0.45, 0.),
            ];
            for j in 0..14 {
                let radial = |i: usize| {
                    let (sn, cs) = (TAU * i as f32 / 14.).sin_cos();
                    Vec3::new(cs, 0., sn)
                };
                let (a, b) = (radial(j), radial(j + 1));
                for pair in profile.windows(2) {
                    let [(h0, r0), (h1, r1)] = [pair[0], pair[1]];
                    let surface = |d: Vec3, h: f32, r: f32| local(Vec3::Y * h + d * r);
                    let normal =
                        tilt * ((a + b) * 0.5 * (h1 - h0) + Vec3::Y * (r0 - r1)).normalize();
                    let spec = normal.dot(Vec3::new(-0.47, 0.51, 0.72)).max(0.);
                    let rim = normal.dot(Vec3::new(0.78, 0.58, -0.23)).max(0.);
                    let fill = tint * (0.93 + 0.21 * normal.y);
                    let shine = (0.74 * spec.powi(15) + 0.20 * rim.powi(8)).min(1.);
                    self.quad(
                        [
                            surface(a, h0, r0),
                            surface(a, h1, r1),
                            surface(b, h1, r1),
                            surface(b, h0, r0),
                        ],
                        fill.lerp(Vec3::ONE, shine),
                    );
                }
            }
        }
    }

    // A broad, tapered stroke. Only the leading edge is white.
    fn bolt(&mut self, t: f32, accent: Vec3) {
        if !(0.045..0.61).contains(&t) {
            return;
        }
        let front = ease((t - 0.045) / 0.225);
        let collapse = ease((t - 0.31) / 0.3);
        let white = Vec3::new(1.07, 1.09, 1.12);
        let w = (1. - collapse) * (0.82 + 0.18 * front);
        // Joining the sections with shared corners avoids gaps at sharp bends.
        let joints = [
            (0.51, 3.98, 0.11),
            (-0.39, 2.77, 0.16),
            (0.27, 2.925, 0.132),
            (-0.165, 2.07, 0.08),
            (0.16, 2.14, 0.055),
            (0., 1.13, 0.0),
        ];
        for (i, pair) in joints.windows(2).enumerate() {
            let u = (front * 5. - i as f32).clamp(0., 1.);
            if u == 0. {
                break;
            }
            let edge = |j: (f32, f32, f32), f: f32, depth: f32| {
                Vec3::new(j.0 + j.2 * f * w, j.1, 0.10 + 0.056 * w * depth)
            };
            let a = |f, z| edge(pair[0], f, z);
            let b = |f, z| a(f, z).lerp(edge(pair[1], f, z), u);
            for z in [-1., 1.] {
                for (l, r, c) in [
                    (-1., -0.51, accent),
                    (-0.51, 0.64, white),
                    (0.64, 1., accent.lerp(white, 0.38)),
                ] {
                    self.quad([a(l, z), a(r, z), b(r, z), b(l, z)], c)
                }
                self.quad([a(z, -1.), a(z, 1.), b(z, 1.), b(z, -1.)], accent);
            }
        }
        let f = ease((t - 0.147) / 0.139);
        if f > 0. {
            let a = Vec3::new(-0.18, 3.06, 0.1);
            let b = a + Vec3::new(-0.54, -0.27, 0.1) * f;
            self.line(a, b, 0.055 * w, accent);
            self.streak(b, b + Vec3::new(-0.23, -0.54, 0.12) * f, 0.059 * w, white);
        }
    }

    fn drone_impact(&mut self, center: Vec3, t: f32, accent: Vec3, count: usize) {
        let hot = Vec3::new(1., 0.48, 0.095);
        self.spark_cloud(center, t * 1.13, hot, count, true);
        let dir = |a: f32| Vec3::new(a.cos(), 0., a.sin());
        // A short white center, then a broken expanding pressure wave.
        if t < 0.24 {
            for j in 0..12 {
                let a = j as f32 * 2.4;
                let axis = dir(a) + Vec3::Y * (noise(j + 1) * 1.7 - 0.84);
                let reach = (0.64 + noise(j + 64) * 0.48) * (0.36 + ease(t / 0.18));
                self.streak(
                    center - axis * 0.25,
                    center + axis * reach,
                    0.31 * (1. - t / 0.24),
                    hot.lerp(Vec3::ONE, 0.55),
                );
            }
        }
        for layer in 0..2 {
            let u = (t - 0.094 * layer as f32) / 0.51;
            if !(0. ..1.).contains(&u) {
                continue;
            }
            let size = 1. - (1. - u).powi(3);
            let radius = 0.17 + size * (1.57 - 0.36 * layer as f32);
            let origin = center - Vec3::Y * (size * (0.25 + 0.21 * layer as f32));
            for j in 0..8 {
                let phase = j as f32 * TAU / 8. + u * 0.52 + layer as f32;
                let length = 0.79 - u * (0.18 + 0.51 * noise(j + 8));
                for k in 0..5 {
                    let point = |idx: usize| {
                        let f = idx as f32 / 5.;
                        origin + dir(phase + f * length) * radius
                    };
                    let w = (1. - u) * (0.081 - 0.012 * k as f32) / (1. + layer as f32);
                    self.line(
                        point(k),
                        point(k + 1),
                        w,
                        if layer == 0 {
                            hot.lerp(Vec3::ONE, 0.35)
                        } else {
                            accent
                        },
                    );
                }
            }
        }
    }

    fn bolt_impact(&mut self, center: Vec3, t: f32, hue: Vec3, count: usize) {
        let core = Vec3::splat(1.12);
        self.sparks(center, t, hue, count.div_ceil(6));
        let f = (t / 0.56).min(1.);
        if f >= 1. {
            return;
        }
        // One slim tilted wave, broken into four swept arcs.
        let q = Quat::from_rotation_x(-0.36);
        let radius = 0.17 + 1.21 * (1. - (1. - f).powi(3));
        for j in 0..4 {
            let base = j as f32 * PI * 0.5 + 0.71 * f;
            for k in 0..8 {
                let edge = |i: usize, outer: bool| {
                    let u = i as f32 / 8.;
                    let angle = base + u * (1.48 - 0.48 * f);
                    let dir = q * Vec3::new(angle.cos(), 0., angle.sin());
                    let w = (1. - f) * (0.139 - 0.112 * u);
                    let r = if outer { radius } else { radius - w };
                    center + dir * r - Vec3::Y * (0.092 * f + if outer { 0. } else { 0.57 * w })
                };
                self.quad(
                    [
                        edge(k, false),
                        edge(k, true),
                        edge(k + 1, true),
                        edge(k + 1, false),
                    ],
                    hue.lerp(core, 0.76 - k as f32 * 0.074),
                );
            }
        }
        if t < 0.24 {
            let u = t / 0.24;
            for i in 0..6 {
                let a = TAU * i as f32 / 6. + 0.25;
                let axis = Vec3::new(a.cos(), a.sin(), 0.22);
                let r = (0.52 + 0.56 * ease(u)) * if i % 2 == 0 { 1. } else { 0.72 };
                self.streak(
                    center + axis * (u * r),
                    center + axis * r,
                    0.19 * (1. - u),
                    core,
                );
            }
        }
    }
}

fn pivot(q: &[EntityVertex]) -> Vec3 {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for v in q {
        let p = Vec3::from(v.pos);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo + hi) * 0.5
}

impl Scene {
    pub fn sample(style: Finisher, t: f32, slim: bool) -> Self {
        Self::player(style, t, slim, Quat::IDENTITY)
    }

    fn orient_skin(mut self, rotation: Quat) -> Self {
        if rotation != Quat::IDENTITY {
            for v in &mut self.skin.verts {
                v.pos = (rotation * Vec3::from(v.pos)).to_array();
                v.normal = (rotation * Vec3::from(v.normal)).to_array();
            }
        }
        self
    }

    pub(super) fn player(style: Finisher, t: f32, slim: bool, rotation: Quat) -> Self {
        let t = t.clamp(0., 1.);
        let mut scene = Self::default();
        let mut anim = PlayerAnimState::default();
        anim.slim_arms = slim;
        player::build_player_mesh(
            [0.; 3],
            &anim,
            &mut scene.skin.verts,
            &mut scene.skin.indices,
        );
        scene.orient_skin(rotation).animate(style, t, None)
    }

    pub fn pig(style: Finisher, t: f32) -> Self {
        let mut mesh = Mesh::default();
        valkyria_models::mobs::build_mob_mesh(
            90,
            [0.; 3],
            &Default::default(),
            &mut mesh.verts,
            &mut mesh.indices,
        );
        Self {
            skin: mesh,
            ..Default::default()
        }
        .animate(style, t, Some(0.9))
    }

    pub fn animal(
        style: Finisher,
        t: f32,
        batch: &valkyria_render::LitEntityBatch,
        height: f32,
        rotation: Quat,
    ) -> Self {
        let skin = Mesh {
            verts: batch.verts.clone(),
            indices: batch.indices.clone(),
        };
        Self {
            skin,
            ..Default::default()
        }
        .orient_skin(rotation)
        .animate(style, t, Some(height))
    }

    fn animate(self, style: Finisher, t: f32, animal: Option<f32>) -> Self {
        let mut scene = self;
        let t = if t.is_finite() { t.clamp(0., 1.) } else { 1. };
        let center_y = animal.map_or(1.13, |h| h * 0.56);
        let accent = Vec3::from(style.color.map(|n| n as f32 / 255.));
        let sparks = style.amount.min(100) as usize;
        match Finisher::valid_or_default(style.kind) {
            4.. => scene.special(style.kind, t, accent, sparks, animal.unwrap_or(2.)),
            1 => scene.lift(t, accent, sparks, animal),
            2 => scene.snap(t, accent, sparks, animal.unwrap_or(2.)),
            mode => {
                let delay = if mode == 0 { 0.30 } else { 0.27 };
                if mode == 0 {
                    scene.props.drone(t / delay, accent);
                } else {
                    scene.props.bolt(t, accent);
                }
                for vertex in &mut scene.props.verts {
                    vertex.pos[1] += center_y - 1.13;
                }
                if t >= delay {
                    let p = (t - delay) / (1. - delay);
                    scene.scatter(p, mode == 3, animal.is_some());
                    let center = Vec3::new(0., center_y, 0.);
                    if mode == 0 {
                        scene.props.drone_impact(center, p, accent, sparks);
                    } else {
                        scene.props.bolt_impact(center, p, accent, sparks);
                    }
                }
            }
        }
        let fade = 1. - ease((t - 0.84) / 0.16);
        let size = style.size as f32 / 100.;
        for mesh in [&mut scene.skin, &mut scene.props] {
            for vert in &mut mesh.verts {
                vert.pos = (Vec3::from(vert.pos) * size).to_array();
                vert.color[3] *= fade;
            }
        }
        scene
    }

    fn scatter(&mut self, t: f32, up: bool, animal: bool) {
        let (radius, spread, speed, gravity, spin_x, spin_z, fade_start, fade_len) = if up {
            (0.84, 0.54, 3.58, 4.9, 3.9, 3.1, 0.36, 0.61)
        } else {
            (1.45, 1.15, 2.65, 5.8, 7., 6., 0.56, 0.44)
        };
        // ModelPlayer emits six base boxes followed by wear parts. Each
        // overlay follows the same transform as the limb underneath.
        for (idx, part) in self.skin.verts.chunks_mut(24).enumerate() {
            let i = if animal {
                idx as u32
            } else {
                [0, 1, 2, 3, 4, 5, 0, 1, 3, 2, 5, 4][idx]
            };
            let center = pivot(part);
            let angle = i as f32 * 2.4;
            let travel = Vec3::new(angle.cos(), 0., angle.sin()) * t * (radius + noise(i) * spread);
            let vy = speed + noise(i + 9) * 1.35;
            let y = (center.y + vy * t - gravity * t * t).max(0.18);
            let rotation = Quat::from_rotation_x(spin_x * t * angle.cos())
                * Quat::from_rotation_z(spin_z * t * angle.sin());
            for v in part {
                let offset =
                    (Vec3::from(v.pos) - center) * (1. - ease((t - fade_start) / fade_len));
                v.pos = (center.with_y(y) + travel + rotation * offset).to_array();
                v.normal = (rotation * Vec3::from(v.normal)).to_array();
            }
        }
    }

    fn lift(&mut self, t: f32, c: Vec3, count: usize, animal: Option<f32>) {
        let s = 1. - ease((t - 0.85) / 0.15);
        let taut = ((t - 0.12) / 0.88).clamp(0., 1.);
        let rise = 1.48 * taut * taut + 0.32 * ease(taut * 3.4);
        let bob = (taut * 5.2).sin() * 0.115;
        let anchor = animal.map_or(1.43, |height| height * 0.68);
        let root = Vec3::new(bob, anchor + rise, 0.);
        let sway = (taut * 7.).sin() * (-1.95 * taut).exp();
        let lean =
            Quat::from_rotation_z(-0.34 * sway) * Quat::from_rotation_x(-0.26 * ease(t * 5.));
        for (idx, part) in self.skin.verts.chunks_mut(24).enumerate() {
            let center = pivot(part);
            if let Some(height) = animal {
                // Keep the head, back and accessories together. Feet can
                // swing about their top edge as the tether takes the weight.
                let ankle = center.with_y(part.iter().map(|v| v.pos[1]).fold(0., f32::max));
                let bend = if center.y < height * 0.38 {
                    Quat::from_rotation_x(0.33 * sway * center.z.signum())
                } else {
                    Quat::IDENTITY
                };
                for v in part {
                    let local = ankle + bend * (Vec3::from(v.pos) - ankle) - Vec3::Y * anchor;
                    v.pos = (root + lean * local * s).to_array();
                    v.normal = (lean * bend * Vec3::from(v.normal)).to_array();
                }
                continue;
            }
            let i = [0, 1, 2, 3, 4, 5, 0, 1, 3, 2, 5, 4][idx];
            let hinge = center.with_y([1.51, 1.43, 1.40, 1.40, 0.75, 0.75][i]);
            let side = center.x.signum();
            let pull = ease(t * 6.);
            let swing = (t * 11. + i as f32 * 1.2).sin() * (-1.8 * t).exp();
            let bend = match i {
                0 => Quat::from_rotation_x(0.42 * pull + 0.16 * sway),
                1 => Quat::IDENTITY,
                2 | 3 => {
                    Quat::from_rotation_z(side * (0.34 + 0.27 * swing) * pull)
                        * Quat::from_rotation_x(0.35 * sway)
                }
                _ => {
                    Quat::from_rotation_x((0.36 + 0.49 * swing) * pull)
                        * Quat::from_rotation_z(side * 0.18 * pull)
                }
            };
            for v in part {
                let p = hinge + bend * (Vec3::from(v.pos) - hinge) - Vec3::Y * 1.43;
                v.pos = (root + lean * p * s).to_array();
                v.normal = (lean * bend * Vec3::from(v.normal)).to_array();
            }
        }
        let knot = root + lean * Vec3::Y * animal.map_or(0.38, |h| h * 0.12) * s;
        self.props.balloons(knot, t, s * ease(t * 6.7 + 0.12), c);
        for i in 0..count.div_ceil(14) {
            let a = i as f32 * 2.4;
            let k = (noise(i as u32) + t * 0.95).fract();
            let p = root + Vec3::new(a.sin() * 0.87, 1.25 - 2.85 * k, a.cos() * 0.7);
            self.props.cube(
                p,
                Vec3::new(0.062, 0.118, 0.019) * s * (PI * k).sin(),
                Quat::from_rotation_y(a + 14. * t) * Quat::from_rotation_z(a + 8. * t),
                c.lerp(Vec3::ONE, k),
            );
        }
    }

    // A diagonal wave turns the original skin into tumbling tiles. Nearby
    // tiles share a launch direction, and shrink as they separate.
    fn snap(&mut self, t: f32, c: Vec3, count: usize, height: f32) {
        let source = std::mem::take(&mut self.skin.verts);
        self.skin.indices.clear();
        let size = height.clamp(0.4, 2.);
        let tint = c.lerp(Vec3::ONE, 0.36);
        let front = |x: f32| height * (1. - (t - 0.085) * 1.46) + 0.45 * x;
        if t < 0.2 {
            let s = (PI * t / 0.20).sin().max(0.);
            let p = Vec3::new(0.31, height * 0.86, 0.336);
            for i in 0..4 {
                let a = i as f32 * PI * 0.5 + 0.22;
                let axis = Vec3::new(a.cos(), a.sin(), 0.);
                self.props.streak(
                    p - axis * 0.033,
                    p + axis * s * if i % 2 == 0 { 0.21 } else { 0.31 },
                    0.08 * s,
                    tint,
                );
            }
        }
        // Only a handful of secondary flecks trace the moving edge.
        for i in 0..count.div_ceil(7) as u32 {
            let lag = 0.08 + noise(i + 9) * 0.56;
            let u = ((t - lag) / 0.32).clamp(0., 1.);
            if u <= 0. || u >= 1. {
                continue;
            }
            let x = (noise(i + 32) - 0.5) * 0.68;
            let y = (height * (1. - (lag - 0.085) * 1.46) + 0.45 * x).clamp(0., height);
            let p = Vec3::new(
                x + 0.96 * u,
                y + 0.54 * u * u,
                0.29 + 0.075 * (i as f32).sin(),
            );
            self.props.cube(
                p,
                Vec3::splat((PI * u).sin() * 0.085),
                Quat::from_rotation_z(0.5 + u * 1.6),
                tint,
            )
        }
        for (face, q) in source.chunks_exact(4).enumerate() {
            let pos = |i: usize| Vec3::from(q[i].pos);
            let uv = |i: usize| Vec2::from(q[i].uv);
            let point = |u: f32, v: f32| pos(0) + (pos(1) - pos(0)) * u + (pos(3) - pos(0)) * v;
            for row in 0..3 {
                for col in 0..3 {
                    let i = (9 * face + 3 * row + col) as u32;
                    let a = col as f32 / 3.;
                    let b = row as f32 / 3.;
                    let p = point(a + 1. / 6., b + 1. / 6.);
                    let age = ((p.y - front(p.x)) / height + noise(i + 7) * 0.064) / 0.31;
                    if age >= 1. {
                        continue;
                    }
                    let u = age.max(0.);
                    let arc = u * u;
                    let wave = 3. * p.y / size + u * 3.1;
                    let drift = Vec3::new(
                        (0.62 + 0.51 * noise(i + 5)) * u,
                        0.26 * u + (0.24 + 0.27 * noise(i + 1)) * arc,
                        0.25 * wave.sin() * u,
                    );
                    let rotation = Quat::from_rotation_z(-u * (0.21 + noise(i + 49)))
                        * Quat::from_rotation_y(u * wave.sin() * 1.7);
                    let f = 1. - ease(u * u);
                    let light = 1. - ease(((age - 0.09).abs() / 0.24).min(1.));
                    let start = self.skin.verts.len() as u32;
                    for (x, y) in [
                        (a, b),
                        (a + 1. / 3., b),
                        (a + 1. / 3., b + 1. / 3.),
                        (a, b + 1. / 3.),
                    ] {
                        let mut v = q[0];
                        v.pos = (p + drift + rotation * (point(x, y) - p) * f).to_array();
                        v.normal = (rotation * Vec3::from(v.normal)).to_array();
                        v.uv = (uv(0) + (uv(1) - uv(0)) * x + (uv(3) - uv(0)) * y).to_array();
                        for k in 0..3 {
                            v.color[k] *= 1. + light * (0.13 + 0.92 * c[k]);
                        }
                        self.skin.verts.push(v);
                    }
                    self.skin.indices.extend([
                        start,
                        start + 1,
                        start + 2,
                        start,
                        start + 2,
                        start + 3,
                    ]);
                }
            }
        }
    }
}
