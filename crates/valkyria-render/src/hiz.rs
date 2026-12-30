//! Hierarchical depth culling for the Vulkan renderer.
//!
//! Two compute passes reduce the depth image to mips 0–4 and 5–10.
//! Devices with indirect-count support can compact visible commands.
//! The fallback marks hidden draws by setting their instance count to zero.

use ash::vk;
use bytemuck::{Pod, Zeroable};

use crate::vk_fast::{MAX_FRAMES_IN_FLIGHT, compile_wgsl_module, find_memory_type};

/// Maximum mip levels in the power-of-two Hi-Z pyramid (up to `1024×1024` -> 11 mips `0..=10`).
pub(crate) const MAX_HIZ_MIPS: usize = 11;

/// Maximum per-slab solid/cutout draw ranges compacted in one GPU pass via `DrawIndexedIndirectCount`.
pub(crate) const MAX_HIZ_COMPACT_RANGES: usize = 16;

// Vulkan permits both uniform and storage offset alignment up to 256 bytes.
// The stats records and the trailing SPD uniform share one allocation.
const STATS_STRIDE: usize = 256;
const SPD_UBO_OFFSET: u64 = (MAX_FRAMES_IN_FLIGHT * STATS_STRIDE) as u64;

const CMD_BYTES: u64 = size_of::<crate::DrawIndexedIndirectArgs>() as u64;
const BOUNDS_BYTES: u64 = size_of::<GpuCullBounds>() as u64;
const COUNT_BYTES: u64 = size_of::<[u32; MAX_HIZ_COMPACT_RANGES]>() as u64;

pub(crate) fn max_cull_commands(limits: &vk::PhysicalDeviceLimits) -> u32 {
    let storage = limits.max_storage_buffer_range / BOUNDS_BYTES.max(CMD_BYTES) as u32;
    storage.min(limits.max_compute_work_group_count[0].saturating_mul(64))
}

// Each binding starts at the dynamic offset supplied to vkCmdBindDescriptorSets.
// The compact output may cover only a prefix of the indirect stream.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct CullRanges {
    bounds: u64,
    commands: u64,
    compact: u64,
}

impl CullRanges {
    fn new(command_count: u32, compact_count: u32) -> Self {
        debug_assert!(command_count > 0 && compact_count <= command_count);
        Self {
            bounds: u64::from(command_count) * BOUNDS_BYTES,
            commands: u64::from(command_count) * CMD_BYTES,
            compact: u64::from(compact_count) * CMD_BYTES,
        }
    }
}

#[test]
fn cull_ranges_follow_the_active_slices_at_nonzero_offsets() {
    let inplace = CullRanges::new(1024, 0);
    assert_eq!(inplace.commands, 1024 * 20);
    assert_eq!(inplace.bounds, 1024 * 32);
    assert_eq!(inplace.compact, 0);
    let compact = CullRanges::new(1024, 513);
    assert_ne!(compact, inplace);
    assert_eq!(compact.compact, 513 * 20);
    assert_eq!(COUNT_BYTES, 64);
    let mut end = 768_u64;
    for bytes in [compact.commands, compact.bounds, compact.compact, COUNT_BYTES] {
        let offset = end.next_multiple_of(256);
        end = offset.checked_add(bytes).unwrap();
        assert!(bytes > 0 && end <= 65536);
    }
    assert_eq!(SPD_UBO_OFFSET % 256, 0);
    assert_eq!(STATS_STRIDE % 256, 0);
}

#[test]
fn cull_dispatch_obeys_storage_and_workgroup_limits() {
    let mut limits = vk::PhysicalDeviceLimits::default();
    limits.max_storage_buffer_range = 4096;
    limits.max_compute_work_group_count[0] = 8;
    assert_eq!(max_cull_commands(&limits), 128);
    limits.max_compute_work_group_count[0] = 1;
    assert_eq!(max_cull_commands(&limits), 64);
}

/// Per-MDI-command conservative world-space AABB uploaded alongside `DrawIndexedIndirectArgs`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuCullBounds {
    pub bmin: [f32; 3],
    /// `0` = eligible for GPU Hi-Z occlusion test; `1` = always visible (near camera or translucent).
    pub always_visible: u32,
    pub bmax: [f32; 3],
    pub _pad: u32,
}

/// Uniform block for `HIZ_CULL_WGSL` and `HIZ_CULL_COMPACT_WGSL`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct HizCullUniform {
    pub prev_view_proj: [[f32; 4]; 4],
    /// `[hiz_w, hiz_h, mip_count, cmd_count]` (filled at record time when pyramid dimensions are known).
    pub hiz_info: [u32; 4],
    /// `[history (1=conservative, 2=static), prev_has_fp_pass, range_count, packed_dispatch]`
    pub flags: [u32; 4],
    /// `[cmd_start, cmd_count, first_group, end_group]` for each compacted slab draw range (`0..num_compact_ranges`).
    pub ranges: [[u32; 4]; MAX_HIZ_COMPACT_RANGES],
}

/// For uneven slabs the 2-D rectangle dispatches many empty workgroups.
/// Prefixes let a whole workgroup select its slab with one uniform lookup
/// sequence. Keep the rectangular path for balanced loads and large grids.
fn compact_dispatch(ranges: &mut [[u32; 4]]) -> (u32, u32, bool) {
    let mut total = 0;
    let mut longest = 0;
    for r in ranges.iter_mut() {
        let groups = r[1].div_ceil(64);
        r[2] = total;
        total += groups;
        r[3] = total;
        longest = longest.max(groups);
    }
    let count = ranges.len() as u32;
    if total > 0 && total <= 65535 && total * 3 <= longest * count * 2 {
        (total, 1, true)
    } else {
        (longest.max(1), count, false)
    }
}

