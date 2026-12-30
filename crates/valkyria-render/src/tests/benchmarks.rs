pub(super) fn benchmark_vanilla_assets() -> std::path::PathBuf {
    std::env::var_os("VALK_BENCH_ASSETS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| crate::test_assets::client_jar().to_path_buf())
}

use super::*;

/// Exercise both the 2D and array upload paths on a live device. Include
/// submission and completion, so deferred queue writes count toward the time.
#[test]
#[ignore = "requires 1.8.9 assets and a Vulkan adapter"]
fn bench_atlas_reload() {
    let path = benchmark_vanilla_assets();
    let snapshot = load_test_snapshot(&path, 4);
    let resources = RenderResources::from_reload_snapshot(&snapshot, None);
    let mut gpu = GpuState::new_offscreen(1280, 720, &resources);
    let atlas = &resources.block_atlas;
    for levels in [1, 5] {
        let mut times = Vec::new();
        for i in 0..28 {
            let t = std::time::Instant::now();
            gpu.rebuild_block_atlas_mipmaps(atlas, levels);
            gpu.flush_pending_vk_sync();
            gpu.queue.submit([]);
            let _ = gpu.device.poll(wgpu::Maintain::Wait);
            if i >= 3 {
                times.push(t.elapsed().as_micros());
            }
        }
        times.sort_unstable();
        eprintln!("ATLAS {}x{} layers={} levels={levels} p50_us={} p95_us={}",
            atlas.width, atlas.height, gpu.atlas_array_lut.layer_count, times[12], times[23]);
    }
}

/// Replay the animated blocks in the installed game archive. A frame with
/// texture patches arrives every third frame at 60 Hz. The wall time includes
/// patch generation and queue drain. Per-call times isolate renderer work.
#[test]
#[ignore = "requires 1.8.9 assets and a GPU"]
fn bench_animated_atlas() {
    use valkyria_assets::flipbook::{AtlasDomain, FlipbookAnimator};
    use std::time::Instant;
    let path = benchmark_vanilla_assets();
    let snapshot = load_test_snapshot(&path, 4);
    let resources = RenderResources::from_reload_snapshot(&snapshot, None);
    let atlas = resources.block_atlas.clone();
    let mut gpu = GpuState::new_offscreen(1280, 720, &resources);
    let fallback = std::env::var("VALK_BENCH_WGPU").is_ok_and(|s| s == "1");
    assert_eq!(gpu.vk_fast.is_none(), fallback);
    eprintln!("ANIM_DEVICE {} {}", gpu.backend_name, gpu.adapter_name);
    let finish = |gpu: &GpuState| {
        if let Some(vk) = &gpu.vk_fast {
            vk.wait_idle();
        } else {
            let _ = gpu.device.poll(wgpu::Maintain::Wait);
        }
    };
    gpu.fixed_elapsed_ms = Some(42_000);
    let mut anim = FlipbookAnimator::load_from_jar(&path).unwrap();
    let world = ClientWorld::generate_showcase(5);
    let opts = MesherOptions { greedy_enabled: true, ..Default::default() };
    for &cp in world.chunks.keys() {
        gpu.upload_chunk(cp, &mesher::mesh_chunk_with_settings(&world, cp, &atlas, None, opts));
    }
    let cam = Camera { pos: DVec3::new(0.0, 86.0, 0.0), yaw: 0.6, pitch: -0.5, fov_deg: 70.0 };
    let mut extras = FrameExtras::default();
    let mut frames = Vec::new();
    let mut uploads = Vec::new();
    let mut tiles = 0;
    let mut timer = Instant::now();
    let mut frames_all = Vec::new();
    let light = Some(LightmapParams::overworld_noon(0.5));
    let uv = [0.5 / 16.0, 15.5 / 16.0];
    for i in 0..(320 + 960) * 3 {
        if i == 320 * 3 {
            finish(&gpu);
            timer = Instant::now();
        }
        extras.atlas_tile_updates.clear();
        if i % 3 == 0 {
            for patch in anim.tick_all_patches(i / 3, 0.25, [0.0; 3], 0.0, [0.0; 3], true) {
                if patch.domain == AtlasDomain::Blocks
                    && let Some(tile) = patch.copy_for_atlas(&atlas)
                {
                    extras.atlas_tile_updates.push(tile);
                }
            }
        }
        let start = Instant::now();
        gpu.render_offscreen_vk_fast(&cam, &extras, &atlas, light, uv, &[]);
        if i < 320 * 3 { continue; }
        let duration = start.elapsed().as_nanos();
        frames_all.push(duration);
        if !extras.atlas_tile_updates.is_empty() {
            frames.push(duration);
            uploads.push(gpu.last_perf.upload_ns);
            tiles += extras.atlas_tile_updates.len();
        }
    }
    let start = Instant::now();
    finish(&gpu);
    let drain = start.elapsed().as_micros();
    let wall = timer.elapsed().as_nanos() / frames_all.len() as u128;
    frames_all.sort_unstable();
    let pct = |q: usize| frames_all[q * frames_all.len() / 100];
    eprintln!("ANIM_WALL mean_ns={wall} median_ns={} p95_ns={} p99_ns={}", pct(50), pct(95), pct(99));
    assert!(tiles > 0);
    frames.sort_unstable();
    uploads.sort_unstable();
    let n = frames.len();
    eprintln!("ANIMATION n={n} tiles={tiles} levels={} render50_ns={} render95_ns={} upload50_ns={} upload95_ns={} final_drain_us={drain}",
        gpu.atlas_array_mip_levels, frames[n/2], frames[95*n/100], uploads[n/2], uploads[95*n/100]);
    if let Some(dir) = std::env::var_os("VALK_BENCH_CAPTURES") {
        let (_, rgba) = gpu.render_to_rgba_vk_fast(&cam, &extras, &atlas, light, uv, &[]).unwrap();
        image::save_buffer(std::path::PathBuf::from(dir).join("animation.png"),
            &rgba, 1280, 720, image::ColorType::Rgba8).unwrap();
    }
}

/// Run each native effect combination on a fresh history. Capture after
/// warmup and again after resizing to an odd extent. Time only steady draws.
#[test]
#[ignore = "requires 1.8.9 assets and a Vulkan adapter"]
fn bench_native_effects() {
    let path = benchmark_vanilla_assets();
    let snapshot = load_test_snapshot(&path, 4);
    let resources = RenderResources::from_reload_snapshot(&snapshot, None);
    let atlas = &resources.block_atlas;
    let mut gpu = GpuState::new_offscreen(1280, 720, &resources);
    gpu.fixed_elapsed_ms = Some(42_000);
    assert!(gpu.vk_fast.is_some());
    let world = ClientWorld::generate_showcase(6);
    for &pos in world.chunks.keys() {
        gpu.upload_chunk(pos, &mesh_chunk(&world, pos, atlas));
    }
    let light = Some(LightmapParams::overworld_noon(0.5));
    let uv = [0.5 / 16.0, 15.5 / 16.0];
    let cam = Camera { pos: DVec3::new(0.0, 86.0, 0.0), yaw: 0.6, pitch: -0.5, fov_deg: 70.0 };
    let entry = valk_shaders::valk_native_shader_entry();
    let saves = std::env::var_os("VALK_BENCH_CAPTURES").map(std::path::PathBuf::from);
    for (name, dimension, profile, minimal) in [
        ("performance", 0, 0, false), ("high", 0, 1, false), ("ultra", 0, 2, false),
        ("clear", 0, 0, true), ("nether", -1, 1, false), ("end", 1, 0, false),
    ] {
        let mut opts: HashMap<_,_> = valk_shaders::build_valk_native_profiles()[profile]
            .overrides.iter().cloned().collect();
        if minimal {
            opts.insert("CLOUD_STYLE".into(), "OFF".into());
            opts.insert("BLOOM_ENABLED".into(), "false".into());
        }
        let pack = shaderpack::compile_shader_pack_with_overrides(&entry, dimension, None, opts).unwrap();
        gpu.set_shader_pack(Some(pack)).expect("mount native shader");
        let ex = FrameExtras {
            shader_state: Some(shaderpack::vk_pipeline::ShaderFrameState {
                sun_angle: 0.19,
                world_time: 3600,
                frame_time_counter: 2.5,
                ..Default::default()
            }),
            ..Default::default()
        };
        for (w, h) in [(1280, 720), (639, 361)] {
            gpu.resize(winit::dpi::PhysicalSize::new(w, h));
            for _ in 0..48 {
                gpu.render_offscreen_vk_fast(&cam, &ex, atlas, light, uv, &[]);
            }
            gpu.vk_fast.as_ref().unwrap().wait_idle();
            if w == 1280 {
                let mut times = Vec::new();
                for _ in 0..7 {
                    let t = std::time::Instant::now();
                    for _ in 0..180 {
                        gpu.render_offscreen_vk_fast(&cam, &ex, atlas, light, uv, &[]);
                    }
                    gpu.vk_fast.as_ref().unwrap().wait_idle();
                    times.push(t.elapsed().as_nanos() / 180);
                }
                times.sort_unstable();
                eprintln!("NATIVE {name} median_ns={} samples={times:?}", times[3]);
            }
            if let Some(dir) = &saves {
                let (_, rgba) = gpu.render_to_rgba_vk_fast(&cam, &ex, atlas, light, uv, &[]).unwrap();
                assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[..3] != rgba[..3]));
                image::save_buffer(dir.join(format!("{name}-{w}x{h}.png")),
                    &rgba, w, h, image::ColorType::Rgba8).unwrap();
            }
        }
        gpu.set_shader_pack(None).unwrap();
    }
}

