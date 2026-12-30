//! Local, reversible previews for post effects and zoom. Never change the mod
//! configuration in response to interaction with a sample.
use super::{
    HitAction, HitRegion, INK_2, NATIVE_SCENES, OverlayInput, OverlayUiState, WHITE,
    canvas::Canvas,
    detail::{self, Part},
    motion::alpha,
    rows::SettingsRowCtx,
};
use crate::{
    details::Field,
    overlay_state::{ModConfig, ModId, OverlayMode, OverlayPage, OverlayRuntime},
    screens::ScreenTexture,
};

pub const ROOM_KEY: u64 = u64::from_be_bytes(*b"VlkRoom1");
/// Width of the uncropped 16:9 room in blocks at the sign plane.
pub const ROOM_WIDTH: f32 = 8.8;
pub const GRADED_SCENE: u64 = u64::from_be_bytes(*b"VlkGrade");

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EffectAction {
    Image,
    Scene(usize),
    Zoom(bool),
    Playback,
    Reset,
}
#[derive(Clone, Debug)]
pub(super) struct Preview {
    owner: Option<ModId>,
    scene: usize,
    split: f32,
    center: [f32; 2],
    dragging: bool,
    zoomed: bool,
    zoom: f32,
    playing: bool,
    time: f32,
    last: Option<f64>,
}
impl Default for Preview {
    fn default() -> Self {
        Self {
            owner: None,
            scene: 0,
            split: 0.5,
            center: [0.5, 0.5],
            dragging: false,
            zoomed: true,
            zoom: 1.,
            playing: true,
            time: 0.,
            last: None,
        }
    }
}
pub(super) fn supports(id: ModId) -> bool {
    matches!(id, ModId::Zoom | ModId::ColorCorrection | ModId::MotionBlur)
}
fn owner(rt: &OverlayRuntime) -> Option<ModId> {
    if rt.mode != OverlayMode::Menu
        || rt.page != OverlayPage::Mods
        || !(rt.store.prefs.native_menu
            || rt.store.prefs.menu_style == crate::overlay_state::MenuStyle::Modern)
    {
        return None;
    }
    rt.active_mod_settings.filter(|&id| supports(id))
}
pub(super) fn scene(rt: &OverlayRuntime) -> Option<usize> {
    let id = owner(rt)?;
    let p = &rt.studio.effect;
    if id == ModId::Zoom {
        return None;
    }
    Some(p.scene)
}

pub(super) fn sync(rt: &mut OverlayRuntime, now: f64) {
    let current = owner(rt);
    let p = &mut rt.studio.effect;
    if p.owner != current {
        *p = Preview {
            owner: current,
            scene: p.scene,
            playing: !rt.store.prefs.reduce_motion,
            ..Default::default()
        };
    }
    let Some(id) = current else {
        return;
    };
    if rt.studio.palette.is_some() || rt.color_picker.is_some() {
        p.dragging = false;
    }
    let dt = p
        .last
        .replace(now)
        .map_or(0., |prev| (now - prev).clamp(0., 0.1) as f32);
    if p.playing
        && id == ModId::MotionBlur
        && rt.color_picker.is_none()
        && rt.studio.palette.is_none()
    {
        p.time += dt;
    }
    if id == ModId::Zoom {
        let cfg = rt.store.profile().get(id);
        let target = if p.zoomed {
            cfg.zoom.factor.clamp(2., 8.)
        } else {
            1.
        };
        if rt.store.prefs.reduce_motion || !cfg.zoom.smooth || (p.zoom - target).abs() < 0.005 {
            p.zoom = target;
        } else {
            p.zoom += (target - p.zoom) * (dt * cfg.val(Field::ZoomSpeed) as f32).clamp(0., 1.);
        }
    }
}

