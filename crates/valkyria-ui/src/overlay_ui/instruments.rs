//! World lighting and live readout controls in the in-game mod browser.
use super::{INK, INK_2, canvas::LabelRole, motion::alpha, rows::SettingsRowCtx};
use crate::{
    details::Field as F,
    overlay_state::{ModConfig, ModId},
};

pub(super) fn options(ctx: &mut SettingsRowCtx<'_, '_>, id: ModId, c: &ModConfig, mut y: f32) -> f32 {
    use ModId::*;
    match id {
        Fullbright => {
            y = ctx.section(y, "LIGHTING");
            y = ctx.fine(y, id, c, F::Brightness, "Brightness");
            y = ctx.fine(y, id, c, F::LightFade, "Fade time");
            y = ctx.choice(y, c, F::NightOnly, "Only at night", &["Off", "On"]);
        }
        Speed => {
            y = ctx.section(y, "MOTION");
            y = ctx.choice(y, c, F::SpeedUnit, "Units", &["Blocks/s", "km/h", "mph", "Blocks/tick"]);
            y = ctx.choice(y, c, F::Precision, "Decimals", &["0", "0.0", "0.00"]);
            y = ctx.choice(y, c, F::WithVertical, "Include vertical speed", &["Off", "On"]);
            y = ctx.choice(y, c, F::ShowVelocity, "Show vertical speed", &["Off", "On"]);
            y = ctx.fine(y, id, c, F::SpeedSmooth, "Smoothing");
            y = ctx.choice(y, c, F::IdleHidden, "Hide when stationary", &["Off", "On"]);
        }
        Direction => {
            y = ctx.section(y, "COMPASS");
            y = ctx.choice(y, c, F::CompassStrip, "Compass strip", &["Off", "On"]);
            y = ctx.choice(y, c, F::CompassShort, "Compass labels", &["Full", "Short"]);
            y = ctx.choice(y, c, F::CompassEight, "Directions", &["4", "8"]);
            y = ctx.choice(y, c, F::Bearing, "Show bearing", &["Off", "On"]);
            y = ctx.choice(y, c, F::Axis, "Show axis", &["Off", "On"]);
        }
        Biome => {
            y = ctx.section(y, "LOCATION");
            y = ctx.choice(y, c, F::DimensionLabel, "Show dimension", &["Off", "On"]);
            y = ctx.choice(y, c, F::BiomeNumber, "Show biome ID", &["Off", "On"]);
        }
        WorldClock => {
            y = ctx.section(y, "WORLD TIME");
            y = ctx.choice(y, c, F::WorldFormat, "Time format", &["24 h", "12 h", "Ticks"]);
            y = ctx.choice(y, c, F::DayCount, "Show world day", &["Off", "On"]);
            y = ctx.choice(y, c, F::MoonPhase, "Show moon phase", &["Off", "On"]);
        }
        SessionTime => {
            y = ctx.section(y, "SESSION");
            y = ctx.choice(y, c, F::TimerFormat, "Timer style", &["Clock", "Compact"]);
            y = ctx.choice(y, c, F::TimerSeconds, "Show seconds", &["Off", "On"]);
            y = ctx.fine(y, id, c, F::TimerLimit, "Session reminder");
        }
        HealthHud => {
            y = ctx.section(y, "HEALTH");
            y = ctx.choice(y, c, F::Meter, "Health bar", &["Off", "On"]);
            y = ctx.choice(y, c, F::HeartUnits, "Units", &["Points", "Hearts"]);
            y = ctx.choice(y, c, F::ShowMax, "Show maximum", &["Off", "On"]);
            y = ctx.choice(y, c, F::Absorption, "Show absorption", &["Off", "On"]);
            y = ctx.fine(y, id, c, F::HealthAlert, "Warn below");
            y = ctx.choice(y, c, F::OnlyDamaged, "Hide at full health", &["Off", "On"]);
        }
        Saturation => {
            y = ctx.section(y, "FOOD");
            y = ctx.choice(y, c, F::Meter, "Saturation bar", &["Off", "On"]);
            y = ctx.choice(y, c, F::ShowFood, "Show hunger", &["Off", "On"]);
            y = ctx.choice(y, c, F::Precision, "Decimals", &["0", "0.0", "0.00"]);
            y = ctx.fine(y, id, c, F::FoodAlert, "Warn below");
        }
        FrameTime => {
            y = ctx.section(y, "TIMING");
            y = ctx.choice(y, c, F::FrameChart, "Frame history", &["Off", "On"]);
            y = ctx.fine(y, id, c, F::FrameWindow, "Sample window");
            y = ctx.choice(y, c, F::WorstFrame, "Show worst frame", &["Off", "On"]);
            y = ctx.choice(y, c, F::Precision, "Decimals", &["0", "0.0", "0.00"]);
            y = ctx.fine(y, id, c, F::FrameAlert, "Warn above");
        }
        Coordinates => {
            y = ctx.section(y, "POSITION");
            y = ctx.choice(
                y,
                c,
                F::CoordDimension,
                "Coordinate space",
                &["Current", "Overworld", "Nether"],
            );
            y = ctx.choice(y, c, F::CoordY, "Show Y", &["Off", "On"]);
            y = ctx.choice(y, c, F::CoordAxes, "Label axes", &["Off", "On"]);
            y = ctx.choice(y, c, F::CoordYaw, "Show yaw", &["Off", "On"]);
            y = ctx.choice(y, c, F::CoordBiome, "Show biome", &["Off", "On"]);
        }
        Cps => {
            if c.hud.cps_both_buttons && c.val(F::Vertical) == 0 {
                y = ctx.choice(y, c, F::ClickDivider, "Separator", &["Bar", "Slash", "Dot"]);
            }
            y = ctx.choice(y, c, F::IdleHidden, "Hide when idle", &["Off", "On"]);
        }
        Clock => {
            y = ctx.fine(y, id, c, F::ClockOffset, "Time offset");
            if !c.hud.clock_24h {
                y = ctx.choice(y, c, F::ClockPad, "Pad 12-hour time", &["Off", "On"]);
            }
        }
        Fps => {
            y = ctx.fine(y, id, c, F::HideFast, "Hide above");
        }
        Ping => {
            y = ctx.choice(y, c, F::HideUnknown, "Hide when unavailable", &["Off", "On"]);
        }
        ReachCombo => {
            y = ctx.section(y, "TRACKING");
            if c.hud.show_reach {
                y = ctx.fine(y, id, c, F::ReachSeconds, "Hit display time");
                y = ctx.choice(
                    y,
                    c,
                    F::ReachDecimals,
                    "Distance precision",
                    &["0", "0.0", "0.00", "0.000"],
                );
            }
            if c.hud.show_combo {
                y = ctx.fine(y, id, c, F::MinimumCombo, "Minimum combo");
            }
            y = ctx.choice(y, c, F::IdleHidden, "Hide when idle", &["Off", "On"]);
        }
        ArmorStatus => {
            y = ctx.choice(y, c, F::HideFullArmor, "Hide undamaged items", &["Off", "On"]);
            y = ctx.choice(y, c, F::ArmorReverse, "Reverse armor order", &["Off", "On"]);
        }
        PotionEffects => {
            y = ctx.section(y, "EFFECTS");
            y = ctx.fine(y, id, c, F::EffectLimit, "Maximum effects");
            y = ctx.choice(y, c, F::EffectLevel, "Show effect levels", &["Off", "On"]);
            y = ctx.choice(y, c, F::EffectTime, "Show duration", &["Off", "On"]);
        }
        ConfirmDisconnect => {
            y = ctx.section(y, "CONFIRMATION");
            y = ctx.choice(y, c, F::ConfirmSingle, "Singleplayer", &["Off", "On"]);
            y = ctx.choice(y, c, F::ConfirmMulti, "Multiplayer", &["Off", "On"]);
            y = ctx.fine(y, id, c, F::ConfirmSeconds, "Confirmation window");
        }
        ScrollableTooltips => {
            y = ctx.section(y, "SCROLLING");
            y = ctx.fine(y, id, c, F::ScrollLines, "Lines per notch");
            y = ctx.choice(y, c, F::ReverseScroll, "Reverse scrolling", &["Off", "On"]);
        }
        _ => {}
    }
    y
}

