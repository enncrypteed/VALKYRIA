//! Group compatible entity draws without reordering ordinary transparent surfaces.
use valkyria_models::EntityVertex;
use valkyria_render::{EntityBatchTexture, ExtraEntityTexture, LitEntityBatch};
use valkyria_world::FastHashMap;

type Mesh = (Vec<EntityVertex>, Vec<u32>);
type Pool<'a> = Option<&'a mut Vec<Mesh>>;

pub(in crate::session) trait MeshPool {
    fn take_mesh(&mut self, vertices: usize, indices: usize) -> Mesh;
    fn recycle_mesh(&mut self, vertices: Vec<EntityVertex>, indices: Vec<u32>);
    fn recycle_merged(&mut self, vertices: Vec<EntityVertex>, indices: Vec<u32>);
}

impl MeshPool for Pool<'_> {
    fn take_mesh(&mut self, vertices: usize, indices: usize) -> Mesh {
        if let Some((mut v, mut i)) = self.as_deref_mut().and_then(Vec::pop) {
            v.clear();
            i.clear();
            (v, i)
        } else {
            (Vec::with_capacity(vertices), Vec::with_capacity(indices))
        }
    }

    fn recycle_mesh(&mut self, vertices: Vec<EntityVertex>, indices: Vec<u32>) {
        if let Some(pool) = self.as_deref_mut()
            && pool.len() < 128
        {
            pool.push((vertices, indices));
        }
    }

    fn recycle_merged(&mut self, mut vertices: Vec<EntityVertex>, mut indices: Vec<u32>) {
        // A combined draw can be much larger than the next model needing a buffer.
        if vertices.capacity() <= 8192 && indices.capacity() <= 16384 {
            vertices.clear();
            indices.clear();
            self.recycle_mesh(vertices, indices);
        }
    }
}