pub(super) fn apply(rt: &mut OverlayRuntime, action: EffectAction) {
    let p = &mut rt.studio.effect;
    match action {
        EffectAction::Scene(i) => {
            if p.owner == Some(ModId::Zoom) { return; }
            p.scene = i.min(NATIVE_SCENES.len() - 1);
            p.center = [0.5; 2];
        }
        EffectAction::Zoom(v) => p.zoomed = v,
        EffectAction::Playback => p.playing = !p.playing,
        EffectAction::Reset => {
            p.split = 0.5;
            p.center = [0.5; 2];
            p.time = 0.;
        }
        EffectAction::Image => return,
    }
    rt.invalidate();
}
pub(super) fn input(rt: &mut OverlayRuntime, ui: &OverlayUiState, i: &OverlayInput<'_>) -> bool {
    let Some(id) = owner(rt) else {
        return false;
    };
    if rt.dragging_slider.is_some()
        || rt.capturing_keybind.is_some()
        || rt.dragging_glass
        || i.escape_pressed
    {
        rt.studio.effect.dragging = false;
        return false;
    }
    let p = &mut rt.studio.effect;
    let Some(hit) = ui
        .hits
        .iter()
        .rev()
        .find(|h| h.action == HitAction::Effect(EffectAction::Image))
    else {
        p.dragging = false;
        return false;
    };
    if i.right_pressed && hit.contains(i.mouse_x, i.mouse_y) {
        p.dragging = false;
        apply(rt, EffectAction::Reset);
        return true;
    }
    if i.left_pressed {
        p.dragging = hit.contains(i.mouse_x, i.mouse_y);
    }
    if !p.dragging {
        return false;
    }
    if i.left_released || !(i.left_down || i.left_pressed) {
        p.dragging = false;
        return false;
    }
    let x = ((i.mouse_x - hit.x) / hit.w.max(1.)).clamp(0., 1.);
    let y = ((i.mouse_y - hit.y) / hit.h.max(1.)).clamp(0., 1.);
    if id == ModId::Zoom {
        p.center = [x, y];
        p.zoomed = true;
    } else {
        p.split = x.clamp(0.055, 0.945);
    }
    rt.invalidate();
    true
}

// Slice only the rounded corners. Both sides of a comparison share one UV
// transform, so the separator always tracks the same point in the scene.
pub(super) fn image(
    c: &mut Canvas<'_>,
    key: u64,
    [x, y, w, h]: [f32; 4],
    radius: f32,
    uv: [f32; 4],
    range: [f32; 2],
    opacity: f32,
) {
    rounded_slices(w, h, radius, |left, top, right, bottom| {
        let l = left.max(w * range[0]);
        let r = right.min(w * range[1]);
        if r > l {
            let tx = |z: f32| uv[0] + (uv[2] - uv[0]) * z / w;
            let ty = |z: f32| uv[1] + (uv[3] - uv[1]) * z / h;
            c.current_list_mut(ScreenTexture::DynamicUiIcon(key))
                .push_textured_rect(
                    x + l,
                    y + top,
                    r - l,
                    bottom - top,
                    [tx(l), ty(top), tx(r), ty(bottom)],
                    alpha(WHITE, opacity),
                );
        }
    });
}

pub(super) fn rounded_slices(w: f32, h: f32, radius: f32, mut draw: impl FnMut(f32, f32, f32, f32)) {
    let rows = radius.round().clamp(1., 24.).min(w.min(h) * 0.5) as usize;
    let r = rows as f32;
    if h > r * 2. {
        draw(0., r, w, h - r);
    }
    for n in 0..rows {
        let t = n as f32;
        let edge = r - (r * r - (r - t - 0.5).powi(2)).max(0.).sqrt();
        draw(edge, t, w - edge, t + 1.);
        draw(edge, h - t - 1., w - edge, h - t);
    }
}

