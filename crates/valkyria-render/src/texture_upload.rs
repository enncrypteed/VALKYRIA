//! GPU texture upload, mipmap generation, atlas array construction, and resource-pack texture resolution.

use std::collections::HashMap;

use valkyria_assets::{
    BlockAtlas, RgbaTexture, TextureMcmeta, VanillaGuiTextures, VanillaMobTextures,
    VanillaScreenTextures,
    extra_textures::BiomeColormaps,
};
use valkyria_mesher::BakedBlockCache;
use valkyria_models::MobTextureKey;

use crate::gpu_buffers::TexBindGroup;
use crate::mesher::{self, AtlasArrayLut, BiomeColormapBuffers};
use crate::types::{ExtraEntityTexture, RenderResources};
use crate::ui_batcher::mob_texture_key_name;
use crate::vk_fast;

pub(crate) fn upload_rgba_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tex: &RgbaTexture,
    label: &str,
) -> wgpu::TextureView {
    upload_rgba_texture_with_handle(device, queue, tex, label).1
}

/// Upload tightly packed RGBA8 pixels into the first mip level.
pub(crate) fn write_rgba(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
    pixels: &[u8],
) {
    write_rgba_region(queue, texture, 0, [0; 3], [width, height, 1], pixels);
}

/// Array uploads supply consecutive layers, each with exactly `height` rows.
pub(crate) fn write_rgba_region(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    mip_level: u32,
    [x, y, z]: [u32; 3],
    [width, height, layers]: [u32; 3],
    pixels: &[u8],
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level,
            origin: wgpu::Origin3d { x, y, z },
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: layers,
        },
    );
}

/// An inverse gamma calculation here only has 256 possible outputs. Bucket
/// linear intensities by exponent and the first seven fraction bits. A
/// bucket spans at most 129/128 of its lower bound, less than the closest
/// two adjacent gamma thresholds ((255/254)^2.2). One comparison resolves
/// the output byte. The darkest nonzero 4-way average is above 2^-20.
struct MipGamma {
    linear: [f64; 256],
    candidate: [u8; 20 * 128 + 1],
    roundtrip: [u8; 256],
}

impl MipGamma {
    fn shared() -> &'static Self {
        static TABLE: std::sync::OnceLock<MipGamma> = std::sync::OnceLock::new();
        TABLE.get_or_init(|| {
            let linear = std::array::from_fn(|i| (i as f64 / 255.0).powf(2.2));
            let roundtrip = linear.map(Self::reference);
            let mut candidate = [0; 20 * 128 + 1];
            for i in 1..256 {
                let begin = Self::bin(linear[i]);
                let end = linear.get(i + 1).map_or(candidate.len(), |&x| Self::bin(x));
                debug_assert!(begin < end);
                candidate[begin..end].fill(i as u8);
            }
            Self { linear, candidate, roundtrip }
        })
    }

    fn reference(x: f64) -> u8 {
        (x.powf(1.0 / 2.2) * 255.0).clamp(0.0, 255.0) as u8
    }

    #[inline]
    fn bin(x: f64) -> usize {
        ((x.to_bits() >> 45) as usize).saturating_sub((1023 - 20) * 128)
    }

    #[inline]
    fn encode(&self, x: f64) -> u8 {
        let hi = self.candidate[Self::bin(x)];
        let edge = self.linear[usize::from(hi)];
        // powf followed by truncation can be one unit low on constant
        // colors. Match the platform's original rounding even at the edge.
        if x == edge {
            return self.roundtrip[usize::from(hi)];
        }
        if (x - edge).abs() < 1e-14 || x > 1.0 - 1e-14 {
            return Self::reference(x);
        }
        hi - u8::from(x < edge)
    }
}

#[test]
fn mip_gamma_matches_original_at_boundaries_and_mixed_texels() {
    let g = MipGamma::shared();
    let check = |x: f64| assert_eq!(g.encode(x), MipGamma::reference(x), "gamma at {x:?}");
    for &v in &g.linear {
        check(v);
        if v > 0.0 { check(v.next_down()); }
        if v < 1.0 { check(v.next_up()); }
        for &w in &g.linear {
            check((v + w) * 0.5);
            check((w + v + v) * (1.0 / 3.0));
            check((v + v + w + w) * 0.25);
        }
    }
    let mut random = 189u32;
    for _ in 0..250_000 {
        random = random.wrapping_mul(1664525).wrapping_add(1013904223);
        let [a, b, c, d] = random.to_le_bytes().map(|x| g.linear[x as usize]);
        check((a + b + c + d) * 0.25);
    }
}

/// `TextureUtil.blendColors` / `blendColorComponent` (`TextureUtil.java:81-130`):
/// blends RGB & alpha in linearized gamma-2.2 space (`(c / 255)^2.2 -> average -> ^(1 / 2.2)`),
/// skipping fully transparent texels (`a == 0`) and discarding low blended alpha `< 96` (`-> 0`)
/// whenever any texel in the 2×2 block is transparent so distant foliage/leaves stay crisp.
pub(crate) fn downsample_rgba_2x2(src_w: u32, src_h: u32, src: &[u8]) -> (u32, u32, Vec<u8>) {
    let dst_w = (src_w / 2).max(1);
    let dst_h = (src_h / 2).max(1);
    let mut dst = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];

    let gamma = MipGamma::shared();
    let gamma_lut = &gamma.linear;

    for y in 0..dst_h {
        let sy0 = (y * 2).min(src_h - 1);
        let sy1 = (sy0 + 1).min(src_h - 1);
        for x in 0..dst_w {
            let sx0 = (x * 2).min(src_w - 1);
            let sx1 = (sx0 + 1).min(src_w - 1);
            let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];

            let mut r_lin = 0.0f64;
            let mut g_lin = 0.0f64;
            let mut b_lin = 0.0f64;
            let mut a_lin = 0.0f64;
            let mut rgb_count = 0u32;

            for &(sx, sy) in &coords {
                let i = ((sy * src_w + sx) * 4) as usize;
                let a = src[i + 3];
                if a != 0 {
                    r_lin += gamma_lut[src[i] as usize];
                    g_lin += gamma_lut[src[i + 1] as usize];
                    b_lin += gamma_lut[src[i + 2] as usize];
                    a_lin += gamma_lut[a as usize];
                    rgb_count += 1;
                }
            }

            // Divide RGB by opaque texel count so partially transparent foliage/leaves keep full
            // true color brightness across mip levels (preventing distant trees from turning dark),
            // while alpha averages across all 4 texels to preserve cutout coverage.
            let inv_rgb = if rgb_count > 0 {
                1.0 / f64::from(rgb_count)
            } else {
                0.0
            };
            let r_out = gamma.encode(r_lin * inv_rgb);
            let g_out = gamma.encode(g_lin * inv_rgb);
            let b_out = gamma.encode(b_lin * inv_rgb);
            let mut a_out = gamma.encode(a_lin * 0.25);
            if rgb_count < 4 && a_out < 96 {
                a_out = 0;
            }

            let di = ((y * dst_w + x) * 4) as usize;
            dst[di] = r_out;
            dst[di + 1] = g_out;
            dst[di + 2] = b_out;
            dst[di + 3] = a_out;
        }
    }

    (dst_w, dst_h, dst)
}