#[test]
#[ignore]
fn bench_rtx_frame_pipeline() {
    let atlas = Arc::new(BlockAtlas {
        rules: Default::default(),
        width: 256,
        height: 256,
        tile_size: 16,
        grid_cols: 16,
        rgba: vec![255u8; 256 * 256 * 4],
        tiles: HashMap::new(),
    });
    let resources = fallback_render_resources((*atlas).clone(), fallback_gui_textures());
    let mut gpu = GpuState::new_offscreen(1920, 1080, &resources);
    eprintln!(
        "BENCH_GPU: adapter={} backend={} features_mdi={}",
        gpu.adapter_name,
        gpu.backend_name,
        gpu.device.features().contains(wgpu::Features::MULTI_DRAW_INDIRECT),
    );

    // Build a 16-chunk radius world (33×33 = 1,089 chunks) with realistic multi-section terrain.
    let world = ClientWorld::generate_showcase(16);

    // 1. Parallel meshing benchmark across all 1,089 chunks
    let t_mesh = Instant::now();
    let mut worker = ChunkMeshWorker::spawn(atlas.clone(), None);
    let positions: Vec<ChunkPos> = world.chunks.keys().copied().collect();
    let mut sent = 0usize;
    let mut received = 0usize;
    let mut uploaded_verts = 0usize;
    let t_upload_accum = std::cell::Cell::new(Duration::ZERO);
    while received < positions.len() {
        while sent < positions.len() && worker.queued_job_count() < MAX_IN_FLIGHT_MESH_JOBS {
            if worker.submit(&world, positions[sent]) {
                sent += 1;
            } else {
                break;
            }
        }
        while let Some(done) = worker.try_recv_ready() {
            uploaded_verts += done.mesh.opaque_verts.len()
                + done.mesh.cutout_verts.len()
                + done.mesh.trans_verts.len();
            let tu = Instant::now();
            gpu.upload_chunk(done.pos, &done.mesh);
            t_upload_accum.set(t_upload_accum.get() + tu.elapsed());
            received += 1;
        }
        if received < positions.len() && sent >= positions.len() {
            if let Some(done) = worker.recv_ready_timeout(Duration::from_secs(10)) {
                uploaded_verts += done.mesh.opaque_verts.len()
                    + done.mesh.cutout_verts.len()
                    + done.mesh.trans_verts.len();
                let tu = Instant::now();
                gpu.upload_chunk(done.pos, &done.mesh);
                t_upload_accum.set(t_upload_accum.get() + tu.elapsed());
                received += 1;
            }
        }
    }
    let mesh_total_ms = t_mesh.elapsed().as_secs_f64() * 1000.0;
    let upload_ms = t_upload_accum.get().as_secs_f64() * 1000.0;
    eprintln!(
        "BENCH_MESH_1089: total={:.2}ms ({:.0} chunks/s, {} workers) upload={:.2}ms verts={}",
        mesh_total_ms,
        positions.len() as f64 / (mesh_total_ms / 1000.0),
        worker.worker_thread_count(),
        upload_ms,
        uploaded_verts
    );

    // 2. Fancy clouds CPU cost benchmark (realistic 256×256 clouds pattern)
    let mut cloud_rgba = vec![0u8; 256 * 256 * 4];
    for y in 0..256usize {
        for x in 0..256usize {
            let on = ((x / 4 + y / 4) % 2 == 0) && ((x * 7 + y * 13) % 5 < 3);
            let idx = (y * 256 + x) * 4;
            cloud_rgba[idx] = 255;
            cloud_rgba[idx + 1] = 255;
            cloud_rgba[idx + 2] = 255;
            cloud_rgba[idx + 3] = if on { 255 } else { 0 };
        }
    }
    let t_cloud = Instant::now();
    let mut last_cv = Vec::new();
    let mut last_ci = Vec::new();
    for f in 0..100 {
        let (cv, ci) = valkyria_particles::sky_mesh::build_fancy_clouds_mesh(
            &cloud_rgba,
            256,
            256,
            8.0 + f as f64 * 0.05,
            8.0,
            1000.0 + f as f64 * 0.1,
            128.33,
            [1.0, 1.0, 1.0],
        );
        last_cv = cv;
        last_ci = ci;
    }
    let cloud_us = t_cloud.elapsed().as_secs_f64() * 1e6 / 100.0;
    eprintln!(
        "BENCH_FANCY_CLOUDS: {:.1} us/frame (verts={}, indices={}, {:.1} KB/frame)",
        cloud_us,
        last_cv.len(),
        last_ci.len(),
        (last_cv.len() * std::mem::size_of::<ParticleVertex>() + last_ci.len() * 4) as f64
            / 1024.0
    );

    // 3. VisGraph BFS culling benchmark (moving camera)
    let mut cam = Camera {
        pos: DVec3::new(8.0, 75.0, 8.0),
        yaw: 0.35,
        pitch: -0.15,
        fov_deg: 70.0,
    };
    let t_cull = Instant::now();
    let mut vis_c = 0usize;
    let mut vis_t = 0u64;
    for f in 0..200 {
        cam.yaw = 0.35 + (f as f32) * 0.01;
        let frustum = Frustum::from_view_proj(cam.view_proj(16.0 / 9.0, 512.0));
        let (vc, vt) = gpu.collect_visible_terrain_sections(cam.pos.as_vec3(), &frustum, Some(256.0));
        vis_c = vc;
        vis_t = vt;
    }
    let cull_moving_us = t_cull.elapsed().as_secs_f64() * 1e6 / 200.0;
    let t_cull_still = Instant::now();
    let frustum_still = Frustum::from_view_proj(cam.view_proj(16.0 / 9.0, 512.0));
    for _ in 0..200 {
        let _ = gpu.collect_visible_terrain_sections(cam.pos.as_vec3(), &frustum_still, Some(256.0));
    }
    let cull_still_us = t_cull_still.elapsed().as_secs_f64() * 1e6 / 200.0;
    eprintln!(
        "BENCH_CULL_1089: moving={:.1} us/frame still={:.1} us/frame vis_chunks={} vis_tris={} mdi_slabs={} solid_cmds={} cutout_cmds={}",
        cull_moving_us,
        cull_still_us,
        vis_c,
        vis_t,
        gpu.solid_slab_draws.len(),
        gpu.solid_slab_draws.iter().map(|d| d.2).sum::<u32>(),
        gpu.cutout_slab_draws.iter().map(|d| d.2).sum::<u32>(),
    );

    // 4. Full GPU render_frame benchmark (1920x1080 on RTX 5080, moving + stationary)
    // Uses live GPU-cached Fancy Clouds + static GPU-resident 1,500-star constellation.
    let (_cgx, _cgz, cbx, cbz, coff) =
        valkyria_particles::sky_mesh::fancy_cloud_grid_coords(8.0, 8.0, 1000.0, 256, 256);
    let (local_cv, local_ci) = valkyria_particles::sky_mesh::build_fancy_clouds_mesh(
        &cloud_rgba,
        256,
        256,
        cbx,
        cbz,
        0.0,
        128.33,
        [1.0, 1.0, 1.0],
    );
    let mut extras = FrameExtras::default();
    extras.cloud_verts = local_cv;
    extras.cloud_indices = local_ci;
    extras.cloud_mesh_version = 1;
    extras.cloud_offset = coff;
    extras.cloud_tint_rgb = [1.0, 1.0, 1.0];
    extras.gpu_starfield = Some((0.5, 1.0));
    extras.fog_override = Some(([0.75, 0.85, 1.0], 192.0, 256.0));
    // Frame 1 uploads cached clouds once; subsequent frames send empty cloud vecs (0 KB upload!)
    let _ = gpu.render(&cam, &extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[], None);
    extras.cloud_verts.clear();
    extras.cloud_indices.clear();
    for _ in 0..10 {
        let _ = gpu.render(&cam, &extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[], None);
    }
    gpu.device.poll(wgpu::Maintain::Wait);
    let t_gpu_moving = Instant::now();
    let frames = 300usize;
    for f in 0..frames {
        cam.yaw = 0.35 + (f as f32) * 0.01;
        let _ = gpu.render(&cam, &extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[], None);
    }
    gpu.device.poll(wgpu::Maintain::Wait);
    let gpu_moving_ms = t_gpu_moving.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    let t_gpu_still = Instant::now();
    for _ in 0..frames {
        let _ = gpu.render(&cam, &extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[], None);
    }
    gpu.device.poll(wgpu::Maintain::Wait);
    let gpu_still_ms = t_gpu_still.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    eprintln!(
        "BENCH_RENDER_1080P_1089: moving={:.3} ms ({:.0} FPS) | still={:.3} ms ({:.0} FPS)",
        gpu_moving_ms,
        1000.0 / gpu_moving_ms,
        gpu_still_ms,
        1000.0 / gpu_still_ms,
    );

    // 5. Crowded Multiplayer Lobby A/B Benchmark (200 animated Players with 200 unique 64×64 skins
    //    + full worn armor + 50 ArmorStands + 200 floating Nametags + full 1,089-chunk terrain + HUD):
    //    Compare OLD legacy per-skin CPU mesh batches vs NEW single-draw GPU-instanced ModelBox + GPU Nametags!
    let mut skin_uploads = Vec::with_capacity(200);
    for i in 0..200u64 {
        let mut rgba = vec![255u8; 64 * 64 * 4];
        rgba[0] = (i & 255) as u8;
        skin_uploads.push((0x1000_0000 + i, rgba));
    }
    {
        let mut upload_ex = FrameExtras::default();
        upload_ex.keyed_skin_uploads = skin_uploads;
        let _ = gpu.render(&cam, &upload_ex, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[], None);
    }
    let chest = valkyria_models::armor_layers::ArmorPieceSpec::new(
        valkyria_models::armor_layers::ArmorTier::Diamond,
        valkyria_models::armor_layers::ArmorLayerSlot::Chestplate,
    );
    let stand_pose = valkyria_models::map_and_banner::ArmorStandPose {
        has_arms: true,
        ..Default::default()
    };
    let hud_state = VanillaHudState::default();

    // Build 200 retained GPU nametags ONCE (version=1, resident on GPU!).
    let mut tag_verts: Vec<GpuNametagVertex> = Vec::with_capacity(200 * 64);
    let mut tag_indices: Vec<u32> = Vec::with_capacity(200 * 96);
    let mut tag_anchors: Vec<[f32; 4]> = Vec::with_capacity(200);
    let mut local_dl = ScreenDrawBatches::default();
    for i in 0..200u32 {
        tag_anchors.push([
            8.0 + ((i % 20) as f32 - 10.0) * 2.0,
            75.2,
            22.0 + (i / 20) as f32 * 2.0,
            1.0,
        ]);
    }
    let mut tag_cmds: Vec<GpuNametagCmd> = Vec::new();
    for want_font in [false, true] {
        let start = tag_indices.len() as u32;
        let mut cmd_tex = ScreenTexture::Solid;
        for i in 0..200u32 {
            let label = format!("Player_{i:03}");
            local_dl.batches.clear();
            valkyria_ui::nametags_and_signs::build_single_nametag_local(
                &label,
                None,
                &mut local_dl,
            );
            for (tex, dl) in &local_dl.batches {
                let is_font = *tex != ScreenTexture::Solid;
                if is_font != want_font || dl.indices.is_empty() {
                    continue;
                }
                cmd_tex = *tex;
                let base_v = tag_verts.len() as u32;
                let tag_index = i; // nametag.wgsl indexes anchors directly and identifies glyphs by UV.
                for v in &dl.vertices {
                    tag_verts.push(GpuNametagVertex {
                        local_px: v.pos,
                        uv: v.uv,
                        color: v.color,
                        tag_index,
                    });
                }
                tag_indices.extend(dl.indices.iter().map(|&idx| idx + base_v));
            }
        }
        let end = tag_indices.len() as u32;
        if end > start {
            tag_cmds.push(GpuNametagCmd {
                texture: cmd_tex,
                index_range: start..end,
            });
        }
    }

    // 5A: NEW single-draw GPU-Instanced ModelBox + GPU Retained Nametags + Split Static HUD
    let lobby_frames = 200usize;
    let mut new_extras = FrameExtras::default();
    new_extras.cloud_mesh_version = 1;
    new_extras.cloud_offset = coff;
    new_extras.cloud_tint_rgb = [1.0, 1.0, 1.0];
    new_extras.gpu_starfield = Some((0.5, 1.0));
    new_extras.fog_override = Some(([0.75, 0.85, 1.0], 192.0, 256.0));
    new_extras.hud = Some(hud_state.clone());
    new_extras.gpu_nametags = Some(GpuNametagFrame {
        mesh_version: 1,
        verts: tag_verts,
        indices: tag_indices,
        cmds: tag_cmds,
        anchors: tag_anchors.clone(),
        gui_scale: 2.0,
    });
    // Warmup frame uploads nametag glyphs + static HUD once
    let _ = gpu.render(&cam, &new_extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[], None);
    if let Some(ref mut nt) = new_extras.gpu_nametags {
        nt.verts.clear();
        nt.indices.clear();
    }
    gpu.device.poll(wgpu::Maintain::Wait);
    let t_new = Instant::now();
    let mut cpu_build_us = 0.0f64;
    let mut gpu_submit_us = 0.0f64;
    for f in 0..lobby_frames {
        cam.yaw = 0.0 + (f as f32) * 0.002;
        let tb = Instant::now();
        new_extras.gpu_entity_boxes.clear();
        new_extras.gpu_entity_skin_keys.clear();
        let anim_base = valkyria_models::PlayerAnimState {
            limb_swing: (f as f32) * 0.15,
            limb_swing_amount: 0.7,
            age_in_ticks: f as f32,
            body_yaw_deg: 180.0,
            head_yaw_deg: 180.0,
            ..Default::default()
        };
        let p_anim = valkyria_models::mobs::player::PlayerAnimState::from(anim_base);
        for i in 0..200u32 {
            let p = [
                8.0 + ((i % 20) as f32 - 10.0) * 2.0,
                73.0,
                22.0 + (i / 20) as f32 * 2.0,
            ];
            let idx = new_extras.gpu_entity_skin_keys.len() as u32;
            new_extras.gpu_entity_skin_keys.push(0x1000_0000 + i as u64);
            let limbs = valkyria_models::mobs::player::append_player_box_instances(
                p,
                &p_anim,
                None,
                [1.0; 4],
                [0.0; 4],
                12,
                15,
                entity_box_layers::encode_remote_skin(idx, false),
                &mut new_extras.gpu_entity_boxes,
            );
            valkyria_models::armor_layers::append_player_armor_box_instances_from_limbs(
                &limbs,
                &chest,
                [0.0; 4],
                12,
                15,
                entity_box_layers::ARMOR_DIAMOND_1,
                None,
                64,
                &mut new_extras.gpu_entity_boxes,
            );
        }
        for i in 0..50u32 {
            let p = [
                8.0 + ((i % 10) as f32 - 5.0) * 2.5,
                73.0,
                44.0 + (i / 10) as f32 * 2.5,
            ];
            valkyria_models::map_and_banner::append_armor_stand_box_instances(
                p,
                &stand_pose,
                [0.0; 4],
                12,
                15,
                entity_box_layers::ARMOR_STAND,
                &mut new_extras.gpu_entity_boxes,
            );
        }
        cpu_build_us += tb.elapsed().as_secs_f64() * 1e6;
        let tr = Instant::now();
        let _ = gpu.render(&cam, &new_extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[], None);
        gpu_submit_us += tr.elapsed().as_secs_f64() * 1e6;
    }
    gpu.device.poll(wgpu::Maintain::Wait);
    let new_lobby_ms = t_new.elapsed().as_secs_f64() * 1000.0 / lobby_frames as f64;
    eprintln!(
        "BENCH_CROWDED_200P_BREAKDOWN: cpu_build={:.1} us | gpu_render_call={:.1} us | total_incl_sync={:.1} us",
        cpu_build_us / lobby_frames as f64,
        gpu_submit_us / lobby_frames as f64,
        new_lobby_ms * 1000.0,
    );

    // 5B: OLD legacy per-skin CPU-meshed LitEntityBatch (200 skins + armor + 50 stands + HUD)
    let mut old_extras = FrameExtras::default();
    old_extras.cloud_mesh_version = 1;
    old_extras.cloud_offset = coff;
    old_extras.cloud_tint_rgb = [1.0, 1.0, 1.0];
    old_extras.gpu_starfield = Some((0.5, 1.0));
    old_extras.fog_override = Some(([0.75, 0.85, 1.0], 192.0, 256.0));
    old_extras.hud = Some(hud_state);
    gpu.device.poll(wgpu::Maintain::Wait);
    let t_old = Instant::now();
    for f in 0..lobby_frames {
        cam.yaw = 0.0 + (f as f32) * 0.002;
        old_extras.lit_entity_batches.clear();
        let anim_base = valkyria_models::PlayerAnimState {
            limb_swing: (f as f32) * 0.15,
            limb_swing_amount: 0.7,
            age_in_ticks: f as f32,
            body_yaw_deg: 180.0,
            head_yaw_deg: 180.0,
            ..Default::default()
        };
        let p_anim = valkyria_models::mobs::player::PlayerAnimState::from(anim_base);
        for i in 0..200u32 {
            let p = [
                8.0 + ((i % 20) as f32 - 10.0) * 2.0,
                73.0,
                22.0 + (i / 20) as f32 * 2.0,
            ];
            let mut pv = Vec::new();
            let mut pi = Vec::new();
            valkyria_models::mobs::player::build_player_mesh(p, &p_anim, &mut pv, &mut pi);
            old_extras.lit_entity_batches.push(LitEntityBatch::opaque(
                EntityBatchTexture::CachedPlayerSkin(0x1000_0000 + i as u64),
                pv,
                pi,
                12,
                15,
            ));
            let mut av = Vec::new();
            let mut ai = Vec::new();
            valkyria_models::armor_layers::build_armor_layer_mesh_for_wearer_ex(
                p,
                &anim_base,
                &chest,
                valkyria_models::armor_layers::ArmorWearerKind::Player,
                false,
                0.0,
                &mut av,
                &mut ai,
            );
            old_extras.lit_entity_batches.push(LitEntityBatch::opaque(
                EntityBatchTexture::Extra(ExtraEntityTexture::ArmorDiamond1),
                av,
                ai,
                12,
                15,
            ));
        }
        for i in 0..50u32 {
            let p = [
                8.0 + ((i % 10) as f32 - 5.0) * 2.5,
                73.0,
                44.0 + (i / 10) as f32 * 2.5,
            ];
            let mut sv = Vec::new();
            let mut si = Vec::new();
            valkyria_models::map_and_banner::build_armor_stand_mesh(
                p,
                &stand_pose,
                &mut sv,
                &mut si,
            );
            old_extras.lit_entity_batches.push(LitEntityBatch::opaque(
                EntityBatchTexture::Extra(ExtraEntityTexture::ArmorStand),
                sv,
                si,
                12,
                15,
            ));
        }
        let _ = gpu.render(&cam, &old_extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[], None);
    }
    gpu.device.poll(wgpu::Maintain::Wait);
    let old_lobby_ms = t_old.elapsed().as_secs_f64() * 1000.0 / lobby_frames as f64;
    eprintln!(
        "BENCH_CROWDED_LOBBY_200P_1080P (200 skins + 200 armor + 50 stands + 200 nametags + 1089 chunks + HUD): OLD={:.3} ms ({:.0} FPS) -> NEW={:.3} ms ({:.0} FPS) [{:.2}x FASTER! boxes={}]",
        old_lobby_ms,
        1000.0 / old_lobby_ms,
        new_lobby_ms,
        1000.0 / new_lobby_ms,
        old_lobby_ms / new_lobby_ms,
        new_extras.gpu_entity_boxes.len(),
    );
}

