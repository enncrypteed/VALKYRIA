//! Upload staging, buffer copies and image barriers used by both submission paths.
use ash::vk;

#[derive(Clone, Copy)]
pub(crate) struct VkTexCopySpec {
    pub dst_image: vk::Image,
    pub mip_level: u32,
    pub base_array_layer: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub byte_offset: usize,
    pub byte_len: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct VkBufCopySpec {
    pub dst_buf: vk::Buffer,
    pub dst_off: u64,
    pub byte_offset: usize,
    pub byte_len: usize,
}

#[derive(Clone, Copy)]
pub(super) struct VkRecordedBufCopy {
    pub(super) src_buf: vk::Buffer,
    pub(super) src_off: u64,
    pub(super) dst_buf: vk::Buffer,
    pub(super) dst_off: u64,
    pub(super) size: u64,
}

#[inline]
pub(super) fn staging_offset(base: u64, size: usize, offset: usize, len: usize) -> Result<u64, String> {
    // Index streams can contain both u16 and u32 indices.
    if len == 0 || offset > size || len > size - offset {
        return Err(format!("Invalid Vulkan staging copy at {offset} for {len} bytes in {size}"));
    }
    Ok(base + offset as u64)
}

/// Record pipelined GPU buffer updates (e.g., translucent chunk index resorts) directly onto the
/// frame's primary command buffer right before `vkCmdBeginRenderPass`, eliminating `wgpu::Queue`
/// flushes and GPU stalls during walking/flying.
pub(super) unsafe fn record_pending_buf_copies(
    device: &ash::Device,
    cmd: vk::CommandBuffer,
    copies: &[VkRecordedBufCopy],
) {
    if copies.is_empty() {
        return;
    }
    let pre = vk::MemoryBarrier::default()
        .src_access_mask(vk::AccessFlags::INDEX_READ)
        .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
    unsafe {
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::VERTEX_INPUT,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[pre],
            &[],
            &[],
        );
        for c in copies {
            let region = vk::BufferCopy {
                src_offset: c.src_off,
                dst_offset: c.dst_off,
                size: c.size,
            };
            device.cmd_copy_buffer(cmd, c.src_buf, c.dst_buf, &[region]);
        }
        let post = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::INDEX_READ);
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::VERTEX_INPUT,
            vk::DependencyFlags::empty(),
            &[post],
            &[],
            &[],
        );
    }
}

#[derive(Clone, Copy)]
pub(super) struct VkRecordedTexCopy {
    pub(super) src_buf: vk::Buffer,
    pub(super) src_off: u64,
    pub(super) dst_image: vk::Image,
    pub(super) mip_level: u32,
    pub(super) base_array_layer: u32,
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) width: u32,
    pub(super) height: u32,
}

// Terrain samples the lightmap in the vertex shader and atlas textures in
// the fragment shader. Both sides of an upload must include both readers.
const TEXTURE_READ_STAGES: vk::PipelineStageFlags = vk::PipelineStageFlags::from_raw(
    vk::PipelineStageFlags::VERTEX_SHADER.as_raw() | vk::PipelineStageFlags::FRAGMENT_SHADER.as_raw(),
);

#[test]
fn atlas_updates_cover_vertex_lightmaps_and_fragment_sampling() {
    assert!(TEXTURE_READ_STAGES.contains(vk::PipelineStageFlags::VERTEX_SHADER));
    assert!(TEXTURE_READ_STAGES.contains(vk::PipelineStageFlags::FRAGMENT_SHADER));
}

#[test]
fn staging_validates_bounds_and_supports_shared_tile_data() {
    let start = staging_offset(512, 4100, 4, 4096).unwrap();
    assert_eq!(start, 516);
    assert_eq!(staging_offset(512, 4100, 4, 4096), Ok(start));
    assert_eq!(staging_offset(512, 4100, 6, 6), Ok(518));
    for (offset, len) in [(0, 0), (4, 4100), (usize::MAX - 3, 8)] {
        assert!(staging_offset(512, 4100, offset, len).is_err());
    }
}

impl VkRecordedTexCopy {
    fn region(&self) -> vk::BufferImageCopy {
        vk::BufferImageCopy::default()
            .buffer_offset(self.src_off)
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: self.mip_level,
                base_array_layer: self.base_array_layer,
                layer_count: 1,
            })
            .image_offset(vk::Offset3D { x: self.x as i32, y: self.y as i32, z: 0 })
            .image_extent(vk::Extent3D { width: self.width, height: self.height, depth: 1 })
    }
}