/// Generate a clean 2x2 alpha-weighted box-filter mipmap chain (`mip_levels` total including level 0).
pub(crate) fn generate_rgba_mipmaps(
    base_w: u32,
    base_h: u32,
    base_rgba: &[u8],
    requested_levels: u32,
) -> Vec<(u32, u32, Vec<u8>)> {
    let max_dim = base_w.max(base_h).max(1);
    let max_levels = 32 - max_dim.leading_zeros();
    let levels = requested_levels.clamp(1, max_levels);

    let expected = (base_w as usize) * (base_h as usize) * 4;
    let mut chain = Vec::with_capacity(levels as usize);
    chain.push((base_w, base_h, base_rgba[..expected].to_vec()));

    for _ in 1..levels {
        let (pw, ph, ref prev) = chain[chain.len() - 1];
        chain.push(downsample_rgba_2x2(pw, ph, prev));
    }
    chain
}

/// Fill RGB of fully transparent texels (`a == 0`) with the average RGB of neighboring opaque
/// texels (keeping `a == 0` untouched) so linear & 16× anisotropic filtering on `Texture2DArray`
/// cutout tiles (Fancy Leaves, grass overlays) never pulls black fringes from `(0,0,0,0)` holes.
pub(crate) fn bleed_transparent_tile_rgb(w: u32, h: u32, rgba: &mut [u8]) {
    let w_u = w as usize;
    let h_u = h as usize;
    if w_u == 0 || h_u == 0 || rgba.len() < w_u * h_u * 4 {
        return;
    }
    let mut any_transparent = false;
    let mut sum_r = 0u64;
    let mut sum_g = 0u64;
    let mut sum_b = 0u64;
    let mut opaque_n = 0u64;
    for px in rgba.chunks_exact(4) {
        if px[3] == 0 {
            any_transparent = true;
        } else {
            sum_r += u64::from(px[0]);
            sum_g += u64::from(px[1]);
            sum_b += u64::from(px[2]);
            opaque_n += 1;
        }
    }
    if !any_transparent || opaque_n == 0 {
        return;
    }
    let avg_r = (sum_r / opaque_n) as u8;
    let avg_g = (sum_g / opaque_n) as u8;
    let avg_b = (sum_b / opaque_n) as u8;
    // Only transparent RGB is written, and only nontransparent RGB is read.
    // The alpha plane never changes, so no tile snapshot is needed.
    for y in 0..h_u {
        let rows = [if y == 0 { h_u - 1 } else { y - 1 }, y, if y + 1 == h_u { 0 } else { y + 1 }];
        for x in 0..w_u {
            let idx = (y * w_u + x) * 4;
            if rgba[idx + 3] != 0 {
                continue;
            }
            let mut nr = 0u32;
            let mut ng = 0u32;
            let mut nb = 0u32;
            let mut nc = 0u32;
            let cols = [if x == 0 { w_u - 1 } else { x - 1 }, x, if x + 1 == w_u { 0 } else { x + 1 }];
            for ny in rows {
                for nx in cols {
                    let nidx = (ny * w_u + nx) * 4;
                    if rgba[nidx + 3] != 0 {
                        nr += u32::from(rgba[nidx]);
                        ng += u32::from(rgba[nidx + 1]);
                        nb += u32::from(rgba[nidx + 2]);
                        nc += 1;
                    }
                }
            }
            if nc > 0 {
                rgba[idx] = (nr / nc) as u8;
                rgba[idx + 1] = (ng / nc) as u8;
                rgba[idx + 2] = (nb / nc) as u8;
            } else {
                rgba[idx] = avg_r;
                rgba[idx + 1] = avg_g;
                rgba[idx + 2] = avg_b;
            }
        }
    }
}

/// Generates a clean linear-alpha-mask mipmap chain for single-pass composited `grass_side`
/// (`texel.a` = `0..255` biome-tint overlay weight; RGB averages smoothly in gamma-2.2 across
/// all 4 texels without discarding low-alpha mip edges, keeping distant grass rims lush and smooth).
pub(crate) fn generate_composited_mask_mipmaps(
    base_w: u32,
    base_h: u32,
    base_rgba: &[u8],
    requested_levels: u32,
) -> Vec<(u32, u32, Vec<u8>)> {
    let max_dim = base_w.max(base_h).max(1);
    let max_levels = 32 - max_dim.leading_zeros();
    let levels = requested_levels.clamp(1, max_levels);
    let expected = (base_w as usize) * (base_h as usize) * 4;
    let mut chain = Vec::with_capacity(levels as usize);
    chain.push((base_w, base_h, base_rgba[..expected].to_vec()));
    let gamma = MipGamma::shared();
    let gamma_lut = &gamma.linear;
    for _ in 1..levels {
        let (pw, ph, ref prev) = chain[chain.len() - 1];
        let dw = (pw / 2).max(1);
        let dh = (ph / 2).max(1);
        let mut dst = vec![0u8; (dw as usize) * (dh as usize) * 4];
        for y in 0..dh {
            let sy0 = (y * 2).min(ph - 1);
            let sy1 = (sy0 + 1).min(ph - 1);
            for x in 0..dw {
                let sx0 = (x * 2).min(pw - 1);
                let sx1 = (sx0 + 1).min(pw - 1);
                let mut r_l = 0.0f64;
                let mut g_l = 0.0f64;
                let mut b_l = 0.0f64;
                let mut a_sum = 0u32;
                for &(sx, sy) in &[(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)] {
                    let i = ((sy * pw + sx) * 4) as usize;
                    r_l += gamma_lut[prev[i] as usize];
                    g_l += gamma_lut[prev[i + 1] as usize];
                    b_l += gamma_lut[prev[i + 2] as usize];
                    a_sum += u32::from(prev[i + 3]);
                }
                let di = ((y * dw + x) * 4) as usize;
                dst[di] = gamma.encode(r_l * 0.25);
                dst[di + 1] = gamma.encode(g_l * 0.25);
                dst[di + 2] = gamma.encode(b_l * 0.25);
                dst[di + 3] = ((a_sum + 2) / 4).min(255) as u8;
            }
        }
        chain.push((dw, dh, dst));
    }
    chain
}

/// Mip 0 borrows the existing atlas. Keep the smaller mip levels until both
/// the conventional 2D texture and vertex-pulled array have been uploaded.
pub(crate) struct AtlasMips<'a> {
    levels: Vec<(u32, u32, std::borrow::Cow<'a, [u8]>)>,
}

impl<'a> AtlasMips<'a> {
    fn new(atlas: &'a BlockAtlas, requested: u32) -> Self {
        use std::borrow::Cow;
        let w = atlas.width;
        let h = atlas.height;
        let bytes = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        let base = if bytes > 0 && bytes <= atlas.rgba.len() {
            (w, h, Cow::Borrowed(&atlas.rgba[..bytes]))
        } else {
            let missing = valkyria_assets::vanilla_missing_texture();
            (missing.width, missing.height, Cow::Owned(missing.rgba))
        };
        let n = requested.clamp(1, 32 - base.0.max(base.1).leading_zeros());
        let mut levels = Vec::with_capacity(n as usize);
        levels.push(base);
        for _ in 1..n {
            let (w, h, pixels) = levels.last().unwrap();
            let (w, h, pixels) = downsample_rgba_2x2(*w, *h, pixels);
            levels.push((w, h, Cow::Owned(pixels)));
        }
        Self { levels }
    }

