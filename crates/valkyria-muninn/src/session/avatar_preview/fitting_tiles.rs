//! Static item artwork for the title fitting room. The player is rendered by the scene.
use super::{Upload, wardrobe};
use glam::{Vec2, Vec3, vec3};
use valkyria_ui::overlay_ui::wardrobe::{FITTING_ATLAS, FITTING_TILE as SIDE, FittingTiles, Item};
use std::cell::Cell;

const STRIDE: usize = SIDE * 3;
const PRINT_WIDTH: usize = SIDE * 5 / 8;

pub(super) fn build(items: FittingTiles) -> Upload {
    let mut atlas = vec![0; STRIDE * STRIDE * 4];
    let mut pixels = Vec::new();
    let mut depth = Vec::new();
    for (i, item) in items.into_iter().enumerate() {
        let Some(item) = item else { continue };
        let start = ((i / 3) * SIDE * STRIDE + (i % 3) * SIDE) * 4;
        if let Some(index) = item.cape() {
            print(index, &mut atlas[start..], STRIDE, PRINT_WIDTH, SIDE);
        } else {
            model::<SIDE>(item, &mut pixels, &mut depth);
            for (y, row) in pixels.chunks_exact(SIDE * 4).enumerate() {
                let dst = start + y * STRIDE * 4;
                atlas[dst..dst + row.len()].copy_from_slice(row);
            }
        }
    }
    (FITTING_ATLAS, STRIDE as u32, STRIDE as u32, atlas)
}

// The regular Mods view shares one atlas with the live portrait. Its square
// thumbnails are displayed at the print aspect ratio by the UI.
pub(super) fn catalog() -> Vec<u8> {
    use valkyria_ui::overlay_ui::wardrobe::{ATLAS_HEIGHT, GEAR, ITEMS, LOCAL_CAPES, bundled};
    let mut atlas = vec![0; (ATLAS_HEIGHT - STRIDE) * STRIDE * 4];
    let mut pixels = vec![0; 96 * 96 * 4];
    let mut depth = Vec::new();
    for item in ITEMS.into_iter().chain(GEAR).chain(LOCAL_CAPES).chain(bundled()) {
        if item.retired()
            || item
                .local_index()
                .is_some_and(|i| !crate::local_capes::available(i))
        {
            continue;
        }
        let idx = item.tile();
        let start = (idx / 16 * 48 * STRIDE + idx % 16 * 48) * 4;
        if let Some(index) = item.cape() {
            print(index, &mut pixels, 96, 96, 96);
        } else {
            model::<96>(item, &mut pixels, &mut depth);
        }
        resolve(&pixels, &mut atlas[start..]);
    }
    atlas
}

// A separable triangle filter preserves fine details such as wire wings
// and glasses at 48 px. Accumulate in premultiplied color, then return
// straight RGBA so the UI can composite the edges over either theme.
fn resolve(source: &[u8], dest: &mut [u8]) {
    const TAPS: [(isize, u32); 4] = [(-1, 1), (0, 3), (1, 3), (2, 1)];
    for y in 0..48 {
        for x in 0..48 {
            let mut rgb = [0u32; 3];
            let mut coverage = 0;
            for (dy, wy) in TAPS {
                let sy = (y as isize * 2 + dy).clamp(0, 95) as usize;
                for (dx, wx) in TAPS {
                    let sx = (x as isize * 2 + dx).clamp(0, 95) as usize;
                    let j = (sy * 96 + sx) * 4;
                    let weight = wy * wx * source[j + 3] as u32;
                    coverage += weight;
                    for k in 0..3 {
                        rgb[k] += source[j + k] as u32 * weight;
                    }
                }
            }
            if coverage == 0 {
                continue;
            }
            let at = (y * STRIDE + x) * 4;
            for k in 0..3 {
                dest[at + k] = ((rgb[k] + coverage / 2) / coverage) as u8;
            }
            dest[at + 3] = ((coverage + 32) / 64) as u8;
        }
    }
}

