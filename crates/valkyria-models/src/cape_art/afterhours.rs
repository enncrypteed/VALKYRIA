//! Monochrome insignia and small animated prints for the back of the player.
struct Print([u32; 640]);
impl Print {
    fn dot(&mut self, x: i32, y: i32, c: u32) {
        if (0..20).contains(&x) && (0..32).contains(&y) {
            self.0[(y * 20 + x) as usize] = c;
        }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        for j in y..y + h {
            for i in x..x + w {
                self.dot(i, j, c)
            }
        }
    }
    fn path(&mut self, points: &[(i32, i32)], c: u32) {
        for p in points.windows(2) {
            let (x, y) = p[0];
            let (dx, dy) = (p[1].0 - x, p[1].1 - y);
            let n = dx.abs().max(dy.abs()).max(1);
            for k in 0..=n {
                self.dot(
                    x + (dx as f32 * k as f32 / n as f32).round() as i32,
                    y + (dy as f32 * k as f32 / n as f32).round() as i32,
                    c,
                );
            }
        }
    }
    fn star(&mut self, x: i32, y: i32, c: u32) {
        self.rect(x - 1, y, 3, 1, c);
        self.rect(x, y - 1, 1, 3, c);
        self.dot(x, y, 0xffffff);
    }
}
pub(super) fn texture(index: usize, t: f32) -> Vec<u8> {
    let f = (t.rem_euclid(8.) * 8.) as i32;
    let mut p = Print([0x08080c; 640]);
    let white = 0xf5f3ed;
    let pewter = 0x9ca0ab;
    match index {
        0 => {
            // Pale blade with a dark bevel, a swept guard and two coils.
            p.rect(9, 3, 2, 7, pewter);
            for y in [4, 6, 8] {
                p.dot(9, y, white);
                p.dot(10, y, 0x3e3a43);
            }
            p.rect(8, 2, 4, 2, white);
            p.rect(9, 2, 2, 1, 0x494654);
            p.path(
                &[
                    (4, 12),
                    (5, 10),
                    (8, 10),
                    (10, 11),
                    (12, 10),
                    (14, 10),
                    (15, 12),
                ],
                white,
            );
            p.rect(9, 11, 2, 16, 0x787585);
            p.rect(9, 11, 1, 17, white);
            p.dot(9, 28, pewter);
            for y in [13, 19] {
                p.path(
                    &[
                        (8, y),
                        (6, y + 1),
                        (6, y + 2),
                        (12, y + 5),
                        (12, y + 6),
                        (11, y + 7),
                    ],
                    pewter,
                );
                p.path(&[(6, y + 1), (12, y + 4)], 0x0b0a10);
                p.path(&[(6, y + 2), (12, y + 5)], white);
            }
            p.path(&[(11, 13), (13, 12), (15, 13), (13, 14), (11, 14)], white);
            p.dot(13, 13, 0x09080b);
            p.star(9, 10 + (f * 3) % 17, 0xcacdd7);
        }
        1 | 2 => {
            let (bg, shade, ink) = if index == 1 {
                (0x070709, 0x95969f, 0xf5f5f6)
            } else {
                (0xf6f6f5, 0x85848a, 0x0b0b10)
            };
            p.0.fill(bg);
            // Each feather is one pixel wide at its tip. Leave negative
            // space between the halo and the two inner edges.
            for (j, row) in [
                "#.........",
                "##........",
                ".##.......",
                "#.##......",
                "##.##.....",
                ".#####....",
                "#.##+##...",
                ".#.##+##..",
                "..#####.#.",
                ".+.##+##.#",
                "...+#.####",
                "..+.+#+###",
                "....+.#.##",
                ".....+.###",
                "......+.#.",
                ".......##.",
                "......+.#.",
                ".......+..",
            ]
            .iter()
            .enumerate()
            {
                for (i, c) in row.bytes().enumerate() {
                    if c == b'.' {
                        continue;
                    }
                    let color = if c == b'#' { ink } else { shade };
                    p.dot(i as i32, 6 + j as i32, color);
                    p.dot(19 - i as i32, 6 + j as i32, color);
                }
            }
            p.rect(8, 10, 4, 1, shade);
            p.dot(7, 9, ink);
            p.dot(12, 9, ink);
            p.rect(8, 8, 4, 1, ink);
            p.dot(8 + f % 4, 8, bg);
            for i in 0..16 {
                p.dot((i * 7) % 20, 26 + (i * 3 + f / 3) % 6, shade);
            }
            for (x, y) in [(1, 3), (16, 4), (3, 21), (11, 24), (16, 19), (5, 25)] {
                p.dot(x, y, shade);
            }
        }
        3 => {
            for i in 0..136 {
                let k = i * 191 + 73;
                let x = (k * k % 997 + i * 11) % 20;
                let y = (k % 991 + i * i + f / (1 << (i % 3))) % 32;
                let c =
                    [0x141421, 0x333345, 0x6a677f, 0x8e8d9f, 0x242437, 0xbcc9da][(i % 6) as usize];
                p.dot(x, y, c);
            }
            for i in 0..3 {
                p.star((i * 7 + 3) % 20, (f / 2 + i * 11) % 32, 0x686380);
            }
        }
        4 => {
            p.0.fill(0x070e22);
            let flash = matches!(f % 32, 1 | 2 | 5 | 17);
            for i in 0..20 {
                p.dot(i, (i * 13) % 5, 0x314565);
                p.dot(19 - i, 31 - (i * 13) % 5, 0x314565);
            }
            for points in [
                &[(15, 2), (9, 11), (12, 12), (6, 18), (10, 18), (4, 29)][..],
                &[(9, 12), (5, 10), (4, 7), (1, 5)],
                &[(9, 19), (14, 20), (16, 24), (19, 25)],
                &[(11, 14), (15, 12), (17, 8)],
                &[(6, 18), (3, 17), (0, 21)],
            ] {
                for dx in [-2, -1, 1, 2, 0] {
                    let c = match dx {
                        0 => {
                            if flash {
                                0xffffff
                            } else {
                                0x75edff
                            }
                        }
                        -1 | 1 => 0x145dee,
                        _ => 0x0c2771,
                    };
                    let line: Vec<_> = points.iter().map(|(x, y)| (x + dx, *y)).collect();
                    p.path(&line, c);
                }
            }
            p.star(7 + (f / 3) % 6, 15, 0x96edff);
        }
        5 => {
            for y in 0i32..12 {
                for x in 0i32..12 {
                    let u = x.min(11 - x);
                    let v = y.min(11 - y);
                    if (u - 2).pow(2) + (v - 2).pow(2) <= 5 || ((u - v).abs() <= 1 && u >= 2) {
                        let c = if u == v { pewter } else { white };
                        p.dot(x + 4, y + 9, c);
                    }
                }
            }
            p.path(&[(10, 15), (10, 21), (8, 24), (7, 24)], white);
            p.rect(9, 14, 2, 2, 0x0c0d0f);
            p.star(14, 7, if f % 16 < 8 { pewter } else { 0x24242c });
        }
        6 => {
            p.0.fill(0xe4e1d7);
            let ink = 0x22212b;
            // One-page job application, with a rejection stamp and a signature.
            for (j, row) in [
                "###.###.##.",
                "..#.#.#.#.#",
                "..#.#.#.##.",
                "#.#.#.#.#.#",
                "###.###.##.",
            ]
            .iter()
            .enumerate()
            {
                for (i, c) in row.bytes().enumerate() {
                    if c == b'#' {
                        p.dot(4 + i as i32, 3 + j as i32, ink);
                    }
                }
            }
            p.rect(2, 9, 16, 1, ink);
            for (i, w) in [7, 15, 12, 16, 14, 9].into_iter().enumerate() {
                p.rect(2, 12 + i as i32 * 2, w, 1, 0x646363);
                if w > 8 {
                    p.dot(7, 12 + i as i32 * 2, 0xe4e1d7);
                }
            }
            p.path(
                &[(3, 28), (5, 25), (5, 28), (7, 26), (8, 28), (11, 27)],
                0x272d59,
            );
            let red = if f % 16 < 8 { 0xc72438 } else { 0x881a31 };
            p.path(&[(12, 24), (16, 28)], red);
            p.path(&[(12, 28), (16, 24)], red);
        }
        7 => {
            for (x, y, h, r) in [(3, 10, 12, 2), (10, 4, 24, 4), (16, 10, 12, 2)] {
                let cy = y + if h == 24 { 8 } else { 4 };
                p.rect(x, y, 1, h, pewter);
                p.rect(x - r, cy, r * 2 + 1, 1, white);
                p.dot(x, y, white);
                for dx in [-1, 1] {
                    p.dot(x + dx, cy - 1, white);
                    p.dot(x + dx, cy + 1, white);
                    p.dot(x + dx, y + 2, pewter);
                }
                p.dot(x, cy, 0x222230);
                p.dot(x, y + h, white);
            }
            p.star(10, 6 + (f * 2) % 21, 0xc1bdcc);
        }
        _ => unreachable!(),
    }
    p.0.into_iter()
        .flat_map(|c| ((c << 8) | 255).to_be_bytes())
        .collect()
}