#[test]
fn compact_dispatch_covers_each_command_once_even_with_empty_slabs() {
    for (counts, expected) in [
        ([1, 0, 640, 65], (13, 1, true)),
        ([64, 40, 63, 1], (1, 4, false)),
        ([65, 64, 1, 1], (5, 1, true)),
    ] {
        let mut ranges = counts.map(|n| [0, n, 0, 0]);
        let (x, y, packed) = compact_dispatch(&mut ranges);
        assert_eq!((x, y, packed), expected);
        let mut hits = counts.map(|n| vec![0; n as usize]);
        for row in 0..y {
            for group in 0..x {
                let r = if packed {
                    ranges.iter().position(|v| group < v[3]).unwrap()
                } else {
                    row as usize
                };
                let base = if packed { group - ranges[r][2] } else { group };
                for i in base * 64..((base + 1) * 64).min(counts[r]) {
                    hits[r][i as usize] += 1;
                }
            }
        }
        assert!(hits.iter().flatten().all(|&n| n == 1));
    }
    let mut large = [[0, 1, 0, 0], [1, 65535 * 64, 0, 0]];
    assert_eq!(compact_dispatch(&mut large), (65535, 2, false));
}

#[test]
fn both_occlusion_kernels_validate_without_a_gpu() {
    for source in [HIZ_CULL_WGSL, HIZ_CULL_COMPACT_WGSL] {
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    }
}

/// Only terrain-only depth may survive another frame. Exact transforms are
/// required even when the CPU can reuse a padded-frustum draw list.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct TerrainDepthKey {
    pub view_proj: [[f32; 4]; 4],
    pub camera: [f32; 3],
    pub draws: u64,
    pub chunks: u64,
    pub min_section_y: i32,
    pub hand_depth_range: bool,
}

/// Per-frame GPU Hi-Z cull + depth-pyramid build instructions passed into `p_cmd` recording.
#[derive(Clone, Copy)]
pub(crate) struct HizFrameJob {
    pub slot_idx: usize,
    pub enable_cull: bool,
    pub terrain_depth: Option<TerrainDepthKey>,
    pub prev_has_fp_pass: bool,
    pub prev_view_proj: [[f32; 4]; 4],
    pub ubo_buf: vk::Buffer,
    pub ubo_off: u64,
    pub ubo_ptr: *mut u8,
    pub bounds_off: u64,
    pub cmds_buf: vk::Buffer,
    pub cmds_off: u64,
    pub cmd_count: u32,
    /// When `compact_num_ranges > 0`, surviving commands in `compact_ranges[..compact_num_ranges]`
    /// are stream-compacted into `dst_cmds_buf` and per-range counts written to `counts_buf` for
    /// `vkCmdDrawIndexedIndirectCount`.
    pub dst_cmds_buf: vk::Buffer,
    pub dst_cmds_off: u64,
    pub counts_buf: vk::Buffer,
    pub counts_off: u64,
    pub compact_num_ranges: u32,
    pub compact_copy_cmds: u32,
    pub compact_ranges: [[u32; 4]; MAX_HIZ_COMPACT_RANGES],
}

unsafe impl Send for HizFrameJob {}

// Two depth reductions build mips 0–4 and 5–10.
const HIZ_SPD_HI_WGSL: &str = include_str!("hiz/depth_hi.wgsl");
const HIZ_SPD_LO_WGSL: &str = include_str!("hiz/depth_lo.wgsl");

// Both dispatch paths use the same bounds test. The fallback clears instance
// counts in place, while compact writes visible draws into a separate buffer.
const HIZ_CULL_WGSL: &str = concat!(
    include_str!("hiz/occlusion.wgsl"),
    include_str!("hiz/in_place.wgsl"),
);
const HIZ_CULL_COMPACT_WGSL: &str = concat!(
    include_str!("hiz/occlusion.wgsl"),
    include_str!("hiz/compact.wgsl"),
);

#[inline]
fn prev_pow2(v: u32) -> u32 {
    let v = v.max(1);
    1u32 << (31 - v.leading_zeros())
}

