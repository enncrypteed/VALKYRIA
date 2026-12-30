//! Cards follow Finisher::IDS. Their display index is independent of the saved ID.
use super::{
    ColorField, DARK_INK, HitAction, HitRegion, INK, INK_2, SegField, StudioAction, WHITE, detail,
    icons,
    motion::{alpha, mix},
    rows::SettingsRowCtx,
};
use crate::{
    details::Field,
    modern_font::Symbol,
    overlay_state::{ModConfig, ModId, OverlayRuntime, config::Finisher},
};
use Symbol::*;

const LIST: [(&str, &str, Symbol); Finisher::IDS.len()] = [
    ("Drone", "A diving wing and shockwave", MotionBlur),
    ("Balloon", "Lift off under three balloons", WeatherChanger),
    ("Snap", "Dissolve into glowing dust", GlintCustomizer),
    ("Bolt", "Lightning from above", DamageTint),
    ("Black Hole", "Spiral past a glowing rim", Particles),
    ("Coffin", "A wooden lid closes shut", Lock),
    ("Gone Fishing", "Hook, reel and launch", Magnet),
    ("Tornado", "Spin up in a funnel of wind", WavyCapes),
    ("Soul Escape", "A pale spirit rises", User),
    ("Connection Lost", "Split into glitching color bands", Signal),
    ("Blossom", "A swirl of drifting petals", ColorCorrection),
    ("Delete", "A scan line wipes the model", SkinLayers),
    ("Piñata", "Burst into cubes and confetti", ItemCounter),
];

pub(super) fn name(kind: u8) -> &'static str {
    LIST[Finisher::IDS.iter().position(|&id| id == kind).unwrap_or(0)].0
}

pub(super) fn tabs(c: &mut SettingsRowCtx<'_, '_>, rt: &OverlayRuntime) -> f32 {
    let dp = c.dp;
    let favorites = (rt.store.profile().get(c.id).effect_favorites & Finisher::MASK).count_ones();
    detail::segments(
        c.canvas,
        c.ui,
        [c.x, c.y_top + 4. * dp, c.w, 35. * dp],
        [c.mouse_x, c.mouse_y],
        dp,
        810,
        &[
            &format!("Effects  {}", LIST.len()),
            &format!("Favorites  {favorites}"),
            "Controls",
        ],
        rt.studio.viewer.effect_tab as usize,
        c.accent,
        |i| HitAction::Studio(StudioAction::EffectTab(i as u8)),
    );
    c.y_top + 49. * dp
}

pub(super) fn cards(
    c: &mut SettingsRowCtx<'_, '_>,
    rt: &OverlayRuntime,
    cfg: &ModConfig,
    top: f32,
) -> f32 {
    let dp = c.dp;
    let gap = 8. * dp;
    let cols = if c.w >= 460. * dp { 2 } else { 1 };
    let width = (c.w + gap) / cols as f32 - gap;
    let height = 59. * dp;
    let fav = rt.studio.viewer.effect_tab == 1;
    let mut count: usize = 0;
    for (kind, (title, note, icon)) in Finisher::IDS.into_iter().zip(LIST) {
        let i = kind as usize;
        let starred = cfg.effect_favorites & (1 << i) != 0;
        if (fav && !starred)
            || !(c.query.is_empty()
                || title.to_lowercase().contains(&c.query)
                || note.to_lowercase().contains(&c.query))
        {
            continue;
        }
        let x = c.x + (count % cols) as f32 * (width + gap);
        let y = top + (count / cols) as f32 * (height + gap);
        count += 1;
        let y0 = y.max(c.y_top);
        let y1 = (y + height).min(c.y_bottom);
        if y1 <= y0 {
            continue;
        }
        let selected = cfg.finisher().kind == i as u8;
        let sw = 35. * dp;
        let cell = HitRegion::new(
            [x, y0, width - sw, y1 - y0],
            HitAction::SetSegment(ModId::KillEffects, SegField::Mode, i as u8),
        );
        let star = HitRegion::new(
            [x + width - sw, y0, sw, y1 - y0],
            HitAction::Studio(StudioAction::StarEffect(i as u8)),
        );
        let hot = c.ui.motion.over(
            detail::Part::Tool(1100 + i),
            cell.contains(c.mouse_x, c.mouse_y),
        );
        let star_hot = star.contains(c.mouse_x, c.mouse_y);
        let line = if c.canvas.light { DARK_INK } else { WHITE };
        let base = alpha(c.group_color, if c.canvas.glass { 0.72 } else { 1. });
        let bg = mix(
            base,
            alpha(c.accent, 0.42),
            if selected { 0.46 } else { 0.12 * hot },
        );
        let edge = if selected {
            alpha(c.accent, 0.9)
        } else {
            alpha(line, 0.10 + 0.12 * hot)
        };
        c.canvas
            .panel([x, y, width, height], 11. * dp, dp, bg, edge);
        let ink = if selected {
            c.accent
        } else {
            mix(INK_2, INK, hot)
        };
        let cx = x + 26. * dp;
        let mid = y + 0.5 * height;
        c.canvas.push_solid(|d| {
            d.push_rounded_rect(
                cx - 16. * dp,
                mid - 16. * dp,
                32. * dp,
                32. * dp,
                8. * dp,
                alpha(ink, 0.10),
            )
        });
        icons::symbol(c.canvas, icon, cx, mid, 21. * dp, ink);
        let left = x + 51. * dp;
        let available = width - 87. * dp;
        for (text, sz, dy, bold, color) in [
            (title, 15., 10., true, INK),
            (note, 12.5, 33., false, INK_2),
        ] {
            let px = sz * dp;
            let fit = px * (available / c.canvas.measure(px, bold, true, text).max(1.)).min(1.);
            c.canvas
                .text(left, y + dy * dp, fit, bold, true, text, color, false);
        }
        let star_ink = if starred {
            if c.canvas.light {
                [0.67, 0.4, 0.04, 1.]
            } else {
                [1., 0.78, 0.32, 1.]
            }
        } else if star_hot {
            INK
        } else {
            alpha(INK_2, 0.56)
        };
        icons::symbol(
            c.canvas,
            if starred { StarFilled } else { Star },
            x + width - 18. * dp,
            mid,
            if star_hot { 19. * dp } else { 17. * dp },
            star_ink,
        );
        c.ui.hits.extend([cell, star]);
    }
    if count == 0 {
        c.canvas.text_centered_in(
            c.x,
            c.y_top + 30. * dp,
            c.w,
            30. * dp,
            14. * dp,
            false,
            true,
            if c.query.is_empty() {
                "Star an effect to save it here."
            } else {
                "No matching effects."
            },
            INK_2,
            false,
        );
        return c.y_top;
    }
    top + count.div_ceil(cols) as f32 * (height + gap)
}

