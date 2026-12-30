//! Original Minecraft-sized cloak faces. One character is one visible texel.
//! Frames alter only the embroidery. Cloth motion is handled by the player layer.
const FACES: [[&str; 16]; 12] = [
    [
        "pppppppppp",
        "pppppppppp",
        "pppppppppp",
        "pkppppppkp",
        "pfkppppkfp",
        "pkfkkkkfrp",
        "pkbbffffkp",
        "pkfkffkfkp",
        "pkfcddcfkp",
        "ppkffffkpp",
        "pkpkffkppp",
        "pbkbffbkpp",
        "ppkfkffkpp",
        "pppssssppp",
        "pppppppppp",
        "pppppppppp",
    ],
    [
        "aaaaaaaaaa",
        "aaaaaaaaaa",
        "aaaaaaaaaa",
        "aaaaaoooaa",
        "aaaaooykoa",
        "aaawwooora",
        "aaoowwoora",
        "aaayrowwaa",
        "aaaooywaaa",
        "aaaorwoaaa",
        "aaarroaaaa",
        "aayawwaaaa",
        "aoaaawaaaa",
        "aaaaaaaaaa",
        "aaaaaaaaaa",
        "aaaaaaaaaa",
    ],
    [
        "kkkkkkkkkk",
        "kkkkkkkkkk",
        "kkkkkkkkkk",
        "kkkkwkkkkk",
        "kkgwxwgkkk",
        "kkwgwgwkkk",
        "kkwgwgwkkk",
        "kkxwxgxkkk",
        "kkkwwgkkkk",
        "kkkkmkkkkk",
        "kkkkmkkkmg",
        "kkkkkmmgmk",
        "kmkkkmgmkk",
        "kkgmkmmkkk",
        "kkkmgmkkkk",
        "kkkkmmkkkk",
    ],
    [
        "0000000000",
        "0100010010",
        "0000022000",
        "1111222211",
        "1111122111",
        "3111111113",
        "3333233333",
        "3432423343",
        "4324452424",
        "2255554225",
        "4556555455",
        "5656676556",
        "7667776766",
        "7777677767",
        "6777776777",
        "7777777777",
    ],
    [
        "0000000000",
        "1110111011",
        "1111222111",
        "1122333211",
        "2223333322",
        "2223333322",
        "4422322244",
        "4444544444",
        "4545555454",
        "5555355555",
        "5355555355",
        "5555055555",
        "0066366000",
        "0663336660",
        "0006366000",
        "0000000000",
    ],
    [
        "0000000000",
        "0001000000",
        "0100002200",
        "0000020000",
        "0000120010",
        "1111122001",
        "1111112211",
        "3311111133",
        "4333133334",
        "4444444444",
        "5555552555",
        "6555522256",
        "6653553566",
        "6666556666",
        "4666666664",
        "4444444444",
    ],
    // Poppy
    [
        "0000000000",
        "0000000000",
        "0003300300",
        "0024433300",
        "0233332230",
        "0230150230",
        "0012222100",
        "0001211000",
        "0000600000",
        "0000700070",
        "0000060770",
        "0660067600",
        "0077660000",
        "0000600000",
        "0000600000",
        "0006000000",
    ],
    // Solstice
    [
        "0000000000",
        "0000000000",
        "0005050000",
        "0054344500",
        "0542123400",
        "0031214350",
        "0542123400",
        "0034345000",
        "0050440000",
        "0000600000",
        "0000600770",
        "7700677600",
        "0677676000",
        "0000600000",
        "0000600000",
        "0000600000",
    ],
    // Wisteria
    [
        "1322121312",
        "2121322121",
        "5410156024",
        "6541256065",
        "5600454056",
        "4500560045",
        "6004670006",
        "7005600005",
        "0004500007",
        "0006000000",
        "0007000000",
        "0000000000",
        "0200000020",
        "1320000213",
        "2113202312",
        "1211121121",
    ],
    // Lotus
    [
        "0000000000",
        "0000000000",
        "0000000300",
        "0000000000",
        "0000660000",
        "0066556600",
        "0055665500",
        "0656775650",
        "0055555500",
        "1224444221",
        "2332222332",
        "1111551111",
        "0015775100",
        "0101441010",
        "0000110000",
        "0000000000",
    ],
    // Bells
    [
        "0000000000",
        "0000000000",
        "0000343000",
        "0003000300",
        "0030300700",
        "0030706760",
        "0306760500",
        "0370500000",
        "0366000002",
        "0350000023",
        "0030000232",
        "2030002320",
        "3203023200",
        "0323232000",
        "0033200000",
        "0003000000",
    ],
    // Hanami
    [
        "3554465111",
        "3345556411",
        "4534465111",
        "6533455100",
        "5453350000",
        "4300300770",
        "3000000770",
        "3005000000",
        "3000000002",
        "3000011022",
        "3000122222",
        "3302222111",
        "3301100071",
        "2332011170",
        "2233210701",
        "2223321111",
    ],
];
const PALETTES: [&[(u8, u32)]; 12] = [
    &[
        (b'p', 0xf3bbc7),
        (b'k', 0x513a3c),
        (b'f', 0xffeed4),
        (b'b', 0xe2af7d),
        (b'c', 0xf39797),
        (b'd', 0x704744),
        (b'r', 0xe85279),
        (b's', 0xda929e),
    ],
    &[
        (b'a', 0x6daacf),
        (b'o', 0xf58119),
        (b'r', 0xb73b14),
        (b'y', 0xffb13d),
        (b'k', 0x381e16),
        (b'w', 0xfff5dc),
    ],
    &[
        (b'k', 0x101014),
        (b'w', 0xfffcf0),
        (b'g', 0xb7b5b3),
        (b'x', 0xe0ded3),
        (b'm', 0x787777),
    ],
    &[
        (b'0', 0x19142f),
        (b'1', 0x43277b),
        (b'2', 0xffedff),
        (b'3', 0x9b69e6),
        (b'4', 0xd1afff),
        (b'5', 0x6844a6),
        (b'6', 0x392659),
        (b'7', 0x1e1837),
    ],
    &[
        (b'0', 0x170e22),
        (b'1', 0x67203d),
        (b'2', 0xdb4937),
        (b'3', 0xffcc68),
        (b'4', 0xf0783d),
        (b'5', 0x26162a),
        (b'6', 0x823345),
    ],
    &[
        (b'0', 0x0e1737),
        (b'1', 0x192f60),
        (b'2', 0xfff5ca),
        (b'3', 0x4699bd),
        (b'4', 0x0b1930),
        (b'5', 0x236b9f),
        (b'6', 0x143964),
    ],
    &[
        (b'0', 0x120f1b),
        (b'1', 0x651e35),
        (b'2', 0xb5273f),
        (b'3', 0xf4444a),
        (b'4', 0xff8673),
        (b'5', 0xffce70),
        (b'6', 0x42614e),
        (b'7', 0x79a570),
    ],
    &[
        (b'0', 0x151f42),
        (b'1', 0x783c26),
        (b'2', 0xcd631e),
        (b'3', 0xf69a20),
        (b'4', 0xffcd39),
        (b'5', 0xfff69a),
        (b'6', 0x438962),
        (b'7', 0x9ac857),
    ],
    &[
        (b'0', 0x18152c),
        (b'1', 0x35473d),
        (b'2', 0x66956b),
        (b'3', 0x9eca87),
        (b'4', 0x56377e),
        (b'5', 0x8c59ce),
        (b'6', 0xbd91fa),
        (b'7', 0xf4d9ff),
    ],
    &[
        (b'0', 0x091b32),
        (b'1', 0x12425c),
        (b'2', 0x206b77),
        (b'3', 0x57b8b2),
        (b'4', 0xa43d88),
        (b'5', 0xe666a2),
        (b'6', 0xffb3cf),
        (b'7', 0xffef9c),
    ],
    &[
        (b'0', 0x103631),
        (b'1', 0x245349),
        (b'2', 0x44875b),
        (b'3', 0x86b970),
        (b'4', 0xbede97),
        (b'5', 0x93bdad),
        (b'6', 0xd4e7d4),
        (b'7', 0xfffcde),
    ],
    &[
        (b'0', 0xffd0af),
        (b'1', 0xeaa4ac),
        (b'2', 0x855483),
        (b'3', 0x432744),
        (b'4', 0xc94778),
        (b'5', 0xff83ac),
        (b'6', 0xffcfda),
        (b'7', 0xfff1cc),
    ],
];

