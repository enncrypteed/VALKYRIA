//! Entity rendering, riding, motion and sound.
use super::*;

#[test]
fn metadata_and_mount_packets_do_not_invalidate_unrelated_entities() {
    let (mut game, tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    for id in 101..=104 {
        game.entities.spawn_mob(id, 90, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        game.extended_entities.register_entity(id, EntityKind::Mob(90));
    }
    let untouched = game.entities.get(104).unwrap().meta_gen;
    let attach = |vehicle_id| ServerPacket::EntityAttach { entity_id: 101, vehicle_id, leash: false };
    tx.send(attach(102)).unwrap();
    tx.send(ServerPacket::EntityMetadata {
        entity_id: 101,
        entries: vec![EntityMetadataEntry { index: 0, value: EntityMetadataValue::Byte(0x20) }],
    }).unwrap();
    game.pump_packets(&mut world);
    assert!(game.entities.get(101).unwrap().invisible);
    assert!(game.entities.get(101).unwrap().is_riding);
    assert!(game.entities.get(102).unwrap().is_ridden);
    tx.send(attach(103)).unwrap();
    game.pump_packets(&mut world);
    assert!(!game.entities.get(102).unwrap().is_ridden);
    assert!(game.entities.get(103).unwrap().is_ridden);
    tx.send(ServerPacket::DestroyEntities(vec![103])).unwrap();
    game.pump_packets(&mut world);
    assert!(!game.entities.get(101).unwrap().is_riding);
    tx.send(attach(102)).unwrap();
    tx.send(ServerPacket::DestroyEntities(vec![101])).unwrap();
    game.pump_packets(&mut world);
    assert!(!game.entities.get(102).unwrap().is_ridden);
    assert_eq!(untouched, game.entities.get(104).unwrap().meta_gen);
}

fn draw_dynamic_frame(game: &GameSession, world: &ClientWorld, pt: f32) -> valkyria_render::FrameExtras {
    draw_entity_frame(game, world, pt, false)
}

fn draw_entity_frame(
    game: &GameSession,
    world: &ClientWorld,
    pt: f32,
    retained: bool,
) -> valkyria_render::FrameExtras {
    draw_frame_in_frustum(game, world, pt, retained, None)
}

fn draw_frame_in_frustum(
    game: &GameSession,
    world: &ClientWorld,
    pt: f32,
    retained: bool,
    frustum: Option<&EntityCullFrustum>,
) -> valkyria_render::FrameExtras {
    draw_at_origin(game, world, pt, retained, frustum, [0.; 3], true)
}

fn draw_at_origin(
    game: &GameSession,
    world: &ClientWorld,
    pt: f32,
    retained: bool,
    frustum: Option<&EntityCullFrustum>,
    origin: [f32; 3],
    use_gpu: bool,
) -> valkyria_render::FrameExtras {
    let mut frame = valkyria_render::FrameExtras::default();
    let mut gpu = GpuEntityBoxOut {
        opaque: &mut frame.gpu_entity_boxes,
        glint_armor: &mut frame.gpu_entity_glint_boxes,
        translucent: &mut frame.gpu_entity_translucent_boxes,
        skin_keys: &mut frame.gpu_entity_skin_keys,
        dropped_block_uvs: &mut frame.gpu_dropped_block_uvs,
        dropped_blocks: &mut frame.gpu_dropped_blocks,
        dropped_block_glint: &mut frame.gpu_dropped_block_glint,
        extruded_mesh_snapshot: &mut frame.gpu_extruded_mesh_snapshot,
        extruded_draws: &mut frame.gpu_extruded_draws,
        extruded_instances: &mut frame.gpu_extruded_instances,
        retained_lit_entities: retained.then_some(&mut frame.retained_lit_entities),
        retained_entity_boxes: retained.then_some(&mut frame.retained_entity_boxes),
    };
    game.build_lit_entity_batches_into(
        world, pt, false, 0., 0., [1., 0., 0.], [0., 1., 0.], frustum,
        use_gpu.then_some(&mut gpu), &mut frame.lit_entity_batches, None, origin,
    );
    frame
}

#[test]
fn fuzz_moving_mob_equipment_keeps_local_geometry_at_large_coordinates() {
    let world = ClientWorld::new();
    let mut random = crate::tests::fuzz_seed::generator(0x189e_4717);
    let mobs = [50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65,
        66, 67, 68, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 120];
    for case in 0..128 {
        let kind = mobs[case % mobs.len()];
        let yaw = random() as i8;
        let pitch = (random() % 101) as i8 - 50;
        let age = random() % 5000;
        let dx = (random() % 25) as f64 / 32. - 0.375;
        let dz = (random() % 17) as f64 / 32. - 0.25;
        let variant = case / mobs.len();
        let scene = |offset: i32| {
            let (mut game, _tx, _rx, _connection) = make_test_session();
            game.physics.set_position(offset as f64, 64., -offset as f64);
            game.physics.prev_pos_x = offset as f64;
            game.physics.prev_pos_y = 64.;
            game.physics.prev_pos_z = -offset as f64;
            let e = game.entities.spawn_mob(
                100, kind, offset * 32 + 11, 2048, 151 - offset * 32,
                yaw, pitch, yaw.wrapping_add(24), 0, 0, 0,
            );
            e.prev_x -= dx;
            e.prev_z -= dz;
            e.prev_y -= 0.0625;
            e.age_ticks = age;
            e.limb_swing = age as f32 * 0.3;
            e.limb_swing_amount = 0.65;
            e.prev_limb_swing_amount = 0.3;
            e.hurt_time = if variant == 1 { 4 } else { 0 };
            e.is_baby = variant == 2 && matches!(kind, 54 | 57 | 90..=93 | 95 | 96 | 98 | 100 | 101 | 120);
            if variant == 3 { e.custom_name = Some("Dinnerbone".into()); }
            let ext = &mut game.extended_entities;
            ext.register_entity(100, EntityKind::Mob(kind));
            match kind {
                51 | 54 | 57 => {
                    let item = if kind == 51 { 261 } else { 276 };
                    ext.set_equipment(100, 0, Some(ItemStack::new(item, 1, 0)));
                    ext.set_equipment(100, 3, Some(ItemStack::new(311, 1, 0)));
                    if kind == 54 {
                        ext.apply_metadata(100, &[MetadataEntry::new(13, MetadataValue::Byte(1))]);
                    }
                }
                58 => ext.apply_metadata(100, &[MetadataEntry::new(
                    16, MetadataValue::Short([37, 40, 81, 3][variant]),
                )]),
                66 => { ext.set_equipment(100, 0, Some(ItemStack::new(373, 1, 8197))); }
                120 => { ext.set_equipment(100, 4, Some(ItemStack::new([86, 397][variant % 2], 1, 0))); }
                _ => {}
            }
            game
        };
        let offset = [65_536, -1_048_576, 8_388_608, -29_999_872][variant];
        let near = scene(0);
        let far = scene(offset);
        for use_gpu in [false, true] {
            for pt in [0., (random() % 1024) as f32 / 1024., 1.] {
                let draw = |g, x: f32| draw_at_origin(g, &world, pt, false, None, [x, 64., -x], use_gpu);
                let a = draw(&near, 0.);
                let b = draw(&far, offset as f32);
                let label = format!("case {case} mob {kind} offset {offset} pt {pt} gpu {use_gpu}");
                assert!(!a.gpu_entity_boxes.is_empty() || !a.lit_entity_batches.is_empty(), "{label}");
                assert!(a.gpu_entity_boxes == b.gpu_entity_boxes, "boxes {label}");
                assert!(a.gpu_entity_glint_boxes == b.gpu_entity_glint_boxes, "glint {label}");
                assert!(a.gpu_entity_translucent_boxes == b.gpu_entity_translucent_boxes, "translucent {label}");
                assert!(a.gpu_extruded_instances == b.gpu_extruded_instances, "items {label}");
                assert_eq!(a.lit_entity_batches.len(), b.lit_entity_batches.len(), "{label}");
                for (u, v) in a.lit_entity_batches.iter().zip(&b.lit_entity_batches) {
                    assert_eq!(u.texture, v.texture, "{label}");
                    assert!(u.indices == v.indices, "indices {label}");
                    assert_eq!(u.verts.len(), v.verts.len(), "{label}");
                    for (left, right) in u.verts.iter().zip(&v.verts) {
                        assert!(left.pos.iter().zip(right.pos).all(|(x, y)| (x - y).abs() < 1e-5),
                            "{label} {:?}: {:?} vs {:?}", u.texture, left.pos, right.pos);
                    }
                }
            }
        }
    }
}

#[test]
fn villager_custom_head_tracks_equipment_and_age_after_cached_frames() {
    let (mut game, _tx, _rx, _connection) = make_test_session();
    let world = ClientWorld::new();
    game.physics.set_position(0., 64., 0.);
    game.entities.spawn_mob(100, 120, 0, 64 * 32, 96, 0, 0, 0, 0, 0, 0);
    game.extended_entities.register_entity(100, EntityKind::Mob(120));
    let equip = |item_id| Some(ItemStack { item_id, count: 1, damage: 0, nbt: None });
    let cpu = |g: &GameSession| {
        g.build_lit_entity_batches(&world, 1., false, 0., 0., [1., 0., 0.], [0., 1., 0.])
    };
    let atlas = EntityBatchTexture::Extra(ExtraEntityTexture::BlockAtlas);
    let bare = draw_dynamic_frame(&game, &world, 1.).gpu_entity_boxes.len();
    assert_eq!(bare, 9);
    for baby in [false, true] {
        game.entities.get_mut(100).unwrap().is_baby = baby;
        game.extended_entities.set_equipment(100, 4, equip(86));
        for _ in 0..2 {
            let frame = draw_dynamic_frame(&game, &world, 1.);
            for batches in [frame.lit_entity_batches, cpu(&game)] {
                let pumpkin = batches.iter().find(|b| b.texture == atlas).unwrap();
                assert_eq!(pumpkin.verts.len(), 24);
                let top = pumpkin.verts.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max);
                let scale = if baby { 0.46875 } else { 0.9375 };
                let expected = 64.0 + scale * (1.5078125 + 0.25 + 0.625 * (0.1875 + 0.5));
                assert!((top - expected).abs() < 0.0001, "pumpkin top {top} expected {expected}");
            }
        }
        game.extended_entities.set_equipment(100, 4, equip(397));
        let frame = draw_dynamic_frame(&game, &world, 1.);
        assert_eq!(frame.gpu_entity_boxes.len(), bare + 1);
        assert!(cpu(&game).iter().any(|b| b.texture == EntityBatchTexture::Extra(ExtraEntityTexture::SkullSkeleton)));
        game.extended_entities.set_equipment(100, 4, None);
        let frame = draw_dynamic_frame(&game, &world, 1.);
        assert_eq!(frame.gpu_entity_boxes.len(), bare);
        assert!(frame.lit_entity_batches.iter().all(|b| b.texture != atlas));
    }
}

#[test]
fn enderman_metadata_switches_carried_model_in_both_render_paths() {
    let (mut game, _tx, _rx, _connection) = make_test_session();
    let world = ClientWorld::new();
    game.physics.set_position(0., 64., 0.);
    game.entities.spawn_mob(100, 58, 0, 64 * 32, 96, 0, 0, 0, 0, 0, 0);
    game.extended_entities.register_entity(100, EntityKind::Mob(58));
    for (state, expected) in [(3, 24), (37, 16), (38 | (8 << 12), 16), (39, 16), (40, 16), (81, 24), (0, 0)] {
        game.extended_entities.apply_metadata(
            100, &[MetadataEntry::new(16, MetadataValue::Short(state as i16))],
        );
        let cpu = game.build_lit_entity_batches(&world, 1., false, 0., 0., [1., 0., 0.], [0., 1., 0.]);
        for batches in [cpu, draw_dynamic_frame(&game, &world, 1.).lit_entity_batches] {
            let count: usize = batches.iter()
                .filter(|b| b.texture == EntityBatchTexture::Extra(ExtraEntityTexture::BlockAtlas))
                .map(|b| b.verts.len()).sum();
            assert_eq!(count, expected, "carried state {state}");
        }
    }
}

#[test]
fn portal_rebuild_reuses_exclusive_buffers_preserves_snapshots_and_refreshes_signs() {
    let (mut game, _tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    game.physics.set_position(0., 64., 0.);
    let pos = ChunkPos::new(0, 0);
    world.chunks.insert(pos, valkyria_world::ChunkColumn::new(pos));
    let sign = BlockPos::new(2, 64, 4);
    world.apply_block_change(sign.x, sign.y, sign.z, 63 << 4);
    let text = |line: &str| TileEntityData::Sign {
        lines: [line.to_owned(), String::new(), String::new(), String::new()],
    };
    game.tile_entities.insert(sign, text("Lobby"));
    game.end_portals.insert(BlockPos::new(1, 64, 4));
    let render = |game: &GameSession| {
        draw_entity_frame(game, &world, 1., true).retained_lit_entities.unwrap()
    };
    game.elapsed_secs = 1.;
    let first = render(&game);
    assert!(first.draws.len() >= 3);
    let snapshot = first.verts.as_ref().clone();
    let prefix = first.verts.len() - 64;
    game.elapsed_secs = 2.;
    let second = render(&game);
    assert_eq!(snapshot, *first.verts);
    assert_ne!(first.verts, second.verts);
    assert_eq!(&first.verts[..prefix], &second.verts[..prefix]);
    let storage = second.verts.as_ptr();
    drop(second);

    game.elapsed_secs = 3.;
    let third = render(&game);
    assert_eq!(third.verts.as_ptr(), storage);
    assert_eq!(&first.verts[..prefix], &third.verts[..prefix]);
    game.caches.te_spatial.borrow_mut().clear();
    let rebuilt = render(&game);
    assert_eq!(rebuilt.verts, third.verts);
    assert_eq!(rebuilt.indices, third.indices);

    game.tile_entities.insert(sign, text("Other"));
    let edited = render(&game);
    assert_ne!(&edited.verts[..prefix], &first.verts[..prefix]);
    game.caches.te_spatial.borrow_mut().clear();
    assert_eq!(render(&game).verts, edited.verts);
}

#[test]
fn retained_lit_validates_placement_light_and_unrelated_edits() {
    let (mut game, _tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    game.physics.set_position(10., 64., 0.);
    let pos = BlockPos::new(15, 64, 4);
    world.set_block(pos.x, pos.y, pos.z, 63 << 4);
    game.tile_entities.insert(pos, TileEntityData::Sign {
        lines: ["Arena".into(), String::new(), String::new(), String::new()],
    });
    let render = |w: &ClientWorld| {
        draw_entity_frame(&game, w, 1., true).retained_lit_entities.unwrap()
    };
    let initial = render(&world);
    world.set_block(31, 65, 50, 1 << 4);
    world.set_block(14, 65, 5, 1 << 4);
    assert_eq!(initial.version, render(&world).version);

    world.set_block(pos.x, pos.y, pos.z, (63 << 4) | 4);
    let rotated = render(&world);
    assert_ne!(initial.verts, rotated.verts);
    let column = world.chunks.get_mut(&pos.chunk_pos()).unwrap();
    column.sections[4].as_mut().unwrap().set_block_light(15, 0, 4, 9);
    world.bump_content_version();
    let lit = render(&world);
    assert_eq!(lit.draws[0].block_light, 9);
    assert_ne!(lit.version, rotated.version);
    assert_eq!(lit.verts, rotated.verts);

    // Probe a neighbor-brightness transition at a chunk edge while the TE
    // packet lags behind the world update.
    world.set_block(pos.x, pos.y, pos.z, 44 << 4);
    world.set_block(16, 64, 4, 1 << 4);
    let before = render(&world);
    let adjacent = world.chunks.get_mut(&ChunkPos::new(1, 0)).unwrap();
    adjacent.sections[4].as_mut().unwrap().set_block_light(0, 0, 4, 14);
    world.bump_content_version();
    let after = render(&world);
    assert_ne!(before.version, after.version);
    assert_eq!(after.draws[0].block_light, 14);
}

fn expanded_draw(pack: &valkyria_render::RetainedLitEntityPack, draw: usize) -> Vec<EntityVertex> {
    let d = &pack.draws[draw];
    let span = d.first_index as usize..(d.first_index + d.index_count) as usize;
    pack.indices[span].iter().map(|&i| pack.verts[(i as i32 + d.vertex_offset) as usize]).collect()
}

#[test]
fn retained_banner_animation_keeps_posts_still_and_draws_each_cloth_in_order() {
    let (mut game, _tx, _rx, _connection) = make_test_session();
    game.physics.set_position(0., 64., 0.);
    let mut world = ClientWorld::new();
    let mut bv = Vec::new();
    let mut bi = Vec::new();
    for (i, (id, meta)) in [(176u16, 7u8), (177, 4)].into_iter().enumerate() {
        let pos = BlockPos::new(i as i32 + 1, 64, 5);
        world.set_block(pos.x, pos.y, pos.z, (id << 4) | u16::from(meta));
        game.tile_entities.insert(pos, TileEntityData::Banner {
            base_color: 3, patterns: Vec::new(),
        });
        let mut previous = None::<valkyria_render::RetainedLitEntityPack>;
        for tick in 0..15 {
            game.tick_count = tick;
            let pack = draw_entity_frame(&game, &world, 1., true).retained_lit_entities.unwrap();
            let layout = pack.layout.unwrap();
            if let Some(old) = &previous {
                let n = layout.static_vertices as usize;
                assert_eq!(layout.static_id, old.layout.unwrap().static_id);
                assert!(Arc::ptr_eq(&old.indices, &pack.indices));
                assert_eq!(old.verts[..n], pack.verts[..n]);
            }
            bv.clear();
            bi.clear();
            let ticks = ((tick + 1) * 3) as f32 * (1.0 / 3.0);
            valkyria_models::tile_entities::build_banner_tile_entity_mesh(
                [pos.x as f32, 64., 5.], id == 177, meta, [1.; 3], ticks, &mut bv, &mut bi,
            );
            let reference = bi.iter().map(|&index| bv[index as usize]).collect::<Vec<_>>();
            assert_eq!(expanded_draw(&pack, 0), reference);
            previous = Some(pack);
        }
        game.tile_entities.remove(pos);
    }
}

#[test]
fn retained_portals_share_only_coincident_corners_and_preserve_every_layer() {
    let (mut game, _tx, _rx, _connection) = make_test_session();
    let world = ClientWorld::new();
    for x in [-1, 15, 1_000_000] {
        game.end_portals.clear();
        for pos in [
            BlockPos::new(x, 64, 5), BlockPos::new(x + 1, 64, 5), BlockPos::new(x, 65, 5),
        ] { game.end_portals.insert(pos); }
        game.end_portals_version += 1;
        for (i, y) in [63., 64.75, 65., 68.].into_iter().enumerate() {
            game.physics.set_position(x as f64, y - 1.62, 0.);
            game.elapsed_secs = 699.5 + i as f64 * 0.25;
            game.shaders_active = true;
            let linear = draw_entity_frame(&game, &world, 1., true).retained_lit_entities.unwrap();
            game.shaders_active = false;
            let shared = draw_entity_frame(&game, &world, 1., true).retained_lit_entities.unwrap();
            assert_eq!(linear.verts.len(), 12 * 16);
            assert_eq!(shared.verts.len(), 10 * 16);
            for draw in 0..2 {
                assert_eq!(expanded_draw(&linear, draw), expanded_draw(&shared, draw));
            }
        }
    }
}

#[test]
fn unchanged_entities_keep_their_revisions_during_gameplay_ticks() {
    let (mut game, _tx, _rx, _connection) = make_test_session();
    let world = ClientWorld::new();
    game.entities.spawn_player(10, [5; 16], "P".into(), 16, 2048, 128, 0, 0);
    game.entities.spawn_object(11, 78, 20, 2048, 256, 0, 0, 0, 0, 0);
    let versions = |game: &GameSession| (
        game.entities.pos_version(),
        game.entities.nametag_version(),
        game.entities.get(10).unwrap().meta_gen,
        game.entities.get(11).unwrap().meta_gen,
    );
    let before = versions(&game);
    game.tick_world_entities_and_collisions(&world);
    assert_eq!(before, versions(&game));
    assert_eq!(game.entities.get(10).unwrap().age_ticks, 1);

    // Keep an unrelated player's cache warm when a projectile moves.
    game.entities.spawn_object_with_data(12, 60, 16, 2048, 192, 0, 0, 10, 0, 0, 200);
    let spawned = versions(&game);
    game.tick_world_entities_and_collisions(&world);
    let after = versions(&game);
    assert_ne!(after.0, spawned.0);
    assert_eq!((after.2, after.3), (before.2, before.3));
    assert!(game.entities.get(12).unwrap().z > 6.0);
}

// The retained draw path separates static bodies, arms and glint. Compare
// all transforms and material fields independently of the storage order.
fn rendered_models(frame: &valkyria_render::FrameExtras) -> Vec<[u32; 17]> {
    let mut output = Vec::new();
    let mut push = |b: &valkyria_models::GpuEntityBoxInstance, pass| {
        let mut key = [0; 17];
        key[..4].copy_from_slice(&b.row0.map(f32::to_bits));
        key[4..8].copy_from_slice(&b.row1.map(f32::to_bits));
        key[8..12].copy_from_slice(&b.row2.map(f32::to_bits));
        key[12..].copy_from_slice(&[b.uv_pos_size, b.meta_packed, b.color_rgba8, b.overlay_rgba8, pass]);
        output.push(key);
    };
    for b in &frame.gpu_entity_boxes { push(b, 0); }
    for b in &frame.gpu_entity_glint_boxes { push(b, 1); }
    for b in &frame.gpu_entity_translucent_boxes { push(b, 2); }
    if let Some(pack) = &frame.retained_entity_boxes {
        let plain = pack.boxes.len() - pack.glint_count as usize;
        for (i, b) in pack.boxes.iter().enumerate() { push(b, u32::from(i >= plain)); }
    }
    output.sort_unstable();
    output
}

#[test]
fn retained_crowd_matches_fresh_models_across_ticks_motion_and_equipment() {
    let (mut game, _tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    game.physics.set_position(0., 64., 0.);
    for n in 0..10 {
        game.entities.spawn_player(
            100 + n, [n as u8; 16], format!("P{n}"), 32 * n, 2048, 160, 0, 0,
        );
        game.entities.spawn_object(300 + n, 78, 32 * n, 2048, 256, 0, 0, 0, 0, 0);
    }
    for (n, kind) in [90, 51, 54, 91, 52, 92, 99].into_iter().enumerate() {
        game.entities.spawn_mob(200 + n as i32, kind, n as i32 * 32, 2048, 320, 0, 0, 0, 0, 0, 0);
    }

    let mut previous = None;
    for tick in 0..48 {
        game.tick_count = tick;
        match tick {
            5 => { game.entities.apply_head_look(103, 37); }
            7 => { game.entities.apply_look(104, 31, -15, true); }
            10 => { game.entities.apply_rel_move(106, -17, 0, 9, true); }
            11 => { game.entities.apply_velocity(106, 250, 40, 100); }
            13 => { game.entities.get_mut(102).unwrap().trigger_swing(); }
            16 => { game.entities.get_mut(101).unwrap().trigger_hurt(); }
            20 => { game.extended_entities.set_equipment(103, 3, Some(ItemStack::new(311, 1, 0))); }
            22 => { game.extended_entities.apply_attach(103, 200, false); }
            25 => { game.extended_entities.apply_attach(103, -1, false); }
            27 => { game.entities.destroy_entities(&[101, 109, 204]); }
            29 => { game.entities.spawn_player(101, [33; 16], "Fresh".into(), 128, 2048, 384, 0, 0); }
            32 => { game.entities.apply_teleport(102, 160, 2048, 512, 16, 4, true); }
            35 => { world.set_block(3, 64, 5, 1 << 4); }
            38 => { game.entities.get_mut(300).unwrap().invisible = true; }
            _ => {}
        }
        game.tick_world_entities_and_collisions(&world);
        let first = rendered_models(&draw_entity_frame(&game, &world, 0.25, true));
        let steady = rendered_models(&draw_entity_frame(&game, &world, 0.75, true));
        game.caches.invalidate_world_meshes();
        let cold = rendered_models(&draw_entity_frame(&game, &world, 0.25, true));
        assert!(first == cold, "post-tick model mismatch at {tick}");
        game.caches.invalidate_world_meshes();
        let cold = rendered_models(&draw_entity_frame(&game, &world, 0.75, true));
        assert!(steady == cold, "retained model mismatch at {tick}");
        assert!(!steady.is_empty());
        if let Some(last) = &previous { assert_ne!(&steady, last, "breathing stopped at {tick}"); }
        previous = Some(steady);
        draw_entity_frame(&game, &world, 0.75, true);
    }
}

#[test]
fn turning_between_ticks_promotes_only_currently_visible_models() {
    let (mut game, _tx, _rx, _connection) = make_test_session();
    let world = ClientWorld::new();
    game.spawned = true;
    game.physics.set_position(0., 64., 0.);
    for n in 0..12 {
        let z = if n < 6 { 12 } else { -12 };
        game.entities.spawn_player(
            10 + n,
            [n as u8; 16],
            format!("P{n}"),
            (n % 6 - 3) * 32,
            2048,
            z * 32,
            0,
            0,
        );
    }
    let mut previous = None;
    for yaw in [0., 180., 0., 180.] {
        game.tick_world_entities_and_collisions(&world);
        let frustum = EntityCullFrustum::from_mc_camera([0., 65.62, 0.], yaw, 0., 70., 16. / 9.);
        let first = draw_frame_in_frustum(&game, &world, 0.25, true, Some(&frustum));
        let next = draw_frame_in_frustum(&game, &world, 0.25, true, Some(&frustum));
        let visible = rendered_models(&first);
        assert!(next.retained_entity_boxes.is_some());
        assert!(!visible.is_empty());
        let facing = if yaw == 0.0 { 1.0 } else { -1.0 };
        assert!(first.gpu_entity_boxes.iter().all(|b| b.row2[3] * facing > 0.0));
        assert!(
            visible == rendered_models(&next),
            "hidden actor at yaw {yaw}"
        );
        if let Some(old) = &previous {
            assert_ne!(&visible, old);
        }
        previous = Some(visible);
    }
}

#[test]
fn equipment_updates_immediately_and_head_look_is_correct_at_tick() {
    let (mut game, tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    game.spawned = true;
    game.physics.set_position(0., 64., 0.);
    for n in 0..12 {
        game.entities.spawn_player(
            100 + n,
            [n as u8; 16],
            format!("P{n}"),
            32 * n,
            2048,
            160,
            0,
            0,
        );
    }
    let sample =
        |g: &GameSession, w: &ClientWorld| rendered_models(&draw_entity_frame(g, w, 1., true));
    sample(&game, &world);
    let bare = sample(&game, &world);
    tx.send(ServerPacket::EntityEquipment {
        entity_id: 103,
        slot: 3,
        item: Some(ItemStack::new(311, 1, 0)),
    })
    .unwrap();
    game.pump_packets(&mut world);
    let armored = sample(&game, &world);
    assert!(armored.len() > bare.len());
    assert_eq!(armored, sample(&game, &world));
    tx.send(ServerPacket::EntityHeadLook {
        entity_id: 103,
        head_yaw: 64,
    })
    .unwrap();
    game.pump_packets(&mut world);
    assert_eq!(game.entities.get(103).unwrap().head_yaw, 90.);
    game.tick_world_entities_and_collisions(&world);
    let settled = sample(&game, &world);
    assert_ne!(settled, armored);
    let next = sample(&game, &world);
    assert_eq!(settled, next);
    game.caches.invalidate_world_meshes();
    let fresh = sample(&game, &world);
    assert!(next == fresh);
    tx.send(ServerPacket::EntityEquipment {
        entity_id: 103,
        slot: 3,
        item: None,
    })
    .unwrap();
    game.pump_packets(&mut world);
    let removed = sample(&game, &world);
    assert_eq!(removed.len(), bare.len());
}

#[test]
fn dimension_switch_invalidates_label_air_and_lighting_at_the_same_world_address() {
    let (mut game, tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    let reset = |game: &mut GameSession, world: &mut ClientWorld, dimension| {
        tx.send(ServerPacket::Respawn {
            dimension,
            difficulty: 2,
            gamemode: 0,
            level_type: "default".into(),
        })
        .unwrap();
        game.pump_packets(world);
        game.spawned = true;
        game.physics.set_position(0.5, 64., 0.5);
        for n in 0..40 {
            game.entities.spawn_player(
                401 + n,
                [n as u8; 16],
                format!("Guest{n}"),
                16,
                2048,
                272,
                0,
                0,
            );
        }
    };
    let sample = |game: &GameSession, world: &ClientWorld| {
        let res = ScaledResolution::new(854, 480, 2, false);
        game.build_gpu_nametag_frame(world, res, [0.5, 65.62, 0.5], None, 1.)
            .unwrap()
            .anchors[0][3]
    };
    let light = |game: &GameSession, world: &ClientWorld| {
        let mut cache = game.caches.entity_light_blocks.borrow_mut();
        let mut sampler =
            crate::session::render_entities::EntityLightSampler::new(world, &mut cache);
        sampler.sample([0.5, 64., 5.5], 0.4, false)
    };
    let fill = |w: &mut ClientWorld, block, illumination| {
        for y in 64..=67 {
            w.set_block(0, y, 4, block);
        }
        let col = w.chunks.get_mut(&ChunkPos::new(0, 0)).unwrap();
        col.sections[4]
            .as_mut()
            .unwrap()
            .set_block_light(0, 0, 5, illumination);
        w.bump_content_version();
    };
    reset(&mut game, &mut world, -1);
    fill(&mut world, u16::MAX, 11);
    let key = world.content_version;
    let visible = sample(&game, &world);
    assert_eq!(visible, 1.);
    assert_eq!(light(&game, &world), (11, 0));
    // Both dimensions lack skylight. Recreate the same revision, pointer,
    // chunk count, entity ids and camera coordinates intentionally.
    reset(&mut game, &mut world, 1);
    fill(&mut world, 1 << 4, 3);
    world.content_version = key;
    assert!(sample(&game, &world) < visible);
    assert_eq!(light(&game, &world), (3, 0));
    fill(&mut world, u16::MAX, 11);
    assert_eq!(sample(&game, &world), visible);
}

#[test]
fn dynamic_slots_match_id_order_after_swap_remove_and_respawn() {
    let (mut game, _tx, _rx, _connection) = make_test_session();
    let world = ClientWorld::new();
    game.physics.set_position(0., 64., 0.);
    for n in 0..10 {
        game.entities.spawn_object(100 + n, 2, 32 * n, 2048, 96, 0, 0, 0, 0, 0);
        game.entities.spawn_mob(200 + n, 90, 32 * n, 2048, 160, 0, 0, 0, 0, 0, 0);
    }
    for (_, ent) in game.entities.iter_mut() {
        ent.prev_x -= 0.5;
    }
    let check = |game: &GameSession| {
        // First frame visits every entity. The next two replay the snapshot.
        let reference = draw_dynamic_frame(game, &world, 0.25);
        assert!(!reference.gpu_entity_boxes.is_empty());
        assert_eq!(reference.gpu_dropped_blocks.len(), game.entities.item_count());
        for _ in 0..2 {
            let frame = draw_dynamic_frame(game, &world, 0.25);
            assert_eq!(frame.gpu_entity_boxes, reference.gpu_entity_boxes);
            assert_eq!(frame.gpu_dropped_blocks, reference.gpu_dropped_blocks);
        }
        let dense = game.entities.dense_slice();
        let drops = game.caches.dropped_items.borrow();
        let actors = game.caches.steady_entities.borrow();
        let ids = |slots: &[u32]| slots.iter().map(|&s| dense[s as usize].id).collect::<Vec<_>>();
        let by_kind = |items| game.entities.iter()
            .filter(|(_, ent)| matches!(ent.kind, EntityKind::Item) == items)
            .map(|(&id, _)| id).collect::<Vec<_>>();
        assert_eq!(ids(&drops.dynamic_item_slots), by_kind(true));
        assert_eq!(ids(&actors.dynamic_slots), by_kind(false));
    };
    check(&game);
    // Swap the final mob into a dropped item's slot and vice versa.
    game.entities.destroy_entities(&[101, 202]);
    check(&game);
    game.entities.spawn_object(101, 2, -96, 2048, 96, 0, 0, 0, 0, 0).prev_x = -4.;
    game.entities.spawn_mob(202, 90, -64, 2048, 160, 0, 0, 0, 0, 0, 0).prev_x = -3.;
    check(&game);
}

#[test]
fn moving_entities_skip_cache_writes_and_match_static_geometry_at_the_same_position() {
    fn draw(game: &GameSession, world: &ClientWorld, pt: f32) -> Vec<valkyria_models::GpuEntityBoxInstance> {
        draw_dynamic_frame(game, world, pt).gpu_entity_boxes
    }

    let (mut game, _tx, _rx, _connection) = make_test_session();
    let world = ClientWorld::new();
    game.physics.set_position(0., 64., 0.);
    game.entities.spawn_player(501, [1; 16], "Player".into(), 64, 2048, 96, 0, 0);
    game.entities.spawn_mob(502, 90, 64, 2048, 128, 0, 0, 0, 0, 0, 0);
    game.entities.spawn_object(503, 78, 64, 2048, 160, 0, 0, 0, 0, 0);
    for (_, ent) in game.entities.iter_mut() {
        ent.prev_x = 0.;
    }
    let moving = draw(&game, &world, 0.5);
    assert!(!moving.is_empty());
    assert_ne!(moving, draw(&game, &world, 0.75));
    assert!(game.caches.player_gpu.borrow().is_empty());
    assert!(game.caches.mob_gpu.borrow().is_empty());
    assert!(game.caches.armor_stand_gpu.borrow().is_empty());
    for (_, ent) in game.entities.iter_mut() {
        ent.prev_x = 1.;
        ent.x = 1.;
    }
    assert_eq!(moving, draw(&game, &world, 0.5));
    assert_eq!(game.caches.player_gpu.borrow().len(), 1);
    assert_eq!(game.caches.mob_gpu.borrow().len(), 1);
    assert_eq!(game.caches.armor_stand_gpu.borrow().len(), 1);
}

#[test]
fn vehicle_mounted_offsets_match_vanilla_189_minecart_boat_spider_pig() {
    // Minecart (`Object(10)`): 0.0 - 0.35 = -0.35
    let mc = GameSession::vehicle_mounted_offset(&EntityKind::Object(10), 0.7, 0.0);
    assert!((mc[1] - (-0.35)).abs() < 1e-6);

    // Boat (`Object(1)`): y = -0.3 - 0.35 = -0.65, xz = (cos(yaw)*0.4, sin(yaw)*0.4)
    let boat0 = GameSession::vehicle_mounted_offset(&EntityKind::Object(1), 0.6, 0.0);
    assert!((boat0[0] - 0.4).abs() < 1e-6);
    assert!((boat0[1] - (-0.65)).abs() < 1e-6);
    assert!(boat0[2].abs() < 1e-6);

    let boat90 = GameSession::vehicle_mounted_offset(&EntityKind::Object(1), 0.6, 90.0);
    assert!(boat90[0].abs() < 1e-5);
    assert!((boat90[1] - (-0.65)).abs() < 1e-6);
    assert!((boat90[2] - 0.4).abs() < 1e-5);

    // Spider (`Mob(52)`): height * 0.5 - 0.35
    let spider = GameSession::vehicle_mounted_offset(&EntityKind::Mob(52), 0.9, 0.0);
    assert!((spider[1] - (0.9 * 0.5 - 0.35)).abs() < 1e-6);

    // Pig (`Mob(90)`): height * 0.75 - 0.35
    let pig = GameSession::vehicle_mounted_offset(&EntityKind::Mob(90), 0.9, 0.0);
    assert!((pig[1] - (0.9 * 0.75 - 0.35)).abs() < 1e-6);
}

#[test]
fn easter_egg_names_strip_formatting_codes_and_minecart_rail_wobble_matches_189() {
    // 1. Formatting codes stripped before Easter-egg checks (`Dinnerbone`, `Grumm`, `Toast`, `jeb_`)
    assert!(is_name_tag_upside_down(&strip_name_formatting("§a§lDinnerbone")));
    assert!(is_name_tag_upside_down(&strip_name_formatting("§cGrumm§r")));
    assert_eq!(strip_name_formatting("§6§oToast").as_ref(), "Toast");
    assert!(is_name_tag_rainbow_sheep(&strip_name_formatting("§b§ljeb_")));

    // 2. WorldRailAdapter decodes powered rail bit `0x08` + ascending slopes (`meta 2..=5`)
    let mut world = ClientWorld::new();
    // Powered ascending east rail (`id=27`, `meta = 0x08 | 2 = 10`) at (1, 64, 0)
    world.apply_block_change(1, 64, 0, (27u16 << 4) | 10);
    let rail_world = WorldRailAdapter(&world);
    assert_eq!(rail_world.rail_shape_at(1, 64, 0), Some(RailShape::AscendingEast));

    let cart = MinecartClientState::new(1.5, 64.6, 0.5);
    let pose = cart.compute_render_pose(1.0, &rail_world);
    assert!(pose.snapped_to_rail);
    let expected_pitch = ((-(std::f64::consts::FRAC_1_SQRT_2)).atan() * 73.0) as f32;
    assert!((pose.pitch - expected_pitch).abs() < 1e-3);
    assert!((pose.yaw.abs() - 180.0).abs() < 1e-3);

    // 3. `apply_minecart_hit_wobble` matches `T * Ry(180 - yaw) * Rz(-pitch) * Rx(rock_deg)`
    let mc_pos = [1.5_f32, 64.5625, 0.5];
    let yaw_deg = 180.0_f32;
    let pitch_deg = -45.0_f32;
    let rock_deg = 18.0_f32;
    let origin = glam::Vec3::new(mc_pos[0], mc_pos[1] + 0.375, mc_pos[2]);
    let orient = glam::Mat3::from_rotation_y((180.0 - yaw_deg).to_radians())
        * glam::Mat3::from_rotation_z((-pitch_deg).to_radians());
    let local_pt = glam::Vec3::new(0.0, 0.5, 0.25);
    let local_n = glam::Vec3::new(0.0, 1.0, 0.0);
    let mut v = [EntityVertex {
        pos: (origin + orient * local_pt).to_array(),
        normal: (orient * local_n).to_array(),
        uv: [0.0, 0.0],
        color: [1.0; 4],
    }];
    apply_minecart_hit_wobble(&mut v, mc_pos, yaw_deg, pitch_deg, rock_deg);
    let rx = glam::Mat3::from_rotation_x(rock_deg.to_radians());
    let expected_pos = origin + orient * (rx * local_pt);
    let expected_n = orient * (rx * local_n);
    assert!(
        (glam::Vec3::from(v[0].pos) - expected_pos).length() < 1e-5,
        "wobbled display-block pos mismatch"
    );
    assert!(
        (glam::Vec3::from(v[0].normal) - expected_n).length() < 1e-5,
        "wobbled display-block normal mismatch"
    );
}

#[test]
fn wave6c2_firework_sound_selection_far_large_and_twinkle() {
    // Near (< 16 blocks, dist_sq < 256.0)
    assert_eq!(
        select_firework_sound_events(false, false, 255.9),
        ("fireworks.blast", None)
    );
    assert_eq!(
        select_firework_sound_events(true, false, 100.0),
        ("fireworks.largeBlast", None)
    );
    assert_eq!(
        select_firework_sound_events(true, true, 0.0),
        ("fireworks.largeBlast", Some("fireworks.twinkle"))
    );

    // Far (>= 16 blocks, dist_sq >= 256.0)
    assert_eq!(
        select_firework_sound_events(false, false, 256.0),
        ("fireworks.blast_far", None)
    );
    assert_eq!(
        select_firework_sound_events(true, false, 400.0),
        ("fireworks.largeBlast_far", None)
    );
    assert_eq!(
        select_firework_sound_events(false, true, 900.0),
        ("fireworks.blast_far", Some("fireworks.twinkle_far"))
    );
    assert_eq!(
        select_firework_sound_events(true, true, 256.0),
        ("fireworks.largeBlast_far", Some("fireworks.twinkle_far"))
    );
}

#[test]
fn wave6c2_minecart_and_guardian_loop_formulas_match_vanilla_189() {
    // MovingSoundMinecart (`MovingSoundMinecart.java:26-33`): mute below 0.01, clamp 0..0.5 * 0.7 (max 0.35)
    assert_eq!(minecart_base_loop_volume(0.0), 0.0);
    assert_eq!(minecart_base_loop_volume(0.0099), 0.0);
    assert!((minecart_base_loop_volume(0.25) - 0.175).abs() < 1e-6);
    assert!((minecart_base_loop_volume(0.5) - 0.35).abs() < 1e-6);
    assert!((minecart_base_loop_volume(1.5) - 0.35).abs() < 1e-6);

    // GuardianSound (`GuardianSound.java:23-25`, `EntityGuardian.java:348-350`): 80 ticks normal / 60 elder
    let (v0, p0) = guardian_beam_loop_vol_pitch(0, false);
    assert!((v0 - 0.0).abs() < 1e-6);
    assert!((p0 - 0.7).abs() < 1e-6);
    let (vh, ph) = guardian_beam_loop_vol_pitch(40, false);
    assert!((vh - 0.25).abs() < 1e-6);
    assert!((ph - 0.95).abs() < 1e-6);
    let (vf, pf) = guardian_beam_loop_vol_pitch(80, false);
    assert!((vf - 1.0).abs() < 1e-6);
    assert!((pf - 1.2).abs() < 1e-6);
    // Elder guardian reaches full charge at 60 ticks
    let (ve, pe) = guardian_beam_loop_vol_pitch(60, true);
    assert!((ve - 1.0).abs() < 1e-6);
    assert!((pe - 1.2).abs() < 1e-6);
}

#[test]
fn pass8_render_player_spectator_sleep_dinnerbone_hitboxes_and_s28_parity() {
    let (mut sess, s2c_tx, _c2s_rx, _connected) = make_test_session();
    let mut world = ClientWorld::new();
    world.apply_block_change(4, 4, 4, (26 << 4) | 8); // Bed head facing SOUTH (meta & 3 == 0)
    sess.spawned = true;
    sess.self_entity_id = 1;
    sess.physics.set_position(2.0, 5.0, 2.0);
    sess.ui_toggles.show_entity_hitboxes = true;

    // 1. Remote player sleeping via S0A UseBed + waking via EntityAnimation(2)
    let _ = s2c_tx.send(ServerPacket::SpawnPlayer {
        entity_id: 20,
        uuid: [0x11; 16],
        x_fixed: 3 * 32,
        y_fixed: 5 * 32,
        z_fixed: 3 * 32,
        yaw: 0,
        pitch: 0,
        current_item: 0,
        metadata: Vec::new(),
    });
    let _ = s2c_tx.send(ServerPacket::UseBed {
        entity_id: 20,
        pos: BlockPos::new(4, 4, 4),
    });
    sess.pump_packets(&mut world);
    let sleep_ent = sess.entities.get(20).expect("remote player spawned");
    assert_eq!(sleep_ent.sleeping_bed_pos, Some([4, 4, 4]));
    assert!((sleep_ent.eye_height() - 0.2).abs() < 1e-5, "Sleeping player eye height must be 0.2");

    let _ = s2c_tx.send(ServerPacket::EntityAnimation {
        entity_id: 20,
        animation: 2, // wake up
    });
    sess.pump_packets(&mut world);
    let awake_ent = sess.entities.get(20).expect("remote player still present");
    assert_eq!(awake_ent.sleeping_bed_pos, None);
    assert!((awake_ent.eye_height() - 1.62).abs() < 1e-5, "Awake player eye height must be 1.62");

    // 2. F3+B Debug hitboxes (`RenderManager.java:328`):
    // - Visible remote player produces 50 vertices (white AABB 24 + red eye ring 24 + blue look 2)
    // - Invisible remote player produces 0 vertices!
    let vis_lines = sess.build_debug_hitbox_lines(0.0, false, 0.0, 0.0);
    assert_eq!(vis_lines.len(), 50, "Visible living player must emit 50 debug hitbox verts");
    sess.entities.get_mut(20).unwrap().invisible = true;
    let invis_lines = sess.build_debug_hitbox_lines(0.0, false, 0.0, 0.0);
    assert!(invis_lines.is_empty(), "Invisible entity must NOT leak F3+B debug hitbox");
    // Local player in F5 emits 50 vertices when visible, 0 when Spectator
    let self_f5 = sess.build_debug_hitbox_lines(0.0, true, 0.0, 0.0);
    assert_eq!(self_f5.len(), 50, "Local player in F5 must emit 50 debug hitbox verts");

    // 3. Spectator local player in F5 renders ONLY head + headwear (`48` verts) at `0.15` alpha (`RenderPlayer.java:57-60`),
    // AND Spectator viewer also sees invisible remote player 20 at `0.15` alpha (`EntityPlayer.isInvisibleToPlayer`)!
    sess.gamemode = 3;
    let spec_batches = sess.build_lit_entity_batches(
        &world,
        0.0,
        true,
        0.0,
        0.0,
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    );
    assert_eq!(
        spec_batches.len(),
        2,
        "Spectator in F5 must emit local head-only batch + translucent invisible remote player batch"
    );
    assert_eq!(spec_batches[0].verts.len(), 48, "Spectator head+headwear must be exactly 2 cuboids (48 verts)");
    assert!((spec_batches[0].verts[0].color[3] - 0.15).abs() < 1e-5, "Spectator head must render at 0.15 alpha");
    assert!(spec_batches[0].translucent);
    assert!(spec_batches[1].translucent, "Spectator viewer must see invisible remote player translucently");

    // 4. `S28` `2002` Splash Potion uses exact `world_events.rs` shaded colors & respects 16-block cull
    sess.gamemode = 0;
    sess.vanilla_particles.clear();
    sess.vanilla_particles.set_viewer_pos(Some([2.0, 5.0, 2.0]));
    let _ = s2c_tx.send(ServerPacket::Effect {
        effect_id: 2002,
        pos: BlockPos::new(100, 5, 100), // > 16 blocks away!
        data: 16389,                     // Instant Health splash
        disable_relative_volume: false,
    });
    sess.pump_packets(&mut world);
    assert_eq!(
        sess.vanilla_particles.len(),
        0,
        "Distant splash potion (> 16 blocks) must cull all spell & glass crack particles"
    );
}

#[test]
fn nametag_badges_track_authenticated_players_and_leave_scores_centered() {
    let (mut game,_tx,_rx,_connected)=make_test_session();
    let world=ClientWorld::new();
    let res=ScaledResolution::new(854,480,2,false);
    game.entities.spawn_player(501,[42;16],"Guest".into(),0,64*32,4*32,0,0);
    game.scoreboard.create_objective("kills","Kills",RenderType::Integer);
    game.scoreboard.set_display_slot(2,"kills");
    game.scoreboard.update_score("Guest","kills",42);
    let sample=|s:&GameSession|s.build_gpu_nametag_frame(&world,res,[0.,65.,0.],None,1.).unwrap();
    let plain=sample(&game);
    let icons=|f:&valkyria_render::GpuNametagFrame|f.cmds.iter()
        .filter(|cmd|cmd.texture==valkyria_ui::ScreenTexture::TabWing).count();
    assert_eq!(icons(&plain),0);
    game.badges.set_test_outfits(&[([42;16],[None;3])]);
    let wing=sample(&game);
    assert_eq!(icons(&wing),1);
    assert_ne!(plain.mesh_version,wing.mesh_version);
    assert_eq!(wing.anchors,plain.anchors);
    assert!(sample(&game).verts.is_empty());
    game.badges.set_test_outfits(&[]);
    let gone=sample(&game);
    assert_eq!(icons(&gone),0);
    assert_eq!(gone.verts.len(),plain.verts.len());
}

#[test]
fn nametag_camera_reuse_respects_visibility_score_and_slot_boundaries() {
    let (mut game, _tx, _rx, _connected) = make_test_session();
    let world = ClientWorld::new();
    let res = ScaledResolution::new(854, 480, 2, false);
    game.scoreboard.create_objective("kills", "Kills", RenderType::Integer);
    game.scoreboard.set_display_slot(2, "kills");
    game.scoreboard.update_score("Guest0", "kills", 42);
    for (i, range) in [10, 32, 64, 72].into_iter().enumerate() {
        game.entities.spawn_player(
            501 + i as i32, [i as u8; 16], format!("Guest{i}"), 0, 64 * 32,
            range * 32 + 8, 0, 0,
        ).sneaking = range == 32;
    }
    // All camera positions are in one LOS cell. Repeated small steps must
    // still invalidate the cache at 0.25, measured from the original position.
    let sample = |z| game.build_gpu_nametag_frame(&world, res, [0., 65.8, z], None, 0.).unwrap();
    let outside = sample(0.01);
    assert_eq!(outside.anchors.len(), 3);
    assert!(outside.anchors[1..].iter().all(|a| a[3] < 0.));
    for i in 2..25 {
        let next = sample(i as f64 * 0.01);
        assert_eq!(next.mesh_version, outside.mesh_version);
        assert_eq!(next.anchors, outside.anchors);
    }
    let inside = sample(0.26);
    assert_ne!(inside.mesh_version, outside.mesh_version);
    // The slot envelope uses feet rather than head height, so the final
    // player crosses its 72m boundary a little later than the other three.
    assert_eq!(inside.anchors.len(), 3);
    assert!(inside.anchors[1][3] > 0. && inside.anchors[2][3] > 0.);
    assert!(game.caches.gpu_nametags.borrow().slots[0].below_name.is_some());
    assert_eq!(sample(0.30).anchors.len(), 4);
    assert_eq!(sample(0.02).anchors, outside.anchors);
    assert!(game.caches.gpu_nametags.borrow().slots[0].below_name.is_none());
}

#[test]
fn nametag_camera_reuse_invalidates_on_occlusion_and_interpolation() {
    let (mut game, _tx, _rx, _connected) = make_test_session();
    let mut world = ClientWorld::new();
    let pos = ChunkPos::new(0, 0);
    world.chunks.insert(pos, valkyria_world::ChunkColumn::new(pos));
    let res = ScaledResolution::new(854, 480, 2, false);
    game.entities.spawn_player(501, [1; 16], "Guest".into(), 16, 2048, 256, 0, 0);
    let sample = |game: &GameSession, world: &ClientWorld, x, t| {
        game.build_gpu_nametag_frame(world, res, [x, 65.8, 0.1], None, t).unwrap().anchors[0]
    };
    let initial = sample(&game, &world, 0.15, 0.);
    assert_eq!(sample(&game, &world, 0.25, 0.), initial);
    assert_eq!(game.caches.gpu_nametags.borrow().anchor_cam_pos[0], 0.15);
    for y in 65..=67 {
        world.apply_block_change(0, y, 4, 1 << 4);
    }
    let blocked = sample(&game, &world, 0.35, 0.);
    assert!(blocked[3] < initial[3]);
    game.entities.get_mut(501).unwrap().prev_x = 0.25;
    assert_ne!(sample(&game, &world, 0.35, 0.)[0], sample(&game, &world, 0.36, 0.5)[0]);
}

#[test]
fn pass43_render_spectator_fire_itemframe_nametag_deadmau5_and_shadows() {
    let (mut sess, _s2c_tx, _c2s_rx, _connected) = make_test_session();
    let mut world = ClientWorld::new();
    for x in -4..=4 {
        for z in -4..=4 {
            world.set_block(x, 63, z, 1 << 4);
        }
    }
    sess.spawned = true;
    sess.gamemode = 3; // Spectator viewer so remote spectator is visible

    // 1. Remote Spectator player with `burning = true` must emit ZERO 3D fire quads (`Render.java:250`)
    sess.entities
        .spawn_player(501, [1u8; 16], "SpecBurner".to_string(), 0, 64 * 32, 3 * 32, 0, 0);
    if let Some(ent) = sess.entities.get_mut(501) {
        ent.is_spectator = true;
        ent.burning = true;
    }
    let lit = sess.build_lit_entity_batches(
        &world,
        0.0,
        false,
        0.0,
        0.0,
        [1.0, 0.0, 0.0],
        [0.0, 65.62, 0.0],
    );
    assert!(
        !lit.iter()
            .any(|b| b.unshaded && matches!(b.texture, EntityBatchTexture::Extra(ExtraEntityTexture::BlockAtlas))),
        "Burning Spectator player must NEVER emit 3D fire overlay quads"
    );

    // 2. Pointed ItemFrame (`Object(71)`) with named item renders floating name tag (`RenderItemFrame.java:144-187`)
    sess.entities
        .spawn_object_with_data(502, 71, 0, 65 * 32, 4 * 32, 0, 0, 2, 0, 0, 0);
    sess.extended_entities
        .register_entity(502, EntityKind::Object(71));
    let mut named_sword = ItemStack {
        item_id: 276,
        count: 1,
        damage: 0,
        nbt: None,
    };
    let mut disp = valkyria_nbt::NbtCompound::new();
    disp.set_string("Name", "Excalibur");
    let mut root_nbt = valkyria_nbt::NbtCompound::new();
    root_nbt.set_compound("display", disp);
    named_sword.nbt = Some(root_nbt);
    sess.extended_entities.apply_metadata(
        502,
        &[MetadataEntry {
            index: 8,
            value: MetadataValue::ItemStack(Some(named_sword)),
        }],
    );
    let res = ScaledResolution::new(854, 480, 2, false);
    let not_pointed = sess.build_gpu_nametag_frame(&world, res, [0.0, 65.62, 0.0], None, 0.0);
    let pointed = sess.build_gpu_nametag_frame(&world, res, [0.0, 65.62, 0.0], Some(502), 0.0);
    assert!(not_pointed.is_none(), "Unpointed ItemFrame must NOT render item name tag");
    assert!(pointed.is_some(), "Crosshair-pointed ItemFrame with named item must render floating name tag");

    // 3. `deadmau5` player nametag lifts higher in world Y than a normal player at identical coordinates
    sess.entities
        .spawn_player(503, [2u8; 16], "deadmau5".to_string(), 0, 64 * 32, 5 * 32, 0, 0);
    let dm = sess
        .build_gpu_nametag_frame(&world, res, [0.0, 65.62, 0.0], None, 0.0)
        .expect("deadmau5 nametag must render");
    sess.entities.destroy_entities(&[503]);
    sess.entities
        .spawn_player(504, [3u8; 16], "normal05".to_string(), 0, 64 * 32, 5 * 32, 0, 0);
    let norm = sess
        .build_gpu_nametag_frame(&world, res, [0.0, 65.62, 0.0], None, 0.0)
        .expect("normal player nametag must render");
    assert!(
        dm.anchors[0][1] > norm.anchors[0][1] + 0.2,
        "deadmau5 nametag anchor y={} must be lifted higher than normal player y={}",
        dm.anchors[0][1],
        norm.anchors[0][1]
    );
}

#[test]
fn multiplayer_local_boat_physics_steers_and_syncs_without_freezing() {
    let (mut sess, s2c_tx, _c2s_rx, _conn) = make_test_session();
    let mut world = ClientWorld::new();
    for cx in -1..=1 {
        for cz in -1..=1 {
            world
                .chunks
                .insert(ChunkPos::new(cx, cz), valkyria_world::ChunkColumn::new(ChunkPos::new(cx, cz)));
        }
    }
    // Fill a water pond at y = 63 (x = -4..=4, z = -4..=8)
    for x in -4..=4 {
        for z in -4..=8 {
            world.apply_block_change(x, 63, z, 9 << 4);
            world.apply_block_change(x, 64, z, 0);
        }
    }
    sess.spawned = true;
    sess.self_entity_id = 10;
    sess.physics.set_position(0.5, 64.0, 0.5);

    // Spawn boat entity 500 at (0.5, 63.8, 0.5) and mount via S1B
    let _ = s2c_tx.send(ServerPacket::SpawnObject {
        entity_id: 500,
        obj_type: 1,
        x_fixed: 16,
        y_fixed: (63.8 * 32.0) as i32,
        z_fixed: 16,
        pitch: 0,
        yaw: 0,
        data: 0,
        vx: 0,
        vy: 0,
        vz: 0,
    });
    let _ = s2c_tx.send(ServerPacket::EntityAttach {
        entity_id: 10,
        vehicle_id: 500,
        leash: false,
    });
    sess.pump_packets(&mut world);
    assert!(sess.local_boat_physics.is_some());
    assert!(sess.entities.get(500).unwrap().is_locally_ridden);

    // Drive forward + steer left for 30 ticks while small S15 updates (< 1 block) arrive
    let start_z = sess.entities.get(500).unwrap().z;
    for _ in 0..30 {
        let _ = s2c_tx.send(ServerPacket::EntityRelMove {
            entity_id: 500,
            dx: 0,
            dy: 0,
            dz: 1,
            on_ground: false,
        });
        sess.pump_packets(&mut world);
        sess.tick_20tps(
            &mut world,
            PlayerInput {
                forward: true,
                left: true,
                ..Default::default()
            },
            0.0,
            0.0,
            None,
            false,
            false,
        );
    }
    let boat_after = sess.entities.get(500).unwrap();
    let moved_sq = (boat_after.x - 0.5).powi(2) + (boat_after.z - start_z).powi(2);
    assert!(
        moved_sq > 0.25,
        "Locally ridden boat must glide via BoatPhysicsState instead of freezing, moved_sq={moved_sq}"
    );
    // prev_x/prev_z must remain distinct from x/z after tick_world_entities_and_collisions for smooth interpolation!
    let step_sq =
        (boat_after.x - boat_after.prev_x).powi(2) + (boat_after.z - boat_after.prev_z).powi(2);
    assert!(
        step_sq > 1e-6,
        "TrackedEntity::tick must preserve boat prev_x/prev_z for smooth render interpolation"
    );

    // S18 EntityTeleport must snap both BoatPhysicsState and TrackedEntity immediately
    let _ = s2c_tx.send(ServerPacket::EntityTeleport {
        entity_id: 500,
        x_fixed: 3 * 32,
        y_fixed: 64 * 32,
        z_fixed: 5 * 32,
        yaw: 64,
        pitch: 0,
        on_ground: false,
    });
    sess.pump_packets(&mut world);
    let boat_tp = sess.entities.get(500).unwrap();
    assert!((boat_tp.x - 3.0).abs() < 1e-6 && (boat_tp.z - 5.0).abs() < 1e-6);
}

#[test]
fn entity_frustum_culling_coalescing_and_respawn_death_pause() {
    let (mut sess, s2c_tx, c2s_rx, _conn) = make_test_session();
    let mut world = ClientWorld::new();
    for cx in -2..=2 {
        for cz in -2..=6 {
            world.chunks.insert(
                ChunkPos::new(cx, cz),
                valkyria_world::ChunkColumn::new(ChunkPos::new(cx, cz)),
            );
        }
    }
    sess.spawned = true;
    sess.self_entity_id = 10;
    sess.physics.set_position(0.5, 64.0, 0.5);
    while c2s_rx.try_recv().is_ok() {}

    // 1. Place 8 identical chests in front (+Z) and 4 chests behind (-Z), plus 1 distant chest (> 64 blocks)
    for i in 0..8i32 {
        let bp = BlockPos::new(i * 2 - 7, 64, 12);
        world.set_block(bp.x, bp.y, bp.z, (54 << 4) | 2);
        sess.tile_entities.sync_chunk_blocks(&world, bp.chunk_pos());
    }
    for i in 0..4i32 {
        let bp = BlockPos::new(i * 2 - 3, 64, -15);
        world.set_block(bp.x, bp.y, bp.z, (54 << 4) | 2);
        sess.tile_entities.sync_chunk_blocks(&world, bp.chunk_pos());
    }
    let far_bp = BlockPos::new(0, 64, 90);
    world.set_block(far_bp.x, far_bp.y, far_bp.z, (54 << 4) | 2);
    sess.tile_entities.sync_chunk_blocks(&world, far_bp.chunk_pos());

    // Looking South (+Z, yaw=0, pitch=0): behind chests and >64m chest must be culled,
    // and the 8 front chests at identical light must coalesce into ONE single GPU draw batch!
    let frustum = EntityCullFrustum::from_mc_camera([0.5, 65.62, 0.5], 0.0, 0.0, 70.0, 16.0 / 9.0);
    let culled = sess.build_lit_entity_batches_culled(
        &world,
        0.0,
        false,
        0.0,
        0.0,
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        Some(&frustum),
    );
    // The same mesh uses the holiday texture on December 24–26.
    let chest_texture = if valkyria_render::is_christmas_season() {
        EntityBatchTexture::Extra(ExtraEntityTexture::ChestChristmas)
    } else {
        EntityBatchTexture::Mob(MobTextureKey::ChestNormal)
    };
    let chest_batches: Vec<_> = culled
        .iter()
        .filter(|b| b.texture == chest_texture)
        .collect();
    assert_eq!(
        chest_batches.len(),
        1,
        "8 identically lit chests must coalesce into 1 single GPU draw call"
    );
    let total_chest_verts: usize = chest_batches.iter().map(|b| b.verts.len()).sum();
    // Each single chest has 72 verts (3 boxes * 24 verts); 8 visible front chests = 576 verts
    // (proving all 4 behind-camera chests + 1 >64m chest were culled!).
    let unculled = sess.build_lit_entity_batches(
        &world,
        0.0,
        false,
        0.0,
        0.0,
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    );
    let unculled_verts: usize = unculled
        .iter()
        .filter(|b| b.texture == chest_texture)
        .map(|b| b.verts.len())
        .sum();
    assert!(
        total_chest_verts > 0 && total_chest_verts < unculled_verts,
        "frustum culling must exclude behind-camera chests: culled={total_chest_verts}, unculled={unculled_verts}"
    );

    // 2. Respawn guard: when dead (`health <= 0`), even if `dead_screen` is cleared after clicking
    // After C16(0), hold physics updates until S07 arrives to avoid sending stale movement.
    let _ = s2c_tx.send(ServerPacket::UpdateHealth {
        health: 0.0,
        food: 20,
        saturation: 5.0,
    });
    sess.pump_packets(&mut world);
    assert!(sess.dead_screen);
    sess.dead_screen = false; // simulates clicking Respawn before S07 arrives
    while c2s_rx.try_recv().is_ok() {}
    sess.tick_20tps(&mut world, PlayerInput::default(), 0.0, 0.0, None, false, false);
    assert!(
        c2s_rx.try_recv().is_err(),
        "client must NOT send C03 while health <= 0 waiting for S07 Respawn"
    );
}

#[test]
fn moving_cubes_match_full_path_at_each_partial_tick() {
    let (mut game, _tx, _rx, _connection) = make_test_session();
    let world = ClientWorld::new();
    game.physics.set_position(0., 64., 0.);
    for n in 0..64 {
        let id = 100 + n;
        let ent = game.entities.spawn_object(id, 2, n * 12, 2048, 96, 0, 0, 0, 0, 0);
        ent.prev_x -= 0.6;
        ent.prev_y += 0.2;
        ent.burning = n % 17 == 0;
        game.extended_entities.apply_metadata_with_kind(
            id,
            &EntityKind::Item,
            &[MetadataEntry {
                index: 10,
                value: MetadataValue::ItemStack(Some(ItemStack::new(
                    [1, 2, 5, 12, 17][n as usize % 5], (n % 10 + 1) as u8, 0,
                ))),
            }],
        );
    }
    // Disable just the shortcut for the reference. Both paths use the same
    // interpolation, frustum, palette order, stack size and lighting.
    let check = |game: &GameSession, t| {
        let fast = draw_dynamic_frame(game, &world, t);
        let saved = game.caches.dropped_items.borrow().dynamic_cubes.clone();
        assert!(saved.iter().flatten().count() > 40);
        game.caches.dropped_items.borrow_mut().dynamic_cubes.fill(None);
        let full = draw_dynamic_frame(game, &world, t);
        game.caches.dropped_items.borrow_mut().dynamic_cubes = saved;
        assert_eq!(fast.gpu_dropped_blocks, full.gpu_dropped_blocks);
        assert_eq!(fast.gpu_dropped_block_uvs, full.gpu_dropped_block_uvs);
        assert_eq!(fast.gpu_dropped_block_glint, full.gpu_dropped_block_glint);
        fast
    };
    let mut previous = check(&game, 0.);
    for t in [0.05, 0.4, 0.8, 1.] {
        let next = check(&game, t);
        assert_ne!(next.gpu_dropped_blocks, previous.gpu_dropped_blocks);
        previous = next;
    }

    // S1C updates without advancing the tick. The second wool stack reuses
    // the palette entry of the first and must pick up count, damage and glint.
    let update = |game: &mut GameSession, id, count, damage, enchanted| {
        let nbt = if enchanted {
            let mut tag = NbtCompound::new();
            tag.insert("ench", NbtTag::List(vec![NbtTag::Compound(NbtCompound::new())]));
            Some(tag)
        } else {
            None
        };
        game.extended_entities.apply_metadata(
            id,
            &[MetadataEntry {
                index: 10,
                value: MetadataValue::ItemStack(Some(ItemStack { item_id: 35, count, damage, nbt })),
            }],
        );
    };
    update(&mut game, 101, 1, 3, false);
    update(&mut game, 102, 0, 3, true);
    let enchanted = check(&game, 0.5);
    assert_eq!(enchanted.gpu_dropped_block_glint.len(), 1);
    let cube = game.caches.dropped_items.borrow().dynamic_cubes[2].unwrap();
    assert_eq!((cube.count, cube.state, cube.glint), (1, (35 << 4) | 3, true));
    update(&mut game, 102, 32, 7, false);
    let edited = check(&game, 0.5);
    assert!(edited.gpu_dropped_block_glint.is_empty());
    let cube = game.caches.dropped_items.borrow().dynamic_cubes[2].unwrap();
    assert_eq!((cube.count, cube.state, cube.glint), (32, (35 << 4) | 7, false));
    game.apply_cached_pack_overlays(Default::default());
    assert!(game.caches.dropped_items.borrow().key.is_none());
    let reloaded = check(&game, 0.5);
    assert_eq!(reloaded.gpu_dropped_blocks, edited.gpu_dropped_blocks);
    assert_eq!(reloaded.gpu_dropped_block_uvs, edited.gpu_dropped_block_uvs);
}

#[test]
fn wardrobe_game_visibility_and_animation() {
    use valkyria_ui::overlay_ui::wardrobe::Item::*;
    let (mut game,_,_,_)=make_test_session();
    let world=ClientWorld::new();
    game.spawned=true;
    game.self_skin_parts=127;
    game.physics.set_position(8.5,65.,8.5);
    let mut uploads=Vec::new();
    let outfit=[Some(Seraph),Some(Koi),None];
    game.extras.worn.sync(outfit,true,0.,false,false,&mut uploads);
    let key=uploads[0].0;
    assert_eq!(uploads[0].1.len(),64*64*4);
    let draw=|g:&GameSession,show|g.build_lit_entity_batches(&world,1.,show,0.,0.,[1.,0.,0.],[0.,1.,0.])
        .into_iter().find(|b|b.texture==EntityBatchTexture::CachedPlayerSkin(key));
    assert!(draw(&game,false).is_none());
    let both=draw(&game,true).unwrap();
    game.extras.worn.sync([None,Some(Koi),None],true,0.,false,false,&mut uploads);
    let rigid=draw(&game,true).unwrap();
    game.self_cape_state.tick([8.1,65.55,9.3],73.,true);
    assert_eq!(rigid.verts.len(),24);
    assert_eq!(rigid.indices.len(),36);
    let mut profile=valkyria_ui::overlay_state::OverlayProfile::default_profile();
    let wavy=profile.get_mut(valkyria_ui::overlay_state::ModId::WavyCapes);
    wavy.enabled=true;
    wavy.effects.strength=80;
    game.extras.sync(&profile,0,0);
    assert!(draw(&game,true).unwrap().verts.len()>24);
    profile.get_mut(valkyria_ui::overlay_state::ModId::WavyCapes).enabled=false;
    game.extras.sync(&profile,1,0);
    let after=draw(&game,true).unwrap();
    // Vertex count alone cannot detect a rigid body swinging around the shoulders.
    assert_eq!(after.verts,rigid.verts);
    game.self_cape_state.tick([8.9,64.9,8.1],-54.,true);
    game.self_limb_swing_amount=1.;
    game.tick_count+=37;
    assert_eq!(draw(&game,true).unwrap().verts,rigid.verts);
    game.extras.worn.sync(outfit,true,0.,false,false,&mut uploads);
    uploads.truncate(1);
    assert!(both.verts.iter().all(|v|v.pos.iter().all(|n|n.is_finite())));
    game.self_skin_parts=126;
    assert!(draw(&game,true).unwrap().verts.len()<both.verts.len());
    game.gamemode=3;
    assert!(draw(&game,true).is_none());
    game.gamemode=0;
    game.self_skin_parts=127;
    game.extras.worn.sync(outfit,true,1.,false,true,&mut uploads);
    assert_ne!(uploads[0].1,uploads[1].1);
    game.extras.worn.sync(outfit,true,1.01,false,false,&mut uploads);
    assert_eq!(uploads[0].1,uploads[2].1);
    game.extras.worn.sync(outfit,true,4.,false,false,&mut uploads);
    assert_eq!(uploads[0].1,uploads[3].1);
    game.extras.worn.sync([None;3],true,2.,false,false,&mut uploads);
    assert!(draw(&game,true).is_none());
}

#[test]
#[ignore="Uses a local game archive and GPU to render the chat and F5 layers"]
fn polish_game_render(){
    use valkyria_render::{HeadlessRenderer,RenderResources,FrameExtras,LightmapParams,FrameInput};
    let root=PathBuf::from(std::env::var_os("VALKYRIA_NIGHT_SHOTS").unwrap());
    let jar = crate::test_assets::client_jar();
    let snapshot=valkyria_assets::reload_snapshot::build_resource_reload_snapshot(jar,&[],None,"en_US",0).unwrap();
    let mut renderer=HeadlessRenderer::new(1152,720,RenderResources::from_reload_snapshot(&snapshot,None));
    let (mut game,_,_,_)=make_test_session();
    let mut world=ClientWorld::new();
    for x in -9..26 {for z in 0..28 {
        for dy in 0..=if z>13 {(z-13)/5+((x+10)/5)%3} else {0} {
            world.set_block(x,64+dy,z,blocks::GRASS);
        }
    }}
    renderer.mesh_and_upload_world(&world,Default::default());
    game.spawned=true;
    game.username="Willow".into();
    game.self_skin_parts=127;
    game.self_has_custom_skin=true;
    game.physics.set_position(8.5,65.,8.5);
    game.camera_fx.third_person_mode=1;
    game.extras.chat_tools.own_tag=true;
    game.extras.chat_tools.heads=1;
    game.extras.chat_tools.arrival_ms=240;
    game.tuning.chat=Some(valkyria_ui::game_hud::ChatLayout{position:None,scale:1.,width:1.,open:1.,closed:0.44});
    game.elapsed_secs=1.;
    let res=ScaledResolution::new(1152,720,2,false);
    let skin=crate::night_menu::NightMenu::preview_guest().0;
    let key=super::super::render_items::TAB_HEAD_STEVE_ICON_KEY;
    game.self_slim_arms=false;
    game.uploaded_ui_icon_keys.insert(key);
    game.push_chat_json_with_wing(r#"{"text":"<Willow> Meet at the bridge?"}"#,true,Some(key));
    game.push_chat_json_vanilla(r#"{"text":"§eAtlas joined the lobby."}"#);
    game.push_chat_json_vanilla(r#"{"text":"<Atlas> On my way!"}"#);
    game.elapsed_secs=2.;
    let camera=[8.5,66.55,4.6];
    let light=Some(LightmapParams{sun_brightness:1.,gamma_setting:0.6,..Default::default()});
    let clip=std::env::var_os("VALK_CHAT_CLIP").is_some();
    for i in 0..if clip {60}else{6} {
        let front=!clip && i>=3;
        let camera=if front {[8.5,66.55,12.4]}else{camera};
        let yaw=if front {180.}else{0.};
        if front {
            game.set_screen(SessionScreen::None);
            game.extras.chat_tools.reset();
            game.chat.clear();
            game.camera_fx.third_person_mode=2;
            game.pause_layout=if i==4 {valkyria_ui::screens::PauseLayout::PrivateStandard}
                else {valkyria_ui::screens::PauseLayout::Standard};
            if i==5 {
                game.entities.spawn_player(501,[1;16],"Nova".into(),6*32,65*32,8*32,0,0);
                game.entities.spawn_player(502,[2;16],"Atlas".into(),11*32,65*32,8*32,0,0);
                game.badges.set_test_outfits(&[([1;16],[None;3])]);
            }
        }
        let mut frame=FrameExtras::default();
        frame.custom_skin_rgba=Some(skin.clone());
        frame.keyed_ui_icon_uploads.push((key,64,64,skin.clone()));
        frame.lit_entity_batches=game.build_lit_entity_batches(&world,1.,true,0.,0.,[1.,0.,0.],[0.,1.,0.]);
        frame.gpu_nametags=game.build_gpu_nametag_frame(&world,res,camera,None,1.);
        game.elapsed_secs=2.+i as f64/30.;
        let name=if clip {
            if i==10 {game.push_chat_json_with_wing(r#"{"text":"§b[VIP] §fWillow » I see you!"}"#,true,Some(key));}
            if i==30 {game.push_chat_json_with_wing(r#"{"text":"§b[VIP] §fWillow » Ready?"}"#,true,Some(key));}
            format!("Arrival{i:02}")
        } else if i==1 {
            frame.overlay_cached=Some(game.build_f3_overlay_cached(&world,res,60.,0.,0.,None,false));
            "Debug".into()
        } else if i==2 {
            game.set_screen(SessionScreen::ChatInput);
            game.chat_navigation(&FrameInput{ctrl_down:true,last_pressed_key_name:Some("KeyF".into()),..Default::default()},res,false);
            game.chat_navigation(&FrameInput{typed_chars:"bridge".chars().collect(),..Default::default()},res,false);
            frame.screen_batches=Some(game.search_panel(res));
            "Find".into()
        } else if i==3 {"Front".into()}
        else if i==4 {"Private".into()}
        else if i==5 {"Players".into()}
        else { "Perspective".into() };
        frame.hud=Some(game.build_vanilla_hud_state_ex(Some(&world),1.,false,false,None,None));
        let (_,pixels)=if renderer.has_vk_fast() && std::env::var_os("VALKYRIA_NIGHT_WGPU").is_none(){
            renderer.render_vk_fast_rgba(camera,yaw,6.,52.,&frame,light,[1.,1.],&[])
        }else{renderer.render_rgba(camera,yaw,6.,52.,&frame,light,[1.,1.],&[])}.unwrap();
        std::fs::write(root.join(format!("{name}.png")),valkyria_render::client_extras::encode_rgba_png(1152,720,&pixels).unwrap()).unwrap();
    }
}

#[test]
fn wardrobe_remote_players_share_uploads_keep_their_own_pose_and_clear() {
    use valkyria_ui::overlay_ui::wardrobe::Item::*;
    let (mut game,_tx,_rx,_connected)=make_test_session();
    let world=ClientWorld::new();
    game.spawned=true;
    game.is_singleplayer=false;
    game.physics.set_position(8.,65.,5.);
    for n in 1..=3 {
        game.entities.spawn_player(30+n,[n as u8;16],format!("player{n}"),(4+n*2)*32,65*32,9*32,0,0);
    }
    let a=[Some(Raven),Some(Summit),None];
    let b=[Some(Seraph),Some(Koi),None];
    game.badges.set_test_outfits(&[([1;16],a),([2;16],b),([3;16],a)]);
    let mut uploads=Vec::new();
    game.extras.remote_outfits.sync(&game.badges,&game.entities,1.,false,true,&mut uploads);
    assert_eq!(uploads.len(),2);
    assert_ne!(uploads[0].0,uploads[1].0);
    assert_ne!(uploads[0].1,uploads[1].1);
    // Geometry with the same texture is coalesced into a single draw.
    // Count vertices per texture, not draws per player.
    let sizes=|g:&GameSession| {
        let frame=draw_entity_frame(g,&world,1.,true);
        uploads.iter().map(|(key,_)|frame.lit_entity_batches.iter()
            .filter(|b|b.texture==EntityBatchTexture::CachedPlayerSkin(*key))
            .map(|b|b.verts.len()).sum::<usize>()).collect::<Vec<_>>()
    };
    let all=sizes(&game);
    assert!(all.iter().all(|n|*n>0));
    assert_eq!(sizes(&game),all);
    game.entities.get_mut(31).unwrap().invisible=true;
    let hidden=sizes(&game);
    let common=all.iter().zip(&hidden).position(|(a,b)|*a==2*b && *b>0).unwrap();
    assert_eq!(hidden[1-common],all[1-common]);
    game.badges.set_test_outfits(&[([2;16],a)]);
    game.extras.remote_outfits.sync(&game.badges,&game.entities,1.1,false,true,&mut vec![]);
    let changed=sizes(&game);
    assert_eq!(changed[common],hidden[common]);
    assert_eq!(changed[1-common],0);
    game.badges.set_test_outfits(&[]);
    game.extras.remote_outfits.sync(&game.badges,&game.entities,1.2,false,true,&mut vec![]);
    assert_eq!(sizes(&game),vec![0,0]);
}

#[test]
#[ignore="Uses a local game archive and GPU to render the actual third-person batch"]
fn wardrobe_game_render(){
    use valkyria_ui::overlay_ui::wardrobe::Item::*;
    use valkyria_render::{HeadlessRenderer,RenderResources,FrameExtras,LightmapParams};
    let root=PathBuf::from(std::env::var_os("VALKYRIA_NIGHT_SHOTS").unwrap());
    let jar = crate::test_assets::client_jar();
    let snapshot=valkyria_assets::reload_snapshot::build_resource_reload_snapshot(jar,&[],None,"en_US",0).unwrap();
    let mut renderer=HeadlessRenderer::new(960,640,RenderResources::from_reload_snapshot(&snapshot,None));
    let (mut game,_,_,_)=make_test_session();
    let mut world=ClientWorld::new();
    for x in -9..26 {for z in 0..28 {
        world.set_block(x,64,z,blocks::GRASS);
        if z>14 {
            let rise=(z-14)/4 + ((x+10)/5)%3;
            for k in 0..rise {world.set_block(x,65+k,z,if k+1==rise{blocks::GRASS}else{blocks::DIRT});}
        }
    }}
    renderer.mesh_and_upload_world(&world,Default::default());
    game.spawned=true;
    game.self_skin_parts=127;
    game.self_has_custom_skin=true;
    game.physics.set_position(8.5,65.,8.5);
    if std::env::var_os("VALKYRIA_REMOTE_PREVIEW").is_some() {
        game.is_singleplayer=false;
        for (i,x) in [7,10].into_iter().enumerate() {
            game.entities.spawn_player(51+i as i32,[i as u8+1;16],format!("Model{i}"),x*32,65*32,9*32,0,0);
        }
        let mut frame=FrameExtras::default();
        for (name,looks) in [
            ("Together",vec![([1;16],[Some(Seraph),Some(Koi),None]),([2;16],[Some(Raven),Some(Summit),None])]),
            ("Changed",vec![([1;16],[Some(Monarch),Some(Hanami),None]),([2;16],[None,Some(Ember),None])]),
            ("Cleared",vec![]),
        ] {
            game.badges.set_test_outfits(&looks);
            frame.keyed_skin_uploads.clear();
            game.extras.remote_outfits.sync(&game.badges,&game.entities,1.0,false,true,&mut frame.keyed_skin_uploads);
            frame.lit_entity_batches=game.build_lit_entity_batches(&world,1.,false,0.,0.,[1.,0.,0.],[0.,1.,0.]);
            let camera=[8.5,66.55,4.6];
            let light=Some(LightmapParams{sun_brightness:1.,gamma_setting:0.6,..Default::default()});
            let (_,pixels)=if renderer.has_vk_fast() && std::env::var_os("VALKYRIA_NIGHT_WGPU").is_none(){
                renderer.render_vk_fast_rgba(camera,0.,8.,52.,&frame,light,[1.,1.],&[])
            }else{renderer.render_rgba(camera,0.,8.,52.,&frame,light,[1.,1.],&[])}.unwrap();
            std::fs::write(root.join(format!("{name}.png")),valkyria_render::client_extras::encode_rgba_png(960,640,&pixels).unwrap()).unwrap();
        }
        return;
    }
    if std::env::var_os("VALK_GEAR").is_some() {
        use valkyria_ui::overlay_ui::wardrobe::{GEAR,Wardrobe};
        let mut closet=Wardrobe::default();
        if let Some(dir)=std::env::var_os("VALK_PREVIEW_LOCAL_CAPES") {
            crate::local_capes::load(std::path::Path::new(&dir),&mut closet);
        }
        for item in GEAR.into_iter().chain([Local01]) {
            if item==Local01 && !crate::local_capes::available(0) {continue}
            let mut outfit=[None;3];
            outfit[item.slot()]=Some(item);
            let mut frame=FrameExtras::default();
            frame.custom_skin_rgba=Some(crate::night_menu::NightMenu::preview_guest().0);
            game.extras.worn.sync(outfit,true,0.75,false,true,&mut frame.keyed_skin_uploads);
            let front=item.slot()==2;
            game.self_render_yaw_offset=0.;
            game.self_prev_render_yaw_offset=0.;
            frame.lit_entity_batches=game.build_lit_entity_batches(&world,1.,true,0.,0.,[1.,0.,0.],[0.,1.,0.]);
            let (cam,yaw)=if front {([9.64,66.55,11.3],156.)} else {([9.64,66.55,5.7],24.)};
            let light=Some(LightmapParams{sun_brightness:1.,gamma_setting:0.6,..Default::default()});
            let (_,pixels)=renderer.render_rgba(cam,yaw,9.,56.,&frame,light,[1.,1.],&[]).unwrap();
            std::fs::write(root.join(format!("F5-{item:?}.png")),valkyria_render::client_extras::encode_rgba_png(960,640,&pixels).unwrap()).unwrap();
        }
        return;
    }
    if std::env::var_os("VALK_COLLECTION").is_some() {
        let outfits=if std::env::var_os("VALK_STUDIO_PRINTS").is_some(){
            [(Pitch,LunarMoth,Onyx),(NightCherub,Veiled,Crown),(Cherub,RainCity,Ribbon),
             (Obsidian,Voyage,NoirBow),(Heaven,LastEmber,Onyx),(Pitch,SunkenCity,Shades)]
        }else if std::env::var_os("VALK_CAPE_TRIAL").is_some(){
            [(Pitch,BlueCave,Onyx),(NightCherub,KingBlade,Crown),(Cherub,BlueMoon,Porcelain),
             (Obsidian,StormSigil,NoirBow),(Heaven,Cathedral,Onyx),(Pitch,Rift,Shades)]
        }else if std::env::var_os("VALK_AFTERHOURS").is_some(){
            [(Heaven,SixSeven,LoveSpecs),(NightCherub,NightRose,PearlBow),(Cherub,WhiteSteel,Ribbon),
             (Obsidian,RainCode,NoirBow),(Heaven,Voyage,Onyx),(Pitch,SixSeven,Shades)]
        }else{[(Duskwing,Tempest,Crown),(Duskwing,Nebula,Headphones),(Sakura,Kitsune,FoxEars),
            (Voidfin,Nebula,Wizard),(Coral,Kraken,Axolotl),(Evergreen,Snowfox,Antlers)]};
        for (i,(wing,art,hat)) in outfits.into_iter().enumerate() {
            let mut frame=FrameExtras::default();
            frame.custom_skin_rgba=Some(crate::night_menu::NightMenu::preview_guest().0);
            game.extras.worn.sync([Some(wing),Some(art),Some(hat)],true,0.75,false,true,&mut frame.keyed_skin_uploads);
            game.self_render_yaw_offset=0.;
            game.self_prev_render_yaw_offset=0.;
            frame.lit_entity_batches=game.build_lit_entity_batches(&world,1.,true,0.,0.,[1.,0.,0.],[0.,1.,0.]);
            for (cam,angle,view) in [([8.5,66.55,5.25],0.,"back"),([8.5,66.55,11.75],180.,"front")] {
                let light=Some(LightmapParams{sun_brightness:1.,gamma_setting:0.6,..Default::default()});
                let (_,pixels)=renderer.render_rgba(cam,angle,8.,50.,&frame,light,[1.,1.],&[]).unwrap();
                std::fs::write(root.join(format!("F5-{i}-{view}.png")),valkyria_render::client_extras::encode_rgba_png(960,640,&pixels).unwrap()).unwrap();
            }
        }
        return;
    }
    let video=std::env::var_os("VALKYRIA_F5_VIDEO").is_some();
    let mut movie=video.then(||std::fs::File::create(root.join("f5.rgba")).unwrap());
    for (i,(wing,art)) in [(Aurora,Mochi),(Monarch,Koi),(Seraph,Ivory),(Cinder,Ember),(Raven,Summit),(Rose,Tide),(Cinder,Ivory),(Cinder,Ivory),(Cinder,Ivory),(Rose,Poppy),(Seraph,Solstice),(Aurora,Wisteria),(Monarch,Lotus),(Raven,Bells),(Cinder,Hanami)].into_iter().enumerate(){
        if (6..9).contains(&i) {
            let mut profile=valkyria_ui::overlay_state::OverlayProfile::default_profile();
            let cfg=profile.get_mut(valkyria_ui::overlay_state::ModId::WavyCapes);
            cfg.enabled=i==7;
            cfg.effects.strength=95;
            game.extras.sync(&profile,i as u64,0);
            game.self_cape_state.tick([8.4+i as f64*0.014,65.,8.5+i as f64*0.08],0.,true);
            game.self_limb_swing_amount=0.85;
        }
        if i>=9 {game.self_limb_swing_amount=0.;}
        let mut frame=FrameExtras::default();
        frame.custom_skin_rgba=Some(crate::night_menu::NightMenu::preview_guest().0);
        for step in 0..if video {48}else{1} {
        let t=step as f32/24.;
        let yaw=(t*std::f32::consts::PI).sin()*32.;
        game.self_render_yaw_offset=yaw;
        game.self_prev_render_yaw_offset=yaw;
        game.tick_count=(t*20.) as _;
        frame.keyed_skin_uploads.clear();
        game.extras.worn.sync([if i>=9{None}else{Some(wing)},Some(art),None],true,0.75+t as f64,false,game.extras.cape_wave>0.,&mut frame.keyed_skin_uploads);
        frame.lit_entity_batches=game.build_lit_entity_batches(&world,1.,true,yaw,0.,[1.,0.,0.],[0.,1.,0.]);
        if step==0 {assert!(frame.lit_entity_batches.iter().any(|b|b.texture==EntityBatchTexture::CachedPlayerSkin(frame.keyed_skin_uploads[0].0)));}
        let camera=if (6..9).contains(&i) {[10.55,66.55,5.75]}else{[8.5,66.55,5.25]};
        let azimuth=if (6..9).contains(&i) {36.7}else{0.};
        let light=Some(LightmapParams{sun_brightness:1.,gamma_setting:0.6,..Default::default()});
        let (_,pixels)=if renderer.has_vk_fast(){
            renderer.render_vk_fast_rgba(camera,azimuth,10.,56.,&frame,light,[1.,1.],&[])
        }else{renderer.render_rgba(camera,azimuth,10.,56.,&frame,light,[1.,1.],&[])}.unwrap();
        if let Some(raw)=movie.as_mut(){use std::io::Write;raw.write_all(&pixels).unwrap();}
        if step==0 {std::fs::write(root.join(format!("F5-{i}.png")),valkyria_render::client_extras::encode_rgba_png(960,640,&pixels).unwrap()).unwrap();}
        }
    }
}

#[test]
fn wardrobe_public_print_ids_are_distinct_across_byte_boundary(){
    use valkyria_ui::overlay_ui::wardrobe::Item::*;
    let (mut game,_,_,_)=make_test_session();
    let mut uploads=Vec::new();
    for n in 1..=3 {
        game.entities.spawn_player(30+n,[n as u8;16],format!("tester{n}"),(4+n*2)*32,65*32,9*32,0,0);
    }
    let a=[None,Some(Print004),None];
    let b=[None,Some(Mochi),None];
    game.badges.set_test_outfits(&[([1;16],a),([2;16],b),([3;16],a)]);
    game.extras.remote_outfits.sync(&game.badges,&game.entities,1.,false,true,&mut uploads);
    assert_eq!(uploads.len(),2);
    assert_ne!(uploads[0].0,uploads[1].0);
    assert!(uploads.iter().any(|(key,img)| valkyria_render::is_remote_print(*key) && img.len()==256*256*4));
    assert!(uploads.iter().any(|(_,img)|img.len()==64*64*4));
}

fn strafing_player_frames(offset:i32, mixed:bool)->Vec<valkyria_render::FrameExtras> {
    use valkyria_render::{CameraState,FrameInput,LiveKeyBindings};
    let (mut game,_tx,_rx,_connected)=make_test_session();
    let mut world=ClientWorld::new();
    let x=f64::from(offset)+8.;
    let z=8.-f64::from(offset);
    game.physics.set_position(x,64.,z);
    game.physics.prev_pos_x=x;
    game.physics.prev_pos_y=64.;
    game.physics.prev_pos_z=z;
    game.spawned=true;
    game.set_screen(SessionScreen::None);
    let mut state=crate::app_controller::SessionInputState::default();
    let input=FrameInput{display_width:640,display_height:360,mouse_grabbed:true,
        yaw_rad:std::f32::consts::FRAC_PI_2,camera_right:[1.,0.,0.],camera_up:[0.,1.,0.],..Default::default()};
    let camera=CameraState{pos:[x,65.62,z],yaw_rad:input.yaw_rad,pitch_rad:0.};
    let sx=(x*32.) as i32;
    let sz=(z*32.) as i32;
    if mixed {
        game.entities.spawn_object(102,78,sx-48,2048,sz+180,0,0,0,0,0);
    }
    let player=game.entities.spawn_player(501,[1;16],"Runner".into(),sx,2048,sz+128,0,0);
    player.prev_x=x-0.125;
    player.x=x+0.125;
    game.extended_entities.set_equipment(501,3,Some(ItemStack::new(311,1,0)));
    game.extended_entities.set_equipment(501,0,Some(ItemStack::new(276,1,0)));
    if mixed {
        game.entities.spawn_object(103,78,sx+48,2048,sz+180,0,0,0,0,0);
        game.entities.spawn_player(502,[2;16],"Still".into(),sx+32,2048,sz+200,0,0);
        game.extended_entities.set_equipment(103,0,Some(ItemStack::new(276,1,0)));
    }
    (0..32).map(|k|{
        game.tick_accum=k as f32/32.*0.05;
        game.update_with_app_state(&mut world,&camera,&input,0.,640.,&mut state,&LiveKeyBindings::default(),false,false,false,8,false)
    }).collect()
}

#[test]
fn distant_player_body_armor_sword_and_name_follow_each_partial_tick() {
    let reference=strafing_player_frames(0,false);
    for offset in [65_536,1_048_576,-1_048_576,8_388_608] {
        let far=strafing_player_frames(offset,false);
        for (i,(a,b)) in reference.iter().zip(&far).enumerate(){
            assert_eq!(b.entity_origin,[offset as f32,0.,-offset as f32]);
            assert!(a.gpu_entity_boxes.len()>=10,"body and armor missing");
            assert_eq!(a.gpu_entity_boxes.len(),b.gpu_entity_boxes.len(),"visibility at {i} / {offset}");
            for (near,far) in a.gpu_entity_boxes.iter().zip(&b.gpu_entity_boxes){assert_eq!(near,far,"body frame {i} offset {offset}");}
            assert!(!b.gpu_extruded_instances.is_empty(),"no sword");
            assert_eq!(a.gpu_extruded_instances,b.gpu_extruded_instances);
            let tags=&b.gpu_nametags.as_ref().unwrap().anchors;
            assert_eq!(a.gpu_nametags.as_ref().unwrap().anchors,*tags);
            assert!((tags[0][0]-(7.875+i as f32/128.)).abs()<0.00001);
            if i>0 {
                let dx=b.gpu_entity_boxes[0].row0[3]-far[i-1].gpu_entity_boxes[0].row0[3];
                assert!((dx-1./128.).abs()<0.00001,"jump {dx} on {i}");
            }
        }
    }
    for f in strafing_player_frames(1048576,true){
        assert!(f.gpu_entity_boxes.len()>20);
        for b in &f.gpu_entity_boxes{
            assert!(b.row0[3].abs()<32. && b.row2[3].abs()<32.);
        }
        for item in &f.gpu_extruded_instances{
            assert!(item.col0_tx[3].abs()<32. && item.col2_tz[3].abs()<32.);
        }
    }
}

#[test]
#[ignore="Uses local game resources and GPU"]
fn distant_player_pixel_parity() {
    use valkyria_render::{HeadlessRenderer,RenderResources,LightmapParams,FrameExtras};
    let jar = crate::test_assets::client_jar();
    let snapshot=valkyria_assets::reload_snapshot::build_resource_reload_snapshot(jar,&[],None,"en_US",0).unwrap();
    let mut renderer=HeadlessRenderer::new(640,360,RenderResources::from_reload_snapshot(&snapshot,None));
    let mut reference=Vec::new();
    let light=Some(LightmapParams::overworld_noon(0.5));
    let mut worst=0;
    for offset in [0,1048576,-1048576] {
        let camera=[8.+offset as f64,65.62,8.-offset as f64];
        for (i,frame) in strafing_player_frames(offset,false).into_iter().enumerate(){
            let only_player=FrameExtras{
                entity_origin:frame.entity_origin,
                gpu_entity_boxes:frame.gpu_entity_boxes, gpu_entity_glint_boxes:frame.gpu_entity_glint_boxes,
                gpu_extruded_mesh_snapshot:frame.gpu_extruded_mesh_snapshot,
                gpu_extruded_instances:frame.gpu_extruded_instances,
                gpu_extruded_draws:frame.gpu_extruded_draws,
                gpu_nametags:frame.gpu_nametags,
                ..Default::default()
            };
            let (_,a)=renderer.render_rgba(camera,0.,9.,60.,&only_player,light,[1.,1.],&[]).unwrap();
            if renderer.has_vk_fast(){
                let (_,b)=renderer.render_vk_fast_rgba(camera,0.,9.,60.,&only_player,light,[1.,1.],&[]).unwrap();
                assert!(a==b,"backend mismatch at frame {i}");
            }
            if offset==0 {reference.push(a);}
            else {
                if let Some(dir)=std::env::var_os("VALK_PLAYER_SHOTS") && offset>0 && [0,15,31].contains(&i){
                    std::fs::write(PathBuf::from(dir).join(format!("player{i}.png")),valkyria_render::client_extras::encode_rgba_png(640,360,&a).unwrap()).unwrap();
                }
                let diff=reference[i].chunks_exact(4).zip(a.chunks_exact(4)).filter(|(x,y)|x!=y).count();
                worst=worst.max(diff);
            }
        }
    }
    assert!(reference[0]!=reference[31]);
    eprintln!("Player projection across 64 distant frames: {worst} mismatched pixels at worst, VkFast={}",renderer.has_vk_fast());
    assert_eq!(worst,0);
}

fn arena_entity_frames(offset:i32, many_items:bool, atlases:Option<(&Arc<BlockAtlas>, &Arc<BlockAtlas>)>)->Vec<valkyria_render::FrameExtras> {
    use valkyria_render::{CameraState,FrameInput,LiveKeyBindings};
    let (mut game,_tx,_rx,_connected)=make_test_session();
    let mut world=ClientWorld::new();
    let x=f64::from(offset)+8.;
    let z=8.-f64::from(offset);
    game.physics.set_position(x,64.,z);
    game.physics.prev_pos_x=x;
    game.physics.prev_pos_y=64.;
    game.physics.prev_pos_z=z;
    game.spawned=true;
    game.set_screen(SessionScreen::None);
    let mut state=crate::app_controller::SessionInputState::default();
    let input=FrameInput{display_width:640,display_height:360,mouse_grabbed:true,
        yaw_rad:std::f32::consts::FRAC_PI_2,camera_right:[1.,0.,0.],camera_up:[0.,1.,0.],..Default::default()};
    let camera=CameraState{pos:[x,65.62,z],yaw_rad:input.yaw_rad,pitch_rad:0.};
    let sx=(x*32.) as i32;
    let sz=(z*32.) as i32;
    if let Some((blocks,items))=atlases {
        game.block_atlas=blocks.clone();
        game.item_atlas=items.clone();
    }
    game.entities.spawn_mob(200,54,sx-80,2048,sz+168,0,0,0,0,0,0).prev_x-=0.25;
    game.entities.spawn_object(201,78,sx-39,2048,sz+168,0,0,0,0,0).prev_x-=0.25;
    game.extended_entities.set_equipment(201,0,Some(ItemStack::new(276,1,0)));
    game.entities.spawn_object(202,60,sx+8,2090,sz+136,35,0,0,0,0).prev_x-=0.25;
    game.entities.spawn_object(203,1,sx+88,2048,sz+170,0,0,0,0,0).prev_x-=0.25;
    game.entities.spawn_xp_orb(204,sx+8,2068,sz+132).prev_x-=0.25;
    game.entities.spawn_object(205,61,sx+40,2088,sz+144,0,0,0,0,0).prev_x-=0.25;
    if atlases.is_none() {
        game.entities.spawn_object(206,10,sx,2048,sz+220,0,0,0,0,0).prev_x-=0.25;
        game.entities.spawn_object(207,50,sx+30,2048,sz+224,0,0,0,0,0).prev_x-=0.25;
        game.entities.spawn_object_with_data(208,90,sx+40,2048,sz+192,0,0,game.self_entity_id,0,0,0).prev_x-=0.25;
        game.leashed_entities.insert(200,201);
        game.pickup_fx.push(PickupFx{start_pos:[x,65.,z+4.],collector_eid:201,
            fallback_target:[x+1.,64.,z+4.],y_offset:0.5,age:1,max_age:3,
            visual:PickupFxVisual::XpOrb{xp_value:5,age_ticks:0.}});
    }
    for n in 0..if many_items {10}else{2} {
        let id=300+n;
        let ent=game.entities.spawn_object(id,2,sx+32+n*12,2052,sz+140+n*9,0,0,0,0,0);
        if n<6{ent.prev_x-=0.25;}
        game.extended_entities.apply_metadata_with_kind(id,&EntityKind::Item,&[
            MetadataEntry{index:10,value:MetadataValue::ItemStack(Some(ItemStack::new(if n%2==0{1}else{264},1,0)))}]);
    }
    (0..24).map(|k|{
        game.tick_accum=k as f32/24.*0.05;
        game.update_with_app_state(&mut world,&camera,&input,0.,480.,&mut state,&LiveKeyBindings::default(),false,false,false,8,false)
    }).collect()
}

#[test]
#[ignore="Uses local game resources and GPU"]
fn distant_entity_motion_matches_reference() {
    use valkyria_render::{HeadlessRenderer,RenderResources,LightmapParams,FrameExtras};
    let jar = crate::test_assets::client_jar();
    let snapshot=valkyria_assets::reload_snapshot::build_resource_reload_snapshot(jar,&[],None,"en_US",0).unwrap();
    let mut renderer=HeadlessRenderer::new(640,360,RenderResources::from_reload_snapshot(&snapshot,None));
    let light=Some(LightmapParams::overworld_noon(0.5));
    let mut worst=0;
    for many in [false,true] {
        let mut reference=Vec::new();
        for offset in [0,1048576,-1048576] {
            let camera=[8.+offset as f64,65.62,8.-offset as f64];
            for (i,f) in arena_entity_frames(offset,many,Some((&snapshot.block_atlas,&snapshot.item_atlas))).into_iter().enumerate(){
                let frame=FrameExtras{
                    partial_ticks:f.partial_ticks,entity_origin:f.entity_origin,
                    lit_entity_batches:f.lit_entity_batches,gpu_entity_boxes:f.gpu_entity_boxes,
                    gpu_entity_glint_boxes:f.gpu_entity_glint_boxes,gpu_entity_translucent_boxes:f.gpu_entity_translucent_boxes,
                    gpu_extruded_mesh_snapshot:f.gpu_extruded_mesh_snapshot,
                    gpu_extruded_instances:f.gpu_extruded_instances,gpu_extruded_draws:f.gpu_extruded_draws,
                    gpu_dropped_block_uvs:f.gpu_dropped_block_uvs,gpu_dropped_blocks:f.gpu_dropped_blocks,
                    gpu_dropped_block_glint:f.gpu_dropped_block_glint,
                    ..Default::default()
                };
                assert!(!frame.gpu_dropped_blocks.is_empty() && !frame.gpu_extruded_instances.is_empty());
                assert!(!frame.gpu_entity_boxes.is_empty() && !frame.lit_entity_batches.is_empty());
                let (_,pixels)=renderer.render_rgba(camera,0.,9.,60.,&frame,light,[1.,1.],&[]).unwrap();
                if renderer.has_vk_fast(){
                    let (_,v)=renderer.render_vk_fast_rgba(camera,0.,9.,60.,&frame,light,[1.,1.],&[]).unwrap();
                    assert!(pixels==v,"backend mismatch at {offset} / {i}");
                }
                if let Some(dir)=std::env::var_os("VALK_ENTITY_SHOTS") && !many && [0,12,23].contains(&i){
                    std::fs::write(PathBuf::from(dir).join(format!("scene_{offset}_{i}.png")),valkyria_render::client_extras::encode_rgba_png(640,360,&pixels).unwrap()).unwrap();
                }
                if offset==0{reference.push(pixels);}else{
                    let n=reference[i].chunks_exact(4).zip(pixels.chunks_exact(4)).filter(|(a,b)|a!=b).count();
                    worst=worst.max(n);
                    eprintln!("entity offset={offset} many={many} frame={i} changed={n}");
                }
            }
        }
        assert!(reference[0]!=reference[23]);
    }
    eprintln!("Entity projection: worst={worst}, Vulkan={}",renderer.has_vk_fast());
    assert_eq!(worst,0);
}

#[test]
fn distant_entity_geometry_including_leashes_and_pickups_is_local(){
    for many in [false,true] {
        let near=arena_entity_frames(0,many,None);
        for offset in [65_536,-1_048_576,8_388_608] {
            let far=arena_entity_frames(offset,many,None);
            for (k,(a,b)) in near.iter().zip(&far).enumerate(){
                assert!(a.gpu_entity_boxes==b.gpu_entity_boxes,"boxes {offset} / {k}");
                assert!(a.gpu_extruded_instances==b.gpu_extruded_instances,"sprites {offset} / {k}");
                assert!(a.gpu_dropped_blocks==b.gpu_dropped_blocks,"blocks {offset} / {k}");
                assert_eq!(a.lit_entity_batches.len(),b.lit_entity_batches.len());
                for (aa,bb) in a.lit_entity_batches.iter().zip(&b.lit_entity_batches){
                    assert_eq!(aa.verts.len(),bb.verts.len());
                    for (v,w) in aa.verts.iter().zip(&bb.verts){
                        assert!(v.pos.iter().zip(w.pos).all(|(&x,y)|(x-y).abs()<0.00001),
                            "frame {k} at {offset}: {:?}, {:?} vs {:?}",aa.texture,v.pos,w.pos);
                    }
                }
            }
        }
    }
}

#[test]
#[ignore="Requires local Minecraft assets and a GPU"]
fn witch_render_comparison(){
    use valkyria_render::{HeadlessRenderer,RenderResources,LightmapParams};
    let root=PathBuf::from(std::env::var_os("VALKYRIA_NIGHT_SHOTS").unwrap());
    let jar = crate::test_assets::client_jar();
    let snapshot=valkyria_assets::reload_snapshot::build_resource_reload_snapshot(jar,&[],None,"en_US",0).unwrap();
    let mut gpu=HeadlessRenderer::new(864,484,RenderResources::from_reload_snapshot(&snapshot,None));
    let (mut game,_tx,_rx,_connection)=make_test_session();
    game.block_atlas=snapshot.block_atlas.clone();
    game.item_atlas=snapshot.item_atlas.clone();
    let world=ClientWorld::new();
    game.physics.set_position(0.,64.,-4.);
    game.physics.prev_pos_y=64.;
    game.physics.prev_pos_z=-4.;
    for (id,x,yaw) in [(31,49,-128),(32,0,-103),(33,-49,-64)] {
        let w=game.entities.spawn_mob(id,66,x,2048,0,yaw,0,yaw,0,0,0);
        w.age_ticks=42;
        w.render_yaw_offset=yaw as f32 * (360./256.);
        w.prev_render_yaw_offset=w.render_yaw_offset;
        w.head_yaw=w.render_yaw_offset;
        w.prev_head_yaw=w.head_yaw;
        if id!=31 {game.extended_entities.set_equipment(id,0,Some(ItemStack::new(373,1,8197)));}
    }
    let frame=draw_entity_frame(&game,&world,0.5,false);
    let light=Some(LightmapParams::overworld_noon(0.7));
    let camera=[0.,65.22,-4.];
    let (_,pixels)=gpu.render_rgba(camera,0.,0.,39.,&frame,light,[1.,1.],&[]).unwrap();
    if gpu.has_vk_fast(){
        let (_,v)=gpu.render_vk_fast_rgba(camera,0.,0.,39.,&frame,light,[1.,1.],&[]).unwrap();
        assert_eq!(pixels.iter().zip(v).filter(|(a,b)|**a!=*b).count(),0);
    }
    std::fs::write(root.join("witch.png"),valkyria_render::client_extras::encode_rgba_png(864,484,&pixels).unwrap()).unwrap();
}

#[test]
fn witch_equipment_drives_the_pose_and_two_layer_potion() {
    let (mut game,_tx,_rx,_connection)=make_test_session();
    let world=ClientWorld::new();
    game.physics.set_position(0.,64.,0.);
    game.physics.prev_pos_y=64.;
    game.entities.spawn_mob(78,66,0,2048,96,0,0,0,0,0,0);
    game.extended_entities.apply_metadata_with_kind(78,&EntityKind::Mob(66),
        &[MetadataEntry{index:21,value:MetadataValue::Byte(1)}]);
    let empty=draw_entity_frame(&game,&world,0.5,false);
    assert!(empty.gpu_extruded_instances.is_empty());
    assert_eq!(empty.lit_entity_batches.len(),1);
    game.extended_entities.set_equipment(78,0,Some(ItemStack::new(373,1,8197)));
    let held=draw_entity_frame(&game,&world,0.5,false);
    assert_eq!(held.gpu_extruded_instances.len(),1);
    let bottle=held.gpu_extruded_instances[0];
    assert_ne!(bottle.base_color,bottle.overlay_color);
    assert_eq!(bottle.overlay_color,[1.;4]);
    game.extended_entities.set_equipment(78,0,None);
    let clear=draw_entity_frame(&game,&world,0.5,false);
    assert!(clear.gpu_extruded_instances.is_empty());
    assert_eq!(clear.lit_entity_batches[0].verts,empty.lit_entity_batches[0].verts);
}

#[test]
fn resting_rabbits_leave_the_retained_mesh_on_a_jump_packet() {
    let (mut game, tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    game.physics.set_position(0., 64., 0.);
    for n in 0..12 {
        let id = 100 + n;
        game.entities.spawn_mob(id, 101, n * 16, 2048, 96, 0, 0, 0, 0, 0, 0);
        game.extended_entities.register_entity(id, EntityKind::Mob(101));
    }
    for _ in 0..4 {
        let _ = draw_entity_frame(&game, &world, 0., true);
    }
    let resting = draw_entity_frame(&game, &world, 0., true);
    assert_eq!(resting.retained_entity_boxes.unwrap().boxes.len(), 12 * 12);
    tx.send(ServerPacket::EntityStatus { entity_id: 100, status: 1 }).unwrap();
    game.pump_packets(&mut world);
    let first = draw_dynamic_frame(&game, &world, 0.1);
    let later = draw_dynamic_frame(&game, &world, 0.9);
    assert_eq!(later.gpu_entity_boxes.len(), 12 * 12);
    assert_ne!(first.gpu_entity_boxes, later.gpu_entity_boxes);
    let hopping = draw_entity_frame(&game, &world, 0.9, true);
    assert_eq!(hopping.gpu_entity_boxes.len(), 12);
    assert_eq!(hopping.retained_entity_boxes.unwrap().boxes.len(), 11 * 12);
    for _ in 0..11 {
        game.entities.tick_all();
        game.extended_entities.tick_all();
    }
    for _ in 0..4 {
        let _ = draw_entity_frame(&game, &world, 0.9, true);
    }
    let settled = draw_entity_frame(&game, &world, 0.9, true);
    assert_eq!(settled.retained_entity_boxes.unwrap().boxes.len(), 12 * 12);

    // Pack reloads can switch to native textures and back without stale boxes.
    for separate in [true, false] {
        game.apply_cached_pack_overlays(crate::session::PackOverlays {
            separate_rabbit_textures: Some(separate),
            ..Default::default()
        });
        let frame = draw_dynamic_frame(&game, &world, 0.);
        assert_eq!(frame.gpu_entity_boxes.is_empty(), separate);
        assert_eq!(frame.lit_entity_batches.is_empty(), !separate);
    }
}