#[test]
#[ignore = "RTX 5080 A/B benchmark: wgpu vs Level 3 native raw Vulkan (VkFastRenderer) at 1080p"]
fn bench_vk_fast_vs_wgpu_1080p() {
    let jar_path =
        &benchmark_vanilla_assets();
    let resources = if jar_path.exists() {
        let snapshot = load_test_snapshot(jar_path, 0);
        RenderResources::from_reload_snapshot(&snapshot, None)
    } else {
        let atlas = BlockAtlas {
            rules: Default::default(),
            width: 256,
            height: 256,
            tile_size: 16,
            grid_cols: 16,
            rgba: vec![200u8; 256 * 256 * 4],
            tiles: HashMap::new(),
        };
        fallback_render_resources(atlas, fallback_gui_textures())
    };
    let atlas = resources.block_atlas.clone();
    let mut gpu = GpuState::new_offscreen(1920, 1080, &resources);
    assert!(gpu.vk_fast.is_some(), "expected Vulkan adapter for VkFastRenderer benchmark");

    // Build 12-chunk radius (625 chunks) terrain matching typical live server view distance
    let world = ClientWorld::generate_showcase(12);
    for &pos in world.chunks.keys() {
        let m = mesh_chunk(&world, pos, &atlas);
        gpu.upload_chunk(pos, &m);
    }

    let mut cam = Camera {
        pos: DVec3::new(8.0, 72.0, 8.0),
        yaw: 0.35,
        pitch: -0.15,
        fov_deg: 70.0,
    };
    let mut extras = FrameExtras::default();
    extras.hud = Some(VanillaHudState::default());
    extras.fog_override = Some(([0.75, 0.85, 1.0], 144.0, 192.0));
    extras.gpu_starfield = Some((0.5, 1.0));

    // Add 200 players (1,200 GPU ModelBox instances) + 200 GPU nametags
    let anim = valkyria_models::mobs::player::PlayerAnimState::default();
    for i in 0..200u32 {
        let p = [
            8.0 + ((i % 20) as f32 - 10.0) * 2.0,
            67.0,
            22.0 + (i / 20) as f32 * 2.0,
        ];
        valkyria_models::mobs::player::append_player_box_instances(
            p,
            &anim,
            None,
            [1.0; 4],
            [0.0; 4],
            12,
            15,
            entity_box_layers::STEVE,
            &mut extras.gpu_entity_boxes,
        );
    }

    // Warmup BOTH paths
    for _ in 0..10 {
        let _ = gpu.render(&cam, &extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[], None);
        let _ = gpu.render_offscreen_vk_fast(&cam, &extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[]);
    }
    gpu.device.poll(wgpu::Maintain::Wait);
    if let Some(ref vk) = gpu.vk_fast {
        vk.wait_idle();
    }

    let frames = 500usize;

    // A) wgpu still & moving
    let t_wgpu_still = Instant::now();
    for _ in 0..frames {
        let _ = gpu.render(&cam, &extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[], None);
    }
    gpu.device.poll(wgpu::Maintain::Wait);
    let wgpu_still_us = t_wgpu_still.elapsed().as_secs_f64() * 1e6 / frames as f64;

    let t_wgpu_move = Instant::now();
    for f in 0..frames {
        cam.yaw = 0.35 + (f as f32) * 0.005;
        let _ = gpu.render(&cam, &extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[], None);
    }
    gpu.device.poll(wgpu::Maintain::Wait);
    let wgpu_move_us = t_wgpu_move.elapsed().as_secs_f64() * 1e6 / frames as f64;

    // B) VkFastRenderer still & moving
    cam.yaw = 0.35;
    let t_vk_still = Instant::now();
    for _ in 0..frames {
        let _ = gpu.render_offscreen_vk_fast(&cam, &extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[]);
    }
    if let Some(ref vk) = gpu.vk_fast {
        vk.wait_idle();
    }
    let vk_still_us = t_vk_still.elapsed().as_secs_f64() * 1e6 / frames as f64;

    let t_vk_move = Instant::now();
    for f in 0..frames {
        cam.yaw = 0.35 + (f as f32) * 0.005;
        let _ = gpu.render_offscreen_vk_fast(&cam, &extras, &atlas, None, [0.5 / 16.0, 15.5 / 16.0], &[]);
    }
    if let Some(ref vk) = gpu.vk_fast {
        vk.wait_idle();
    }
    let vk_move_us = t_vk_move.elapsed().as_secs_f64() * 1e6 / frames as f64;

    eprintln!(
        "BENCH_VK_FAST_VS_WGPU_1080P (625 chunks + 200 players + HUD, 1920x1080):\n  STILL : wgpu={:.1} us ({:.0} FPS) -> VkFast={:.1} us ({:.0} FPS) [{:.2}x FASTER!]\n  MOVING: wgpu={:.1} us ({:.0} FPS) -> VkFast={:.1} us ({:.0} FPS) [{:.2}x FASTER!]",
        wgpu_still_us,
        1e6 / wgpu_still_us,
        vk_still_us,
        1e6 / vk_still_us,
        wgpu_still_us / vk_still_us,
        wgpu_move_us,
        1e6 / wgpu_move_us,
        vk_move_us,
        1e6 / vk_move_us,
        wgpu_move_us / vk_move_us,
    );
}

