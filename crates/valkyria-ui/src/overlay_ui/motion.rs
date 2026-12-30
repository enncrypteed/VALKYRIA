//! Short-lived overlay transitions and data-driven card art. No game textures required.
use super::{BoolField, DARK_INK, INK, INK_2, LINE_2, PrefField, RAISE_3, WHITE, studio};
use super::canvas::Canvas;
use super::icons::{IconKind, draw_icon, mod_icon};
use crate::overlay_state::{ModCategory, ModId, OverlayPage, OverlayRuntime, OverlayTelemetry, chroma_rgba, rgb_u8};

pub(super) fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}
pub(super) fn alpha(mut c: [f32; 4], a: f32) -> [f32; 4] {
    c[3] = a;
    c
}
pub(super) fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

#[derive(Debug, Clone, Copy, Default)]
struct CardMotion {
    light: Option<[f32; 2]>,
    surface: Option<super::regroup::Spring>,
    body: Option<super::regroup::Spring>,
    elapsed: f32,
    dwell: f32,
    favorite: Option<f32>,
    star_hover: Option<f32>,
    switch_hover: Option<f32>,
}

#[derive(Debug, Clone)]
pub(super) struct Motion {
    pub(super) grid:super::regroup::Grid,
    pub(super) sections:super::regroup::Sections,
    pub(super) weather_time:f32,
    press: Option<(super::HitAction, f32)>,
    // Only keep actions that are currently hot or still fading out.
    buttons: Vec<(super::HitAction, f32, bool)>,
    aim: Option<(super::SliderTarget, f32, f64)>,
    page_started: Option<f64>,
    sky_transition: Option<(u64, Option<u64>, f64)>,
    origin: Option<[f32;2]>,
    query: String,
    found_at: f64,
    still: bool,
    pub(super) dragging: Option<(ModId, crate::overlay_state::SliderTarget)>,
    glass_pointer: Option<[f32;2]>,
    tracks: Vec<(super::SliderTarget, f32)>,
    details: std::collections::BTreeMap<super::detail::Part,Option<f32>>,
    pub(super) controls: [Option<f32>; 20],
    pub(super) scale_index: Option<f32>,
    palette_index: Option<f32>,
    surface_index: Option<f32>,
    pub(super) selector: Option<f32>,
    nav_hover: [Option<f32>; 15],
    toolbar_hover: [Option<f32>; 16],
    editor_hover: [Option<f32>; 24],
    inspected: Option<ModId>,
    settings_hover: [Option<f32>; 64],
    sidebar_index: Option<f32>,
    preview_color: Option<[f32; 4]>,
    fields: std::collections::BTreeMap<crate::details::Field, Option<super::regroup::Spring>>,
    last: f64,
    dt: f32,
    pub(super) age: f32,
    pub(super) open: f32,
    pub(super) page: f32,
    pub(super) focus: f32,
    pub(super) grid_scroll: f32,
    view: Option<(OverlayPage, Option<ModId>, ModCategory, bool)>,
    tab_pos: Option<(f32, f32)>,
    media_hover: [Option<super::regroup::Spring>; 3],
    counters: [Option<f32>; ModCategory::ALL.len()],
    categories: [Option<f32>; ModCategory::ALL.len()],
    cards: [CardMotion; ModId::ALL.len()],
    mod_switches: [Option<super::regroup::Spring>; ModId::ALL.len()],
    setting_switches: [Option<super::regroup::Spring>; BoolField::COUNT],
    preference_switches: [Option<super::regroup::Spring>; PrefField::COUNT],
    samples: [f32; 20],
    sampled: Option<f64>,
}
impl Default for Motion {
    fn default() -> Self {
        Self {
            grid:Default::default(),sections:Default::default(),
            weather_time:0.,
            origin:None, query:String::new(),found_at:0.,still:false,
            buttons: Vec::new(), aim: None, page_started: None, sky_transition: None,
            press: None, dragging:None, glass_pointer:None,
            tracks: Vec::new(),
            details: Default::default(),
            controls: [None; 20],
            scale_index: None,
            palette_index: None,
            surface_index: None,
            selector: None,
            nav_hover: [None; 15],
            toolbar_hover: [None; 16],
            editor_hover: [None; 24],
            inspected: None,
            settings_hover: [None; 64],
            sidebar_index: None,
            preview_color: None,
            fields: Default::default(),
            last: 0.,
            dt: 0.,
            age: 0.,
            open: 0.,
            page: 1.,
            focus: 0.,
            grid_scroll: 0.,
            view: None,
            tab_pos: None,
            media_hover: [None;3],
            counters: [None; ModCategory::ALL.len()],
            categories: [None; ModCategory::ALL.len()],
            cards: [CardMotion::default(); ModId::ALL.len()],
            mod_switches: [None; ModId::ALL.len()],
            setting_switches: [None; BoolField::COUNT],
            preference_switches: [None; PrefField::COUNT],
            samples: [0.; 20],
            sampled: None,
        }
    }
}
impl Motion {
    pub(super) fn press(&self, action: &super::HitAction) -> f32 {
        self.press.as_ref().filter(|(k,_)|k==action).map_or(0.,|(_,amount)|*amount)
    }

