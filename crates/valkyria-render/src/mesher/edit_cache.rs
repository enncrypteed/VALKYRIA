//! Reuse unchanged sections when the player's column is remeshed synchronously.
//! The background workers still build streamed columns directly. A single
//! cached column bounds retained memory independently of render distance.

use std::sync::{Arc, Weak};

use valkyria_assets::BlockAtlas;
use valkyria_core::ChunkPos;
use valkyria_mesher::BakedBlockCache;
use valkyria_world::{ChunkColumn, ClientWorld, SECTIONS_PER_CHUNK};

use super::biome::ChunkBiomeCache;
use super::{
    BiomeColormapBuffers, ChunkMeshData, ChunkNeighborhood, MesherOptions, mesh_chunk_neighborhood,
};

// Limit by vector capacities. The input snapshots normally share existing
// storage. Reserve room for all nine columns in case an edit detaches them.
const MAX_RETAINED_BYTES: usize = 6 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct EditMesher {
    last: Option<Box<CachedColumn>>,
    tints: Option<Box<ChunkBiomeCache>>,
}

struct CachedColumn {
    pos: ChunkPos,
    options: MesherOptions,
    array_layers: usize,
    atlas: Weak<BlockAtlas>,
    models: Option<Weak<BakedBlockCache>>,
    colors: Option<Weak<BiomeColormapBuffers>>,
    columns: [Option<Arc<ChunkColumn>>; 9],
    mesh: Arc<ChunkMeshData>,
    vertices: [Option<VertexSpan>; SECTIONS_PER_CHUNK],
}

#[derive(Clone, Copy)]
struct VertexSpan {
    start: [usize; 3],
    end: [usize; 3],
}

pub(super) struct EditPlan<'a> {
    reuse: u16,
    previous: Option<&'a CachedColumn>,
    vertices: [Option<VertexSpan>; SECTIONS_PER_CHUNK],
}

impl EditMesher {
    pub(crate) fn clear(&mut self) {
        self.last = None;
        self.tints = None;
    }

    pub(crate) fn unload(&mut self, pos: ChunkPos) {
        if self
            .last
            .as_ref()
            .is_some_and(|old| old.pos.x.abs_diff(pos.x) <= 1 && old.pos.z.abs_diff(pos.z) <= 1)
        {
            self.clear();
        }
    }

    pub(crate) fn mesh(
        &mut self,
        world: &ClientWorld,
        pos: ChunkPos,
        atlas: &Arc<BlockAtlas>,
        models: Option<&Arc<BakedBlockCache>>,
        options: MesherOptions,
        colors: Option<&Arc<BiomeColormapBuffers>>,
    ) -> Arc<ChunkMeshData> {
        let columns = std::array::from_fn(|i| {
            let neighbor = ChunkPos::new(pos.x + i as i32 % 3 - 1, pos.z + i as i32 / 3 - 1);
            world.chunks.snapshot(&neighbor)
        });
        let array_layers =
            super::ACTIVE_MAX_ATLAS_ARRAY_LAYERS.load(std::sync::atomic::Ordering::Acquire);
        let previous = self.last.as_deref().filter(|old| {
            old.pos == pos
                && old.options == options
                && old.array_layers == array_layers
                && Weak::as_ptr(&old.atlas) == Arc::as_ptr(atlas)
                && old.models.as_ref().map(Weak::as_ptr) == models.map(Arc::as_ptr)
                && old.colors.as_ref().map(Weak::as_ptr) == colors.map(Arc::as_ptr)
        });
        let mut plan = EditPlan {
            reuse: previous.map_or(0, |old| reusable_sections(&old.columns, &columns)),
            previous,
            vertices: [None; SECTIONS_PER_CHUNK],
        };
        let mesh = if let Some(old) = previous
            && plan.reuse == u16::MAX
        {
            plan.vertices = old.vertices;
            Arc::clone(&old.mesh)
        } else {
            let tints = self
                .tints
                .get_or_insert_with(|| Box::new(ChunkBiomeCache::new()));
            // Color only depends on the 3x3 biome IDs, world coordinates, tint
            // and colormaps. Reuse it across geometry and light changes.
            if plan.reuse == 0 {
                tints.reset();
            }
            let refs = std::array::from_fn(|i| columns[i].as_deref());
            Arc::new(mesh_chunk_neighborhood(
                ChunkNeighborhood::from_cols(pos, refs),
                atlas,
                models.map(Arc::as_ref),
                options,
                colors.map(Arc::as_ref),
                Some((&mut plan, tints)),
            ))
        };
        let input_bytes: usize = columns
            .iter()
            .flatten()
            .map(|column| {
                std::mem::size_of::<ChunkColumn>()
                    + 16 * 1024 * 12
                    + column.flower_pots.capacity() * 16
            })
            .sum();
        let bytes = input_bytes
            + retained_bytes(&mesh)
            + std::mem::size_of::<ChunkBiomeCache>()
            + std::mem::size_of::<CachedColumn>()
            + std::mem::size_of::<ChunkMeshData>();
        self.last = (bytes <= MAX_RETAINED_BYTES).then(|| {
            Box::new(CachedColumn {
                pos,
                options,
                array_layers,
                atlas: Arc::downgrade(atlas),
                models: models.map(Arc::downgrade),
                colors: colors.map(Arc::downgrade),
                columns,
                mesh: Arc::clone(&mesh),
                vertices: plan.vertices,
            })
        });
        mesh
    }
}

