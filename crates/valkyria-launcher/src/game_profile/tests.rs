use std::fs::{self, File};

use valkyria_nbt::{NbtCompound, TagType, write_gzip_nbt};

use super::*;
use crate::test_dir::TestDir;

fn write_synthetic_world(
    saves_root: &Path,
    folder: &str,
    level_name: &str,
    gamemode: i32,
    last_played: i64,
    seed: i64,
    extra_payload_bytes: usize,
) {
    let world_dir = saves_root.join(folder);
    fs::create_dir_all(world_dir.join("region")).expect("create world dir");

    let mut data = NbtCompound::new();
    data.set_string("LevelName", level_name);
    data.set_int("GameType", gamemode);
    data.set_long("LastPlayed", last_played);
    data.set_long("RandomSeed", seed);
    data.set_long("SizeOnDisk", 0);

    let mut root = NbtCompound::new();
    root.set_compound("Data", data);

    let level_file = File::create(world_dir.join("level.dat")).expect("create level.dat");
    write_gzip_nbt(level_file, &root).expect("write gzip level.dat");

    if extra_payload_bytes > 0 {
        fs::write(
            world_dir.join("region").join("r.0.0.mca"),
            vec![0xAA; extra_payload_bytes],
        )
        .expect("write dummy region file");
    }
}

#[test]
fn servers_dat_byte_exact_nbt_roundtrip_and_format() {
    let fixture = TestDir::new();
    let dir = fixture.path();
    let path = dir.join("servers.dat");

    let mut list = VanillaServerList::load_or_default(&path).expect("load_or_default");
    assert_eq!(list.len(), 1);
    assert_eq!(list.entries()[0].name, DEFAULT_LOCAL_SERVER_NAME);
    assert_eq!(list.entries()[0].ip, DEFAULT_LOCAL_SERVER_IP);
    assert_eq!(list.entries()[0].icon, None);
    assert_eq!(list.entries()[0].accept_textures, None);
    assert_eq!(list.entries()[0].hide_address, None);

    list.add_entry(
        VanillaServerEntry::new("Arena", "arena.example")
            .with_icon("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=")
            .with_accept_textures(Some(true))
            .with_hide_address(Some(false)),
    );
    list.add_entry(
        VanillaServerEntry::new("Private SMP", "smp.example.com:25566")
            .with_accept_textures(Some(false))
            .with_hide_address(Some(true)),
    );

    let bytes_first = list.to_nbt_bytes().expect("encode first");

    // The unnamed root compound contains an uncompressed list of server compounds.
    assert_eq!(bytes_first[0], TagType::Compound.id());
    assert_eq!(&bytes_first[1..3], &[0x00, 0x00]);
    assert_eq!(bytes_first[3], TagType::List.id());
    assert_eq!(&bytes_first[4..6], &[0x00, 0x07]);
    assert_eq!(&bytes_first[6..13], b"servers");
    assert_eq!(bytes_first[13], TagType::Compound.id());
    assert_eq!(&bytes_first[14..18], &3i32.to_be_bytes());
    assert_ne!(&bytes_first[0..2], &[0x1F, 0x8B]);

    list.save(&path).expect("save servers.dat");
    let bytes_on_disk = fs::read(&path).expect("read raw servers.dat");
    assert_eq!(bytes_on_disk, bytes_first);

    let reloaded = VanillaServerList::load(&path).expect("load servers.dat");
    assert_eq!(reloaded, list);
    assert!(reloaded.entries()[2].is_address_hidden());
    assert!(!reloaded.entries()[1].is_address_hidden());

    let bytes_second = reloaded.to_nbt_bytes().expect("encode second");
    assert_eq!(bytes_second, bytes_first, "NBT round-trip must be byte-exact");

    let empty = VanillaServerList::empty();
    let empty_bytes_1 = empty.to_nbt_bytes().expect("encode empty");
    let empty_decoded = VanillaServerList::from_nbt_bytes(&empty_bytes_1).expect("decode empty");
    assert_eq!(empty_decoded, empty);
    let empty_bytes_2 = empty_decoded.to_nbt_bytes().expect("re-encode empty");
    assert_eq!(empty_bytes_1, empty_bytes_2);
}

