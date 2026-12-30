//! Small, deterministic preview. The studio never touches the session's
//! particle queues, targets, world, player inputs or damage state.
use super::super::extras::Particles;
use super::N;
use glam::Vec3;
use valkyria_assets::reload_snapshot::ResourceReloadSnapshot;
use valkyria_particles::{
    ParticlePool,
    vanilla_particles::{EnumParticleTypes, VanillaParticleEngine},
};
use valkyria_ui::overlay_state::config::ParticleStyle;

pub(super) const PERIOD: f64 = 1.55;
const SEED: u64 = 0x56414c4b;
const TILES: [u32; 10] = [65, 66, 128, 129, 130, 131, 132, 133, 134, 135];

#[derive(Default)]
pub(super) struct Stage {
    sprites: Vec<Sprite>,
    stone: Sprite,
    burst: Option<Burst>,
}

#[derive(Default)]
struct Sprite {
    side: usize,
    pixels: Vec<[u8; 4]>,
}

impl Sprite {
    // Copy only the tiles needed by the preview, capped for high-res packs.
    fn crop(data: &[u8], stride: u32, [x, y, w, h]: [u32; 4]) -> Self {
        let side = w.min(h).min(64);
        let mut pixels = Vec::with_capacity((side * side) as usize);
        for row in 0..side {
            for col in 0..side {
                let px = x + (2 * col + 1) * w / (2 * side);
                let py = y + (2 * row + 1) * h / (2 * side);
                let start = (py as usize * stride as usize + px as usize) * 4;
                let Some(color) = data.get(start..start + 4) else {
                    return Self::default();
                };
                pixels.push([color[0], color[1], color[2], color[3]]);
            }
        }
        Self {
            side: side as usize,
            pixels,
        }
    }

    fn sample(&self, u: f32, v: f32) -> [u8; 4] {
        if self.side == 0 {
            // A missing sheet still gives a readable, neutral spark.
            let (x, y) = ((u - 0.5).abs(), (v - 0.5).abs());
            return [
                255,
                255,
                255,
                if (x + y) < 0.56 && x.min(y) < 0.17 {
                    255
                } else {
                    0
                },
            ];
        }
        let index = |t: f32| ((t * self.side as f32) as usize).min(self.side - 1);
        self.pixels[index(v) * self.side + index(u)]
    }
}

struct Burst {
    kind: usize,
    rates: [u8; 4],
    tick: usize,
    hits: ParticlePool,
    spells: VanillaParticleEngine,
}
impl Burst {
    fn new(kind: usize, rates: [u8; 4]) -> Self {
        let mut hits = ParticlePool::with_seed(SEED);
        let mut spells = VanillaParticleEngine::with_seed(SEED);
        hits.spawn_percent = rates;
        spells.spawn_percent = rates;
        if kind <= 2 {
            // Two short waves make a hit legible at preview scale.
            for _ in 0..2 {
                for magic in [false, true] {
                    if kind == 0 || kind == 1 + magic as usize {
                        hits.spawn_crit_burst_box([0., 0., 0.12], 0.6, 1.8, magic);
                    }
                }
            }
        } else if kind == 3 {
            for i in 0..36 {
                let theta = i as f32 * 2.4;
                let pos = [
                    theta.cos() * 0.43,
                    0.12 + 1.48 * i as f32 / 36.,
                    theta.sin() * 0.43,
                ];
                spells.spawn_colored_spell(
                    EnumParticleTypes::SpellMob,
                    pos,
                    [0., 0.12, 0.],
                    1.,
                    [0.76, 0.47, 1.],
                );
            }
        } else {
            hits.spawn_block_break([-0.5, 0.03, -0.28], [0., 0., 1., 1.], [1.; 3]);
        }
        Self {
            kind,
            rates,
            tick: 0,
            hits,
            spells,
        }
    }
    fn advance(&mut self, frame: usize) {
        while self.tick < frame {
            self.hits.tick();
            self.spells.tick();
            self.tick += 1;
        }
    }
}

