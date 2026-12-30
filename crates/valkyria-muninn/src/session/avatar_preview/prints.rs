//! Wardrobe textures and vector prints. Cache at the physical cape aspect ratio.
use resvg::{tiny_skia, usvg};
use std::fmt::Write;
use std::sync::OnceLock;
use valkyria_ui::overlay_ui::wardrobe::{BUNDLED_PRINT, COLLECTION};
use std::io::Read;

// Lossless, independently compressed frames; only inflate the frame being drawn.
// Only the cover is retained (catalog and reduced-motion previews).
fn collection_frame(i:usize,t:f32)->Option<std::borrow::Cow<'static,[u8]>> {
    static DATA:&[u8]=include_bytes!("collection.bin");
    static COVERS:[OnceLock<Vec<u8>>;COLLECTION.len()]=[const {OnceLock::new()};COLLECTION.len()];
    let &(_,_,offset,count)=COLLECTION.get(i)?;
    let tick=((t*12.).round() as usize)%count;
    let decode=|| {
        let start=offset+4*(count+1);
        let at=|n:usize| start+u32::from_le_bytes(DATA[offset+n*4..offset+n*4+4].try_into().unwrap()) as usize;
        let mut frame=vec![0;160*256*4];
        flate2::read::ZlibDecoder::new(&DATA[at(tick)..at(tick+1)]).read_exact(&mut frame).expect("corrupt bundled cape");
        frame
    };
    Some(if tick==0 {COVERS[i].get_or_init(decode).as_slice().into()} else {decode().into()})
}

#[test]
fn wardrobe_bundled_capes_decode_and_loop(){
    for &(item,_,_,count) in &COLLECTION{
        let index=item.cape().unwrap();
        assert_eq!(animated(index),count>1);
        let front=frame(index,0.).unwrap();
        assert_eq!(front.len(),160*256*4);
        assert!(front.chunks_exact(4).any(|p|p[3]!=0));
        assert_eq!(front,frame(index,count as f32/12.).unwrap());
        if count>1 {
            assert!((1..count).any(|tick|frame(index,tick as f32/12.).unwrap()!=front));
        }
    }
}

pub(super) fn hd(index: usize) -> bool {
    index >= 24 || matches!(index, 2 | 7 | 8 | 11)
}

