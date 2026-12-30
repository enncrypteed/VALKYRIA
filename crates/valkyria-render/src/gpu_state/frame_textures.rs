//! Per-frame texture updates. Upload order matters for descriptor cache invalidation.
//! Resource pack loading and atlas creation live in texture_upload.

use super::GpuState;
use crate::gpu_buffers::TexBindGroup;
use crate::texture_upload::{
    generate_rgba_mipmaps, upload_rgba_texture_with_handle, write_rgba, write_rgba_region,
};
use crate::{FrameExtras, vk_fast};
use valkyria_assets::RgbaTexture;
use std::borrow::Cow;
use std::collections::VecDeque;
use std::hash::Hasher;

type Mip = (u32, u32, Vec<u8>);

/// Flipbooks revisit the same pixels many times. Cache the exact CPU result,
/// independent of atlas coordinates or GPU residency. Check the original
/// pixels as well as the hash so a collision cannot change a texture.
#[derive(Default)]
pub(super) struct AnimatedMips {
    chains: valkyria_world::FastHashMap<u64, Vec<Mip>>,
    order: VecDeque<(u64, usize)>,
    bytes: usize,
}

impl AnimatedMips {
    const BUDGET: usize = 2 * 1024 * 1024;
    const MAX_CHAINS: usize = 1024;

    fn get(&mut self, side: u32, pixels: &[u8], levels: u32) -> Cow<'_, [Mip]> {
        let generate = || generate_rgba_mipmaps(side, side, pixels, levels);
        if levels <= 1 || pixels.len() > Self::BUDGET / 2 {
            return Cow::Owned(generate());
        }
        let mut hash = valkyria_world::FastHasher::default();
        hash.write_u32(side);
        hash.write_u32(levels);
        hash.write(pixels);
        let key = hash.finish();
        if !self.chains.contains_key(&key) {
            let chain = generate();
            let size = chain.iter().map(|m| m.2.capacity()).sum::<usize>()
                + chain.capacity() * size_of::<Mip>();
            if size > Self::BUDGET {
                return Cow::Owned(chain);
            }
            while self.bytes + size > Self::BUDGET || self.order.len() >= Self::MAX_CHAINS {
                let (old, n) = self.order.pop_front().unwrap();
                self.chains.remove(&old);
                self.bytes -= n;
            }
            self.bytes += size;
            self.order.push_back((key, size));
            self.chains.insert(key, chain);
        }
        let chain = &self.chains[&key];
        let count = levels.min(32 - side.leading_zeros()) as usize;
        if chain.len() == count && chain[0].0 == side && chain[0].2 == pixels {
            Cow::Borrowed(chain)
        } else {
            Cow::Owned(generate())
        }
    }
}

#[test]
fn animated_mips_reuse_exact_pixels_across_pack_and_level_changes() {
    let mut cache = AnimatedMips::default();
    let mut pixels = vec![255; 16 * 16 * 4];
    for (sample, levels) in [(0, 5), (1, 5), (1, 2), (0, 5), (255, 1)] {
        pixels[15] = sample;
        let expected = generate_rgba_mipmaps(16, 16, &pixels, levels);
        assert_eq!(&*cache.get(16, &pixels, levels), &expected);
    }
    assert_eq!(cache.chains.len(), 3);
    // Interpolated animations can have many more distinct frames than fit.
    for i in 0..1100u32 {
        pixels[..4].copy_from_slice(&i.to_ne_bytes());
        let _ = cache.get(16, &pixels, 5);
        assert!(cache.bytes <= AnimatedMips::BUDGET);
        assert_eq!(cache.order.len(), cache.chains.len());
        assert!(cache.chains.len() <= AnimatedMips::MAX_CHAINS);
    }
    for i in 0..6u8 {
        let _ = cache.get(256, &vec![i; 256 * 256 * 4], 5);
        assert!(cache.bytes <= AnimatedMips::BUDGET);
    }
}