fn retained_bytes(m: &ChunkMeshData) -> usize {
    fn bytes<T>(v: &Vec<T>) -> usize {
        v.capacity() * std::mem::size_of::<T>()
    }
    bytes(&m.opaque_verts)
        + bytes(&m.cutout_verts)
        + bytes(&m.trans_verts)
        + bytes(&m.opaque_indices)
        + bytes(&m.cutout_indices)
        + bytes(&m.trans_indices)
        + bytes(&m.greedy_opaque_quads)
        + bytes(&m.greedy_cutout_quads)
        + bytes(&m.greedy_trans_quads)
        + bytes(&m.opaque_classes)
        + bytes(&m.cutout_classes)
        + bytes(&m.trans_classes)
}

// A write gets its own column, so an unchanged Arc proves that every voxel
// and light value still matches. For changed columns compare exact inputs.
// This also handles unload/reload and two unrelated worlds with equal revisions.
fn reusable_sections(
    old: &[Option<Arc<ChunkColumn>>; 9],
    new: &[Option<Arc<ChunkColumn>>; 9],
) -> u16 {
    let mut dirty = 0u16;
    for (a, b) in old.iter().zip(new) {
        let (a, b) = match (a, b) {
            (None, None) => continue,
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => continue,
            (Some(a), Some(b)) => (a, b),
            _ => return 0,
        };
        if a.has_sky != b.has_sky || a.biomes != b.biomes || a.flower_pots != b.flower_pots {
            return 0;
        }
        let mut missing_below = 0u16;
        for (i, (sa, sb)) in a.sections.iter().zip(&b.sections).enumerate() {
            let bit = 1u16 << i;
            let block_change = match (sa, sb) {
                (Some(sa), Some(sb)) => {
                    let change = sa.non_air_count != sb.non_air_count || sa.states != sb.states;
                    if !change && sa.block_light == sb.block_light && sa.sky_light == sb.sky_light {
                        continue;
                    }
                    // The mesher reads a one-block halo, with another
                    // neighbor sample when a slab or stair borrows light.
                    // Keep four rows on each side as a conservative margin.
                    let changed_edge = |y: usize| {
                        sa.states[y * 256..(y + 4) * 256] != sb.states[y * 256..(y + 4) * 256]
                            || sa.block_light[y * 128..(y + 4) * 128]
                                != sb.block_light[y * 128..(y + 4) * 128]
                            || sa.sky_light[y * 128..(y + 4) * 128]
                                != sb.sky_light[y * 128..(y + 4) * 128]
                    };
                    if changed_edge(0) {
                        dirty |= bit >> 1;
                    }
                    if changed_edge(12) {
                        dirty |= bit << 1;
                    }
                    change
                }
                (None, None) => {
                    missing_below |= bit;
                    continue;
                }
                _ => {
                    dirty |= bit << 1 | bit >> 1;
                    true
                }
            };
            // Empty sections infer sky from all sections above them.
            if a.has_sky && block_change {
                dirty |= missing_below | missing_below << 1 | missing_below >> 1;
            }
            dirty |= bit;
        }
    }
    !dirty
}