/// A frame's texture updates all come from one staging allocation. Group by
/// destination, keeping submission order within each mip for catch-up ticks.
fn texture_barriers(copies: &[VkRecordedTexCopy]) -> Vec<vk::ImageMemoryBarrier<'static>> {
    let mut barriers: Vec<vk::ImageMemoryBarrier<'static>> = Vec::new();
    for c in copies {
        if let Some(b) = barriers.last_mut()
            && b.image == c.dst_image
            && b.subresource_range.base_array_layer == c.base_array_layer
        {
            let r = &mut b.subresource_range;
            let end = r.base_mip_level + r.level_count;
            if c.mip_level <= end {
                r.level_count += u32::from(c.mip_level == end);
                continue;
            }
        }
        barriers.push(vk::ImageMemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_READ)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .old_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(c.dst_image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: c.mip_level,
                level_count: 1,
                base_array_layer: c.base_array_layer,
                layer_count: 1,
            }));
    }
    barriers
}

// Vulkan does not define ordering between overlapping regions in one copy.
// End the run before the first overlap and synchronize the following write.
fn disjoint_prefix(copies: &[VkRecordedTexCopy]) -> usize {
    let mut start = 0;
    for (i, c) in copies.iter().enumerate() {
        let first = &copies[start];
        if (c.base_array_layer, c.mip_level) != (first.base_array_layer, first.mip_level) {
            start = i;
        }
        if copies[start..i].iter().any(|b| {
            c.x < b.x + b.width && b.x < c.x + c.width
                && c.y < b.y + b.height && b.y < c.y + c.height
        }) {
            return i;
        }
    }
    copies.len()
}

#[test]
fn atlas_batches_share_mip_barriers_but_serialize_overlapping_writes() {
    let tile = |x, mip_level, base_array_layer| VkRecordedTexCopy {
        src_buf: vk::Buffer::null(), src_off: 0, dst_image: vk::Image::null(),
        mip_level, base_array_layer, x, y: 0, width: 16, height: 16,
    };
    let copies = [
        tile(0, 0, 0), tile(16, 0, 0), tile(8, 0, 0), tile(0, 1, 0),
        tile(0, 2, 0), tile(0, 4, 0), tile(0, 0, 1),
    ];
    assert_eq!(disjoint_prefix(&copies), 2);
    assert_eq!(disjoint_prefix(&copies[2..]), 5);
    let barriers = texture_barriers(&copies);
    let ranges = barriers.iter().map(|b| {
        let r = b.subresource_range;
        (r.base_array_layer, r.base_mip_level, r.level_count)
    }).collect::<Vec<_>>();
    assert_eq!(ranges, [(0, 0, 3), (0, 4, 1), (1, 0, 1)]);
}

pub(super) unsafe fn record_pending_tex_copies(
    device: &ash::Device,
    cmd: vk::CommandBuffer,
    copies: &[VkRecordedTexCopy],
) {
    if copies.is_empty() {
        return;
    }
    let mut barriers = texture_barriers(copies);
    unsafe {
        device.cmd_pipeline_barrier(
            cmd, TEXTURE_READ_STAGES, vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(), &[], &[], &barriers,
        );
        let mut regions = Vec::with_capacity(copies.len());
        for mut group in copies.chunk_by(|a, b| a.dst_image == b.dst_image) {
            let c = &group[0];
            while !group.is_empty() {
                let (batch, rest) = group.split_at(disjoint_prefix(group));
                regions.clear();
                regions.extend(batch.iter().map(VkRecordedTexCopy::region));
                device.cmd_copy_buffer_to_image(
                    cmd, c.src_buf, c.dst_image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &regions,
                );
                if !rest.is_empty() {
                    let waw = vk::MemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
                    device.cmd_pipeline_barrier(
                        cmd, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::TRANSFER,
                        vk::DependencyFlags::empty(), &[waw], &[], &[],
                    );
                }
                group = rest;
            }
        }
        for b in &mut barriers {
            std::mem::swap(&mut b.src_access_mask, &mut b.dst_access_mask);
            std::mem::swap(&mut b.old_layout, &mut b.new_layout);
        }
        device.cmd_pipeline_barrier(
            cmd, vk::PipelineStageFlags::TRANSFER, TEXTURE_READ_STAGES,
            vk::DependencyFlags::empty(), &[], &[], &barriers,
        );
    }
}