#[test]
#[ignore]
fn bench_cull_1225_and_4225_chunks_32rd() {
    let atlas = BlockAtlas {
        rules: Default::default(),
        width: 256,
        height: 256,
        tile_size: 16,
        grid_cols: 16,
        rgba: vec![200u8; 256 * 256 * 4],
        tiles: HashMap::new(),
    };
    let res = fallback_render_resources(atlas, fallback_gui_textures());
    let mut gpu = GpuState::new_offscreen(1280, 720, &res);

    // Build a synthetic 65x65 (32-chunk radius = 4,225 chunks!) terrain grid with realistic
    // 5-section-tall geometry + solid underground bedrock/stone VisGraph occlusion.
    let mut dummy_opaque = [0u32; 8];
    for i in 0..8 {
        dummy_opaque[i] = (i as u32) * 36;
    }
    let dummy_verts = vec![
        TerrainVertex {
            pos: [0.0, 0.0, 0.0],
            uv: [0.0, 0.0],
            color_shade: [1.0, 1.0, 1.0, 1.0],
            light_uv: [0.5 / 16.0, 15.5 / 16.0],
        };
        16
    ];
    let dummy_indices = vec![0u32; 252];
    let build_mesh = |cx: i32, cz: i32| -> ChunkMeshData {
        let mut sections = [SectionDrawMeta::default(); crate::mesher::MAX_TERRAIN_SECTIONS];
        // sy=0..=2: sealed underground stone (NONE visibility, no geometry)
        for sy in 0..3 {
            sections[sy].visibility = SectionVisibility::NONE;
            sections[sy].has_geometry = false;
        }
        // sy=3..=4: surface terrain with exposed faces + partial/all visibility
        for sy in 3..5 {
            let bx = (cx * 16) as f32;
            let by = (sy * 16) as f32;
            let bz = (cz * 16) as f32;
            sections[sy].opaque_start = 0;
            sections[sy].opaque_end = 252;
            sections[sy].opaque_dir_bounds = dummy_opaque;
            sections[sy].bounds_min = [bx, by, bz];
            sections[sy].bounds_max = [bx + 16.0, by + 16.0, bz + 16.0];
            sections[sy].has_geometry = true;
            sections[sy].visibility = SectionVisibility::ALL;
        }
        ChunkMeshData {
            opaque_verts: dummy_verts.clone(),
            opaque_indices: dummy_indices.clone(),
            sections,
            ..ChunkMeshData::default()
        }
    };

    // 1) Measure 17-chunk radius (35x35 = 1,225 chunks)
    for cz in -17..=17 {
        for cx in -17..=17 {
            gpu.upload_chunk(ChunkPos::new(cx, cz), &build_mesh(cx, cz));
        }
    }
    let mut cam = Camera {
        pos: DVec3::new(8.0, 74.0, 8.0),
        yaw: 0.35,
        pitch: -0.15,
        fov_deg: 70.0,
    };
    // Warmup
    for f in 0..20 {
        cam.yaw = 0.35 + (f as f32) * 0.02;
        let frustum = Frustum::from_view_proj(cam.view_proj(16.0 / 9.0, 512.0));
        let _ = gpu.collect_visible_terrain_sections(cam.pos.as_vec3(), &frustum, Some(272.0));
    }
    let t17 = Instant::now();
    let mut vc17 = 0usize;
    let mut vt17 = 0u64;
    for f in 0..400 {
        cam.yaw = 0.35 + (f as f32) * 0.015;
        let frustum = Frustum::from_view_proj(cam.view_proj(16.0 / 9.0, 512.0));
        let (vc, vt) =
            gpu.collect_visible_terrain_sections(cam.pos.as_vec3(), &frustum, Some(272.0));
        vc17 = vc;
        vt17 = vt;
    }
    let us17 = t17.elapsed().as_secs_f64() * 1e6 / 400.0;

    // 2) Expand to full 32-chunk radius (65x65 = 4,225 chunks!)
    for cz in -32..=32 {
        for cx in -32..=32 {
            if (-17..=17).contains(&cx) && (-17..=17).contains(&cz) {
                continue;
            }
            gpu.upload_chunk(ChunkPos::new(cx, cz), &build_mesh(cx, cz));
        }
    }
    for f in 0..20 {
        cam.yaw = 0.35 + (f as f32) * 0.02;
        let frustum = Frustum::from_view_proj(cam.view_proj(16.0 / 9.0, 768.0));
        let _ = gpu.collect_visible_terrain_sections(cam.pos.as_vec3(), &frustum, Some(512.0));
    }
    let t32 = Instant::now();
    let mut vc32 = 0usize;
    let mut vt32 = 0u64;
    for f in 0..400 {
        cam.yaw = 0.35 + (f as f32) * 0.015;
        let frustum = Frustum::from_view_proj(cam.view_proj(16.0 / 9.0, 768.0));
        let (vc, vt) =
            gpu.collect_visible_terrain_sections(cam.pos.as_vec3(), &frustum, Some(512.0));
        vc32 = vc;
        vt32 = vt;
    }
    let us32 = t32.elapsed().as_secs_f64() * 1e6 / 400.0;
    eprintln!(
        "BENCH_CULL_PHASE5:\n  17RD (1,225 chunks): {:.2} us/frame (vis_chunks={}, vis_tris={})\n  32RD (4,225 chunks): {:.2} us/frame (vis_chunks={}, vis_tris={})",
        us17, vc17, vt17, us32, vc32, vt32
    );
    assert!(vc17 > 200 && vc32 > 700);

    // 3) Measure REAL `ClientWorld::generate_showcase(17)` matching S3_1225_CHUNKS_1440P_ROTATE
    let world17 = ClientWorld::generate_showcase(17);
    let res_real = fallback_render_resources(
        BlockAtlas {
            rules: Default::default(),
            width: 256,
            height: 256,
            tile_size: 16,
            grid_cols: 16,
            rgba: vec![200u8; 256 * 256 * 4],
            tiles: HashMap::new(),
        },
        fallback_gui_textures(),
    );
    let atlas_real = res_real.block_atlas.clone();
    let mut gpu_real = GpuState::new_offscreen(1280, 720, &res_real);
    for &pos in world17.chunks.keys() {
        let m = mesh_chunk(&world17, pos, &atlas_real);
        gpu_real.upload_chunk(pos, &m);
    }
    let mut cam_r = Camera {
        pos: DVec3::new(8.0, 74.0, 8.0),
        yaw: 0.35,
        pitch: -0.15,
        fov_deg: 70.0,
    };
    let mut col_out = vec![0u8; 35 * 35];
    let t_avx = Instant::now();
    for f in 0..400 {
        cam_r.yaw = 0.35 + (f as f32) * 0.015;
        let fr = Frustum::from_view_proj(cam_r.view_proj(16.0 / 9.0, 512.0));
        fr.classify_columns_grid(-17, -17, 35, 35, 48.0, 48.0, cam_r.pos.as_vec3(), Some(272.0 * 272.0), &mut col_out);
    }
    let avx_us = t_avx.elapsed().as_secs_f64() * 1e6 / 400.0;

    // Warmup `gpu_real` (builds one-time BFS grid + baked cache, matching 17RD & 32RD above!)
    for f in 0..20 {
        cam_r.yaw = 0.35 + (f as f32) * 0.02;
        let fr = Frustum::from_view_proj(cam_r.view_proj(16.0 / 9.0, 512.0));
        let _ = gpu_real.collect_visible_terrain_sections(cam_r.pos.as_vec3(), &fr, Some(272.0));
    }
    let t_real = Instant::now();
    let mut r_vc = 0usize;
    let mut r_vt = 0u64;
    for f in 0..400 {
        cam_r.yaw = 0.35 + (f as f32) * 0.015;
        let fr = Frustum::from_view_proj(cam_r.view_proj(16.0 / 9.0, 512.0));
        let (vc, vt) = gpu_real.collect_visible_terrain_sections(cam_r.pos.as_vec3(), &fr, Some(272.0));
        r_vc = vc;
        r_vt = vt;
    }
    let real_us = t_real.elapsed().as_secs_f64() * 1e6 / 400.0;
    let solid_c: u32 = gpu_real.solid_slab_draws.iter().map(|d| d.2).sum();
    let cutout_c: u32 = gpu_real.cutout_slab_draws.iter().map(|d| d.2).sum();
    let trans_c: u32 = gpu_real.trans_slab_draws.iter().map(|d| d.2).sum();
    let mut geom_secs = 0usize;
    let mut v_all = 0usize;
    let mut v_none = 0usize;
    let mut v_part = 0usize;
    for &m in &gpu_real.visibility_grid.has_geom_mask {
        geom_secs += m.count_ones() as usize;
    }
    for &vk in &gpu_real.visibility_grid.vis_kind {
        for sy in 0..=gpu_real.world_max_nonempty_sy.max(0) as u32 {
            match (vk >> (sy * 2)) & 3 {
                0 => v_all += 1,
                1 => v_none += 1,
                _ => v_part += 1,
            }
        }
    }
    eprintln!(
        "BENCH_CULL_REAL_SHOWCASE_1225:\n  total={:.2} us (avx2_col={:.2} us) queue_len={} sky_ceil={} vis_chunks={} vis_tris={}\n  cmds: solid={} cutout={} trans={} indirect_total={} slabs={}\n  sections: geom={} vis_all={} vis_none={} vis_partial={}",
        real_us,
        avx_us,
        gpu_real.visibility_grid.queue.len(),
        gpu_real.world_max_nonempty_sy,
        r_vc,
        r_vt,
        solid_c,
        cutout_c,
        trans_c,
        gpu_real.indirect_cpu.len(),
        gpu_real.terrain_arena.slabs.len(),
        geom_secs,
        v_all,
        v_none,
        v_part,
    );
    // Quick phase breakdown on `gpu_real` (averaged over 400 rotating frames):
    let mut trans_scratch = gpu_real.visible_trans_chunks.clone();
    let t_sort = Instant::now();
    for _ in 0..400 {
        trans_scratch.copy_from_slice(&gpu_real.visible_trans_chunks);
        trans_scratch.sort_unstable_by_key(|&(k, _)| k);
    }
    let sum_sort_us = t_sort.elapsed().as_secs_f64() * 1e6 / 400.0;
    let mut flat_scratch: Vec<DrawIndexedIndirectArgs> = Vec::with_capacity(2048);
    let t_flat = Instant::now();
    for _ in 0..400 {
        flat_scratch.clear();
        for s in 0..gpu_real.slab_solid_cmds.len() {
            flat_scratch.extend_from_slice(&gpu_real.slab_solid_cmds[s]);
        }
        for s in 0..gpu_real.slab_cutout_cmds.len() {
            flat_scratch.extend_from_slice(&gpu_real.slab_cutout_cmds[s]);
        }
    }
    let sum_flatten_us = t_flat.elapsed().as_secs_f64() * 1e6 / 400.0;
    let t_clr = Instant::now();
    for _ in 0..400 {
        gpu_real.visibility_grid.visited_col.fill(0);
        gpu_real.visibility_grid.col_seen_bits.fill(0);
    }
    let sum_clear_us = t_clr.elapsed().as_secs_f64() * 1e6 / 400.0;
    eprintln!(
        "  SUBPHASES: avx2_col={:.2}us clear={:.2}us trans_sort={:.2}us flatten={:.2}us -> bfs_body_est={:.2}us",
        avx_us,
        sum_clear_us,
        sum_sort_us,
        sum_flatten_us,
        real_us - avx_us - sum_sort_us - sum_flatten_us,
    );
}