#[test]
fn servers_dat_crud_and_ordering() {
    let mut custom = VanillaServerList::new();
    assert_eq!(custom.entries()[0].ip, DEFAULT_LOCAL_SERVER_IP);
    let idx_a = custom.add_server("Alpha", "alpha.example:25565");
    let idx_b = custom.add_server("Beta", "beta.example:25565");
    assert_eq!(idx_a, 1);
    assert_eq!(idx_b, 2);

    assert!(!custom.move_up(0));
    assert!(!custom.move_down(2));
    assert!(!custom.move_up(99));
    assert!(!custom.move_down(99));

    assert!(custom.move_up(2));
    assert_eq!(custom.entries()[1].name, "Beta");
    assert_eq!(custom.entries()[2].name, "Alpha");

    assert!(custom.move_down(0));
    assert_eq!(custom.entries()[0].name, "Beta");
    assert_eq!(custom.entries()[1].name, DEFAULT_LOCAL_SERVER_NAME);

    let removed = custom.remove_server(1).expect("remove idx 1");
    assert_eq!(removed.name, DEFAULT_LOCAL_SERVER_NAME);
    assert_eq!(custom.len(), 2);
    assert_eq!(custom.remove_server(99), None);
}

#[test]
fn scan_saves_directory_sorts_by_last_played_desc_and_handles_synthetic_worlds() {
    let fixture = TestDir::new();
    let dir = fixture.path();

    write_synthetic_world(dir, "older_world", "Old Base", 0, 1_700_000_000_000, 42, 512);
    write_synthetic_world(dir, "newest_world", "PvP Arena", 1, 1_760_000_000_000, 189, 4096);
    write_synthetic_world(dir, "empty_name_world", "", 2, 1_730_000_000_000, -999, 0);

    fs::create_dir_all(dir.join("logs")).unwrap();
    fs::write(dir.join("logs").join("latest.log"), b"hello").unwrap();
    fs::write(dir.join("readme.txt"), b"not a world").unwrap();
    fs::create_dir_all(dir.join("corrupt_world")).unwrap();
    fs::write(dir.join("corrupt_world").join("level.dat"), b"not gzip").unwrap();

    let worlds = scan_saves_directory(dir).expect("scan synthetic saves");
    assert_eq!(worlds.len(), 3);

    assert_eq!(worlds[0].folder_name, "newest_world");
    assert_eq!(worlds[0].world_name, "PvP Arena");
    assert_eq!(worlds[0].gamemode, 1);
    assert_eq!(worlds[0].gamemode_name(), "Creative");
    assert_eq!(worlds[0].last_played, 1_760_000_000_000);
    assert_eq!(worlds[0].seed, 189);
    assert!(worlds[0].size_bytes >= 4096);

    assert_eq!(worlds[1].folder_name, "empty_name_world");
    assert_eq!(worlds[1].world_name, "empty_name_world");
    assert_eq!(worlds[1].gamemode, 2);
    assert_eq!(worlds[1].gamemode_name(), "Adventure");
    assert_eq!(worlds[1].seed, -999);

    assert_eq!(worlds[2].folder_name, "older_world");
    assert_eq!(worlds[2].world_name, "Old Base");
    assert_eq!(worlds[2].gamemode, 0);
    assert_eq!(worlds[2].gamemode_name(), "Survival");
    assert_eq!(worlds[2].seed, 42);
    assert!(worlds[2].size_bytes >= 512);

    let missing = scan_saves_directory(dir.join("does_not_exist")).expect("missing saves");
    assert!(missing.is_empty());
}