pub(super) fn controls(c: &mut SettingsRowCtx<'_, '_>, cfg: &ModConfig, mut y: f32) -> f32 {
    use Field::*;
    let id = ModId::KillEffects;
    y = c.section(y, "ANIMATION");
    y = c.fine(y, id, cfg, KillDuration, "Duration");
    y = c.fine(y, id, cfg, KillSize, "Effect size");
    y = c.fine(y, id, cfg, KillAmount, "Sparks");
    y = c.color_row(
        y,
        "Accent",
        cfg.effects.color,
        false,
        cfg.effects.color != [173, 112, 255],
        id,
        ColorField::Effect,
        false,
    );
    y = c.section(y, "PLAYBACK");
    y = c.choice(
        y,
        cfg,
        KillTrigger,
        "Player trigger",
        &["My kills", "Recent hit"],
    );
    y = c.choice(y, cfg, KillAnimals, "Include animals", &["Off", "On"]);
    y = c.choice(
        y,
        cfg,
        KillShuffle,
        if cfg.effect_favorites & Finisher::MASK != 0 {
            "Shuffle favorites"
        } else {
            "Shuffle all"
        },
        &["Off", "On"],
    );
    y = c.fine(y, id, cfg, KillLimit, "Simultaneous effects");
    y = c.section(y, "SOUND");
    y = c.choice(
        y,
        cfg,
        KillSound,
        "Cue",
        &["Off", "Pop", "Chime", "Impact", "Pack"],
    );
    if cfg.val(KillSound) != 0 {
        y = c.fine(y, id, cfg, KillVolume, "Volume");
        y = c.fine(y, id, cfg, KillPitch, "Pitch");
    }
    y = c.section(y, "OVERRIDES");
    for (label, f) in [
        ("Animal", KillAnimalStyle),
        ("3rd kill in 8s", KillStreak),
        ("Sword", KillSword),
        ("Bow", KillBow),
        ("Axe", KillAxe),
    ] {
        let value = cfg.effect_assignment(f) as i16;
        let h = c.row_bg_and_label(y, label, value != 0);
        if h <= 0. {
            continue;
        }
        let width = (c.w * 0.57).min(255. * c.dp);
        let top = y + h * 0.5 - 15. * c.dp;
        let x = c.x + c.w - width;
        if value > 0 {
            let prev = name(value as u8 - 1);
            let half = width * 0.58;
            c.button(
                [x, top, half, 30. * c.dp],
                &format!("{prev}  ×"),
                true,
                StudioAction::Select(f, 0),
            );
            if value != cfg.finisher().kind as i16 + 1 {
                c.button(
                    [
                        x + half + 4. * c.dp,
                        top,
                        width - half - 4. * c.dp,
                        30. * c.dp,
                    ],
                    "Replace",
                    false,
                    StudioAction::AssignEffect(f),
                );
            }
        } else {
            c.button(
                [x, top, width, 30. * c.dp],
                &format!("Use {}", name(cfg.mode)),
                false,
                StudioAction::AssignEffect(f),
            );
        }
        y += h;
    }
    y
}