#[test]
#[ignore = "RTX 5080 1440p A/B benchmark: Standard vs Greedy Meshing vs Adaptive GPU Hi-Z"]
fn bench_greedy_and_hiz_1440p() {
    let jar_path =
        &benchmark_vanilla_assets();
    if !jar_path.exists() {
        return;
    }
    let snapshot = load_test_snapshot(jar_path, 4);
    let resources = RenderResources::from_reload_snapshot(&snapshot, None);
    let atlas = resources.block_atlas.clone();
    let mut gpu = GpuState::new_offscreen(2560, 1440, &resources);
    if gpu.vk_fast.is_none() {
        return;
    }
    gpu.fixed_elapsed_ms = Some(42_000);
    let noon = Some(LightmapParams::overworld_noon(0.5));
    let lm_uv = [0.5 / 16.0, 15.5 / 16.0];
    let ex = FrameExtras::default();

    // 1. 1,225-chunk (17 RD) Showcase World at 2560x1440: Standard vs Greedy Meshing.
    let showcase = ClientWorld::generate_showcase(17);
    let opts_std = MesherOptions {
        greedy_enabled: false,
        ..MesherOptions::default()
    };
    let opts_greedy = MesherOptions {
        greedy_enabled: true,
        ..MesherOptions::default()
    };
    let mut std_meshes = Vec::with_capacity(showcase.chunks.len());
    let mut gr_meshes = Vec::with_capacity(showcase.chunks.len());
    let mut std_tris = 0usize;
    let mut gr_tris = 0usize;
    for &cp in showcase.chunks.keys() {
        let ms = mesher::mesh_chunk_with_settings(&showcase, cp, &atlas, None, opts_std);
        let mg = mesher::mesh_chunk_with_settings(&showcase, cp, &atlas, None, opts_greedy);
        std_tris += (ms.opaque_indices.len() + ms.cutout_indices.len()) / 3;
        gr_tris += (mg.opaque_indices.len() + mg.cutout_indices.len()) / 3
            + (mg.greedy_opaque_quads.len() + mg.greedy_cutout_quads.len()) * 2;
        std_meshes.push((cp, ms));
        gr_meshes.push((cp, mg));
    }
    let cam_show = Camera {
        pos: DVec3::new(8.0, 74.0, 8.0),
        yaw: 0.35,
        pitch: -0.18,
        fov_deg: 70.0,
    };
    let bench_loop = |gpu: &mut GpuState, cam: &Camera, iters: usize| -> f64 {
        for _ in 0..16 {
            let _ = gpu.render_offscreen_vk_fast(cam, &ex, &atlas, noon, lm_uv, &[]);
        }
        gpu.vk_fast.as_ref().unwrap().wait_idle();
        let t0 = Instant::now();
        for _ in 0..iters {
            let _ = gpu.render_offscreen_vk_fast(cam, &ex, &atlas, noon, lm_uv, &[]);
        }
        gpu.vk_fast.as_ref().unwrap().wait_idle();
        t0.elapsed().as_secs_f64() * 1_000_000.0 / iters as f64
    };

    gpu.clear_chunks();
    for (cp, m) in &std_meshes {
        gpu.upload_chunk(*cp, m);
    }
    let us_show_std = bench_loop(&mut gpu, &cam_show, 200);

    gpu.clear_chunks();
    for (cp, m) in &gr_meshes {
        gpu.upload_chunk(*cp, m);
    }
    let us_show_gr = bench_loop(&mut gpu, &cam_show, 200);
    eprintln!(
        "BENCH_1440P_SHOWCASE_1225: tris {} -> {} ({:.1}% fewer) | std={:.1}us ({:.0} FPS) -> greedy={:.1}us ({:.0} FPS) [{:.2}x]",
        std_tris,
        gr_tris,
        100.0 * (1.0 - gr_tris as f64 / std_tris.max(1) as f64),
        us_show_std,
        1e6 / us_show_std,
        us_show_gr,
        1e6 / us_show_gr,
        us_show_std / us_show_gr
    );

    // 2. Heavy Occluded Fortress Hub (1440p): giant castle wall hiding dense 16x16 complex city.
    let mut hub = ClientWorld::new();
    for cz in 0..=15 {
        for cx in -7..=8 {
            let mut col = valkyria_world::ChunkColumn::new(ChunkPos::new(cx, cz));
            for z in 0..16 {
                for x in 0..16 {
                    let wz = cz * 16 + z as i32;
                    col.set_block(x, 62, z, 1 << 4);
                    col.set_block(x, 63, z, 98 << 4);
                    if (18..=19).contains(&wz) {
                        for y in 64..108 {
                            col.set_block(x, y, z, 98 << 4);
                        }
                    } else if cz >= 2 {
                        // Checkerboard complex pillars (un-greedable high-poly city blocks!)
                        if ((x + z) & 1) == 0 {
                            let h = 68 + ((x * 3 + z * 5) & 15);
                            for y in 64..h {
                                let st = if ((x + y + z) & 1) == 0 { 45 << 4 } else { 18 << 4 };
                                col.set_block(x, y, z, st);
                            }
                        }
                    }
                }
            }
            hub.chunks.insert(ChunkPos::new(cx, cz), col);
        }
    }
    gpu.clear_chunks();
    let mut hub_tris = 0usize;
    for &cp in hub.chunks.keys() {
        let mg = mesher::mesh_chunk_with_settings(&hub, cp, &atlas, None, opts_greedy);
        hub_tris += (mg.opaque_indices.len() + mg.cutout_indices.len()) / 3
            + (mg.greedy_opaque_quads.len() + mg.greedy_cutout_quads.len()) * 2;
        gpu.upload_chunk(cp, &mg);
    }
    let (yw, pw) = mc_yaw_pitch_to_camera(0.0, 0.0);
    let cam_hub = Camera {
        pos: DVec3::new(8.0, 68.5, 4.0),
        yaw: yw,
        pitch: pw,
        fov_deg: 70.0,
    };
    gpu.vk_fast.as_mut().unwrap().test_force_hiz = false;
    gpu.vk_fast.as_mut().unwrap().test_disable_hiz = true;
    let us_hub_nohiz = bench_loop(&mut gpu, &cam_hub, 200);
    gpu.vk_fast.as_mut().unwrap().test_disable_hiz = false;
    let us_hub_auto = bench_loop(&mut gpu, &cam_hub, 200);
    let (post_tot, post_culled) = gpu.vk_fast.as_ref().unwrap().last_hiz_culled_counts();
    eprintln!(
        "BENCH_1440P_OCCLUDED_CITY: hub_tris={} | no_hiz={:.1}us ({:.0} FPS) -> auto_hiz={:.1}us ({:.0} FPS) [{:.2}x] | culled={}/{}",
        hub_tris,
        us_hub_nohiz,
        1e6 / us_hub_nohiz,
        us_hub_auto,
        1e6 / us_hub_auto,
        us_hub_nohiz / us_hub_auto,
        post_culled,
        post_tot
    );
}