    pub(super) fn button_hover(&mut self, action: &super::HitAction, hot: bool) -> f32 {
        if self.still || self.dt <= 0. {
            return u8::from(hot) as f32;
        }
        let index = match self.buttons.iter().position(|(key, ..)| key == action) {
            Some(i) => i,
            None if !hot => return 0.,
            None => {
                self.buttons.push((action.clone(), 0., true));
                self.buttons.len() - 1
            }
        };
        let (_, amount, visible) = &mut self.buttons[index];
        *visible = true;
        let rate = if hot { 24. } else { 16. };
        *amount += (u8::from(hot) as f32 - *amount) * (1. - (-rate * self.dt).exp());
        *amount
    }

    /// The opacity wave follows screen Y. Hit geometry and text baselines stay put.
    pub(super) fn reveal_content(&self, c: &mut Canvas<'_>, mark: (usize, usize), top: f32, height: f32) {
        let Some(start) = self.page_started else { return };
        let age = (self.last - start) as f32;
        if !self.still && (0. ..0.24).contains(&age) {
            c.modulate_since(mark, |y| {
                let depth = ((y - top) / height.max(1.)).clamp(0., 1.);
                0.56 + 0.44 * ease((age - 0.08 * depth) / 0.16)
            });
        }
    }

    pub(super) fn slider_aim(&mut self, field: super::SliderTarget, target: f32) -> f32 {
        let position = match self.aim {
            Some((key, last, time)) if key == field && !self.still && self.dt > 0.
                && self.last - time <= f64::from(self.dt) + 1e-5 => {
                    last + (target - last) * (1. - (-48. * self.dt).exp())
                }
            _ => target,
        };
        self.aim = Some((field, position, self.last));
        position
    }

    pub(super) fn sky_blend(&mut self, key: u64) -> Option<(u64, f32)> {
        let (current, previous, since) = self.sky_transition.get_or_insert((key, None, self.last));
        if *current != key {
            *previous = Some(*current);
            *current = key;
            *since = self.last;
        }
        let progress = ((self.last - *since) / 0.22) as f32;
        if self.still || !(0. ..1.).contains(&progress) {
            *previous = None;
        }
        previous.map(|old| (old, progress * progress * (3. - 2. * progress)))
    }

    pub(super) fn click_glint(&self, c:&mut Canvas<'_>, action:&super::HitAction,
        rect:[f32;4], radius:f32) {
        let Some(point)=self.origin else {return};
        let strength=self.press(action);
        if strength <= 0.001 || self.still {return;}
        let reach=rect[2].max(rect[3])*(1.12-strength);
        let tint=if c.light {DARK_INK}else{WHITE};
        c.push_solid(|d| d.push_clipped_glow(point,reach,rect,radius,alpha(tint,0.16*strength)));
    }

    pub(super) fn match_strength(&self) -> f32 {
        if self.still { return 0.65; }
        let age = (self.last - self.found_at) as f32;
        ease(age / 0.12) * (1. - ease((age - 0.62) / 0.84))
    }

    pub(super) fn glass_offset(&mut self, target: [f32;2], still: bool) -> [f32;2] {
        if still { self.glass_pointer = None; return [0.;2]; }
        let offset = self.glass_pointer.get_or_insert(target);
        let weight = 1. - (-7.5*self.dt).exp();
        for (v,t) in offset.iter_mut().zip(target) { *v += (t-*v)*weight; }
        *offset
    }

