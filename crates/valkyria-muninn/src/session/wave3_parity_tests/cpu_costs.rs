//! CPU only. Exercise the live frame path and its reusable buffers without a renderer.
use super::*;
use crate::app_controller::SessionInputState;
use valkyria_render::{
    CameraState, FrameExtras, FrameInput, LiveKeyBindings, mc_yaw_pitch_to_camera,
};
use std::time::Instant;

/// cargo test --profile fast -p valkyria-muninn live_frame_cpu_costs -- --ignored --nocapture
#[test]
#[ignore = "local gameplay CPU benchmark"]
fn live_frame_cpu_costs() {
    let frames = std::env::var("VALK_CPU_FRAMES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(1000)
        .clamp(1, 2_000);
    for (scene, players, mobs) in [
        ("solo", 0, 0),
        ("crowd", 80, 0),
        ("walk", 80, 0),
        ("farm", 0, 160),
        ("rabbits", 0, 160),
        ("hopping", 0, 160),
        ("portals", 0, 0),
    ] {
        let (mut game, _tx, _rx, _connected) = make_test_session();
        let mut world = ClientWorld::new();
        for cx in -1..=0 {
            for cz in -1..=2 {
                let pos = ChunkPos::new(cx, cz);
                world
                    .chunks
                    .insert(pos, valkyria_world::ChunkColumn::new(pos));
            }
        }
        for x in -16..16 {
            for z in -16..48 {
                world.apply_block_change(x, 63, z, 1 << 4);
            }
        }
        game.spawned = true;
        game.physics.set_position(0.5, 64., 0.5);
        game.set_screen(SessionScreen::None);
        if scene == "portals" {
            for x in -7..=7 {
                for z in 12..19 {
                    game.end_portals.insert(BlockPos::new(x, 64, z));
                }
            }
            // Static sign text shares the retained geometry with the animated
            // portal. Each change of viewpoint should update only the portal.
            for x in -7..=7 {
                for z in 22..32 {
                    let pos = BlockPos::new(x, 64, z);
                    world.apply_block_change(x, 64, z, (63 << 4) | 8);
                    game.tile_entities.insert(
                        pos,
                        TileEntityData::Sign {
                            lines: [
                                "Guest".into(),
                                format!("Lobby {z}"),
                                "Arena".into(),
                                "Play".into(),
                            ],
                        },
                    );
                }
            }
        }
        for i in 0..players + mobs {
            let x = (2 * (i % 10) - 9) * 32 + 16;
            let z = (10 + 2 * (i / 10)) * 32 + 16;
            if i < players {
                game.entities.spawn_player(
                    100 + i,
                    [i as u8 + 1; 16],
                    format!("Guest{i}"),
                    x,
                    2048,
                    z,
                    0,
                    0,
                );
            } else if matches!(scene, "rabbits" | "hopping") {
                game.entities.spawn_mob(100 + i, 101, x, 2048, z, 0, 0, 0, 0, 0, 0);
                game.extended_entities.register_entity(100 + i, valkyria_entities::EntityKind::Mob(101));
            } else {
                game.entities
                    .spawn_mob(100 + i, 90, x, 2048, z, 0, 0, 0, 0, 0, 0);
            }
        }
        let mut state = SessionInputState {
            overlay_enabled_for_app: true,
            modern_font: Some(Arc::new(
                valkyria_ui::modern_font::ModernFontAtlas::try_load_bundled().unwrap(),
            )),
            ..Default::default()
        };
        let (yaw_rad, pitch_rad) = mc_yaw_pitch_to_camera(0., 4.);
        let camera = CameraState {
            pos: [0.5, 65.62, 0.5],
            yaw_rad,
            pitch_rad,
        };
        let input = FrameInput {
            forward: matches!(scene, "walk" | "portals"),
            display_width: 1920,
            display_height: 1080,
            camera_right: [1., 0., 0.],
            camera_up: [0., 1., 0.],
            yaw_rad,
            pitch_rad,
            ..Default::default()
        };
        let keys = LiveKeyBindings::default();
        let mut out = FrameExtras::default();
        let mut samples = Vec::with_capacity(frames);
        let mut totals = [0u64; 7];
        // Settle the initial position, including two 20 Hz simulation ticks.
        const WARMUP: usize = 128;
        for i in 0..frames + WARMUP {
            if scene == "hopping" && i % 50 == 0 {
                for mob in 100..100 + mobs {
                    let state = game.extended_entities.state_mut(mob).unwrap();
                    state.rabbit_jump_duration = 10;
                    state.rabbit_jump_ticks = ((i / 50 + mob as usize) % 10) as u8;
                    game.entities.apply_rel_move(mob, if i % 100 == 0 { 4 } else { -4 }, 0, 0, true);
                }
            }
            let start = Instant::now();
            game.update_with_app_state_into(
                &mut world, &camera, &input, 0.001, 1000., &mut state, &keys, false, false, false,
                8, true, &mut out,
            );
            std::hint::black_box(&out);
            if i >= WARMUP {
                samples.push(start.elapsed().as_nanos() as u64);
                let p = out.perf_cpu.unwrap();
                for (sum, ns) in totals.iter_mut().zip([
                    p.pump_ns,
                    p.phys_ns,
                    p.ents_ns,
                    p.fp_part_ns,
                    p.sky_sh_ns,
                    p.tags_ns,
                    p.hud_ov_ns,
                ]) {
                    *sum += ns as u64;
                }
            }
        }
        let boxes = out.gpu_entity_boxes.len()
            + out
                .retained_entity_boxes
                .as_ref()
                .map_or(0, |p| p.boxes.len());
        let batches = out.lit_entity_batches.len()
            + out
                .retained_lit_entities
                .as_ref()
                .map_or(0, |p| p.draws.len());
        let tags = out.gpu_nametags.as_ref().map_or(0, |p| p.anchors.len());
        assert!(players + mobs == 0 || boxes + batches > 0);
        assert!(players == 0 || tags > 0);
        if scene == "portals" {
            assert!(batches >= 3);
        }
        samples.sort_unstable();
        eprintln!(
            "{scene} frames={frames} boxes={boxes} batches={batches} tags={tags} p50={} p95={} mean_ns[pump,phys,entities,hand,sky,tags,hud]={:?}",
            samples[frames / 2],
            samples[frames * 95 / 100],
            totals.map(|v| v / frames as u64),
        );
    }
}

#[test]
fn counter_page_keeps_live_counts_and_reloads_icon_data() {
    use valkyria_ui::overlay_state::{ModId, counter_catalog};

    let (mut game, _tx, _rx, _connected) = make_test_session();
    let mut world = ClientWorld::new();
    game.spawned = true;
    game.set_screen(SessionScreen::None);
    game.inventory.slots[9] = Some(ItemStack::new(35, 7, 0));
    game.inventory.slots[36] = Some(ItemStack::new(35, 12, 4));
    let mut state = SessionInputState {
        overlay_enabled_for_app: true,
        ..Default::default()
    };
    state.overlay.open_menu();
    state.overlay.active_mod_settings = Some(ModId::ItemCounter);
    let mut frame = |game: &mut GameSession, state: &mut SessionInputState| {
        let input = FrameInput {
            display_width: 1920,
            display_height: 1080,
            ..Default::default()
        };
        let camera = CameraState {
            pos: [0., 65., 0.],
            yaw_rad: 0.,
            pitch_rad: 0.,
        };
        game.update_with_app_state(
            &mut world,
            &camera,
            &input,
            0.001,
            1000.,
            state,
            &LiveKeyBindings::default(),
            false,
            false,
            false,
            8,
            false,
        );
    };
    frame(&mut game, &mut state);
    assert_eq!(state.overlay_tel_scratch.resource_counts[0], 19);
    assert_eq!(state.overlay_tel_scratch.counter_catalog_icons.len(), 10);
    state.overlay.counter_page = 1;
    frame(&mut game, &mut state);
    let tel = &mut state.overlay_tel_scratch;
    assert!(tel.counter_catalog_icons.contains_key(&35));
    assert!(
        tel.counter_catalog_icons
            .contains_key(&counter_catalog()[10].0)
    );
    assert!(
        !tel.counter_catalog_icons
            .contains_key(&counter_catalog()[9].0)
    );
    tel.counter_catalog_icons.get_mut(&35).unwrap().display_name = "stale".into();
    tel.counter_icons[0].display_name = "stale".into();
    // A pack reload resets inventory_tick independently of the selected IDs.
    game.extras.inventory_tick = None;
    frame(&mut game, &mut state);
    let tel = &state.overlay_tel_scratch;
    assert_ne!(tel.counter_catalog_icons[&35].display_name, "stale");
    assert_eq!(tel.counter_icons[0], tel.counter_catalog_icons[&35]);
    assert_eq!(tel.resource_counts[0], 19);
    state.overlay.close();
    frame(&mut game, &mut state);
    assert!(state.overlay_tel_scratch.counter_catalog_icons.is_empty());
}

#[test]
fn sample_icons_survive_disabled_inventory_and_refresh_after_reset() {
    use valkyria_ui::overlay_state::ModId;
    let (mut game, _tx, _rx, _connected) = make_test_session();
    let mut world = ClientWorld::new();
    game.spawned = true;
    game.set_screen(SessionScreen::None);
    let mut state = SessionInputState { overlay_enabled_for_app: true, ..Default::default() };
    state.overlay.open_menu();
    for id in [ModId::InventoryHud, ModId::ItemCounter] {
        state.overlay.store.profile_mut().get_mut(id).enabled = false;
    }
    let input = FrameInput { display_width: 1280, display_height: 720, ..Default::default() };
    let camera = CameraState { pos: [0.,65.,0.], yaw_rad: 0., pitch_rad: 0. };
    let mut frame = |game: &mut GameSession, state: &mut SessionInputState| {
        game.update_with_app_state(
            &mut world, &camera, &input, 0.016, 60., state, &LiveKeyBindings::default(),
            false, false, false, 8, false,
        );
    };
    frame(&mut game,&mut state);
    let expected = state.overlay_tel_scratch.gallery_items[&276].clone();
    state.overlay_tel_scratch.gallery_items.get_mut(&276).unwrap().display_name="cached".into();
    frame(&mut game,&mut state);
    assert_eq!(state.overlay_tel_scratch.gallery_items[&276].display_name, "cached");
    game.extras.gallery_items_for = None;
    frame(&mut game,&mut state);
    assert_eq!(state.overlay_tel_scratch.gallery_items[&276], expected);
    state.overlay.close();
    frame(&mut game,&mut state);
    assert!(state.overlay_tel_scratch.gallery_items.is_empty());
}

/// Isolate icon preparation using the same offline atlas fixture for both paths.
/// The reference reproduces the previous title and live picker behavior for the
/// two queries below. Timing excludes drawing, font setup and GPU uploads.
#[test]
#[ignore = "local Item Counter CPU benchmark"]
fn counter_icon_cpu_costs() {
    use valkyria_ui::overlay_state::{ModId, OverlayRuntime, OverlayTelemetry, counter_catalog};
    use valkyria_ui::overlay_ui::OverlayUiState;
    use std::{cell::Cell, hint::black_box};

    let (game, _tx, _rx, _connected) = make_test_session();
    for (name, title, query, flip, reset) in [
        ("title", true, "", false, false),
        ("title-search", true, "stone", false, false),
        ("title-paging", true, "", true, false),
        ("game-open", false, "", false, true),
        ("game-steady", false, "", false, false),
    ] {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::ItemCounter);
        rt.counter_query = query.into();
        let calls = Cell::new(0usize);
        let icon = |id| {
            calls.set(calls.get() + 1);
            let item = ItemStack::new(id, 1, 0);
            if title {
                crate::item_icons::to_slot_item(
                    &item,
                    &game.block_atlas,
                    &game.item_atlas,
                    Some(&game.block_icon_atlas),
                )
            } else {
                game.inventory_icon(&item, false)
            }
        };
        let frames = if reset { 64 } else { 512 };
        let mut samples = [[0u128; 8]; 2];
        let mut per_frame = [0; 2];
        for round in 0..8 {
            for path in [round % 2, 1 - round % 2] {
                let mut ui = OverlayUiState::default();
                let mut tel = OverlayTelemetry::default();
                let mut frame = |n: usize| {
                    rt.counter_page = if flip { n % 2 } else { 0 };
                    if reset || (path == 0 && title) {
                        tel.counter_catalog_icons.clear();
                    }
                    if path == 0 && title {
                        let query = rt.counter_query.trim().to_ascii_lowercase();
                        let selected =
                            &rt.store.profile().get(ModId::ItemCounter).hud.counter_items;
                        let results: Vec<_> = counter_catalog()
                            .iter()
                            .copied()
                            .filter(|(_, name)| {
                                query.is_empty() || name.to_ascii_lowercase().contains(&query)
                            })
                            .collect();
                        let visible = results
                            .iter()
                            .skip(10 * rt.counter_page)
                            .take(10)
                            .map(|r| r.0);
                        for id in selected.iter().copied().chain(visible) {
                            tel.counter_catalog_icons
                                .entry(id)
                                .or_insert_with(|| icon(id));
                        }
                    } else if path == 0 {
                        if tel.counter_catalog_icons.is_empty() {
                            tel.counter_catalog_icons = counter_catalog()
                                .iter()
                                .map(|&(id, _)| (id, icon(id)))
                                .collect();
                        }
                    } else if title {
                        ui.populate_title_items(&rt, &mut tel, [0., 0.], icon);
                    } else {
                        ui.populate_counter_page(&rt, &mut tel, icon);
                    }
                    black_box(&tel.counter_catalog_icons);
                };
                frame(0);
                calls.set(0);
                let start = Instant::now();
                for n in 1..=frames {
                    frame(n);
                }
                samples[path][round] = start.elapsed().as_nanos() / frames as u128;
                per_frame[path] = calls.get() / frames;
            }
        }
        let [before, after] = samples.map(|mut runs| {
            runs.sort_unstable();
            (runs[3] + runs[4]) / 2
        });
        eprintln!("{name} median ns/frame {before} -> {after}, icon calls/frame {per_frame:?}");
    }
}

