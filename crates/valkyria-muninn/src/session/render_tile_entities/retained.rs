//! Retain the index stream and the still vertices across banner and portal
//! animation. Draw order stays unchanged. Indices point into three contiguous
//! ranges: static meshes and poles, moving cloth, then portal sky and stars.

use super::{BlockPos, CachedBannerSpec, CachedTeChunkBucket, CachedTeLitChunkBatch};
use valkyria_models::EntityVertex;
use valkyria_models::box_mesh::{BOX_INDEX_COUNT, BOX_VERTEX_COUNT};
use valkyria_models::tile_entities::{
    BannerPose, END_PORTAL_PARALLAX_LAYER_COUNT, END_PORTAL_PARALLAX_VERTEX_COUNT,
    END_PORTAL_VERTEX_COUNT, EndPortalProjection, build_banner_tile_entity_mesh,
};
use valkyria_render::{
    EntityBatchTexture, ExtraEntityTexture, RetainedLitDraw, RetainedLitEntityPack,
    RetainedLitLayout,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

fn next_version() -> u64 {
    static VERSION: AtomicU64 = AtomicU64::new(1);
    VERSION.fetch_add(1, Ordering::Relaxed)
}

enum Part<'a> {
    Static(&'a CachedTeLitChunkBatch, u32),
    Banner(&'a CachedBannerSpec, u32),
}

type GroupKey = (EntityBatchTexture, u8, u8, bool);

struct Group<'a> {
    key: GroupKey,
    parts: Vec<Part<'a>>,
}

pub(in crate::session) struct RetainedTiles {
    visible: Vec<usize>,
    starts: Vec<Option<u32>>,
    tile_vertices: usize,
    tile_indices: usize,
    tile_draws: usize,
    steady_version: Option<u64>,
    include_steady: bool,
    portal_count: usize,
    portal_key: (u64, bool),
    portal_points: Vec<[f32; 3]>,
    poses: Vec<BannerPose>,
    pack: RetainedLitEntityPack,
    portal_stamp: Option<(i64, [i32; 3])>,
    // The render thread holds one immutable frame while the main thread
    // prepares the next one. Recycle the older buffer only when exclusive.
    alternate: Option<(Arc<Vec<EntityVertex>>, i64)>,
}

impl RetainedTiles {
    const EXTRA: usize = (512 * 1024) / std::mem::size_of::<EntityVertex>();

    fn size(bucket: &CachedTeChunkBucket) -> usize {
        bucket
            .static_lit
            .iter()
            .map(|g| g.verts.len())
            .sum::<usize>()
            + bucket
                .banners
                .iter()
                .map(|spec| if spec.is_wall { 1 } else { 2 })
                .sum::<usize>()
                * BOX_VERTEX_COUNT
    }

    fn includes(&self, buckets: &[CachedTeChunkBucket], visible: &[usize]) -> bool {
        if self.visible == visible {
            return true;
        }
        let mut shown = 0;
        for &i in visible {
            if self.starts[i].is_none() {
                return false;
            }
            shown += Self::size(&buckets[i]);
        }
        self.tile_vertices - shown <= Self::EXTRA.min(shown)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn for_view<'a>(
        entry: &'a mut Option<Self>,
        buckets: &[CachedTeChunkBucket],
        visible: &[usize],
        steady: Option<&RetainedLitEntityPack>,
        portal_count: usize,
        visibility_hash: u64,
        share_corners: bool,
        portals: impl Iterator<Item = BlockPos>,
    ) -> &'a mut Self {
        if entry.as_ref().is_none_or(|tiles| {
            !tiles.includes(buckets, visible)
                || steady.is_some_and(|p| Some(p.version) != tiles.steady_version)
        }) {
            *entry = Some(Self::new(buckets, visible, steady, portal_count));
        }
        let tiles = entry.as_mut().unwrap();
        let key = (visibility_hash, share_corners);
        if tiles.visible != visible
            || tiles.portal_count != portal_count
            || tiles.portal_key != key
            || tiles.include_steady != steady.is_some()
        {
            tiles.portal_key = key;
            tiles.include_steady = steady.is_some();
            tiles.select(buckets, visible, steady, portal_count, portals);
        }
        tiles
    }

    fn new(
        buckets: &[CachedTeChunkBucket],
        visible: &[usize],
        steady: Option<&RetainedLitEntityPack>,
        portal_count: usize,
    ) -> Self {
        // If the remainder is small, retain a stable vertex pool across turns.
        // Otherwise stick to the visible set. Never prefetch an unbounded lobby
        // or more than one extra visible set, particularly on shared-memory GPUs.
        let shown = visible
            .iter()
            .map(|&i| Self::size(&buckets[i]))
            .sum::<usize>();
        let all = buckets.iter().map(Self::size).sum::<usize>();
        let keep_all = all - shown <= Self::EXTRA.min(shown);
        let count = if keep_all { all } else { shown };
        let cloth = visible
            .iter()
            .map(|&i| buckets[i].banners.len())
            .sum::<usize>()
            * BOX_VERTEX_COUNT;
        let mut vertices = Vec::with_capacity(
            count
                + steady.map_or(0, |p| p.verts.len())
                + cloth
                + portal_count * (END_PORTAL_VERTEX_COUNT + END_PORTAL_PARALLAX_VERTEX_COUNT),
        );
        let mut starts = vec![None; buckets.len()];
        let mut bv = Vec::new();
        let mut bi = Vec::new();
        let mut append = |i: usize| {
            let b = &buckets[i];
            starts[i] = Some(vertices.len() as u32);
            for chunk in &b.static_lit {
                vertices.extend_from_slice(&chunk.verts);
            }
            for spec in &b.banners {
                bv.clear();
                bi.clear();
                build_banner_tile_entity_mesh(
                    spec.block_origin,
                    spec.is_wall,
                    spec.meta,
                    spec.rgb,
                    0.0,
                    &mut bv,
                    &mut bi,
                );
                vertices.extend_from_slice(&bv[BOX_VERTEX_COUNT..]);
            }
        };
        if keep_all {
            for i in 0..buckets.len() {
                append(i);
            }
        } else {
            for &i in visible {
                append(i);
            }
        }
        debug_assert_eq!(vertices.len(), count);
        if let Some(p) = steady {
            vertices.extend_from_slice(&p.verts);
        }
        Self {
            visible: Vec::new(),
            tile_vertices: count,
            tile_indices: 0,
            tile_draws: 0,
            steady_version: steady.map(|p| p.version),
            include_steady: false,
            starts,
            portal_count: 0,
            portal_key: (0, false),
            portal_points: Vec::new(),
            poses: Vec::new(),
            pack: RetainedLitEntityPack {
                version: 0,
                layout: Some(RetainedLitLayout {
                    static_id: next_version(),
                    topology: 0,
                    static_vertices: vertices.len() as u32,
                    cloth_vertices: 0,
                    cloth_step: i64::MIN,
                }),
                verts: Arc::new(vertices),
                indices: Arc::default(),
                draws: Arc::default(),
            },
            portal_stamp: None,
            alternate: None,
        }
    }

    fn select(
        &mut self,
        buckets: &[CachedTeChunkBucket],
        visible: &[usize],
        steady: Option<&RetainedLitEntityPack>,
        portal_count: usize,
        portals: impl Iterator<Item = BlockPos>,
    ) {
        // Preserve the original material/light grouping, including the first
        // occurrence of each draw and the order of its translucent primitives.
        let mut groups: Vec<Group<'_>> = Vec::new();
        let layout = self.pack.layout.as_mut().unwrap();
        let static_count = layout.static_vertices as usize;
        let mut cloth_count = 0;
        let mut index_count = 0;
        let mut push = |key: GroupKey, part| {
            if let Some(group) = groups.iter_mut().find(|g| g.key == key) {
                group.parts.push(part);
            } else {
                groups.push(Group {
                    key,
                    parts: vec![part],
                });
            }
        };
        // The fixed tile prefix is independent of the portal set and
        // steady entities. Only rebuild its groups when the buckets change.
        let same_tiles = layout.topology != 0 && self.visible == visible;
        for &idx in if same_tiles { &[][..] } else { visible } {
            let b = &buckets[idx];
            let mut start = self.starts[idx].unwrap();
            for chunk in &b.static_lit {
                index_count += chunk.indices.len();
                push(
                    (chunk.tex, chunk.bl, chunk.sl, chunk.translucent),
                    Part::Static(chunk, start),
                );
                start += chunk.verts.len() as u32;
            }
            for banner in &b.banners {
                let posts = if banner.is_wall { 1 } else { 2 };
                cloth_count += BOX_VERTEX_COUNT;
                index_count += (posts + 1) * BOX_INDEX_COUNT;
                push(
                    (banner.tex, banner.bl, banner.sl, false),
                    Part::Banner(banner, start),
                );
                start += (posts * BOX_VERTEX_COUNT) as u32;
            }
        }
        let portal_quads = portal_count * (1 + END_PORTAL_PARALLAX_LAYER_COUNT);
        let additional = portal_quads * 6 + steady.map_or(0, |p| p.indices.len());
        let (mut indices, mut draws) = if same_tiles {
            cloth_count = layout.cloth_vertices as usize;
            index_count = self.tile_indices;
            // Do not touch the previous submission while it is in flight.
            let mut indices = std::mem::take(Arc::make_mut(&mut self.pack.indices));
            let mut draws = std::mem::take(Arc::make_mut(&mut self.pack.draws));
            indices.truncate(index_count);
            draws.truncate(self.tile_draws);
            indices.reserve(additional);
            (indices, draws)
        } else {
            self.poses.clear();
            (Vec::with_capacity(index_count + additional), Vec::with_capacity(groups.len() + 2))
        };
        let emit_quads = |indices: &mut Vec<u32>, base: u32, count: usize| {
            for q in 0..count {
                let i = base + (q * 4) as u32;
                indices.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
            }
        };
        for group in groups {
            let (texture, block_light, sky_light, translucent) = group.key;
            let first_index = indices.len() as u32;
            for part in group.parts {
                match part {
                    Part::Static(chunk, base) => {
                        indices.extend(chunk.indices.iter().map(|&i| i + base));
                    }
                    Part::Banner(spec, base) => {
                        // Same triangle order as ModelBoxPart::append_mesh.
                        let cloth = (static_count + self.poses.len() * BOX_VERTEX_COUNT) as u32;
                        emit_quads(&mut indices, cloth, 6);
                        emit_quads(&mut indices, base, if spec.is_wall { 6 } else { 12 });
                        self.poses.push(BannerPose::from_block(
                            spec.block_origin,
                            spec.is_wall,
                            spec.meta,
                        ));
                    }
                }
            }
            draws.push(RetainedLitDraw {
                texture,
                block_light,
                sky_light,
                translucent,
                additive: false,
                fullbright: false,
                unshaded: false,
                first_index,
                index_count: indices.len() as u32 - first_index,
                vertex_offset: 0,
            });
        }
        debug_assert_eq!(indices.len(), index_count);
        self.tile_indices = index_count;
        self.tile_draws = draws.len();
        let points = &mut self.portal_points;
        points.clear();
        if portal_count > 0 {
            let shared = self.portal_key.1;
            let mut ids = valkyria_world::FastHashMap::default();
            let mut corners = Vec::with_capacity(portal_count);
            for pos in portals {
                let p = [pos.x as f32, pos.y as f32, pos.z as f32];
                corners.push(EndPortalProjection::corners(p).map(|p| {
                    let mut add = || {
                        let index = points.len() as u32;
                        points.push(p);
                        index
                    };
                    if shared {
                        *ids.entry(p.map(f32::to_bits)).or_insert_with(add)
                    } else {
                        add()
                    }
                }));
            }
            let sky_start = static_count + cloth_count;
            for (texture, quads, start, additive) in [
                (
                    ExtraEntityTexture::EndPortalSky,
                    portal_count,
                    sky_start,
                    false,
                ),
                (
                    ExtraEntityTexture::EndPortal,
                    portal_count * END_PORTAL_PARALLAX_LAYER_COUNT,
                    sky_start + points.len(),
                    true,
                ),
            ] {
                let first_index = indices.len() as u32;
                if shared {
                    // Depth, blending and primitive order stay identical. Only
                    // the index-to-vertex mapping changes.
                    let layers = if additive {
                        END_PORTAL_PARALLAX_LAYER_COUNT
                    } else {
                        1
                    };
                    for quad in &corners {
                        for i in 0..layers {
                            let [a, b, c, d] = quad.map(|id| id + (i * points.len()) as u32);
                            indices.extend_from_slice(&[a, b, c, a, c, d]);
                        }
                    }
                } else {
                    emit_quads(&mut indices, 0, quads);
                }
                draws.push(RetainedLitDraw {
                    texture: EntityBatchTexture::Extra(texture),
                    block_light: 15,
                    sky_light: 15,
                    translucent: additive,
                    additive,
                    fullbright: true,
                    unshaded: !additive,
                    first_index,
                    index_count: (quads * 6) as u32,
                    vertex_offset: start as i32,
                });
            }
        }
        // Preserve the original submission order: tile geometry, portals,
        // then steady entities. The stationary vertices live together.
        if let Some(p) = steady {
            let first = indices.len() as u32;
            indices.extend_from_slice(&p.indices);
            draws.extend(p.draws.iter().map(|d| RetainedLitDraw {
                vertex_offset: d.vertex_offset + self.tile_vertices as i32,
                first_index: d.first_index + first,
                ..*d
            }));
        }
        self.visible.clear();
        self.visible.extend_from_slice(visible);
        self.portal_count = portal_count;
        self.pack.version = 0;
        self.pack.indices = Arc::new(indices);
        self.pack.draws = Arc::new(draws);
        layout.topology = next_version();
        layout.cloth_vertices = cloth_count as u32;
        layout.cloth_step = i64::MIN;
        if let Some((_, step)) = self.alternate.as_mut() {
            *step = i64::MIN;
        }
    }

    pub(super) fn snapshot(
        &mut self,
        sway_step: i64,
        camera: [f32; 3],
        portal_step: i64,
    ) -> RetainedLitEntityPack {
        let stamp = (self.portal_count != 0)
            .then(|| (portal_step, camera.map(|v| (v * 100.0).round() as i32)));
        let layout = self.pack.layout.as_mut().expect("tile geometry layout");
        if self.pack.version != 0
            && (self.poses.is_empty() || layout.cloth_step == sway_step)
            && self.portal_stamp == stamp
        {
            return self.pack.clone();
        }
        let mut resident_step = layout.cloth_step;
        if Arc::get_mut(&mut self.pack.verts).is_none() {
            if let Some((mut older, older_step)) = self.alternate.take()
                && Arc::get_mut(&mut older).is_some()
            {
                std::mem::swap(&mut older, &mut self.pack.verts);
                self.alternate = Some((older, resident_step));
                resident_step = older_step;
            } else {
                self.alternate = Some((self.pack.verts.clone(), resident_step));
            }
        }
        let vertices = Arc::make_mut(&mut self.pack.verts);
        let needed = layout.static_vertices as usize
            + layout.cloth_vertices as usize
            + self.portal_points.len() * (1 + END_PORTAL_PARALLAX_LAYER_COUNT);
        if vertices.len() != needed {
            vertices.resize(
                needed,
                EntityVertex {
                    pos: [0.; 3],
                    uv: [0.; 2],
                    normal: [0.; 3],
                    color: [0.; 4],
                },
            );
        }
        let (_, changing) = vertices.split_at_mut(layout.static_vertices as usize);
        let (cloth, portal) = changing.split_at_mut(layout.cloth_vertices as usize);
        if !self.poses.is_empty() && (self.pack.version == 0 || resident_step != sway_step) {
            let ticks = sway_step as f32 * (1.0 / 3.0);
            for (pose, dst) in self.poses.iter().zip(cloth.as_chunks_mut::<BOX_VERTEX_COUNT>().0) {
                pose.write_cloth(ticks, dst);
            }
        }
        layout.cloth_step = sway_step;
        if self.portal_count > 0 {
            let projection = EndPortalProjection::new(camera, portal_step as f64 * (1.0 / 60.0));
            let (sky, stars) = portal.split_at_mut(self.portal_points.len());
            if self.portal_key.1 {
                if self.pack.version != 0 && resident_step != i64::MIN {
                    projection.update_uvs(&self.portal_points, sky, stars);
                } else {
                    projection.write_layers(&self.portal_points, sky, stars);
                }
            } else {
                let destinations = sky
                    .as_chunks_mut::<END_PORTAL_VERTEX_COUNT>().0.iter_mut()
                    .zip(stars.as_chunks_mut::<END_PORTAL_PARALLAX_VERTEX_COUNT>().0);
                for (points, (sky, stars)) in self.portal_points.as_chunks::<4>().0.iter().zip(destinations) {
                    projection.write_layers(points, sky, stars);
                }
            }
        }
        self.portal_stamp = stamp;
        self.pack.version = next_version();
        self.pack.clone()
    }
}