    pub(super) fn advance(&mut self, rt: &OverlayRuntime, t: &OverlayTelemetry) {
        self.still = rt.store.prefs.reduce_motion;
        if self.still {
            self.buttons.clear();
            self.page_started = None;
            self.sky_transition = None;
        }
        if rt.sky_preview.is_none() {
            self.sky_transition = None;
        }
        self.buttons.retain_mut(|(_, amount, visible)| std::mem::take(visible) && *amount > 0.001);
        if self.query != rt.option_search || self.view.is_none_or(|v| v.1 != rt.active_mod_settings) {
            self.query.clone_from(&rt.option_search);
            self.found_at = t.elapsed_secs;
        }
        self.origin = rt.studio.press.as_ref().and_then(|p| p.2);
        self.dragging=rt.dragging_slider;
        self.press=rt.studio.press.as_ref().and_then(|(start,action,_)|{
            let phase=(t.elapsed_secs-start) as f32 / super::tokens::PRESS_SECONDS;
            if rt.store.prefs.reduce_motion || !(0. ..1.).contains(&phase) { return None; }
            Some((action.clone(), (1.-phase).powi(2)))
        });
        self.age = rt.opened_at.map_or(1., |start| (t.elapsed_secs - start).max(0.) as f32);
        self.open = ease(self.age / 0.17);
        self.dt = (t.elapsed_secs - self.last).clamp(0., 0.12) as f32;
        self.last = t.elapsed_secs;
        // Settle all interpolation in this frame, including a change made while open.
        if rt.store.prefs.reduce_motion {
            self.age = 1.;
            self.open = 1.;
            self.dt = 1.;
        }
        let selected = rt.editing_selected.filter(|_| rt.mode == crate::overlay_state::OverlayMode::HudEditor);
        if self.inspected != selected {
            self.editor_hover.fill(None);
            self.inspected = selected;
        }
        let view = (rt.page, rt.active_mod_settings, rt.category, rt.store.prefs.catalog_layout());
        if !super::catalog::active(rt) || rt.opened_at.is_some() && self.age<self.dt {
            self.grid=Default::default();
        }
        self.sections.moving=false;
        if self.view != Some(view) || !rt.option_search.trim().is_empty() {
            self.sections=Default::default();
        }
        if self.view != Some(view) {
            self.page = if self.view.is_some() && self.dt > 0. { 0. } else { 1. };
            self.aim = None;
            self.page_started = (self.page == 0. && !self.still).then_some(self.last);
            self.view = Some(view);
            self.buttons.clear();
            self.sky_transition = None;
            self.controls.fill(None);
            self.tracks.clear();
            self.details.clear();
            self.settings_hover.fill(None);
            self.sidebar_index = None;
            self.preview_color = None;
            self.fields.clear();
            self.scale_index=None;
            self.palette_index = None;
            self.surface_index = None;
            self.selector=None;
            self.cards.fill(CardMotion::default());
            self.setting_switches.fill(None);
            self.preference_switches.fill(None);
            self.grid_scroll = rt.scroll_y;
        } else if self.dt <= 0. || (rt.scroll_y - self.grid_scroll).abs() < 0.2 {
            self.grid_scroll = rt.scroll_y;
        } else {
            self.grid_scroll += (rt.scroll_y - self.grid_scroll) * (1. - (-24. * self.dt).exp());
        }
        self.page += (1. - self.page) * ease(self.dt / 0.19);
        self.focus += (rt.search_focused as u8 as f32 - self.focus) * ease(self.dt / 0.20);
        if self
            .sampled
            .is_none_or(|last| t.elapsed_secs - last > 1.0 || t.elapsed_secs < last)
        {
            self.samples.fill(t.fps);
            self.sampled = None;
        }
        if self.sampled.is_none_or(|last| t.elapsed_secs - last >= 0.15) {
            self.samples.rotate_left(1);
            if let Some(newest) = self.samples.last_mut() {
                *newest = t.fps;
            }
            self.sampled = Some(t.elapsed_secs);
        }
    }
    pub(super) fn field_switch(&mut self, field: crate::details::Field, on: bool) -> f32 {
        animate_switch(self.fields.entry(field).or_default(), on, self.dt)
    }
    pub(super) fn layout_dt(&self)->f32{self.dt}
    pub(super) fn reveal_step(&self)->f32{
        if self.dt<=0. || self.dt>=1. {1.} else {1.-(-24.*self.dt).exp()}
    }
    pub(super) fn weather_clock(&mut self,hover:bool)->f32{
        if hover && self.dt<1. {self.weather_time+=self.dt;}
        self.weather_time
    }
    pub(super) fn detail(&mut self, key:super::detail::Part,target:f32,secs:f32)->f32{
        let slot=self.details.entry(key).or_default();
        if self.dt<=0. || self.dt>=1. { *slot=Some(target);return target; }
        approach(slot,target,self.dt,secs)
    }
    pub(super) fn track(&mut self, target: super::SliderTarget, f: f32, held: bool) -> f32 {
        // Use the field as the identity. Folding a row must never animate a
        // different setting from the old row's last position.
        let Some((_, value)) = self.tracks.iter_mut().find(|(t,_)| *t == target) else {
            self.tracks.push((target, f));
            return f;
        };
        let speed = if held { 94. } else { 42. };
        if self.dt <= 0. || self.dt >= 1. || (*value - f).abs() < 0.001 {
            *value = f;
        } else {
            *value += (f - *value) * (1. - (-speed * self.dt).exp());
        }
        *value
    }
    pub(super) fn over(&mut self,key:super::detail::Part,hot:bool)->f32 {
        self.detail(key,hot as u8 as f32,0.135)
    }
    pub(super) fn editor_hover(&mut self, slot: usize, hot: bool) -> f32 {
        animate_hover(&mut self.editor_hover[slot], hot, self.dt)
    }
    pub(super) fn toolbar_hover(&mut self, slot: usize, hot: bool) -> f32 {
        animate_hover(&mut self.toolbar_hover[slot], hot, self.dt)
    }
    pub(super) fn icon_motion(&self, amount: f32) -> f32 {
        if self.dt >= 1. { 0. } else { amount }
    }
    pub(super) fn nav_hover(&mut self, index: usize, hot: bool) -> f32 {
        animate_hover(&mut self.nav_hover[index], hot, self.dt)
    }
    pub(super) fn settings_hover(&mut self, index: usize, hot: bool) -> f32 {
        let Some(slot) = self.settings_hover.get_mut(index) else { return hot as u8 as f32 };
        animate_hover(slot, hot, self.dt)
    }
    pub(super) fn sidebar_position(&mut self, index: usize) -> f32 {
        approach(&mut self.sidebar_index, index as f32, self.dt, 0.16)
    }
    pub(super) fn preview_tint(&mut self, target: [f32; 4]) -> [f32; 4] {
        let color = self.preview_color.get_or_insert(target);
        *color = mix(*color, target, ease(self.dt / 0.18));
        *color
    }
    pub(super) fn tab(&mut self, x: f32, w: f32) -> (f32, f32) {
        let v = self.tab_pos.get_or_insert((x, w));
        let a = ease(self.dt / 0.17);
        v.0 += (x - v.0) * a;
        v.1 += (w - v.1) * a;
        *v
    }
    /// Each card keeps its own velocity. Moving from the body to a control
    /// releases the artwork while the surface stays highlighted.
    pub(super) fn card_hover(&mut self, id: ModId, hot: bool, preview: bool) -> (f32, f32, f32) {
        use super::regroup::Spring;
        let card = &mut self.cards[id as usize];
        let dt = self.dt;
        let surface = card.surface.get_or_insert_with(|| Spring::at(0.))
            .advance(hot as u8 as f32, dt, 0.001, 39.);
        // Crossing a card on the way to another one should only light its rim.
        // Use the fraction of this frame after the delay to avoid FPS-dependent timing.
        let delay = 0.045;
        let wait = if preview && card.elapsed == 0. { (delay - card.dwell).max(0.) } else { 0. };
        card.dwell = if preview { (card.dwell + dt).min(delay) } else { 0. };
        let entering = preview && (card.dwell >= delay || card.elapsed > 0.);
        let amount = card.body.get_or_insert_with(|| Spring::at(0.))
            .advance(entering as u8 as f32, (dt - wait).max(0.), 0.001,
                if entering { 34. } else { 43. });
        if amount > 0. {
            card.elapsed += (dt - wait).max(0.);
        } else {
            card.elapsed = 0.;
        }
        (surface, amount, card.elapsed)
    }

