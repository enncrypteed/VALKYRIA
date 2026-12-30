//! Original cursive strokes for the rotating launcher greetings.
//! Coordinates use a 76-unit baseline. The pen travels along the centreline,
//! with each letter joining the next at height 60. Lifts are separate paths.
use super::*;
use std::sync::OnceLock;

#[derive(Default)]
struct Lettering {
    lines: Vec<Vec<Pos2>>,
    origin: f32,
}

impl Lettering {
    fn point(&self, x: f32, y: f32) -> Pos2 {
        pos2(self.origin + x + (76. - y) * 0.205, y)
    }

    fn lift(&mut self, x: f32, y: f32) {
        self.lines.push(vec![self.point(x, y)]);
    }

    fn curve(&mut self, path: [i16; 6]) {
        let [a, b, c, d, e, f] = path.map(f32::from);
        let ctrl1 = self.point(a, b);
        let ctrl2 = self.point(c, d);
        let to = self.point(e, f);
        let line = self.lines.last_mut().unwrap();
        let start = *line.last().unwrap();
        let steps = ((start.distance(ctrl1) + ctrl1.distance(ctrl2) + ctrl2.distance(to)) / 2.4)
            .ceil() as usize;
        for i in 1..=steps.max(1) {
            let t = i as f32 / steps.max(1) as f32;
            let v = 1. - t;
            let p = start.to_vec2() * v.powi(3)
                + ctrl1.to_vec2() * (3. * t * v * v)
                + ctrl2.to_vec2() * (3. * t * t * v)
                + to.to_vec2() * t.powi(3);
            if line.last().unwrap().distance(p.to_pos2()) > 0.08 {
                line.push(p.to_pos2())
            }
        }
    }

