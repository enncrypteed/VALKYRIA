//! Client-side preview projection. Shares the live entity integrator, item
//! animator and resource-pack mesh builder. Never registers an entity in the world.
use valkyria_assets::BlockAtlas;
use valkyria_core::Face;
use valkyria_entities::{EntityKind, TrackedEntity};
use valkyria_models::{
    box_mesh::EntityVertex,
    held_item_3d::CachedExtrudedSpriteMesh,
    item_entities::{DroppedItemState, build_dropped_item_entity_mesh_cached},
};
use valkyria_ui::{
    overlay_state::{
        ModConfig, ModId, OverlayRuntime, OverlayTelemetry, config::ItemPhysicsOptions,
    },
    overlay_ui::{BlockSkin, PreviewFace, WorldFrame, preview_request},
};
use valkyria_world::face_texture_and_tint;
use std::sync::{Arc, Weak};

use super::item_physics::{ItemPhysics, land_on_solid};

const ITEM: i16 = 276;

#[derive(Default)]
pub(crate) struct WorldPreview {
    atlas: Weak<BlockAtlas>,
    mesh: Option<CachedExtrudedSpriteMesh>,
    cached_item: i16,
    actor: Option<DropActor>,
    vertices: Vec<EntityVertex>,
    indices: Vec<u32>,
}
impl std::fmt::Debug for WorldPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorldPreview")
            .field("mesh_ready", &self.mesh.is_some())
            .finish_non_exhaustive()
    }
}

struct DropActor {
    physics: ItemPhysics,
    item: TrackedEntity,
    settings: ItemPhysicsOptions,
    custom: bool,
    impact: Option<u32>,
}
impl DropActor {
    fn new(settings: ItemPhysicsOptions, custom: bool) -> Self {
        let mut item = TrackedEntity::new(-1, EntityKind::Item, 0, 0, 0, 0., 0., 0.);
        item.y = 0.55;
        item.prev_y = item.y;
        item.vy = 0.09;
        item.on_ground = false;
        let mut physics = ItemPhysics::default();
        let mut config = ModConfig::default_for(ModId::ItemPhysics);
        config.enabled = custom;
        config.items = settings;
        physics.configure(&config);
        physics.advance(&item, 0, false);
        Self {
            physics,
            item,
            settings,
            custom,
            impact: None,
        }
    }

    fn sample(&mut self, ticks: f32) -> ([f32; 3], DroppedItemState, &'static str) {
        // Sample both endpoints of the current tick. Once at rest no more
        // physical steps are needed, but vanilla hover keeps its continuous age.
        let step = (ticks.floor() as u32).saturating_add(1).min(32);
        while self.item.age_ticks < step {
            self.item.tick();
            if self.item.vy <= 0. && self.item.y <= 0.02 {
                land_on_solid(&mut self.item, 0.);
            }
            if self.item.on_ground {
                self.impact.get_or_insert(self.item.age_ticks);
            }
            self.physics
                .advance(&self.item, self.item.age_ticks as u64, false);
        }
        let partial = ticks.fract();
        let pos = self.item.interpolated_pos(partial).map(|p| p as f32);
        let motion = self.physics.pose(&self.item, partial, -0.23);
        let phase = match self.impact {
            None => "In flight",
            Some(_) if !self.custom => "Floating",
            Some(start)
                if (self.settings.bounce || self.settings.settle)
                    && self.item.age_ticks - start < self.settings.landing_ticks() as u32 =>
            {
                "Landing"
            }
            Some(_) => "At rest",
        };
        (
            pos,
            DroppedItemState {
                item_id: ITEM,
                stack_size: 1,
                age: ticks.floor(),
                partial_ticks: partial,
                hover_start: 0.,
                motion,
                ..Default::default()
            },
            phase,
        )
    }
}
fn block_skin(atlas: &BlockAtlas, material: usize) -> Option<BlockSkin> {
    let id = match material {
        1 => 1,
        2 => 17,
        _ => 2,
    };
    let tile = |name: &str| atlas.get_opt(name).map(|t| [t.u0, t.v0, t.u1, t.v1]);
    let face = |dir| tile(face_texture_and_tint(id << 4, dir).0);
    let grass = id == 2;
    let tint = if grass {
        crate::item_icons::active_grass_tint_rgb()
    } else {
        [1.; 3]
    };
    Some(BlockSkin {
        sides: [face(Face::South)?, face(Face::East)?, face(Face::Up)?],
        grass_layer: if grass {
            tile("grass_side_overlay")
        } else {
            None
        },
        tint,
    })
}

