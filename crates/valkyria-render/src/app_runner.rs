//! Windowed event loop, pipelined render thread, vanilla 1.8.9 mouse smoothing, and `run_viewer*` entry points.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::{DVec3, Vec3};
use valkyria_assets::{BlockAtlas, VanillaGuiTextures};
use valkyria_core::ChunkPos;
use valkyria_mesher::BakedBlockCache;
use valkyria_world::ClientWorld;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use crate::camera::Camera;
use crate::chunk_worker::{ChunkMeshWorker, player_chunk_pos};
use crate::glint_and_fb_capture::LightmapParams;
use crate::gpu_buffers::{pace_frame_to_max_fps, should_throttle_static_menu};
use crate::mesher::{
    BiomeColormapBuffers, ChunkMeshData, MesherOptions, TerrainVertex,
    build_crack_overlay_mesh_for_baked, mesh_chunk, mesh_chunk_with_colormaps,
};
use crate::perf_capture::LivePerfCapture;
use crate::shaderpack;
use crate::texture_upload::{
    fallback_gui_textures, fallback_render_resources, reload_resource_snapshot_from_packs,
    resolve_startup_biome_colormaps, sync_font_metrics_from_resources,
};
use crate::types::{
    FrameExtras, FrameInput, LiveController, LiveKeyBindings,
    MAX_DIRTY_CHUNKS_PER_FRAME, MAX_IN_FLIGHT_MESH_JOBS, RenderResources,
    keycode_name, mc_yaw_pitch_to_camera,
};
use crate::ui_batcher::{read_clipboard_text, write_clipboard_text};
use crate::{GpuState, vk_fast};

fn client_title(account: Option<&str>, private: bool) -> String {
    if private {
        return match account.map(str::trim).filter(|s| !s.is_empty()) {
            Some(name) => format!("•••••••• 1.8.9 / {name}"),
            None => "•••••••• 1.8.9".to_owned(),
        };
    }
    match account.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => format!("VALKYRIA Muninn 1.8.9 / {name}"),
        None => "VALKYRIA Muninn 1.8.9".to_owned(),
    }
}

#[test]
fn window_title_only_shows_version_and_account() {
    let window_title = |account: Option<&str>| client_title(account, false);
    assert_eq!(client_title(Some("Player_01"), true), "•••••••• 1.8.9 / Player_01");
    assert_eq!(window_title(Some("Player_01")), "VALKYRIA Muninn 1.8.9 / Player_01");
    assert_eq!(window_title(Some("  ")), "VALKYRIA Muninn 1.8.9");
    assert_eq!(window_title(None), "VALKYRIA Muninn 1.8.9");
}

fn held_binding(names: &[String], binding: &str) -> bool {
    !binding.is_empty() && names.iter().any(|name| {
        name.eq_ignore_ascii_case(binding)
            || (name == "ShiftRight" && binding.eq_ignore_ascii_case("ShiftLeft"))
            || (name == "ControlRight" && binding.eq_ignore_ascii_case("ControlLeft"))
    })
}

#[test]
fn cached_physical_names_match_key_polling() {
    for keys in [vec![KeyCode::KeyW, KeyCode::ShiftRight, KeyCode::ControlRight],
                 vec![KeyCode::Tab, KeyCode::ControlLeft, KeyCode::F11], vec![]] {
        let codes: HashSet<_> = keys.into_iter().collect();
        let names: Vec<_> = codes.iter().copied().map(keycode_name).collect();
        for binding in ["", "keyw", "Tab", "ShiftLeft", "ControlLeft", "ControlRight", "F11", "KeyU"] {
            assert_eq!(held_binding(&names, binding), LiveKeyBindings::is_keycode_held(&codes, binding));
        }
    }
}

pub(crate) enum WorldSource {
    Static {
        pending_uploads: Vec<(ChunkPos, ChunkMeshData)>,
    },
    Live {
        world: ClientWorld,
        controller: Box<dyn LiveController>,
        dirty_queue: Vec<ChunkPos>,
        dirty_set: HashSet<ChunkPos>,
        worker: Option<ChunkMeshWorker>,
    },
}

/// Exact vanilla 1.8.9 `net.minecraft.util.MouseFilter` (`MouseFilter.java:3-25`).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct MouseFilter189 {
    pub(crate) target_val: f32,
    pub(crate) remaining_val: f32,
    pub(crate) last_amount: f32,
}

impl MouseFilter189 {
    pub(crate) fn smooth(&mut self, input: f32, sensitivity: f32) -> f32 {
        self.target_val += input;
        let mut amount = (self.target_val - self.remaining_val) * sensitivity;
        self.last_amount += (amount - self.last_amount) * 0.5;
        if (amount > 0.0 && amount > self.last_amount) || (amount < 0.0 && amount < self.last_amount)
        {
            amount = self.last_amount;
        }
        self.remaining_val += amount;
        amount
    }

    pub(crate) fn reset(&mut self) {
        self.target_val = 0.0;
        self.remaining_val = 0.0;
        self.last_amount = 0.0;
    }
}

mod uploads;
use uploads::{ChunkBatch, PendingUploads};

pub(crate) struct RenderFrameJob {
    chunk_ops: ChunkBatch,
    pub(crate) render_cam: Camera,
    pub(crate) frame_extras: FrameExtras,
    pub(crate) atlas: Option<Arc<BlockAtlas>>,
    pub(crate) lightmap_override: Option<LightmapParams>,
    pub(crate) entity_light_uv: [f32; 2],
    pub(crate) crack_bounds: Vec<([f32; 6], u8)>,
    pub(crate) prebuilt_crack_verts: Vec<TerrainVertex>,
    pub(crate) prebuilt_crack_indices: Vec<u32>,
    pub(crate) use_prebuilt_cracks: bool,
    pub(crate) perf_context: Option<String>,
    pub(crate) perf_ctrl_ns: u64,
    pub(crate) perf_chunk_ns: u64,
}

impl RenderFrameJob {
    pub(crate) fn empty() -> Self {
        Self {
            chunk_ops: ChunkBatch::default(),
            render_cam: Camera {
                pos: DVec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
                fov_deg: 70.0,
            },
            frame_extras: FrameExtras::default(),
            atlas: None,
            lightmap_override: None,
            entity_light_uv: [0.5 / 16.0, 15.5 / 16.0],
            crack_bounds: Vec::new(),
            prebuilt_crack_verts: Vec::new(),
            prebuilt_crack_indices: Vec::new(),
            use_prebuilt_cracks: false,
            perf_context: None,
            perf_ctrl_ns: 0,
            perf_chunk_ns: 0,
        }
    }

    pub(crate) fn reset_for_frame(&mut self) {
        self.chunk_ops.clear();
        self.frame_extras.clear_for_reuse();
        self.atlas = None;
        self.lightmap_override = None;
        self.entity_light_uv = [0.5 / 16.0, 15.5 / 16.0];
        self.crack_bounds.clear();
        self.prebuilt_crack_verts.clear();
        self.prebuilt_crack_indices.clear();
        self.use_prebuilt_cracks = false;
        self.perf_context = None;
        self.perf_ctrl_ns = 0;
        self.perf_chunk_ns = 0;
    }
}

pub(crate) enum RenderMsg {
    Frame(Box<RenderFrameJob>),
    Resize(PhysicalSize<u32>, bool),
    SetFullscreenExclusive {
        enabled: bool,
        hmonitor: isize,
        ack: Option<std::sync::mpsc::Sender<bool>>,
    },
    ReloadResources(Box<RenderResources>, std::sync::mpsc::Sender<()>),
    SetShaderPack(
        Option<Box<shaderpack::CompiledShaderPack>>,
        std::sync::mpsc::Sender<Result<(), String>>,
    ),
    Shutdown(std::sync::mpsc::Sender<()>),
}

#[derive(Default)]
pub(crate) struct RenderShared {
    device_lost: std::sync::atomic::AtomicBool,
    pub(crate) loaded_chunk_count: std::sync::atomic::AtomicUsize,
    pending_uploads: std::sync::atomic::AtomicUsize,
    pub(crate) current_fps_x10: std::sync::atomic::AtomicU32,
    pub(crate) want_perf_context: std::sync::atomic::AtomicBool,
}

pub(crate) struct PipelinedRenderer {
    pub(crate) tx: Option<std::sync::mpsc::SyncSender<RenderMsg>>,
    pub(crate) recycle_rx: std::sync::mpsc::Receiver<Box<RenderFrameJob>>,
    pub(crate) join: Option<std::thread::JoinHandle<()>>,
    pub(crate) shared: Arc<RenderShared>,
}