    pub(super) fn finish_cards(&mut self, visible: &[bool; ModId::ALL.len()]) {
        for (card, seen) in self.cards.iter_mut().zip(visible) {
            if !seen { *card = CardMotion::default(); }
        }
    }

    /// Keep a local position per card so a departing highlight fades in place,
    /// even if the pointer has already entered the next row.
    pub(super) fn card_light(&mut self, id: ModId, pointer: Option<[f32; 2]>, hover: f32) -> [f32; 2] {
        let light = &mut self.cards[id as usize].light;
        if let Some(target) = pointer {
            let from = light.get_or_insert(target);
            let weight = 1. - (-48. * self.dt).exp();
            for axis in 0..2 {
                from[axis] += (target[axis] - from[axis]) * weight;
            }
        } else if hover < 0.01 {
            *light = None;
        }
        light.unwrap_or([0.5; 2])
    }

    pub(super) fn card_actions(&mut self, id: ModId, starred: bool, over_star: bool, over_switch: bool) -> [f32; 3] {
        let card = &mut self.cards[id as usize];
        let favorite = animate_hover(&mut card.favorite, starred, self.dt);
        [
            animate_hover(&mut card.star_hover, over_star, self.dt),
            animate_hover(&mut card.switch_hover, over_switch, self.dt),
            4. * favorite * (1. - favorite),
        ]
    }

    pub(super) fn clock(&self) -> f64 { self.last }
    pub(super) fn playback_hover(&mut self, index: usize, hot: bool) -> f32 {
        let target = hot as u8 as f32;
        self.media_hover[index].get_or_insert_with(|| super::regroup::Spring::at(target))
            .advance(target, self.dt, 0.002, 32.)
    }
    pub(super) fn counter(&mut self, cat: ModCategory, value: usize) -> usize {
        approach(&mut self.counters[cat as usize], value as f32, self.dt, 0.13).round() as usize
    }
    pub(super) fn category(&mut self, category: ModCategory, selected: bool) -> f32 {
        animate_hover(&mut self.categories[category as usize], selected, self.dt)
    }
    pub(super) fn mod_switch(&mut self, id: ModId, on: bool) -> f32 {
        animate_switch(&mut self.mod_switches[id as usize], on, self.dt)
    }
    pub(super) fn setting_switch(&mut self, field: BoolField, on: bool) -> f32 {
        animate_switch(&mut self.setting_switches[field as usize], on, self.dt)
    }
    pub(super) fn row_hover(&mut self, index: usize, hot: bool) -> f32 {
        animate_hover(&mut self.controls[index], hot, self.dt)
    }
    pub(super) fn palette_position(&mut self, index: usize) -> f32 {
        approach(&mut self.palette_index, index as f32, self.dt, 0.16)
    }
    pub(super) fn surface_position(&mut self, index: usize) -> f32 {
        approach(&mut self.surface_index, index as f32, self.dt, 0.16)
    }
    pub(super) fn scale_position(&mut self, index: usize) -> f32 {
        approach(&mut self.scale_index, index as f32, self.dt, 0.15)
    }
    pub(super) fn sample_selection(&mut self, slot: u8, seconds: f32) -> f32 {
        approach(&mut self.selector, slot.min(8) as f32, self.dt, seconds)
    }
    pub(super) fn preference_switch(&mut self, field: PrefField, on: bool) -> f32 {
        animate_switch(&mut self.preference_switches[field as usize], on, self.dt)
    }
}