#[test]
fn simulation_between_frames_consumes_clicks_and_time_once() {
    let (mut game, tx, _rx, _connected) = make_test_session();
    let mut world = ClientWorld::new();
    let pos = ChunkPos::new(0, 0);
    world.chunks.insert(pos, valkyria_world::ChunkColumn::new(pos));
    game.spawned = true;
    game.physics.set_position(4., 64., 4.);
    game.set_screen(SessionScreen::None);
    let mut state = SessionInputState::default();
    let (yaw_rad, pitch_rad) = mc_yaw_pitch_to_camera(0., 0.);
    let camera = CameraState { pos: [4., 65.62, 4.], yaw_rad, pitch_rad };
    let mut input = FrameInput {
        mouse_grabbed: true,
        forward: true,
        display_width: 800, display_height: 600,
        yaw_rad, pitch_rad,
        ..Default::default()
    };
    let mut out = FrameExtras::default();
    let keys = LiveKeyBindings::default();
    let ticks = game.tick_count;
    game.update_with_app_state_into(
        &mut world, &camera, &input, 0.02, 10., &mut state, &keys, false, false, false, 8, true, &mut out,
    );
    assert!(state.tick_sample.is_some());
    state.lmb_click_count = 1;
    game.tick_during_render_wait(&mut world, &mut state, 0.03);
    assert_eq!(game.tick_count, ticks + 1);
    assert_eq!(state.lmb_click_count, 0);
    game.tick_during_render_wait(&mut world, &mut state, 0.05);
    assert_eq!(game.tick_count, ticks + 2);
    input.simulation_delta_secs = Some(0.01);
    game.update_with_app_state_into(
        &mut world, &camera, &input, 0.09, 10., &mut state, &keys, false, false, false, 8, true, &mut out,
    );
    assert_eq!(game.tick_count, ticks + 2);
    assert!((game.tick_accum - 0.01).abs() < 1e-6);
    tx.send(valkyria_protocol::ServerPacket::PlayerPosLook {
        x: 8., y: 69., z: 8., yaw: 34., pitch: 10., flags: 0,
    }).unwrap();
    game.tick_during_render_wait(&mut world, &mut state, 0.04);
    assert!(state.deferred_camera.is_some());
    game.update_with_app_state_into(
        &mut world, &camera, &input, 0.05, 10., &mut state, &keys, false, false, false, 8, true, &mut out,
    );
    assert!(state.deferred_camera.is_none());
    assert_eq!(game.tick_count, ticks + 3);
}