pub(super) fn get(index: usize) -> Option<&'static [u8]> {
    if matches!(index, 2 | 7 | 8 | 11 | 25 | 26 | 28 | 29 | 31) {
        let (i, file): (usize, &[u8]) = match index {
            2 => (0, include_bytes!("lookbook/Ivory.png")),
            7 => (1, include_bytes!("lookbook/Solstice.png")),
            8 => (2, include_bytes!("lookbook/Wisteria.png")),
            11 => (3, include_bytes!("lookbook/Hanami.png")),
            25 => (4, include_bytes!("lookbook/Fallen.png")),
            26 => (5, include_bytes!("lookbook/Ascend.png")),
            28 => (6, include_bytes!("lookbook/Fracture.png")),
            29 => (7, include_bytes!("lookbook/Lucky.png")),
            31 => (8, include_bytes!("lookbook/Offline.png")),
            _ => return None,
        };
        static FEATURED: [OnceLock<Vec<u8>>; 9] = [const { OnceLock::new() }; 9];
        return Some(FEATURED[i].get_or_init(|| {
            image::load_from_memory(file)
                .expect("bundled cape print")
                .to_rgba8()
                .into_raw()
        }));
    }
    if index >= 32 {
        const FILES: [&[u8]; 112] = [
            include_bytes!("lookbook/WhiteSteel.png"),
            include_bytes!("lookbook/Blame.png"),
            include_bytes!("lookbook/StarCross.png"),
            include_bytes!("lookbook/RedDigits.png"),
            include_bytes!("lookbook/Sleep.png"),
            include_bytes!("lookbook/Risk.png"),
            include_bytes!("lookbook/Daydream.png"),
            include_bytes!("lookbook/Adore.png"),
            include_bytes!("lookbook/Coronation.png"),
            include_bytes!("lookbook/Rift.png"),
            include_bytes!("lookbook/Mercy.png"),
            include_bytes!("lookbook/NightRose.png"),
            include_bytes!("lookbook/Spades.png"),
            include_bytes!("lookbook/FourLeaf.png"),
            include_bytes!("lookbook/Snowfall.png"),
            include_bytes!("lookbook/Silk.png"),
            include_bytes!("lookbook/Widow.png"),
            include_bytes!("lookbook/Chapel.png"),
            include_bytes!("lookbook/RiskPaper.png"),
            include_bytes!("lookbook/Honor.png"),
            include_bytes!("lookbook/VioletPeak.png"),
            include_bytes!("lookbook/BlankStare.png"),
            include_bytes!("lookbook/Balance.png"),
            include_bytes!("lookbook/Amethyst.png"),
            include_bytes!("lookbook/BlueMoon.png"),
            include_bytes!("lookbook/Blink.png"),
            include_bytes!("lookbook/IceDigits.png"),
            include_bytes!("lookbook/BlackTie.png"),
            include_bytes!("lookbook/BlueCave.png"),
            include_bytes!("lookbook/Lilies.png"),
            include_bytes!("lookbook/Doodle.png"),
            include_bytes!("lookbook/InfinityIce.png"),
            include_bytes!("lookbook/LonelyStar.png"),
            include_bytes!("lookbook/Infinity.png"),
            include_bytes!("lookbook/Bunny.png"),
            include_bytes!("lookbook/BloodMoon.png"),
            include_bytes!("lookbook/Midnight.png"),
            include_bytes!("lookbook/Voyage.png"),
            include_bytes!("lookbook/Indigo.png"),
            include_bytes!("lookbook/SixSeven.png"),
            include_bytes!("lookbook/RoseSky.png"),
            include_bytes!("lookbook/PinkTie.png"),
            include_bytes!("lookbook/RainCode.png"),
            include_bytes!("lookbook/Cathedral.png"),
            include_bytes!("lookbook/GoldLeaf.png"),
            include_bytes!("lookbook/KingBlade.png"),
            include_bytes!("lookbook/StormSigil.png"),
            include_bytes!("lookbook/MuchWow.png"),
            include_bytes!("lookbook/Checkpoint.png"),
            include_bytes!("lookbook/ExtraLife.png"),
            include_bytes!("lookbook/TapeDeck.png"),
            include_bytes!("lookbook/PocketFrog.png"),
            include_bytes!("lookbook/LavaLamp.png"),
            include_bytes!("lookbook/GameOver.png"),
            include_bytes!("lookbook/CatNap.png"),
            include_bytes!("lookbook/BitSword.png"),
            include_bytes!("lookbook/GhostTrain.png"),
            include_bytes!("lookbook/SnackRun.png"),
            include_bytes!("lookbook/Meteor.png"),
            include_bytes!("lookbook/ArcadeCar.png"),
            include_bytes!("lookbook/NeonKoi.png"),
            include_bytes!("lookbook/BossKey.png"),
            include_bytes!("lookbook/BitCastle.png"),
            include_bytes!("lookbook/StayOffline.png"),
            include_bytes!("lookbook/ThornHeart.png"),
            include_bytes!("lookbook/LunarMoth.png"),
            include_bytes!("lookbook/BlackLotus.png"),
            include_bytes!("lookbook/Halberd.png"),
            include_bytes!("lookbook/TwoRavens.png"),
            include_bytes!("lookbook/Unchained.png"),
            include_bytes!("lookbook/SilverFang.png"),
            include_bytes!("lookbook/CrownOfThorns.png"),
            include_bytes!("lookbook/PaleSwan.png"),
            include_bytes!("lookbook/Spinal.png"),
            include_bytes!("lookbook/SunDial.png"),
            include_bytes!("lookbook/CathedralKey.png"),
            include_bytes!("lookbook/Veiled.png"),
            include_bytes!("lookbook/BlackSails.png"),
            include_bytes!("lookbook/Ouroboros.png"),
            include_bytes!("lookbook/SnowLeopard.png"),
            include_bytes!("lookbook/NightExpress.png"),
            include_bytes!("lookbook/EmberFalls.png"),
            include_bytes!("lookbook/KyotoRain.png"),
            include_bytes!("lookbook/DeepDive.png"),
            include_bytes!("lookbook/BlossomBridge.png"),
            include_bytes!("lookbook/WinterCabin.png"),
            include_bytes!("lookbook/SunkenCity.png"),
            include_bytes!("lookbook/RocketLaunch.png"),
            include_bytes!("lookbook/ShatteredSky.png"),
            include_bytes!("lookbook/SandSea.png"),
            include_bytes!("lookbook/PinkDawn.png"),
            include_bytes!("lookbook/FireTower.png"),
            include_bytes!("lookbook/WhaleSong.png"),
            include_bytes!("lookbook/Windmill.png"),
            include_bytes!("lookbook/PolarLight.png"),
            include_bytes!("lookbook/LostTemple.png"),
            include_bytes!("lookbook/Yurei.png"),
            include_bytes!("lookbook/VoidBloom.png"),
            include_bytes!("lookbook/AstralKnight.png"),
            include_bytes!("lookbook/LastEmber.png"),
            include_bytes!("lookbook/PingTimeout.png"),
            include_bytes!("lookbook/BlueScreen.png"),
            include_bytes!("lookbook/OneHP.png"),
            include_bytes!("lookbook/Away.png"),
            include_bytes!("lookbook/BlindLuck.png"),
            include_bytes!("lookbook/BrokenBed.png"),
            include_bytes!("lookbook/DeadEyes.png"),
            include_bytes!("lookbook/RainCity.png"),
            include_bytes!("lookbook/Ronin.png"),
            include_bytes!("lookbook/FrostRune.png"),
            include_bytes!("lookbook/PlumRain.png"),
            include_bytes!("lookbook/Origami.png"),
        ];
        static TILES: [OnceLock<Vec<u8>>; 112] = [const { OnceLock::new() }; 112];
        let i = index - 32;
        return Some(TILES.get(i)?.get_or_init(|| {
            image::load_from_memory(FILES[i])
                .expect("bundled print")
                .to_rgba8()
                .into_raw()
        }));
    }
    static PRINTS: [OnceLock<Vec<u8>>; 8] = [const { OnceLock::new() }; 8];
    let i = index.checked_sub(24)?;
    Some(PRINTS.get(i)?.get_or_init(|| render(i)))
}