    fn copy_tile(&self, level: usize, ox: u32, oy: u32, side: u32, out: &mut [u8]) {
        let (w, h, pixels) = &self.levels[level];
        let (x, y, size) = (ox >> level, oy >> level, side >> level);
        if x + size > *w || y + size > *h {
            out.fill(0);
            return;
        }
        let stride = *w as usize * 4;
        let offset = y as usize * stride + x as usize * 4;
        for (row, dst) in out.chunks_exact_mut(size as usize * 4).enumerate() {
            let i = offset + row * stride;
            dst.copy_from_slice(&pixels[i..i + dst.len()]);
        }
    }
}

fn append_array_tile(
    batch: &mut [Vec<u8>],
    mips: &AtlasMips<'_>,
    side: u32,
    ox: u32,
    oy: u32,
    overlay: Option<(u32, u32)>,
) {
    let levels = batch.len() as u32;
    // At aligned origins every 2x2 filter footprint stays within this tile,
    // so the atlas mip is exactly the per-tile result, before alpha bleed.
    if overlay.is_none() && (ox | oy).trailing_zeros() >= levels - 1 {
        for (level, data) in batch.iter_mut().enumerate() {
            let size = side >> level;
            let start = data.len();
            data.resize(start + size as usize * size as usize * 4, 0);
            let tile = &mut data[start..];
            mips.copy_tile(level, ox, oy, side, tile);
            bleed_transparent_tile_rgb(size, size, tile);
        }
        return;
    }

    // Preserve independent filtering for unaligned tiles and the special
    // linear-alpha grass overlay. The main 2D atlas never contains this mask.
    let mut tile = vec![0; side as usize * side as usize * 4];
    mips.copy_tile(0, ox, oy, side, &mut tile);
    let chain = if let Some((x, y)) = overlay {
        let mut mask = vec![0; tile.len()];
        mips.copy_tile(0, x, y, side, &mut mask);
        for (px, color) in tile.as_chunks_mut::<4>().0.iter_mut().zip(mask.as_chunks::<4>().0) {
            if color[3] >= 128 {
                px[..3].copy_from_slice(&color[..3]);
                px[3] = 255;
            } else {
                px[3] = 0;
            }
        }
        generate_composited_mask_mipmaps(side, side, &tile, levels)
    } else {
        let mut chain = generate_rgba_mipmaps(side, side, &tile, levels);
        for (mw, mh, data) in &mut chain {
            bleed_transparent_tile_rgb(*mw, *mh, data);
        }
        chain
    };
    for (dst, (_, _, data)) in batch.iter_mut().zip(chain) {
        dst.extend_from_slice(&data);
    }
}

#[test]
fn batched_tiles_match_standalone_filtering_with_cutouts_and_misaligned_origins() {
    let atlas = BlockAtlas {
        rules: Default::default(),
        width: 64, height: 64, tile_size: 16, grid_cols: 4, tiles: HashMap::new(),
        rgba: (0..4096u32).flat_map(|x| {
            let mut px = x.wrapping_mul(2654435761).to_le_bytes();
            if x % 5 == 0 { px[3] = 0; }
            px
        }).collect(),
    };
    for level_count in 1..=5 {
        let mips = AtlasMips::new(&atlas, level_count);
        let mut batch = vec![vec![]; level_count as usize];
        for (x, y) in [(0, 0), (16, 32), (3, 5), (48, 48)] {
            append_array_tile(&mut batch, &mips, 16, x, y, None);
            let mut tile = Vec::new();
            for row in y..y + 16 {
                let i = (row * atlas.width + x) as usize * 4;
                tile.extend_from_slice(&atlas.rgba[i..i + 64]);
            }
            let reference = generate_rgba_mipmaps(16, 16, &tile, level_count);
            for (dest, (w, h, mut rgba)) in batch.iter().zip(reference) {
                bleed_transparent_tile_rgb(w, h, &mut rgba);
                assert_eq!(&dest[dest.len()-rgba.len()..], rgba);
            }
        }
    }
}

