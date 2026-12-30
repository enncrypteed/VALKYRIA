//! Headless gameplay, capture and replay using the client session and renderer.
//! Scenarios can run against the integrated server, a managed vanilla server
//! or a recorded .mctrace file.

mod interaction;
mod suite_blocks_mobs;
mod suite_combat_animals;
mod suite_guis_world;
mod suite_persistence;
mod suite_survival_a2z;
mod suite_ui_menus;
mod suite_wave4;
mod suite_wave9;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use valkyria_assets::reload_snapshot::{ResourceReloadSnapshot, build_resource_reload_snapshot};
use valkyria_entities::TrackedEntity;
use valkyria_mesher::BakedBlockCache;
use valkyria_protocol::{ClientPacket, LoginInfo, ProtocolClient, ServerPacket};
use valkyria_render::client_extras::encode_rgba_png;
use valkyria_render::headless::{FrameInvariants, HeadlessRenderer, analyze_frame_invariants};
use valkyria_render::mesher::{BiomeColormapBuffers, MesherOptions};
use valkyria_render::{
    CameraState, FrameInput, LiveKeyBindings, RenderResources, mc_yaw_pitch_to_camera,
};
use valkyria_replay::{
    ManagedVanillaServer, McTrace, audit_trace_s2c_decode, proxy_single_connection,
};
use valkyria_server::{IntegratedServer, IntegratedServerConfig, IntegratedServerHandle};
use valkyria_ui::ScaledResolution;
use valkyria_world::{ClientWorld, block_shapes::selection_bounds_for_block};
use serde::{Deserialize, Serialize};

use crate::SessionInputState;
use crate::session::GameSession;
use crate::singleplayer_sim::PersistentSingleplayerProvider;

pub const QA_W: u32 = 854;
pub const QA_H: u32 = 480;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaAssertion {
    pub name: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaScenarioReport {
    pub scenario: String,
    pub server_kind: String,
    pub adapter: String,
    pub backend: String,
    pub frames_captured: usize,
    pub total_missingno_blocks: u32,
    pub black_frames: usize,
    pub elapsed_secs: f64,
    pub passed: bool,
    pub assertions: Vec<QaAssertion>,
    pub frame_labels: Vec<String>,
}

pub enum QaServerBackend {
    Integrated(IntegratedServerHandle),
    Vanilla(ManagedVanillaServer),
}

impl QaServerBackend {
    pub fn port(&self) -> u16 {
        match self {
            Self::Integrated(h) => h.port(),
            Self::Vanilla(v) => v.port(),
        }
    }

    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Integrated(_) => "integrated-rust",
            Self::Vanilla(_) => "vanilla-1.8.9-jar",
        }
    }

    pub fn send_console_if_vanilla(&mut self, cmd: &str) {
        if let Self::Vanilla(v) = self {
            let _ = v.send_command(cmd);
        }
    }

    pub fn stop(self) {
        match self {
            Self::Integrated(h) => drop(h),
            Self::Vanilla(v) => v.stop(),
        }
    }
}

/// Secondary headless bot connected to the same server (for 2-player PvP, collision, & trading tests).
pub struct QaPeerBot {
    pub session: GameSession,
    pub world: ClientWorld,
    pub input_state: SessionInputState,
    pub keybinds: LiveKeyBindings,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
}

fn prepare_input(session: &GameSession, input: &mut FrameInput, yaw: f32, pitch: f32) -> CameraState {
    let (yaw_rad, pitch_rad) = mc_yaw_pitch_to_camera(yaw, pitch);
    (input.camera_right, input.camera_up) = camera_basis(yaw_rad, pitch_rad);
    input.yaw_rad = yaw_rad;
    input.pitch_rad = pitch_rad;
    input.display_width = QA_W;
    input.display_height = QA_H;
    input.mouse_grabbed = !session.any_screen_open();
    CameraState {
        pos: [session.physics.pos_x, session.physics.pos_y + 1.62, session.physics.pos_z],
        yaw_rad,
        pitch_rad,
    }
}

impl QaPeerBot {
    pub fn connect(
        host: &str,
        port: u16,
        username: &str,
        snapshot: &ResourceReloadSnapshot,
    ) -> Result<Self, String> {
        let mut session = GameSession::connect(
            host,
            port,
            username,
            Arc::clone(&snapshot.block_atlas),
            Arc::clone(&snapshot.item_atlas),
            Arc::clone(&snapshot.block_icon_atlas),
        )
        .map_err(|e| format!("peer bot connect ({username}): {e}"))?;
        session.apply_resource_reload_snapshot(snapshot);
        Ok(Self {
            session,
            world: ClientWorld::new(),
            input_state: SessionInputState::default(),
            keybinds: LiveKeyBindings::default(),
            yaw_deg: 0.0,
            pitch_deg: 0.0,
        })
    }

    pub fn wait_spawned(&mut self, max_ms: u64) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_millis(max_ms);
        while Instant::now() < deadline {
            self.session.pump_packets(&mut self.world);
            if self.session.spawned && !self.world.chunks.is_empty() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err(format!(
            "peer bot '{}' failed to spawn within {}ms (spawned={}, chunks={})",
            self.session.username,
            max_ms,
            self.session.spawned,
            self.world.chunks.len()
        ))
    }

    pub fn step(&mut self, mut input: FrameInput) {
        let cam = prepare_input(&self.session, &mut input, self.yaw_deg, self.pitch_deg);
        let _ = self.session.update_with_app_state(
            &mut self.world,
            &cam,
            &input,
            0.05,
            20.0,
            &mut self.input_state,
            &self.keybinds,
            false,
            false,
            false,
            6,
            true,
        );
    }
}