#[inline]
fn append_geometry(dst: &mut LitEntityBatch, vertices: &[EntityVertex], indices: &[u32]) {
    let base = dst.verts.len() as u32;
    dst.verts.extend_from_slice(vertices);
    if base == 0 {
        dst.indices.extend_from_slice(indices);
    } else {
        dst.indices.extend(indices.iter().map(|&i| i + base));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(in crate::session) struct OpaqueEntityBatchKey {
    layer: CachedLayer,
    fullbright: bool,
    no_fog: bool,
    overlay_bits: [u32; 4],
    cull_backface: bool,
    additive: bool,
}

impl OpaqueEntityBatchKey {
    fn global(batch: &LitEntityBatch) -> Option<Self> {
        // Additive layers commute and sign text does not overlap.
        if batch.translucent && !batch.additive && batch.texture != SIGN_TEXT {
            return None;
        }
        Some(Self {
            layer: CachedLayer {
                texture: batch.texture,
                bl: batch.block_light,
                sl: batch.sky_light,
                translucent: batch.translucent && !batch.additive,
                unshaded: batch.unshaded,
                enchanted: batch.enchanted,
                destroy_stage: batch.destroy_stage,
            },
            fullbright: batch.fullbright,
            no_fog: batch.no_fog,
            overlay_bits: batch.overlay_color.map(f32::to_bits),
            cull_backface: batch.cull_backface,
            additive: batch.additive,
        })
    }
}

fn same_translucent_draw(a: &LitEntityBatch, b: &LitEntityBatch) -> bool {
    a.texture == b.texture
        && a.block_light == b.block_light
        && a.sky_light == b.sky_light
        && a.fullbright == b.fullbright
        && a.no_fog == b.no_fog
        && a.unshaded == b.unshaded
        && a.overlay_color == b.overlay_color
        && a.enchanted == b.enchanted
        && a.cull_backface == b.cull_backface
        && a.destroy_stage == b.destroy_stage
}

pub(in crate::session) fn coalesce_lit_entity_batches_into(
    batches: &mut Vec<LitEntityBatch>,
    opaque_slots: &mut FastHashMap<OpaqueEntityBatchKey, usize>,
    out: &mut Vec<LitEntityBatch>,
    mut pool: Pool<'_>,
) {
    out.clear();
    if batches.len() <= 1 {
        out.extend(
            batches
                .drain(..)
                .filter(|b| !b.verts.is_empty() && !b.indices.is_empty()),
        );
        return;
    }
    opaque_slots.clear();
    let mut last_translucent: Option<usize> = None;
    for batch in batches.drain(..) {
        if batch.verts.is_empty() || batch.indices.is_empty() {
            continue;
        }
        let index = if let Some(key) = OpaqueEntityBatchKey::global(&batch) {
            *opaque_slots.entry(key).or_insert(out.len())
        } else if let Some(index) = last_translucent
            && same_translucent_draw(&out[index], &batch)
        {
            index
        } else {
            last_translucent = Some(out.len());
            out.len()
        };
        if let Some(dst) = out.get_mut(index) {
            append_geometry(dst, &batch.verts, &batch.indices);
            pool.recycle_merged(batch.verts, batch.indices);
        } else {
            out.push(batch);
        }
    }
}

const SIGN_TEXT: EntityBatchTexture = EntityBatchTexture::Extra(ExtraEntityTexture::SignFont);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(in crate::session) struct CachedLayer {
    texture: EntityBatchTexture,
    bl: u8,
    sl: u8,
    translucent: bool,
    unshaded: bool,
    enchanted: bool,
    destroy_stage: Option<u8>,
}

impl CachedLayer {
    pub fn new(texture: EntityBatchTexture, bl: u8, sl: u8) -> Self {
        Self {
            texture,
            bl,
            sl,
            translucent: false,
            unshaded: false,
            enchanted: false,
            destroy_stage: None,
        }
    }

    pub fn translucent(self, value: bool) -> Self {
        Self {
            translucent: value,
            ..self
        }
    }

    pub fn unshaded(self, value: bool) -> Self {
        Self {
            unshaded: value,
            ..self
        }
    }

    pub fn enchanted(self, value: bool) -> Self {
        Self {
            enchanted: value,
            ..self
        }
    }

    pub fn destroy_stage(self, value: Option<u8>) -> Self {
        Self {
            destroy_stage: value,
            ..self
        }
    }

    pub fn matches(self, batch: &LitEntityBatch) -> bool {
        batch.translucent == self.translucent
            && !batch.additive
            && batch.texture == self.texture
            && batch.block_light == self.bl
            && batch.sky_light == self.sl
            && !batch.fullbright
            && !batch.no_fog
            && batch.unshaded == self.unshaded
            && batch.overlay_color == [0.0; 4]
            && batch.enchanted == self.enchanted
            && !batch.cull_backface
            && batch.destroy_stage == self.destroy_stage
    }

    /// Only sign text can be merged across intervening translucent batches.
    pub fn recent(self, out: &mut [LitEntityBatch]) -> Option<&mut LitEntityBatch> {
        let limit = if self.translucent && self.texture != SIGN_TEXT { 1 } else { 24 };
        out.iter_mut().rev().take(limit).find(|batch| self.matches(batch))
    }

    pub fn append(
        self,
        out: &mut Vec<LitEntityBatch>,
        pool: &mut Pool<'_>,
        vertices: &[EntityVertex],
        indices: &[u32],
    ) {
        if vertices.is_empty() || indices.is_empty() {
            return;
        }
        if let Some(dst) = self.recent(out) {
            append_geometry(dst, vertices, indices);
            return;
        }
        let (mut v, mut i) = pool.take_mesh(vertices.len(), indices.len());
        v.extend_from_slice(vertices);
        i.extend_from_slice(indices);
        let batch = if self.translucent {
            LitEntityBatch::translucent(self.texture, v, i, self.bl, self.sl, false)
        } else {
            LitEntityBatch::opaque(self.texture, v, i, self.bl, self.sl)
        };
        out.push(
            batch
                .with_unshaded(self.unshaded)
                .with_enchanted(self.enchanted)
                .with_destroy_stage(self.destroy_stage),
        );
    }
}

#[test]
fn layer_reuse_and_coalescing_preserve_blend_order_and_indices() {
    let v = EntityVertex {
        pos: [0.; 3],
        uv: [0.; 2],
        normal: [0.; 3],
        color: [1.; 4],
    };
    let solid = CachedLayer::new(EntityBatchTexture::Extra(ExtraEntityTexture::BlockAtlas), 2, 14);
    let alpha = solid.translucent(true);
    let text = CachedLayer::new(SIGN_TEXT, 2, 14).translucent(true);
    let mut draws = Vec::new();
    let mut pool = vec![(vec![v], vec![99])];
    for layer in [alpha, solid, alpha, text, solid.enchanted(true), text, solid] {
        layer.append(&mut draws, &mut Some(&mut pool), &[v; 3], &[0, 1, 2]);
    }
    // Ordinary alpha survives an intervening solid draw during local appends.
    // Text and matching solids can reach earlier batches without changing order.
    assert_eq!(draws.len(), 5);
    assert_eq!(draws[0].indices, [0, 1, 2]);
    assert_eq!(draws[1].indices, [0, 1, 2, 3, 4, 5]);
    assert_eq!(draws[3].indices, draws[1].indices);
    assert!(draws[4].enchanted);

    let mut merged = Vec::new();
    coalesce_lit_entity_batches_into(
        &mut draws,
        &mut FastHashMap::default(),
        &mut merged,
        Some(&mut pool),
    );
    assert_eq!(merged.len(), 4);
    assert_eq!(merged[0].indices, [0, 1, 2, 3, 4, 5]);
    assert_eq!(merged[2].texture, SIGN_TEXT);
    assert!(merged[3].enchanted);
    assert_eq!(pool.len(), 1);
    assert!(pool[0].0.is_empty() && pool[0].1.is_empty());
}