// SixSeven's stable print index follows the original 24 capes and the local sets.
const HAND_LOOP: usize = 71;
const HAND_FRAMES: usize = 24;
const HAND_FPS: f32 = 12.;

fn hand_frame(t: f32) -> &'static [u8] {
    // Split the sprite sheet on first use, then borrow the frames without copying.
    static FRAMES: OnceLock<Vec<u8>> = OnceLock::new();
    let frames = FRAMES.get_or_init(|| {
        let sheet = image::load_from_memory(include_bytes!("lookbook/HandLoop.png"))
            .expect("bundled 67 sprites")
            .to_rgba8();
        assert_eq!(sheet.dimensions(), (960, 1024));
        let mut frames = Vec::with_capacity(sheet.len());
        for i in 0..HAND_FRAMES {
            for y in 0..256 {
                let start = (((i / 6) * 256 + y) * 960 + (i % 6) * 160) * 4;
                frames.extend_from_slice(&sheet.as_raw()[start..start + 640]);
            }
        }
        frames
    });
    let frame = (t.rem_euclid(2.) * HAND_FPS).round() as usize % HAND_FRAMES;
    let start = frame * 160 * 256 * 4;
    &frames[start..start + 160 * 256 * 4]
}

pub(super) fn animated(index: usize) -> bool {
    if index>=BUNDLED_PRINT {return COLLECTION.get(index-BUNDLED_PRINT).is_some_and(|entry|entry.3>1);}
    if index >= valkyria_ui::overlay_ui::wardrobe::LOCAL_PRINT {
        return crate::local_capes::animated(index);
    }
    if index >= 80 {
        return super::studio_motion::effect(index).is_some();
    }
    matches!(
        index,
        2 | 7
            | 8
            | 11
            | 28
            | 33
            | 35
            | 36
            | 37
            | 38
            | 39
            | 40
            | 41
            | 45
            | 46
            | 52
            | 55
            | 56
            | 57
            | 58
            | 60
            | 62
            | 63
            | 64
            | 65
            | 67
            | 69
            | 72
            | 74
            | 78
            | HAND_LOOP
    )
}