    fn write(&mut self, c: char) {
        if c == ' ' {
            self.origin += 18.;
            self.lift(0., 60.);
            return;
        }
        let (advance, curves): (i16, &[[i16; 6]]) = match c {
            'h' => (
                49,
                &[
                    [18, 43, 33, 23, 26, 8],
                    [21, -4, 9, 8, 9, 32],
                    [9, 44, 9, 67, 9, 76],
                    [10, 58, 21, 35, 32, 40],
                    [43, 45, 21, 86, 42, 71],
                    [45, 68, 47, 63, 49, 60],
                ],
            ),
            'e' | 'е' => (
                40,
                &[
                    [12, 57, 38, 47, 26, 39],
                    [15, 32, 1, 55, 7, 69],
                    [12, 82, 30, 77, 40, 60],
                ],
            ),
            'l' => (
                30,
                &[
                    [16, 44, 31, 18, 23, 6],
                    [14, -6, 5, 21, 5, 45],
                    [5, 68, 10, 91, 30, 60],
                ],
            ),
            'o' | 'о' | 'ο' => (
                44,
                &[
                    [6, 51, 13, 39, 23, 39],
                    [5, 37, 0, 81, 21, 76],
                    [38, 72, 37, 35, 23, 39],
                    [13, 43, 23, 58, 32, 56],
                    [39, 55, 41, 57, 44, 60],
                ],
            ),
            'a' | 'á' | 'à' | 'ă' | 'а' | 'α' => (
                49,
                &[
                    [5, 51, 18, 29, 30, 44],
                    [22, 32, 4, 43, 5, 65],
                    [6, 88, 31, 73, 32, 40],
                    [31, 57, 27, 96, 49, 60],
                ],
            ),
            'æ' => (
                66,
                &[
                    [7, 49, 16, 30, 27, 44],
                    [16, 31, 1, 53, 6, 69],
                    [13, 90, 29, 66, 29, 40],
                    [29, 48, 27, 54, 29, 60],
                    [42, 59, 61, 44, 52, 39],
                    [41, 33, 24, 57, 32, 70],
                    [39, 82, 57, 76, 66, 60],
                ],
            ),
            'c' | 'ć' => (
                41,
                &[
                    [6, 51, 15, 37, 24, 39],
                    [29, 40, 30, 45, 28, 48],
                    [29, 37, 17, 35, 10, 50],
                    [0, 74, 20, 91, 41, 60],
                ],
            ),
            'i' | 'і' | 'ι' => (26, &[[4, 54, 8, 43, 9, 40], [7, 50, -1, 100, 26, 60]]),
            'j' => (
                24,
                &[
                    [5, 54, 10, 43, 11, 40],
                    [10, 56, 16, 113, -4, 105],
                    [-16, 100, 8, 79, 24, 60],
                ],
            ),
            'n' | 'п' => (
                49,
                &[
                    [7, 50, 14, 23, 10, 55],
                    [9, 65, 8, 73, 8, 76],
                    [11, 53, 26, 31, 33, 42],
                    [39, 51, 20, 99, 49, 60],
                ],
            ),
            'm' | 'т' => (
                70,
                &[
                    [6, 50, 14, 22, 10, 54],
                    [9, 63, 8, 71, 8, 76],
                    [11, 55, 22, 32, 29, 42],
                    [33, 49, 28, 69, 28, 76],
                    [32, 53, 43, 31, 52, 42],
                    [59, 51, 40, 99, 70, 60],
                ],
            ),
            'r' => (
                38,
                &[
                    [10, 47, 15, 23, 7, 36],
                    [2, 50, 18, 45, 23, 43],
                    [15, 67, 16, 95, 38, 60],
                ],
            ),
            's' | 'ś' => (
                40,
                &[
                    [8, 52, 22, 30, 20, 37],
                    [16, 49, 35, 66, 20, 75],
                    [12, 80, 3, 72, 8, 69],
                    [17, 71, 30, 78, 40, 60],
                ],
            ),
            'u' | 'и' | 'й' => (
                48,
                &[
                    [4, 55, 9, 44, 10, 40],
                    [7, 54, 1, 82, 15, 76],
                    [24, 73, 32, 53, 32, 40],
                    [29, 58, 27, 99, 48, 60],
                ],
            ),
            'v' | 'υ' => (
                43,
                &[
                    [5, 53, 7, 43, 10, 39],
                    [6, 54, 7, 78, 18, 76],
                    [32, 75, 38, 33, 30, 40],
                    [27, 47, 35, 56, 43, 60],
                ],
            ),
            'b' => (
                45,
                &[
                    [17, 39, 32, 4, 20, 3],
                    [8, 2, 6, 39, 7, 60],
                    [7, 90, 37, 74, 34, 48],
                    [32, 28, 11, 44, 11, 62],
                    [12, 72, 34, 74, 45, 60],
                ],
            ),
            'k' => (
                45,
                &[
                    [17, 38, 32, 3, 20, 3],
                    [8, 2, 7, 27, 7, 76],
                    [12, 54, 22, 33, 31, 40],
                    [39, 48, 22, 57, 14, 58],
                    [27, 53, 23, 98, 45, 60],
                ],
            ),
            'x' => (44, &[[8, 46, 9, 32, 17, 43], [26, 56, 24, 96, 44, 60]]),
            't' => (34, &[[13, 43, 15, 19, 15, 13], [10, 33, 1, 108, 34, 60]]),
            'z' => (
                41,
                &[
                    [8, 49, 13, 31, 25, 40],
                    [35, 48, 15, 58, 10, 61],
                    [32, 51, 34, 77, 19, 97],
                    [10, 111, -8, 106, 5, 93],
                    [16, 81, 31, 76, 41, 60],
                ],
            ),
            'р' => (
                47,
                &[
                    [6, 52, 11, 44, 11, 39],
                    [9, 70, 7, 92, 7, 105],
                    [9, 71, 13, 37, 28, 40],
                    [44, 43, 30, 88, 14, 72],
                    [26, 78, 39, 74, 47, 60],
                ],
            ),
            'в' => (
                43,
                &[
                    [15, 44, 36, 19, 24, 13],
                    [14, 7, 5, 40, 6, 61],
                    [22, 41, 35, 43, 30, 61],
                    [27, 78, 8, 85, 6, 61],
                    [9, 77, 30, 85, 43, 60],
                ],
            ),
            'з' => (
                41,
                &[
                    [8, 49, 14, 31, 25, 41],
                    [33, 50, 12, 60, 8, 59],
                    [29, 51, 35, 77, 15, 99],
                    [5, 110, -6, 102, 5, 91],
                    [12, 83, 29, 78, 41, 60],
                ],
            ),
            'д' => (
                49,
                &[
                    [5, 51, 18, 29, 30, 44],
                    [22, 32, 4, 43, 5, 65],
                    [6, 88, 30, 73, 32, 40],
                    [32, 65, 34, 116, 14, 104],
                    [3, 96, 32, 80, 49, 60],
                ],
            ),
            'γ' => (
                42,
                &[
                    [6, 50, 9, 29, 16, 42],
                    [24, 60, 23, 106, 14, 104],
                    [4, 98, 30, 53, 33, 41],
                    [29, 53, 35, 63, 42, 60],
                ],
            ),
            'ε' => (
                37,
                &[
                    [9, 40, 23, 32, 29, 43],
                    [19, 32, 0, 53, 18, 56],
                    [0, 56, 1, 78, 16, 77],
                    [25, 77, 34, 68, 37, 60],
                ],
            ),
            'σ' => (
                47,
                &[
                    [8, 42, 16, 40, 30, 40],
                    [42, 40, 39, 40, 38, 40],
                    [14, 37, 4, 48, 6, 66],
                    [11, 91, 43, 69, 27, 42],
                    [33, 54, 40, 59, 47, 60],
                ],
            ),
            _ => panic!("Missing greeting glyph: {c}"),
        };
        for segment in curves {
            self.curve(*segment)
        }
        self.origin += advance as f32;
    }
}