/// Four variants are contiguous in the array. Generating them after filtering
/// preserves the base mip colors, alpha bleed and the order of gamma rounding.
pub(crate) fn rotate_tile_group(src: &[u8], side: usize, mirror: bool, out: &mut [u8]) {
    let n = 4 * side * side;
    debug_assert_eq!(src.len(), n);
    debug_assert_eq!(out.len(), 4 * n);
    let last = side - 1;
    for (index, dst) in out.chunks_exact_mut(n).enumerate() {
        let transform = index << usize::from(mirror);
        if transform == 0 {
            dst.copy_from_slice(src);
            continue;
        }
        for y in 0..side {
            for x in 0..side {
                let (mut sx, sy) = match transform & 3 {
                    1 => (last - y, x),
                    2 => (last - x, last - y),
                    3 => (y, last - x),
                    _ => (x, y),
                };
                if transform & 4 != 0 {
                    sx = last - sx;
                }
                let si = (sy * side + sx) * 4;
                let di = (y * side + x) * 4;
                dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }
    }
}

#[test]
fn oriented_texture_groups_preserve_texels_at_every_mip_size() {
    for side in [1, 2, 4, 8, 16, 32, 64] {
        let source: Vec<u8> = (0..side * side)
            .flat_map(|i| (i as u32).to_le_bytes())
            .collect();
        let mut group = vec![0; source.len() * 4];
        for mirror in [false, true] {
            rotate_tile_group(&source, side, mirror, &mut group);
            for (variant, image) in group.chunks_exact(source.len()).enumerate() {
                let t = variant << usize::from(mirror);
                for (i, pixel) in image.as_chunks::<4>().0.iter().enumerate() {
                    let mut xy = (i % side, i / side);
                    for _ in 0..(t & 3) {
                        xy = (side - 1 - xy.1, xy.0);
                    }
                    if t & 4 != 0 {
                        xy.0 = side - 1 - xy.0;
                    }
                    assert_eq!(
                        u32::from_le_bytes(*pixel),
                        (xy.1 * side + xy.0) as u32
                    );
                }
            }
        }
    }
}

pub(crate) fn build_block_atlas_array_resources(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    block_atlas: &BlockAtlas,
    mips: &AtlasMips<'_>,
    array_bgl: &wgpu::BindGroupLayout,
    mipmap_repeat_sampler: &wgpu::Sampler,
) -> (wgpu::Texture, TexBindGroup, TexBindGroup, AtlasArrayLut, u32) {
    let max_array_layers = device.limits().max_texture_array_layers as usize;
    mesher::set_max_atlas_array_layers(max_array_layers);
    let lut = AtlasArrayLut::from_atlas_with_max_layers(block_atlas, max_array_layers);
    let (ts, layers, mip_levels) = if lut.tile_size == 0 || lut.layer_count == 0 {
        (1u32, 1u32, 1u32)
    } else {
        let max_mip_for_tile = (lut.tile_size.trailing_zeros() + 1).max(1);
        (
            lut.tile_size,
            lut.layer_count + lut.variant_layers,
            (mips.levels.len() as u32).clamp(1, max_mip_for_tile),
        )
    };
    let gpu_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("mc-189-block-atlas-array"),
        size: wgpu::Extent3d {
            width: ts,
            height: ts,
            depth_or_array_layers: layers,
        },
        mip_level_count: mip_levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    if lut.tile_size > 0 && lut.layer_count > 0 {
        // Each queue write may allocate staging space and track a transition.
        // Batch adjacent layers, with a bounded working set for HD packs.
        let tile_bytes = ts as usize * ts as usize * 4;
        let batch_size = ((1024 * 1024 / tile_bytes).max(1)).min(layers as usize);
        let mut batch: Vec<Vec<u8>> = (0..mip_levels)
            .map(|level| Vec::with_capacity(batch_size * (tile_bytes >> (level * 2))))
            .collect();
        let variant_mips = if lut.variant_layers > 0 { mip_levels } else { 0 };
        let mut rotated: Vec<Vec<u8>> = (0..variant_mips)
            .map(|level| vec![0; lut.variant_layers as usize * (tile_bytes >> (level * 2))])
            .collect();
        for (page, origins) in lut.layer_rects_px.chunks(batch_size).enumerate() {
            let first = page * batch_size;
            for (index, &(ox, oy)) in origins.iter().enumerate() {
                let overlay = lut.grass_side_composited
                    .filter(|&(layer, _)| layer as usize == first + index)
                    .map(|(_, origin)| origin);
                append_array_tile(&mut batch, mips, ts, ox, oy, overlay);
                let Some(groups) = lut.variants.get(first + index) else { continue };
                for (mode, &start) in groups.iter().enumerate() {
                    if start == u16::MAX { continue; }
                    let layer = usize::from(start) - lut.layer_count as usize;
                    for (level, (data, variants)) in batch.iter().zip(&mut rotated).enumerate() {
                        let side = ts as usize >> level;
                        let n = 4 * side * side;
                        rotate_tile_group(
                            &data[data.len() - n..], side, mode != 0,
                            &mut variants[n * layer..n * (layer + 4)],
                        );
                    }
                }
            }
            for (level, data) in batch.iter_mut().enumerate() {
                let side = ts >> level;
                write_rgba_region(
                    queue,
                    &gpu_tex,
                    level as u32,
                    [0, 0, first as u32],
                    [side, side, origins.len() as u32],
                    data,
                );
                data.clear();
            }
        }
        if lut.variant_layers > 0 {
            for (level, data) in rotated.iter().enumerate() {
                let side = ts >> level;
                write_rgba_region(
                    queue,
                    &gpu_tex,
                    level as u32,
                    [0, 0, lut.layer_count],
                    [side, side, lut.variant_layers],
                    data,
                );
            }
        }
    } else {
        write_rgba(queue, &gpu_tex, 1, 1, &[255, 255, 255, 255]);
    }

    let view_mipped = gpu_tex.create_view(&wgpu::TextureViewDescriptor {
        label: Some("mc-189-block-atlas-array-mipped"),
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        base_mip_level: 0,
        mip_level_count: Some(mip_levels),
        base_array_layer: 0,
        array_layer_count: Some(layers),
        ..Default::default()
    });
    let bg = TexBindGroup::new(
        crate::bindings::texture(
            device, "atlas-array-bg", array_bgl,
            &view_mipped, mipmap_repeat_sampler,
        ),
        &view_mipped,
        vk_fast::VkSamplerKind::AtlasMipmapRepeat,
    );
    // Vanilla `EnumWorldBlockLayer.CUTOUT_MIPPED`: Fancy Leaves & grass side overlays use the
    // full mipmap chain + 16× anisotropic filtering so distant forests never sparkle or thrash L1.
    let cutout_bg = TexBindGroup::new(
        crate::bindings::texture(
            device, "atlas-array-cutout-mipped-bg", array_bgl,
            &view_mipped, mipmap_repeat_sampler,
        ),
        &view_mipped,
        vk_fast::VkSamplerKind::AtlasMipmapRepeat,
    );
    (gpu_tex, bg, cutout_bg, lut, mip_levels)
}

pub(crate) fn upload_block_atlas<'a>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    atlas: &'a BlockAtlas,
    requested_mips: u32,
    label: &str,
) -> (wgpu::Texture, wgpu::TextureView, AtlasMips<'a>) {
    let chain = AtlasMips::new(atlas, requested_mips);
    let (width, height, _) = chain.levels[0];
    let mip_level_count = chain.levels.len() as u32;

    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let gpu_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, (mw, mh, data)) in chain.levels.iter().enumerate() {
        write_rgba_region(queue, &gpu_tex, level as u32, [0, 0, 0], [*mw, *mh, 1], data);
    }
    let view = gpu_tex.create_view(&wgpu::TextureViewDescriptor::default());
    (gpu_tex, view, chain)
}

pub(crate) fn upload_rgba_texture_with_handle(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tex: &RgbaTexture,
    label: &str,
) -> (wgpu::Texture, wgpu::TextureView) {
    upload_rgba_pixels(device, queue, tex.width, tex.height, &tex.rgba, label)
}

pub(crate) fn upload_rgba_pixels(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    pixels: &[u8],
    label: &str,
) -> (wgpu::Texture, wgpu::TextureView) {
    let valid = width > 0 && height > 0
        && pixels.len() >= (width as usize).saturating_mul(height as usize).saturating_mul(4);
    let fallback;
    let (width, height, pixels): (u32, u32, &[u8]) = if valid {
        (width, height, pixels)
    } else {
        fallback = valkyria_assets::vanilla_missing_texture();
        (fallback.width, fallback.height, &fallback.rgba)
    };
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let gpu_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    write_rgba(queue, &gpu_tex, width, height, &pixels[..(width as usize * height as usize * 4)]);
    let view = gpu_tex.create_view(&wgpu::TextureViewDescriptor::default());
    (gpu_tex, view)
}

/// Intentional 1×1 opaque white texture used ONLY for untextured `ScreenTexture::Solid` color quads.
pub(crate) fn white_1x1() -> RgbaTexture {
    RgbaTexture {
        width: 1,
        height: 1,
        rgba: vec![255, 255, 255, 255],
    }
}

/// Reusable GPU sampler variant selected from a vanilla 1.8.9 `.png.mcmeta` `"texture"` section
/// (`TextureMetadataSection`: `blur` -> linear vs nearest, `clamp` -> clamp-to-edge vs repeat).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextureSamplerKind {
    NearestRepeat,
    NearestClamp,
    LinearRepeat,
    LinearClamp,
}

#[inline]
pub(crate) const fn sampler_kind_for_mcmeta(mcmeta: &TextureMcmeta) -> TextureSamplerKind {
    match (mcmeta.blur, mcmeta.clamp) {
        (false, false) => TextureSamplerKind::NearestRepeat,
        (false, true) => TextureSamplerKind::NearestClamp,
        (true, false) => TextureSamplerKind::LinearRepeat,
        (true, true) => TextureSamplerKind::LinearClamp,
    }
}

#[inline]
pub(crate) fn select_sampler_for_mcmeta<'a>(
    mcmeta: &TextureMcmeta,
    nearest_repeat: &'a wgpu::Sampler,
    nearest_clamp: &'a wgpu::Sampler,
    linear_repeat: &'a wgpu::Sampler,
    linear_clamp: &'a wgpu::Sampler,
) -> &'a wgpu::Sampler {
    match sampler_kind_for_mcmeta(mcmeta) {
        TextureSamplerKind::NearestRepeat => nearest_repeat,
        TextureSamplerKind::NearestClamp => nearest_clamp,
        TextureSamplerKind::LinearRepeat => linear_repeat,
        TextureSamplerKind::LinearClamp => linear_clamp,
    }
}

