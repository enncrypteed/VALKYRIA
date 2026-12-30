// Shoulder-local pixel art. Each row is a slice of the right wing.
// The other side uses the same cloth hinge with a mirrored transform.
const FEATHER: &[&str] = &[
    "                   5",
    "                  54",
    "                 543",
    "                5443",
    "              55443  5",
    "            554443 54",
    "          55444335443",
    "        554443354443",
    "      554444335443  54",
    "     5444335344335543",
    "    5433354443354443",
    "    43354443354443  4",
    "     3544335444335443",
    "     243354443354443",
    "      335443354443",
    "      2443354433 43",
    "       23354433543",
    "       1244335443",
    "        2335443  3",
    "         24433543",
    "          233443",
    "           243  3",
    "           13343",
    "            233",
    "            13",
    "            1",
];
const ANGEL: &[&str] = &[
    "                 5",
    "                55",
    "               554",
    "              5543",
    "             5543",
    "            5543  5",
    "           5543 55",
    "          55433554",
    "         55433554",
    "        55433554  5",
    "       55433554355",
    "      554335543554",
    "     554335543554",
    "    354335543554 5",
    "    4433554355455",
    "     43554355443",
    "      443354435",
    "      23354354",
    "       232354",
    "        2233",
    "         13",
    "          2",
];
const NIGHT: &[&str] = &[
    "                     4",
    "                   543",
    "                55443",
    "              554433 4",
    "          55544333343",
    "       5544433322243",
    "      5433332222243  4",
    "     5432322221243344",
    "    5432221221233343",
    "    433211212233343",
    "     322121223343  3",
    "      221213343  33",
    "      321234332233",
    "       212333223",
    "       31232223  2",
    "        213222 22",
    "        21322122",
    "         122112",
    "          2112",
    "          111",
    "           1",
];
const DRAGON: &[&str] = &[
    "             5",
    "             54",
    "             543",
    "             1544",
    "           5544433",
    "          543322143",
    "         54332221143",
    "        543212222143",
    "        4322112222143",
    "       54322142222143",
    "       432221432222143",
    "      5432221432222143",
    "     54332221432222143",
    "    554322221432222143",
    "    443222214432221143",
    "     1322214432211143",
    "      13214432211 143",
    "       11443211    43",
    "        14311      43",
    "        143        3",
    "        14         3",
    "         3",
];
const BUTTERFLY: &[&str] = &[
    "                  111",
    "               111151",
    "             11514451",
    "           1151443311",
    "          11414333151",
    "         144133331331",
    "        1441333113351",
    "       1441331133331",
    "      14413113333151",
    "      1431133331131",
    "     14313331111351",
    "     1311111333311",
    "    111133333111",
    "    11111111111",
    "     11333311311",
    "     131133331331",
    "     1331133313351",
    "     1333113313331",
    "      133311313351",
    "      15333113131",
    "       1133311511",
    "        15111511",
    "         11111",
];
include!("wing_art.rs");

