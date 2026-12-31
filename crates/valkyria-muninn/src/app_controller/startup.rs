//! Startup settings, account selection and initial controller state.

use super::{
    AppController, AppMode, CaptureShotsScript, SessionInputState, apply_video_settings_to_session,
    client_settings_from_vanilla_options, language_infos_to_ui,
};
use crate::session::GameSession;
use crate::singleplayer_sim::discover_saved_worlds;
use valkyria_assets::reload_snapshot::ResourceReloadSnapshot;
use valkyria_audio::MusicTicker;
use valkyria_audio::live_engine::LiveSoundEngine;
use valkyria_auth::AccountSession;
use valkyria_auth::live_oauth::AccountStore;
use valkyria_launcher::game_profile::parse_server_address;
use valkyria_launcher::servers_dat::ServerListFile;
use valkyria_protocol::LanServerDetector;
use valkyria_protocol::server_pinger::AsyncServerPinger;
use valkyria_render::LiveKeyBindings;
use valkyria_settings::{CloudMode, VanillaOptions};
use valkyria_ui::extra_menus::{ChatOptionsState, ChatVisibility, SkinCustomizationState};
use valkyria_ui::menus::is_minceraft_easter_egg;
use valkyria_ui::modern_font::{ModernFontAtlas, PINNED_MODERN_FONT_ATLAS_KEY};
use valkyria_ui::overlay_state::OverlayRuntime;
use valkyria_ui::settings_screens::{ControlsScreenState, VideoSettingsValues};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

/// Attempts to load an unexpired online Minecraft account from `.local/auth_cache.json`,
/// optionally selecting a specific canonical/dashless UUID (`--account <uuid>`).
/// If the cached token is expired and a refresh token is present, silently refreshes it and
/// persists the updated store back to `.local/auth_cache.json`.
pub(crate) fn load_saved_online_session(account_uuid: Option<&str>) -> Option<AccountSession> {
    let mut store = AccountStore::load_default().ok()?;
    let account = match account_uuid {
        Some(uuid) => store.account_by_uuid(uuid)?.clone(),
        None => store.active_account()?.clone(),
    };
    if !account.is_expired() {
        return account.to_account_session().ok();
    }
    if account.refresh_token.as_deref().is_some_and(|t| !t.is_empty()) {
        log::info!(
            "Cached online account '{}' is expired; attempting silent Microsoft token refresh...",
            account.username
        );
        let client = valkyria_auth::live_oauth::LiveAuthClient::for_provider(
            &account.provider,
            valkyria_auth::live_oauth::SystemHttpTransport::default(),
        );
        match client.refresh_account_at(
            &account,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        ) {
            Ok(refreshed) => {
                let session = refreshed.to_account_session().ok();
                let _ = store.upsert_account(refreshed);
                let _ = store.save_default();
                return session;
            }
            Err(e) => {
                log::warn!(
                    "Silent refresh for '{}' failed ({e}); sign in again",
                    account.username
                );
            }
        }
    } else {
        log::warn!(
            "Cached online account '{}' in .local/auth_cache.json is expired; sign in again",
            account.username
        );
    }
    None
}

