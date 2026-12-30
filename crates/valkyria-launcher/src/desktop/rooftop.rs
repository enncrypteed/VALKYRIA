//! Background lights and the freestanding avatar base.
use super::*;

pub(super) fn glow(p: &Painter, c: Pos2, radius: Vec2, rgb: [u8; 3]) {
    let mut m = Mesh::default();
    let ink = |power: f32| {
        Color32::from_rgb_additive(
            (rgb[0] as f32 * power) as u8,
            (rgb[1] as f32 * power) as u8,
            (rgb[2] as f32 * power) as u8,
        )
    };
    let steps = 28;
    for (j, (r, k)) in [(0., 1.), (0.18, 0.78), (0.5, 0.29), (0.8, 0.055), (1., 0.)]
        .into_iter()
        .enumerate()
    {
        for i in 0..steps {
            let d = Vec2::angled(std::f32::consts::TAU * i as f32 / steps as f32);
            m.colored_vertex(c + d * radius * r, ink(k));
            if j > 0 {
                let v = (j as u32 - 1) * steps + i;
                let next = (j as u32 - 1) * steps + (i + 1) % steps;
                m.add_triangle(v, next, v + steps);
                m.add_triangle(next, next + steps, v + steps);
            }
        }
    }
    p.add(Shape::mesh(m));
}

/// A matte stand with a single shallow side and a contact shadow under the shoes.
pub(super) fn platform(p: &Painter, origin: Pos2, unit: f32) {
    let (top, side) = if theme::context_palette(p.ctx()).black {
        (Color32::from_rgb(58, 59, 71), Color32::from_rgb(36, 37, 47))
    } else {
        (Color32::from_rgb(204, 205, 215), Color32::from_rgb(174, 175, 188))
    };
    let size = vec2(9.8, 1.65) * unit;
    p.add(epaint::EllipseShape::filled(origin + vec2(0., unit * 0.53), size, side));
    p.add(epaint::EllipseShape::filled(origin, size, top));
    p.add(epaint::EllipseShape::filled(
        origin, vec2(4.7, 0.66) * unit, Color32::from_black_alpha(32),
    ));
}
