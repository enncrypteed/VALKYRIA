//! Center the wordmark and all four rows as one unit.
use super::*;
use crate::modern_font::{PINNED_MODERN_FONT_ATLAS_KEY, Symbol, wordmark_uv};
use crate::options_view::{ButtonStyle, custom_button};
use crate::overlay_ui::frost::wash;
use MainMenuAction::*;

type Rect = (i32, i32, i32, i32);

pub(super) fn buttons(res: ScaledResolution) -> [(MainMenuAction, Rect); 6] {
    let x = res.scaled_width as i32 / 2 - 100;
    let y = res.scaled_height as i32 / 2 - 26;
    // Keep this order in sync with MAIN_MENU_ACTIONS and the sixth animation slot.
    [
        (Singleplayer, (x, y, 200, 20)),
        (Multiplayer, (x, y + 25, 200, 20)),
        (Options, (x, y + 79, 85, 20)),
        (Quit, (x + 115, y + 79, 85, 20)),
        (Language, (x + 90, y + 79, 20, 20)),
        (Mods, (x, y + 50, 200, 20)),
    ]
}

// Only compress the painted surface and its blur. Keep glyphs pixel-aligned
// and hit-test the original rectangle, even at the outermost pixel.
pub(super) fn surface_rect(
    motion: &MainMenuMotion, action: MainMenuAction, rect: Rect, scale: f32,
) -> [f32; 4] {
    let (x, y, w, h) = rect;
    let [x, y, w, h] = [x, y, w, h].map(|v| v as f32 * scale);
    if motion.pressed != Some(action) || motion.reduce_motion {
        return [x, y, w, h];
    }
    let dy = (0.5 * scale).round();
    let dx = (0.005 * w).round().max(dy);
    [x + dx, y + dy, w - 2. * dx, h - 2. * dy]
}

fn glass_button(
    list: &mut UiDrawList, rect: [f32; 4], scale: f32, style: ButtonStyle, hover: f32, pressed: bool,
) {
    let [x, y, w, h] = rect;
    let radius = 4.8 * scale;
    let light = style.dark_text();
    let strength = if pressed { 1. } else { hover };
    let tint = if pressed { 0.21 } else { 0.14 * hover };
    let opacity = style.fill[3] + (1. - style.fill[3]) * (0.22 + 0.20 * strength);
    let mut top = [opacity; 4];
    let mut bottom = top;
    for i in 0..3 {
        let base = if light { style.fill[i] } else { [0.072, 0.076, 0.099][i] + style.fill[i] * 0.24 };
        let face = base + (style.accent[i] - base) * tint;
        top[i] = face + (1. - face) * 0.048;
        bottom[i] = face * if light { 0.96 } else { 0.89 };
    }
    let first = list.vertices.len();
    list.push_rounded_rect(x, y, w, h, radius, top);
    wash(list, first, rect, top, bottom, 0.12);

    let mut rim = if light { [0.12, 0.10, 0.18, 1.] } else { [0.87, 0.86, 1., 1.] };
    for (channel, accent) in rim[..3].iter_mut().zip(style.accent) {
        *channel += (accent - *channel) * strength;
    }
    rim[3] = 0.085 + 0.42 * strength;
    let mut lower = rim;
    lower[3] = 0.038 + 0.29 * strength;
    let first = list.vertices.len();
    list.push_rounded_border(x, y, w, h, radius, false, rim);
    wash(list, first, rect, rim, lower, 0.12);
}

pub(super) fn globe(list: &mut UiDrawList, cx: f32, cy: f32, scale: f32, ink: [f32; 4]) {
    let r = 5.2 * scale;
    list.push_circle_ring(cx, cy, r, scale >= 2., ink);
    list.push_rect(cx - r, cy - scale * 0.4, r * 2., scale * 0.8, ink);
    for sign in [-1., 1.] {
        for [a, b, c, d] in [
            [0., -1., 0.4, -0.5],
            [0.4, -0.5, 0.4, 0.5],
            [0.4, 0.5, 0., 1.],
        ] {
            list.push_solid_line(
                cx + r * a * sign,
                cy + r * b,
                cx + r * c * sign,
                cy + r * d,
                scale * 0.7,
                0.2,
                ink,
            );
        }
    }
}