impl AppController {
    pub(crate) fn new(
        start_connect: Option<(String, u16)>,
        client_jar_path: PathBuf,
        username: String,
        online_session: Option<AccountSession>,
        vanilla_options: VanillaOptions,
        snapshot: &ResourceReloadSnapshot,
        capture_dir: Option<PathBuf>,
    ) -> Self {
        let block_atlas = Arc::clone(&snapshot.block_atlas);
        let item_atlas = Arc::clone(&snapshot.item_atlas);
        let block_icon_atlas = Arc::clone(&snapshot.block_icon_atlas);
        let mut menu_audio = LiveSoundEngine::from_assets_dir_or_fallback(crate::paths().assets.as_path(), "1.8", 44_100);
        let _ = menu_audio.start_live_output();

        let server_list = ServerListFile::open(&crate::paths().servers);
        let selected_server = if server_list.entries().is_empty() {
            None
        } else {
            Some(0)
        };

        let (fallback_host, fallback_port) = if !vanilla_options.last_server.trim().is_empty() {
            parse_server_address(&vanilla_options.last_server).unwrap_or_else(|_| ("127.0.0.1".to_owned(), 25565))
        } else {
            ("127.0.0.1".to_owned(), 25565)
        };

        let initial_client_settings = client_settings_from_vanilla_options(&vanilla_options);
        let (mode, default_host, default_port, status_banner) = if let Some((host, port)) = start_connect {
            match GameSession::connect_with_settings(
                &host,
                port,
                &username,
                Some(initial_client_settings),
                Arc::clone(&block_atlas),
                Arc::clone(&item_atlas),
                Arc::clone(&block_icon_atlas),
            ) {
                Ok(mut session) => {
                    session.client_jar_path = client_jar_path.clone();
                    session.advanced_tooltips = vanilla_options.advanced_item_tooltips;
                    session.connected_server_host = host.clone();
                    (AppMode::InGame(Box::new(session)), host, port, None)
                }
                Err(e) => {
                    log::error!("Initial connect failed: {}", e);
                    (AppMode::MainMenu, host, port, Some(e))
                }
            }
        } else {
            (AppMode::MainMenu, fallback_host, fallback_port, None)
        };

        let fov_deg = vanilla_options.fov_degrees();
        let video_settings = VideoSettingsValues {
            fancy_graphics: vanilla_options.fancy_graphics,
            render_distance: vanilla_options.render_distance,
            ambient_occlusion: vanilla_options.ao.min(2),
            max_framerate: vanilla_options.max_fps.min(260) as u16,
            anaglyph: vanilla_options.anaglyph_3d,
            view_bobbing: vanilla_options.bob_view,
            gui_scale: vanilla_options.gui_scale,
            gamma: vanilla_options.gamma,
            clouds: match vanilla_options.render_clouds {
                CloudMode::Off => 0,
                CloudMode::Fast => 1,
                CloudMode::Fancy => 2,
            },
            particles: vanilla_options.particles.min(2),
            fullscreen: vanilla_options.fullscreen,
            enable_vsync: vanilla_options.enable_vsync,
            mipmap_levels: vanilla_options.mipmap_levels.min(4),
            block_alternatives: vanilla_options.allow_block_alternatives,
            use_vbo: vanilla_options.use_vbo,
            entity_shadows: vanilla_options.entity_shadows,
            anti_aliasing: vanilla_options.anti_aliasing,
        };

        let mut controls_state = ControlsScreenState::default();
        controls_state.sensitivity = vanilla_options.mouse_sensitivity;
        controls_state.invert_mouse = vanilla_options.invert_y_mouse;
        controls_state.touchscreen = vanilla_options.touchscreen;
        for binding in &mut controls_state.keybinds {
            if let Some(&saved_code) = vanilla_options.key_bindings.get(binding.id) {
                binding.key_code = saved_code;
            }
        }

        let sound_settings = super::preferences::load_sound_settings(&vanilla_options);

        let skin_state = SkinCustomizationState::from_bitmask(vanilla_options.model_parts_bitmask());
        let chat_options = ChatOptionsState {
            visibility: match vanilla_options.chat_visibility {
                1 => ChatVisibility::System,
                2 => ChatVisibility::Hidden,
                _ => ChatVisibility::Full,
            },
            colors: vanilla_options.chat_colors,
            web_links: vanilla_options.chat_links,
            opacity: vanilla_options.chat_opacity,
            prompt_links: vanilla_options.chat_links_prompt,
            scale: vanilla_options.chat_scale,
            focused_height: vanilla_options.chat_height_focused,
            unfocused_height: vanilla_options.chat_height_unfocused,
            width: vanilla_options.chat_width,
            reduced_debug_info: vanilla_options.reduced_debug_info,
        };

        // The UI lists packs in descending priority, the reverse of options.txt.
        let selected_resource_packs = vanilla_options.resource_packs.iter().rev().cloned().collect();
        let discovered_worlds = discover_saved_worlds();

        let mut app = Self {
            mode,
            client_jar_path,
            username,
            default_host,
            default_port,
            block_atlas,
            item_atlas,
            block_icon_atlas,
            pack_overlays: crate::session::PackOverlays::from(snapshot),
            available_languages: language_infos_to_ui(&snapshot.available_languages),
            active_server_list_index: None,
            active_server_pack: None,
            default_pack_icon_key: None,
            pending_ui_icon_uploads: Vec::new(),
            uploaded_ui_icon_keys: HashSet::new(),
            last_preview_grade: None,
            capture_script: capture_dir.map(|out_dir| CaptureShotsScript {
                out_dir,
                ready_frames: 0,
                stage: 0,
            }),
            server_list,
            server_pinger: AsyncServerPinger::new(),
            server_history: Default::default(),
            sampled_servers: Default::default(),
            lan_detector: LanServerDetector::start(),
            selected_server,
            wheel: Default::default(),
            multiplayer_scroll: 0,
            row_motion: Default::default(),
            mp_last_click_row: None,
            mp_last_click_time: f64::NEG_INFINITY,
            discovered_worlds,
            integrated_server: None,
            active_singleplayer_world_dir: None,
            event_mixer: valkyria_ui::settings_screens::EventMixer {
                levels: super::preferences::load_event_levels(&vanilla_options), ..Default::default()
            },
            sound_preview: None,
            vanilla_options,
            fov_deg,
            video_settings,
            controls_state,
            sound_settings,
            selected_resource_packs,
            menu_audio,
            menu_music_ticker: MusicTicker::new(),
            menu_tick_accum: 0.0,
            i18n: snapshot.i18n.clone(),
            live_keybinds: LiveKeyBindings::default(),
            pending_keybinds: None,
            pending_reload_packs: None,
            pending_reload_all_chunks: false,
            shaders: super::shaders::ShaderPacks::new(),
            window_fullscreen: false,
            difficulty_prompt: None,
            active_drag: None,
            presence: valkyria_launcher::presence::Presence::game(),
            session_input: SessionInputState::default(),
            settings_view: Default::default(),
            night_menu: crate::night_menu::NightMenu::load(),
            splash_text: "VALKYRIA".to_owned(),
            minceraft_logo: {
                let nanos = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0);
                let mut x = nanos.wrapping_add(0x9E37_79B9_7F4A_7C15);
                x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                x ^= x >> 31;
                let roll = ((x >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
                is_minceraft_easter_egg(roll)
            },
            skin_state,
            chat_options,
            elapsed_secs: 0.0,
            online_session,
            status_banner,
        };
        valkyria_ui::i18n_bridge::set_ui_translations(app.i18n.entries().clone());
        app.initialize_shaders();
        app.sync_force_unicode_font();
        let overlay_path = crate::paths().valk.join("overlay_profiles.json");
        app.session_input.overlay = OverlayRuntime::load(&overlay_path);
        crate::local_capes::load(&crate::paths().valk, &mut app.session_input.overlay.wardrobe);
        app.session_input.overlay.wardrobe.sync_local(&crate::paths().valk,0.);
        app.sync_live_keybinds_from_controls();
        app.session_input.overlay.suggest_camera_key();
        #[cfg(windows)]
        {
            use valkyria_launcher::ram::Limit;
            use valkyria_ui::overlay_ui::RamEditor;
            let mut editor = RamEditor::default();
            match Limit::load_for_game(&crate::paths().valk).and_then(|limit| {
                limit.apply_to_game()?;
                Ok(limit.input())
            }) {
                Ok(value) => {
                    if !value.is_empty() { log::info!("Game RAM limit set to {value} GB"); }
                    editor.current = value;
                }
                Err(error) => {
                    log::warn!("Game RAM limit unavailable: {error}");
                    editor.error = Some("Limit unavailable. Using Auto.".into());
                }
            }
            app.session_input.overlay.ram = Some(editor);
        }
        app.session_input.overlay.store.prefs.menu_style = valkyria_ui::overlay_state::MenuStyle::Modern;
        app.session_input.overlay.store.prefs.minecraft_text = false;
        app.session_input.overlay_enabled_for_app = true;
        app.session_input.overlay_path = overlay_path;
        // Keep the original atlas separate from FontAscii, which follows live pack reloads.
        // If a nonstandard base archive lacks ascii.png the UI falls back to FontAscii.
        if let Ok(font) = valkyria_assets::VanillaAssets::open(&app.client_jar_path)
            .and_then(|mut assets| assets.load_rgba_texture("assets/minecraft/textures/font/ascii.png"))
        {
            let key = valkyria_ui::quad::PIXEL_FONT_KEY;
            valkyria_ui::quad::install_pixel_metrics(
                valkyria_assets::extra_textures::compute_ascii_char_widths(&font)
            );
            app.pending_ui_icon_uploads.push((key, font.width, font.height, font.rgba));
            app.uploaded_ui_icon_keys.insert(key);
        }
        if let Some(font_atlas) = ModernFontAtlas::try_load_bundled() {
            let (font_width, font_height) = font_atlas.dimensions();
            app.pending_ui_icon_uploads.push((
                PINNED_MODERN_FONT_ATLAS_KEY,
                font_width,
                font_height,
                font_atlas.rgba().to_vec(),
            ));
            app.uploaded_ui_icon_keys.insert(PINNED_MODERN_FONT_ATLAS_KEY);
            app.session_input.modern_font = Some(Arc::new(font_atlas));
        }
        app.menu_audio.set_event_levels(&app.event_mixer.levels);
        let mut session = app.mode.live_session();
        if let Some(s) = session.as_deref_mut() {s.audio.set_event_levels(&app.event_mixer.levels);}
        Self::apply_sound_volumes(&app.sound_settings, &mut app.menu_audio, session);
        if let AppMode::InGame(session) = &mut app.mode {
            apply_video_settings_to_session(session, app.fov_deg, &app.video_settings, &app.vanilla_options);
        }
        app.apply_pack_resources(snapshot);
        app
    }
}