impl Stage {
    pub(super) fn from_pack(pack: &ResourceReloadSnapshot) -> Self {
        let mut result = Self::default();
        if let Some(sheet) = &pack.particles_texture {
            let w = sheet.width / 16;
            let h = sheet.height / 16;
            result.sprites = TILES
                .iter()
                .map(|&tile| {
                    Sprite::crop(
                        &sheet.rgba,
                        sheet.width,
                        [tile % 16 * w, tile / 16 * h, w, h],
                    )
                })
                .collect();
        }
        let blocks = &pack.block_atlas;
        if let Some((x, y, w, h)) = blocks.tile_rect_px("stone") {
            result.stone = Sprite::crop(&blocks.rgba, blocks.width, [x, y, w, h]);
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        &mut self,
        kind: usize,
        style: ParticleStyle,
        now: f64,
        scale: f32,
        project: impl Fn([f32; 3]) -> Vec3,
        pixels: &mut [u8],
        depth: &mut [f32],
    ) {
        let age = (now % PERIOD) as f32;
        // Run hit particles at half speed, keeping vanilla physics at 20 TPS.
        let ticks = age * if kind <= 2 { 10. } else { 20. };
        let frame = ticks.floor() as usize;
        let partial = ticks.fract();
        if self
            .burst
            .as_ref()
            .is_none_or(|b| b.tick > frame || b.kind != kind || b.rates != style.rates)
        {
            self.burst = Some(Burst::new(kind, style.rates));
        }
        let burst = self.burst.as_mut().unwrap();
        burst.advance(frame);
        let effects = Particles::from_style(style, now);
        let fallback = Sprite::default();
        let mut billboard = |index: usize,
                             prev: [f32; 3],
                             pos: [f32; 3],
                             half: f32,
                             uv: [f32; 4],
                             mut color: [f32; 4]| {
            if !effects.keep(index) {
                return;
            }
            let point = std::array::from_fn(|i| prev[i] + (pos[i] - prev[i]) * partial);
            let center = project(point);
            let radius = half * scale * effects.size;
            if radius < 0.25 {
                return;
            }
            let (sprite, region) = if kind == 4 {
                (&self.stone, uv)
            } else {
                let tile = (uv[0] * 16.).round() as u32 + (uv[1] * 16.).round() as u32 * 16;
                (
                    TILES
                        .iter()
                        .position(|&n| n == tile)
                        .and_then(|i| self.sprites.get(i))
                        .unwrap_or(&fallback),
                    [0., 0., 1., 1.],
                )
            };
            effects.color(&mut color);
            let inside = |n: f32| n.clamp(0., N as f32) as usize;
            let left = inside((center.x - radius).floor());
            let right = inside((center.x + radius).ceil());
            for y in inside((center.y - radius).floor())..inside((center.y + radius).ceil()) {
                let v = ((y as f32 + 0.5 - center.y) / (radius * 2.) + 0.5).clamp(0., 1.);
                for x in left..right {
                    let i = y * N + x;
                    if center.z <= depth[i] {
                        continue;
                    }
                    let u = ((x as f32 + 0.5 - center.x) / (radius * 2.) + 0.5).clamp(0., 1.);
                    let tex = sprite.sample(
                        region[0] + u * (region[2] - region[0]),
                        region[1] + v * (region[3] - region[1]),
                    );
                    let alpha = tex[3] as f32 / 255. * color[3];
                    if alpha < 0.06 {
                        continue;
                    }
                    let dest = &mut pixels[4 * i..4 * i + 4];
                    let behind = dest[3] as f32 / 255. * (1. - alpha);
                    let out = alpha + behind;
                    for k in 0..3 {
                        dest[k] = ((tex[k] as f32 * color[k] * alpha + dest[k] as f32 * behind)
                            / out)
                            .round() as u8;
                    }
                    dest[3] = (255. * out).round() as u8;
                    depth[i] = center.z;
                }
            }
        };
        for (i, p) in burst.hits.particles().enumerate() {
            let pop = if kind == 4 {
                1.
            } else {
                ((p.age as f32 + partial) * 32. / p.max_age.max(1) as f32).min(1.)
            };
            billboard(
                i,
                p.prev_pos,
                p.pos,
                0.1 * p.scale * pop,
                p.uv_rect,
                p.color,
            );
        }
        for (i, p) in burst.spells.particles().enumerate() {
            billboard(
                i,
                p.prev_pos,
                p.pos,
                p.render_half_size(partial),
                p.current_uv(),
                p.render_color(partial),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn capture(kind: usize, s: ParticleStyle, occluded: bool) -> Vec<u8> {
        let mut stage = Stage::default();
        let mut rgba = vec![0; 4 * N * N];
        let mut depth = vec![if occluded { 1000. } else { f32::NEG_INFINITY }; N * N];
        stage.draw(
            kind,
            s,
            0.32,
            100.,
            |[x, y, z]| Vec3::new(192. + x * 100., 295. - y * 100., z),
            &mut rgba,
            &mut depth,
        );
        rgba
    }
    #[test]
    fn all_emitters_respect_their_rate_density_and_depth() {
        let s = ParticleStyle::VANILLA;
        for kind in 0..=4 {
            let frame = capture(kind, s, false);
            assert!(frame.iter().any(|&v| v > 0), "kind {kind}");
            assert_eq!(frame, capture(kind, s, false));
            assert!(capture(kind, s, true).iter().all(|&v| v == 0));
            assert!(
                capture(kind, ParticleStyle { density: 0, ..s }, false)
                    .iter()
                    .all(|&v| v == 0)
            );
            let mut zero = s;
            if kind == 0 {
                zero.rates[..2].fill(0);
            } else {
                zero.rates[kind - 1] = 0;
            }
            assert!(capture(kind, zero, false).iter().all(|&v| v == 0));
        }
    }

    #[test]
    fn particle_size_tint_and_pack_tiles_are_applied() {
        let s = ParticleStyle {
            tint: Some([255, 0, 0]),
            ..ParticleStyle::VANILLA
        };
        let big = capture(1, ParticleStyle { size: 200, ..s }, false);
        let small = capture(1, ParticleStyle { size: 25, ..s }, false);
        let count = |f: &[u8]| f.chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(count(&big) > count(&small) && count(&small) > 0);
        assert!(big.chunks_exact(4).all(|p| p[1] == 0 && p[2] == 0));
        let sheet = [1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255];
        let tile = Sprite::crop(&sheet, 2, [1, 0, 1, 1]);
        assert_eq!(tile.sample(0.5, 0.5), [4, 5, 6, 255]);
    }
}