pub(super) fn wing_pixels(item: Item) -> &'static [u8] {
    use std::sync::OnceLock;
    static WINGS: [OnceLock<Vec<u8>>; ITEMS.len()] = [const { OnceLock::new() }; ITEMS.len()];
    WINGS[item as usize].get_or_init(|| {
        let (rows, palette): (&[&str], &[u32]) = match item {
            Aurora => (FEATHER, &[0x38236a, 0x5639ab, 0x8960d8, 0xc0adff, 0x88ebff]),
            Seraph => (ANGEL, &[0x805024, 0xc68a42, 0xe6c78a, 0xffedc4, 0xfffcf5]),
            Rose => (FEATHER, &[0x8f385a, 0xbc5774, 0xe982a5, 0xffbad4, 0xffedfa]),
            Raven => (NIGHT, &[0x100e23, 0x201c35, 0x39314d, 0x635781, 0xa18cd6]),
            Cinder => (DRAGON, &[0x260d21, 0x65182e, 0xb02a3c, 0xec4340, 0xff9866]),
            Monarch => (
                BUTTERFLY,
                &[0x241527, 0xbd4c16, 0xfc791f, 0xffb13e, 0xfff1d2],
            ),
            Frostbite => (
                FROSTBITE_WING,
                &[
                    0x102554, 0x20498b, 0x3f86cf, 0x5bdff6, 0xd3ffff, 0xffffff, 0x779aec,
                ],
            ),
            Sunbird => (
                SUNBIRD_WING,
                &[
                    0x571233, 0xa52336, 0xef4229, 0xff8a12, 0xffd750, 0xfff7b5, 0xa23552,
                ],
            ),
            Mantis => (
                MANTIS_WING,
                &[
                    0x132839, 0x1b6557, 0x38a275, 0x84e870, 0xd6fc94, 0xf7ffcf, 0x77ded4,
                ],
            ),
            Voidfin => (
                VOIDFIN_WING,
                &[
                    0x100f33, 0x241650, 0x462899, 0x7955d7, 0xb680ff, 0xfce3ff, 0x3bd3ea,
                ],
            ),
            Honeycomb => (
                HONEYCOMB_WING,
                &[
                    0x361938, 0x71333b, 0xa54d21, 0xf99e23, 0xffd856, 0xfff1a4, 0xfffff2,
                ],
            ),
            Moonmoth => (
                MOONMOTH_WING,
                &[
                    0x221d46, 0x4c3a78, 0x7467aa, 0x90c6da, 0xc2f4d0, 0xfff4b3, 0xd8919a,
                ],
            ),
            Coral => (
                CORAL_WING,
                &[
                    0x481947, 0x943767, 0xd05468, 0xfb8274, 0xffb991, 0xffe9bb, 0x72e8e4,
                ],
            ),
            Thunder => (
                THUNDER_WING,
                &[
                    0x171736, 0x3a3764, 0x575793, 0x9182cf, 0xffd334, 0xfff792, 0xffffff,
                ],
            ),
            Evergreen => (
                EVERGREEN_WING,
                &[
                    0x132c3b, 0x18534e, 0x258453, 0x58b857, 0xa7e063, 0xf7e882, 0xb98637,
                ],
            ),
            Prism => (
                PRISM_WING,
                &[
                    0x25244e, 0x6249c7, 0x309ee5, 0x4af4da, 0xffffca, 0xff9889, 0xfa54ad,
                ],
            ),
            Batwing => (
                BATWING_WING,
                &[
                    0x32132c, 0x681e43, 0xb32941, 0xe44448, 0xff9754, 0xffea87, 0x9374b5,
                ],
            ),
            Sakura => (
                SAKURA_WING,
                &[
                    0x532446, 0x99405d, 0xc25a74, 0xec8aa4, 0xffbfca, 0xfff3ee, 0xffd362,
                ],
            ),
            _ => unreachable!(),
        };
        let mut pixels = vec![0; 24 * 32 * 4];
        let top = if item == Seraph {
            0
        } else if item == Raven {
            5
        } else if item == Cinder {
            2
        } else {
            (32 - rows.len()) / 2
        };
        for (y, line) in rows.iter().enumerate() {
            debug_assert!(line.len() <= 24);
            for (x, id) in line.bytes().enumerate() {
                if id == b' ' {
                    continue;
                }
                let color = palette[(id - b'1') as usize];
                let pos = ((y + top) * 24 + x) * 4;
                pixels[pos..pos + 4].copy_from_slice(&((color << 8) | 255).to_be_bytes());
            }
        }
        // Join each silhouette to the shoulder with a short two-tone hinge.
        let row = match item {
            Monarch => 16,
            Cinder => 15,
            _ => 13,
        };
        for y in row..row + 3 {
            for x in 2..10 {
                let pos = (y * 24 + x) * 4;
                if pixels[pos + 3] != 0 {
                    break;
                }
                let color = palette[if y == row {
                    3
                } else if y == row + 1 {
                    2
                } else {
                    1
                }];
                pixels[pos..pos + 4].copy_from_slice(&((color << 8) | 255).to_be_bytes());
            }
        }
        // Preserve the artist's pixel clusters. Light the exposed ridges and
        // shade the tucked edges once, when the shared texture is created.
        let source = pixels.clone();
        for (i, dst) in pixels.chunks_exact_mut(4).enumerate() {
            if dst[3] == 0 { continue; }
            let x = i % 24;
            let y = i / 24;
            let top = y == 0 || source[(i-24)*4+3] == 0;
            let underside = y == 31 || source[(i+24)*4+3] == 0;
            let rim = x == 23 || source[(i+1)*4+3] == 0;
            let edge = if top { 16. } else if rim { 8. } else { 0. };
            let gain = if underside && !top { 0.72 } else { 0.89 + x as f32 * 0.006 };
            let grey = (dst[0] as f32 + 2.*dst[1] as f32 + dst[2] as f32) * 0.25;
            for c in &mut dst[..3] {
                *c = ((0.86 * *c as f32 + 0.14 * grey) * gain + edge) as u8;
            }
        }
        pixels
    })
}
