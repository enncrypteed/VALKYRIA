use super::*;
use glam::Vec2;

fn out(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

impl Scene {
    // Split each textured quad into strips. Preserve the source winding,
    // texture coverage and wearable layer so pieces retain the actual skin.
    fn strips(&mut self, rows: usize, mut map: impl FnMut(V, V) -> (V, Q, V)) {
        let source = std::mem::take(&mut self.skin.verts);
        self.skin.indices.clear();
        let limit = (8800 / source.len().max(1)).max(1);
        for face in source.chunks_exact(4) {
            let point = |i: usize| V::from(face[i].pos);
            let across = point(1) - point(0);
            let down = point(3) - point(0);
            let vertical = down.y.abs() >= across.y.abs();
            let height = down.y.abs().max(across.y.abs());
            let n = ((height * rows as f32).round() as usize).clamp(1, limit);
            for j in 0..n {
                let u0 = j as f32 / n as f32;
                let u1 = (j + 1) as f32 / n as f32;
                let uv = |x: f32, y: f32| {
                    if vertical {
                        (x, u0 + (u1 - u0) * y)
                    } else {
                        (u0 + (u1 - u0) * x, y)
                    }
                };
                let at = |x: f32, y: f32| point(0) + across * x + down * y;
                let (a, b) = uv(0.5, 0.5);
                let center = at(a, b);
                let (offset, q, scale) = map(center, V::from(face[0].normal));
                if scale.length_squared() < 1e-8 {
                    continue;
                }
                let start = self.skin.verts.len() as u32;
                for (i, (x, y)) in [uv(0., 0.), uv(1., 0.), uv(1., 1.), uv(0., 1.)]
                    .into_iter()
                    .enumerate()
                {
                    let mut vertex = face[i];
                    let tex = |k: usize| Vec2::from(face[k].uv);
                    vertex.uv = (tex(0) + (tex(1) - tex(0)) * x + (tex(3) - tex(0)) * y).to_array();
                    vertex.pos = (center + offset + q * ((at(x, y) - center) * scale)).to_array();
                    vertex.normal = (q * V::from(vertex.normal)).to_array();
                    self.skin.verts.push(vertex)
                }
                self.skin.indices.extend([
                    start,
                    start + 3,
                    start + 2,
                    start,
                    start + 2,
                    start + 1,
                ]);
            }
        }
    }

    pub(super) fn lose_signal(&mut self, t: f32, c: V, n: usize, h: f32) {
        let cyan = c.lerp(v(0.14, 0.94, 0.96), 0.54);
        let coral = v(0.98, 0.31, 0.43);
        // Brief, deterministic tracking slips, then the scan breaks apart
        // in bands. Each band has its own delay but never jitters per frame.
        let slip = 0.132 * pulse((t - 0.05) / 0.098) - 0.205 * pulse((t - 0.18) / 0.093);
        let band = |y: f32| {
            let k = (y.max(0.) * 12.).floor() as u32;
            let sign = if k % 2 == 0 { 1. } else { -1. };
            let lag = 0.238 + 0.217 * (1. - (y / h).clamp(0., 1.)) + 0.142 * noise(k + 8);
            let f = ((t - lag) / 0.383).clamp(0., 1.);
            let offset =
                sign * (slip * (0.12 + noise(k + 51)) + (0.29 + 0.63 * noise(k + 9)) * f * f);
            (f, offset)
        };
        self.strips(12, |center, _| {
            let (u, x) = band(center.y);
            let dy = 0.037 * (center.y * 9.).sin() * u - 0.15 * u * u;
            let f = 1. - ease(u);
            (v(x, dy, 0.), Q::IDENTITY, v(f.sqrt(), f * f, f))
        });
        // Pair thin offset chromatic channels with the trailing strips.
        for j in 0..17 {
            let y = h * (0.049 + j as f32 * 0.054);
            let (f, x) = band(y);
            let reveal = (pulse(f) * 1.3 + slip.abs() * 3.).clamp(0., 1.);
            let width = if y > 0.74 * h {
                0.235
            } else if y > 0.37 * h {
                0.46
            } else {
                0.234
            };
            for d in [-1., 1.] {
                let p = v(
                    x + d * (width * (1. - ease(f)).sqrt() + 0.09 * reveal),
                    y - 0.12 * f * f,
                    0.146,
                );
                let color = if d > 0. { cyan } else { coral };
                self.props.block(p, v(0.235, 0.044, 0.116) * reveal, color);
            }
        }
        let count = n.div_ceil(4);
        for j in 0..count as u32 {
            let u = ((t - 0.16 - 0.45 * noise(j + 24)) / 0.365).clamp(0., 1.);
            let dir = if j % 2 == 0 { 1. } else { -1. };
            let p = v(
                dir * (0.23 + (0.49 + noise(j + 42) * 0.55) * out(u)),
                h * (0.07 + 0.88 * noise(j + 6)) - 0.18 * u,
                0.053,
            );
            let col = [coral, cyan, WHITE, STEEL][j as usize % 4];
            self.props.block(
                p,
                v(0.051 + noise(j + 61) * 0.23, 0.036, 0.047) * pulse(u),
                col,
            );
        }
        // The last intact line collapses to a point.
        let f = smooth(t, 0.31, 0.8);
        let p = v(0., h * (0.7 - 0.41 * f), 0.32);
        let w = 0.62 * ease(t / 0.26) * (1. - smooth(t, 0.68, 0.955));
        for (dy, dx, tint) in [
            (-0.038, -0.049, coral),
            (0.038, 0.049, cyan),
            (0., 0., WHITE),
        ] {
            self.props.block(
                p + v(dx * w, dy * w, 0.),
                v(2. * w, 0.049 * w, 0.042 * w),
                tint,
            );
        }
    }

    pub(super) fn petals(&mut self, t: f32, c: V, n: usize, h: f32) {
        // A current gathers at the feet, wraps around the body, then
        // carries the petals above the shoulders. Avoid cutting the skin into bands.
        let sample = |level: f32, id: u32| {
            let lag = 0.025 + level * 0.281 + noise(id + 3) * 0.103;
            ((t - lag) / 0.611).clamp(0., 1.)
        };
        let pull = smooth(t, 0.22, 0.632);
        let pivot = V::Y * h * 0.52;
        let lift = v(-0.2 * (PI * pull).sin(), 0.635 * pull, 0.);
        self.transform(
            pivot,
            lift,
            v(1. - pull, 1. - pull * pull, 1. - pull),
            Q::from_rotation_y(2.42 * pull) * Q::from_rotation_z(0.13 * (PI * pull).sin()),
        );
        for vertex in &mut self.skin.verts {
            let blush = 1. + 0.66 * pull;
            vertex.color[0] *= blush;
            vertex.color[2] *= 1. + 0.21 * pull;
            vertex.color[3] *= 1. - smooth(pull, 0.67, 1.);
        }
        let colors = [
            v(1., 0.61, 0.71),
            v(1., 0.83, 0.87),
            v(0.96, 0.41, 0.58),
            c.lerp(v(1., 0.67, 0.82), 0.74),
        ];
        // Six hero petals survive even when secondary particles are disabled.
        for i in 0..6 + n.div_ceil(3) as u32 {
            let lvl = noise(i + 17);
            let u = sample(lvl, i);
            if u <= 0. || u >= 1. {
                continue;
            }
            let turn = i as f32 * 2.13 + u * (3.4 + noise(i + 8) * 1.58);
            let radial = circle(turn);
            let r = 0.24 + (0.41 + 0.53 * noise(i + 33)) * out(u);
            let y = h * (0.023 + 0.66 * lvl)
                + (0.83 + 0.43 * noise(i + 2)) * u
                + 0.13 * (turn * 2.).sin();
            let at = v(0.59 * u * u - 0.29 * u, y, 0.) + radial * r;
            let angle = Q::from_rotation_z(turn + 0.24)
                * Q::from_rotation_y(0.89 * (turn + u * 3.).sin())
                * Q::from_rotation_x(0.81 * (turn * 0.86).cos());
            let s =
                (0.168 + 0.142 * noise(i + 1)) * smooth(u, 0., 0.236) * (1. - smooth(u, 0.633, 1.));
            // Notch, center vein and two curving lobes. Reversing the
            // winding gives the two halves continuous outward lighting.
            let pt = |x, y, z| at + angle * (v(x, y, z) * s);
            let base = pt(0., -0.59, 0.);
            let crease = pt(0., 0.01, 0.135);
            let tip = pt(0., 0.346, 0.01);
            let color = colors[i as usize % 4];
            for sign in [-1., 1.] {
                let side = pt(sign * 0.37, 0.04, -0.026);
                let shoulder = pt(sign * 0.31, 0.347, 0.045);
                let crown = pt(sign * 0.164, 0.526, 0.063);
                let mut tri = |a, b, d, shade| {
                    self.props
                        .facet(if sign < 0. { [a, d, b] } else { [a, b, d] }, shade)
                };
                tri(base, side, crease, color);
                tri(crease, side, shoulder, color.lerp(WHITE, 0.21));
                tri(crease, shoulder, crown, color.lerp(WHITE, 0.31));
                tri(crease, crown, tip, color.lerp(WHITE, 0.42));
            }
        }
    }

    pub(super) fn confetti(&mut self, t: f32, c: V, n: usize, h: f32) {
        let center = V::Y * h * 0.52;
        let wind = smooth(t, 0., 0.127);
        let pop = out((t - 0.155) / 0.158);
        let break_up = smooth(t, 0.228, 0.353);
        let squash = 0.25 * (wind - pop);
        let source = center + V::Y * (-center.y * squash + 0.15 * pop);
        self.transform(
            center,
            source - center,
            v(1. + squash * 0.63, 1. - squash, 1. + squash * 0.63) * (1. - break_up),
            Q::from_rotation_z(0.146 * wind - 0.46 * pop),
        );
        // A compact 3 by 4 shell bursts from the player, with a second
        // wave of lighter ribbons that lag behind and tumble more slowly.
        let palette = [
            c,
            v(0.98, 0.335, 0.415),
            v(1., 0.743, 0.18),
            v(0.21, 0.88, 0.71),
            v(0.724, 0.49, 0.95),
            WHITE,
        ];
        for i in 0..12 + n.div_ceil(3) as u32 {
            let core = i < 12;
            let lag = if core {
                0.234
            } else {
                0.256 + noise(i + 27) * 0.11
            };
            let u = ((t - lag) / (1. - lag)).clamp(0., 1.);
            if u <= 0. || u >= 1. {
                continue;
            }
            let col = (i % 3) as f32 - 1.;
            let row = (i / 3 % 4) as f32 - 1.5;
            let a = i as f32 * 2.4 + 0.22;
            let d = circle(a);
            let start = if core {
                v(col * 0.239, row * 0.247, 0.267)
            } else {
                V::ZERO
            };
            let travel = if core {
                0.62 + 0.51 * noise(i + 3)
            } else {
                0.88 + 0.67 * noise(i + 31)
            };
            let speed = 0.39 + 1.41 * noise(i + 11);
            let size = if core {
                0.225
            } else {
                0.055 + noise(i + 107) * 0.096
            };
            let ballistic = source.y + start.y + u * speed * 2.31 - 4.25 * u * u;
            let y = if ballistic > size * 0.5 {
                ballistic
            } else {
                size * 0.5 + (-ballistic + size * 0.5) * 0.26 * (1. - u)
            };
            let pos = (source + start + d * travel * out(u)).with_y(y);
            let s =
                size * smooth(u, 0., if core { 0.065 } else { 0.143 }) * (1. - smooth(u, 0.64, 1.));
            let spin = 2.7 + noise(i + 4) * 6.13;
            let q = Q::from_rotation_x(spin * u)
                * Q::from_rotation_z(if core {
                    -0.31 + a * u * 0.29
                } else {
                    a + 5.73 * u
                });
            let tint = palette[(i as usize * 5 + i as usize / 3) % palette.len()];
            let dims = if core || i % 3 == 0 {
                V::splat(s)
            } else {
                v(0.66, 1.46, 0.209) * s
            };
            self.props.cube(pos, dims, q, tint)
        }
        let f = ((t - 0.237) / 0.268).clamp(0., 1.);
        if f > 0. && f < 1. {
            for i in 0..8 {
                let a = TAU * i as f32 / 8. + 0.17;
                let axis = v(a.cos(), a.sin(), 0.11);
                let reach = 0.49 + 0.94 * out(f);
                let pt = source + axis * reach;
                self.props.streak(
                    pt - axis * (0.36 * pulse(f)),
                    pt,
                    0.078 * pulse(f),
                    palette[i % 6].lerp(WHITE, 0.53),
                )
            }
        }
    }
}
