//! Numeric entry is a draft. Only an explicit commit updates the profile.
use super::{OverlayRuntime, SliderTarget};

/// Bounded arithmetic for integer settings, including unary signs and parentheses.
/// Never evaluate partial input or pass user text to an interpreter.
pub(super) fn evaluate(input: &str, lo: i16, hi: i16, step: i16) -> Option<i16> {
    fn parse(s: &mut std::iter::Peekable<std::str::Chars<'_>>, min: u8) -> Option<f64> {
        let mut value = match s.peek()? {
            '+' | '-' => {
                let sign = if s.next()? == '-' { -1. } else { 1. };
                sign * parse(s, 3)?
            }
            '(' => {
                s.next();
                let n = parse(s, 0)?;
                if s.next()? != ')' {
                    return None;
                }
                n
            }
            _ => {
                let mut n = String::new();
                while s.peek().is_some_and(|c| c.is_ascii_digit() || *c == '.') {
                    n.push(s.next()?);
                }
                n.parse::<f64>().ok()?
            }
        };
        while let Some(&op) = s.peek() {
            let priority = match op {
                '+' | '-' => 1,
                '*' | '/' => 2,
                _ => break,
            };
            if priority < min {
                break;
            }
            s.next();
            let right = parse(s, priority + 1)?;
            value = match op {
                '+' => value + right,
                '-' => value - right,
                '*' => value * right,
                _ => value / right,
            };
            if !value.is_finite() {
                return None;
            }
        }
        Some(value)
    }
    if input.len() > 24 || step <= 0 || lo > hi {
        return None;
    }
    let mut chars = input.chars().peekable();
    let result = parse(&mut chars, 0)?;
    if chars.next().is_some() || !result.is_finite() {
        return None;
    }
    let (a, b, step) = (f64::from(lo), f64::from(hi), f64::from(step));
    Some((a + ((result - a) / step).round() * step).clamp(a, b) as i16)
}

/// Arrow keys start at the stored value even if the draft is still empty.
pub(super) fn current(rt: &OverlayRuntime, t: SliderTarget) -> Option<i16> {
    let c = rt.store.profile().get(rt.active_mod_settings?);
    use SliderTarget::*;
    Some(match t {
        Fine(field) => c.val(field),
        ItemSpinSpeed => c.items.spin_speed as i16,
        ItemYaw => c.items.item_yaw,
        ItemBounceHeight => c.items.item_bounce_height as i16,
        ItemLandTicks => c.items.landing_ticks() as i16,
        CapeSpeed => c.effects.cape_speed as i16,
        CapeLift => c.effects.cape_lift as i16,
        CapeWind => c.effects.cape_wind as i16,
        OutlineWidth => c.effects.outline_width as i16,
        OutlineGap => c.effects.outline_gap as i16,
        OutlineCycle => c.effects.outline_cycle as i16,
        EffectStrength => c.effects.strength as i16,
        FillOpacity => c.effects.fill_opacity as i16,
        _ => return None,
    })
}

pub(super) fn preview(target: SliderTarget, draft: &str, lo: i16, hi: i16) -> String {
    if draft.is_empty() {
        return format!("{lo}–{hi}");
    }
    let Some(value) = evaluate(draft, lo, hi, 1) else {
        return "…".into();
    };
    match target {
        SliderTarget::Fine(f) => format!("= {value}{}",f.spec().3),
        SliderTarget::ItemLandTicks => format!("= {value} ticks"),
        SliderTarget::ItemYaw | SliderTarget::CapeWind => format!("= {value}°"),
        SliderTarget::OutlineWidth => format!("= {value}"),
        _ => format!("= {value}%"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arithmetic_respects_precedence_bounds_and_steps() {
        let value = |s| evaluate(s, -180, 200, 1);
        assert_eq!(value("75+50"), Some(125));
        assert_eq!(value("-2*(5+10)"), Some(-30));
        assert_eq!(value("90/2+4*3"), Some(57));
        assert_eq!(value("1.5*100"), Some(150));
        assert_eq!(value("100*5"), Some(200));
        assert_eq!(evaluate("70+6", 0, 300, 10), Some(80));
        for s in [
            "2/0", "7+", "1.2.3", "2(3)", "(10", "9yo", "", "2-1)", "0/0",
        ] {
            assert_eq!(value(s), None, "{s}");
        }
    }
}