impl PipelinedRenderer {
    pub(crate) fn spawn(mut gpu: GpuState, mut perf_capture: LivePerfCapture) -> Self {
        // Capacity 0 rendezvous channel: Main thread builds Frame N+1 strictly in parallel with
        // Render thread encoding & presenting Frame N (max(Sim, Render) frame time, 1-frame latency).
        let (tx, rx) = std::sync::mpsc::sync_channel::<RenderMsg>(0);
        // Zero-allocation `RenderFrameJob` + `FrameExtras` recycler: 2 jobs ping-pong forever
        // between Main Thread and Render Thread so steady-state frames do 0 `Vec` malloc/frees.
        let (recycle_tx, recycle_rx) = std::sync::mpsc::sync_channel::<Box<RenderFrameJob>>(2);
        let _ = recycle_tx.try_send(Box::new(RenderFrameJob::empty()));
        let _ = recycle_tx.try_send(Box::new(RenderFrameJob::empty()));
        let shared = Arc::new(RenderShared {
            device_lost: std::sync::atomic::AtomicBool::new(false),
            loaded_chunk_count: std::sync::atomic::AtomicUsize::new(gpu.loaded_chunk_count()),
            pending_uploads: std::sync::atomic::AtomicUsize::new(0),
            current_fps_x10: std::sync::atomic::AtomicU32::new(0),
            want_perf_context: std::sync::atomic::AtomicBool::new(perf_capture.enabled),
        });
        let shared_thread = Arc::clone(&shared);
        let join = std::thread::Builder::new()
            .name("valk-render".to_string())
            .spawn(move || {
                let mut uploads = PendingUploads::default();
                let mut fps_timer = Instant::now();
                let mut fps_frames = 0u32;
                let mut cached_perf_context = String::new();
                while let Ok(msg) = rx.recv() {
                    match msg {
                        RenderMsg::Resize(sz, fullscreen) => {
                            if sz.width > 0 && sz.height > 0 {
                                gpu.resize_window(sz, fullscreen);
                            }
                        }
                        RenderMsg::SetFullscreenExclusive {
                            enabled,
                            hmonitor,
                            ack,
                        } => {
                            let active = gpu.set_fullscreen_exclusive(enabled, hmonitor);
                            if let Some(ack_tx) = ack {
                                let _ = ack_tx.send(active);
                            }
                        }
                        RenderMsg::ReloadResources(res, ack) => {
                            gpu.reload_all_resources(&res);
                            let _ = ack.send(());
                        }
                        RenderMsg::SetShaderPack(pack, ack) => {
                            let res = gpu.set_shader_pack(pack.map(|b| *b));
                            let _ = ack.send(res);
                        }
                        RenderMsg::Shutdown(ack) => {
                            drop(gpu);
                            let _ = ack.send(());
                            return;
                        }
                        RenderMsg::Frame(mut job) => {
                            let recv_now = Instant::now();
                            let gap_ns = perf_capture
                                .last_render_end
                                .map(|prev| recv_now.saturating_duration_since(prev).as_nanos() as u64)
                                .unwrap_or(0);
                            if job.frame_extras.world_changed { gpu.begin_world(); }
                            uploads.apply(&mut gpu, &mut job.chunk_ops, &mut perf_capture);
                            shared_thread.pending_uploads.store(uploads.len(), std::sync::atomic::Ordering::Relaxed);
                            if let Some(context) = job.perf_context.take() {
                                cached_perf_context = context;
                            }
                            let prebuilt = if job.use_prebuilt_cracks {
                                Some((
                                    job.prebuilt_crack_verts.as_slice(),
                                    job.prebuilt_crack_indices.as_slice(),
                                ))
                            } else {
                                None
                            };
                            let atlas_ref = job.atlas.as_ref().expect("render job atlas");
                            let stats = gpu.render(
                                &job.render_cam,
                                &job.frame_extras,
                                atlas_ref,
                                job.lightmap_override,
                                job.entity_light_uv,
                                &job.crack_bounds,
                                prebuilt,
                            );
                            if gpu.lost_device() {
                                shared_thread.device_lost.store(true, std::sync::atomic::Ordering::Release);
                                return;
                            }
                            shared_thread.loaded_chunk_count.store(
                                gpu.loaded_chunk_count(),
                                std::sync::atomic::Ordering::Relaxed,
                            );
                            perf_capture.record(
                                gap_ns,
                                job.perf_ctrl_ns,
                                job.perf_chunk_ns,
                                job.frame_extras.perf_cpu,
                                gpu.last_perf,
                            );
                            let screen_open_now = job.frame_extras.screen_open;
                            job.atlas = None;
                            // Return the job immediately before logging so Main
                            // Thread can recycle its warm `Vec`s right away with zero allocation.
                            let _ = recycle_tx.try_send(job);
                            fps_frames += 1;
                            let elapsed = fps_timer.elapsed().as_secs_f32();
                            if elapsed >= 0.5 {
                                let fps = fps_frames as f32 / elapsed;
                                shared_thread.current_fps_x10.store(
                                    (fps * 10.0).clamp(0.0, u32::MAX as f32) as u32,
                                    std::sync::atomic::Ordering::Relaxed,
                                );
                                perf_capture.flush_window(
                                    elapsed,
                                    fps,
                                    &gpu,
                                    &stats,
                                    screen_open_now,
                                    &cached_perf_context,
                                );
                                if perf_capture.enabled {
                                    shared_thread.want_perf_context.store(true, std::sync::atomic::Ordering::Relaxed);
                                }
                                fps_frames = 0;
                                fps_timer = Instant::now();
                            }
                            perf_capture.last_render_end = Some(Instant::now());
                        }
                    }
                }
            })
            .expect("spawn valk-render thread");
        Self {
            tx: Some(tx),
            recycle_rx,
            join: Some(join),
            shared,
        }
    }

