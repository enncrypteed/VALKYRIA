use super::*;

// Keep the value contrast between a bright shell and its dark edging even
// when the chosen accent is very pale or very dark.
const PEARL: V = V::new(0.92, 0.948, 0.988);

const ALLOY: V = V::new(0.62, 0.705, 0.79);

impl Mesh {
    // Surface of revolution. The first and last entries cap the shape.
    // Each subsequent color describes the strip leading into its ring.
    // A profile may double back, e.g. to model the inside of a bucket.
    fn spun(&mut self, p: V, axis: V, sides: usize, rings: &[(f32, f32, V)]) {
        let (u, w) = axis.any_orthonormal_pair();
        let mut a = u;
        for i in 1..=sides {
            let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
            let b = u * c + w * s;
            let (start, r, tint) = rings[0];
            let base = p + axis * start;
            let mut l = base + a * r;
            let mut h = base + b * r;
            self.facet([base, h, l], tint);
            for &(z, r, tint) in &rings[1..] {
                let center = p + axis * z;
                let (next_l, next_h) = (center + a * r, center + b * r);
                self.quad([l, h, next_h, next_l], tint);
                l = next_l;
                h = next_h;
            }
            let &(end, _, tint) = rings.last().unwrap();
            self.facet([p + axis * end, l, h], tint);
            a = b;
        }
    }

    fn casket(&mut self, close: f32, c: V) {
        let shape = [
            v(-0.417, -1.13, 0.),
            v(0.417, -1.13, 0.),
            v(0.747, 0.51, 0.),
            v(0.467, 1.13, 0.),
            v(-0.467, 1.13, 0.),
            v(-0.747, 0.51, 0.),
        ];
        let back = -V::Z * 0.428;
        let front = -back;
        let hinge = front - V::X * 0.747;
        let q = Q::from_rotation_y(-1.96 * (1. - close));
        let lid = hinge + q * V::X * 0.747;
        let z = q * V::Z;
        let top = lid + z * 0.138;
        for i in 0..shape.len() {
            let (a, b) = (shape[i], shape[(i + 1) % shape.len()]);
            self.facet([back, back + a, back + b], BLACK);
            self.quad([back + a, back + b, front + b, front + a], BLACK);
            self.line(front + a, front + b, 0.068, ALLOY);
            self.line(back + a, back + b, 0.045, STEEL);
            let (a, b) = (q * a, q * b);
            self.facet([lid, lid + b, lid + a], STEEL);
            self.quad([lid + a, lid + b, top + b, top + a], BLACK);
            // Chamfer the cap and inset the cross within the colored bevel.
            let cap = top + z * 0.052;
            self.quad([top + a, top + b, cap + b * 0.884, cap + a * 0.884], c);
            self.facet([cap, cap + a * 0.884, cap + b * 0.884], BLACK);
        }
        for d in [-1., 1.] {
            for y in [-0.56, 0.226] {
                self.block(
                    v(d * (0.651 + 0.2 * y), y, 0.),
                    v(0.113, 0.097, 0.496),
                    ALLOY,
                );
            }
        }
        self.cube(
            top + q * v(0., 0.096, 0.088),
            v(0.152, 1.091, 0.084),
            q,
            PEARL,
        );
        self.cube(
            top + q * v(0., 0.319, 0.093),
            v(0.702, 0.156, 0.085),
            q,
            PEARL,
        );
    }

    fn float_and_hook(&mut self, p: V, t: f32, c: V, line: f32) {
        // Telegraph the pull by straightening a slack line first.
        let slack = 1. - smooth(t, 0.177, 0.378);
        let point = |u: f32| p + v(0.357 * u + 0.537 * pulse(u) * slack, 0.925 + line * u, 0.);
        for i in 0..8 {
            self.line(
                point(i as f32 * 0.125),
                point((i + 1) as f32 * 0.125),
                0.025,
                STEEL,
            );
        }
        self.spun(p, V::Y, 10, &[(0.126, 0.034, BLACK), (0.933, 0.034, BLACK)]);
        self.spun(
            p,
            V::Y,
            16,
            &[
                (0.24, 0.079, BLACK),
                (0.356, 0.201, PEARL),
                (0.499, 0.249, PEARL),
                (0.558, 0.249, BLACK),
                (0.698, 0.201, c),
                (0.789, 0.079, c),
            ],
        );
        let joint = p + V::Y * 0.167;
        self.front(joint, 0.069, 0.029, STEEL);
        let pt = |a: f32| p + v(0.18 * a.cos() - 0.18, -0.087 - 0.18 * a.sin(), 0.018);
        self.line(joint - V::Y * 0.05, pt(0.), 0.043, STEEL);
        for i in 0..12 {
            self.line(
                pt(i as f32 * 0.288),
                pt((i + 1) as f32 * 0.288),
                0.047,
                STEEL,
            );
        }
        let tip = pt(12. * 0.288);
        self.spun(
            tip,
            v(0.31, 0.95, 0.).normalize(),
            8,
            &[(0., 0.054, BLACK), (0.163, 0.005, STEEL)],
        );
    }

