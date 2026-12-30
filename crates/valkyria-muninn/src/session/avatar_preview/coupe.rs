//! A miniature track coupe. Coordinates in metres, nose at -X, roof at +Y.
//! Keep the rigid mesh shared by wardrobe thumbnails, fitting room and world.
use super::{Model, Quat, Vec3, vec3};
use std::sync::OnceLock;
type Face = ([Vec3; 4], [f32; 3]);
const PAINT: u32 = 0x202126;
const SKY: u32 = 0x54565e;
const DEEP: u32 = 0x08090c;
const DARK: u32 = 0x07080b;
const TIRE: u32 = 0x151519;
const GLASS: u32 = 0x18202b;
// Porsche AG, 911 GT3 (992 PDK), February 2021 technical data, pp. 3-4.
// https://newsroom.porsche.com/dam/jcr%3Ac6103be6-b5dd-47bf-a63c-60b90049721c/Ficha%20911%20GT3%20992%20-%20cambio%20PDK.pdf
// Metres. The body samples are hand-shaped, dimensioned to the factory envelope.
const LENGTH: f32 = 4.573;
const WIDTH: f32 = 1.852;
const MIRRORS: f32 = 2.027;
const HEIGHT: f32 = 1.279;
const WHEELBASE: f32 = 2.457;
const SCALE: f32 = 14. / LENGTH;
const ANGLE: f32 = -0.235;
const BACK: f32 = 2.;
#[derive(Clone, Copy)]
struct Axle {
    x: f32,
    track: f32,
    section: f32,
    aspect: f32,
    inches: f32,
    disc: f32,
}
impl Axle {
    fn rim(self) -> f32 {
        self.inches * 0.0254 / 2.
    }
    fn radius(self) -> f32 {
        self.rim() + self.section * self.aspect
    }
}
// Split the total overhang using the front/rear pixel ratio in Porsche P21_0091.
const FRONT: f32 = -LENGTH / 2. + (LENGTH - WHEELBASE) * 122. / (122. + 137.);
const AXLES: [Axle; 2] = [
    Axle {
        x: FRONT,
        track: 1.601,
        section: 0.255,
        aspect: 0.35,
        inches: 20.,
        disc: 0.408,
    },
    Axle {
        x: FRONT + WHEELBASE,
        track: 1.553,
        section: 0.315,
        aspect: 0.30,
        inches: 21.,
        disc: 0.380,
    },
];

