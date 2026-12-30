//! Small, texture-space motions shared by the fitting room and the live cape.
// The first 48 wardrobe IDs include wings and hats, then cape IDs are contiguous.
use valkyria_ui::overlay_ui::wardrobe::{
    ITEMS,
    Item::{self, *},
};

pub(super) fn effect(index: usize) -> Option<Item> {
    if index < 80 {
        return None;
    }
    let item = *ITEMS.get(index + 48)?;
    match item {
        Checkpoint | ExtraLife | TapeDeck | PocketFrog | LavaLamp | GameOver | CatNap
        | BitSword | GhostTrain | Meteor | ArcadeCar | ThornHeart | Unchained | SilverFang
        | Veiled | SnowLeopard | NightExpress | EmberFalls | KyotoRain | DeepDive
        | BlossomBridge | WinterCabin | SunkenCity | RocketLaunch | ShatteredSky | SandSea
        | PinkDawn | FireTower | WhaleSong | PolarLight | LostTemple | VoidBloom | LastEmber
        | PingTimeout | OneHP | DeadEyes | RainCity | FrostRune | PlumRain => Some(item),
        _ => None,
    }
}

fn add(dst: &mut [u8], x: i32, y: i32, rgb: [u8; 3], a: f32) {
    if !(0..160).contains(&x) || !(0..256).contains(&y) {
        return;
    }
    let i = (y * 160 + x) as usize * 4;
    for k in 0..3 {
        dst[i + k] = dst[i + k].saturating_add((rgb[k] as f32 * a) as u8);
    }
}
pub(super) fn animate(item: Item, src: &[u8], tick: usize) -> Vec<u8> {
    let mut dst = src.to_vec();
    let t = tick as f32 / 96.;
    let phase = t * std::f32::consts::TAU;
    let fade = (t.min(1. - t) * 12.).min(1.);
    match item {
        RainCity | KyotoRain | NightExpress | ShatteredSky => {
            for i in 0..85 {
                let v = ((i * 59) as f32 / 91. + t * (3. + (i % 3) as f32)).fract();
                let x = (i * 107) % 185 - (v * 28.) as i32;
                let y = (v * 278.) as i32 - 12;
                for k in 0..(5 + i % 8) {
                    add(
                        &mut dst,
                        x - k / 5,
                        y + k,
                        [112, 164, 215],
                        fade * (0.14 + (i % 3) as f32 * 0.1),
                    );
                }
            }
            if item == ShatteredSky {
                let flash = (phase * 3.).sin().max(0.).powi(24) * 0.45;
                for p in dst.chunks_exact_mut(4) {
                    let light = (p[2] as f32 * flash) as u8;
                    for c in &mut p[..3] {
                        *c = c.saturating_add(light)
                    }
                }
            }
        }
        WinterCabin | FrostRune | BlossomBridge | PlumRain | FireTower | LastEmber | EmberFalls
        | RocketLaunch | LostTemple | SandSea => {
            let petal = matches!(item, BlossomBridge | PlumRain);
            let fire = matches!(
                item,
                FireTower | LastEmber | EmberFalls | RocketLaunch | LostTemple | SandSea
            );
            for k in 0..52 {
                let v = ((k * 31) as f32 / 53. + t * (1. + (k % 2) as f32)).fract();
                let wobble = (phase * 2. + k as f32).sin();
                let x = (k * 41 + (wobble * 9.) as i32 + 160) % 160;
                let y = (if fire { 250. - v * 170. } else { v * 266. - 5. }) as i32;
                let a = fade * (std::f32::consts::PI * v).sin() * (0.5 + 0.38 * wobble);
                let rgb = if petal {
                    [255, 113, 160]
                } else if fire {
                    [255, 135, 46]
                } else {
                    [209, 234, 255]
                };
                add(&mut dst, x, y, rgb, a);
                if k % 3 == 0 || petal {
                    add(&mut dst, x + 1, y, rgb, a * 0.85);
                    add(&mut dst, x, y + 1, rgb, a * 0.8);
                    if petal {
                        add(&mut dst, x - 1, y + wobble.signum() as i32, rgb, a);
                    }
                }
            }
        }
        DeepDive | SunkenCity | WhaleSong => {
            for k in 0..22 {
                let v = ((k * 37) as f32 / 23. + t * (1. + (k % 2) as f32)).fract();
                let x = (k * 71 + 7 + (6. * (phase * 3. + k as f32).cos()) as i32) % 160;
                let y = 255 - (v * 256.) as i32;
                let a = fade * 0.55 * (v * std::f32::consts::PI).sin();
                for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                    add(&mut dst, x + dx, y + dy, [145, 219, 255], a);
                }
            }
        }
        DeadEyes | PocketFrog => {
            let open = 1. - (phase * 3.).sin().max(0.).powi(30);
            let (cy, h, xs) = if item == DeadEyes {
                (124, 9, 38..122)
            } else {
                (92, 12, 41..121)
            };
            if open < 0.999 {
                for y in cy - h..=cy + h {
                    for x in xs.clone() {
                        let targeted = if item == DeadEyes {
                            (x as i32 - 80).abs() > 5
                        } else {
                            (x as i32 - 80).abs() > 9
                        };
                        if !targeted {
                            continue;
                        }
                        let i = 4 * (160 * y + x);
                        let y2 = if open < 0.15 {
                            cy - h
                        } else {
                            ((y as f32 - cy as f32) / open + cy as f32)
                                .round()
                                .clamp((cy - h) as f32, (cy + h) as f32)
                                as usize
                        };
                        let j = 4 * (160 * y2 + x);
                        dst[i..i + 3].copy_from_slice(&src[j..j + 3]);
                    }
                }
            }
        }
        GameOver | TapeDeck | PingTimeout => {
            let y = (t * 512.) as usize % 256;
            for k in 0..6 {
                for x in 0..160 {
                    let j = 4 * (160 * ((y + k) % 256) + x);
                    for c in &mut dst[j..j + 3] {
                        *c = c.saturating_add((*c as f32 * 0.35 * fade) as u8);
                    }
                }
            }
        }
        _ => {
            let warm = matches!(
                item,
                ExtraLife | ThornHeart | OneHP | Veiled | ArcadeCar | LavaLamp
            );
            let sweep = matches!(
                item,
                BitSword | Unchained | GhostTrain | VoidBloom | PolarLight
            );
            let pulse = (0.5 - 0.5 * (phase * if warm { 8. } else { 3. }).cos()).powi(2);
            for (i, p) in dst.chunks_exact_mut(4).enumerate() {
                let [r, g, b] = [p[0] as f32, p[1] as f32, p[2] as f32];
                let band = if sweep {
                    (1. - ((i / 160) as f32 + (i % 160) as f32 * 0.26 - 335. * (t * 2.).fract()
                        + 20.)
                        .abs()
                        / 26.)
                        .max(0.)
                } else {
                    pulse
                };
                let mask = if warm {
                    (r - g).max(0.)
                } else {
                    (b - r).max(0.) + g * 0.35
                };
                let gain = (mask * band * fade * 0.65) as u8;
                p[0] = p[0].saturating_add(if warm { gain } else { gain / 2 });
                p[1] = p[1].saturating_add(gain / 2);
                p[2] = p[2].saturating_add(if warm { gain / 3 } else { gain });
            }
        }
    }
    dst
}