pub(crate) struct HizGpuState {
    device: ash::Device,
    mem_props: vk::PhysicalDeviceMemoryProperties,
    spd_hi_dsl: vk::DescriptorSetLayout,
    spd_lo_dsl: vk::DescriptorSetLayout,
    cull_dsl: vk::DescriptorSetLayout,
    cull_compact_dsl: vk::DescriptorSetLayout,
    spd_hi_pl: vk::PipelineLayout,
    spd_lo_pl: vk::PipelineLayout,
    cull_pl: vk::PipelineLayout,
    cull_compact_pl: vk::PipelineLayout,
    p_spd_hi: vk::Pipeline,
    p_spd_lo: vk::Pipeline,
    p_cull: vk::Pipeline,
    p_cull_compact: vk::Pipeline,
    depth_sampler: vk::Sampler,
    desc_pool: vk::DescriptorPool,
    cull_sets: [vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
    cull_compact_sets: [vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
    spd_hi_sets: [vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
    spd_lo_sets: [vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
    // A cached descriptor is valid only for this frame slot, arena and range.
    bound_cull_arena: [Option<(vk::Buffer, CullRanges)>; MAX_FRAMES_IN_FLIGHT],
    bound_depth_view: [vk::ImageView; MAX_FRAMES_IN_FLIGHT],
    // Tiny HOST_CACHED buffer: per-slot atomic cull stats (`[culled_cmds, culled_tris, 0, 0]`,
    // STATS_STRIDE bytes per slot) + static SpdParams UBO at SPD_UBO_OFFSET.
    stats_buf: vk::Buffer,
    stats_mem: vk::DeviceMemory,
    stats_mapped: *mut u32,
    // Power-of-two `R32_SFLOAT` Hi-Z pyramid image & views (allocated lazily on first heavy scene)
    src_extent: vk::Extent2D,
    hiz_w: u32,
    hiz_h: u32,
    mip_count: u32,
    hiz_image: vk::Image,
    hiz_mem: vk::DeviceMemory,
    hiz_full_view: vk::ImageView,
    hiz_mip_views: Vec<vk::ImageView>,
    valid: bool,
    terrain_depth: Option<TerrainDepthKey>,
    #[cfg(test)]
    pub(crate) depth_builds: usize,
    image_initialized: bool,
}

impl HizGpuState {
    pub(crate) fn new(
        device: &ash::Device,
        mem_props: vk::PhysicalDeviceMemoryProperties,
    ) -> Result<Self, String> {
        let cs = vk::ShaderStageFlags::COMPUTE;
        let bind = |binding: u32, ty: vk::DescriptorType| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding)
                .descriptor_type(ty)
                .descriptor_count(1)
                .stage_flags(cs)
        };
        let make_dsl = |bindings: &[vk::DescriptorSetLayoutBinding], label: &str| -> Result<vk::DescriptorSetLayout, String> {
            unsafe {
                device
                    .create_descriptor_set_layout(
                        &vk::DescriptorSetLayoutCreateInfo::default().bindings(bindings),
                        None,
                    )
                    .map_err(|e| format!("{label}: {e:?}"))
            }
        };
        let make_pl = |dsl: vk::DescriptorSetLayout, label: &str| -> Result<vk::PipelineLayout, String> {
            let dsls = [dsl];
            unsafe {
                device
                    .create_pipeline_layout(
                        &vk::PipelineLayoutCreateInfo::default().set_layouts(&dsls),
                        None,
                    )
                    .map_err(|e| format!("{label}: {e:?}"))
            }
        };

        let spd_hi_dsl = make_dsl(
            &[
                bind(0, vk::DescriptorType::UNIFORM_BUFFER),
                bind(1, vk::DescriptorType::SAMPLED_IMAGE),
                bind(2, vk::DescriptorType::STORAGE_IMAGE),
                bind(3, vk::DescriptorType::STORAGE_IMAGE),
                bind(4, vk::DescriptorType::STORAGE_IMAGE),
                bind(5, vk::DescriptorType::STORAGE_IMAGE),
                bind(6, vk::DescriptorType::STORAGE_IMAGE),
                bind(7, vk::DescriptorType::SAMPLER),
            ],
            "hiz spd_hi dsl",
        )?;
        let spd_lo_dsl = make_dsl(
            &[
                bind(0, vk::DescriptorType::UNIFORM_BUFFER),
                bind(1, vk::DescriptorType::SAMPLED_IMAGE),
                bind(2, vk::DescriptorType::STORAGE_IMAGE),
                bind(3, vk::DescriptorType::STORAGE_IMAGE),
                bind(4, vk::DescriptorType::STORAGE_IMAGE),
                bind(5, vk::DescriptorType::STORAGE_IMAGE),
                bind(6, vk::DescriptorType::STORAGE_IMAGE),
                bind(7, vk::DescriptorType::STORAGE_IMAGE),
            ],
            "hiz spd_lo dsl",
        )?;
        let cull_dsl = make_dsl(
            &[
                bind(0, vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC),
                bind(1, vk::DescriptorType::SAMPLED_IMAGE),
                bind(2, vk::DescriptorType::STORAGE_BUFFER_DYNAMIC),
                bind(3, vk::DescriptorType::STORAGE_BUFFER_DYNAMIC),
                bind(4, vk::DescriptorType::STORAGE_BUFFER),
            ],
            "hiz cull dsl",
        )?;
        let cull_compact_dsl = make_dsl(
            &[
                bind(0, vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC),
                bind(1, vk::DescriptorType::SAMPLED_IMAGE),
                bind(2, vk::DescriptorType::STORAGE_BUFFER_DYNAMIC),
                bind(3, vk::DescriptorType::STORAGE_BUFFER_DYNAMIC),
                bind(4, vk::DescriptorType::STORAGE_BUFFER),
                bind(5, vk::DescriptorType::STORAGE_BUFFER_DYNAMIC),
                bind(6, vk::DescriptorType::STORAGE_BUFFER_DYNAMIC),
            ],
            "hiz cull_compact dsl",
        )?;

        let spd_hi_pl = make_pl(spd_hi_dsl, "hiz spd_hi pl")?;
        let spd_lo_pl = make_pl(spd_lo_dsl, "hiz spd_lo pl")?;
        let cull_pl = make_pl(cull_dsl, "hiz cull pl")?;
        let cull_compact_pl = make_pl(cull_compact_dsl, "hiz cull_compact pl")?;

        let mod_spd_hi = compile_wgsl_module(device, HIZ_SPD_HI_WGSL)?;
        let mod_spd_lo = compile_wgsl_module(device, HIZ_SPD_LO_WGSL)?;
        let mod_cull = compile_wgsl_module(device, HIZ_CULL_WGSL)?;
        let mod_cull_compact = compile_wgsl_module(device, HIZ_CULL_COMPACT_WGSL)?;

        let build_compute = |pl: vk::PipelineLayout, module: vk::ShaderModule| -> Result<vk::Pipeline, String> {
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(module)
                .name(c"cs_main");
            let info = vk::ComputePipelineCreateInfo::default()
                .stage(stage)
                .layout(pl);
            unsafe {
                device
                    .create_compute_pipelines(vk::PipelineCache::null(), &[info], None)
                    .map(|v| v[0])
                    .map_err(|(_, e)| format!("create hiz compute pipeline: {e:?}"))
            }
        };
        let p_spd_hi = build_compute(spd_hi_pl, mod_spd_hi)?;
        let p_spd_lo = build_compute(spd_lo_pl, mod_spd_lo)?;
        let p_cull = build_compute(cull_pl, mod_cull)?;
        let p_cull_compact = build_compute(cull_compact_pl, mod_cull_compact)?;

        unsafe {
            device.destroy_shader_module(mod_spd_hi, None);
            device.destroy_shader_module(mod_spd_lo, None);
            device.destroy_shader_module(mod_cull, None);
            device.destroy_shader_module(mod_cull_compact, None);
        }

        let n = MAX_FRAMES_IN_FLIGHT as u32;
        let depth_sampler = unsafe {
            device
                .create_sampler(
                    &vk::SamplerCreateInfo::default()
                        .mag_filter(vk::Filter::NEAREST)
                        .min_filter(vk::Filter::NEAREST)
                        .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
                        .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                        .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                        .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                    None,
                )
                .map_err(|e| format!("hiz depth sampler: {e:?}"))?
        };
        let pool_sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(n * 2),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                .descriptor_count(n * 2),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(n * 4),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::SAMPLER)
                .descriptor_count(n),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(n * (5 + 6)),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(n * 2),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER_DYNAMIC)
                .descriptor_count(n * 6),
        ];
        let desc_pool = unsafe {
            device
                .create_descriptor_pool(
                    &vk::DescriptorPoolCreateInfo::default()
                        .max_sets(n * 4)
                        .pool_sizes(&pool_sizes),
                    None,
                )
                .map_err(|e| format!("hiz desc pool: {e:?}"))?
        };

