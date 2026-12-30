//! The sign shader and its 16×16 grid of Unicode pages use the same UVs
//! regardless of the backing texture. In BC2 every 4×4 block stores sixteen
//! explicit alpha nibbles, two RGB565 endpoints and sixteen color selectors.
//! Use only black and white endpoints, preserving the RGB data under
//! zero alpha. Arbitrary resource packs retain the ordinary RGBA8 route.

use super::{RenderResources, RgbaTexture, upload_rgba_texture};
use valkyria_models::wave5_layers::{SIGN_ASCII_TILE, set_sign_pages};

const PAGE: usize = 256;
const SIDE: usize = PAGE * 16;
const ROW: usize = SIDE * 4; // RGBA pixels or BC2 blocks of four pixels each.

fn write_bc2_page(page: &[u8], dst: &mut [u8]) -> bool {
    debug_assert_eq!(page.len(), PAGE * PAGE * 4);
    let mut invalid = 0u32;
    for (y, rows) in page.as_chunks::<{ 4 * PAGE * 4 }>().0.iter().enumerate() {
        let line = &mut dst[y * ROW..][..PAGE * 4];
        for (x, block) in line.as_chunks_mut::<16>().0.iter_mut().enumerate() {
            let mut color = 0u32;
            let mut alpha = 0u64;
            for dy in 0..4 {
                let row = &rows[dy * PAGE * 4 + x * 16..][..16];
                for (dx, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
                    let p = u32::from_le_bytes(*pixel);
                    // Equal adjacent bits throughout the 24 RGB bits means
                    // exactly 000000 or ffffff. BC2 repeats each alpha nibble.
                    invalid |= (p ^ (p >> 1)) & 0x007f_ffff;
                    invalid |= (p ^ (p >> 4)) & 0x0f00_0000;
                    let i = dy * 4 + dx;
                    color |= (p & 1) << (i * 2);
                    alpha |= u64::from(p >> 28) << (i * 4);
                }
            }
            block[..8].copy_from_slice(&alpha.to_le_bytes());
            block[8..12].copy_from_slice(&[0, 0, 255, 255]); // 0 = black, 1 = white
            block[12..].copy_from_slice(&color.to_le_bytes());
        }
    }
    invalid == 0
}

fn build(resources: &RenderResources, bc2: bool) -> Option<(Vec<u8>, Vec<u8>)> {
    let font = resources.unicode_font.as_ref()?;
    let mut metrics = vec![0; 65536];
    let mut pixels = vec![0; if bc2 { SIDE * SIDE } else { SIDE * SIDE * 4 }];
    let mut scaled = Vec::new();
    let mut insert = |page: u8, src: &RgbaTexture| -> Option<()> {
        let (w, h) = (src.width as usize, src.height as usize);
        if w == 0 || h == 0 || src.rgba.len() < w.saturating_mul(h).saturating_mul(4) {
            return Some(());
        }
        let texels = if w == PAGE && h == PAGE {
            &src.rgba[..PAGE * PAGE * 4]
        } else {
            // The ASCII page normally starts at 128×128. Keep the original
            // nearest-neighbor rule for every page, including custom sizes.
            scaled.resize(PAGE * PAGE * 4, 0);
            for (y, dst) in scaled.as_chunks_mut::<{ PAGE * 4 }>().0.iter_mut().enumerate() {
                let row = &src.rgba[y * h / PAGE * w * 4..][..w * 4];
                for (x, px) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let i = x * w / PAGE * 4;
                    px.copy_from_slice(&row[i..i + 4]);
                }
            }
            scaled.as_slice()
        };

        let x = page as usize % 16 * PAGE * 4;
        let y = page as usize / 16 * PAGE;
        if bc2 {
            if !write_bc2_page(texels, &mut pixels[y / 4 * ROW + x..]) {
                return None;
            }
        } else {
            for (dy, row) in texels.as_chunks::<{ PAGE * 4 }>().0.iter().enumerate() {
                pixels[(y + dy) * ROW + x..][..PAGE * 4].copy_from_slice(row);
            }
        }
        let start = page as usize * 256;
        if let Some(widths) = font.glyph_sizes.get(start..start + 256) {
            metrics[start..start + 256].copy_from_slice(widths);
        }
        Some(())
    };

    // Packs often override these two pages. Test them before decoding the rest.
    insert(SIGN_ASCII_TILE, &resources.gui_textures.font_ascii)?;
    insert(4, &font.unicode_page_04)?;
    for (&page, png) in &font.unicode_page_pngs {
        if page != SIGN_ASCII_TILE
            && page != 4
            && let Some(src) = valkyria_assets::reload_snapshot::decode_png_rgba(png)
        {
            insert(page, &src)?;
        }
    }
    Some((pixels, metrics))
}

