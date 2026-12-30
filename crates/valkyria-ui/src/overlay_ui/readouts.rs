//! HUD text and visibility decisions. The editor uses game data when it is
//! available, or a deterministic sample before the first world is loaded.
use crate::details::Field as F;
use crate::overlay_state::{ModConfig, ModId, OverlayTelemetry, Readings};

pub(super) struct Lines {
    pub main: String,
    pub detail: Option<String>,
    pub warn: bool,
}

fn sample() -> &'static Readings {
    static DEMO: std::sync::LazyLock<Readings> = std::sync::LazyLock::new(|| {
        let mut r = Readings::default();
        r.horizontal = 5.61;
        r.vertical = 0.75;
        r.time = 24_000 * 17 + 9750;
        r.biome = Some(4);
        r.health = 15.;
        r.max_health = 20.;
        r.absorption = 4.;
        r.food = 17;
        r.saturation = 6.5;
        r.frame_ms = 6.4;
        r.worst_ms = 11.2;
        r
    });
    &DEMO
}

/// Display true compass bearings, increasing clockwise from north.
pub fn bearing(yaw: f32) -> u16 {
    ((yaw + 180.).rem_euclid(360.).round() as u16) % 360
}

pub fn heading(yaw: f32, eight: bool, short: bool) -> &'static str {
    let n = (yaw + 180.).rem_euclid(360.);
    let at = if eight {
        ((n + 22.5) / 45.).floor() as usize % 8
    } else {
        ((n + 45.) / 90.).floor() as usize % 4 * 2
    };
    if short {
        ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][at]
    } else {
        [
            "North",
            "North East",
            "East",
            "South East",
            "South",
            "South West",
            "West",
            "North West",
        ][at]
    }
}

pub fn time(ticks: i64, format: i16) -> String {
    let ticks = ticks.rem_euclid(24000);
    let minutes = (ticks * 60 / 1000 + 360) % 1440;
    let (h, m) = (minutes / 60, minutes % 60);
    match format {
        1 => format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" }),
        2 => format!("{ticks} ticks"),
        _ => format!("{h:02}:{m:02}"),
    }
}

pub fn duration(seconds: u64, compact: bool, show_seconds: bool) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let mut result = if compact {
        if h > 0 {
            format!("{h}h {m:02}m")
        } else {
            format!("{m}m")
        }
    } else {
        format!("{h:02}:{m:02}")
    };
    if show_seconds {
        result.push_str(&if compact {
            format!(" {s:02}s")
        } else {
            format!(":{s:02}")
        });
    }
    result
}

pub fn biome(r: &Readings) -> &'static str {
    r.biome
        .map(valkyria_core::biomes::biome_name)
        .unwrap_or("Unknown biome")
}