        let alloc_slot_sets = |dsl: vk::DescriptorSetLayout, label: &str| -> Result<[vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT], String> {
            let layouts = [dsl; MAX_FRAMES_IN_FLIGHT];
            let v = unsafe {
                device
                    .allocate_descriptor_sets(
                        &vk::DescriptorSetAllocateInfo::default()
                            .descriptor_pool(desc_pool)
                            .set_layouts(&layouts),
                    )
                    .map_err(|e| format!("{label}: {e:?}"))?
            };
            Ok(std::array::from_fn(|i| v[i]))
        };
        let cull_sets = alloc_slot_sets(cull_dsl, "hiz alloc cull sets")?;
        let cull_compact_sets = alloc_slot_sets(cull_compact_dsl, "hiz alloc compact sets")?;
        let spd_hi_sets = alloc_slot_sets(spd_hi_dsl, "hiz alloc spd_hi sets")?;
        let spd_lo_sets = alloc_slot_sets(spd_lo_dsl, "hiz alloc spd_lo sets")?;

        // Keep feedback slots and the static SPD uniform independently aligned.
        let stats_size = SPD_UBO_OFFSET + 64;
        let stats_buf = unsafe {
            device
                .create_buffer(
                    &vk::BufferCreateInfo::default()
                        .size(stats_size)
                        .usage(vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::UNIFORM_BUFFER)
                        .sharing_mode(vk::SharingMode::EXCLUSIVE),
                    None,
                )
                .map_err(|e| format!("hiz stats buf: {e:?}"))?
        };
        let stats_req = unsafe { device.get_buffer_memory_requirements(stats_buf) };
        let stats_mem_type = find_memory_type(
            &mem_props,
            stats_req.memory_type_bits,
            vk::MemoryPropertyFlags::HOST_VISIBLE
                | vk::MemoryPropertyFlags::HOST_COHERENT
                | vk::MemoryPropertyFlags::HOST_CACHED,
        )
        .or_else(|| {
            find_memory_type(
                &mem_props,
                stats_req.memory_type_bits,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )
        })
        .ok_or_else(|| "hiz stats mem type".to_string())?;
        let stats_mem = unsafe {
            device
                .allocate_memory(
                    &vk::MemoryAllocateInfo::default()
                        .allocation_size(stats_req.size)
                        .memory_type_index(stats_mem_type),
                    None,
                )
                .map_err(|e| format!("hiz stats alloc: {e:?}"))?
        };
        unsafe {
            device
                .bind_buffer_memory(stats_buf, stats_mem, 0)
                .map_err(|e| format!("hiz stats bind: {e:?}"))?;
        }
        let stats_mapped = unsafe {
            device
                .map_memory(stats_mem, 0, stats_size, vk::MemoryMapFlags::empty())
                .map_err(|e| format!("hiz stats map: {e:?}"))? as *mut u32
        };
        unsafe {
            std::ptr::write_bytes(stats_mapped as *mut u8, 0, stats_size as usize);
            let spd_ubo_info = [vk::DescriptorBufferInfo::default()
                .buffer(stats_buf)
                .offset(SPD_UBO_OFFSET)
                .range(32)];
            let samp_info = [vk::DescriptorImageInfo::default().sampler(depth_sampler)];
            for slot in 0..MAX_FRAMES_IN_FLIGHT {
                let sinfo = [vk::DescriptorBufferInfo::default()
                    .buffer(stats_buf)
                    .offset((slot * STATS_STRIDE) as u64)
                    .range(16)];
                let ws = [
                    vk::WriteDescriptorSet::default()
                        .dst_set(cull_sets[slot])
                        .dst_binding(4)
                        .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                        .buffer_info(&sinfo),
                    vk::WriteDescriptorSet::default()
                        .dst_set(cull_compact_sets[slot])
                        .dst_binding(4)
                        .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                        .buffer_info(&sinfo),
                    vk::WriteDescriptorSet::default()
                        .dst_set(spd_hi_sets[slot])
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                        .buffer_info(&spd_ubo_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(spd_hi_sets[slot])
                        .dst_binding(7)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&samp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(spd_lo_sets[slot])
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                        .buffer_info(&spd_ubo_info),
                ];
                device.update_descriptor_sets(&ws, &[]);
            }
        }

        Ok(Self {
            device: device.clone(),
            mem_props,
            spd_hi_dsl,
            spd_lo_dsl,
            cull_dsl,
            cull_compact_dsl,
            spd_hi_pl,
            spd_lo_pl,
            cull_pl,
            cull_compact_pl,
            p_spd_hi,
            p_spd_lo,
            p_cull,
            p_cull_compact,
            depth_sampler,
            desc_pool,
            cull_sets,
            cull_compact_sets,
            spd_hi_sets,
            spd_lo_sets,
            bound_cull_arena: [None; MAX_FRAMES_IN_FLIGHT],
            bound_depth_view: [vk::ImageView::null(); MAX_FRAMES_IN_FLIGHT],
            stats_buf,
            stats_mem,
            stats_mapped,
            src_extent: vk::Extent2D { width: 0, height: 0 },
            hiz_w: 0,
            hiz_h: 0,
            mip_count: 0,
            hiz_image: vk::Image::null(),
            hiz_mem: vk::DeviceMemory::null(),
            hiz_full_view: vk::ImageView::null(),
            hiz_mip_views: Vec::new(),
            valid: false,
            terrain_depth: None,
            #[cfg(test)]
            depth_builds: 0,
            image_initialized: false,
        })
    }

