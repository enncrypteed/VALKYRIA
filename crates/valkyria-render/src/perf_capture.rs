//! Per-frame CPU/GPU telemetry samples and low-overhead rolling `.local/perf_capture.log` capture.

use std::time::Instant;

use crate::GpuState;
use crate::types::RenderStats;

/// Lightweight per-frame CPU timing & scene-count sample emitted by `valkyria-muninn`
/// and aggregated every 0.5s into `.local/perf_capture.log` (zero per-frame allocations/IO).
#[derive(Clone, Copy, Debug, Default)]
pub struct LiveCpuPerfSample {
    pub pump_ns: u32,
    pub phys_ns: u32,
    pub ents_ns: u32,
    pub fp_part_ns: u32,
    pub sky_sh_ns: u32,
    pub tags_ns: u32,
    pub hud_ov_ns: u32,
    pub total_ents: u32,
    pub total_tes: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LiveGpuPerfSample {
    pub upload_ns: u64,
    pub cull_ns: u64,
    pub sync_ns: u64,
    pub slot_ns: u64,
    pub fence_ns: u64,
    pub image_wait_ns: u64,
    pub handoff_ns: u64,
    pub reused_foreground: bool,
    pub wait_ns: u64,
    pub acquire_ns: u64,
    pub encode_submit_ns: u64,
    pub present_ns: u64,
    pub hud_rebuilt: bool,
    pub nametag_rebuilt: bool,
    pub lit_draws: u32,
    pub lit_tris: u32,
    pub gpu_boxes: u32,
    pub tag_anchors: u32,
    pub ui_draws: u32,
    pub solid_cmds: u32,
    pub cutout_cmds: u32,
    pub trans_draws: u32,
    pub fp_pass: bool,
}
#[derive(Default)]
struct SampleWindow {
    frames: u64,
    gap_ns: u64,
    ctrl_ns: u64,
    chunk_ns: u64,
    mesh_peak_us: u64,
    mesh_bytes: usize,
    mesh_backlog: usize,
    upload_ns: u64,
    cull_ns: u64,
    sync_ns: u64,
    slot_ns: u64,
    fence_ns: u64,
    image_wait_ns: u64,
    handoff_ns: u64,
    reused_foreground: u64,
    wait_ns: u64,
    acquire_ns: u64,
    encode_submit_ns: u64,
    present_ns: u64,
    pump_ns: u64,
    phys_ns: u64,
    ents_ns: u64,
    fp_part_ns: u64,
    sky_sh_ns: u64,
    tags_ns: u64,
    hud_ov_ns: u64,
    hud_rebuilds: u32,
    tag_rebuilds: u32,
}

pub(crate) struct LivePerfCapture {
    pub(crate) enabled: bool,
    pub(crate) start_time: Instant,
    pub(crate) file: Option<std::fs::File>,
    pub(crate) last_render_end: Option<Instant>,
    window: SampleWindow,
    pub(crate) last_cpu: LiveCpuPerfSample,
    pub(crate) last_gpu: LiveGpuPerfSample,
}

impl LivePerfCapture {
    pub(crate) fn disabled() -> Self {
        Self {
            enabled: false,
            start_time: Instant::now(),
            file: None,
            last_render_end: None,
            window: SampleWindow::default(),
            last_cpu: LiveCpuPerfSample::default(),
            last_gpu: LiveGpuPerfSample::default(),
        }
    }

    pub(crate) fn new() -> Self {
        let enabled = std::env::var("VALKYRIA_PERF_CAPTURE")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true);
        let file = if enabled {
            let dir = &valkyria_core::game_paths::paths().valk;
            let _ = std::fs::create_dir_all(dir);
            std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(dir.join("perf_capture.log"))
                .ok()
        } else {
            None
        };
        Self {
            enabled,
            file,
            ..Self::disabled()
        }
    }