    pub(crate) fn shutdown(&mut self) {
        if let Some(tx) = self.tx.take() {
            let (ack_tx, ack_rx) = std::sync::mpsc::channel();
            if tx.send(RenderMsg::Shutdown(ack_tx)).is_ok() {
                let _ = ack_rx.recv();
            }
            drop(tx);
        }
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for PipelinedRenderer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub(crate) enum RenderHost {
    Sync(Box<GpuState>),
    Pipelined(PipelinedRenderer),
}

impl RenderHost {
    fn set_shader_pack(&mut self, pack: Option<shaderpack::CompiledShaderPack>) -> shaderpack::ShaderPackUpdate {
        use shaderpack::ShaderPackUpdate;
        let result = match self {
            Self::Sync(gpu) => gpu.set_shader_pack(pack),
            Self::Pipelined(renderer) => {
                match renderer.request(|ack| RenderMsg::SetShaderPack(pack.map(Box::new), ack)) {
                    Ok(result) => result,
                    Err(error) => return ShaderPackUpdate::Unavailable(error),
                }
            }
        };
        match result {
            Ok(()) => ShaderPackUpdate::Applied,
            Err(error) => ShaderPackUpdate::Rejected(error),
        }
    }

    fn upload_resources(&mut self, resources: RenderResources) -> Result<(), String> {
        match self {
            Self::Sync(gpu) => {
                gpu.reload_all_resources(&resources);
                Ok(())
            }
            Self::Pipelined(renderer) => {
                renderer.request(|ack| RenderMsg::ReloadResources(Box::new(resources), ack))
            }
        }
    }
}

impl PipelinedRenderer {
    // Only the render thread can confirm the GPU resources are ready. A closed
    // channel on either side is a failed update, even after a successful send.
    fn request<T>(&self, message: impl FnOnce(std::sync::mpsc::Sender<T>) -> RenderMsg) -> Result<T, String> {
        let tx = self.tx.as_ref().ok_or("renderer has stopped")?;
        let (ack_tx, ack_rx) = std::sync::mpsc::channel();
        tx.send(message(ack_tx)).map_err(|_| "render worker disconnected")?;
        ack_rx.recv().map_err(|_| "render worker did not confirm the update".to_owned())
    }
}

#[cfg(test)]
mod reload_tests {
    use super::*;
    use std::sync::mpsc;

    fn worker() -> (PipelinedRenderer, mpsc::Receiver<RenderMsg>) {
        let (tx, rx) = mpsc::sync_channel(1);
        let renderer = PipelinedRenderer {
            tx: Some(tx),
            recycle_rx: mpsc::channel().1,
            join: None,
            shared: Arc::default(),
        };
        (renderer, rx)
    }

    #[test]
    fn disconnected_worker_cannot_confirm_a_reload() {
        let (renderer, rx) = worker();
        drop(rx);
        assert!(renderer.request(|ack| RenderMsg::SetShaderPack(None, ack)).is_err());
    }

    #[test]
    fn accepted_command_requires_a_reply() {
        let (renderer, rx) = worker();
        let thread = std::thread::spawn(move || {
            let RenderMsg::SetShaderPack(_, reply) = rx.recv().unwrap() else { panic!() };
            reply.send(Err("compile failed".to_owned())).unwrap();
            drop(rx.recv().unwrap());
        });
        let reply = renderer.request(|ack| RenderMsg::SetShaderPack(None, ack)).unwrap();
        assert_eq!(reply.unwrap_err(), "compile failed");
        assert!(renderer.request(|ack| RenderMsg::SetShaderPack(None, ack)).is_err());
        thread.join().unwrap();
    }

    #[test]
    fn shader_rejection_and_lost_renderer_have_different_outcomes() {
        use shaderpack::ShaderPackUpdate;
        let (renderer, rx) = worker();
        let mut host = RenderHost::Pipelined(renderer);
        let thread = std::thread::spawn(move || {
            let RenderMsg::SetShaderPack(_, reply) = rx.recv().unwrap() else { panic!() };
            reply.send(Err("GPU validation".to_owned())).unwrap();
            let RenderMsg::SetShaderPack(_, reply) = rx.recv().unwrap() else { panic!() };
            reply.send(Ok(())).unwrap();
        });
        assert_eq!(host.set_shader_pack(None), ShaderPackUpdate::Rejected("GPU validation".to_owned()));
        assert_eq!(host.set_shader_pack(None), ShaderPackUpdate::Applied);
        thread.join().unwrap();
        assert!(matches!(host.set_shader_pack(None), ShaderPackUpdate::Unavailable(_)));
    }
}

/// One OS transition can report the old, intermediate and final client sizes.
/// Commit only the last size before the next frame, keeping a restore pending
/// even if a subsequent nonzero event repeats the previous dimensions.
#[derive(Default)]
struct PendingResize {
    latest: Option<PhysicalSize<u32>>,
    restore: bool,
}

impl PendingResize {
    fn queue(&mut self, size: PhysicalSize<u32>) {
        self.latest = Some(size);
        self.restore |= self.minimized();
    }

    fn minimized(&self) -> bool {
        self.latest.is_some_and(|s| s.width == 0 || s.height == 0)
    }

    fn take(&mut self, current: (u32, u32)) -> Option<PhysicalSize<u32>> {
        let size = self.latest?;
        if self.minimized() {
            return None;
        }
        self.latest = None;
        (std::mem::take(&mut self.restore) || current != (size.width, size.height)).then_some(size)
    }
}

#[test]
fn resize_coalesces_fullscreen_and_windowed_bursts() {
    let mut resize = PendingResize::default();
    let window = PhysicalSize::new(1280, 720);
    let monitor = PhysicalSize::new(2560, 1440);
    for size in [window, PhysicalSize::new(1296, 759), monitor, monitor] {
        resize.queue(size);
    }
    assert_eq!(resize.take((1280, 720)), Some(monitor));
    assert_eq!(resize.take((2560, 1440)), None);
    resize.queue(window);
    resize.queue(monitor);
    assert_eq!(resize.take((2560, 1440)), None);
    resize.queue(window);
    assert_eq!(resize.take((2560, 1440)), Some(window));
}

#[test]
fn minimize_waits_for_nonzero_extent_and_restores_once_even_at_same_size() {
    let mut resize = PendingResize::default();
    let window = PhysicalSize::new(1280, 720);
    resize.queue(PhysicalSize::new(2560, 1440));
    for size in [PhysicalSize::new(0, 720), PhysicalSize::new(0, 0), PhysicalSize::new(1280, 0)] {
        resize.queue(size);
        assert!(resize.minimized());
        assert_eq!(resize.take((1280, 720)), None);
    }
    resize.queue(window);
    resize.queue(window);
    assert!(!resize.minimized());
    assert_eq!(resize.take((1280, 720)), Some(window));
    resize.queue(window);
    assert_eq!(resize.take((1280, 720)), None);
}

pub(crate) struct App {
    edit_mesher: crate::mesher::EditMesher,
    sync_uploads: PendingUploads,
    exclusive_fullscreen: bool,
    exclusive_available: bool,
    pub(crate) init_resources: Option<RenderResources>,
    pub(crate) block_atlas: Option<Arc<BlockAtlas>>,
    pub(crate) baked_models: Option<Arc<BakedBlockCache>>,
    pub(crate) biome_colormaps: Option<Arc<BiomeColormapBuffers>>,
    pub(crate) source: WorldSource,
    /// Declared BEFORE `window` so `RenderHost::Pipelined` always joins and destroys the swapchain
    /// before the Win32 `HWND` owned by `window` is dropped.
    pub(crate) renderer: Option<RenderHost>,
    pub(crate) window: Option<Arc<Window>>,
    private_mode: bool,
    pub(crate) display_size: (u32, u32),
    pub(crate) camera: Camera,
    pub(crate) keys: HashSet<KeyCode>,
    held_names: Option<Vec<String>>,
    side_buttons: [bool;2],
    pub(crate) mouse_grabbed: bool,
    yaw_residual: f64,
    pub(crate) screen_open: bool,
    pub(crate) mouse_x_px: f32,
    pub(crate) mouse_y_px: f32,
    pub(crate) left_mouse_down: bool,
    pub(crate) right_mouse_down: bool,
    pub(crate) middle_mouse_down: bool,
    pub(crate) pending_left_click: u8,
    pub(crate) pending_right_click: u8,
    pub(crate) pending_left_release: bool,
    pub(crate) pending_right_release: bool,
    pub(crate) pending_middle_release: bool,
    pub(crate) pending_toggle_fly: bool,
    pub(crate) pending_scroll_delta: i32,
    pub(crate) pending_hotbar_key: Option<u8>,
    pub(crate) pending_toggle_inventory: bool,
    pub(crate) pending_open_chat: bool,
    pub(crate) pending_open_command: bool,
    pub(crate) pending_escape: bool,
    pub(crate) pending_enter: bool,
    pub(crate) pending_backspace: bool,
    pub(crate) pending_up: bool,
    pub(crate) pending_down: bool,
    pub(crate) pending_arrow_left: bool,
    pub(crate) pending_arrow_right: bool,
    pub(crate) pending_home: bool,
    pub(crate) pending_end: bool,
    pub(crate) pending_delete: bool,
    pub(crate) pending_last_pressed_key_name: Option<String>,
    pub(crate) pending_cycle_camera: bool,
    pub(crate) pending_drop_item: bool,
    pub(crate) pending_drop_stack: bool,
    pub(crate) pending_f3: bool,
    pub(crate) pending_middle_click: bool,
    pub(crate) pending_tab: bool,
    pub(crate) pending_f1: bool,
    pub(crate) pending_f2: bool,
    pub(crate) pending_f3_b: bool,
    pub(crate) pending_f3_a: bool,
    pub(crate) pending_f3_d: bool,
    pub(crate) pending_f3_h: bool,
    pub(crate) pending_f11: bool,
    pub(crate) pending_copy: bool,
    pub(crate) pending_cut: bool,
    pub(crate) pending_select_all: bool,
    pub(crate) pending_paste_text: Option<String>,
    pub(crate) pending_focus_lost: bool,
    pending_resize: PendingResize,
    pub(crate) live_keybinds: LiveKeyBindings,
    pub(crate) mouse_sensitivity: f32,
    pub(crate) smooth_camera: bool,
    pub(crate) invert_y_mouse: bool,
    pub(crate) smooth_cam_yaw: f32,
    pub(crate) smooth_cam_pitch: f32,
    pub(crate) smooth_cam_filter_x: f32,
    pub(crate) smooth_cam_filter_y: f32,
    pub(crate) smooth_cam_partial_ticks: f32,
    pub(crate) smooth_cam_tick_accum: f32,
    pub(crate) mouse_filter_x: MouseFilter189,
    pub(crate) mouse_filter_y: MouseFilter189,
    pub(crate) pending_typed_chars: Vec<char>,
    pub(crate) last_frame: Instant,
    last_wait_tick: Option<Instant>,
    last_submission: Option<Instant>,
    pub(crate) fps_timer: Instant,
    pub(crate) fps_frames: u32,
    pub(crate) current_fps: f32,
    pub(crate) perf_capture: LivePerfCapture,
    /// Recycled `RenderFrameJob` (carries warm `FrameExtras` `Vec` capacities across frames).
    pub(crate) recycled_job: Option<Box<RenderFrameJob>>,
    /// Tracks whether an OptiFine/Iris shaderpack is currently active (disables greedy meshing
    /// while shaders are ON so shaderpacks receive full 2D atlas UVs & per-block waving).
    pub(crate) shader_pack_active: bool,
}

pub(crate) fn dispatch_fullscreen_exclusive(
    renderer: &mut Option<RenderHost>,
    window: Option<&Window>,
    enabled: bool,
    wait_ack: bool,
) {
    let hmonitor = if enabled {
        window.map(vk_fast::window_hmonitor).unwrap_or(0)
    } else {
        0
    };
    match renderer {
        Some(RenderHost::Sync(gpu)) => {
            let _ = gpu.set_fullscreen_exclusive(enabled, hmonitor);
        }
        Some(RenderHost::Pipelined(p)) => {
            if let Some(ref tx) = p.tx {
                if wait_ack {
                    let (ack_tx, ack_rx) = std::sync::mpsc::channel();
                    if tx
                        .send(RenderMsg::SetFullscreenExclusive {
                            enabled,
                            hmonitor,
                            ack: Some(ack_tx),
                        })
                        .is_ok()
                    {
                        let _ = ack_rx.recv();
                    }
                } else {
                    let _ = tx.send(RenderMsg::SetFullscreenExclusive {
                        enabled,
                        hmonitor,
                        ack: None,
                    });
                }
            }
        }
        None => {}
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MouseRelease {
    Menu,
    FocusLost,
}

fn crosshair(size: PhysicalSize<u32>) -> Option<PhysicalPosition<u32>> {
    (size.width > 0 && size.height > 0)
        .then(|| PhysicalPosition::new(size.width / 2, size.height / 2))
}

fn release_target(
    reason: MouseRelease,
    grabbed: bool,
    focused: bool,
    size: PhysicalSize<u32>,
) -> Option<PhysicalPosition<u32>> {
    if reason == MouseRelease::Menu && grabbed && focused {
        crosshair(size)
    } else {
        None
    }
}

impl App {
    pub(crate) fn shutdown_renderer(&mut self) {
        if self.mouse_grabbed {
            self.release_mouse(MouseRelease::FocusLost);
        }
        if let Some(RenderHost::Pipelined(ref mut p)) = self.renderer {
            p.shutdown();
        }
        self.renderer = None;
    }

    pub(crate) fn set_fullscreen_exclusive(&mut self, enabled: bool, wait_ack: bool) {
        dispatch_fullscreen_exclusive(
            &mut self.renderer,
            self.window.as_deref(),
            enabled,
            wait_ack,
        );
    }

    pub(crate) fn take_frame_input(&mut self) -> FrameInput {
        let (display_width, display_height) = self.display_size;
        let shift_down = self.keys.contains(&KeyCode::ShiftLeft)
            || self.keys.contains(&KeyCode::ShiftRight);
        let ctrl_down = self.keys.contains(&KeyCode::ControlLeft)
            || self.keys.contains(&KeyCode::ControlRight);
        let allow_move = !self.screen_open;
        let cam_right = self.camera.right();
        let cam_up = self.camera.up();
        // Format physical names once per key transition. FrameInput borrows
        // their storage by ownership transfer for the controller update.
        let held_key_names = self.held_names.take().unwrap_or_else(|| {
            let mut names:Vec<_>=self.keys.iter().copied().map(keycode_name).collect();
            for (on,label) in self.side_buttons.into_iter().zip(["Mouse4","Mouse5"]) {
                if on { names.push(label.to_owned()); }
            }
            names
        });
        let held = |binding: &str| allow_move && held_binding(&held_key_names, binding);
        let bindings = &self.live_keybinds;
        let (forward, back, left, right, jump, sneak, sprint, tab_down) = (
            held(&bindings.forward), held(&bindings.back), held(&bindings.left), held(&bindings.right),
            held(&bindings.jump), held(&bindings.sneak), held(&bindings.sprint), held(&bindings.player_list),
        );

        let input = FrameInput {
            simulation_delta_secs: self.last_wait_tick.take().map(|tick| {
                self.last_frame.saturating_duration_since(tick).as_secs_f32().min(0.1)
            }),
            forward,
            back,
            left,
            right,
            jump,
            sneak,
            sprint,
            left_click_pressed: self.pending_left_click > 0,
            right_click_pressed: self.pending_right_click > 0,
            left_click_count: self.pending_left_click,
            right_click_count: self.pending_right_click,
            left_click_released: self.pending_left_release,
            right_click_released: self.pending_right_release,
            left_mouse_down: self.left_mouse_down,
            right_mouse_down: self.right_mouse_down,
            middle_mouse_down: self.middle_mouse_down,
            middle_click_released: self.pending_middle_release,
            toggle_fly_pressed: self.pending_toggle_fly,
            scroll_delta: self.pending_scroll_delta,
            hotbar_key: self.pending_hotbar_key,
            mouse_grabbed: self.mouse_grabbed,
            yaw_rad: self.camera.yaw,
            pitch_rad: self.camera.pitch,
            mouse_x_px: self.mouse_x_px,
            mouse_y_px: self.mouse_y_px,
            display_width,
            display_height,
            toggle_inventory_pressed: self.pending_toggle_inventory,
            open_chat_pressed: self.pending_open_chat,
            open_command_pressed: self.pending_open_command,
            escape_pressed: self.pending_escape,
            enter_pressed: self.pending_enter,
            backspace_pressed: self.pending_backspace,
            up_pressed: self.pending_up,
            down_pressed: self.pending_down,
            arrow_left_pressed: self.pending_arrow_left,
            arrow_right_pressed: self.pending_arrow_right,
            home_pressed: self.pending_home,
            end_pressed: self.pending_end,
            delete_pressed: self.pending_delete,
            last_pressed_key_name: self.pending_last_pressed_key_name.take(),
            held_key_names,
            typed_chars: std::mem::take(&mut self.pending_typed_chars),
            shift_down,
            camera_right: cam_right.to_array(),
            camera_up: cam_up.to_array(),
            tab_down,
            cycle_camera_pressed: self.pending_cycle_camera,
            drop_item_pressed: self.pending_drop_item,
            drop_stack_pressed: self.pending_drop_stack,
            f3_pressed: self.pending_f3,
            middle_click_pressed: self.pending_middle_click,
            tab_pressed: self.pending_tab,
            f1_pressed: self.pending_f1,
            f2_pressed: self.pending_f2,
            f3_b_pressed: self.pending_f3_b,
            f3_a_pressed: self.pending_f3_a,
            f3_d_pressed: self.pending_f3_d,
            f3_h_pressed: self.pending_f3_h,
            f11_pressed: self.pending_f11,
            ctrl_down,
            copy_pressed: self.pending_copy,
            cut_pressed: self.pending_cut,
            select_all_pressed: self.pending_select_all,
            paste_text: self.pending_paste_text.take(),
            focus_lost: std::mem::take(&mut self.pending_focus_lost),
        };
        self.pending_left_click = 0;
        self.pending_right_click = 0;
        self.pending_left_release = false;
        self.pending_right_release = false;
        self.pending_middle_release = false;
        self.pending_toggle_fly = false;
        self.pending_scroll_delta = 0;
        self.pending_hotbar_key = None;
        self.pending_toggle_inventory = false;
        self.pending_open_chat = false;
        self.pending_open_command = false;
        self.pending_escape = false;
        self.pending_enter = false;
        self.pending_backspace = false;
        self.pending_up = false;
        self.pending_down = false;
        self.pending_arrow_left = false;
        self.pending_arrow_right = false;
        self.pending_home = false;
        self.pending_end = false;
        self.pending_delete = false;
        self.pending_cycle_camera = false;
        self.pending_drop_item = false;
        self.pending_drop_stack = false;
        self.pending_f3 = false;
        self.pending_middle_click = false;
        self.pending_tab = false;
        self.pending_f1 = false;
        self.pending_f2 = false;
        self.pending_f3_b = false;
        self.pending_f3_a = false;
        self.pending_f3_d = false;
        self.pending_f3_h = false;
        self.pending_f11 = false;
        self.pending_copy = false;
        self.pending_cut = false;
        self.pending_select_all = false;
        input
    }

    pub(crate) fn apply_free_fly(&mut self, delta_secs: f32) {
        let (fwd_down, back_down, left_down, right_down, jump_down, sneak_down, sprint_down) =
            self.live_keybinds.poll_movement_keys(&self.keys, true);
        let speed = if sprint_down { 40.0f64 } else { 14.0f64 };
        let fwd = self.camera.forward();
        let flat_fwd = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
        let right = self.camera.right();
        let step = speed * delta_secs as f64;

        if fwd_down {
            self.camera.pos += DVec3::new(flat_fwd.x as f64, 0.0, flat_fwd.z as f64) * step;
        }
        if back_down {
            self.camera.pos -= DVec3::new(flat_fwd.x as f64, 0.0, flat_fwd.z as f64) * step;
        }
        if right_down {
            self.camera.pos += DVec3::new(right.x as f64, right.y as f64, right.z as f64) * step;
        }
        if left_down {
            self.camera.pos -= DVec3::new(right.x as f64, right.y as f64, right.z as f64) * step;
        }
        if jump_down {
            self.camera.pos.y += step;
        }
        if sneak_down {
            self.camera.pos.y -= step;
        }
    }

    fn grab_mouse(&mut self) {
        let Some(win) = self.window.as_ref().filter(|w| w.has_focus()) else { return };
        let Some(center) = crosshair(win.inner_size()) else { return };

        // Windows locks the cursor to its current pixel, even after a menu click.
        #[cfg(windows)]
        let _ = win.set_cursor_position(center);
        if let Err(error) = win.set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| win.set_cursor_grab(CursorGrabMode::Confined))
        {
            log::warn!("Could not capture the mouse: {error}");
            win.set_cursor_visible(true);
            return;
        }
        win.set_cursor_visible(false);
        self.mouse_grabbed = true;
        self.mouse_x_px = center.x as f32;
        self.mouse_y_px = center.y as f32;
    }

    fn release_mouse(&mut self, reason: MouseRelease) {
        if let Some(win) = &self.window {
            let target = release_target(reason, self.mouse_grabbed, win.has_focus(), win.inner_size());
            // Wayland only accepts a position hint before unlocking. X11 can
            // also warp while confined. Windows must remove the pixel clip first.
            #[cfg(target_os = "linux")]
            if let Some(center) = target {
                let _ = win.set_cursor_position(center);
            }
            let _ = win.set_cursor_grab(CursorGrabMode::None);
            if let Some(center) = target {
                #[cfg(not(target_os = "linux"))]
                let _ = win.set_cursor_position(center);
                self.mouse_x_px = center.x as f32;
                self.mouse_y_px = center.y as f32;
            }
            win.set_cursor_visible(true);
        }
        self.mouse_grabbed = false;
        self.yaw_residual = 0.;
        self.smooth_cam_yaw = 0.;
        self.smooth_cam_pitch = 0.;
        self.smooth_cam_filter_x = 0.;
        self.smooth_cam_filter_y = 0.;
        self.mouse_filter_x = Default::default();
        self.mouse_filter_y = Default::default();
        self.left_mouse_down = false;
        self.right_mouse_down = false;
        self.middle_mouse_down = false;
    }
}

#[test]
fn cursor_release_centers_only_on_leaving_focused_gameplay() {
    let size = PhysicalSize::new(1920, 1080);
    assert_eq!(
        release_target(MouseRelease::Menu, true, true, size),
        Some(PhysicalPosition::new(960, 540))
    );
    assert_eq!(release_target(MouseRelease::Menu, false, true, size), None);
    assert_eq!(release_target(MouseRelease::Menu, true, false, size), None);
    assert_eq!(release_target(MouseRelease::FocusLost, true, true, size), None);
}

#[test]
fn cursor_center_uses_current_physical_size() {
    assert_eq!(crosshair(PhysicalSize::new(855, 481)), Some(PhysicalPosition::new(427, 240)));
    assert_eq!(crosshair(PhysicalSize::new(2560, 1440)), Some(PhysicalPosition::new(1280, 720)));
    assert_eq!(crosshair(PhysicalSize::new(0, 720)), None);
    assert_eq!(crosshair(PhysicalSize::new(1280, 0)), None);
}

pub(crate) fn keycode_to_hotbar_slot(code: KeyCode) -> Option<u8> {
    match code {
        KeyCode::Digit1 => Some(0),
        KeyCode::Digit2 => Some(1),
        KeyCode::Digit3 => Some(2),
        KeyCode::Digit4 => Some(3),
        KeyCode::Digit5 => Some(4),
        KeyCode::Digit6 => Some(5),
        KeyCode::Digit7 => Some(6),
        KeyCode::Digit8 => Some(7),
        KeyCode::Digit9 => Some(8),
        _ => None,
    }
}

fn client_icon(private: bool) -> Option<winit::window::Icon> {
    if private {
        let mut pixels = vec![0; 32 * 32 * 4];
        for y in 0..32i32 {
            for x in 0..32i32 {
                if [7,16,25].iter().any(|cx| (x-cx).pow(2)+(y-16).pow(2) <= 10) {
                    let i = (y*32+x) as usize * 4;
                    pixels[i..i+4].copy_from_slice(&[171,161,242,255]);
                }
            }
        }
        return winit::window::Icon::from_rgba(pixels,32,32).ok();
    }
    let icon = valkyria_assets::window_icon();
    winit::window::Icon::from_rgba(icon.rgba, icon.width, icon.height).ok()
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.renderer.is_none() {
            self.private_mode = matches!(&self.source, WorldSource::Live { controller, .. } if controller.private_mode());
            let icon = client_icon(self.private_mode);
            let account = match &self.source {
                WorldSource::Live { controller, .. } => controller.account_name(),
                WorldSource::Static { .. } => None,
            };
            let attrs = Window::default_attributes()
                .with_window_icon(icon)
                .with_title(client_title(account, self.private_mode))
                .with_inner_size(PhysicalSize::new(1280, 720));
            let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
            let init_sz = window.inner_size();
            self.display_size = (init_sz.width.max(1), init_sz.height.max(1));
            let resources = self
                .init_resources
                .take()
                .expect("render resources already initialized");
            let mut gpu = GpuState::new(Arc::clone(&window), &resources);
            let backend = crate::hardware::renderer_label(&gpu.backend_name);
            let _ = crate::hardware::WINDOW_GPU.set((gpu.adapter_name.clone(), backend));
            sync_font_metrics_from_resources(&resources);
            let colormaps_arc = resolve_startup_biome_colormaps(&resources).map(Arc::new);
            let atlas_arc = resources.block_atlas;
            let baked_arc = resources.baked_models.map(Arc::new);

            match &mut self.source {
                WorldSource::Static { pending_uploads } => {
                    for (pos, mesh) in pending_uploads.drain(..) {
                        gpu.upload_chunk(pos, &mesh);
                    }
                }
                WorldSource::Live { worker, .. } => {
                    *worker = Some(ChunkMeshWorker::spawn_with_colormaps(
                        atlas_arc.clone(),
                        baked_arc.clone(),
                        MesherOptions {
                            greedy_enabled: !self.shader_pack_active,
                            ..MesherOptions::default()
                        },
                        colormaps_arc.clone(),
                    ));
                }
            }

            let use_pipeline = std::env::var("VALKYRIA_PIPELINE")
                .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
                .unwrap_or(true);
            self.block_atlas = Some(atlas_arc);
            self.baked_models = baked_arc;
            self.biome_colormaps = colormaps_arc;
            self.exclusive_available = gpu.vk_fast.as_ref().is_some_and(|vk| vk.exclusive_available);
            self.window = Some(window);
            if use_pipeline {
                let perf = std::mem::replace(&mut self.perf_capture, LivePerfCapture::disabled());
                self.renderer = Some(RenderHost::Pipelined(PipelinedRenderer::spawn(gpu, perf)));
            } else {
                self.renderer = Some(RenderHost::Sync(Box::new(gpu)));
            }
            self.last_frame = Instant::now();
            self.fps_timer = Instant::now();
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if self.mouse_grabbed
            && !self.screen_open
            && let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
            && dx.is_finite() && dy.is_finite()
        {
            // Exact Minecraft 1.8.9 EntityRenderer.updateCameraAndRender sensitivity formula
            let f = self.mouse_sensitivity.clamp(0.0, 1.0) * 0.6 + 0.2;
            let f1 = f * f * f * 8.0;
            let raw_yaw = (dx as f32) * f1;
            let raw_pitch = (dy as f32) * f1;
            if self.smooth_camera {
                // `EntityRenderer.java:857-864`: accumulate scaled deltas; `RedrawRequested`
                // steps `MouseFilter189` at 20 TPS and applies `filter * delta_partial_ticks` smoothly.
                self.smooth_cam_yaw += raw_yaw;
                self.smooth_cam_pitch += raw_pitch;
            } else {
                self.smooth_cam_yaw = 0.0;
                self.smooth_cam_pitch = 0.0;
                // Preserve sub-f32 mouse counts at high polling rates and after many turns.
                let precise = f64::from(self.camera.yaw) + self.yaw_residual
                    + (dx * f64::from(f1) * 0.15).to_radians();
                self.camera.yaw = precise as f32;
                self.yaw_residual = precise - f64::from(self.camera.yaw);
                let pitch_rad = (raw_pitch * 0.15).to_radians();
                let pitch_delta = if self.invert_y_mouse {
                    pitch_rad
                } else {
                    -pitch_rad
                };
                self.camera.pitch = (self.camera.pitch + pitch_delta)
                    .clamp(-std::f32::consts::FRAC_PI_2 + 0.001, std::f32::consts::FRAC_PI_2 - 0.001);
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.shutdown_renderer();
                event_loop.exit();
            }
            WindowEvent::Resized(sz) => self.pending_resize.queue(sz),
            WindowEvent::Focused(false) => {
                self.keys.clear();
                self.side_buttons=[false;2];
                self.pending_last_pressed_key_name=None;
                self.held_names = None;
                self.left_mouse_down = false;
                self.right_mouse_down = false;
                self.middle_mouse_down = false;
                self.pending_left_click = 0;
                self.pending_right_click = 0;
                self.pending_middle_click = false;
                self.pending_focus_lost = true;
                self.release_mouse(MouseRelease::FocusLost);
                if self.exclusive_fullscreen && self.window.as_ref().is_some_and(|w| w.fullscreen().is_some()) {
                    self.set_fullscreen_exclusive(false, true);
                }
            }
            WindowEvent::Focused(true) => {
                if self.exclusive_fullscreen && self.window.as_ref().is_some_and(|w| w.fullscreen().is_some()) {
                    self.set_fullscreen_exclusive(true, false);
                }
            }
            WindowEvent::CursorMoved { position, .. } if !self.mouse_grabbed => {
                self.mouse_x_px = position.x as f32;
                self.mouse_y_px = position.y as f32;
            }
            WindowEvent::MouseInput { state, button, .. } => match (button, state) {
                (MouseButton::Back | MouseButton::Forward, state) => {
                    let i=usize::from(button==MouseButton::Forward);
                    let pressed=state==ElementState::Pressed;
                    if pressed && !self.side_buttons[i] {
                        self.pending_last_pressed_key_name=Some(["Mouse4","Mouse5"][i].to_owned());
                    }
                    self.side_buttons[i]=pressed;
                    self.held_names=None;
                }
                (MouseButton::Left, ElementState::Pressed) => {
                    if self.screen_open {
                        self.pending_left_click = self.pending_left_click.saturating_add(1);
                        self.left_mouse_down = true;
                    } else if !self.mouse_grabbed {
                        self.grab_mouse();
                    } else {
                        self.pending_left_click = self.pending_left_click.saturating_add(1);
                        self.left_mouse_down = true;
                    }
                }
                (MouseButton::Left, ElementState::Released) => {
                    self.left_mouse_down = false;
                    self.pending_left_release = true;
                }
                (MouseButton::Right, ElementState::Pressed) => {
                    if self.screen_open || self.mouse_grabbed {
                        self.pending_right_click = self.pending_right_click.saturating_add(1);
                        self.right_mouse_down = true;
                    }
                }
                (MouseButton::Right, ElementState::Released) => {
                    self.right_mouse_down = false;
                    self.pending_right_release = true;
                }
                (MouseButton::Middle, ElementState::Pressed) => {
                    if self.screen_open || self.mouse_grabbed {
                        self.pending_middle_click = true;
                        self.middle_mouse_down = true;
                    }
                }
                (MouseButton::Middle, ElementState::Released) => {
                    self.middle_mouse_down = false;
                    self.pending_middle_release = true;
                }
                _ => {}
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => {
                        if y > 0.0 {
                            (y.round() as i32).max(1)
                        } else if y < 0.0 {
                            (y.round() as i32).min(-1)
                        } else {
                            0
                        }
                    }
                    MouseScrollDelta::PixelDelta(p) => {
                        if p.y > 0.0 {
                            1
                        } else if p.y < 0.0 {
                            -1
                        } else {
                            0
                        }
                    }
                };
                self.pending_scroll_delta = self.pending_scroll_delta.saturating_add(steps);
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key,
                        state,
                        repeat,
                        text,
                        ..
                    },
                ..
            } => match state {
                ElementState::Pressed => {
                    let ctrl_down = self.keys.contains(&KeyCode::ControlLeft)
                        || self.keys.contains(&KeyCode::ControlRight);
                    if let PhysicalKey::Code(code) = physical_key {
                        if !repeat {
                            self.pending_last_pressed_key_name = Some(keycode_name(code));
                        }
                        if code == KeyCode::Escape {
                            if matches!(self.source, WorldSource::Live { .. }) {
                                if !repeat {
                                    self.pending_escape = true;
                                }
                            } else if self.mouse_grabbed {
                                self.release_mouse(MouseRelease::Menu);
                            } else {
                                self.shutdown_renderer();
                                event_loop.exit();
                            }
                        } else {
                            if !repeat {
                                let f3_down = self.keys.contains(&KeyCode::F3);
                                // Clipboard chords (`Ctrl+C`, `Ctrl+V`, `Ctrl+A`)
                                if self.screen_open && ctrl_down && !f3_down {
                                    match code {
                                        KeyCode::KeyC => self.pending_copy = true,
                                        KeyCode::KeyX => self.pending_cut = true,
                                        KeyCode::KeyA => self.pending_select_all = true,
                                        KeyCode::KeyV => {
                                            self.pending_paste_text = read_clipboard_text();
                                        }
                                        _ => {}
                                    }
                                }

                                // Live remappable action keybinds (match vanilla defaults identically)
                                if LiveKeyBindings::matches_keycode(
                                    code,
                                    &self.live_keybinds.inventory,
                                ) {
                                    self.pending_toggle_inventory = true;
                                }
                                if LiveKeyBindings::matches_keycode(code, &self.live_keybinds.chat)
                                {
                                    self.pending_open_chat = true;
                                }
                                if LiveKeyBindings::matches_keycode(
                                    code,
                                    &self.live_keybinds.command,
                                ) {
                                    self.pending_open_command = true;
                                }
                                if !self.screen_open
                                    && LiveKeyBindings::matches_keycode(
                                        code,
                                        &self.live_keybinds.toggle_perspective,
                                    )
                                {
                                    self.pending_cycle_camera = true;
                                }
                                if LiveKeyBindings::matches_keycode(code, &self.live_keybinds.drop)
                                {
                                    if ctrl_down {
                                        self.pending_drop_stack = true;
                                    } else {
                                        self.pending_drop_item = true;
                                    }
                                }

                                match code {
                                    KeyCode::Enter | KeyCode::NumpadEnter => {
                                        self.pending_enter = true;
                                    }
                                    KeyCode::ArrowUp => self.pending_up = true,
                                    KeyCode::ArrowDown => self.pending_down = true,
                                    KeyCode::Home => self.pending_home = true,
                                    KeyCode::End => self.pending_end = true,
                                    KeyCode::KeyF if !self.screen_open => {
                                        self.pending_toggle_fly = true;
                                    }
                                    KeyCode::F1 => {
                                        self.pending_f1 = true;
                                    }
                                    KeyCode::F2 => {
                                        self.pending_f2 = true;
                                    }
                                    KeyCode::F3 => {
                                        self.pending_f3 = true;
                                    }
                                    KeyCode::KeyB if f3_down => {
                                        self.pending_f3_b = true;
                                    }
                                    KeyCode::KeyA if f3_down => {
                                        self.pending_f3_a = true;
                                    }
                                    KeyCode::KeyD if f3_down => {
                                        self.pending_f3_d = true;
                                    }
                                    KeyCode::KeyH if f3_down => {
                                        self.pending_f3_h = true;
                                    }
                                    KeyCode::F11 => {
                                        self.pending_f11 = true;
                                    }
                                    KeyCode::Tab => {
                                        self.pending_tab = true;
                                    }
                                    other => {
                                        if let Some(slot) = keycode_to_hotbar_slot(other) {
                                            self.pending_hotbar_key = Some(slot);
                                        }
                                    }
                                }
                            }
                            match code {
                                KeyCode::Backspace => self.pending_backspace = true,
                                KeyCode::ArrowLeft => self.pending_arrow_left = true,
                                KeyCode::ArrowRight => self.pending_arrow_right = true,
                                KeyCode::Delete => self.pending_delete = true,
                                _ => {}
                            }
                            if self.keys.insert(code) { self.held_names = None; }
                        }
                    }
                    if self.screen_open
                        && !ctrl_down
                        && let Some(text) = text
                    {
                        for ch in text.chars() {
                            if !ch.is_control() {
                                self.pending_typed_chars.push(ch);
                            }
                        }
                    }
                }
                ElementState::Released => {
                    if let PhysicalKey::Code(code) = physical_key {
                        if self.keys.remove(&code) { self.held_names = None; }
                    }
                }
            },
            WindowEvent::RedrawRequested => {
                self.render_frame(event_loop);
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.pending_resize.minimized() {
            std::thread::sleep(Duration::from_millis(16));
            return;
        }
        // Render directly inside `ControlFlow::Poll::about_to_wait` right after OS input events
        // drain — avoids posting a synthetic Win32 `RedrawWindow` / `WM_PAINT` / `ValidateRect`
        // kernel message roundtrip every single frame.
        if self.renderer.is_some() {
            self.render_frame(event_loop);
        }
    }
}

/// Wake the session at a fixed tick boundary if the preceding GPU job or
/// the frame cap would otherwise hold the game thread past that boundary.
/// The normal frame update receives only the time left after the last tick.
fn service_tick_deadlines<T>(
    controller: &mut dyn LiveController,
    world: &mut ClientWorld,
    frame_start: Instant,
    submit_at: Option<Instant>,
    recycler: &std::sync::mpsc::Receiver<T>,
    spare: &mut Option<T>,
) -> Option<Instant> {
    use std::sync::mpsc::RecvTimeoutError;
    let mut last = None;
    while let Some(step) = controller.next_tick_in() {
        let due = last.unwrap_or(frame_start) + step;
        if spare.is_none() {
            match recycler.recv_timeout(due.saturating_duration_since(Instant::now())) {
                Ok(job) => *spare = Some(job),
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        if spare.is_some() {
            if submit_at.is_none_or(|target| target <= due) {
                break;
            }
            let remaining = due.saturating_duration_since(Instant::now());
            if !remaining.is_zero() {
                std::thread::sleep(remaining);
            }
        }
        controller.tick_during_render_wait(world, step.as_secs_f32());
        last = Some(due);
        // Keep OS input responsive when simulation itself is missing deadlines.
        if step.is_zero() || due.elapsed() >= Duration::from_millis(50) {
            break;
        }
    }
    last
}


#[cfg(test)]
mod tick_deadline_tests {
    use super::*;
    use crate::CameraState;
    use std::sync::mpsc;

    struct TestController {
        ticks: usize,
        release: Option<mpsc::Sender<u32>>,
    }

    impl LiveController for TestController {
        fn update(
            &mut self, _: &mut ClientWorld, _: &CameraState, _: &FrameInput, _: f32, _: f32,
        ) -> FrameExtras {
            panic!("a simulation deadline must not build another frame")
        }

        fn next_tick_in(&self) -> Option<Duration> {
            (self.ticks < 2).then_some(Duration::from_millis(50))
        }

        fn tick_during_render_wait(&mut self, _: &mut ClientWorld, elapsed: f32) {
            assert_eq!(elapsed, 0.05);
            self.ticks += 1;
            if let Some(release) = self.release.take() {
                release.send(123).unwrap();
            }
        }
    }

    #[test]
    fn slow_gpu_and_frame_cap_allow_ticks_without_extra_frames() {
        let mut world = ClientWorld::new();
        let (tx, rx) = mpsc::channel();
        let mut game = TestController { ticks: 0, release: Some(tx.clone()) };
        let mut spare = None;
        let start = Instant::now() - Duration::from_millis(50);
        let last = service_tick_deadlines(&mut game, &mut world, start, None, &rx, &mut spare);
        assert_eq!(last, Some(start + Duration::from_millis(50)));
        assert_eq!(game.ticks, 1);
        assert_eq!(spare, Some(123));

        let start = Instant::now();
        let last = service_tick_deadlines(&mut game, &mut world, start, None, &rx, &mut spare);
        assert_eq!(last, None);
        assert_eq!(game.ticks, 1);
        let cap = Some(start + Duration::from_millis(80));
        let last = service_tick_deadlines(&mut game, &mut world, start, cap, &rx, &mut spare);
        assert_eq!(last, Some(start + Duration::from_millis(50)));
        assert_eq!(game.ticks, 2);
        assert_eq!(spare, Some(123));
    }
}

impl App {
    fn apply_pending_resize(&mut self) {
        let Some(size) = self.pending_resize.take(self.display_size) else { return };
        self.display_size = (size.width, size.height);
        if self.mouse_grabbed && let Some(center) = crosshair(size) {
            self.mouse_x_px = center.x as f32;
            self.mouse_y_px = center.y as f32;
        }
        let fullscreen = self.window.as_ref().is_some_and(|win| win.fullscreen().is_some());
        match &mut self.renderer {
            Some(RenderHost::Sync(gpu)) => gpu.resize_window(size, fullscreen),
            Some(RenderHost::Pipelined(p)) => {
                if let Some(ref tx) = p.tx {
                    let _ = tx.send(RenderMsg::Resize(size, fullscreen));
                }
            }
            None => {}
        }
    }

    fn toggle_window_fullscreen(&mut self) {
        let Some(win) = self.window.as_deref() else { return };
        if win.fullscreen().is_some() {
            // Release exclusive ownership before winit restores the original placement.
            if self.exclusive_fullscreen {
                dispatch_fullscreen_exclusive(&mut self.renderer, Some(win), false, true);
            }
            win.set_fullscreen(None);
        } else {
            win.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
            if self.exclusive_fullscreen && win.has_focus() {
                dispatch_fullscreen_exclusive(&mut self.renderer, Some(win), true, false);
            }
        }
        // A redraw can arrive before Resized. Later events supersede this sample.
        self.pending_resize.queue(win.inner_size());
        // A window can already be the size of its monitor. Even then the
        // presentation preference may need to change.
        self.pending_resize.restore = true;
    }

    pub(crate) fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
                // Both RedrawRequested and about_to_wait reach this point. Avoid
                // consuming input or dropping one-shot uploads while minimized.
                if self.pending_resize.minimized() {
                    return;
                }
                let lost = match &self.renderer {
                    Some(RenderHost::Pipelined(p)) => p.shared.device_lost.load(std::sync::atomic::Ordering::Acquire),
                    Some(RenderHost::Sync(gpu)) => gpu.lost_device(),
                    None => false,
                };
                if lost {
                    log::error!("Graphics device lost, stopping the renderer");
                    self.shutdown_renderer();
                    event_loop.exit();
                    return;
                }
                self.apply_pending_resize();
                let now = Instant::now();
                let perf_gap_ns = self
                    .perf_capture
                    .last_render_end
                    .map(|prev| now.saturating_duration_since(prev).as_nanos() as u64)
                    .unwrap_or(0);
                let mut perf_ctrl_ns = 0u64;
                let mut perf_chunk_ns = 0u64;
                let delta_secs = (now - self.last_frame).as_secs_f32().min(0.1);
                self.last_frame = now;

                // `EntityRenderer.updateRenderer` (`:263-276`) &
                // `updateCameraAndRender` (`:857-865`) cinematic smooth camera (`MouseFilter`).
                if self.smooth_camera && self.mouse_grabbed && !self.screen_open {
                    let f = self.mouse_sensitivity.clamp(0.0, 1.0) * 0.6 + 0.2;
                    let f1 = f * f * f * 8.0;
                    self.smooth_cam_tick_accum += delta_secs;
                    while self.smooth_cam_tick_accum >= 0.05 {
                        self.smooth_cam_tick_accum -= 0.05;
                        self.smooth_cam_filter_x =
                            self.mouse_filter_x.smooth(self.smooth_cam_yaw, 0.05 * f1);
                        self.smooth_cam_filter_y =
                            self.mouse_filter_y.smooth(self.smooth_cam_pitch, 0.05 * f1);
                        self.smooth_cam_partial_ticks = 0.0;
                        self.smooth_cam_yaw = 0.0;
                        self.smooth_cam_pitch = 0.0;
                    }
                    let pt = (self.smooth_cam_tick_accum / 0.05).clamp(0.0, 1.0);
                    let dpt = pt - self.smooth_cam_partial_ticks;
                    self.smooth_cam_partial_ticks = pt;
                    let yaw_rad = (self.smooth_cam_filter_x * dpt * 0.15).to_radians();
                    let pitch_rad = (self.smooth_cam_filter_y * dpt * 0.15).to_radians();
                    self.camera.yaw += yaw_rad;
                    let pitch_delta = if self.invert_y_mouse {
                        pitch_rad
                    } else {
                        -pitch_rad
                    };
                    self.camera.pitch = (self.camera.pitch + pitch_delta).clamp(
                        -std::f32::consts::FRAC_PI_2 + 0.001,
                        std::f32::consts::FRAC_PI_2 - 0.001,
                    );
                } else {
                    self.smooth_cam_filter_x = 0.0;
                    self.smooth_cam_filter_y = 0.0;
                    self.smooth_cam_yaw = 0.0;
                    self.smooth_cam_pitch = 0.0;
                    self.smooth_cam_partial_ticks = 0.0;
                    self.smooth_cam_tick_accum = 0.0;
                    self.mouse_filter_x.reset();
                    self.mouse_filter_y.reset();
                }

                let fps_for_frame = if self.current_fps > 0.0 {
                    self.current_fps
                } else if delta_secs > 0.0 {
                    1.0 / delta_secs
                } else {
                    0.0
                };

                let input = self.take_frame_input();

                // Drive live controller (or offline free-fly) & incremental per-chunk meshing
                // Reuse a pre-allocated `RenderFrameJob` + `FrameExtras` from the recycler so
                // steady-state frames do zero cross-thread `Vec` malloc/free churn.
                let mut job = match &self.renderer {
                    Some(RenderHost::Pipelined(p)) => self.recycled_job.take()
                        .or_else(|| p.recycle_rx.try_recv().ok())
                        .unwrap_or_else(|| Box::new(RenderFrameJob::empty())),
                    _ => self
                        .recycled_job
                        .take()
                        .unwrap_or_else(|| Box::new(RenderFrameJob::empty())),
                };
                job.reset_for_frame();
                let mut use_free_fly = true;

                if let Some(RenderHost::Pipelined(ref p)) = self.renderer {
                    let fps10 = p.shared.current_fps_x10.load(std::sync::atomic::Ordering::Relaxed);
                    if fps10 > 0 {
                        self.current_fps = fps10 as f32 * 0.1;
                    }
                }

                if let WorldSource::Live {
                    world,
                    controller,
                    dirty_queue,
                    dirty_set,
                    worker,
                } = &mut self.source
                {
                    let cam_state = self.camera.state();
                    let t_ctrl = Instant::now();
                    controller.update_into(
                        world,
                        &cam_state,
                        &input,
                        delta_secs,
                        fps_for_frame,
                        &mut job.frame_extras,
                    );
                    perf_ctrl_ns = t_ctrl.elapsed().as_nanos() as u64;
                    let private = controller.private_mode();
                    if self.private_mode != private && let Some(win) = self.window.as_ref() {
                        win.set_title(&client_title(controller.account_name(), private));
                        win.set_window_icon(client_icon(private));
                        self.private_mode = private;
                    }

                    if job.frame_extras.quit_requested {
                        self.recycled_job = Some(job);
                        self.shutdown_renderer();
                        event_loop.exit();
                        return;
                    }
                    if let Some(sens) = job.frame_extras.mouse_sensitivity {
                        self.mouse_sensitivity = sens.clamp(0.0, 1.0);
                    }
                    if let Some(ref overrides) = job.frame_extras.keybind_overrides {
                        self.live_keybinds = overrides.clone();
                    }
                    if let Some(ref clip_text) = job.frame_extras.set_clipboard {
                        write_clipboard_text(clip_text);
                    }
                    self.smooth_camera = job.frame_extras.smooth_camera;
                    self.invert_y_mouse = job.frame_extras.invert_y_mouse;
                    let mut added_dirty_reload = false;
                    if let Some(pack_req) = job.frame_extras.set_shader_pack.take() {
                        let pack_owned = pack_req.map(|a| (*a).clone());
                        let want_active = pack_owned.is_some();
                        use shaderpack::ShaderPackUpdate;
                        let result = match self.renderer.as_mut() {
                            Some(host) => host.set_shader_pack(pack_owned),
                            None => ShaderPackUpdate::Unavailable("renderer is unavailable".to_owned()),
                        };
                        match &result {
                            ShaderPackUpdate::Applied => self.shader_pack_active = want_active,
                            ShaderPackUpdate::Rejected(error) => log::warn!("Shaderpack rejected: {error}"),
                            ShaderPackUpdate::Unavailable(error) => {
                                self.shader_pack_active = false;
                                log::warn!("Shaderpack update failed: {error}");
                            }
                        }
                        controller.on_shader_pack_result(result);
                    }
                    let req_mesh_opts = MesherOptions {
                        fancy_leaves: job.frame_extras.fancy_leaves.unwrap_or(true),
                        ao_enabled: job.frame_extras.ao_enabled.unwrap_or(true),
                        block_alternatives: job.frame_extras.block_alternatives.unwrap_or(true),
                        greedy_enabled: !self.shader_pack_active,
                    };
                    let mesh_opts_changed = worker
                        .as_ref()
                        .is_some_and(|w| w.set_all_mesh_options(req_mesh_opts));
                    let mut replaced_worker = false;
                    if let Some(ref pack_paths) = job.frame_extras.reload_resource_packs
                        && let Some((snapshot, mut resources, colormaps)) = reload_resource_snapshot_from_packs(
                            pack_paths,
                            job.frame_extras.active_lang.as_deref().unwrap_or("en_US"),
                            job.frame_extras.mipmap_levels.unwrap_or(4),
                        )
                    {
                        let models = resources.baked_models.take();
                        let result = self.renderer.as_mut()
                            .ok_or_else(|| "renderer is unavailable".to_owned())
                            .and_then(|host| host.upload_resources(resources));
                        match result {
                            Err(error) => log::warn!("Resource reload not committed: {error}"),
                            Ok(()) => {
                                // GPU reload has published the shared font metrics. Only now
                                // may the client and the chunk worker adopt the new atlases.
                                controller.on_resources_reloaded(&snapshot);
                                if let Some(models) = models {
                                    self.baked_models = Some(Arc::new(models));
                                }
                                if let Some(colormaps) = colormaps {
                                    self.biome_colormaps = Some(Arc::new(colormaps));
                                }
                                self.block_atlas = Some(Arc::clone(&snapshot.block_atlas));
                                if let Some(old) = worker.as_mut() {
                                    old.cancel_nonblocking();
                                }
                                *worker = Some(ChunkMeshWorker::spawn_with_colormaps(
                                    snapshot.block_atlas,
                                    self.baked_models.clone(),
                                    req_mesh_opts,
                                    self.biome_colormaps.clone(),
                                ));
                                replaced_worker = true;
                            }
                        }
                    }
                    if replaced_worker || job.frame_extras.world_changed || job.frame_extras.reload_all_chunks || mesh_opts_changed {
                        job.chunk_ops.reset = true;
                        self.edit_mesher.clear();
                        dirty_queue.clear();
                        dirty_set.clear();
                        if !replaced_worker && let Some(w) = worker.as_mut() {
                            w.clear();
                        }
                        for &cp in world.chunks.keys() {
                            if dirty_set.insert(cp) {
                                dirty_queue.push(cp);
                                added_dirty_reload = true;
                            }
                        }
                    }
                    let exclusive = job.frame_extras.exclusive_fullscreen && self.exclusive_available;
                    if self.exclusive_fullscreen != exclusive {
                        self.exclusive_fullscreen = exclusive;
                        if let Some(win) = self.window.as_deref().filter(|w| w.fullscreen().is_some() && w.has_focus()) {
                            dispatch_fullscreen_exclusive(&mut self.renderer, Some(win),
                                self.exclusive_fullscreen, !self.exclusive_fullscreen);
                        }
                    }
                    if let Some((eye_pos, opt_rot)) = job.frame_extras.camera_override {
                        self.camera.pos = DVec3::new(eye_pos[0], eye_pos[1], eye_pos[2]);
                        if let Some((yaw_deg, pitch_deg)) = opt_rot {
                            let (yaw_rad, pitch_rad) = mc_yaw_pitch_to_camera(yaw_deg, pitch_deg);
                            self.camera.yaw = yaw_rad;
                            self.camera.pitch = pitch_rad;
                        }
                        use_free_fly = false;
                    }

                    // Auto-populate live world lightmap UV for entities & 1st-person hand
                    {
                        let bx = self.camera.pos.x.floor() as i32;
                        let by = (self.camera.pos.y.floor() as i32).clamp(0, 255);
                        let bz = self.camera.pos.z.floor() as i32;
                        let (bl, sl) = world.get_light_from_neighbors(bx, by, bz);
                        job.entity_light_uv = [(bl as f32 + 0.5) / 16.0, (sl as f32 + 0.5) / 16.0];
                    }

                    // Auto-resolve exact baked JSON model quads (or special-block AABB bounds)
                    // for active breaking crack overlays (`BlockRendererDispatcher.renderBlockDamage`).
                    // Skip TESR blocks when Pass 3b `LitEntityBatch::destroy_stage` renders them directly.
                    if !job.frame_extras.block_cracks.is_empty() {
                        let has_tesr_cracks = job
                            .frame_extras
                            .lit_entity_batches
                            .iter()
                            .any(|b| b.destroy_stage.is_some());
                        if let Some(atlas) = self.block_atlas.as_deref() {
                            job.use_prebuilt_cracks = true;
                            for &(pos, stage) in &job.frame_extras.block_cracks {
                                let st = world.get_block(pos.x, pos.y, pos.z);
                                if has_tesr_cracks
                                    && matches!(
                                        valkyria_world::blocks::block_id(st),
                                        54 | 63 | 68 | 119 | 130 | 144 | 146 | 176 | 177
                                    )
                                {
                                    continue;
                                }
                                let (cv, ci) = build_crack_overlay_mesh_for_baked(
                                    world,
                                    pos,
                                    st,
                                    stage,
                                    atlas,
                                    self.baked_models.as_deref(),
                                );
                                let base = job.prebuilt_crack_verts.len() as u32;
                                job.prebuilt_crack_verts.extend_from_slice(&cv);
                                job.prebuilt_crack_indices
                                    .extend(ci.into_iter().map(|i| i + base));
                            }
                        } else {
                            for &(pos, stage) in &job.frame_extras.block_cracks {
                                let st = world.get_block(pos.x, pos.y, pos.z);
                                let bounds =
                                    valkyria_world::block_shapes::selection_bounds_for_block(
                                        world, pos.x, pos.y, pos.z, st,
                                    )
                                    .map(|bb| {
                                        [
                                            bb.min_x as f32,
                                            bb.min_y as f32,
                                            bb.min_z as f32,
                                            bb.max_x as f32,
                                            bb.max_y as f32,
                                            bb.max_z as f32,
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
                                job.crack_bounds.push((bounds, stage));
                            }
                        }
                    }

                    job.lightmap_override = controller.lightmap_params();

                    if self.renderer.is_some() {
                        let t_chunk_work = Instant::now();
                        for unloaded in world.take_unloaded_chunks() {
                            self.edit_mesher.unload(unloaded);
                            // The old dimension can unload a coordinate that already has new data.
                            if job.frame_extras.world_changed { continue; }
                            job.chunk_ops.removed.push(unloaded);
                            dirty_set.remove(&unloaded);
                            if let Some(w) = worker.as_mut() {
                                w.remove_chunk(unloaded);
                            }
                        }

                        let pending = match &self.renderer {
                            Some(RenderHost::Pipelined(p)) => p.shared.pending_uploads.load(std::sync::atomic::Ordering::Relaxed),
                            _ => self.sync_uploads.len(),
                        };
                        let mut added_dirty = added_dirty_reload;
                        for cp in world.take_dirty_chunks() {
                            job.chunk_ops.dirty.push(cp);
                            // Supersede queued work as soon as its snapshot changes,
                            // even if the replacement has to wait for dispatch.
                            if let Some(w) = worker.as_mut() {
                                w.mark_superseded(cp);
                            }
                            if dirty_set.insert(cp) {
                                dirty_queue.push(cp);
                                added_dirty = true;
                            }
                        }

                        if let Some(w) = worker.as_mut() {
                            job.chunk_ops.collect_ready(world, dirty_set, w, pending, false);
                        }

                        // 0-frame latency: immediately sync-mesh the player's own chunk on block edits
                        let immediate_chunk = player_chunk_pos(self.camera.pos);
                        if dirty_set.remove(&immediate_chunk)
                            && let Some(atlas) = self.block_atlas.as_ref()
                        {
                            if let Some(w) = worker.as_mut() {
                                w.mark_superseded(immediate_chunk);
                            }
                            if world.chunks.contains_key(&immediate_chunk) {
                                let chunk_mesh = self.edit_mesher.mesh(
                                    world,
                                    immediate_chunk,
                                    atlas,
                                    self.baked_models.as_ref(),
                                    req_mesh_opts,
                                    self.biome_colormaps.as_ref(),
                                );
                                job.chunk_ops.immediate = Some((immediate_chunk, chunk_mesh));
                            } else {
                                job.chunk_ops.removed.push(immediate_chunk);
                            }
                        }

                        // Prioritize chunks closest to the camera so nearby terrain appears immediately
                        if added_dirty && dirty_queue.len() > 1 {
                            let cam_cx = (self.camera.pos.x / 16.0) as f32;
                            let cam_cz = (self.camera.pos.z / 16.0) as f32;
                            dirty_queue.sort_unstable_by(|a, b| {
                                let da =
                                    (a.x as f32 - cam_cx).powi(2) + (a.z as f32 - cam_cz).powi(2);
                                let db =
                                    (b.x as f32 - cam_cx).powi(2) + (b.z as f32 - cam_cz).powi(2);
                                // Sort descending so `.pop()` yields the nearest chunk first
                                db.total_cmp(&da)
                            });
                        }

                        // Dispatch surrounding dirty chunks to the background worker thread
                        let mut dispatched = 0usize;
                        // Admit extra work only when both sides have drained.
                        // Preserve the usual cohort under pressure or sync meshing.
                        let limit = if pending == 0 && worker.as_ref().is_some_and(|w| w.queued_job_count() == 0) {
                            MAX_IN_FLIGHT_MESH_JOBS
                        } else {
                            MAX_DIRTY_CHUNKS_PER_FRAME
                        };
                        let admission = Instant::now();
                        while dispatched < limit {
                            if dispatched >= MAX_DIRTY_CHUNKS_PER_FRAME
                                && dispatched % 8 == 0
                                && admission.elapsed() >= Duration::from_micros(150)
                            {
                                break;
                            }
                            if worker
                                .as_ref()
                                .is_some_and(|w| w.queued_job_count() >= MAX_IN_FLIGHT_MESH_JOBS
                                    || w.in_flight_count() + pending + job.chunk_ops.ready.len() >= MAX_IN_FLIGHT_MESH_JOBS)
                            {
                                break;
                            }
                            let Some(cp) = dirty_queue.pop() else {
                                break;
                            };
                            if !dirty_set.remove(&cp) {
                                continue;
                            }
                            if world.chunks.contains_key(&cp) {
                                if let Some(w) = worker.as_mut() {
                                    if !w.submit(world, cp) {
                                        if dirty_set.insert(cp) {
                                            dirty_queue.push(cp);
                                        }
                                        break;
                                    }
                                } else if let Some(atlas) = self.block_atlas.as_deref() {
                                    let chunk_mesh = mesh_chunk_with_colormaps(
                                        world,
                                        cp,
                                        atlas,
                                        self.baked_models.as_deref(),
                                        req_mesh_opts,
                                        self.biome_colormaps.as_deref(),
                                    );
                                    job.chunk_ops.push_sync(cp, chunk_mesh);
                                }
                            } else {
                                if let Some(w) = worker.as_mut() {
                                    w.remove_chunk(cp);
                                }
                                job.chunk_ops.removed.push(cp);
                            }
                            dispatched += 1;
                        }
                        perf_chunk_ns = t_chunk_work.elapsed().as_nanos() as u64;
                    }
                }

                self.held_names = Some(input.held_key_names);

                // Sync OS cursor grab/visibility when interactive screens open or close
                if job.frame_extras.screen_open {
                    if !self.screen_open || self.mouse_grabbed {
                        self.release_mouse(MouseRelease::Menu);
                    }
                    self.screen_open = true;
                } else if self.screen_open {
                    self.screen_open = false;
                    self.grab_mouse();
                }

                if use_free_fly && !self.screen_open {
                    self.apply_free_fly(delta_secs);
                }

                if let Some(atlas_arc) = self.block_atlas.as_ref().map(Arc::clone) {
                    let toggle_fullscreen = job.frame_extras.toggle_fullscreen;
                    job.render_cam = if let Some((pos, yaw_deg, pitch_deg)) =
                        job.frame_extras.render_camera_override
                    {
                        let (yaw_rad, pitch_rad) = mc_yaw_pitch_to_camera(yaw_deg, pitch_deg);
                        Camera {
                            pos: DVec3::new(pos[0], pos[1], pos[2]),
                            yaw: yaw_rad,
                            pitch: pitch_rad,
                            fov_deg: self.camera.fov_deg,
                        }
                    } else {
                        Camera {
                            pos: self.camera.pos,
                            yaw: self.camera.yaw,
                            pitch: self.camera.pitch,
                            fov_deg: self.camera.fov_deg,
                        }
                    };
                    let screen_open_now = job.frame_extras.screen_open;
                    // Pace submission, not the start of simulation. A packet burst
                    // then uses the remaining budget instead of delaying one frame
                    // and sending the next one immediately afterwards.
                    let static_menu = screen_open_now && should_throttle_static_menu(true, match &self.renderer {
                        Some(RenderHost::Sync(gpu)) => gpu.loaded_chunk_count(),
                        Some(RenderHost::Pipelined(p)) => p.shared.loaded_chunk_count.load(std::sync::atomic::Ordering::Relaxed),
                        None => 0,
                    });
                    // Reuse the two existing frame buffers as a readiness signal.
                    // Keep the zero-capacity handoff and never discard a prepared frame.
                    if let Some(RenderHost::Pipelined(p)) = &self.renderer
                        && let WorldSource::Live { controller, world, .. } = &mut self.source
                        && !screen_open_now
                    {
                        let cap = job.frame_extras.max_fps.unwrap_or(0);
                        let interval = crate::gpu_buffers::frame_interval(cap, false);
                        let submit_at = self.last_submission.filter(|_| !interval.is_zero())
                            .map(|last| last + interval);
                        self.last_wait_tick = service_tick_deadlines(
                            controller.as_mut(), world, self.last_frame, submit_at,
                            &p.recycle_rx, &mut self.recycled_job,
                        );
                    }
                    pace_frame_to_max_fps(&mut self.last_submission,
                        job.frame_extras.max_fps.unwrap_or(0), static_menu);
                    // A worker can finish while this frame is being prepared or
                    // paced. Give those results a chance to appear immediately.
                    if let WorldSource::Live { world, dirty_set, worker: Some(w), .. } = &mut self.source
                        && w.in_flight_count() != 0
                    {
                        let harvest = Instant::now();
                        let pending = match &self.renderer {
                            Some(RenderHost::Pipelined(p)) => p.shared.pending_uploads.load(std::sync::atomic::Ordering::Relaxed),
                            _ => self.sync_uploads.len(),
                        };
                        job.chunk_ops.collect_ready(world, dirty_set, w, pending, true);
                        perf_chunk_ns += harvest.elapsed().as_nanos() as u64;
                    }
                    job.perf_ctrl_ns = perf_ctrl_ns;
                    job.perf_chunk_ns = perf_chunk_ns;
                    match &mut self.renderer {
                        Some(RenderHost::Pipelined(p)) => {
                            let requested = &p.shared.want_perf_context;
                            if requested.load(std::sync::atomic::Ordering::Relaxed) {
                                requested.store(false, std::sync::atomic::Ordering::Relaxed);
                                if let WorldSource::Live { controller, .. } = &self.source {
                                    job.perf_context = Some(controller.perf_context());
                                }
                            }
                            job.atlas = Some(atlas_arc);
                            if let Some(ref tx) = p.tx {
                                let _ = tx.send(RenderMsg::Frame(job));
                            } else {
                                self.recycled_job = Some(job);
                            }
                        }
                        Some(RenderHost::Sync(gpu)) => {
                            if job.frame_extras.world_changed { gpu.begin_world(); }
                            self.sync_uploads.apply(gpu, &mut job.chunk_ops, &mut self.perf_capture);
                            let prebuilt_cracks = if job.use_prebuilt_cracks {
                                Some((
                                    job.prebuilt_crack_verts.as_slice(),
                                    job.prebuilt_crack_indices.as_slice(),
                                ))
                            } else {
                                None
                            };
                            let stats = gpu.render(
                                &job.render_cam,
                                &job.frame_extras,
                                &atlas_arc,
                                job.lightmap_override,
                                job.entity_light_uv,
                                &job.crack_bounds,
                                prebuilt_cracks,
                            );
                            self.perf_capture.record(
                                perf_gap_ns,
                                perf_ctrl_ns,
                                perf_chunk_ns,
                                job.frame_extras.perf_cpu,
                                gpu.last_perf,
                            );
                            self.recycled_job = Some(job);
                            self.fps_frames += 1;
                            let elapsed = self.fps_timer.elapsed().as_secs_f32();
                            if elapsed >= 0.5 {
                                let fps = self.fps_frames as f32 / elapsed;
                                self.current_fps = fps;
                                if self.perf_capture.enabled {
                                    let context = match &self.source {
                                        WorldSource::Live { controller, .. } => controller.perf_context(),
                                        WorldSource::Static { .. } => String::new(),
                                    };
                                    self.perf_capture.flush_window(
                                        elapsed, fps, gpu, &stats, screen_open_now, &context,
                                    );
                                }
                                self.fps_frames = 0;
                                self.fps_timer = Instant::now();
                            }
                            self.perf_capture.last_render_end = Some(Instant::now());
                        }
                        None => {
                            self.recycled_job = Some(job);
                        }
                    }
                    // The controller built this job for the previous client size.
                    // Hand it off before moving the window, including one-shot
                    // uploads. The next frame observes the new geometry.
                    if toggle_fullscreen {
                        self.toggle_window_fullscreen();
                    }
                } else {
                    self.recycled_job = Some(job);
                }
    }
}

pub(crate) fn new_app(resources: RenderResources, source: WorldSource) -> App {
    App {
        edit_mesher: crate::mesher::EditMesher::default(),
        sync_uploads: PendingUploads::default(),
        exclusive_fullscreen: false,
        exclusive_available: false,
        init_resources: Some(resources),
        block_atlas: None,
        baked_models: None,
        biome_colormaps: None,
        source,
        renderer: None,
        window: None,
        private_mode: false,
        display_size: (1280, 720),
        camera: Camera {
            pos: DVec3::new(0.0, 77.0, 12.0),
            yaw: -std::f32::consts::FRAC_PI_2,
            pitch: -0.25,
            fov_deg: 70.0,
        },
        keys: HashSet::new(),
        held_names: None,
        side_buttons: [false;2],
        mouse_grabbed: false,
        yaw_residual: 0.,
        screen_open: false,
        mouse_x_px: 0.0,
        mouse_y_px: 0.0,
        left_mouse_down: false,
        right_mouse_down: false,
        middle_mouse_down: false,
        pending_left_click: 0,
        pending_right_click: 0,
        pending_left_release: false,
        pending_right_release: false,
        pending_middle_release: false,
        pending_toggle_fly: false,
        pending_scroll_delta: 0,
        pending_hotbar_key: None,
        pending_toggle_inventory: false,
        pending_open_chat: false,
        pending_open_command: false,
        pending_escape: false,
        pending_enter: false,
        pending_backspace: false,
        pending_up: false,
        pending_down: false,
        pending_arrow_left: false,
        pending_arrow_right: false,
        pending_home: false,
        pending_end: false,
        pending_delete: false,
        pending_last_pressed_key_name: None,
        pending_cycle_camera: false,
        pending_drop_item: false,
        pending_drop_stack: false,
        pending_f3: false,
        pending_middle_click: false,
        pending_tab: false,
        pending_f1: false,
        pending_f2: false,
        pending_f3_b: false,
        pending_f3_a: false,
        pending_f3_d: false,
        pending_f3_h: false,
        pending_f11: false,
        pending_copy: false,
        pending_cut: false,
        pending_select_all: false,
        pending_paste_text: None,
        pending_focus_lost: false,
        pending_resize: PendingResize::default(),
        live_keybinds: LiveKeyBindings::default(),
        mouse_sensitivity: 0.5,
        smooth_camera: false,
        invert_y_mouse: false,
        smooth_cam_yaw: 0.0,
        smooth_cam_pitch: 0.0,
        smooth_cam_filter_x: 0.0,
        smooth_cam_filter_y: 0.0,
        smooth_cam_partial_ticks: 0.0,
        smooth_cam_tick_accum: 0.0,
        mouse_filter_x: MouseFilter189::default(),
        mouse_filter_y: MouseFilter189::default(),
        pending_typed_chars: Vec::new(),
        last_frame: Instant::now(),
        last_wait_tick: None,
        last_submission: None,
        fps_timer: Instant::now(),
        fps_frames: 0,
        current_fps: 0.0,
        perf_capture: LivePerfCapture::new(),
        recycled_job: None,
        shader_pack_active: false,
    }
}

/// Launch the interactive Vulkan/DX12 viewport over a static offline `world` snapshot
/// using real 1.8.9 textures and per-chunk frustum-culled rendering (with 1x1 fallback GUI textures).
pub fn run_viewer(world: &ClientWorld, atlas: BlockAtlas) {
    run_viewer_with_gui(world, atlas, fallback_gui_textures());
}

/// Launch the interactive Vulkan/DX12 viewport over a static offline `world` snapshot
/// with loaded vanilla 1.8.9 GUI/skin textures.
pub fn run_viewer_with_gui(
    world: &ClientWorld,
    atlas: BlockAtlas,
    gui_textures: VanillaGuiTextures,
) {
    let t0 = Instant::now();
    let mut pending_uploads = Vec::with_capacity(world.chunks.len());
    let mut total_verts = 0usize;
    let mut total_indices = 0usize;

    for &cpos in world.chunks.keys() {
        let cm = mesh_chunk(world, cpos, &atlas);
        total_verts += cm.opaque_verts.len() + cm.cutout_verts.len() + cm.trans_verts.len();
        total_indices += cm.opaque_indices.len() + cm.cutout_indices.len() + cm.trans_indices.len();
        if !cm.is_empty() {
            pending_uploads.push((cpos, cm));
        }
    }

    log::info!(
        "Meshed {} chunks -> {} verts, {} tris in {:.2} ms",
        world.chunks.len(),
        total_verts,
        total_indices / 3,
        t0.elapsed().as_secs_f64() * 1000.0
    );

    let event_loop = EventLoop::new().expect("create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);

    let resources = fallback_render_resources(atlas, gui_textures);
    let mut app = new_app(resources, WorldSource::Static { pending_uploads });
    event_loop.run_app(&mut app).expect("run winit event loop");
}

/// Launch the interactive Vulkan/DX12 viewport backed by a live, mutable [`ClientWorld`],
/// full vanilla 1.8.9 [`RenderResources`], and [`LiveController`] for real-time multiplayer gameplay.
pub fn run_viewer_live(
    mut world: ClientWorld,
    resources: RenderResources,
    controller: Box<dyn LiveController>,
) {
    let mut dirty_set: HashSet<ChunkPos> = world.chunks.keys().copied().collect();
    for cp in world.take_dirty_chunks() {
        dirty_set.insert(cp);
    }
    let dirty_queue: Vec<ChunkPos> = dirty_set.iter().copied().collect();

    let event_loop = EventLoop::new().expect("create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = new_app(
        resources,
        WorldSource::Live {
            world,
            controller,
            dirty_queue,
            dirty_set,
            worker: None,
        },
    );
    event_loop.run_app(&mut app).expect("run winit event loop");
}