impl EditPlan<'_> {
    pub(super) fn record(&mut self, i: usize, start: [usize; 3], mesh: &ChunkMeshData) {
        self.vertices[i] = Some(VertexSpan {
            start,
            end: [
                mesh.opaque_verts.len(),
                mesh.cutout_verts.len(),
                mesh.trans_verts.len(),
            ],
        });
    }

    pub(super) fn append_unchanged(&mut self, i: usize, dst: &mut ChunkMeshData) -> bool {
        if self.reuse & (1 << i) == 0 {
            return false;
        }
        let Some(old) = self.previous else {
            return false;
        };
        let src = old.mesh.as_ref();
        let mut sec = src.sections[i];
        let Some(span) = old.vertices[i] else {
            // Empty or buried. Their ranges always remain at zero.
            dst.sections[i] = sec;
            return true;
        };
        let start = [
            dst.opaque_verts.len(),
            dst.cutout_verts.len(),
            dst.trans_verts.len(),
        ];
        let delta =
            |channel: usize| (start[channel] as u32).wrapping_sub(span.start[channel] as u32);
        for (channel, (vertices, classes, out_vertices, out_classes)) in [
            (
                &src.opaque_verts,
                &src.opaque_classes,
                &mut dst.opaque_verts,
                &mut dst.opaque_classes,
            ),
            (
                &src.cutout_verts,
                &src.cutout_classes,
                &mut dst.cutout_verts,
                &mut dst.cutout_classes,
            ),
            (
                &src.trans_verts,
                &src.trans_classes,
                &mut dst.trans_verts,
                &mut dst.trans_classes,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let range = span.start[channel]..span.end[channel];
            out_vertices.extend_from_slice(&vertices[range.clone()]);
            out_classes.extend_from_slice(&classes[range]);
        }
        copy_indices(
            &src.opaque_indices,
            &mut dst.opaque_indices,
            delta(0),
            &mut sec.opaque_start,
            &mut sec.opaque_end,
            Some(&mut sec.opaque_dir_bounds),
        );
        copy_indices(
            &src.cutout_indices,
            &mut dst.cutout_indices,
            delta(1),
            &mut sec.cutout_start,
            &mut sec.cutout_end,
            Some(&mut sec.cutout_dir_bounds),
        );
        copy_indices(
            &src.trans_indices,
            &mut dst.trans_indices,
            delta(2),
            &mut sec.trans_start,
            &mut sec.trans_end,
            None,
        );
        for (source, output, lo, hi, bounds) in [
            (
                &src.greedy_opaque_quads,
                &mut dst.greedy_opaque_quads,
                &mut sec.greedy_opaque_start,
                &mut sec.greedy_opaque_end,
                &mut sec.greedy_opaque_dir_bounds,
            ),
            (
                &src.greedy_cutout_quads,
                &mut dst.greedy_cutout_quads,
                &mut sec.greedy_cutout_start,
                &mut sec.greedy_cutout_end,
                &mut sec.greedy_cutout_dir_bounds,
            ),
            (
                &src.greedy_trans_quads,
                &mut dst.greedy_trans_quads,
                &mut sec.greedy_trans_start,
                &mut sec.greedy_trans_end,
                &mut sec.greedy_trans_dir_bounds,
            ),
        ] {
            let offset = output.len() as u32;
            output.extend_from_slice(&source[*lo as usize..*hi as usize]);
            rebase(bounds, *lo, offset);
            *lo = offset;
            *hi = output.len() as u32;
        }
        dst.sections[i] = sec;
        self.record(i, start, dst);
        true
    }
}

fn copy_indices(
    src: &[u32],
    dst: &mut Vec<u32>,
    delta: u32,
    start: &mut u32,
    end: &mut u32,
    bounds: Option<&mut [u32; 8]>,
) {
    let offset = dst.len() as u32;
    let indices = &src[*start as usize..*end as usize];
    if delta == 0 {
        dst.extend_from_slice(indices);
    } else {
        dst.extend(indices.iter().map(|idx| idx.wrapping_add(delta)));
    }
    if let Some(bounds) = bounds {
        rebase(bounds, *start, offset);
    }
    *start = offset;
    *end = dst.len() as u32;
}

