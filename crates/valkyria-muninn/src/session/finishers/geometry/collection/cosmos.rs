use super::*;

// A tapered triangular section keeps the sweep legible from the side.
// Path returns the centreline, half-width vector and raised spine.
fn sweep(mesh: &mut Mesh, steps: usize, tint: V, path: impl Fn(f32) -> (V, V, V)) {
    let section = |i: usize| {
        let u = i as f32 / steps as f32;
        let (p, side, ridge) = path(u);
        let w = pulse(u).sqrt();
        [p - side * w, p + ridge * w, p + side * w]
    };
    let mut a = section(0);
    for i in 1..=steps {
        let b = section(i);
        for (j, c) in [tint, tint.lerp(WHITE, 0.42), tint.lerp(BLACK, 0.26)]
            .into_iter()
            .enumerate()
        {
            let k = (j + 1) % 3;
            mesh.quad([a[j], a[k], b[k], b[j]], c);
        }
        a = b;
    }
}

// One uninterrupted profile gives the dome, shoulder and trim a common rim.
fn lathe(mesh: &mut Mesh, rings: &[(f32, f32, V)], at: impl Fn(V) -> V) {
    for pair in rings.windows(2) {
        let (r0, y0, _) = pair[0];
        let (r1, y1, tint) = pair[1];
        for i in 0..28 {
            let a = circle(TAU * i as f32 / 28.);
            let b = circle(TAU * (i + 1) as f32 / 28.);
            let start = at(a * r0 + V::Y * y0);
            let end = at(b * r0 + V::Y * y0);
            let cap = at(a * r1 + V::Y * y1);
            if r1 == 0. {
                mesh.facet([start, cap, end], tint);
            } else {
                mesh.quad([start, cap, at(b * r1 + V::Y * y1), end], tint);
            }
        }
    }
}