fn build() -> Vec<Face> {
    let mut faces = Vec::new();
    let mut m = Model {
        emit: |q, c| faces.push((q, c)),
        rotation: Quat::IDENTITY,
        origin: Vec3::ZERO,
    };
    m.coupe_body();
    // Calibrate the span between splitter and exhaust before adding round tyres.
    let (mut front, mut rear) = (f32::MAX, f32::MIN);
    for (q, _) in &faces {
        for v in q {
            front = front.min(v.y);
            rear = rear.max(v.y);
        }
    }
    for (q, _) in &mut faces {
        for v in q {
            v.y = ((v.y - front) / (rear - front) - 0.5) * LENGTH;
        }
    }
    let mut m = Model {
        emit: |q, c| faces.push((q, c)),
        rotation: Quat::IDENTITY,
        origin: Vec3::ZERO,
    };
    for axle in AXLES {
        for side in [-1., 1.] {
            m.coupe_wheel(axle, side);
        }
    }
    // Roll in the plane of the player's back. No pitch, stand-off, or mounting blocks.
    let roll = Quat::from_rotation_z(ANGLE);
    let top = faces
        .iter()
        .flat_map(|(q, _)| q)
        .map(|p| (roll * *p).y)
        .fold(f32::MIN, f32::max);
    let origin = vec3(0., -0.25 - top * SCALE, -BACK);
    for (q, _) in &mut faces {
        for p in q {
            *p = origin + roll * *p * SCALE;
        }
    }
    faces
}
pub(super) fn draw(mut emit: impl FnMut([Vec3; 4], [f32; 3])) {
    static MESH: OnceLock<Vec<Face>> = OnceLock::new();
    for &(q, c) in MESH.get_or_init(build) {
        emit(q, c);
    }
}
impl<F: FnMut([Vec3; 4], [f32; 3])> Model<F> {
    fn panel(&mut self, mut q: [Vec3; 4], out: Vec3, color: u32) {
        let n = (q[1] - q[0]).cross(q[3] - q[0]);
        if n.dot(out) < 0. {
            q.swap(1, 3);
        }
        if n.length_squared() < 1e-14 {
            return;
        }
        let normal = if n.dot(out) < 0. { -n } else { n };
        let gain = 0.91 + 0.24 * normal.normalize().dot(vec3(-0.25, 0.84, 0.45));
        self.quad(q.map(|v| vec3(-v.z, v.x, -v.y)), color, gain);
    }
    fn part(&mut self, c: Vec3, size: Vec3, color: u32) {
        let old = self.origin;
        self.origin += self.rotation * (vec3(-c.z, c.x, -c.y));
        let b = vec3(size.z, size.x, size.y);
        self.block(-b.x / 2., -b.y / 2., -b.z / 2., b.x, b.y, b.z, color);
        self.origin = old;
    }
    fn coupe_body(&mut self) {
        // Longitudinal stations: bumper, shoulder, centre hood, raised fender.
        let stations = [
            (-2.28, 0.56, 0.45, 0.43),
            (-2.22, 0.75, 0.50, 0.53),
            (-2.06, 0.87, 0.56, 0.64),
            (-1.84, 0.91, 0.60, 0.73),
            (-1.69, 0.92, 0.62, 0.76),
            (-1.55, 0.93, 0.64, 0.79),
            (-1.32, 0.93, 0.67, 0.81),
            (-1.03, 0.90, 0.70, 0.79),
            (-0.88, 0.89, 0.73, 0.77),
            (-0.78, 0.87, 0.74, 0.77),
            (-0.32, 0.875, 0.75, 0.76),
            (0.42, 0.87, 0.76, 0.78),
            (0.77, 0.916, 0.785, 0.824),
            (0.88, 0.93, 0.79, 0.84),
            (1.22, 0.965, 0.82, 0.87),
            (1.55, 0.96, 0.83, 0.86),
            (1.601, 0.95, 0.825, 0.85),
            (1.88, 0.925, 0.81, 0.82),
            (2.14, 0.86, 0.77, 0.76),
            (2.28, 0.68, 0.70, 0.68),
        ];

        for side in [-1_f32, 1.] {
            let z = Vec3::Z * side;
            let row = |(x, w, c, h): (f32, f32, f32, f32)| {
                let station = ((x + 2.3515) / 4.7495 - 0.5) * LENGTH;
                let axle = AXLES[usize::from(x > 0.)];
                let dist = (station - axle.x).abs();
                let r = axle.radius();
                let arch = if dist < r + 0.045 {
                    r + ((r + 0.044).powi(2) - dist * dist).max(0.).sqrt()
                } else {
                    0.15
                };
                let p = |y, f| vec3(x, y, w * (WIDTH / 1.93) * f * side);
                [
                    p(c, 0.),
                    p(c + 0.008, 0.54),
                    p(h, 0.79),
                    p(h - 0.03, 0.93),
                    p((h - 0.13).max(arch + 0.008), 1.),
                    p(arch, 0.98),
                    p(arch, 0.74),
                ]
            };
            for pair in stations.windows(2) {
                let a = row(pair[0]);
                let b = row(pair[1]);
                for (i, color) in [PAINT, 0x36383e, SKY, 0x191a1f, 0x111217, DEEP]
                    .into_iter()
                    .enumerate()
                {
                    self.panel(
                        [a[i], b[i], b[i + 1], a[i + 1]],
                        if i < 3 {
                            Vec3::Y
                        } else if i == 5 {
                            -Vec3::Y
                        } else {
                            z
                        },
                        color,
                    );
                }
            }
            for &(x, w, c, h) in &[stations[0], stations[stations.len() - 1]] {
                let a = row((x, w, c, h));
                for i in 0..5 {
                    let q = [
                        a[i],
                        a[i + 1],
                        vec3(x, 0.13, a[i + 1].z),
                        vec3(x, 0.13, a[i].z),
                    ];
                    self.panel(q, Vec3::X * x, PAINT);
                }
            }
            self.part(vec3(0., 0.144, 0.798 * side), vec3(1.63, 0.092, 0.17), DARK);
            self.part(vec3(0., 0.21, 0.838 * side), vec3(1.63, 0.044, 0.035), SKY);
            // Roof bows, windscreen, side lights and curved rear quarter.
            let roof = [
                (-0.96, 0.736, 0.688),
                (-0.80, 0.845, 0.665),
                (-0.29, 1.157, 0.59),
                (-0.13, 1.237, 0.565),
                (0.14, HEIGHT, 0.553),
                (0.47, 1.273, 0.56),
                (0.74, 1.23, 0.568),
                (1.02, 1.141, 0.59),
                (1.49, 0.918, 0.625),
                (1.73, 0.816, 0.65),
            ];
            let bow = |(x, y, w): (f32, f32, f32)| {
                [
                    vec3(x, y, 0.),
                    vec3(x, y - 0.018, w * 0.94 * side),
                    vec3(x, y - 0.056, w * side),
                    vec3(x, 0.767, 0.765 * side),
                ]
            };
            for (i, pair) in roof.windows(2).enumerate() {
                let a = bow(pair[0]);
                let b = bow(pair[1]);
                let color = match i {
                    0 | 2 | 6 | 8 => GLASS,
                    1 => 0x374555,
                    7 => 0x293342,
                    _ => PAINT,
                };
                self.panel([a[0], b[0], b[1], a[1]], Vec3::Y, color);
                self.panel([a[1], b[1], b[2], a[2]], Vec3::Y + z, SKY);
                self.panel(
                    [a[2], b[2], b[3], a[3]],
                    z,
                    if i == 8 {
                        PAINT
                    } else if i == 3 || i == 6 {
                        0x2d3742
                    } else {
                        GLASS
                    },
                );
            }
            let mut strip = |a: Vec3, b: Vec3, w: f32, col| {
                self.panel([a, b, b + Vec3::X * w, a + Vec3::X * w], z, col)
            };
            strip(
                vec3(0.36, 1.218, 0.573 * side),
                vec3(0.36, 0.769, 0.772 * side),
                0.053,
                DARK,
            );
            strip(
                vec3(-0.065, 1.205, 0.55 * side),
                vec3(-0.754, 0.836, 0.681 * side),
                0.045,
                0x61636a,
            );
            self.part(
                vec3(-0.577, 0.799, 0.8 * side),
                vec3(0.066, 0.06, 0.22),
                DARK,
            );
            self.part(
                vec3(-0.58, 0.85, (MIRRORS / 2. - 0.072) * side),
                vec3(0.172, 0.084, 0.144),
                PAINT,
            );
            self.part(
                vec3(-0.49, 0.849, (MIRRORS / 2. - 0.074) * side),
                vec3(0.012, 0.065, 0.114),
                0xb6d5f1,
            );
            self.part(
                vec3(0.522, 0.652, 0.859 * side),
                vec3(0.164, 0.028, 0.018),
                DARK,
            );

            // Slanted oval LED buckets.
            let center = vec3(-1.936, 0.75, 0.668 * side);
            let right = vec3(0., 0., side);
            let up = vec3(0.914, 0.406, 0.);
            let normal = vec3(-0.406, 0.914, 0.);
            // The bezels return into the front fender along the full perimeter.
            let bezel = |t: f32| center + right * (0.145 * t.cos()) + up * (0.184 * t.sin());
            for j in 0..12 {
                let t = j as f32 * std::f32::consts::TAU / 12.;
                let a = bezel(t);
                let b = bezel(t + std::f32::consts::TAU / 12.);
                let sink = Vec3::Y * 0.196;
                self.panel(
                    [a, b, b - sink, a - sink],
                    a - center,
                    if t.sin() > 0. { PAINT } else { DEEP },
                );
            }
            for (r, offset, col) in [
                (1., 0., DARK),
                (0.84, 0.009, 0xd1ebff),
                (0.66, 0.016, 0x5c7c97),
                (0.46, 0.023, 0xffffff),
            ] {
                let p = |t: f32| {
                    center
                        + normal * offset
                        + right * (0.145 * r * t.cos())
                        + up * (0.184 * r * t.sin())
                };
                for j in 0..6 {
                    let t = j as f32 * std::f32::consts::TAU / 12.;
                    let step = std::f32::consts::TAU / 12.;
                    self.panel(
                        [
                            center + normal * offset,
                            p(t),
                            p(t + step),
                            p(t + 2. * step),
                        ],
                        normal,
                        col,
                    );
                }
            }
            // Four small daytime-running lamps in each recessed headlight.
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    let p = center + normal * 0.021 + up * (0.067 * x) + right * (0.058 * y);
                    let u = right * 0.016;
                    let v = up * 0.017;
                    self.panel(
                        [p - u - v, p + u - v, p + u + v, p - u + v],
                        normal,
                        0xf0ffff,
                    );
                }
            }
            // Body crease, flush door shut lines and the windshield's sky reflection.
            for pair in stations.windows(2) {
                let (x, _, _, _) = pair[0];
                if (-2.06..=-1.03).contains(&x) {
                    let edge = |(x, w, c, _): (f32, f32, f32, f32), f: f32| {
                        vec3(x, c + 0.012, w * (WIDTH / 1.93) * f * side)
                    };
                    self.panel(
                        [
                            edge(pair[0], 0.49),
                            edge(pair[1], 0.49),
                            edge(pair[1], 0.514),
                            edge(pair[0], 0.514),
                        ],
                        Vec3::Y,
                        DEEP,
                    );
                }
            }
            for (x, w) in [(-0.749, 0.842_f32), (0.677, 0.868)] {
                let p = |x, y, d: f32| vec3(x, y, (w + d) * side);
                self.panel(
                    [
                        p(x, 0.232, 0.),
                        p(x + 0.014, 0.232, 0.),
                        p(x + 0.014, 0.684, 0.003),
                        p(x, 0.684, 0.003),
                    ],
                    z,
                    DEEP,
                );
            }
            let glass = |x, y, w| vec3(x, y, side * w);
            self.panel(
                [
                    glass(-0.789, 0.856, 0.),
                    glass(-0.789, 0.839, 0.615),
                    glass(-0.744, 0.867, 0.605),
                    glass(-0.744, 0.886, 0.),
                ],
                Vec3::Y,
                0x507298,
            );
            self.panel(
                [
                    glass(-0.74, 0.883, 0.628),
                    glass(-0.292, 1.161, 0.553),
                    glass(-0.292, 1.157, 0.579),
                    glass(-0.74, 0.875, 0.652),
                ],
                Vec3::Y,
                0x9caab5,
            );
            // Twin horizontal grille slats, set inside the intake surround.
            for dy in [0.255, 0.327] {
                self.panel(
                    [
                        vec3(-2.31, dy, 0.),
                        vec3(-2.31, dy, 0.491 * side),
                        vec3(-2.31, dy + 0.014, 0.491 * side),
                        vec3(-2.31, dy + 0.014, 0.),
                    ],
                    -Vec3::X,
                    0x414247,
                );
            }
            let vent = |x, y, w| vec3(x, y, w * side);
            self.panel(
                [
                    vent(-1.95, 0.602, 0.16),
                    vent(-1.95, 0.602, 0.376),
                    vent(-1.63, 0.647, 0.34),
                    vent(-1.63, 0.647, 0.185),
                ],
                Vec3::Y,
                DARK,
            );
            self.part(
                vec3(-2.292, 0.294, 0.258 * side),
                vec3(0.03, 0.207, 0.506),
                DARK,
            );
            self.part(
                vec3(-2.314, 0.137, 0.36 * side),
                vec3(0.075, 0.059, 0.72),
                DARK,
            );
            self.panel(
                [
                    vent(-2.283, 0.21, 0.581),
                    vent(-2.177, 0.21, 0.827),
                    vent(-2.177, 0.405, 0.827),
                    vent(-2.283, 0.405, 0.581),
                ],
                -Vec3::X,
                DARK,
            );
            self.panel(
                [
                    vent(-2.345, 0.134, 0.64),
                    vent(-2.147, 0.134, 0.89),
                    vent(-2.127, 0.175, 0.89),
                    vent(-2.345, 0.175, 0.64),
                ],
                -Vec3::X,
                DARK,
            );
            self.part(
                vec3(-2.27, 0.425, 0.645 * side),
                vec3(0.07, 0.028, 0.161),
                0xf3ffff,
            );
            // Suspended spoiler brackets and end plates.
            self.part(
                vec3(1.866, 0.967, 0.449 * side),
                vec3(0.083, 0.356, 0.049),
                DARK,
            );
            self.part(
                vec3(1.996, 1.121, 0.449 * side),
                vec3(0.312, 0.063, 0.05),
                0x212933,
            );
            self.part(
                vec3(2.104, 1.092, 0.881 * side),
                vec3(0.35, 0.168, 0.04),
                DEEP,
            );
            self.part(
                vec3(2.104, 1.17, 0.881 * side),
                vec3(0.35, 0.015, 0.04),
                SKY,
            );
            self.panel(
                [
                    vent(2.3, 0.565, 0.61),
                    vent(2.095, 0.622, 0.902),
                    vent(2.095, 0.697, 0.902),
                    vent(2.3, 0.641, 0.61),
                ],
                Vec3::X,
                0xea1929,
            );
            self.part(
                vec3(2.31, 0.197, 0.115 * side),
                vec3(0.143, 0.141, 0.161),
                0x9aabba,
            );
            self.part(
                vec3(2.388, 0.197, 0.115 * side),
                vec3(0.02, 0.104, 0.12),
                DARK,
            );
        }
        self.part(vec3(0., 0.275, 0.), vec3(4.44, 0.293, 1.35), DARK);
        self.part(vec3(2.105, 1.078, 0.), vec3(0.238, 0.067, 1.74), DARK);
        self.part(vec3(2.224, 1.112, 0.), vec3(0.041, 0.045, 1.74), SKY);
        self.part(vec3(2.288, 0.59, 0.), vec3(0.029, 0.095, 1.29), 0x7d0d28);
        self.part(vec3(2.307, 0.615, 0.), vec3(0.017, 0.039, 1.29), 0xff3541);
        self.part(vec3(2.29, 0.245, 0.), vec3(0.062, 0.211, 1.33), DARK);
        for j in 0..5 {
            self.part(
                vec3(1.77 + j as f32 * 0.064, 0.817 - j as f32 * 0.006, 0.),
                vec3(0.04, 0.018, 0.69),
                DARK,
            );
        }
    }
    fn coupe_wheel(&mut self, axle: Axle, side: f32) {
        let radius = axle.radius();
        let rim = axle.rim();
        let out = Vec3::Z * side;
        let center = vec3(axle.x, radius, 0.);
        let p =
            |angle: f32, r: f32, w: f32| center + vec3(r * angle.cos(), r * angle.sin(), w * side);
        let outer = (axle.track + axle.section) / 2.;
        let inner = outer - axle.section;
        let step = std::f32::consts::TAU / 20.;
        for j in 0..20 {
            let t = j as f32 * step;
            let u = t + step;
            self.panel(
                [
                    p(t, radius, inner),
                    p(u, radius, inner),
                    p(u, radius, outer),
                    p(t, radius, outer),
                ],
                p(t, 1., 0.) - center,
                TIRE,
            );
            for (r, s, col) in [
                (radius, rim + 0.012, TIRE),
                (rim + 0.012, rim - 0.005, 0x93959b),
                (rim - 0.005, axle.disc / 2., DARK),
                (axle.disc / 2., 0.052, 0x56555a),
            ] {
                self.panel(
                    [
                        p(t, r, outer),
                        p(u, r, outer),
                        p(u, s, outer),
                        p(t, s, outer),
                    ],
                    out,
                    col,
                );
            }
            if j % 2 == 0 {
                let w = outer + 0.012;
                self.panel(
                    [
                        p(t, 0.042, w),
                        p(t + 0.085, rim, w),
                        p(t + 0.204, rim, w),
                        p(t + 0.46, 0.042, w),
                    ],
                    out,
                    0x0b0c0f,
                );
            }
        }
        self.part(center + out * outer, vec3(0.11, 0.11, 0.041), 0x11151e);
        self.part(
            center + out * (outer + 0.023),
            vec3(0.045, 0.045, 0.009),
            0xd6b465,
        );
        self.part(
            center + out * (outer + 0.005) + Vec3::X * (axle.disc * 0.39),
            vec3(0.056, 0.178, 0.009),
            0xe93221,
        );
    }
}
#[test]
fn coupe_dimensions_and_tyre_contact() {
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    let mut contacts = [[false; 2]; 2];
    let undo = Quat::from_rotation_z(-ANGLE);
    let mesh = build();
    for (q, _) in &mesh {
        for &p in q {
            assert!(p.y < 0. && p.y > -16. && p.z <= -BACK + 0.0001);
            let local = undo * p / SCALE;
            min = min.min(local);
            max = max.max(local);
            if (p.z + BACK).abs() < 0.0001 {
                assert!(p.x.abs() <= 4. && p.y >= -12., "{p:?}");
                contacts[usize::from(p.y > -6.)][usize::from(local.x > 0.)] = true;
            }
        }
    }
    assert_eq!(contacts, [[true; 2]; 2]);
    assert!(
        (max - min - vec3(MIRRORS, LENGTH, HEIGHT))
            .abs()
            .max_element()
            < 0.0001,
        "{:?}",
        max - min
    );
    assert!((AXLES[1].x - AXLES[0].x - WHEELBASE).abs() < 0.00001);
}