// The illustrated hand loop lasts two seconds. Ambient effects repeat every eight.
pub(super) fn frame(index: usize, t: f32) -> Option<std::borrow::Cow<'static, [u8]>> {
    if index>=BUNDLED_PRINT {return collection_frame(index-BUNDLED_PRINT,t);}
    if index >= valkyria_ui::overlay_ui::wardrobe::LOCAL_PRINT {
        return Some(crate::local_capes::pixels(index,t).into());
    }
    if index == HAND_LOOP {
        return Some(hand_frame(t).into());
    }
    let base = get(index)?;
    if !animated(index) || t.rem_euclid(8.) == 0. {
        return Some(base.into());
    }
    let tick = ((t.rem_euclid(8.) * 12.).round() as usize) % 96;
    if let Some(item) = super::studio_motion::effect(index) {
        return Some(super::studio_motion::animate(item, base, tick).into());
    }
    let mut dst = base.to_vec();
    let tau = std::f32::consts::TAU * tick as f32 / 96.;
    match index {
        33 | 39 => {
            // A double beat, confined to the heart above the lettering.
            let beat =
                (tau * 6.).sin().max(0.).powi(4) + 0.48 * (tau * 6. - 1.6).sin().max(0.).powi(6);
            let scale = 1. + 0.14 * beat;
            for y in 40..98 {
                for x in 49..111 {
                    let u = (80. + (x as f32 - 80.) / scale).round() as usize;
                    let v = (73. + (y as f32 - 73.) / scale).round() as usize;
                    let i = (y * 160 + x) * 4;
                    let j = (v * 160 + u) * 4;
                    dst[i..i + 4].copy_from_slice(&base[j..j + 4]);
                }
            }
        }
        37 => {
            // Moving silver reflection on the white car illustration.
            let center = 80. - 100. * (tau * 2.).cos();
            for y in 128..203 {
                for x in 0..160 {
                    let i = (160 * y + x) * 4;
                    let light =
                        (1. - ((x as f32 + (y as f32 - 165.) * 0.4 - center) / 18.).abs()).max(0.);
                    let gain = (light * 0.64 * dst[i + 1] as f32) as u8;
                    for c in &mut dst[i..i + 3] {
                        *c = c.saturating_add(gain);
                    }
                }
            }
        }
        45 => {
            // Two dew highlights alternate on opposite leaves.
            for (cx, cy, phase) in [(42i32, 75i32, 0.), (123, 158, std::f32::consts::PI)] {
                let v = ((tau * 3. + phase).sin().max(0.)).powi(5);
                for dy in -10i32..=10 {
                    for dx in -10i32..=10 {
                        let cross = dx.abs().min(dy.abs()) as f32;
                        let radius = (dx * dx + dy * dy) as f32;
                        let a = v * ((-radius / 21.).exp() + (-cross * 2. - radius / 76.).exp());
                        let i = (((cy + dy) * 160 + cx + dx) * 4) as usize;
                        for c in &mut dst[i..i + 3] {
                            *c = c.saturating_add((a * 180.) as u8);
                        }
                    }
                }
            }
        }
        28 | 52 | 78 => {
            // Breathe light through the storm, with no displacement of the linework.
            let pulse = (0.5 - 0.5 * (tau * 4.).cos()).powi(if index == 52 { 5 } else { 2 });
            for p in dst.chunks_exact_mut(4) {
                let gain = (p[2] as f32 * pulse * 0.31) as u8;
                p[0] = p[0].saturating_add(gain / 2);
                p[1] = p[1].saturating_add(gain);
                p[2] = p[2].saturating_add(gain);
            }
        }
        35 | 58 | 74 => {
            for x in 0..160 {
                let col = x / 13;
                let speed = if index == 74 { 1 + col * 13 % 3 } else { 1 };
                let offset = (tick * 256 * speed / 96) % 256;
                for y in 0..256 {
                    let i = (160 * y + x) * 4;
                    let j = (160 * ((y + 256 - offset) % 256) + x) * 4;
                    dst[i..i + 4].copy_from_slice(&base[j..j + 4]);
                }
            }
        }
        41 => {
            let shift = if tick % 24 < 4 {
                6
            } else if tick % 24 == 7 {
                3
            } else {
                0
            };
            for y in 0..256 {
                let dx = if (y + tick * 5) % 77 < 11 {
                    shift * 2
                } else {
                    shift
                };
                let row = &base[y * 640..(y + 1) * 640];
                for x in 0..160 {
                    let i = y * 640 + x * 4;
                    dst[i] = row[((x + dx) % 160) * 4];
                    dst[i + 2] = row[((x + 160 - dx) % 160) * 4 + 2];
                }
            }
        }
        2 | 7 | 8 | 11 | 38 | 40 | 46 | 55 | 56 | 60 | 62 | 64 | 67 | 69 | 72 => {
            // Parallax snow and star glints, pinned to the waving cloth.
            for k in 0..68 {
                let x = (k * 71 + 9 + ((tau + k as f32).sin() * 4. + 4.) as usize) % 160;
                let y = (k * 97
                    + 21
                    + if index == 46 {
                        tick * 256 * (k % 2 + 1) / 96
                    } else {
                        0
                    })
                    % 256;
                let v = ((tau * 3. + k as f32).sin() * 86. + 100.) as u16;
                for c in &mut dst[(y * 160 + x) * 4..][..3] {
                    *c = c.saturating_add(v as u8);
                }
            }
        }
        _ => {
            let center = if index == 36 {
                128. + tau.sin() * 55.
            } else {
                128. + tau.cos() * 110.
            };
            for y in 0..256 {
                let d = ((y as f32 - center).abs() / 44.).min(1.);
                let gain = if index == 57 {
                    0.12 + 0.88 * (tau * 4.).cos().abs()
                } else {
                    0.46 + 0.54 * (1. - d)
                };
                for px in dst[y * 640..(y + 1) * 640].chunks_exact_mut(4) {
                    for c in &mut px[..3] {
                        *c = (*c as f32 * gain) as u8;
                    }
                }
            }
        }
    }
    Some(dst.into())
}