// Use the pack's sign sheet and glyphs directly so the lettering stays crisp
// even at 8x. Clip every layer to the same viewport while panning.
fn wall_sign(c: &mut Canvas<'_>, [x, y, w, h]: [f32; 4], radius: f32, uv: [f32; 4]) {
    use crate::{
        nametags_and_signs::UV_SIGN_BOARD_FRONT,
        quad::{glyph_advance, glyph_uv},
    };
    let cx = (0.5 - uv[0]) * w / (uv[2] - uv[0]);
    let cy = (0.5 - uv[1]) * h / (uv[3] - uv[1]);
    let size = w / ((uv[2] - uv[0]) * ROOM_WIDTH);
    let mut stamp = |tex, l: f32, t: f32, width: f32, height: f32, src: [f32; 4], color| {
        let tx = |z: f32| src[0] + (src[2] - src[0]) * (z - l) / width;
        let ty = |z: f32| src[1] + (src[3] - src[1]) * (z - t) / height;
        rounded_slices(w, h, radius, |x0, y0, x1, y1| {
            let (a, b) = (x0.max(l), y0.max(t));
            let (d, e) = (x1.min(l + width), y1.min(t + height));
            if d > a && e > b {
                c.current_list_mut(tex).push_textured_rect(
                    x + a,
                    y + b,
                    d - a,
                    e - b,
                    [tx(a), ty(b), tx(d), ty(e)],
                    color,
                );
            }
        });
    };
    stamp(
        ScreenTexture::EntitySign,
        cx - size * 0.5,
        cy - size * 0.25,
        size,
        size * 0.5,
        UV_SIGN_BOARD_FRONT,
        WHITE,
    );
    let text = b"TEST";
    let advance = text.iter().copied().map(glyph_advance).sum::<f32>();
    let pixel = size / (advance * 1.8).max(44.);
    let mut left = cx - (advance - 1.) * pixel * 0.5;
    for &ch in text {
        stamp(
            ScreenTexture::FontAscii,
            left,
            cy - 3.5 * pixel,
            8. * pixel,
            8. * pixel,
            glyph_uv(ch),
            [0.09, 0.055, 0.025, 1.],
        );
        left += glyph_advance(ch) * pixel;
    }
}

pub(super) fn view([w, h]: [f32; 2], scale: f32, [cx, cy]: [f32; 2]) -> [f32; 4] {
    let aspect = w / h * 9. / 16.;
    let dx = 0.5 * aspect.min(1.) / scale;
    let dy = 0.5 * (1. / aspect).min(1.) / scale;
    let x = cx.clamp(dx, 1. - dx);
    let y = cy.clamp(dy, 1. - dy);
    [x - dx, y - dy, x + dx, y + dy]
}

fn motion(c: &mut Canvas<'_>, key: u64, rect: [f32; 4], r: f32, p: &Preview, cfg: &ModConfig) {
    let [_, _, w, h] = rect;
    let pan = |t: f32| 0.5 + 0.19 * (t * 2.35).sin();
    let frame = |t| view([w, h], 1.6, [pan(t), 0.50]);
    let current = frame(p.time);
    image(c, key, rect, r, current, [0., 1.], 1.);
    if cfg.effects.strength == 0 {
        return;
    }
    let right = [p.split, 1.];
    if cfg.mode == 0 {
        // Exponentially weighted past views sampled on the game's 144 Hz clock.
        let retention = (69 + 3 * cfg.effects.phosphor_level()) as f32 / 100.;
        let mut sum = 1.;
        for n in 1..=12 {
            let weight = retention.powi(n);
            sum += weight;
            image(
                c,
                key,
                rect,
                r,
                frame(p.time - n as f32 / 144.),
                right,
                weight / sum,
            );
        }
    } else {
        let dx = 0.19 * 2.35 * (2.35 * p.time).cos() * 0.012 * cfg.effects.strength.min(100) as f32
            / 100.;
        for n in 1..=8 {
            let d = dx * ((n + 1) / 2) as f32 * if n % 2 == 0 { 0.25 } else { -0.25 };
            image(
                c,
                key,
                rect,
                r,
                [current[0] + d, current[1], current[2] + d, current[3]],
                right,
                1. / (n + 1) as f32,
            );
        }
    }
}

fn badge(c: &mut Canvas<'_>, text: &str, x: f32, y: f32, dp: f32, right: bool) {
    let width = c.measure(12.5 * dp, true, true, text) + 20. * dp;
    let left = if right { x - width } else { x };
    c.push_solid(|d| {
        d.push_rounded_rect(
            left,
            y,
            width,
            24. * dp,
            7. * dp,
            [0.033, 0.043, 0.075, 0.82],
        )
    });
    let light = c.light;
    c.light = false;
    c.text_centered_in(
        left,
        y,
        width,
        24. * dp,
        12.5 * dp,
        true,
        true,
        text,
        WHITE,
        false,
    );
    c.light = light;
}

