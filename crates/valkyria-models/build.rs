//! Original cape illustrations. Paths are authored in a 256 by 400 coordinate
//! space. Only the small details move; the cloth has its own simulation.
use std::f32::consts::TAU;
type Point = (f32, f32);
struct Paper {
    data: Vec<u32>,
    offset: Point,
    angle: f32,
}
impl Paper {
    fn new(bg: u32) -> Self {
        Self {
            data: vec![bg; 512 * 800],
            offset: (0., 0.),
            angle: 0.,
        }
    }
    fn fill(&mut self, ink: u32, vertices: &[Point]) {
        let (sn, cs) = self.angle.sin_cos();
        let mut line = Vec::with_capacity(vertices.len());
        let mut top = 800f32;
        let mut bottom = 0f32;
        for &(x, y) in vertices {
            let px = 2. * (cs * x - sn * y + self.offset.0);
            let py = 2. * (sn * x + cs * y + self.offset.1);
            line.push((px, py));
            top = top.min(py);
            bottom = bottom.max(py);
        }
        let mut cuts = Vec::with_capacity(8);
        for row in top.floor() as usize..(bottom.ceil() as usize).min(800) {
            let h = row as f32 + 0.5;
            cuts.clear();
            let mut a = *line.last().unwrap();
            for &b in &line {
                if (a.1 > h) != (b.1 > h) {
                    cuts.push(
                        (a.0 + (b.0 - a.0) * (h - a.1) / (b.1 - a.1))
                            .round()
                            .clamp(0., 512.) as usize,
                    );
                }
                a = b;
            }
            cuts.sort_unstable();
            for pair in cuts.chunks_exact(2) {
                self.data[row * 512 + pair[0]..row * 512 + pair[1]].fill(ink);
            }
        }
    }
    fn path(&mut self, ink: u32, start: Point, curves: &[[f32; 4]]) {
        let mut v = vec![start];
        let mut a = start;
        for &[x, y, u, w] in curves {
            for j in 1..=12 {
                let t = j as f32 / 12.;
                let r = 1. - t;
                v.push((
                    r * r * a.0 + 2. * r * t * x + t * t * u,
                    r * r * a.1 + 2. * r * t * y + t * t * w,
                ));
            }
            a = (u, w);
        }
        self.fill(ink, &v);
    }
    fn oval(&mut self, c: u32, x: f32, y: f32, w: f32, h: f32) {
        let points: [Point; 40] = std::array::from_fn(|i| {
            let (sn, cs) = (TAU * i as f32 / 40.).sin_cos();
            (x + w * cs, y + h * sn)
        });
        self.fill(c, &points);
    }
    fn finish(self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(256 * 400 * 4);
        for y in 0..400 {
            for x in 0..256 {
                let n = y * 1024 + x * 2;
                for k in [16, 8, 0] {
                    let channel = |i: usize| (self.data[i] >> k) & 255u32;
                    bytes.push(
                        ((channel(n) + channel(n + 1) + channel(n + 512) + channel(n + 513) + 2)
                            / 4) as u8,
                    );
                }
                bytes.push(255);
            }
        }
        bytes
    }
}
fn kitten(t: f32) -> Paper {
    let mut p = Paper::new(0xefbdc6);
    for j in -9..15 {
        let y = j as f32 * 32.;
        p.fill(
            0xf6ccd1,
            &[(0., y), (256., y - 184.), (256., y - 181.), (0., y + 3.)],
        );
    }
    let ink = 0x523b3a;
    let fur = 0xf5dfbe;
    let cream = 0xfff5e1;
    let patch = 0xd4a176;
    p.oval(0xd79ca9, 126., 305., 69., 7.);
    p.offset = (126., 197. + 1.8 * (t * 2.).sin());
    let tip = (t * 2.).sin() * 8.;
    // Curling striped tail, behind the haunch.
    for (col, r) in [(ink, 14.), (patch, 9.)] {
        p.path(
            col,
            (-39., 91. + r),
            &[
                [-96. - r, 80., -81. - r, 19. + tip],
                [-78., 2. + tip, -81. + r, 20. + tip],
                [-90. + r, 70., -39., 91. - r],
            ],
        );
    }
    p.oval(0x935e46, -81., 26. + tip, 9., 5.);
    p.oval(0x935e46, -80., 48. + tip * 0.6, 9., 5.);
    // Body, bib and front paws.
    p.path(
        ink,
        (-34., 16.),
        &[
            [-69., 49., -58., 86.],
            [-53., 111., -14., 104.],
            [13., 109., 41., 103.],
            [78., 92., 49., 36.],
            [40., 14., 31., 15.],
        ],
    );
    p.path(
        fur,
        (-31., 19.),
        &[
            [-64., 49., -53., 84.],
            [-49., 104., -16., 99.],
            [18., 103., 40., 98.],
            [71., 88., 44., 38.],
            [36., 18., 30., 18.],
        ],
    );
    p.oval(cream, 0., 64., 32., 32.);
    for sign in [-1., 1.] {
        let x = sign * 18.;
        p.oval(ink, x, 85., 16., 22.);
        p.oval(cream, x, 83., 12., 20.);
        p.oval(fur, x, 74., 13., 12.);
        p.oval(0xe4c3a5, x - 3., 101., 1.4, 2.4);
        p.oval(0xe4c3a5, x + 3., 101., 1.4, 2.4);
    }
    p.angle = -0.055 + 0.021 * t.sin();
    // Head silhouette and ears.
    p.path(
        ink,
        (-68., -32.),
        &[
            [-77., -106., -59., -99.],
            [-37., -93., -24., -76.],
            [0., -82., 26., -74.],
            [52., -101., 65., -95.],
            [78., -91., 69., -31.],
            [88., 9., 61., 29.],
            [42., 49., 0., 47.],
            [-53., 48., -70., 21.],
            [-84., 4., -68., -32.],
        ],
    );
    p.path(
        fur,
        (-63., -31.),
        &[
            [-71., -99., -58., -93.],
            [-38., -84., -26., -70.],
            [0., -77., 28., -68.],
            [53., -94., 62., -90.],
            [72., -86., 64., -30.],
            [80., 9., 57., 26.],
            [38., 43., 0., 42.],
            [-51., 43., -65., 18.],
            [-78., 2., -63., -31.],
        ],
    );
    p.path(
        patch,
        (-62., -31.),
        &[
            [-70., -99., -58., -93.],
            [-35., -80., -26., -70.],
            [-16., -72., -4., -72.],
            [-7., -17., -65., -9.],
        ],
    );
    p.path(
        0xf6a3a2,
        (-59., -46.),
        &[[-64., -87., -56., -81.], [-44., -74., -39., -65.]],
    );
    p.path(
        0xf6a3a2,
        (42., -62.),
        &[[66., -91., 59., -71.], [59., -65., 58., -47.]],
    );
    p.oval(cream, 4., 14., 32., 21.);
    for x in [-31., 31.] {
        let blink = (1. - (t * 2. + 0.5).sin().max(0.).powi(100)).max(0.12);
        p.oval(ink, x, -6., 7., 10. * blink);
        if blink > 0.6 {
            p.oval(0xffffff, x - 1., -10., 2.3, 2.5);
        }
        p.oval(0xf3a59b, x * 1.41, 7., 10., 5.);
    }
    p.oval(ink, 1., 5., 4.6, 3.);
    p.path(
        ink,
        (-11., 10.),
        &[
            [-4., 16., 1., 6.],
            [6., 16., 13., 10.],
            [10., 22., 1., 13.],
            [-8., 22., -11., 10.],
        ],
    );
    for sign in [-1., 1.] {
        for j in [0., 1.] {
            let y = 10. + j * 8.;
            p.fill(
                ink,
                &[
                    (sign * 53., y),
                    (sign * 83., y - 6. + j * 11.),
                    (sign * 54., y + 2.6),
                ],
            );
        }
    }
    // A small knotted ribbon.
    p.offset = (174., 141.);
    p.angle = 0.24;
    for sign in [-1., 1.] {
        for (c, r) in [(ink, 24.), (0xe87990, 20.)] {
            let x = r * sign;
            p.path(
                c,
                (0., -4.),
                &[[x * 1.3, -r * 1.18, x, 0.], [x * 1.2, r * 1.1, 0., 4.]],
            );
        }
        p.oval(0xffc0c6, sign * 14., -4., 3., 2.);
    }
    p.oval(ink, 0., 0., 9., 9.);
    p.oval(0xff9bae, 0., 0., 5.8, 5.8);
    p
}
fn koi(t: f32) -> Paper {
    let mut p = Paper::new(0x74afcf);
    let wave = (t * 2.).sin();
    // Ripples and a few scattered air bubbles.
    for (x, y, r) in [
        (56., 123., 8.),
        (40., 143., 4.),
        (201., 75., 6.),
        (183., 61., 3.),
        (190., 306., 7.),
        (209., 284., 3.),
    ] {
        let cy = y + (t * 3. + x).sin() * 3.;
        p.oval(0xc0e5e9, x, cy, r, r);
        p.oval(0x74afcf, x, cy, r - 1.6, r - 1.6);
        p.oval(0xe4f6ed, x - 0.31 * r, cy - 0.5 * r, 1.3, 1.2);
    }
    let ink = 0x263e52;
    let white = 0xfff3d9;
    let gold = 0xff9625;
    let red = 0xe65322;
    p.offset = (130. + 3. * wave, 195. + 5. * t.cos());
    p.angle = 0.56 + 0.07 * wave;
    // A broad forked tail.
    let a = wave * 12.;
    p.path(
        ink,
        (-10., 58.),
        &[
            [-43., 62., -55. + a, 115.],
            [-22. + a, 113., -4. + a, 89.],
            [11. + a, 114., 43. + a, 119.],
            [48. + a, 82., 10., 56.],
        ],
    );
    p.path(
        white,
        (-9., 63.),
        &[
            [-38., 69., -48. + a, 109.],
            [-19. + a, 104., -4. + a, 81.],
            [12. + a, 110., 39. + a, 113.],
            [39. + a, 81., 8., 62.],
        ],
    );
    p.path(
        gold,
        (-10., 63.),
        &[
            [-29., 70., -37. + a, 97.],
            [-16., 87., -3., 75.],
            [18., 97., 34. + a, 106.],
            [29., 76., 7., 60.],
        ],
    );
    for sign in [-1., 1.] {
        p.path(
            ink,
            (30. * sign, -37.),
            &[
                [58. * sign, -43., 73. * sign, -1.],
                [68. * sign, 18., 28. * sign, 2.],
            ],
        );
        p.path(
            white,
            (34. * sign, -32.),
            &[
                [54. * sign, -35., 68. * sign, -2.],
                [65. * sign, 10., 35. * sign, -2.],
            ],
        );
        p.path(
            gold,
            (32. * sign, -29.),
            &[
                [47. * sign, -26., 60. * sign, -7.],
                [43. * sign, -8., 33. * sign, -14.],
            ],
        );
    }
    p.path(
        ink,
        (-7., -103.),
        &[
            [-65., -92., -44., -9.],
            [-32., 27., -12., 68.],
            [0., 76., 14., 66.],
            [52., -1., 47., -51.],
            [39., -110., -7., -103.],
        ],
    );
    p.path(
        white,
        (-6., -98.),
        &[
            [-58., -89., -39., -11.],
            [-26., 28., -9., 64.],
            [0., 70., 10., 63.],
            [47., -3., 42., -50.],
            [34., -104., -6., -98.],
        ],
    );
    p.path(
        gold,
        (-31., -80.),
        &[
            [-3., -118., 34., -76.],
            [50., -37., 19., -36.],
            [1., -53., -33., -37.],
            [-50., -51., -31., -80.],
        ],
    );
    p.path(
        red,
        (-25., -85.),
        &[
            [-1., -108., 21., -89.],
            [30., -70., 8., -61.],
            [-18., -52., -25., -85.],
        ],
    );
    p.path(
        red,
        (-38., -23.),
        &[
            [-16., -34., -4., -18.],
            [18., -5., 35., -17.],
            [27., 22., 11., 26.],
            [-5., 14., -26., 24.],
            [-39., -2., -38., -23.],
        ],
    );
    p.path(
        gold,
        (-37., -18.),
        &[[-12., -29., -13., 1.], [-15., 19., -29., 14.]],
    );
    p.path(
        gold,
        (-15., 48.),
        &[
            [1., 36., 20., 43.],
            [8., 70., 0., 66.],
            [-7., 67., -15., 48.],
        ],
    );
    p.oval(ink, 15., -20., 8., 7.);
    p.oval(ink, -8., 29., 7., 5.);
    for x in [-35., 35.] {
        p.oval(ink, x, -70., 6., 8.);
        p.oval(0xffffff, x + 1., -73., 2., 2.);
    }
    p
}