/// Initialize the dynamic custom player skin texture from `skin_steve` at its native dimensions
/// (supporting vanilla 64×64, legacy 64×32, and HD 128×128+ resource-pack skins), falling back
/// ONLY to vanilla's canonical missing texture if empty or invalid (never a synthetic solid fill).
pub(crate) fn resolve_custom_skin_init(skin_steve: &RgbaTexture) -> RgbaTexture {
    let expected = (skin_steve.width as usize)
        .saturating_mul(skin_steve.height as usize)
        .saturating_mul(4);
    if skin_steve.width > 0 && skin_steve.height > 0 && expected > 0 && skin_steve.rgba.len() >= expected
    {
        RgbaTexture {
            width: skin_steve.width,
            height: skin_steve.height,
            rgba: skin_steve.rgba[..expected].to_vec(),
        }
    } else {
        valkyria_assets::vanilla_missing_texture()
    }
}

/// Transparent 64×32 `[0, 0, 0, 0]` RGBA texture for the uninitialized custom cape slot
/// (never a synthetic solid crimson fallback).
pub(crate) fn transparent_cape_64x32() -> RgbaTexture {
    RgbaTexture {
        width: 64,
        height: 32,
        rgba: vec![0u8; 64 * 32 * 4],
    }
}

/// Convert active-pack [`BiomeColormaps`] (`256×256` grass + foliage RGBA) into mesher
/// [`BiomeColormapBuffers`], returning `None` if either colormap is missing or malformed.
pub fn biome_colormaps_to_buffers(cm: &BiomeColormaps) -> Option<BiomeColormapBuffers> {
    if cm.grass.width == 256
        && cm.grass.height == 256
        && cm.grass.rgba.len() == 256 * 256 * 4
        && cm.foliage.width == 256
        && cm.foliage.height == 256
        && cm.foliage.rgba.len() == 256 * 256 * 4
    {
        Some(BiomeColormapBuffers {
            grass_rgba: cm.grass.rgba.clone(),
            foliage_rgba: cm.foliage.rgba.clone(),
        })
    } else {
        None
    }
}

/// Resolve startup grass/foliage colormaps from active resource pack [`RenderResources`] first,
/// falling back to vanilla `client.zip` only when `resources.biome_colormaps` was not supplied.
pub(crate) fn resolve_startup_biome_colormaps(resources: &RenderResources) -> Option<BiomeColormapBuffers> {
    resources
        .biome_colormaps
        .as_deref()
        .and_then(biome_colormaps_to_buffers)
        .or_else(load_vanilla_biome_colormaps)
}

/// Sync all active-pack font metric tables (2D ASCII, 2D SGA, 3D Sign ASCII, and 65536-byte
/// `glyph_sizes.bin`) from a [`RenderResources`] bundle.
pub(crate) fn sync_font_metrics_from_resources(resources: &RenderResources) {
    valkyria_ui::quad::set_pack_text_colors(&resources.text_colors);
    if let Some(widths) = resources.ascii_char_widths.as_ref() {
        valkyria_ui::quad::set_ascii_glyph_advances(widths);
        valkyria_models::set_sign_ascii_glyph_advances(widths);
    }
    if let Some(misc) = resources.misc_hud_textures.as_ref() {
        valkyria_ui::quad::set_sga_glyph_advances(&misc.sga_glyph_advances);
    }
    if let Some(uni) = resources.unicode_font.as_ref() {
        if uni.glyph_sizes.len() >= 65_536 {
            let table = uni.glyph_sizes_array();
            valkyria_ui::quad::set_glyph_sizes(&table);
        } else {
            valkyria_ui::quad::set_unicode_glyph_sizes(&uni.glyph_sizes);
        }
    } else {
        valkyria_ui::quad::set_unicode_glyph_sizes(&[]);
    }
}

/// Sync all active-pack font metric tables (2D ASCII, 2D SGA, 3D Sign ASCII, and 65536-byte
/// `glyph_sizes.bin`) from a [`valkyria_assets::reload_snapshot::ResourceReloadSnapshot`].
pub fn sync_font_metrics_from_snapshot(
    snapshot: &valkyria_assets::reload_snapshot::ResourceReloadSnapshot,
) {
    valkyria_ui::quad::set_pack_text_colors(&snapshot.text_colors);
    valkyria_ui::quad::set_ascii_glyph_advances(&snapshot.ascii_char_widths);
    valkyria_ui::quad::set_sga_glyph_advances(&snapshot.sga_glyph_advances);
    valkyria_models::set_sign_ascii_glyph_advances(&snapshot.ascii_char_widths);
    if snapshot.unicode_font.glyph_sizes.len() >= 65_536 {
        let mut table = [0u8; 65_536];
        table.copy_from_slice(&snapshot.unicode_font.glyph_sizes[..65_536]);
        valkyria_ui::quad::set_glyph_sizes(&table);
    } else {
        valkyria_ui::quad::set_unicode_glyph_sizes(&snapshot.unicode_font.glyph_sizes);
    }
}

/// Crop a single named RGBA sub-texture (e.g. `"tnt_side"`) at its native stitched rectangle out of
/// a packed [`BlockAtlas`] so entity passes can bind it directly with `0..1` UVs (supports mixed-res packs).
pub(crate) fn extract_block_atlas_tile_rgba(atlas: &BlockAtlas, tile_name: &str) -> Option<RgbaTexture> {
    let (ox, oy, tw, th) = atlas.tile_rect_px(tile_name)?;
    if tw == 0 || th == 0 || ox + tw > atlas.width || oy + th > atlas.height {
        return None;
    }
    let mut rgba = Vec::with_capacity((tw * th * 4) as usize);
    for row in 0..th {
        let start = (((oy + row) * atlas.width + ox) * 4) as usize;
        let end = start + (tw * 4) as usize;
        if end > atlas.rgba.len() {
            return None;
        }
        rgba.extend_from_slice(&atlas.rgba[start..end]);
    }
    Some(RgbaTexture {
        width: tw,
        height: th,
        rgba,
    })
}

/// Best-effort lookup of a vanilla 1.8.9 client archive path on disk.
pub(crate) fn find_vanilla_archive_path() -> Option<std::path::PathBuf> {
    if let Some(paths) = valkyria_core::game_paths::configured() {
        return paths.jar.is_file().then(|| paths.jar.clone());
    }
    let mut candidates = vec![
        std::path::PathBuf::from("client.zip"),
        std::path::PathBuf::from("1.8.9.jar"),
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client.zip"),
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../1.8.9.jar"),
    ];
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("client.zip"));
        candidates.push(dir.join("1.8.9.jar"));
    }
    candidates.into_iter().find(|p| p.exists())
}

/// Best-effort lookup of a vanilla 1.8.9 client archive on disk so dedicated entity/environment
/// textures (`armorstand/wood.png`, `experience_orb.png`, `endercrystal.png`, `end_sky.png`, etc.)
/// load directly from the official jar even when callers pass minimal [`RenderResources`].
pub(crate) fn try_open_vanilla_archive() -> Option<valkyria_assets::VanillaAssets> {
    let path = find_vanilla_archive_path()?;
    valkyria_assets::VanillaAssets::open(&path).ok()
}

