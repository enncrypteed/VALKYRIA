//! Visual transitions in GUI pixels. Game values remain authoritative.
use super::{ScoreboardData, VanillaHudState, sidebar_lines, sidebar_width};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Pulse {
    start: f64,
    low: i32,
    high: i32,
}
impl Pulse {
    fn change(&mut self, old: i32, new: i32, now: f64) {
        if old != new {
            *self = Self {
                start: now,
                low: old.min(new) / 2,
                high: (old.max(new) + 1) / 2,
            };
        }
    }
    fn offset(self, slot: i32, now: f64) -> f32 {
        if slot < self.low || slot >= self.high {
            return 0.;
        }
        let p = ((now - self.start) / 0.18).clamp(0., 1.) as f32;
        1.65 * 4. * p * (1. - p)
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct HudMotion {
    now: f64,
    until: f64,
    selector: Option<(f32, f64)>,
    experience: Option<(f32, f64)>,
    boss: Option<(f32, f64)>,
    health: Pulse,
    food: Pulse,
    armor: Pulse,
    board: Option<BoardMotion>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct BoardMotion {
    start: f64,
    pub prev_width: f32,
    pub prev_rows: f32,
    pub offsets: [f32; 15],
    pub changed: [bool; 15],
    pub entering: bool,
    pub title_changed: bool,
}

fn eased(start: f64, now: f64, duration: f64) -> f32 {
    1. - (1. - ((now - start) / duration).clamp(0., 1.) as f32).powi(3)
}
fn tween(t: Option<(f32, f64)>, now: f64, to: f32, duration: f64) -> f32 {
    if let Some((from, start)) = t {
        from + (to - from) * eased(start, now, duration)
    } else {
        to
    }
}
impl VanillaHudState {
    /// Return the next motion snapshot only when its geometry changes or the
    /// transition finishes. Keep the original start time for interrupted tweens.
    pub fn next_hud_motion(&self, now: f64, res: super::ScaledResolution) -> Option<(HudMotion, bool)> {
        let old = &self.motion;
        if !old.needs_advance(now) {
            return None;
        }
        let mut next = *old;
        next.advance(now);
        let scale = res.scale_factor as f32;
        let center = (res.scaled_width as i32 / 2) as f32;
        let changed = old.board.is_some()
            || (!self.is_spectator && self.custom_hotbar.is_none()
                && old.selector_x(self.selected_slot, center, scale)
                    != next.selector_x(self.selected_slot, center, scale))
            || (self.show_survival_bars && (
                (self.horse_jump_bar.is_none()
                    && old.xp_width(self.xp_progress) != next.xp_width(self.xp_progress))
                || old.lifts(scale) != next.lifts(scale)
            ))
            || (self.boss_name.as_ref().is_some_and(|s| !s.is_empty())
                && old.boss_width(self.boss_health_frac) != next.boss_width(self.boss_health_frac));
        (changed || !next.running()).then_some((next, changed))
    }
}

impl HudMotion {
    // All icons touched by one pulse share a lift, rounded by lift_icons.
    fn lifts(&self, scale: f32) -> [f32; 3] {
        [self.health, self.food, self.armor].map(|p| (p.offset(p.low, self.now) * scale).round())
    }

    pub(super) fn selector_x(&self, slot: u8, center: f32, scale: f32) -> f32 {
        ((center - 92. + self.selector(slot) * 20.) * scale).round()
    }

    pub(super) fn xp_width(&self, amount: f32) -> u32 {
        if amount.is_finite() {
            ((self.xp(amount).clamp(0., 1.) * 183.) as u32).min(182)
        } else {
            0
        }
    }

    pub(super) fn boss_width(&self, amount: f32) -> u32 {
        if amount.is_finite() {
            ((self.boss(amount).clamp(0., 1.) * 183.) as u32).min(182)
        } else {
            0
        }
    }

    pub fn running(&self) -> bool {
        self.now < self.until
    }
    pub fn needs_advance(&self, now: f64) -> bool {
        self.running() && self.now != now
    }
    pub fn advance(&mut self, now: f64) {
        self.now = now;
        if !self.running() {
            *self = Self::default();
        }
    }
    pub(super) fn selector(&self, slot: u8) -> f32 {
        tween(self.selector, self.now, slot.min(8) as f32, 0.115)
    }
    pub(super) fn xp(&self, amount: f32) -> f32 {
        tween(self.experience, self.now, amount, 0.16)
    }
    pub(super) fn boss(&self, amount: f32) -> f32 {
        tween(self.boss, self.now, amount, 0.145)
    }
    pub(super) fn health(&self, i: i32) -> f32 {
        self.health.offset(i, self.now)
    }
    pub(super) fn food(&self, i: i32) -> f32 {
        self.food.offset(i, self.now)
    }
    pub(super) fn armor(&self, i: i32) -> f32 {
        self.armor.offset(i, self.now)
    }
    pub(super) fn board(&self) -> Option<(BoardMotion, f32)> {
        self.board.map(|b| (b, eased(b.start, self.now, 0.18)))
    }
    pub fn between(old: &VanillaHudState, new: &VanillaHudState, now: f64) -> Self {
        let mut m = old.motion;
        m.advance(now);
        let mut duration: f64 = 0.;
        if old.selected_slot != new.selected_slot && new.custom_hotbar.is_none() {
            m.selector = Some((m.selector(old.selected_slot), now));
            duration = 0.115;
        }
        if old.xp_level != new.xp_level {
            m.experience = None;
        } else if old.xp_progress != new.xp_progress && old.xp_progress.is_finite() {
            m.experience = Some((m.xp(old.xp_progress), now));
            duration = 0.16;
        }
        if old.boss_name != new.boss_name {
            m.boss = None;
        } else if new.boss_name.is_some() && old.boss_health_frac != new.boss_health_frac {
            m.boss = Some((m.boss(old.boss_health_frac), now));
            duration = duration.max(0.145);
        }
        let hp = |s: &VanillaHudState| s.health.ceil().clamp(0., 2048.) as i32;
        if hp(old) != hp(new) || old.food_level != new.food_level || old.armor != new.armor {
            m.health.change(hp(old), hp(new), now);
            m.food.change(
                old.food_level.min(20) as i32,
                new.food_level.min(20) as i32,
                now,
            );
            m.armor
                .change(old.armor.min(20) as i32, new.armor.min(20) as i32, now);
            duration = 0.18;
        }
        if new.scoreboard.lines.is_empty() {
            m.board = None;
        } else if old.scoreboard != new.scoreboard {
            m.board = Some(BoardMotion::between(
                &old.scoreboard,
                &new.scoreboard,
                now,
                m.board(),
            ));
            duration = 0.18;
        }
        if duration > 0. {
            m.now = now;
            m.until = m.until.max(now + duration);
        }
        m
    }
}
impl BoardMotion {
    fn between(
        old: &ScoreboardData,
        new: &ScoreboardData,
        now: f64,
        prior: Option<(Self, f32)>,
    ) -> Self {
        let from = sidebar_lines(old);
        let to = sidebar_lines(new);
        let mut width = sidebar_width(old, &from) as f32;
        let mut rows = from.len() as f32;
        if let Some((prev, p)) = prior {
            width += (prev.prev_width - width) * (1. - p);
            rows += (prev.prev_rows - rows) * (1. - p);
        }
        let mut m = Self {
            start: now,
            prev_width: width,
            prev_rows: rows,
            offsets: [0.; 15],
            changed: [false; 15],
            entering: from.is_empty(),
            title_changed: old.title != new.title,
        };
        let mut used = [false; 15];
        for (i, &line) in to.iter().enumerate() {
            let name = line.split('\t').next();
            let available = |j: usize| !used[j] && from[j].split('\t').next() == name;
            let source = (0..from.len())
                .filter(|&j| available(j))
                .min_by_key(|j| j.abs_diff(i));
            if let Some(j) = source {
                used[j] = true;
                let residual = prior.map_or(0., |(prev, p)| prev.offsets[j] * (1. - p));
                m.offsets[i] = (j as f32 - i as f32 + residual).clamp(-1., 1.);
                m.changed[i] = from[j] != line;
            } else {
                m.changed[i] = true;
            }
        }
        m
    }
}

#[test]
fn interrupts_preserve_visual_position_and_settle() {
    let mut before = VanillaHudState::default();
    before.scoreboard.lines = vec!["A\t2".into(), "B\t1".into()];
    let mut after = before.clone();
    after.selected_slot = 6;
    after.health = 14.;
    after.xp_progress = 0.75;
    after.scoreboard.lines[1] = "B\t3".into();
    after.motion = HudMotion::between(&before, &after, 1.);
    after.motion.advance(1.04);
    let visual = after.motion.selector(6);
    assert!(visual > 0. && visual < 6.);
    assert!(after.motion.health(8) > 0.);
    assert_eq!(after.motion.health(3), 0.);
    assert!((0.01..0.75).contains(&after.motion.xp(0.75)));
    assert_eq!(after.motion.board().unwrap().0.offsets[..2], [1., -1.]);
    let mut back = HudMotion::between(&after, &before, 1.04);
    assert_eq!(back.selector(0), visual);
    back.advance(1.3);
    assert_eq!(back, HudMotion::default());
}


#[test]
fn cached_motion_matches_rebuilding_each_sample() {
    use super::{ScaledResolution, VanillaHudBatches, build_vanilla_hud_into};
    let mut before = VanillaHudState::default();
    before.show_survival_bars = true;
    before.boss_name = Some("Boss".into());
    before.boss_health_frac = 1.;
    let mut after = before.clone();
    after.selected_slot = 5;
    after.health = 8.;
    after.armor = 10;
    after.food_level = 6;
    after.xp_progress = 0.65;
    after.boss_health_frac = 0.72;
    after.motion = HudMotion::between(&before, &after, 1.);
    for scale in [1, 2, 3] {
        let res = ScaledResolution::new(1921, 1081, scale, false);
        let mut cached = after.clone();
        let mut expected = VanillaHudBatches::default();
        let mut actual = VanillaHudBatches::default();
        let mut changes = 0;
        build_vanilla_hud_into(&mut actual, res, &cached);
        for i in 1..=2000 {
            let time = 1. + i as f64 / 10000.;
            let mut reference = after.clone();
            reference.motion.advance(time);
            build_vanilla_hud_into(&mut expected, res, &reference);
            if let Some((motion, changed)) = cached.next_hud_motion(time, res) {
                cached.motion = motion;
                if changed {
                    changes += 1;
                    build_vanilla_hud_into(&mut actual, res, &cached);
                }
            }
            for (a, b) in [
                (&expected.icons, &actual.icons),
                (&expected.widgets, &actual.widgets),
                (&expected.font, &actual.font),
                (&expected.solid, &actual.solid),
            ] {
                assert!(a.vertex_bytes() == b.vertex_bytes(), "scale={scale} frame={i}");
                assert_eq!(a.indices, b.indices);
            }
        }
        assert!(!cached.motion.running());
        assert!(changes < 1000);
        eprintln!("scale={scale} changed={changes}/2000");
    }
}
