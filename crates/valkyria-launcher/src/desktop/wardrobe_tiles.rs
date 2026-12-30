//! Launcher-size wardrobe previews. Keep the small in-game atlas independent.
use super::*;
use std::cell::Cell;
use std::collections::BTreeMap;

const SIDE: usize = 512;

#[derive(Default)]
pub(super) struct Tiles {
    cache: BTreeMap<usize, (TextureHandle, u64)>,
    frame: u64,
    pixels: Vec<u8>,
    depth: Vec<f32>,
}

fn cape_image(index: usize) -> (ColorImage, TextureOptions) {
    let pixels = models::artwork(index, 0.);
    let (size, options) = match pixels.len() {
        2560 => ([20, 32], TextureOptions::NEAREST),
        3072 => ([24, 32], TextureOptions::NEAREST),
        _ => ([160, 256], TextureOptions::LINEAR),
    };
    (ColorImage::from_rgba_unmultiplied(size, &pixels), options)
}

impl Tiles {
    pub(super) fn begin(&mut self) {
        // Retain one extra frame so a row can cross a viewport edge in either direction.
        let frame = self.frame;
        self.cache
            .retain(|_, (_, seen)| frame.saturating_sub(*seen) <= 1);
        self.frame += 1;
    }

    fn model_image(&mut self, item: Item) -> ColorImage {
        let mut outfit = [None; 3];
        outfit[item.slot()] = Some(item);
        let back = item.slot() != 2 || matches!(item, PearlBow | Ribbon | NoirBow);
        let yaw: f32 = if item.slot() == 0 {
            174.
        } else if back {
            154.
        } else {
            -23.
        };
        let (sy, cy) = yaw.to_radians().sin_cos();
        let (sp, cp) = if item.slot() == 2 { 0.29f32 } else { 0.14f32 }.sin_cos();
        let rotate = |[x, y, z]: [f32; 3]| {
            let d = z * cy - x * sy;
            vec3(x * cy + z * sy, d * sp - y * cp, d * cp + y * sp)
        };

        // Measure the exact projected vertices, including ornaments and inlays.
        // Collapse triangles in this pass so the rasterizer skips pixel work.
        let bounds = Cell::new(Rect::NOTHING);
        let measure = |point| {
            let v = rotate(point);
            let mut r = bounds.get();
            r.extend_with(pos2(v.x, v.y));
            bounds.set(r);
            Vec3::ZERO
        };
        models::equipped::<1>(
            outfit,
            [0.; 2],
            0.,
            0,
            0.,
            measure,
            &mut [0; 4],
            &mut [f32::NEG_INFINITY],
        );
        let r = bounds.get();
        let scale = (SIDE as f32 - 8.) / r.width().max(r.height()).max(0.001);
        let mid = r.center();
        let project = |point| {
            let v = rotate(point);
            vec3(
                (v.x - mid.x) * scale + SIDE as f32 * 0.5,
                (v.y - mid.y) * scale + SIDE as f32 * 0.5,
                v.z,
            )
        };
        self.pixels.resize(4 * SIDE * SIDE, 0);
        self.pixels.fill(0);
        self.depth.resize(SIDE * SIDE, f32::NEG_INFINITY);
        self.depth.fill(f32::NEG_INFINITY);
        models::equipped::<SIDE>(
            outfit,
            [0.; 2],
            0.,
            0,
            0.,
            project,
            &mut self.pixels,
            &mut self.depth,
        );

        // A 2x resolve in premultiplied alpha keeps edges crisp on dark and light glass.
        let width = ((r.width() * scale).ceil() as usize + 8)
            .min(SIDE)
            .div_ceil(2);
        let height = ((r.height() * scale).ceil() as usize + 8)
            .min(SIDE)
            .div_ceil(2);
        let mut image = ColorImage::new([width, height], Color32::TRANSPARENT);
        for y in 0..height {
            let row = (SIDE / 2 - height + y * 2) * SIDE + SIDE / 2 - width;
            for x in 0..width {
                let at = (row + x * 2) * 4;
                let b = at + 4 * SIDE;
                let avg = |i: usize| {
                    let p = &self.pixels;
                    ((p[at + i] as u16
                        + p[at + i + 4] as u16
                        + p[b + i] as u16
                        + p[b + i + 4] as u16
                        + 2)
                        / 4) as u8
                };
                image.pixels[y * width + x] =
                    Color32::from_rgba_premultiplied(avg(0), avg(1), avg(2), avg(3));
            }
        }
        image
    }

    pub(super) fn draw(&mut self, p: &Painter, item: Item, area: Rect) {
        let key = item as usize;
        if !self.cache.contains_key(&key) {
            let (image, options) = if let Some(index) = item.cape() {
                cape_image(index)
            } else {
                (self.model_image(item), TextureOptions::LINEAR)
            };
            let texture = p
                .ctx()
                .load_texture(format!("wardrobe-{key}"), image, options);
            self.cache.insert(key, (texture, self.frame));
        }
        let (texture, seen) = self.cache.get_mut(&key).unwrap();
        *seen = self.frame;
        let size = texture.size_vec2();
        let fit = (area.width() / size.x).min(area.height() / size.y);
        let target = Rect::from_center_size(area.center(), size * fit);
        p.image(texture.id(), target, box_at(0., 0., 1., 1.), Color32::WHITE);
    }
}

#[test]
fn wardrobe_tiles_contain_visible_art() {
    let mut tiles = Tiles::default();
    for item in catalog_items() {
        let img = if let Some(k) = item.cape() {
            cape_image(k).0
        } else {
            tiles.model_image(item)
        };
        assert!(img.pixels.iter().any(|c| c.a() > 0), "{item:?}");
        if item.cape().is_none() {
            assert_eq!(img.width().max(img.height()), SIDE / 2, "{item:?}");
        }
    }
}