/// Build a unified 12-domain [`valkyria_assets::reload_snapshot::ResourceReloadSnapshot`],
/// matching [`RenderResources`], and optional [`BiomeColormapBuffers`] from vanilla
/// `client.zip`/`1.8.9.jar` overlaid with `pack_paths` (highest priority first).
pub(crate) fn reload_resource_snapshot_from_packs(
    pack_paths: &[std::path::PathBuf],
    active_lang: &str,
    mipmap_levels: u32,
) -> Option<(
    valkyria_assets::reload_snapshot::ResourceReloadSnapshot,
    RenderResources,
    Option<BiomeColormapBuffers>,
)> {
    let Some(base_path) = find_vanilla_archive_path() else {
        log::warn!("Resource pack hot-reload skipped: vanilla client.zip/1.8.9.jar not found");
        return None;
    };
    let assets_dir = valkyria_core::game_paths::paths().assets.as_path();
    let assets_opt = if assets_dir.exists() {
        Some(assets_dir)
    } else {
        None
    };
    let base = match valkyria_assets::resource_packs::ResourcePackSource::open(&base_path) {
        Ok(b) => b,
        Err(e) => {
            log::warn!("Unified resource pack reload failed opening base jar: {e}");
            return None;
        }
    };
    let mut overlays = Vec::with_capacity(pack_paths.len());
    for pack_path in pack_paths {
        match valkyria_assets::resource_packs::ResourcePackSource::open(pack_path) {
            Ok(source) => overlays.push(source),
            Err(e) => {
                log::warn!("Skipping unreadable resource pack {:?}: {e}", pack_path);
            }
        }
    }
    let stack = valkyria_assets::resource_packs::ResourcePackStack::with_overlays(base, overlays);
    let snapshot = match valkyria_assets::reload_snapshot::build_resource_reload_snapshot_from_stack(
        &stack,
        &base_path,
        assets_opt,
        active_lang,
        mipmap_levels,
    ) {
        Ok(s) => s,
        Err(e) => {
            log::warn!("Unified resource pack reload failed: {e}");
            return None;
        }
    };
    let mut baked_models = BakedBlockCache::new();
    let baked_count = baked_models.preload_common_from_stack(&stack);
    let colormaps = snapshot.biome_pixels().map(|(grass, foliage)| BiomeColormapBuffers {
        grass_rgba: grass.to_vec(),
        foliage_rgba: foliage.to_vec(),
    });
    let render_res = RenderResources::from_reload_snapshot(&snapshot, Some(baked_models));
    log::info!(
        "Hot-reloaded all 12 resource domains ({} active overlays): blocks {}x{} ({} tiles, mip {}), items {}x{} ({} tiles), {} block icons, {} flipbooks, {} baked JSON models",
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
        baked_count,
    );
    Some((snapshot, render_res, colormaps))
}

#[cfg(test)]
pub(crate) fn rebuild_atlases_from_resource_packs(
    pack_paths: &[std::path::PathBuf],
) -> Option<(BlockAtlas, BlockAtlas, Option<BiomeColormapBuffers>)> {
    let (snapshot, _, colormaps) = reload_resource_snapshot_from_packs(pack_paths, "en_US", 4)?;
    Some((
        (*snapshot.block_atlas).clone(),
        (*snapshot.item_atlas).clone(),
        colormaps,
    ))
}

pub(crate) fn load_vanilla_biome_colormaps() -> Option<BiomeColormapBuffers> {
    let mut archive = try_open_vanilla_archive()?;
    let grass = archive
        .load_rgba_texture("assets/minecraft/textures/colormap/grass.png")
        .ok()?;
    let foliage = archive
        .load_rgba_texture("assets/minecraft/textures/colormap/foliage.png")
        .ok()?;
    if grass.width == 256
        && grass.height == 256
        && grass.rgba.len() == 256 * 256 * 4
        && foliage.width == 256
        && foliage.height == 256
        && foliage.rgba.len() == 256 * 256 * 4
    {
        Some(BiomeColormapBuffers {
            grass_rgba: grass.rgba,
            foliage_rgba: foliage.rgba,
        })
    } else {
        None
    }
}

pub(crate) fn load_archive_or_fallback(
    archive: &mut Option<valkyria_assets::VanillaAssets>,
    path: &str,
) -> RgbaTexture {
    if let Some(assets) = archive.as_mut()
        && let Ok(tex) = assets.load_rgba_texture(path)
        && tex.width > 0
        && tex.height > 0
        && !tex.rgba.is_empty()
    {
        return tex;
    }
    valkyria_assets::vanilla_missing_texture()
}

/// Convert vanilla `vignette.png` (black center = 0 -> white edges = 255, opaque alpha = 255)
/// into a `[255, 255, 255, luminance]` alpha mask so `ui_pipeline` alpha blending renders BOTH
/// cave darkness (`[0, 0, 0, a]`) AND red world-border warning (`[1, 0, 0, warn]`) cleanly on
/// startup AND after resource-pack hot-reloads.
pub(crate) fn vignette_luminance_to_alpha(src: &RgbaTexture) -> RgbaTexture {
    let mut out = src.clone();
    for px in out.rgba.chunks_exact_mut(4) {
        let lum = ((px[0] as u16 + px[1] as u16 + px[2] as u16) / 3) as u8;
        px[0] = 255;
        px[1] = 255;
        px[2] = 255;
        px[3] = lum;
    }
    out
}

/// Resize (nearest-neighbor) or copy `src` into exact `(dst_w, dst_h)` RGBA8 dimensions so fixed-size
/// dynamic GPU slots (`filled_map_tex` 128×128, `dynamic_banner_tex` 64×64) can initialize directly
/// from real vanilla/resource-pack `map_background.png` (e.g. 140×140) and `banner_base.png`.
pub(crate) fn fit_rgba_to_size(src: &RgbaTexture, dst_w: u32, dst_h: u32) -> RgbaTexture {
    let expected_dst = (dst_w as usize) * (dst_h as usize) * 4;
    if src.width == dst_w && src.height == dst_h && src.rgba.len() == expected_dst {
        return src.clone();
    }
    if src.width == 0
        || src.height == 0
        || src.rgba.len() < (src.width as usize) * (src.height as usize) * 4
    {
        return valkyria_assets::vanilla_missing_texture();
    }
    let mut rgba = vec![0u8; expected_dst];
    for dy in 0..dst_h {
        let sy = ((dy as u64 * src.height as u64) / dst_h as u64).min(src.height as u64 - 1) as usize;
        for dx in 0..dst_w {
            let sx = ((dx as u64 * src.width as u64) / dst_w as u64).min(src.width as u64 - 1) as usize;
            let s_off = (sy * src.width as usize + sx) * 4;
            let d_off = (dy as usize * dst_w as usize + dx as usize) * 4;
            rgba[d_off..d_off + 4].copy_from_slice(&src.rgba[s_off..s_off + 4]);
        }
    }
    RgbaTexture {
        width: dst_w,
        height: dst_h,
        rgba,
    }
}

