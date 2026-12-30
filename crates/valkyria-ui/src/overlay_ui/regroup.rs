//! Critically damped layout transitions. Positions are stored by identity,
//! in grid slots rather than screen pixels, so scrolling never lags behind.
use crate::overlay_state::ModId;

#[derive(Clone, Copy, Debug)]
pub(super) struct Spring {
    value: f32,
    velocity: f32,
}

impl Spring {
    pub(super) fn at(value: f32) -> Self {
        Self {
            value,
            velocity: 0.,
        }
    }

    fn step(&mut self, target: f32, dt: f32, tolerance: f32) -> f32 {
        // Layout uses a zero step to initialize a new page without motion.
        if dt == 0. { *self = Self::at(target); }
        self.advance(target, dt, tolerance, super::tokens::OMEGA)
    }

    pub(super) fn advance(&mut self, target: f32, dt: f32, tolerance: f32, omega: f32) -> f32 {
        if dt == 0. {
            return self.value;
        }
        if dt <= 0. || dt >= 0.5 {
            *self = Self::at(target);
            return target;
        }
        // Critically damped; retain velocity when direction reverses.
        let offset = self.value - target;
        let rate = self.velocity + omega * offset;
        let decay = (-omega * dt).exp();
        self.value = target + (offset + rate * dt) * decay;
        self.velocity = (self.velocity - omega * rate * dt) * decay;
        if (self.value - target).abs() <= tolerance && self.velocity.abs() < tolerance * omega {
            *self = Self::at(target);
        }
        self.value
    }
}

#[derive(Clone, Copy, Debug)]
struct Placement {
    x: Spring,
    y: Spring,
    opacity: f32,
}

#[derive(Clone, Debug)]
pub(super) struct Grid {
    slots: [Option<Placement>; ModId::ALL.len()],
    layout: Option<[f32; 4]>,
    pub leaving: [bool; ModId::ALL.len()],
    scroll: f32,
    pub moving: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            slots: [None; ModId::ALL.len()],
            layout: None,
            leaving: [false; ModId::ALL.len()],
            scroll: 0.,
            moving: false,
        }
    }
}

impl Grid {
    pub fn begin(&mut self, mods: &[ModId], layout: [f32; 4], dt: f32, scroll: f32, sections: super::catalog::Sections) {
        let fresh = self.layout != Some(layout) || dt <= 0. || dt >= 0.5;
        let mut old = self.slots;
        let mut present = [false; ModId::ALL.len()];
        for &id in mods {
            present[id as usize] = true;
        }
        let regrouping =
            (0..old.len()).any(|i| present[i] != (old[i].is_some() && !self.leaving[i]));
        if regrouping {
            for pos in old.iter_mut().flatten() {
                pos.y.value += scroll - self.scroll;
            }
        }
        self.scroll = scroll;
        self.leaving.fill(false);
        self.layout = Some(layout);
        self.slots.fill(None);
        self.moving = false;
        if !fresh {
            for (index, slot) in old.iter().copied().enumerate() {
                if present[index] {
                    continue;
                }
                if let Some(mut slot) = slot {
                    slot.opacity -= dt / 0.125;
                    if slot.opacity > 0. {
                        self.slots[index] = Some(slot);
                        self.leaving[index] = true;
                        self.moving = true;
                    }
                }
            }
        }
        for (i, &id) in mods.iter().enumerate() {
            let [tx,ty] = sections.position(i);
            let mut slot = if fresh { None } else { old[id as usize] }.unwrap_or(Placement {
                x: Spring::at(tx),
                y: Spring::at(ty),
                opacity: if fresh { 1. } else { 0. },
            });
            // A card far outside the viewport should not sweep across every row.
            if (ty - slot.y.value).abs() > layout[1] {
                slot.y = Spring::at(ty);
                slot.x = Spring::at(tx);
                slot.opacity = 0.;
            }
            slot.opacity = (slot.opacity + dt / 0.15).min(1.).max(0.);
            if fresh {
                slot.opacity = 1.;
            }
            slot.x.step(tx, dt, 0.0007);
            slot.y.step(ty, dt, 0.0007);
            self.moving |= slot.opacity < 1. || slot.x.value != tx || slot.y.value != ty;
            self.slots[id as usize] = Some(slot);
        }
    }

