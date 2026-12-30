use super::*;
#[test]
fn title_press_requires_release_on_the_same_button() {
    let mut menu = NightMenu::default();
    let res = ScaledResolution::new(1280, 720, 2, false);
    let mut input = FrameInput {
        mouse_x_px: 640., mouse_y_px: 324.,
        left_click_pressed: true, left_mouse_down: true, ..Default::default()
    };
    let single = Some(MainMenuAction::Singleplayer);
    for (y, blocked, expected) in [(324., false, single), (378., false, None), (324., true, None)] {
        assert_eq!(menu.title_click(res, &input, false), None);
        assert_eq!(menu.motion.pressed, single);
        let held = FrameInput { left_click_pressed: false, ..input.clone() };
        assert_eq!(menu.title_click(res, &held, false), None);
        assert_eq!(menu.motion.pressed, single);
        let release = FrameInput {
            mouse_y_px: y, left_mouse_down: false, left_click_released: true, ..held
        };
        assert_eq!(menu.title_click(res, &release, blocked), expected);
        assert_eq!(menu.motion.pressed, None);
        assert_eq!(menu.title_click(res, &release, false), None);
    }
    input.left_mouse_down = false;
    input.left_click_released = true;
    assert_eq!(menu.title_click(res, &input, false), single);
    assert_eq!(menu.motion.pressed, None);
}

#[test]
fn menu_pack_reload_only_requeues_active_textures_once() {
    let mut menu = NightMenu { since: Some(0.), scene: Scene::Frost, ..Default::default() };
    let res = ScaledResolution::new(960, 540, 2, false);
    let account = vec![3; 64 * 64 * 4];
    let current = vec![7; 64 * 64 * 4];
    let updated = vec![19; 64 * 64 * 4];
    menu.last_skin = Some((account, false));
    let mut uploads = vec![(PLAYER, current.clone()), (valley::GLOW, valley::glow_texture())];
    let mut entry = menu.compose(res, 1., [0.; 2], 127, "", false, &mut uploads, false);
    entry.reload_resource_packs = Some(Vec::new());
    menu.prepare_pack_reload(&mut entry);
    assert_eq!(entry.keyed_skin_uploads.len(), 2);

    // A regular title frame uses the resident GPU textures.
    let mut frame = menu.compose(res, 2., [0.; 2], 127, "", false, &mut uploads, false);
    menu.prepare_pack_reload(&mut frame);
    assert!(frame.keyed_skin_uploads.is_empty());
    frame.reload_resource_packs = Some(vec!["pack.zip".into()]);
    menu.prepare_pack_reload(&mut frame);
    menu.prepare_pack_reload(&mut frame);
    assert_eq!(frame.keyed_ui_icon_uploads, vec![(PROFILE_ICON, 64, 64, current.clone())]);
    assert_eq!(frame.keyed_skin_uploads, vec![(valley::GLOW, valley::glow_texture()), (PLAYER, current)]);

    // An online skin may finish loading on the same frame as the switch.
    let mut updated_upload = vec![(PLAYER, updated.clone())];
    let mut frame = menu.compose(res, 3., [0.; 2], 127, "", false, &mut updated_upload, false);
    frame.reload_resource_packs = Some(Vec::new());
    menu.prepare_pack_reload(&mut frame);
    assert_eq!(frame.keyed_skin_uploads, vec![(PLAYER, updated.clone()), (valley::GLOW, valley::glow_texture())]);
    frame.keyed_skin_uploads.clear();
    menu.prepare_pack_reload(&mut frame);
    assert_eq!(frame.keyed_skin_uploads[1], (PLAYER, updated));

    menu.leave(&mut ClientWorld::new());
    assert!(menu.active_skin.is_none());
    frame.keyed_skin_uploads.clear();
    menu.prepare_pack_reload(&mut frame);
    assert!(frame.keyed_skin_uploads.is_empty());
}

#[test]
#[ignore = "Offscreen title reload with local client.zip and optional VALKYRIA_NIGHT_PACK"]
fn frost_pack_change_retains_dynamic_textures() {
    use valkyria_render::{HeadlessRenderer, RenderResources};
    let packs: Vec<_> = std::env::var_os("VALKYRIA_NIGHT_PACK")
        .map(std::path::PathBuf::from).into_iter().collect();
    let resources = |overlays: &[std::path::PathBuf]| {
        let snapshot = valkyria_assets::reload_snapshot::build_resource_reload_snapshot(
            crate::test_assets::client_jar(), overlays, None, "en_US", 0,
        ).unwrap();
        RenderResources::from_reload_snapshot(&snapshot, None)
    };
    let (width, height) = (1280, 536);
    let mut gpu = HeadlessRenderer::new(width, height, resources(&[]));
    let vk = gpu.has_vk_fast() && std::env::var_os("VALKYRIA_NIGHT_WGPU").is_none();
    let (world, lights) = Scene::Frost.build();
    let mut scene = NightMenu {
        scene: Scene::Frost, since: Some(0.), lights, accent: [0.75, 0.72, 1., 1.],
        ..Default::default()
    };
    scene.panel.settings.night = true;
    scene.panel.settings.hide_player = false;
    let (skin, slim) = skin::guest();
    scene.slim = slim;
    let original = vec![(PLAYER, skin), (valley::GLOW, valley::glow_texture())];
    let res = ScaledResolution::new(width, height, 2, false);
    let mut uploads = original.clone();
    let mut frame = scene.compose(res, 5., [700., 213.], 127, "", false, &mut uploads, true);
    let (eye, yaw, pitch) = frame.render_camera_override.unwrap();
    let render = |gpu: &mut HeadlessRenderer, frame: &FrameExtras| {
        let light = Some(scene.lightmap());
        if vk {
            gpu.render_vk_fast_rgba(eye, yaw, pitch, model::FOV, frame, light, [1., 1.], &[])
        } else {
            gpu.render_rgba(eye, yaw, pitch, model::FOV, frame, light, [1., 1.], &[])
        }.unwrap().1
    };
    let save = |label: &str, rgba: &[u8]| {
        if let Some(dir) = std::env::var_os("VALKYRIA_NIGHT_SHOTS") {
            std::fs::write(std::path::PathBuf::from(dir).join(format!("{label}.png")),
                valkyria_render::client_extras::encode_rgba_png(width, height, rgba).unwrap()).unwrap();
        }
    };
    eprintln!("Frost backend={} adapter={} overlays={}", if vk { "Vulkan" } else { "wgpu" }, gpu.adapter_name(), packs.len());
    gpu.mesh_and_upload_world(&world, Default::default());
    let initial = render(&mut gpu, &frame);
    save("initial", &initial);
    assert!(initial.chunks_exact(4).any(|p| p[0] > 170));
    let mut total = 0;
    for (label, selection) in [("pack", packs.as_slice()), ("default", &[][..]), ("again", packs.as_slice())] {
        frame.keyed_skin_uploads.clear();
        frame.keyed_ui_icon_uploads.clear();
        frame.reload_resource_packs = Some(selection.to_vec());
        scene.prepare_pack_reload(&mut frame);
        gpu.reload_all_resources(resources(selection));
        gpu.mesh_and_upload_world(&world, Default::default());
        let first = render(&mut gpu, &frame);
        save(label, &first);
        frame.reload_resource_packs = None;
        frame.keyed_skin_uploads.clear();
        let next = render(&mut gpu, &frame);
        frame.keyed_skin_uploads.clone_from(&original);
        let restored = render(&mut gpu, &frame);
        save(&format!("{label}-reference"), &restored);
        let diff = |a: &[u8], b: &[u8]| a.chunks_exact(4).zip(b.chunks_exact(4))
            .filter(|(x, y)| x != y).count();
        let first_diff = diff(&first, &restored);
        let next_diff = diff(&next, &restored);
        eprintln!("Frost {label} first_diff={first_diff} next_diff={next_diff}");
        total += first_diff + next_diff;
    }
    assert_eq!(total, 0, "title textures changed after hot reload");
}

#[test]
fn night_is_global_and_reversible_without_changing_the_selected_world() {
    let mut menu = NightMenu::default();
    let mut world = ClientWorld::new();
    let res = ScaledResolution::new(1180, 740, 2, false);
    menu.panel.settings.night = true;
    for scene in [Scene::Castle, Scene::Cathedral, Scene::Lake, Scene::Sakura, Scene::Frost, Scene::Dunes] {
        menu.install_scene(&mut world, scene, 0.);
        let draw = |menu: &mut NightMenu| menu.compose(res, 4., [0.;2], 127, "", false, &mut vec![], false);
        let night = draw(&mut menu);
        assert!(night.sun_verts.is_empty());
        assert_eq!(night.moon_indices.len(), 6);
        assert!(night.sky.unwrap().sky_rgb.iter().all(|v| *v < 0.02));
        assert_eq!(night.shader_state.unwrap().world_time, 18_000);
        assert_eq!(menu.scene, scene);
        menu.panel.settings.night = false;
        let original = draw(&mut menu);
        assert!(original.shader_state.is_none());
        assert_eq!(menu.scene, scene);
        menu.panel.settings.night = true;
    }
}

#[test]
fn scene_switch_preserves_world_and_player_support() {
    let mut world = ClientWorld::new();
    let mut menu = NightMenu::default();
    world.set_block(10, 64, 10, 16);
    for (i, expected) in Scene::ALL.into_iter().filter(|s| *s != Scene::Studio).chain([Scene::Castle]).enumerate() {
        menu.install_scene(&mut world, Scene::parse(expected.label()), i as f64);
        assert_eq!(menu.scene, expected);
        assert_eq!(menu.lights.is_empty(), expected == Scene::Picture);
        assert_eq!(
            world.get_block(10, 64, 10) >> 4,
            match expected {
                Scene::Picture => 0,
                Scene::Castle => 98,
                Scene::Cathedral => 1, // Polished andesite coping.
                Scene::Frost => 80,
                Scene::Dunes => 24,
                _ => 2,
            }
        );
        assert_eq!(world.get_block(10, 65, 10), 0);
        assert_eq!(world.dirty_chunks.len(), world.chunks.len());
        assert_eq!(menu.previous.as_ref().unwrap().get_block(10, 64, 10), 16);
        world.take_unloaded_chunks();
        world.take_dirty_chunks();
    }
    menu.leave(&mut world);
    assert_eq!(world.chunks.len(), 1);
    assert_eq!(world.get_block(10, 64, 10), 16);
}
#[test]
fn cathedral_keeps_both_spires_above_the_controls() {
    let (world, _) = Scene::Cathedral.build();
    // Hollow towers and nave, with both gilded finials reaching the same height.
    for x in [-84, -44] {
        assert_eq!(world.get_block(x, 154, -122) >> 4, 41);
        assert_eq!(world.get_block(x, 64, -122), 0);
    }
    assert_eq!(world.get_block(-64, 54, -143), 0);
    for (width, height) in [(640, 480), (1280, 720), (2560, 1080), (3440, 1440)] {
        let res = ScaledResolution::new(width, height, 0, false);
        let pose = model::Pose::new(res, 0., [0.; 2], Scene::Cathedral);
        for t in [0., 6.28, 18.85] {
            let view = pose.view(res, t);
            let transform = glam::Mat3::from_rotation_x(view.pitch.to_radians())
                * glam::Mat3::from_rotation_y((view.yaw - 180.).to_radians());
            for x in [-83.5, -43.5] {
                let p = transform * (glam::vec3(x, 155., -121.5) - view.eye);
                let focal = 0.5 / (model::FOV.to_radians() * 0.5).tan();
                let left = 0.5 - p.x * focal * height as f32 / (width as f32 * p.z);
                let top = 0.5 + p.y * focal / p.z;
                assert!((0.0..0.45).contains(&left) && (0.02..0.26).contains(&top),
                    "spire outside skyline: {width}x{height}, {left} {top}");
            }
        }
    }
}

#[test]
fn selector_tracks_gui_scale() {
    for (w, h) in [(640, 480), (1280, 720), (1920, 1080), (3440, 1440)] {
        for scale in [0, 1, 2, 3] {
            let res = ScaledResolution::new(w, h, scale, false);
            let s = res.scale_factor as f32;
            assert!(Scene::hovered(res, [45. * s, 16. * s]));
            assert!(!Scene::hovered(res, [45. * s, 27. * s]));
            assert!(!Scene::hovered(res, [w as f32 * 0.5, h as f32 * 0.5]));
        }
    }
}
#[test]
fn menu_world_is_temporary() {
    let mut world = ClientWorld::new();
    world.set_block(10, 64, 10, 16);
    let before = world.content_version;
    let mut menu = NightMenu {
        previous: Some(NightMenu::swap_world(&mut world, Scene::Lake.build().0)),
        ..Default::default()
    };
    let [x, y, z] = model::FEET.floor().as_ivec3().to_array();
    assert_eq!(world.get_block(x, y - 1, z), 2 << 4);
    assert_eq!(world.get_block(x, y, z), 0);
    let count = world.chunks.len();
    assert_eq!(world.take_dirty_chunks().len(), count);
    world.take_unloaded_chunks();
    menu.leave(&mut world);
    assert_eq!(world.take_unloaded_chunks().len(), count);
    assert_eq!(world.chunks.len(), 1);
    assert_eq!(world.get_block(x, y - 1, z), 16);
    assert_eq!(world.take_dirty_chunks().len(), 1);
    assert!(world.content_version > before);
    menu.leave(&mut world);
    assert!(world.take_unloaded_chunks().is_empty());
}
#[test]
fn accepts_local_and_legacy_skins() {
    let (rgba, guest_slim) = skin::guest();
    assert!(guest_slim, "the bundled guest uses the slim model");
    let original = valkyria_assets::reload_snapshot::decode_png_rgba(skin::GUEST_PNG).unwrap();
    for height in [32, 64] {
        let png = valkyria_render::client_extras::encode_rgba_png(64, height, &original.rgba[..64 * height as usize * 4])
            .unwrap();
        let (decoded, slim) = skin::local(&png).unwrap();
        assert_eq!(decoded.len(), 64 * 64 * 4);
        assert_eq!(slim, height == 64 && guest_slim);
        assert_eq!(decoded[64 * 10 * 4..64 * 11 * 4], rgba[64 * 10 * 4..64 * 11 * 4]);
    }
    assert!(skin::local(b"invalid").is_none());
}
#[test]
fn wave_stays_in_right_gutter() {
    for (w, h) in [
        (640, 480),
        (1280, 720),
        (854, 480),
        (1920, 1080),
        (2560, 1440),
        (3440, 1440),
        (1024, 768),
    ] {
        for scale in [0, 1, 2, 3] {
            let res = ScaledResolution::new(w, h, scale, false);
            let right = ((res.scaled_width / 2 + 100) * res.scale_factor) as f32;
            for (scene, i) in Scene::ALL.into_iter().flat_map(|s| (0..96).map(move |i| (s, i))) {
                let pose = model::Pose::new(res, i as f32 * 0.05, [0., 0.], scene);
                let view = pose.view(res, i as f32);
                let batch = pose.draw(&view, i % 2 == 1, 127);
                assert!(!batch.verts.is_empty());
                let camera = glam::Mat3::from_rotation_x(view.pitch.to_radians())
                    * glam::Mat3::from_rotation_y((view.yaw - 180.).to_radians());
                for v in batch.verts {
                    let p = camera * (glam::Vec3::from_array(v.pos) - view.eye);
                    let focal = h as f32 * 0.5 / (model::FOV.to_radians() * 0.5).tan();
                    let x = w as f32 * 0.5 - p.x * focal / p.z;
                    let y = h as f32 * 0.5 + p.y * focal / p.z;
                    assert!(
                        x > right && x < w as f32 && y > 0. && y < h as f32,
                        "{scene:?} {w}x{h} {scale} {x} {y} ({right})"
                    );
                    assert!(v.uv.iter().all(|c| (0.0..=1.0).contains(c)));
                }
            }
        }
    }
}