/// Gameplay and frame capture state for a headless client.
pub struct QaRig {
    pub jar_path: PathBuf,
    pub out_dir: PathBuf,
    pub server: Option<QaServerBackend>,
    pub snapshot: ResourceReloadSnapshot,
    pub renderer: HeadlessRenderer,
    pub session: GameSession,
    pub world: ClientWorld,
    pub input_state: SessionInputState,
    pub keybinds: LiveKeyBindings,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub frame_idx: usize,
    pub frame_labels: Vec<String>,
    pub total_missingno_blocks: u32,
    pub black_frames: usize,
    pub assertions: Vec<QaAssertion>,
    pub started_at: Instant,
    pub server_kind: String,
    pub sim_time_ms: u64,
    pub real_time_pacing: bool,
    /// Dynamic GPU texture uploads accumulated across non-capture ticks so
    /// held/framed Live Maps, custom Banners, and Player Skins are never lost!
    pub deferred_filled_map_rgba: Option<Vec<u8>>,
    pub deferred_banner_rgba: Option<Vec<u8>>,
    pub deferred_custom_skin_rgba: Option<Vec<u8>>,
    pub deferred_custom_cape_rgba: Option<Vec<u8>>,
    pub deferred_keyed_skin_uploads: Vec<(u64, Vec<u8>)>,
    pub deferred_keyed_cape_uploads: Vec<(u64, Vec<u8>)>,
    pub deferred_keyed_banner_uploads: Vec<(u64, Vec<u8>)>,
    pub deferred_keyed_map_uploads: Vec<(i32, Vec<u8>)>,
    pub deferred_keyed_ui_icon_uploads: Vec<(u64, u32, u32, Vec<u8>)>,
}

/// Snapshot of accumulated capture & assertion metrics carried cleanly across a
/// full server shutdown + restart + reconnect cycle (e.g. `persistence-reload`).
pub struct QaCarryState {
    pub frame_idx: usize,
    pub frame_labels: Vec<String>,
    pub total_missingno_blocks: u32,
    pub black_frames: usize,
    pub assertions: Vec<QaAssertion>,
    pub started_at: Instant,
    pub sim_time_ms: u64,
}

impl QaRig {
    pub fn start_integrated(
        jar_path: &Path,
        out_dir: &Path,
        superflat: bool,
        gamemode: u8,
        seed: i64,
    ) -> Result<Self, String> {
        let cfg = IntegratedServerConfig {
            world_name: "qa_studio".to_owned(),
            seed,
            gamemode,
            difficulty: 2,
            view_distance: 6,
            superflat,
            allow_cheats: true,
            paused: false,
            ..IntegratedServerConfig::default()
        };
        let handle = IntegratedServer::start(cfg)
            .map_err(|e| format!("start integrated server: {e}"))?;
        let port = handle.port();
        Self::connect_with_backend(
            jar_path,
            out_dir,
            QaServerBackend::Integrated(handle),
            port,
            "QaHero",
            false,
        )
    }

    pub fn start_integrated_with_save_dir(
        jar_path: &Path,
        out_dir: &Path,
        save_dir: PathBuf,
        superflat: bool,
        gamemode: u8,
        seed: i64,
    ) -> Result<Self, String> {
        let cfg = IntegratedServerConfig {
            world_name: "qa_studio_persist".to_owned(),
            seed,
            gamemode,
            difficulty: 2,
            view_distance: 6,
            superflat,
            allow_cheats: true,
            paused: false,
            ..IntegratedServerConfig::default()
        };
        let provider = Arc::new(PersistentSingleplayerProvider::new(
            save_dir.clone(),
            seed,
            superflat,
        ));
        let handle = IntegratedServer::start_with_save_dir(cfg, provider, save_dir)
            .map_err(|e| format!("start persistent integrated server: {e}"))?;
        let port = handle.port();
        Self::connect_with_backend(
            jar_path,
            out_dir,
            QaServerBackend::Integrated(handle),
            port,
            "QaHero",
            false,
        )
    }

    pub fn save_world_now(&self) {
        if let Some(QaServerBackend::Integrated(h)) = &self.server {
            h.save_world_now();
        }
    }

    /// Cleanly disconnect the client session AND shut down the integrated server
    /// (flushing all chunks, `level.dat`, `world_state.dat`, `playerdata`, `maps`, and `stats`),
    /// returning the accumulated capture/assertion state so a fresh `QaRig` can resume!
    pub fn shutdown_and_carry(mut self) -> QaCarryState {
        let carry = QaCarryState {
            frame_idx: self.frame_idx,
            frame_labels: std::mem::take(&mut self.frame_labels),
            total_missingno_blocks: self.total_missingno_blocks,
            black_frames: self.black_frames,
            assertions: std::mem::take(&mut self.assertions),
            started_at: self.started_at,
            sim_time_ms: self.sim_time_ms,
        };
        let srv = self.server.take();
        // Drop client TCP session first so server sees disconnect & saves player state cleanly.
        drop(self);
        thread::sleep(Duration::from_millis(120));
        if let Some(s) = srv {
            s.stop();
        }
        carry
    }

    /// Adopt carried capture & assertion counters from a prior `QaRig` phase.
    pub fn adopt_carry(&mut self, carry: QaCarryState) {
        self.frame_idx = carry.frame_idx;
        self.frame_labels = carry.frame_labels;
        self.total_missingno_blocks = carry.total_missingno_blocks;
        self.black_frames = carry.black_frames;
        self.assertions = carry.assertions;
        self.started_at = carry.started_at;
        self.sim_time_ms = carry.sim_time_ms;
    }

