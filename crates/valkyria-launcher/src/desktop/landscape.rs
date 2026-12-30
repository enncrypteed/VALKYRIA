//! Launcher branding. Game scenery is independent of the desktop interface.
use super::*;

pub(super) struct Brand;
impl Brand {
    pub fn mark(&self, p: &Painter, center: Pos2, width: f32) {
        let pal = theme::context_palette(p.ctx());
        let scale = p.ctx().pixels_per_point();
        let h = (width * scale / 6.46).round().max(1.);
        let at = (center * scale).round();
        let texture = menu_mask(
            p.ctx(),
            "valkyria",
            valkyria_ui::modern_font::menu_wordmark(),
            h as u32,
        );
        let side = (1.34 * h).round();
        let pixels = (side as u32).clamp(1, 64);
        let id = Id::new(("valkyria-wing", pixels, pal.light));
        let wing = p
            .ctx()
            .data_mut(|d| d.get_temp::<TextureHandle>(id))
            .unwrap_or_else(|| {
                // Prefilter at the physical pixel size to retain the gaps between feathers.
                let mut rgba = valkyria_assets::valk_icon().rgba;
                for (i, pixel) in rgba.chunks_exact_mut(4).enumerate() {
                    let u = (i % 64) as f32 / 64.;
                    let v = (i / 64) as f32 / 64.;
                    let pigment = blend(Color32::from_rgb(103, 53, 242),
                        Color32::from_rgb(210, 178, 255), (0.55 * u + 0.45 * (1. - v)).clamp(0.,1.));
                    let tint = blend(
                        Color32::from_rgb(pixel[0], pixel[1], pixel[2]),
                        pigment,
                        if pal.light { 0.18 } else { 0.34 },
                    );
                    pixel[..3].copy_from_slice(&tint.to_array()[..3]);
                    let a = pixel[3] as u16;
                    for ch in &mut pixel[..3] {
                        *ch = ((*ch as u16 * a + 127) / 255) as u8;
                    }
                }
                let source = image::RgbaImage::from_raw(64, 64, rgba).unwrap();
                let tile = image::imageops::resize(
                    &source,
                    pixels,
                    pixels,
                    image::imageops::FilterType::Lanczos3,
                );
                let image =
                    ColorImage::from_rgba_premultiplied([pixels as usize; 2], tile.as_raw());
                let tex = p
                    .ctx()
                    .load_texture("Valkyria wing", image, TextureOptions::LINEAR);
                p.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
                tex
            });
        let left = (at.x - 3.23 * h).round();
        let uv = box_at(0., 0., 1., 1.);
        p.image(
            wing.id(),
            box_at(
                left / scale,
                (at.y - side * 0.5).round() / scale,
                side / scale,
                side / scale,
            ),
            uv,
            Color32::WHITE,
        );
        let r = box_at(
            (left + 1.46 * h).round() / scale,
            (at.y - 0.5 * h).round() / scale,
            5. * h / scale,
            h / scale,
        );
        p.image(texture, r, uv, if pal.light { Color32::from_rgb(22,20,36) } else { Color32::WHITE });
    }
}

/// Sample the same crossfading artwork as the scene, using its cached soft texture.
pub(super) fn frosted(ui: &Ui, r: Rect, radius: f32, response: &Response, hot: f32) {
    let pal=palette(ui);
    soft_region(ui,r,radius);
    let p=ui.painter();
    let fill=if pal.light {rgba(249,249,255,194)} else {rgba(14,14,30,156)};
    p.rect_filled(r,radius,blend(fill,pal.purple,hot*0.19));
    pointer_glow(p,r,radius,response,pal.ink,hot*0.12);
    p.rect_stroke(r,radius,Stroke::new(1_f32,blend(pal.ink.gamma_multiply(0.19),pal.accent,hot*0.70)));
}

// This control sits directly on the welcome wallpaper.
fn soft_region(ui:&Ui,r:Rect,radius:f32){
    let bounds = ui.ctx().screen_rect();
    let fraction = Rect::from_min_max(
        ((r.min - bounds.min) / bounds.size()).to_pos2(),
        ((r.max - bounds.min) / bounds.size()).to_pos2(),
    );
    for (tex, tint) in slides(ui.ctx()).layers(true) {
        let crop = cover(tex, bounds, Vec2::splat(0.5), 1.);
        let uv = |p: Pos2| crop.min + crop.size() * p.to_vec2();
        Image::new((tex.id(), r.size())).uv(Rect::from_min_max(uv(fraction.min),uv(fraction.max)))
            .tint(tint).rounding(radius).paint_at(ui,r);
    }
}