    pub(crate) fn invalidate(&mut self) {
        self.valid = false;
        self.terrain_depth = None;
    }

    pub(crate) fn forget_arena(&mut self, slot: usize) {
        self.bound_cull_arena[slot] = None;
    }

    /// Reads `(culled_cmds, culled_tris)` written by `HIZ_CULL_*` for a retired frame slot
    /// directly from `HOST_CACHED` system RAM (~2 ns, zero PCIe WC readback stall!).
    #[inline]
    pub(crate) fn read_slot_cull_stats(&self, slot_idx: usize) -> (u32, u32) {
        unsafe {
            let base = self.stats_mapped.add(slot_idx * (STATS_STRIDE / size_of::<u32>()));
            (std::ptr::read_volatile(base), std::ptr::read_volatile(base.add(1)))
        }
    }

    fn destroy_pyramid(&mut self) {
        unsafe {
            for v in self.hiz_mip_views.drain(..) {
                self.device.destroy_image_view(v, None);
            }
            if self.hiz_full_view != vk::ImageView::null() {
                self.device.destroy_image_view(self.hiz_full_view, None);
                self.hiz_full_view = vk::ImageView::null();
            }
            if self.hiz_image != vk::Image::null() {
                self.device.destroy_image(self.hiz_image, None);
                self.hiz_image = vk::Image::null();
            }
            if self.hiz_mem != vk::DeviceMemory::null() {
                self.device.free_memory(self.hiz_mem, None);
                self.hiz_mem = vk::DeviceMemory::null();
            }
        }
        self.src_extent = vk::Extent2D { width: 0, height: 0 };
        self.hiz_w = 0;
        self.hiz_h = 0;
        self.mip_count = 0;
        self.valid = false;
        self.image_initialized = false;
    }