    pub fn carry(&mut self, id: ModId, x: f32, y: f32) {
        if let Some(slot) = &mut self.slots[id as usize] {
            slot.x = Spring::at(x);
            slot.y = Spring::at(y);
            self.moving = true;
        }
    }

    pub fn position(&self, id: ModId) -> [f32; 3] {
        let slot = self.slots[id as usize].expect("only visible catalog entries are placed");
        [
            slot.x.value,
            slot.y.value,
            slot.opacity * slot.opacity * (3. - 2. * slot.opacity),
        ]
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Sections {
    levels: Vec<Spring>,
    pub moving: bool,
}
impl Sections {
    pub fn value(&mut self, index: usize, open: bool, dt: f32) -> f32 {
        let target = if open { 1. } else { 0. };
        if index >= self.levels.len() {
            self.levels.resize(index + 1, Spring::at(target));
        }
        let height = self.levels[index].step(target, dt, 0.0009).clamp(0., 1.);
        self.moving |= height != target;
        height
    }
}

#[derive(Clone, Copy)]
pub(super) struct Reveal {
    pub mark: (usize, usize),
    pub hit_start: usize,
    pub amount: f32,
    pub opening: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uninterrupted_spring_matches_at_30_and_144_hz() {
        let sample = |fps| {
            let mut s = Spring::at(0.);
            for _ in 0..fps / 6 {
                s.step(1., 1. / fps as f32, 0.0009);
            }
            s.value
        };
        assert!((sample(30) - sample(144)).abs() < 0.00001);
        assert!(sample(60) > 0.8 && sample(60) < 0.9);
    }
}

use super::{HitAction, HitRegion};
use crate::overlay_state::{OverlayPage, OverlayRuntime};
use crate::screens::ScreenDrawBatches;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Route {
    page: OverlayPage,
    settings: Option<ModId>,
}
impl Route {
    fn new(rt: &OverlayRuntime) -> Self {
        Self {
            page: rt.page,
            settings: rt.active_mod_settings,
        }
    }
    fn direction(self, other: Self) -> f32 {
        if other.page == OverlayPage::Mods && (other.page != self.page || other.settings.is_none())
        {
            -1.
        } else {
            1.
        }
    }
}

#[derive(Default, Debug, Clone)]
pub(super) struct Pages {
    route: Option<Route>,
    geometry: [f32; 4],
    outgoing: ScreenDrawBatches,
    previous: ScreenDrawBatches,
    previous_blur: Option<super::scroll_edges::BlurPass>,
    // For an immediately filtered snapshot, remember its compact inputs too.
    previous_inputs: Option<(super::scroll_edges::BlurPass, ScreenDrawBatches)>,
    started: Option<f64>,
    direction: f32,
    pub active: bool,
    pub changed: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Slide {
    pub offset: f32,
    old_offset: f32,
    progress: f32,
    left: f32,
    right: f32,
}

fn easing(t: f32) -> f32 {
    // Solve the time coordinate of cubic-bezier(0.4,0,0.2,1).
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..14 {
        let u = (lo + hi) * 0.5;
        let x = u * (1.2 + u * (1.6 * u - 1.8));
        if x < t {
            lo = u;
        } else {
            hi = u;
        }
    }
    let u = (lo + hi) * 0.5;
    u * u * (3. - 2. * u)
}
impl Pages {
    pub fn reset(&mut self) {
        self.active = false;
        self.changed = false;
        self.route = None;
        self.started = None;
        self.outgoing.batches.clear();
        self.previous.batches.clear();
        self.previous_blur = None;
        self.previous_inputs = None;
    }
    pub fn begin(
        &mut self,
        rt: &OverlayRuntime,
        now: f64,
        geometry: [f32; 4],
        dp: f32,
        dt: f32,
    ) -> Slide {
        let route = Route::new(rt);
        let [left, _, width, _] = geometry;
        let can_slide =
            self.geometry == geometry && !rt.store.prefs.reduce_motion && dt > 0. && dt < 0.5;
        self.changed = self.route.is_some_and(|r| r != route);
        if !can_slide {
            self.started = None;
        } else if let Some(old) = self.route
            && old != route
        {
            // At most one outgoing snapshot, even during rapid tab changes.
            std::mem::swap(&mut self.previous, &mut self.outgoing);
            if let Some(blur) = self.previous_blur.take() {
                blur.expand(&mut self.outgoing);
            }
            self.direction = old.direction(route);
            self.started = Some(now - dt.min(1. / 60.) as f64);
        }
        self.route = Some(route);
        self.geometry = geometry;
        let time = self
            .started
            .map_or(1., |start| ((now - start) / super::tokens::SLIDE) as f32);
        self.active = (0.0..1.).contains(&time);
        if !self.active {
            self.started = None;
            self.outgoing.batches.clear();
            return Slide::default();
        }
        let progress = easing(time);
        let travel = (width * 0.16).min(148. * dp) * self.direction;
        Slide {
            offset: ((1. - progress) * travel).round(),
            old_offset: (-progress * travel).round(),
            progress,
            left: left - 2. * dp,
            right: left + width + 12. * dp,
        }
    }
    /// Reuse unchanged grid geometry on direct redraws before adding the scrollbar.
    pub fn filter_grid(
        &mut self,
        pass: Option<super::scroll_edges::BlurPass>,
        frame: &mut ScreenDrawBatches,
        start: usize,
    ) {
        let old = self.previous_inputs.take();
        let Some(pass) = pass else { return };
        let pass = pass.shift(start, 0);
        let runs = &mut frame.batches[start..];
        // The last run can still receive the fixed scrollbar. Keep it
        // editable and out of the cache so later appends stay in order.
        let Some((tail, complete)) = runs.split_last_mut() else { return };
        let previous = old.as_ref().map(|(prior, raw)| (*prior, raw, &self.previous));
        let (raw, _) = pass.expand_reusing(complete, previous);
        pass.expand_batch(complete.len(), &mut tail.1, &mut Vec::new());
        self.previous_inputs = Some((pass, raw));
    }

    pub fn paint(
        &mut self,
        batches: &mut ScreenDrawBatches,
        start: usize,
        hits: &mut [HitRegion],
        slide: Slide,
        blur: Option<super::scroll_edges::BlurPass>,
    ) {
        self.previous_blur = blur.map(|pass| pass.shift(start, 0));
        // Reuse the allocations of the last untransformed page. No gameplay
        // or animation state is copied, only geometry below the toolbar.
        if blur.is_some() && !self.active {
            self.previous.batches.clear();
            for (texture, list) in &mut batches.batches[start..] {
                list.freeze();
                self.previous.batches.push((*texture, list.clone()));
            }
            return;
        }
        let current = &batches.batches[start..];
        self.previous.batches.resize_with(current.len(), || {
            (
                crate::screens::ScreenTexture::Solid,
                crate::quad::UiDrawList::new().into(),
            )
        });
        for ((target_tex, target), (source_tex, source)) in
            self.previous.batches.iter_mut().zip(current)
        {
            *target_tex = *source_tex;
            if source.is_frozen() || target.is_frozen() {
                *target = source.clone();
            } else {
                target.vertices.clone_from(&source.vertices);
                target.indices.clone_from(&source.indices);
            }
        }
        if !self.active {
            return;
        }
        let arriving = batches.batches.split_off(start);
        for (tex, src) in &self.outgoing.batches {
            let mut list = src.clone();
            slide.transform(&mut list, slide.old_offset, 1. - slide.progress);
            batches.batches.push((*tex, list));
        }
        for (tex, mut list) in arriving {
            slide.transform(&mut list, slide.offset, slide.progress);
            batches.batches.push((tex, list));
        }
        // Outgoing content has no hit targets. Clip the arriving ones to
        // exactly the same rectangle as the animated vertices.
        for hit in hits {
            let original = hit.x + slide.offset;
            let end = (original + hit.w).min(slide.right);
            hit.x = original.max(slide.left);
            hit.w = (end - hit.x).max(0.);
            if let HitAction::DragSlider(_, _, a, b) = &mut hit.action {
                *a += slide.offset;
                *b += slide.offset;
            }
        }
    }
}
impl Slide {
    fn transform(&self, list: &mut crate::quad::UiDrawList, dx: f32, alpha: f32) {
        for quad in list.vertices.chunks_exact_mut(4) {
            for v in quad.iter_mut() {
                v.pos[0] += dx;
                v.color[3] *= alpha;
            }
            for (a, b) in [(0, 1), (3, 2)] {
                let (from, to) = (quad[a], quad[b]);
                let span = to.pos[0] - from.pos[0];
                for idx in [a, b] {
                    let v = &mut quad[idx];
                    let x = v.pos[0].clamp(self.left, self.right);
                    if x == v.pos[0] {
                        continue;
                    }
                    v.pos[0] = x;
                    if span.abs() > 0.0001 {
                        let t = ((x - from.pos[0]) / span).clamp(0., 1.);
                        for i in 0..2 {
                            v.uv[i] = from.uv[i] + (to.uv[i] - from.uv[i]) * t;
                        }
                        for i in 0..4 {
                            v.color[i] = from.color[i] + (to.color[i] - from.color[i]) * t;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod integration {
    use crate::{
        modern_font::ModernFontAtlas, overlay_state::*, overlay_ui::*,
        vanilla_hud::ScaledResolution,
    };

    fn draw(rt: &mut OverlayRuntime, ui: &mut OverlayUiState, t: f64) {
        let font = ModernFontAtlas::try_load_bundled().unwrap();
        let frame = build_overlay_full_batches(
            rt,
            ui,
            &OverlayTelemetry {
                elapsed_secs: t,
                ..Default::default()
            },
            ScaledResolution::new(1440, 840, 0, false),
            -1.,
            -1.,
            Some(&font),
        );
        for (_, batch) in frame.batches {
            assert!(
                batch
                    .indices
                    .iter()
                    .all(|i| (*i as usize) < batch.vertices.len())
            );
            assert!(
                batch
                    .vertices
                    .iter()
                    .all(|v| v.pos.iter().all(|x| x.is_finite())
                        && (0.0..=1.0).contains(&v.color[3]))
            );
        }
        assert!(ui.hits.iter().all(|h| h.w > 0. && h.h > 0.));
    }

    #[test]
    fn section_neighbors_reflow_and_hidden_rows_cannot_be_clicked() {
        let mut rt = OverlayRuntime::default();
        let mut ui = OverlayUiState::default();
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::Clock);
        draw(&mut rt, &mut ui, 1.);
        let size_top = |ui: &OverlayUiState| {
            ui.hits
                .iter()
                .find(|r| matches!(&r.action,HitAction::FoldSection(_,s) if s=="SIZE"))
                .unwrap()
                .y
        };
        let initial = size_top(&ui);
        let key = (ModId::Clock, "DISPLAY".to_owned());
        rt.folded.insert(key.clone());
        draw(&mut rt, &mut ui, 1.05);
        let middle = size_top(&ui);
        assert!(middle < initial);
        assert!(
            !ui.hits
                .iter()
                .any(|r| matches!(r.action, HitAction::SetSegment(_, SegField::ClockFormat, _)))
        );
        for i in 1..=35 {
            draw(&mut rt, &mut ui, 1.05 + i as f64 / 60.);
        }
        let folded = size_top(&ui);
        assert!(folded < middle);
        rt.folded.remove(&key);
        draw(&mut rt, &mut ui, 1.67);
        let partial = size_top(&ui);
        assert!(folded < partial && partial < initial);
        for r in &ui.hits {
            if matches!(r.action, HitAction::SetSegment(_, SegField::ClockFormat, _)) {
                assert!(r.y + r.h <= partial + 0.01);
            }
        }
        rt.folded.insert(key.clone());
        draw(&mut rt, &mut ui, 1.68);
        assert!((size_top(&ui) - partial).abs() < 12.);
        rt.store.prefs.reduce_motion = true;
        rt.folded.remove(&key);
        draw(&mut rt, &mut ui, 1.69);
        assert_eq!(size_top(&ui), initial);
    }

    #[test]
    fn category_changes_reposition_survivors_and_drop_hidden_hit_targets() {
        for glass in [false,true] {
            let mut rt = OverlayRuntime::default();
            rt.open_menu();
    rt.category=ModCategory::Hud;
            rt.store.prefs.glass_menu = glass;

            let mut ui = OverlayUiState::default();
            let card = |u: &OverlayUiState| {
                u.hits
                    .iter()
                    .find(|r| matches!(r.action, HitAction::OpenModSettings(ModId::Clock)))
                    .unwrap()
                    .clone()
            };
            draw(&mut rt, &mut ui, 1.);
            let first = card(&ui);
            rt.store.prefs.favorites.insert(ModId::Clock);
            rt.category = ModCategory::Favorites;
            draw(&mut rt, &mut ui, 1.06);
            let moving = card(&ui);
            assert!(ui.motion.grid.moving && !ui.pages.active);
            assert!(moving.x < first.x && moving.y < first.y);
            assert_eq!(
                ui.hits
                    .iter()
                    .filter(|h| matches!(h.action, HitAction::OpenModSettings(_)))
                    .count(),
                1
            );
            for i in 1..=36 {
                draw(&mut rt, &mut ui, 1.06 + i as f64 / 60.);
            }
            let last = card(&ui);
            assert!(!ui.motion.grid.moving);
            assert!(last.x < moving.x && last.y < moving.y);
            rt.store.prefs.reduce_motion = true;
            rt.store.prefs.favorites.clear();
            rt.category = ModCategory::Hud;
            draw(&mut rt, &mut ui, 1.70);
            assert_eq!(first.x, card(&ui).x);
            assert_eq!(first.y, card(&ui).y);
        }
    }

    #[test]
    fn sidebar_is_stationary_and_back_reverses_the_slide() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        let mut ui = OverlayUiState::default();
        let sidebar = |u: &OverlayUiState| {
            u.hits
                .iter()
                .find(|h| matches!(h.action, HitAction::NavPage(OverlayPage::Preferences)))
                .unwrap()
                .x
        };
        let first = |u: &OverlayUiState| {
            u.hits
                .iter()
                .find(|h| matches!(h.action, HitAction::OpenModSettings(ModId::Crosshair)))
                .unwrap()
                .x
        };
        draw(&mut rt, &mut ui, 1.);
        let x = first(&ui);
        let fixed = sidebar(&ui);
        rt.page = OverlayPage::Preferences;
        draw(&mut rt, &mut ui, 1.02);
        assert!(ui.pages.active);
        assert_eq!(sidebar(&ui), fixed);
        assert!(
            !ui.hits
                .iter()
                .any(|r| matches!(r.action, HitAction::OpenModSettings(_)))
        );
        assert!(
            ui.hits
                .iter()
                .find(|h| matches!(h.action, HitAction::SetInterfaceScale(_)))
                .unwrap()
                .x
                > x + 100.
        );
        draw(&mut rt, &mut ui, 1.35);
        assert!(!ui.pages.active);
        rt.page = OverlayPage::Mods;
        draw(&mut rt, &mut ui, 1.37);
        assert!(ui.pages.active && first(&ui) < x);
        assert_eq!(sidebar(&ui), fixed);
        rt.store.prefs.reduce_motion = true;
        draw(&mut rt, &mut ui, 1.38);
        assert!(!ui.pages.active);
        assert_eq!(first(&ui), x);
        for i in 0..15 {
            rt.store.prefs.reduce_motion = false;
            rt.page = [
                OverlayPage::Mods,
                OverlayPage::Keybinds,
                OverlayPage::Profiles,
            ][i % 3];
            draw(&mut rt, &mut ui, 1.40 + i as f64 * 0.04);
            assert_eq!(sidebar(&ui), fixed);
        }
    }
}
