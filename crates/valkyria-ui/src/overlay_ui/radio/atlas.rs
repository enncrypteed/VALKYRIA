//! Local Natural Earth vectors. See tools/pack_radio_atlas.py for the tile format.
use super::{Canvas, Radio, Rect, WHITE, alpha, inside_map, mix};
use crate::quad::UiDrawList;

type Vertex = [f32; 3];
type Ink = [f32; 4];

struct Projection {
    origin: [f32; 2],
    right: Vertex,
    down: Vertex,
    front: Vertex,
}

impl Projection {
    fn new(map: &Radio) -> Self {
        let [x, y, w, h] = map.bounds;
        let (a, b) = map.center[0].to_radians().sin_cos();
        let (p, q) = map.center[1].to_radians().sin_cos();
        let r = map.scale();
        Self {
            origin: [x + w / 2., y + h / 2.],
            right: [b * r, 0., -a * r],
            down: [a * p * r, -q * r, b * p * r],
            front: [a * q, p, b * q],
        }
    }

    fn project(&self, v: &[u8]) -> Vertex {
        let read = |i: usize| i16::from_le_bytes([v[i], v[i + 1]]) as f32 / 32767.;
        let (a, b, c) = (read(0), read(2), read(4));
        let dot = |[i, j, k]: Vertex| a * i + b * j + c * k;
        [
            self.origin[0] + dot(self.right),
            self.origin[1] + dot(self.down),
            dot(self.front),
        ]
    }
}

// Half planes for the viewport and the visible hemisphere. Most triangles
// need no clipping. Only geometry at the four corners uses the extra planes.
struct Clip {
    bounds: Rect,
    corner: f32,
    planes: Vec<[f32; 4]>,
}

impl Clip {
    fn new(bounds: Rect, corner: f32) -> Self {
        let [x, y, w, h] = bounds;
        let mut planes = vec![
            [0., 0., 1., 0.],
            [1., 0., 0., -x],
            [-1., 0., 0., x + w],
            [0., 1., 0., -y],
            [0., -1., 0., y + h],
        ];
        for dx in [-1., 1.] {
            for dy in [-1., 1.] {
                let cx = x + w / 2. + dx * (w / 2. - corner);
                let cy = y + h / 2. + dy * (h / 2. - corner);
                for i in 0..5 {
                    let (sn, cs) = ((i as f32 + 0.5) * std::f32::consts::FRAC_PI_2 / 5.).sin_cos();
                    let (a, b) = (dx * cs, dy * sn);
                    planes.push([-a, -b, 0., cx * a + cy * b + corner * (std::f32::consts::PI / 20.).cos()]);
                }
            }
        }
        Self {
            bounds,
            corner,
            planes,
        }
    }
    fn contains(&self, [x, y, z]: Vertex, pad: f32) -> bool {
        z >= 0. && inside_map(self.bounds, self.corner, x, y, pad)
    }
    fn distance(p: Vertex, plane: [f32; 4]) -> f32 {
        p[0] * plane[0] + p[1] * plane[1] + p[2] * plane[2] + plane[3]
    }
    fn edge(a: Vertex, b: Vertex, t: f32) -> Vertex {
        std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
    }
    fn line(&self, d: &mut UiDrawList, mut a: Vertex, mut b: Vertex, width: f32, color: Ink) {
        let pad = width * 0.72 + 0.88;
        if !self.contains(a, pad) || !self.contains(b, pad) {
            for (i, &plane) in self.planes.iter().enumerate() {
                let inset = if i == 0 { 0. } else { pad };
                let da = Self::distance(a, plane) - inset;
                let db = Self::distance(b, plane) - inset;
                if da < 0. && db < 0. {
                    return;
                }
                if (da < 0.) != (db < 0.) {
                    let intersection = Self::edge(a, b, da / (da - db));
                    if da < 0. {
                        a = intersection;
                    } else {
                        b = intersection;
                    }
                }
            }
        }
        let length = (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
        if length > 0.24 {
            // The UI's circular distance field reduces to an antialiased line
            // when only the perpendicular coordinate varies across the strip.
            let start = d.vertices.len();
            let outer = width + 1.6;
            d.push_solid_line(a[0], a[1], b[0], b[1], outer, width * 0.22, color);
            let k = outer / width;
            for (v, t) in d.vertices[start..].iter_mut().zip([k, k, -k, -k]) {
                v.uv = [-10., -10. + t];
            }
        }
    }

    fn fill(d: &mut UiDrawList, poly: &[Vertex], color: Ink) {
        // Keep the overlay's four-vertex batching contract for clipped shapes.
        for j in (2..poly.len()).step_by(2) {
            let at = d.vertices.len();
            d.push_rect(0., 0., 1., 1., color);
            for (v, k) in
                d.vertices[at..]
                    .iter_mut()
                    .zip([0, j - 1, j, (j + 1).min(poly.len() - 1)])
            {
                v.pos = [poly[k][0], poly[k][1]];
            }
        }
    }
    fn triangle(&self, d: &mut UiDrawList, tri: [Vertex; 3], color: Ink) {
        if tri.iter().all(|&p| self.contains(p, 0.)) {
            return Self::fill(d, &tri, color);
        }
        let [x, y, w, h] = self.bounds;
        if tri.iter().all(|p| p[2] < 0.)
            || tri.iter().all(|p| p[0] < x)
            || tri.iter().all(|p| p[0] > x + w)
            || tri.iter().all(|p| p[1] < y)
            || tri.iter().all(|p| p[1] > y + h)
        {
            return;
        }
        let mut input = [[0.; 3]; 32];
        let mut output = input;
        input[..3].copy_from_slice(&tri);
        let mut n = 3;
        for &plane in &self.planes {
            let mut next = 0;
            let mut a = input[n - 1];
            let mut da = Self::distance(a, plane);
            for &b in &input[..n] {
                let db = Self::distance(b, plane);
                if (da < 0.) != (db < 0.) {
                    output[next] = Self::edge(a, b, da / (da - db));
                    next += 1;
                }
                if db >= 0. {
                    output[next] = b;
                    next += 1;
                }
                a = b;
                da = db;
            }
            if next < 3 {
                return;
            }
            std::mem::swap(&mut input, &mut output);
            n = next;
        }
        Self::fill(d, &input[..n], color);
    }
}

fn layer_data(zoom: f32) -> &'static [u8] {
    if zoom < 2.8 {
        include_bytes!("world.bin")
    } else if zoom < 10. {
        include_bytes!("regional.bin")
    } else if zoom < 32. {
        include_bytes!("local.bin")
    } else {
        include_bytes!("detail.bin")
    }
}