/// Prefer active pack textures, then try the archive and vanilla missing texture.
pub(crate) fn resolve_extra_entity_texture(
    kind: ExtraEntityTexture,
    resources: &RenderResources,
    archive: &mut Option<valkyria_assets::VanillaAssets>,
) -> RgbaTexture {
    if let Some(ref extra) = resources.extra_entity_assets {
        let from_bundle = match kind {
            ExtraEntityTexture::Paintings => Some(&extra.special_world.paintings),
            ExtraEntityTexture::ArmorLeather1 => Some(&extra.armor.leather_layer_1),
            ExtraEntityTexture::ArmorLeather2 => Some(&extra.armor.leather_layer_2),
            ExtraEntityTexture::ArmorLeather1Overlay => Some(&extra.armor.leather_layer_1_overlay),
            ExtraEntityTexture::ArmorLeather2Overlay => Some(&extra.armor.leather_layer_2_overlay),
            ExtraEntityTexture::ArmorChain1 => Some(&extra.armor.chainmail_layer_1),
            ExtraEntityTexture::ArmorChain2 => Some(&extra.armor.chainmail_layer_2),
            ExtraEntityTexture::ArmorIron1 => Some(&extra.armor.iron_layer_1),
            ExtraEntityTexture::ArmorIron2 => Some(&extra.armor.iron_layer_2),
            ExtraEntityTexture::ArmorDiamond1 => Some(&extra.armor.diamond_layer_1),
            ExtraEntityTexture::ArmorDiamond2 => Some(&extra.armor.diamond_layer_2),
            ExtraEntityTexture::ArmorGold1 => Some(&extra.armor.gold_layer_1),
            ExtraEntityTexture::ArmorGold2 => Some(&extra.armor.gold_layer_2),
            ExtraEntityTexture::EnchantingBook => Some(&extra.special_world.enchanting_table_book),
            ExtraEntityTexture::BeaconBeam => Some(&extra.special_world.beacon_beam),
            ExtraEntityTexture::ChestEnder => Some(&extra.special_world.chest_ender),
            ExtraEntityTexture::DoubleChest => Some(&extra.special_world.chest_normal_double),
            ExtraEntityTexture::TrappedChest => Some(&extra.special_world.chest_trapped),
            ExtraEntityTexture::TrappedDoubleChest => {
                Some(&extra.special_world.chest_trapped_double)
            }
            ExtraEntityTexture::MapBackground | ExtraEntityTexture::FilledMap => {
                Some(&extra.special_world.map_background)
            }
            ExtraEntityTexture::MapIcons => Some(&extra.special_world.map_icons),
            ExtraEntityTexture::DynamicBanner => Some(&extra.special_world.banner_base),
            ExtraEntityTexture::ArmorStand => extra.entity_variants.get("armorstand_wood"),
            ExtraEntityTexture::WitherSkeleton | ExtraEntityTexture::SkullWitherSkeleton => {
                extra.entity_variants.get("wither_skeleton")
            }
            ExtraEntityTexture::ZombieVillager => extra.entity_variants.get("zombie_villager"),
            ExtraEntityTexture::PigSaddle => extra.entity_variants.get("pig_saddle"),
            ExtraEntityTexture::SpiderEyes => extra.entity_variants.get("spider_eyes"),
            ExtraEntityTexture::EndermanEyes => extra.entity_variants.get("enderman_eyes"),
            ExtraEntityTexture::EnderDragonEyes => extra.entity_variants.get("dragon_eyes"),
            ExtraEntityTexture::WitherArmor => extra.entity_variants.get("wither_armor"),
            ExtraEntityTexture::WitherInvulnerable => {
                extra.entity_variants.get("wither_invulnerable")
            }
            ExtraEntityTexture::LeadKnot => extra.entity_variants.get("lead_knot"),
            ExtraEntityTexture::Alex => extra.entity_variants.get("alex"),
            ExtraEntityTexture::EndPortal => extra.entity_variants.get("end_portal"),
            ExtraEntityTexture::EndCrystal => extra.entity_variants.get("endercrystal"),
            ExtraEntityTexture::ExperienceOrb => extra.entity_variants.get("experience_orb"),
            ExtraEntityTexture::VillagerFarmer => extra.entity_variants.get("villager_farmer"),
            ExtraEntityTexture::VillagerLibrarian => {
                extra.entity_variants.get("villager_librarian")
            }
            ExtraEntityTexture::VillagerPriest => extra.entity_variants.get("villager_priest"),
            ExtraEntityTexture::VillagerSmith => extra.entity_variants.get("villager_smith"),
            ExtraEntityTexture::VillagerButcher => extra.entity_variants.get("villager_butcher"),
            ExtraEntityTexture::CatBlack => extra.entity_variants.get("cat_black"),
            ExtraEntityTexture::CatRed => extra.entity_variants.get("cat_red"),
            ExtraEntityTexture::CatSiamese => extra.entity_variants.get("cat_siamese"),
            ExtraEntityTexture::RabbitWhite => extra.entity_variants.get("rabbit_white"),
            ExtraEntityTexture::RabbitBlack => extra.entity_variants.get("rabbit_black"),
            ExtraEntityTexture::RabbitGold => extra.entity_variants.get("rabbit_gold"),
            ExtraEntityTexture::RabbitSalt => extra.entity_variants.get("rabbit_salt"),
            ExtraEntityTexture::RabbitWhiteSplotched => {
                extra.entity_variants.get("rabbit_white_splotched")
            }
            ExtraEntityTexture::RabbitToast => extra.entity_variants.get("rabbit_toast"),
            ExtraEntityTexture::RabbitCaerbannog => extra.entity_variants.get("rabbit_caerbannog"),
            ExtraEntityTexture::WolfTame => extra.entity_variants.get("wolf_tame"),
            ExtraEntityTexture::WolfAngry => extra.entity_variants.get("wolf_angry"),
            ExtraEntityTexture::GhastShooting => extra.entity_variants.get("ghast_shooting"),
            ExtraEntityTexture::GuardianElder => extra.entity_variants.get("guardian_elder"),
            ExtraEntityTexture::GuardianBeam => extra.entity_variants.get("guardian_beam"),
            ExtraEntityTexture::EndercrystalBeam => extra.entity_variants.get("endercrystal_beam"),
            ExtraEntityTexture::DragonExploding => extra.entity_variants.get("dragon_exploding"),
            ExtraEntityTexture::HorseWhite => extra.entity_variants.get("horse_white"),
            ExtraEntityTexture::HorseCreamy => extra.entity_variants.get("horse_creamy"),
            ExtraEntityTexture::HorseChestnut => extra.entity_variants.get("horse_chestnut"),
            ExtraEntityTexture::HorseBlack => extra.entity_variants.get("horse_black"),
            ExtraEntityTexture::HorseGray => extra.entity_variants.get("horse_gray"),
            ExtraEntityTexture::HorseDarkBrown => extra.entity_variants.get("horse_darkbrown"),
            ExtraEntityTexture::HorseDonkey => extra.entity_variants.get("donkey"),
            ExtraEntityTexture::HorseMule => extra.entity_variants.get("mule"),
            ExtraEntityTexture::HorseZombie => extra.entity_variants.get("horse_zombie"),
            ExtraEntityTexture::HorseSkeleton => extra.entity_variants.get("horse_skeleton"),
            ExtraEntityTexture::HorseMarkingsWhite => {
                extra.entity_variants.get("horse_markings_white")
            }
            ExtraEntityTexture::HorseMarkingsWhitefield => {
                extra.entity_variants.get("horse_markings_whitefield")
            }
            ExtraEntityTexture::HorseMarkingsWhitedots => {
                extra.entity_variants.get("horse_markings_whitedots")
            }
            ExtraEntityTexture::HorseMarkingsBlackdots => {
                extra.entity_variants.get("horse_markings_blackdots")
            }
            ExtraEntityTexture::HorseArmorIron => extra.entity_variants.get("horse_armor_iron"),
            ExtraEntityTexture::HorseArmorGold => extra.entity_variants.get("horse_armor_gold"),
            ExtraEntityTexture::HorseArmorDiamond => {
                extra.entity_variants.get("horse_armor_diamond")
            }
            ExtraEntityTexture::ChestChristmas => extra.entity_variants.get("chest_christmas"),
            ExtraEntityTexture::ChestChristmasDouble => {
                extra.entity_variants.get("chest_christmas_double")
            }
            _ => None,
        };
        if let Some(tex) = from_bundle {
            return tex.clone();
        }
    }

    if let Some(ref mv) = resources.mob_variants {
        let from_variants = match kind {
            ExtraEntityTexture::SheepFur => Some(&mv.sheep_fur),
            ExtraEntityTexture::CreeperArmor => Some(&mv.creeper_armor),
            ExtraEntityTexture::WolfCollar => Some(&mv.wolf_collar),
            ExtraEntityTexture::PigZombie => Some(&mv.zombie_pigman),
            ExtraEntityTexture::CaveSpider => Some(&mv.cave_spider),
            ExtraEntityTexture::Mooshroom => Some(&mv.mooshroom),
            ExtraEntityTexture::MagmaCube => Some(&mv.magma_cube),
            ExtraEntityTexture::Endermite => Some(&mv.endermite),
            _ => None,
        };
        if let Some(tex) = from_variants {
            return tex.clone();
        }
    }

    if kind == ExtraEntityTexture::EndPortalSky
        && let Some(ref env) = resources.environment_textures
    {
        return env.end_sky.clone();
    }

    use ExtraEntityTexture::*;
    match kind {
        CustomPlayerSkin => return resolve_custom_skin_init(&resources.gui_textures.skin_steve),
        CustomCape => return transparent_cape_64x32(),
        BlockAtlas | ItemAtlas => return valkyria_assets::vanilla_missing_texture(),
        SkullSkeleton => return resolve_mob_skin_texture(MobTextureKey::Skeleton, resources, archive),
        SkullZombie => return resolve_mob_skin_texture(MobTextureKey::Zombie, resources, archive),
        SkullPlayer => return resolve_mob_skin_texture(MobTextureKey::Steve, resources, archive),
        SkullCreeper => return resolve_mob_skin_texture(MobTextureKey::Creeper, resources, archive),
        ChestNormal => return resolve_mob_skin_texture(MobTextureKey::ChestNormal, resources, archive),
        Tnt => {
            if let Some(tile) = extract_block_atlas_tile_rgba(&resources.block_atlas, "tnt_side") {
                return tile;
            }
        }
        Arrow | HorseBrown => {
            if let Some(mobs) = &resources.extended_mobs {
                return if kind == Arrow { mobs.arrow.clone() } else { mobs.horse.clone() };
            }
        }
        Particles => {
            if let Some(sheet) = resources.particles_texture.as_deref()
                .or_else(|| resources.environment_textures.as_ref().map(|e| &e.particles))
            {
                return sheet.clone();
            }
        }
        _ => {}
    }
    load_archive_or_fallback(archive, kind.vanilla_asset_path())
}