#[test]
fn combined_scan_keeps_a_standalone_server_world_and_recovers_its_backup() {
    let fixture = TestDir::new();
    let root = fixture.path();
    let saves = root.join("saves");
    let local = root.join(".local");
    write_synthetic_world(&saves, "solo", "Singleplayer", 0, 100, 1, 0);
    write_synthetic_world(&local, "test_server", "Server", 1, 200, 2, 0);

    let server = local.join("test_server");
    fs::rename(server.join("level.dat"), server.join("level.dat_old")).unwrap();
    fs::write(server.join("level.dat"), b"broken").unwrap();

    let worlds = scan_saves_with_local_test_server(&saves, root).unwrap();
    assert_eq!(worlds.len(), 2);
    assert_eq!(worlds[0].world_name, "Server");
    assert_eq!(worlds[1].world_name, "Singleplayer");
}

#[test]
fn scan_saves_directory_finds_real_local_test_server_world() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let test_server_dir = workspace_root.join(".local").join("test_server");

    let folder = "valkyria_world";
    if !test_server_dir.join(folder).join("level.dat").is_file() {
        eprintln!(
            "Skipping real .local/test_server scan test: {} not present",
            test_server_dir.display()
        );
        return;
    }

    let worlds = scan_saves_directory(&test_server_dir).expect("scan .local/test_server");
    assert!(
        !worlds.is_empty(),
        "expected at least one world in .local/test_server"
    );

    let local_world = worlds
        .iter()
        .find(|w| w.folder_name == folder)
        .expect("expected local test world");

    assert_eq!(local_world.seed, 189);
    assert!(!local_world.world_name.is_empty());
    assert!(local_world.gamemode <= 3);
    assert!(local_world.last_played > 0);
    assert!(local_world.size_bytes > 1024);

    let fixture = TestDir::new();
    let synthetic_saves = fixture.path();
    write_synthetic_world(
        synthetic_saves,
        "newer_save",
        "My Newer World",
        1,
        i64::MAX - 10,
        777,
        128,
    );

    let combined =
        scan_saves_with_local_test_server(synthetic_saves, &workspace_root).expect("combined scan");
    assert!(combined.len() >= 2);
    assert_eq!(combined[0].folder_name, "newer_save");
    assert!(combined.iter().any(|w| w.folder_name == folder));
    for pair in combined.windows(2) {
        assert!(pair[0].last_played >= pair[1].last_played);
    }
}

#[test]
fn invalid_selections_and_addresses_leave_the_picker_open() {
    let mut flow = AppScreenFlow::Singleplayer {
        worlds: Vec::new(),
        selected: Some(12),
    };
    let original = flow.clone();
    assert_eq!(flow.launch_selected_world(), None);
    assert_eq!(flow, original);

    let mut servers = VanillaServerList::empty();
    servers.add_server("Invalid", "invalid.example:0");
    servers.add_server("Private", "[::1]:25566");
    flow.open_multiplayer(servers);
    assert!(flow.set_direct_connect_ip("localhost:99999"));
    let original = flow.clone();
    assert!(matches!(
        flow.connect_to_selected_server("Player"),
        Err(GameProfileError::InvalidServerAddress(_))
    ));
    assert!(matches!(
        flow.connect_direct_current("Player"),
        Err(GameProfileError::InvalidServerAddress(_))
    ));
    assert_eq!(flow, original);

    assert!(flow.select_server(1));
    flow.connect_to_selected_server("Player").unwrap();
    assert!(matches!(
        flow,
        AppScreenFlow::Connecting { host, port: 25566, .. } if host == "::1"
    ));
}