#[test]
fn retained_portal_updates_match_rebuild_with_previous_frames_held() {
    let buckets = [0, 1].map(|i| CachedTeChunkBucket {
        bmin: [0.; 3], bmax: [0.; 3], has_static: true,
        static_boxes: vec![], custom_skulls: vec![], static_lit: vec![],
        banners: vec![CachedBannerSpec {
            block_origin: [10. + i as f32, 63., 18.], is_wall: false, meta: i * 7,
            rgb: [1.; 3], bl: i, sl: 15, tex: EntityBatchTexture::Extra(ExtraEntityTexture::DynamicBanner),
        }],
        banner_sway_step: 0, banner_cached_lit: vec![], dynamic_pos: vec![],
    });
    let mut held = std::collections::VecDeque::new();
    let mut saved = None;
    for i in 0..28 {
        let camera = [i as f32 * 0.19, 65.7, -2.];
        let visible = if (i / 6) % 2 == 0 { &[0, 1][..] } else { &[0][..] };
        let count = [2, 4, 0, 3][(i / 3) % 4];
        let sample = |entry: &mut Option<RetainedTiles>| {
            RetainedTiles::for_view(
                entry, &buckets, visible, None, count, count as u64 + 1, count > 1,
                (0..count).map(|p| BlockPos::new(p as i32, 65, 12)),
            ).snapshot((i / 2) as i64, camera, i as i64)
        };
        let actual = sample(&mut saved);
        let fresh = sample(&mut None);
        assert!(actual.verts == fresh.verts);
        assert!(actual.indices == fresh.indices);
        assert!(actual.draws == fresh.draws);
        held.push_back(actual);
        while held.len() > if i < 13 { 1 } else { 3 } {
            held.pop_front();
        }
    }
}