pub(super) fn compose(base: Vec<u8>, index: usize, t: f32) -> Vec<u8> {
    let Some(art) = frame(index, t) else {
        return base;
    };
    let mut dst = vec![0; 512 * 512 * 4];
    // Keep existing wing, jewel and hat UVs unchanged. Only the two cape faces
    // and their folded seams use the high-resolution print.
    for y in 0..64 {
        let start = y * 8 * 2048;
        for x in 0..64 {
            let at = (y * 64 + x) * 4;
            let col = &base[at..at + 4];
            if col[3] != 0 {
                for p in dst[start + x * 32..start + x * 32 + 32].chunks_exact_mut(4) {
                    p.copy_from_slice(col)
                }
            }
        }
        for j in 1..8 {
            dst.copy_within(start..start + 2048, start + j * 2048);
        }
    }
    for y in 0..256 {
        let row = &art[y * 640..(y + 1) * 640];
        for x in [0, 176] {
            let start = ((256 + y) * 512 + x) * 4;
            dst[start + 64..start + 704].copy_from_slice(row);
            for p in dst[start..start + 64].chunks_exact_mut(4) {
                p.copy_from_slice(&row[..4]);
            }
        }
    }
    dst
}

fn render(index: usize) -> Vec<u8> {
    let mut s = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="512" viewBox="0 0 160 256">
    <defs>
      <linearGradient id="steel"><stop stop-color="#878992"/><stop offset=".46" stop-color="#fff"/><stop offset=".5" stop-color="#bbbcca"/><stop offset="1" stop-color="#fcfaf5"/></linearGradient>
      <radialGradient id="spark"><stop stop-color="#e2f8ff"/><stop offset=".17" stop-color="#477bff" stop-opacity=".85"/><stop offset="1" stop-color="#214fff" stop-opacity="0"/></radialGradient>
      <linearGradient id="leaf" x2="1" y2="1"><stop stop-color="white"/><stop offset=".85" stop-color="#bdbfbe"/><stop offset="1" stop-color="#5a5a60"/></linearGradient>
    </defs><rect width="160" height="256" fill="#060609"/>"##,
    );
    let mut seed = 456732u32;
    let mut rand = |n: u32| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) % n
    };
    match index {
        0 => {
            s.push_str(r##"<g fill="url(#steel)" stroke="#eee" stroke-width=".8">
             <path d="M75 82 L75 191 L80 231 L85 191 L85 82Z"/>
             <path d="M76 78 L76 35 L84 35 L84 78Z"/>
             <path d="M80 17L87 29 80 38 73 29Z"/>
             <path d="M43 69L56 80 75 78 80 71 85 78 104 80 117 69 113 86 90 84 80 99 70 84 47 86Z"/>
             </g><g stroke="#191920" fill="none" stroke-width="1.6"><path d="M80 97V211 M80 22L83 29 80 33 77 29Z M47 76L57 83 74 81 80 91 86 81 103 83 113 76"/></g>
             <path d="M80 78L84 83 80 88 76 83Z" fill="#13131c"/>"##);
            for y in (39..74).step_by(5) {
                write!(
                    s,
                    r##"<path d="M75 {y}l10 3" stroke="#161621" stroke-width="2"/>"##
                )
                .unwrap();
            }
            s.push_str(r##"<g fill="none" stroke="#ecebed" stroke-linecap="round">
             <path d="M74 105Q49 117 75 127 M85 138Q114 150 85 159 M75 166Q55 175 74 183 M85 190Q94 196 85 201" stroke-width="5"/>
             <path d="M101 103Q85 115 68 111Q54 111 57 122C62 140 104 133 102 151C101 164 62 162 65 176Q65 184 89 190" stroke="#07070a" stroke-width="12"/>
             <path d="M101 103Q85 115 68 111Q54 111 57 122C62 140 104 133 102 151C101 164 62 162 65 176Q65 184 89 190" stroke-width="7"/>
             <path d="M101 103Q85 115 68 111Q54 111 57 122C62 140 104 133 102 151C101 164 62 162 65 176Q65 184 89 190" stroke="#2d2c37" stroke-dasharray="1 3" stroke-width="2"/>
             </g><path fill="#fff" d="M91 109Q91 95 102 96L116 103Q108 112 96 111Z"/><circle cx="103" cy="102" r="2" fill="#111"/>
             <path stroke="white" fill="none" d="M113 105l8 3 4-2m-4 2 3 4"/></svg>"##);
        }
        1 | 2 => {
            for _ in 0..420 {
                let x = rand(160);
                let y = rand(256);
                let v = rand(50) + 18;
                if x.min(160 - x) + y.min(256 - y) < 60 {
                    write!(s,r##"<circle cx="{x}" cy="{y}" r="{}" fill="rgb({v},{v},{v})" opacity=".23"/>"##,rand(10)+1).unwrap();
                } else {
                    write!(
                        s,
                        r##"<circle cx="{x}" cy="{y}" r=".5" fill="#999" opacity=".5"/>"##
                    )
                    .unwrap();
                }
            }
            s.push_str(r##"<circle cx="80" cy="105" r="50" stroke="#8a898b" stroke-width=".7" fill="none"/><ellipse cx="80" cy="84" rx="12" ry="3" stroke="white" fill="none" stroke-width="1.6"/>"##);
            for flip in ["", "translate(160 0) scale(-1 1)"] {
                write!(s, r##"<g transform="{flip}">"##).unwrap();
                for j in 0..17 {
                    let x = 5. + (j as f32 * 0.56).powf(1.7);
                    let y = 61 + j * 6;
                    let root = 105 + j * 2;
                    let mid = (y + root) / 2;
                    write!(s,r##"<path d="M80 {root} Q42 {mid} {x} {y} Q{} {} 78 {}Z" fill="url(#steel)" stroke="#55545a" stroke-width=".6"/>"##,x+4.,mid+14,root+9).unwrap();
                }
                for j in 0..11 {
                    let x = 26 + j * 3;
                    let y = 84 + j * 6;
                    write!(s,r##"<path d="M79 {}Q55 {} {x} {y} Q{} {} 80 {}" fill="white" stroke="#bdbdc6" stroke-width=".7"/>"##,106+j*3,98+j*4,x+5,y+14,118+j*3).unwrap();
                }
                s.push_str(r##"<path fill="url(#steel)" d="M80 105Q66 103 68 124L51 149 55 146 49 160 73 135 68 163 71 159 58 196 73 175 68 216 78 191 80 232Z"/></g>"##);
            }
            s.push_str(r##"<path fill="#fff" d="M80 90Q68 93 75 105L70 112 77 143 72 192 80 216 88 192 83 143 90 112 85 105Q92 93 80 90Z"/><path stroke="#b5b4be" fill="none" d="M76 117Q82 127 77 166L80 198 M84 116L82 155 85 172"/></svg>"##);
        }
        3 => {
            for _ in 0..2600 {
                let x = rand(160);
                let y = rand(256);
                let d = (y as i32 - 185 + x as i32 * 3 / 4).abs();
                let r = if d < 28 { rand(8) + 3 } else { rand(5) + 2 };
                write!(
                    s,
                    r##"<circle cx="{x}" cy="{y}" r="0.{r}" fill="{}" opacity=".{}"/>"##,
                    ["#ecebee", "#bcacdf", "#828aac", "#fff"][rand(4) as usize],
                    rand(8) + 2
                )
                .unwrap();
            }
            for _ in 0..24 {
                let x = rand(160);
                let y = rand(256);
                write!(
                    s,
                    r##"<path d="M{x} {y}h4m-2 -2v4" stroke="#faf9ff" stroke-width=".7"/>"##
                )
                .unwrap();
            }
            s.push_str("</svg>");
        }
        4 => {
            s.push_str(r##"<rect width="160" height="256" fill="#030b22"/><ellipse cx="80" cy="128" rx="100" ry="130" fill="url(#spark)"/>"##);
            for _ in 0..145 {
                let x = rand(160);
                let y = rand(256);
                write!(s, r##"<circle cx="{x}" cy="{y}" r=".65" fill="#88baff"/>"##).unwrap();
            }
            for d in [
                "M120 0L106 39 88 47 94 52 60 92 83 92 55 124 72 122 42 167 72 155 43 198 47 206 20 256",
                "M0 37L24 72 43 75 78 132 112 142 122 164 160 190",
                "M160 75L142 91 135 88 121 105 107 102 81 126 36 139 0 179",
                "M125 256L114 232 117 221 95 207 93 187 67 152",
                "M77 128L94 78 104 73 102 54 130 29",
            ] {
                for (width, col, opacity) in [
                    (12, "#142bee", ".17"),
                    (5, "#1160ff", ".55"),
                    (2, "#39cfff", ".96"),
                    (1, "white", "1"),
                ] {
                    write!(s,r##"<path d="{d}" fill="none" stroke="{col}" stroke-width="{width}" opacity="{opacity}"/>"##).unwrap();
                }
            }
            for z in [0, 1] {
                for j in -2..13 {
                    let x = 12 * j;
                    let y = if z == 0 { 23 + j * 4 } else { 203 + j * 3 };
                    write!(s,r##"<g transform="translate({x} {y}) rotate(17)" fill="none"><rect x="-8" y="-3" width="16" height="6" rx="3" stroke="#131a27" stroke-width="4"/><rect x="-8" y="-3" width="16" height="6" rx="3" stroke="#a9b5d1" stroke-width="1.5"/><path stroke="white" d="M-5 -3h6"/></g>"##).unwrap();
                }
            }
            s.push_str("</svg>");
        }
        5 => {
            s.push_str(r##"<path fill="none" stroke="white" stroke-width="3" d="M80 120Q76 152 98 184L95 198"/>"##);
            for j in 0..4 {
                write!(s,r##"<g transform="translate(80 120) rotate({})"><path fill="url(#leaf)" d="M0 -4C-52 -32 -23 -64 0 -43C25 -64 51 -31 0 -4Z"/><path stroke="#84858c" stroke-width="1" fill="none" d="M0 -3V-38M0 -20L-12 -32M0 -25L10 -35"/></g>"##,j*90-22).unwrap();
            }
            s.push_str(r##"<path fill="white" d="M122 59l2 9 8 2-8 2-2 9-2-9-8-2 8-2Z M30 141l1 6 6 1-6 2-1 6-2-6-6-2 6-1Z"/></svg>"##);
        }
        6 => {
            s.push_str(r##"<rect width="160" height="256" fill="#fffdf7"/>"##);
            // Five-column bitmap lettering keeps this print independent of system fonts.
            let mut letters = |text: &str, x: i32, y: i32, size: f32| {
                for (i, c) in text.bytes().enumerate() {
                    let bits = match c {
                        b'A' => [14, 17, 17, 31, 17, 17, 17],
                        b'B' => [30, 17, 17, 30, 17, 17, 30],
                        b'C' => [15, 16, 16, 16, 16, 16, 15],
                        b'D' => [30, 17, 17, 17, 17, 17, 30],
                        b'E' => [31, 16, 16, 30, 16, 16, 31],
                        b'I' => [31, 4, 4, 4, 4, 4, 31],
                        b'J' => [15, 2, 2, 2, 2, 18, 12],
                        b'L' => [16, 16, 16, 16, 16, 16, 31],
                        b'N' => [17, 25, 25, 21, 19, 19, 17],
                        b'O' => [14, 17, 17, 17, 17, 17, 14],
                        b'P' => [30, 17, 17, 30, 16, 16, 16],
                        b'T' => [31, 4, 4, 4, 4, 4, 4],
                        _ => [0; 7],
                    };
                    for (dy, r) in bits.into_iter().enumerate() {
                        for dx in 0..5 {
                            if r & (16 >> dx) != 0 {
                                let a = x as f32 + (i * 6 + dx) as f32 * size;
                                let b = y as f32 + dy as f32 * size;
                                write!(s,r##"<rect x="{a}" y="{b}" width="{size}" height="{size}" fill="#151720"/>"##).unwrap();
                            }
                        }
                    }
                }
            };
            letters("JOB APPLICATION", 13, 14, 1.5);
            for (row, lines) in [(35, 4), (96, 4), (157, 3)] {
                write!(s,r##"<rect x="11" y="{row}" width="138" height="11" fill="#cee7eb" stroke="#222" stroke-width=".8"/>"##).unwrap();
                for i in 0..9 {
                    write!(
                        s,
                        r##"<rect x="{}" y="{}" width="2" height="4" fill="#444"/>"##,
                        66 + i * 3,
                        row + 4
                    )
                    .unwrap();
                }
                for i in 0..lines {
                    let y = row + 20 + i * 11;
                    for k in 0..(5 + rand(6)) {
                        write!(
                            s,
                            r##"<rect x="{}" y="{y}" width="1.8" height="3" fill="#34363c"/>"##,
                            12 + k * 3
                        )
                        .unwrap();
                    }
                    write!(
                        s,
                        r##"<path stroke="#525259" stroke-width=".7" d="M48 {}H146"/>"##,
                        y + 3
                    )
                    .unwrap();
                }
            }
            s.push_str(r##"<path d="M14 229l15-14-4 14 17-11-3 9 20-6-4 5 15-3" stroke="#293e62" stroke-width="1.4" fill="none"/><g transform="translate(90 226) rotate(-13)" stroke="#ce2540" fill="none" stroke-width="2.1"><rect x="-6" y="-11" width="58" height="21"/><path d="M0 -6V5H3Q9 0 3-6ZM17 -6H11V5H17M11 0H16M20 5V-6L26 5V-6M30 -6V5M39 -6H34V5H39M34 0H38M42 -6V5H44Q50 0 44-6Z"/></g></svg>"##);
        }
        _ => {
            for (x, y, k) in [(33, 109, 0.65), (127, 109, 0.65), (80, 97, 1.)] {
                write!(s,r##"<g transform="translate({x} {y}) scale({k})" fill="none" stroke="#e5e6ef"><path stroke-width="1.9" d="M0-57L5-31 4-13 12-6 35 0 12 6 5 12 4 88 0 126-4 88-5 12-12 6-35 0-12-6-4-13-5-31Z"/><path d="M0-41V101M-26 0H26M-8 0L0-17 8 0 0 17ZM-4 39L-10 34-4 54M4 39L10 34 4 54"/><circle r="12" stroke="#9293a0"/></g>"##).unwrap();
            }
            s.push_str("</svg>");
        }
    }
    let tree = usvg::Tree::from_str(&s, &usvg::Options::default()).expect("bundled print");
    let mut surface = tiny_skia::Pixmap::new(320, 512).unwrap();
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut surface.as_mut(),
    );
    let mut art = Vec::with_capacity(160 * 256 * 4);
    for y in 0..256 {
        for x in 0..160 {
            let at = (y * 320 + x) * 8;
            for c in 0..3 {
                let l = at + c;
                let value = [l, l + 4, l + 1280, l + 1284]
                    .iter()
                    .map(|&k| surface.data()[k] as u16)
                    .sum::<u16>()
                    / 4;
                art.push(if index == 2 {
                    255 - value as u8
                } else {
                    value as u8
                });
            }
            art.push(255);
        }
    }
    art
}

#[test]
fn wardrobe_hd_prints_have_valid_seams_and_keep_wing_pixels() {
    for k in (0..144).filter(|k| hd(*k)) {
        let print = get(k).unwrap();
        assert_eq!(print.len(), 160 * 256 * 4);
        let packed = compose(vec![77; 64 * 64 * 4], k, 0.);
        assert_eq!(packed.len(), 512 * 512 * 4);
        assert_eq!(&packed[..4], &[77; 4]);
        for x in [16, 192] {
            let at = (256 * 512 + x) * 4;
            assert_eq!(&packed[at..at + 640], &print[..640]);
        }
    }
}

#[test]
fn wardrobe_moving_prints_loop_and_pause() {
    for k in (0..144).filter(|k| animated(*k)) {
        let a = frame(k, 0.).unwrap();
        assert_eq!(a.len(), 160 * 256 * 4);
        assert!(a == frame(k, 8.).unwrap());
        assert!(
            [0.1, 0.6, 1.3, 2.1]
                .iter()
                .any(|&t| frame(k, t).unwrap() != a),
            "print {k}"
        );
    }
}

#[test]
fn wardrobe_sixty_seven_has_24_distinct_frames_and_seamless_return() {
    use std::collections::HashSet;
    let frames = (0..24)
        .map(|k| hand_frame(k as f32 / 12.))
        .collect::<HashSet<_>>();
    assert_eq!(frames.len(), 24);
    assert!(hand_frame(0.) == get(HAND_LOOP).unwrap());
    assert!(hand_frame(0.) == hand_frame(2.));
}