impl Desktop {
    pub(super) fn glass_surface(&self, ui: &Ui, r: Rect, radius: f32) {
        let p = palette(ui);
        ui.painter()
            .rect(r, radius, p.panel, Stroke::new(1_f32, p.line));
    }
}

const ART: [&[u8]; 7] = [
    include_bytes!("../../ui/rotation/0.png"),
    include_bytes!("../../ui/rotation/1.png"),
    include_bytes!("../../ui/rotation/2.png"),
    include_bytes!("../../ui/rotation/3.png"),
    include_bytes!("../../ui/rotation/4.png"),
    include_bytes!("../../ui/rotation/5.png"),
    include_bytes!("../../ui/rotation/6.png"),
];
const PERIOD: f64 = 12.;
const FADE: f64 = 1.4;

fn rotation(time: f64) -> (usize, f32) {
    let index = (time / PERIOD).floor() as usize % ART.len();
    let t = ((time % PERIOD - (PERIOD - FADE)) / FADE).clamp(0., 1.) as f32;
    (index, t * t * (3. - 2. * t))
}

#[derive(Clone, Default)]
struct Slides {
    images: Vec<(usize, TextureHandle, TextureHandle)>,
    blend: f32,
}
impl Slides {
    fn prepare(&mut self, ctx: &Context, time: f64) {
        let (index, blend) = rotation(time);
        let next = (index + 1) % ART.len();
        self.blend = blend;
        self.images.retain(|(i, _, _)| *i == index || *i == next);
        for id in [index, next] {
            if id == next && time % PERIOD < 8. {
                continue;
            }
            if self.images.iter().any(|(i, _, _)| *i == id) {
                continue;
            }
            let img = image::load_from_memory(ART[id])
                .expect("embedded background")
                .into_rgb8();
            let data =
                ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw());
            let small = image::imageops::thumbnail(&img, 192, 108);
            let soft = image::imageops::blur(&small, 2.4);
            let haze = ColorImage::from_rgb([192, 108], soft.as_raw());
            self.images.push((
                id,
                ctx.load_texture(format!("background-{id}"), data, TextureOptions::LINEAR),
                ctx.load_texture(format!("haze-{id}"), haze, TextureOptions::LINEAR),
            ));
        }
        self.images.sort_by_key(|(i, _, _)| *i != index);
    }
    fn layers(&self, blurred: bool) -> impl Iterator<Item = (&TextureHandle, Color32)> {
        self.images
            .iter()
            .enumerate()
            .take(if self.blend > 0. { 2 } else { 1 })
            .map(move |(i, (_, tex, soft))| {
                (
                    if blurred { soft } else { tex },
                    Color32::WHITE.gamma_multiply(if i == 0 { 1. } else { self.blend }),
                )
            })
    }
}
fn slides(ctx: &Context) -> Slides {
    ctx.data(|d| d.get_temp(Id::new("play-slides")))
        .unwrap_or_default()
}
fn cover(tex: &TextureHandle, r: Rect, anchor: Vec2, zoom: f32) -> Rect {
    let ratio = r.aspect_ratio() / tex.aspect_ratio();
    let size = vec2(ratio.min(1.), ratio.recip().min(1.)) / zoom;
    Rect::from_min_size(Pos2::ZERO + (Vec2::splat(1.) - size) * anchor, size)
}
pub(super) fn card(ui: &Ui, r: Rect, anchor: Vec2, zoom: f32, radius: f32) {
    for (tex, tint) in slides(ui.ctx()).layers(false) {
        Image::new((tex.id(), r.size()))
            .uv(cover(tex, r, anchor, zoom))
            .tint(tint)
            .rounding(radius)
            .paint_at(ui, r);
    }
}
#[test]
fn rotation_wraps_and_blends() {
    for i in 0..7 {
        let start = i as f64 * PERIOD;
        assert_eq!(rotation(start), (i, 0.));
        assert!((rotation(start + 11.3).1 - 0.5).abs() < 0.001);
        assert!(image::load_from_memory(ART[i]).is_ok());
    }
    assert_eq!(rotation(84.), (0, 0.));
}
pub(super) fn backdrop(
    p: &Painter,
    r: Rect,
    pal: theme::Palette,
    time: f64,
    running: bool,
    page: Page,
) {
    draw_background(p, r, pal, time, running, page, None);
}

pub(super) fn language_backdrop(
    p: &Painter,
    r: Rect,
    pal: theme::Palette,
    time: f64,
    running: bool,
    progress: f32,
) {
    draw_background(
        p,
        r,
        pal,
        time,
        running,
        Page::Welcome,
        Some((progress, false)),
    );
}