impl Scene {
    pub(super) fn cosmos(&mut self, kind: u8, t: f32, accent: V, n: usize, h: f32) {
        let center = V::Y * h * 0.5;
        let up = V::Y;
        let props = &mut self.props;
        let pearl = WHITE.lerp(STEEL, 0.12);
        let ink = BLACK.lerp(STEEL, 0.1);
        let highlight = accent.lerp(WHITE, 0.56);
        // Keep density in proportion to the primary shape, including at 100%.
        let count = n.div_ceil(10) as u32;
        match kind {
            5 => {
                let s = smooth(t, 0., 0.32) * (1. - smooth(t, 0.67, 0.97));
                let p = center + v(0.21, 0.30, -0.12);
                let tilt = Q::from_rotation_z(-0.30) * Q::from_rotation_x(0.21);
                let front = Q::from_rotation_x(PI * 0.5);
                props.orb(p, V::splat(0.66 * s), BLACK * 0.42);
                props.hoop(p, 0.727 * s, 0.083 * s, front, pearl);
                // One bright lensed crescent above the tilted accretion disc.
                sweep(props, 32, accent, |u| {
                    let a = PI * u;
                    let d = Q::from_rotation_z(-0.30) * v(a.cos(), a.sin(), 0.);
                    (
                        p + d * s * (1.17 - 0.29 * pulse(u)),
                        d * s * 0.116,
                        V::Z * s * 0.05,
                    )
                });
                for side in [-1., 1.] {
                    sweep(props, 35, if side > 0. { accent } else { pearl }, |u| {
                        let d = tilt * circle(TAU * u * 0.71 + t * 2.35 + side * PI * 0.5);
                        let r = 0.88 + 0.62 * u;
                        (p + d * r * s, d * s * 0.126, tilt * up * s * 0.067)
                    });
                }
                for i in 0..count {
                    let f = (i as f32 * 0.382 + t * 1.2).fract();
                    let a = TAU * i as f32 / count as f32 + t * 3.4;
                    let r = 1.68 - 0.84 * f * f;
                    let x = p + tilt * circle(a) * r * s;
                    props.streak(
                        x,
                        x + tilt * circle(a + 1.93) * 0.27 * s * pulse(f),
                        0.094 * s * pulse(f),
                        accent,
                    );
                }
                for vertex in &mut self.skin.verts {
                    let x = V::from(vertex.pos);
                    let f = smooth(t + 0.1 * (x.y / h.max(0.1) - 0.5), 0.05, 0.56);
                    let q = Q::from_rotation_z(-3.3 * f);
                    vertex.pos = (p + q * (x - p) * (1. - f)).to_array();
                    vertex.normal = (q * V::from(vertex.normal)).to_array();
                }
            }
            11 => {
                let spin = TAU * t * 1.35;
                let rise = smooth(t, 0.06, 0.94);
                let base = smooth(t, 0.62, 1.);
                let top = smooth(t, 0., 0.28);
                let s = top * (1. - base);
                let axis = |u: f32| up * (0.1 + 3.03 * u) + circle(4. * u + spin * 0.41) * 0.22 * u;
                let radius = |u: f32| (0.12 + 0.29 * u + 0.79 * u * u) * s;
                // A single continuous, conical stroke. The coil winds up
                // from the ground and then releases from the bottom first.
                let level = |u: f32| base + (top - base) * u;
                let spiral = |u: f32| {
                    let f = level(u);
                    let d = circle(spin - TAU * 2.71 * f);
                    (
                        axis(f) + d * radius(f),
                        up * (0.094 + 0.21 * f) * s,
                        d * (0.048 + 0.078 * f) * s,
                    )
                };
                sweep(props, 106, accent, spiral);
                sweep(props, 106, pearl, |u| {
                    let (p, side, ridge) = spiral(u);
                    (p + side * 1.12 * pulse(u).sqrt(), side * 0.16, ridge * 0.47)
                });
                for i in 0..count {
                    let f = (noise(i + 2) + t * 1.12).fract();
                    let a = spin + i as f32 * 2.4;
                    let p = axis(f) + circle(a) * (radius(f) + 0.29);
                    let d = circle(a + PI * 0.5) + up * 0.24;
                    props.streak(
                        p,
                        p + d * 0.32 * s * pulse(f),
                        0.094 * s * pulse(f),
                        highlight,
                    );
                }
                let q = Q::from_rotation_y(-TAU * smooth(t, 0.02, 0.61))
                    * Q::from_rotation_z(-1.51 * rise);
                let dest = axis(0.94) + V::X * 0.14;
                self.transform(
                    center,
                    (dest - center) * rise + circle(spin) * 0.49 * pulse(rise),
                    V::splat(1. - rise * rise),
                    q,
                );
            }
            12 => {
                let rise = smooth(t, 0.08, 0.98);
                let s = smooth(t, 0.06, 0.34) * (1. - 0.64 * smooth(t, 0.71, 1.));
                let p = center.lerp(up * 2.84, rise) + v(0.21 * (TAU * t).sin(), 0., 0.12);
                let q = Q::from_rotation_y(0.19 * (t * 7.).sin())
                    * Q::from_rotation_z(0.09 * (t * TAU).sin());
                let at = |x: V| p + q * x * s;
                // A single unbroken teardrop, with a tail that lags the head.
                let drift = 0.56 * (t * TAU - 1.6).sin();
                lathe(
                    props,
                    &[
                        (0., -0.85, accent),
                        (0.15, -0.66, accent),
                        (0.29, -0.46, highlight),
                        (0.43, -0.27, highlight),
                        (0.51, -0.08, pearl),
                        (0.51, 0.21, WHITE),
                        (0.46, 0.36, WHITE),
                        (0.35, 0.48, WHITE),
                        (0.20, 0.56, pearl),
                        (0., 0.60, pearl),
                    ],
                    |x| {
                        let f = (-x.y).max(0.);
                        at(x + v(drift, 0., -0.23) * f * f)
                    },
                );
                for k in [-1., 1.] {
                    let y = 0.15;
                    let pos = at(v(k * 0.175, y, 0.48));
                    let rot = q * Q::from_rotation_y(k * 0.35);
                    props.cube(pos, v(0.094, 0.18, 0.046) * s, rot, ink);
                    props.cube(
                        pos + rot * v(-0.013, 0.038, 0.026) * s,
                        V::splat(0.038 * s),
                        rot,
                        pearl,
                    );
                }
                props.hoop(
                    at(up * 0.81),
                    0.40 * s,
                    0.081 * s,
                    q * Q::from_rotation_x(0.20),
                    accent,
                );
                for i in 0..count {
                    let f = (i as f32 * 0.382 + t).fract();
                    let x =
                        p + circle(i as f32 * 2.4 + f) * (0.65 - 0.36 * f) - up * (1.31 - f * 0.98);
                    if x.y > 0. {
                        props.streak(
                            x,
                            x + up * 0.18 * s * pulse(f),
                            0.101 * s * pulse(f),
                            highlight,
                        );
                    }
                }
                self.vanish(center, smooth(t, 0.04, 0.35));
            }
            _ => unreachable!(),
        }
    }
}
