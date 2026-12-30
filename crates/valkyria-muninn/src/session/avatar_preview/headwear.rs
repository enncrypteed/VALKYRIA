//! Original wearable voxels. Coordinates are relative to the center of the
//! player's head, in skin pixels. The outer skin layer extends to +/-4.5.
use valkyria_ui::overlay_ui::wardrobe::Item;

pub(super) fn boxes(item: Item, t: f32, mut emit: impl FnMut([f32; 3], [f32; 3], [u8; 3])) {
    use Item::*;
    // Use mirrored pairs on the sides but keep the pixel highlights asymmetric.
    let mut block = |x: f32, y: f32, z: f32, w: f32, h: f32, d: f32, rgb: u32| {
        let [_, r, g, b] = rgb.to_be_bytes();
        emit([x, y, z], [x + w, y + h, z + d], [r, g, b]);
    };
    let gold = 0xffc143;
    let light = 0xffeea2;
    let bronze = 0x9d4826;
    let ink = 0x221b39;
    match item {
        Crown => {
            // A stepped velvet cap within the circlet. Every side has its own setting.
            let wine = 0x5c123d;
            let ruby = 0xb41f49;
            let glint = 0xffeb9c;
            for (y, r, h, c) in [
                (4.25, 4.52, 1.4, wine),
                (5.65, 4.22, 0.73, ruby),
                (6.38, 3.55, 0.55, 0x96123e),
                (6.93, 2.4, 0.41, 0x680e37),
            ] {
                block(-r, y, -r, 2. * r, h, 2. * r, c);
            }
            for sign in [-1., 1.] {
                for (y, h, r, d, c) in [
                    (2.96, 0.26, 4.81, 0.55, 0x63302d),
                    (3.22, 0.25, 4.85, 0.58, glint),
                    (3.47, 1.12, 4.74, 0.47, bronze),
                    (4.59, 0.29, 4.85, 0.56, gold),
                    (4.88, 0.17, 4.84, 0.50, glint),
                ] {
                    block(-r - d / 2., y, r * sign - d / 2., 2. * r + d, h, d, c);
                    block(r * sign - d / 2., y, -r + d / 2., d, h, 2. * r - d, c);
                }
                // Golden arches step inward to the apex.
                for (r, y, h, w) in [
                    (4.56, 4.92, 1.39, 0.57),
                    (4.13, 6.31, 0.53, 0.77),
                    (3.36, 6.84, 0.49, 1.16),
                    (1.85, 7.33, 0.29, 2.15),
                ] {
                    block(-0.41, y, sign * r - w / 2., 0.82, h, w, gold);
                    block(sign * r - w / 2., y, -0.41, w, h, 0.82, gold);
                    block(
                        -0.18,
                        y + 0.07,
                        sign * (r + w / 2.) - 0.05,
                        0.36,
                        h * 0.68,
                        0.11,
                        glint,
                    );
                    block(
                        sign * (r + w / 2.) - 0.05,
                        y + 0.07,
                        -0.18,
                        0.11,
                        h * 0.68,
                        0.36,
                        glint,
                    );
                }
                for x in [-4.56_f32, -2.36, 2.36, 4.56] {
                    let h = if x.abs() > 3. { 1.38 } else { 0.78 };
                    block(x - 0.43, 5.05, sign * 4.55 - 0.4, 0.86, h, 0.8, gold);
                    block(
                        x - 0.22,
                        5.05 + h,
                        sign * 4.55 - 0.23,
                        0.44,
                        0.36,
                        0.46,
                        glint,
                    );
                    if x.abs() < 3. {
                        block(sign * 4.55 - 0.4, 5.05, x - 0.43, 0.8, h, 0.86, gold);
                        block(
                            sign * 4.55 - 0.23,
                            5.05 + h,
                            x - 0.22,
                            0.46,
                            0.36,
                            0.44,
                            glint,
                        );
                    }
                }
                // The bezel and facets sit proud of the engraved band.
                for (w, h, d, z, c) in [
                    (2.28, 1.34, 0.32, 5.13, bronze),
                    (1.68, 1.95, 0.32, 5.19, gold),
                    (1.24, 1.57, 0.26, 5.44, 0x083b56),
                    (0.85, 1.54, 0.19, 5.63, 0x028c93),
                    (1.42, 0.89, 0.16, 5.7, 0x2fe3c0),
                    (0.5, 0.56, 0.11, 5.86, 0xb7fff2),
                ] {
                    block(-w / 2., 4.18 - h / 2., sign * z - d / 2., w, h, d, c);
                }
            }
            block(-0.91, 7.34, -0.91, 1.82, 0.43, 1.82, bronze);
            block(-0.69, 7.77, -0.69, 1.38, 0.32, 1.38, glint);
            block(-0.55, 8.09, -0.55, 1.10, 0.93, 1.1, 0x068888);
            block(-0.32, 8.19, 0.54, 0.49, 0.53, 0.12, 0x78ffe6);
            block(-0.25, 9.02, -0.25, 0.5, 0.28, 0.5, gold);
        }
        FoxEars => {
            for s in [-1., 1.] {
                // Dark ear tips and stepped orange silhouette with cream tufts.
                for (i, (x, w, c)) in [
                    (2.65, 3.9, 0xa63d27),
                    (2.85, 3.5, 0xda5024),
                    (3.15, 2.9, 0xf77d30),
                    (3.45, 2.3, 0xff9a41),
                    (3.75, 1.7, 0x482337),
                    (4.05, 1.1, ink),
                ]
                .into_iter()
                .enumerate()
                {
                    let z = 0.25 - i as f32 * 0.13;
                    block(
                        s * x - w / 2.,
                        4.22 + i as f32 * 0.76,
                        z,
                        w,
                        0.76,
                        1.95 - i as f32 * 0.18,
                        c,
                    );
                }
                for i in 0..4 {
                    let f = i as f32;
                    let w = 2.35 - 0.54 * f;
                    block(
                        s * (2.55 + f * 0.32) - w / 2.,
                        4.38 + f * 0.76,
                        1.88 - f * 0.31,
                        w,
                        0.76,
                        0.45,
                        [0xffe6c6, 0xffc6ae, 0xf3938e, 0xb64c5d][i],
                    );
                }
                block(1.7 * s - 0.36, 4.35, 2.33, 0.72, 1.28, 0.31, 0xfff5e4);
            }
        }
        Sprout => {
            block(-1.45, 4.28, -1., 2.9, 0.6, 2., 0x553532);
            block(-0.95, 4.88, -0.65, 1.9, 0.43, 1.3, 0x92603e);
            block(-0.35, 5.31, -0.34, 0.7, 2.22, 0.68, 0x266047);
            block(-0.25, 5.31, 0.34, 0.31, 2.18, 0.15, 0x9bc94c);
            for s in [-1., 1.] {
                let y = if s > 0. { 6.86 } else { 6.07 };
                for (i, (rise, h)) in [
                    (0., 1.2),
                    (0.15, 1.86),
                    (0.65, 1.95),
                    (1.2, 1.4),
                    (1.94, 0.66),
                ]
                .into_iter()
                .enumerate()
                {
                    let x = (0.7 + i as f32 * 0.7) * s - 0.35;
                    let rise =
                        rise + i as f32 * 0.085 * (t * 1.93 + s * 0.52 - i as f32 * 0.17).sin();
                    block(x, y + rise, -0.64, 0.7, h, 1.28, 0x1e6e55);
                    block(
                        x,
                        y + rise + 0.38,
                        0.64,
                        0.7,
                        h - 0.2,
                        0.16,
                        if i == 4 { 0xdaf975 } else { 0x73c647 },
                    );
                    if i == 1 || i == 2 {
                        block(x, y + rise + h - 0.32, 0.8, 0.7, 0.44, 0.09, 0xc3ee64);
                    }
                }
            }
            block(0.54, 4.49, 0.65, 0.84, 0.82, 0.62, 0xd54745);
            block(0.54, 4.97, 1.27, 0.34, 0.34, 0.09, 0xffc580);
        }
        Headphones => {
            for i in -4..=4 {
                block(
                    i as f32 * 0.77 - 0.23,
                    5.15,
                    1.22,
                    0.46,
                    0.16,
                    0.09,
                    0x939bb7,
                );
            }
            let rubber = 0x111424;
            let steel = 0x666983;
            let rim = 0xc6cedb;
            block(-4.22, 4.53, -1.05, 8.44, 0.48, 2.1, rubber);
            block(-3.87, 5.01, -1.23, 7.74, 0.56, 2.46, 0x34374b);
            block(-3.59, 5.57, -0.83, 7.18, 0.16, 1.66, steel);
            for s in [-1., 1.] {
                let mut side =
                    |x: f32, y, z, w: f32, h, d, c| block(s * x - w / 2., y, z, w, h, d, c);
                side(4.09, 4.66, -1.22, 0.76, 0.73, 2.44, 0x474a69);
                side(4.58, 4.04, -1.14, 0.78, 1.04, 2.28, 0x2f334d);
                side(4.91, 2.71, -0.85, 0.62, 1.85, 1.7, rubber);
                side(5.22, 2.79, -0.56, 0.24, 1.61, 1.12, steel);
                for y in [3., 3.43, 3.86] {
                    side(5.37, y, -0.39, 0.08, 0.13, 0.78, rim);
                }
                side(5.22, 1.7, -1.14, 0.94, 1.19, 2.28, 0x282e46);
                side(5.69, 2.09, -0.53, 0.19, 0.42, 1.06, 0x37edfa);
                // Stacked chamfered ear pads with a milled metal rim.
                for (x, w, r, c) in [
                    (4.89, 1.19, 2.22, rubber),
                    (5.52, 0.32, 2.30, steel),
                    (5.97, 0.64, 2.24, 0x34314e),
                    (6.34, 0.22, 2.08, 0x956ce2),
                    (6.49, 0.2, 1.94, rubber),
                ] {
                    side(x, -r, -r + 0.65, w, r * 2., r * 2. - 1.30, c);
                    for z in [0.325 - r, r - 0.325] {
                        side(x, -r + 0.65, z - 0.325, w, r * 2. - 1.3, 0.65, c);
                    }
                }
                for (i, c) in [0x43fafa, 0x68b4ff, 0xa27bff, 0xda88ff]
                    .into_iter()
                    .enumerate()
                {
                    side(5.93, 0.71 - i as f32 * 0.5, 2.23, 0.36, 0.38, 0.14, c);
                }
                side(4.78, 3.35, 0.84, 0.49, 0.59, 0.12, rim);
                side(5.91, -2.4, -0.68, 0.37, 0.16, 0.68, 0x101324);
            }
            // Jointed boom, tiny status LED and a perforated windscreen.
            block(-5.84, -1.57, 2.14, 0.68, 0.66, 0.54, steel);
            block(-5.69, -1.45, 2.68, 0.35, 0.36, 0.87, rubber);
            block(-5.69, -2.04, 3.22, 0.35, 0.6, 0.33, rubber);
            block(-5.69, -2.34, 3.22, 0.35, 0.33, 1.94, rubber);
            block(-5.61, -2.99, 5.02, 0.53, 0.98, 0.52, steel);
            block(-5.08, -3.03, 5.16, 2.33, 0.32, 0.31, rubber);
            block(-2.87, -3.36, 4.88, 1.52, 0.93, 0.85, 0x27293f);
            block(-1.59, -3.19, 5.74, 0.22, 0.44, 0.07, 0x37edfa);
            for i in 0..3 {
                block(
                    -2.73 + i as f32 * 0.32,
                    -3.18,
                    5.73,
                    0.15,
                    0.48,
                    0.08,
                    0x0b1021,
                );
            }
        }
        Antlers => {
            for s in [-1., 1.] {
                let mut branch =
                    |x: f32, y, z, w: f32, h, c| block(s * x - w / 2., y, z, w, h, 0.96, c);
                branch(3.43, 4.12, -0.61, 1.12, 1.47, 0x553139);
                branch(4.48, 5., -0.73, 1.36, 1.16, 0x82423a);
                branch(5.55, 5.58, -0.95, 1.19, 1.28, 0xac6343);
                branch(6.47, 6.11, -1.05, 1., 1.64, 0xd18c53);
                branch(7.17, 7.15, -1.12, 0.77, 1.2, 0xf2bd78);
                branch(7.17, 8.35, -1.12, 0.77, 0.6, light);
                branch(4.41, 6.16, -0.68, 0.88, 2.51, 0xe29d5e);
                branch(4.41, 8.67, -0.68, 0.88, 0.68, light);
                branch(3.72, 7.35, -0.56, 0.66, 0.78, 0xf7cd89);
                branch(5.68, 6.86, -0.81, 0.65, 0.9, 0xedb66b);
                branch(5.68, 7.76, -0.81, 0.65, 0.45, light);
                branch(2.94, 5.12, -0.44, 0.71, 1.31, 0xc58651);
                branch(2.94, 6.43, -0.44, 0.71, 0.5, light);
                branch(3.53, 4.26, 0.38, 2.64, 0.72, 0x1e6a51);
                branch(4.46, 4.98, 0.42, 1.72, 0.61, 0x67a453);
                branch(3.19, 4.42, 1.34, 0.97, 0.97, 0xc63b47);
            }
        }
        Wizard => {
            for i in -5..=5 {
                block(
                    i as f32 * 0.7 - 0.16,
                    4.12,
                    5.95,
                    0.32,
                    0.11,
                    0.07,
                    0x9480c7,
                );
            }
            // Midnight felt, bent tip, a square brass clasp and a star pin.
            block(-5.25, 3.87, -5.24, 10.5, 0.64, 10.48, ink);
            for s in [-1., 1.] {
                block(-4.2, 3.87, 5.6 * s - 0.36, 8.4, 0.64, 0.72, 0x483270);
                block(s * 5.86 - 0.61, 3.87, -4.21, 1.22, 0.64, 8.42, 0x483270);
            }
            block(-4.37, 4.51, -4.37, 8.74, 0.45, 8.74, 0x503481);
            block(-3.86, 4.96, -3.86, 7.72, 1.1, 7.72, 0x773548);
            block(-3.86, 5.81, -3.9, 7.72, 0.25, 0.1, 0xc55757);
            block(-1.22, 4.76, 3.98, 2.44, 1.68, 0.47, gold);
            block(-0.77, 5.11, 4.45, 1.54, 0.98, 0.2, 0x492c43);
            block(-0.18, 5.4, 4.65, 1.29, 0.33, 0.1, light);
            for (x, y, w, c) in [
                (0., 6.06, 6.1, 0x38265d),
                (-0.26, 6.96, 4.73, 0x543583),
                (-0.87, 7.86, 3.53, 0x71439a),
                (-1.86, 8.76, 2.84, 0x583682),
            ] {
                block(x - w / 2., y, -w / 2., w, 0.9, w, c);
            }
            block(-4.04, 8.35, -0.74, 0.8, 1.31, 1.48, 0x403069);
            block(-4.95, 7.83, -0.5, 0.96, 1.04, 1., 0x72549f);
            block(-4.95, 7.37, -0.5, 0.96, 0.46, 1., gold);
            block(1.48, 6.24, 3.05, 0.48, 1.64, 0.27, light);
            block(0.94, 6.82, 3.32, 1.56, 0.48, 0.15, gold);
        }
        Axolotl => {
            let cheek = 0xff849e;
            let pink = 0xffb6bc;
            block(-2.12, 4.32, -3.04, 4.24, 1.76, 3.81, cheek);
            block(-0.75, 4.33, -4.11, 1.5, 1.68, 1.07, pink);
            block(-0.32, 6.01, -4.11, 0.64, 0.66, 2.7, 0xec668b);
            block(-2.88, 4.69, 0.19, 5.76, 2.65, 3.19, pink);
            block(-2.37, 7.34, 0.53, 4.74, 0.35, 2.64, 0xffd5c8);
            block(-1.72, 4.38, 2.35, 3.44, 0.6, 1.12, 0xffe6d3);
            block(-0.43, 5.32, 3.38, 0.86, 0.34, 0.11, 0xa43d64);
            for s in [-1., 1.] {
                block(s * 1.93 - 0.46, 4.15, 3.16, 0.92, 0.81, 1.05, cheek);
                block(s * 1.93 - 0.46, 5.94, 3.38, 0.92, 0.94, 0.18, ink);
                block(s * 1.93 - 0.32, 6.51, 3.56, 0.31, 0.31, 0.08, 0xfffdf3);
                block(s * 2.15 - 0.48, 5.36, 3.38, 0.96, 0.33, 0.12, 0xff668a);
                block(s * 3.13 - 0.25, 5.26, 1.58, 0.5, 1.66, 0.68, 0xb9386b);
                for i in 0..3 {
                    let f = i as f32 - 1.;
                    block(
                        s * 3.6 - 0.55,
                        5.78 + f * 0.84,
                        1.68,
                        1.1,
                        0.59,
                        0.78,
                        0xd84479,
                    );
                    block(
                        s * 4.29 - 0.41,
                        5.78 + f * 1.22,
                        1.68,
                        0.82,
                        0.59,
                        0.78,
                        0xff537e,
                    );
                    block(
                        s * 4.62 - 0.24,
                        5.78 + f * 1.22,
                        2.46,
                        0.48,
                        0.59,
                        0.13,
                        cheek,
                    );
                }
            }
        }
        PearlBow | Ribbon | NoirBow => {
            let [ink, mid, bright, shine] = match item {
                PearlBow => [0x9898ae, 0xcacbdd, 0xf1f1fc, 0xffffff],
                Ribbon => [0xa44364, 0xd46e92, 0xffaaca, 0xffd9ec],
                _ => [0x08090c, 0x171820, 0x292a37, 0x454954],
            };
            for s in [-1., 1.] {
                for i in 0..4 {
                    let h = 1.48 + i as f32 * 0.57;
                    let x = (0.96 + i as f32 * 0.87) * s;
                    block(x - 0.47, 1.6 - h / 2., -5.22, 0.94, h, 0.92, mid);
                    block(x - 0.47, 1.59 - h / 2., -5.52, 0.94, h * 0.51, 0.36, bright);
                    block(
                        x - 0.47,
                        1.59 + h / 2. - 0.3,
                        -5.43,
                        0.94,
                        0.32,
                        0.44,
                        shine,
                    );
                    block(x - 0.47, 1.58, -5.58, 0.94, 0.25, 0.41, ink);
                }
                block(s * 3.91 - 0.16, 0.33, -5.64, 0.32, 2.61, 0.65, ink);
                for i in 0..8 {
                    let k = i as f32;
                    let x = s * (1. + k * 0.26 + 0.052 * k * (t * 2.2 - k * 0.46 + s * 0.48).sin());
                    let z = -5.15 - k * 0.11 - 0.032 * k * (t * 2.2 - k * 0.46).cos();
                    block(x - 0.75, 0.9 - k * 0.99, z, 1.5, 1.04, 0.46, bright);
                    block(x - 0.76, 0.9 - k * 0.99, z - 0.05, 0.3, 1.04, 0.22, mid);
                }
            }
            block(-1., 0.52, -5.94, 2., 2.15, 1.49, mid);
            block(-0.74, 0.77, -6.04, 1.49, 1.79, 0.27, bright);
            block(-0.66, 2.23, -6.11, 1.25, 0.31, 0.2, shine);
        }
        LoveSpecs => {
            for x in [-3.93, 1.15] {
                block(x, 0.46, 5.01, 0.32, 0.29, 0.12, 0xffffff);
            }
            block(-0.9, 0.08, 4.55, 1.8, 0.38, 0.32, 0xffbad4);
            for s in [-1., 1.] {
                block(s * 4.62 - 0.21, 0.1, -0.5, 0.43, 0.45, 5.43, 0xf79dbd);
                for (j, row) in [
                    ".##.##.", "#++#++#", "#o...+#", "#+....#", ".#...#.", "..#+#..", "...#...",
                ]
                .iter()
                .enumerate()
                {
                    for (i, c) in row.bytes().enumerate() {
                        if c == b'.' {
                            continue;
                        }
                        let color = match c {
                            b'#' => 0xff9fca,
                            b'o' => 0xffffff,
                            _ => 0xffdae7,
                        };
                        if c == b'#' {
                            block(
                                s * 2.54 + (i as f32 - 3.5) * 0.63,
                                1.38 - j as f32 * 0.59,
                                4.52,
                                0.63,
                                0.62,
                                0.33,
                                0xbc567d,
                            );
                        }
                        block(
                            s * 2.54 + (i as f32 - 3.5) * 0.63,
                            1.49 - j as f32 * 0.59,
                            4.62,
                            0.63,
                            0.59,
                            0.41,
                            color,
                        );
                    }
                }
            }
        }
        Egg => {
            for (i, w) in [2.4_f32, 3.8, 5.6, 6.1, 5.2, 3.7, 2.4]
                .into_iter()
                .enumerate()
            {
                block(
                    -w * 0.5 + (i as f32 * 1.1).sin() * 0.4,
                    4.44,
                    i as f32 * 0.8 - 2.8,
                    w,
                    0.32,
                    0.81,
                    0xffe6bc,
                );
                block(
                    -w * 0.5 + 0.12 + (i as f32 * 1.1).sin() * 0.4,
                    4.76,
                    i as f32 * 0.8 - 2.8,
                    w - 0.24,
                    0.13,
                    0.8,
                    0xfffcf4,
                );
            }
            block(-1.32, 4.89, -0.87, 2.6, 0.43, 2.15, 0xe68816);
            block(-0.94, 5.32, -0.68, 1.9, 0.37, 1.73, 0xffb612);
            block(-0.72, 5.69, -0.4, 1.41, 0.16, 1.14, 0xffdb37);
            block(-0.6, 5.85, 0.13, 0.49, 0.07, 0.45, 0xfffca8);
        }
        Battery => {
            let y = 6.4 + 0.16 * (t * 2.6).sin();
            let pulse = 0.5 + 0.5 * (t * 3.4).cos();
            let red = 0x99152a + (((100. * pulse) as u32) << 16);
            for x in [-0.88, 0.38, 1.64] {
                block(x - 0.31, y - 0.73, 0.21, 0.83, 1.46, 0.06, 0x353542);
            }
            block(-3.29, y - 1.42, -0.21, 6.25, 2.84, 0.42, 0x15141c);
            block(2.96, y - 0.6, -0.17, 0.58, 1.2, 0.34, 0xf5f2eb);
            for s in [-1., 1.] {
                block(-3.25, y + 1.23 * s - 0.18, -0.25, 6.15, 0.36, 0.5, 0xf2eeea);
                block(
                    -0.16 + 2.92 * s - 0.17,
                    y - 1.1,
                    -0.25,
                    0.34,
                    2.2,
                    0.5,
                    0xf2eeea,
                );
                block(-2.51, y - 0.79, s * 0.24 - 0.06, 0.74, 1.58, 0.12, red);
            }
        }
        Detour => {
            block(-3.5, 4.38, -3.5, 7., 0.46, 7., 0x222536);
            block(-3.32, 4.84, -3.32, 6.64, 0.2, 6.64, 0xe94e0b);
            for (i, c) in [
                0xf7630c, 0xff7720, 0xfff3dd, 0xededf2, 0xff6913, 0xff8334, 0xfffaf3, 0xf85512,
            ]
            .into_iter()
            .enumerate()
            {
                let r = 2.48 - i as f32 * 0.24;
                block(-r, 5.04 + i as f32 * 0.59, -r, 2. * r, 0.59, 2. * r, c);
            }
            for s in [-1., 1.] {
                for k in [-1., 1.] {
                    block(
                        s * 2.83 - 0.18,
                        5.03,
                        k * 2.83 - 0.18,
                        0.36,
                        0.07,
                        0.36,
                        0x484145,
                    );
                }
            }
            block(-0.42, 9.76, -0.42, 0.84, 0.03, 0.84, 0x612c21);
        }
        Shades => {
            for side in [-1., 1.] {
                for i in 0..3 {
                    block(
                        side * 4.73 - 0.07,
                        0.18,
                        2.13 + i as f32 * 0.44,
                        0.14,
                        0.31,
                        0.23,
                        0xbbbfcc,
                    );
                }
            }
            for x in [-4.24, 4.24] {
                block(x - 0.14, 0.17, 4.94, 0.28, 0.27, 0.08, 0xb7bdca);
            }
            block(-4.65, 0.1, 4.57, 9.3, 0.52, 0.38, 0x080910);
            for s in [-1., 1.] {
                block(s * 4.52 - 0.18, 0.1, -0.32, 0.36, 0.54, 5.02, 0x101018);
                for (i, w) in [3.84, 3.3, 2.73, 2.0].into_iter().enumerate() {
                    block(
                        s * 2.39 - w / 2.,
                        -0.4 - i as f32 * 0.52,
                        4.57,
                        w,
                        0.54,
                        0.43,
                        0x080910,
                    );
                }
                for (x, y) in [
                    (-1., 0.),
                    (-0.47, -0.54),
                    (0.06, -1.08),
                    (0.14, 0.),
                    (0.68, -0.54),
                ] {
                    block(
                        s * 2.39 + x - 0.25,
                        y - 0.41,
                        5.,
                        0.49,
                        0.52,
                        0.09,
                        0xffffff,
                    );
                }
            }
        }
        Sardine => {
            for i in 0..4 {
                block(
                    -0.2 + i as f32 * 0.39,
                    7.02,
                    -0.19,
                    0.4,
                    0.27 + i as f32 * 0.22,
                    0.38,
                    0xe9885d,
                );
            }
            block(-2.76, 4.46, -1.03, 5.15, 2.14, 2.06, 0x4c8795);
            block(-2.47, 6.6, -0.82, 4.31, 0.45, 1.64, 0x25516a);
            block(-2.95, 4.8, -0.86, 0.43, 1.42, 1.72, 0x80b5b4);
            block(2.39, 5.03, -0.45, 0.74, 1.09, 0.9, 0x396b80);
            for s in [-1., 1.] {
                block(3.13, 5.3 + 0.7 * s, -0.33, 1.04, 1.03, 0.66, 0xe28561);
                block(-2.76, 4.48, s * 1.04 - 0.07, 4.9, 0.62, 0.14, 0xc3e7d8);
                block(-2.26, 5.37, s * 1.06 - 0.12, 0.88, 0.85, 0.24, 0xf6f5dd);
                block(-2.18, 5.51, s * 1.19 - 0.05, 0.46, 0.5, 0.1, 0x131320);
                block(-1.14, 5.33, s * 1.08 - 0.07, 0.18, 1.02, 0.14, 0x26566c);
                block(-0.78, 5.13, s * 1.09 - 0.12, 1.4, 0.58, 0.24, 0xffb777);
            }
        }
        Loading => {
            let phase = t * 6.;
            for (i, [x, y]) in [
                [0., 2.],
                [1.44, 1.44],
                [2., 0.],
                [1.44, -1.44],
                [0., -2.],
                [-1.44, -1.44],
                [-2., 0.],
                [-1.44, 1.44],
            ]
            .iter()
            .enumerate()
            {
                let k = (phase.floor() as i32 - i as i32).rem_euclid(8) as usize;
                let ramp: [u32; 8] = [
                    0xffffff, 0xdfebff, 0xa5bed7, 0x7d93aa, 0x56697e, 0x3e4659, 0x303346, 0x222335,
                ];
                let from = ramp[k].to_be_bytes();
                let to = ramp[(k + 1) % 8].to_be_bytes();
                let c = u32::from_be_bytes(std::array::from_fn(|j| {
                    (from[j] as f32 * (1. - phase.fract()) + to[j] as f32 * phase.fract()) as u8
                }));
                let r = 0.34 + 0.22 * ((c & 255) as f32 / 255.);
                block(x - r, 7.28 + y - r, -0.37, 2. * r, 2. * r, 0.74, c);
            }
        }
        _ => {}
    }
}