    fn ensure_pyramid(&mut self, queue: vk::Queue, extent: vk::Extent2D) -> Result<(), String> {
        if self.hiz_image != vk::Image::null() && self.src_extent == extent {
            return Ok(());
        }
        if self.hiz_image != vk::Image::null() {
            unsafe {
                let _ = self.device.queue_wait_idle(queue);
            }
            self.destroy_pyramid();
        }
        // Cap pyramid at `1024×1024` (matches 1440p `1024×512` & 4K `1024×1024`) so `mip_count <= 11`
        // and Pass 2 of Shared-Memory SPD always finishes mips `5..=10` in ONE workgroup.
        let hiz_w = prev_pow2((extent.width / 2).max(1)).min(1024);
        let hiz_h = prev_pow2((extent.height / 2).max(1)).min(1024);
        let mip_count = ((hiz_w.max(hiz_h).ilog2() + 1) as usize).min(MAX_HIZ_MIPS) as u32;

        let img_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::R32_SFLOAT)
            .extent(vk::Extent3D {
                width: hiz_w,
                height: hiz_h,
                depth: 1,
            })
            .mip_levels(mip_count)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::STORAGE)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let hiz_image = unsafe {
            self.device
                .create_image(&img_info, None)
                .map_err(|e| format!("create hiz image: {e:?}"))?
        };
        let req = unsafe { self.device.get_image_memory_requirements(hiz_image) };
        let mem_type = find_memory_type(
            &self.mem_props,
            req.memory_type_bits,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )
        .ok_or_else(|| "no DEVICE_LOCAL memory for hiz pyramid".to_string())?;
        let hiz_mem = unsafe {
            self.device
                .allocate_memory(
                    &vk::MemoryAllocateInfo::default()
                        .allocation_size(req.size)
                        .memory_type_index(mem_type),
                    None,
                )
                .map_err(|e| format!("alloc hiz mem: {e:?}"))?
        };
        unsafe {
            self.device
                .bind_image_memory(hiz_image, hiz_mem, 0)
                .map_err(|e| format!("bind hiz mem: {e:?}"))?;
        }
        let hiz_full_view = unsafe {
            self.device
                .create_image_view(
                    &vk::ImageViewCreateInfo::default()
                        .image(hiz_image)
                        .view_type(vk::ImageViewType::TYPE_2D)
                        .format(vk::Format::R32_SFLOAT)
                        .subresource_range(vk::ImageSubresourceRange {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            base_mip_level: 0,
                            level_count: mip_count,
                            base_array_layer: 0,
                            layer_count: 1,
                        }),
                    None,
                )
                .map_err(|e| format!("create hiz full view: {e:?}"))?
        };
        let mut hiz_mip_views = Vec::with_capacity(mip_count as usize);
        for m in 0..mip_count {
            let v = unsafe {
                self.device
                    .create_image_view(
                        &vk::ImageViewCreateInfo::default()
                            .image(hiz_image)
                            .view_type(vk::ImageViewType::TYPE_2D)
                            .format(vk::Format::R32_SFLOAT)
                            .subresource_range(vk::ImageSubresourceRange {
                                aspect_mask: vk::ImageAspectFlags::COLOR,
                                base_mip_level: m,
                                level_count: 1,
                                base_array_layer: 0,
                                layer_count: 1,
                            }),
                        None,
                    )
                    .map_err(|e| format!("create hiz mip view {m}: {e:?}"))?
            };
            hiz_mip_views.push(v);
        }

        // Write static `SpdParams` once into `stats_buf` at `SPD_UBO_OFFSET`.
        let shift_x = hiz_w.trailing_zeros();
        let shift_y = hiz_h.trailing_zeros();
        let use_gather = u32::from(
            extent.width >= hiz_w * 2
                && extent.height >= hiz_h * 2
                && extent.width <= hiz_w * 4
                && extent.height <= hiz_h * 4,
        );
        unsafe {
            let ubo_ptr = (self.stats_mapped as *mut u8).add(SPD_UBO_OFFSET as usize) as *mut u32;
            std::ptr::write_volatile(ubo_ptr, hiz_w);
            std::ptr::write_volatile(ubo_ptr.add(1), hiz_h);
            std::ptr::write_volatile(ubo_ptr.add(2), mip_count);
            std::ptr::write_volatile(ubo_ptr.add(3), shift_x);
            std::ptr::write_volatile(ubo_ptr.add(4), shift_y);
            std::ptr::write_volatile(ubo_ptr.add(5), extent.width);
            std::ptr::write_volatile(ubo_ptr.add(6), extent.height);
            std::ptr::write_volatile(ubo_ptr.add(7), use_gather);
        }

        let last_mip = (mip_count as usize) - 1;
        // Pre-bind static pyramid views for all 3 frame slots (`cull`, `cull_compact`, `spd_hi`, `spd_lo`).
        for slot in 0..MAX_FRAMES_IN_FLIGHT {
            let full_info = [vk::DescriptorImageInfo::default()
                .image_view(hiz_full_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let hi_infos: [vk::DescriptorImageInfo; 5] = std::array::from_fn(|k| {
                vk::DescriptorImageInfo::default()
                    .image_view(hiz_mip_views[k.min(last_mip)])
                    .image_layout(vk::ImageLayout::GENERAL)
            });
            let mut writes: Vec<vk::WriteDescriptorSet<'_>> = Vec::with_capacity(14);
            writes.push(
                vk::WriteDescriptorSet::default()
                    .dst_set(self.cull_sets[slot])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&full_info),
            );
            writes.push(
                vk::WriteDescriptorSet::default()
                    .dst_set(self.cull_compact_sets[slot])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&full_info),
            );
            for k in 0..5usize {
                writes.push(
                    vk::WriteDescriptorSet::default()
                        .dst_set(self.spd_hi_sets[slot])
                        .dst_binding((2 + k) as u32)
                        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                        .image_info(std::slice::from_ref(&hi_infos[k])),
                );
            }
            let src4_info;
            let lo_infos: [vk::DescriptorImageInfo; 6];
            if mip_count > 5 {
                src4_info = [vk::DescriptorImageInfo::default()
                    .image_view(hiz_mip_views[4])
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                lo_infos = std::array::from_fn(|k| {
                    vk::DescriptorImageInfo::default()
                        .image_view(hiz_mip_views[(5 + k).min(last_mip)])
                        .image_layout(vk::ImageLayout::GENERAL)
                });
                writes.push(
                    vk::WriteDescriptorSet::default()
                        .dst_set(self.spd_lo_sets[slot])
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&src4_info),
                );
                for k in 0..6usize {
                    writes.push(
                        vk::WriteDescriptorSet::default()
                            .dst_set(self.spd_lo_sets[slot])
                            .dst_binding((2 + k) as u32)
                            .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                            .image_info(std::slice::from_ref(&lo_infos[k])),
                    );
                }
            }
            unsafe {
                self.device.update_descriptor_sets(&writes, &[]);
            }
        }

        self.src_extent = extent;
        self.hiz_w = hiz_w;
        self.hiz_h = hiz_h;
        self.mip_count = mip_count;
        self.hiz_image = hiz_image;
        self.hiz_mem = hiz_mem;
        self.hiz_full_view = hiz_full_view;
        self.hiz_mip_views = hiz_mip_views;
        self.valid = false;
        self.image_initialized = false;
        Ok(())
    }

    /// Record pre-render-pass conservative AABB Hi-Z occlusion culling into `p_cmd`:
    /// - When `job.compact_num_ranges > 0`, stream-compacts surviving commands into `dst_cmds_buf`
    ///   and writes per-range counts into `counts_buf` for `vkCmdDrawIndexedIndirectCount`.
    /// - If a resize/invalidation occurred after secondary cmd recording, transparently copies
    ///   unmodified commands + original counts so zero frames ever drop geometry!
    /// - When `job.compact_num_ranges == 0`, zeroes `instance_count` in-place (Vulkan 1.1 fallback).
    pub(crate) unsafe fn record_cull(
        &mut self,
        cmd: vk::CommandBuffer,
        extent: vk::Extent2D,
        job: &HizFrameJob,
    ) {
        let can_cull = job.enable_cull
            && self.valid
            && self.hiz_image != vk::Image::null()
            && self.src_extent == extent
            && job.cmd_count > 0;

        if !can_cull {
            // If the secondary/primary render pass recorded `cmd_draw_indexed_indirect_count`
            // against `dst_cmds_buf` + `counts_buf`, populate them verbatim with zero draws lost.
            if job.compact_num_ranges > 0 && job.compact_copy_cmds > 0 {
                let copy_bytes = u64::from(job.compact_copy_cmds) * CMD_BYTES;
                let mut orig_counts = [0u32; MAX_HIZ_COMPACT_RANGES];
                for r in 0..(job.compact_num_ranges as usize) {
                    orig_counts[r] = job.compact_ranges[r][1];
                }
                let region = vk::BufferCopy {
                    src_offset: job.cmds_off,
                    dst_offset: job.dst_cmds_off,
                    size: copy_bytes,
                };
                let mem_barrier = vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::INDIRECT_COMMAND_READ);
                unsafe {
                    self.device
                        .cmd_copy_buffer(cmd, job.cmds_buf, job.dst_cmds_buf, &[region]);
                    self.device.cmd_update_buffer(
                        cmd,
                        job.counts_buf,
                        job.counts_off,
                        bytemuck::cast_slice(&orig_counts[..job.compact_num_ranges as usize]),
                    );
                    self.device.cmd_pipeline_barrier(
                        cmd,
                        vk::PipelineStageFlags::TRANSFER,
                        vk::PipelineStageFlags::DRAW_INDIRECT,
                        vk::DependencyFlags::empty(),
                        &[mem_barrier],
                        &[],
                        &[],
                    );
                }
            }
            return;
        }

        let mut ranges = job.compact_ranges;
        let (groups_x, groups_y, packed) =
            compact_dispatch(&mut ranges[..job.compact_num_ranges as usize]);
        let static_view = job.terrain_depth.is_some() && self.terrain_depth == job.terrain_depth;
        let ubo = HizCullUniform {
            prev_view_proj: job.prev_view_proj,
            hiz_info: [self.hiz_w, self.hiz_h, self.mip_count, job.cmd_count],
            flags: [1 + u32::from(static_view), u32::from(job.prev_has_fp_pass),
                    job.compact_num_ranges, u32::from(packed)],
            ranges,
        };
        unsafe {
            let sbase = self.stats_mapped.add(job.slot_idx * (STATS_STRIDE / size_of::<u32>()));
            std::ptr::write_volatile(sbase, 0);
            std::ptr::write_volatile(sbase.add(1), 0);
            std::ptr::copy_nonoverlapping(
                bytemuck::bytes_of(&ubo).as_ptr(),
                job.ubo_ptr,
                std::mem::size_of::<HizCullUniform>(),
            );
        }

        // The render thread retires this slot's fence before passing it to us.
        // Never rewrite another slot's descriptors while its frame can be in flight.
        let slot = job.slot_idx;
        let compact = job.compact_num_ranges > 0;
        let ranges = CullRanges::new(job.cmd_count, if compact { job.compact_copy_cmds } else { 0 });
        let key = (job.ubo_buf, ranges);
        if self.bound_cull_arena[slot] != Some(key) {
            let set = if compact { self.cull_compact_sets[slot] } else { self.cull_sets[slot] };
            let info = |buffer, range| vk::DescriptorBufferInfo::default().buffer(buffer).range(range);
            let ubo = [info(job.ubo_buf, size_of::<HizCullUniform>() as u64)];
            let bounds = [info(job.ubo_buf, ranges.bounds)];
            let commands = [info(job.cmds_buf, ranges.commands)];
            let storage = vk::DescriptorType::STORAGE_BUFFER_DYNAMIC;
            let write = |binding, ty| vk::WriteDescriptorSet::default()
                .dst_set(set).dst_binding(binding).descriptor_type(ty);
            let mut writes = [
                write(0, vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC).buffer_info(&ubo),
                write(2, storage).buffer_info(&bounds),
                write(3, storage).buffer_info(&commands),
                vk::WriteDescriptorSet::default(),
                vk::WriteDescriptorSet::default(),
            ];
            let outputs;
            let counts;
            let len = if compact {
                outputs = [info(job.dst_cmds_buf, ranges.compact)];
                counts = [info(job.counts_buf, COUNT_BYTES)];
                writes[3] = write(5, storage).buffer_info(&outputs);
                writes[4] = write(6, storage).buffer_info(&counts);
                5
            } else {
                3
            };
            unsafe {
                self.device.update_descriptor_sets(&writes[..len], &[]);
            }
            self.bound_cull_arena[slot] = Some(key);
        }

        // Feedback is read by the host after the frame fence retires. Only
        // this slot's counters need host visibility, not the command arena.
        let feedback = vk::BufferMemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(vk::AccessFlags::HOST_READ)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .buffer(self.stats_buf)
            .offset((slot * STATS_STRIDE) as u64)
            .size(16);
        if job.compact_num_ranges > 0 {
            // The recording thread already zeroed this frame's count slice.
            let set = self.cull_compact_sets[slot];
            let dyn_offs = [
                job.ubo_off as u32,
                job.bounds_off as u32,
                job.cmds_off as u32,
                job.dst_cmds_off as u32,
                job.counts_off as u32,
            ];
            unsafe {
                self.device.cmd_bind_pipeline(
                    cmd,
                    vk::PipelineBindPoint::COMPUTE,
                    self.p_cull_compact,
                );
                self.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::COMPUTE,
                    self.cull_compact_pl,
                    0,
                    &[set],
                    &dyn_offs,
                );
                self.device
                    .cmd_dispatch(cmd, groups_x, groups_y, 1);

                let mem_barrier = vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::INDIRECT_COMMAND_READ);
                self.device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::DRAW_INDIRECT | vk::PipelineStageFlags::HOST,
                    vk::DependencyFlags::empty(),
                    &[mem_barrier],
                    &[feedback],
                    &[],
                );
            }
            return;
        }

        // In-place fallback path (Vulkan 1.1 or `> MAX_HIZ_COMPACT_RANGES` slab ranges).
        let set = self.cull_sets[slot];
        let dyn_offs = [job.ubo_off as u32, job.bounds_off as u32, job.cmds_off as u32];
        unsafe {
            self.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.p_cull);
            self.device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.cull_pl,
                0,
                &[set],
                &dyn_offs,
            );
            let groups = job.cmd_count.div_ceil(64);
            self.device.cmd_dispatch(cmd, groups, 1, 1);

            let mem_barrier = vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::INDIRECT_COMMAND_READ);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::DRAW_INDIRECT | vk::PipelineStageFlags::HOST,
                vk::DependencyFlags::empty(),
                &[mem_barrier],
                &[feedback],
                &[],
            );
        }
    }

    /// Decide on the queue that actually records the pass. The presentation
    /// thread may have skipped a submitted frame during a resize.
    pub(crate) unsafe fn record_world_depth(
        &mut self,
        cmd: vk::CommandBuffer,
        queue: vk::Queue,
        extent: vk::Extent2D,
        depth_view: vk::ImageView,
        job: &HizFrameJob,
    ) {
        if job.enable_cull && self.valid && self.src_extent == extent
            && job.terrain_depth.is_some() && self.terrain_depth == job.terrain_depth
        {
            return;
        }
        unsafe { self.record_build(cmd, queue, extent, depth_view, job.slot_idx) };
        if self.valid {
            self.terrain_depth = job.terrain_depth;
        }
    }

    /// Record post-render-pass **2-dispatch Shared-Memory SPD** depth pyramid reduction from the
    /// resolved `D32_SFLOAT` depth attachment into all `mip_count` (`<= 11`) levels of `hiz_image`.
    pub(crate) unsafe fn record_build(
        &mut self,
        cmd: vk::CommandBuffer,
        queue: vk::Queue,
        extent: vk::Extent2D,
        depth_view: vk::ImageView,
        slot_idx: usize,
    ) {
        // Shader packs also enter here directly and must evict vanilla history.
        self.terrain_depth = None;
        if self.ensure_pyramid(queue, extent).is_err() {
            self.invalidate();
            return;
        }
        let dev = &self.device;
        let hi_set = self.spd_hi_sets[slot_idx];
        if self.bound_depth_view[slot_idx] != depth_view {
            let depth_info = [vk::DescriptorImageInfo::default()
                .image_view(depth_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let w_depth = [vk::WriteDescriptorSet::default()
                .dst_set(hi_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&depth_info)];
            unsafe {
                dev.update_descriptor_sets(&w_depth, &[]);
            }
            self.bound_depth_view[slot_idx] = depth_view;
        }
        unsafe {

            // 1. Ensure render-pass depth writes are visible to compute AND prior Hi-Z reads finished
            //    before transitioning all pyramid mips to GENERAL for SPD storage writes.
            let depth_mem_barrier = vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);
            let old_hiz_layout = if self.image_initialized {
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
            } else {
                vk::ImageLayout::UNDEFINED
            };
            let hiz_to_general = vk::ImageMemoryBarrier::default()
                .src_access_mask(if self.image_initialized {
                    vk::AccessFlags::SHADER_READ
                } else {
                    vk::AccessFlags::empty()
                })
                .dst_access_mask(vk::AccessFlags::SHADER_WRITE)
                .old_layout(old_hiz_layout)
                .new_layout(vk::ImageLayout::GENERAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.hiz_image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: self.mip_count,
                    base_array_layer: 0,
                    layer_count: 1,
                });
            dev.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::LATE_FRAGMENT_TESTS
                    | vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[depth_mem_barrier],
                &[],
                &[hiz_to_general],
            );

            // 2. SPD Pass 1: reduce `depth_view` -> mips `0..=4` in ONE dispatch.
            dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.p_spd_hi);
            dev.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.spd_hi_pl,
                0,
                &[hi_set],
                &[],
            );
            dev.cmd_dispatch(cmd, self.hiz_w.div_ceil(16), self.hiz_h.div_ceil(16), 1);

            if self.mip_count > 5 {
                // 3. Single intermediate barrier: transition ONLY mip 4 -> SHADER_READ_ONLY_OPTIMAL.
                let mip4_to_read = vk::ImageMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ)
                    .old_layout(vk::ImageLayout::GENERAL)
                    .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .image(self.hiz_image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 4,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    });
                dev.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[mip4_to_read],
                );

                // 4. SPD Pass 2: ONE workgroup reduces mip 4 -> mips `5..mip_count` (`1×1`).
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.p_spd_lo);
                dev.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::COMPUTE,
                    self.spd_lo_pl,
                    0,
                    &[self.spd_lo_sets[slot_idx]],
                    &[],
                );
                dev.cmd_dispatch(cmd, 1, 1, 1);

                // 5. Final single barrier transitioning mips `0..4` AND `5..mip_count` to read-only.
                let final_barriers = [
                    vk::ImageMemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                        .dst_access_mask(vk::AccessFlags::SHADER_READ)
                        .old_layout(vk::ImageLayout::GENERAL)
                        .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .image(self.hiz_image)
                        .subresource_range(vk::ImageSubresourceRange {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            base_mip_level: 0,
                            level_count: 4,
                            base_array_layer: 0,
                            layer_count: 1,
                        }),
                    vk::ImageMemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                        .dst_access_mask(vk::AccessFlags::SHADER_READ)
                        .old_layout(vk::ImageLayout::GENERAL)
                        .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .image(self.hiz_image)
                        .subresource_range(vk::ImageSubresourceRange {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            base_mip_level: 5,
                            level_count: self.mip_count - 5,
                            base_array_layer: 0,
                            layer_count: 1,
                        }),
                ];
                dev.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &final_barriers,
                );
            } else {
                // Tiny viewport (`mip_count <= 5`): Pass 1 already produced every mip.
                let all_to_read = vk::ImageMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ)
                    .old_layout(vk::ImageLayout::GENERAL)
                    .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .image(self.hiz_image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: self.mip_count,
                        base_array_layer: 0,
                        layer_count: 1,
                    });
                dev.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[all_to_read],
                );
            }
        }
        #[cfg(test)]
        { self.depth_builds += 1; }
        self.image_initialized = true;
        self.valid = true;
    }
}