// Short, detached marks are added after the main joined stroke.
fn mark(s: &mut Lettering, c: char) {
    match c {
        'i' | 'і' | 'j' => {
            s.lift(10., 23.);
            s.curve([10, 22, 10, 21, 10, 21]);
        }
        't' => {
            s.lift(-2., 37.);
            s.curve([7, 36, 19, 35, 28, 35]);
        }
        'x' => {
            s.lift(34., 38.);
            s.curve([30, 42, 7, 70, 3, 77]);
        }
        'á' | 'ć' | 'ś' => {
            s.lift(17., 26.);
            s.curve([21, 23, 26, 18, 29, 14]);
        }
        'à' => {
            s.lift(10., 14.);
            s.curve([15, 20, 20, 23, 22, 26]);
        }
        'ă' | 'й' => {
            s.lift(11., 18.);
            s.curve([14, 27, 25, 28, 30, 18]);
        }
        'т' => {
            s.lift(12., 26.);
            s.curve([24, 25, 37, 25, 48, 25]);
        }
        _ => {}
    }
}

struct Sample {
    pressure: f32,
    at: Pos2,
    length: f32,
}
struct Word {
    paths: Vec<Vec<Sample>>,
    length: f32,
    bounds: Rect,
}

impl Word {
    fn new(text: &str) -> Self {
        let mut s = Lettering::default();
        let mut marks = Vec::new();
        s.lift(-15., 74.);
        s.curve([-8, 72, -5, 67, 0, 60]);
        for c in text.chars().flat_map(char::to_lowercase) {
            marks.push((s.origin, c));
            s.write(c);
        }
        s.curve([6, 52, 15, 51, 24, 52]);
        for (x, c) in marks {
            s.origin = x;
            mark(&mut s, c);
        }
        let mut bounds = Rect::NOTHING;
        let mut length = 0.;
        let mut paths = Vec::new();
        for line in s.lines {
            let mut last = line[0];
            if !paths.is_empty() {
                length += 12.;
            }
            // Smooth the pressure over the nib's footprint so a change of
            // direction cannot cause an abrupt width change at a tight turn.
            paths.push(
                line.iter()
                    .copied()
                    .enumerate()
                    .map(|(i, at)| {
                        let across = line[(i + 3).min(line.len() - 1)] - line[i.saturating_sub(3)];
                        let pressure = 4.0 + 1.50 * across.normalized().y;
                        bounds.extend_with(at);
                        length += at.distance(last);
                        last = at;
                        Sample {
                            at,
                            length,
                            pressure,
                        }
                    })
                    .collect(),
            );
        }
        Self {
            paths,
            length,
            bounds,
        }
    }