/// Matched dark-to-light samples use the same gamma curve as the game.
/// They are a reference scale, independent of the current level and sky.
pub(super) fn light_panel(ctx: &mut SettingsRowCtx<'_, '_>, cfg: &ModConfig, gamma: f32) {
    let dp = ctx.dp;
    let w = (ctx.w * 0.39).min(388. * dp);
    let x = ctx.x + ctx.w - w;
    let y = ctx.y_top + 38. * dp;
    ctx.w = x - ctx.x - 20. * dp;
    let h = 180. * dp;
    let accent = ctx.accent;
    let light = ctx.canvas.light;
    let fill = alpha(ctx.group_color, if ctx.canvas.glass { 0.65 } else { 1. });
    let radius = ctx.canvas.metrics.radius(14.) * dp;
    ctx.canvas
        .push_solid(|d| super::frost::pane(d, [x, y, w, h], radius, fill, accent, light, 0.12));
    let px = 15. * dp;
    ctx.canvas.label(
        x + 16. * dp,
        y + 13. * dp,
        px,
        LabelRole::Section,
        "Light comparison",
        INK,
    );
    let level = cfg.val(F::Brightness) as f32 / 100.;
    for (row, label) in ["Normal", "Fullbright"].iter().enumerate() {
        let top = y + (45. + row as f32 * 61.) * dp;
        ctx.canvas
            .label(x + 16. * dp, top, 13. * dp, LabelRole::Label, label, INK_2);
        let amount = if row == 0 { 0. } else { level };
        if row == 1 {
            let value = format!("{}%", cfg.val(F::Brightness));
            let ink = super::widgets::focus_ink(accent, light);
            ctx.canvas.value(
                [x + w - 70. * dp, top - 4. * dp, 58. * dp, 21. * dp],
                13. * dp,
                &value,
                ink,
            );
        }
        ctx.canvas.push_solid(|d| {
            let step = (w - 30. * dp) / 16.;
            for i in 0..16 {
                let t = i as f32 / 15.;
                let base = (0.03 + 0.96 * t / (4. - 3. * t) * 1.5).min(1.);
                let bright = 1. - (1. - base).powi(4);
                let v = crate::details::light_channel(base, bright, gamma, amount);
                d.push_rounded_rect(
                    x + 16. * dp + i as f32 * step,
                    top + 22. * dp,
                    step - 2. * dp,
                    23. * dp,
                    3. * dp,
                    [v, v, v, 1.],
                );
            }
        });
    }
}

/// Restrict this to widgets drawn by the overlay itself. Native replacements
/// such as the chat viewport have their own visibility rules.
pub(super) fn visibility_controls(id: ModId) -> bool {
    use ModId::*;
    id.is_readout()
        || matches!(
            id,
            Fps | Cps
                | Ping
                | Coordinates
                | Clock
                | Keystrokes
                | ReachCombo
                | ToggleSprint
                | ArmorStatus
                | PotionEffects
                | InventoryHud
                | ItemCounter
                | CustomText
        )
}

pub(super) fn hidden(id: ModId, c: &ModConfig, r: &crate::overlay_state::Readings) -> bool {
    if !r.connected || !visibility_controls(id) {
        return false;
    }
    (r.debug_open && c.val(F::HideOnDebug) != 0)
        || (r.chat_open && c.val(F::HideOnChat) != 0)
        || match c.val(F::HudWorld) {
            1 => !r.singleplayer,
            2 => r.singleplayer,
            _ => false,
        }
}