pub(crate) fn resolve_mob_skin_texture(
    key: MobTextureKey,
    resources: &RenderResources,
    archive: &mut Option<valkyria_assets::VanillaAssets>,
) -> RgbaTexture {
    let name = mob_texture_key_name(key);
    if let Some(tex) = resources
        .mob_textures
        .get(name)
        .or_else(|| resources.extended_mobs.as_ref().and_then(|ext| ext.get(name)))
    {
        return tex.clone();
    }
    if key == MobTextureKey::Steve {
        return resources.gui_textures.skin_steve.clone();
    }
    let archive_path = valkyria_assets::VANILLA_MOB_SKIN_PATHS
        .iter()
        .chain(valkyria_assets::extra_textures::EXTENDED_MOB_SKIN_PATHS.iter())
        .find_map(|&(k, p)| (k == name).then_some(p));
    archive_path.map_or_else(valkyria_assets::vanilla_missing_texture, |path| {
        load_archive_or_fallback(archive, path)
    })
}

/// Load vanilla 1.8.9 Cyrillic bitmap font sheet (`assets/minecraft/textures/font/unicode_page_04.png`)
/// via `valkyria_assets::extra_textures::UnicodeFontAssets`, falling back gracefully if absent.
pub(crate) fn resolve_unicode_page_04_texture(
    archive: &mut Option<valkyria_assets::VanillaAssets>,
) -> RgbaTexture {
    if let Some(assets) = archive.as_mut() {
        return valkyria_assets::extra_textures::UnicodeFontAssets::load(assets).unicode_page_04;
    }
    valkyria_assets::vanilla_missing_texture()
}

pub(crate) fn fallback_gui_textures() -> VanillaGuiTextures {
    let missing = valkyria_assets::vanilla_missing_texture();
    VanillaGuiTextures {
        font_ascii: missing.clone(),
        gui_widgets: missing.clone(),
        gui_icons: missing.clone(),
        skin_steve: missing,
    }
}

pub(crate) fn fallback_render_resources(
    block_atlas: BlockAtlas,
    gui_textures: VanillaGuiTextures,
) -> RenderResources {
    let mut skins = HashMap::new();
    skins.insert("steve".to_owned(), gui_textures.skin_steve.clone());
    let missing = valkyria_assets::vanilla_missing_texture();
    let item_atlas = BlockAtlas {
        rules: Default::default(),
        width: missing.width,
        height: missing.height,
        tile_size: missing.width,
        grid_cols: 1,
        rgba: missing.rgba.clone(),
        tiles: HashMap::new(),
    };
    RenderResources {
        block_atlas: block_atlas.into(),
        item_atlas: item_atlas.into(),
        block_icon_atlas: None,
        gui_textures: gui_textures.into(),
        mob_textures: VanillaMobTextures { skins }.into(),
        extended_mobs: None,
        screen_textures: VanillaScreenTextures {
            inventory: missing.clone(),
            generic_54: missing.clone(),
            crafting_table: missing.clone(),
            furnace: missing.clone(),
            options_background: missing.clone(),
            title_minecraft: missing.clone(),
            creative_items: missing.clone(),
            creative_search: missing.clone(),
            creative_tabs: missing.clone(),
            creative_inventory: missing.clone(),
            anvil: missing.clone(),
            enchanting_table: missing.clone(),
            brewing_stand: missing.clone(),
            dispenser: missing.clone(),
            hopper: missing,
        }.into(),
        baked_models: None,
        particles_texture: None,
        environment_textures: None,
        extra_entity_assets: None,
        misc_hud_textures: None,
        mob_variants: None,
        unicode_font: None,
        biome_colormaps: None,
        glint_mcmeta: None,
        block_effective_mipmaps: 4,
        text_colors: [None; 34],
        ascii_char_widths: None,
    }
}

mod signs;
pub(crate) use signs::upload_sign_sheet;