mod collection;
mod afterhours;
pub const COUNT: usize = 32;
pub const WIDTH: usize = 20;
pub const HEIGHT: usize = 32;
const FRAME: usize = WIDTH * HEIGHT * 4;
const ILLUSTRATIONS: &[u8; FRAME * 64 * 3] = include_bytes!(concat!(env!("OUT_DIR"), "/wardrobe.rgba"));
pub fn texture(index: usize, seconds: f32) -> Vec<u8> {
    if index >= COUNT { return vec![0; FRAME]; }
    if (24..COUNT).contains(&index) {return afterhours::texture(index-24,seconds);}
    if (FACES.len()..24).contains(&index) {
        return collection::texture(index - FACES.len(), seconds);
    }
    if index < 3 {
        let at = (index * 64 + (seconds.rem_euclid(8.) * 8.) as usize % 64) * FRAME;
        return ILLUSTRATIONS[at..at + FRAME].to_vec();
    }
    // Preserve the palettes and clean up stair steps along curved silhouettes.
    let src = original(index, seconds);
    let at = |x: i32, y: i32| {
        let i = (y.clamp(0, 15) * 10 + x.clamp(0, 9)) as usize * 4;
        <[u8; 4]>::try_from(&src[i..i + 4]).unwrap()
    };
    let mut out = vec![0u8; FRAME];
    for y in 0..16 {
        for x in 0..10 {
            let (b, d, e, f, h) = (
                at(x, y - 1),
                at(x - 1, y),
                at(x, y),
                at(x + 1, y),
                at(x, y + 1),
            );
            let q = if b != h && d != f {
                [
                    if d == b { d } else { e },
                    if b == f { f } else { e },
                    if d == h { d } else { e },
                    if h == f { f } else { e },
                ]
            } else {
                [e; 4]
            };
            for (n, mut color) in q.into_iter().enumerate() {
                let i = ((2 * y as usize + n / 2) * WIDTH + 2 * x as usize + n % 2) * 4;
                if n < 2 && b != e && color == e {
                    for channel in &mut color[..3] {
                        *channel = channel.saturating_add(9);
                    }
                }
                out[i..i + 4].copy_from_slice(&color);
            }
        }
    }
    out
}
fn original(index: usize, seconds: f32) -> Vec<u8> {
    let mut out = vec![255; 10 * 16 * 4];
    let mut paint = |x: usize, y: usize, color: u32| {
        let at = (y * 10 + x) * 4;
        out[at..at + 3].copy_from_slice(&color.to_be_bytes()[1..]);
    };
    for (y, line) in FACES[index].iter().enumerate() {
        for (x, code) in line.bytes().enumerate() {
            let color = PALETTES[index].iter().find(|p| p.0 == code).unwrap().1;
            paint(x, y, color);
        }
    }
    let frame = (seconds.rem_euclid(8.) * 8.) as usize;
    let glint = [
        0x675884, 0x9483bc, 0xcac1dd, 0xfffcf0, 0xcac1dd, 0x9483bc, 0x675884, 0x675884,
    ][frame / 2 % 8];
    match index {
        0 => {
            if matches!(frame, 17 | 18 | 46 | 47) {
                for x in [3, 6] {
                    paint(x, 7, 0xb78064);
                }
            }
            if frame / 6 % 2 == 1 {
                paint(1, 10, 0xf3bbc7);
                paint(1, 12, 0xe2af7d);
            }
            paint(
                8,
                3,
                if frame / 6 % 2 == 0 {
                    0xf66b88
                } else {
                    0xff91a3
                },
            );
        }
        1 => {
            let y = 5 - (frame / 3 % 6);
            paint(8, y, 0xd7faff);
            paint(2, (y + 2) % 5, 0xa7d7e2);
            if frame / 5 % 2 == 1 {
                paint(1, 12, 0x6daacf);
                paint(1, 11, 0xf58119);
            }
        }
        2 => {
            paint(7, 2, glint);
            paint(1, 8, if frame % 16 < 4 { 0xdad7d0 } else { 0x514f53 });
        }
        3 => {
            paint(2, 2, glint);
            paint(8, 4, glint);
        }
        4 => {
            paint(4 + frame / 6 % 2, 13, 0xffe684);
            paint(
                1,
                10,
                if frame / 4 % 2 == 0 {
                    0xffcc68
                } else {
                    0xec6632
                },
            );
        }
        6 => {
            // a red petal tumbles away
            let k = frame / 4 % 8;
            paint([8, 8, 7, 7, 8, 8, 7, 7][k], 7 + k, 0xf4444a);
        }
        7 => {
            let k = frame / 4 % 4;
            paint([8, 9, 8, 7][k], [2, 3, 4, 3][k], 0xffed91);
        }
        8 => {
            let k = frame / 6 % 8;
            paint([6, 7, 7, 6, 6, 5, 6, 7][k], 5 + k, 0xc99dff);
        }
        9 => {
            let k = frame / 4 % 4;
            paint(3 + k, 13, 0xffacda);
            paint(2 + k, 2, 0x72d9c8);
        }
        10 => {
            let k = frame / 4 % 4;
            paint(6 + k % 2, 7 + k, 0xbede97);
        }
        11 => {
            let k = frame / 4 % 8;
            paint([6, 5, 4, 4, 5, 6, 5, 4][k], 4 + k, 0xff83ac);
        }
        _ => {
            paint(3, 2, glint);
            paint(4 + frame / 4 % 3, 12, 0xa2deec);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn faces_are_double_density_and_loop() {
        for face in &super::FACES {
            assert!(face.iter().all(|l| l.len() == 10));
        }
        for i in 0..super::COUNT {
            let original = super::texture(i, 0.);
            assert_eq!(original.len(), 2560);
            assert_eq!(original, super::texture(i, 8.));
            assert_ne!(original, super::texture(i, 1.));
        }
    }
}