// Website-only daylight pass. Keep the Frost geometry, camera and tree position
// identical to the night capture so changing theme never shifts the skyline.
fn winter_daylight(frame: &mut FrameExtras) -> LightmapParams {
    use glam::{Vec3, vec3};
    use valkyria_render::LineVertex;
    let eye = Vec3::from_array(frame.render_camera_override.unwrap().0.map(|v| v as f32));
    let mut sky = valkyria_particles::sky::compute_sky_189(5500, 0.);
    let horizon = vec3(0.96, 0.96, 1.);
    let zenith = vec3(0.32, 0.66, 0.98);
    sky.sky_rgb = zenith.to_array();
    sky.fog_rgb = horizon.to_array();
    frame.sky = Some(sky);
    frame.fog_override = Some(([0.81, 0.90, 1.], 36., 178.));
    frame.sky_backdrop_verts.clear();
    frame.sky_backdrop_indices.clear();
    frame.moon_verts.clear();
    frame.moon_indices.clear();
    let sun = vec3(16., 45., -100.);
    valley::quad(
        &mut frame.sun_verts, &mut frame.sun_indices, eye + sun,
        Vec3::X * 21., -Vec3::Y * 21., [1., 1.], 1.,
    );
    // High, thin bands of cloud over the square.
    const COLS: u32 = 201;
    for row in 0..=72 {
        let y = row as f32 * 2. - 38.;
        for col in 0..COLS {
            let x = col as f32 * 2. - 200.;
            let mut color = horizon.lerp(zenith, (y / 65.).clamp(0., 1.).sqrt());
            let band = (y * 0.42 + 0.72 * (x * 0.065).sin()).cos()
                + 0.53 * (x * 0.12 + y * 0.22).sin() + 0.38 * (x * 0.046 - y * 0.2).sin();
            color = color.lerp(Vec3::ONE, ((band - 0.94) * 0.6).clamp(0., 0.45));
            let halo = 1. / (1. + ((x - sun.x) / 18.).powi(2) + ((y - sun.y) / 15.).powi(2));
            color += vec3(0.55, 0.31, 0.09) * halo;
            frame.sky_backdrop_verts.push(LineVertex {
                pos: (eye + vec3(x, y, -100.)).to_array(), color: color.extend(1.).to_array(),
            });
            if row > 0 && col > 0 {
                let b = row * COLS + col;
                let a = b - COLS;
                frame.sky_backdrop_indices.extend([a-1, a, b-1, b-1, a, b]);
            }
        }
    }
    // Keep the colored bulbs but tone down their additive halos in the sunlight.
    for batch in frame.lit_entity_batches.iter_mut().filter(|b| b.additive) {
        for vertex in &mut batch.verts {
            for channel in &mut vertex.color[..3] {
                *channel *= 0.43;
            }
        }
    }
    LightmapParams { sun_brightness: 1., gamma_setting: 0.44, ..Default::default() }
}