pub(super) fn reader_backdrop(p: &Painter, r: Rect, pal: theme::Palette, time: f64, running: bool) {
    draw_background(p, r, pal, time, running, Page::Welcome, Some((1., true)));
}

// Keep parallax on the artwork alone. Buttons and window controls never move with the scene.
fn scene_offset(ctx: &Context, area: Rect, moving: bool) -> Vec2 {
    let key=Id::new("landing-parallax");
    let (cursor,dt)=ctx.input(|i|(i.pointer.hover_pos().filter(|_|i.focused),i.stable_dt.min(0.05)));
    let target=cursor.map_or(Vec2::ZERO, |pt|
        ((pt-area.center()) / area.size()).clamp(Vec2::splat(-0.5),Vec2::splat(0.5))*2.);
    let prev=ctx.data(|d| d.get_temp::<Vec2>(key)).unwrap_or_default();
    let value=if moving { prev+(target-prev)*(1.-(-9.*dt).exp()) } else { Vec2::ZERO };
    if moving && (target-value).length_sq()>0.00004 {ctx.request_repaint();}
    ctx.data_mut(|d| d.insert_temp(key,value));
    value
}

// One small batched grid at the lower edge echoes the website's interactive dots.
fn edge_light(p:&Painter, area:Rect, ink:Color32, moving:bool, cursor:Vec2) {
    let at=area.center()+cursor*area.size()*0.5;
    let mut mesh=Mesh::default();
    let step=(area.width()/98.).clamp(12.,20.);
    let count=(area.width()/step) as i32;
    let active=moving && p.ctx().pointer_hover_pos().is_some();
    for row in 0..10 {
        let v = 1.-row as f32/10.;
        for col in -count/2..=count/2 {
            let pt=pos2(area.center().x+col as f32*step,area.bottom()-(row as f32+0.5)*step);
            let d=if active {(1.-pt.distance_sq(at)/(step*step*110.)).max(0.).powi(3)}else{0.};
            let opacity=v*v*(0.14+0.50*d);
            if opacity < 0.012 {continue;}
            let radius=0.8+d*1.1;
            let k=mesh.vertices.len() as u32;
            for dir in [vec2(-1.,0.),vec2(0.,-1.),vec2(1.,0.),vec2(0.,1.)] {
                mesh.colored_vertex(pt+dir*radius,ink.gamma_multiply(opacity));
            }
            mesh.add_triangle(k,k+1,k+2);
            mesh.add_triangle(k,k+2,k+3);
        }
    }
    p.add(Shape::mesh(mesh));
}

