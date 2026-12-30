use super::*;

// A short arrival and a longer hold keep the identifying pose legible at thumbnail size.
fn arrive(t: f32, a: f32, b: f32) -> f32 {
    1. - (1. - ((t - a) / (b - a)).clamp(0., 1.)).powi(3)
}
fn paper_tint(i: u32, accent: V) -> V {
    match i % 4 {
        0 => WHITE,
        1 => STEEL,
        2 => accent.lerp(WHITE, 0.46),
        _ => accent,
    }
}

impl Scene {
    pub(super) fn erase(&mut self, t: f32, accent: V, n: usize, h: f32) {
        let m = &mut self.props;
        let scan = smooth(t, 0.119, 0.833);
        let y = h - (h + 0.16) * scan;
        let open = arrive(t, 0., 0.153) * (1. - smooth(t, 0.791, 0.932));
        m.erase_bar(y, open, t, h, accent, n);
        for face in self.skin.verts.chunks_mut(4) {
            let mid = pivot(face);
            let disappear = smooth(mid.y - y, 0.0, 0.137);
            for vertex in face {
                vertex.pos[1] = vertex.pos[1].min(y);
                for j in [0, 2] {
                    vertex.pos[j] += (mid[j] - vertex.pos[j]) * disappear;
                }
            }
        }
    }
}
impl Mesh {
    // Rounded three-dimensional keycap for the erase bar.
    fn plate(&mut self, p: V, d: V, r: f32, q: Q, c: V) {
        if d.min_element() < 0.0001 {
            return;
        }
        let half = d * 0.5;
        let r = r.min(half.x).min(half.y);
        let point = |i: usize| {
            let corner = i % 16 / 4;
            let x = if corner == 0 || corner == 3 { 1. } else { -1. };
            let y = if corner < 2 { 1. } else { -1. };
            let a = (corner as f32 + (i % 4) as f32 / 3.) * PI * 0.5;
            p + q * v(
                x * (half.x - r) + r * a.cos(),
                y * (half.y - r) + r * a.sin(),
                0.,
            )
        };
        let z = q * V::Z * half.z;
        for i in 0..16 {
            let a = point(i);
            let b = point(i + 1);
            self.facet([p + z, a + z, b + z], c);
            self.facet([p - z, b - z, a - z], c * 0.89);
            self.quad([a - z, b - z, b + z, a + z], c * 0.82);
        }
    }
    fn erase_bar(&mut self, y: f32, s: f32, t: f32, h: f32, c: V, n: usize) {
        let p = V::Y * y;
        // The eraser travels down the actor, with a matching edge on the reverse side.
        for side in [-1., 1.] {
            let head = p + V::X * (0.744 * side * s);
            self.plate(
                head,
                v(0.214, 0.239, 0.964) * s,
                0.065 * s,
                Q::IDENTITY,
                BLACK,
            );
            for end in [-1., 1.] {
                self.block(
                    head + V::Z * (end * 0.493 * s),
                    v(0.116, 0.111, 0.034) * s,
                    WHITE,
                );
            }
            let edge = p + V::Z * (side * 0.431 * s);
            self.block(edge, v(1.37, 0.102, 0.056) * s, c);
            self.block(
                edge + V::Z * (side * 0.031 * s),
                v(1.401, 0.028, 0.016) * s,
                WHITE,
            );
        }
        // A floating backspace key also reads when the actor layer is muted.
        let key = p + v(0., 0.465, 0.164) * s;
        let q = Q::from_rotation_y(-0.112 * (t * 7.).sin());
        let tip = key - q * V::X * 0.589 * s;
        let base = key - q * V::X * 0.322 * s;
        let up = V::Y * 0.264 * s;
        let depth = q * V::Z * 0.066 * s;
        self.plate(
            key + q * V::X * 0.075 * s,
            v(0.84, 0.528, 0.132) * s,
            0.064 * s,
            q,
            BLACK,
        );
        for side in [-1., 1.] {
            let d = depth * side;
            let cap = base + up * side;
            self.facet([tip + d, base - up + d, base + up + d], BLACK);
            self.quad([tip - depth, cap - depth, cap + depth, tip + depth], BLACK);
            self.cube(
                key + q * v(0.066, 0., 0.073) * s,
                v(0.373, 0.074, 0.036) * s,
                q * Q::from_rotation_z(side * PI * 0.25),
                WHITE,
            );
        }
        for i in 0..(n / 2) as u32 {
            let at = 0.14 + noise(i + 12) * 0.566;
            let u = (t - at) / 0.301;
            if !(0. ..1.).contains(&u) {
                continue;
            }
            let scan = smooth(at, 0.119, 0.833);
            let dir = if i % 2 == 0 { 1. } else { -1. };
            let pos = v(
                dir * (0.382 + 0.313 * noise(i + 22) + u * 0.54),
                h - (h + 0.16) * scan + 0.353 * u,
                noise(i + 61) * 0.729 - 0.371,
            );
            self.cube(
                pos,
                V::splat((0.061 + noise(i + 5) * 0.064) * pulse(u)),
                Q::from_rotation_z(u * 2.28),
                paper_tint(i, c),
            );
        }
    }
}
