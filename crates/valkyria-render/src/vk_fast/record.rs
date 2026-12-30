//! Vulkan frame recording, indirect terrain draws and submission.

use std::sync::atomic::Ordering;
use std::time::Instant;

use ash::vk;

use crate::{
    DrawIndexedIndirectArgs, GpuEntityBoxInstance,
    ParticleVertex, UiUniforms,
};

use super::frame_arena::arena_full;
use super::terrain::{CompactPlan, Layer, OPAQUE, compact_groups};
use super::swapchain::{
    AcquiredSwapchainImage, FrameSlotRecoveryGuard, PresentMsg, present_fallback_on_swapchain,
    unpack_extent_u64, wait_fence_safe,
};
use super::{
    MAX_FRAMES_IN_FLIGHT, VkFastRenderer, VkFastTimings, VkHotFrame,
    VkSamplerKind, VkTexHandle,
};

use super::transfers::{
    VkRecordedBufCopy, VkRecordedTexCopy, record_pending_buf_copies,
    record_pending_tex_copies, staging_offset,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ClearCommand {
    pass: vk::RenderPass,
    framebuffer: vk::Framebuffer,
    extent: vk::Extent2D,
    rgb: [u32; 3],
    generation: u64,
}

impl ClearCommand {
    // The slot fence has already retired. In direct mode the slot's async
    // wrapper pool is otherwise unused, so readback and normal uploads cannot
    // reset this command buffer behind the cache.
    fn record(self, device: &ash::Device, slot: &mut super::FrameSlot) -> Result<(), String> {
        if slot.clear_command == Some(self) {
            return Ok(());
        }
        slot.clear_command = None;
        let cmd = slot.async_rp_cmd;
        let clear = frame_clear_values(self.rgb.map(f32::from_bits));
        let info = vk::RenderPassBeginInfo::default()
            .render_pass(self.pass)
            .framebuffer(self.framebuffer)
            .render_area(vk::Rect2D::default().extent(self.extent))
            .clear_values(&clear);
        // No ONE_TIME_SUBMIT. Reuse starts only after the previous submission completes.
        unsafe {
            device.reset_command_pool(slot.async_rp_pool, vk::CommandPoolResetFlags::empty())
                .map_err(|e| format!("reset clear command pool: {e:?}"))?;
            device.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default())
                .map_err(|e| format!("begin clear primary: {e:?}"))?;
            record_wrapped_pass(device, cmd, &info, None);
            device.end_command_buffer(cmd).map_err(|e| format!("end clear: {e:?}"))?;
        }
        slot.clear_command = Some(self);
        Ok(())
    }
}

/// Both the live presentation thread and the offscreen parity path wrap
/// secondary draws here. A clear needs neither a secondary buffer nor any binds.
pub(super) unsafe fn record_wrapped_pass(
    device: &ash::Device,
    cmd: vk::CommandBuffer,
    begin: &vk::RenderPassBeginInfo<'_>,
    draws: Option<vk::CommandBuffer>,
) {
    unsafe {
        if let Some(secondary) = draws {
            device.cmd_begin_render_pass(cmd, begin, vk::SubpassContents::SECONDARY_COMMAND_BUFFERS);
            device.cmd_execute_commands(cmd, &[secondary]);
        } else {
            device.cmd_begin_render_pass(cmd, begin, vk::SubpassContents::INLINE);
        }
        device.cmd_end_render_pass(cmd);
    }
}

impl VkHotFrame<'_> {
    fn sky_empty(&self) -> bool {
        self.sky_backdrop_indices.is_empty() && self.end_sky_indices.is_empty()
            && self.sky_void_indices.is_empty() && self.sky_world_indices.is_empty()
            && self.sun_indices.is_empty() && self.moon_indices.is_empty()
            && self.starfield_indices.is_empty() && self.starfield_static_index_count == 0
            && self.cloud_index_count == 0
    }

    /// The triangle counter covers terrain. Inspect the remaining draws
    /// separately before reusing a hand, sky and HUD command buffer.
    fn foreground_only(&self) -> bool {
        self.visible_tris == 0 && !self.custom_panorama
            && self.post_doll_cmds.is_empty()
            && self.indirect_cmds.is_empty() && self.shadow_indirect_cmds.is_empty()
            && self.solid_slab_draws.is_empty() && self.cutout_slab_draws.is_empty()
            && self.trans_slab_draws.is_empty() && self.greedy_trans_slab_draws.is_empty()
            && self.greedy_solid_slab_draws.is_empty() && self.greedy_solid_far_slab_draws.is_empty()
            && self.greedy_cutout_slab_draws.is_empty() && self.greedy_cutout_far_slab_draws.is_empty()
            && self.crack_indices.is_empty() && self.shadow_indices.is_empty()
            && self.retained_entity_box_count == 0 && self.gpu_box_total_count == 0
            && self.dropped_block_total_count == 0 && self.extruded_draws.is_empty()
            && self.lit_entity_cmds.is_empty() && self.nametag_cmds.is_empty()
            && self.selection_lines.is_none() && self.debug_lines.is_empty()
            && self.gpu_particle_layer_ranges.iter().all(|&(_, count)| count == 0)
            && self.particle_indices.is_empty() && self.particle_sheet_indices.is_empty()
            && self.particle_item_indices.is_empty() && self.particle_explosion_indices.is_empty()
            && self.particle_footstep_indices.is_empty() && self.weather_indices.is_empty()
            && self.snow_indices.is_empty() && self.world_border_indices.is_empty()
            && self.fp_extra_cmds.is_empty() && self.fp_overlay_cmds.is_empty()
            && self.fp_extra_indices.is_empty() && self.fp_overlay_indices.is_empty()
            && self.paper_doll.is_none() && self.gui_3d_book.is_none()
            && self.tex_copies.is_empty() && self.buf_copies.is_empty()
            && self.motion_retention.is_none() && self.hud_blurs.is_empty()
    }
}

fn frame_clear_values([r, g, b]: [f32; 3]) -> [vk::ClearValue; 2] {
    [
        vk::ClearValue {
            color: vk::ClearColorValue { float32: [r, g, b, 1.0] },
        },
        vk::ClearValue {
            depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 },
        },
    ]
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub(super) unsafe fn cmd_draw_slab_indirect_or_direct(
    dev: &ash::Device,
    cmd: vk::CommandBuffer,
    ind_buf: vk::Buffer,
    ind_base: u64,
    byte_off: u64,
    count: u32,
    ind_stride: u32,
    use_mdi: bool,
    max_draw_indirect_count: u32,
    indirect_cmds: &[DrawIndexedIndirectArgs],
) {
    if use_mdi {
        let max_per_call = max_draw_indirect_count.max(1);
        if count <= max_per_call {
            unsafe {
                dev.cmd_draw_indexed_indirect(cmd, ind_buf, ind_base + byte_off, count, ind_stride);
            }
        } else {
            let mut done = 0u32;
            while done < count {
                let batch = (count - done).min(max_per_call);
                let off = ind_base + byte_off + (done as u64) * (ind_stride as u64);
                unsafe {
                    dev.cmd_draw_indexed_indirect(cmd, ind_buf, off, batch, ind_stride);
                }
                done += batch;
            }
        }
    } else {
        let start = (byte_off / ind_stride as u64) as usize;
        for c in &indirect_cmds[start..start + count as usize] {
            unsafe {
                dev.cmd_draw_indexed(
                    cmd,
                    c.index_count,
                    1,
                    c.first_index,
                    c.base_vertex,
                    c.first_instance,
                );
            }
        }
    }
}

impl VkFastRenderer {
    /// Blit a `wgpu`-rendered fallback color texture into the pure `COLOR_ATTACHMENT` swapchain
    /// image via a fullscreen triangle pass and present it.
    #[cold]
    #[inline(never)]
    pub(crate) fn present_fallback_image(
        &mut self,
        fallback_image: vk::Image,
        fallback_view: vk::ImageView,
        fallback_was_copy_src: bool,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        self.invalidate_frame_commands();
        let fallback_ds = self.get_or_create_tex2d_set(VkTexHandle {
            view: fallback_view,
            sampler: VkSamplerKind::NearestClamp,
        })?;
        let fallback_blit_pl = self.pipelines.fallback_blit_pl;
        let p_fallback_blit = self.pipelines.p_fallback_blit;
        if let Some(ref ap) = self.async_present {
            let pre_acquired = if ap.dual_queue {
                unsafe {
                    let _ = self.device.queue_wait_idle(self.queue);
                }
                self.slot_acq_sem = [None; MAX_FRAMES_IN_FLIGHT];
                ap.try_take_acquired(self.active_sc_gen)
                    .map(|a| (a.image_index, a.img_avail_sem))
            } else {
                None
            };
            if let Some(ref tx) = ap.tx {
                let (ack_tx, ack_rx) = std::sync::mpsc::channel();
                tx.send(PresentMsg::PresentFallback {
                    fallback_image,
                    fallback_ds,
                    fallback_blit_pl,
                    p_fallback_blit,
                    fallback_was_copy_src,
                    width,
                    height,
                    pre_acquired,
                    ack: ack_tx,
                })
                .map_err(|_| "async present thread disconnected".to_string())?;
                let (res, new_gen) = ack_rx
                    .recv()
                    .map_err(|_| "async present fallback ack dropped".to_string())?;
                self.active_sc_gen = new_gen;
                return res;
            }
            return Err("async present thread closed".to_string());
        }
        let slot_idx = self.frame_idx % MAX_FRAMES_IN_FLIGHT;
        let cmd_pool = self.frames[slot_idx].cmd_pool;
        let cmd_buf = self.frames[slot_idx].cmd_buf;
        let fence = self.frames[slot_idx].in_flight_fence;
        let img_avail_sem = self.frames[slot_idx].image_available_sem;
        let sc = self
            .swapchain
            .as_mut()
            .ok_or_else(|| "present_fallback_image called without swapchain".to_string())?;
        present_fallback_on_swapchain(
            &self.device,
            self.physical_device,
            &self.mem_props,
            self.queue,
            self.render_pass_present,
            self.color_format,
            sc,
            cmd_pool,
            cmd_buf,
            fence,
            img_avail_sem,
            fallback_image,
            fallback_ds,
            fallback_blit_pl,
            p_fallback_blit,
            fallback_was_copy_src,
            width,
            height,
            None,
        )?;
        self.frame_idx = self.frame_idx.wrapping_add(1);
        self.frame_seq = self.frame_seq.wrapping_add(1);
        Ok(())
    }