    // Transform each prop as a unit around its local pivot.
    fn stage_prop(&mut self, start: usize, p: V, q: Q, size: f32) {
        for vert in &mut self.verts[start..] {
            vert.pos = (p + q * (V::from(vert.pos) * size)).to_array();
            vert.normal = (q * V::from(vert.normal)).to_array();
        }
    }
}

impl Scene {
    pub(super) fn mechanical(&mut self, kind: u8, t: f32, accent: V, n: usize, h: f32) {
        let center = V::Y * h * 0.5;
        let props = &mut self.props;
        let start = props.verts.len();
        match kind {
            9 => {
                let open = 1. - (1. - (t / 0.25).clamp(0., 1.)).powi(3);
                let sink = ((t - 0.765) / 0.235).clamp(0., 1.).powi(2);
                let shut = smooth(t, 0.318, 0.57) - 0.037 * pulse((t - 0.57) * 7.19);
                // Grow around the base so the opening and closing stay inside
                // the same frame even with a transparent background.
                let size = 0.81 * open * (1. - sink);
                let p = V::Y * 1.143 * size;
                let q = Q::from_rotation_y(-0.113 - 0.13 * (1. - shut));
                props.casket(shut, accent);
                props.stage_prop(start, p, q, size);
                props.sparks(
                    p + q * v(0.47, 0.136, 0.407),
                    (t - 0.556) * 3.11,
                    accent,
                    n / 6,
                );
                let enter = smooth(t, 0.033, 0.316);
                let mut fit = 0.794_f32;
                for vert in &self.skin.verts {
                    let d = (V::from(vert.pos) - center).abs().max(V::splat(0.01));
                    fit = fit.min(0.444 / d.x).min(0.367 / d.z).min(1.023 / d.y);
                }
                let scale = (1. - enter * (1. - fit * size)) * (1. - smooth(t, 0.492, 0.566));
                self.transform(
                    center,
                    (p - center) * enter,
                    V::splat(scale),
                    Q::IDENTITY.slerp(q, enter),
                );
            }
            10 => {
                let drop = 1. - smooth(t, 0., 0.245);
                let pull = ((t - 0.318) / 0.673).clamp(0., 1.);
                let rise = pull * pull * (1.5 - 0.5 * pull);
                let offset = v(
                    0.81 * rise,
                    1.74 * rise - 0.099 * pulse((t - 0.243) * 9.),
                    0.,
                );
                let p = V::Y * h + v(0.623 * drop, 0.071 + 0.836 * drop, 0.114) + offset;
                // The line reels back through a fixed eye above the action.
                let size = 1. - smooth(t, 0.704, 0.97);
                let line = ((h + 1.99 - p.y) / size.max(0.01) - 0.925).clamp(0.05, 1.34);
                props.float_and_hook(V::ZERO, t, accent, line);
                props.stage_prop(start, p, Q::IDENTITY, size);
                for i in 0..2 {
                    let f = smooth(t, 0.239 + i as f32 * 0.117, 0.724 + i as f32 * 0.117);
                    props.hoop(
                        v(0., 0.042, 0.),
                        0.26 + 1.081 * f,
                        0.071 * pulse(f),
                        Q::from_rotation_x(0.135),
                        if i == 0 { accent } else { ALLOY },
                    );
                }
                for i in 0..(n / 3) as u32 {
                    let u = smooth(t, 0.283 + 0.117 * noise(i), 0.829 + 0.121 * noise(i + 16));
                    let dir = circle(i as f32 * 2.4);
                    let pos = dir * (0.317 + u * (0.65 + noise(i + 48)))
                        + V::Y * (pulse(u) * (0.44 + 0.812 * noise(i + 2)));
                    let velocity = dir * 0.91 + V::Y * (1. - 2. * u) * 2.29;
                    props.streak(
                        pos - velocity * 0.087,
                        pos,
                        0.074 * pulse(u),
                        accent.lerp(PEARL, noise(i + 7)),
                    );
                }
                self.transform(
                    V::Y * h,
                    offset,
                    V::splat(1. - smooth(t, 0.646, 0.971)),
                    Q::from_rotation_z(-0.27 * pulse((t - 0.318) * 2.86) + 0.386 * pulse(rise)),
                );
            }
            _ => unreachable!(),
        }
    }
}