fn print(index: usize, atlas: &mut [u8], stride: usize, w: usize, h: usize) {
    let rgba = wardrobe::artwork(index, 0.);
    let width = match rgba.len() {
        2560 => 20,
        3072 => 24,
        163840 => 160,
        _ => return,
    };
    let height = rgba.len() / (width * 4);
    for y in 0..h {
        let row = y * stride * 4;
        let dst = &mut atlas[row..row + w * 4];
        let src = &rgba[((2 * y + 1) * height / (2 * h)) * width * 4..];
        if width == w {
            dst.copy_from_slice(&src[..w * 4]);
        } else {
            for (x, pixel) in dst.chunks_exact_mut(4).enumerate() {
                let j = ((2 * x + 1) * width / (2 * w)) * 4;
                pixel.copy_from_slice(&src[j..j + 4]);
            }
        }
    }
}

// Measure the projected mesh before rasterizing it, including wing tips and headwear.
fn model<const SIDE: usize>(item: Item, pixels: &mut Vec<u8>, depth: &mut Vec<f32>) {
    let mut outfit = [None; 3];
    outfit[item.slot()] = Some(item);
    let yaw: f32 = match item {
        Item::PearlBow | Item::Ribbon | Item::NoirBow => 154.,
        _ if item.slot() == 0 => 174.,
        _ if item.slot() == 1 => 154.,
        _ => -23.,
    };
    let (sy, cy) = yaw.to_radians().sin_cos();
    let (sp, cp) = if item.slot() == 2 { 0.29f32 } else { 0.14f32 }.sin_cos();
    let rotate = |[x, y, z]: [f32; 3]| {
        let d = z * cy - x * sy;
        vec3(x * cy + z * sy, d * sp - y * cp, d * cp + y * sp)
    };
    let bounds = Cell::new((Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)));
    wardrobe::equipped::<1>(
        outfit,
        [0.; 2],
        0.,
        0,
        0.,
        |p| {
            let xy = rotate(p).truncate();
            let (lo, hi) = bounds.get();
            bounds.set((lo.min(xy), hi.max(xy)));
            Vec3::ZERO
        },
        &mut [0; 4],
        &mut [f32::NEG_INFINITY],
    );
    let (lo, hi) = bounds.get();
    let scale = (SIDE as f32 - 6.) / (hi - lo).max_element().max(0.001);
    let center = (lo + hi) * 0.5;
    pixels.resize(SIDE * SIDE * 4, 0);
    pixels.fill(0);
    depth.resize(SIDE * SIDE, f32::NEG_INFINITY);
    depth.fill(f32::NEG_INFINITY);
    wardrobe::equipped::<SIDE>(
        outfit,
        [0.; 2],
        0.,
        0,
        0.,
        |p| {
            let v = rotate(p);
            ((v.truncate() - center) * scale + Vec2::splat(SIDE as f32 * 0.5)).extend(v.z)
        },
        pixels,
        depth,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use valkyria_ui::overlay_ui::wardrobe::{GEAR, ITEMS, bundled};

    #[test]
    fn fitting_tiles_render_every_active_piece_inside_its_cell() {
        let items: Vec<_> = ITEMS
            .into_iter()
            .chain(GEAR)
            .chain(bundled())
            .filter(|item| !item.retired())
            .collect();
        for page in items.chunks(9) {
            let (_, _, _, pixels) = build(std::array::from_fn(|i| page.get(i).copied()));
            for (i, item) in page.iter().enumerate() {
                let start = (i / 3 * SIDE * STRIDE + i % 3 * SIDE) * 4;
                let visible = (0..SIDE)
                    .map(|y| {
                        let row = start + y * STRIDE * 4;
                        pixels[row..row + SIDE * 4]
                            .chunks_exact(4)
                            .filter(|p| p[3] != 0)
                            .count()
                    })
                    .sum::<usize>();
                assert!(visible > 200, "{item:?} has {visible} visible pixels");
            }
        }
    }
}
