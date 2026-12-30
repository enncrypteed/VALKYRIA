//! Standalone asset validation, connection smoke test, and world viewer.
use crate::item_icons::{build_vanilla_block_icon_atlas, set_active_biome_colormaps};
use crate::parse_host_port;
use crate::session::GameSession;
use valkyria_assets::VanillaAssets;
use valkyria_assets::extra_textures::load_biome_colormaps_from_pack_stack;
use valkyria_mesher::BakedBlockCache;
use valkyria_physics::PlayerInput;
use valkyria_render::mesher::mesh_world;
use valkyria_world::ClientWorld;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(super) fn run(args: &[String], jar_path: &Path, username: &str) {
    let t_start = Instant::now();
    let summary = VanillaAssets::inspect(jar_path).expect("inspect 1.8.9 jar");
    log::info!(
        "1.8.9 jar SHA-1: {} (official vanilla match: {}) | {} block textures, {} blockstates, {} block models",
        summary.sha1,
        summary.matches_vanilla_189,
        summary.block_textures,
        summary.blockstates,
        summary.block_models
    );

    let mut assets = VanillaAssets::open(jar_path).expect("open 1.8.9 jar");
    let block_atlas = assets
        .build_block_atlas()
        .expect("build 1.8.9 block texture atlas");
    let item_atlas = assets
        .build_item_atlas()
        .expect("build 1.8.9 item texture atlas");
    let mob_textures = assets
        .load_mob_textures()
        .expect("load all 14 vanilla 1.8.9 mob skins");

    let mut baked_models = BakedBlockCache::new();
    let baked_count = {
        let mut resolver = assets.model_resolver();
        baked_models.preload_common(&mut resolver)
    };
    log::info!(
        "Loaded 1.8.9 assets (block atlas {}x{}, item atlas {}x{}, {} baked JSON models) in {:.2} ms",
        block_atlas.width,
        block_atlas.height,
        item_atlas.width,
        item_atlas.height,
        baked_count,
        t_start.elapsed().as_secs_f64() * 1000.0
    );

    if let Some(pos) = args.iter().position(|a| a == "--connect-test") {
        let target = args
            .get(pos + 1)
            .map(String::as_str)
            .unwrap_or("127.0.0.1:25565");
        let (host, port) = parse_host_port(target);
        let ba = Arc::new(block_atlas);
        let ia = Arc::new(item_atlas);
        if let Ok(base_src) = valkyria_assets::resource_packs::ResourcePackSource::open(jar_path) {
            let stack = valkyria_assets::resource_packs::ResourcePackStack::new(base_src);
            set_active_biome_colormaps(Some(load_biome_colormaps_from_pack_stack(&stack).into()));
        }
        let bia = Arc::new(build_vanilla_block_icon_atlas(
            &mut assets,
            &ba,
            Some(&mob_textures),
        ));
        let mut session = GameSession::connect(&host, port, username, Arc::clone(&ba), ia, bia)
            .expect("connect to server");
        let mut world = ClientWorld::new();
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline {
            session.pump_packets(&mut world);
            if session.spawned && world.chunks.len() >= 100 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let walk = PlayerInput {
            forward: true,
            ..PlayerInput::default()
        };
        for _ in 0..20 {
            session.tick_20tps(
                &mut world,
                walk,
                session.physics.yaw,
                session.physics.pitch,
                None,
                false,
                false,
            );
        }
        let dirty = world.take_dirty_chunks();
        let t_mesh = Instant::now();
        let mut total_opaque_tris = 0usize;
        let mut total_trans_tris = 0usize;
        for cpos in &dirty {
            let m = valkyria_render::mesher::mesh_chunk_with_baked(
                &world,
                *cpos,
                &ba,
                Some(&baked_models),
            );
            total_opaque_tris += m.opaque_indices.len() / 3;
            total_trans_tris += m.trans_indices.len() / 3;
        }
        let batches = session.build_lit_entity_batches(
            &world,
            1.0,
            false,
            0.0,
            0.0,
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
        );
        let ent_tris: usize = batches.iter().map(|b| b.indices.len() / 3).sum();
        println!(
            "LIVE_CONNECT_OK: server={}:{} spawned={} pos=({:.1},{:.1},{:.1}) on_ground={} chunks={} ents={} mob_batches={} ent_tris={} opaque_tris={} trans_tris={} mesh_ms={:.2}",
            host,
            port,
            session.spawned,
            session.physics.pos_x,
            session.physics.pos_y,
            session.physics.pos_z,
            session.physics.on_ground,
            world.chunks.len(),
            session.entities.len(),
            batches.len(),
            ent_tris,
            total_opaque_tris,
            total_trans_tris,
            t_mesh.elapsed().as_secs_f64() * 1000.0
        );
        if !session.spawned || world.chunks.is_empty() {
            std::process::exit(2);
        }
        return;
    }

    // Only the block atlas is used by the standalone viewer and mesh check.
    drop((assets, item_atlas, mob_textures, baked_models));

    if let Some(pos) = args.iter().position(|a| a == "--world") {
        let dir = PathBuf::from(
            args.get(pos + 1)
                .map(String::as_str)
                .unwrap_or(".local/test_server/valkyria_world"),
        );
        let (lvl, world) =
            valkyria_region::load_world_around_spawn(&dir, 8).expect("load vanilla 1.8.9 world");
        log::info!(
            "Loaded Anvil 1.8.9 world '{}' (seed {}, spawn {},{},{}) -> {} chunks",
            lvl.level_name,
            lvl.seed,
            lvl.spawn_x,
            lvl.spawn_y,
            lvl.spawn_z,
            world.chunks.len()
        );
        valkyria_render::run_viewer(&world, block_atlas);
        return;
    }

    let radius = args
        .iter()
        .position(|a| a == "--radius")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(8);
    let world = ClientWorld::generate_showcase(radius);

    if args.iter().any(|a| a == "--verify") {
        let t_mesh = Instant::now();
        let mesh = mesh_world(&world, &block_atlas);
        println!(
            "VERIFY OK: jar_match={} atlas={}x{} ({} tiles) chunks={} verts={} tris={} mesh_ms={:.2}",
            summary.matches_vanilla_189,
            block_atlas.width,
            block_atlas.height,
            block_atlas.tiles.len(),
            world.chunks.len(),
            mesh.vertices.len(),
            mesh.indices.len() / 3,
            t_mesh.elapsed().as_secs_f64() * 1000.0
        );
        return;
    }

    valkyria_render::run_viewer(&world, block_atlas);
}
