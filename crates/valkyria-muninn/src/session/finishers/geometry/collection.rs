//! Short, local elimination animations. t is a fraction of the configured duration.
//! Props are drawn in the same model space as the captured skin or mob.
mod cosmos;
mod mechanical;
mod motion;
mod theatre;
use super::{Mesh, Scene, ease, noise, pivot};
use glam::{Quat as Q, Vec3 as V};
use std::f32::consts::{PI, TAU};
const WHITE: V = V::ONE;
const BLACK: V = V::new(0.105, 0.135, 0.19);
const STEEL: V = V::new(0.46, 0.55, 0.65);
fn v(x: f32, y: f32, z: f32) -> V {
    V::new(x, y, z)
}
fn circle(a: f32) -> V {
    v(a.cos(), 0., a.sin())
}
fn smooth(t: f32, a: f32, b: f32) -> f32 {
    ease((t - a) / (b - a))
}
fn pulse(t: f32) -> f32 {
    (PI * t.clamp(0., 1.)).sin().max(0.)
}
impl Mesh {
    fn block(&mut self, p: V, dims: V, c: V) {
        self.cube(p, dims, Q::IDENTITY, c);
    }
    // Closed rings and solid discs. Two axes of the local basis define
    // the plane, so a wheel, a clock and a portal share this geometry.
    fn hoop(&mut self, p: V, r: f32, w: f32, q: Q, c: V) {
        if r <= 0.002 || w <= 0. {
            return;
        }
        let inner = (r - w).max(0.);
        let offset = q * V::Y * (0.5 * w.min(0.06));
        let pt = |i: usize| q * circle(i as f32 * TAU / 24.);
        for i in 0..24 {
            let (a, b) = (pt(i), pt(i + 1));
            self.quad(
                [
                    p + a * r - offset,
                    p + a * r + offset,
                    p + b * r + offset,
                    p + b * r - offset,
                ],
                c * 0.78,
            );
            for side in [-1., 1.] {
                let center = p + offset * side;
                let (u, v) = if side > 0. { (a, b) } else { (b, a) };
                if inner > 0. {
                    self.quad(
                        [
                            center + u * r,
                            center + u * inner,
                            center + v * inner,
                            center + v * r,
                        ],
                        c,
                    );
                } else {
                    self.facet([center, center + v * r, center + u * r], c);
                }
            }
        }
    }
    fn orb(&mut self, p: V, scale: V, c: V) {
        for j in 0..8 {
            let a = (j as f32 / 8. - 0.5) * PI;
            let b = ((j + 1) as f32 / 8. - 0.5) * PI;
            for k in 0..16 {
                let q = |a: f32, i: usize| {
                    p + scale * (circle(i as f32 * TAU / 16.) * a.cos() + V::Y * a.sin())
                };
                self.quad([q(a, k), q(b, k), q(b, k + 1), q(a, k + 1)], c);
            }
        }
    }
    fn front(&mut self, p: V, r: f32, w: f32, c: V) {
        self.hoop(p, r, w, Q::from_rotation_x(PI / 2.), c);
    }
}

impl Scene {
    fn transform(&mut self, pivot: V, offset: V, scale: V, rotation: Q) {
        for vertex in &mut self.skin.verts {
            let p = V::from(vertex.pos) - pivot;
            vertex.pos = (pivot + offset + rotation * (p * scale)).to_array();
            vertex.normal = (rotation * V::from(vertex.normal)).to_array();
        }
    }
    fn vanish(&mut self, p: V, t: f32) {
        self.transform(p, V::ZERO, V::splat(1. - t), Q::from_rotation_y(t * 1.9));
    }
    pub(super) fn special(&mut self, kind: u8, t: f32, accent: V, n: usize, h: f32) {
        match kind {
            5 | 11 | 12 => self.cosmos(kind, t, accent, n, h),
            9 | 10 => self.mechanical(kind, t, accent, n, h),
            27 => self.erase(t, accent, n, h),
            15 => self.lose_signal(t, accent, n, h),
            26 => self.petals(t, accent, n, h),
            28 => self.confetti(t, accent, n, h),
            _ => unreachable!(),
        }
    }
}