pub(super) fn draw(out: &mut ScreenDrawBatches, res: ScaledResolution, motion: &MainMenuMotion) {
    let s = res.scale_factor as f32;
    let atlas = ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY);
    let buttons = buttons(res);
    let shadow = motion.button_style.is_some_and(|style| style.glass && !style.dark_text());
    let glass_ink = motion.button_style.filter(|s| s.glass).map(|s| s.accent);
    let (left, top, width, _) = buttons[0].1;
    let cx = (left + width / 2) as f32 * s;
    if motion.private_mode {
        crate::modern_font::private_mark(out.batch_mut(ScreenTexture::Solid),
            [cx,(top-33) as f32*s],26.*s,glass_ink.unwrap_or(WHITE));
    } else if motion.font.is_some() {
        let mark = out.batch_mut(atlas);
        let y = (top - 48) as f32 * s;
        mark.push_textured_rect(cx - 96.9*s, y-5.1*s, 40.2*s,40.2*s,crate::modern_font::wing_uv(),WHITE);
        for (dy, color) in [
            (1.4, [0.025, 0.034, 0.09, 0.42]),
            (0., [0.965, 0.975, 1., 1.]),
        ] {
            let start = mark.vertices.len();
            mark.push_textured_rect(
                cx - 53.1 * s,
                y + dy * s,
                150. * s,
                30. * s,
                wordmark_uv(),
                color,
            );
            if let Some(accent) = glass_ink.filter(|_| dy == 0.) {
                for v in &mut mark.vertices[start..] {
                    let k = ((v.pos[0] - cx) / (150. * s) + 0.5).clamp(0., 1.);
                    for (dst, tint) in v.color[..3].iter_mut().zip(accent) {
                        *dst += (tint - *dst) * k;
                    }
                }
            }
        }
    } else {
        let size = 3. * s;
        push_menu_text(
            out,
            cx - measure_menu_text(size, "VALKYRIA") * 0.5,
            (top - 45) as f32 * s,
            size,
            "VALKYRIA",
            WHITE,
            true,
        );
    }
    let ink = if motion.button_style.is_some_and(|style| style.dark_text()) {
        [0.055, 0.06, 0.09, 1.]
    } else {
        WHITE
    };
    let icon_ink = |i| {
        let mut color = glass_ink
            .filter(|a| (a[0] + a[1] + a[2] > 1.5) == (ink == WHITE))
            .unwrap_or(ink);
        color[3] = 0.90 + 0.10 * motion.amount(i);
        color
    };
    let mut widgets = UiDrawList::new();
    for (i, (action, rect)) in buttons.into_iter().enumerate() {
        let t = motion.amount(i);
        if let Some(style) = motion.button_style {
            let surface = surface_rect(motion, action, rect, s);
            if style.glass {
                glass_button(&mut widgets, surface, s, style, t, motion.pressed == Some(action));
            } else {
                custom_button(&mut widgets, surface, s, style, t, false, None);
            }
            if action == Language {
                let [x, y, w, h] = surface;
                globe(&mut widgets, x + w * 0.5, y + h * 0.5, s, icon_ink(i));
            }
        } else {
            title_widget(&mut widgets, rect, action == Language, t, s);
        }
    }
    out.push(
        if motion.button_style.is_some() {
            ScreenTexture::Solid
        } else {
            ScreenTexture::GuiWidgets
        },
        widgets,
    );

    for (i, (action, (x, y, w, h))) in buttons.into_iter().enumerate() {
        let (label, icon) = match action {
            Singleplayer => (
                tr("menu.singleplayer", "Singleplayer"),
                Some(Symbol::ItemPhysics),
            ),
            Multiplayer => (tr("menu.multiplayer", "Multiplayer"), Some(Symbol::Signal)),
            Mods => ("Mods".into(), Some(Symbol::Grid)),
            Options => (tr("menu.options", "Options..."), None),
            Quit => (tr("menu.quit", "Quit Game"), None),
            Language => continue,
        };
        let label = label.trim_end_matches("...").trim_end_matches('…');
        let font = motion.label_font().filter(|font| font.supports(label));
        let icon = icon.filter(|_| motion.font.is_some() && motion.button_style.is_some());
        let available = (w - if icon.is_some() { 48 } else { 8 }) as f32 * s;
        let base = if font.is_some() { 11.8 * s } else { s };
        let measure = |px| {
            font.map_or_else(
                || measure_menu_text(px, label),
                |f| f.measure_text(px, true, label),
            )
        };
        let px = base * (available / measure(base).max(1.)).min(1.);
        let mid = (y + h / 2) as f32 * s;
        let left = ((x as f32 + w as f32 * 0.5) * s - measure(px) * 0.5).round();
        if let Some(icon) = icon {
            out.batch_mut(atlas).push_textured_rect(
                (x + 9) as f32 * s,
                mid - 6. * s,
                12. * s,
                12. * s,
                icon.uv(),
                icon_ink(i),
            );
        }
        if let Some(font) = font {
            let list = out.batch_mut(atlas);
            if shadow {
                let offset = (px * 0.045).round().clamp(1., 2.);
                font.push_label(list, left, mid + offset, px, true, label, [0., 0., 0., 0.28]);
            }
            font.push_label(list, left, mid, px, true, label, ink);
        } else {
            push_menu_text(
                out,
                left,
                (mid - 4. * px).round(),
                px,
                label,
                ink,
                motion.button_style.is_none() || shadow,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hover_takes_120ms_and_reverses_without_jumping() {
        let res = ScaledResolution::new(1280, 720, 2, false);
        let mut motion = MainMenuMotion::default();
        for (cursor, dt, expected) in [
            ([640., 324.], 0.060, 0.5),
            ([640., 324.], 0.060, 1.0),
            ([0., 0.], 0.060, 0.5),
            ([640., 324.], 0.030, 0.84375),
            ([0., 0.], 0.120, 0.0),
        ] {
            motion.update(res, cursor, dt);
            assert!((motion.amount(0) - expected).abs() < 0.0001);
            assert_eq!(motion.amount(1), 0.);
        }
        motion.reduce_motion = true;
        motion.update(res, [640., 324.], 0.);
        assert_eq!(motion.amount(0), 1.);
        motion.update(res, [0., 0.], 0.);
        assert_eq!(motion.amount(0), 0.);
    }

    #[test]
    fn press_insets_only_the_active_surface_without_moving_hit_targets() {
        let res = ScaledResolution::new(1280, 720, 2, false);
        let mut motion = MainMenuMotion {
            button_style: Some(TitleTheme::Black.glass_style()),
            ..Default::default()
        };
        let idle = motion.glass_regions(res);
        for (index, (action, _)) in buttons(res).into_iter().enumerate() {
            motion.pressed = Some(action);
            let mut active = motion.glass_regions(res);
            let [x, y, w, h, _] = idle[index];
            let [px, py, pw, ph, _] = active[index];
            assert!(pw < w && ph < h);
            assert_eq!((2 * px + pw, 2 * py + ph), (2 * x + w, 2 * y + h));
            assert_eq!(title_action_at(MenuStyle::Modern, res, x as f32, y as f32), Some(action));
            active[index] = idle[index];
            assert_eq!(active, idle);
            motion.reduce_motion = true;
            assert_eq!(motion.glass_regions(res), idle);
            motion.reduce_motion = false;
        }
    }

    #[test]
    fn only_glass_blurs_under_the_six_click_targets() {
        let mut motion = MainMenuMotion::default();
        for (w, h, setting) in [(640, 480, 2), (1280, 720, 2), (2560, 1385, 0)] {
            let res = ScaledResolution::new(w, h, setting, false);
            motion.reserved_left = 0.;
            motion.button_style = None;
            assert!(motion.glass_regions(res).is_empty());
            motion.button_style = Some(crate::options_view::ButtonStyle::glass(WHITE));
            let regions = motion.glass_regions(res);
            assert_eq!(regions.len(), 6);
            for ([x, y, width, height, radius], (action, _)) in regions.into_iter().zip(buttons(res)) {
                assert!(x + width <= w && y + height <= h && radius > 0);
                assert_eq!(title_action_at(MenuStyle::Modern, res, (x + width/2) as f32, (y + height/2) as f32), Some(action));
            }
            motion.reserved_left = 150.;
            assert!(motion.glass_regions(res).is_empty());
        }
    }

    #[test]
    fn modern_targets_match_their_visible_rows() {
        let mut motion = MainMenuMotion::default();
        motion.font = Some(Arc::new(ModernFontAtlas::try_load_bundled().unwrap()));
        motion.button_style = Some(crate::options_view::ButtonStyle::glass(WHITE));
        for (w, h, setting) in [(640, 480, 0), (1280, 720, 2), (2559, 1385, 2)] {
            let res = ScaledResolution::new(w, h, setting, false);
            for (i, (action, (x, y, w, h))) in buttons(res).into_iter().enumerate() {
                let [mx, my] = [x + w / 2, y + h / 2].map(|v| v as f32 * res.scale_factor as f32);
                assert_eq!(
                    title_action_at(MenuStyle::Modern, res, mx, my),
                    Some(action)
                );
                motion.update(res, [mx, my], 1.);
                assert_eq!(motion.amount(i), 1.);
            }
            for pixel in [false, true] {
                motion.minecraft_text = pixel;
                let b = build_animated_main_menu(res, "Splash", 2., true, &motion);
                assert!(!b.batches.iter().any(|(t, _)| matches!(
                    t,
                    ScreenTexture::ValkLogo | ScreenTexture::TitleMinecraft
                )));
                assert!(
                    b.batches
                        .iter()
                        .any(|(_, list)| list.vertices.iter().any(|v| v.uv == wordmark_uv()[..2]))
                );
            }
        }
    }
}
