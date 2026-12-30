//! Interactive startup. Load the render resources and block models concurrently.
use crate::app_controller::{AppController, sync_font_metrics_from_snapshot};
use crate::item_icons::set_active_biome_colormaps;
use crate::paths;
use crate::singleplayer_sim::load_or_init_options;
use valkyria_assets::reload_snapshot::build_resource_reload_snapshot_from_stack;
use valkyria_assets::resource_packs::ResourcePackStack;
use valkyria_auth::AccountSession;
use valkyria_mesher::BakedBlockCache;
use valkyria_render::RenderResources;
use valkyria_world::ClientWorld;
use std::path::PathBuf;
use std::time::Instant;

pub(super) fn run(
    connect: Option<(String, u16)>,
    jar_path: PathBuf,
    username: String,
    saved_online_session: Option<AccountSession>,
    capture_dir: Option<PathBuf>,
) {
    paths::prepare(paths()).unwrap_or_else(|e| {
        eprintln!("Cannot prepare game directories: {e}");
        std::process::exit(1);
    });
    log::info!(
        "Game directory {:?}, archive {:?}, assets {:?}",
        paths().root,
        jar_path,
        paths().assets
    );
    let t_snap = Instant::now();
    let startup_opts = load_or_init_options();
    let pack_dir = &paths().packs;
    // The resource stack expects highest priority first.
    let active_pack_paths: Vec<PathBuf> = startup_opts
        .resource_packs
        .iter()
        .rev()
        .filter_map(|name| valkyria_settings::options::resolve_resource_pack_path(pack_dir, name))
        .collect();
    let assets_dir = paths().assets.as_path();
    let assets_opt = assets_dir.exists().then_some(assets_dir);
    let stack = ResourcePackStack::open_paths(&jar_path, &active_pack_paths)
        .expect("open startup resource packs");
    let (snapshot, startup_baked_models) = std::thread::scope(|s| {
        let baked_handle = s.spawn(|| {
            let mut baked = BakedBlockCache::new();
            let count = baked.preload_common_from_stack(&stack);
            log::info!("Preloaded {count} block models");
            baked
        });
        let snap = build_resource_reload_snapshot_from_stack(
            &stack,
            &jar_path,
            assets_opt,
            &startup_opts.lang,
            startup_opts.mipmap_levels.max(0) as u32,
        )
        .expect("build unified 1.8.9 resource reload snapshot");
        let baked = baked_handle.join().expect("parallel baked model preload");
        (snap, baked)
    });
    drop(stack);
    sync_font_metrics_from_snapshot(&snapshot);
    set_active_biome_colormaps(Some(snapshot.biome_colormaps.clone()));
    valkyria_ui::quad::set_force_unicode_font(
        startup_opts.force_unicode_font || snapshot.i18n.check_unicode(),
    );
    log::info!(
        "Startup snapshot ({} active packs): blocks {}x{} ({} tiles, mip {}), items {}x{} ({} tiles), {} 3D block icons, {} flipbooks in {:.2} ms",
        snapshot.active_pack_names.len(),
        snapshot.block_atlas.width,
        snapshot.block_atlas.height,
        snapshot.block_atlas.tiles.len(),
        snapshot.block_effective_mipmaps,
        snapshot.item_atlas.width,
        snapshot.item_atlas.height,
        snapshot.item_atlas.tiles.len(),
        snapshot.block_icon_atlas.uvs.len(),
        snapshot.flipbooks.len(),
        t_snap.elapsed().as_secs_f64() * 1000.0
    );
    let controller = AppController::new(
        connect,
        jar_path,
        username,
        saved_online_session,
        startup_opts,
        &snapshot,
        capture_dir,
    );
    let world = ClientWorld::new();
    let resources = RenderResources::from_reload_snapshot(&snapshot, Some(startup_baked_models));
    // Release pack metadata and source-only tables before entering the event loop.
    drop(snapshot);
    valkyria_render::run_viewer_live(world, resources, Box::new(controller));
}
