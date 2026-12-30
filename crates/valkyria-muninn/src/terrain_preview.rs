//! Pack-aware backgrounds for local mod previews.
use valkyria_assets::BlockAtlas;

// Render a small room once per pack. In wall coordinates the camera looks
// straight at a sign at (0, 0), with five quartz blocks across the back.
// Floor, ceiling and side walls are perspective projections onto that plane.
pub(crate) fn zoom_room(atlas: &BlockAtlas) -> (u64, u32, u32, Vec<u8>) {
    use valkyria_ui::overlay_ui::{ROOM_KEY, ROOM_WIDTH};
    const WIDTH: usize = 768;
    const HEIGHT: usize = WIDTH * 9 / 16;
    let [wall, floor, ceiling, beam, lamp] = [
        "quartz_block_side",
        "planks_oak",
        "planks_spruce",
        "log_spruce",
        "glowstone",
    ]
    .map(|name| atlas.tile_rect_px(name));
    let mut image = Vec::with_capacity(WIDTH * HEIGHT * 4);
    let scale = ROOM_WIDTH / WIDTH as f32;
    for row in 0..HEIGHT {
        let y = (row as f32 + 0.5 - HEIGHT as f32 / 2.) * scale;
        for col in 0..WIDTH {
            let x = (col as f32 + 0.5 - WIDTH as f32 / 2.) * scale;
            // Each ray hits the nearest of the three pairs of planes.
            let side = x.abs() / 2.5;
            let horizontal = y.abs() / 1.5;
            let t = 1. / side.max(horizontal).max(1.);
            let depth = 4. * (1. - t);
            let u = x * t + 2.5;
            let v = y * t + 1.5;
            let (tile, a, b, mut light) = if t == 1. {
                (wall, u, v, 1.)
            } else if horizontal > side {
                if y > 0. {
                    (floor, u, depth, 1.03)
                } else {
                    (ceiling, u, depth, 0.78)
                }
            } else if depth < 1. {
                (beam, depth, v, 0.85)
            } else if (1. ..2.).contains(&v) && depth < 2. {
                (lamp, depth, v, 1.3)
            } else {
                (wall, depth, v, 0.78)
            };
            // Contact shading in the corners and below the projecting board.
            let corner = if horizontal.max(side) <= 1. {
                (2.5 - x.abs()).min(1.5 - y.abs())
            } else {
                depth
            };
            light *= 0.78 + 0.22 * (corner * 3.).clamp(0., 1.);
            let shadow = (x.abs() - 0.51).max((y - 0.055).abs() - 0.26);
            light *= 0.58 + 0.42 * (shadow * 15.).clamp(0., 1.);
            let rgb = tile
                .and_then(|(ox, oy, w, h)| {
                    let px = ox + (a.fract() * w as f32) as u32;
                    let py = oy + (b.fract() * h as f32) as u32;
                    let offset = (py as usize * atlas.width as usize + px as usize) * 4;
                    atlas.rgba.get(offset..offset + 3)
                })
                .unwrap_or(&[208, 199, 186]);
            for (c, warmth) in rgb.iter().zip([1., 0.96, 0.90]) {
                image.push((*c as f32 * light * warmth).round() as u8);
            }
            image.push(255);
        }
    }
    (ROOM_KEY, WIDTH as u32, HEIGHT as u32, image)
}