pub(super) fn panel(ctx: &mut SettingsRowCtx<'_, '_>, rt: &OverlayRuntime, cfg: &ModConfig) {
    let dp = ctx.dp;
    let p = &rt.studio.effect;
    let id = ctx.id;
    let zoom = id == ModId::Zoom;
    let moving = id == ModId::MotionBlur;
    let w = (ctx.w * 0.405).min(410. * dp);
    let x = ctx.x + ctx.w - w;
    let y = ctx.y_top + 38. * dp;
    let h = (w * 0.64).min(ctx.y_bottom - y - 110. * dp);
    ctx.w = x - ctx.x - 22. * dp;
    let mouse = [ctx.mouse_x, ctx.mouse_y];
    let rect = [x, y, w, h];
    let radius = ctx.canvas.metrics.radius(14.) * dp;
    let key = if zoom { ROOM_KEY } else { NATIVE_SCENES[p.scene] };
    let c = &mut *ctx.canvas;
    let action = if moving {
        EffectAction::Playback
    } else {
        EffectAction::Reset
    };
    let label = if moving {
        if p.playing { "Pause" } else { "Play" }
    } else if zoom {
        "Recenter"
    } else {
        "Center split"
    };
    detail::command(
        c,
        ctx.ui,
        [x + w - 109. * dp, ctx.y_top + 3. * dp, 109. * dp, 29. * dp],
        mouse,
        dp,
        if moving {
            None
        } else {
            Some(super::icons::IconKind::Reset)
        },
        label,
        HitAction::Effect(action),
        ctx.accent,
        false,
        Part::Tool(17),
    );
    let hit = HitRegion::new([x, y, w, h], HitAction::Effect(EffectAction::Image));
    let hot = ctx.ui.motion.over(
        Part::CompareHandle,
        hit.contains(mouse[0], mouse[1]) || p.dragging,
    );
    ctx.ui.hits.push(hit);
    if zoom {
        let uv = view([w, h], p.zoom, p.center);
        image(c, key, rect, radius, uv, [0., 1.], 1.);
        wall_sign(c, rect, radius, uv);
        badge(
            c,
            &format!("{:.1}×", p.zoom),
            x + 10. * dp,
            y + 10. * dp,
            dp,
            false,
        );
    } else {
        if moving {
            motion(c, key, rect, radius, p, cfg);
        } else {
            let uv = view([w, h], 1., [0.5, 0.5]);
            image(c, key, rect, radius, uv, [0., p.split], 1.);
            image(c, GRADED_SCENE, rect, radius, uv, [p.split, 1.], 1.);
        }
        let line = x + p.split * w;
        let mid = y + h * 0.5;
        let r = (12. + hot * 2.) * dp;
        c.push_solid(|d| {
            d.push_rect(line - 1.6 * dp, y, 3.2 * dp, h, [0., 0., 0., 0.36]);
            d.push_rect(line - 0.8 * dp, y, 1.6 * dp, h, WHITE);
            d.push_circle(line, mid, r + dp, [0., 0., 0., 0.42]);
            d.push_circle(line, mid, r, WHITE);
            for sign in [-1., 1.] {
                for side in [-1., 1.] {
                    d.push_solid_line(
                        line + sign * 3. * dp,
                        mid + side * 3. * dp,
                        line + sign * 6. * dp,
                        mid,
                        1.55 * dp,
                        0.4 * dp,
                        super::DARK_INK,
                    );
                }
            }
        });
        if p.split * w > 90. * dp {
            badge(c, "Before", x + 10. * dp, y + 10. * dp, dp, false);
        }
        if (1. - p.split) * w > 90. * dp {
            badge(c, "After", x + w - 10. * dp, y + 10. * dp, dp, true);
        }
    }
    c.push_solid(|d| {
        d.push_rounded_border(x, y, w, h, radius, false, alpha(WHITE, 0.22 + hot * 0.14))
    });
    let bar = y + h + 10. * dp;
    if zoom {
        detail::segments(
            c,
            ctx.ui,
            [x, bar, w, 34. * dp],
            mouse,
            dp,
            610,
            &["Normal", "Zoom"],
            p.zoomed as usize,
            ctx.accent,
            |i| HitAction::Effect(EffectAction::Zoom(i == 1)),
        );
    } else {
        detail::segments(
            c,ctx.ui,[x,bar,w,34.*dp],mouse,dp,611,
            &["Sunset","Snow","Night","Lake"],
            p.scene,ctx.accent,|i|HitAction::Effect(EffectAction::Scene(i)),
        );
    }
    let hint = if zoom {
        "Drag to aim  ·  Right-click to recenter"
    } else if moving {
        "Sample pan  ·  Drag the divider to compare"
    } else {
        "Drag the divider to compare colors"
    };
    c.text_centered_in(
        x,
        bar + 41. * dp,
        w,
        24. * dp,
        13. * dp,
        false,
        true,
        hint,
        INK_2,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ScaledResolution,
        overlay_state::OverlayTelemetry,
        overlay_ui::{build_overlay_full_batches, handle_overlay_input},
    };

    fn draw(rt: &mut OverlayRuntime, ui: &mut OverlayUiState, now: f64) {
        let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
        let batches = build_overlay_full_batches(
            rt,
            ui,
            &OverlayTelemetry {
                elapsed_secs: now,
                ..Default::default()
            },
            ScaledResolution::new(854, 480, 0, false),
            -1.,
            -1.,
            Some(&font),
        );
        for (tex, batch) in batches.batches {
            if let ScreenTexture::DynamicUiIcon(key) = tex
                && (NATIVE_SCENES.contains(&key) || key == GRADED_SCENE)
            {
                for vertex in &batch.vertices {
                    if vertex.uv[0] >= 0. && vertex.uv[1] >= 0. {
                        assert!(vertex.uv.iter().all(|v| (-0.001..=1.001).contains(v)));
                    }
                }
            }
        }
    }

    fn click(rt: &mut OverlayRuntime, ui: &OverlayUiState, action: EffectAction, x: f32, y: f32) {
        let hit = ui
            .hits
            .iter()
            .find(|h| h.action == HitAction::Effect(action))
            .unwrap();
        let input = OverlayInput {
            mouse_x: hit.x + hit.w * x,
            mouse_y: hit.y + hit.h * y,
            left_pressed: true,
            left_down: true,
            ..Default::default()
        };
        handle_overlay_input(rt, ui, &input, "");
        handle_overlay_input(
            rt,
            ui,
            &OverlayInput {
                left_released: true,
                ..Default::default()
            },
            "",
        );
    }

    #[test]
    fn previews_are_interactive_and_do_not_change_settings() {
        for native in [true, false] {
            for id in [ModId::Zoom, ModId::MotionBlur, ModId::ColorCorrection] {
                let mut rt = OverlayRuntime::default();
                rt.open_menu();
                rt.store.prefs.native_menu = native;
                rt.store.prefs.reduce_motion = true;
                rt.active_mod_settings = Some(id);
                let before = rt.store.clone();
                let mut ui = OverlayUiState::default();
                draw(&mut rt, &mut ui, 1.);
                if id != ModId::Zoom {
                    click(&mut rt, &ui, EffectAction::Scene(3), 0.5, 0.5);
                    assert_eq!(scene(&rt), Some(3));
                }
                click(&mut rt, &ui, EffectAction::Image, 0.76, 0.35);
                draw(&mut rt, &mut ui, 2.);
                if id == ModId::Zoom {
                    assert!((rt.studio.effect.center[0] - 0.76).abs() < 0.001);
                    click(&mut rt, &ui, EffectAction::Zoom(false), 0.5, 0.5);
                    draw(&mut rt, &mut ui, 3.);
                    assert_eq!(rt.studio.effect.zoom, 1.);
                } else {
                    assert!((rt.studio.effect.split - 0.76).abs() < 0.001);
                }
                if id == ModId::MotionBlur {
                    assert_eq!(rt.studio.effect.time, 0.);
                    click(&mut rt, &ui, EffectAction::Playback, 0.5, 0.5);
                    draw(&mut rt, &mut ui, 3.);
                    assert!(rt.studio.effect.time > 0.);
                } else {
                    click(&mut rt, &ui, EffectAction::Reset, 0.5, 0.5);
                    assert_eq!(rt.studio.effect.split, 0.5);
                    assert_eq!(rt.studio.effect.center, [0.5; 2]);
                }
                assert_eq!(before, rt.store);
                rt.close();
                assert_eq!(scene(&rt), None);
            }
        }
    }

    #[test]
    fn only_zoom_uses_room_and_has_no_scene_selector() {
        let mut rt = OverlayRuntime::default();
        rt.store.prefs.reduce_motion = true;
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::Zoom);
        let before = rt.store.clone();
        let mut ui = OverlayUiState::default();
        draw(&mut rt, &mut ui, 1.);
        assert_eq!(scene(&rt), None);
        assert!(ui.hits.iter().all(|h| !matches!(h.action,HitAction::Effect(EffectAction::Scene(_)))));
        apply(&mut rt, EffectAction::Scene(1));
        assert_eq!(scene(&rt), None);
        for id in [ModId::MotionBlur, ModId::ColorCorrection] {
            rt.active_mod_settings = Some(id);
            draw(&mut rt, &mut ui, 4.);
            let scenes:Vec<_>=ui.hits.iter().filter_map(|h|if let HitAction::Effect(EffectAction::Scene(i))=h.action {Some(i)}else{None}).collect();
            assert_eq!(scenes,vec![0,1,2,3],"{id:?}");
            assert_eq!(scene(&rt), Some(0));
        }
        assert_eq!(before, rt.store);
    }

    #[test]
    fn sign_and_letters_stay_in_the_viewport_when_zoomed_or_panned() {
        for (w, h) in [(168., 110.), (410., 260.), (360., 125.)] {
            for factor in [1., 2., 4., 8.] {
                for center in [[0.5, 0.5], [0.42, 0.44], [0.55, 0.55], [1., 0.]] {
                    let mut c = Canvas::new(None);
                    wall_sign(&mut c, [16., 40., w, h], 12., view([w, h], factor, center));
                    let batches = &c.batches.batches;
                    if center == [0.5; 2] {
                        assert!(batches.iter().any(|(t, _)| *t == ScreenTexture::EntitySign));
                        assert!(
                            batches
                                .iter()
                                .any(|(t, b)| *t == ScreenTexture::FontAscii
                                    && b.vertices.len() >= 16)
                        );
                    }
                    for (_, batch) in batches {
                        for v in &batch.vertices {
                            assert!((16. ..=16. + w).contains(&v.pos[0]));
                            assert!((40. ..=40. + h).contains(&v.pos[1]));
                            assert!(v.uv.iter().all(|n| (0. ..=1.).contains(n)));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn dragging_stays_captured_and_zoom_view_is_bounded() {
        for scale in [1., 2., 4., 8.] {
            for point in [[0., 0.], [1., 1.], [0.2, 0.8]] {
                let uv = view([410., 260.], scale, point);
                assert!(uv.iter().all(|u| (0. ..=1.).contains(u)));
                assert!(((uv[3] - uv[1]) * scale - 1.).abs() < 0.0001);
            }
        }
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::ColorCorrection);
        let mut ui = OverlayUiState::default();
        draw(&mut rt, &mut ui, 1.);
        let h = ui
            .hits
            .iter()
            .find(|h| h.action == HitAction::Effect(EffectAction::Image))
            .unwrap();
        handle_overlay_input(
            &mut rt,
            &ui,
            &OverlayInput {
                mouse_x: h.x + h.w * 0.5,
                mouse_y: h.y + h.h * 0.5,
                left_pressed: true,
                left_down: true,
                ..Default::default()
            },
            "",
        );
        handle_overlay_input(
            &mut rt,
            &ui,
            &OverlayInput {
                mouse_x: -100.,
                mouse_y: 5.,
                left_down: true,
                ..Default::default()
            },
            "",
        );
        assert_eq!(rt.studio.effect.split, 0.055);
        assert!(rt.dragging_slider.is_none());
        handle_overlay_input(
            &mut rt,
            &ui,
            &OverlayInput {
                left_released: true,
                ..Default::default()
            },
            "",
        );
        assert!(!rt.studio.effect.dragging);
    }
}
