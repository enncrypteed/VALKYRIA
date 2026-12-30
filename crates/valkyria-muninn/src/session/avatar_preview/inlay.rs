//! Hand-painted inlays in the unused 20 x 32 region beside the cape.
use glam::{Quat, Vec2, Vec3, vec3};
use valkyria_ui::overlay_ui::wardrobe::Item;
use std::sync::OnceLock;

pub(super) fn art(item: Item) -> Option<&'static [u8]> {
    static ROYAL: OnceLock<Vec<u8>> = OnceLock::new();
    static STUDIO: OnceLock<Vec<u8>> = OnceLock::new();
    let cache = match item {
        Item::Crown => &ROYAL,
        Item::Headphones => &STUDIO,
        _ => return None,
    };
    Some(cache.get_or_init(|| {
        let mut pixels = vec![0; 64 * 64 * 4];
        let mut paint = |x: usize, y: usize, color: u32| {
            let k = ((y + 32) * 64 + 44 + x) * 4;
            pixels[k..k + 4].copy_from_slice(&((color << 8) | 255).to_be_bytes());
        };
        let draw =
            |paint: &mut dyn FnMut(usize, usize, u32), row, lines: &[&str], palette: &[u32]| {
                for (j, line) in lines.iter().enumerate() {
                    for (i, c) in line.bytes().enumerate() {
                        if let Some(k) = (c as char).to_digit(16) {
                            paint(i, j + row, palette[k as usize]);
                        }
                    }
                }
            };
        if item == Item::Crown {
            let p = [
                0x4f232d, 0x85402b, 0xc17a32, 0xf5b446, 0xffd770, 0xfff6b1, 0x3e1026, 0x7d1538,
                0xb62248, 0xe54450, 0xff8572, 0x115067, 0x12b7a9, 0x89ffe6,
            ];
            draw(
                &mut paint,
                0,
                &[
                    "35444434355553444453",
                    "23113211322231123132",
                    "42a8325b421142b523a4",
                    "238721dc312213cd1273",
                    "321123b2344432b32112",
                    "12334321211121234321",
                ],
                &p,
            );
            draw(
                &mut paint,
                6,
                &[
                    "778899878667889978",
                    "7889a987766789a988",
                    "789998887767899888",
                    "778888777667788887",
                    "677777766666777776",
                    "666766666666676666",
                ],
                &p,
            );
        } else {
            let p = [
                0x0c1022, 0x201e39, 0x3f4267, 0x787da0, 0xbcc9da, 0x5740a7, 0xa47cf7, 0xe99dff,
                0x37a6db, 0x41e6ef, 0xb2fff8, 0xffffff,
            ];
            draw(
                &mut paint,
                0,
                &[
                    "....34444443....",
                    "..344222222343..",
                    ".34229999992243.",
                    "2428911111198242",
                    "3298111111118923",
                    "3291111111a11923",
                    "32911111aaa11923",
                    "32911aaaa9111923",
                    "3261119991111623",
                    "3261118811111623",
                    "3261177111111623",
                    "3265111111115623",
                    "2325611111165232",
                    ".23256666665232.",
                    "..122333333221..",
                    "....12222221....",
                ],
                &p,
            );
            draw(
                &mut paint,
                16,
                &[
                    "34443334444333444443",
                    "22222222222222222222",
                    "89999aaaaaaaaaa99998",
                    "11111111111111111111",
                ],
                &p,
            );
        }
        pixels
    }))
}

pub(super) fn panels(item: Item, yaw: f32, pitch: f32, mut emit: impl FnMut([Vec3; 4], [Vec2; 4])) {
    let pose = Quat::from_rotation_y(-yaw.to_radians()) * Quat::from_rotation_x(pitch.to_radians());
    let mut panel = |c: Vec3, x: Vec3, y: Vec3, w: f32, h: f32, row: f32| {
        let p = [c - x + y, c + x + y, c + x - y, c - x - y].map(|v| pose * (v + Vec3::Y * 4.));
        let uv = [
            [0.05, 0.05],
            [w - 0.05, 0.05],
            [w - 0.05, h - 0.05],
            [0.05, h - 0.05],
        ]
        .map(|[a, b]| Vec2::new((44. + a) / 64., (32. + row + b) / 64.));
        emit(p, uv);
    };
    match item {
        Item::Crown => {
            for i in 0..4 {
                let rot = Quat::from_rotation_y(i as f32 * std::f32::consts::FRAC_PI_2);
                panel(
                    rot * vec3(0., 4.03, 4.997),
                    rot * Vec3::X * 4.82,
                    Vec3::Y * 0.56,
                    20.,
                    6.,
                    0.,
                );
                panel(
                    rot * vec3(0., 5.35, 4.535),
                    rot * Vec3::X * 4.5,
                    Vec3::Y * 0.30,
                    18.,
                    6.,
                    6.,
                );
            }
        }
        Item::Headphones => {
            for sign in [-1., 1.] {
                panel(
                    vec3(sign * 6.61, 0., 0.),
                    Vec3::Z * (-1.88 * sign),
                    Vec3::Y * 1.88,
                    16.,
                    16.,
                    0.,
                );
                panel(
                    vec3(0., 5.29, 1.245 * sign),
                    Vec3::X * (3.84 * sign),
                    Vec3::Y * 0.27,
                    20.,
                    4.,
                    16.,
                );
            }
        }
        _ => {}
    }
}