    pub(crate) fn record_mesh_upload(&mut self, elapsed_us: u64, bytes: usize, backlog: usize) {
        self.window.mesh_peak_us = self.window.mesh_peak_us.max(elapsed_us);
        self.window.mesh_bytes += bytes;
        self.window.mesh_backlog = self.window.mesh_backlog.max(backlog);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &mut self,
        gap_ns: u64,
        ctrl_ns: u64,
        chunk_ns: u64,
        cpu: Option<LiveCpuPerfSample>,
        gpu: LiveGpuPerfSample,
    ) {
        if !self.enabled {
            return;
        }
        self.window.frames += 1;
        self.window.gap_ns += gap_ns;
        self.window.ctrl_ns += ctrl_ns;
        self.window.chunk_ns += chunk_ns;
        self.window.upload_ns += gpu.upload_ns;
        self.window.cull_ns += gpu.cull_ns;
        self.window.sync_ns += gpu.sync_ns;
        self.window.slot_ns += gpu.slot_ns;
        self.window.fence_ns += gpu.fence_ns;
        self.window.image_wait_ns += gpu.image_wait_ns;
        self.window.handoff_ns += gpu.handoff_ns;
        self.window.reused_foreground += u64::from(gpu.reused_foreground);
        self.window.wait_ns += gpu.wait_ns;
        self.window.acquire_ns += gpu.acquire_ns;
        self.window.encode_submit_ns += gpu.encode_submit_ns;
        self.window.present_ns += gpu.present_ns;
        if gpu.hud_rebuilt {
            self.window.hud_rebuilds += 1;
        }
        if gpu.nametag_rebuilt {
            self.window.tag_rebuilds += 1;
        }
        self.last_gpu = gpu;
        if let Some(c) = cpu {
            self.window.pump_ns += u64::from(c.pump_ns);
            self.window.phys_ns += u64::from(c.phys_ns);
            self.window.ents_ns += u64::from(c.ents_ns);
            self.window.fp_part_ns += u64::from(c.fp_part_ns);
            self.window.sky_sh_ns += u64::from(c.sky_sh_ns);
            self.window.tags_ns += u64::from(c.tags_ns);
            self.window.hud_ov_ns += u64::from(c.hud_ov_ns);
            self.last_cpu = c;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn flush_window(
        &mut self,
        elapsed_secs: f32,
        fps: f32,
        gpu: &GpuState,
        stats: &RenderStats,
        screen_open: bool,
        perf_context: &str,
    ) {
        if !self.enabled || self.window.frames == 0 {
            return;
        }
        use std::io::Write;
        let d = self.window.frames as f64 * 1000.0; // ns -> avg us
        let t = self.start_time.elapsed().as_secs_f32();
        let inv_s = 1.0 / elapsed_secs.max(0.001);
        let g = self.last_gpu;
        let c = self.last_cpu;
        let mode_label: String = if let Some(ref vk) = gpu.vk_fast {
            let (w, h) = vk.last_world_size;
            if w > 0 && h > 0 && (w, h) != (gpu.config.width, gpu.config.height) {
                format!("{} world_res={}x{}", vk.present_mode_label(), w, h)
            } else {
                vk.present_mode_label()
            }
        } else {
            format!("{:?}", gpu.config.present_mode)
        };
        let line = format!(
            "[t={:.1}s] FPS={:.0} ({:.3}ms) res={}x{} mode={} scr={} chunks={}/{} tris={} | FRAME_US: gap={:.1} ctrl={:.1} chunk={:.1} upl={:.1} cull={:.1} sync={:.1} wait={:.1} acq={:.1} enc_sub={:.1} pres={:.1} slot={:.1} fence={:.1} image_wait={:.1} handoff={:.1} | CTRL_US: pump={:.1} phys={:.1} ents={:.1} fp_part={:.1} sky_sh={:.1} tags={:.1} hud_ov={:.1} | COUNTS: ents={} tes={} gpu_boxes={} lit_draws={} lit_tris={} tags={}(reb={:.0}/s) hud_reb={:.0}/s ui_draws={} solid_mdi={} cutout_mdi={} trans={} fp={} fg_reuse={:.1}% fg_policy={} mesh_peak_us={} mesh_kib={} mesh_backlog={} | {}\n",
            t,
            fps,
            1000.0 / fps.max(1.0),
            gpu.config.width,
            gpu.config.height,
            mode_label,
            u8::from(screen_open),
            stats.visible_chunks,
            stats.total_chunks,
            stats.visible_tris,
            self.window.gap_ns as f64 / d,
            self.window.ctrl_ns as f64 / d,
            self.window.chunk_ns as f64 / d,
            self.window.upload_ns as f64 / d,
            self.window.cull_ns as f64 / d,
            self.window.sync_ns as f64 / d,
            self.window.wait_ns as f64 / d,
            self.window.acquire_ns as f64 / d,
            self.window.encode_submit_ns as f64 / d,
            self.window.present_ns as f64 / d,
            self.window.slot_ns as f64 / d,
            self.window.fence_ns as f64 / d,
            self.window.image_wait_ns as f64 / d,
            self.window.handoff_ns as f64 / d,
            self.window.pump_ns as f64 / d,
            self.window.phys_ns as f64 / d,
            self.window.ents_ns as f64 / d,
            self.window.fp_part_ns as f64 / d,
            self.window.sky_sh_ns as f64 / d,
            self.window.tags_ns as f64 / d,
            self.window.hud_ov_ns as f64 / d,
            c.total_ents,
            c.total_tes,
            g.gpu_boxes,
            g.lit_draws,
            g.lit_tris,
            g.tag_anchors,
            self.window.tag_rebuilds as f32 * inv_s,
            self.window.hud_rebuilds as f32 * inv_s,
            g.ui_draws,
            g.solid_cmds,
            g.cutout_cmds,
            g.trans_draws,
            u8::from(g.fp_pass),
            100.0 * self.window.reused_foreground as f64 / self.window.frames as f64,
            gpu.vk_fast.as_ref().map_or("idle", |vk| vk.foreground_policy_label()),
            self.window.mesh_peak_us,
            self.window.mesh_bytes / 1024,
            self.window.mesh_backlog,
            perf_context,
        );
        if let Some(ref mut f) = self.file {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
        self.window = SampleWindow::default();
    }
}
