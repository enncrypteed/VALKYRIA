//! Build entity transforms near zero before narrowing to f32. Lighting,
//! collision, visibility and server interpolation stay in world coordinates.
use super::caches::{ExtrudedBucketScratch, GpuEntityBoxOut};
use valkyria_render::LitEntityBatch;

/// Keep one stable origin across nearby camera chunk changes. The renderer
/// subtracts this base from its own origin before projecting these buffers.
pub(super) fn origin(eye: [f64; 3], shaders: bool) -> [f32; 3] {
    if shaders || eye[0].abs().max(eye[2].abs()) < 2048. {
        return [0.; 3];
    }
    let cell = |v: f64| ((v / 256.).round() * 256.) as f32;
    [cell(eye[0]), 0., cell(eye[2])]
}
#[inline]
pub(super) fn local(p: [f64; 3], base: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| (p[i] - f64::from(base[i])) as f32)
}
pub(super) fn relative(p: [f64; 3], base: [f32; 3]) -> [f64; 3] {
    std::array::from_fn(|i| p[i] - f64::from(base[i]))
}
pub(super) fn translate_batches(batches: &mut [LitEntityBatch], base: [f32; 3]) {
    for batch in batches {
        for v in &mut batch.verts {
            v.pos[0] -= base[0];
            v.pos[2] -= base[2];
        }
    }
}

/// Only tile meshes, moving blocks and portal layers arrive in world
/// coordinates. Convert their output without modifying cached source meshes.
#[derive(Default)]
pub(super) struct Runs {
    world: bool,
    batches: usize,
    boxes: [usize; 3],
    items: Vec<usize>,
}
impl Runs {
    pub(super) fn switch(
        &mut self,
        world: bool,
        base: [f32; 3],
        batches: &mut [LitEntityBatch],
        gpu: Option<&mut GpuEntityBoxOut<'_>>,
        items: &mut ExtrudedBucketScratch,
    ) {
        if base == [0.; 3] || self.world == world {
            return;
        }
        self.world = world;
        if world {
            self.batches = batches.len();
            if let Some(g) = gpu {
                self.boxes = [g.opaque.len(), g.glint_armor.len(), g.translucent.len()];
            }
            self.items.clear();
            self.items
                .extend(items.buckets.iter().map(|(_, instances)| instances.len()));
            return;
        }
        translate_batches(&mut batches[self.batches..], base);
        if let Some(g) = gpu {
            for (list, start) in [&mut *g.opaque, &mut *g.glint_armor, &mut *g.translucent]
                .into_iter()
                .zip(self.boxes)
            {
                for b in &mut list[start..] {
                    b.row0[3] -= base[0];
                    b.row2[3] -= base[2];
                }
            }
        }
        for (index, (_, bucket)) in items.buckets.iter_mut().enumerate() {
            let start = self.items.get(index).copied().unwrap_or(0);
            for item in &mut bucket[start..] {
                if item.light_meta[2] > 0.5 {
                    item.col0_tx[0] -= base[0];
                    item.col0_tx[2] -= base[2];
                } else {
                    item.col0_tx[3] -= base[0];
                    item.col2_tz[3] -= base[2];
                }
            }
        }
    }
}