fn ivory(t: f32) -> Paper {
    let mut p = Paper::new(0x101014);
    // A single botanical print in warm silver and ivory.
    let tilt = 0.034 * t.sin();
    p.offset = (128., 400.);
    p.angle = tilt;
    p.path(
        0x999993,
        (14., 12.),
        &[
            [35., -111., -11., -202.],
            [-9., -214., -4., -204.],
            [45., -107., 21., 12.],
        ],
    );
    p.path(
        0x57595b,
        (19., -36.),
        &[[37., -163., 122., -209.], [98., -91., 19., -36.]],
    );
    p.path(
        0x878987,
        (19., -36.),
        &[[44., -151., 122., -209.], [60., -137., 19., -36.]],
    );
    p.path(
        0xc3c2b9,
        (19., -36.),
        &[[54., -141., 104., -187.], [68., -147., 19., -36.]],
    );
    p.path(
        0x48494c,
        (25., -3.),
        &[[-15., -39., -106., -93.], [-21., -81., 25., -3.]],
    );
    p.path(
        0x9a9b98,
        (25., -3.),
        &[[-25., -63., -106., -93.], [-39., -77., 25., -3.]],
    );
    p.offset = (116. + 205. * tilt, 193.);
    p.angle = -0.16 + tilt;
    p.path(
        0x898b8c,
        (0., 17.),
        &[
            [-70., -13., -52., -68.],
            [-30., -97., 1., -74.],
            [52., -93., 57., -42.],
            [61., -5., 0., 17.],
        ],
    );
    p.path(
        0xcac9c3,
        (-9., 3.),
        &[
            [-44., -47., -4., -99.],
            [45., -75., 30., -22.],
            [20., 9., -9., 3.],
        ],
    );
    p.path(
        0xfaf7e9,
        (-14., 3.),
        &[
            [-37., -42., -5., -96.],
            [20., -78., 27., -50.],
            [23., 9., -14., 3.],
        ],
    );
    p.path(
        0xb3b4b3,
        (-4., 13.),
        &[[-73., 1., -56., -81.], [-13., -66., -4., 13.]],
    );
    p.path(
        0xe8e6de,
        (-4., 13.),
        &[[-55., -9., -56., -81.], [-10., -59., -4., 13.]],
    );
    p.path(
        0xfdfbf0,
        (-4., 13.),
        &[[-34., -15., -47., -71.], [-12., -52., -4., 13.]],
    );
    p.path(
        0xa6a7a5,
        (-5., 15.),
        &[[0., -58., 55., -81.], [68., -5., -5., 15.]],
    );
    p.path(
        0xe4e4dd,
        (-5., 15.),
        &[[10., -45., 55., -81.], [45., -6., -5., 15.]],
    );
    p.path(
        0xfffcf0,
        (-5., 15.),
        &[[4., -43., 55., -81.], [23., -49., -5., 15.]],
    );
    for (x, y, k) in [(73., -110., 0.), (-77., -23., 2.)] {
        let r = 4. + 3. * (2. * t + k).sin();
        p.fill(
            0xf3ebd7,
            &[
                (x, y - r * 1.6),
                (x + r * 0.25, y - 1.),
                (x + r, y),
                (x + r * 0.25, y + 1.),
                (x, y + r * 1.6),
                (x - r * 0.25, y + 1.),
                (x - r, y),
                (x - r * 0.25, y - 1.),
            ],
        );
    }
    p
}
pub fn texture(index: usize, seconds: f32) -> Vec<u8> {
    let t = seconds.rem_euclid(8.) * TAU / 8.;
    match index {
        0 => kitten(t),
        1 => koi(t),
        _ => ivory(t),
    }
    .finish()
}

// Bake 64 frames per design at two texels per model pixel.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let mut bytes = Vec::new();
    for index in 0..3 {
        for frame in 0..64 {
            let src = texture(index, frame as f32 / 8.);
            for y in 0..32 {
                for x in 0..20 {
                    let mut sum = [0u32; 3];
                    for dy in 0..5 {
                        for dx in 0..5 {
                            let i = (((10 * y + dy + 3) * 400 / 320) * 256
                                + (10 * x + dx + 3) * 256 / 200)
                                * 4;
                            for k in 0..3 {
                                sum[k] += src[i + k] as u32;
                            }
                        }
                    }
                    for v in sum {
                        bytes.push((v / 25) as u8);
                    }
                    bytes.push(255);
                }
            }
        }
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("wardrobe.rgba"), bytes).unwrap();
}
