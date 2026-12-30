//! Draw the same rain and snow columns used by the world renderer in a cropped
//! viewport. The source scene is a fixed outdoor capture, so the preview works
//! indoors and in the title menu without changing the session weather.
use super::{LINE, NATIVE_SCENES, WEATHER_RAIN, WEATHER_SNOW, canvas::Canvas, effect_preview};
use crate::screens::ScreenTexture;
use valkyria_particles::sky_mesh::{BiomePrecipitation, build_weather_mesh_vanilla};

pub(super) fn draw(c: &mut Canvas<'_>, rect: [f32; 4], radius: f32, mode: u8, amount:f32, seconds: f32) {
    let [x, y, w, h] = rect;
    if w < 1. || h < 1. {
        return;
    }
    let uv = effect_preview::view([w, h], 1., [0.5; 2]);
    effect_preview::image(c, NATIVE_SCENES[3], rect, radius, uv, [0., 1.], 1.);
    if (mode == 1 || mode == 2) && amount>0. {
        let snow = mode == 2;
        let mut tint = if snow {
            [0.55, 0.65, 0.82, 0.16]
        } else {
            [0.05, 0.09, 0.19, 0.31]
        };
        tint[3] *= amount;
        c.push_solid(|d| d.push_rounded_rect(x, y, w, h, radius, tint));
        let eye = [0.5, 65.6, 0.5];
        let (mut rain, mut rain_idx, mut flakes, mut flakes_idx) = Default::default();
        build_weather_mesh_vanilla(
            eye,
            amount,
            seconds * 20.,
            8,
            |bx, bz| {
                if bz < 2 || bx.abs() > bz + 1 {
                    BiomePrecipitation::None
                } else if snow {
                    BiomePrecipitation::Snow
                } else {
                    BiomePrecipitation::Rain
                }
            },
            |_, _| 64,
            |_, _, _, _| if snow { [1.; 3] } else { [0.82, 0.89, 1.] },
            &mut rain,
            &mut rain_idx,
            &mut flakes,
            &mut flakes_idx,
        );
        let (key, verts) = if snow {
            (WEATHER_SNOW, flakes)
        } else {
            (WEATHER_RAIN, rain)
        };
        let batch = c.current_list_mut(ScreenTexture::DynamicUiIcon(key));
        let focal = h * 0.75;
        // Project each camera-facing column, far to near. The UVs are the
        // engine's scrolling rain and drifting snow phases. UI samplers clamp,
        // so split spans at tile boundaries instead of stretching edge texels.
        for q in verts.chunks_exact(4).rev() {
            let [a, b, d] = [q[0], q[1], q[2]];
            let z = (a.pos[2] + b.pos[2]) * 0.5 - eye[2];
            if z < 1. || a.color[3] <= 0. {
                continue;
            }
            let s = focal / z;
            let center = w * 0.5 - ((a.pos[0] + b.pos[0]) * 0.5 - eye[0]) * s;
            let top = h * 0.44 - (d.pos[1] - eye[1]) * s;
            let bottom = h * 0.44 - (a.pos[1] - eye[1]) * s;
            let left = center - s * 0.5;
            let u0 = a.uv[0];
            let v0 = a.uv[1];
            let pixels_per_tile = (bottom - top) / (d.uv[1] - v0);
            let mut color = a.color;
            if !snow {
                color[3] *= 0.76;
            }
            let col = u0.floor();
            for tile_x in 0..2 {
                let x0 = left + (col + tile_x as f32 - u0) * s;
                let l = left.max(x0).max(0.);
                let r = (left + s).min(x0 + s).min(w);
                if r <= l {
                    continue;
                }
                let u = |p: f32| ((p - x0) / s).clamp(0., 1.);
                for tile_y in 0..=(d.uv[1] - v0).ceil() as i32 {
                    let y0 = top + (tile_y as f32 - v0.fract().rem_euclid(1.)) * pixels_per_tile;
                    let t = top.max(y0).max(0.);
                    let b = bottom.min(y0 + pixels_per_tile).min(h);
                    if b <= t {
                        continue;
                    }
                    let v = |p: f32| ((p - y0) / pixels_per_tile).clamp(0., 1.);
                    let mut draw = |xl: f32, yt: f32, xr: f32, yb: f32| {
                        let (xl, yt, xr, yb) = (xl.max(l), yt.max(t), xr.min(r), yb.min(b));
                        if xl < xr && yt < yb {
                            batch.push_textured_rect(
                                x + xl,
                                y + yt,
                                xr - xl,
                                yb - yt,
                                [u(xl), v(yt), u(xr), v(yb)],
                                color,
                            );
                        }
                    };
                    if (l >= radius && r <= w - radius) || (t >= radius && b <= h - radius) {
                        draw(l, t, r, b)
                    } else {
                        effect_preview::rounded_slices(w, h, radius, draw);
                    }
                }
            }
        }
    }
    c.push_solid(|d| d.push_rounded_border(x, y, w, h, radius, false, LINE));
}