    fn paint(&self, p: &Painter, center: Pos2, progress: f32, color: Color32) {
        let zoom = (435. / self.bounds.width())
            .min(1.13_f32)
            .min(100. / self.bounds.height());
        let target = progress * self.length;
        let mut mesh = Mesh::default();
        for path in &self.paths {
            if path[0].length >= target {
                break;
            }
            let mut end = 0;
            let mut direction = Vec2::ZERO;
            let mut last = center;
            let mut radius = 0.;
            for (i, sample) in path.iter().enumerate() {
                let prev = &path[i.saturating_sub(1)];
                let next = &path[(i + 1).min(path.len() - 1)];
                let tangent = (next.at - prev.at).normalized();
                let normal = vec2(-tangent.y, tangent.x);
                let pt = if sample.length > target {
                    prev.at.lerp(
                        sample.at,
                        ((target - prev.length) / (sample.length - prev.length)).clamp(0., 1.),
                    )
                } else {
                    sample.at
                };
                last = center + (pt - self.bounds.center()) * zoom;
                // Downstrokes are heavier. Ease pressure at the start and exit.
                let taper = if path.len() < 4 {
                    1.
                } else {
                    0.53 + 0.47
                        * ((sample.length - path[0].length)
                            .min(path.last().unwrap().length - sample.length)
                            / 18.)
                            .clamp(0., 1.)
                };
                let fraction = ((target - prev.length) / (sample.length - prev.length).max(0.01))
                    .clamp(0., 1.);
                radius = lerp(prev.pressure..=sample.pressure, fraction) * zoom * taper;
                // Cap tight reversals (n, h, p) where a simple strip folds over itself.
                if i > 0 && tangent.dot(direction) < 0.3 {
                    p.circle_filled(last, radius, color);
                }
                direction = tangent;
                let k = mesh.vertices.len() as u32;
                let aa = 0.65 / p.ctx().pixels_per_point();
                for (offset, ink) in [
                    (-radius - aa, Color32::TRANSPARENT),
                    (-radius + aa, color),
                    (radius - aa, color),
                    (radius + aa, Color32::TRANSPARENT),
                ] {
                    mesh.colored_vertex(last + normal * offset, ink);
                }
                if i == 0 {
                    p.circle_filled(last, radius, color);
                } else {
                    for j in k..k + 3 {
                        mesh.add_triangle(j - 4, j - 3, j);
                        mesh.add_triangle(j, j - 3, j + 1);
                    }
                }
                end = i;
                if sample.length >= target {
                    break;
                }
            }
            if end > 0 {
                p.circle_filled(last, radius, color);
            }
        }
        if !mesh.is_empty() {
            p.add(Shape::mesh(mesh));
        }
    }
}
fn word(index: usize) -> &'static Word {
    static CACHE: [OnceLock<Word>; GREETINGS.len()] = [const { OnceLock::new() }; GREETINGS.len()];
    CACHE[index].get_or_init(|| Word::new(GREETINGS[index]))
}

pub(super) fn draw(p: &Painter, center: Pos2, index: usize, phase: f32, color: Color32) {
    let u = phase.clamp(0., 1.);
    // Enter and leave gently, preserving nearly constant pen speed in the middle.
    word(index).paint(p, center, u * (0.62 + u * (1.14 - 0.76 * u)), color);
}

#[test]
fn every_greeting_has_a_finite_pen_path() {
    for (i, title) in GREETINGS.iter().enumerate() {
        let w = word(i);
        assert!(w.length.is_finite() && w.length > 150., "{title}");
        let points = w.paths.iter().flatten();
        assert!(
            points.clone().any(|s| s.pressure < 3.0) && points.clone().any(|s| s.pressure > 5.0),
            "{title}"
        );
        assert!(
            points.clone().all(|s| (2.49..=5.51).contains(&s.pressure)),
            "{title}"
        );
        assert!(
            w.paths
                .iter()
                .all(|line| line.len() > 1 && line.windows(2).all(|s| s[1].length > s[0].length)),
            "{title}"
        );
    }
}