fn half_units(value: f32) -> String {
    if value.fract().abs() < 0.001 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

pub(super) fn lines(id: ModId, c: &ModConfig, t: &OverlayTelemetry, editor: bool) -> Option<Lines> {
    use ModId::*;
    let demo = editor && !t.readings.connected;
    let r = if demo { sample() } else { &t.readings };
    let mut warn = false;
    let mut detail = None;
    let n = c.val(F::Precision) as usize;
    let on = |f| c.val(f) != 0;
    let value = match id {
        Speed => {
            let speed = if on(F::WithVertical) {
                r.horizontal.hypot(r.vertical)
            } else {
                r.horizontal
            };
            if !editor && on(F::IdleHidden) && speed < 0.05 {
                return None;
            }
            let (factor, unit) = match c.val(F::SpeedUnit) {
                1 => (3.6, "km/h"),
                2 => (2.236_936, "mph"),
                3 => (0.05, "b/t"),
                _ => (1., "b/s"),
            };
            if on(F::ShowVelocity) {
                detail = Some(format!("Y {:+.n$} {unit}", r.vertical * factor));
            }
            format!("{:.n$} {unit}", speed * factor)
        }
        Direction => {
            let yaw = if demo { -132. } else { t.yaw_deg };
            let mut line = heading(yaw, on(F::CompassEight), on(F::CompassShort)).to_owned();
            if on(F::Bearing) {
                line.push_str(&format!("  {:03}°", bearing(yaw)));
            }
            if on(F::Axis) {
                detail = Some(
                    match heading(yaw, on(F::CompassEight), true) {
                        "N" => "-Z",
                        "NE" => "+X / -Z",
                        "E" => "+X",
                        "SE" => "+X / +Z",
                        "S" => "+Z",
                        "SW" => "-X / +Z",
                        "W" => "-X",
                        _ => "-X / -Z",
                    }
                    .into(),
                );
            }
            line
        }
        Biome => {
            if !editor && r.biome.is_none() {
                return None;
            }
            let mut line = biome(r).to_owned();
            if let Some(b) = r.biome
                && on(F::BiomeNumber)
            {
                line.push_str(&format!("  #{b}"));
            }
            if on(F::DimensionLabel) {
                detail = Some(
                    match r.dimension {
                        -1 => "Nether",
                        1 => "The End",
                        _ => "Overworld",
                    }
                    .into(),
                );
            }
            line
        }
        WorldClock => {
            let day = r.time.div_euclid(24000);
            if on(F::DayCount) {
                detail = Some(format!("Day {day}"));
            }
            if on(F::MoonPhase) && r.dimension == 0 {
                let phase = [
                    "Full moon",
                    "Waning gibbous",
                    "Last quarter",
                    "Waning crescent",
                    "New moon",
                    "Waxing crescent",
                    "First quarter",
                    "Waxing gibbous",
                ][day.rem_euclid(8) as usize];
                detail = Some(detail.map_or_else(|| phase.to_string(), |s| format!("{s}  /  {phase}")));
            }
            time(r.time, c.val(F::WorldFormat))
        }
        SessionTime => {
            let seconds = if demo { 5023 } else { t.elapsed_secs.max(0.) as u64 };
            let limit = c.val(F::TimerLimit) as u64 * 60;
            if limit != 0 && seconds >= limit {
                warn = true;
                detail = Some("Time for a break".into());
            }
            duration(seconds, on(F::TimerFormat), on(F::TimerSeconds))
        }
        HealthHud => {
            if !editor && on(F::OnlyDamaged) && r.health >= r.max_health && r.absorption <= 0. {
                return None;
            }
            let hearts = on(F::HeartUnits);
            let scale = if hearts { 0.5 } else { 1. };
            warn = r.health * 100. < r.max_health * c.val(F::HealthAlert) as f32;
            let mut line = half_units(r.health.max(0.) * scale);
            if on(F::ShowMax) {
                line.push_str(&format!(" / {}", half_units(r.max_health * scale)));
            }
            if hearts {
                line.push_str(" hearts");
            }
            if on(F::Absorption) && r.absorption > 0. {
                detail = Some(format!("+{} absorption", half_units(r.absorption * scale)));
            }
            line
        }
        Saturation => {
            warn = r.food < i32::from(c.val(F::FoodAlert));
            if on(F::ShowFood) {
                detail = Some(format!("Hunger  {} / 20", r.food));
            }
            format!("{:.n$}", r.saturation)
        }
        FrameTime => {
            let limit = c.val(F::FrameAlert);
            warn = limit != 0 && r.frame_ms > limit as f32;
            if on(F::WorstFrame) {
                detail = Some(format!("Worst  {:.n$} ms", r.worst_ms));
            }
            format!("{:.n$} ms", r.frame_ms)
        }
        _ => return None,
    };
    Some(Lines {
        main: c.hud.format_value(id, &value),
        detail,
        warn,
    })
}

/// Vanilla Nether scaling affects only X and Z. The End has no conversion.
pub fn coordinates(c: &ModConfig, t: &OverlayTelemetry) -> (String, Option<String>) {
    let dimension = t.readings.dimension;
    let coord_scale = match (dimension, c.val(F::CoordDimension)) {
        (-1, 1) => 8.,
        (0, 2) => 0.125,
        _ => 1.,
    };
    let axis = |label: &str, x: f64| {
        let v = if c.hud.decimals == 0 {
            format!("{}", x.floor() as i32)
        } else {
            format!("{x:.1}")
        };
        if c.val(F::CoordAxes) != 0 {
            format!("{label} {v}")
        } else {
            v
        }
    };
    let x = axis("X", t.pos_x * coord_scale);
    let z = axis("Z", t.pos_z * coord_scale);
    let mut first = if c.val(F::CoordY) != 0 {
        format!("{x} / {} / {z}", axis("Y", t.pos_y))
    } else {
        format!("{x} / {z}")
    };
    if coord_scale != 1. {
        first.push_str(if coord_scale > 1. { " (OW)" } else { " (Nether)" });
    }
    let mut parts = Vec::new();
    if c.hud.show_facing {
        parts.push(format!(
            "Facing {}",
            crate::overlay_state::mc_yaw_facing_label(t.yaw_deg)
        ));
    }
    if c.val(F::CoordYaw) != 0 {
        parts.push(format!("Yaw {:.0}°", (t.yaw_deg + 180.).rem_euclid(360.) - 180.));
    }
    if c.val(F::CoordBiome) != 0 && t.readings.biome.is_some() {
        parts.push(biome(&t.readings).into());
    }
    (
        c.hud.format_parts(c.label_parts(ModId::Coordinates), &first),
        (!parts.is_empty()).then(|| parts.join("  /  ")),
    )
}

#[derive(Clone, Copy)]
pub(super) enum Decoration {
    None,
    Compass,
    Health,
    Food,
    History,
}

impl Decoration {
    pub fn for_hud(id: ModId, c: &ModConfig) -> Self {
        match id {
            ModId::Direction if c.val(F::CompassStrip) != 0 => Self::Compass,
            ModId::HealthHud if c.val(F::Meter) != 0 => Self::Health,
            ModId::Saturation if c.val(F::Meter) != 0 => Self::Food,
            ModId::FrameTime if c.val(F::FrameChart) != 0 => Self::History,
            _ => Self::None,
        }
    }
    pub fn size(self, s: f32) -> (f32, f32) {
        match self {
            Self::Compass => (172. * s, 25. * s),
            Self::Food | Self::Health => (92. * s, 9. * s),
            Self::History => (108. * s, 24. * s),
            _ => (0., 0.),
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        self,
        canvas: &mut super::canvas::Canvas<'_>,
        [x, y, w, h]: [f32; 4],
        t: &OverlayTelemetry,
        editor: bool,
        ink: [f32; 4],
        s: f32,
        modern: bool,
    ) {
        use super::motion::alpha;
        let demo = editor && !t.readings.connected;
        let r = if demo { sample() } else { &t.readings };
        match self {
            Self::Health | Self::Food => {
                let (fraction, fill) = if matches!(self, Self::Health) {
                    (r.health / r.max_health.max(1.), [1., 0.38, 0.48, 1.])
                } else {
                    (r.saturation / 20., [1., 0.72, 0.31, 1.])
                };
                let step = w / 10.;
                canvas.push_solid(|d| {
                    for i in 0..10 {
                        let x = x + i as f32 * step;
                        let width = step - 1.5 * s;
                        let progress = (fraction * 10. - i as f32).clamp(0., 1.);
                        d.push_rounded_rect(x, y + 5. * s, width, 4. * s, s, alpha(ink, 0.22));
                        if progress > 0. {
                            d.push_rounded_rect(x, y + 5. * s, width * progress, 4. * s, s, fill);
                        }
                    }
                });
            }
            Self::Compass => {
                let degrees = if demo { 48. } else { (t.yaw_deg + 180.).rem_euclid(360.) };
                let center = x + w * 0.5;
                let unit = w / 140.;
                let first = (degrees / 5.).floor() as i32;
                for mark in first - 14..=first + 14 {
                    let angle = mark * 5;
                    let dx = (angle as f32 - degrees) * unit;
                    if dx.abs() > w * 0.49 {
                        continue;
                    }
                    let a = ((w * 0.5 - dx.abs()) / (w * 0.14)).clamp(0., 1.);
                    let major = angle.rem_euclid(45) == 0;
                    let height = if major {
                        7.
                    } else if angle.rem_euclid(15) == 0 {
                        5.
                    } else {
                        3.
                    };
                    let cx = center + dx;
                    canvas.push_solid(|d| {
                        d.push_rect(
                            cx.round(),
                            y + 10. * s - height * s,
                            s.max(1.),
                            height * s,
                            alpha(ink, a * if major { 1. } else { 0.56 }),
                        )
                    });
                    if major {
                        let label = heading(angle as f32 - 180., true, true);
                        let px = 10.5 * s;
                        let tw = canvas.measure(px, true, modern, label);
                        if dx.abs() + tw * 0.5 <= w * 0.5 {
                            canvas.text(
                                cx - tw * 0.5,
                                y + 13. * s,
                                px,
                                true,
                                modern,
                                label,
                                alpha(ink, a),
                                false,
                            );
                        }
                    }
                }
                canvas.push_solid(|d| {
                    d.push_rounded_rect(center - s, y + 2. * s, 2. * s, 10. * s, s, [0.73, 0.61, 1., 1.])
                });
            }
            Self::History => {
                let step = w / 24.;
                let example = [
                    7., 7., 6., 6., 9., 8., 8., 6., 7., 10., 7., 6., 6., 7., 6., 10., 7., 6., 6., 7., 7., 6., 8., 6.,
                ];
                let history = if demo { &example } else { &r.frame_history };
                let max = history.iter().copied().fold(8.33f32, f32::max);
                canvas.push_solid(|d| {
                    for (i, &ms) in history.iter().enumerate() {
                        if ms <= 0. {
                            continue;
                        }
                        let bar = ((h - 5. * s) * ms / max).max(s);
                        let col = if ms > 16.667 { super::WARN } else { ink };
                        d.push_rounded_rect(
                            x + step * i as f32,
                            y + h - bar,
                            step - s,
                            bar,
                            s,
                            alpha(col, 0.4 + 0.6 * i as f32 / 23.),
                        );
                    }
                });
            }
            Self::None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ScaledResolution;
    use crate::overlay_state::{ModCategory, OverlayRuntime, OverlayStore};
    use crate::overlay_ui::build_overlay_hud_batches;

    #[test]
    fn old_profiles_keep_their_layout_and_get_optional_readouts() {
        let mut old = OverlayStore::default();
        old.profile_mut().get_mut(ModId::Fps).x = 0.37;
        let old_count = old.profile().enabled_count();
        for p in old.profiles.values_mut() {
            for id in ModId::ALL.into_iter().filter(|id| id.is_readout()) {
                p.mods.remove(&id);
            }
        }
        let mut rt = OverlayRuntime::new(serde_json::from_slice(&serde_json::to_vec(&old).unwrap()).unwrap());
        assert_eq!(rt.store.profile().enabled_count(), old_count);
        assert_eq!(rt.store.profile().get(ModId::Fps).x, 0.37);
        for id in ModId::ALL {
            if id.is_readout() {
                assert!(ModCategory::Hud.matches(id, &rt, ""));
                assert!(!rt.is_mod_active(id, ""));
            }
            rt.store.profile_mut().get_mut(id).enabled = id.is_readout();
        }
        let mut t = OverlayTelemetry::default();
        t.readings = sample().clone();
        t.readings.connected = true;
        for (w, h) in [(854, 480), (1440, 810), (2560, 1440)] {
            let frame = build_overlay_hud_batches(&mut rt, &t, ScaledResolution::new(w, h, 0, false), None);
            assert!(
                frame
                    .batches
                    .iter()
                    .all(|(_, d)| { d.vertices.iter().all(|v| v.pos.iter().all(|n| n.is_finite())) })
            );
            for id in ModId::ALL.into_iter().filter(|id| id.is_readout()) {
                let (_, x, y, bw, bh) = *rt.hud_rects.iter().find(|r| r.0 == id).unwrap();
                assert!(
                    x >= 0. && y >= 0. && bw > 0. && bh > 0. && x + bw <= w as f32 + 1. && y + bh <= h as f32 + 1.,
                    "{id:?}"
                );
            }
        }
        let cfg = rt.store.profile_mut().get_mut(ModId::Speed);
        cfg.set(F::HudWorld, 1);
        assert!(super::super::instruments::hidden(ModId::Speed, cfg, &t.readings));
        t.readings.singleplayer = true;
        assert!(!super::super::instruments::hidden(ModId::Speed, cfg, &t.readings));
        t.readings.debug_open = true;
        cfg.set(F::HideOnDebug, 1);
        assert!(super::super::instruments::hidden(ModId::Speed, cfg, &t.readings));
    }

    #[test]
    fn speed_is_tick_based_and_drops_teleports() {
        let mut t = OverlayTelemetry::default();
        t.readings.motion(1, [0.15, 0.6, 0.20], 0);
        t.readings.motion(1, [0., 0., 0.], 0);
        let mut c = ModConfig::default_for(ModId::Speed);
        let text = |c: &ModConfig| lines(ModId::Speed, c, &t, false).unwrap().main;
        assert!(text(&c).contains("5.0 b/s"));
        c.set(F::WithVertical, 1);
        assert!(text(&c).contains("13.0 b/s"));
        c.set(F::SpeedUnit, 1);
        assert!(text(&c).contains("46.8 km/h"));
        t.readings.motion(2, [80., 0., 100.], 500);
        c.set(F::IdleHidden, 1);
        assert!(lines(ModId::Speed, &c, &t, false).is_none());
        assert!(lines(ModId::Speed, &c, &t, true).is_some());
    }

    #[test]
    fn bearings_time_and_dimension_math_follow_world_rules() {
        for (yaw, direction, angle) in [
            (0., "S", 180),
            (-90., "E", 90),
            (90., "W", 270),
            (180., "N", 0),
            (-495., "NE", 45),
        ] {
            assert_eq!(heading(yaw, true, true), direction);
            assert_eq!(bearing(yaw), angle);
        }
        assert_eq!(time(0, 0), "06:00");
        assert_eq!(time(6000, 1), "12:00 PM");
        assert_eq!(time(18000, 1), "12:00 AM");
        assert_eq!(time(23999, 0), "05:59");
        assert_eq!(duration(3661, false, true), "01:01:01");
        let mut c = ModConfig::default_for(ModId::Coordinates);
        c.set(F::CoordDimension, 2);
        let t = OverlayTelemetry {
            pos_x: -80.,
            pos_y: 63.,
            pos_z: 160.,
            ..Default::default()
        };
        assert!(coordinates(&c, &t).0.contains("-10.0 / 63.0 / 20.0 (Nether)"));
    }

    #[test]
    fn frame_window_and_health_warnings_use_real_samples() {
        let mut t = OverlayTelemetry::default();
        let data = &mut t.readings;
        data.connected = true;
        data.frame(0., 0.004, 100);
        data.frame(0.02, 0.008, 100);
        data.frame(0.11, 0.020, 100);
        assert!((data.frame_ms - 14.).abs() < 0.01 && (data.worst_ms - 20.).abs() < 0.01);
        assert_eq!(data.frame_history[23], data.frame_ms);
        data.max_health = 20.;
        data.health = 4.;
        data.absorption = 2.;
        let mut cfg = ModConfig::default_for(ModId::HealthHud);
        cfg.set(F::HeartUnits, 1);
        let line = lines(ModId::HealthHud, &cfg, &t, false).unwrap();
        assert!(line.main.contains("2 / 10 hearts") && line.warn);
        assert_eq!(line.detail.as_deref(), Some("+1 absorption"));
        let live = super::super::layers::format("{health} {frame} {session} {world}", &t);
        assert_eq!(live, "4.0 14.0 00:00:00 06:00");
    }
}