impl GpuState {
    pub(super) fn upload_frame_textures(&mut self, frame_extras: &FrameExtras, use_direct_vk_tex_copy: bool) {
        self.upload_block_animation(frame_extras, use_direct_vk_tex_copy);
        self.upload_item_animation(frame_extras, use_direct_vk_tex_copy);
        self.upload_held_map(frame_extras, use_direct_vk_tex_copy);
        self.upload_banner(frame_extras, use_direct_vk_tex_copy);
        self.upload_skin(frame_extras);
        self.upload_cape(frame_extras);
        self.upload_head_tiles(frame_extras);
        self.upload_panorama(frame_extras);
        self.upload_cinematic(frame_extras);
        self.upload_keyed_textures(frame_extras);
    }

    fn upload_block_animation(&mut self, frame_extras: &FrameExtras, use_direct_vk_tex_copy: bool) {
        // Apply any 20 TPS animated flipbook sub-rectangle uploads to GPU atlases (including mip levels)
        if !frame_extras.atlas_tile_updates.is_empty() {
            let atlas_vk_img = if use_direct_vk_tex_copy {
                vk_fast::extract_vk_image(&self.atlas_texture)
            } else {
                ash::vk::Image::null()
            };
            let atlas_arr_vk_img = if use_direct_vk_tex_copy {
                vk_fast::extract_vk_image(&self.atlas_array_texture)
            } else {
                ash::vk::Image::null()
            };
            let mut updated_array_layer = false;
            for &(x_px, y_px, tile_size, ref rgba) in &frame_extras.atlas_tile_updates {
                let expected = (tile_size as usize) * (tile_size as usize) * 4;
                if tile_size > 0
                    && rgba.len() >= expected
                    && x_px + tile_size <= self.atlas_texture.width()
                    && y_px + tile_size <= self.atlas_texture.height()
                {
                    let req_mips = self.atlas_mip_levels.max(self.atlas_array_mip_levels);
                    let mips = self.animated_mips.get(tile_size, &rgba[..expected], req_mips);
                    let arr_layer = if tile_size == self.atlas_array_lut.tile_size {
                        self.atlas_array_lut.origin_px_to_layer.get(&(x_px, y_px)).copied()
                    } else {
                        None
                    };
                    for (level, (mw, mh, data)) in mips.iter().enumerate() {
                        let shift = level as u32;
                        let mx = x_px >> shift;
                        let my = y_px >> shift;
                        let plane = shift < self.atlas_mip_levels
                            && mx + *mw <= (self.atlas_texture.width() >> shift).max(1)
                            && my + *mh <= (self.atlas_texture.height() >> shift).max(1);
                        let layer = arr_layer.filter(|_| shift < self.atlas_array_mip_levels);
                        if !plane && layer.is_none() {
                            continue;
                        }
                        if use_direct_vk_tex_copy {
                            let byte_offset = self.vk_tex_copy_staging.len();
                            self.vk_tex_copy_staging.extend_from_slice(data);
                            let mut push = |dst_image, base_array_layer, x, y| {
                                self.vk_tex_copy_ops.push(vk_fast::VkTexCopySpec {
                                    dst_image, mip_level: shift, base_array_layer, x, y,
                                    width: *mw, height: *mh, byte_offset, byte_len: data.len(),
                                });
                            };
                            if plane {
                                push(atlas_vk_img, 0, mx, my);
                            }
                            if let Some(layer) = layer {
                                push(atlas_arr_vk_img, u32::from(layer), 0, 0);
                            }
                        } else {
                            let ordinary = plane.then_some(wgpu::TexelCopyTextureInfo {
                                texture: &self.atlas_texture,
                                mip_level: shift,
                                origin: wgpu::Origin3d { x: mx, y: my, z: 0 },
                                aspect: wgpu::TextureAspect::All,
                            });
                            let array = layer.map(|z| wgpu::TexelCopyTextureInfo {
                                texture: &self.atlas_array_texture,
                                mip_level: shift,
                                origin: wgpu::Origin3d { x: 0, y: 0, z: u32::from(z) },
                                aspect: wgpu::TextureAspect::All,
                            });
                            self.frame_writes.write_rgba(
                                ordinary.into_iter().chain(array), data,
                                wgpu::Extent3d { width: *mw, height: *mh, depth_or_array_layers: 1 },
                            );
                        }
                        if let Some(layer) = layer {
                            updated_array_layer = true;
                            // Resource packs can animate any block tile. Keep all four
                            // rotated layers in step with the original frame and mips.
                            let Some(groups) = self.atlas_array_lut.variants.get(layer as usize) else {
                                continue;
                            };
                            for (mode, &start) in groups.iter().enumerate() {
                                if start == u16::MAX {
                                    continue;
                                }
                                let n = data.len();
                                if use_direct_vk_tex_copy {
                                    let offset = self.vk_tex_copy_staging.len();
                                    self.vk_tex_copy_staging.resize(offset + n * 4, 0);
                                    crate::texture_upload::rotate_tile_group(
                                        data, *mw as usize, mode != 0, &mut self.vk_tex_copy_staging[offset..],
                                    );
                                    for i in 0..4 {
                                        self.vk_tex_copy_ops.push(vk_fast::VkTexCopySpec {
                                            dst_image: atlas_arr_vk_img,
                                            mip_level: shift,
                                            base_array_layer: u32::from(start) + i,
                                            x: 0,
                                            y: 0,
                                            width: *mw,
                                            height: *mh,
                                            byte_offset: offset + i as usize * n,
                                            byte_len: n,
                                        });
                                    }
                                } else {
                                    let mut rotated = vec![0; n * 4];
                                    crate::texture_upload::rotate_tile_group(data, *mw as usize, mode != 0, &mut rotated);
                                    self.frame_writes.write_rgba(
                                        [wgpu::TexelCopyTextureInfo {
                                            texture: &self.atlas_array_texture,
                                            mip_level: shift,
                                            origin: wgpu::Origin3d { x: 0, y: 0, z: u32::from(start) },
                                            aspect: wgpu::TextureAspect::All,
                                        }],
                                        &rotated,
                                        wgpu::Extent3d {
                                            width: *mw,
                                            height: *mh,
                                            depth_or_array_layers: 4,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
            if !use_direct_vk_tex_copy && self.vk_tex_sync.is_some() {
                self.pending_vk_sync_2d.push(self.atlas_bg.bg.clone());
                self.pending_vk_sync_2d.push(self.atlas_cutout_bg.bg.clone());
                if updated_array_layer {
                    self.pending_vk_sync_array.push(self.atlas_array_bg.bg.clone());
                    self.pending_vk_sync_array.push(self.atlas_array_cutout_bg.bg.clone());
                }
            }
        }
    }

    fn upload_item_animation(&mut self, frame_extras: &FrameExtras, use_direct_vk_tex_copy: bool) {
        if !frame_extras.item_atlas_tile_updates.is_empty() {
            let item_atlas_vk_img = if use_direct_vk_tex_copy {
                vk_fast::extract_vk_image(&self.item_atlas_texture)
            } else {
                ash::vk::Image::null()
            };
            for &(x_px, y_px, tile_size, ref rgba) in &frame_extras.item_atlas_tile_updates {
                let expected = (tile_size as usize) * (tile_size as usize) * 4;
                if tile_size > 0
                    && rgba.len() >= expected
                    && x_px + tile_size <= self.item_atlas_texture.width()
                    && y_px + tile_size <= self.item_atlas_texture.height()
                {
                    if use_direct_vk_tex_copy {
                        let byte_offset = self.vk_tex_copy_staging.len();
                        self.vk_tex_copy_staging.extend_from_slice(&rgba[..expected]);
                        self.vk_tex_copy_ops.push(vk_fast::VkTexCopySpec {
                            dst_image: item_atlas_vk_img,
                            mip_level: 0,
                            base_array_layer: 0,
                            x: x_px,
                            y: y_px,
                            width: tile_size,
                            height: tile_size,
                            byte_offset,
                            byte_len: expected,
                        });
                    } else {
                        self.frame_writes.write_rgba(
                            [wgpu::TexelCopyTextureInfo {
                                texture: &self.item_atlas_texture,
                                mip_level: 0,
                                origin: wgpu::Origin3d { x: x_px, y: y_px, z: 0 },
                                aspect: wgpu::TextureAspect::All,
                            }],
                            &rgba[..expected],
                            wgpu::Extent3d {
                                width: tile_size,
                                height: tile_size,
                                depth_or_array_layers: 1,
                            },
                        );
                    }
                }
            }
            if !use_direct_vk_tex_copy && self.vk_tex_sync.is_some() {
                self.pending_vk_sync_2d.push(self.item_atlas_3d_bg.bg.clone());
            }
        }
    }

    fn upload_held_map(&mut self, frame_extras: &FrameExtras, use_direct_vk_tex_copy: bool) {
        if let Some(ref bytes) = frame_extras.filled_map_rgba
            && bytes.len() == 128 * 128 * 4
        {
            if self.filled_map_tex.width() == 128 && self.filled_map_tex.height() == 128 {
                if use_direct_vk_tex_copy {
                    let byte_offset = self.vk_tex_copy_staging.len();
                    self.vk_tex_copy_staging.extend_from_slice(bytes);
                    self.vk_tex_copy_ops.push(vk_fast::VkTexCopySpec {
                        dst_image: vk_fast::extract_vk_image(&self.filled_map_tex),
                        mip_level: 0,
                        base_array_layer: 0,
                        x: 0,
                        y: 0,
                        width: 128,
                        height: 128,
                        byte_offset,
                        byte_len: bytes.len(),
                    });
                } else {
                    write_rgba(&self.queue, &self.filled_map_tex, 128, 128, bytes);
                    if self.vk_tex_sync.is_some() {
                        self.pending_vk_sync_2d.push(self.filled_map_bg.bg.clone());
                    }
                }
            } else {
                let map_tex = RgbaTexture {
                    width: 128,
                    height: 128,
                    rgba: bytes.clone(),
                };
                let (new_tex, new_view) = upload_rgba_texture_with_handle(
                    &self.device,
                    &self.queue,
                    &map_tex,
                    "mc-189-dynamic-filled-map-live",
                );
                self.filled_map_tex = new_tex;
                self.filled_map_bg = TexBindGroup::new(
                    crate::bindings::texture(
                        &self.device, "extra-entity-FilledMap-live", &self.texture_bgl,
                        &new_view, &self.nearest_sampler,
                    ),
                    &new_view,
                    vk_fast::VkSamplerKind::NearestClamp,
                );
                if let Some(ref mut vk) = self.vk_fast {
                    vk.invalidate_texture_descriptors(
                        self.glint_tex_bg.vk_handle().view,
                        self.glint_tex_bg.vk_handle().sampler,
                    );
                }
                if self.vk_tex_sync.is_some() {
                    self.pending_vk_sync_2d.push(self.filled_map_bg.bg.clone());
                }
            }
        }
    }

    fn upload_banner(&mut self, frame_extras: &FrameExtras, use_direct_vk_tex_copy: bool) {
        if let Some(ref bytes) = frame_extras.banner_rgba
            && bytes.len() == 64 * 64 * 4
        {
            if use_direct_vk_tex_copy {
                let byte_offset = self.vk_tex_copy_staging.len();
                self.vk_tex_copy_staging.extend_from_slice(bytes);
                self.vk_tex_copy_ops.push(vk_fast::VkTexCopySpec {
                    dst_image: vk_fast::extract_vk_image(&self.dynamic_banner_tex),
                    mip_level: 0,
                    base_array_layer: 0,
                    x: 0,
                    y: 0,
                    width: 64,
                    height: 64,
                    byte_offset,
                    byte_len: bytes.len(),
                });
            } else {
                write_rgba(&self.queue, &self.dynamic_banner_tex, 64, 64, bytes);
                if self.vk_tex_sync.is_some() {
                    self.pending_vk_sync_2d.push(self.dynamic_banner_bg.bg.clone());
                }
            }
        }
    }

    fn upload_skin(&mut self, frame_extras: &FrameExtras) {
        if let Some(ref bytes) = frame_extras.custom_skin_rgba
            && bytes.len() == 64 * 64 * 4
        {
            self.entity_tex_array.upload_custom_self_skin(&self.queue, bytes);
            if self.custom_skin_tex.width() == 64 && self.custom_skin_tex.height() == 64 {
                write_rgba(&self.queue, &self.custom_skin_tex, 64, 64, bytes);
            } else {
                let skin_tex = RgbaTexture {
                    width: 64,
                    height: 64,
                    rgba: bytes.clone(),
                };
                let (new_tex, new_view) = upload_rgba_texture_with_handle(
                    &self.device,
                    &self.queue,
                    &skin_tex,
                    "mc-189-dynamic-custom-skin-live",
                );
                self.custom_skin_tex = new_tex;
                self.custom_skin_bg = TexBindGroup::new(
                    crate::bindings::texture(
                        &self.device, "extra-entity-CustomPlayerSkin-live", &self.texture_bgl,
                        &new_view, &self.nearest_sampler,
                    ),
                    &new_view,
                    vk_fast::VkSamplerKind::NearestClamp,
                );
                if let Some(ref mut vk) = self.vk_fast {
                    vk.invalidate_texture_descriptors(
                        self.glint_tex_bg.vk_handle().view,
                        self.glint_tex_bg.vk_handle().sampler,
                    );
                }
            }
            if self.vk_tex_sync.is_some() {
                self.pending_vk_sync_array.push(self.entity_tex_array.bg.bg.clone());
                self.pending_vk_sync_2d.push(self.custom_skin_bg.bg.clone());
            }
        }
    }

    fn upload_cape(&mut self, frame_extras: &FrameExtras) {
        if let Some(ref bytes) = frame_extras.custom_cape_rgba
            && bytes.len() == 64 * 32 * 4
        {
            write_rgba(&self.queue, &self.custom_cape_tex, 64, 32, bytes);
            if self.vk_tex_sync.is_some() {
                self.pending_vk_sync_2d.push(self.custom_cape_bg.bg.clone());
            }
        }
    }

    fn upload_head_tiles(&mut self, frame_extras: &FrameExtras) {
        if !frame_extras.head_tile_uploads.is_empty() {
            use valkyria_assets::block_icons::{BLOCK_ICON_TILE_SIZE as N, head_tile_origin};
            let texture = &self.block_icon_texture;
            for (slot, pixels) in &frame_extras.head_tile_uploads {
                let Some((x, y)) = head_tile_origin(texture.width(), texture.height(), *slot) else {
                    continue;
                };
                if pixels.len() != (N * N * 4) as usize {
                    continue;
                }
                write_rgba_region(&self.queue, texture, 0, [x, y, 0], [N, N, 1], pixels);
            }
            if self.vk_tex_sync.is_some() {
                self.pending_vk_sync_ui.push(self.ui_textures.block_icon_atlas.bg.clone());
            }
        }
    }

    // Stage textures are independent of gameplay resource reloads.
    fn upload_cinematic(&mut self, frame: &FrameExtras) {
        for (src, slot, sampler, kind) in [
            (&frame.cinematic_atlas, &mut self.cinematic, &self.nearest_sampler, vk_fast::VkSamplerKind::NearestClamp),
            (&frame.lake_map, &mut self.lake_map, &self.repeat_sampler, vk_fast::VkSamplerKind::LinearRepeat),
        ] {
            let Some(tex) = src else { continue };
            if slot.as_ref().is_some_and(|(old, _)| std::sync::Arc::ptr_eq(old, tex)) {
                continue;
            }
            if slot.is_some() && let Some(vk) = &mut self.vk_fast {
                vk.invalidate_texture_descriptors(
                    self.glint_tex_bg.vk_handle().view, self.glint_tex_bg.vk_handle().sampler,
                );
            }
            let view = crate::texture_upload::upload_rgba_texture(&self.device, &self.queue, tex, "cinematic");
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cinematic"),
                layout: &self.texture_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
                ],
            });
            if self.vk_tex_sync.is_some() {
                self.pending_vk_sync_2d.push(bg.clone());
            }
            *slot = Some((tex.clone(), TexBindGroup::new(bg, &view, kind)));
        }
    }

    fn upload_panorama(&mut self, frame_extras: &FrameExtras) {
        // A loading/Nether frame has no panorama. Keep the current allocation resident until
        // a different image is ready. Both backends choose their view from this frame's Arc.
        if let Some(tex) = &frame_extras.panorama
            && !self
                .panorama.bg_custom
                .as_ref()
                .is_some_and(|(old, _)| std::sync::Arc::ptr_eq(old, tex))
        {
            let view = crate::texture_upload::upload_rgba_texture(&self.device, &self.queue, tex, "custom-sky");
            let bg = crate::bindings::texture(
                &self.device, "sky-panorama", &self.texture_bgl,
                &view, &self.repeat_sampler,
            );
            if self.vk_tex_sync.is_some() {
                self.pending_vk_sync_2d.push(bg.clone());
            }
            let custom = crate::gpu_buffers::TexBindGroup::new(bg, &view, vk_fast::VkSamplerKind::LinearRepeat);
            if let Some(vk) = &self.vk_fast {
                vk.set_panorama(custom.vk_handle());
            }
            self.panorama.bg_custom = Some((tex.clone(), custom));
        }
    }

    fn upload_keyed_textures(&mut self, frame_extras: &FrameExtras) {
        // All five caches stage writes without submitting any work. The descriptor
        // reset waits for the GPU, so do it once before dropping the first live view.
        // Recheck each key: earlier inserts in the batch can fill a cache.
        let mut before_eviction = self.vk_fast.as_mut();
        let mut prepare = |evicts: bool| {
            if evicts && let Some(vk) = before_eviction.take() {
                let glint = self.glint_tex_bg.vk_handle();
                vk.invalidate_texture_descriptors(glint.view, glint.sampler);
            }
        };
        let sync_vk = self.vk_tex_sync.is_some();
        for (key, rgba) in &frame_extras.keyed_skin_uploads {
            if crate::is_remote_print(*key) {
                prepare(self.remote_prints.would_evict(*key));
                let (_, bg) = self.remote_prints.upload(&self.device, &self.queue, &self.texture_bgl,
                    &self.nearest_sampler, "remote-print", *key, rgba);
                if sync_vk && let Some(bg) = bg { self.pending_vk_sync_2d.push(bg); }
                continue;
            }
            if *key == crate::HD_OUTFIT_KEY {
                let (_, bg) = self.outfit_cache.upload(&self.device, &self.queue, &self.texture_bgl,
                    &self.nearest_sampler, "local-outfit", *key, rgba);
                if sync_vk && let Some(bg) = bg { self.pending_vk_sync_2d.push(bg); }
                continue;
            }
            prepare(self.skin_cache.would_evict(*key));
            let (_, bg_opt) = self.skin_cache.upload(
                &self.device,
                &self.queue,
                &self.texture_bgl,
                &self.nearest_sampler,
                "cached-player-skin",
                *key,
                rgba,
            );
            if sync_vk && let Some(bg) = bg_opt {
                self.pending_vk_sync_2d.push(bg);
            }
            self.entity_tex_array.upload_remote_skin(&self.queue, *key, rgba);
        }
        if sync_vk && !frame_extras.keyed_skin_uploads.is_empty() {
            self.pending_vk_sync_array.push(self.entity_tex_array.bg.bg.clone());
        }
        for (key, rgba) in &frame_extras.keyed_banner_uploads {
            prepare(self.banner_cache.would_evict(*key));
            let (_, bg_opt) = self.banner_cache.upload(
                &self.device,
                &self.queue,
                &self.texture_bgl,
                &self.nearest_sampler,
                "cached-banner",
                *key,
                rgba,
            );
            if sync_vk && let Some(bg) = bg_opt {
                self.pending_vk_sync_2d.push(bg);
            }
        }
        for (map_id, rgba) in &frame_extras.keyed_map_uploads {
            let mkey = *map_id as u32 as u64;
            prepare(self.map_cache.would_evict(mkey));
            let (_, bg_opt) = self.map_cache.upload(
                &self.device,
                &self.queue,
                &self.texture_bgl,
                &self.nearest_sampler,
                "cached-filled-map",
                mkey,
                rgba,
            );
            if sync_vk && let Some(bg) = bg_opt {
                self.pending_vk_sync_2d.push(bg);
            }
        }
        for (key, rgba) in &frame_extras.keyed_cape_uploads {
            prepare(self.cape_cache.would_evict(*key));
            let (_, bg_opt) = self.cape_cache.upload(
                &self.device,
                &self.queue,
                &self.texture_bgl,
                &self.nearest_sampler,
                "cached-player-cape",
                *key,
                rgba,
            );
            if sync_vk && let Some(bg) = bg_opt {
                self.pending_vk_sync_2d.push(bg);
            }
        }
        for (key, width, height, rgba) in &frame_extras.keyed_ui_icon_uploads {
            prepare(self.ui_icon_cache.would_evict(*key, *width, *height));
            let (_, bg_opt) = self.ui_icon_cache.upload(
                &self.device,
                &self.queue,
                &self.ui_bgl,
                &self.ui_uniform_buf,
                &self.nearest_sampler,
                &self.lightmap_sampler,
                &self.glint_view,
                &self.repeat_sampler,
                *key,
                *width,
                *height,
                rgba,
            );
            if sync_vk && let Some(bg) = bg_opt {
                self.pending_vk_sync_ui.push(bg);
            }
        }
    }
}

#[test]
fn keyed_evictions_wait_once_per_batch() {
    use crate::texture_upload::{fallback_gui_textures, fallback_render_resources};
    use std::sync::atomic::Ordering;
    let atlas = valkyria_assets::BlockAtlas {
        rules: Default::default(),
        width: 64, height: 64, tile_size: 16, grid_cols: 4,
        rgba: vec![255; 64 * 64 * 4], tiles: Default::default(),
    };
    let resources = fallback_render_resources(atlas, fallback_gui_textures());
    let mut gpu = GpuState::new_offscreen(64, 64, &resources);
    if gpu.vk_fast.is_none() {
        return;
    }
    let waits = |gpu: &GpuState| gpu.vk_fast.as_ref().unwrap().test_idle_waits.load(Ordering::Relaxed);
    let initial = waits(&gpu);
    gpu.skin_cache.capacity = 1;
    let mut batch = FrameExtras::default();
    batch.keyed_skin_uploads.push((1, vec![255; 64 * 64 * 4]));
    batch.keyed_ui_icon_uploads.push((10, 4, 4, vec![255; 4 * 4 * 4]));
    gpu.upload_keyed_textures(&batch);
    assert_eq!(waits(&gpu), initial);
    batch.keyed_skin_uploads = (2..=4).map(|key| (key, vec![255; 64 * 64 * 4])).collect();
    batch.keyed_ui_icon_uploads[0] = (10, 8, 8, vec![255; 8 * 8 * 4]);
    gpu.upload_keyed_textures(&batch);
    assert_eq!(waits(&gpu), initial + 1);
    assert!(gpu.skin_cache.get_bg(4).is_some());
    batch.keyed_skin_uploads.clear();
    gpu.upload_keyed_textures(&batch);
    assert_eq!(waits(&gpu), initial + 1);
    batch.keyed_ui_icon_uploads[0] = (10, 4, 4, vec![255; 4 * 4 * 4]);
    gpu.upload_keyed_textures(&batch);
    assert_eq!(waits(&gpu), initial + 2);
}