pub(crate) fn upload_sign_sheet(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    resources: &RenderResources,
) -> wgpu::TextureView {
    let allow_bc = device
        .features()
        .contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
    upload(device, queue, resources, allow_bc)
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    resources: &RenderResources,
    allow_bc: bool,
) -> wgpu::TextureView {
    if resources.unicode_font.is_none() {
        set_sign_pages(None);
        return upload_rgba_texture(
            device,
            queue,
            &resources.gui_textures.font_ascii,
            "world-signs",
        );
    }
    let (format, pixels, metrics) = if allow_bc && let Some((bc, widths)) = build(resources, true) {
        (wgpu::TextureFormat::Bc2RgbaUnorm, bc, widths)
    } else {
        let (rgba, widths) = build(resources, false).expect("Unicode font was checked above");
        (wgpu::TextureFormat::Rgba8Unorm, rgba, widths)
    };
    set_sign_pages(Some(metrics));
    let size = wgpu::Extent3d {
        width: SIDE as u32,
        height: SIDE as u32,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("world-signs"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        &pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(ROW as u32),
            rows_per_image: None,
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_endpoints_and_alpha_for_every_nibble() {
        let mut page = vec![0; PAGE * PAGE * 4];
        for (i, pixel) in page.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let rgb = if (i / PAGE + i % PAGE) % 3 == 0 {
                0
            } else {
                255
            };
            let alpha = ((i + i / PAGE) % 16) as u8 * 17;
            *pixel = [rgb, rgb, rgb, alpha];
        }
        let mut compressed = vec![0; ROW * PAGE / 4];
        assert!(write_bc2_page(&page, &mut compressed));
        for (i, pixel) in page.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (i % PAGE, i / PAGE);
            let block = &compressed[y / 4 * ROW + x / 4 * 16..][..16];
            let j = y % 4 * 4 + x % 4;
            let alpha = ((block[j / 2] >> ((j % 2) * 4)) & 15) * 17;
            let color = (block[12 + j / 4] >> ((j % 4) * 2)) & 3;
            assert!(color < 2);
            let rgb = block[8 + color as usize * 2];
            assert_eq!(rgb, block[9 + color as usize * 2]);
            assert_eq!(*pixel, [rgb, rgb, rgb, alpha]);
        }
        // Reject differences even in the RGB of a fully transparent pixel.
        for value in [
            [0, 0, 1, 0],
            [1, 1, 1, 0],
            [255, 0, 255, 255],
            [255, 255, 255, 254],
        ] {
            let end = page.len();
            page[end - 4..].copy_from_slice(&value);
            assert!(!write_bc2_page(&page, &mut compressed));
        }
    }

    /// Ask the actual GPU decoder to return every channel of every texel.
    /// This also tests transparent colors and all unused zero-filled pages.
    #[test]
    #[ignore = "requires VALK_BENCH_ASSETS and a BC-capable adapter"]
    fn sign_sheet_gpu_exact_pixels_and_upload_cost() {
        use std::{path::PathBuf, time::Instant};
        let path = std::env::var_os("VALK_BENCH_ASSETS")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../client.zip"));
        let snap = valkyria_assets::reload_snapshot::build_resource_reload_snapshot(
            &path,
            &[],
            None,
            "en_US",
            0,
        )
        .expect("load font");
        let mut res = RenderResources::from_reload_snapshot(&snap, None);
        let gpu = crate::GpuState::new_offscreen(64, 64, &res);
        let device = &gpu.device;
        let queue = &gpu.queue;
        assert!(
            device
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        );
        queue.submit([]);
        let _ = device.poll(wgpu::Maintain::Wait);
        let mut times = [Vec::new(), Vec::new()];
        for i in 0..9 {
            for compressed in if i % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            } {
                let t = Instant::now();
                let view = upload(device, queue, &res, compressed);
                queue.submit([]);
                let _ = device.poll(wgpu::Maintain::Wait);
                if i > 0 {
                    times[compressed as usize].push(t.elapsed().as_micros());
                }
                drop(view);
            }
        }
        eprintln!(
            "SIGN_ATLAS backend={} adapter={} samples_us rgba={:?} compact={:?}",
            gpu.backend_name, gpu.adapter_name, times[0], times[1]
        );
        let (expected, metrics) = build(&res, false).unwrap();
        let (bc, compact_metrics) = build(&res, true).expect("exact font packing");
        assert_eq!(bc.len() * 4, expected.len());
        assert_eq!(metrics, compact_metrics);
        drop(bc);
        let view = upload_sign_sheet(device, queue, &res);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("verify-signs"),
            source: wgpu::ShaderSource::Wgsl(
                r#"
                @group(0) @binding(0) var image: texture_2d<f32>;
                @group(0) @binding(1) var<storage,read_write> decoded: array<u32>;
                @compute @workgroup_size(16,16)
                fn main(@builtin(global_invocation_id) id: vec3<u32>){
                    let rgba=textureLoad(image,vec2<i32>(id.xy),0);
                    decoded[id.y*4096u+id.x]=pack4x8unorm(rgba);
                }
            "#
                .into(),
            ),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let len = expected.len() as u64;
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: len,
                usage,
                mapped_at_creation: false,
            })
        };
        let decoded = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let host = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: decoded.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(256, 256, 1);
        }
        encoder.copy_buffer_to_buffer(&decoded, 0, &host, 0, len);
        queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        host.slice(..)
            .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
        let _ = device.poll(wgpu::Maintain::Wait);
        rx.recv().unwrap().unwrap();
        let data = host.slice(..).get_mapped_range();
        if let Some(i) = expected.iter().zip(data.iter()).position(|(a, b)| a != b) {
            panic!(
                "GPU sign channel at byte {i}, expected {}, found {}",
                expected[i], data[i]
            );
        }
        assert_eq!(expected.len(), data.len());
        drop(data);
        host.unmap();
        std::sync::Arc::make_mut(&mut res.gui_textures).font_ascii.rgba[..4].copy_from_slice(&[234, 20, 20, 255]);
        assert!(build(&res, true).is_none());
        let (custom, _) = build(&res, false).unwrap();
        let p = SIGN_ASCII_TILE as usize;
        let offset = (p / 16 * ROW + p % 16 * 4) * PAGE;
        assert_eq!(&custom[offset..offset + 4], &[234, 20, 20, 255]);
    }
}
