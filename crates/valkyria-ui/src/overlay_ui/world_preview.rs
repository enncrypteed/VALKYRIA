//! Small, render-only scenes for the item and selection settings.
//! The comparison buttons never change the user's gameplay profile.
use super::{
    HitAction, INK_2, StudioAction,
    detail::{self, Part},
    icons::IconKind,
    motion::{alpha, mix},
    rows::SettingsRowCtx,
};
use crate::{
    overlay_state::{
        ModConfig, ModId, OverlayMode, OverlayPage, OverlayRuntime,
        config::{EffectOptions, ItemPhysicsOptions, SelectionStyle},
        rgb_u8,
    },
    quad::UiDrawList,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
type Color = [f32; 4];
type Point = [f32; 2];
type Face = [Point; 4];

// Only texture coordinates and projected geometry cross the client/UI
// boundary. The renderer samples its current resource pack directly.
#[derive(Clone, Debug)]
pub struct BlockSkin {
    pub sides: [[f32; 4]; 3],
    pub grass_layer: Option<[f32; 4]>,
    pub tint: [f32; 3],
}
#[derive(Clone, Debug)]
pub struct PreviewFace {
    pub points: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
    pub tint: Color,
    pub depth: f32,
}
#[derive(Clone, Debug, Default)]
pub struct WorldFrame {
    pub block: Option<BlockSkin>,
    pub item: Vec<PreviewFace>,
    pub elevation: f32,
    pub phase: &'static str,
}

impl WorldFrame {
    // Orthogonal view and screen axes. Sorting, lighting and projection must
    // use exactly the same camera when the sprite becomes edge-on.
    pub fn view_depth([_, y, z]: [f32; 3]) -> f32 {
        0.6 * y + 0.8 * z
    }
    fn screen_y([_, y, z]: [f32; 3]) -> f32 {
        0.6 * z - 0.8 * y
    }
}

pub struct PreviewRequest {
    pub id: ModId,
    pub time: f32,
    pub custom: bool,
    pub material: usize,
}
fn scene_time(scene: &Scene, still: bool, now: f64) -> f32 {
    let end = IMPACT + scene.items.landing_ticks() as f32 / 20.;
    let local = (now - scene.start).max(0.) as f32;
    if still && !scene.manual {
        end
    } else if still {
        local.min(end)
    } else {
        (local - 0.20).max(0.)
    }
}
pub fn preview_request(rt: &mut OverlayRuntime, now: f64) -> Option<PreviewRequest> {
    Scene::sync(rt, now);
    let s = &rt.studio.world;
    let id = s.id?;
    Some(PreviewRequest {
        id,
        time: scene_time(s, rt.store.prefs.reduce_motion, now),
        custom: s.custom,
        material:s.material,
    })
}

fn textured(d: &mut UiDrawList, face: Face, uv: [[f32; 2]; 4], tint: Color) {
    let start = d.vertices.len();
    d.push_textured_rect(0., 0., 1., 1., [0., 0., 1., 1.], tint);
    for ((v, pos), tex) in d.vertices[start..].iter_mut().zip(face).zip(uv) {
        v.pos = pos;
        v.uv = tex;
    }
}
fn corners([u, v, s, t]: [f32; 4]) -> [[f32; 2]; 4] {
    [[u, v], [s, v], [s, t], [u, t]]
}
fn textured_block(d: &mut UiDrawList, faces: &[Face; 3], skin: &BlockSkin) {
    for (i, &q) in faces.iter().enumerate() {
        let light = [0.8, 0.6, 1.][i];
        let white = [light, light, light, 1.];
        let grass = [
            skin.tint[0] * light,
            skin.tint[1] * light,
            skin.tint[2] * light,
            1.,
        ];
        textured(
            d,
            q,
            corners(skin.sides[i]),
            if i == 2 { grass } else { white },
        );
        if i != 2
            && let Some(layer) = skin.grass_layer
        {
            textured(d, q, corners(layer), grass);
        }
    }
}

fn game_drop(
    c: &mut super::canvas::Canvas<'_>,
    [x,y,w,h]: [f32;4],
    frame: &WorldFrame,
) {
    use crate::screens::ScreenTexture;
    let cx = x + w * 0.5;
    let ground = y + h * 0.668;
    let scale = (w * 0.49).min(h * 0.648);
    let contact = 1. - (frame.elevation * 1.6).clamp(0., 1.);
    c.push_solid(|d| {
        let width = (0.80 - 0.11 * contact) * scale;
        d.push_radial_fade(
            cx - width * 0.5,
            ground - width * 0.19,
            width,
            width * 0.38,
            alpha(rgb(0x0b1213), 0.19 + contact * 0.34),
        );
    });
    let d = c.current_list_mut(ScreenTexture::ItemAtlas);
    // A compact contact shadow follows the actual silhouette at rest. The
    // texture alpha masks out holes in the handle and transparent padding.
    if let Some(cap) = frame.item.last() {
        let spread = cap
            .points
            .iter()
            .map(|p| (p[1] - cap.points[0][1]).abs())
            .fold(0., f32::max);
        let opacity = (1. - spread * 6.).clamp(0., 1.) * (1. - cap.points[0][1] * 5.).clamp(0., 1.);
        if opacity > 0.001 {
            let footprint = cap
                .points
                .map(|[x, _, z]| [cx + (x + 0.008) * scale, ground + (0.6 * z + 0.004) * scale]);
            textured(d, footprint, cap.uv, [0.015, 0.023, 0.035, 0.60 * opacity]);
        }
    }
    for face in &frame.item {
        let q = face.points.map(|point| {
            [
                cx + point[0] * scale,
                ground + WorldFrame::screen_y(point) * scale,
            ]
        });
        textured(d, q, face.uv, face.tint);
    }
}
pub(super) fn supports(id: ModId) -> bool {
    matches!(id, ModId::ItemPhysics | ModId::BlockHighlight)
}

#[derive(Default, Debug, Clone)]
pub(super) struct Scene {
    id: Option<ModId>,
    enabled: bool,
    custom: bool,
    start: f64,
    manual: bool,
    items: ItemPhysicsOptions,
    effects: EffectOptions,
    chroma: bool,
    material: usize,
}

impl Scene {
    pub fn sync(rt: &mut OverlayRuntime, now: f64) {
        let id = rt.active_mod_settings.filter(|&id| {
            supports(id) && rt.mode == OverlayMode::Menu && rt.page == OverlayPage::Mods
        });
        let state = &mut rt.studio.world;
        let Some(id) = id else {
            state.id = None;
            return;
        };
        let cfg = rt.store.profile().get(id);
        let changed = if id == ModId::ItemPhysics {
            state.items != cfg.items
        } else {
            state.effects != cfg.effects || state.chroma != cfg.style.chroma
        };
        if state.id != Some(id) || state.enabled != cfg.enabled || now < state.start {
            state.id = Some(id);
            state.custom = cfg.enabled;
            state.start = now;
            state.manual = false;
        } else if changed {
            state.custom = true;
            // Do not restart the throw every frame while dragging the slider.
            if rt.dragging_slider.is_none() {
                state.start = now;
                state.manual = false;
            }
        }
        state.enabled = cfg.enabled;
        if rt.dragging_slider.is_none() {
            state.items = cfg.items;
        }
        state.effects = cfg.effects;
        state.chroma = cfg.style.chroma;
    }
    pub fn compare(&mut self, custom: bool, now: f64) {
        if self.custom != custom {
            self.custom = custom;
            self.start = now;
            self.manual = false;
        }
    }
    pub fn replay(&mut self, now: f64) {
        self.start = now;
        self.manual = true;
    }
    pub fn material(&mut self, i: usize) {
        self.material = i.min(2);
    }
}

fn rgb(v: u32) -> Color {
    rgb_u8([(v >> 16) as u8, (v >> 8) as u8, v as u8], 1.)
}

fn quad(d: &mut UiDrawList, face: Face, color: Color) {
    if color[3] <= 0. {
        return;
    }
    let first = d.vertices.len();
    d.push_rect(0., 0., 1., 1., color);
    for (v, p) in d.vertices[first..].iter_mut().zip(face) {
        v.pos = p;
    }
}
fn uv(q: &Face, u: f32, v: f32) -> Point {
    std::array::from_fn(|i| q[0][i] + (q[1][i] - q[0][i]) * u + (q[3][i] - q[0][i]) * v)
}
fn patch(d: &mut UiDrawList, q: &Face, [x, y, w, h]: [f32; 4], color: Color) {
    quad(
        d,
        [
            uv(q, x, y),
            uv(q, x + w, y),
            uv(q, x + w, y + h),
            uv(q, x, y + h),
        ],
        color,
    );
}

// Three projected planes of a solid block. Coordinates are normalized to the
// width of its footprint. Pixel patterns are procedural and require no pack.
fn cube(cx: f32, cy: f32, size: f32, depth: f32) -> [Face; 3] {
    let back = [cx - size * 0.058, cy - size * 0.245];
    let right = [cx + size * 0.50, cy - size * 0.028];
    let front = [cx + size * 0.058, cy + size * 0.245];
    let left = [cx - size * 0.50, cy + size * 0.028];
    let low = |p: Point| [p[0], p[1] + depth];
    [
        [left, front, low(front), low(left)],
        [front, right, low(right), low(front)],
        [back, right, front, left],
    ]
}
/// Orbit around the vertical axis. Pick front-facing walls per quadrant
/// while keeping the grain on the top face attached to the same corners.
fn orbit_block([cx, cy]: Point, h: f32, [yaw, pitch, zoom]: [f32; 3]) -> [Face; 3] {
    let (sy, cyaw) = yaw.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    let size = 0.85 * h * zoom / (cp + sp * (sy.abs() + cyaw.abs())).max(1.59);
    let at = |x: f32, y: f32, z: f32| {
        [
            cx + size * 0.5 * (x * cyaw + z * sy),
            cy + size * 0.5 * ((z * cyaw - x * sy) * sp - y * cp),
        ]
    };
    let cap = [
        at(-1., 1., -1.),
        at(1., 1., -1.),
        at(1., 1., 1.),
        at(-1., 1., 1.),
    ];
    let wall = |i: usize, j: usize| {
        let lower = |p: Point| [p[0], p[1] + size * cp];
        [cap[i], cap[j], lower(cap[j]), lower(cap[i])]
    };
    let a = if cyaw >= 0. { wall(3, 2) } else { wall(1, 0) };
    let b = if sy >= 0. { wall(0, 3) } else { wall(2, 1) };
    [a, b, cap]
}

fn block(d: &mut UiDrawList, faces: &[Face; 3], material: usize) {
    for (i, q) in faces.iter().enumerate() {
        let top = i == 2;
        let rows = 12;
        for row in 0..rows {
            for col in 0..12 {
                let v = ((col * 73 + row * 37 + i * 97) as u32).wrapping_mul(0x9e3779b9);
                let noise = ((v ^ (v >> 16)) % 13) as f32 / 12.;
                let n = ((col * 37 + i * 13) % 7) as usize;
                let (base, hi) = match material {
                    1 => (0x70798b, 0xb7bdc8),
                    2 if top => {
                        let edge = col.min(11 - col).min(row.min(11 - row));
                        if edge == 0 {
                            (0x593726, 0x855234)
                        } else if edge % 2 == 1 {
                            (0xb77c47, 0xd39856)
                        } else {
                            (0xce9457, 0xf0bc77)
                        }
                    }
                    2 if col % 4 == 0 || col % 5 == 1 => (0x66442e, 0x9a6542),
                    2 => (0x805133, 0xaa794d),
                    _ if top || row < 2 + (n % 3) => {
                        (0x579848, 0xa0cb5d)
                    }
                    _ => (0x754533, 0xbb8151),
                };
                let color = mix(rgb(base), rgb(hi), noise);
                let tint = mix(color, rgb(0x171632), [0.14, 0.38, 0.0][i]);
                patch(
                    d,
                    q,
                    [
                        col as f32 / 12.,
                        row as f32 / rows as f32,
                        1. / 12.,
                        1. / rows as f32,
                    ],
                    tint,
                );
            }
        }
    }
}
fn selection(d: &mut UiDrawList, faces: &[Face; 3], cfg: &ModConfig, custom: bool, now: f64) {
    let style = if custom { SelectionStyle::new(cfg, now) } else { SelectionStyle::vanilla() };
    // A ray through the center of the rotated cube hits the face with the
    // largest projected area. Keep one stable choice on diagonal views.
    let area = |q: &Face| ((q[1][0]-q[0][0])*(q[3][1]-q[0][1])
        - (q[1][1]-q[0][1])*(q[3][0]-q[0][0])).abs();
    let target = (0..3).max_by(|&a, &b| area(&faces[a]).total_cmp(&area(&faces[b]))).unwrap();
    for (index, q) in faces.iter().enumerate() {
        style.face(1., 1., index == target, |[x, y, w, h], edge| {
            let first = d.vertices.len();
            patch(d, q, [x, y, w, h], style.color(edge, 1.));
            if index != 2 && edge {
                for (vertex, v) in d.vertices[first..].iter_mut().zip([y, y, y+h, y+h]) {
                    vertex.color = style.color(true, 1. - v);
                }
            }
        });
    }
}

// A small floating display stand gives the landing a readable contact plane.
fn stand(d: &mut UiDrawList, [x, y, w, h]: [f32;4], accent: Color, light: bool) {
    let size = w.min(h * 1.35);
    let cx = x + w * 0.5;
    let faces = cube(cx, y + h * 0.668, size * 0.586, size * 0.038);
    d.push_radial_fade(cx - size * 0.39, y + h * 0.785, size * 0.78, h * 0.20,
        alpha(rgb(0x08091d), if light {0.32} else {0.68}));
    let base = if light {rgb(0xdce0ef)} else {rgb(0x34364e)};
    let top = mix(base, accent, 0.22);
    quad(d, faces[0], mix(top, rgb(0x101329), 0.30));
    quad(d, faces[1], mix(top, rgb(0x101329), 0.50));
    quad(d, faces[2], top);
    for face in &faces[..2] {
        patch(d, face, [0.,0.,1.,0.11], alpha(accent,0.64));
    }
}

// Original pixel-art crystal blade, extruded one voxel deep. An empty
// neighbor exposes a side wall. Back-facing quads are discarded below.
const BLADE: [&[u8; 12]; 18] = [
    b".....aa.....",
    b"....ahba....",
    b"....ahba....",
    b"....ahba....",
    b"....ahba....",
    b"....ahba....",
    b"....ahba....",
    b"....ahba....",
    b"....ahba....",
    b".gg.ahba.gg.",
    b".oggabbaggo.",
    b"..ogghbggo..",
    b"....oggo....",
    b".....lr.....",
    b".....rl.....",
    b".....lr.....",
    b"....oggo....",
    b".....oo.....",
];

#[derive(Debug, Clone, Copy)]
struct Pose {
    yaw: f32,
    pitch: f32,
    height: f32,
}
const IMPACT: f32 = 0.76;
#[cfg(test)]
const SETTLE: f32 = 5. / 20.;

fn pose(t: f32, custom: bool, opts: ItemPhysicsOptions) -> Pose {
    let t = t.max(0.);
    let p = (t / IMPACT).min(1.);
    let fall = 0.91 * (1. - p * p);
    if !custom {
        // Vanilla ages advance at 20 ticks/s. Hover and rotation never settle.
        return Pose {
            yaw: t - 0.42,
            pitch: 0.,
            height: fall + 0.5 + (1. + (t * 2.).sin()) * 0.2,
        };
    }
    let speed = opts.spin_per_tick() * 20.;
    let duration = opts.landing_ticks() as f32 / 20.;
    let (spin, airborne, bounce) = if t < IMPACT {
        (speed * t, 1., 0.)
    } else {
        let f = ((t - IMPACT) / duration).clamp(0., 1.);
        let remain = if opts.settle { (1. - f).powi(2) } else { 0. };
        let angle = (speed * IMPACT + PI).rem_euclid(TAU) - PI;
        let bounce = if opts.bounce {
            opts.bounce_scale() * 0.15 * 4. * f * (1. - f)
        } else {
            0.
        };
        (
            remain * (angle * (1. + 2. * f) + speed * duration * f),
            remain,
            bounce,
        )
    };
    let pitch = spin - FRAC_PI_2;
    let support = 0.5 * pitch.cos().abs() + pitch.sin().abs() / 36.;
    let lift = (support + (0.5 - support) * airborne).max(support);
    Pose {
        yaw: opts.yaw(-0.98),
        pitch,
        height: fall + lift + bounce,
    }
}
fn blade(d: &mut UiDrawList, center: Point, scale: f32, p: Pose) {
    let (sy, cy) = p.yaw.sin_cos();
    let (sp, cp) = p.pitch.sin_cos();
    let project = |x: f32, y: f32, z: f32| {
        let dy = cp * y - sp * z + p.height;
        let dz = sp * y + cp * z;
        let rx = cy * x + sy * dz;
        let rz = cy * dz - sy * x;
        (
            [
                center[0] + rx * scale,
                center[1] + (0.49 * rz - 0.872 * dy) * scale,
            ],
            0.49 * dy + 0.872 * rz,
        )
    };
    let mut polys: Vec<(f32, Face, Color)> = Vec::with_capacity(150);
    let solid = |x: i32, y: i32| {
        (0..12).contains(&x) && (0..18).contains(&y) && BLADE[y as usize][x as usize] != b'.'
    };
    for (row, line) in BLADE.iter().enumerate() {
        for (col, &pixel) in line.iter().enumerate() {
            let color = rgb(match pixel {
                b'a' => 0x105975,
                b'h' => 0xc6fffc,
                b'b' => 0x25d7dc,
                b'g' => 0xffcc61,
                b'o' => 0x884125,
                b'l' => 0xa96945,
                b'r' => 0x462d50,
                _ => continue,
            });
            let x = (col as f32 - 6.) / 18.;
            let y = (9. - row as f32) / 18.;
            let unit = 1. / 18.;
            let point = |u: f32, v: f32, z: f32| project(x + unit * u, y - unit * v, z * unit);
            let z = 0.5;
            let v = [
                point(0., 0., z),
                point(1., 0., z),
                point(1., 1., z),
                point(0., 1., z),
                point(0., 0., -z),
                point(1., 0., -z),
                point(1., 1., -z),
                point(0., 1., -z),
            ];
            let mut face = |idx: [usize; 4], shade: f32| {
                let q = idx.map(|j| v[j].0);
                let [a, b, c, _] = q;
                if (b[0] - a[0]) * (c[1] - a[1]) <= (c[0] - a[0]) * (b[1] - a[1]) {
                    return;
                }
                let depth = idx.into_iter().map(|j| v[j].1).sum::<f32>();
                polys.push((depth, q, mix(color, rgb(0x101229), shade)));
            };
            face([0, 1, 2, 3], 0.);
            face([5, 4, 7, 6], 0.07);
            for (dx, dy, idx, shade) in [
                (-1, 0, [4, 0, 3, 7], 0.28),
                (1, 0, [1, 5, 6, 2], 0.42),
                (0, -1, [4, 5, 1, 0], 0.14),
                (0, 1, [3, 2, 6, 7], 0.48),
            ] {
                if !solid(col as i32 + dx, row as i32 + dy) {
                    face(idx, shade);
                }
            }
        }
    }
    polys.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    for (_, q, color) in polys {
        quad(d, q, color);
    }
}

fn drop_scene(d: &mut UiDrawList, rect: [f32; 4], p: Pose) {
    let [x, y, w, h] = rect;
    let cx = x + w * 0.5;
    let ground = y + h * 0.668;
    let size = w.min(h * 1.35);
    let proximity = 1. - (p.height / 1.5).clamp(0., 1.);
    let shade_w = size * (0.39 - 0.09 * proximity);
    d.push_radial_fade(
        cx - shade_w * 0.5,
        ground - size * 0.059,
        shade_w,
        size * 0.118,
        alpha(rgb(0x0c1422), 0.26 + 0.54 * proximity),
    );
    blade(d, [cx, ground], size * 0.247, p);
}

pub(super) fn panel(
    ctx: &mut SettingsRowCtx<'_, '_>,
    rt: &OverlayRuntime,
    cfg: &ModConfig,
    telemetry: &crate::overlay_state::OverlayTelemetry,
) {
    let now = telemetry.elapsed_secs;
    let dp = ctx.dp;
    let state = &rt.studio.world;
    let item = ctx.id == ModId::ItemPhysics;
    let w = (ctx.w * 0.395).min(380. * dp);
    let x = ctx.x + ctx.w - w;
    let y = ctx.y_top + 38. * dp;
    let h = (w * 0.755).min(ctx.y_bottom - y - 110. * dp);
    ctx.w = x - ctx.x - 20. * dp;
    let mouse = [ctx.mouse_x, ctx.mouse_y];

    let rect = [x, y, w, h];
    super::avatar_panel::studio_background(ctx.canvas, rect, dp, ctx.accent, 0., !item);
    let still = rt.store.prefs.reduce_motion;
    let mut custom = state.custom;
    let mut phase = "";
    if item {
        detail::command(
            ctx.canvas,
            ctx.ui,
            [x + w - 90. * dp, ctx.y_top + 6. * dp, 90. * dp, 28. * dp],
            mouse,
            dp,
            Some(IconKind::Reset),
            "Replay",
            HitAction::Studio(StudioAction::ReplayDrop),
            ctx.accent,
            false,
            Part::Tool(4),
        );
        let t = scene_time(state, still, now);
        phase = if t < IMPACT {
            "In flight"
        } else if !custom {
            "Floating"
        } else if t < IMPACT + cfg.items.landing_ticks() as f32 / 20. && (cfg.items.bounce || cfg.items.settle) {
            "Landing"
        } else {
            "At rest"
        };
        ctx.ui.hits.push(super::HitRegion::new([x, y, w, h], HitAction::Studio(StudioAction::ReplayDrop)));
        let light = ctx.canvas.light;
        ctx.canvas.push_solid(|d| stand(d, rect, ctx.accent, light));
        if let Some(frame) = &telemetry.world
            && !frame.item.is_empty()
        {
            phase = frame.phase;
            game_drop(ctx.canvas, rect, frame);
        } else {
            let p = pose(t, custom, cfg.items);
            ctx.canvas
                .push_solid(|d| drop_scene(d, rect, p));
        }
    } else {
        // Color-picker changes can be previewed before the user commits them.
        custom |= cfg.effects != state.effects || cfg.style.chroma != state.chroma;
        detail::command(
            ctx.canvas,
            ctx.ui,
            [x + w - 111. * dp, ctx.y_top + 5. * dp, 111. * dp, 28. * dp],
            mouse,
            dp,
            Some(IconKind::Reset),
            "Reset view",
            HitAction::Studio(StudioAction::Avatar(super::AvatarAction::Reset)),
            ctx.accent,
            false,
            Part::Tool(30),
        );
        ctx.ui.hits.push(super::HitRegion::new(
            [x, y, w, h],
            HitAction::Studio(StudioAction::Avatar(super::AvatarAction::Orbit)),
        ));
        let faces = orbit_block([x + w * 0.5, y + h * 0.5], h, rt.studio.viewer.camera());
        if let Some(skin) = telemetry.world.as_ref().and_then(|frame| frame.block.as_ref()) {
            textured_block(
                ctx.canvas.current_list_mut(crate::screens::ScreenTexture::BlockAtlas),
                &faces,
                skin,
            );
        } else {
            ctx.canvas.push_solid(|d| block(d, &faces, state.material));
        }
        ctx.canvas.push_solid(|d| selection(d, &faces, cfg, custom, if still { 0. } else { now }));
    }
    let bar = y + h + 10. * dp;
    let label = if item {
        "Item Physics"
    } else {
        "Block Highlight"
    };
    detail::segments(
        ctx.canvas,
        ctx.ui,
        [x, bar, w, 34. * dp],
        mouse,
        dp,
        140,
        &["Vanilla", label],
        custom as usize,
        ctx.accent,
        |i| HitAction::Studio(StudioAction::Compare(i == 1)),
    );
    {
        detail::segments(
            ctx.canvas,
            ctx.ui,
            [x, bar + 41. * dp, w, 32. * dp],
            mouse,
            dp,
            141,
            if item {&["Sword", "Pickaxe", "Pearl"]} else {&["Grass", "Stone", "Wood"]},
            state.material,
            ctx.accent,
            |i| HitAction::Studio(StudioAction::Material(i)),
        );
    }
    let footer = bar + 82. * dp;
    let status = match (item, custom == cfg.enabled) {
        (true, true) => format!("{phase}  ·  Click scene to replay"),
        (true, false) => format!("{phase}  ·  Preview only"),
        (false, true) => "Drag to rotate  ·  Scroll to zoom".to_owned(),
        (false, false) => "Preview only  ·  Mod unchanged".to_owned(),
    };
    ctx.canvas.text_centered_in(
        x,
        footer,
        w,
        20. * dp,
        12.5 * dp,
        false,
        true,
        &status,
        INK_2,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        modern_font::ModernFontAtlas,
        overlay_state::OverlayTelemetry,
        overlay_ui::{
            HitAction, OverlayInput, OverlayUiState, build_overlay_full_batches,
            handle_overlay_input,
        },
        vanilla_hud::ScaledResolution,
    };
    #[test]
    fn only_physics_comes_to_rest_and_bounce_is_optional() {
        let options = ItemPhysicsOptions::default();
        for speed in [0, 25, 100, 200] {
            for settle in [false, true] {
                for bounce in [false, true] {
                    let opts = ItemPhysicsOptions {
                        spin_speed: speed,
                        bounce,
                        settle,
                        ..options
                    };
                    let landed = pose(IMPACT + SETTLE + 0.001, true, opts);
                    assert!((landed.height - 1. / 36.).abs() < 0.0001);
                    assert_eq!(landed.pitch, -FRAC_PI_2);
                    assert_eq!(landed.height, pose(50., true, opts).height);
                    assert_eq!(landed.pitch, pose(50., true, opts).pitch);
                    for i in 0..90 {
                        let p = pose(i as f32 / 60., true, opts);
                        let mut d = UiDrawList::new();
                        blade(&mut d, [190., 287. * 0.668], 380. * 0.247, p);
                        assert!(!d.vertices.is_empty());
                        assert!(d.vertices.iter().all(|v| v.pos[0] > 0.
                            && v.pos[0] < 380.
                            && v.pos[1] > 0.
                            && v.pos[1] < 287.));
                    }
                }
            }
        }
        let quiet = ItemPhysicsOptions {
            bounce: false,
            ..options
        };
        let t = IMPACT + SETTLE * 0.5;
        assert!(pose(t, true, options).height > pose(t, true, quiet).height);
        assert!(pose(0., true, options).height > pose(0.6, true, options).height);
        assert_ne!(pose(4., false, options).yaw, pose(5., false, options).yaw);
        assert_ne!(
            pose(4., false, options).height,
            pose(5., false, options).height
        );
    }

    #[test]
    fn outline_uses_real_opacity_width_and_fill() {
        let mut cfg = ModConfig::default_for(ModId::BlockHighlight);
        cfg.effects.color = [36, 169, 223];
        cfg.effects.fill_opacity = 31;
        cfg.effects.strength = 75;
        let mut d = UiDrawList::new();
        let faces = cube(150., 80., 190., 120.);
        for width in [1, 4, 8] {
            d.vertices.clear();
            d.indices.clear();
            cfg.effects.outline_width = width;
            selection(&mut d, &faces, &cfg, true, 0.);
            assert_eq!(d.quad_count(), 15);
            assert!((d.vertices[0].color[3] - 0.31).abs() < 0.001);
            assert_eq!(d.vertices[4].color, cfg.effect_rgba(0.));
            assert_eq!(d.vertices[7].pos, uv(&faces[0], 0., width as f32 / 128.));
        }
        cfg.effects.strength = 0;
        cfg.effects.fill_opacity = 0;
        d.vertices.clear();
        d.indices.clear();
        selection(&mut d, &faces, &cfg, true, 0.);
        assert!(d.vertices.is_empty());
        selection(&mut d, &faces, &cfg, false, 0.);
        assert_eq!(d.quad_count(), 12);
    }

    #[test]
    fn precise_values_use_the_active_mod_and_reset_on_right_click() {
        use crate::overlay_state::SliderTarget::*;
        let font = ModernFontAtlas::try_load_bundled().unwrap();
        for (id, target, text) in [
            (ModId::ItemPhysics, ItemYaw, "-127"),
            (ModId::BlockHighlight, OutlineGap, "73"),
            (ModId::WavyCapes, CapeSpeed, "178"),
        ] {
            let mut rt = OverlayRuntime::default();
            let mut ui = OverlayUiState::default();
            rt.open_menu();
            rt.active_mod_settings = Some(id);
            if id == ModId::ItemPhysics {
                rt.store.profile_mut().get_mut(id).items.item_fixed_yaw = true;
            }
            let before = rt.store.profile().clone();
            build_overlay_full_batches(&mut rt, &mut ui, &OverlayTelemetry::default(),
                ScaledResolution::new(1440,840,0,false), -1., -1., Some(&font));
            let hit = ui.hits.iter().find(|h| matches!(h.action, HitAction::EditValue(t) if t == target)).unwrap();
            let click = |right| OverlayInput { right_pressed:right, left_pressed:!right,
                mouse_x:hit.x+hit.w*0.5, mouse_y:hit.y+hit.h*0.5, ..Default::default() };
            handle_overlay_input(&mut rt,&ui,&click(false),"");
            assert!(rt.studio.value_edit.is_some());
            handle_overlay_input(&mut rt,&ui,&OverlayInput { paste_text:Some(text), enter_pressed:true,
                ..Default::default() }, "");
            let cfg = rt.store.profile().get(id);
            match id {
                ModId::ItemPhysics => assert_eq!(cfg.items.item_yaw, -127),
                ModId::BlockHighlight => assert_eq!(cfg.effects.outline_gap, 73),
                _ => assert_eq!(cfg.effects.cape_speed, 178),
            }
            handle_overlay_input(&mut rt,&ui,&click(true),"");
            assert_eq!(rt.store.profile(), &before);
        }
    }

    #[test]
    fn comparisons_and_replay_are_temporary_and_reopen_correctly() {
        let font = ModernFontAtlas::try_load_bundled().unwrap();
        for id in [ModId::ItemPhysics, ModId::BlockHighlight] {
            for (w, h) in [
                (854, 480),
                (1280, 720),
                (1440, 840),
                (1920, 1080),
                (3840, 2160),
            ] {
                let mut rt = OverlayRuntime::default();
                rt.open_menu();
                rt.active_mod_settings = Some(id);
                rt.store.profile_mut().get_mut(id).enabled = false;
                let before = rt.store.clone();
                let mut ui = OverlayUiState::default();
                let draw = |rt: &mut OverlayRuntime, ui: &mut OverlayUiState, t| {
                    let frame = build_overlay_full_batches(
                        rt,
                        ui,
                        &OverlayTelemetry {
                            elapsed_secs: t,
                            ..Default::default()
                        },
                        ScaledResolution::new(w, h, 0, false),
                        -1.,
                        -1.,
                        Some(&font),
                    );
                    assert!(frame.batches.iter().all(|(_, d)| {
                        d.vertices
                            .iter()
                            .all(|v| v.pos.iter().all(|p| p.is_finite()))
                    }));
                };
                let click = |rt: &mut OverlayRuntime, ui: &OverlayUiState, a, now| {
                    let hit = ui
                        .hits
                        .iter()
                        .find(|r| matches!(r.action,HitAction::Studio(b) if b==a))
                        .unwrap();
                    let [left, top, width, height] = ui.scroll_area.unwrap();
                    assert!(
                        hit.x >= left
                            && hit.x + hit.w <= left + width + 0.1
                            && hit.y >= top
                            && hit.y + hit.h <= top + height + 0.1
                    );
                    assert!(
                        ui.hits
                            .iter()
                            .filter(|r| matches!(
                                r.action,
                                HitAction::DragSlider(..)
                                    | HitAction::ToggleField(..)
                                    | HitAction::PickColor(..)
                            ))
                            .all(|r| r.x + r.w < hit.x)
                    );
                    handle_overlay_input(
                        rt,
                        ui,
                        &OverlayInput {
                            left_pressed: true,
                            mouse_x: hit.x + hit.w * 0.5,
                            mouse_y: hit.y + hit.h * 0.5,
                            now_secs: now,
                            ..Default::default()
                        },
                        "",
                    );
                };
                draw(&mut rt, &mut ui, 1.);
                assert!(!rt.studio.world.custom);
                click(&mut rt, &ui, StudioAction::Compare(true), 2.);
                draw(&mut rt, &mut ui, 2.1);
                assert!(rt.studio.world.custom);
                if id == ModId::ItemPhysics {
                    click(&mut rt, &ui, StudioAction::ReplayDrop, 4.);
                    assert_eq!(rt.studio.world.start, 4.);
                } else {
                    click(&mut rt, &ui, StudioAction::Material(2), 4.);
                    assert_eq!(rt.studio.world.material, 2);
                }
                assert_eq!(rt.store, before);
                assert!(!rt.dirty_save);
                rt.active_mod_settings = None;
                draw(&mut rt, &mut ui, 5.);
                rt.active_mod_settings = Some(id);
                draw(&mut rt, &mut ui, 7.);
                assert!(!rt.studio.world.custom);
                assert_eq!(rt.studio.world.start, 7.);
                rt.toggle_mod(id, "", 7.1);
                draw(&mut rt, &mut ui, 7.11);
                assert!(rt.studio.world.custom);
                assert_eq!(rt.studio.world.start, 7.11);
            }
        }
    }
}