unsafe impl Send for HizGpuState {}

impl Drop for HizGpuState {
    fn drop(&mut self) {
        self.destroy_pyramid();
        unsafe {
            if !self.stats_mapped.is_null() {
                self.device.unmap_memory(self.stats_mem);
            }
            self.device.destroy_buffer(self.stats_buf, None);
            self.device.free_memory(self.stats_mem, None);
            self.device.destroy_descriptor_pool(self.desc_pool, None);
            self.device.destroy_sampler(self.depth_sampler, None);
            self.device.destroy_pipeline(self.p_spd_hi, None);
            self.device.destroy_pipeline(self.p_spd_lo, None);
            self.device.destroy_pipeline(self.p_cull, None);
            self.device.destroy_pipeline(self.p_cull_compact, None);
            self.device.destroy_pipeline_layout(self.spd_hi_pl, None);
            self.device.destroy_pipeline_layout(self.spd_lo_pl, None);
            self.device.destroy_pipeline_layout(self.cull_pl, None);
            self.device.destroy_pipeline_layout(self.cull_compact_pl, None);
            self.device.destroy_descriptor_set_layout(self.spd_hi_dsl, None);
            self.device.destroy_descriptor_set_layout(self.spd_lo_dsl, None);
            self.device.destroy_descriptor_set_layout(self.cull_dsl, None);
            self.device
                .destroy_descriptor_set_layout(self.cull_compact_dsl, None);
        }
    }
}