fn rebase(bounds: &mut [u32; 8], old: u32, new: u32) {
    for b in bounds {
        *b = (*b - old) + new;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesher::{AtlasTile, mesh_chunk_with_colormaps};
    use valkyria_world::blocks;

    fn atlas() -> Arc<BlockAtlas> {
        Arc::new(BlockAtlas {
            rules: Default::default(),
            width: 16,
            height: 16,
            tile_size: 16,
            grid_cols: 1,
            rgba: vec![255; 16 * 16 * 4],
            tiles: [(
                "__missing__".to_owned(),
                AtlasTile {
                    u0: 0.0,
                    v0: 0.0,
                    u1: 1.0,
                    v1: 1.0,
                    tile_index: 0,
                },
            )]
            .into_iter()
            .collect(),
        })
    }

    fn assert_same(a: &ChunkMeshData, b: &ChunkMeshData) {
        assert_eq!(a.sections, b.sections);
        for (va, vb) in [
            (&a.opaque_verts, &b.opaque_verts),
            (&a.cutout_verts, &b.cutout_verts),
            (&a.trans_verts, &b.trans_verts),
        ] {
            assert!(bytemuck::cast_slice::<_, u8>(va) == bytemuck::cast_slice::<_, u8>(vb));
        }
        assert_eq!(a.opaque_classes, b.opaque_classes);
        assert_eq!(a.cutout_classes, b.cutout_classes);
        assert_eq!(a.trans_classes, b.trans_classes);
        assert_eq!(a.opaque_indices, b.opaque_indices);
        assert_eq!(a.cutout_indices, b.cutout_indices);
        assert_eq!(a.trans_indices, b.trans_indices);
        assert_eq!(a.greedy_opaque_quads, b.greedy_opaque_quads);
        assert_eq!(a.greedy_cutout_quads, b.greedy_cutout_quads);
        assert_eq!(a.greedy_trans_quads, b.greedy_trans_quads);
    }

    #[test]
    fn immediate_edits_match_full_mesh_including_shifted_ranges_and_translucency() {
        let atlas = atlas();
        let colors = Arc::new(BiomeColormapBuffers {
            grass_rgba: (0..256 * 256 * 4).map(|i| (i / 11) as u8).collect(),
            foliage_rgba: (0..256 * 256 * 4).map(|i| (i / 37) as u8).collect(),
        });
        let mut world = ClientWorld::generate_showcase(1);
        let pos = ChunkPos::new(0, 0);
        // Keep a gap above the surface. A change to this roof can flip
        // implicit sky levels in absent sections lower than the edit.
        for y in [94, 144, 255] {
            for x in 0..16 {
                for (z, block) in [
                    (0, blocks::GLASS),
                    (2, blocks::GRASS),
                    (3, blocks::WATER),
                    (4, blocks::OAK_LEAVES),
                    (7, 53 << 4),
                    (13, 44 << 4),
                ] {
                    world.set_block(x, y, z, block);
                }
            }
        }
        let mut cache = EditMesher::default();
        for greedy_enabled in [true, false] {
            let options = MesherOptions {
                greedy_enabled,
                ..Default::default()
            };
            for i in 0..90 {
                let x = [-1, 0, 1, 7, 14, 15, 16][i % 7];
                let z = [0, 3, 7, 12, 15, 16][i % 6];
                let y = [0, 14, 16, 62, 65, 92, 94, 95, 96, 142, 144, 158, 255][i % 13];
                let block = [
                    blocks::GLASS,
                    0,
                    blocks::OAK_LEAVES,
                    blocks::STONE,
                    blocks::WATER,
                ][i % 5];
                world.apply_block_change(x, y, z, block);
                if i % 11 == 0 {
                    world.chunks.get_mut(&pos).unwrap().biomes[7] = (i % 13) as u8;
                }
                if i % 3 == 0 {
                    let col = world.chunks.get_mut(&pos).unwrap();
                    let sec = col.sections[5].as_mut().unwrap();
                    sec.set_sky_light(4, i % 16, 3, (i as u8) & 15);
                    sec.set_block_light(7, 15, 2, (i as u8) & 15);
                }
                let actual = cache.mesh(&world, pos, &atlas, None, options, Some(&colors));
                let expected =
                    mesh_chunk_with_colormaps(&world, pos, &atlas, None, options, Some(&colors));
                assert_same(&actual, &expected);
            }
        }
    }

    #[test]
    fn cache_tracks_unloads_reloads_new_world_and_graphics_options() {
        let mut cache = EditMesher::default();
        let pos = ChunkPos::new(0, 0);
        let mut world = ClientWorld::new();
        let opts = MesherOptions {
            greedy_enabled: true,
            ..Default::default()
        };
        let resource = atlas();
        world.set_block(1, 16, 1, blocks::GRASS);
        let weak = Arc::downgrade(&world.chunks.snapshot(&pos).unwrap());
        let a = cache.mesh(&world, pos, &resource, None, opts, None);
        let same = cache.mesh(&world, pos, &resource, None, opts, None);
        assert!(Arc::ptr_eq(&a, &same));
        let next_atlas = atlas();
        let reloaded = cache.mesh(&world, pos, &next_atlas, None, opts, None);
        assert!(!Arc::ptr_eq(&a, &reloaded));
        let changed = cache.mesh(
            &world,
            pos,
            &next_atlas,
            None,
            MesherOptions::default(),
            None,
        );
        assert!(!Arc::ptr_eq(&changed, &reloaded));
        world.unload_all_chunks();
        cache.unload(pos);
        assert!(weak.upgrade().is_none());
        world.set_block(2, 120, 0, blocks::WATER);
        let new = cache.mesh(&world, pos, &next_atlas, None, opts, None);
        assert_same(
            &new,
            &mesh_chunk_with_colormaps(&world, pos, &next_atlas, None, opts, None),
        );
        cache.clear();
        assert!(cache.last.is_none() && cache.tints.is_none());
        assert_eq!(Arc::strong_count(&new), 1);
    }
}
