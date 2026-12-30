//! Camera movement changes the shadow fade while the same nearby blocks
//! still receive the same projected UVs. Reuse up to four opaque supports.
use valkyria_models::world_effects::ENTITY_SHADOW_Y_BIAS;

#[derive(Clone, Copy, Default)]
pub(in crate::session) struct ContactPatch {
    key: [u32; 4],
    generation: u32,
    x0: f32,
    z0: f32,
    top: f32,
    drop: f32,
    u: [f32; 3],
    v: [f32; 3],
    light: [f32; 4],
    width: u8,
    depth: u8,
}

impl ContactPatch {
    // At most 320 KiB of extra CPU storage for a dense scene.
    pub(super) const LIMIT: usize = 4096;

    /// A successful call emits the whole patch. No geometry is appended on
    /// failure, so transparent edges can use the general projection intact.
    #[inline]
    pub(super) fn draw(
        &mut self,
        generation: u32,
        p: [f32; 3],
        radius: f32,
        shadow_alpha: f32,
        sample: &mut impl FnMut(i32, i32, i32) -> (Option<f32>, bool),
        emit: &mut impl FnMut(f32, f32, f32, f32, f32, f32, f32, f32, f32, f32),
    ) -> bool {
        let key = [
            p[0].to_bits(),
            p[1].to_bits(),
            p[2].to_bits(),
            radius.to_bits(),
        ];
        if self.generation != generation || self.key != key {
            self.generation = generation;
            self.key = key;
            self.prepare(p, radius, sample);
        }
        if self.width == 0 {
            return false;
        }
        let half = (shadow_alpha - self.drop) * 0.5;
        if half <= 0.0 {
            return true;
        }
        let mut i = 0;
        for xi in 0..self.width as usize {
            let x0 = self.x0 + xi as f32;
            for zi in 0..self.depth as usize {
                let a = (half * self.light[i]).clamp(0.0, 1.0);
                if a > 0.0 {
                    let z0 = self.z0 + zi as f32;
                    emit(
                        x0,
                        x0 + 1.0,
                        self.top,
                        z0,
                        z0 + 1.0,
                        self.u[xi],
                        self.u[xi + 1],
                        self.v[zi],
                        self.v[zi + 1],
                        a,
                    );
                }
                i += 1;
            }
        }
        true
    }

    fn prepare(
        &mut self,
        p: [f32; 3],
        r: f32,
        sample: &mut impl FnMut(i32, i32, i32) -> (Option<f32>, bool),
    ) {
        self.width = 0;
        // Beyond exact integer precision, take the existing general path.
        if !(r > 0.
            && r <= 0.5
            && p[0].abs() < 8_388_608.0
            && p[2].abs() < 8_388_608.0
            && (1.0..257.0).contains(&p[1]))
        {
            return;
        }
        let x = (p[0] - r).floor() as i32;
        let z = (p[2] - r).floor() as i32;
        let nx = (p[0] + r).floor() as i32 - x + 1;
        let nz = (p[2] + r).floor() as i32 - z + 1;
        if !(1..=2).contains(&nx) || !(1..=2).contains(&nz) {
            return;
        }
        let top = (p[1] + 1e-3).floor();
        // For radius <= 0.5 the search spans at most two Y levels.
        // An opaque upper sample excludes the lower one, regardless of fade.
        let mut n = 0;
        for ix in 0..nx {
            for iz in 0..nz {
                let (light, opaque) = sample(x + ix, top as i32 - 1, z + iz);
                if !opaque {
                    return;
                }
                self.light[n] = light.unwrap_or(0.0);
                n += 1;
            }
        }
        let inv = 0.5 / r;
        self.width = nx as u8;
        self.depth = nz as u8;
        self.x0 = x as f32;
        self.z0 = z as f32;
        self.top = top + ENTITY_SHADOW_Y_BIAS;
        self.drop = (p[1] - top) * 0.5;
        for i in 0..3 {
            self.u[i] = (p[0] - (x + i as i32) as f32) * inv + 0.5;
            self.v[i] = (p[2] - (z + i as i32) as f32) * inv + 0.5;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valkyria_models::world_effects::emit_entity_shadow_quads_full_cube;

    #[test]
    fn camera_fades_match_reference_across_boundaries_and_new_light() {
        let mut patch = ContactPatch::default();
        for n in 0..96 {
            let radius = [0.15, 0.3, 0.4, 0.5][n % 4];
            let x = [-12.5, 0.0, 0.5, 8.25, 16.0, 1000000.0][n % 6];
            let pos = [
                x,
                64.0 + [0.0, 0.125, 0.5, 0.9988, 0.9995][n % 5],
                -6.0 + (n % 13) as f32 * 0.077,
            ];
            for revision in 1..=3u32 {
                for step in (1..=32).rev() {
                    let alpha = step as f32 / 32.0;
                    let light = |x: i32, y: i32, z: i32| {
                        let level = ((x + y + z) as u32).wrapping_add(revision) & 15;
                        let brightness = (level > 3).then_some(level as f32 / 15.);
                        (brightness, true)
                    };
                    let mut expected = Vec::new();
                    emit_entity_shadow_quads_full_cube(
                        pos,
                        radius,
                        alpha,
                        light,
                        |x0, x1, y, z0, z1, u0, u1, v0, v1, a| {
                            expected.push([x0, x1, y, z0, z1, u0, u1, v0, v1, a].map(f32::to_bits));
                        },
                    );
                    let mut actual = Vec::new();
                    let mut reads = 0;
                    assert!(patch.draw(
                        revision,
                        pos,
                        radius,
                        alpha,
                        &mut |x, y, z| {
                            reads += 1;
                            light(x, y, z)
                        },
                        &mut |x0, x1, y, z0, z1, u0, u1, v0, v1, a| {
                            actual.push([x0, x1, y, z0, z1, u0, u1, v0, v1, a].map(f32::to_bits));
                        }
                    ));
                    assert_eq!(actual, expected);
                    if step != 32 {
                        assert_eq!(reads, 0);
                    }
                }
            }
        }
    }

    #[test]
    fn partially_transparent_supports_stay_on_the_general_path() {
        let mut patch = ContactPatch::default();
        let mut count = 0;
        for revision in 1..=3 {
            let accepted = patch.draw(
                revision,
                [8., 65., 8.],
                0.5,
                0.8,
                &mut |x, _, _| (Some(1.), revision == 2 || x == 7),
                &mut |_, _, _, _, _, _, _, _, _, _| {
                    count += 1;
                },
            );
            assert_eq!(accepted, revision == 2);
        }
        assert_eq!(count, 4);
    }
}