#[test]
#[ignore = "Uses local game resources and GPU; set VALKYRIA_NIGHT_SHOTS to save frames"]
fn render_night_menu() {
    use valkyria_render::{HeadlessRenderer, RenderResources};
    // A selected pack and optional raw frames let us review the same scene on the live renderer.
    let packs = std::env::var_os("VALKYRIA_NIGHT_PACK")
        .map(std::path::PathBuf::from)
        .into_iter()
        .collect::<Vec<_>>();
    let mut clip = std::env::var_os("VALKYRIA_NIGHT_CLIP").map(|p| std::fs::File::create_new(p).unwrap());
    let snapshot = valkyria_assets::reload_snapshot::build_resource_reload_snapshot(
        crate::test_assets::client_jar(),
        &packs,
        None,
        "en_US",
        0,
    )
    .unwrap();
    crate::app_controller::sync_font_metrics_from_snapshot(&snapshot);
    let mut gpu = HeadlessRenderer::new(1280, 720, RenderResources::from_reload_snapshot(&snapshot, None));
    if std::env::var_os("VALK_CHECK_SIGNS").is_some(){
        let mut verts=vec![];let mut indices=vec![];
        valkyria_models::build_sign_text_mesh([0.;3],false,0.,&["A\u{0416}\u{4e2d}\u{3042}\u{d55c}".into(),String::new(),String::new(),String::new()],&mut verts,&mut indices);
        let pages=verts.chunks_exact(4).map(|quad|((quad[0].uv[1]*16.) as u8)*16+(quad[0].uv[0]*16.) as u8).collect::<Vec<_>>();
        assert_eq!(pages,[0xd8,4,0x4e,0x30,0xd5]);
    }
    eprintln!("Menu GPU: {} ({})", gpu.adapter_name(), gpu.backend_name());
    eprintln!("Menu preview backend: {}", if gpu.has_vk_fast() && std::env::var_os("VALKYRIA_NIGHT_WGPU").is_none() {"VkFast"} else {"wgpu"});
    if let Some(pack_name) = std::env::var_os("VALK_PREVIEW_SHADER") {
        use valkyria_render::{shaderpack, valk_shaders};
        let entry = if pack_name == "native" {
            valk_shaders::valk_native_shader_entry()
        } else {
            let path = std::path::PathBuf::from(pack_name);
            shaderpack::ShaderPackEntry {
                name: path.file_name().unwrap().to_string_lossy().into_owned(),
                is_zip: path.is_file(),
                path,
            }
        };
        let pack = shaderpack::compile_shader_pack_with_overrides(&entry, 0, None, Default::default()).unwrap();
        gpu.set_shader_pack(Some(pack)).expect("mount preview shader");
        assert!(gpu.has_shader_pack());
    }
    let mut scene = NightMenu {
        accent: [0.75, 0.72, 1., 1.],
        since: Some(0.),
        ..Default::default()
    };
    if std::env::var_os("VALKYRIA_NIGHT_LAKE").is_some() {
        scene.scene = Scene::Lake;
    }
    scene.panel.settings.night = std::env::var_os("VALK_PREVIEW_NIGHT").is_some();
    let preview_scene = std::env::var("VALKYRIA_NIGHT_SCENE").ok();
    if let Some(name) = &preview_scene {
        scene.scene = Scene::parse(name);
    }
    if let Some(path) = std::env::var_os("VALKYRIA_NIGHT_PNG") {
        scene.panel.photo = appearance::load_png(std::path::Path::new(&path), false).unwrap();
        scene.scene = Scene::Picture;
    }
    let start = std::time::Instant::now();
    let (world, lights) = if scene.scene == Scene::Studio {
        let built = studio::preview();
        scene.studio.active = std::env::var("VALK_PREVIEW_EXHIBIT")
            .ok().as_deref().and_then(studio::Exhibit::parse);
        scene.studio.sky = Some(built.sky);
        scene.studio.pitch = Some(built.pitch);
        scene.studio.stage = built.stage;
        if let Some(stage) = &mut scene.studio.stage {
            stage.prepare(std::env::var_os("VALK_STUDIO_FAST").is_some(), false);
        }
        (built.world, built.lights)
    } else {
        scene.scene.build()
    };
    let count: usize = world.chunks.values().flat_map(|c| c.sections.iter().flatten()).map(|s| s.non_air_count as usize).sum();
    eprintln!("{:?}: {count} blocks, {} columns, {} halos, {:?} construction", scene.scene, world.chunks.len(), lights.len(), start.elapsed());
    scene.lights = lights;
    gpu.mesh_and_upload_world(&world, Default::default());
    let (preview_skin, preview_slim) = std::env::var_os("VALK_STUDIO_SKIN")
        .map(|path|skin::local(&std::fs::read(path).expect("Cannot read preview skin"))
            .expect("Expected a 64x64 or 64x32 skin PNG"))
        .unwrap_or_else(skin::guest);
    scene.slim = preview_slim;
    let mut uploads = vec![
        (PLAYER, preview_skin),
        (valley::GLOW, valley::glow_texture()),
    ];
    let mut previous = Vec::new();
    let menu_font = std::sync::Arc::new(valkyria_ui::modern_font::ModernFontAtlas::try_load_bundled().unwrap());
    scene.motion.font = Some(menu_font.clone());
    let mut uploaded_font = false;
    let glass_preview = std::env::var_os("VALK_STUDIO_GLASS").is_some();
    scene.skip_glass_blur = std::env::var_os("VALK_STUDIO_FAST").is_some();
    if scene.cinematic() && !scene.uses_cinema_menu() {
        scene.motion.minecraft_text = true;
    }
    // Measure the animated menu with offscreen Vulkan, without screenshot readback.
    if std::env::var_os("VALK_STUDIO_BENCH").is_some() {
        assert!(gpu.has_vk_fast() && scene.cinematic());
        gpu.resize(1920, 1080);
        let res = ScaledResolution::new(1920, 1080, 2, false);
        let mut timings = Vec::new();
        for run in 0..8 {
            let start = std::time::Instant::now();
            for i in 0..120 {
                let t = (run * 120 + i) as f64 / 120.;
                let mut frame =
                    scene.compose(res, t, [1010., 524.], 127, "", false, &mut uploads, true);
                if !uploaded_font {
                    let (w, h) = menu_font.dimensions();
                    frame.keyed_ui_icon_uploads.push((
                        valkyria_ui::modern_font::PINNED_MODERN_FONT_ATLAS_KEY,
                        w,
                        h,
                        menu_font.rgba().to_vec(),
                    ));
                    uploaded_font = true;
                }
                let (eye, yaw, pitch) = frame.render_camera_override.unwrap();
                gpu.render_vk_fast_bench(
                    eye,
                    yaw,
                    pitch,
                    model::FOV,
                    &frame,
                    Some(scene.lightmap()),
                    [1., 1.],
                    &[],
                );
            }
            gpu.wait_vk_idle();
            if run > 0 {
                timings.push(start.elapsed().as_secs_f64() * 1000. / 120.);
            }
        }
        timings.sort_by(f64::total_cmp);
        eprintln!(
            "Nightfall bench 1080p: {} median {:.4} ms, 7 runs {:?}, last {:?}",
            gpu.adapter_name(),
            timings[3],
            timings,
            gpu.last_gpu_perf_us()
        );
        return;
    }
    let catalog_clip=clip.is_some() && std::env::var_os("VALK_CATALOG_CLIP").is_some();
    let polish_clip = clip.is_some() && std::env::var_os("VALK_POLISH_CLIP").is_some();
    let mut demo=valkyria_ui::overlay_state::OverlayRuntime::default();
    let mut demo_ui=valkyria_ui::overlay_ui::OverlayUiState::default();
    let frames = if catalog_clip || polish_clip { 210 } else if clip.is_some() { 144 } else { 0 };
    let sequence = (0..frames).map(|i| ("video", i as f64 / 30., 1280, 720, 2));
    // Optional website captures use the same shaders, assets and controls as the client.
    use valkyria_ui::overlay_state::ModId;
    let catalog: Vec<_> = ModId::ALL.into_iter().map(|id| (format!("mods_site_{id:?}"), id)).collect();
    let site = std::env::var_os("VALK_SITE_CATALOG").is_some();
    let catalog_frames = catalog.iter().filter(|_| site).map(|(key,_)| (key.as_str(),4.,1920,1080,2));
    let drag_clip = std::env::var("VALK_MENU_VIEWS").as_deref()==Ok("mods_drag_clip");
    let hud_clip = std::env::var("VALK_MENU_VIEWS").as_deref()==Ok("hud_clip");
    let frames = (0..if drag_clip { 38 } else if hud_clip {90} else { 0 }).map(|i| (if hud_clip {"hud_clip"} else {"mods_drag_clip"},4.0+i as f64/30.,1280,720,2));
    for (name, t, w, h, scale) in sequence.chain(catalog_frames).chain(frames).chain([
        ("glass_center", 4., 1280, 720, 2),
        ("title_tint", 4., 1280, 720, 2),
        ("title_interface", 4., 1280, 720, 2),
        ("title_worlds", 4., 1280, 720, 2),
        ("title_custom", 4., 1280, 720, 2),
        ("title_light_ui", 4., 1280, 720, 2),
        ("title_tiny", 4., 640, 480, 2),
        ("title_wide", 4., 2560, 1385, 2),
        ("site_modern", 4., 1280, 720, 2),
        ("site_modern_black", 4., 1280, 720, 2),
        ("site_modern_light", 4., 1280, 720, 2),
        ("site_modern_small", 4., 854, 480, 2),
        ("site_modern_large", 4., 2560, 1385, 2),
        ("site_gallery", 4., 1280, 720, 2),
        ("site_native", 4., 768, 432, 2),
        ("site_catalog", 4., 480, 270, 2),
        ("site_launcher", 4., 1920, 1080, 2),
        ("site_winter", 4., 2560, 1440, 2),
        ("site_winter_day", 4., 2560, 1440, 2),
        ("site", 4., 1920, 1080, 2),
        ("site_grade", 4., 1920, 1080, 2),
        ("valk_wide", 14., 2560, 1080, 2),
        ("skyline", 4.5, 1920, 1080, 2),
        ("valk", 3.9, 2560, 1385, 2),
        ("valk_pixel", 4., 2560, 1385, 2),
        ("hello", 1.3, 1280, 720, 2),
        ("idle", 4., 1280, 720, 2),
        ("hover", 4.1, 1280, 720, 2),
        ("hover", 4.2, 1280, 720, 2),
        ("pressed", 4.25, 1280, 720, 2),
        ("reset", 4.3, 1280, 720, 2),
        ("reset", 4.4, 1280, 720, 2),
        ("auto", 1.3, 1920, 1080, 0),
        ("small", 1., 640, 480, 0),
        ("compact", 1., 854, 480, 0),
        ("settings", 4., 1280, 720, 2),
        ("title_modern", 4., 1280, 720, 2),
        ("title_pixel", 4., 1280, 720, 2),
        ("title_classic", 4., 1280, 720, 2),
        ("title_compact", 4., 640, 480, 2),
        ("mods_pixel", 4., 1280, 720, 2),
        ("mods_new", 4., 1920, 1080, 2),
        ("mods_palette_preferences", 4., 1706, 804, 2),
        ("mods_matte_palette_preferences", 4., 1706, 804, 2),
        ("mods_native_palette_preferences", 4., 1706, 804, 2),
        ("mods_native_palette", 4., 1706, 804, 2),
        ("mods_palette_icons_preferences", 4., 1706, 804, 2),
        ("mods_native_palette_wide", 4., 1706, 804, 2),
        ("mods_native_palette_small_preferences", 4., 854, 480, 2),
        ("mods_native_palette_small", 4., 854, 480, 2),
        ("mods_matte_palette", 4., 1706, 804, 2),
        ("mods_palette", 4., 1706, 804, 2),
        ("mods_rail", 4., 1736, 841, 2),
        ("mods_v2_edit_hotbar", 4., 1706, 804, 2),
        ("mods_v2_preferences", 4., 1706, 804, 2),
        ("mods_v2_hotbar", 4., 1706, 804, 2),
        ("mods_v2_small_preferences", 4., 854, 480, 2),
        ("mods_v2_small_hotbar", 4., 854, 480, 2),
        ("mods_v2_85_preferences", 4., 2560, 1440, 2),
        ("mods_v2_85_hotbar", 4., 2560, 1440, 2),
        ("mods_native_v2_hotbar", 4., 1280, 720, 2),
        ("mods_glass_laptop_preferences", 4., 1366, 768, 2),
        ("mods_glass_glow_top", 4., 1366, 768, 2),
        ("mods_glass_glow_bottom", 4., 1366, 768, 2),
        ("mods_glass_laptop", 4., 1366, 768, 2),
        ("mods_glass_1080_preferences", 4., 1920, 1080, 2),
        ("mods_glass_ultra_preferences", 4., 3840, 2160, 2),
        ("mods_glass_70_preferences", 4., 1280, 720, 2),
        ("mods_glass_picker", 4., 1920, 1080, 2),
        ("mods_glass_picker_small", 4., 854, 480, 2),
        ("mods_glass_counter", 4., 1920, 1080, 2),
        ("mods_glass_counter_style", 4., 1920, 1080, 2),
        ("mods_glass_counter_small", 4., 854, 480, 2),
        ("mods_glass_fire", 4., 1440, 810, 2),
        ("mods_glass_ping", 4., 1920, 960, 2),
        ("mods_glass_ping_key",4.,1920,960,2),
        ("mods_glass_ping_move",4.,1920,960,2),
        ("mods_glass_ping_reset",4.,1920,960,2),
        ("mods_glass_ping_switch",4.,1920,960,2),
        ("mods_glass_ping_light", 4., 1920, 960, 2),
        ("mods_glass_ping_matte", 4., 1920, 960, 2),
        ("mods_glass_coordinates", 4., 1920, 1080, 2),
        ("mods_glass_nametags", 4., 1920, 1080, 2),
        ("mods_glass_preferences", 4., 1693, 826, 2),
        ("mods_glass_small_preferences", 4., 854, 480, 2),
        ("mods_glass_scaled_preferences", 4., 2560, 1440, 2),
        ("mods_glass_qol", 4., 1280, 605, 2),
        ("mods_glass_small", 4., 854, 480, 2),
        ("mods_matte", 4., 1736, 841, 2),
        ("mods_matte_small", 4., 854, 480, 2),
        ("mods_matte_preferences", 4., 1280, 720, 2),
        ("mods_native_rail", 4., 1736, 841, 2),
        ("mods_native", 4., 1440, 900, 2),
        ("mods_native_cape", 4., 1280,720,2),
        ("mods_native_kill", 4., 1280,720,2),
        ("mods_native_layers", 4., 1280,720,2),
        ("mods_native_particles", 4., 1179, 709, 2),
        ("mods_native_hd", 4., 1920, 1080, 2),
        ("mods_native_small", 4., 854, 480, 2),
        ("mods_native_aim", 4., 1280, 720, 2),
        ("mods_native_zoom", 4., 1280, 720, 2),
        ("mods_native_settings", 4., 1280, 720, 2),
        ("mods_native_profiles", 4., 1280, 720, 2),
        ("mods_native_keybinds", 4., 1280, 720, 2),
        ("mods_native_preferences", 4., 1280, 720, 2),
        ("mods_smooth", 4., 1280, 720, 2),
        ("mods", 4., 1280, 720, 2),
        ("mods_wide", 4., 1280, 638, 2),
        ("mods_scroll", 4., 1280, 720, 2),
        ("mods_end", 4., 1280, 720, 2),
        ("mods_classic", 4., 1280, 720, 2),
        ("mods_popover",4.,1280,720,2),
        ("mods_popover_small",4.,854,480,2),
        ("mods_popover_light",4.,1440,810,2),
        ("mods_gallery_light",4.,1280,720,2),
        ("mods_wardrobe_fit_light",4.,1280,720,2),
        ("mods_polish_preferences",4.,1440,810,2),
        ("mods_studio_wide",4.,1920,960,2),
        ("mods_rhythm",4.,1440,810,2),
        ("mods_divider",4.,1440,810,2),
        ("mods_divider_small",4.,854,480,2),
        ("mods_divider_wide",4.,1920,1080,2),
        ("mods_hud_cards",4.,1440,810,2),
        ("mods_hud_low",4.,1440,810,2),
        ("mods_quick_preview",4.,1440,810,2),
        ("mods_metrics_fullbright",4.,1440,810,2),
        ("mods_metrics_speed",4.,1440,810,2),
        ("mods_metrics_direction",4.,1440,810,2),
        ("mods_metrics_biome",4.,1440,810,2),
        ("mods_metrics_world",4.,1440,810,2),
        ("mods_metrics_session",4.,1440,810,2),
        ("mods_metrics_health",4.,1440,810,2),
        ("mods_metrics_saturation",4.,1440,810,2),
        ("mods_metrics_frametime",4.,1440,810,2),
        ("mods_metrics_coords",4.,1440,810,2),
        ("mods_metrics_clock",4.,1440,810,2),
        ("mods_metrics_combat",4.,1440,810,2),
        ("mods_metrics_armor",4.,1440,810,2),
        ("mods_metrics_effects",4.,1440,810,2),
        ("mods_metrics_chat",4.,1440,810,2),
        ("mods_metrics_weather",4.,1440,810,2),
        ("mods_metrics_time",4.,1440,810,2),
        ("mods_metrics_tooltips",4.,1440,810,2),
        ("mods_metrics_disconnect",4.,1440,810,2),
        ("mods_metrics_custom",4.,1440,810,2),
        ("mods_metrics_compact",4.,854,480,2),
        ("mods_metrics_light",4.,1440,810,2),
        ("mods_metrics_editor",4.,1440,810,2),
        ("mods_metrics_live",4.,1440,810,2),
        ("mods_metrics_library",4.,1440,810,2),
        ("mods_unbind",4.,1440,810,2),
        ("mods_unbind_empty",4.,1440,810,2),
        ("mods_unbind_light",4.,1440,810,2),
        ("mods_unbind_small",4.,854,480,2),
        ("mods_unbind_list",4.,1440,810,2),
        ("mods_type_search",4.,1440,810,2),
        ("mods_type_landing",4.,1440,810,2),
        ("mods_type_palette",4.,1440,810,2),
        ("mods_type_light",4.,1440,810,2),
        ("mods_toast_preview",4.,1440,810,2),
        ("mods_inspect_group",4.,1440,810,2),
        ("mods_inspect_menu",4.,1440,810,2),
        ("mods_inspect_grid",4.,1440,810,2),
        ("mods_reticle", 4., 1440, 810, 2),
        ("mods_reticle_hover", 4., 1440, 810, 2),
        ("mods_reticle_opacity", 4., 1440, 810, 2),
        ("mods_reticle_dot", 4., 1440, 810, 2),
        ("mods_reticle_circle", 4., 1440, 810, 2),
        ("mods_reticle_pixels", 4., 1440, 810, 2),
        ("mods_reticle_image", 4., 1440, 810, 2),
        ("mods_reticle_saved", 4., 1440, 810, 2),
        ("mods_reticle_tiny", 4., 854, 480, 2),
        ("mods_reticle_light", 4., 1440, 810, 2),
        ("mods_reticle_narrow", 4., 1024, 760, 2),
        ("mods_reticle_hud", 4., 1440, 810, 2),
        ("mods_reticle_wide", 4., 1920, 960, 2),
        ("mods_reticle_sky", 4., 1440, 810, 2),
        ("mods_reticle_motion", 4., 1440, 810, 2),
        ("mods_reticle_keys", 4., 1440, 810, 2),
        ("mods_inspect", 4., 1440, 810, 2),
        ("mods_inspect_hover", 4., 1440, 810, 2),
        ("mods_inspect_fold", 4., 1440, 810, 2),
        ("mods_inspect_light", 4., 1440, 810, 2),
        ("mods_inspect_rose", 4., 1440, 810, 2),
        ("mods_inspect_tiny", 4., 854, 480, 2),
        ("mods_inspect_search", 4., 1440, 810, 2),
        ("mods_inspect_reset", 4., 1440, 810, 2),
        ("mods_inspect_number", 4., 1440, 810, 2),
        ("mods_inspect_zoom", 4., 1440, 810, 2),
        ("mods_inspect_capes", 4., 1440, 810, 2),
        ("mods_inspect_block", 4., 1440, 810, 2),
        ("mods_feedback", 4., 1366,768,2),
        ("mods_feedback_light", 4., 1366,768,2),
        ("mods_feedback_rose", 4., 1366,768,2),
        ("mods_feedback_matte", 4., 1366,768,2),
        ("mods_feedback_glass", 4., 1366,768,2),
        ("mods_feedback_prefs", 4., 1366,768,2),
        ("mods_feedback_flat", 4., 1366,768,2),
        ("mods_feedback_settings", 4., 1366,768,2),
        ("mods_feedback_tiny", 4., 854,480,2),

        ("mods_reorder",4.,1440,810,2),
        ("opt_reorder",4.,1280,720,2),
        ("mods_private",4.,1920,1080,2),
        ("mods_private_prefs",4.,1440,810,2),
        ("mods_private_editor",4.,1440,810,2),
        ("terrain_loading",4.,1280,720,2),
        ("draft_selection",4.,1280,720,3),
        ("draft_small",4.,854,480,2),
        ("draft_long",4.,640,480,2),
        ("hud_demo",4.,1280,720,2),("hud_tip_demo",4.,1280,720,2),
        ("chat_heads",4.,1280,720,3),
        ("chat_anim",4.,1280,720,3),
        ("chat_wings",4.,1280,720,3),
        ("chat_hidden",4.,1280,720,3),
        ("chat_small",4.,854,480,2),
        ("tab_badges",4.,1280,720,3),
        ("tab_private",4.,1280,720,3),
        ("tab_heads",4.,1280,720,3),
        ("tab_native",4.,854,480,1),
        ("tab_crowded",4.,640,480,2),
        ("tab_compact",4.,854,480,2),
        ("private_pause",4.,1280,720,2),
        ("private_title",4.,1280,720,2),
        ("mods_playback",4.,2203,1097,2),
        ("mods_playback_small",4.,854,480,2),
        ("mods_playback_paused",4.,1440,810,2),
        ("mods_teal",4.,2023,1097,2),
        ("mods_teal_focus",4.,2023,1097,2),
        ("mods_teal_hover",4.,2023,1097,2),
        ("mods_teal_small",4.,854,480,2),
        ("mods_teal_light",4.,1440,810,2),
        ("mods_rhythm_scroll",4.,1440,810,2),
        ("mods_rhythm_search",4.,1440,810,2),
        ("mods_rhythm_pink",4.,2258,1097,2),
        ("mods_studio_ru",4.,1440,810,2),
        ("mods_studio_compact",4.,854,480,2),
        ("mods_polish_gallery",4.,1440,810,2),
        ("mods_polish_cape",4.,1440,810,2),
        ("mods_preferences", 4., 1280, 720, 2),
        ("mods_profile_preferences", 4., 1706, 804, 2),
        ("mods_laptop_preferences", 4., 1149, 539, 2),
        ("mods_defaults_preferences", 4., 1280, 720, 2),
        ("mods_defaults_grid_preferences", 4., 1280, 720, 2),
        ("mods_motion", 4., 1280, 720, 2),
        ("mods_motion_pixel", 4., 1280, 720, 2),
        ("mods_chat_tools",4.,1440,810,2),
        ("mods_self_label",4.,1440,810,2),
        ("mods_swing_controls",4.,1440,810,2),
        ("mods_particles", 4., 1280, 720, 2),
        ("mods_profiles", 4., 1280, 720, 2),
        ("mods_search", 4., 1280, 720, 2),
        ("mods_black", 4., 1280, 720, 2),
        ("mods_black_preferences", 4., 1280, 720, 2),
        ("mods_black_profiles", 4., 1280, 720, 2),
        ("mods_black_coordinates", 4., 1280, 720, 2),
        ("mods_wardrobe_new",4.,1440,810,2),
        ("mods_wardrobe_fit_new",4.,1280,720,2),
        ("mods_wardrobe_hats",4.,1440,810,2),
        ("mods_wardrobe_fit_hats",4.,1280,720,2),
        ("mods_wardrobe_poppy",4.,1280,720,2),
        ("mods_wardrobe_poppy_small",4.,854,480,2),
        ("mods_wardrobe_tide",4.,1440,810,2),
        ("mods_wardrobe_koi",4.,1440,810,2),
        ("mods_wardrobe_all",4.,1440,810,2),
        ("approach_end",4.,1280,720,2),
        ("approach_mid",4.,1280,720,2),
        ("persona_raven",1.3,1280,720,2),
        ("approach_raven",1.55,1280,720,2),
        ("mods_wardrobe_fit_raven",1.84,1280,720,2),
        ("persona_equipped",4.,1280,720,2),
        ("persona_compact",4.,847,538,2),
        ("persona_compact_wave",1.3,847,538,2),
        ("persona_compact_tiny",4.,640,480,2),
        ("persona_compact_wide",4.,1920,1080,3),
        ("persona_compact_raven",1.3,854,480,2),
        ("opt_lock_confirm",4.,1280,720,2),
        ("opt_locked",4.,1280,720,2),
        ("opt_world_options",4.,1280,720,2),
        ("persona",4.,1280,720,2),
        ("mods_wardrobe_fit_front",4.,1280,720,2),
        ("mods_wardrobe_fit_large_wings",4.,2554,1327,3),
        ("mods_wardrobe_fit",4.,1280,720,2),
        ("mods_wardrobe_fit_small",4.,854,480,2),
        ("mods_wardrobe_fit_outfit",4.,1280,720,2),
        ("mods_wardrobe_fit_wings",4.,960,540,2),
        ("mods_radio_world",4.,1280,720,2),
        ("mods_radio_detail",4.,1440,810,2),
        ("mods_radio_small",4.,854,480,2),
        ("mods_radio_search",4.,1280,720,2),
        ("mods_radio_playing",4.,1280,720,2),
        ("mods_radio_violet",4.,1280,720,2),
        ("mods_radio_city",4.,1280,720,2),
        ("mods_radio_list",4.,960,540,2),
        ("mods_radio",4.,1280,720,2),
        ("mods_wardrobe_scroll",4.,1280,720,2),
        ("mods_editor_library_scroll",4.,1280,720,2),
        ("mods_sky_type",4.,1280,720,2),
        ("mods_wardrobe", 4., 1280, 720, 2),
        ("mods_wardrobe_small", 4., 854, 480, 2),
        ("mods_wardrobe_wings", 4., 1280, 720, 2),
        ("mods_wardrobe_native", 4., 1280, 720, 2),
        ("mods_wardrobe_outfit", 4., 1440, 810, 2),
        ("mods_keys", 4., 1280, 720, 2),
        ("mods_bind", 4., 1280, 720, 2),
        ("mods_bound", 4., 1280, 720, 2),
        ("mods_keybinds", 4., 1280, 720, 2),
        ("mods_keybinds_all", 4., 1280, 720, 2),
        ("mods_editor", 4., 1440, 810, 2),
        ("mods_editor_snap", 4., 1280, 720, 2),
        ("mods_editor_snap_small", 4., 854, 480, 2),
        ("mods_editor_coordinates",4.,1274,720,2),
        ("mods_editor_color",4.,1274,720,2),
        ("mods_editor_color_small",4.,640,360,2),
        ("mods_editor_clock",4.,1257,680,2),
        ("mods_editor_library_medium",4.,1257,680,2),
        ("mods_editor_library", 4., 1440, 810, 2),
        ("mods_editor_library_small",4.,854,480,2),
        ("mods_editor_counter", 4., 1440, 810, 2),
        ("mods_editor_locked", 4., 1440, 810, 2),
        ("mods_editor_small", 4., 854, 480, 2),
        ("mods_editor_keys", 4., 1280, 720, 2),
        ("mods_small", 4., 960, 540, 2),
        ("mods_large", 4., 2560, 1385, 2),
        ("custom", 4.1, 1280, 720, 2),
        ("opt_servers", 4., 1280, 720, 2),
        ("opt_rename", 4., 1280, 720, 2),
        ("opt_custom_world", 4., 1280, 720, 2),
        ("opt_confirm", 4., 1280, 720, 2),
        ("opt_add", 4., 1280, 720, 2),
        ("opt_lan", 4., 1280, 720, 2),
        ("opt_direct", 4., 1280, 720, 2),
        ("opt_join", 4., 1280, 720, 2),
        ("opt_disconnect", 4., 1280, 720, 2),
        ("opt_disconnect_reason", 4., 1280, 720, 2),
        ("opt_disconnect_small", 4., 640, 490, 2),
        ("options", 4., 1280, 720, 2),
        ("options_large", 4., 2560, 1385, 2),
        ("opt_video", 4., 1280, 720, 2),
        ("opt_video_large", 4., 2560, 1385, 2),
        ("opt_video_small", 4., 640, 480, 2),
        ("opt_video_custom", 4., 1280, 720, 3),
        ("opt_controls", 4., 1280, 720, 2),
        ("opt_controls_search", 4., 1280, 720, 2),
        ("pause", 4., 1280, 720, 2),
        ("opt_light", 4., 1280, 720, 2),
        ("opt_worlds", 4., 1280, 720, 2),
        ("opt_create", 4., 1280, 720, 2),
        ("opt_flat", 4., 1280, 720, 2),
        ("opt_sound", 4., 1280, 720, 2),
        ("opt_events", 4., 1280, 720, 2),
        ("opt_events_small", 4., 640, 480, 2),
        ("opt_packs", 4., 1280, 720, 2),
        ("opt_packs_search",4.,1280,720,2),
        ("opt_packs_small",4.,640,480,2),
        ("opt_packs_drag",4.,1280,720,2),
        ("opt_language", 4., 1280, 720, 2),
        ("opt_skin", 4., 1280, 720, 2),
        ("opt_chat", 4., 1280, 720, 2),
        ("opt_shaders", 4., 1280, 720, 2),
        ("opt_shader_options", 4., 1280, 720, 2),
        ("opt_small", 4., 640, 480, 2),
    ]) {
        if site && name.starts_with("mods_site_") {
            // Capture every entry, even if the regular preview list is filtered.
        } else if let Ok(views) = std::env::var("VALK_MENU_VIEWS") {
            if !views.split(',').any(|v| v == name) { continue; }
        } else if name.starts_with("site") {
            continue;
        } else if preview_scene.is_some() && name != "skyline" && !name.starts_with("valk") && !name.starts_with("title_") && !matches!(name, "hello" | "idle" | "small" | "auto" | "settings") {
            continue;
        }
        // Preserve readable text when the website's image preview is expanded.
        let (w,h) = if scene.scene == Scene::Studio && name == "skyline" && std::env::var_os("VALK_STUDIO_4K").is_some() {
            (3840, 2160)
        } else if site && name.starts_with("mods") { (1920,1080) } else { (w,h) };
        if gpu.width() != w || gpu.height() != h {
            gpu.resize(w, h);
        }
        let res = ScaledResolution::new(w, h, scale, false);
        let cursor = match name {
            "video" if scene.uses_cinema_menu() => match (t * 1.5) as usize {
                1 => [144., 315.], 2 => [144., 359.], 3 => [144., 418.],
                4 => [144., 463.], 5 => [144., 315.], _ => [840., 388.],
            },
            "video" if (0.65..1.65).contains(&t) => [640., 296.],
            "video" if (1.65..2.6).contains(&t) => [640., 324.],
            "video" if (2.6..3.3).contains(&t) => [540., 464.],
            "video" if (3.5..4.2).contains(&t) => [60., 32.],
            "persona" | "persona_equipped" => [1010.,380.],
            "hover" | "pressed" => [640., 324.],
            _ => [w as f32 * 0.55, h as f32 * 0.36],
        };
        scene.motion.pressed = (name == "pressed").then_some(MainMenuAction::Singleplayer);
        scene.motion.menu_style = if name == "title_classic" {
            valkyria_ui::overlay_state::MenuStyle::Minecraft
        } else {
            valkyria_ui::overlay_state::MenuStyle::Modern
        };
        scene.motion.minecraft_text = matches!(name, "title_pixel" | "valk_pixel");
        scene.panel.design = matches!(name, "custom" | "title_tint" | "title_interface" | "title_custom" | "title_controls" | "title_light_ui");
        scene.panel.open = matches!(name, "settings" | "custom" | "site_gallery") || name.starts_with("title_");
        if (glass_preview || scene.cinematic()) && !scene.uses_cinema_menu()
            && !name.starts_with("title_") && name != "custom"
        {
            scene.motion.minecraft_text = true;
        }
        let new_title = name=="glass_center" || name.starts_with("site_modern") || matches!(name,"title_tint"|"title_interface"|"title_worlds"|"title_tiny"|"title_wide"|"title_light_ui");
        scene.panel.launcher_theme=if std::env::var_os("VALK_PREVIEW_RESET_COLORS").is_some(){
            valkyria_ui::menus::TitleTheme::from_launcher(&std::env::var("VALK_MENU_THEME").unwrap_or_default())
        } else if name.contains("light") {valkyria_ui::menus::TitleTheme::Light}
            else if name.contains("black"){valkyria_ui::menus::TitleTheme::Black}
            else {valkyria_ui::menus::TitleTheme::Violet};
        if new_title {scene.motion.minecraft_text=false;}
        scene.panel.settings.theme = (name == "title_interface").then_some(scene.panel.launcher_theme);
        let winter = matches!(name, "site_winter" | "site_winter_day" | "site_launcher");
        let backdrop = winter || matches!(name, "site_native" | "site_catalog");
        scene.panel.settings.hide_player = backdrop || matches!(name, "custom" | "skyline");
        if let Some(stage) = &mut scene.studio.stage {
            stage.prepare(std::env::var_os("VALK_STUDIO_FAST").is_some(), name == "site_launcher");
        }
        // Exercise the real frame clock and controls without writing local preferences.
        let polish = name == "video" && polish_clip;
        let tick = (t * 30.).round() as u32;
        let cursor = if polish {
            scene.panel.open = tick >= 10 && tick < 96;
            scene.panel.design = tick >= 30;
            scene.panel.settings.theme = match tick {
                46..=62 => Some(valkyria_ui::menus::TitleTheme::Violet),
                63.. => Some(valkyria_ui::menus::TitleTheme::Black),
                _ => None,
            };
            scene.motion.minecraft_text = (77..88).contains(&tick);
            match tick {
                0..=17 => [90., 32.],
                18..=34 => [264., 91.],
                35..=52 => [172., 145.],
                53..=68 => [248., 145.],
                69..=82 => [292., 230.],
                _ => [192., 230.],
            }
        } else { cursor };
        let demo_frame = name == "video" && (catalog_clip || polish && tick >= 96);
        scene.set_private_mode(name == "private_title");
        let settings = demo_frame || name.starts_with("opt") || name.starts_with("mods");
        scene.approach=if name.starts_with("mods_wardrobe_fit"){1.}else if name=="approach_end"{1.}else if name=="approach_mid"||name=="approach_raven"{0.5}else{0.};
        scene.fitting_view=None;
        scene.fitting_scale=None;
        scene.outfit=if name.ends_with("_raven"){
            [Some(valkyria_ui::overlay_ui::wardrobe::Item::Raven),None,None]
        }else if name.starts_with("persona_compact") {
            use valkyria_ui::overlay_ui::wardrobe::Item;
            [Some(Item::Pitch),Some(Item::Print037),None]
        }else if name=="persona_equipped" {
            use valkyria_ui::overlay_ui::wardrobe::Item;
            [Some(Item::Rose),Some(Item::Tide),None]
        }else{[None;3]};
        let mut extras = scene.compose(
            res,
            t,
            cursor,
            127,
            "Thousands of colors!",
            false,
            &mut uploads,
            !name.starts_with("approach_") && !settings && !backdrop && !name.starts_with("chat_") && !name.starts_with("draft_") && !name.starts_with("hud_") && !name.starts_with("tab_") && !matches!(name, "pause" | "private_pause" | "skyline" | "site" | "site_grade"),
        );
        if scene.scene == Scene::Frost && (winter || matches!(name, "site" | "site_grade")) {
            // Leave falling particles to the site's motion and snowfall controls.
            extras.lit_entity_batches.retain(|b| !b.translucent);
        }
        if name == "site_grade" {
            extras.world_blur = valkyria_render::post_process::color_grade(6, 4, 4);
        }
        if name.starts_with("draft_") {
            let mut draft=valkyria_ui::ChatInputState::new();
            if name=="draft_long" {
                draft.open_with("A long message that scrolls while you select and replace the last part of the text.");
                draft.place_cursor(51,true);
            } else {
                draft.open_with("Meet me at the bridge after this round!");
                draft.place_cursor(15,false);
                draft.place_cursor(21,true);
            }
            draft.scroll_to_cursor(res);
            extras.screen_batches=Some(valkyria_ui::screens::build_chat_screen(res,&draft,0.));
        }
        if name.starts_with("chat_") {
            let heads=matches!(name,"chat_heads"|"chat_anim");
            if heads {extras.keyed_ui_icon_uploads.push((PROFILE_ICON,64,64,skin::guest().0));}
            extras.hud=Some(valkyria_ui::VanillaHudState {
                chat_lines:["§7[§bVIP§7] §bNova§f: Anyone up for duels?", "§eAtlas joined the lobby.",
                    "§7<§fWillow§7> §fI'm in!", "§dLumen §7» §fMeet at spawn?"].into_iter()
                    .map(|s|valkyria_ui::ChatMessage{text:s.to_owned(),age_secs:0.}).collect(),
                chat_heads:if heads {vec![Some(PROFILE_ICON),None,Some(PROFILE_ICON),Some(PROFILE_ICON)]}else{vec![]},
                group_chat_heads:false,
                chat_enter:if name=="chat_anim" {0.52}else{1.}, chat_added:1,
                chat_wings:if name=="chat_hidden" {vec![]} else {vec![true,false,false,true]},
                show_crosshair:false,show_survival_bars:false,..Default::default()
            });
        }
        let time = t - 4.;
        if name=="hud_demo" || hud_clip {
            use valkyria_ui::vanilla_hud::{VanillaHudState,ScoreboardData,HudMotion};
            let state = |next:bool| VanillaHudState {
                boss_name: Some("Ender Dragon".into()), boss_health_frac: 0.7,
                health:if next {14.} else {20.}, food_level:if next {17}else{20}, armor:16,
                selected_slot:if next {5}else{1}, xp_progress:if next {0.72}else{0.25}, xp_level:12,
                show_survival_bars:true,
                scoreboard:ScoreboardData{title:"§e§lDUELS".into(),lines:vec![
                    "§bWillow\t6".into(), if next {"§aNova\t8"}else{"§aNova\t5"}.into(),
                    "§dAtlas\t4".into(),"§eFrost\t3".into(),"§6Sage\t2".into(),"§fLumen\t1".into()]},
                ..Default::default()
            };
            let next=(0.45..2.2).contains(&time);
            let mut hud=state(next);
            if time>=0.45 {
                hud.motion=HudMotion::between(&state(!next),&hud,if next {0.45}else{2.2});
                hud.motion.advance(time);
            }
            extras.hud=Some(hud);
        }
        if name=="hud_tip_demo" {
            let mut screen=valkyria_ui::screens::build_inventory_screen(res,&[],None,0.,0.);
            valkyria_ui::screens::push_item_tooltip(&mut screen,res,&[
                "§bDiamond Sword".into(),"§7Sharpness V".into(),"§7Unbreaking III".into(),
                "".into(),"§5§oA blade forged in the mountains and carried through every battle since the beginning of winter.".into(),
                "".into(),"§9+13.25 Attack Damage".into()],397,234);
            extras.screen_batches=Some(screen);
        }
        if name.starts_with("tab_") || (hud_clip && (0.95..1.94).contains(&time)) {
            use valkyria_ui::tab_and_overlays::{TabListState,TabPlayerEntry,build_badged_tab};
            let players = ["Willow","Frost","Nova","Atlas","Vesper","Lumen","Sage","Pixel"].into_iter()
                .enumerate().map(|(i,name)| TabPlayerEntry { name:name.into(), ping_ms: 35+i as i32*25, ..Default::default() }).collect();
            let roster = TabListState {players, header:Some("§fPlayers  §78".into()), ..Default::default()};
            let marks = [true,false,true,false,false,true,false,false];
            let mut roster = roster;
            let mut marks = marks.to_vec();
            if name=="tab_crowded" {
                roster.header=Some("Players".into());
                roster.players=(0..24).map(|i|TabPlayerEntry{
                    name:format!("Traveler_{i:02}"),ping_ms:42,score:Some(100),
                    display_name:Some(format!("§b[VIP] §fTraveler_{i:02}")),..Default::default()
                }).collect();
                marks=(0..24).map(|i|i%3==0).collect();
            }
            let mut heads = Vec::new();
            if matches!(name,"tab_heads"|"tab_crowded"|"tab_native") {
                let head = valkyria_ui::tab_and_overlays::TabPlayerHead::new(ScreenTexture::DynamicUiIcon(PROFILE_ICON));
                heads.resize(roster.players.len(),Some(head));
                extras.keyed_ui_icon_uploads.push((PROFILE_ICON,64,64,skin::guest().0));
            }
            extras.screen_batches = Some(build_badged_tab(res,&roster,&heads,None,if name=="tab_private" {&[]} else {&marks}));
        }
        if hud_clip && let Some(frame)=&mut extras.screen_batches {
            valkyria_ui::tab_and_overlays::animate_tab(frame,res,((time-0.95)/0.145).min((1.94-time)/0.095) as f32);
        }
        if name == "terrain_loading" {
            extras.screen_batches = Some(valkyria_ui::options_view::with_menu_style(true,Some(menu_font.clone()),||
                valkyria_ui::world_and_server_screens::terrain_transition(res,scene.accent,t,false)));
        }
        if matches!(name, "pause" | "private_pause") {
            extras.screen_batches = Some(valkyria_ui::options_view::with_menu_style(true, Some(menu_font.clone()), || valkyria_ui::screens::build_session_pause_screen(
                res,
                &Default::default(),
                cursor[0],
                cursor[1],
                scene.button_style(scene.accent),
                if name == "private_pause" { valkyria_ui::screens::PauseLayout::PrivateStandard }
                else { valkyria_ui::screens::PauseLayout::Standard },
            )));
            extras.world_blur = (1 << 16) | 7;
        }
        if demo_frame {
            use valkyria_ui::overlay_state::OverlayTelemetry;
            use valkyria_ui::overlay_ui::{
                OverlayInput, build_overlay_full_batches, handle_overlay_input,
            };
            let i = (t * 30.).round() as u32;
            if i == 0 || polish && i == 96 {
                demo.open_menu();
                if polish {
                    demo.reset_menu_colors(t);
                }
                demo.opened_at = Some(t);
                demo.store.prefs.favorites.insert(ModId::Fps);
                demo.store.prefs.overlay_pixel_text = glass_preview;
            }
            let (mx, my) = match i {
                25..=46 => (378., 188.),
                47..=68 => (544., 284.),
                69..=96 => (1154., 95.),
                97..=114 => (787., 380.),
                _ => (0., 0.),
            };
            let (mx,my) = if polish {
                use valkyria_ui::overlay_ui::HitAction;
                let card = demo_ui.hits.iter().find(|r| matches!(r.action,
                    HitAction::OpenModSettings(ModId::Crosshair)));
                if let Some(r) = card {
                    let j = ((i as f32 - 105.) / 52.).clamp(0., 1.);
                    if i >= 201 { (0.,0.) }
                    else if i >= 157 {
                        let action = demo_ui.hits.iter().find(|r| if i < 177 {
                            matches!(r.action, HitAction::ToggleFavorite(ModId::Crosshair))
                        } else {
                            matches!(r.action, HitAction::ToggleMod(ModId::Crosshair))
                        }).unwrap();
                        (action.x + 0.5 * action.w, action.y + 0.5 * action.h)
                    } else {
                        (r.x + r.w * (0.25 + 0.5 * j), r.y + r.h * (0.51 - 0.37 * (j * std::f32::consts::TAU).cos()))
                    }
                } else { (0.,0.) }
            } else { (mx,my) };
            let input = if polish {
                OverlayInput { mouse_x: mx, mouse_y: my, now_secs: t,
                    left_pressed: matches!(i, 165 | 186), ..Default::default() }
            } else { OverlayInput {
                mouse_x: mx,
                mouse_y: my,
                left_pressed: matches!(i, 52 | 75),
                scroll_delta: if i == 99 { -2 } else { 0 },
                ctrl_down: i == 116,
                last_pressed_key: match i {
                    116 => Some("KeyK"),
                    151 => Some("ArrowDown"),
                    164 => Some("Enter"),
                    _ => None,
                },
                typed_chars: match i {
                    122 => &['z'],
                    127 | 132 => &['o'],
                    137 => &['m'],
                    _ => &[],
                },
                enter_pressed: i == 164,
                now_secs: t,
                ..Default::default()
            }};
            handle_overlay_input(&mut demo, &demo_ui, &input, "");
            if !polish && i == 165 {
                assert_eq!(demo.active_mod_settings, Some(ModId::Zoom));
            }
            let tel = OverlayTelemetry {
                fps: 320.,
                elapsed_secs: t,
                pos_y: 64.,
                username: "Player".into(),
                profile_skin: Some(PROFILE_ICON),
                ..Default::default()
            };
            extras.screen_batches = Some(build_overlay_full_batches(
                &mut demo,
                &mut demo_ui,
                &tel,
                res,
                mx,
                my,
                Some(&menu_font),
            ));
            extras.world_blur = valkyria_render::post_process::gui_blur(
                0,
                demo.store.prefs.menu_style.backdrop_radius(h),
            );
        } else if name.starts_with("mods") {
            use valkyria_ui::overlay_state::{MenuStyle, ModId, OverlayPage, OverlayRuntime, OverlayTelemetry};
            use valkyria_ui::overlay_ui::build_overlay_full_batches;
            // A missing file exercises the same first-run defaults as the live menu.
            let profile = std::env::var_os("VALK_PREVIEW_PROFILE");
            let mut rt = profile.as_deref()
                .map(|path| OverlayRuntime::load(std::path::Path::new(path)))
                .unwrap_or_default();
            #[cfg(windows)]
            {
                let mut ram = valkyria_ui::overlay_ui::RamEditor::default();
                ram.current = "4".into();
                rt.ram = Some(ram);
            }
            rt.open_menu();
            if glass_preview {
                rt.store.prefs.overlay_pixel_text = true;
            }
            if let Some((_, id)) = catalog.iter().find(|(key, _)| key == name) {
                rt.active_mod_settings = Some(*id);
                rt.store.profile_mut().get_mut(*id).enabled = true;
            } else if name.starts_with("mods_editor") {
                rt.enter_editor();
                if name.starts_with("mods_editor_snap") {
                    rt.store.prefs.snapping=true;
                    for id in ModId::ALL {
                        if !id.meta().is_hud { continue; }
                        let cfg=rt.store.profile_mut().get_mut(id);
                        cfg.enabled=matches!(id,ModId::SessionTime|ModId::ScoreboardTweaks);
                        if id==ModId::SessionTime {
                            cfg.style.modern_font=false;
                            cfg.scale=1.25;
                            cfg.x=0.46;
                            cfg.y=0.32;
                        }
                    }
                } else if name.starts_with("mods_editor_library") {
                    valkyria_ui::overlay_ui::handle_overlay_input(&mut rt,&Default::default(),
                        &valkyria_ui::overlay_ui::OverlayInput{ctrl_down:true,last_pressed_key:Some("KeyF"),..Default::default()},"");
                } else if name != "mods_editor" {
                    let id = if name.starts_with("mods_editor_color") || name=="mods_editor_coordinates" {ModId::Coordinates} else if name.ends_with("_keys") { ModId::Keystrokes } else if name.ends_with("_clock") {ModId::Clock} else { ModId::ItemCounter };
                    rt.editing_selected = Some(id);
                    let cfg = rt.store.profile_mut().get_mut(id);
                    cfg.enabled = true;
                    cfg.hud.counter_items = vec![388];
                    cfg.locked = name.ends_with("_locked");
                    if id==ModId::Coordinates {
                        cfg.x=0.01;
                        cfg.y=0.01;
                        cfg.scale=2.05;
                    } else if id == ModId::ItemCounter {
                        cfg.scale = 3.97;
                        cfg.x = if name.ends_with("_small") {0.54} else {0.63};
                        cfg.y = if name.ends_with("_small") {0.96} else {0.54};
                    } else {
                        cfg.x = 0.39;
                        cfg.y = 0.21;
                    }
                }
            } else if name == "mods_classic" {
                rt.store.prefs.menu_style = MenuStyle::Minecraft;
            } else if matches!(name, "mods_smooth" | "mods_new") {
                rt.store.prefs.overlay_pixel_text = false;
            } else if name == "mods_pixel" {
                rt.store.prefs.overlay_pixel_text = true;
            } else if name == "mods_scroll" {
                rt.scroll_y = 108.;
            } else if name == "mods_end" {
                rt.scroll_y = f32::MAX;
            } else if name.ends_with("_preferences") {
                rt.page = OverlayPage::Preferences;
            } else if name.ends_with("_profiles") {
                rt.page = OverlayPage::Profiles;
            } else if name == "mods_search" {
                rt.search_focused = true;
                rt.search_query = "camera".into();
            } else if name.starts_with("mods_motion") {
                rt.store.prefs.overlay_pixel_text = name.ends_with("_pixel");
                rt.active_mod_settings = Some(ModId::MotionBlur);
                rt.store.profile_mut().get_mut(ModId::MotionBlur).enabled = true;
            } else if matches!(name,"mods_chat_tools"|"mods_self_label"|"mods_swing_controls") {
                let id=match name {"mods_chat_tools"=>ModId::ChatTweaks, "mods_self_label"=>ModId::Nametags, _=>ModId::OldAnimations};
                rt.active_mod_settings=Some(id);
                rt.store.profile_mut().get_mut(id).enabled=true;
            } else if name == "mods_particles" {
                rt.active_mod_settings = Some(ModId::Particles);
            } else if name == "mods_black_coordinates" {
                rt.active_mod_settings = Some(ModId::Coordinates);
            } else if name.starts_with("mods_keybinds") {
                use valkyria_ui::overlay_state::KeybindSlot;
                rt.page = OverlayPage::Keybinds;
                rt.set_keybind_value(KeybindSlot::ModToggle(ModId::WeatherChanger), "Space".to_owned(), t);
                rt.show_unbound_mods = name == "mods_keybinds_all";
            } else if matches!(name, "mods_keys" | "mods_bind" | "mods_bound") {
                use valkyria_ui::overlay_state::KeybindSlot;
                rt.active_mod_settings = Some(ModId::Keystrokes);
                let bind = KeybindSlot::ModToggle(ModId::Keystrokes);
                if name == "mods_bind" {
                    rt.capturing_keybind = Some(bind);
                } else if name == "mods_bound" {
                    rt.set_keybind_value(bind, "KeyV".to_owned(), t);
                }
            }
            if name.starts_with("mods_black") {
                rt.store.prefs.dim_backdrop = false;
                rt.store.prefs.custom_accent = Some([0; 3]);
                rt.store.prefs.menu_background = [0; 3];
                rt.store.prefs.card_background = [15, 15, 16];
            }
            if profile.is_none() {
                rt.store.prefs.favorites.insert(ModId::ItemPhysics);
            }
            if name.contains("_v2_") {
                rt.store.prefs.overlay_pixel_text=false;
                rt.store.prefs.interface_scale=if name.contains("_85_") {85} else {100};
                rt.store.prefs.menu_background=[0;3];
                rt.store.prefs.card_background=[15,15,16];
                rt.store.prefs.glass_opacity=92;
                if name.ends_with("_hotbar") {
                    rt.active_mod_settings=Some(ModId::Hotbar);
                    rt.store.profile_mut().get_mut(ModId::Hotbar).enabled=true;
                }
            }
            if name.starts_with("mods_glass_") || name=="mods_rail" {
                if name.ends_with("_preferences") {
                    rt.store.prefs.glass_opacity=92;
                    rt.store.prefs.interface_scale = match name {
                        "mods_glass_scaled_preferences" | "mods_glass_laptop_preferences" => 85,
                        "mods_glass_70_preferences" => 70,
                        "mods_glass_ultra_preferences" => 130,
                        _ => 100,
                    };
                }
                rt.store.prefs.overlay_pixel_text=false;
                rt.store.prefs.favorites.clear();
                if matches!(name, "mods_glass_coordinates" | "mods_glass_nametags") {
                    rt.store.prefs.glass_opacity = 92;
                    rt.store.prefs.minecraft_text = true;
                    rt.active_mod_settings = Some(if name.ends_with("nametags") {
                        ModId::Nametags
                    } else {
                        ModId::Coordinates
                    });
                }
                if name.starts_with("mods_glass_counter") {
                    rt.active_mod_settings = Some(ModId::ItemCounter);
                    rt.store.prefs.glass_opacity = 92;
                    rt.store.profile_mut().get_mut(ModId::ItemCounter).hud.counter_items
                        .extend([368, 262, 322]);
                } else if name.starts_with("mods_glass_picker") {
                    rt.active_mod_settings = Some(ModId::Nametags);
                    rt.store.prefs.glass_opacity = 92;
                } else if name == "mods_glass_fire" {
                    rt.active_mod_settings = Some(ModId::LowFire);
                    rt.store.profile_mut().get_mut(ModId::LowFire).effects.strength = 100;
                }
                if name=="mods_glass_qol" {
                    rt.category=valkyria_ui::overlay_state::ModCategory::Qol;
                }
            }
            if name.starts_with("mods_matte") || name.starts_with("mods_native_rail") {
                rt.store.prefs.glass_menu=!name.starts_with("mods_matte");
                rt.store.prefs.glass_opacity=92;
                rt.store.prefs.overlay_pixel_text=false;
                rt.store.prefs.custom_accent=Some([132,116,255]);
                rt.store.prefs.favorites.insert(ModId::Crosshair);
            }
            if name.starts_with("mods_native") {
                rt.store.prefs.native_menu=true;
                match name {
                    "mods_native_aim"=>{rt.native_selected=ModId::Crosshair;}
                    "mods_native_cape"=>rt.native_selected=ModId::WavyCapes,
                    "mods_native_kill"=>rt.native_selected=ModId::KillEffects,
                    "mods_native_layers"=>rt.native_selected=ModId::SkinLayers,
                    "mods_native_particles"=>{rt.native_selected=ModId::Particles;}
                    "mods_native_zoom"=>{rt.native_selected=ModId::Zoom;}
                    "mods_native_keybinds"=>rt.page=OverlayPage::Keybinds,
                    "mods_native_settings"=>rt.active_mod_settings=Some(ModId::Keystrokes),
                    _=>{}
                }
                rt.store.profile_mut().get_mut(ModId::Keystrokes).keystrokes.press_color=[123,228,193];
                if valkyria_ui::overlay_ui::has_avatar_preview(rt.native_selected) || rt.native_selected==ModId::Zoom {
                    use valkyria_ui::overlay_ui::{handle_overlay_input, OverlayInput};
                    // Scroll the selected row into view using keyboard navigation.
                    for key in ["ArrowUp", "ArrowDown"] {
                        let input=OverlayInput {last_pressed_key:Some(key), ..Default::default()};
                        handle_overlay_input(&mut rt, &Default::default(), &input, "");
                    }
                }
                if let Some(scene) = valkyria_ui::overlay_ui::native_preview_scene(&rt) {
                    extras.keyed_ui_icon_uploads.push(native_backdrop(scene));
                }
            }
            if name.starts_with("mods_popover"){
                rt.active_mod_settings=Some(ModId::Clock);
                rt.store.profile_mut().get_mut(ModId::Clock).style.bg_color=[255,0,0];

            }
            if matches!(name,"mods_popover_light"|"mods_gallery_light"|"mods_wardrobe_fit_light"){
                rt.set_menu_palette(Some(valkyria_ui::menus::TitleTheme::Light),t);
                rt.store.profile_mut().get_mut(ModId::NowPlaying).enabled=true;
                rt.media.track=Some(valkyria_ui::overlay_ui::media::Track{title:"Radio Frajer".into(),artist:"Radio · Slovenia".into(),playing:true,toggle:true,..Default::default()});
            }
            if name.starts_with("mods_glass_ping") {
                if name.ends_with("_light") {
                    rt.set_menu_palette(Some(valkyria_ui::menus::TitleTheme::Light),t);
                }
                rt.active_mod_settings=Some(ModId::Ping);
                let p=&mut rt.store.prefs;
                p.sidebar_layout=valkyria_ui::overlay_state::SidebarLayout::Wide;
                p.glass_menu=!name.ends_with("_matte");
                p.glass_opacity=66;
                p.custom_accent=Some([197,179,255]);
            }
            if name.starts_with("mods_divider") {
                rt.store.prefs.sidebar_layout=valkyria_ui::overlay_state::SidebarLayout::Wide;
                rt.store.prefs.sidebar_categories=Some(true);
                rt.store.prefs.custom_accent=Some([43,75,255]);
                rt.store.prefs.reduce_motion=true;
                rt.store.prefs.glass_menu=true;
                rt.scroll_y=f32::MAX;
            }
            if name.starts_with("mods_hud_") {
                rt.category=valkyria_ui::overlay_state::ModCategory::Hud;
                rt.store.prefs.sidebar_layout=valkyria_ui::overlay_state::SidebarLayout::Wide;
                rt.store.prefs.sidebar_categories=Some(true);
                rt.store.prefs.custom_accent=Some([43,75,255]);
                rt.store.prefs.glass_menu=true;
                if name.ends_with("low"){rt.scroll_y=f32::MAX;}
            }
            if let Some(view) = name.strip_prefix("mods_metrics_") {
                use valkyria_ui::overlay_state::{SidebarLayout, ModCategory};
                use valkyria_ui::details::Field as F;
                rt.store.prefs.sidebar_layout = SidebarLayout::Wide;
                rt.store.prefs.sidebar_categories = Some(true);
                rt.store.prefs.native_menu = false;
                rt.store.prefs.glass_menu = true;
                rt.store.prefs.glass_opacity = 34;
                rt.store.prefs.interface_scale = 100;
                if view=="light" {rt.set_menu_palette(Some(valkyria_ui::menus::TitleTheme::Light),t);}
                let id = match view {
                    "speed"|"compact"=>ModId::Speed, "direction"=>ModId::Direction, "biome"=>ModId::Biome,
                    "world"=>ModId::WorldClock,"session"=>ModId::SessionTime,"health"=>ModId::HealthHud,
                    "saturation"=>ModId::Saturation,"frametime"=>ModId::FrameTime,"coords"=>ModId::Coordinates,
                    "clock"=>ModId::Clock,"combat"=>ModId::ReachCombo,"armor"=>ModId::ArmorStatus,
                    "effects"=>ModId::PotionEffects,"weather"=>ModId::WeatherChanger,"time"=>ModId::TimeChanger,
                    "disconnect"=>ModId::ConfirmDisconnect,"tooltips"=>ModId::ScrollableTooltips,
                    "custom"=>ModId::CustomText,"chat"=>ModId::ChatTweaks,_=>ModId::Fullbright
                };
                let cfg=rt.store.profile_mut().get_mut(id);
                cfg.enabled=true;
                match id {
                    ModId::Fullbright=>{cfg.set(F::Brightness,65);cfg.set(F::LightFade,350);}
                    ModId::Speed=>{cfg.set(F::Precision,2);cfg.set(F::ShowVelocity,1);}
                    ModId::WorldClock=>cfg.set(F::MoonPhase,1),
                    ModId::Direction=>cfg.set(F::Axis,1),
                    ModId::Biome=>cfg.set(F::BiomeNumber,1),
                    ModId::Coordinates=>{cfg.set(F::CoordAxes,1);cfg.set(F::CoordBiome,1);}
                    ModId::WeatherChanger=>{cfg.mode=2;cfg.set(F::WeatherAmount,55);}
                    ModId::TimeChanger=>{cfg.mode=4;cfg.set(F::SkyHour,18);cfg.set(F::SkyMinute,25);}
                    ModId::CustomText=>cfg.template="Running at {speed} b/s  ·  {biome}".into(),
                    _=>{}
                }
                rt.active_mod_settings=Some(id);
                if id == ModId::WeatherChanger {
                    use valkyria_ui::overlay_ui::{WEATHER_RAIN, WEATHER_SNOW};
                    extras.keyed_ui_icon_uploads.push(native_backdrop(3));
                    let env=&snapshot.environment_textures;
                    for (key,image) in [(WEATHER_RAIN,&env.rain),(WEATHER_SNOW,&env.snow)] {
                        extras.keyed_ui_icon_uploads.push((key,image.width,image.height,image.rgba.clone()));
                    }
                }
                if matches!(view,"editor"|"live"|"library") {
                    rt.active_mod_settings=None;
                    for id in ModId::ALL {
                        let cfg=rt.store.profile_mut().get_mut(id);
                        cfg.enabled=id.is_readout();
                        cfg.scale=1.30;
                    }
                    if view=="editor" {rt.enter_editor();}
                    if view=="live" {rt.close();}
                    if view=="library" {
                        rt.category=ModCategory::Hud;
                        rt.store.prefs.card_order=ModId::ALL.into_iter().filter(|id|id.is_readout()).collect();
                    }
                }
            }
            if name.starts_with("mods_unbind") {
                use valkyria_ui::overlay_state::{SidebarLayout, KeybindSlot};
                rt.store.prefs.sidebar_layout = SidebarLayout::Wide;
                rt.store.prefs.sidebar_categories = Some(true);
                rt.store.prefs.native_menu = false;
                rt.store.prefs.glass_menu = true;
                rt.store.prefs.glass_opacity = 34;
                rt.store.prefs.interface_scale = 115;
                if name.ends_with("_light") {
                    rt.set_menu_palette(Some(valkyria_ui::menus::TitleTheme::Light), t);
                }
                if name.ends_with("_list") { rt.page = OverlayPage::Keybinds; }
                else { rt.active_mod_settings = Some(ModId::Freelook); }
                rt.set_keybind_value(KeybindSlot::LookBack, String::new(), t);
                if !name.ends_with("_empty") {
                    rt.set_keybind_value(KeybindSlot::Freelook, "KeyV".into(), t);
                } else {
                    rt.set_keybind_value(KeybindSlot::Freelook, String::new(), t);
                }
            }
            if name.starts_with("mods_type_") {
                use valkyria_ui::overlay_state::SidebarLayout;
                rt.store.prefs.sidebar_layout = SidebarLayout::Wide;
                rt.store.prefs.sidebar_categories = Some(true);
                rt.store.prefs.glass_menu = true;
                rt.store.prefs.native_menu = false;
                rt.store.prefs.interface_scale = 115;
                rt.store.prefs.glass_opacity = 34;
                if name.ends_with("_light") {
                    rt.set_menu_palette(Some(valkyria_ui::menus::TitleTheme::Light), t);
                }
                if name.ends_with("_landing") || name.ends_with("_light") {
                    rt.active_mod_settings=Some(ModId::ItemPhysics);
                    rt.option_search="and".into();
                } else if name.ends_with("_palette") {
                    use valkyria_ui::overlay_ui::{open_command_search,handle_overlay_input,OverlayInput};
                    open_command_search(&mut rt,3.4,[0.,0.]);
                    handle_overlay_input(&mut rt, &Default::default(), &OverlayInput{
                        typed_chars:&['s','h','o','w'],now_secs:3.5,..Default::default()
                    }, "");
                } else {
                    rt.search_query="blur".into();
                }
            }
            if name == "mods_quick_preview" {
                valkyria_ui::overlay_ui::open_command_search(&mut rt,3.5,[0.,0.]);
            }
            if name.starts_with("mods_reticle") {
                use valkyria_ui::overlay_state::{SidebarLayout,CrosshairStyle};
                rt.store.prefs.sidebar_layout = SidebarLayout::Wide;
                rt.store.prefs.sidebar_categories = Some(true);
                rt.store.prefs.glass_menu = true;
                rt.store.prefs.native_menu = false;
                rt.store.prefs.interface_scale = 115;
                rt.store.prefs.glass_opacity = 34;
                if name.ends_with("_light") { rt.set_menu_palette(Some(valkyria_ui::menus::TitleTheme::Light), t); }
                rt.active_mod_settings=Some(match name {
                    "mods_reticle_hud"=> ModId::ArmorStatus,
                    "mods_reticle_sky"=>ModId::Skybox,
                    "mods_reticle_motion"=>ModId::MotionBlur,
                    "mods_reticle_keys"=>ModId::Keystrokes,
                    _=>ModId::Crosshair,
                });
                let cfg=rt.store.profile_mut().get_mut(ModId::Crosshair);
                cfg.reticle.size=18;
                cfg.reticle.style=match name {
                    "mods_reticle_pixels"=>CrosshairStyle::Pixels,
                    "mods_reticle_image"=>CrosshairStyle::Png,
                    "mods_reticle_circle"=>CrosshairStyle::Circle,
                    "mods_reticle_dot"=>CrosshairStyle::Dot,
                    _=>CrosshairStyle::Plus,
                };
                if name.ends_with("_hover") { cfg.set(valkyria_ui::details::Field::Opacity,72); }
                if name.ends_with("_saved") {
                    let cross=cfg.clone();
                    for (i,shape) in [CrosshairStyle::Plus,CrosshairStyle::Circle,CrosshairStyle::Dot].into_iter().enumerate() {
                        let mut saved=cross.clone();
                        saved.reticle.style=shape;
                        saved.reticle.size=12+i as u8*3;
                        saved.reticle.color=[[255,255,255],[109,255,171],[255,194,88]][i];
                        rt.store.saved_reticles.push(saved);
                    }
                }
            }
            if name.starts_with("mods_inspect") {
                use valkyria_ui::overlay_state::SidebarLayout;
                rt.store.prefs.sidebar_layout = SidebarLayout::Wide;
                rt.store.prefs.sidebar_categories = Some(true);
                rt.store.prefs.glass_menu = true;
                rt.store.prefs.native_menu = false;
                rt.store.prefs.interface_scale = 115;
                rt.store.prefs.glass_opacity = 34;
                if name.ends_with("_light") { rt.set_menu_palette(Some(valkyria_ui::menus::TitleTheme::Light), t); }
                if name.ends_with("_rose") { rt.store.prefs.accent_idx = 4; }
                rt.active_mod_settings = Some(match name {
                    "mods_inspect_zoom" => ModId::Zoom,
                    "mods_inspect_block" => ModId::BlockHighlight,
                    "mods_inspect_capes" => ModId::WavyCapes,
                    _ => ModId::ItemPhysics,
                });
                if name.ends_with("_menu") || name.ends_with("_grid") {rt.active_mod_settings=None;}
                let item = rt.store.profile_mut().get_mut(ModId::ItemPhysics);
                item.items.spin_speed = 200;
                item.items.item_land_ticks = 7;
                if name.ends_with("_fold") { rt.folded.insert((ModId::ItemPhysics, "ROTATION".to_string())); }
                if name.ends_with("_search") { rt.option_search = "landing".to_string(); }
            }
            if name.starts_with("mods_feedback") {
                use valkyria_ui::overlay_state::{SidebarLayout,OverlayPage};
                rt.store.prefs.sidebar_layout=SidebarLayout::Wide;
                rt.store.prefs.sidebar_categories=Some(true);
                rt.store.prefs.glass_menu=!name.ends_with("_matte");
                rt.store.prefs.native_menu=name.ends_with("_flat");
                rt.store.prefs.interface_scale=100;
                rt.store.prefs.glass_opacity=34;
                if name.ends_with("_light"){rt.set_menu_palette(Some(valkyria_ui::menus::TitleTheme::Light),t);}
                if name.ends_with("_rose"){rt.store.prefs.accent_idx=4;}
                if name.ends_with("_prefs"){rt.page=OverlayPage::Preferences;}
                if name.ends_with("_settings"){rt.active_mod_settings=Some(ModId::Keystrokes);}
                if matches!(name,"mods_feedback"|"mods_feedback_light"|"mods_feedback_rose"|"mods_feedback_matte"|"mods_feedback_tiny"){
                    rt.active_mod_settings=Some(ModId::Skybox);
                    rt.push_reset_toast("Custom Skybox reset to defaults", 3.3);
                }
            }
            if name == "mods_toast_preview" { rt.push_toast("HUD layout saved",3.3); }
            if name.starts_with("mods_private") {
                rt.store.prefs.private_mode = true;
                rt.store.prefs.sidebar_layout = valkyria_ui::overlay_state::SidebarLayout::Wide;
                rt.store.prefs.sidebar_categories = Some(true);
                if name.ends_with("prefs") { rt.page = valkyria_ui::overlay_state::OverlayPage::Preferences; }
                if name.ends_with("editor") { rt.enter_editor(); }
            }
            if name.starts_with("mods_playback") {
                let paused = name.ends_with("paused");
                rt.store.prefs.sidebar_layout = valkyria_ui::overlay_state::SidebarLayout::Wide;
                rt.store.prefs.sidebar_categories = Some(true);
                rt.store.profile_mut().get_mut(ModId::NowPlaying).enabled = true;
                rt.store.prefs.sidebar_search = false;
                rt.store.prefs.custom_accent = Some([255,0,96]);
                rt.store.prefs.interface_scale = 115;
                rt.store.prefs.glass_menu = true;
                rt.media.track = Some(valkyria_ui::overlay_ui::media::Track {
                    title: "FRAJER RADIO".into(),
                    artist: if paused { "Paused" } else { "Radio · Slovenia · Live" }.into(),
                    toggle: true, playing: !paused, previous: paused, next: paused,
                    ..Default::default()
                });
            }
            if name.starts_with("mods_teal") {
                let light=name.ends_with("light");
                if light {rt.set_menu_palette(Some(valkyria_ui::menus::TitleTheme::Light),t);}
                let p=&mut rt.store.prefs;
                p.sidebar_layout=valkyria_ui::overlay_state::SidebarLayout::Wide;
                p.sidebar_categories=Some(true);
                p.sidebar_search=true;
                p.glass_menu=true;
                p.menu_density=1;
                p.interface_scale=115;
                p.glass_opacity=34;
                p.custom_accent=Some([16,184,167]);
                if !light {
                    p.menu_background=[8,33,30];
                    p.sidebar_background=[9,44,40];
                    p.card_background=[19,55,50];
                }
                rt.search_focused=name.ends_with("focus");
            }
            if name.starts_with("mods_rhythm") {
                let p=&mut rt.store.prefs;
                p.sidebar_layout=valkyria_ui::overlay_state::SidebarLayout::Wide;
                p.sidebar_categories=Some(true);
                p.glass_menu=true;
                p.menu_density=-1;
                p.interface_scale=if name.ends_with("pink"){115}else{85};
                p.glass_opacity=92;
                p.custom_accent=Some(if name.ends_with("pink"){[255,78,143]}else{[193,175,255]});
                p.menu_background=[6,6,7];
                p.sidebar_background=[11,11,13];
                p.card_background=[22,22,25];
                if name.ends_with("scroll"){rt.scroll_y=94.;}
                if name.ends_with("search"){rt.search_focused=true;rt.search_query="p".into();}
            }
            if name.starts_with("mods_studio_") {
                let p=&mut rt.store.prefs;
                p.sidebar_layout=valkyria_ui::overlay_state::SidebarLayout::Wide;
                p.glass_menu=true;
                p.glass_opacity=66;
                p.custom_accent=Some([197,179,255]);
                if name.ends_with("_ru") {
                    rt.search_query="прицел".to_owned();
                    rt.search_focused=true;
                }
            }
            if name.starts_with("mods_polish"){
                rt.store.prefs.sidebar_layout=valkyria_ui::overlay_state::SidebarLayout::Compact;
                rt.store.prefs.sidebar_search=true;
                rt.store.prefs.glass_menu=true;
                rt.store.prefs.glass_opacity=34;
                rt.store.prefs.custom_accent=Some([68,20,225]);
                if name=="mods_polish_cape"{
                    rt.active_mod_settings=Some(ModId::WavyCapes);
                    let cfg=rt.store.profile_mut().get_mut(ModId::WavyCapes);
                    cfg.enabled=true;cfg.mode=1;
                }
            }
            if name.contains("_palette") {
                use valkyria_ui::overlay_state::SidebarLayout;
                let p=&mut rt.store.prefs;
                p.overlay_pixel_text=false;
                p.glass_opacity=86;
                p.custom_accent=Some([165,147,255]);
                p.sidebar_background=[38,27,64];
                p.card_background=[39,36,56];
                p.menu_background=[18,16,30];
                p.sidebar_layout=if name.contains("_icons") {SidebarLayout::Icons}
                    else if name.ends_with("_wide"){SidebarLayout::Wide}
                    else {SidebarLayout::Compact};
            }
            if std::env::var_os("VALK_PREVIEW_RESET_COLORS").is_some() {
                rt.reset_menu_colors(t);
            }
            let tel = OverlayTelemetry { fps: 320., elapsed_secs: t, pos_y: 64.,
                key_w:true,key_d:true,
                username: "Player".into(), profile_skin: Some(PROFILE_ICON), ..Default::default() };
            let mut overlay_ui=Default::default();
            if name.contains("_v2_") {
                use valkyria_ui::overlay_ui::{HitAction,OverlayInput,handle_overlay_input};
                let mut click=|find:fn(&HitAction)->bool|{
                    build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                    let hit=overlay_ui.hits.iter().find(|h|find(&h.action)).unwrap();
                    let input=OverlayInput {left_pressed:true,mouse_x:hit.x+hit.w*0.5,
                        mouse_y:hit.y+hit.h*0.5,..Default::default()};
                    handle_overlay_input(&mut rt,&overlay_ui,&input,"");
                };
                if name.ends_with("_hotbar") {
                    click(|a|matches!(a,HitAction::TrySlot(3)));
                }
                if name=="mods_v2_edit_hotbar" {
                    click(|a|matches!(a,HitAction::EditValue(valkyria_ui::overlay_state::SliderTarget::BgOpacity)));
                    handle_overlay_input(&mut rt,&overlay_ui,&OverlayInput{typed_chars:&['7','5'],..Default::default()},"");
                }
            }
            let mut tel=tel;
            if name.starts_with("mods_metrics_") {
                tel.elapsed_secs=5023.;
                tel.pos_x=184.4;
                tel.pos_z=92.5;
                tel.yaw_deg=-132.;
                tel.last_reach_blocks=2.84;
                tel.combo_count=4;
                tel.local_hour=15;
                tel.local_min=42;
                let r=&mut tel.readings;
                r.connected=true;
                r.horizontal=5.61;r.vertical=0.75;
                r.time=24_000*17+9750;r.biome=Some(4);
                r.health=15.;r.max_health=20.;r.absorption=4.;
                r.food=17;r.saturation=6.5;r.frame_ms=6.4;r.worst_ms=11.2;
                r.frame_history=std::array::from_fn(|i|5.5+((i*37)%11) as f32*0.4);
            }
            if name.contains("_v2_") { tel.elapsed_secs+=0.12; }
            rt.populate_counter_icons(&mut tel, |id| {
                crate::item_icons::to_slot_item(&valkyria_nbt::ItemStack::new(id, 1, 0),
                    &snapshot.block_atlas, &snapshot.item_atlas, Some(&snapshot.block_icon_atlas))
            });
            if name=="mods_sky_type" {
                rt.active_mod_settings=Some(ModId::Skybox);
                rt.sky_status="Twilight    2048 x 1024".into();

            }
            if matches!(name,"mods_wardrobe_scroll"|"mods_editor_library_scroll"){
                use valkyria_ui::overlay_ui::{handle_overlay_input,OverlayInput};
                rt.store.prefs.reduce_motion=true;
                build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                handle_overlay_input(&mut rt,&overlay_ui,&OverlayInput{last_pressed_key:Some("PageDown"),..Default::default()},"");
            }
            if name=="mods_polish_cape"{
                use valkyria_ui::overlay_ui::wardrobe::{SavedWardrobe,Item};
                let root=std::env::temp_dir().join(format!("valk-preview-cape-{}",std::process::id()));
                std::fs::create_dir_all(&root).unwrap();
                let mut outfit=SavedWardrobe::default();
                outfit.slots[0][1]=Some(Item::Tide);
                outfit.save(&root).unwrap();
                rt.wardrobe.sync_local(&root,0.);
                std::fs::remove_file(root.join("wardrobe.json")).unwrap();
                std::fs::remove_dir(root).unwrap();
            }
            if name.starts_with("mods_divider") {
                build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                let size=overlay_ui.scroll_area.unwrap()[3];
                let extent=overlay_ui.max_scroll_y;
                for i in 0..=48 {
                    rt.scroll_y=extent*i as f32/48.;
                    build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                    if let Some(first)=overlay_ui.hits.iter().find(|r|r.action==valkyria_ui::overlay_ui::HitAction::OpenModSettings(ModId::Keystrokes)) {
                        rt.scroll_y+=(first.y-overlay_ui.scroll_area.unwrap()[1])-size*0.49;
                        break;
                    }
                }
            }
            if name=="mods_hud_cards" || name=="mods_hud_low" {
                build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
            }
            if (name.starts_with("mods_hud_") && valkyria_ui::overlay_ui::avatar_request(&mut rt,tel.elapsed_secs).is_some()) || matches!(name, "mods_polish_cape" | "mods_particles") || (name.starts_with("mods_native") && valkyria_ui::overlay_ui::has_avatar_preview(rt.native_selected)) || (name.starts_with("mods_editor_library") && valkyria_ui::overlay_ui::avatar_request(&mut rt,tel.elapsed_secs).is_some()) {
                        let mut renderer=crate::session::AvatarPreview::default();
                        renderer.set_particle_pack(&snapshot);
                        let (skin,slim,cape)=scene.preview_player();
                        for _ in 0..14 {
                            tel.elapsed_secs+=1./30.;
                            valkyria_ui::overlay_ui::avatar_request(&mut rt,tel.elapsed_secs);
                        }
                        let req=valkyria_ui::overlay_ui::avatar_request(&mut rt,tel.elapsed_secs).unwrap();
                        extras.keyed_ui_icon_uploads.push(renderer.frame(req,skin,slim,cape,&mut tel.avatar).unwrap());
            }
            if name.starts_with("mods_radio"){rt.store.prefs.custom_accent=Some([184,155,255]);}
            if name.starts_with("mods_radio") {crate::radio::sample(&mut rt);rt.radio.map=name!="mods_radio_list";rt.radio.drawer=name=="mods_radio_list"||name=="mods_radio_city";
                if name=="mods_radio_world" {rt.radio.world_view();}
                if name=="mods_radio_detail" {rt.radio.show_city("Budapest");rt.radio.drawer=false;}
                if name=="mods_radio_search" {rt.radio.query="Lon".into();rt.radio.focus=true;rt.radio.drawer=true;}
                if (name=="mods_radio_city"||name=="mods_radio_playing") && let Some(i)=rt.radio.points.iter().position(|p|p.city=="Paris"){rt.radio.select_place(i);rt.radio.playing=rt.radio.stations.first().cloned();rt.radio.pin=Some(rt.radio.points[i].coord);rt.radio.status="Live".into();}
                }
            if name.starts_with("mods_wardrobe") {
                use valkyria_ui::overlay_ui::{avatar_request, handle_overlay_input, OverlayInput, HitAction,
                    wardrobe::{Action, Item}};
                rt.page = OverlayPage::Wardrobe;
                if name.starts_with("mods_wardrobe_fit"){
                    if name.ends_with("_raven"){
                        let root=std::env::temp_dir().join(format!("valk-raven-{}",std::process::id()));
                        std::fs::create_dir_all(&root).unwrap();
                        let mut saved=valkyria_ui::overlay_ui::wardrobe::SavedWardrobe::default();
                        saved.owned[Item::Raven as usize]=true;
                        saved.slots[0][0]=Some(Item::Raven);
                        saved.save(&root).unwrap();
                        rt.wardrobe.sync_local(&root,0.);
                        std::fs::remove_file(root.join("wardrobe.json")).unwrap();
                        std::fs::remove_dir(root).unwrap();
                    }
                    rt.wardrobe.enter_scene(tel.elapsed_secs-1.);
                }
                rt.store.prefs.native_menu = name.ends_with("_native");
                if let Some(dir) = std::env::var_os("VALK_PREVIEW_LOCAL_CAPES") {
                    let root = std::path::Path::new(&dir);
                    crate::local_capes::load(root, &mut rt.wardrobe);
                    rt.wardrobe.sync_local(root, 0.);
                }
                let mut renderer = crate::session::AvatarPreview::default();
                if name.ends_with("_hats") || name.ends_with("_new") {
                    let (tab,piece)=if name.ends_with("_new"){(7,Item::TapePlayer)}else{(3,Item::PilotCap)};
                    for action in [Action::Filter(tab),Action::Try(piece),Action::Wear(piece)] {
                        build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                        let hit=overlay_ui.hits.iter().find(|r| r.action == HitAction::Wardrobe(action)).unwrap();
                        let input=OverlayInput {left_pressed:true,mouse_x:hit.x+hit.w*0.5,
                            mouse_y:hit.y+hit.h*0.5,now_secs:tel.elapsed_secs,..Default::default()};
                        handle_overlay_input(&mut rt,&overlay_ui,&input,"");
                    }
                }
                if name.starts_with("mods_wardrobe_poppy") || name.ends_with("_outfit") || name.ends_with("_wings") || name.ends_with("_tide") || name.ends_with("_koi") || name.ends_with("_all") {
                    let actions = if name.starts_with("mods_wardrobe_poppy") {&[Action::Try(Item::Poppy)][..]} else if name.ends_with("_tide") {&[Action::Try(Item::Tide)][..]}
                    else if name.ends_with("_koi") {&[Action::Try(Item::Koi)][..]}
                    else if name.ends_with("_all") {&[Action::Filter(0)][..]}
                    else if name.ends_with("_wings") {
                        &[Action::Filter(1),Action::Try(Item::Cinder)][..]
                    } else {
                        &[Action::Try(Item::Mochi),Action::Wear(Item::Mochi),Action::Filter(1),Action::Try(Item::Seraph),Action::Wear(Item::Seraph)][..]
                    };
                    for &action in actions {
                        build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                        let hit = overlay_ui.hits.iter().find(|r| r.action == HitAction::Wardrobe(action)).unwrap();
                        let input=OverlayInput {left_pressed:true,mouse_x:hit.x+hit.w*0.5,
                            mouse_y:hit.y+hit.h*0.5,now_secs:tel.elapsed_secs,..Default::default()};
                        handle_overlay_input(&mut rt,&overlay_ui,&input,"");
                    }
                }
                if name=="mods_wardrobe_fit_front"{
                    for action in [Action::Filter(1),Action::Try(Item::Cinder),Action::Wear(Item::Cinder)] {
                        build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                        let hit=overlay_ui.hits.iter().find(|r|r.action==HitAction::Wardrobe(action)).unwrap();
                        handle_overlay_input(&mut rt,&overlay_ui,&OverlayInput{left_pressed:true,mouse_x:hit.x+hit.w*0.5,mouse_y:hit.y+hit.h*0.5,now_secs:tel.elapsed_secs,..Default::default()},"");
                    }
                    rt.wardrobe.enter_scene(tel.elapsed_secs-1.);
                }
                for _ in 0..18 {
                    tel.elapsed_secs += 1./30.;
                    avatar_request(&mut rt,tel.elapsed_secs);
                }
                let req = avatar_request(&mut rt,tel.elapsed_secs).unwrap();
                if let Some((outfit,view))=rt.wardrobe.scene_view(){
                    scene.outfit=outfit;
                    scene.fitting_view=Some(view);
                    // This second compose uses the same timestamp as the first one.
                    scene.fitting_scale=None;
                    let mut textures=std::mem::take(&mut extras.keyed_skin_uploads);
                    extras=scene.compose(res,t,cursor,127,"",false,&mut textures,false);
                }
                let (skin, slim, cape) = scene.preview_player();
                let upload = renderer.frame(req,skin,slim,cape,&mut tel.avatar).unwrap();
                extras.keyed_ui_icon_uploads.push(upload);
            }
            if name == "mods_glass_counter_style" {
                build_overlay_full_batches(&mut rt, &mut overlay_ui, &tel, res, 0., 0., Some(&menu_font));
                rt.scroll_y = overlay_ui.max_scroll_y;
            }
            let mut pointer = [0., 0.];
            if matches!(name,"mods_glass_ping_key"|"mods_glass_ping_move"|"mods_glass_ping_reset"|"mods_glass_ping_switch") {
                use valkyria_ui::overlay_ui::HitAction;
                build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                let hit=overlay_ui.hits.iter().find(|r|match r.action {
                    HitAction::StartRebind(_)=>name.ends_with("_key"),
                    HitAction::JumpToModInEditor(_)=>name.ends_with("_move"),
                    HitAction::ResetMod(_)=>name.ends_with("_reset"),
                    HitAction::ToggleMod(_)=>name.ends_with("_switch"),
                    _=>false,
                }).unwrap();
                pointer=[hit.x+hit.w*0.5,hit.y+hit.h*0.5];
                tel.elapsed_secs+=0.24;
            }
            if name.starts_with("mods_popover"){
                use valkyria_ui::overlay_ui::{HitAction,OverlayInput,handle_overlay_input,ColorTarget,ColorField};
                let target=HitAction::OpenColor(ColorTarget::Widget(ModId::Clock,ColorField::Background));
                for step in 0..15{
                    rt.scroll_y=step as f32*64.;
                    tel.elapsed_secs+=0.1;
                    build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                    if let Some(hit)=overlay_ui.hits.iter().find(|h|h.action==target && h.h>10.){
                        let i=OverlayInput{left_pressed:true,mouse_x:hit.x+hit.w*0.5,mouse_y:hit.y+hit.h*0.5,..Default::default()};
                        handle_overlay_input(&mut rt,&overlay_ui,&i,"");
                        break;
                    }
                }
                assert!(rt.color_picker.is_some());
            }
            if name.starts_with("mods_editor_color") {
                use valkyria_ui::overlay_ui::{HitAction,OverlayInput,handle_overlay_input,ColorTarget,ColorField};
                build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                let target=ColorTarget::Widget(ModId::Coordinates,ColorField::Background);
                let hit=overlay_ui.hits.iter().find(|h|h.action==HitAction::OpenColor(target)).unwrap();
                let i=OverlayInput{left_pressed:true,mouse_x:hit.x+hit.w*0.5,mouse_y:hit.y+hit.h*0.5,..Default::default()};
                handle_overlay_input(&mut rt,&overlay_ui,&i,"");
                handle_overlay_input(&mut rt,&overlay_ui,&OverlayInput{paste_text:Some("#7443C7"),..Default::default()},"");
            }
            if name == "mods_editor_counter" {
                build_overlay_full_batches(&mut rt, &mut overlay_ui, &tel, res, 0., 0., Some(&menu_font));
                let lock = overlay_ui.hits.iter().find(|r| matches!(r.action,
                    valkyria_ui::overlay_ui::HitAction::EditorToolLock(_))).unwrap();
                pointer = [lock.x + lock.w * 0.5, lock.y + lock.h * 0.5];
                tel.elapsed_secs += 0.2;
            }
            if name.starts_with("mods_inspect") {
                use valkyria_ui::overlay_ui::{HitAction, OverlayInput, handle_overlay_input};
                use valkyria_ui::overlay_state::SliderTarget;
                build_overlay_full_batches(&mut rt, &mut overlay_ui, &tel, res, 0., 0., Some(&menu_font));
                if name.ends_with("_menu") || name.ends_with("_grid") {
                    let h = overlay_ui.hits.iter().find(|h| h.action==HitAction::OpenModSettings(ModId::Zoom)).unwrap();
                    let cursor = [h.x + h.w*0.56,h.y+h.h*0.45];
                    if name.ends_with("_menu") {
                        handle_overlay_input(&mut rt,&overlay_ui,&OverlayInput{right_pressed:true,
                            mouse_x:cursor[0],mouse_y:cursor[1],now_secs:tel.elapsed_secs,..Default::default()},"");
                    }
                    pointer = [cursor[0]+22.,cursor[1]+63.];
                }
                if name.ends_with("_group") {
                    let h=overlay_ui.hits.iter().find(|h|matches!(h.action,HitAction::FoldSection(..))).unwrap();
                    pointer = [h.x + h.w - 24.,h.y+h.h*0.5];
                }
                if name.ends_with("_hover") {
                    let h = overlay_ui.hits.iter().find(|h| matches!(h.action,
                        HitAction::DragSlider(_,SliderTarget::ItemSpinSpeed,..))).unwrap();
                    pointer = [h.x - 125., h.y + h.h * 0.5];
                }
                if name.ends_with("_reset") || name.ends_with("_number") {
                    let hit = overlay_ui.hits.iter().find(|h| if name.ends_with("_number") {
                        h.action == HitAction::EditValue(SliderTarget::ItemSpinSpeed)
                    } else {h.action == HitAction::ResetMod(ModId::ItemPhysics)}).unwrap();
                    let input = OverlayInput { left_pressed: true, mouse_x: hit.x + hit.w * 0.5,
                        mouse_y: hit.y + hit.h * 0.5, now_secs: tel.elapsed_secs, ..Default::default() };
                    handle_overlay_input(&mut rt, &overlay_ui, &input, "");
                    if name.ends_with("_number") {
                        handle_overlay_input(&mut rt, &overlay_ui, &OverlayInput { paste_text: Some("75+50"),
                            now_secs: tel.elapsed_secs, ..Default::default() }, "");
                    }
                }
                for _ in 0..15 {
                    tel.elapsed_secs += 0.02;
                    build_overlay_full_batches(&mut rt, &mut overlay_ui, &tel, res, pointer[0], pointer[1], Some(&menu_font));
                }
            }
            if name=="mods_reticle_hover" || name=="mods_reticle_opacity" {
                use valkyria_ui::overlay_state::SliderTarget;
                build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                let h=overlay_ui.hits.iter().find(|h|matches!(h.action,
                    valkyria_ui::overlay_ui::HitAction::DragSlider(_,SliderTarget::Fine(valkyria_ui::details::Field::Opacity),..))).unwrap();
                pointer = [h.x-100.,h.y+h.h*0.5];
                for _ in 0..10 {
                    tel.elapsed_secs+=0.03;
                    build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,pointer[0],pointer[1],Some(&menu_font));
                }
            }
            if name.starts_with("mods_glass_glow_") {
                use valkyria_ui::overlay_ui::HitAction;
                build_overlay_full_batches(&mut rt, &mut overlay_ui, &tel, res, 0., 0., Some(&menu_font));
                let card = overlay_ui.hits.iter().find(|r| matches!(r.action,
                    HitAction::OpenModSettings(ModId::Crosshair))).unwrap();
                let v = if name.ends_with("_top") { 0.20 } else { 0.82 };
                pointer = [card.x + card.w * 0.59, card.y + v * card.h];
                tel.elapsed_secs += 0.15;
            }
            if name.starts_with("mods_glass_picker") || name == "mods_glass_fire" {
                use valkyria_ui::overlay_ui::{HitAction, OverlayInput, handle_overlay_input};
                build_overlay_full_batches(&mut rt, &mut overlay_ui, &tel, res, 0., 0., Some(&menu_font));
                if name == "mods_glass_fire" {
                    let slider = overlay_ui.hits.iter().find(|h| matches!(h.action, HitAction::DragSlider(..))).unwrap();
                    pointer = [slider.x + slider.w * 0.5, slider.y + slider.h * 0.5];
                } else {
                    let hit = overlay_ui.hits.iter().find(|h| matches!(h.action, HitAction::OpenColor(_))).unwrap();
                    let input = OverlayInput { left_pressed: true, mouse_x: hit.x + hit.w * 0.5,
                        mouse_y: hit.y + hit.h * 0.5, ..Default::default() };
                    handle_overlay_input(&mut rt, &overlay_ui, &input, "");
                    handle_overlay_input(&mut rt, &overlay_ui, &OverlayInput {
                        paste_text: Some("#916BFB"), ..Default::default()
                    }, "");
                }
                tel.elapsed_secs += 0.2;
            }
            if name.starts_with("mods_defaults_") {
                use valkyria_ui::overlay_ui::{handle_overlay_input, HitAction, OverlayInput};
                let mut click = |action: HitAction| {
                    build_overlay_full_batches(&mut rt, &mut overlay_ui, &tel, res, 0., 0., Some(&menu_font));
                    let hit = overlay_ui.hits.iter().find(|h| h.action == action).unwrap();
                    let input = OverlayInput {
                        left_pressed: true,
                        mouse_x: hit.x + hit.w * 0.5,
                        mouse_y: hit.y + hit.h * 0.5,
                        ..Default::default()
                    };
                    handle_overlay_input(&mut rt, &overlay_ui, &input, "");
                };
                click(HitAction::PreviewDefaults);
                if name.contains("_grid_") {
                    click(HitAction::NavPage(OverlayPage::Mods));
                    // Let the outgoing Preferences page finish sliding away before capture.
                    for _ in 0..24 {
                        tel.elapsed_secs += 1. / 60.;
                        build_overlay_full_batches(&mut rt, &mut overlay_ui, &tel, res, 0., 0., Some(&menu_font));
                    }
                }
                tel.elapsed_secs += 0.5;
            }
            if name=="mods_reorder" || drag_clip {
                use valkyria_ui::overlay_ui::{handle_overlay_input,HitAction,OverlayInput};
                rt.store.prefs.favorites.clear();
                build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                let centers: Vec<_> = overlay_ui.hits.iter().filter(|r|matches!(r.action,HitAction::OpenModSettings(_)))
                    .map(|r|[r.x+r.w*0.5,r.y+r.h*0.5]).collect();
                let frame = if drag_clip { ((t-4.)*30.).round() as usize } else { 20 };
                for i in 0..=frame {
                    let f = (i as f32/23.).min(1.);
                    let f = f*f*(3.-2.*f);
                    pointer=[centers[0][0]+(centers[2][0]-centers[0][0])*f,
                        centers[0][1]+34.*(f*2.35).sin()];
                    tel.elapsed_secs+=1./30.;
                    handle_overlay_input(&mut rt,&overlay_ui,&OverlayInput{left_pressed:i==0,left_down:i<24,left_released:i==24,
                        mouse_x:pointer[0],mouse_y:pointer[1],now_secs:tel.elapsed_secs,..Default::default()},"");
                    if i<frame { build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,pointer[0],pointer[1],Some(&menu_font)); }
                }
            }
            if name.starts_with("mods_editor_snap") {
                use valkyria_ui::overlay_ui::{handle_overlay_input,OverlayInput};
                build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,0.,0.,Some(&menu_font));
                let rect=|id|rt.hud_rects.iter().copied().find(|r|r.0==id).unwrap();
                let (_,sx,sy,sw,_)=rect(ModId::ScoreboardTweaks);
                let (_,x,y,tw,th)=rect(ModId::SessionTime);
                let end=[sx+sw-tw*0.5-6.,sy-th*0.5-8.];
                for (n,[mx,my]) in [[x+tw*0.5,y+th*0.5],end,end,[w as f32*0.45,100.]].into_iter().enumerate() {
                    handle_overlay_input(&mut rt,&overlay_ui,&OverlayInput{
                        display_width:w,display_height:h,mouse_x:mx,mouse_y:my,
                        left_pressed:n==0||n==3,left_down:n<2,left_released:n==2,
                        now_secs:t+n as f64/60.,..Default::default()
                    },"");
                    build_overlay_full_batches(&mut rt,&mut overlay_ui,&tel,res,mx,my,Some(&menu_font));
                }
                eprintln!("Snapping {name} {:?}",rt.hud_rects);
            }
            extras.screen_batches = Some(build_overlay_full_batches(
                &mut rt, &mut overlay_ui, &tel, res, pointer[0], pointer[1], Some(&menu_font),
            ));
            if name.starts_with("mods_wardrobe_fit") && rt.menu_prefs().glass_menu {
                extras.hud_blurs = valkyria_ui::overlay_ui::wardrobe::fitting_glass_regions(w, h, 1.);
                extras.world_blur = valkyria_render::post_process::gui_blur(0, 0);
            } else if name.starts_with("mods_editor") || name=="mods_metrics_editor" {
                extras.hud_blurs=overlay_ui.editor_glass_regions(&rt);
            } else if name!="mods_metrics_live" && !name.starts_with("mods_wardrobe_fit") && rt.menu_prefs().blur_menu_backdrop() {
                extras.world_blur = valkyria_render::post_process::menu_filter(rt.menu_prefs(),w,h);
            }
        } else if settings {
            use valkyria_ui::options_view::{Motion, Page, View};
            use valkyria_ui::{
                extra_menus, menus, resource_pack_and_lang_screens as packs, settings_screens as screens,
            };
            let page = match name {
                "opt_worlds" => Page::Worlds,
                "opt_create" => Page::WorldForm,
                "opt_flat" => Page::Flat(false),
                "opt_shaders" => Page::Shaders,
                "opt_shader_options" => Page::ShaderOptions,
                "opt_servers" | "opt_reorder" => Page::Servers,
                "opt_rename" => Page::RenameWorld,
                "opt_custom_world" => Page::CustomizeWorld,
                "opt_confirm" | "opt_lock_confirm" => Page::Confirm,
                "opt_add" => Page::AddServer,
                "opt_lan" => Page::ShareToLan,
                "opt_direct" => Page::ServerForm,
                "opt_join" => Page::Connecting,
                "opt_disconnect" | "opt_disconnect_reason" | "opt_disconnect_small" => Page::Disconnected,
                "opt_video" | "opt_video_large" | "opt_video_small" | "opt_video_custom" => Page::Video,
                "opt_controls" | "opt_controls_search" => Page::Controls,
                "opt_sound" | "opt_events" | "opt_events_small" => Page::Sounds,
                s if s.starts_with("opt_packs") => Page::Packs,
                "opt_language" => Page::Language,
                "opt_skin" => Page::Skin,
                "opt_chat" => Page::Chat,
                _ => Page::Options,
            };
            let view = View::new(page, res, cursor);
            let [x, y] = view.mouse;
            let r = view.res;
            use valkyria_ui::shader_screens::*;
            use valkyria_ui::world_and_server_screens as servers;
            let mut batches = valkyria_ui::options_view::with_menu_style(true, Some(menu_font.clone()), || match page {
                Page::Worlds => {
                    let mut worlds = servers::SelectWorldState::new(vec![servers::SavedWorldEntry {
                        world_name: "Highlands".into(),
                        folder_name: "Highlands".into(),
                        ..Default::default()
                    }]);
                    worlds.selected_index = Some(0);
                    servers::build_select_world_screen(r, &worlds, x, y)
                }
                Page::WorldForm => servers::build_create_world_screen(r, &Default::default(), x, y, t),
                Page::Flat(_) => extra_menus::build_flat_world_screen(r, &Default::default(), x, y, t),
                Page::Shaders => {
                    build_shaders_screen(r, &ShadersScreenState::new(vec![], None, String::new()), x, y)
                }
                Page::ShaderOptions => build_shader_options_screen(
                    r,
                    &ShaderOptionsScreenState {
                        pack_id: "preview".into(),
                        pack_display_name: "Preview".into(),
                        profiles: vec![],
                        active_profile_index: None,
                        options: vec![],
                        dirty: false,
                        scroll_offset: 0.,
                    },
                    x,
                    y,
                ),
                Page::Servers if name=="opt_reorder" => {
                    let list = ["Harbor","Sky Isles","Garden","Summit","Workshop"].map(|name|
                        menus::MultiplayerServerRow{name:name.into(),motd:"Survival".into(),
                            players_text:"4/12".into(),ping_ms:42,..Default::default()});
                    let mut details = vec![menus::ServerDetail::default();list.len()];
                    details[0].carried_y=Some(menus::multiplayer_list_bounds(r).1 as f32+101.);
                    details[3].destination=true;
                    for row in &mut details[1..4] { row.offset=-33.; }
                    menus::server_browser(r,&list,None,false,0,x,y,Some(300),&details)
                }
                Page::Servers => menus::server_browser(
                    r,
                    &[menus::MultiplayerServerRow {
                        name: "Local Game".into(),
                        motd: "Welcome!".into(),
                        players_text: "2/8".into(),
                        ping_ms: 32,
                        ..Default::default()
                    }],
                    Some(0),
                    true,
                    0,
                    x,
                    y,
                    Some(300),
                    &[menus::ServerDetail { favorite: true, history: vec![54,39,62,47,45,38,51,32], ..Default::default() }],
                ),
                Page::RenameWorld => extra_menus::build_rename_world_screen(
                    r,
                    &extra_menus::RenameWorldState::new("Test", "Test"),
                    x,
                    y,
                    t,
                ),
                Page::CustomizeWorld => extra_menus::build_customize_world_screen(r, &Default::default(), x, y),
                Page::Confirm if name=="opt_lock_confirm"=>packs::build_yes_no_screen(r,&menus::difficulty_confirmation(2),x,y),
                Page::Confirm => {
                    packs::build_yes_no_screen(r, &packs::YesNoDialogState::delete_world("Test"), x, y)
                }
                Page::AddServer => servers::build_add_server_screen(r, &Default::default(), x, y, t),
                Page::ShareToLan => menus::build_share_to_lan_screen(r, &Default::default(), x, y),
                Page::ServerForm => servers::build_direct_connect_screen(
                    r,
                    &servers::DirectConnectState::new("localhost"),
                    x,
                    y,
                    t,
                ),
                Page::Connecting => servers::build_connecting_screen(r, &Default::default(), x, y),
                Page::Disconnected => {
                    let reason = if name == "opt_disconnect" {
                        "Connection timed out".to_string()
                    } else {
                        let raw = r##"{"extra":[{"color":"red","text":"You are temporarily banned for "},
                            {"text":"29d 22h 40m 46s"},
                            {"color":"red","text":" from this server!\n\n"},
                            {"color":"gray","text":"Reason: "},
                            {"text":"Cheating through the use of unfair game advantages.\n"},
                            {"color":"gray","text":"Find out more: "},
                            {"text":"https://www.hypixel.net/appeal","color":"aqua","underlined":true},
                            {"color":"gray","text":"\n\nBan ID: "},
                            {"text":"#EXAMPLE\n"},
                            {"color":"gray","text":"Sharing your Ban ID may affect the processing of your appeal!"}],"text":""}"##;
                        crate::session::GameSession::connection_failure(
                            "example.org", 25565, valkyria_protocol::ProtoError::Disconnected(raw.to_owned()),
                        )
                    };
                    servers::build_disconnected_screen(
                        r, &servers::DisconnectedState::connect_failed(reason), x, y,
                    )
                },
                Page::Video => screens::build_video_settings_screen(
                    r,
                    &screens::VideoSettingsValues {
                        gui_scale: scale as u8,
                        ..Default::default()
                    },
                    x,
                    y,
                ),
                Page::Controls => {
                    let mut controls = screens::ControlsScreenState::default();
                    if name == "opt_controls_search" {
                        controls.search.set_text("Space");
                        controls.search.set_focused(true);
                    }
                    screens::build_controls_screen(r, &controls, x, y)
                },
                Page::Sounds if name.starts_with("opt_events") => {
                    let mut mixer=screens::EventMixer::default();
                    mixer.names=vec!["ambient.cave.cave".into(),"ambient.weather.rain".into(),"ambient.weather.thunder".into(),"dig.cloth".into(),"dig.grass".into(),"dig.gravel".into(),"dig.sand".into()];
                    if let Some(dir)=std::env::var_os("VALK_MIXER_ASSETS") {
                        let audio=valkyria_audio::live_engine::LiveSoundEngine::from_assets_dir(dir,"1.8",44100).unwrap();
                        mixer.names=audio.registry().event_names().map(str::to_owned).collect();
                        mixer.index_names();
                        eprintln!("Loaded {} sound events",mixer.names.len());
                    }
                    mixer.set("ambient.weather.rain",35);
                    mixer.set("ambient.weather.thunder",0);
                    if name.ends_with("small"){mixer.search.set_text("weather");}
                    screens::build_event_screen(r,&mixer,x,y,t)
                }
                Page::Sounds => screens::build_sounds_screen(r, &Default::default(), x, y),
                Page::Packs => {
                    let pack = |title:&str,desc:&str|packs::ResourcePackEntryUi::new(format!("{title}.zip"),title,desc,1);
                    let mut state=packs::ResourcePacksScreenState::new(vec![
                        pack("Winter Lights","Cooler skies and softer clouds"),
                        pack("Copper 16x","Warm metal and wood textures"),
                        pack("Nightfall 32x","Deep blue skies and stars"),
                        pack("Soft Glass","Clear borders for stained glass"),
                        pack("Short Swords","Smaller blades and low fire"),
                    ],vec![pack("Orchid 16x","Lavender inventory accents"),pack("Slate","Dark stone and cobblestone"),pack("Cloudline","Bright skies")]);
                    state.enable_browser(["Nightfall 32x.zip".to_owned(),"Slate.zip".to_owned()].into_iter().collect(),&[]);
                    if name=="opt_packs_search" {
                        let b=state.browser.as_mut().unwrap();
                        b.search.set_text("skies");
                        b.search.set_focused(true);
                        state.update_filter();
                    }
                    if name=="opt_packs_drag" {
                        let s=r.scale_factor as f32;
                        let (left,top,_,_)=packs::resource_pack_list_bounds(r,packs::ResourcePackColumn::Selected);
                        let px=(left+84) as f32*s;
                        let py=(top+31) as f32*s;
                        state.browser_press(r,px,py,true);
                        for frame in 1..=8 {
                            state.browser_motion(r,[px-15.*s,py+63.*s],true,false,frame as f64/60.,false);
                        }
                    }
                    packs::build_resource_packs_screen(r,&state,x,y)
                },
                Page::Language => packs::build_language_screen(r, &Default::default(), x, y),
                Page::Skin => extra_menus::build_skin_customization_screen(r, &Default::default(), x, y),
                Page::Chat => extra_menus::build_chat_options_screen(r, &Default::default(), x, y),
                Page::Options => menus::build_options_menu_ex(
                    r,
                    &Default::default(),
                    x,
                    y,
                    match name {
                        "opt_locked"=>menus::OptionsDifficultyMode::SingleplayerLocked,
                        "opt_world_options"=>menus::OptionsDifficultyMode::SingleplayerUnlocked,
                        _=>menus::OptionsDifficultyMode::Hidden,
                    },
                ),
            });
            let mut motion = Motion::default();
            let accent = [0.75, 0.72, 1., 1.];
            motion.style = scene.button_style(accent);
            if name == "opt_light" {
                motion.style.as_mut().unwrap().fill = [0.78, 0.75, 1., 1.];
            }
            motion.paint(view, 0., accent, &mut Default::default());
            extras.world_blur = (1 << 16) | motion.paint(view, 0.3, accent, &mut batches);
            extras.screen_batches = Some(batches);
        }
        // Fitting views recompose the frame. Attach the atlas to the final frame only.
        if !uploaded_font {
            let (width, height) = menu_font.dimensions();
            extras.keyed_ui_icon_uploads.push((
                valkyria_ui::modern_font::PINNED_MODERN_FONT_ATLAS_KEY,
                width, height, menu_font.rgba().to_vec(),
            ));
            uploaded_font = true;
        }
        let lightmap = if name == "site_winter_day" {
            winter_daylight(&mut extras)
        } else {
            scene.lightmap()
        };
        let (eye, yaw, pitch) = extras.render_camera_override.unwrap();
        let (_, rgba) = if gpu.has_vk_fast() && std::env::var_os("VALKYRIA_NIGHT_WGPU").is_none() {
            gpu.render_vk_fast_rgba(
                eye,
                yaw,
                pitch,
                model::FOV,
                &extras,
                Some(lightmap),
                [1., 1.],
                &[],
            )
        } else {
            gpu.render_rgba(
                eye,
                yaw,
                pitch,
                model::FOV,
                &extras,
                Some(lightmap),
                [1., 1.],
                &[],
            )
        }
        .unwrap();
        if name == "idle" && std::env::var_os("VALK_STUDIO_LIGHT_PROBE").is_some() {
            // Hold pose, particles, camera and brightness fixed. Only move the light.
            let mut sample = |sway: f32| {
                extras.cinematic_lights = Some([1., sway, 1., 1.]);
                gpu.render_vk_fast_rgba(
                    eye,
                    yaw,
                    pitch,
                    model::FOV,
                    &extras,
                    Some(scene.lightmap()),
                    [1., 1.],
                    &[],
                )
                .unwrap()
                .1
            };
            let a = sample(-0.74);
            let b = sample(0.74);
            let affected = a
                .chunks_exact(4)
                .zip(b.chunks_exact(4))
                .filter(|(p, q)| p[0].abs_diff(q[0]) > 4)
                .count();
            eprintln!("Nightfall fixed camera: {affected} pixels respond to flame displacement");
            assert!(affected > 100 && affected < ((w * h) / 4) as usize);
        }
        if !name.starts_with("mods_site_") { assert_ne!(rgba, previous); }
        if name == "video" {
            use std::io::Write;
            clip.as_mut().unwrap().write_all(&rgba).unwrap();
        } else if let Some(path) = std::env::var_os("VALKYRIA_NIGHT_SHOTS") {
            if name == "site_native" {
                std::fs::write(std::path::PathBuf::from(&path).join("site_native.rgba"), &rgba).unwrap();
            }
            std::fs::write(
                std::path::PathBuf::from(path).join(if hud_clip {format!("Hud{:02}.png",((t-4.)*30.).round() as usize)} else if drag_clip { format!("drag{:02}.png",((t-4.)*30.).round() as usize) } else {format!("{name}.png")}),
                valkyria_render::client_extras::encode_rgba_png(w, h, &rgba).unwrap(),
            )
            .unwrap();
        }
        previous = rgba;
    }
}