    pub fn start_vanilla(
        jar_path: &Path,
        project_root: &Path,
        out_dir: &Path,
    ) -> Result<Self, String> {
        let mut srv = ManagedVanillaServer::spawn(project_root, Duration::from_secs(60))?;
        let port = srv.port();
        let _ = srv.send_command("op QaHero");
        let _ = srv.send_command("gamerule doDaylightCycle false");
        let _ = srv.send_command("time set 6000");
        let _ = srv.send_command("weather clear 100000");
        let mut rig = Self::connect_with_backend(
            jar_path,
            out_dir,
            QaServerBackend::Vanilla(srv),
            port,
            "QaHero",
            true,
        )?;
        // Ensure op after join as well
        if let Some(srv) = &mut rig.server {
            srv.send_console_if_vanilla("op QaHero");
            srv.send_console_if_vanilla("gamemode 1 QaHero");
        }
        rig.wait_ticks(15);
        Ok(rig)
    }

    fn connect_with_backend(
        jar_path: &Path,
        out_dir: &Path,
        backend: QaServerBackend,
        port: u16,
        username: &str,
        real_time_pacing: bool,
    ) -> Result<Self, String> {
        fs::create_dir_all(out_dir)
            .map_err(|e| format!("create_dir_all {}: {e}", out_dir.display()))?;
        let snapshot = load_snapshot(jar_path, &[])?;
        let mut renderer = build_headless_renderer(jar_path, &snapshot, &[])?;
        renderer.set_fixed_time_ms(Some(0));

        let mut session = GameSession::connect(
            "127.0.0.1",
            port,
            username,
            Arc::clone(&snapshot.block_atlas),
            Arc::clone(&snapshot.item_atlas),
            Arc::clone(&snapshot.block_icon_atlas),
        )
        .map_err(|e| format!("connect QaHero to 127.0.0.1:{port}: {e}"))?;
        session.apply_resource_reload_snapshot(&snapshot);

        let mut world = ClientWorld::new();
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            session.pump_packets(&mut world);
            if session.spawned && world.chunks.len() >= 9 {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        if !session.spawned {
            backend.stop();
            return Err(format!("QaHero failed to spawn on 127.0.0.1:{port}"));
        }

        let server_kind = backend.kind_name().to_owned();
        let yaw_deg = session.physics.yaw;
        let pitch_deg = session.physics.pitch;
        let mut rig = Self {
            jar_path: jar_path.to_path_buf(),
            out_dir: out_dir.to_path_buf(),
            server: Some(backend),
            snapshot,
            renderer,
            session,
            world,
            input_state: SessionInputState::default(),
            keybinds: LiveKeyBindings::default(),
            yaw_deg,
            pitch_deg,
            frame_idx: 0,
            frame_labels: Vec::new(),
            total_missingno_blocks: 0,
            black_frames: 0,
            assertions: Vec::new(),
            started_at: Instant::now(),
            server_kind,
            sim_time_ms: 0,
            real_time_pacing,
            deferred_filled_map_rgba: None,
            deferred_banner_rgba: None,
            deferred_custom_skin_rgba: None,
            deferred_custom_cape_rgba: None,
            deferred_keyed_skin_uploads: Vec::new(),
            deferred_keyed_cape_uploads: Vec::new(),
            deferred_keyed_banner_uploads: Vec::new(),
            deferred_keyed_map_uploads: Vec::new(),
            deferred_keyed_ui_icon_uploads: Vec::new(),
        };
        rig.set_chat_hidden(true);
        rig.renderer
            .sync_world_chunks(&mut rig.world, MesherOptions::default());
        Ok(rig)
    }

    pub fn spawn_peer(&self, username: &str) -> Result<QaPeerBot, String> {
        let port = self
            .server
            .as_ref()
            .ok_or_else(|| "no live server backend".to_owned())?
            .port();
        let mut peer = QaPeerBot::connect("127.0.0.1", port, username, &self.snapshot)?;
        peer.wait_spawned(10_000)?;
        Ok(peer)
    }

    pub fn assert_check(&mut self, name: impl Into<String>, passed: bool, detail: impl Into<String>) {
        let name = name.into();
        let detail = detail.into();
        log::info!(
            "QA ASSERT [{}] {}: {}",
            if passed { "PASS" } else { "FAIL" },
            name,
            detail
        );
        self.assertions.push(QaAssertion {
            name,
            passed,
            detail,
        });
    }

    pub fn send_cmd(&mut self, cmd: &str) {
        let _ = self
            .session
            .client
            .send(ClientPacket::ChatMessage(cmd.to_owned()));
        self.wait_ticks(3);
    }

    pub fn send_console_or_cmd(&mut self, cmd_without_slash: &str) {
        if matches!(self.server, Some(QaServerBackend::Vanilla(_))) {
            if let Some(srv) = &mut self.server {
                srv.send_console_if_vanilla(cmd_without_slash);
            }
            self.wait_ticks(4);
        } else {
            self.send_cmd(&format!("/{cmd_without_slash}"));
        }
    }

    pub fn set_chat_hidden(&mut self, hidden: bool) {
        self.session.chat_visibility = if hidden { 2 } else { 0 };
        if hidden {
            self.session.chat.clear();
        }
    }

    pub fn server_tick_count(&self) -> Option<u64> {
        match &self.server {
            Some(QaServerBackend::Integrated(h)) => Some(h.tick_count()),
            _ => None,
        }
    }

    /// Find the live `[x, y, z]` feet position of the nearest non-dead tracked entity matching `predicate`.
    pub fn find_entity_pos<F>(&self, predicate: F) -> Option<[f64; 3]>
    where
        F: Fn(&TrackedEntity) -> bool,
    {
        let px = self.session.physics.pos_x;
        let py = self.session.physics.pos_y;
        let pz = self.session.physics.pos_z;
        self.session
            .entities
            .iter()
            .filter(|(_, e)| !e.is_dead && predicate(e))
            .min_by(|(_, a), (_, b)| {
                let da = (a.x - px).powi(2) + (a.y - py).powi(2) + (a.z - pz).powi(2);
                let db = (b.x - px).powi(2) + (b.y - py).powi(2) + (b.z - pz).powi(2);
                da.total_cmp(&db)
            })
            .map(|(_, e)| [e.x, e.y, e.z])
    }

    pub fn set_aim(&mut self, yaw_deg: f32, pitch_deg: f32) {
        self.yaw_deg = yaw_deg;
        self.pitch_deg = pitch_deg.clamp(-89.0, 89.0);
    }

    pub fn look_at(&mut self, target: [f64; 3]) {
        let eye_y = self.session.physics.pos_y + if self.session.physics.sneaking { 1.54 } else { 1.62 };
        let dx = target[0] - self.session.physics.pos_x;
        let dy = target[1] - eye_y;
        let dz = target[2] - self.session.physics.pos_z;
        let horiz = (dx * dx + dz * dz).sqrt().max(1e-6);
        self.yaw_deg = (-dx.atan2(dz)).to_degrees() as f32;
        self.pitch_deg = (-(dy.atan2(horiz))).to_degrees().clamp(-89.0, 89.0) as f32;
    }

    pub fn tp_and_look(&mut self, x: f64, y: f64, z: f64, look_target: [f64; 3]) {
        self.send_console_or_cmd(&format!("tp QaHero {:.2} {:.2} {:.2}", x, y, z));
        self.wait_ticks(6);
        self.look_at(look_target);
        self.wait_ticks(2);
    }

    pub fn set_f5(&mut self, target_mode: u8) {
        self.session.camera_fx.third_person_mode = target_mode % 3;
    }

    pub fn select_hotbar(&mut self, slot: u8) {
        let mut inp = FrameInput::default();
        inp.hotbar_key = Some(slot.min(8));
        self.step_one_tick(inp, None);
    }

    pub fn click_gui_at(&mut self, gui_x: f32, gui_y: f32, right_click: bool, shift: bool) {
        let res = self.resolution();
        let px = gui_x * res.scale_factor as f32;
        let py = gui_y * res.scale_factor as f32;
        let mut inp = FrameInput::default();
        inp.mouse_x_px = px;
        inp.mouse_y_px = py;
        inp.shift_down = shift;
        if right_click {
            inp.right_click_pressed = true;
            inp.right_mouse_down = true;
        } else {
            inp.left_click_pressed = true;
            inp.left_mouse_down = true;
        }
        self.step_one_tick(inp, None);
        let mut rel = FrameInput::default();
        rel.mouse_x_px = px;
        rel.mouse_y_px = py;
        if right_click {
            rel.right_click_released = true;
        } else {
            rel.left_click_released = true;
        }
        self.step_one_tick(rel, None);
    }

    pub fn reload_pack(&mut self, pack_paths: &[PathBuf]) -> Result<(), String> {
        let snap = load_snapshot(&self.jar_path, pack_paths)?;
        let baked = build_baked_models(&self.jar_path, pack_paths)?;
        let resources = RenderResources::from_reload_snapshot(&snap, Some(baked));
        self.renderer.reload_all_resources(resources);
        self.renderer
            .set_biome_colormaps(colormaps_from_snapshot(&snap));
        self.session.apply_resource_reload_snapshot(&snap);
        self.snapshot = snap;
        self.renderer
            .mesh_and_upload_world(&self.world, MesherOptions::default());
        Ok(())
    }

    /// Advance one 20 Hz tick and optionally capture an RGBA PNG.
    pub fn step_one_tick(
        &mut self,
        mut input: FrameInput,
        capture_label: Option<&str>,
    ) -> Option<FrameInvariants> {
        if self.real_time_pacing {
            thread::sleep(Duration::from_millis(45));
        } else {
            thread::sleep(Duration::from_millis(8));
        }
        self.sim_time_ms += 50;
        self.renderer.set_fixed_time_ms(Some(self.sim_time_ms));

        let cam = prepare_input(&self.session, &mut input, self.yaw_deg, self.pitch_deg);
        let mut extras = self.session.update_with_app_state(
            &mut self.world,
            &cam,
            &input,
            0.05,
            20.0,
            &mut self.input_state,
            &self.keybinds,
            false,
            false,
            false,
            6,
            true,
        );
        self.renderer
            .sync_world_chunks(&mut self.world, MesherOptions::default());

        // Accumulate dynamic GPU texture uploads across non-capture ticks so live maps,
        // custom banners, and 8x8 player skins are ALWAYS uploaded before the next render!
        if let Some(rgba) = extras.filled_map_rgba.take() {
            self.deferred_filled_map_rgba = Some(rgba);
        }
        if let Some(rgba) = extras.banner_rgba.take() {
            self.deferred_banner_rgba = Some(rgba);
        }
        if let Some(rgba) = extras.custom_skin_rgba.take() {
            self.deferred_custom_skin_rgba = Some(rgba);
        }
        if let Some(rgba) = extras.custom_cape_rgba.take() {
            self.deferred_custom_cape_rgba = Some(rgba);
        }
        self.deferred_keyed_skin_uploads
            .append(&mut extras.keyed_skin_uploads);
        self.deferred_keyed_cape_uploads
            .append(&mut extras.keyed_cape_uploads);
        self.deferred_keyed_banner_uploads
            .append(&mut extras.keyed_banner_uploads);
        self.deferred_keyed_map_uploads
            .append(&mut extras.keyed_map_uploads);
        self.deferred_keyed_ui_icon_uploads
            .append(&mut extras.keyed_ui_icon_uploads);

        if let Some(label) = capture_label {
            extras.filled_map_rgba = self.deferred_filled_map_rgba.take();
            extras.banner_rgba = self.deferred_banner_rgba.take();
            extras.custom_skin_rgba = self.deferred_custom_skin_rgba.take();
            extras.custom_cape_rgba = self.deferred_custom_cape_rgba.take();
            extras.keyed_skin_uploads = std::mem::take(&mut self.deferred_keyed_skin_uploads);
            extras.keyed_cape_uploads = std::mem::take(&mut self.deferred_keyed_cape_uploads);
            extras.keyed_banner_uploads = std::mem::take(&mut self.deferred_keyed_banner_uploads);
            extras.keyed_map_uploads = std::mem::take(&mut self.deferred_keyed_map_uploads);
            extras.keyed_ui_icon_uploads =
                std::mem::take(&mut self.deferred_keyed_ui_icon_uploads);
            let (cam_pos, r_yaw, r_pitch) = if let Some((rp, ry, rp2)) = extras.render_camera_override {
                (rp, ry, rp2)
            } else if let Some((cp, opt_ang)) = extras.camera_override {
                let (ry, rp2) = opt_ang.unwrap_or((self.yaw_deg, self.pitch_deg));
                (cp, ry, rp2)
            } else {
                (cam.pos, self.yaw_deg, self.pitch_deg)
            };
            let bx = cam_pos[0].floor() as i32;
            let by = (cam_pos[1].floor() as i32).clamp(0, 255);
            let bz = cam_pos[2].floor() as i32;
            let (bl, sl) = self.world.get_light(bx, by, bz);
            let entity_light_uv = [(bl as f32 + 0.5) / 16.0, (sl as f32 + 0.5) / 16.0];
            let crack_bounds: Vec<([f32; 6], u8)> = extras
                .block_cracks
                .iter()
                .map(|&(pos, stage)| {
                    let st = self.world.get_block(pos.x, pos.y, pos.z);
                    let b = selection_bounds_for_block(&self.world, pos.x, pos.y, pos.z, st)
                        .map(|a| {
                            [
                                a.min_x as f32,
                                a.min_y as f32,
                                a.min_z as f32,
                                a.max_x as f32,
                                a.max_y as f32,
                                a.max_z as f32,
                            ]
                        })
                        .unwrap_or([
                            pos.x as f32,
                            pos.y as f32,
                            pos.z as f32,
                            pos.x as f32 + 1.0,
                            pos.y as f32 + 1.0,
                            pos.z as f32 + 1.0,
                        ]);
                    (b, stage)
                })
                .collect();
            let fov = extras.fov_override_deg.unwrap_or(70.0);
            let lm = Some(self.session.current_lightmap_params());
            match self.renderer.render_rgba(
                cam_pos,
                r_yaw,
                r_pitch,
                fov,
                &extras,
                lm,
                entity_light_uv,
                &crack_bounds,
            ) {
                Ok((_stats, rgba)) => {
                    let inv = analyze_frame_invariants(&rgba, QA_W, QA_H);
                    self.total_missingno_blocks += inv.missingno_block_count;
                    if inv.black_pixel_ratio > 0.96 {
                        self.black_frames += 1;
                    }
                    let png_path = self.out_dir.join(format!("frame_{:04}.png", self.frame_idx));
                    if let Ok(png) = encode_rgba_png(QA_W, QA_H, &rgba) {
                        let _ = fs::write(&png_path, png);
                    }
                    self.frame_labels.push(format!("f{:03} {label}", self.frame_idx));
                    self.frame_idx += 1;
                    return Some(inv);
                }
                Err(e) => {
                    log::error!("Headless render failed at frame {}: {e}", self.frame_idx);
                }
            }
        }
        None
    }

    /// Advance 1 real 20-TPS tick paced 1:1 with real server time (~50ms).
    pub fn step_one_real_tick(
        &mut self,
        input: FrameInput,
        capture_label: Option<&str>,
    ) -> Option<FrameInvariants> {
        let prev = self.real_time_pacing;
        self.real_time_pacing = true;
        let res = self.step_one_tick(input, capture_label);
        self.real_time_pacing = prev;
        res
    }

    pub fn step_ticks(
        &mut self,
        n: usize,
        input: FrameInput,
        record_every: usize,
        label_prefix: &str,
    ) {
        for i in 0..n {
            let lbl = if record_every > 0 && i % record_every == 0 {
                Some(format!("{label_prefix} t{i}"))
            } else {
                None
            };
            self.step_one_tick(input.clone(), lbl.as_deref());
        }
    }

    pub fn capture_now(&mut self, label: &str) -> Option<FrameInvariants> {
        self.step_one_tick(FrameInput::default(), Some(label))
    }

    pub fn finish(mut self, scenario: &str) -> Result<QaScenarioReport, String> {
        let all_asserts_ok = self.assertions.iter().all(|a| a.passed);
        let passed = all_asserts_ok && self.total_missingno_blocks == 0 && self.black_frames == 0;
        let report = QaScenarioReport {
            scenario: scenario.to_owned(),
            server_kind: self.server_kind.clone(),
            adapter: self.renderer.adapter_name().to_owned(),
            backend: self.renderer.backend_name().to_owned(),
            frames_captured: self.frame_idx,
            total_missingno_blocks: self.total_missingno_blocks,
            black_frames: self.black_frames,
            elapsed_secs: self.started_at.elapsed().as_secs_f64(),
            passed,
            assertions: self.assertions.clone(),
            frame_labels: self.frame_labels.clone(),
        };
        let labels_path = self.out_dir.join("labels.json");
        let _ = fs::write(
            &labels_path,
            serde_json::to_string_pretty(&report.frame_labels).unwrap_or_default(),
        );
        let report_path = self.out_dir.join("report.json");
        let _ = fs::write(
            &report_path,
            serde_json::to_string_pretty(&report).unwrap_or_default(),
        );
        if let Some(srv) = self.server.take() {
            srv.stop();
        }
        println!(
            "QA_STUDIO [{}] server={} frames={} missingno={} black={} asserts={}/{} passed={} elapsed={:.2}s out={}",
            report.scenario,
            report.server_kind,
            report.frames_captured,
            report.total_missingno_blocks,
            report.black_frames,
            report.assertions.iter().filter(|a| a.passed).count(),
            report.assertions.len(),
            report.passed,
            report.elapsed_secs,
            self.out_dir.display()
        );
        Ok(report)
    }
}

pub fn camera_basis(yaw_rad: f32, pitch_rad: f32) -> ([f32; 3], [f32; 3]) {
    let fwd = glam::Vec3::new(
        yaw_rad.cos() * pitch_rad.cos(),
        pitch_rad.sin(),
        yaw_rad.sin() * pitch_rad.cos(),
    )
    .normalize();
    let right = fwd.cross(glam::Vec3::Y).normalize_or_zero();
    let up = right.cross(fwd).normalize_or_zero();
    ([right.x, right.y, right.z], [up.x, up.y, up.z])
}

pub fn find_bombies_pack(project_root: &Path) -> Option<PathBuf> {
    let rp_dir = project_root.join("resourcepacks");
    for entry in fs::read_dir(&rp_dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.to_ascii_lowercase().contains("bombies") && name.ends_with(".zip") {
            return Some(entry.path());
        }
    }
    None
}

pub fn load_snapshot(jar_path: &Path, pack_paths: &[PathBuf]) -> Result<ResourceReloadSnapshot, String> {
    let assets_dir = Path::new(".local/assets");
    let assets_opt = if assets_dir.exists() {
        Some(assets_dir)
    } else {
        None
    };
    let snap = build_resource_reload_snapshot(jar_path, pack_paths, assets_opt, "en_US", 4)
        .map_err(|e| format!("build_resource_reload_snapshot: {e}"))?;
    valkyria_ui::quad::set_ascii_glyph_advances(&snap.ascii_char_widths);
    valkyria_models::set_sign_ascii_glyph_advances(&snap.ascii_char_widths);
    if !snap.unicode_font.glyph_sizes.is_empty() {
        valkyria_ui::quad::set_unicode_glyph_sizes(&snap.unicode_font.glyph_sizes);
    }
    Ok(snap)
}

pub fn build_baked_models(jar_path: &Path, pack_paths: &[PathBuf]) -> Result<BakedBlockCache, String> {
    let base_src = valkyria_assets::resource_packs::ResourcePackSource::open(jar_path)
        .map_err(|e| format!("open jar for baked models: {e}"))?;
    let mut stack = valkyria_assets::resource_packs::ResourcePackStack::new(base_src);
    for p in pack_paths {
        if let Ok(ov) = valkyria_assets::resource_packs::ResourcePackSource::open(p) {
            stack.push_lowest_overlay(ov);
        }
    }
    let mut baked = BakedBlockCache::new();
    baked.preload_common_from_stack(&stack);
    Ok(baked)
}

pub fn colormaps_from_snapshot(snapshot: &ResourceReloadSnapshot) -> Option<Arc<BiomeColormapBuffers>> {
    let (grass, foliage) = snapshot.biome_pixels()?;
    Some(Arc::new(BiomeColormapBuffers {
        grass_rgba: grass.to_vec(),
        foliage_rgba: foliage.to_vec(),
    }))
}

pub fn build_headless_renderer(
    jar_path: &Path,
    snapshot: &ResourceReloadSnapshot,
    pack_paths: &[PathBuf],
) -> Result<HeadlessRenderer, String> {
    let baked = build_baked_models(jar_path, pack_paths)?;
    let resources = RenderResources::from_reload_snapshot(snapshot, Some(baked));
    let mut renderer = HeadlessRenderer::new(QA_W, QA_H, resources);
    renderer.set_biome_colormaps(colormaps_from_snapshot(snapshot));
    Ok(renderer)
}

/// Record a live MITM `.mctrace` capture from vanilla `server.jar` AND visually replay it!
pub fn run_vanilla_capture_and_visual_replay(
    jar_path: &Path,
    project_root: &Path,
    out_dir: &Path,
) -> Result<QaScenarioReport, String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("mkdir {}: {e}", out_dir.display()))?;
    let started = Instant::now();
    let mut srv = ManagedVanillaServer::spawn(project_root, Duration::from_secs(60))?;
    let upstream_port = srv.port();
    let _ = srv.send_command("op QaReplay");
    let _ = srv.send_command("gamerule doDaylightCycle false");
    let _ = srv.send_command("time set 6000");
    let _ = srv.send_command("weather clear 100000");

    // Start one-shot MITM proxy on ephemeral local port
    let listener = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("bind ephemeral proxy port: {e}"))?;
    let proxy_port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let upstream_sock: std::net::SocketAddr = format!("127.0.0.1:{upstream_port}")
        .parse()
        .map_err(|e| format!("parse upstream addr: {e}"))?;

    let trace_path = out_dir.join("vanilla_capture.mctrace");
    let proxy_handle = thread::spawn(move || proxy_single_connection(&listener, upstream_sock));
    thread::sleep(Duration::from_millis(80));

    let snapshot = load_snapshot(jar_path, &[])?;
    let mut session = GameSession::connect(
        "127.0.0.1",
        proxy_port,
        "QaReplay",
        Arc::clone(&snapshot.block_atlas),
        Arc::clone(&snapshot.item_atlas),
        Arc::clone(&snapshot.block_icon_atlas),
    )
    .map_err(|e| format!("connect through MITM proxy: {e}"))?;
    session.apply_resource_reload_snapshot(&snapshot);
    let mut world = ClientWorld::new();
    let mut input_state = SessionInputState::default();
    let keybinds = LiveKeyBindings::default();
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        session.pump_packets(&mut world);
        if session.spawned && world.chunks.len() >= 9 {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let _ = srv.send_command("op QaReplay");
    let _ = srv.send_command("gamemode 1 QaReplay");
    let px = session.physics.pos_x.floor() as i32;
    let py = session.physics.pos_y.floor() as i32;
    let pz = session.physics.pos_z.floor() as i32;
    // Build a small water pool with live vanilla Squids + Sheep + Cow + Villager + Pig!
    let _ = srv.send_command(&format!(
        "fill {} {} {} {} {} {} minecraft:glass 0 hollow",
        px - 3, py, pz + 3, px + 3, py + 4, pz + 9
    ));
    let _ = srv.send_command(&format!(
        "fill {} {} {} {} {} {} minecraft:water 0",
        px - 2, py + 1, pz + 4, px + 2, py + 3, pz + 8
    ));
    let _ = srv.send_command(&format!("summon Squid {} {} {}", px, py + 2, pz + 6));
    let _ = srv.send_command(&format!("summon Squid {} {} {}", px + 1, py + 2, pz + 6));
    let _ = srv.send_command(&format!("summon Sheep {} {} {}", px - 2, py + 1, pz + 2));
    let _ = srv.send_command(&format!("summon Villager {} {} {}", px + 2, py + 1, pz + 2));
    let _ = srv.send_command(&format!("summon Wolf {} {} {}", px, py + 1, pz + 2));

    for _ in 0..50 {
        thread::sleep(Duration::from_millis(50));
        let mut inp = FrameInput::default();
        let cam = prepare_input(&session, &mut inp, 0.0, 12.0);
        let _ = session.update_with_app_state(
            &mut world, &cam, &inp, 0.05, 20.0, &mut input_state, &keybinds, false, false, false, 6, true,
        );
    }
    drop(session);
    let proxy_res = proxy_handle
        .join()
        .map_err(|_| "MITM proxy thread panicked".to_owned())?
        .map_err(|e| format!("MITM proxy failed: {e}"))?;
    proxy_res
        .trace
        .save_file(&trace_path)
        .map_err(|e| format!("save .mctrace: {e}"))?;
    srv.stop();

    // Now replay the captured vanilla 1.8.9 `.mctrace` offline through REAL GameSession + HeadlessRenderer!
    let trace = McTrace::load_file(&trace_path).map_err(|e| format!("load .mctrace: {e}"))?;
    let audit = audit_trace_s2c_decode(&trace);

    let (proto_client, s2c_tx, _c2s_rx, _connected) = ProtocolClient::in_memory_pair();
    let login_info = LoginInfo {
        uuid: "00000000-0000-3000-8000-000000000001".to_owned(),
        username: trace.username.clone(),
    };
    let mut replay_sess = GameSession::connect_with_client(
        "mctrace-replay",
        25565,
        proto_client,
        login_info,
        Arc::clone(&snapshot.block_atlas),
        Arc::clone(&snapshot.item_atlas),
        Arc::clone(&snapshot.block_icon_atlas),
    )?;
    replay_sess.apply_resource_reload_snapshot(&snapshot);
    let mut replay_world = ClientWorld::new();
    let mut replay_input = SessionInputState::default();
    let mut renderer = build_headless_renderer(jar_path, &snapshot, &[])?;

    // Group S2C packets by tick and step through them visually!
    let max_tick = trace.total_ticks();
    let mut pkt_cursor = 0usize;
    let s2c_pkts: Vec<_> = trace.s2c_packets().cloned().collect();
    let mut frame_idx = 0usize;
    let mut frame_labels = Vec::new();
    let mut total_missingno = 0u32;
    let mut black_frames = 0usize;

    for tick in 0..=max_tick {
        while pkt_cursor < s2c_pkts.len() && s2c_pkts[pkt_cursor].tick <= tick {
            let p = &s2c_pkts[pkt_cursor];
            if let Ok(decoded) = ServerPacket::decode(p.packet_id, &p.payload) {
                let _ = s2c_tx.send(decoded);
            }
            pkt_cursor += 1;
        }
        renderer.set_fixed_time_ms(Some((tick as u64) * 50));
        let mut inp = FrameInput::default();
        let cam = prepare_input(&replay_sess, &mut inp, 0.0, 12.0);
        let extras = replay_sess.update_with_app_state(
            &mut replay_world, &cam, &inp, 0.05, 20.0, &mut replay_input, &keybinds, false, false, false, 6, true,
        );
        renderer.sync_world_chunks(&mut replay_world, MesherOptions::default());

        if replay_sess.spawned && tick % 3 == 0 {
            let cam_pos = [
                replay_sess.physics.pos_x,
                replay_sess.physics.pos_y + 1.62,
                replay_sess.physics.pos_z,
            ];
            let lm = Some(replay_sess.current_lightmap_params());
            if let Ok((_st, rgba)) = renderer.render_rgba(
                cam_pos,
                0.0,
                12.0,
                70.0,
                &extras,
                lm,
                [0.5 / 16.0, 15.5 / 16.0],
                &[],
            ) {
                let inv = analyze_frame_invariants(&rgba, QA_W, QA_H);
                total_missingno += inv.missingno_block_count;
                if inv.black_pixel_ratio > 0.96 {
                    black_frames += 1;
                }
                if let Ok(png) = encode_rgba_png(QA_W, QA_H, &rgba) {
                    let _ = fs::write(out_dir.join(format!("frame_{:04}.png", frame_idx)), png);
                }
                frame_labels.push(format!(
                    "f{:03} replay t{} ents={}",
                    frame_idx,
                    tick,
                    replay_sess.entities.len()
                ));
                frame_idx += 1;
            }
        }
    }

    let assertions = vec![
        QaAssertion {
            name: "vanilla_mitm_capture_packets".to_owned(),
            passed: proxy_res.s2c_count > 20,
            detail: format!("captured {} S2C, {} C2S packets", proxy_res.s2c_count, proxy_res.c2s_count),
        },
        QaAssertion {
            name: "vanilla_s2c_decode_clean".to_owned(),
            passed: audit.is_clean(),
            detail: format!(
                "decoded {}/{}, unknown={}, errors={}",
                audit.decoded_ok,
                audit.total_s2c,
                audit.unknown_packets.len(),
                audit.decode_errors.len()
            ),
        },
        QaAssertion {
            name: "vanilla_replay_rendered_entities".to_owned(),
            passed: replay_sess.spawned && !replay_sess.entities.is_empty() && frame_idx >= 8,
            detail: format!(
                "spawned={}, entities={}, frames={}",
                replay_sess.spawned,
                replay_sess.entities.len(),
                frame_idx
            ),
        },
    ];
    let passed = assertions.iter().all(|a| a.passed) && total_missingno == 0 && black_frames == 0;
    let report = QaScenarioReport {
        scenario: "vanilla-replay".to_owned(),
        server_kind: "vanilla-1.8.9-mctrace-replay".to_owned(),
        adapter: renderer.adapter_name().to_owned(),
        backend: renderer.backend_name().to_owned(),
        frames_captured: frame_idx,
        total_missingno_blocks: total_missingno,
        black_frames,
        elapsed_secs: started.elapsed().as_secs_f64(),
        passed,
        assertions,
        frame_labels,
    };
    let _ = fs::write(
        out_dir.join("labels.json"),
        serde_json::to_string_pretty(&report.frame_labels).unwrap_or_default(),
    );
    let _ = fs::write(
        out_dir.join("report.json"),
        serde_json::to_string_pretty(&report).unwrap_or_default(),
    );
    println!(
        "QA_STUDIO [vanilla-replay] frames={} missingno={} black={} passed={} out={}",
        report.frames_captured,
        report.total_missingno_blocks,
        report.black_frames,
        report.passed,
        out_dir.display()
    );
    Ok(report)
}

