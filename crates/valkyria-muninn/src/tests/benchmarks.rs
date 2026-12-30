use super::*;

#[test]
#[ignore]
fn bench_live_gameplay_frame_breakdown() {
    let jar_path = crate::test_assets::client_jar();
    let snapshot = valkyria_assets::reload_snapshot::build_resource_reload_snapshot(
        jar_path,
        &[],
        None,
        "en_US",
        4,
    )
    .expect("load snapshot");
    set_active_biome_colormaps(Some(snapshot.biome_colormaps.clone()));
    let mut session = GameSession::connect(
        "127.0.0.1",
        25566,
        "BenchProfiler",
        Arc::clone(&snapshot.block_atlas),
        Arc::clone(&snapshot.item_atlas),
        Arc::clone(&snapshot.block_icon_atlas),
    )
    .expect("connect to live 127.0.0.1:25566 server");
    session.on_resources_reloaded(&snapshot);

    let mut world = ClientWorld::new();
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        session.pump_packets(&mut world);
        if session.spawned && world.chunks.len() >= 100 {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    // Pump another 300ms so entities & tile entities finish spawning
    let settle = Instant::now() + Duration::from_millis(300);
    while Instant::now() < settle {
        session.pump_packets(&mut world);
        std::thread::sleep(Duration::from_millis(10));
    }
    eprintln!(
        "LIVE_ARENA_LOADED: spawned={} chunks={} entities={} tile_entities={} pos=({:.1},{:.1},{:.1})",
        session.spawned,
        world.chunks.len(),
        session.entities.len(),
        session.tile_entities.len(),
        session.physics.pos_x,
        session.physics.pos_y,
        session.physics.pos_z,
    );

    let resources = RenderResources::from_reload_snapshot(&snapshot, None);
    let mut renderer = valkyria_render::HeadlessRenderer::new(1920, 1080, resources);
    renderer.mesh_and_upload_world(&world, valkyria_render::mesher::MesherOptions::default());

    let mut input = FrameInput::default();
    input.display_width = 1920;
    input.display_height = 1080;
    input.camera_right = [1.0, 0.0, 0.0];
    input.camera_up = [0.0, 1.0, 0.0];
    let mut state = SessionInputState::default();
    let kb = LiveKeyBindings::default();
    let res = ScaledResolution::new(1920, 1080, 0u8.into(), false);

    // Warmup 20 frames (both fast clouds and fancy clouds)
    let mut cam = CameraState {
        pos: [
            session.physics.pos_x,
            session.physics.pos_y + 1.62,
            session.physics.pos_z,
        ],
        yaw_rad: 0.0,
        pitch_rad: -0.1,
    };
    for _ in 0..5 {
        let ex = session.update_with_app_state(
            &mut world,
            &cam,
            &input,
            0.001,
            1000.0,
            &mut state,
            &kb,
            false,
            false,
            false,
            32,
            true,
        );
        let _ = renderer.render_rgba(
            cam.pos,
            0.0,
            -5.0,
            70.0,
            &ex,
            Some(session.current_lightmap_params()),
            [0.5 / 16.0, 15.5 / 16.0],
            &[],
        );
    }

    // Phase-by-phase CPU micro-breakdown across 300 frames (moving camera)
    let frames = 300usize;
    for fancy in [false, true] {
        session.fancy_clouds = fancy;
        let mut us_pump = 0.0f64;
        let mut us_raycast = 0.0f64;
        let mut us_audio = 0.0f64;
        let mut us_sky_fog = 0.0f64;
        let mut us_entities = 0.0f64;
        let mut us_fp = 0.0f64;
        let mut us_particles = 0.0f64;
        let mut us_sky_shadows = 0.0f64;
        let mut us_pre_overlay_tags = 0.0f64;
        let mut us_hud_state = 0.0f64;
        let mut us_screen = 0.0f64;
        let mut us_full_update = 0.0f64;
        let mut ent_batches_count = 0usize;
        let mut ent_tris_count = 0usize;
        let mut cloud_v_count = 0usize;
        let mut last_stats = valkyria_render::RenderStats {
            visible_chunks: 0,
            total_chunks: 0,
            visible_tris: 0,
        };

        for f in 0..frames {
            let yaw = (f as f32) * 1.2;
            let pitch = -5.0f32;
            cam.yaw_rad = yaw.to_radians();
            let eye = [
                session.physics.pos_x,
                session.physics.pos_y + 1.62,
                session.physics.pos_z,
            ];

            let t0 = Instant::now();
            let _ = session.pump_packets(&mut world);
            us_pump += t0.elapsed().as_secs_f64() * 1e6;

            let t1 = Instant::now();
            let (bh, eh) = session.raycast_target(&world, eye, yaw, pitch);
            us_raycast += t1.elapsed().as_secs_f64() * 1e6;

            let t2 = Instant::now();
            session.audio.update_listener(eye, yaw, pitch);
            us_audio += t2.elapsed().as_secs_f64() * 1e6;

            let t3 = Instant::now();
            let sky = session.current_sky_for_view(&world, eye, yaw, pitch, 32, 0.5);
            us_sky_fog += t3.elapsed().as_secs_f64() * 1e6;

            let frustum = crate::session::EntityCullFrustum::from_mc_camera(
                eye,
                yaw,
                pitch,
                70.0,
                16.0 / 9.0,
            );
            let t4 = Instant::now();
            let mut bench_gpu_boxes = Vec::with_capacity(256);
            let mut bench_gpu_glint = Vec::with_capacity(128);
            let mut bench_gpu_trans = Vec::new();
            let mut bench_gpu_keys = Vec::with_capacity(64);
            let mut bench_db_uvs = Vec::with_capacity(16);
            let mut bench_db_inst = Vec::with_capacity(64);
            let mut bench_db_glint = Vec::new();
            let mut bench_ext_snap = None;
            let mut bench_ext_draws = Vec::new();
            let mut bench_ext_insts = Vec::new();
            let mut bench_gb = crate::session::GpuEntityBoxOut {
                opaque: &mut bench_gpu_boxes,
                glint_armor: &mut bench_gpu_glint,
                translucent: &mut bench_gpu_trans,
                skin_keys: &mut bench_gpu_keys,
                dropped_block_uvs: &mut bench_db_uvs,
                dropped_blocks: &mut bench_db_inst,
                dropped_block_glint: &mut bench_db_glint,
                extruded_mesh_snapshot: &mut bench_ext_snap,
                extruded_draws: &mut bench_ext_draws,
                extruded_instances: &mut bench_ext_insts,
                retained_lit_entities: None,
                retained_entity_boxes: None,
            };
            let eb = session.build_lit_entity_batches_culled_with_gpu_boxes(
                &world,
                0.5,
                false,
                yaw,
                pitch,
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                Some(&frustum),
                Some(&mut bench_gb),
            );
            us_entities += t4.elapsed().as_secs_f64() * 1e6;
            ent_batches_count = eb.len();
            ent_tris_count = eb.iter().map(|b| b.indices.len() / 3).sum::<usize>()
                + (bench_gpu_boxes.len() + bench_gpu_glint.len() + bench_gpu_trans.len()) * 12;

            let t5 = Instant::now();
            let _fp = session.build_first_person_pass(0.5, yaw, pitch);
            us_fp += t5.elapsed().as_secs_f64() * 1e6;

            let t6 = Instant::now();
            let mut pv = Vec::new();
            let mut pi = Vec::new();
            let mut pv2 = Vec::new();
            let mut pi2 = Vec::new();
            let mut pv3 = Vec::new();
            let mut pi3 = Vec::new();
            let mut pv4 = Vec::new();
            let mut pi4 = Vec::new();
            let mut pv5 = Vec::new();
            let mut pi5 = Vec::new();
            session.build_all_particles_into(
                &world,
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                0.5,
                &mut pv,
                &mut pi,
                &mut pv2,
                &mut pi2,
                &mut pv3,
                &mut pi3,
                &mut pv4,
                &mut pi4,
                &mut pv5,
                &mut pi5,
            );
            us_particles += t6.elapsed().as_secs_f64() * 1e6;

            let t7 = Instant::now();
            let ss = session.build_textured_sky_and_shadows(
                &world,
                [eye[0] as f32, eye[1] as f32, eye[2] as f32],
                &sky,
                0.5,
                false,
                true,
                32,
            );
            us_sky_shadows += t7.elapsed().as_secs_f64() * 1e6;
            cloud_v_count = ss.cloud_verts.len();

            let t8 = Instant::now();
            let _ = session.build_pre_hud_batches(&world, res, eye, 0.5);
            let _ = session.build_overlay_batches(res, false, false, 0.5);
            let _ = session.build_gpu_nametag_frame(&world, res, eye, eh, 0.5);
            us_pre_overlay_tags += t8.elapsed().as_secs_f64() * 1e6;

            let t9 = Instant::now();
            let _hud = session.build_vanilla_hud_state_ex(
                Some(&world),
                0.5,
                false,
                false,
                eh,
                bh.as_ref().map(|b| b.pos),
            );
            us_hud_state += t9.elapsed().as_secs_f64() * 1e6;

            let t10 = Instant::now();
            let _ = session.build_screen_batches_with_post_doll(res, 0.0, 0.0);
            us_screen += t10.elapsed().as_secs_f64() * 1e6;

            // Now time the REAL full update_with_app_state end-to-end!
            let tu = Instant::now();
            let extras = session.update_with_app_state(
                &mut world,
                &cam,
                &input,
                0.001,
                1000.0,
                &mut state,
                &kb,
                false,
                false,
                false,
                32,
                true,
            );
            us_full_update += tu.elapsed().as_secs_f64() * 1e6;

            if f == frames - 1 {
                if let Ok((st, _)) = renderer.render_rgba(
                    cam.pos,
                    yaw,
                    pitch,
                    70.0,
                    &extras,
                    Some(session.current_lightmap_params()),
                    [0.5 / 16.0, 15.5 / 16.0],
                    &[],
                ) {
                    last_stats = st;
                }
            }
        }

        let d = frames as f64;
        eprintln!(
            "=== LIVE_PROFILE fancy_clouds={} (1080p, chunks={}/{}, vis_tris={}, ents={}, TEs={}, batches={}, ent_tris={}, cloud_verts={}) ===",
            fancy,
            last_stats.visible_chunks,
            world.chunks.len(),
            last_stats.visible_tris,
            session.entities.len(),
            session.tile_entities.len(),
            ent_batches_count,
            ent_tris_count,
            cloud_v_count,
        );
        eprintln!(
            "  CPU_PHASES (us): pump={:.1} raycast={:.1} audio={:.1} sky_fog={:.1} entities={:.1} fp={:.1} particles={:.1} sky_shadows={:.1} pre_ov_tags={:.1} hud_state={:.1} screen={:.1}",
            us_pump / d,
            us_raycast / d,
            us_audio / d,
            us_sky_fog / d,
            us_entities / d,
            us_fp / d,
            us_particles / d,
            us_sky_shadows / d,
            us_pre_overlay_tags / d,
            us_hud_state / d,
            us_screen / d,
        );
        eprintln!(
            "  CPU_FULL_UPDATE: {:.1} us/frame (theoretical CPU ceiling {:.0} FPS)",
            us_full_update / d,
            1e6 / (us_full_update / d),
        );
    }
}

#[test]
#[ignore = "Vulkan offscreen frame throughput and submission pacing"]
fn bench_fps_stress_matrix() {
    use valkyria_core::BlockPos;
    use valkyria_entities::{
        EntityKind,
        living_state::{MetadataEntry, MetadataValue},
    };
    use valkyria_protocol::{ItemStack, LoginInfo, ProtocolClient};
    use valkyria_world::tile_entity_store::TileEntityData;

    let jar_path = std::env::var_os("VALK_BENCH_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::test_assets::client_jar().to_path_buf());
    let snapshot = valkyria_assets::reload_snapshot::build_resource_reload_snapshot(
        &jar_path,
        &[],
        None,
        "en_US",
        4,
    )
    .expect("load vanilla snapshot");
    set_active_biome_colormaps(Some(snapshot.biome_colormaps.clone()));

    // Showcase hills at (8, 8) hide the entire lobby from the old Y=68.62 camera.
    // Level the plaza at the spawn height used by the fixtures, keeping distant terrain.
    let bench_world = |radius| {
        use valkyria_world::blocks;
        let mut world = ClientWorld::generate_showcase(radius);
        for z in 1..=49 {
            for x in -18..=34 {
                for y in 55..65 {
                    world.set_block(x, y, z, blocks::STONE);
                }
                world.set_block(x, 65, z, blocks::GRASS);
                for y in 66..=85 {
                    world.set_block(x, y, z, blocks::AIR);
                }
            }
        }
        assert_eq!(world.get_block(8, 68, 8), blocks::AIR);
        world
    };

    let make_session = || {
        let (client, _s2c, _c2s, _conn) = ProtocolClient::in_memory_pair();
        let info = LoginInfo {
            uuid: "00000000-0000-3000-8000-000000000001".to_owned(),
            username: "BenchRunner".to_owned(),
        };
        let mut session = GameSession::connect_with_client(
            "127.0.0.1",
            25565,
            client,
            info,
            Arc::clone(&snapshot.block_atlas),
            Arc::clone(&snapshot.item_atlas),
            Arc::clone(&snapshot.block_icon_atlas),
        )
        .expect("in-memory session");
        session.on_resources_reloaded(&snapshot);
        session.spawned = true;
        session.self_entity_id = 1;
        session.physics.pos_x = 8.0;
        session.physics.pos_y = 66.0;
        session.physics.pos_z = 8.0;
        session.physics.prev_pos_x = 8.0;
        session.physics.prev_pos_y = 66.0;
        session.physics.prev_pos_z = 8.0;
        session.gamemode = 1;
        session
    };

    let make_enchanted_stack = |item_id: i16| {
        let mut ench_tag = valkyria_nbt::NbtCompound::new();
        ench_tag.insert("id", valkyria_nbt::NbtTag::Short(0));
        ench_tag.insert("lvl", valkyria_nbt::NbtTag::Short(4));
        let mut root = valkyria_nbt::NbtCompound::new();
        root.insert(
            "ench",
            valkyria_nbt::NbtTag::List(vec![valkyria_nbt::NbtTag::Compound(ench_tag)]),
        );
        ItemStack {
            item_id,
            count: 1,
            damage: 0,
            nbt: Some(root),
        }
    };

    let modern_font = valkyria_ui::modern_font::ModernFontAtlas::try_load_bundled().map(Arc::new);
    let bench_filter = std::env::var("VALKYRIA_BENCH_FILTER").ok();
    let bench_wgpu = std::env::var("VALK_BENCH_WGPU").is_ok_and(|v| v == "1");
    // Keep GPU submission uncapped while varying the amount of simulation
    // between frames. The original 240 Hz camera path is the default.
    let sim_hz = std::env::var("VALK_BENCH_HZ").ok()
        .and_then(|v| v.parse::<u32>().ok()).unwrap_or(240).clamp(20, 1000);
    eprintln!("VALK_BENCH_SIM_HZ {sim_hz}");
    let selected = |name: &str| bench_filter.as_deref().is_none_or(|f|
        f.split(',').any(|tok| name.contains(tok.trim())));
    // Skip expensive world setup when every filter token is a scenario prefix.
    let group = |prefixes: &[&str]| bench_filter.as_deref().is_none_or(|f| f.split(',').any(|tok| {
        let tok = tok.trim();
        let Some((id, _)) = tok.split_once('_') else { return true };
        !id.starts_with('S') || !id[1..].bytes().all(|b| b.is_ascii_digit()) || prefixes.contains(&id)
    }));
    let run_scenario = |name: &str,
                        w: u32,
                        h: u32,
                        frames: usize,
                        rotate: bool,
                        world: &mut ClientWorld,
                        session: &mut GameSession,
                        renderer: &mut valkyria_render::HeadlessRenderer| {
        if !selected(name) {
            return;
        }
        let daylight = name.starts_with("S30_") || name.starts_with("S31_");
        let flight = name.starts_with("S23_") || name.starts_with("S27_") || daylight;
        if daylight {
            // Same flight after 30 seconds in open daylight. Advance only
            // the normal 20 Hz eye adaptation, outside the measured interval.
            let light = session.player_eye_light_brightness(world, [8.0, 81.62, 8.0]);
            assert_eq!(light, 1.0);
            for _ in 0..600 {
                session.prev_vignette_brightness = valkyria_ui::tab_and_overlays::update_vignette_brightness(
                    session.prev_vignette_brightness, light,
                );
            }
        }
        let altitude = if name.starts_with("S3_") || name.starts_with("S4_") || name.starts_with("S6_") || flight {
            80.0
        } else {
            66.0
        };
        // Isolate successive cases sharing a session (including the portal stress test).
        session.physics.motion_y = 0.0;
        session.physics.allow_flying = altitude > 66.0;
        session.physics.is_flying = altitude > 66.0;
        session.physics.on_ground = altitude == 66.0;
        session.physics.pos_y = altitude;
        session.physics.prev_pos_y = altitude;
        let mut input = FrameInput::default();
        input.display_width = w;
        input.display_height = h;
        input.camera_right = [1.0, 0.0, 0.0];
        input.camera_up = [0.0, 1.0, 0.0];
        let mut state = SessionInputState::default();
        let edit = name.starts_with("S24_") || name.starts_with("S25_");
        let moving = edit || flight || name.starts_with("S21_") || name.starts_with("S22_")
            || name.starts_with("S28_") || name.starts_with("S29_");
        let cursor = name.starts_with("S26_");
        let hz = if edit { 240 } else { sim_hz };
        let overlay = name.contains("_VALK_") || moving;
        let delta = if moving || cursor { 1.0 / hz as f32 } else { 0.0001 };
        if overlay {
            state.overlay_enabled_for_app = true;
            state.modern_font = modern_font.clone();
            if name.starts_with("S20_") {
                state.overlay.store.prefs.menu_style = valkyria_ui::overlay_state::MenuStyle::Minecraft;
                state.overlay.open_menu();
            } else if name.starts_with("S18_") || cursor {
                state.overlay.open_menu();
            } else if name.starts_with("S19_") {
                state.overlay.enter_editor();
            }
        }
        let kb = LiveKeyBindings::default();
        let (base_yaw_rad, base_pitch_rad) =
            valkyria_render::mc_yaw_pitch_to_camera(0.0, 16.0);
        input.yaw_rad = base_yaw_rad;
        input.pitch_rad = base_pitch_rad;
        let mut cam = CameraState {
            pos: [8.0, altitude + 1.62, 8.0],
            yaw_rad: base_yaw_rad,
            pitch_rad: base_pitch_rad,
        };
        let mut extras = valkyria_render::FrameExtras::default();
        renderer.set_fixed_time_ms(Some(42000));
        if bench_wgpu {
            assert!(!renderer.has_vk_fast(), "wgpu benchmark requires VALKYRIA_VK_FAST=0");
            eprintln!("FALLBACK {}", renderer.backend_name());
        } else {
            assert!(renderer.has_vk_fast(), "Vulkan fast path required");
        }
        eprintln!("BENCH_DEVICE {}", renderer.adapter_name());
        let frames = frames * std::env::var("VALK_BENCH_LOOPS").ok()
            .and_then(|s| s.parse::<usize>().ok()).unwrap_or(1).clamp(1, 50);
        // Keep the angular trajectory identical when increasing the frame count.
        let yaw = |f: usize| {
            if moving {
                (f as f32 * std::f32::consts::TAU / (2 * hz) as f32).sin() * if flight { 45.0 } else { 18.0 }
            } else if rotate {
                (f % 200) as f32 * 0.45
            } else {
                0.0
            }
        };
        for warm in 0..32 {
            extras.clear_for_reuse();
            session.update_with_app_state_into(
                world, &cam, &input, if overlay { 0.016 } else { 0.0001 },
                10000.0, &mut state, &kb, false, false, false, 32, true, &mut extras,
            );
            if overlay && warm == 0 && let Some(font) = modern_font.as_ref() {
                let (width, height) = font.dimensions();
                extras.keyed_ui_icon_uploads.push((
                    valkyria_ui::modern_font::PINNED_MODERN_FONT_ATLAS_KEY,
                    width, height, font.rgba().to_vec(),
                ));
            }
            let _ = renderer.render_vk_fast_bench(
                cam.pos,
                0.0,
                16.0,
                70.0,
                &extras,
                Some(session.current_lightmap_params()),
                [12.5 / 16.0, 15.5 / 16.0],
                &[],
            );
        }
        renderer.wait_vk_idle();

        let mut cpu_total_us = 0.0f64;
        let mut gpu_total_us = 0.0f64;
        let mut sum_phys = 0.0f64;
        let mut sum_ents = 0.0f64;
        let mut sum_fp_part = 0.0f64;
        let mut sum_sky_sh = 0.0f64;
        let mut sum_tags = 0.0f64;
        let mut sum_hud_ov = 0.0f64;
        let mut sum_upl = 0.0f64;
        let mut sum_cull = 0.0f64;
        let mut sum_sync = 0.0f64;
        let mut sum_wait = 0.0f64;
        let mut sum_enc = 0.0f64;
        let mut last_lit_draws = 0u32;
        let mut last_lit_tris = 0u32;
        let mut last_gpu_boxes = 0u32;
        let mut last_vis_chunks = 0usize;
        let mut last_vis_tris = 0u64;

        let mut frame_us = Vec::with_capacity(frames);
        let mut edited_frames = Vec::new();
        let mut edit_cull = Vec::new();
        let mut edit_mesh = Vec::new();
        let started = Instant::now();
        let mut previous = started;
        for f in 0..frames {
            // 20 block updates/sec on a 240 Hz camera path. S24 changes
            // material, S25 places and removes a tower across section layers.
            let edited = edit && f % 12 == 0;
            if edited {
                let t = Instant::now();
                let phase = f / 12;
                if name.starts_with("S24_") {
                    let state = if phase % 2 == 0 { 1 << 4 } else { 3 << 4 };
                    for x in 3..=12 {
                        world.apply_block_change(x, 65, 12, state);
                    }
                } else {
                    let height = 66 + (phase / 2 % 30) as i32;
                    let state = if phase % 2 == 0 { 1 << 4 } else { 0 };
                    world.apply_block_change(8, height, 12, state);
                }
                let uploaded = renderer.sync_world_chunks(world, valkyria_render::mesher::MesherOptions {
                    greedy_enabled: true, ..Default::default()
                });
                assert_eq!(uploaded, 1);
                edit_mesh.push(t.elapsed().as_micros());
            }
            // The same repeatable two-second camera path drives visibility and game state.
            if moving {
                let t = f as f64 * std::f64::consts::TAU / (2 * hz) as f64;
                let x = 8.0 + t.sin() * if flight { 18.0 } else { 1.4 };
                let z = 8.0 + (1.0 - t.cos()) * if flight { 25.0 } else { 1.2 };
                session.physics.pos_x = x;
                session.physics.prev_pos_x = x;
                session.physics.pos_z = z;
                session.physics.prev_pos_z = z;
                cam.pos = [x, altitude + 1.62, z];
            }
            if cursor {
                let t = f as f32 * std::f32::consts::TAU / (2 * hz) as f32;
                input.mouse_x_px = 1020.0 + 520.0 * t.sin();
                input.mouse_y_px = 550.0 + 220.0 * (t * 2.0).sin();
            }
            let yaw_deg = yaw(f);
            let (yr, pr) = valkyria_render::mc_yaw_pitch_to_camera(yaw_deg, 16.0);
            cam.yaw_rad = yr;
            cam.pitch_rad = pr;
            input.yaw_rad = yr;
            input.pitch_rad = pr;
            extras.clear_for_reuse();
            let t0 = Instant::now();
            session.update_with_app_state_into(
                world, &cam, &input, delta, if moving || cursor { hz as f32 } else { 10000.0 }, &mut state, &kb, false, false, false,
                32, true, &mut extras,
            );
            cpu_total_us += t0.elapsed().as_secs_f64() * 1e6;
            if let Some(c) = extras.perf_cpu {
                sum_phys += c.phys_ns as f64 / 1000.0;
                sum_ents += c.ents_ns as f64 / 1000.0;
                sum_fp_part += c.fp_part_ns as f64 / 1000.0;
                sum_sky_sh += c.sky_sh_ns as f64 / 1000.0;
                sum_tags += c.tags_ns as f64 / 1000.0;
                sum_hud_ov += c.hud_ov_ns as f64 / 1000.0;
            }
            let t1 = Instant::now();
            let st = renderer.render_vk_fast_bench(
                cam.pos,
                yaw_deg,
                16.0,
                70.0,
                &extras,
                Some(session.current_lightmap_params()),
                [12.5 / 16.0, 15.5 / 16.0],
                &[],
            );
            gpu_total_us += t1.elapsed().as_secs_f64() * 1e6;
            let (u, cu, sy, wa, en, ld, lt, gb) = renderer.last_gpu_perf_us();
            sum_upl += u;
            sum_cull += cu;
            sum_sync += sy;
            sum_wait += wa;
            sum_enc += en;
            last_lit_draws = ld;
            last_lit_tris = lt;
            last_gpu_boxes = gb;
            last_vis_chunks = st.visible_chunks;
            last_vis_tris = st.visible_tris;
            let now = Instant::now();
            let us = (now - previous).as_secs_f64() * 1e6;
            if edited {
                edit_cull.push(cu);
                edited_frames.push(us);
            }
            frame_us.push(us);
            previous = now;
        }
        // Submission intervals measure pacing. Overall throughput includes the final queue drain.
        renderer.wait_vk_idle();
        let elapsed = started.elapsed().as_secs_f64();
        if edit {
            edited_frames.sort_unstable_by(f64::total_cmp);
            edit_cull.sort_unstable_by(f64::total_cmp);
            edit_mesh.sort_unstable();
            let n = edited_frames.len();
            let p = (95 * n).div_ceil(100) - 1;
            eprintln!("EDIT {name} n={n} mesh50={} mesh95={} cull50={:.2} cull95={:.2} frame50={:.2} frame95={:.2}",
                edit_mesh[n / 2], edit_mesh[p], edit_cull[n / 2], edit_cull[p], edited_frames[n / 2], edited_frames[p]);
        }
        let d = frames as f64;
        frame_us.sort_unstable_by(f64::total_cmp);
        let pct = |n: usize| frame_us[(frames * n).div_ceil(100) - 1];
        eprintln!(
            "VALK_FRAME {name} frames={frames} elapsed_s={elapsed:.7} fps={:.3} mean_us={:.3} p50_us={:.3} p95_us={:.3} p99_us={:.3} max_us={:.3}",
            d / elapsed, elapsed * 1e6 / d, pct(50), pct(95), pct(99), pct(100),
        );
        if let Some(dir) = std::env::var_os("VALK_BENCH_CAPTURES") {
            let capture = if bench_wgpu {
                valkyria_render::headless::HeadlessRenderer::render_rgba
            } else {
                valkyria_render::headless::HeadlessRenderer::render_vk_fast_rgba
            };
            let (_, rgba) = capture(
                renderer, cam.pos, yaw(frames - 1), 16.0, 70.0, &extras,
                Some(session.current_lightmap_params()), [12.5 / 16.0, 15.5 / 16.0], &[],
            ).expect("read benchmark output");
            image::save_buffer(PathBuf::from(dir).join(format!("{name}.png")),
                &rgba, w, h, image::ColorType::Rgba8).expect("save benchmark capture");
        }
        let cpu_avg = cpu_total_us / d;
        let gpu_avg = gpu_total_us / d;
        let pipe_us = elapsed * 1e6 / d;
        eprintln!(
            "STRESS [{}] ({}x{}, chunks={}/{}, vis_tris={}, ents={}, TEs={}, gpu_boxes={}, lit_draws={}, lit_tris={}):\n  CPU={:.1}us ({:.0} FPS) [phys={:.1} ents={:.1} fp_part={:.1} sky_sh={:.1} tags={:.1} hud_ov={:.1}]\n  RENDER_CALL={:.1}us ({:.0} FPS) [upl={:.1} cull={:.1} sync={:.1} wait={:.1} enc={:.1}] | WALL={:.1}us ({:.0} FPS)",
            name,
            w,
            h,
            last_vis_chunks,
            world.chunks.len(),
            last_vis_tris,
            session.entities.len(),
            session.tile_entities.len(),
            last_gpu_boxes,
            last_lit_draws,
            last_lit_tris,
            cpu_avg,
            1e6 / cpu_avg.max(0.1),
            sum_phys / d,
            sum_ents / d,
            sum_fp_part / d,
            sum_sky_sh / d,
            sum_tags / d,
            sum_hud_ov / d,
            gpu_avg,
            1e6 / gpu_avg.max(0.1),
            sum_upl / d,
            sum_cull / d,
            sum_sync / d,
            sum_wait / d,
            sum_enc / d,
            pipe_us,
            1e6 / pipe_us.max(0.1),
        );
    };

    // Match the normal game path. Pack scenarios below keep their non-greedy layout.
    let mesh_options = valkyria_render::mesher::MesherOptions {
        greedy_enabled: std::env::var_os("VALK_BENCH_LEGACY_MESH").is_none(),
        ..Default::default()
    };
    eprintln!("VALK_BENCH_MESH greedy={}", mesh_options.greedy_enabled);
    // Explicitly selected because the 65x65 grid is expensive to create.
    if bench_filter.as_deref().is_some_and(|f| f.contains("S24_") || f.contains("S25_")) {
        let radius = std::env::var("VALK_EDIT_RADIUS").ok()
            .and_then(|v| v.parse::<i32>().ok()).unwrap_or(16).clamp(2, 32);
        let mut world = bench_world(radius);
        let resources = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut renderer = valkyria_render::HeadlessRenderer::new(1920,1080,resources);
        renderer.mesh_and_upload_world(&world,mesh_options);
        world.take_dirty_chunks();
        for name in ["S24_MATERIAL_EDIT", "S25_SECTION_EDIT"] {
            run_scenario(name,1920,1080,960,true,&mut world,&mut make_session(),&mut renderer);
        }
    }

    // A smaller, independent flight for integrated GPUs. Keep the same
    // camera and simulation as S23, with 8 chunks of residency at 720p.
    if selected("S27_TERRAIN_FLIGHT_720P") || selected("S30_DAYLIGHT_FLIGHT_720P") {
        let mut world = bench_world(8);
        let resources = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut renderer = valkyria_render::HeadlessRenderer::new(1280,720,resources);
        renderer.mesh_and_upload_world(&world,mesh_options);
        run_scenario("S27_TERRAIN_FLIGHT_720P",1280,720,480,true,
            &mut world,&mut make_session(),&mut renderer);
        run_scenario("S30_DAYLIGHT_FLIGHT_720P",1280,720,480,true,
            &mut world,&mut make_session(),&mut renderer);
    }

    // Same sightline before and after a courtyard wall is built. Keep both
    // fixtures in the matrix so a gain behind cover cannot hide an open cost.
    if group(&["S28", "S29"]) {
        let mut world = bench_world(8);
        for z in (36i32..126).step_by(4) {
            for x in (-102..118).step_by(4) {
                let top = 72 + (x * 3 + z * 5).rem_euclid(11);
                for y in 64..=top {
                    let state = if y > top - 4 { 18 << 4 } else { 17 << 4 };
                    world.set_block(x, y, z, state);
                }
            }
        }
        for (name, state) in [
            ("S29_OPEN_COURTYARD_720P", valkyria_world::blocks::AIR),
            ("S28_COVERED_COURTYARD_720P", valkyria_world::blocks::COBBLESTONE),
        ] {
            if !selected(name) { continue; }
            for x in 1..=14 {
                for y in 66..=79 {
                    world.set_block(x, y, 13, state);
                }
            }
            let resources = RenderResources::from_reload_snapshot(&snapshot, None);
            let mut renderer = valkyria_render::HeadlessRenderer::new(1280,720,resources);
            renderer.mesh_and_upload_world(&world,mesh_options);
            run_scenario(name,1280,720,480,true,&mut world,&mut make_session(),&mut renderer);
        }
    }

    // S1 exercises a hub with 480 entities.
    if group(&["S1", "S22"]) {
        let mut world = bench_world(8); // 289 chunks
        let mut session = make_session();
        let mut next_id = 100i32;
        // 60 players w/ enchanted diamond armor & diamond sword
        for i in 0..60 {
            let id = next_id;
            next_id += 1;
            let gx = 8.0 + ((i % 12) as f64 - 6.0) * 2.2;
            let gz = 14.0 + (i / 12) as f64 * 2.5;
            let mut uuid = [0u8; 16];
            uuid[0] = (i + 1) as u8;
            uuid[15] = 0x42;
            session.entities.spawn_player(
                id,
                uuid,
                format!("HubPlayer{i}"),
                (gx * 32.0) as i32,
                (66.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
            );
            session
                .extended_entities
                .set_equipment(id, 0, Some(make_enchanted_stack(276)));
            session
                .extended_entities
                .set_equipment(id, 1, Some(make_enchanted_stack(313)));
            session
                .extended_entities
                .set_equipment(id, 2, Some(make_enchanted_stack(312)));
            session
                .extended_entities
                .set_equipment(id, 3, Some(make_enchanted_stack(311)));
            session
                .extended_entities
                .set_equipment(id, 4, Some(make_enchanted_stack(310)));
        }
        // 250 invisible hologram ArmorStands
        for i in 0..250 {
            let id = next_id;
            next_id += 1;
            let gx = 8.0 + ((i % 25) as f64 - 12.0) * 1.4;
            let gz = 13.0 + (i / 25) as f64 * 1.5;
            let ent = session.entities.spawn_object(
                id,
                78,
                (gx * 32.0) as i32,
                (68.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
                0,
                0,
                0,
            );
            ent.invisible = true;
            if i < 30 {
                ent.custom_name = Some(format!("§e§lHologram Line {i}"));
                ent.custom_name_visible = true;
            }
        }
        // 50 visible ArmorStands w/ skull & armor
        for i in 0..50 {
            let id = next_id;
            next_id += 1;
            let gx = 8.0 + ((i % 10) as f64 - 5.0) * 2.5;
            let gz = 18.0 + (i / 10) as f64 * 2.2;
            session.entities.spawn_object(
                id,
                78,
                (gx * 32.0) as i32,
                (66.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
                0,
                0,
                0,
            );
            session.extended_entities.set_equipment(
                id,
                4,
                Some(ItemStack {
                    item_id: 397,
                    count: 1,
                    damage: 3,
                    nbt: None,
                }),
            );
        }
        // 40 ItemFrames w/ maps/items
        for i in 0..40 {
            let id = next_id;
            next_id += 1;
            let gx = 2.0 + (i % 10) as f64;
            let gy = 67.0 + (i / 10) as f64;
            let gz = 20.0;
            session.entities.spawn_object_with_data(
                id,
                71,
                (gx * 32.0) as i32,
                (gy * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
                0,
                0,
                0,
                0,
            );
            let frame_item = ItemStack {
                item_id: if i < 20 { 358 } else { 276 },
                count: 1,
                damage: (i % 15) as i16,
                nbt: None,
            };
            session.extended_entities.apply_metadata_with_kind(
                id,
                &EntityKind::Object(71),
                &[MetadataEntry {
                    index: 8,
                    value: MetadataValue::ItemStack(Some(frame_item)),
                }],
            );
        }
        // 80 vanilla lobby mobs / pets (Zombie, Skeleton, Creeper, Spider, Pig, Cow, Sheep, Villager, IronGolem)
        let mob_ids: [u8; 9] = [54, 51, 50, 52, 90, 92, 91, 120, 99];
        for i in 0..80 {
            let id = next_id;
            next_id += 1;
            let gx = 8.0 + ((i % 16) as f64 - 8.0) * 1.9;
            let gz = 15.0 + (i / 16) as f64 * 2.5;
            session.entities.spawn_mob(
                id,
                mob_ids[i % mob_ids.len()],
                (gx * 32.0) as i32,
                (66.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
                0,
                0,
                0,
                0,
            );
        }
        // 47 TileEntities (Chests, Signs, Skulls, Banners)
        for i in 0..47i32 {
            let bp = BlockPos::new((i % 12) + 2, 66, 15 + (i / 12) * 2);
            match i % 4 {
                0 => {
                    world.set_block(bp.x, bp.y, bp.z, (54 << 4) | 2);
                    session
                        .tile_entities
                        .insert(bp, TileEntityData::from_block_id(54).unwrap());
                }
                1 => {
                    world.set_block(bp.x, bp.y, bp.z, (63 << 4) | 8);
                    session.tile_entities.insert(
                        bp,
                        TileEntityData::Sign {
                            lines: [
                                "BlocksMC".to_owned(),
                                format!("Portal #{i}"),
                                "Click to Join".to_owned(),
                                "1,234 Online".to_owned(),
                            ],
                        },
                    );
                }
                2 => {
                    world.set_block(bp.x, bp.y, bp.z, (144 << 4) | 1);
                    session.tile_entities.insert(
                        bp,
                        TileEntityData::Skull {
                            skull_type: 3,
                            rotation: (i & 15) as u8,
                            owner_name: None,
                            owner_id: None,
                            owner_textures_b64: None,
                        },
                    );
                }
                _ => {
                    world.set_block(bp.x, bp.y, bp.z, (176 << 4) | 8);
                    session.tile_entities.insert(
                        bp,
                        TileEntityData::Banner {
                            base_color: (i % 16) as u8,
                            patterns: vec![("bs".to_owned(), 15), ("ts".to_owned(), 4)],
                        },
                    );
                }
            }
        }
        let resources = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut r720 = valkyria_render::HeadlessRenderer::new(1280, 720, resources);
        r720.mesh_and_upload_world(&world, mesh_options);
        run_scenario("S1_480_HUB_STILL", 1280, 720, 200, false, &mut world, &mut session, &mut r720);
        run_scenario("S1_480_HUB_ROTATE", 1280, 720, 200, true, &mut world, &mut session, &mut r720);
        run_scenario("S22_HUB_WALK_720P", 1280, 720, 480, true, &mut world, &mut session, &mut r720);
    }

    // S2 combines 1,750 dropped TNT blocks with 600 explosion particles.
    if group(&["S2"]) {
        let mut world = bench_world(6); // 169 chunks
        let mut session = make_session();
        let block_ids: [i16; 8] = [1, 2, 3, 4, 5, 12, 13, 17];
        let flat_ids: [i16; 4] = [263, 264, 265, 276];
        for i in 0..1750i32 {
            let id = 2000 + i;
            let gx = 8.0 + ((i % 35) as f64 - 17.0) * 0.35;
            let gz = 14.0 + (i / 35) as f64 * 0.35;
            session.entities.spawn_object(
                id,
                2,
                (gx * 32.0) as i32,
                (66.2 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
                0,
                0,
                0,
            );
            let stack = if i < 1500 {
                ItemStack {
                    item_id: block_ids[(i as usize) % block_ids.len()],
                    count: ((i % 5) + 1) as u8,
                    damage: 0,
                    nbt: None,
                }
            } else if i < 1700 {
                ItemStack {
                    item_id: flat_ids[(i as usize) % flat_ids.len()],
                    count: 1,
                    damage: 0,
                    nbt: None,
                }
            } else {
                make_enchanted_stack(276)
            };
            session.extended_entities.apply_metadata_with_kind(
                id,
                &EntityKind::Item,
                &[MetadataEntry {
                    index: 10,
                    value: MetadataValue::ItemStack(Some(stack)),
                }],
            );
        }
        for i in 0..15 {
            let bx = 6 + (i % 5);
            let bz = 14 + (i / 5);
            session.particles.spawn_block_break(
                [bx as f32 + 0.5, 66.5, bz as f32 + 0.5],
                [0.0, 0.0, 1.0 / 16.0, 1.0 / 16.0],
                [1.0, 1.0, 1.0],
            );
        }
        let resources = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut r720 = valkyria_render::HeadlessRenderer::new(1280, 720, resources);
        r720.mesh_and_upload_world(&world, mesh_options);
        run_scenario("S2_1750_TNT_ITEMS", 1280, 720, 120, false, &mut world, &mut session, &mut r720);
    }

    // S3 rotates the camera over 1,225 chunks at a 17-chunk radius.
    if group(&["S3", "S4", "S6", "S23", "S31"]) {
        let mut world = bench_world(17); // 35x35 = 1,225 chunks!
        let mut session = make_session();
        let resources = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut r1440 = valkyria_render::HeadlessRenderer::new(2560, 1440, resources);
        r1440.mesh_and_upload_world(&world, mesh_options);
        run_scenario("S3_1225_CHUNKS_1440P_STILL", 2560, 1440, 200, false, &mut world, &mut session, &mut r1440);
        run_scenario("S3_1225_CHUNKS_1440P_ROTATE", 2560, 1440, 200, true, &mut world, &mut session, &mut r1440);
        run_scenario("S23_TERRAIN_FLIGHT_1440P", 2560, 1440, 480, true, &mut world, &mut make_session(), &mut r1440);
        run_scenario("S31_DAYLIGHT_FLIGHT_1440P", 2560, 1440, 480, true, &mut world, &mut make_session(), &mut r1440);
        // S4: F3 Open + 1440p!
        session.f3_debug_open = true;
        run_scenario("S4_1440P_F3_OPEN", 2560, 1440, 200, false, &mut world, &mut session, &mut r1440);
        session.f3_debug_open = false;
        // S6: Inventory Open + 3D Enchanted PaperDoll + PostDoll Tooltip on VkFast (1440p)!
        session.inventory.slots[5] = Some(make_enchanted_stack(310));
        session.inventory.slots[6] = Some(make_enchanted_stack(311));
        session.inventory.slots[7] = Some(make_enchanted_stack(312));
        session.inventory.slots[8] = Some(make_enchanted_stack(313));
        session.inventory.slots[36] = Some(make_enchanted_stack(276));
        session.set_screen(SessionScreen::Inventory);
        run_scenario("S6_INVENTORY_PAPERDOLL_1440P", 2560, 1440, 200, false, &mut world, &mut session, &mut r1440);
        session.set_screen(SessionScreen::None);
    }

    // S5 simulates 120 players in combat.
    if group(&["S5"]) {
        let mut world = bench_world(8);
        let mut session = make_session();
        for i in 0..120 {
            let id = 5000 + i;
            let gx = 8.0 + ((i % 15) as f64 - 7.0) * 1.8;
            let gz = 13.0 + (i / 15) as f64 * 2.0;
            let mut uuid = [0u8; 16];
            uuid[0] = (i + 10) as u8;
            uuid[1] = 0x99;
            session.entities.spawn_player(
                id,
                uuid,
                format!("PvP_{i}"),
                (gx * 32.0) as i32,
                (66.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
            );
            session
                .extended_entities
                .set_equipment(id, 0, Some(make_enchanted_stack(276)));
            session
                .extended_entities
                .set_equipment(id, 1, Some(make_enchanted_stack(313)));
            session
                .extended_entities
                .set_equipment(id, 2, Some(make_enchanted_stack(312)));
            session
                .extended_entities
                .set_equipment(id, 3, Some(make_enchanted_stack(311)));
            session
                .extended_entities
                .set_equipment(id, 4, Some(make_enchanted_stack(310)));
        }
        let resources = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut r1440 = valkyria_render::HeadlessRenderer::new(2560, 1440, resources);
        r1440.mesh_and_upload_world(&world, mesh_options);
        run_scenario("S5_120_PVP_1440P", 2560, 1440, 200, true, &mut world, &mut session, &mut r1440);
    }

    // S7 places 120 equipped armor stands, 24 banners, 100 players and 300 holograms in a hub.
    if group(&["S7", "S8"]) {
        let mut world = bench_world(8);
        let mut session = make_session();
        // 100 armored hub players
        for i in 0..100 {
            let id = 8000 + i;
            let gx = 8.0 + ((i % 20) as f64 - 9.5) * 1.6;
            let gz = 14.0 + (i / 20) as f64 * 2.0;
            let mut uuid = [0u8; 16];
            uuid[0] = (i + 1) as u8;
            uuid[1] = 0x77;
            session.entities.spawn_player(
                id,
                uuid,
                format!("HubPlayer_{i}"),
                (gx * 32.0) as i32,
                (66.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
            );
            session.extended_entities.set_equipment(id, 0, Some(make_enchanted_stack(276)));
            session.extended_entities.set_equipment(id, 4, Some(make_enchanted_stack(310)));
        }
        // Vary equipment to exercise held items, worn blocks and armor.
        for i in 0..120 {
            let id = 8200 + i;
            let gx = 8.0 + ((i % 24) as f64 - 11.5) * 1.4;
            let gz = 12.0 + (i / 24) as f64 * 2.1;
            session.entities.spawn_object(
                id,
                78,
                (gx * 32.0) as i32,
                (66.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
                0,
                0,
                0,
            );
            let held = match i % 3 {
                0 => make_enchanted_stack(276), // enchanted diamond sword
                1 => ItemStack { item_id: 261, count: 1, damage: 0, nbt: None }, // bow
                _ => ItemStack { item_id: 1, count: 1, damage: 0, nbt: None }, // 3D stone block
            };
            session.extended_entities.set_equipment(id, 0, Some(held));
            if i % 2 == 0 {
                session.extended_entities.set_equipment(
                    id,
                    4,
                    Some(ItemStack { item_id: 86, count: 1, damage: 0, nbt: None }), // carved pumpkin
                );
            } else {
                session.extended_entities.set_equipment(id, 4, Some(make_enchanted_stack(310)));
            }
        }
        // 324 floating hologram ArmorStands (invisible with custom name)
        for i in 0..324 {
            let id = 8500 + i;
            let gx = 8.0 + ((i % 27) as f64 - 13.0) * 1.2;
            let gz = 14.0 + (i / 27) as f64 * 1.5;
            session.entities.spawn_object(
                id,
                78,
                (gx * 32.0) as i32,
                (68.5 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
                0,
                0,
                0,
            );
            if let Some(ent) = session.entities.get_mut(id) {
                ent.invisible = true;
                ent.custom_name = Some(format!("§e§lBEDWARS #{i}"));
                ent.custom_name_visible = true;
            }
        }
        // 24 standing Banners
        for i in 0..24 {
            let bx = 2 + (i % 12);
            let bz = 14 + (i / 12) * 3;
            world.set_block(bx, 66, bz, (176u16 << 4) | ((i as u16) & 15));
            session.tile_entities.insert(
                valkyria_core::BlockPos::new(bx, 66, bz),
                valkyria_world::tile_entity_store::TileEntityData::Banner {
                    base_color: (i % 16) as u8,
                    patterns: Vec::new(),
                },
            );
        }
        let resources = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut r720 = valkyria_render::HeadlessRenderer::new(1280, 720, resources);
        r720.mesh_and_upload_world(&world, mesh_options);
        run_scenario("S7_BLOCKSMC_544_HUB_720P", 1280, 720, 150, false, &mut world, &mut session, &mut r720);

        // S8 adds a 54-slot server selector to the same hub.
        let mut selector = valkyria_inventory::OpenContainer::new(1, "minecraft:chest", "§6§lServer Selector", 54);
        for slot in 0..54 {
            selector.slots[slot] = Some(ItemStack {
                item_id: match slot % 4 {
                    0 => 276,
                    1 => 355,
                    2 => 368,
                    _ => 264,
                },
                count: ((slot % 16) + 1) as u8,
                damage: 0,
                nbt: None,
            });
        }
        session.set_screen(SessionScreen::from_container(selector));
        run_scenario("S8_BLOCKSMC_544_HUB_CHEST_720P", 1280, 720, 150, false, &mut world, &mut session, &mut r720);
    }

    // Current VALK interface over a real world frame, including overlay construction.
    const OVERLAYS: [&str; 5] = ["S17_VALK_HUD", "S18_VALK_MENU", "S19_VALK_EDITOR", "S20_VALK_CLASSIC", "S26_VALK_CURSOR"];
    if OVERLAYS.iter().any(|name| selected(name)) {
        let mut world = bench_world(8);
        let resources = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut renderer = valkyria_render::HeadlessRenderer::new(1920, 1080, resources);
        renderer.mesh_and_upload_world(&world, mesh_options);
        for name in OVERLAYS {
            let mut session = make_session();
            run_scenario(name, 1920, 1080, 200, false, &mut world, &mut session, &mut renderer);
        }
    }

    // S9–S11 exercise multi-pass shader packs.
    if !bench_wgpu && group(&["S9", "S10", "S11", "S12", "S13", "S14"])
        && std::env::var_os("VALK_BENCH_SKIP_PACKS").is_none()
    {
        let workspace = crate::test_dir::TestDir::new();
        let tmp_sp = workspace.path().join("fixture");
        let sp_dir = tmp_sp.join("shaderpacks");
        let cache_dir = tmp_sp.join("cache");
        let zip_path =
            valkyria_render::shaderpack::reference_pack::ensure_builtin_reference_shaderpack(
                &sp_dir,
            )
            .expect("write benchmark reference shaderpack");
        let entry = valkyria_render::shaderpack::ShaderPackEntry {
            name: valkyria_render::shaderpack::reference_pack::REFERENCE_PACK_FILENAME
                .to_string(),
            path: zip_path,
            is_zip: true,
        };

        // Compile HIGH profile (2048 shadow map + 4-tap PCF + bloom + sun shafts + waving foliage)
        let mut high_ovr = std::collections::HashMap::new();
        high_ovr.insert("SHADOW_RES".to_string(), "2048".to_string());
        high_ovr.insert("SHADOW_SAMPLES".to_string(), "4".to_string());
        high_ovr.insert("BLOOM_ENABLED".to_string(), "true".to_string());
        high_ovr.insert("GODRAYS_ENABLED".to_string(), "true".to_string());
        high_ovr.insert("WAVING_PLANTS".to_string(), "true".to_string());
        valkyria_render::shaderpack::save_pack_options(&entry, &high_ovr)
            .expect("save HIGH profile");
        let pack_high = valkyria_render::shaderpack::load_and_compile_shader_pack(
            &entry,
            0,
            Some(&cache_dir),
        )
        .expect("compile Vibrant HIGH");

        // Compile LOW profile (512 shadow map + 1-tap shadow + no bloom/godrays -> max shader FPS!)
        let mut low_ovr = std::collections::HashMap::new();
        low_ovr.insert("SHADOW_RES".to_string(), "512".to_string());
        low_ovr.insert("SHADOW_SAMPLES".to_string(), "1".to_string());
        low_ovr.insert("BLOOM_ENABLED".to_string(), "false".to_string());
        low_ovr.insert("GODRAYS_ENABLED".to_string(), "false".to_string());
        low_ovr.insert("WAVING_PLANTS".to_string(), "false".to_string());
        valkyria_render::shaderpack::save_pack_options(&entry, &low_ovr)
            .expect("save LOW profile");
        let pack_low = valkyria_render::shaderpack::load_and_compile_shader_pack(
            &entry,
            0,
            Some(&cache_dir),
        )
        .expect("compile Vibrant LOW");

        // S9: 720p + 289 chunks + Vibrant HIGH
        let mut world_720 = bench_world(8);
        let mut sess_720 = make_session();
        sess_720.shaders_active = true;
        sess_720.time_of_day = 3200;
        let res_720 = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut r720 = valkyria_render::HeadlessRenderer::new(1280, 720, res_720);
        r720.mesh_and_upload_world(
            &world_720,
            valkyria_render::mesher::MesherOptions::default(),
        );
        r720.set_shader_pack(Some(pack_high.clone()))
            .expect("install Vibrant HIGH 720p");
        run_scenario(
            "S9_OPTIFINE_SHADERS_HIGH_720P",
            1280,
            720,
            150,
            true,
            &mut world_720,
            &mut sess_720,
            &mut r720,
        );
        drop(r720);

        // S10 & S11: 1440p + 1,225 chunks (RD 17) — Vibrant HIGH vs Vibrant LOW
        let mut world_1440 = bench_world(17);
        let mut sess_1440 = make_session();
        sess_1440.shaders_active = true;
        sess_1440.time_of_day = 3200;
        let res_1440 = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut r1440 = valkyria_render::HeadlessRenderer::new(2560, 1440, res_1440);
        r1440.mesh_and_upload_world(
            &world_1440,
            valkyria_render::mesher::MesherOptions::default(),
        );
        r1440
            .set_shader_pack(Some(pack_high.clone()))
            .expect("install Vibrant HIGH 1440p");
        run_scenario(
            "S10_OPTIFINE_SHADERS_HIGH_1440P",
            2560,
            1440,
            150,
            true,
            &mut world_1440,
            &mut sess_1440,
            &mut r1440,
        );
        r1440
            .set_shader_pack(Some(pack_low))
            .expect("install Vibrant LOW 1440p");
        run_scenario(
            "S11_OPTIFINE_SHADERS_LOW_1440P",
            2560,
            1440,
            150,
            true,
            &mut world_1440,
            &mut sess_1440,
            &mut r1440,
        );

        // S12: 120 Armored Enchanted PvP Players + Dynamic Entity Shadows + Vibrant HIGH (1440p)!
        let mut world_pvp_sh = bench_world(8);
        let mut sess_pvp_sh = make_session();
        sess_pvp_sh.shaders_active = true;
        for i in 0..120 {
            let id = 9500 + i;
            let gx = 8.0 + ((i % 12) as f64 - 5.5) * 1.8;
            let gz = 14.0 + (i / 12) as f64 * 1.9;
            let mut uuid = [0u8; 16];
            uuid[0] = (i + 1) as u8;
            uuid[1] = 0x55;
            sess_pvp_sh.entities.spawn_player(
                id,
                uuid,
                format!("ShaderPvP_{i}"),
                (gx * 32.0) as i32,
                (66.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
            );
            sess_pvp_sh
                .extended_entities
                .set_equipment(id, 0, Some(make_enchanted_stack(276)));
            sess_pvp_sh
                .extended_entities
                .set_equipment(id, 1, Some(make_enchanted_stack(313)));
            sess_pvp_sh
                .extended_entities
                .set_equipment(id, 2, Some(make_enchanted_stack(312)));
            sess_pvp_sh
                .extended_entities
                .set_equipment(id, 3, Some(make_enchanted_stack(311)));
            sess_pvp_sh
                .extended_entities
                .set_equipment(id, 4, Some(make_enchanted_stack(310)));
        }
        sess_pvp_sh.time_of_day = 3200;
        let resources_pvp_sh = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut r1440_pvp = valkyria_render::HeadlessRenderer::new(2560, 1440, resources_pvp_sh);
        r1440_pvp.mesh_and_upload_world(
            &world_pvp_sh,
            valkyria_render::mesher::MesherOptions::default(),
        );
        r1440_pvp
            .set_shader_pack(Some(pack_high.clone()))
            .expect("install Vibrant HIGH S12");
        run_scenario(
            "S12_OPTIFINE_SHADERS_120_PVP_1440P",
            2560,
            1440,
            120,
            false,
            &mut world_pvp_sh,
            &mut sess_pvp_sh,
            &mut r1440_pvp,
        );
        drop(r1440_pvp);

        // S13 adds dynamic shadows and the Vibrant HIGH shader preset.
        let mut world_hub_sh = bench_world(8);
        let mut sess_hub_sh = make_session();
        sess_hub_sh.shaders_active = true;
        sess_hub_sh.time_of_day = 3200;
        for i in 0..100 {
            let id = 11000 + i;
            let gx = 8.0 + ((i % 20) as f64 - 9.5) * 1.6;
            let gz = 14.0 + (i / 20) as f64 * 2.0;
            let mut uuid = [0u8; 16];
            uuid[0] = (i + 1) as u8;
            uuid[1] = 0x77;
            sess_hub_sh.entities.spawn_player(
                id,
                uuid,
                format!("HubPlayer_{i}"),
                (gx * 32.0) as i32,
                (66.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
            );
            sess_hub_sh.extended_entities.set_equipment(id, 0, Some(make_enchanted_stack(276)));
            sess_hub_sh.extended_entities.set_equipment(id, 4, Some(make_enchanted_stack(310)));
        }
        for i in 0..120 {
            let id = 11200 + i;
            let gx = 8.0 + ((i % 24) as f64 - 11.5) * 1.4;
            let gz = 12.0 + (i / 24) as f64 * 2.1;
            sess_hub_sh.entities.spawn_object(
                id, 78,
                (gx * 32.0) as i32, (66.0 * 32.0) as i32, (gz * 32.0) as i32,
                0, 0, 0, 0, 0,
            );
            let held = match i % 3 {
                0 => make_enchanted_stack(276),
                1 => ItemStack { item_id: 261, count: 1, damage: 0, nbt: None },
                _ => ItemStack { item_id: 1, count: 1, damage: 0, nbt: None },
            };
            sess_hub_sh.extended_entities.set_equipment(id, 0, Some(held));
            if i % 2 == 0 {
                sess_hub_sh.extended_entities.set_equipment(
                    id, 4,
                    Some(ItemStack { item_id: 86, count: 1, damage: 0, nbt: None }),
                );
            } else {
                sess_hub_sh.extended_entities.set_equipment(id, 4, Some(make_enchanted_stack(310)));
            }
        }
        for i in 0..324 {
            let id = 11500 + i;
            let gx = 8.0 + ((i % 27) as f64 - 13.0) * 1.2;
            let gz = 14.0 + (i / 27) as f64 * 1.5;
            sess_hub_sh.entities.spawn_object(
                id, 78,
                (gx * 32.0) as i32, (68.5 * 32.0) as i32, (gz * 32.0) as i32,
                0, 0, 0, 0, 0,
            );
            if let Some(ent) = sess_hub_sh.entities.get_mut(id) {
                ent.invisible = true;
                ent.custom_name = Some(format!("§e§lBEDWARS #{i}"));
                ent.custom_name_visible = true;
            }
        }
        for i in 0..24 {
            let bx = 2 + (i % 12);
            let bz = 14 + (i / 12) * 3;
            world_hub_sh.set_block(bx, 66, bz, (176u16 << 4) | ((i as u16) & 15));
            sess_hub_sh.tile_entities.insert(
                valkyria_core::BlockPos::new(bx, 66, bz),
                valkyria_world::tile_entity_store::TileEntityData::Banner {
                    base_color: (i % 16) as u8,
                    patterns: Vec::new(),
                },
            );
        }
        let resources_hub_sh = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut r720_hub_sh = valkyria_render::HeadlessRenderer::new(1280, 720, resources_hub_sh);
        r720_hub_sh.mesh_and_upload_world(
            &world_hub_sh,
            valkyria_render::mesher::MesherOptions::default(),
        );
        r720_hub_sh
            .set_shader_pack(Some(pack_high.clone()))
            .expect("install Vibrant HIGH S13");
        run_scenario(
            "S13_OPTIFINE_SHADERS_544_HUB_720P",
            1280,
            720,
            120,
            false,
            &mut world_hub_sh,
            &mut sess_hub_sh,
            &mut r720_hub_sh,
        );
        drop(r720_hub_sh);

        // S14: 1,750 TNT Crater Dropped Blocks/Items + 960 Particles + Dynamic Shadows + Vibrant HIGH (720p)!
        let mut world_tnt_sh = bench_world(6);
        let mut sess_tnt_sh = make_session();
        sess_tnt_sh.shaders_active = true;
        sess_tnt_sh.time_of_day = 3200;
        let block_ids_sh = [1i16, 2, 3, 4, 5, 12, 13, 17, 18, 24, 45, 48, 49, 87, 98];
        let flat_ids_sh = [263i16, 264, 265, 266, 276, 280, 297, 322, 331, 348, 364, 388];
        for i in 0..1750 {
            let id = 14000 + i;
            let gx = 4.0 + ((i % 40) as f64) * 0.45;
            let gz = 10.0 + ((i / 40) as f64) * 0.45;
            sess_tnt_sh.entities.spawn_object(
                id,
                2,
                (gx * 32.0) as i32,
                (66.1 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
                0,
                0,
                0,
            );
            let stack = if i < 1500 {
                ItemStack {
                    item_id: block_ids_sh[(i as usize) % block_ids_sh.len()],
                    count: ((i % 5) + 1) as u8,
                    damage: 0,
                    nbt: None,
                }
            } else if i < 1700 {
                ItemStack {
                    item_id: flat_ids_sh[(i as usize) % flat_ids_sh.len()],
                    count: 1,
                    damage: 0,
                    nbt: None,
                }
            } else {
                make_enchanted_stack(276)
            };
            sess_tnt_sh.extended_entities.apply_metadata_with_kind(
                id,
                &EntityKind::Item,
                &[MetadataEntry {
                    index: 10,
                    value: MetadataValue::ItemStack(Some(stack)),
                }],
            );
        }
        for i in 0..15 {
            let bx = 6 + (i % 5);
            let bz = 14 + (i / 5);
            sess_tnt_sh.particles.spawn_block_break(
                [bx as f32 + 0.5, 66.5, bz as f32 + 0.5],
                [0.0, 0.0, 1.0 / 16.0, 1.0 / 16.0],
                [1.0, 1.0, 1.0],
            );
        }
        let resources_tnt_sh = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut r720_tnt_sh = valkyria_render::HeadlessRenderer::new(1280, 720, resources_tnt_sh);
        r720_tnt_sh.mesh_and_upload_world(
            &world_tnt_sh,
            valkyria_render::mesher::MesherOptions::default(),
        );
        r720_tnt_sh
            .set_shader_pack(Some(pack_high))
            .expect("install Vibrant HIGH S14");
        run_scenario(
            "S14_OPTIFINE_SHADERS_1750_TNT_ITEMS",
            1280,
            720,
            120,
            false,
            &mut world_tnt_sh,
            &mut sess_tnt_sh,
            &mut r720_tnt_sh,
        );
    }

    // S15 combines 550 entities, 775 tile entities and 3,000 cosmetic particles.
    if group(&["S15", "S16", "S21"]) {
        let mut world = bench_world(8);
        let mut session = make_session();
        let mut next_id = 5000i32;
        // 50 armored players
        for i in 0..50 {
            let id = next_id;
            next_id += 1;
            let gx = 8.0 + ((i % 10) as f64 - 5.0) * 2.4;
            let gz = 14.0 + (i / 10) as f64 * 2.5;
            let mut uuid = [0u8; 16];
            uuid[0] = (i + 1) as u8;
            uuid[15] = 0x77;
            session.entities.spawn_player(
                id,
                uuid,
                format!("LobbyPlayer{i}"),
                (gx * 32.0) as i32,
                (66.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
            );
            session
                .extended_entities
                .set_equipment(id, 0, Some(make_enchanted_stack(276)));
            session
                .extended_entities
                .set_equipment(id, 3, Some(make_enchanted_stack(311)));
        }
        // Use invisible armor stands for holograms.
        for i in 0..500 {
            let id = next_id;
            next_id += 1;
            let gx = 8.0 + ((i % 25) as f64 - 12.0) * 1.4;
            let gz = 12.0 + (i / 25) as f64 * 1.3;
            let ent = session.entities.spawn_object(
                id,
                78,
                (gx * 32.0) as i32,
                (68.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
                0,
                0,
                0,
            );
            ent.invisible = true;
            if i < 170 {
                ent.custom_name = Some(format!("§b§lHypixel Holo #{i}"));
                ent.custom_name_visible = true;
            }
        }
        // 775 TileEntities: 300 custom-base64 skulls, 175 banners, 150 signs, 150 chests!
        for i in 0..775i32 {
            let bx = -16 + (i % 48);
            let bz = 12 + (i / 48) * 2;
            let bp = BlockPos::new(bx, 66, bz);
            match i % 5 {
                0 | 1 => {
                    world.set_block(bp.x, bp.y, bp.z, (144 << 4) | 1);
                    session.tile_entities.insert(
                        bp,
                        TileEntityData::Skull {
                            skull_type: 3,
                            rotation: (i & 15) as u8,
                            owner_name: Some(format!("Head{i}")),
                            owner_id: None,
                            owner_textures_b64: Some(
                                "eyJ0ZXh0dXJlcyI6eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWFhYmJiY2NjZGRkIn19fQ=="
                                    .to_owned(),
                            ),
                        },
                    );
                }
                2 => {
                    world.set_block(bp.x, bp.y, bp.z, (176 << 4) | 8);
                    session.tile_entities.insert(
                        bp,
                        TileEntityData::Banner {
                            base_color: (i % 16) as u8,
                            patterns: vec![("bs".to_owned(), 15), ("ts".to_owned(), 4)],
                        },
                    );
                }
                3 => {
                    world.set_block(bp.x, bp.y, bp.z, (63 << 4) | 8);
                    session.tile_entities.insert(
                        bp,
                        TileEntityData::Sign {
                            lines: [
                                "HYPIXEL".to_owned(),
                                format!("Lobby #{i}"),
                                "BedWars".to_owned(),
                                "Play Now!".to_owned(),
                            ],
                        },
                    );
                }
                _ => {
                    world.set_block(bp.x, bp.y, bp.z, (54 << 4) | 3);
                    session.tile_entities.insert(
                        bp,
                        TileEntityData::Chest {
                            is_trapped: false,
                            num_players_using: 0,
                            lid_angle: 0.0,
                            prev_lid_angle: 0.0,
                        },
                    );
                }
            }
        }
        for i in 0..3000 {
            let px = 8.0 + ((i % 60) as f32 - 30.0) * 0.4;
            let py = 66.5 + ((i % 10) as f32) * 0.35;
            let pz = 14.0 + ((i / 60) as f32) * 0.4;
            let kind = match i % 3 {
                0 => valkyria_particles::vanilla_particles::EnumParticleTypes::Flame,
                1 => valkyria_particles::vanilla_particles::EnumParticleTypes::Redstone,
                _ => valkyria_particles::vanilla_particles::EnumParticleTypes::Portal,
            };
            session
                .vanilla_particles
                .spawn_particle(kind, [px, py, pz], [0.02, 0.04, 0.02], &[]);
        }
        let resources = RenderResources::from_reload_snapshot(&snapshot, None);
        let mut r1440 = valkyria_render::HeadlessRenderer::new(2560, 1440, resources);
        r1440.mesh_and_upload_world(&world, mesh_options);
        run_scenario(
            "S15_HYPIXEL_LOBBY_775_TES_3000_PARTICLES_1440P",
            2560,
            1440,
            200,
            false,
            &mut world,
            &mut session,
            &mut r1440,
        );
        // S16 adds 105 end portals, 40 custom heads and a remote block crack.
        for i in 0..105i32 {
            let px = 2 + (i % 15);
            let pz = 18 + (i / 15);
            session.end_portals.insert(BlockPos::new(px, 66, pz));
        }
        for i in 0..40 {
            let id = next_id;
            next_id += 1;
            let gx = 4.0 + ((i % 10) as f64 - 5.0) * 1.6;
            let gz = 14.0 + (i / 10) as f64 * 1.6;
            let ent = session.entities.spawn_object(
                id,
                78,
                (gx * 32.0) as i32,
                (67.0 * 32.0) as i32,
                (gz * 32.0) as i32,
                0,
                0,
                0,
                0,
                0,
            );
            ent.invisible = true;
            let mut skull_nbt = valkyria_nbt::NbtCompound::new();
            let mut owner = valkyria_nbt::NbtCompound::new();
            owner.insert(
                "Name",
                valkyria_nbt::NbtTag::String(format!("CustomStand{i}")),
            );
            let mut props = valkyria_nbt::NbtCompound::new();
            let mut tex_entry = valkyria_nbt::NbtCompound::new();
            tex_entry.insert(
                "Value",
                valkyria_nbt::NbtTag::String(
                    "eyJ0ZXh0dXJlcyI6eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWFhYmJiY2NjZGRkIn19fQ=="
                        .to_owned(),
                ),
            );
            props.insert(
                "textures",
                valkyria_nbt::NbtTag::List(vec![
                    valkyria_nbt::NbtTag::Compound(tex_entry),
                ]),
            );
            owner.insert(
                "Properties",
                valkyria_nbt::NbtTag::Compound(props),
            );
            skull_nbt.insert(
                "SkullOwner",
                valkyria_nbt::NbtTag::Compound(owner),
            );
            session.extended_entities.set_equipment(
                id,
                4,
                Some(valkyria_protocol::ItemStack {
                    item_id: 397,
                    count: 1,
                    damage: 3,
                    nbt: Some(skull_nbt),
                }),
            );
        }
        // Simulate a remote player punching a stone block in the lobby (previously busted the 775-TE snapshot!)
        session
            .remote_cracks
            .insert(999_001, (BlockPos::new(0, 64, 0), 4, 200));
        run_scenario(
            "S16_HYPIXEL_BW_LOBBY_END_PORTALS_CUSTOM_HEADS_1440P",
            2560,
            1440,
            200,
            false,
            &mut world,
            &mut session,
            &mut r1440,
        );
        run_scenario("S21_PORTAL_WALK_1440P", 2560, 1440, 480, true, &mut world, &mut session, &mut r1440);
    }
}