#[test]
#[ignore = "RTX 5080 hardware Vulkan timestamp breakdown across 1440p scenes"]
fn profile_1440p_gpu_passes() {
    let jar_path = &benchmark_vanilla_assets();
    if !jar_path.exists() {
        return;
    }
    let snapshot = load_test_snapshot(jar_path, 4);
    let resources = RenderResources::from_reload_snapshot(&snapshot, None);
    let atlas = resources.block_atlas.clone();
    let mut gpu = GpuState::new_offscreen(2560, 1440, &resources);
    if gpu.vk_fast.is_none() {
        return;
    }
    gpu.fixed_elapsed_ms = Some(42_000);
    let noon = Some(LightmapParams::overworld_noon(0.5));
    let lm_uv = [0.5 / 16.0, 15.5 / 16.0];
    let ex = FrameExtras::default();
    let opts_greedy = mesher::MesherOptions {
        greedy_enabled: true,
        ..Default::default()
    };

    let measure_scene = |gpu: &mut GpuState, label: &str, cam: &Camera, ex: &FrameExtras| {
        gpu.vk_fast.as_mut().unwrap().gpu_prof_enabled = false;
        for _ in 0..30 {
            let _ = gpu.render_offscreen_vk_fast(cam, ex, &atlas, noon, lm_uv, &[]);
        }
        gpu.vk_fast.as_ref().unwrap().wait_idle();
        let t0 = std::time::Instant::now();
        let mut sum_upl = 0u64;
        let mut sum_cull = 0u64;
        let mut sum_wait = 0u64;
        let mut sum_enc = 0u64;
        let iters = 200usize;
        for _ in 0..iters {
            let _ = gpu.render_offscreen_vk_fast(cam, ex, &atlas, noon, lm_uv, &[]);
            sum_upl += gpu.last_perf.upload_ns;
            sum_cull += gpu.last_perf.cull_ns;
            sum_wait += gpu.last_perf.wait_ns;
            sum_enc += gpu.last_perf.encode_submit_ns;
        }
        gpu.vk_fast.as_ref().unwrap().wait_idle();
        let wall_us = t0.elapsed().as_secs_f64() * 1e6 / iters as f64;

        gpu.vk_fast.as_mut().unwrap().gpu_prof_enabled = true;
        let mut acc = [0.0f64; 10];
        let prof_iters = 30usize;
        for _ in 0..prof_iters {
            let _ = gpu.render_offscreen_vk_fast(cam, ex, &atlas, noon, lm_uv, &[]);
            if let Some(ts) = gpu.vk_fast.as_ref().unwrap().read_gpu_timestamps_us() {
                for i in 0..10 {
                    acc[i] += ts[i];
                }
            }
        }
        gpu.vk_fast.as_mut().unwrap().gpu_prof_enabled = false;
        for v in &mut acc {
            *v /= prof_iters as f64;
        }
        let trans_tris: u64 = gpu
            .greedy_trans_slab_draws
            .iter()
            .map(|&(_, off, cnt, _)| (off, cnt))
            .chain(gpu.trans_slab_draws.iter().map(|&(_, off, cnt)| (off, cnt)))
            .map(|(off, cnt)| {
                let s = (off as usize) / std::mem::size_of::<DrawIndexedIndirectArgs>();
                gpu.indirect_cpu[s..s + cnt as usize]
                    .iter()
                    .map(|c| (c.index_count / 3) as u64)
                    .sum::<u64>()
            })
            .sum();
        let solid_tris: u64 = gpu
            .greedy_solid_slab_draws
            .iter()
            .chain(gpu.greedy_solid_far_slab_draws.iter())
            .chain(gpu.solid_slab_draws.iter())
            .map(|&(_, off, cnt)| {
                let s = (off as usize) / std::mem::size_of::<DrawIndexedIndirectArgs>();
                gpu.indirect_cpu[s..s + cnt as usize]
                    .iter()
                    .map(|c| (c.index_count / 3) as u64)
                    .sum::<u64>()
            })
            .sum();
        let cutout_tris: u64 = gpu
            .greedy_cutout_slab_draws
            .iter()
            .chain(gpu.greedy_cutout_far_slab_draws.iter())
            .chain(gpu.cutout_slab_draws.iter())
            .map(|&(_, off, cnt)| {
                let s = (off as usize) / std::mem::size_of::<DrawIndexedIndirectArgs>();
                gpu.indirect_cpu[s..s + cnt as usize]
                    .iter()
                    .map(|c| (c.index_count / 3) as u64)
                    .sum::<u64>()
            })
            .sum();
        eprintln!(
            "PROF_1440P [{label}]: wall={wall_us:.1}us ({:.0} FPS) | tris=[solid={solid_tris} cutout={cutout_tris} trans={trans_tris} cmds={}] | cpu_gpu=[upl={:.1} cull={:.1} wait={:.1} enc={:.1}] | HW_GPU_TOTAL={:.1}us [hiz_cull={:.1} clear={:.1} solid={:.1} cutout={:.1} ents={:.1} sky_tr={:.1} fp={:.1} hud={:.1} hiz_bld={:.1}]",
            1e6 / wall_us,
            gpu.indirect_cpu.len(),
            (sum_upl as f64) * 1e-3 / iters as f64,
            (sum_cull as f64) * 1e-3 / iters as f64,
            (sum_wait as f64) * 1e-3 / iters as f64,
            (sum_enc as f64) * 1e-3 / iters as f64,
            acc[9], acc[0], acc[1], acc[2], acc[3], acc[4], acc[5], acc[6], acc[7], acc[8],
        );
    };

    // 1. Showcase 1,225 chunks (17 RD)
    let world_show = ClientWorld::generate_showcase(17);
    for &cp in world_show.chunks.keys() {
        let mg = mesher::mesh_chunk_with_settings(&world_show, cp, &atlas, None, opts_greedy);
        gpu.upload_chunk(cp, &mg);
    }
    let cam_show = Camera {
        pos: DVec3::new(0.0, 92.0, 0.0),
        yaw: 0.65,
        pitch: -0.35,
        fov_deg: 70.0,
    };
    measure_scene(&mut gpu, "SHOWCASE_1225", &cam_show, &ex);
    gpu.vk_fast.as_mut().unwrap().test_force_hiz = true;
    measure_scene(&mut gpu, "SHOWCASE_1225_FORCE_HIZ", &cam_show, &ex);
    let (s_tot, s_cul) = gpu.vk_fast.as_ref().unwrap().last_hiz_culled_counts();
    eprintln!("  SHOWCASE_1225_FORCE_HIZ culled={s_cul}/{s_tot}");
    gpu.vk_fast.as_mut().unwrap().test_force_hiz = false;

    // 2. Occluded City (3.3M tris, SPD Hi-Z + DrawIndirectCount)
    let mut hub = ClientWorld::new();
    for cz in 0..=15 {
        for cx in -7..=8 {
            let mut col = valkyria_world::ChunkColumn::new(ChunkPos::new(cx, cz));
            for z in 0..16 {
                for x in 0..16 {
                    let wz = cz * 16 + z as i32;
                    col.set_block(x, 62, z, 1 << 4);
                    col.set_block(x, 63, z, 98 << 4);
                    if (18..=19).contains(&wz) {
                        for y in 64..108 {
                            col.set_block(x, y, z, 98 << 4);
                        }
                    } else if cz >= 2 && ((x + z) & 1) == 0 {
                        let h = 68 + ((x * 3 + z * 5) & 15);
                        for y in 64..h {
                            let st = if ((x + y + z) & 1) == 0 { 45 << 4 } else { 18 << 4 };
                            col.set_block(x, y, z, st);
                        }
                    }
                }
            }
            hub.chunks.insert(ChunkPos::new(cx, cz), col);
        }
    }
    gpu.clear_chunks();
    for &cp in hub.chunks.keys() {
        let mg = mesher::mesh_chunk_with_settings(&hub, cp, &atlas, None, opts_greedy);
        gpu.upload_chunk(cp, &mg);
    }
    let (yw, pw) = mc_yaw_pitch_to_camera(0.0, 0.0);
    let cam_hub = Camera {
        pos: DVec3::new(8.0, 68.5, 4.0),
        yaw: yw,
        pitch: pw,
        fov_deg: 70.0,
    };
    gpu.vk_fast.as_mut().unwrap().test_disable_hiz = false;
    measure_scene(&mut gpu, "OCCLUDED_CITY_HIZ", &cam_hub, &ex);

    // 3. Mega Taiga 289 chunks (dense forest + smart leaves + 16x AF + fog)
    let mut taiga = ClientWorld::new();
    let ov_gen = valkyria_world::worldgen::OverworldGenerator::new(189189);
    for cz in -8..=8 {
        for cx in -8..=8 {
            let mut col = ov_gen.generate_chunk(cx, cz);
            for z in 0..16 {
                for x in 0..16 {
                    col.biomes[z * 16 + x] = 32; // Mega Taiga
                }
            }
            taiga.chunks.insert(ChunkPos::new(cx, cz), col);
        }
    }
    gpu.clear_chunks();
    for &cp in taiga.chunks.keys() {
        let mg = mesher::mesh_chunk_with_settings(&taiga, cp, &atlas, None, opts_greedy);
        gpu.upload_chunk(cp, &mg);
    }
    let cam_taiga = Camera {
        pos: DVec3::new(8.0, 88.0, 8.0),
        yaw: 0.72,
        pitch: -0.28,
        fov_deg: 70.0,
    };
    measure_scene(&mut gpu, "MEGA_TAIGA_289", &cam_taiga, &ex);
}