pub(super) fn draw(map: &Radio, c: &mut Canvas<'_>, s: f32, accent: Ink, corner: f32) {
    let water = [0.046, 0.093, 0.174, 1.];
    let land = mix([0.133, 0.196, 0.240, 1.], accent, 0.043);
    let proj = Projection::new(map);
    let [x, y, w, h] = map.bounds;
    let clip = Clip::new(map.bounds, corner);
    let scale = map.scale();
    let country = mix([0.65, 0.7, 0.83, 1.], accent, 0.32);
    let river = [0.21, 0.46, 0.67, 1.];
    let coast = [0.34, 0.59, 0.76, 1.];
    let colors = [
        land,
        mix(land, WHITE, 0.088),
        [0.96, 0.77, 0.48, 0.64],
        river,
        water,
        alpha(country, 0.40),
        alpha(coast, 0.79),
        alpha(country, 0.78),
    ];
    let weights = [0., 0., 1.28, 1.52, 0., 1.0, 1.06, 1.66];
    c.push_solid(|d| {
        let mut data = layer_data(map.zoom);
        let mut vertices = Vec::new();
        // Five-degree squares lie within 3.54 degrees of their center.
        let margin = scale * 0.063 + 1.;
        while !data.is_empty() {
            let [tx, ty, tz] = proj.project(data);
            let count = u16::from_le_bytes(data[6..8].try_into().unwrap()) as usize;
            let bytes = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
            let tile = &data[12..12 + 6 * count + bytes];
            data = &data[12 + tile.len()..];
            if tz < -0.063
                || tx < x - margin
                || tx > x + w + margin
                || ty < y - margin
                || ty > y + h + margin
            {
                continue;
            }
            let (points, mut body) = tile.split_at(6 * count);
            vertices.clear();
            vertices.extend(points.chunks_exact(6).map(|p| proj.project(p)));
            let vertex = |v: &[u8]| vertices[u16::from_le_bytes([v[0], v[1]]) as usize];
            for (i, &color) in colors.iter().enumerate() {
                let len = u32::from_le_bytes(body[..4].try_into().unwrap()) as usize;
                let layer = &body[4..4 + len];
                body = &body[4 + len..];
                if weights[i] == 0. {
                    for face in layer.chunks_exact(6) {
                        clip.triangle(
                            d,
                            [vertex(face), vertex(&face[2..]), vertex(&face[4..])],
                            color,
                        );
                    }
                } else {
                    let width = (weights[i] * s).max(0.82);
                    for pair in layer.chunks_exact(4) {
                        clip.line(d, vertex(pair), vertex(&pair[2..]), width, color);
                    }
                }
            }
        }
    });
}