pub fn run_cli(suite: &str, jar_path: &Path, args: &[String]) -> Result<(), String> {
    let out_root = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".local/qa_studio"));
    let use_vanilla = args.iter().any(|a| a == "--vanilla");
    let use_bombies = args.iter().any(|a| a == "--bombies");
    let project_root = std::env::current_dir().map_err(|e| e.to_string())?;

    // The full run has a fixed order and pack selection, independent of
    // switches used for individual scenarios.
    const ALL: &[&str] = &[
        "all-blocks",
        "squid-aquarium",
        "mobs-motion",
        "combat-20clicks",
        "animal-interactions",
        "bosses-and-golems",
        "trade-and-guis",
        "world-mechanics",
        "wave4-showcase",
        "survival-a2z",
        "ui-menus",
        "wave9-mechanics",
        "persistence-reload",
        "vanilla-replay",
    ];
    let all = suite == "all";
    let selected = if all { ALL } else { std::slice::from_ref(&suite) };
    let vanilla = !all && use_vanilla;
    let mut reports = Vec::new();
    for &name in selected {
        let report = match name {
            "all-blocks" => suite_blocks_mobs::run_all_blocks_museum(
                jar_path, &project_root, &out_root.join("all_blocks"), all || use_bombies,
            ),
            "mobs-motion" => suite_blocks_mobs::run_mobs_motion_studio(
                jar_path, &project_root,
                &out_root.join(if vanilla { "mobs_motion_vanilla" } else { "mobs_motion" }),
                vanilla,
            ),
            "squid-aquarium" => suite_blocks_mobs::run_squid_aquarium(
                jar_path, &project_root,
                &out_root.join(if vanilla { "squid_vanilla" } else { "squid_aquarium" }),
                vanilla,
            ),
            "combat-20clicks" => suite_combat_animals::run_combat_20clicks(
                jar_path, &out_root.join("combat_20clicks"),
            ),
            "animal-interactions" => suite_combat_animals::run_animal_interactions(
                jar_path, &out_root.join("animal_interactions"),
            ),
            "bosses-and-golems" => suite_combat_animals::run_bosses_and_golems(
                jar_path, &out_root.join("bosses_and_golems"),
            ),
            "trade-and-guis" => suite_guis_world::run_trade_and_guis(jar_path, &out_root.join("trade_and_guis")),
            "world-mechanics" => suite_guis_world::run_world_mechanics(jar_path, &out_root.join("world_mechanics")),
            "wave4-showcase" => suite_wave4::run_wave4_showcase(jar_path, &out_root.join("wave4_showcase")),
            "survival-a2z" => suite_survival_a2z::run_survival_a2z(jar_path, &out_root.join("survival_a2z")),
            "ui-menus" => suite_ui_menus::run_ui_menus(jar_path, &out_root.join("ui_menus")),
            "wave9-mechanics" => suite_wave9::run_wave9_mechanics(jar_path, &out_root.join("wave9-mechanics")),
            "persistence-reload" => suite_persistence::run_persistence_reload(
                jar_path, &out_root.join("persistence-reload"),
            ),
            "vanilla-replay" => run_vanilla_capture_and_visual_replay(
                jar_path, &project_root, &out_root.join("vanilla_replay"),
            ),
            other => return Err(format!("unknown --qa-studio suite '{other}' (expected: {}, all)", ALL.join(", "))),
        }?;
        reports.push(report);
    }

    let failed: Vec<&str> = reports
        .iter()
        .filter(|r| !r.passed)
        .map(|r| r.scenario.as_str())
        .collect();
    if !failed.is_empty() {
        return Err(format!("QA studio failures: {:?}", failed));
    }
    Ok(())
}