fn draw_background(
    p: &Painter,
    r: Rect,
    pal: theme::Palette,
    time: f64,
    running: bool,
    page: Page,
    language: Option<(f32, bool)>,
) {
    let centered = matches!(page, Page::Welcome | Page::SignIn);
    let secondary = !centered && page != Page::Play;
    let ctx = p.ctx();
    let entry = page == Page::Welcome && language.is_none();
    let offset = scene_offset(ctx, r, entry && running);
    let mut frame = slides(ctx);
    frame.prepare(ctx, time);
    if secondary {
        let height = (r.height() * 0.5).clamp(256., 440.).min(r.height());
        let strip = Rect::from_min_size(r.min, vec2(r.width(), height));
        p.rect_filled(r, 0., pal.bg);
        let clipped = p.with_clip_rect(strip);
        let area = r.translate(vec2(0., -r.height() * 0.235));
        for (tex, tint) in frame.layers(true) {
            clipped.image(tex.id(), area, cover(tex, r, vec2(0.5, 0.22), 1.028), tint);
        }
        let mut mesh = Mesh::default();
        for (i, (y, alpha)) in [
            (0., if pal.light { 0.70 } else { 0.81 }),
            (0.42, if pal.light { 0.81 } else { 0.89 }),
            (0.76, 0.96),
            (1., 1.),
        ]
        .into_iter()
        .enumerate()
        {
            let color = blend(pal.bg, pal.purple, 0.055 * (1. - y)).gamma_multiply(if pal.light {
                alpha + 0.07 * (1. - y)
            } else {
                alpha
            });
            for x in [r.left(), r.right()] {
                mesh.colored_vertex(pos2(x, r.top() + height * y), color);
            }
            if i > 0 {
                let k = i as u32 * 2;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(Shape::mesh(mesh));
    } else {
        for (tex, tint) in frame.layers(false) {
            let mut uv=cover(tex,r,Vec2::splat(0.5),if entry{1.024}else{1.});
            uv=uv.translate(uv.size()*offset*0.010);
            p.image(tex.id(),r,uv,tint);
        }
    }
    // Composite the same pair of slides into the soft layer before blending it
    // over the photograph. This keeps both layers in sync during a crossfade.
    if let Some((t, reader)) = language {
        let opacity = t * if reader {
            0.96
        } else if r.width() < 1100. {
            0.52
        } else {
            0.34
        };
        for (i, (_, _, soft)) in frame.images.iter().take(2).enumerate() {
            let weight = if i == 0 {
                opacity * (1. - frame.blend) / (1. - opacity * frame.blend)
            } else {
                opacity * frame.blend
            };
            if weight > 0. {
                p.image(
                    soft.id(),
                    r,
                    cover(soft, r, vec2(0.5, 0.5), 1.),
                    Color32::WHITE.gamma_multiply(weight),
                );
            }
        }
    }
    ctx.data_mut(|d| d.insert_temp(Id::new("play-slides"), frame));
    if running {
        let phase = time % PERIOD;
        let wait = if phase < 8. {
            8. - phase
        } else if phase < PERIOD - FADE {
            PERIOD - FADE - phase
        } else {
            1. / 60.
        };
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    }
    if secondary {
        return;
    }
    let deep = if pal.light {
        Color32::from_rgb(227, 235, 246)
    } else {
        Color32::from_rgb(6, 11, 22)
    };
    let band = |horizontal: bool, stops: &[(f32, f32)]| {
        let mut mesh = Mesh::default();
        for (i, &(u, opacity)) in stops.iter().enumerate() {
            for v in [0., 1.] {
                let fraction = if horizontal { vec2(u, v) } else { vec2(v, u) };
                mesh.colored_vertex(r.min + r.size() * fraction, deep.gamma_multiply(opacity));
            }
            if i > 0 {
                let k = i as u32 * 2;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(Shape::mesh(mesh));
    };
    if matches!(language, Some((_, true))) {
        // One continuous frosted scene. Preserve colour at the outside edges
        // while keeping the reading area legible across all seven landscapes.
        let shade = if pal.light { 0.85 } else { 0.63 };
        band(true, &[(0., shade - 0.19), (0.32, shade), (0.78, shade), (1., shade - 0.08)]);
        band(false, &[(0., 0.32), (0.30, 0.04), (0.70, 0.12), (1., 0.36)]);
        return;
    }
    if centered {
        // Leave the scenery clear at the sides, with contrast behind the login controls.
        let t = language.map_or(0., |v| v.0);
        let center = if pal.light { 0.81 } else { 0.62 };
        band(
            true,
            &[
                (0., 0.08 * (1. - t)),
                (0.18, 0.18 * (1. - t)),
                (0.39, center * (1. - t)),
                (0.61, center * (1. - t)),
                (0.82, 0.18 * (1. - t)),
                (1., 0.08 * (1. - t)),
            ],
        );
        let edge = if pal.light { 0.93 } else { 0.78 };
        band(false, &[(0., edge), (0.22, 0.08), (0.70, 0.08), (1., edge)]);
        if entry {edge_light(p,r,pal.ink,running,offset);}
        if let Some((t, _)) = language {
            p.rect_filled(r, 0., pal.bg.gamma_multiply(0.16 * (1. - t)));
            let stops = if r.width() < 1100. {
                [
                    (0., 0.22),
                    (0.14, 0.68),
                    (0.30, 0.82),
                    (0.70, 0.82),
                    (0.86, 0.68),
                    (1., 0.22),
                ]
            } else {
                [
                    (0., 0.03),
                    (0.22, 0.07),
                    (0.37, 0.28),
                    (0.52, 0.81),
                    (0.72, 0.91),
                    (1., 0.94),
                ]
            };
            band(true, &stops.map(|(x, a)| (x, a * t)));
        }
    } else if pal.light {
        band(
            true,
            &[
                (0., 0.97),
                (0.20, 0.90),
                (0.32, 0.76),
                (0.46, 0.23),
                (0.61, 0.02),
                (1., 0.02),
            ],
        );
        band(
            false,
            &[
                (0., 0.96),
                (0.09, 0.87),
                (0.21, 0.18),
                (0.34, 0.),
                (0.74, 0.),
                (1., 0.40),
            ],
        );
    } else {
        band(
            true,
            &[
                (0., 0.87),
                (0.21, 0.77),
                (0.34, 0.53),
                (0.52, 0.08),
                (0.69, 0.04),
                (1., 0.12),
            ],
        );
        band(
            false,
            &[
                (0., 0.77),
                (0.09, 0.65),
                (0.24, 0.05),
                (0.42, 0.),
                (0.68, 0.03),
                (0.87, 0.49),
                (1., 0.86),
            ],
        );
    }
}