/// The in-world mesh is depth-tested. In the UI, one merged span across
/// several disconnected parts of the guard can paint over the grip.
/// Keep the original cap geometry and split the perimeter into actual
/// exposed edges, once per atlas. A one-texel wall samples its own center.
fn preview_mesh(atlas: &BlockAtlas, name: &str, uv: [f32; 4]) -> CachedExtrudedSpriteMesh {
    let source = CachedExtrudedSpriteMesh::build_from_rgba(
        &atlas.rgba,
        atlas.width as usize,
        atlas.height as usize,
        uv,
        None,
    );
    let Some((ox, oy, width, height)) = atlas.tile_rect_px(name) else {
        return source;
    };
    if source.verts.len() < 8 || width == 0 || height == 0 {
        return source;
    }
    let opaque = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
            return false;
        }
        let idx =
            ((oy as usize + y as usize) * atlas.width as usize + ox as usize + x as usize) * 4;
        atlas.rgba.get(idx + 3).is_some_and(|a| *a != 0)
    };
    let mut mesh = CachedExtrudedSpriteMesh::default();
    mesh.verts.extend_from_slice(&source.verts[..8]);
    mesh.indices.extend_from_slice(&source.indices[..12]);
    for q in source.verts[8..].chunks_exact(4) {
        let [nx, ny, _] = q[0].normal;
        let horizontal = ny.abs() > 0.5;
        let axis = if horizontal { 0 } else { 1 };
        let count = ((q[2].pos[axis] - q[0].pos[axis]).abs()
            * if horizontal { width } else { height } as f32)
            .round() as usize;
        if count == 0 {
            continue;
        }
        for k in 0..count {
            let start = k as f32 / count as f32;
            let end = (k + 1) as f32 / count as f32;
            let mid = (start + end) * 0.5;
            let sample = |i: usize| q[0].uv[i] + (q[2].uv[i] - q[0].uv[i]) * mid;
            let x = (sample(0) * atlas.width as f32).floor() as i32 - ox as i32;
            let y = (sample(1) * atlas.height as f32).floor() as i32 - oy as i32;
            if !opaque(x, y) || opaque(x + nx.round() as i32, y - ny.round() as i32) {
                continue;
            }
            // Bound the expansion for very high resolution, noisy resource packs.
            if mesh.verts.len() >= 4096 * 4 {
                return source;
            }
            let base = mesh.verts.len() as u32;
            let texel = [
                (ox as f32 + x as f32 + 0.5) / atlas.width as f32,
                (oy as f32 + y as f32 + 0.5) / atlas.height as f32,
            ];
            for (j, &v) in q.iter().enumerate() {
                let at_start = if horizontal { j < 2 } else { j == 0 || j == 3 };
                let mut next = v;
                next.pos[axis] = q[0].pos[axis]
                    + (q[2].pos[axis] - q[0].pos[axis]) * if at_start { start } else { end };
                next.uv = texel;
                mesh.verts.push(next);
            }
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    mesh.layer0_vert_count = mesh.verts.len();
    mesh
}

impl WorldPreview {
    pub(crate) fn prepare(
        &mut self,
        rt: &mut OverlayRuntime,
        tel: &mut OverlayTelemetry,
        blocks: &BlockAtlas,
        items: &Arc<BlockAtlas>,
    ) {
        let Some(request) = preview_request(rt, tel.elapsed_secs) else {
            tel.world = None;
            self.actor = None;
            return;
        };
        let frame = tel.world.get_or_insert_with(WorldFrame::default);
        frame.block = if request.id == ModId::BlockHighlight {
            block_skin(blocks, request.material)
        } else {
            None
        };
        frame.item.clear();
        frame.phase = "";
        if request.id != ModId::ItemPhysics {
            self.actor = None;
            return;
        }
        let cfg = rt.store.profile().get(request.id);
        let ticks = request.time * 20.;
        if self.actor.as_ref().is_none_or(|a| {
            a.custom != request.custom
                || a.settings != cfg.items
                || a.item.age_ticks > (ticks.floor() as u32).saturating_add(1)
        }) {
            self.actor = Some(DropActor::new(cfg.items, request.custom));
        }
        let (pos, mut dropped, phase) = self.actor.as_mut().unwrap().sample(ticks);
        frame.phase = phase;
        frame.elevation = pos[1];
        // Rebuild only when a pack reload replaces the atlas, including if
        // the replacement has the very same dimensions and tile placement.
        let item_id = [ITEM, 278, 368][request.material.min(2)];
        let (_, name, tint) = crate::item_icons::resolve_icon_spec(item_id, 0);
        dropped.item_id=item_id;
        let Some(tile) = items.get_opt(name) else {
            return;
        };
        let uv = [tile.u0, tile.v0, tile.u1, tile.v1];
        if self.cached_item!=item_id || !self.atlas.ptr_eq(&Arc::downgrade(items)) || self.mesh.is_none() {
            self.cached_item=item_id;
            self.atlas = Arc::downgrade(items);
            self.mesh = Some(preview_mesh(items, name, uv));
        }
        dropped.item_uv = uv;
        dropped.tint = tint;
        self.vertices.clear();
        self.indices.clear();
        build_dropped_item_entity_mesh_cached(
            pos,
            &dropped,
            self.mesh.as_ref(),
            &mut self.vertices,
            &mut self.indices,
        );
        // A visible cap is the nearest plane on every ray through this
        // extrusion. Draw it last, letting transparent texels reveal the sides.
        // Sorting a cap and walls together by centroid caused popping when
        // the angle crossed the midpoint of the blade.
        let mut cap = None;
        for (index, q) in self.vertices.chunks_exact(4).enumerate() {
            let [nx, ny, nz] = q[0].normal;
            let facing = WorldFrame::view_depth(q[0].normal);
            if facing <= 0.00001 {
                continue;
            }
            let is_cap = index < 2;
            let light = if is_cap {
                (0.84 + 0.16 * ny.max(0.) + 0.10 * nz.abs()).min(1.)
            } else {
                0.59 + 0.14 * ny.max(0.) + 0.08 * nx.abs() + 0.07 * nz.abs()
            };
            let face = PreviewFace {
                points: std::array::from_fn(|i| q[i].pos),
                uv: std::array::from_fn(|i| q[i].uv),
                tint: [tint[0] * light, tint[1] * light, tint[2] * light, tint[3]],
                depth: q.iter().map(|v| WorldFrame::view_depth(v.pos)).sum::<f32>() * 0.25,
            };
            if is_cap {
                cap = Some(face);
            } else {
                frame.item.push(face);
            }
        }
        frame
            .item
            .sort_unstable_by(|a, b| a.depth.total_cmp(&b.depth));
        frame.item.extend(cap);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valkyria_assets::AtlasTile;
    use valkyria_models::item_entities::{DROPPED_ITEM_Y_LIFT, dropped_item_bob_offset};
    use valkyria_ui::{
        overlay_ui::{OverlayUiState, build_overlay_full_batches},
        screens::ScreenTexture,
        vanilla_hud::ScaledResolution,
    };

    fn test_atlas(sprite: usize) -> Arc<BlockAtlas> {
        // Synthetic reference material only. Tiles deliberately have disjoint UVs.
        let mut a = BlockAtlas {
            rules: Default::default(),
            width: 128,
            height: 128,
            tile_size: 16,
            grid_cols: 8,
            rgba: vec![0; 128 * 128 * 4],
            tiles: Default::default(),
        };
        for (i, key) in [
            "grass_top",
            "grass_side",
            "grass_side_overlay",
            "stone",
            "log_oak_top",
            "log_oak",
            "diamond_sword",
        ]
        .into_iter()
        .enumerate()
        {
            let col = if i == 6 { sprite } else { i };
            a.tiles.insert(
                key.into(),
                AtlasTile {
                    u0: col as f32 / 8.,
                    v0: 0.,
                    u1: (col + 1) as f32 / 8.,
                    v1: 0.125,
                    tile_index: col as u32 + 1,
                },
            );
            for row in 0..16 {
                for x in 0..16 {
                    if i == 6 && (x < 2 || x > 13 || row < 2 || row > 13) {
                        continue;
                    }
                    let at = ((row * 128 + col * 16 + x) * 4) as usize;
                    a.rgba[at..at + 4].copy_from_slice(&[80, 180, 210, 255]);
                }
            }
        }
        Arc::new(a)
    }

    #[test]
    fn transparent_gaps_do_not_connect_unrelated_parts_of_the_guard() {
        let mut atlas = (*test_atlas(6)).clone();
        let tile = atlas.get("diamond_sword");
        let (ox, oy, w, h) = atlas.tile_rect_px("diamond_sword").unwrap();
        let mut expected = 0;
        // A stepped silhouette with holes and separated edges on the same row.
        let opaque = |x: i32, y: i32| {
            (2..14).contains(&x)
                && (2..14).contains(&y)
                && ((7..=8).contains(&x) || y == 10 || x == 3 && y > 5 || x == 12 && y > 6)
        };
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let idx = ((oy + y as u32) * atlas.width + ox + x as u32) as usize * 4;
                atlas.rgba[idx + 3] = if opaque(x, y) { 255 } else { 0 };
                if opaque(x, y) {
                    for (dx, dy) in [(0, 1), (0, -1), (-1, 0), (1, 0)] {
                        expected += usize::from(!opaque(x + dx, y + dy));
                    }
                }
            }
        }
        let mesh = preview_mesh(
            &atlas,
            "diamond_sword",
            [tile.u0, tile.v0, tile.u1, tile.v1],
        );
        assert_eq!(mesh.verts.len(), 8 + expected * 4);
        assert_eq!(mesh.indices.len(), 12 + expected * 6);
        for q in mesh.verts[8..].chunks_exact(4) {
            let x = (q[0].uv[0] * atlas.width as f32).floor() as i32 - ox as i32;
            let y = (q[0].uv[1] * atlas.height as f32).floor() as i32 - oy as i32;
            assert!(opaque(x, y));
            assert!(!opaque(
                x + q[0].normal[0] as i32,
                y - q[0].normal[1] as i32
            ));
            assert!(q.iter().all(|v| v.uv == q[0].uv));
        }
    }

    #[test]
    fn broad_face_is_never_overpainted_by_the_edge_during_flight_or_rest() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::ItemPhysics);
        let mut renderer = WorldPreview::default();
        let mut tel = OverlayTelemetry::default();
        let atlas = test_atlas(6);
        for (enabled, speed) in [(true, 0), (true, 100), (true, 200), (false, 100)] {
            let cfg = rt.store.profile_mut().get_mut(ModId::ItemPhysics);
            cfg.enabled = enabled;
            cfg.items.spin_speed = speed;
            for step in 0..420 {
                tel.elapsed_secs = step as f64 / 60.;
                renderer.prepare(&mut rt, &mut tel, &atlas, &atlas);
                let frame = tel.world.as_ref().unwrap();
                let mut saw_cap = false;
                for face in &frame.item {
                    assert!(
                        !saw_cap,
                        "side wall after cap at step {step}, speed {speed}"
                    );
                    saw_cap = face.uv.iter().any(|uv| *uv != face.uv[0]);
                    for p in face.points {
                        let y = 0.724 + (0.6 * p[2] - 0.8 * p[1]) * 0.648;
                        assert!((0.0..1.0).contains(&y), "clipped at {step} {y}");
                    }
                }
                if enabled && step > 75 {
                    assert!(saw_cap);
                    let top = frame.item.last().unwrap();
                    assert!(top.points.iter().all(|p| p[1] > 0.03));
                }
            }
        }
    }
    #[test]
    fn actual_entity_tick_and_animation_track_are_deterministic() {
        let options = ItemPhysicsOptions::default();
        let mut live = DropActor::new(options, true);
        let mut vanilla = DropActor::new(options, false);
        let mut reference = live.item.clone();
        let first = reference.y;
        reference.tick();
        let (p, _, _) = live.sample(0.5);
        assert!((p[1] - ((first + reference.y) / 2.) as f32).abs() < 0.00001);
        let mut saw_bounce = false;
        for i in 1..=90 {
            let time = i as f32 * 0.25;
            let (pos, item, phase) = live.sample(time);
            let (other, base, _) = vanilla.sample(time);
            assert_eq!(pos, other);
            assert!(pos[1] >= 0.);
            let mut seek = DropActor::new(options, true);
            let (seek_pos, seek_item, seek_phase) = seek.sample(time);
            assert_eq!(pos, seek_pos);
            assert_eq!(phase, seek_phase);
            assert_eq!(item.motion, seek_item.motion);
            assert!(base.motion.is_none());
            saw_bounce |= item.motion.unwrap().bounce > 0.;
        }
        assert!(saw_bounce);
        let (pos, drop, phase) = live.sample(100.);
        assert_eq!(pos[1], 0.);
        assert_eq!(phase, "At rest");
        assert_eq!(drop.motion.unwrap().spin, 0.);
        assert_eq!(drop.motion.unwrap().bounce, 0.);
        let (_, v, phase) = vanilla.sample(100.);
        assert_eq!(phase, "Floating");
        assert!(
            dropped_item_bob_offset(v.age, v.partial_ticks, v.hover_start) + DROPPED_ITEM_Y_LIFT
                > 0.2
        );
    }

    #[test]
    fn packed_mesh_reloads_and_lies_flat_on_the_contact_plane() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::ItemPhysics);
        rt.store.profile_mut().get_mut(ModId::ItemPhysics).enabled = true;
        let mut renderer = WorldPreview::default();
        let mut tel = OverlayTelemetry::default();
        let blocks = test_atlas(6);
        for col in [6, 7] {
            let items = test_atlas(col);
            for t in [0., 0.35, 1.5, 2.] {
                tel.elapsed_secs = t;
                renderer.prepare(&mut rt, &mut tel, &blocks, &items);
                let frame = tel.world.as_ref().unwrap();
                assert!(!frame.item.is_empty());
                for face in &frame.item {
                    for uv in face.uv {
                        assert!(
                            (col as f32 / 8. - 0.00001..=(col + 1) as f32 / 8. + 0.00001)
                                .contains(&uv[0])
                        );
                    }
                }
                if t >= 1.5 {
                    let min = frame
                        .item
                        .iter()
                        .flat_map(|f| f.points)
                        .map(|p| p[1])
                        .fold(f32::INFINITY, f32::min);
                    assert!(min >= 0. && min < 0.01, "height {min}");
                    assert_eq!(frame.phase, "At rest");
                }
            }
        }
        rt.active_mod_settings = None;
        renderer.prepare(&mut rt, &mut tel, &blocks, &blocks);
        assert!(tel.world.is_none());
        assert!(renderer.actor.is_none());
    }

    #[test]
    fn both_live_panels_route_textures_without_profile_changes() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        let mut renderer = WorldPreview::default();
        let mut ui = OverlayUiState::default();
        let atlas = test_atlas(6);
        for (material, index) in [(0, 0), (1, 3), (2, 4)] {
            let skin = block_skin(&atlas, material).unwrap();
            assert_eq!(skin.sides[2][0], index as f32 / 8.);
            assert_eq!(skin.grass_layer.is_some(), material == 0);
        }
        for id in [ModId::ItemPhysics, ModId::BlockHighlight] {
            rt.active_mod_settings = Some(id);
            for enabled in [false, true] {
                rt.store.profile_mut().get_mut(id).enabled = enabled;
                let original = rt.store.clone();
                let mut tel = OverlayTelemetry::default();
                for n in 0..=50 {
                    tel.elapsed_secs = n as f64 / 30.;
                    renderer.prepare(&mut rt, &mut tel, &atlas, &atlas);
                    let frame = build_overlay_full_batches(
                        &mut rt,
                        &mut ui,
                        &tel,
                        ScaledResolution::new(1440, 840, 0, false),
                        -1.,
                        -1.,
                        None,
                    );
                    // Only the sample block uses terrain textures. The item lands on a studio stand.
                    assert_eq!(
                        frame.batches.iter().any(|(t,d)| *t==ScreenTexture::BlockAtlas && !d.vertices.is_empty()),
                        id == ModId::BlockHighlight
                    );
                    assert_eq!(
                        frame
                            .batches
                            .iter()
                            .any(|(t, d)| *t == ScreenTexture::ItemAtlas && !d.vertices.is_empty()),
                        id == ModId::ItemPhysics
                    );
                    for (t, d) in &frame.batches {
                        if *t == ScreenTexture::ItemAtlas {
                            for v in &d.vertices {
                                assert!(
                                    v.pos[1] > 211. && v.pos[1] < 511.,
                                    "item escaped the stage at {n} {:?}",
                                    v.pos
                                );
                            }
                        }
                    }
                }
                assert_eq!(rt.store, original);
            }
        }
    }
}