    /// Render a complete hot gameplay frame directly via zero-validation `ash` Vulkan.
    ///
    /// When `offscreen_target` is `None`, renders directly to the Vulkan swapchain and presents.
    /// When `Some((vk_image, vk_view))`, renders directly into that offscreen image (headless tests & benchmarks).
    pub(crate) fn render_hot_frame(
        &mut self,
        frame: &VkHotFrame<'_>,
        offscreen_target: Option<(vk::Image, vk::ImageView)>,
    ) -> Result<VkFastTimings, String> {
        let textures = self.prepare_textures(frame)?;
        if !frame.greedy_solid_slab_draws.is_empty()
            || !frame.greedy_solid_far_slab_draws.is_empty()
            || !frame.greedy_cutout_slab_draws.is_empty()
            || !frame.greedy_cutout_far_slab_draws.is_empty()
            || !frame.greedy_trans_slab_draws.is_empty()
        {
            self.prepare_quad_slab_sets(frame.quad_slabs)?;
        }

        let use_dual_queue_present =
            offscreen_target.is_none() && self.async_present.as_ref().is_some_and(|ap| ap.dual_queue);
        let use_async_secondary =
            offscreen_target.is_none() && self.async_present.is_some() && !use_dual_queue_present;
        let menu_focus = frame.menu_focus && self.depth_sampled;
        let world_resolve = frame.anti_aliasing || menu_focus;
        let use_offscreen_secondary = offscreen_target.is_some()
            && self.test_force_secondary_offscreen
            && !(world_resolve && !(self.shader_pack.is_some() && frame.shader_state.is_some()));
        let record_as_secondary = use_async_secondary || use_offscreen_secondary;

        if use_dual_queue_present
            && let Some(ref ap) = self.async_present
            && ap.shared.need_resize.swap(false, Ordering::AcqRel)
        {
            let vsync = ap.shared.vsync_flag.load(Ordering::Relaxed);
            self.resize_inner(frame.width, frame.height, vsync, true);
        }

        if self.device_lost.load(Ordering::Acquire) {
            return Err("VK_ERROR_DEVICE_LOST".to_string());
        }

        let frame_wait_start = Instant::now();
        let t_acq = frame_wait_start;
        let mut recovery_guard = FrameSlotRecoveryGuard {
            free_slot_tx: None,
            return_slot: None,
            present_tx: None,
            cancel_dual: None,
        };
        let slot_idx = if let Some(ref ap) = self.async_present
            && use_async_secondary
        {
            let idx = ap
                .free_slot_rx
                .recv_timeout(std::time::Duration::from_secs(2))
                .map_err(|e| format!("async present free_slot_rx wait failed: {e:?}"))?;
            recovery_guard.free_slot_tx = Some(ap.free_slot_tx.clone());
            recovery_guard.return_slot = Some(idx);
            idx
        } else {
            self.frame_idx % MAX_FRAMES_IN_FLIGHT
        };
        let slot_ns = if use_async_secondary { t_acq.elapsed().as_nanos() as u64 } else { 0 };
        let fence = self.frames[slot_idx].in_flight_fence;
        let img_avail_sem = self.frames[slot_idx].image_available_sem;

        // 1. Wait for this frame-in-flight slot ONLY if its fence was armed by a prior submit
        //    (bounded 2s wait so an unsubmitted fence or GPU TDR can NEVER deadlock!).
        if self.slot_fence_pending[slot_idx].load(Ordering::Acquire) {
            wait_fence_safe(&self.device, fence, &self.device_lost)?;
            self.slot_fence_pending[slot_idx].store(false, Ordering::Release);
        }
        let fence_ns = (t_acq.elapsed().as_nanos() as u64).saturating_sub(slot_ns);
        self.consume_hiz_feedback(slot_idx);
        let retired_acq_sem = if use_dual_queue_present {
            self.slot_acq_sem[slot_idx].take()
        } else {
            None
        };
        let mut dual_queue_acq: Option<AcquiredSwapchainImage> = None;
        let mut image_wait_ns = 0;
        if use_dual_queue_present
            && let Some(ref ap) = self.async_present
            && let Some(ref arx) = ap.acquired_rx
        {
            let start = Instant::now();
            loop {
                let acq = arx
                    .recv_timeout(std::time::Duration::from_secs(2))
                    .map_err(|e| format!("dual-queue acquired_rx wait failed: {e:?}"))?;
                if acq.sc_gen < self.active_sc_gen {
                    continue;
                }
                if self.device_lost.load(Ordering::Acquire) {
                    return Err("VK_ERROR_DEVICE_LOST".to_string());
                }
                image_wait_ns = start.elapsed().as_nanos() as u64;
                if acq.image_index == u32::MAX || acq.extent.width == 0 || acq.extent.height == 0 {
                    let vsync = ap.shared.vsync_flag.load(Ordering::Relaxed);
                    self.resize_inner(frame.width, frame.height, vsync, true);
                    return Ok(VkFastTimings {
                        slot_ns,
                        fence_ns,
                        image_wait_ns,
                        handoff_ns: 0,
                        reused_foreground: false,
                        wait_ns: t_acq.elapsed().as_nanos() as u64,
                        upload_ns: 0,
                        acquire_ns: 0,
                        encode_submit_ns: 0,
                        present_ns: 0,
                    });
                }
                recovery_guard.present_tx = ap.tx.clone();
                recovery_guard.cancel_dual = Some((retired_acq_sem, acq.sc_gen));
                dual_queue_acq = Some(acq);
                break;
            }
        }
        let wait_ns = t_acq.elapsed().as_nanos() as u64;

        let shader_active = self.shader_pack.is_some() && frame.shader_state.is_some();
        let (want_hiz, hiz_can_cull) = self.plan_hiz(frame);
        let want_rp_hiz = want_hiz && !shader_active;
        let cur_cam = frame.camera_uniform.camera_pos;

        // 2. Write all per-frame dynamic data directly into persistently mapped GPU linear ring.
        let t_upl = Instant::now();
        let ui_ubo_off = (slot_idx as u64) * self.ui_uniform_stride;
        unsafe {
            std::ptr::copy_nonoverlapping(
                bytemuck::bytes_of(&frame.ui_uniform).as_ptr(),
                self.ui_uniform_ring.active_mapped_ptr().add(ui_ubo_off as usize),
                std::mem::size_of::<UiUniforms>(),
            );
        }

        self.reserve_frame_arena(slot_idx, frame)?;

        let ubo_align = self.min_ubo_align;
        let ssbo_align = self.min_ssbo_align;
        let slot = &mut self.frames[slot_idx];
        // The slot fence has retired. Invalidate before any new writes so a
        // skipped draw or failed allocation cannot leave a stale range valid.
        let previous_terrain = slot.arena.terrain_upload.take();
        let previous_ui = slot.arena.ui_upload.take();
        slot.arena.reset();
        let arena = &mut slot.arena;

        let cam_off = arena.alloc_pod(&frame.camera_uniform, ubo_align).ok_or_else(arena_full)?.1 as u32;
        let star_cam_off = frame
            .star_camera_uniform
            .as_ref()
            .map(|u| arena.alloc_pod(u, ubo_align).map(|(_, off)| off as u32).ok_or_else(arena_full)).transpose()?;
        let cloud_cam_off = frame
            .cloud_camera_uniform
            .as_ref()
            .map(|u| arena.alloc_pod(u, ubo_align).map(|(_, off)| off as u32).ok_or_else(arena_full)).transpose()?;
        let fp_cam_off = frame
            .fp_camera_uniform
            .as_ref()
            .map(|u| arena.alloc_pod(u, ubo_align).map(|(_, off)| off as u32).ok_or_else(arena_full)).transpose()?;
        let fp_ov_cam_off = frame
            .fp_overlay_camera_uniform
            .as_ref()
            .map(|u| arena.alloc_pod(u, ubo_align).map(|(_, off)| off as u32).ok_or_else(arena_full)).transpose()?;

        let indirect_loc = arena.alloc_terrain_commands(
            frame, ssbo_align, previous_terrain, want_hiz || shader_active,
        )?;
        let mut hiz_compact_info: Option<(vk::Buffer, u64, vk::Buffer, u64)> = None;
        let mut hiz_job = if want_hiz
            && let Some((ind_buf, ind_off)) = indirect_loc
        {
            let CompactPlan {
                ranges: compact_ranges,
                len: compact_num_ranges,
                commands: compact_copy_cmds,
            } = if hiz_can_cull && self.device_supports_mdi_count && frame.supports_mdi && self.device_supports_mdi {
                CompactPlan::build(compact_groups(frame, shader_active), self.max_draw_indirect_count)
            } else {
                CompactPlan::default()
            };
            let init_ubo = crate::hiz::HizCullUniform {
                prev_view_proj: self.hiz_prev_vp,
                hiz_info: [0, 0, 1, frame.indirect_cmds.len() as u32],
                flags: [0, 0, compact_num_ranges, 0],
                ranges: compact_ranges,
            };
            let (ubo_buf, ubo_off, ubo_ptr) = arena
                .alloc_bytes_with_ptr(bytemuck::bytes_of(&init_ubo), ubo_align).ok_or_else(arena_full)?;
            // The first valid depth frame only builds the pyramid. record_cull
            // returns before binding descriptors until history is available.
            let bounds_off = if hiz_can_cull {
                arena.alloc_slice(frame.indirect_bounds, ssbo_align).ok_or_else(arena_full)?.1
            } else {
                0
            };
            let (dst_cmds_buf, dst_cmds_off, counts_buf, counts_off, final_ranges) =
                if compact_num_ranges > 0 && compact_copy_cmds > 0 {
                    if compact_copy_cmds as usize > frame.indirect_cmds.len() {
                        return Err("Hi-Z compact range exceeds the indirect stream".into());
                    }
                    let (db, doff) = arena.alloc_uninit(
                        u64::from(compact_copy_cmds) * size_of::<DrawIndexedIndirectArgs>() as u64,
                        ssbo_align,
                    ).ok_or_else(arena_full)?;
                    let (cb, coff) = arena.alloc_bytes(
                        &[0u8; crate::hiz::MAX_HIZ_COMPACT_RANGES * 4],
                        ssbo_align,
                    ).ok_or_else(arena_full)?;
                    hiz_compact_info = Some((db, doff, cb, coff));
                    (db, doff, cb, coff, compact_num_ranges)
                } else {
                    (vk::Buffer::null(), 0, vk::Buffer::null(), 0, 0)
                };
            Some(crate::hiz::HizFrameJob {
                slot_idx,
                enable_cull: hiz_can_cull,
                terrain_depth: None,
                prev_has_fp_pass: self.hiz_prev_has_fp_pass,
                prev_view_proj: self.hiz_prev_vp,
                ubo_buf,
                ubo_off,
                ubo_ptr,
                bounds_off,
                cmds_buf: ind_buf,
                cmds_off: ind_off,
                cmd_count: frame.indirect_cmds.len() as u32,
                dst_cmds_buf,
                dst_cmds_off,
                counts_buf,
                counts_off,
                compact_num_ranges: final_ranges,
                compact_copy_cmds,
                compact_ranges,
            })
        } else {
            None
        };
        // FXAA and scaled worlds consume the job in the world pass. Retain the
        // feedback separately so the next frame uses the camera that built depth.
        let hiz_feedback = hiz_job.as_ref().map(|hj| (frame.visible_tris, hj.enable_cull));
        let hiz_cmds_loc_for_frame = hiz_job.as_ref().map(|hj| (slot_idx, hj.cmds_off, hj.cmd_count as usize));
        let shadow_indirect_loc =
            if self.shader_pack.is_some() && !frame.shadow_indirect_cmds.is_empty() {
                Some(arena.alloc_slice(frame.shadow_indirect_cmds, 16).ok_or_else(arena_full)?)
            } else {
                None
            };
        let entity_light_base = if !frame.entity_light_bytes.is_empty() {
            arena
                .alloc_bytes(frame.entity_light_bytes, ubo_align.max(frame.entity_light_stride as u64))
                .ok_or_else(arena_full)?
                .1 as u32
        } else {
            0
        };
        let glint_item_off = frame
            .glint_item_uniform
            .as_ref()
            .map(|b| arena.alloc_bytes(b, ubo_align).map(|(_, off)| off as u32).ok_or_else(arena_full)).transpose()?;
        let glint_world_off = frame
            .glint_world_item_uniform
            .as_ref()
            .map(|b| arena.alloc_bytes(b, ubo_align).map(|(_, off)| off as u32).ok_or_else(arena_full)).transpose()?;
        let glint_armor_off = frame
            .glint_armor_uniform
            .as_ref()
            .map(|b| arena.alloc_bytes(b, ubo_align).map(|(_, off)| off as u32).ok_or_else(arena_full)).transpose()?;
        let glint_pd_armor_off = frame
            .glint_paper_doll_armor_uniform
            .as_ref()
            .map(|b| arena.alloc_bytes(b, ubo_align).map(|(_, off)| off as u32).ok_or_else(arena_full)).transpose()?;
        let pd_cam_off = frame
            .paper_doll
            .as_ref()
            .map(|pd| arena.alloc_pod(&pd.camera_uniform, ubo_align).map(|(_, off)| off as u32).ok_or_else(arena_full)).transpose()?;
        let book_cam_off = frame
            .gui_3d_book
            .as_ref()
            .map(|bk| arena.alloc_pod(&bk.camera_uniform, ubo_align).map(|(_, off)| off as u32).ok_or_else(arena_full)).transpose()?;
        let has_gpu_particles = frame.gpu_particle_globals.is_some()
            && frame.gpu_particle_layer_ranges.iter().any(|&(_, c)| c > 0);
        let particle_inst_glob_off = if has_gpu_particles {
            frame
                .gpu_particle_globals
                .as_ref()
                .map(|g| arena.alloc_pod(g, ubo_align).map(|(_, off)| off as u32).ok_or_else(arena_full)).transpose()?
        } else {
            None
        };

        let mut shader_box_off: Option<u64> = None;
        self.shader_opaque_box_runs.clear();
        self.shader_trans_box_runs.clear();
        let entity_box_off = if frame.gpu_box_total_count > 0 {
            if shader_active {
                // O(N) direct-indexed LUT counting sort bucketing `GpuEntityBoxInstance`s by
                // `(resolved_layer, has_hurt_overlay)` in a single decode pass (0 linear scans!).
                self.shader_box_scratch.clear();
                let bucket_group = |slices: &[(&[GpuEntityBoxInstance], &[u32])],
                                    scratch: &mut Vec<GpuEntityBoxInstance>,
                                    buckets: &mut Vec<((u32, bool), u32, u32)>,
                                    lut: &mut Vec<u16>,
                                    keys_buf: &mut Vec<u16>,
                                    runs: &mut Vec<(u32, bool, u32, u32)>| {
                    let total: usize = slices.iter().map(|(s, _)| s.len()).sum();
                    if total == 0 {
                        return;
                    }
                    buckets.clear();
                    keys_buf.clear();
                    keys_buf.reserve(total);
                    for &(s, resolved_layers) in slices {
                        for b in s {
                            let raw_layer = b.tex_layer();
                            let layer = if (raw_layer & crate::entity_box_layers::SKIN_KEY_FLAG) != 0
                            {
                                let idx = (raw_layer & crate::entity_box_layers::SKIN_INDEX_MASK)
                                    as usize;
                                let fallback = if (raw_layer
                                    & crate::entity_box_layers::SKIN_FALLBACK_ALEX_FLAG)
                                    != 0
                                {
                                    crate::entity_box_layers::ALEX
                                } else {
                                    crate::entity_box_layers::STEVE
                                };
                                resolved_layers
                                    .get(idx)
                                    .copied()
                                    .filter(|&l| l != u32::MAX)
                                    .unwrap_or(fallback)
                            } else {
                                raw_layer
                            };
                            let is_hurt = b.overlay_rgba8 != 0;
                            let slot = ((layer as usize) << 1) | usize::from(is_hurt);
                            let b_idx = if slot < 4096 {
                                if slot >= lut.len() {
                                    lut.resize((slot + 1).next_power_of_two().min(4096), u16::MAX);
                                }
                                let existing = lut[slot];
                                if existing != u16::MAX {
                                    buckets[existing as usize].1 += 1;
                                    existing
                                } else {
                                    let ni = buckets.len() as u16;
                                    lut[slot] = ni;
                                    buckets.push(((layer, is_hurt), 1, 0));
                                    ni
                                }
                            } else if let Some(pos) = buckets.iter().position(|e| e.0 == (layer, is_hurt)) {
                                buckets[pos].1 += 1;
                                pos as u16
                            } else {
                                let ni = buckets.len() as u16;
                                buckets.push(((layer, is_hurt), 1, 0));
                                ni
                            };
                            keys_buf.push(b_idx);
                        }
                    }
                    let base = scratch.len();
                    let mut cursor = base as u32;
                    for entry in buckets.iter_mut() {
                        let slot = ((entry.0.0 as usize) << 1) | usize::from(entry.0.1);
                        if slot < lut.len() {
                            lut[slot] = u16::MAX;
                        }
                        let first = cursor;
                        let cnt = entry.1;
                        entry.2 = first;
                        runs.push((entry.0.0, entry.0.1, first, cnt));
                        cursor += cnt;
                    }
                    let new_len = cursor as usize;
                    scratch.reserve(new_len - base);
                    // SAFETY: Every index in `base..new_len` is written exactly once below because
                    // the sum of `entry.1` counts equals `total == new_len - base`.
                    unsafe {
                        let out_ptr = scratch.as_mut_ptr();
                        let mut ki = 0usize;
                        for &(s, _) in slices {
                            for b in s {
                                let b_idx = *keys_buf.get_unchecked(ki) as usize;
                                ki += 1;
                                let entry = buckets.get_unchecked_mut(b_idx);
                                let dst_i = entry.2 as usize;
                                entry.2 += 1;
                                out_ptr.add(dst_i).write(*b);
                            }
                        }
                        scratch.set_len(new_len);
                    }
                };
                bucket_group(
                    &[
                        (frame.entity_boxes, frame.entity_box_resolved_layers),
                        (frame.entity_boxes_glint, &[]),
                    ],
                    &mut self.shader_box_scratch,
                    &mut self.shader_box_buckets,
                    &mut self.shader_box_lut,
                    &mut self.shader_box_keys,
                    &mut self.shader_opaque_box_runs,
                );
                bucket_group(
                    &[(
                        frame.entity_boxes_translucent,
                        frame.entity_box_resolved_layers,
                    )],
                    &mut self.shader_box_scratch,
                    &mut self.shader_box_buckets,
                    &mut self.shader_box_lut,
                    &mut self.shader_box_keys,
                    &mut self.shader_trans_box_runs,
                );
                if !self.shader_box_scratch.is_empty() {
                    shader_box_off = Some(arena.alloc_slice(&self.shader_box_scratch, 16).ok_or_else(arena_full)?.1);
                }
                None
            } else {
                let off = if !frame.entity_box_resolved_layers.is_empty() {
                    arena
                        .alloc_entity_boxes_resolved(
                            [
                                frame.entity_boxes,
                                frame.entity_boxes_glint,
                                frame.entity_boxes_translucent,
                            ],
                            frame.entity_box_resolved_layers,
                            ssbo_align,
                        )
                        .ok_or_else(arena_full)? as u32
                } else {
                    let o = arena.alloc_slice(frame.entity_boxes, ssbo_align).ok_or_else(arena_full)?.1 as u32;
                    if !frame.entity_boxes_glint.is_empty() {
                        arena.append_packed_slice(frame.entity_boxes_glint).ok_or_else(arena_full)?;
                    }
                    if !frame.entity_boxes_translucent.is_empty() {
                        arena
                            .append_packed_slice(frame.entity_boxes_translucent)
                            .ok_or_else(arena_full)?;
                    }
                    o
                };
                Some(off)
            }
        } else {
            None
        };
        let dropped_block_offs = if frame.dropped_block_total_count > 0
            && !frame.dropped_block_uvs.is_empty()
        {
            let inst_off = arena.alloc_slice(frame.dropped_blocks, ssbo_align).ok_or_else(arena_full)?.1 as u32;
            if !frame.dropped_blocks_glint.is_empty() {
                arena
                    .append_packed_slice(frame.dropped_blocks_glint)
                    .ok_or_else(arena_full)?;
            }
            let uv_off = arena.alloc_slice(frame.dropped_block_uvs, ssbo_align).ok_or_else(arena_full)?.1 as u32;
            Some((inst_off, uv_off))
        } else {
            None
        };
        let extruded_inst_off = if !frame.extruded_draws.is_empty() && !frame.extruded_instances.is_empty() {
            Some(arena.alloc_slice(frame.extruded_instances, ssbo_align).ok_or_else(arena_full)?.1 as u32)
        } else {
            None
        };
        let nametag_dyn_offs = if let Some(ref ng) = frame.nametag_globals
            && !frame.nametag_anchors.is_empty()
            && !frame.nametag_cmds.is_empty()
        {
            let g_off = arena.alloc_pod(ng, ubo_align).ok_or_else(arena_full)?.1 as u32;
            let a_off = arena.alloc_slice(frame.nametag_anchors, ssbo_align).ok_or_else(arena_full)?.1 as u32;
            Some((g_off, a_off))
        } else {
            None
        };

        // Geometry is allocated in submission order.
        let end_sky_vi = arena.alloc_mesh(frame.end_sky_verts, frame.end_sky_indices)?;
        let sky_backdrop_vi = arena.alloc_mesh(frame.sky_backdrop_verts, frame.sky_backdrop_indices)?;
        let sun_vi = arena.alloc_mesh(frame.sun_verts, frame.sun_indices)?;
        let moon_vi = arena.alloc_mesh(frame.moon_verts, frame.moon_indices)?;
        let starfield_vi = arena.alloc_mesh(frame.starfield_verts, frame.starfield_indices)?;
        let sky_void_vi = arena.alloc_mesh(frame.sky_void_verts, frame.sky_void_indices)?;
        let sky_world_vi = arena.alloc_mesh(frame.sky_world_verts, frame.sky_world_indices)?;
        let crack_vi = arena.alloc_mesh(frame.crack_verts, frame.crack_indices)?;
        let crack_particle_vi = if self.shader_pack.is_some()
            && frame.shader_state.is_some()
            && !frame.crack_verts.is_empty()
            && !frame.crack_indices.is_empty()
        {
            let pverts: Vec<ParticleVertex> = frame
                .crack_verts
                .iter()
                .map(|v| ParticleVertex {
                    pos: v.pos,
                    uv: v.uv,
                    color: [1.0, 1.0, 1.0, 0.75],
                })
                .collect();
            arena.alloc_mesh(&pverts, frame.crack_indices)?
        } else {
            None
        };
        let lit_vi = if frame.lit_entity_total_verts > 0 && frame.lit_entity_total_indices > 0 {
            Some(arena.alloc_lit_entity_stream(
                frame.lit_entity_batches,
                frame.lit_entity_stream_plan,
                frame.lit_entity_total_verts,
                frame.lit_entity_total_indices,
            ).ok_or_else(arena_full)?)
        } else {
            None
        };
        let has_retained_lit = frame.lit_entity_cmds.iter().any(|c| c.is_retained);
        let retained_lit_vi = if has_retained_lit {
            let vb = self.retained_lit_vbuf.active_buffer();
            let ib = self.retained_lit_ibuf.active_buffer();
            if vb != vk::Buffer::null() && ib != vk::Buffer::null() {
                Some(((vb, 0u64), (ib, 0u64)))
            } else {
                None
            }
        } else {
            None
        };
        let cloud_dyn_vi = if !frame.cloud_uses_gpu_cache {
            arena.alloc_mesh(frame.cloud_dynamic_verts, frame.cloud_dynamic_indices)?
        } else {
            None
        };
        let particle_vi = arena.alloc_mesh(frame.particle_verts, frame.particle_indices)?;
        let particle_sheet_vi = arena.alloc_mesh(frame.particle_sheet_verts, frame.particle_sheet_indices)?;
        let particle_item_vi = arena.alloc_mesh(frame.particle_item_verts, frame.particle_item_indices)?;
        let particle_explosion_vi = arena.alloc_mesh(frame.particle_explosion_verts, frame.particle_explosion_indices)?;
        let particle_footstep_vi = arena.alloc_mesh(frame.particle_footstep_verts, frame.particle_footstep_indices)?;
        let shadow_vi = arena.alloc_mesh(frame.shadow_verts, frame.shadow_indices)?;
        let weather_vi = arena.alloc_mesh(frame.weather_verts, frame.weather_indices)?;
        let snow_vi = arena.alloc_mesh(frame.snow_verts, frame.snow_indices)?;
        let world_border_vi = arena.alloc_mesh(frame.world_border_verts, frame.world_border_indices)?;
        let sel_line_v = frame
            .selection_lines
            .map(|s| arena.alloc_slice(s, 16).ok_or_else(arena_full)).transpose()?;
        let debug_line_v = if !frame.debug_lines.is_empty() {
            Some(arena.alloc_slice(frame.debug_lines, 16).ok_or_else(arena_full)?)
        } else {
            None
        };
        let fp_vi = arena.alloc_mesh(frame.fp_verts, frame.fp_indices)?;
        let fp_extra_vi = arena.alloc_mesh(frame.fp_extra_verts, frame.fp_extra_indices)?;
        let fp_overlay_vi = arena.alloc_mesh(frame.fp_overlay_verts, frame.fp_overlay_indices)?;
        let pre_hud_dyn_vi = arena.alloc_mesh(frame.pre_hud_dynamic_verts, frame.pre_hud_dynamic_indices)?;
        let ui_dyn_vi = arena.alloc_ui(frame, previous_ui)?;
        let pd_vi = if let Some(pd) = &frame.paper_doll {
            arena.alloc_mesh(pd.verts, pd.indices)?
        } else { None };
        let book_vi = if let Some(bk) = &frame.gui_3d_book {
            arena.alloc_mesh(bk.verts, bk.indices)?
        } else { None };
        let post_doll_vi = arena.alloc_mesh(frame.post_doll_verts, frame.post_doll_indices)?;
        // A flipbook tile may feed both the 2D and the array atlas. Stage the
        // original bytes once and let both copy commands reference the same offset.
        let mut recorded_tex_copies = Vec::with_capacity(frame.tex_copies.len());
        if !frame.tex_copies.is_empty() {
            let (src_buf, base) = arena.alloc_bytes(frame.tex_copy_staging, 16).ok_or_else(arena_full)?;
            for c in frame.tex_copies {
                if (c.byte_offset | c.byte_len) & 3 != 0
                    || u64::from(c.width) * u64::from(c.height) != (c.byte_len / 4) as u64
                {
                    return Err("Vulkan RGBA copy size mismatch".into());
                }
                let src_off = staging_offset(base, frame.tex_copy_staging.len(), c.byte_offset, c.byte_len)?;
                recorded_tex_copies.push(VkRecordedTexCopy {
                    src_buf, src_off, dst_image: c.dst_image, mip_level: c.mip_level,
                    base_array_layer: c.base_array_layer, x: c.x, y: c.y,
                    width: c.width, height: c.height,
                });
            }
            recorded_tex_copies.sort_by_key(|c| (c.dst_image, c.base_array_layer, c.mip_level));
        }
        let mut recorded_buf_copies = Vec::with_capacity(frame.buf_copies.len());
        if !frame.buf_copies.is_empty() {
            let (src_buf, base) = arena.alloc_bytes(frame.buf_copy_staging, 16).ok_or_else(arena_full)?;
            for c in frame.buf_copies {
                let src_off = staging_offset(base, frame.buf_copy_staging.len(), c.byte_offset, c.byte_len)?;
                recorded_buf_copies.push(VkRecordedBufCopy {
                    src_buf, src_off, dst_buf: c.dst_buf, dst_off: c.dst_off, size: c.byte_len as u64,
                });
            }
        }
        let upload_ns = t_upl.elapsed().as_nanos() as u64;

        // Finish fallible uploads before acquiring a synchronous swapchain image.
        // On error the recovery guard cancels a dual-queue acquire or returns the async slot.
        let t_acq = Instant::now();
        // Acquire swapchain image (sync windowed), consume pre-acquired image (Dual-Queue),
        // read cached extent (single-queue async secondary), or prepare offscreen framebuffer.
        let (render_pass, framebuffer, active_depth_view, extent, swapchain_present, acquire_ns) =
            if let Some((off_img, off_view)) = offscreen_target {
                let fb = self.ensure_offscreen_target(off_img, off_view, frame.width, frame.height)?;
                let dv = self
                    .offscreen
                    .as_ref()
                    .map(|o| o.depth_view)
                    .unwrap_or(vk::ImageView::null());
                (
                    if want_rp_hiz {
                        self.render_pass_offscreen_hiz
                    } else {
                        self.render_pass_offscreen
                    },
                    fb,
                    dv,
                    vk::Extent2D {
                        width: frame.width.max(1),
                        height: frame.height.max(1),
                    },
                    None,
                    t_acq.elapsed().as_nanos() as u64,
                )
            } else if let Some(acq) = dual_queue_acq {
                let acq_ns = self
                    .async_present
                    .as_ref()
                    .map(|ap| ap.shared.last_acquire_ns.load(Ordering::Relaxed))
                    .unwrap_or(0);
                (
                    if want_rp_hiz {
                        self.render_pass_present_hiz
                    } else {
                        self.render_pass_present
                    },
                    acq.framebuffer,
                    acq.depth_view,
                    acq.extent,
                    None,
                    acq_ns,
                )
            } else if let Some(ref ap) = self.async_present {
                let ext = unpack_extent_u64(ap.shared.swapchain_extent_wh.load(Ordering::Acquire));
                if ext.width == 0 || ext.height == 0 {
                    // FrameSlotRecoveryGuard returns the unsubmitted slot.
                    return Ok(VkFastTimings {
                        slot_ns,
                        fence_ns,
                        image_wait_ns,
                        handoff_ns: 0,
                        reused_foreground: false,
                        wait_ns,
                        upload_ns,
                        acquire_ns: 0,
                        encode_submit_ns: 0,
                        present_ns: 0,
                    });
                }
                (
                    if want_rp_hiz {
                        self.render_pass_present_hiz
                    } else {
                        self.render_pass_present
                    },
                    vk::Framebuffer::null(),
                    vk::ImageView::null(),
                    ext,
                    None,
                    ap.shared.last_acquire_ns.load(Ordering::Relaxed),
                )
            } else {
                let sc = self
                    .swapchain
                    .as_ref()
                    .ok_or_else(|| "no swapchain configured".to_string())?;
                let acq = unsafe {
                    sc.swapchain_loader.acquire_next_image(
                        sc.swapchain,
                        u64::MAX,
                        img_avail_sem,
                        vk::Fence::null(),
                    )
                };
                let image_index = match acq {
                    Ok((idx, _suboptimal)) => idx,
                    Err(vk::Result::ERROR_OUT_OF_DATE_KHR)
                    | Err(vk::Result::ERROR_FULL_SCREEN_EXCLUSIVE_MODE_LOST_EXT) => {
                        let vsync = sc.vsync;
                        if matches!(acq, Err(vk::Result::ERROR_FULL_SCREEN_EXCLUSIVE_MODE_LOST_EXT))
                            && let Some(ref mut sc_mut) = self.swapchain
                        {
                            sc_mut.fse_acquired = false;
                            sc_mut.fse_desired = false;
                            sc_mut.fse_retry_on_resize = false;
                        }
                        self.resize_inner(frame.width, frame.height, vsync, true);
                        return Ok(VkFastTimings {
                            slot_ns,
                            fence_ns,
                            image_wait_ns,
                            handoff_ns: 0,
                            reused_foreground: false,
                            wait_ns,
                            upload_ns,
                            acquire_ns: t_acq.elapsed().as_nanos() as u64,
                            encode_submit_ns: 0,
                            present_ns: 0,
                        });
                    }
                    Err(e) => return Err(format!("acquire_next_image: {e:?}")),
                };
                if (image_index as usize) >= sc.framebuffers.len()
                    || (image_index as usize) >= sc.render_finished_sems.len()
                {
                    let vsync = sc.vsync;
                    self.resize_inner(frame.width, frame.height, vsync, true);
                    return Ok(VkFastTimings {
                        slot_ns,
                        fence_ns,
                        image_wait_ns,
                        handoff_ns: 0,
                        reused_foreground: false,
                        wait_ns,
                        upload_ns,
                        acquire_ns: t_acq.elapsed().as_nanos() as u64,
                        encode_submit_ns: 0,
                        present_ns: 0,
                    });
                }
                (
                    if want_rp_hiz {
                        self.render_pass_present_hiz
                    } else {
                        self.render_pass_present
                    },
                    sc.framebuffers[image_index as usize],
                    sc.depth_views[image_index as usize],
                    sc.extent,
                    Some((
                        sc.swapchain,
                        sc.swapchain_loader.clone(),
                        image_index,
                        sc.render_finished_sems[image_index as usize],
                    )),
                    t_acq.elapsed().as_nanos() as u64,
                )
            };

        let slot = &self.frames[slot_idx];
        // 3. Record ONE zero-validation raw Vulkan RenderPass (Primary OR Secondary CmdBuf),
        //    OR execute the multi-pass OptiFine/Iris shaderpack pipeline when Shaders: ON!
        let t_enc = Instant::now();
        let primary_cmd = slot.cmd_buf;
        let primary_pool = slot.cmd_pool;
        let sec_cmd = slot.secondary_cmd_buf;
        let sec_pool = slot.secondary_cmd_pool;
        // HUD blur samples normalized UVs. Keep screen-space scissors in native
        // pixels and only convert its sample radius to source texels.
        let hud_only = !menu_focus && frame.anti_aliasing && !frame.hud_blurs.is_empty()
            && frame.motion_retention.is_none()
            && frame.world_blur == crate::post_process::gui_blur(frame.world_blur, 0);
        let mut world_extent = extent;
        if frame.fullscreen_gameplay && offscreen_target.is_none() && !shader_active
            && (!world_resolve || hud_only)
        {
            let (width, height) = super::fullscreen::world_size(extent.width, extent.height);
            world_extent = vk::Extent2D { width, height };
        }
        let scaled = world_extent != extent;
        self.last_world_size = (world_extent.width, world_extent.height);
        let aa_active = scaled || (world_resolve && !shader_active && extent.width > 0 && extent.height > 0);
        let mut cmd = if aa_active {
            primary_cmd
        } else if record_as_secondary {
            sec_cmd
        } else {
            primary_cmd
        };
        let camera_set = slot.camera_set;
        let entity_light_set = slot.entity_light_set;
        let glint_set = slot.glint_set;
        let entity_box_set = slot.entity_box_set;
        let dropped_block_set = slot.dropped_block_set;
        let nametag_set = slot.nametag_set;

        let w_f = extent.width as f32;
        let h_f = extent.height as f32;
        let has_fp_pass = fp_vi.is_some() || fp_extra_vi.is_some() || fp_overlay_vi.is_some();

        if let Some(job) = &mut hiz_job
            && !shader_active
        {
            job.terrain_depth = frame.terrain_depth_key(has_fp_pass, aa_active);
        }
        let world_area = vk::Rect2D { offset: vk::Offset2D::default(), extent: world_extent };
        let vp_world = vk::Viewport {
            x: 0.0,
            y: world_extent.height as f32,
            width: world_extent.width as f32,
            height: -(world_extent.height as f32), // Vulkan 1.1 Maintenance1 negative height matches wgpu-hal 1:1!
            min_depth: if has_fp_pass { 0.05 } else { 0.0 },
            max_depth: 1.0,
        };
        let vp_fp = vk::Viewport {
            x: 0.0,
            y: h_f,
            width: w_f,
            height: -h_f,
            min_depth: 0.0,
            max_depth: 0.049,
        };
        let vp_full = vk::Viewport {
            x: 0.0,
            y: h_f,
            width: w_f,
            height: -h_f,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let scissor = vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent,
        };

        let mut shader_pre_cmd: Option<vk::CommandBuffer> = None;
        let mut async_resolve_rp: Option<vk::RenderPass> = None;
        let mut shader_final_bind: Option<(
            u32,
            vk::DescriptorSet,
            vk::Pipeline,
            vk::PipelineLayout,
            vk::DescriptorSet,
        )> = None;
        let mut sp_hiz_vp: Option<[[f32; 4]; 4]> = None;

        if self.shader_pack.is_some() && frame.shader_state.is_some() {
            // Ensure shaderpack screen targets & `final` pipeline match live viewport/render-pass.
            let need_sp_resize = self
                .shader_pack
                .as_ref()
                .is_some_and(|sp| sp.needs_resize(extent.width, extent.height, render_pass));
            if need_sp_resize {
                self.wait_idle();
                if let Some(ref mut sp) = self.shader_pack
                    && let Err(e) = sp.resize(extent.width, extent.height, render_pass)
                {
                    log::warn!("shaderpack resize failed: {e}");
                }
            }
        }

        let mut aa_target_handles: Option<(vk::Framebuffer, vk::ImageView, vk::DescriptorSet)> = None;
        // Rotate independently of presentation slots, which may repeat or arrive
        // out of order. Each world target doubles as the next frame's history.
        let trails = frame.motion_retention.filter(|_| aa_active && !scaled && !menu_focus);
        let mut previous_world = None;
        let mut aa_slot = slot_idx;
        if let Some(weight) = trails {
            let first = super::MAX_FRAMES_IN_FLIGHT;
            if self.world_aa[first..].iter().flatten().any(|t|
                t.width != extent.width || t.height != extent.height)
            {
                self.wait_idle();
                self.trail_slot = None;
                for index in first..first + 2 {
                    self.ensure_world_aa_target(index, extent)?;
                }
            }
            aa_slot = if self.trail_slot == Some(first) { first + 1 } else { first };
            if let Some(prev) = self.trail_slot && weight > 0. {
                let packed = crate::post_process::pack_phosphor(weight);
                previous_world = Some((self.world_aa[prev].as_ref().unwrap().ds, packed));
            }
        }
        if aa_active {
            aa_target_handles = Some(self.ensure_world_aa_target(aa_slot, world_extent)?);
        }
        self.trail_slot = trails.map(|_| aa_slot);

        #[cfg(test)]
        let gpu_prof_active = self.gpu_prof_enabled
            && self.gpu_prof_pool != vk::QueryPool::null()
            && !record_as_secondary
            && !aa_active;
        #[cfg(test)]
        let gpu_prof_qbase = (slot_idx as u32) * 32;

        #[cfg(not(test))]
        let gpu_prof_active = false;
        let foreground = !aa_active && !shader_active && !gpu_prof_active
            && !want_hiz && hiz_job.is_none() && frame.foreground_only();
        #[cfg(test)]
        let foreground = foreground && self.force_full_record != Some(true);
        let skip_world = foreground && frame.sky_empty();
        let clear_only = skip_world && frame.fp_indices.is_empty()
            && frame.hud_static_cmds.is_empty() && frame.pre_hud_cmds.is_empty()
            && frame.ui_cmds.is_empty();

        // The presentation worker owns the primary pass. Keep the secondary
        // reusable only when its full draw list and GPU bindings are identical.
        let eligible = record_as_secondary && foreground && !clear_only
            && !frame.fp_glint && !crate::post_process::has_gui_blur(frame.world_blur)
            && frame.pre_hud_cmds.len() + frame.hud_static_cmds.len() + frame.ui_cmds.len() <= 32;
        let live_trial = eligible && use_async_secondary;
        #[cfg(test)]
        let live_trial = live_trial && self.force_full_record.is_none();
        let use_cache = eligible && (!live_trial || self.foreground_policy.select(extent, !skip_world, has_fp_pass));
        let bindings = use_cache.then(|| super::foreground::Bindings {
                sky: (!skip_world).then(|| super::foreground::Sky {
                    camera: cam_off,
                    meshes: [
                        (end_sky_vi, frame.end_sky_indices.len()),
                        (sky_backdrop_vi, frame.sky_backdrop_indices.len()),
                        (sun_vi, frame.sun_indices.len()),
                        (moon_vi, frame.moon_indices.len()),
                        (starfield_vi, frame.starfield_indices.len()),
                        (sky_void_vi, frame.sky_void_indices.len()),
                        (sky_world_vi, frame.sky_world_indices.len()),
                    ],
                    textures: [textures.end_sky, textures.sun, textures.moon, textures.clouds],
                    stars: (star_cam_off, frame.starfield_static_vbuf,
                        frame.starfield_static_ibuf, frame.starfield_static_index_count),
                    clouds: (cloud_cam_off, cloud_dyn_vi, frame.cloud_index_count,
                        frame.cloud_uses_gpu_cache, frame.draw_clouds_before_water),
                }),
                pass: render_pass,
                extent,
                hand: fp_vi,
                hand_indices: frame.fp_indices.len(),
                camera_offset: fp_cam_off,
                light_offset: entity_light_base + frame.default_entity_light_slot * frame.entity_light_stride,
                hand_texture: textures.fp_tex,
                lightmap: textures.lightmap,
                translucent: frame.fp_translucent,
                pre_hud: pre_hud_dyn_vi,
                hud: (self.hud_static_vbuf.active_buffer(), self.hud_static_ibuf.active_buffer()),
                overlay: ui_dyn_vi.unwrap_or_else(|| (
                    (self.ui_vbuf.active_buffer(), 0), (self.ui_ibuf.active_buffer(), 0),
                )),
            });
        let reuse = bindings.as_ref().is_some_and(|key| self.frames[slot_idx].foreground.matches(key, frame));
        #[cfg(test)]
        if reuse {
            self.foreground_hits += 1;
        }
        let direct_clear = clear_only && !record_as_secondary;
        let clear_primary = self.frames[slot_idx].async_rp_cmd;

        if direct_clear {
            ClearCommand {
                pass: render_pass,
                framebuffer,
                extent,
                rgb: frame.clear_rgb.map(f32::to_bits),
                generation: self.active_sc_gen,
            }.record(&self.device, &mut self.frames[slot_idx])?;
        } else {
            self.frames[slot_idx].clear_command = None;
        }

        // All early exits before the handoff are handled by FrameSlotRecoveryGuard.
        // SAFETY: this slot is idle and the frame resources stay live until its fence signals.
        if !clear_only && !reuse {
            self.frames[slot_idx].foreground.invalidate();
            unsafe {
            let dev = &self.device;
            if let (Some(sp), Some(st)) = (self.shader_pack.as_mut(), frame.shader_state) {
                // Multi-pass OptiFine / Iris shaderpack path: record shadow + gbuffers + deferred +
                // water + composite into `primary_cmd`, then run `final` + crisp HUD inside `render_pass`.
                dev.reset_command_pool(primary_pool, vk::CommandPoolResetFlags::empty())
                    .map_err(|e| format!("reset shader primary pool: {e:?}"))?;
                dev.begin_command_buffer(
                    primary_cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(|e| format!("begin shader primary cmd: {e:?}"))?;
                record_pending_tex_copies(dev, primary_cmd, &recorded_tex_copies);
                recorded_tex_copies.clear();
                record_pending_buf_copies(dev, primary_cmd, &recorded_buf_copies);
                recorded_buf_copies.clear();
                #[cfg(test)]
                if gpu_prof_active {
                    dev.cmd_reset_query_pool(primary_cmd, self.gpu_prof_pool, gpu_prof_qbase, 32);
                }

                let cloud_vi_for_sp = if frame.cloud_index_count > 0 {
                    if frame.cloud_uses_gpu_cache {
                        Some((
                            self.cloud_vbuf.active_buffer(),
                            0u64,
                            self.cloud_ibuf.active_buffer(),
                            0u64,
                            frame.cloud_index_count,
                        ))
                    } else {
                        cloud_dyn_vi.map(|((vb, vo), (ib, io))| {
                            (vb, vo, ib, io, frame.cloud_index_count)
                        })
                    }
                } else {
                    None
                };

                let mut weather_draws: [(
                    vk::ImageView,
                    vk::ImageView,
                    ((vk::Buffer, u64), (vk::Buffer, u64), u32),
                ); 9] = [(
                    vk::ImageView::null(),
                    vk::ImageView::null(),
                    ((vk::Buffer::null(), 0), (vk::Buffer::null(), 0), 0),
                ); 9];
                let mut weather_draws_len = 0usize;
                if let Some((v, i)) = crack_particle_vi {
                    weather_draws[weather_draws_len] = (
                        frame.atlas_tex.view,
                        frame.lightmap_tex.view,
                        (v, i, frame.crack_indices.len() as u32),
                    );
                    weather_draws_len += 1;
                }
                for (vi, idx_len, tex_view, lm_view) in [
                    (particle_vi, frame.particle_indices.len(), frame.atlas_tex.view, frame.lightmap_tex.view),
                    (particle_sheet_vi, frame.particle_sheet_indices.len(), frame.particles_sheet_tex.view, frame.lightmap_tex.view),
                    (particle_item_vi, frame.particle_item_indices.len(), frame.item_atlas_tex.view, frame.lightmap_tex.view),
                    (particle_explosion_vi, frame.particle_explosion_indices.len(), frame.explosion_tex.view, frame.fullbright_lightmap_tex.view),
                    (particle_footstep_vi, frame.particle_footstep_indices.len(), frame.footprint_tex.view, frame.lightmap_tex.view),
                    (weather_vi, frame.weather_indices.len(), frame.rain_tex.view, frame.lightmap_tex.view),
                    (snow_vi, frame.snow_indices.len(), frame.snow_tex.view, frame.lightmap_tex.view),
                    (world_border_vi, frame.world_border_indices.len(), frame.forcefield_tex.view, frame.fullbright_lightmap_tex.view),
                ] {
                    if let Some((v, i)) = vi
                        && idx_len > 0
                    {
                        weather_draws[weather_draws_len] = (tex_view, lm_view, (v, i, idx_len as u32));
                        weather_draws_len += 1;
                    }
                }
                let sel_line_for_sp = sel_line_v.and_then(|(b, o)| {
                    frame
                        .selection_lines
                        .filter(|s| !s.is_empty())
                        .map(|s| (b, o, s.len() as u32))
                });
                let debug_line_for_sp = debug_line_v.and_then(|(b, o)| {
                    if !frame.debug_lines.is_empty() {
                        Some((b, o, frame.debug_lines.len() as u32))
                    } else {
                        None
                    }
                });

                let (p_inst_set_for_sp, p_glob_off_for_sp, p_layers_for_sp) =
                    if let Some(p_glob_off) = particle_inst_glob_off {
                        let p_set = self.frames[slot_idx].particle_inst_sets
                            [self.particle_inst_buf.active_slot_index()];
                        let r = frame.gpu_particle_layer_ranges;
                        (
                            p_set,
                            p_glob_off,
                            [
                                (frame.atlas_tex.view, frame.lightmap_tex.view, r[0].0, r[0].1),
                                (frame.particles_sheet_tex.view, frame.lightmap_tex.view, r[1].0, r[1].1),
                                (frame.item_atlas_tex.view, frame.lightmap_tex.view, r[2].0, r[2].1),
                                (frame.explosion_tex.view, frame.fullbright_lightmap_tex.view, r[3].0, r[3].1),
                                (frame.footprint_tex.view, frame.lightmap_tex.view, r[4].0, r[4].1),
                            ],
                        )
                    } else {
                        (
                            vk::DescriptorSet::null(),
                            0u32,
                            [(vk::ImageView::null(), vk::ImageView::null(), 0u32, 0u32); 5],
                        )
                    };

                let gpu_ents_for_sp = crate::shaderpack::vk_pipeline::ShaderGpuEntities {
                    entity_tex_array_image: frame.entity_tex_array_image,
                    item_atlas_view: frame.item_atlas_tex.view,
                    box_buf: if shader_box_off.is_some() {
                        self.frames[slot_idx].arena.buffer
                    } else {
                        vk::Buffer::null()
                    },
                    box_base_off: shader_box_off.unwrap_or(0),
                    opaque_box_runs: &self.shader_opaque_box_runs,
                    translucent_box_runs: &self.shader_trans_box_runs,
                    retained_box_buf: if frame.retained_entity_box_count > 0 {
                        self.retained_entity_box_buf.active_buffer()
                    } else {
                        vk::Buffer::null()
                    },
                    retained_opaque_box_runs: if frame.retained_entity_box_count > 0 {
                        &self.retained_shader_box_runs
                    } else {
                        &[]
                    },
                    extruded_vb: self.extruded_mesh_vb.buffer,
                    extruded_ib: self.extruded_mesh_ib.buffer,
                    extruded_inst_buf: if extruded_inst_off.is_some() {
                        self.frames[slot_idx].arena.buffer
                    } else {
                        vk::Buffer::null()
                    },
                    extruded_inst_off: extruded_inst_off.map(u64::from).unwrap_or(0),
                    extruded_draws: frame.extruded_draws,
                    extruded_mesh_slices: &self.extruded_mesh_slices,
                    dropped_block_set: if dropped_block_offs.is_some() {
                        dropped_block_set
                    } else {
                        vk::DescriptorSet::null()
                    },
                    dropped_block_count: if dropped_block_offs.is_some() {
                        frame.dropped_block_total_count
                    } else {
                        0
                    },
                    dropped_block_inst_off: dropped_block_offs.map(|(i, _)| i).unwrap_or(0),
                    dropped_block_uv_off: dropped_block_offs.map(|(_, u)| u).unwrap_or(0),
                    particle_inst_set: p_inst_set_for_sp,
                    particle_glob_off: p_glob_off_for_sp,
                    particle_layers: p_layers_for_sp,
                };

                let sp_hiz_compact = hiz_compact_info.map(|(db, doff, cb, coff)| {
                    (db, doff, cb, coff, 0u64, frame.solid_slab_draws.len() as u64)
                });
                let mut hiz_guard = if hiz_job.is_some() {
                    self.hiz.as_ref().and_then(|a| a.lock().ok())
                } else {
                    None
                };
                let hiz_runner = match (hiz_guard.as_deref_mut(), hiz_job.as_ref()) {
                    (Some(h), Some(hj)) => Some((h, self.queue, extent, hj)),
                    _ => None,
                };
                let (f_ubo, f_ds, f_pipe, f_pl, f_ubo_set, hiz_vp) = match sp {
                    super::ActiveShaderRuntime::OptiFine(of_sp) => of_sp.record_pre_final_passes(
                        primary_cmd,
                        slot_idx,
                        st,
                        frame.world_min_section_y,
                        frame.atlas_tex.view,
                        frame.atlas_cutout_tex.view,
                        frame.lightmap_tex.view,
                        frame.sun_tex.view,
                        frame.moon_tex.view,
                        frame.clouds_tex.view,
                        frame.terrain_slabs,
                        indirect_loc,
                        frame.indirect_cmds,
                        sp_hiz_compact,
                        hiz_runner,
                        frame.solid_slab_draws,
                        frame.cutout_slab_draws,
                        frame.trans_slab_draws,
                        shadow_indirect_loc,
                        frame.shadow_indirect_cmds,
                        frame.shadow_solid_slab_draws,
                        frame.shadow_cutout_slab_draws,
                        frame.supports_mdi,
                        sky_backdrop_vi
                            .map(|(v, i)| (v, i, frame.sky_backdrop_indices.len() as u32)),
                        sun_vi.map(|(v, i)| (v, i, frame.sun_indices.len() as u32)),
                        moon_vi.map(|(v, i)| (v, i, frame.moon_indices.len() as u32)),
                        lit_vi,
                        retained_lit_vi,
                        frame.lit_entity_cmds,
                        gpu_ents_for_sp,
                        cloud_vi_for_sp,
                        &weather_draws[..weather_draws_len],
                        sel_line_for_sp,
                        debug_line_for_sp,
                        #[cfg(test)]
                        if gpu_prof_active {
                            Some((self.gpu_prof_pool, gpu_prof_qbase))
                        } else {
                            None
                        },
                    )?,
                    super::ActiveShaderRuntime::ValkNative(valk_rt) => valk_rt.record_pre_final_passes(
                        primary_cmd,
                        slot_idx,
                        frame.chunks_version,
                        st,
                        frame.world_min_section_y,
                        frame.atlas_tex.view,
                        frame.atlas_cutout_tex.view,
                        frame.terrain_slabs,
                        indirect_loc,
                        frame.indirect_cmds,
                        sp_hiz_compact,
                        hiz_runner,
                        frame.solid_slab_draws,
                        frame.cutout_slab_draws,
                        frame.trans_slab_draws,
                        shadow_indirect_loc,
                        frame.shadow_indirect_cmds,
                        frame.shadow_solid_slab_draws,
                        frame.shadow_cutout_slab_draws,
                        frame.supports_mdi,
                        lit_vi,
                        retained_lit_vi,
                        frame.lit_entity_cmds,
                        gpu_ents_for_sp,
                        &weather_draws[..weather_draws_len],
                        sel_line_for_sp,
                        debug_line_for_sp,
                        #[cfg(test)]
                        if gpu_prof_active {
                            Some((self.gpu_prof_pool, gpu_prof_qbase))
                        } else {
                            None
                        },
                    )?,
                };
                shader_final_bind = Some((f_ubo, f_ds, f_pipe, f_pl, f_ubo_set));
                sp_hiz_vp = Some(hiz_vp);

                let need_resolve_depth =
                    has_fp_pass || frame.paper_doll.is_some() || frame.gui_3d_book.is_some();
                let aa_resolve_rp = match (offscreen_target.is_some(), need_resolve_depth) {
                    (true, true) => self.render_pass_offscreen_noclear,
                    (true, false) => self.render_pass_offscreen_noclear_nodepth,
                    (false, true) => self.render_pass_present_noclear,
                    (false, false) => self.render_pass_present_noclear_nodepth,
                };
                if record_as_secondary {
                    dev.end_command_buffer(primary_cmd)
                        .map_err(|e| format!("end shader pre_rp cmd: {e:?}"))?;
                    shader_pre_cmd = Some(primary_cmd);
                    async_resolve_rp = Some(aa_resolve_rp);
                    dev.reset_command_pool(sec_pool, vk::CommandPoolResetFlags::empty())
                        .map_err(|e| format!("reset sec cmd pool: {e:?}"))?;
                    let inherit = vk::CommandBufferInheritanceInfo::default()
                        .render_pass(aa_resolve_rp)
                        .subpass(0);
                    dev.begin_command_buffer(
                        sec_cmd,
                        &vk::CommandBufferBeginInfo::default()
                            .flags(
                                vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT
                                    | vk::CommandBufferUsageFlags::RENDER_PASS_CONTINUE,
                            )
                            .inheritance_info(&inherit),
                    )
                    .map_err(|e| format!("begin sec cmd: {e:?}"))?;
                } else {
                    let clear_values = frame_clear_values(frame.clear_rgb);
                    let rp_begin = vk::RenderPassBeginInfo::default()
                        .render_pass(aa_resolve_rp)
                        .framebuffer(framebuffer)
                        .render_area(scissor)
                        .clear_values(&clear_values);
                    dev.cmd_begin_render_pass(primary_cmd, &rp_begin, vk::SubpassContents::INLINE);
                }
            } else if let Some((aa_fb, _aa_depth_view, _aa_ds)) = aa_target_handles {
                // World-Only FXAA 3.11 path: render Passes 1..4 into per-slot offscreen `world_aa`
                // on `primary_cmd`, then resolve fullscreen `p_fxaa` into swapchain/offscreen BEFORE
                // Pass 4b (3D nametags), Pass 5 (first-person hand), and Pass 6 (2D HUD / menus).
                dev.reset_command_pool(primary_pool, vk::CommandPoolResetFlags::empty())
                    .map_err(|e| format!("reset aa primary pool: {e:?}"))?;
                dev.begin_command_buffer(
                    primary_cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(|e| format!("begin aa primary cmd: {e:?}"))?;
                record_pending_tex_copies(dev, primary_cmd, &recorded_tex_copies);
                recorded_tex_copies.clear();
                record_pending_buf_copies(dev, primary_cmd, &recorded_buf_copies);
                recorded_buf_copies.clear();
                #[cfg(test)]
                if gpu_prof_active {
                    dev.cmd_reset_query_pool(primary_cmd, self.gpu_prof_pool, gpu_prof_qbase, 32);
                }
                if !shader_active
                    && let Some(ref hj) = hiz_job
                    && let Some(ref hiz_arc) = self.hiz
                    && let Ok(mut h) = hiz_arc.lock()
                {
                    h.record_cull(primary_cmd, world_extent, hj);
                }
                if trails.is_some() {
                    // The preceding pass publishes color writes to fragment reads.
                    // Order reuse of the older buffer after its last read (and Hi-Z).
                    dev.cmd_pipeline_barrier(
                        primary_cmd,
                        vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::COMPUTE_SHADER
                            | vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
                        vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                        vk::DependencyFlags::empty(), &[], &[], &[],
                    );
                }
                let aa_rp = if hiz_job.is_some() || menu_focus {
                    self.render_pass_world_aa_hiz
                } else {
                    self.render_pass_world_aa
                };
                let clear_values = frame_clear_values(frame.clear_rgb);
                let rp_begin = vk::RenderPassBeginInfo::default()
                    .render_pass(aa_rp)
                    .framebuffer(aa_fb)
                    .render_area(world_area)
                    .clear_values(&clear_values);
                dev.cmd_begin_render_pass(primary_cmd, &rp_begin, vk::SubpassContents::INLINE);
            } else if record_as_secondary {
                if (!recorded_tex_copies.is_empty() || !recorded_buf_copies.is_empty())
                    && shader_pre_cmd.is_none()
                {
                    dev.reset_command_pool(primary_pool, vk::CommandPoolResetFlags::empty())
                        .map_err(|e| format!("reset copy pre_rp pool: {e:?}"))?;
                    dev.begin_command_buffer(
                        primary_cmd,
                        &vk::CommandBufferBeginInfo::default()
                            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                    )
                    .map_err(|e| format!("begin copy pre_rp cmd: {e:?}"))?;
                    record_pending_tex_copies(dev, primary_cmd, &recorded_tex_copies);
                    recorded_tex_copies.clear();
                    record_pending_buf_copies(dev, primary_cmd, &recorded_buf_copies);
                    recorded_buf_copies.clear();
                    dev.end_command_buffer(primary_cmd)
                        .map_err(|e| format!("end copy pre_rp cmd: {e:?}"))?;
                    shader_pre_cmd = Some(primary_cmd);
                }
                dev.reset_command_pool(sec_pool, vk::CommandPoolResetFlags::empty())
                    .map_err(|e| format!("reset sec cmd pool: {e:?}"))?;
                let inherit = vk::CommandBufferInheritanceInfo::default()
                    .render_pass(render_pass)
                    .subpass(0);
                dev.begin_command_buffer(
                    sec_cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(if bindings.is_some() {
                            vk::CommandBufferUsageFlags::RENDER_PASS_CONTINUE
                        } else {
                            vk::CommandBufferUsageFlags::RENDER_PASS_CONTINUE
                                | vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT
                        })
                        .inheritance_info(&inherit),
                )
                .map_err(|e| format!("begin sec cmd: {e:?}"))?;
            } else {
                dev.reset_command_pool(primary_pool, vk::CommandPoolResetFlags::empty())
                    .map_err(|e| format!("reset cmd pool: {e:?}"))?;
                dev.begin_command_buffer(
                    primary_cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(|e| format!("begin cmd: {e:?}"))?;

                record_pending_tex_copies(dev, primary_cmd, &recorded_tex_copies);
                record_pending_buf_copies(dev, primary_cmd, &recorded_buf_copies);
                #[cfg(test)]
                if gpu_prof_active {
                    dev.cmd_reset_query_pool(primary_cmd, self.gpu_prof_pool, gpu_prof_qbase, 10);
                    dev.cmd_write_timestamp(
                        primary_cmd,
                        vk::PipelineStageFlags::TOP_OF_PIPE,
                        self.gpu_prof_pool,
                        gpu_prof_qbase,
                    );
                }
                if !shader_active
                    && let Some(ref hj) = hiz_job
                    && let Some(ref hiz_arc) = self.hiz
                    && let Ok(mut h) = hiz_arc.lock()
                {
                    h.record_cull(primary_cmd, extent, hj);
                }
                #[cfg(test)]
                if gpu_prof_active {
                    dev.cmd_write_timestamp(
                        primary_cmd,
                        vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                        self.gpu_prof_pool,
                        gpu_prof_qbase + 1,
                    );
                }

                let clear_values = frame_clear_values(frame.clear_rgb);
                let rp_begin = vk::RenderPassBeginInfo::default()
                    .render_pass(render_pass)
                    .framebuffer(framebuffer)
                    .render_area(scissor)
                    .clear_values(&clear_values);
                dev.cmd_begin_render_pass(primary_cmd, &rp_begin, vk::SubpassContents::INLINE);
                #[cfg(test)]
                if gpu_prof_active {
                    dev.cmd_write_timestamp(
                        primary_cmd,
                        vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                        self.gpu_prof_pool,
                        gpu_prof_qbase + 2,
                    );
                }
            }

            // The AA resolve can switch to a secondary command buffer. Always
            // pass the current buffer explicitly, including for the final blit.
            let bind_pipeline = |cmd, pipeline| {
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
            };
            let bind_sets = |cmd, layout, first, sets: &[vk::DescriptorSet], offsets: &[u32]| {
                dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, layout, first, sets, offsets);
            };
            let bind_mesh = |cmd, vb, vo, ib, io| {
                dev.cmd_bind_vertex_buffers(cmd, 0, &[vb], &[vo]);
                dev.cmd_bind_index_buffer(cmd, ib, io, vk::IndexType::UINT32);
            };
            let draw_range = |cmd, range: &std::ops::Range<u32>, vertex_offset| {
                dev.cmd_draw_indexed(cmd, range.end - range.start, 1, range.start, vertex_offset, 0);
            };
            if let Some((final_ubo_off, final_ds, final_pipe, final_pl, final_ubo_set)) =
                shader_final_bind
            {
                // Draw OptiFine/Iris `final` fullscreen composite straight onto swapchain with
                // negative-height viewport (flips bottom-up OpenGL colortex0 right-side-up in HW!),
                // then fall straight through to Pass 6 crisp vanilla 2D HUD / UI / Menus.
                dev.cmd_set_viewport(cmd, 0, &[vp_full]);
                dev.cmd_set_scissor(cmd, 0, &[scissor]);
                bind_pipeline(cmd, final_pipe);
                bind_sets(cmd, final_pl, 0, &[final_ubo_set, final_ds], &[final_ubo_off]);
                dev.cmd_draw(cmd, 3, 1, 0, 0);
            } else if skip_world {
                dev.cmd_set_viewport(cmd, 0, &[vp_world]);
                dev.cmd_set_scissor(cmd, 0, &[world_area]);
            } else {
            dev.cmd_set_viewport(cmd, 0, &[vp_world]);
            dev.cmd_set_scissor(cmd, 0, &[world_area]);

            // Write depth before the sky so covered pixels fail the early depth test.
            let ind_stride = size_of::<DrawIndexedIndirectArgs>() as u32;
            let exp_fog = frame.camera_uniform.fog_color[3] > 0.0;
            let inline_grade = frame.camera_uniform.render_params[2] > 0.0;
            let p = &self.pipelines;
            let greedy_pipeline = |plain, fog, grade| {
                if exp_fog { fog } else if inline_grade { grade } else { plain }
            };
            let mut compact_range_idx = 0u64;
            for layer in OPAQUE {
                if let Some((ind_buf, ind_base)) = indirect_loc {
                    let mut draw = |byte_off: u64, count: u32| {
                        if let Some((dst_buf, dst_off, cnt_buf, cnt_off)) = hiz_compact_info {
                            dev.cmd_draw_indexed_indirect_count(
                                cmd, dst_buf, dst_off + byte_off, cnt_buf,
                                cnt_off + compact_range_idx * 4, count, ind_stride,
                            );
                            compact_range_idx += 1;
                        } else {
                            cmd_draw_slab_indirect_or_direct(
                                dev, cmd, ind_buf, ind_base, byte_off, count, ind_stride,
                                frame.supports_mdi && self.device_supports_mdi,
                                self.max_draw_indirect_count, frame.indirect_cmds,
                            );
                        }
                    };
                    let [near, far, standard] = layer.slabs(frame);
                    let (atlas, array, near_pipe, far_pipe, standard_pipe) = match layer {
                        Layer::Solid => (
                            textures.atlas, textures.atlas_array,
                            greedy_pipeline(p.p_solid_greedy, p.p_solid_greedy_exp, p.p_solid_greedy_grade),
                            greedy_pipeline(p.p_solid_greedy_far, p.p_solid_greedy_far_exp, p.p_solid_greedy_far_grade),
                            if exp_fog { p.p_solid_exp } else { p.p_solid },
                        ),
                        Layer::Cutout => (
                            textures.atlas_cutout, textures.atlas_array_cutout,
                            greedy_pipeline(p.p_cutout_greedy, p.p_cutout_greedy_exp, p.p_cutout_greedy_grade),
                            greedy_pipeline(p.p_cutout_greedy_far, p.p_cutout_greedy_far_exp, p.p_cutout_greedy_far_grade),
                            if exp_fog { p.p_cutout_exp } else { p.p_cutout },
                        ),
                    };
                    if !near.is_empty() || !far.is_empty() {
                        bind_sets(
                            cmd, p.terrain_array_pl, 0,
                            &[camera_set, array, textures.lightmap], &[cam_off],
                        );
                        dev.cmd_bind_index_buffer(cmd, frame.shared_quad_ibuf, 0, vk::IndexType::UINT16);
                        let mut last_slab = None;
                        for (slabs, pipeline) in [(near, near_pipe), (far, far_pipe)] {
                            if slabs.is_empty() {
                                continue;
                            }
                            bind_pipeline(cmd, pipeline);
                            for &(idx, offset, count) in slabs {
                                if last_slab != Some(idx) {
                                    bind_sets(
                                        cmd, p.terrain_array_pl, 3,
                                        &[self.quad_slab_sets_scratch[idx]], &[],
                                    );
                                    last_slab = Some(idx);
                                }
                                draw(offset, count);
                            }
                        }
                    }
                    if !standard.is_empty() {
                        bind_pipeline(cmd, standard_pipe);
                        bind_sets(cmd, p.terrain_pl, 0, &[camera_set, atlas, textures.lightmap], &[cam_off]);
                        for &(idx, offset, count) in standard {
                            let slab = &frame.terrain_slabs[idx];
                            dev.cmd_bind_vertex_buffers(cmd, 0, &[slab.vertex_buf], &[0]);
                            dev.cmd_bind_index_buffer(cmd, slab.index_buf, 0, slab.index_type);
                            draw(offset, count);
                        }
                    }
                }
                #[cfg(test)]
                if gpu_prof_active {
                    let query = match layer { Layer::Solid => 3, Layer::Cutout => 4 };
                    dev.cmd_write_timestamp(
                        cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.gpu_prof_pool,
                        gpu_prof_qbase + query,
                    );
                }
            }

            // Pass 1b: Block-breaking cracks
            if let Some(((vb, vo), (ib, io))) = crack_vi {
                bind_pipeline(cmd, self.pipelines.p_crack);
                bind_sets(
                    cmd, self.pipelines.terrain_pl, 0,
                    &[camera_set, textures.atlas, textures.lightmap], &[cam_off],
                );
                bind_mesh(cmd, vb, vo, ib, io);
                dev.cmd_draw_indexed(cmd, frame.crack_indices.len() as u32, 1, 0, 0, 0);
            }

            // Pass 3: Opaque Entities (GPU-Instanced ModelBoxes + LitEntityBatches)
            let draw_opaque_boxes = frame.retained_entity_box_count > 0
                || (frame.gpu_box_opaque_count > 0 && entity_box_off.is_some());
            if draw_opaque_boxes || dropped_block_offs.is_some() {
                dev.cmd_bind_index_buffer(cmd, frame.shared_quad_ibuf, 0, vk::IndexType::UINT16);
            }
            if draw_opaque_boxes {
                bind_pipeline(cmd, self.pipelines.p_entity_box_opaque);
                if frame.retained_entity_box_count > 0 {
                    let ret_set =
                        self.retained_entity_box_sets[self.retained_entity_box_buf.active_slot_index()];
                    bind_sets(
                        cmd, self.pipelines.entity_box_pl, 0,
                        &[camera_set, textures.entity_tex_arr, textures.lightmap, ret_set], &[cam_off, 0],
                    );
                    dev.cmd_draw_indexed(cmd, 36, frame.retained_entity_box_count, 0, 0, 0);
                    if frame.gpu_box_opaque_count > 0
                        && let Some(box_off) = entity_box_off
                    {
                        bind_sets(cmd, self.pipelines.entity_box_pl, 3, &[entity_box_set], &[box_off]);
                        dev.cmd_draw_indexed(cmd, 36, frame.gpu_box_opaque_count, 0, 0, 0);
                    }
                } else if let Some(box_off) = entity_box_off {
                    bind_sets(
                        cmd,
                        self.pipelines.entity_box_pl,
                        0,
                        &[camera_set, textures.entity_tex_arr, textures.lightmap, entity_box_set],
                        &[cam_off, box_off],
                    );
                    dev.cmd_draw_indexed(cmd, 36, frame.gpu_box_opaque_count, 0, 0, 0);
                }
                if (frame.retained_entity_box_glint_count > 0
                    || (frame.gpu_box_glint_count > 0 && entity_box_off.is_some()))
                    && let Some(armor_g_off) = glint_armor_off
                {
                    bind_pipeline(cmd, self.pipelines.p_entity_box_glint);
                    if frame.retained_entity_box_glint_count > 0 {
                        let ret_set = self.retained_entity_box_sets
                            [self.retained_entity_box_buf.active_slot_index()];
                        bind_sets(
                            cmd, self.pipelines.entity_box_glint_pl, 0,
                            &[camera_set, textures.glint, glint_set, ret_set], &[cam_off, armor_g_off, 0],
                        );
                        dev.cmd_draw_indexed(
                            cmd,
                            36,
                            frame.retained_entity_box_glint_count,
                            0, 0,
                            frame.retained_entity_box_glint_start,
                        );
                        if frame.gpu_box_glint_count > 0
                            && let Some(box_off) = entity_box_off
                        {
                            bind_sets(
                                cmd, self.pipelines.entity_box_glint_pl, 3,
                                &[entity_box_set], &[box_off],
                            );
                            dev.cmd_draw_indexed(cmd, 36, frame.gpu_box_glint_count, 0, 0, frame.gpu_box_glint_start);
                        }
                    } else if let Some(box_off) = entity_box_off {
                        bind_sets(
                            cmd,
                            self.pipelines.entity_box_glint_pl,
                            0,
                            &[camera_set, textures.glint, glint_set, entity_box_set],
                            &[cam_off, armor_g_off, box_off],
                        );
                        dev.cmd_draw_indexed(cmd, 36, frame.gpu_box_glint_count, 0, 0, frame.gpu_box_glint_start);
                    }
                }
            }
            if frame.dropped_block_total_count > 0
                && let Some((db_inst_off, db_uv_off)) = dropped_block_offs
            {
                bind_pipeline(cmd, self.pipelines.p_dropped_block);
                bind_sets(
                    cmd,
                    self.pipelines.dropped_block_pl,
                    0,
                    &[camera_set, textures.atlas, textures.lightmap, dropped_block_set],
                    &[cam_off, db_inst_off, db_uv_off],
                );
                dev.cmd_draw_indexed(cmd, 36, frame.dropped_block_total_count, 0, 0, 0);
                if frame.dropped_block_glint_count > 0
                    && let Some(world_g_off) = glint_world_off
                {
                    bind_pipeline(cmd, self.pipelines.p_dropped_block_glint);
                    bind_sets(
                        cmd,
                        self.pipelines.dropped_block_glint_pl,
                        0,
                        &[camera_set, textures.glint, glint_set, dropped_block_set],
                        &[cam_off, world_g_off, db_inst_off, db_uv_off],
                    );
                    dev.cmd_draw_indexed(
                        cmd,
                        36,
                        frame.dropped_block_glint_count,
                        0, 0,
                        frame.dropped_block_glint_start,
                    );
                }
            }
            if let Some(ext_off) = extruded_inst_off
                && !self.extruded_mesh_slices.is_empty()
            {
                bind_pipeline(cmd, self.pipelines.p_extruded_item);
                dev.cmd_bind_vertex_buffers(cmd, 0, &[self.extruded_mesh_vb.buffer], &[0]);
                dev.cmd_bind_index_buffer(cmd, self.extruded_mesh_ib.buffer, 0, vk::IndexType::UINT32);
                let mut bound_block: Option<bool> = None;
                let mut any_enchanted = false;
                for d in frame.extruded_draws {
                    if d.instance_count == 0 {
                        continue;
                    }
                    let Some(&(vtx_off, first_idx, idx_cnt)) =
                        self.extruded_mesh_slices.get(d.mesh_id as usize)
                    else {
                        continue;
                    };
                    if idx_cnt == 0 {
                        continue;
                    }
                    if d.enchanted {
                        any_enchanted = true;
                    }
                    if bound_block != Some(d.is_block_atlas) {
                        let tex_ds = if d.is_block_atlas { textures.atlas } else { textures.item_atlas };
                        bind_sets(
                            cmd, self.pipelines.entity_box_pl, 0,
                            &[camera_set, tex_ds, textures.lightmap, entity_box_set], &[cam_off, ext_off],
                        );
                        bound_block = Some(d.is_block_atlas);
                    }
                    dev.cmd_draw_indexed(
                        cmd,
                        idx_cnt,
                        d.instance_count,
                        first_idx,
                        vtx_off,
                        d.first_instance,
                    );
                }
                if any_enchanted
                    && let Some(world_g_off) = glint_world_off
                {
                    bind_pipeline(cmd, self.pipelines.p_extruded_item_glint);
                    bind_sets(
                        cmd,
                        self.pipelines.entity_box_glint_pl,
                        0,
                        &[camera_set, textures.glint, glint_set, entity_box_set],
                        &[cam_off, world_g_off, ext_off],
                    );
                    for d in frame.extruded_draws {
                        if !d.enchanted || d.instance_count == 0 {
                            continue;
                        }
                        if let Some(&(vtx_off, first_idx, idx_cnt)) =
                            self.extruded_mesh_slices.get(d.mesh_id as usize)
                            && idx_cnt > 0
                        {
                            dev.cmd_draw_indexed(
                                cmd,
                                idx_cnt,
                                d.instance_count,
                                first_idx,
                                vtx_off,
                                d.first_instance,
                            );
                        }
                    }
                }
            }
            if (lit_vi.is_some() || retained_lit_vi.is_some())
                && frame.lit_entity_cmds.iter().any(|c| !c.translucent)
            {
                let mut cur_culled = false;
                let mut bound_tex: Option<VkTexHandle> = None;
                let mut bound_light_off = u32::MAX;
                let mut bound_retained: Option<bool> = None;
                bind_pipeline(cmd, self.pipelines.p_entity);
                bind_sets(cmd, self.pipelines.entity_pl, 0, &[camera_set], &[cam_off]);
                bind_sets(cmd, self.pipelines.entity_pl, 2, &[textures.lightmap], &[]);
                for c in frame.lit_entity_cmds {
                    if c.translucent {
                        continue;
                    }
                    let vi = if c.is_retained { retained_lit_vi } else { lit_vi };
                    let Some(((vb, vo), (ib, io))) = vi else {
                        continue;
                    };
                    if bound_retained != Some(c.is_retained) {
                        bound_retained = Some(c.is_retained);
                        bind_mesh(cmd, vb, vo, ib, io);
                    }
                    if c.cull_backface != cur_culled {
                        cur_culled = c.cull_backface;
                        bind_pipeline(
                            cmd,
                            if cur_culled { self.pipelines.p_entity_culled } else { self.pipelines.p_entity },
                        );
                    }
                    if bound_tex != Some(c.tex) {
                        bound_tex = Some(c.tex);
                        let ds = self.tex2d_cache[&c.tex];
                        bind_sets(cmd, self.pipelines.entity_pl, 1, &[ds], &[]);
                    }
                    let off = entity_light_base + c.light_slot * frame.entity_light_stride;
                    if bound_light_off != off {
                        bound_light_off = off;
                        bind_sets(cmd, self.pipelines.entity_pl, 3, &[entity_light_set], &[off]);
                    }
                    draw_range(cmd, &c.index_range, c.vertex_offset);
                }
                // Batched world enchantment glint (dynamic lit_vi only)
                if let (Some(w_off), Some(a_off)) = (glint_world_off, glint_armor_off)
                    && let Some(((vb, vo), (ib, io))) = lit_vi
                {
                    if bound_retained != Some(false) {
                        bound_retained = Some(false);
                        bind_mesh(cmd, vb, vo, ib, io);
                    }
                    let mut bound_armor: Option<bool> = None;
                    bind_pipeline(cmd, self.pipelines.p_glint);
                    bind_sets(cmd, self.pipelines.glint_pl, 0, &[camera_set, textures.glint], &[cam_off]);
                    for c in frame.lit_entity_cmds {
                        if !c.translucent && !c.is_retained && c.enchanted {
                            if bound_armor != Some(c.is_armor_glint) {
                                bound_armor = Some(c.is_armor_glint);
                                let g_off = if c.is_armor_glint { a_off } else { w_off };
                                bind_sets(cmd, self.pipelines.glint_pl, 2, &[glint_set], &[g_off]);
                            }
                            draw_range(cmd, &c.index_range, c.vertex_offset);
                        }
                    }
                }
                // TESR block-breaking crack overlays (dynamic lit_vi only)
                if let Some(((vb, vo), (ib, io))) = lit_vi
                    && frame
                        .lit_entity_cmds
                        .iter()
                        .any(|c| !c.translucent && !c.is_retained && c.crack_light_slot.is_some())
                {
                    if bound_retained != Some(false) {
                        bind_mesh(cmd, vb, vo, ib, io);
                    }
                    bind_pipeline(cmd, self.pipelines.p_entity_crack);
                    bind_sets(
                        cmd, self.pipelines.entity_pl, 0,
                        &[camera_set, textures.atlas_cutout, textures.lightmap], &[cam_off],
                    );
                    for c in frame.lit_entity_cmds {
                        if !c.translucent
                            && !c.is_retained
                            && let Some(crack_slot) = c.crack_light_slot
                        {
                            let off = entity_light_base + crack_slot * frame.entity_light_stride;
                            bind_sets(cmd, self.pipelines.entity_pl, 3, &[entity_light_set], &[off]);
                            draw_range(cmd, &c.index_range, c.vertex_offset);
                        }
                    }
                }
            }

            #[cfg(test)]
            if gpu_prof_active {
                dev.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    self.gpu_prof_pool,
                    gpu_prof_qbase + 5,
                );
            }

            // Pass 1c: Early-Z Depth-Rejected Sky (drawn AFTER opaque terrain & entities!)
            if let Some(((vb, vo), (ib, io))) = end_sky_vi {
                bind_pipeline(cmd, self.pipelines.p_sky_end);
                bind_sets(cmd, self.pipelines.sky_tex_pl, 0, &[camera_set, textures.end_sky], &[cam_off]);
                bind_mesh(cmd, vb, vo, ib, io);
                dev.cmd_draw_indexed(cmd, frame.end_sky_indices.len() as u32, 1, 0, 0, 0);
            }
            if let Some(((vb, vo), (ib, io))) = sky_backdrop_vi {
                bind_pipeline(cmd, self.pipelines.p_sky_backdrop);
                bind_sets(cmd, self.pipelines.line_pl, 0, &[camera_set], &[cam_off]);
                bind_mesh(cmd, vb, vo, ib, io);
                dev.cmd_draw_indexed(cmd, frame.sky_backdrop_indices.len() as u32, 1, 0, 0, 0);
            }
            if sun_vi.is_some() || moon_vi.is_some() {
                bind_pipeline(cmd, self.pipelines.p_sky_celestial);
                bind_sets(cmd, self.pipelines.sky_tex_pl, 0, &[camera_set], &[cam_off]);
                if let Some(((vb, vo), (ib, io))) = sun_vi {
                    bind_sets(cmd, self.pipelines.sky_tex_pl, 1, &[textures.sun], &[]);
                    bind_mesh(cmd, vb, vo, ib, io);
                    dev.cmd_draw_indexed(cmd, frame.sun_indices.len() as u32, 1, 0, 0, 0);
                }
                if let Some(((vb, vo), (ib, io))) = moon_vi {
                    bind_sets(cmd, self.pipelines.sky_tex_pl, 1, &[textures.moon], &[]);
                    bind_mesh(cmd, vb, vo, ib, io);
                    dev.cmd_draw_indexed(cmd, frame.moon_indices.len() as u32, 1, 0, 0, 0);
                }
            }
            if let Some(((vb, vo), (ib, io))) = starfield_vi {
                bind_pipeline(cmd, self.pipelines.p_sky_star);
                bind_sets(cmd, self.pipelines.line_pl, 0, &[camera_set], &[cam_off]);
                bind_mesh(cmd, vb, vo, ib, io);
                dev.cmd_draw_indexed(cmd, frame.starfield_indices.len() as u32, 1, 0, 0, 0);
            } else if let Some(s_off) = star_cam_off
                && frame.starfield_static_index_count > 0
                && frame.starfield_static_vbuf != vk::Buffer::null()
            {
                bind_pipeline(cmd, self.pipelines.p_sky_star_static);
                bind_sets(cmd, self.pipelines.line_pl, 0, &[camera_set], &[s_off]);
                dev.cmd_bind_vertex_buffers(cmd, 0, &[frame.starfield_static_vbuf], &[0]);
                dev.cmd_bind_index_buffer(cmd, frame.starfield_static_ibuf, 0, vk::IndexType::UINT32);
                dev.cmd_draw_indexed(cmd, frame.starfield_static_index_count, 1, 0, 0, 0);
            }
            if let Some(((vb, vo), (ib, io))) = sky_void_vi {
                bind_pipeline(cmd, self.pipelines.p_sky_backdrop);
                bind_sets(cmd, self.pipelines.line_pl, 0, &[camera_set], &[cam_off]);
                bind_mesh(cmd, vb, vo, ib, io);
                dev.cmd_draw_indexed(cmd, frame.sky_void_indices.len() as u32, 1, 0, 0, 0);
            }

            // Pass 2a: Clouds (below Y=128), Particles, Shadows, Weather, WorldBorder
            let draw_clouds = |dev: &ash::Device| {
                if frame.cloud_index_count == 0 {
                    return;
                }
                let (vb, vo, ib, io, c_off, color_pipe) = if frame.cloud_uses_gpu_cache {
                    let Some(co) = cloud_cam_off else { return; };
                    (
                        self.cloud_vbuf.active_buffer(),
                        0u64,
                        self.cloud_ibuf.active_buffer(),
                        0u64,
                        co,
                        self.pipelines.p_cloud_color,
                    )
                } else if let Some(((vb, vo), (ib, io))) = cloud_dyn_vi {
                    (vb, vo, ib, io, cam_off, self.pipelines.p_sky_tex_world)
                } else {
                    return;
                };
                bind_pipeline(cmd, self.pipelines.p_cloud_depth);
                bind_sets(cmd, self.pipelines.sky_tex_pl, 0, &[camera_set, textures.clouds], &[c_off]);
                bind_mesh(cmd, vb, vo, ib, io);
                dev.cmd_draw_indexed(cmd, frame.cloud_index_count, 1, 0, 0, 0);
                bind_pipeline(cmd, color_pipe);
                dev.cmd_draw_indexed(cmd, frame.cloud_index_count, 1, 0, 0, 0);
            };

            if frame.draw_clouds_before_water {
                draw_clouds(dev);
            }
            if let Some(p_glob_off) = particle_inst_glob_off {
                let p_inst_set =
                    self.frames[slot_idx].particle_inst_sets[self.particle_inst_buf.active_slot_index()];
                bind_pipeline(cmd, self.pipelines.p_particle_inst);
                let layer_tex_sets = [
                    textures.atlas,
                    textures.particles_sheet,
                    textures.item_atlas,
                    textures.explosion,
                    textures.footprint,
                ];
                for (&(first_inst, inst_cnt), tex_ds) in frame
                    .gpu_particle_layer_ranges
                    .iter()
                    .zip(layer_tex_sets.into_iter())
                {
                    if inst_cnt > 0 {
                        bind_sets(
                            cmd, self.pipelines.particle_inst_pl, 0,
                            &[camera_set, tex_ds, p_inst_set], &[cam_off, p_glob_off],
                        );
                        dev.cmd_draw(cmd, 6, inst_cnt, 0, first_inst);
                    }
                }
            }
            let mut particle_pipe_bound = false;
            for (vi, idx_len, tex_ds, lm_ds) in [
                (particle_vi, frame.particle_indices.len(), textures.atlas, textures.lightmap),
                (particle_sheet_vi, frame.particle_sheet_indices.len(), textures.particles_sheet, textures.lightmap),
                (particle_item_vi, frame.particle_item_indices.len(), textures.item_atlas, textures.lightmap),
                (particle_explosion_vi, frame.particle_explosion_indices.len(), textures.explosion, textures.fullbright_lm),
                (particle_footstep_vi, frame.particle_footstep_indices.len(), textures.footprint, textures.lightmap),
            ] {
                if let Some(((vb, vo), (ib, io))) = vi {
                    if !particle_pipe_bound {
                        bind_pipeline(cmd, self.pipelines.p_particle);
                        bind_sets(cmd, self.pipelines.terrain_pl, 0, &[camera_set], &[cam_off]);
                        particle_pipe_bound = true;
                    }
                    bind_sets(cmd, self.pipelines.terrain_pl, 1, &[tex_ds, lm_ds], &[]);
                    bind_mesh(cmd, vb, vo, ib, io);
                    dev.cmd_draw_indexed(cmd, idx_len as u32, 1, 0, 0, 0);
                }
            }
            if let Some(((vb, vo), (ib, io))) = shadow_vi {
                bind_pipeline(cmd, self.pipelines.p_shadow);
                bind_sets(cmd, self.pipelines.sky_tex_pl, 0, &[camera_set, textures.shadow], &[cam_off]);
                bind_mesh(cmd, vb, vo, ib, io);
                dev.cmd_draw_indexed(cmd, frame.shadow_indices.len() as u32, 1, 0, 0, 0);
            }
            if let Some(((vb, vo), (ib, io))) = sky_world_vi {
                bind_pipeline(cmd, self.pipelines.p_sky_world);
                bind_sets(cmd, self.pipelines.line_pl, 0, &[camera_set], &[cam_off]);
                bind_mesh(cmd, vb, vo, ib, io);
                dev.cmd_draw_indexed(cmd, frame.sky_world_indices.len() as u32, 1, 0, 0, 0);
            }
            if let Some(((vb, vo), (ib, io))) = weather_vi {
                bind_pipeline(cmd, self.pipelines.p_sky_tex_world);
                bind_sets(cmd, self.pipelines.sky_tex_pl, 0, &[camera_set, textures.rain], &[cam_off]);
                bind_mesh(cmd, vb, vo, ib, io);
                dev.cmd_draw_indexed(cmd, frame.weather_indices.len() as u32, 1, 0, 0, 0);
            }
            if let Some(((vb, vo), (ib, io))) = snow_vi {
                bind_pipeline(cmd, self.pipelines.p_sky_tex_world);
                bind_sets(cmd, self.pipelines.sky_tex_pl, 0, &[camera_set, textures.snow], &[cam_off]);
                bind_mesh(cmd, vb, vo, ib, io);
                dev.cmd_draw_indexed(cmd, frame.snow_indices.len() as u32, 1, 0, 0, 0);
            }
            if let Some(((vb, vo), (ib, io))) = world_border_vi {
                bind_pipeline(cmd, self.pipelines.p_world_border);
                bind_sets(cmd, self.pipelines.sky_tex_pl, 0, &[camera_set, textures.forcefield], &[cam_off]);
                bind_mesh(cmd, vb, vo, ib, io);
                dev.cmd_draw_indexed(cmd, frame.world_border_indices.len() as u32, 1, 0, 0, 0);
            }

            // Pass 2: Translucent Terrain via MDI (Greedy Flat Water first, then sorted fallback)
            if !frame.greedy_trans_slab_draws.is_empty()
                && let Some((ind_buf, ind_base)) = indirect_loc
            {
                let near_pipe = greedy_pipeline(
                    p.p_translucent_greedy, p.p_translucent_greedy_exp, p.p_translucent_greedy_grade,
                );
                let far_pipe = greedy_pipeline(
                    p.p_translucent_greedy_far, p.p_translucent_greedy_far_exp, p.p_translucent_greedy_far_grade,
                );
                bind_sets(
                    cmd, self.pipelines.terrain_array_pl, 0,
                    &[camera_set, textures.atlas_array, textures.lightmap], &[cam_off],
                );
                dev.cmd_bind_index_buffer(cmd, frame.shared_quad_ibuf, 0, vk::IndexType::UINT16);
                let mut bound_far: Option<bool> = None;
                let mut last_slab_bound = usize::MAX;
                for &(slab_idx, byte_off, count, is_far) in frame.greedy_trans_slab_draws {
                    if bound_far != Some(is_far) {
                        bind_pipeline(cmd, if is_far { far_pipe } else { near_pipe });
                        bound_far = Some(is_far);
                    }
                    if slab_idx != last_slab_bound {
                        let quad_ds = self.quad_slab_sets_scratch[slab_idx];
                        bind_sets(cmd, self.pipelines.terrain_array_pl, 3, &[quad_ds], &[]);
                        last_slab_bound = slab_idx;
                    }
                    cmd_draw_slab_indirect_or_direct(
                        dev,
                        cmd,
                        ind_buf,
                        ind_base,
                        byte_off,
                        count,
                        ind_stride,
                        frame.supports_mdi && self.device_supports_mdi,
                        self.max_draw_indirect_count,
                        frame.indirect_cmds,
                    );
                }
            }
            if !frame.trans_slab_draws.is_empty()
                && let Some((ind_buf, ind_base)) = indirect_loc
            {
                let trans_pipe = if frame.camera_uniform.fog_color[3] > 0.0 {
                    self.pipelines.p_translucent_exp
                } else {
                    self.pipelines.p_translucent
                };
                bind_pipeline(cmd, trans_pipe);
                bind_sets(
                    cmd, self.pipelines.terrain_pl, 0,
                    &[camera_set, textures.atlas, textures.lightmap], &[cam_off],
                );
                for &(slab_idx, byte_off, count) in frame.trans_slab_draws {
                    let slab = &frame.terrain_slabs[slab_idx];
                    dev.cmd_bind_vertex_buffers(cmd, 0, &[slab.vertex_buf], &[0]);
                    dev.cmd_bind_index_buffer(cmd, slab.index_buf, 0, slab.index_type);
                    cmd_draw_slab_indirect_or_direct(
                        dev,
                        cmd,
                        ind_buf,
                        ind_base,
                        byte_off,
                        count,
                        ind_stride,
                        frame.supports_mdi && self.device_supports_mdi,
                        self.max_draw_indirect_count,
                        frame.indirect_cmds,
                    );
                }
            }
            if !frame.draw_clouds_before_water {
                draw_clouds(dev);
            }

            // Pass 3b: Translucent Entities
            if (lit_vi.is_some() || retained_lit_vi.is_some())
                && frame.lit_entity_cmds.iter().any(|c| c.translucent)
            {
                let mut bound_additive = false;
                let mut bound_retained: Option<bool> = None;
                bind_pipeline(cmd, self.pipelines.p_entity_translucent);
                bind_sets(cmd, self.pipelines.entity_pl, 0, &[camera_set], &[cam_off]);
                bind_sets(cmd, self.pipelines.entity_pl, 2, &[textures.lightmap], &[]);
                let mut bound_tex: Option<VkTexHandle> = None;
                let mut bound_light_off = u32::MAX;
                for c in frame.lit_entity_cmds {
                    if !c.translucent {
                        continue;
                    }
                    let vi = if c.is_retained { retained_lit_vi } else { lit_vi };
                    let Some(((vb, vo), (ib, io))) = vi else {
                        continue;
                    };
                    if bound_retained != Some(c.is_retained) {
                        bound_retained = Some(c.is_retained);
                        bind_mesh(cmd, vb, vo, ib, io);
                    }
                    if c.additive != bound_additive {
                        bound_additive = c.additive;
                        bind_pipeline(
                            cmd,
                            if bound_additive {
                                self.pipelines.p_entity_additive
                            } else {
                                self.pipelines.p_entity_translucent
                            },
                        );
                    }
                    if bound_tex != Some(c.tex) {
                        bound_tex = Some(c.tex);
                        let ds = self.tex2d_cache[&c.tex];
                        bind_sets(cmd, self.pipelines.entity_pl, 1, &[ds], &[]);
                    }
                    let off = entity_light_base + c.light_slot * frame.entity_light_stride;
                    if bound_light_off != off {
                        bound_light_off = off;
                        bind_sets(cmd, self.pipelines.entity_pl, 3, &[entity_light_set], &[off]);
                    }
                    draw_range(cmd, &c.index_range, c.vertex_offset);
                }
            }
            if frame.gpu_box_total_count > frame.gpu_box_opaque_count
                && let Some(box_off) = entity_box_off
            {
                dev.cmd_bind_index_buffer(cmd, frame.shared_quad_ibuf, 0, vk::IndexType::UINT16);
                bind_pipeline(cmd, self.pipelines.p_entity_box_translucent);
                bind_sets(
                    cmd,
                    self.pipelines.entity_box_pl,
                    0,
                    &[camera_set, textures.entity_tex_arr, textures.lightmap, entity_box_set],
                    &[cam_off, box_off],
                );
                dev.cmd_draw_indexed(
                    cmd,
                    36,
                    frame.gpu_box_total_count - frame.gpu_box_opaque_count,
                    0, 0,
                    frame.gpu_box_opaque_count,
                );
            }

            // Pass 4: Selection Wireframe & F3+B Debug Lines
            if let Some((vb, vo)) = sel_line_v {
                bind_pipeline(cmd, self.pipelines.p_line);
                bind_sets(cmd, self.pipelines.line_pl, 0, &[camera_set], &[cam_off]);
                dev.cmd_bind_vertex_buffers(cmd, 0, &[vb], &[vo]);
                dev.cmd_draw(cmd, 24, 1, 0, 0);
            }
            if let Some((vb, vo)) = debug_line_v {
                bind_pipeline(cmd, self.pipelines.p_line);
                bind_sets(cmd, self.pipelines.line_pl, 0, &[camera_set], &[cam_off]);
                dev.cmd_bind_vertex_buffers(cmd, 0, &[vb], &[vo]);
                dev.cmd_draw(cmd, frame.debug_lines.len() as u32, 1, 0, 0);
            }
            } // end vanilla world passes vs shaderpack final composite

            // World-Only FXAA 3.11 Resolve (after Passes 1..4, BEFORE crisp Nametags/FP/HUD!)
            if let Some((_aa_fb, aa_depth_view, aa_ds)) = aa_target_handles {
                if let Some((history, weight)) = previous_world {
                    dev.cmd_set_viewport(primary_cmd, 0, &[vp_full]);
                    dev.cmd_set_scissor(primary_cmd, 0, &[scissor]);
                    bind_pipeline(primary_cmd, self.pipelines.p_trails);
                    bind_sets(primary_cmd, self.pipelines.fallback_blit_pl, 0, &[history], &[]);
                    dev.cmd_draw(primary_cmd, 3, 1, 0, weight);
                }
                dev.cmd_end_render_pass(primary_cmd);
                if let Some(hj) = hiz_job.take()
                    && aa_depth_view != vk::ImageView::null()
                    && let Some(ref hiz_arc) = self.hiz
                    && let Ok(mut h) = hiz_arc.lock()
                {
                    h.record_world_depth(primary_cmd, self.queue, world_extent, aa_depth_view, &hj);
                }
                let need_resolve_depth =
                    has_fp_pass || frame.paper_doll.is_some() || frame.gui_3d_book.is_some();
                let aa_resolve_rp = match (offscreen_target.is_some(), need_resolve_depth) {
                    (true, true) => self.render_pass_offscreen_noclear,
                    (true, false) => self.render_pass_offscreen_noclear_nodepth,
                    (false, true) => self.render_pass_present_noclear,
                    (false, false) => self.render_pass_present_noclear_nodepth,
                };
                if record_as_secondary {
                    dev.end_command_buffer(primary_cmd).map_err(|e| format!("end aa pre_rp cmd: {e:?}"))?;
                    shader_pre_cmd = Some(primary_cmd);
                    async_resolve_rp = Some(aa_resolve_rp);
                    dev.reset_command_pool(sec_pool, vk::CommandPoolResetFlags::empty()).map_err(|e| format!("reset aa sec pool: {e:?}"))?;
                    let inherit = vk::CommandBufferInheritanceInfo::default()
                        .render_pass(aa_resolve_rp)
                        .subpass(0);
                    dev.begin_command_buffer(
                        sec_cmd,
                        &vk::CommandBufferBeginInfo::default()
                            .flags(
                                vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT
                                    | vk::CommandBufferUsageFlags::RENDER_PASS_CONTINUE,
                            )
                            .inheritance_info(&inherit),
                    ).map_err(|e| format!("begin aa sec cmd: {e:?}"))?;
                    cmd = sec_cmd;
                } else {
                    let clear_values = frame_clear_values(frame.clear_rgb);
                    let rp_begin = vk::RenderPassBeginInfo::default()
                        .render_pass(aa_resolve_rp)
                        .framebuffer(framebuffer)
                        .render_area(scissor)
                        .clear_values(&clear_values);
                    dev.cmd_begin_render_pass(primary_cmd, &rp_begin, vk::SubpassContents::INLINE);
                }
                dev.cmd_set_viewport(cmd, 0, &[vp_full]);
                dev.cmd_set_scissor(cmd, 0, &[scissor]);
                let bindings = [aa_ds, self.world_aa[aa_slot].as_ref().unwrap().depth_ds];
                let copy_world = crate::post_process::can_copy_world(
                    scaled, menu_focus, frame.world_blur, frame.grade_extra,
                );
                let (pipeline, layout, count) = if scaled && !hud_only {
                    (self.pipelines.p_fallback_blit, self.pipelines.fallback_blit_pl, 1)
                } else if menu_focus {
                    (self.pipelines.p_menu_focus, self.pipelines.menu_focus_pl, 2)
                } else if copy_world {
                    (self.pipelines.p_copy_world, self.pipelines.fallback_blit_pl, 1)
                } else {
                    (self.pipelines.p_fxaa, self.pipelines.fallback_blit_pl, 1)
                };
                bind_pipeline(cmd, pipeline);
                bind_sets(cmd, layout, 0, &bindings[..count], &[]);
                let base = crate::post_process::first_vertex(menu_focus, frame.grade_extra);
                dev.cmd_draw(cmd, 3, 1, if scaled && !hud_only { 0 } else { base }, frame.world_blur);
                if world_resolve && !menu_focus && !frame.hud_blurs.is_empty() {
                    if copy_world {
                        // Same layout and source descriptor. Only the scissored panels need filtering.
                        bind_pipeline(cmd, self.pipelines.p_fxaa);
                    }
                    let size = [scissor.extent.width, scissor.extent.height];
                    for [x, y, width, height, blur] in crate::post_process::hud_regions(frame.hud_blurs, size, frame.world_blur) {
                        let area = vk::Rect2D {
                            offset: vk::Offset2D { x: x as i32, y: y as i32 },
                            extent: vk::Extent2D { width, height },
                        };
                        dev.cmd_set_scissor(cmd, 0, &[area]);
                        let blur = super::fullscreen::panel_blur(blur, world_extent.height, extent.height);
                        dev.cmd_draw(cmd, 3, 1, base, blur);
                    }
                    dev.cmd_set_scissor(cmd,0,&[scissor]);
                }
            }

            #[cfg(test)]
            if gpu_prof_active && !shader_active {
                dev.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    self.gpu_prof_pool,
                    gpu_prof_qbase + 6,
                );
            }

            // Pass 4b: GPU-Projected Retained 3D Nametags
            if let Some((ng_off, na_off)) = nametag_dyn_offs {
                bind_pipeline(cmd, self.pipelines.p_nametag);
                bind_sets(cmd, self.pipelines.nametag_pl, 1, &[nametag_set], &[ng_off, na_off]);
                dev.cmd_bind_vertex_buffers(cmd, 0, &[self.nametag_vbuf.active_buffer()], &[0]);
                dev.cmd_bind_index_buffer(cmd, self.nametag_ibuf.active_buffer(), 0, vk::IndexType::UINT32);
                let mut bound_tag_tex: Option<VkTexHandle> = None;
                for c in frame.nametag_cmds {
                    if bound_tag_tex != Some(c.tex) {
                        bound_tag_tex = Some(c.tex);
                        let ds = self.lookup_ui_set_fast(c.tex);
                        bind_sets(cmd, self.pipelines.nametag_pl, 0, &[ds], &[ui_ubo_off as u32]);
                    }
                    draw_range(cmd, &c.index_range, 0);
                }
            }

            // Pass 5: Disjoint-Depth First-Person Arm / Held Item / Overlays
            if has_fp_pass {
                dev.cmd_set_viewport(cmd, 0, &[vp_fp]);
                let fp_light_off =
                    entity_light_base + frame.default_entity_light_slot * frame.entity_light_stride;
                if let (Some(((vb, vo), (ib, io))), Some(f_off)) = (fp_vi, fp_cam_off) {
                    let hand_pipeline = if frame.fp_translucent {
                        self.pipelines.p_entity_translucent
                    } else {
                        self.pipelines.p_entity
                    };
                    bind_pipeline(cmd, hand_pipeline);
                    bind_sets(
                        cmd,
                        self.pipelines.entity_pl,
                        0,
                        &[camera_set, textures.fp_tex, textures.lightmap, entity_light_set],
                        &[f_off, fp_light_off],
                    );
                    bind_mesh(cmd, vb, vo, ib, io);
                    dev.cmd_draw_indexed(cmd, frame.fp_indices.len() as u32, 1, 0, 0, 0);
                    if frame.fp_glint
                        && let Some(g_off) = glint_item_off
                    {
                        bind_pipeline(cmd, self.pipelines.p_glint);
                        bind_sets(
                            cmd, self.pipelines.glint_pl, 0,
                            &[camera_set, textures.glint, glint_set], &[f_off, g_off],
                        );
                        dev.cmd_draw_indexed(cmd, frame.fp_indices.len() as u32, 1, 0, 0, 0);
                    }
                }
                if let (Some(((vb, vo), (ib, io))), Some(f_off)) = (fp_extra_vi, fp_cam_off) {
                    bind_pipeline(cmd, self.pipelines.p_entity);
                    bind_sets(cmd, self.pipelines.entity_pl, 0, &[camera_set], &[f_off]);
                    bind_sets(
                        cmd, self.pipelines.entity_pl, 2,
                        &[textures.lightmap, entity_light_set], &[fp_light_off],
                    );
                    bind_mesh(cmd, vb, vo, ib, io);
                    for c in frame.fp_extra_cmds {
                        let ds = self.tex2d_cache[&c.tex];
                        bind_sets(cmd, self.pipelines.entity_pl, 1, &[ds], &[]);
                        draw_range(cmd, &c.index_range, 0);
                    }
                }
                if let (Some(((vb, vo), (ib, io))), Some(ov_off)) = (fp_overlay_vi, fp_ov_cam_off) {
                    let ov_light_off = entity_light_base
                        + frame.fullbright_unshaded_light_slot * frame.entity_light_stride;
                    bind_pipeline(cmd, self.pipelines.p_fp_overlay);
                    bind_sets(cmd, self.pipelines.entity_pl, 0, &[camera_set], &[ov_off]);
                    bind_sets(
                        cmd, self.pipelines.entity_pl, 2,
                        &[textures.fullbright_lm, entity_light_set], &[ov_light_off],
                    );
                    bind_mesh(cmd, vb, vo, ib, io);
                    for c in frame.fp_overlay_cmds {
                        let ds = self.tex2d_cache[&c.tex];
                        bind_sets(cmd, self.pipelines.entity_pl, 1, &[ds], &[]);
                        draw_range(cmd, &c.index_range, 0);
                    }
                }
                dev.cmd_set_viewport(cmd, 0, &[vp_full]);
            }

            #[cfg(test)]
            if gpu_prof_active && !shader_active {
                dev.cmd_write_timestamp(
                    cmd,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    self.gpu_prof_pool,
                    gpu_prof_qbase + 7,
                );
            }

            let ui_pipeline = if crate::post_process::has_gui_blur(frame.world_blur) {
                self.pipelines.p_ui_panel
            } else {
                self.pipelines.p_ui_depth
            };
            // Pass 6: 3-Layer Retained / Arena-Streamed 2D HUD + Overlays / Screens
            if !frame.pre_hud_cmds.is_empty()
                || !frame.hud_static_cmds.is_empty()
                || !frame.ui_cmds.is_empty()
            {
                let mut bound_invert = false;
                let mut bound_ui_tex: Option<VkTexHandle> = None;
                bind_pipeline(cmd, ui_pipeline);
                let ui_off_u32 = ui_ubo_off as u32;
                let (pre_vb, pre_vo, pre_ib, pre_io, pre_cmds) = match pre_hud_dyn_vi {
                    Some(((vb, vo), (ib, io))) => (vb, vo, ib, io, frame.pre_hud_cmds),
                    None => (vk::Buffer::null(), 0, vk::Buffer::null(), 0, &[][..]),
                };
                let (ui_vb, ui_vo, ui_ib, ui_io) = match ui_dyn_vi {
                    Some(((vb, vo), (ib, io))) => (vb, vo, ib, io),
                    None => (self.ui_vbuf.active_buffer(), 0, self.ui_ibuf.active_buffer(), 0),
                };
                for (vbuf, voff, ibuf, ioff, cmds) in [
                    (pre_vb, pre_vo, pre_ib, pre_io, pre_cmds),
                    (
                        self.hud_static_vbuf.active_buffer(),
                        0,
                        self.hud_static_ibuf.active_buffer(),
                        0,
                        frame.hud_static_cmds,
                    ),
                    (ui_vb, ui_vo, ui_ib, ui_io, frame.ui_cmds),
                ] {
                    if cmds.is_empty() {
                        continue;
                    }
                    dev.cmd_bind_vertex_buffers(cmd, 0, &[vbuf], &[voff]);
                    dev.cmd_bind_index_buffer(cmd, ibuf, ioff, vk::IndexType::UINT32);
                    for c in cmds {
                        if c.invert_blend != bound_invert {
                            bound_invert = c.invert_blend;
                            bind_pipeline(
                                cmd,
                                if bound_invert {
                                    self.pipelines.p_crosshair_invert_depth
                                } else {
                                    ui_pipeline
                                },
                            );
                        }
                        if bound_ui_tex != Some(c.tex) {
                            bound_ui_tex = Some(c.tex);
                            let ds = self.lookup_ui_set_fast(c.tex);
                            bind_sets(cmd, self.pipelines.ui_pl, 0, &[ds], &[ui_off_u32]);
                        }
                        draw_range(cmd, &c.index_range, 0);
                    }
                }
            }

            // Pass 6b: 3D Inventory Player Paper Doll (`GuiInventory.drawEntityOnScreen`)
            if let (Some(pd), Some(((vb, vo), (ib, io))), Some(p_off)) =
                (frame.paper_doll.as_ref(), pd_vi, pd_cam_off)
                && !pd.cmds.is_empty()
                && extent.width > 0
                && extent.height > 0
            {
                let sc_x = pd.scissor_px[0].min(extent.width.saturating_sub(1));
                let sc_y = pd.scissor_px[1].min(extent.height.saturating_sub(1));
                let sc_w = pd.scissor_px[2].min(extent.width.saturating_sub(sc_x));
                let sc_h = pd.scissor_px[3].min(extent.height.saturating_sub(sc_y));
                if sc_w > 0 && sc_h > 0 {
                    let pd_rect = vk::Rect2D {
                        offset: vk::Offset2D {
                            x: sc_x as i32,
                            y: sc_y as i32,
                        },
                        extent: vk::Extent2D {
                            width: sc_w,
                            height: sc_h,
                        },
                    };
                    let clear_depth = vk::ClearAttachment {
                        aspect_mask: vk::ImageAspectFlags::DEPTH,
                        color_attachment: 0,
                        clear_value: vk::ClearValue {
                            depth_stencil: vk::ClearDepthStencilValue {
                                depth: 1.0,
                                stencil: 0,
                            },
                        },
                    };
                    let clear_rect = vk::ClearRect {
                        rect: pd_rect,
                        base_array_layer: 0,
                        layer_count: 1,
                    };
                    dev.cmd_clear_attachments(cmd, &[clear_depth], &[clear_rect]);
                    dev.cmd_set_scissor(cmd, 0, &[pd_rect]);
                    bind_pipeline(cmd, self.pipelines.p_paper_doll);
                    bind_sets(cmd, self.pipelines.entity_pl, 0, &[camera_set], &[p_off]);
                    bind_sets(cmd, self.pipelines.entity_pl, 2, &[textures.fullbright_lm], &[]);
                    bind_mesh(cmd, vb, vo, ib, io);
                    let mut cur_pipe = self.pipelines.p_paper_doll;
                    let mut bound_pd_tex: Option<VkTexHandle> = None;
                    let mut bound_pd_light = u32::MAX;
                    let mut any_opaque_glint = false;
                    let mut any_translucent = false;
                    for c in pd.cmds {
                        if c.additive || c.translucent {
                            any_translucent = true;
                            continue;
                        }
                        if bound_pd_tex != Some(c.tex) {
                            bound_pd_tex = Some(c.tex);
                            let ds_tex = self.tex2d_cache[&c.tex];
                            bind_sets(cmd, self.pipelines.entity_pl, 1, &[ds_tex], &[]);
                        }
                        let light_off =
                            entity_light_base + c.light_slot * frame.entity_light_stride;
                        if bound_pd_light != light_off {
                            bound_pd_light = light_off;
                            bind_sets(cmd, self.pipelines.entity_pl, 3, &[entity_light_set], &[light_off]);
                        }
                        let icnt = c.index_range.end - c.index_range.start;
                        dev.cmd_draw_indexed(cmd, icnt, 1, c.index_range.start, 0, 0);
                        if c.enchanted {
                            any_opaque_glint = true;
                        }
                    }
                    // Batch all enchanted paper-doll glints under a single `p_glint` bind (zero
                    // per-piece pipeline & descriptor bounces; exact `CompareOp::EQUAL` depth parity!).
                    if any_opaque_glint {
                        let mut bound_glint_pipe = false;
                        let mut bound_glint_off = u32::MAX;
                        for c in pd.cmds {
                            if !c.enchanted || c.translucent || c.additive {
                                continue;
                            }
                            let g_off = if c.is_armor_glint {
                                glint_pd_armor_off
                            } else {
                                glint_item_off
                            };
                            if let Some(go) = g_off {
                                if !bound_glint_pipe {
                                    bind_pipeline(cmd, self.pipelines.p_glint);
                                    cur_pipe = self.pipelines.p_glint;
                                    bound_glint_pipe = true;
                                }
                                if bound_glint_off != go {
                                    bound_glint_off = go;
                                    bind_sets(
                                        cmd, self.pipelines.glint_pl, 0,
                                        &[camera_set, textures.glint, glint_set], &[p_off, go],
                                    );
                                }
                                let icnt = c.index_range.end - c.index_range.start;
                                dev.cmd_draw_indexed(cmd, icnt, 1, c.index_range.start, 0, 0);
                            }
                        }
                        if bound_glint_pipe && any_translucent {
                            bind_sets(cmd, self.pipelines.entity_pl, 0, &[camera_set], &[p_off]);
                            bind_sets(cmd, self.pipelines.entity_pl, 2, &[textures.fullbright_lm], &[]);
                            bound_pd_tex = None;
                            bound_pd_light = u32::MAX;
                        }
                    }
                    if any_translucent {
                        for c in pd.cmds {
                            if !c.additive && !c.translucent {
                                continue;
                            }
                            let desired_pipe = if c.additive {
                                self.pipelines.p_entity_additive
                            } else {
                                self.pipelines.p_entity_translucent
                            };
                            if desired_pipe != cur_pipe {
                                bind_pipeline(cmd, desired_pipe);
                                cur_pipe = desired_pipe;
                            }
                            if bound_pd_tex != Some(c.tex) {
                                bound_pd_tex = Some(c.tex);
                                let ds_tex = self.tex2d_cache[&c.tex];
                                bind_sets(cmd, self.pipelines.entity_pl, 1, &[ds_tex], &[]);
                            }
                            let light_off =
                                entity_light_base + c.light_slot * frame.entity_light_stride;
                            if bound_pd_light != light_off {
                                bound_pd_light = light_off;
                                bind_sets(cmd, self.pipelines.entity_pl, 3, &[entity_light_set], &[light_off]);
                            }
                            let icnt = c.index_range.end - c.index_range.start;
                            dev.cmd_draw_indexed(cmd, icnt, 1, c.index_range.start, 0, 0);
                        }
                    }
                    dev.cmd_set_scissor(cmd, 0, &[scissor]);
                }
            }

            // Pass 6b2: 3D Enchanting Table `ModelBook` (`GuiEnchantment.java:81-137`)
            if let (Some(bk), Some(((vb, vo), (ib, io))), Some(b_off)) =
                (frame.gui_3d_book.as_ref(), book_vi, book_cam_off)
                && !bk.indices.is_empty()
                && extent.width > 0
                && extent.height > 0
            {
                let sc_x = bk.scissor_px[0].min(extent.width.saturating_sub(1));
                let sc_y = bk.scissor_px[1].min(extent.height.saturating_sub(1));
                let sc_w = bk.scissor_px[2].min(extent.width.saturating_sub(sc_x));
                let sc_h = bk.scissor_px[3].min(extent.height.saturating_sub(sc_y));
                if sc_w > 0 && sc_h > 0 {
                    let bk_rect = vk::Rect2D {
                        offset: vk::Offset2D {
                            x: sc_x as i32,
                            y: sc_y as i32,
                        },
                        extent: vk::Extent2D {
                            width: sc_w,
                            height: sc_h,
                        },
                    };
                    let clear_depth = vk::ClearAttachment {
                        aspect_mask: vk::ImageAspectFlags::DEPTH,
                        color_attachment: 0,
                        clear_value: vk::ClearValue {
                            depth_stencil: vk::ClearDepthStencilValue {
                                depth: 1.0,
                                stencil: 0,
                            },
                        },
                    };
                    let clear_rect = vk::ClearRect {
                        rect: bk_rect,
                        base_array_layer: 0,
                        layer_count: 1,
                    };
                    dev.cmd_clear_attachments(cmd, &[clear_depth], &[clear_rect]);
                    dev.cmd_set_scissor(cmd, 0, &[bk_rect]);
                    let ds_tex = self.tex2d_cache[&bk.tex];
                    let light_off =
                        entity_light_base + bk.light_slot * frame.entity_light_stride;
                    bind_pipeline(cmd, self.pipelines.p_paper_doll);
                    bind_sets(
                        cmd, self.pipelines.entity_pl, 0,
                        &[camera_set, ds_tex, textures.fullbright_lm, entity_light_set], &[b_off, light_off],
                    );
                    bind_mesh(cmd, vb, vo, ib, io);
                    dev.cmd_draw_indexed(cmd, bk.indices.len() as u32, 1, 0, 0, 0);
                    dev.cmd_set_scissor(cmd, 0, &[scissor]);
                }
            }

            // Pass 6c: Post-Paper-Doll 2D Overlay (cursor dragged item + hover tooltip)
            if !frame.post_doll_cmds.is_empty()
                && let Some(((vb, vo), (ib, io))) = post_doll_vi
            {
                let mut bound_invert = false;
                let mut bound_pd_ui_tex: Option<VkTexHandle> = None;
                let ui_off_u32 = ui_ubo_off as u32;
                bind_pipeline(cmd, ui_pipeline);
                bind_mesh(cmd, vb, vo, ib, io);
                for c in frame.post_doll_cmds {
                    if c.invert_blend != bound_invert {
                        bound_invert = c.invert_blend;
                        bind_pipeline(
                            cmd,
                            if bound_invert {
                                self.pipelines.p_crosshair_invert_depth
                            } else {
                                ui_pipeline
                            },
                        );
                    }
                    if bound_pd_ui_tex != Some(c.tex) {
                        bound_pd_ui_tex = Some(c.tex);
                        let ds = self.lookup_ui_set_fast(c.tex);
                        bind_sets(cmd, self.pipelines.ui_pl, 0, &[ds], &[ui_off_u32]);
                    }
                    draw_range(cmd, &c.index_range, 0);
                }
            }

            if !record_as_secondary {
                dev.cmd_end_render_pass(primary_cmd);
                #[cfg(test)]
                if gpu_prof_active {
                    dev.cmd_write_timestamp(
                        primary_cmd,
                        vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                        self.gpu_prof_pool,
                        gpu_prof_qbase + 8,
                    );
                }
                if !shader_active
                    && let Some(ref hj) = hiz_job
                    && active_depth_view != vk::ImageView::null()
                    && let Some(ref hiz_arc) = self.hiz
                    && let Ok(mut h) = hiz_arc.lock()
                {
                    h.record_world_depth(primary_cmd, self.queue, extent, active_depth_view, hj);
                }
                #[cfg(test)]
                if gpu_prof_active {
                    dev.cmd_write_timestamp(
                        primary_cmd,
                        vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                        self.gpu_prof_pool,
                        gpu_prof_qbase + 9,
                    );
                }
            }
            dev.end_command_buffer(cmd).map_err(|e| format!("end cmd: {e:?}"))?;
            }
            if let Some(key) = bindings {
                self.frames[slot_idx].foreground.remember(key, frame);
            }
        }

        // All frames take the same fence, submission and presentation path.
        unsafe {
            let dev = &self.device;
            if use_offscreen_secondary {
                // Headless secondary-command-buffer parity verification path: wrap `sec_cmd` in
                // primary `cmd_execute_commands` and submit to offscreen target.
                dev.reset_command_pool(primary_pool, vk::CommandPoolResetFlags::empty())
                    .map_err(|e| format!("reset primary offscreen pool: {e:?}"))?;
                dev.begin_command_buffer(
                    primary_cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(|e| format!("begin primary offscreen cmd: {e:?}"))?;
                record_pending_tex_copies(dev, primary_cmd, &recorded_tex_copies);
                record_pending_buf_copies(dev, primary_cmd, &recorded_buf_copies);
                if !shader_active
                    && let Some(ref hj) = hiz_job
                    && let Some(ref hiz_arc) = self.hiz
                    && let Ok(mut h) = hiz_arc.lock()
                {
                    h.record_cull(primary_cmd, extent, hj);
                }
                let clear_values = frame_clear_values(frame.clear_rgb);
                let rp_begin = vk::RenderPassBeginInfo::default()
                    .render_pass(async_resolve_rp.unwrap_or(render_pass))
                    .framebuffer(framebuffer)
                    .render_area(scissor)
                    .clear_values(&clear_values);
                record_wrapped_pass(dev, primary_cmd, &rp_begin, (!clear_only).then_some(sec_cmd));
                if !shader_active
                    && let Some(ref hj) = hiz_job
                    && active_depth_view != vk::ImageView::null()
                    && let Some(ref hiz_arc) = self.hiz
                    && let Ok(mut h) = hiz_arc.lock()
                {
                    h.record_world_depth(primary_cmd, self.queue, extent, active_depth_view, hj);
                }
                dev.end_command_buffer(primary_cmd)
                    .map_err(|e| format!("end primary offscreen cmd: {e:?}"))?;
                dev.reset_fences(&[fence])
                    .map_err(|e| format!("reset fence: {e:?}"))?;
                let cmd_bufs = [primary_cmd];
                let submit = vk::SubmitInfo::default().command_buffers(&cmd_bufs);
                dev.queue_submit(self.queue, &[submit], fence).map_err(|e| {
                    if e == vk::Result::ERROR_DEVICE_LOST {
                        self.device_lost.store(true, Ordering::Release);
                    }
                    format!("queue_submit offscreen sec: {e:?}")
                })?;
                self.slot_fence_pending[slot_idx].store(true, Ordering::Release);
            } else if !use_async_secondary {
                // Submit directly to VkQueue (Dual-Queue Q0, sync windowed, or offscreen primary path)
                dev.reset_fences(&[fence])
                    .map_err(|e| format!("reset fence: {e:?}"))?;
                let cmd_bufs = [if direct_clear { clear_primary } else { primary_cmd }];
                if let Some(acq) = dual_queue_acq {
                    let wait_sems = [acq.img_avail_sem];
                    let wait_stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
                    let sig_sems = [acq.render_done_sem];
                    let submit = vk::SubmitInfo::default()
                        .wait_semaphores(&wait_sems)
                        .wait_dst_stage_mask(&wait_stages)
                        .command_buffers(&cmd_bufs)
                        .signal_semaphores(&sig_sems);
                    dev.queue_submit(self.queue, &[submit], fence).map_err(|e| {
                        if e == vk::Result::ERROR_DEVICE_LOST {
                            self.device_lost.store(true, Ordering::Release);
                        }
                        format!("queue_submit dual-queue: {e:?}")
                    })?;
                    self.slot_fence_pending[slot_idx].store(true, Ordering::Release);
                    self.slot_acq_sem[slot_idx] = Some(acq.acq_sem_idx);
                } else if let Some((_, _, _, render_done_sem)) = swapchain_present {
                    let wait_sems = [img_avail_sem];
                    let wait_stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
                    let sig_sems = [render_done_sem];
                    let submit = vk::SubmitInfo::default()
                        .wait_semaphores(&wait_sems)
                        .wait_dst_stage_mask(&wait_stages)
                        .command_buffers(&cmd_bufs)
                        .signal_semaphores(&sig_sems);
                    dev.queue_submit(self.queue, &[submit], fence).map_err(|e| {
                        if e == vk::Result::ERROR_DEVICE_LOST {
                            self.device_lost.store(true, Ordering::Release);
                        }
                        format!("queue_submit: {e:?}")
                    })?;
                    self.slot_fence_pending[slot_idx].store(true, Ordering::Release);
                } else {
                    let submit = vk::SubmitInfo::default().command_buffers(&cmd_bufs);
                    dev.queue_submit(self.queue, &[submit], fence).map_err(|e| {
                        if e == vk::Result::ERROR_DEVICE_LOST {
                            self.device_lost.store(true, Ordering::Release);
                        }
                        format!("queue_submit offscreen: {e:?}")
                    })?;
                    self.slot_fence_pending[slot_idx].store(true, Ordering::Release);
                }
            }
        }
        let encode_submit_ns = t_enc.elapsed().as_nanos() as u64;

        let cur_seq = self.frame_seq;
        if frame.cloud_uses_gpu_cache && frame.cloud_index_count > 0 {
            self.cloud_vbuf.mark_read(cur_seq, slot_idx);
            self.cloud_ibuf.mark_read(cur_seq, slot_idx);
        }
        if nametag_dyn_offs.is_some() {
            self.nametag_vbuf.mark_read(cur_seq, slot_idx);
            self.nametag_ibuf.mark_read(cur_seq, slot_idx);
        }
        if !frame.hud_static_cmds.is_empty() {
            self.hud_static_vbuf.mark_read(cur_seq, slot_idx);
            self.hud_static_ibuf.mark_read(cur_seq, slot_idx);
        }
        if !frame.ui_cmds.is_empty() && ui_dyn_vi.is_none() {
            self.ui_vbuf.mark_read(cur_seq, slot_idx);
            self.ui_ibuf.mark_read(cur_seq, slot_idx);
        }
        if has_gpu_particles {
            self.particle_inst_buf.mark_read(cur_seq, slot_idx);
        }
        if frame.retained_entity_box_count > 0 {
            self.retained_entity_box_buf.mark_read(cur_seq, slot_idx);
        }
        if retained_lit_vi.is_some() {
            self.retained_lit_vbuf.mark_read(cur_seq, slot_idx);
            self.retained_lit_ibuf.mark_read(cur_seq, slot_idx);
        }
        #[cfg(test)]
        if gpu_prof_active {
            self.last_gpu_prof_slot = Some(slot_idx);
        }
        self.frame_idx = self.frame_idx.wrapping_add(1);
        self.frame_seq = self.frame_seq.wrapping_add(1);
        self.last_hiz_cmds_loc = hiz_cmds_loc_for_frame;
        self.slot_hiz_cull_meta[slot_idx] = hiz_feedback;
        self.hiz_has_prev_frame = hiz_feedback.is_some();
        if self.hiz_has_prev_frame {
            self.hiz_prev_cam_vp = frame.camera_uniform.view_proj;
            self.hiz_prev_vp = sp_hiz_vp.unwrap_or(frame.camera_uniform.view_proj);
            self.hiz_prev_cam_pos = [cur_cam[0], cur_cam[1], cur_cam[2]];
            self.hiz_prev_chunks_version = frame.chunks_version;
            self.hiz_prev_has_fp_pass = if shader_active { false } else { has_fp_pass };
        }

        // 4. Hand off present to Stage-3 `valk-vk-present` thread (Dual-Queue Q1 or
        //    single-queue secondary) OR present synchronously when `VALKYRIA_ASYNC_PRESENT=0`.
        let mut handoff_ns = 0;
        let present_ns = if let Some(acq) = dual_queue_acq
            && let Some(ref ap) = self.async_present
        {
            ap.shared.submitted_seq.store(cur_seq, Ordering::Release);
            if let Some(ref tx) = ap.tx {
                let handoff = Instant::now();
                tx.send(PresentMsg::PresentDual {
                    image_index: acq.image_index,
                    render_done_sem: acq.render_done_sem,
                    retired_acq_sem,
                    sc_gen: acq.sc_gen,
                })
                .map_err(|_| "dual-queue present thread disconnected".to_string())?;
                handoff_ns = handoff.elapsed().as_nanos() as u64;
                recovery_guard.cancel_dual = None;
            }
            ap.shared.last_present_ns.load(Ordering::Relaxed)
        } else if use_async_secondary
            && let Some(ref ap) = self.async_present
        {
            // Pre-reset `async_rp_pool` and `fence` on Thread 2 while Thread 3 finishes the
            // prior frame's `vkQueuePresentKHR` (guaranteed idle after `wait_fence_safe`!).
            let async_rp_pool = self.frames[slot_idx].async_rp_pool;
            let async_rp_cmd = self.frames[slot_idx].async_rp_cmd;
            unsafe {
                self.device
                    .reset_command_pool(async_rp_pool, vk::CommandPoolResetFlags::empty())
                    .map_err(|e| format!("reset async_rp_pool: {e:?}"))?;
                self.device
                    .reset_fences(&[fence])
                    .map_err(|e| format!("reset async fence: {e:?}"))?;
            }
            if let Some(ref tx) = ap.tx {
                let handoff = Instant::now();
                tx.send(PresentMsg::SubmitHot {
                    slot_idx,
                    p_cmd: async_rp_cmd,
                    pre_rp_cmd: shader_pre_cmd,
                    sec_cmd: (!clear_only).then_some(sec_cmd),
                    resolve_rp: async_resolve_rp,
                    clear_rgb: frame.clear_rgb,
                    recorded_extent: extent,
                    seq: cur_seq,
                    req_w: frame.width,
                    req_h: frame.height,
                    tex_copies: recorded_tex_copies,
                    buf_copies: recorded_buf_copies,
                    hiz_job: if shader_active { None } else { hiz_job },
                })
                .map_err(|_| "async present thread disconnected".to_string())?;
                handoff_ns = handoff.elapsed().as_nanos() as u64;
                recovery_guard.return_slot = None;
            }
            ap.shared.last_present_ns.load(Ordering::Relaxed)
        } else {
            let t_pres = Instant::now();
            if let Some((swapchain_raw, swapchain_loader, image_index, render_done_sem)) =
                swapchain_present
            {
                let sig_sems = [render_done_sem];
                let swapchains = [swapchain_raw];
                let img_indices = [image_index];
                let present_info = vk::PresentInfoKHR::default()
                    .wait_semaphores(&sig_sems)
                    .swapchains(&swapchains)
                    .image_indices(&img_indices);
                let pres = unsafe { swapchain_loader.queue_present(self.queue, &present_info) };
                if matches!(
                    pres,
                    Err(vk::Result::ERROR_OUT_OF_DATE_KHR)
                        | Err(vk::Result::ERROR_FULL_SCREEN_EXCLUSIVE_MODE_LOST_EXT)
                        | Ok(true)
                ) {
                    if matches!(pres, Err(vk::Result::ERROR_FULL_SCREEN_EXCLUSIVE_MODE_LOST_EXT))
                        && let Some(ref mut sc_mut) = self.swapchain
                    {
                        sc_mut.fse_acquired = false;
                        sc_mut.fse_desired = false;
                        sc_mut.fse_retry_on_resize = false;
                    }
                    let vsync = self.swapchain.as_ref().map(|s| s.vsync).unwrap_or(false);
                    self.resize_inner(frame.width, frame.height, vsync, true);
                }
            }
            t_pres.elapsed().as_nanos() as u64
        };

        if live_trial && self.foreground_policy.sampling() {
            // Include the wait for frame ownership, recording and presentation
            // handoff. The sampled present duration overlaps those stages.
            self.foreground_policy.observe(frame_wait_start.elapsed().as_nanos() as u64, reuse);
        }
        Ok(VkFastTimings {
            slot_ns,
            fence_ns,
            image_wait_ns,
            handoff_ns,
            reused_foreground: reuse,
            wait_ns,
            upload_ns,
            acquire_ns,
            encode_submit_ns,
            present_ns,
        })
    }
}