fn approach(slot:&mut Option<f32>, target:f32, dt:f32, duration:f32)->f32 {
    let v=slot.get_or_insert(target);
    if dt >= 1. || duration<=0. || (*v-target).abs()<0.005 {
        *v=target;
    } else {
        *v+=(target-*v)*(1.-(-5.*dt/duration).exp());
    }
    *v
}

fn animate_hover(slot: &mut Option<f32>, on: bool, dt: f32) -> f32 {
    approach(slot, u8::from(on) as f32, dt, 0.15)
}

fn animate_switch(slot: &mut Option<super::regroup::Spring>, on: bool, dt: f32) -> f32 {
    let target = on as u8 as f32;
    slot.get_or_insert_with(|| super::regroup::Spring::at(target))
        .advance(target, dt, 0.002, super::tokens::SWITCH_OMEGA)
}

// Each sprite has a 3-tone shaded palette, a white highlight and an optional dark edge.
fn sprite(c: &mut Canvas<'_>, cx: f32, cy: f32, preview_scale: f32, tint: [f32; 4], rows: &[&str]) {
    let unit = (preview_scale * 3.5).max(1.);
    let x = cx - rows[0].len() as f32 * unit * 0.5;
    let y = cy - rows.len() as f32 * unit * 0.5;
    c.push_solid(|d| {
        for (r, row) in rows.iter().enumerate() {
            for (i, v) in row.bytes().enumerate() {
                let color = match v {
                    b'1' => mix(tint, DARK_INK, 0.52),
                    b'2' => tint,
                    b'3' => mix(tint, WHITE, 0.56),
                    b'4' => WHITE,
                    _ => continue,
                };
                let px = x + i as f32 * unit;
                let py = y + r as f32 * unit;
                d.push_rect(
                    px.round(),
                    py.round(),
                    (px + unit).round() - px.round(),
                    (py + unit).round() - py.round(),
                    color,
                );
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn preview(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    t: &OverlayTelemetry,
    m: &Motion,
    id: ModId,
    x: f32,
    y: f32,
    preview_scale: f32,
    hover: f32,
) {
    draw_sample(c,rt,t,m,id,x,y,preview_scale,hover);
}

#[allow(clippy::too_many_arguments)]
fn draw_sample(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    t: &OverlayTelemetry,
    m: &Motion,
    id: ModId,
    x: f32,
    y: f32,
    preview_scale: f32,
    hover: f32,
) {
    let accent = rt.store.accent_rgba(1.);
    let lilac = mix(accent, WHITE, 0.44);
    let mint = [0.35, 0.95, 0.78, 1.];
    let blue = [0.36, 0.81, 1., 1.];
    let amber = [1., 0.75, 0.29, 1.];
    let rose = [1., 0.42, 0.66, 1.];
    let modern = false;
    let cfg = rt.store.profile().get(id);
    let phase = t.elapsed_secs as f32;
    let bob = hover * (phase * 5.).sin() * preview_scale * 2.;
    if super::item_sample::card(c, t, id, x, y+bob, preview_scale) { return; }
    let label = |c: &mut Canvas<'_>, text: &str, dy: f32, px: f32, col: [f32; 4]| {
        let size = (px * preview_scale)
            .min(px * preview_scale * 145. * preview_scale / c.measure(px * preview_scale, true, modern, text).max(1.));
        c.text_centered_in(
            x - 80. * preview_scale,
            y + (dy - 12.) * preview_scale,
            160. * preview_scale,
            24. * preview_scale,
            size,
            true,
            modern,
            text,
            col,
            false,
        );
    };
    match id {
        ModId::Speed | ModId::Direction | ModId::Biome | ModId::WorldClock | ModId::SessionTime | ModId::HealthHud | ModId::Saturation | ModId::FrameTime
        | ModId::LookBack | ModId::NowPlaying | ModId::Picture | ModId::TabList | ModId::CustomText => {
            if c.modern_font.is_some() {
                super::icons::symbol(c,super::icons::mod_symbol(id),x,y+bob,37.*preview_scale,lilac);
            } else {
                draw_icon(c,super::icons::mod_icon(id),x,y+bob,34.*preview_scale,lilac);
            }
        },
        ModId::Skybox => sprite(c,x,y+bob,preview_scale,lilac,&[
            "....4.....","..3..222..","....22222.","...2222222","..........",".11.....11","11111.1111"]),
        ModId::Viewmodel => draw_icon(c,IconKind::Sword,x+bob,y,34.*preview_scale,blue),
        ModId::ColorCorrection => c.push_solid(|d| {
            for (i,tint) in [rose,amber,mint,blue,lilac].into_iter().enumerate() {
                let height = (18. + (i as f32 * 0.8).sin()*14.)*preview_scale;
                d.push_rect(x+(i as f32*9.-21.)*preview_scale,y-height/2.,6.*preview_scale,height,tint);
            }
        }),
        ModId::Hotbar => c.push_solid(|d| {
            for j in 0..9 {
                let col = if j==4 {lilac} else {alpha(lilac,0.28)};
                d.push_rect(x+(j as f32-4.4)*12.*preview_scale,y-5.*preview_scale,10.*preview_scale,10.*preview_scale,col);
            }
        }),
        ModId::CameraTweaks => draw_icon(c,IconKind::Zoom,x,y+bob,34.*preview_scale,blue),
        ModId::Nametags => label(c,"Player",0.,18.,lilac),
        ModId::LowFire => sprite(c,x,y+bob,preview_scale,amber,&[
            "....2....","....22...","..2.222..","..22222.2",".22212222",".22111222","..111112.","...1111.."]),
        ModId::Particles => {
            for j in 0..15 {
                let a = j as f32 * 2.4 + if hover>0.001 {phase} else {0.};
                let r = (7. + (j % 4) as f32 * 6.) * preview_scale;
                draw_icon(c,IconKind::Plus,x+a.cos()*r,y+a.sin()*r,(6.+(j%3) as f32*2.)*preview_scale,[mint,rose,blue][j%3]);
            }
        }
        ModId::TimeChanger => label(c,["12:00","18:00","00:00","05:00"][cfg.mode.min(3) as usize],bob/preview_scale,22.,amber),
        ModId::WeatherChanger => sprite(c,x,y+bob,preview_scale,blue,&[
            "...222....","..22222...",".22222222.","2222222222","..........","..1..1..1.",".1..1..1.."]),
        ModId::ItemCounter => {
            for (i, (color, count)) in [(mint,"16"), (amber,"8"), (blue,"32")].into_iter().enumerate() {
                let left = x + (i as f32 * 42. - 59.) * preview_scale;
                sprite(c, left + 6.*preview_scale, y+bob, 0.75*preview_scale, color, &[".111.", "12221", "12221", ".111."]);
                c.text(left+16.*preview_scale, y+bob-5.*preview_scale, 10.*preview_scale, false, modern, count, INK, true);
            }
        }
        ModId::InventoryHud => c.push_solid(|d| {
            for j in 0..27 {
                d.push_rect(
                    x + ((j % 9) as f32 - 4.4) * 10. * preview_scale,
                    y + ((j / 9) as f32 - 1.4) * 10. * preview_scale,
                    8. * preview_scale,
                    8. * preview_scale,
                    if j % 7 == 0 { mint } else { alpha(lilac, 0.28) },
                );
            }
        }),
        ModId::FovChanger | ModId::ChatTweaks | ModId::ConfirmDisconnect | ModId::ScrollableTooltips
        | ModId::Exclusive | ModId::SkinLayers | ModId::WavyCapes | ModId::PlayerPreview | ModId::GuiBlur | ModId::MotionBlur =>
            draw_icon(c,mod_icon(id),x,y+bob,34.*preview_scale,if id.meta().cat_qol {lilac} else {mint}),
        ModId::Keystrokes => {
            for (i, (k, a, b, down)) in [
                ("W", 0., -13., t.key_w),
                ("A", -28., 14., t.key_a),
                ("S", 0., 14., t.key_s),
                ("D", 28., 14., t.key_d),
            ]
            .into_iter()
            .enumerate()
            {
                let active = down || (hover > 0.1 && (phase * 4.) as usize % 4 == i);
                let col = if active {
                    cfg.keystrokes.press_color.map(|v| v as f32 / 255.)
                } else {
                    [0.; 3]
                };
                let fill = if active {
                    [col[0], col[1], col[2], 1.]
                } else if i == 0 {
                    lilac
                } else {
                    [0.29, 0.30, 0.44, 1.]
                };
                let kx = x + (a - 12.) * preview_scale;
                let ky = y + (b - 12.) * preview_scale;
                c.push_solid(|d| {
                    d.push_rounded_rect(
                        kx,
                        ky + 2. * preview_scale,
                        24. * preview_scale,
                        24. * preview_scale,
                        5. * preview_scale,
                        mix(fill, DARK_INK, 0.55),
                    );
                    d.push_rounded_rect(kx, ky, 24. * preview_scale, 23. * preview_scale, 5.*preview_scale, fill);
                });
                c.text_centered_in(
                    kx,
                    ky,
                    24. * preview_scale,
                    23. * preview_scale,
                    13. * preview_scale,
                    true,
                    modern,
                    k,
                    if active || (i == 0) { DARK_INK } else { WHITE },
                    false,
                );
            }
        }
        ModId::Cps => {
            let counts=[rt.lmb_clicks.len(),rt.rmb_clicks.len()];
            for (i, n) in counts.into_iter().enumerate() {
                if i == 1 && !cfg.hud.cps_both_buttons {
                    break;
                }
                let cx = x + if !cfg.hud.cps_both_buttons {
                    0.
                } else if i == 0 {
                    -28. * preview_scale
                } else {
                    28. * preview_scale
                };
                let a = if i == 0 { blue } else { rose };
                c.text_centered_in(
                    cx - 25. * preview_scale,
                    y - 22. * preview_scale,
                    50. * preview_scale,
                    26. * preview_scale,
                    23. * preview_scale,
                    true,
                    modern,
                    &n.to_string(),
                    a,
                    false,
                );
                c.text_centered_in(
                    cx - 25. * preview_scale,
                    y + 6. * preview_scale,
                    50. * preview_scale,
                    18. * preview_scale,
                    11. * preview_scale,
                    true,
                    modern,
                    if i == 0 { "LMB" } else { "RMB" },
                    INK_2,
                    false,
                );
            }
            if cfg.hud.cps_both_buttons {
                c.push_solid(|d| d.push_rect(x, y - 17. * preview_scale, preview_scale, 34. * preview_scale, LINE_2));
            }
        }
        ModId::Fps => {
            label(c, &format!("{:.0} FPS", t.fps), -9., 19., mint);
            let samples=&m.samples;
            let max = samples.iter().copied().fold(1., f32::max);
            c.push_solid(|d| {
                for (i, v) in samples.iter().enumerate() {
                    let h = (2. + 12. * v / max) * preview_scale;
                    d.push_rounded_rect(
                        x + (i as f32 * 5. - 49.) * preview_scale,
                        y + 21. * preview_scale - h,
                        3. * preview_scale,
                        h,
                        preview_scale,
                        alpha(mint, 0.32 + 0.032 * i as f32),
                    );
                }
            });
        }
        ModId::Coordinates => {
            label(c, "X      Y      Z", -12., 13., lilac);
            label(c, &format!("{:.0}   {:.0}   {:.0}", t.pos_x, t.pos_y, t.pos_z), 10., 16., INK);
        }
        ModId::Ping => {
            c.push_solid(|d| {
                for i in 0..5 {
                    let h = (5. + i as f32 * 4.) * preview_scale;
                    d.push_rounded_rect(
                        x + (i as f32 * 10. - 24.) * preview_scale,
                        y - h,
                        7. * preview_scale,
                        h,
                        1.5 * preview_scale,
                        if t.ping_ms >= 0 && t.ping_ms <= (5 - i) * 60 { mint } else { RAISE_3 },
                    );
                }
            });
            let value=if t.ping_ms<0 {"-- ms".to_owned()}else{format!("{} ms", t.ping_ms)};
            label(c, &value, 14., 14., INK);
        }
        ModId::Clock => {
            let h = if cfg.hud.clock_24h {
                t.local_hour
            } else {
                (t.local_hour + 11) % 12 + 1
            };
            let suffix = if cfg.hud.clock_seconds {
                format!(":{:02}", t.local_sec)
            } else {
                String::new()
            };
            label(c, &format!("{h:02}:{:02}{suffix}", t.local_min), 0., 24., amber);
        }
        ModId::Crosshair => {
            c.push_solid(|d| {
                d.push_circle(x, y, 29. * preview_scale, [0.05, 0.05, 0.09, 1.]);
                d.push_circle_ring(x, y, 29. * preview_scale, false, LINE_2);
            });
            studio::reticle(
                c,
                x,
                y,
                cfg,
                preview_scale * 1.6_f32.min(44. / (cfg.reticle.size as f32).max(1.)),
                if cfg.style.chroma {
                    chroma_rgba(t.elapsed_secs, 1.)
                } else {
                    rgb_u8(cfg.reticle.color, 1.)
                },
            );
        }
        ModId::ArmorStatus => {
            sprite(
                c,
                x,
                y - 4. * preview_scale + bob,
                preview_scale,
                blue,
                &[
                    ".33.....33.",
                    "3433...3332",
                    "43333333222",
                    "33333222221",
                    "13332222211",
                    "..3222221..",
                    "..3222221..",
                    "..3222221..",
                    "..2222221..",
                    "..1111111..",
                ],
            );
            c.push_solid(|d| {
                for (i, p) in t.armor.iter().enumerate() {
                    let a = x + (i as f32 * 16. - 31.) * preview_scale;
                    d.push_rect(a, y + 21. * preview_scale, 14. * preview_scale, 3. * preview_scale, RAISE_3);
                    if let Some(piece) = p {
                        d.push_rect(
                            a,
                            y + 21. * preview_scale,
                            14. * preview_scale * piece.durability_frac,
                            3. * preview_scale,
                            mint,
                        );
                    }
                }
            });
        }
        ModId::PotionEffects => {
            let tint = t.potions.first().map_or(rose, |p| rgb_u8(p.color_rgb, 1.));
            sprite(
                c,
                x,
                y + bob,
                preview_scale,
                tint,
                &[
                    "...33333...",
                    "...11111...",
                    "....4.3....",
                    "....4.3....",
                    "...4...3...",
                    "..4.....3..",
                    ".432222223.",
                    "43233222221",
                    "42342222221",
                    "42222222221",
                    ".322222211.",
                    "..1111111..",
                ],
            );
        }
        ModId::OldAnimations => sprite(c, x + bob, y - 2. * preview_scale, preview_scale, blue, &[
            ".........33", "........342", ".......3421", "......3421.", ".....3421..",
            "1...3421...", ".123421....", "..1221.....", "..31.21....", ".31...1....", "11.........",
        ]),
        ModId::DamageTint => {
            let mut color = cfg.effect_rgba(t.elapsed_secs);
            color[3] = 1.;
            sprite(c, x, y - preview_scale, preview_scale * (1. + 0.07 * hover * (phase * 7.).sin()), color, &[
                ".111...111.", "13321.12221", "14322122221", "13222222221", "12222222221",
                ".122222221.", "..1222221..", "...12221...", "....121....", ".....1.....",
            ]);
        }
        ModId::HurtCam => sprite(c, x + bob, y, preview_scale, amber, &[
            ".1.........1.", "1..3333333..1", "1.31.....13.1", "..31..3..13..",
            "..31.343.13..", "..31..3..13..", "1.31.....13.1", "1..3333333..1", ".1.........1.",
        ]),
        ModId::GlintCustomizer | ModId::KillEffects => {
            let mut color = cfg.effect_rgba(t.elapsed_secs);
            color[3] = 1.;
            sprite(c, x, y + bob, preview_scale, color, &[
                ".....4.....", "..3..4.....", ".343.3.....", "..3.343....", "...34443...",
                "44344444344", "...34443...", "....343..3.", ".....3..343", ".....4...3.", ".....4.....",
            ]);
        }
        ModId::BlockHighlight => {
            let style = crate::overlay_state::config::SelectionStyle::new(cfg, t.elapsed_secs);
            c.push_solid(|d| {
                let r = 17. * preview_scale;
                style.face(1., 1., true, |[u, v, w, h], edge| {
                    let start = d.vertices.len();
                    d.push_rect(x-r+u*2.*r, y-r+v*2.*r, w*2.*r, h*2.*r, style.color(edge, 1.-v));
                    if edge {
                        for vertex in &mut d.vertices[start..] {
                            vertex.color = style.color(true, (y+r-vertex.pos[1])/(2.*r));
                        }
                    }
                });
            });
        }
        ModId::ItemPhysics => {
            let jump = hover * (phase * 3.5).sin().abs();
            let width = (34. - 10. * jump) * preview_scale;
            c.push_solid(|d| {
                d.push_rect(
                    x - width * 0.5,
                    y + 20. * preview_scale,
                    width,
                    3. * preview_scale,
                    alpha(mint, 0.35 - 0.15 * jump),
                );
            });
            sprite(c, x, y - (3. + jump * 10.) * preview_scale, preview_scale, mint, &[
                "...22222...", "..2333332..", ".233332222.", "23332222222",
                "12222222221", ".122222221.", "..1222221..", "...12221...",
                "....121....", ".....1.....",
            ]);
        }
        ModId::ReachCombo => {
            label(
                c,
                &format!(
                    "{:.2} blocks",
                    if t.last_reach_age_secs < 4. { t.last_reach_blocks } else { 0. }
                ),
                -10.,
                17.,
                INK,
            );
            label(c, &format!("{} combo", t.combo_count), 12., 14., rose);
        }
        ModId::ToggleSprint => sprite(
            c,
            x + 3. * preview_scale * hover,
            y,
            preview_scale,
            amber,
            &[
                "22...33....",
                "122...33...",
                "..22...33..",
                "...22...33.",
                "....22...33",
                "...22...33.",
                "..22...33..",
                ".22...33...",
                "22...33....",
            ],
        ),
        ModId::Zoom => {
            draw_icon(c, IconKind::Zoom, x, y - 7. * preview_scale, 31. * preview_scale, blue);
            label(c, &format!("{:.1}×", cfg.zoom.factor), 17., 14., INK);
        }
        ModId::Fullbright => sprite(
            c,
            x,
            y + bob,
            preview_scale,
            amber,
            &[
                ".....2.....",
                ".2...3...2.",
                "..3.....3..",
                "....333....",
                "...34432...",
                "23.34322.32",
                "...33222...",
                "....222....",
                "..3.....3..",
                ".2...3...2.",
                ".....2.....",
            ],
        ),
        ModId::Freelook => sprite(
            c,
            x,
            y + bob,
            preview_scale,
            lilac,
            &[
                "...3333333...",
                "..33.....33..",
                ".33..222..33.",
                "33..23422..33",
                ".22..222..22.",
                "..22.....22..",
                "...2222222...",
            ],
        ),
        ModId::ScoreboardTweaks => c.push_solid(|d| {
            for (i, width) in [65., 45., 55., 34.].into_iter().enumerate() {
                let top = y + (i as f32 * 11. - 19.) * preview_scale;
                d.push_rounded_rect(
                    x - 33. * preview_scale,
                    top,
                    width * preview_scale,
                    5. * preview_scale,
                    preview_scale,
                    if i == 0 { amber } else { INK_2 },
                );
                if i > 0 && !cfg.scoreboard.hide_numbers {
                    d.push_rect(x + 27. * preview_scale, top, 5. * preview_scale, 5. * preview_scale, rose);
                }
            }
        }),
    }
}