/// End-to-end local comparison of the original material path and instancing.
/// Each pass begins with a fresh session and uses the same camera and hops.
#[test]
#[ignore = "local 720p rabbit rendering benchmark"]
fn rabbit_render_costs() {
    use valkyria_render::{RenderResources, headless::HeadlessRenderer};
    let jar = crate::test_assets::client_jar();
    let snapshot = valkyria_assets::reload_snapshot::build_resource_reload_snapshot(
        jar, &[], None, "en_US", 0,
    ).unwrap();
    let mut gpu = HeadlessRenderer::new(1280, 720, RenderResources::from_reload_snapshot(&snapshot, None));
    assert!(gpu.has_vk_fast());
    let keys = LiveKeyBindings::default();
    let (yaw_rad, pitch_rad) = mc_yaw_pitch_to_camera(0., 4.);
    let camera = CameraState { pos: [0.5, 65.62, 0.5], yaw_rad, pitch_rad };
    let input = FrameInput {
        display_width: 1280, display_height: 720,
        camera_right: [1., 0., 0.], camera_up: [0., 1., 0.],
        yaw_rad, pitch_rad, ..Default::default()
    };
    for hopping in [false, true] {
        for separate in [true, false, false, true, true, false, false, true] {
            let (mut game, _tx, _rx, _connection) = make_test_session();
            game.separate_rabbit_textures = separate;
            game.spawned = true;
            game.physics.set_position(0.5, 64., 0.5);
            game.physics.prev_pos_x = 0.5;
            game.physics.prev_pos_y = 64.;
            game.physics.prev_pos_z = 0.5;
            game.set_screen(SessionScreen::None);
            game.has_sky = false;
            let mut world = ClientWorld::new();
            for cx in -1..=0 {
                for cz in 0..=2 {
                    let pos = ChunkPos::new(cx, cz);
                    world.chunks.insert(pos, valkyria_world::ChunkColumn::new(pos));
                }
            }
            world.apply_block_change(0, 63, 0, 1 << 4);
            for i in 0..160 {
                let x = (2 * (i % 10) - 9) * 32 + 16;
                let z = (10 + 2 * (i / 10)) * 32 + 16;
                game.entities.spawn_mob(100 + i, 101, x, 2048, z, 0, 0, 0, 0, 0, 0);
                game.extended_entities.register_entity(100 + i, EntityKind::Mob(101));
            }
            let mut state = SessionInputState::default();
            let mut out = FrameExtras::default();
            let mut start = Instant::now();
            let mut samples = Vec::new();
            for i in 0..600 {
                if hopping && i % 50 == 0 {
                    for id in 100..260 {
                        let ext = game.extended_entities.state_mut(id).unwrap();
                        ext.rabbit_jump_duration = 10;
                        ext.rabbit_jump_ticks = ((i / 50 + id) % 10) as u8;
                        game.entities.apply_rel_move(id, if i % 100 == 0 { 4 } else { -4 }, 0, 0, true);
                    }
                }
                if i == 100 {
                    gpu.wait_vk_idle();
                    start = Instant::now();
                }
                let t = Instant::now();
                game.update_with_app_state_into(
                    &mut world, &camera, &input, 0.001, 1000., &mut state, &keys,
                    false, false, false, 8, true, &mut out,
                );
                let count = out.gpu_entity_boxes.len()
                    + out.retained_entity_boxes.as_ref().map_or(0, |p| p.boxes.len());
                let triangles = out.lit_entity_batches.iter().map(|b| b.indices.len()/3).sum::<usize>();
                assert_eq!(count * 12 + triangles, 160 * 144, "frame={i} fallback={separate} hopping={hopping}");
                gpu.render_vk_fast_bench(camera.pos, 0., 4., 70., &out, None, [0.8, 0.95], &[]);
                if i >= 100 { samples.push(t.elapsed().as_nanos()); }
            }
            gpu.wait_vk_idle();
            let mean = start.elapsed().as_nanos() / 500;
            samples.sort_unstable();
            eprintln!("rabbit_720p hopping={hopping} fallback={separate} mean_ns={mean} p50={} p95={}",
                samples[250], samples[475]);
        }
    }
}