#[test]
#[ignore]
fn profile_1440p_shaderpack_gpu_passes() {
    let jar = benchmark_vanilla_assets();
    let snapshot = if jar.exists() {
        load_test_snapshot(&jar, 4)
    } else {
        panic!("client.zip required for 1440p shaderpack GPU pass profiler");
    };
    let resources = RenderResources::from_reload_snapshot(&snapshot, None);
    let atlas = resources.block_atlas.clone();
    let mut gpu = GpuState::new_offscreen(2560, 1440, &resources);
    if gpu.vk_fast.is_none() {
        eprintln!("SKIP: VkFast unavailable");
        return;
    }
    gpu.fixed_elapsed_ms = Some(42_000);
    let opts = MesherOptions {
        fancy_leaves: true,
        ao_enabled: true,
        block_alternatives: false,
        greedy_enabled: false,
    };
    let world_show = ClientWorld::generate_showcase(17);
    for &cp in world_show.chunks.keys() {
        let mg = mesher::mesh_chunk_with_settings(&world_show, cp, &atlas, None, opts);
        gpu.upload_chunk(cp, &mg);
    }
    let cam = Camera {
        pos: DVec3::new(0.0, 92.0, 0.0),
        yaw: 0.65,
        pitch: -0.35,
        fov_deg: 70.0,
    };
    let noon = Some(LightmapParams::overworld_noon(0.5));
    let lm_uv = [0.5 / 16.0, 15.5 / 16.0];
    let mut ex = FrameExtras::default();
    ex.shader_state = Some(shaderpack::vk_pipeline::ShaderFrameState {
        world_time: 3200,
        world_day: 1,
        sun_angle: 0.39,
        frame_time: 1.0 / 60.0,
        frame_time_counter: 5.0,
        sky_color: [0.47, 0.66, 1.0],
        fog_color: [0.75, 0.85, 1.0],
        fog_start: 192.0,
        fog_end: 256.0,
        eye_brightness: [0, 240],
        ..Default::default()
    });

    let mut profile_pack = |gpu: &mut GpuState, label: &str, pack: shaderpack::CompiledShaderPack| {
        gpu.set_shader_pack(Some(pack)).expect("mount shaderpack");
        // Long P0 boost warmup (~250ms) so RTX 5080 locks P0 2700+ MHz / 15001 MHz.
        for f in 0..600 {
            if let Some(ref mut st) = ex.shader_state {
                st.frame_time_counter = 5.0 + f as f32 * 0.001;
            }
            let _ = gpu.render_offscreen_vk_fast(&cam, &ex, &atlas, noon, lm_uv, &[]);
        }
        gpu.vk_fast.as_ref().unwrap().wait_idle();

        let iters = 250usize;
        let mut sum_upl = 0u64;
        let mut sum_cull = 0u64;
        let mut sum_wait = 0u64;
        let mut sum_enc = 0u64;
        let t0 = Instant::now();
        for f in 0..iters {
            if let Some(ref mut st) = ex.shader_state {
                st.frame_time_counter = 6.0 + f as f32 * 0.001;
            }
            let _ = gpu.render_offscreen_vk_fast(&cam, &ex, &atlas, noon, lm_uv, &[]);
            sum_upl += gpu.last_perf.upload_ns;
            sum_cull += gpu.last_perf.cull_ns;
            sum_wait += gpu.last_perf.wait_ns;
            sum_enc += gpu.last_perf.encode_submit_ns;
        }
        gpu.vk_fast.as_ref().unwrap().wait_idle();
        let wall_us = t0.elapsed().as_secs_f64() * 1e6 / iters as f64;

        gpu.vk_fast.as_mut().unwrap().gpu_prof_enabled = true;
        let mut acc = [0.0f64; 10];
        let mut sub_acc: Vec<(String, f64)> = Vec::new();
        let prof_iters = 40usize;
        for f in 0..prof_iters {
            if let Some(ref mut st) = ex.shader_state {
                st.frame_time_counter = 7.0 + f as f32 * 0.001;
            }
            let _ = gpu.render_offscreen_vk_fast(&cam, &ex, &atlas, noon, lm_uv, &[]);
            if let Some(ts) = gpu.vk_fast.as_ref().unwrap().read_gpu_timestamps_us() {
                for i in 0..10 {
                    acc[i] += ts[i];
                }
            }
            let subs = gpu.vk_fast.as_ref().unwrap().read_shader_subpass_timestamps_us();
            if sub_acc.is_empty() {
                sub_acc = subs;
            } else if sub_acc.len() == subs.len() {
                for (a, b) in sub_acc.iter_mut().zip(subs.iter()) {
                    a.1 += b.1;
                }
            }
        }
        gpu.vk_fast.as_mut().unwrap().gpu_prof_enabled = false;
        for v in &mut acc {
            *v /= prof_iters as f64;
        }
        let sub_str: String = sub_acc
            .iter()
            .map(|(k, v)| format!("{k}={:.1}", v / prof_iters as f64))
            .collect::<Vec<_>>()
            .join(" ");
        let sh_solid_tris: u64 = gpu
            .shadow_solid_slab_draws
            .iter()
            .map(|&(_, off, cnt)| {
                let s = (off as usize) / std::mem::size_of::<DrawIndexedIndirectArgs>();
                gpu.shadow_indirect_cpu[s..s + cnt as usize]
                    .iter()
                    .map(|c| (c.index_count / 3) as u64)
                    .sum::<u64>()
            })
            .sum();
        let sh_cut_tris: u64 = gpu
            .shadow_cutout_slab_draws
            .iter()
            .map(|&(_, off, cnt)| {
                let s = (off as usize) / std::mem::size_of::<DrawIndexedIndirectArgs>();
                gpu.shadow_indirect_cpu[s..s + cnt as usize]
                    .iter()
                    .map(|c| (c.index_count / 3) as u64)
                    .sum::<u64>()
            })
            .sum();
        eprintln!(
            "PROF_SHADER_1440P [{label}]: wall={wall_us:.1}us ({:.0} FPS) | sh_tris=[sol={sh_solid_tris} cut={sh_cut_tris}] | cpu_gpu=[upl={:.1} cull={:.1} wait={:.1} enc={:.1}] | HW_GPU_TOTAL={:.1}us [shadow={:.1} gbuf={:.1} depth_cp={:.1} deferred={:.1} pass4={:.1} comp={:.1} mips={:.1} final={:.1}] | SUB=[{sub_str}]",
            1e6 / wall_us,
            (sum_upl as f64) * 1e-3 / iters as f64,
            (sum_cull as f64) * 1e-3 / iters as f64,
            (sum_wait as f64) * 1e-3 / iters as f64,
            (sum_enc as f64) * 1e-3 / iters as f64,
            acc[9], acc[0], acc[1], acc[2], acc[3], acc[4], acc[5], acc[6], acc[7],
        );
    };

    // 1. Built-in Vibrant HIGH & LOW packs (same packs used in S10/S11!)
    let workspace = crate::test_dir::TestDir::new();
    let tmp = workspace.path().join("fixture");
    let _ = std::fs::create_dir_all(&tmp);
    let zip_path = shaderpack::reference_pack::ensure_builtin_reference_shaderpack(&tmp)
        .expect("builtin vibrant");
    let entry = shaderpack::ShaderPackEntry {
        name: shaderpack::reference_pack::REFERENCE_PACK_FILENAME.to_string(),
        path: zip_path,
        is_zip: true,
    };
    let cache = tmp.join("cache");
    let mut ov_high = HashMap::new();
    ov_high.insert("SHADOW_RES".to_string(), "2048".to_string());
    ov_high.insert("SHADOW_SAMPLES".to_string(), "4".to_string());
    ov_high.insert("BLOOM_ENABLED".to_string(), "true".to_string());
    ov_high.insert("GODRAYS_ENABLED".to_string(), "true".to_string());
    ov_high.insert("WAVING_PLANTS".to_string(), "true".to_string());
    let pack_high = shaderpack::compile_shader_pack_with_overrides(&entry, 0, Some(&cache), ov_high)
        .expect("compile vibrant HIGH");
    profile_pack(&mut gpu, "VIBRANT_HIGH_1440P", pack_high);

    let mut ov_low = HashMap::new();
    ov_low.insert("SHADOW_RES".to_string(), "512".to_string());
    ov_low.insert("SHADOW_SAMPLES".to_string(), "1".to_string());
    ov_low.insert("BLOOM_ENABLED".to_string(), "false".to_string());
    ov_low.insert("GODRAYS_ENABLED".to_string(), "false".to_string());
    ov_low.insert("WAVING_PLANTS".to_string(), "false".to_string());
    let pack_low = shaderpack::compile_shader_pack_with_overrides(&entry, 0, Some(&cache), ov_low)
        .expect("compile vibrant LOW");
    profile_pack(&mut gpu, "VIBRANT_LOW_1440P", pack_low);

    // 2. Real ComplementaryReimagined_r5.10.1.zip (if present locally!)
    let comp_zip = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(".local/shaderpacks/ComplementaryReimagined_r5.10.1.zip");
    if comp_zip.is_file() {
        let comp_entry = shaderpack::ShaderPackEntry {
            name: "ComplementaryReimagined_r5.10.1.zip".to_string(),
            path: comp_zip,
            is_zip: true,
        };
        let comp_pack = shaderpack::load_and_compile_shader_pack(&comp_entry, 0, Some(&cache))
            .expect("compile ComplementaryReimagined");
        profile_pack(&mut gpu, "COMPLEMENTARY_1440P", comp_pack.clone());

        // 3. Heavy Occluded City (1440p) under Complementary: A/B Hi-Z OFF vs Auto Hi-Z + exact parity.
        let mut hub = ClientWorld::new();
        for cz in 0..=15 {
            for cx in -7..=8 {
                let mut col = valkyria_world::ChunkColumn::new(ChunkPos::new(cx, cz));
                for z in 0..16 {
                    for x in 0..16 {
                        let wz = cz * 16 + z as i32;
                        col.set_block(x, 62, z, 1 << 4);
                        col.set_block(x, 63, z, 98 << 4);
                        if (18..=19).contains(&wz) {
                            for y in 64..108 {
                                col.set_block(x, y, z, 98 << 4);
                            }
                        } else if cz >= 2 && ((x + z) & 1) == 0 {
                            let h = 68 + ((x * 3 + z * 5) & 15);
                            for y in 64..h {
                                let st = if ((x + y + z) & 1) == 0 { 45 << 4 } else { 18 << 4 };
                                col.set_block(x, y, z, st);
                            }
                        }
                    }
                }
                hub.chunks.insert(ChunkPos::new(cx, cz), col);
            }
        }
        gpu.clear_chunks();
        for &cp in hub.chunks.keys() {
            let mg = mesher::mesh_chunk_with_settings(&hub, cp, &atlas, None, opts);
            gpu.upload_chunk(cp, &mg);
        }
        let (yw, pw) = mc_yaw_pitch_to_camera(0.0, 0.0);
        let cam_hub = Camera {
            pos: DVec3::new(8.0, 68.5, 4.0),
            yaw: yw,
            pitch: pw,
            fov_deg: 70.0,
        };
        // Flush chunk uploads cleanly before deterministic parity comparison
        if let Some(ref mut st) = ex.shader_state {
            st.frame_time_counter = 5.0;
        }
        gpu.set_shader_pack(Some(comp_pack.clone())).expect("mount comp warmup");
        gpu.vk_fast.as_mut().unwrap().test_disable_hiz = true;
        let _ = gpu.render_offscreen_vk_fast(&cam_hub, &ex, &atlas, noon, lm_uv, &[]);
        gpu.vk_fast.as_ref().unwrap().wait_idle();

        // Exact pixel parity check (Hi-Z OFF vs Hi-Z ON on identical fresh Complementary state)
        gpu.set_shader_pack(Some(comp_pack.clone())).expect("mount comp nohiz");
        gpu.vk_fast.as_mut().unwrap().test_disable_hiz = true;
        for _ in 0..7 {
            let _ = gpu.render_offscreen_vk_fast(&cam_hub, &ex, &atlas, noon, lm_uv, &[]);
        }
        let img_nohiz = gpu
            .render_to_rgba_vk_fast(&cam_hub, &ex, &atlas, noon, lm_uv, &[])
            .expect("comp nohiz")
            .1;
        gpu.set_shader_pack(Some(comp_pack.clone())).expect("mount comp hiz");
        gpu.vk_fast.as_mut().unwrap().test_disable_hiz = false;
        for _ in 0..7 {
            let _ = gpu.render_offscreen_vk_fast(&cam_hub, &ex, &atlas, noon, lm_uv, &[]);
        }
        let img_hiz = gpu
            .render_to_rgba_vk_fast(&cam_hub, &ex, &atlas, noon, lm_uv, &[])
            .expect("comp hiz")
            .1;
        let (hiz_tot, hiz_culled) = gpu.vk_fast.as_ref().unwrap().last_hiz_culled_counts();
        let mut max_abs_diff = 0i32;
        let mut diff_px = 0usize;
        let mut first_diff = None;
        for (pi, (a, b)) in img_nohiz.chunks_exact(4).zip(img_hiz.chunks_exact(4)).enumerate() {
            let d = (a[0] as i32 - b[0] as i32)
                .abs()
                .max((a[1] as i32 - b[1] as i32).abs())
                .max((a[2] as i32 - b[2] as i32).abs());
            if d > 0 {
                if first_diff.is_none() {
                    first_diff = Some((pi % 2560, pi / 2560, [a[0], a[1], a[2]], [b[0], b[1], b[2]]));
                }
                diff_px += 1;
                max_abs_diff = max_abs_diff.max(d);
            }
        }
        eprintln!(
            "SHADER_HIZ_PARITY [COMPLEMENTARY_OCCLUDED_CITY_1440P]: culled={hiz_culled}/{hiz_tot} max_abs_diff={max_abs_diff} diff_px={diff_px} first={first_diff:?}"
        );
        assert!(hiz_culled > 100, "expected shaderpack Hi-Z to cull >100 occluded sub-chunks, got {hiz_culled}/{hiz_tot}");
        // Note: Complementary's shadow pass exhibits a 2-state <=3/255 LSB quantization toggle on
        // ~191/3.68M (0.005%) pixels across fresh mounts on Blackwell even with Hi-Z disabled;
        // any real culling miss produces >100 diff on tens of thousands of pixels.
        assert!(
            max_abs_diff <= 3 && diff_px <= 256,
            "shaderpack Hi-Z visual diff exceeded noise floor: max_abs_diff={max_abs_diff} diff_px={diff_px}"
        );

        // Now profile OCCLUDED_CITY under Complementary: Hi-Z OFF vs Auto Hi-Z.
        let saved_cam = cam;
        let _ = saved_cam;
        let mut profile_hub = |gpu: &mut GpuState, label: &str, disable_hiz: bool| {
            gpu.set_shader_pack(Some(comp_pack.clone())).expect("mount comp");
            gpu.vk_fast.as_mut().unwrap().test_disable_hiz = disable_hiz;
            for f in 0..200 {
                if let Some(ref mut st) = ex.shader_state {
                    st.frame_time_counter = 5.0 + f as f32 * 0.001;
                }
                let _ = gpu.render_offscreen_vk_fast(&cam_hub, &ex, &atlas, noon, lm_uv, &[]);
            }
            gpu.vk_fast.as_ref().unwrap().wait_idle();
            let iters = 150usize;
            let t0 = Instant::now();
            for f in 0..iters {
                if let Some(ref mut st) = ex.shader_state {
                    st.frame_time_counter = 6.0 + f as f32 * 0.001;
                }
                let _ = gpu.render_offscreen_vk_fast(&cam_hub, &ex, &atlas, noon, lm_uv, &[]);
            }
            gpu.vk_fast.as_ref().unwrap().wait_idle();
            let wall_us = t0.elapsed().as_secs_f64() * 1e6 / iters as f64;
            gpu.vk_fast.as_mut().unwrap().gpu_prof_enabled = true;
            let mut acc = [0.0f64; 10];
            let prof_iters = 40usize;
            for f in 0..prof_iters {
                if let Some(ref mut st) = ex.shader_state {
                    st.frame_time_counter = 7.0 + f as f32 * 0.001;
                }
                let _ = gpu.render_offscreen_vk_fast(&cam_hub, &ex, &atlas, noon, lm_uv, &[]);
                if let Some(ts) = gpu.vk_fast.as_ref().unwrap().read_gpu_timestamps_us() {
                    for i in 0..10 {
                        acc[i] += ts[i];
                    }
                }
            }
            gpu.vk_fast.as_mut().unwrap().gpu_prof_enabled = false;
            for v in &mut acc {
                *v /= prof_iters as f64;
            }
            let (ctot, ccul) = gpu.vk_fast.as_ref().unwrap().last_hiz_culled_counts();
            eprintln!(
                "PROF_SHADER_1440P [{label}]: wall={wall_us:.1}us ({:.0} FPS) | hiz_culled={ccul}/{ctot} | HW_GPU_TOTAL={:.1}us [shadow={:.1} gbuf={:.1} depth_cp={:.1} deferred={:.1} pass4={:.1} comp={:.1} mips={:.1} final={:.1}]",
                1e6 / wall_us,
                acc[9], acc[0], acc[1], acc[2], acc[3], acc[4], acc[5], acc[6], acc[7],
            );
        };
        profile_hub(&mut gpu, "COMPLEMENTARY_OCCLUDED_NOHIZ", true);
        profile_hub(&mut gpu, "COMPLEMENTARY_OCCLUDED_AUTOHIZ", false);
    }
}