#[test]
fn app_screen_flow_full_lifecycle_and_options_persistence() {
    let fixture = TestDir::new();
    let dir = fixture.path();
    let saves_dir = dir.join("saves");
    let servers_dat = dir.join("servers.dat");
    let options_txt = dir.join("options.txt");

    write_synthetic_world(
        &saves_dir,
        "survival_1",
        "Survival 1.8.9",
        0,
        2_000_000,
        12345,
        256,
    );
    write_synthetic_world(&saves_dir, "creative_2", "Creative Lab", 1, 1_000_000, 67890, 256);

    // Unknown entries and key bindings must survive edits to other settings.
    fs::write(
        &options_txt,
        "fov:0.5\nmouseSensitivity:0.4\nrenderDistance:8\nguiScale:2\nbobView:false\nao:0\ngamma:0.5\nsoundCategory_master:0.75\nkey_key.forward:17\ncustomModFlag:enabled\n",
    )
    .expect("write initial options.txt");

    let mut flow = AppScreenFlow::new();
    assert!(flow.is_main_menu());
    assert_eq!(flow.screen_title(), "Main Menu");

    let quit = flow
        .handle_main_menu_action(
            MainMenuAction::Singleplayer,
            &saves_dir,
            &servers_dat,
            &options_txt,
        )
        .expect("open singleplayer");
    assert!(!quit);
    assert_eq!(flow.selected_world().unwrap().folder_name, "survival_1");
    assert!(flow.select_world(1));
    assert_eq!(flow.selected_world().unwrap().folder_name, "creative_2");
    assert!(!flow.select_world(99));

    let launched = flow.launch_selected_world().expect("launch selected world");
    assert_eq!(launched.folder_name, "creative_2");
    assert!(flow.is_in_game());

    flow.back_to_main_menu();
    assert!(flow.is_main_menu());

    flow.handle_main_menu_action(
        MainMenuAction::Multiplayer,
        &saves_dir,
        &servers_dat,
        &options_txt,
    )
    .expect("open multiplayer");
    assert_eq!(flow.selected_server().unwrap().ip, DEFAULT_LOCAL_SERVER_IP);

    assert!(flow.begin_add_server());
    assert_eq!(flow.screen_title(), "Edit Server Info");
    assert!(flow.cancel_add_server());
    assert_eq!(flow.screen_title(), "Play Multiplayer");

    assert!(flow.begin_add_server());
    let added_idx = flow
        .confirm_add_server("Arena", "arena.example")
        .expect("confirm add server");
    assert_eq!(added_idx, 1);
    assert_eq!(flow.selected_server().unwrap().name, "Arena");

    assert!(flow.move_selected_server_up());
    assert_eq!(flow.selected_server().unwrap().name, "Arena");
    assert!(flow.move_selected_server_down());
    assert_eq!(flow.selected_server().unwrap().name, "Arena");

    assert!(
        flow.save_multiplayer_servers(&servers_dat)
            .expect("save multiplayer servers")
    );
    let persisted = VanillaServerList::load(&servers_dat).expect("reload servers.dat");
    assert_eq!(persisted.len(), 2);
    assert_eq!(persisted.entries()[1].ip, "arena.example");

    assert!(flow.set_direct_connect_ip("127.0.0.1:25565"));
    flow.connect_direct_current("Player").expect("direct connect");
    assert!(flow.is_connecting());
    assert!(flow.update_connecting_status("Logging in..."));
    match &flow {
        AppScreenFlow::Connecting {
            host,
            port,
            username,
            status_text,
        } => {
            assert_eq!(host, "127.0.0.1");
            assert_eq!(*port, 25565);
            assert_eq!(username, "Player");
            assert_eq!(status_text, "Logging in...");
        }
        other => panic!("expected Connecting, got {other:?}"),
    }

    flow.enter_game();
    assert!(flow.is_in_game());

    flow.disconnect("Timed out");
    assert!(flow.is_disconnected());
    assert_eq!(
        flow,
        AppScreenFlow::Disconnected {
            reason: "Timed out".to_owned()
        }
    );

    flow.back_to_main_menu();
    assert!(flow.is_main_menu());

    flow.handle_main_menu_action(MainMenuAction::Options, &saves_dir, &servers_dat, &options_txt)
        .expect("open options");

    match &flow {
        AppScreenFlow::Options {
            fov,
            sensitivity,
            render_distance,
            master_volume,
            gui_scale,
            view_bobbing,
            smooth_lighting,
            fullbright,
        } => {
            assert!((*fov - 90.0).abs() < 1e-4);
            assert!((*sensitivity - 0.4).abs() < 1e-4);
            assert_eq!(*render_distance, 8);
            assert!((*master_volume - 0.75).abs() < 1e-4);
            assert_eq!(*gui_scale, 2);
            assert!(!*view_bobbing);
            assert!(!*smooth_lighting);
            assert!(!*fullbright);
        }
        other => panic!("expected Options, got {other:?}"),
    }

    assert!(flow.set_fov(150.0)); // clamped to 110.0
    assert!(flow.set_sensitivity(0.65));
    assert!(flow.set_render_distance(64)); // clamped to 32
    assert!(flow.set_master_volume(0.5));
    assert_eq!(flow.cycle_gui_scale(), Some(3));
    assert_eq!(flow.toggle_view_bobbing(), Some(true));
    assert_eq!(flow.toggle_smooth_lighting(), Some(true));
    assert_eq!(flow.toggle_fullbright(), Some(true));

    assert!(
        flow.save_options_and_return_to_menu(&options_txt)
            .expect("save options")
    );
    assert!(flow.is_main_menu());

    let saved_opts = VanillaOptions::load_file(&options_txt).expect("reload options.txt");
    assert!((saved_opts.fov_degrees() - 110.0).abs() < 1e-4);
    assert!((saved_opts.mouse_sensitivity - 0.65).abs() < 1e-4);
    assert_eq!(saved_opts.render_distance, 32);
    assert!((saved_opts.sound_level(SoundCategory::Master) - 0.5).abs() < 1e-4);
    assert_eq!(saved_opts.gui_scale, 3);
    assert!(saved_opts.bob_view);
    assert_eq!(saved_opts.ao, 2);
    assert!((saved_opts.gamma - FULLBRIGHT_GAMMA).abs() < 1e-4);
    assert!(
        saved_opts
            .unknown_entries
            .iter()
            .any(|(k, v)| k == "customModFlag" && v == "enabled"),
        "unknown options.txt keys must be preserved on save"
    );

    // Disabling fullbright resets gamma on save.
    flow.open_options_from_file(&options_txt).expect("reopen options");
    assert_eq!(flow.toggle_fullbright(), Some(false));
    flow.save_options_to_file(&options_txt)
        .expect("save options without fullbright");
    let after_disable = VanillaOptions::load_file(&options_txt).expect("reload options.txt");
    assert!((after_disable.gamma - 0.0).abs() < 1e-4);

    flow.back_to_main_menu();
    let should_quit = flow
        .handle_main_menu_action(MainMenuAction::Quit, &saves_dir, &servers_dat, &options_txt)
        .expect("quit");
    assert!(should_quit);
}

#[test]
fn parse_server_address_supports_default_port_ipv4_hostname_and_ipv6() {
    assert_eq!(
        parse_server_address("127.0.0.1:25565").unwrap(),
        ("127.0.0.1".to_owned(), 25565)
    );
    assert_eq!(
        parse_server_address("arena.example").unwrap(),
        ("arena.example".to_owned(), 25565)
    );
    assert_eq!(
        parse_server_address("play.example.org:19132").unwrap(),
        ("play.example.org".to_owned(), 19132)
    );
    assert_eq!(
        parse_server_address("[::1]:25566").unwrap(),
        ("::1".to_owned(), 25566)
    );
    assert_eq!(parse_server_address("[::1]").unwrap(), ("::1".to_owned(), 25565));
    assert!(parse_server_address("").is_err());
    assert!(parse_server_address("   ").is_err());
    assert!(parse_server_address("host:0").is_err());
    assert!(parse_server_address("host:notaport").is_err());
    assert!(parse_server_address(":25565").is_err());
    assert!(parse_server_address("[::1").is_err());
}
