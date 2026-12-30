//! Individual sound controls. The input and drawing paths share GUI-pixel rectangles.

use crate::components::{
    background::push_scrolled_background,
    buttons::{
        button_text_color, button_uv, push_vanilla_button_bg, push_vanilla_slider, slider_ratio_at,
    },
    point_in_rect,
    text::{push_centered_button_label, push_centered_title_screen},
};
use crate::{
    debug_and_widgets::GuiTextField,
    screens::{ScreenDrawBatches, ScreenTexture, mouse_to_gui},
    vanilla_hud::ScaledResolution,
};
use std::collections::BTreeMap;

pub const VISIBLE_SOUNDS: usize = 6;
const ROW: i32 = 23;
const FIRST: i32 = 70;
pub struct EventMixer {
    pub levels: BTreeMap<String, u8>,
    pub search: GuiTextField,
    pub open: bool,
    pub changed_only: bool,
    pub first: usize,
    pub drag: Option<String>,
    pub scroll_drag: Option<i32>,
    pub playing: Option<String>,
    pub notice: String,
    pub confirm_until: f64,
    pub dirty: bool,
    pub names: Vec<String>,
    pub catalog: Vec<String>,
}
impl Default for EventMixer {
    fn default() -> Self {
        Self {
            levels: BTreeMap::new(),
            search: GuiTextField::new(72, 15, 45, 204, 20),
            open: false,
            changed_only: false,
            first: 0,
            drag: None,
            scroll_drag: None,
            playing: None,
            notice: String::new(),
            confirm_until: 0.,
            dirty: false,
            names: Vec::new(),
            catalog: Vec::new(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventAction {
    Categories,
    Events,
    Changed,
    Preview(usize),
    Reset(usize),
    Volume(usize),
    Scroll,
    ResetAll,
    Done,
}
use EventAction::*;
type Rect = [i32; 3];
fn left(r: ScaledResolution) -> i32 {
    r.scaled_width as i32 / 2 - 155
}
fn rect(r: ScaledResolution, a: EventAction) -> Rect {
    let x = left(r);
    match a {
        Categories => [x, 20, 153],
        Events => [x + 157, 20, 153],
        Changed => [x + 209, 45, 101],
        Preview(i) => [x + 126, FIRST + ROW * i as i32, 36],
        Volume(i) => [x + 165, FIRST + ROW * i as i32, 93],
        Reset(i) => [x + 261, FIRST + ROW * i as i32, 41],
        Scroll => [x + 304, FIRST, 6],
        Done => [x + 209, 211, 101],
        ResetAll => [x + 104, 211, 101],
    }
}
fn hit(r: ScaledResolution, mouse: Option<(i32, i32)>, a: EventAction) -> bool {
    let [x, y, w] = rect(r, a);
    mouse.is_some_and(|(mx, my)| {
        point_in_rect(
            mx,
            my,
            x,
            y,
            w,
            if a == Scroll {
                ROW * VISIBLE_SOUNDS as i32 - 3
            } else {
                20
            },
        )
    })
}
pub fn event_tab_hit(r: ScaledResolution, x: f32, y: f32) -> bool {
    hit(r, mouse_to_gui(r, x, y), Events)
}
pub fn event_percent(r: ScaledResolution, x: f32) -> u8 {
    let [l, _, w] = rect(r, Volume(0));
    (100. * slider_ratio_at(x / r.scale_factor.max(1) as f32, l, w)).round() as u8
}
fn label(name: &str) -> String {
    let short = match name {
        "ambient.cave.cave" => "Cave ambience",
        "ambient.weather.rain" => "Rain",
        "ambient.weather.thunder" => "Thunder",
        "fire.fire" => "Fire crackle",
        "portal.portal" => "Portal ambience",
        "gui.button.press" => "Button click",
        "random.bow" => "Bow shot",
        "random.bowhit" => "Arrow impact",
        "random.orb" => "XP orb",
        "random.levelup" => "Level up",
        "random.pop" => "Item pickup",
        "random.explode" => "Explosion",
        "random.successful_hit" => "Hit marker",
        "random.chestopen" => "Open chest",
        "random.chestclosed" => "Close chest",
        "random.anvil_use" => "Use anvil",
        "random.anvil_land" => "Anvil landing",
        "random.anvil_break" => "Anvil breaking",
        "game.tnt.primed" => "TNT primed",
        "mob.cat.hitt" => "Cat hurt",
        _ => name
            .strip_prefix("game.")
            .or_else(|| name.strip_prefix("mob."))
            .or_else(|| name.strip_prefix("random."))
            .unwrap_or(name),
    };
    let mut s = short
        .replace(['.', '_', ':', '/'], " ")
        .replace("dig ", "Break ")
        .replace("step ", "Footsteps / ")
        .replace("enderdragon", "ender dragon")
        .replace("endermen", "enderman")
        .replace("irongolem", "iron golem")
        .replace("magmacube", "magma cube")
        .replace("largeBlast", "large blast")
        .replace("fireCharge", "fire charge")
        .replace("zombiepig zpig", "zombie pigman ")
        .replace(" say", " idle");
    if let Some(first) = s.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    s
}
impl EventMixer {
    pub fn index_names(&mut self) {
        self.names.sort_unstable();
        self.catalog = self
            .names
            .iter()
            .map(|name| format!("{} {}", name, label(name)).to_ascii_lowercase())
            .collect();
    }
    pub fn results(&self) -> Vec<usize> {
        let query = self.search.text.trim().to_ascii_lowercase();
        self.names
            .iter()
            .enumerate()
            .filter(|(index, key)| {
                (!self.changed_only
                    || self.levels.contains_key(*key)
                    || self.drag.as_ref() == Some(*key))
                    && (query.is_empty()
                        || query
                            .split_whitespace()
                            .all(|word| self.catalog.get(*index).unwrap_or(key).contains(word)))
            })
            .map(|(i, _)| i)
            .collect()
    }
    pub fn set(&mut self, key: &str, v: u8) {
        if self.levels.get(key).copied().unwrap_or(100) == v {
            return;
        }
        if v >= 100 {
            self.levels.remove(key);
        } else {
            self.levels.insert(key.to_owned(), v);
        }
        self.dirty = true;
    }
    pub fn action(&self, r: ScaledResolution, x: f32, y: f32, count: usize) -> Option<EventAction> {
        let mouse = mouse_to_gui(r, x, y);
        [Categories, Changed, Done, ResetAll]
            .into_iter()
            .chain((count > VISIBLE_SOUNDS).then_some(Scroll))
            .chain(
                (0..count.saturating_sub(self.first).min(VISIBLE_SOUNDS))
                    .flat_map(|i| [Preview(i), Volume(i), Reset(i)]),
            )
            .find(|&a| hit(r, mouse, a))
    }
    pub fn scroll_thumb(&self, count: usize) -> (i32, i32) {
        let track = ROW * VISIBLE_SOUNDS as i32 - 3;
        let h = (track * VISIBLE_SOUNDS as i32 / count.max(VISIBLE_SOUNDS) as i32).max(10);
        (
            FIRST
                + ((track - h) as f32 * self.first as f32
                    / count.saturating_sub(VISIBLE_SOUNDS).max(1) as f32)
                    .round() as i32,
            h,
        )
    }
    pub fn scroll_to(&mut self, y: i32, count: usize, grab: i32) {
        let (_, h) = self.scroll_thumb(count);
        let room = ROW * VISIBLE_SOUNDS as i32 - 3 - h;
        self.first = (((y - grab - FIRST) as f32 / room.max(1) as f32).clamp(0., 1.)
            * count.saturating_sub(VISIBLE_SOUNDS) as f32)
            .round() as usize;
    }
}
fn button(
    out: &mut ScreenDrawBatches,
    r: ScaledResolution,
    m: Option<(i32, i32)>,
    a: EventAction,
    text: &str,
    enabled: bool,
    selected: bool,
) {
    let [x, y, w] = rect(r, a);
    let s = r.scale_factor as f32;
    let over = hit(r, m, a);
    push_vanilla_button_bg(
        out.batch_mut(ScreenTexture::GuiWidgets),
        x,
        y,
        w,
        20,
        button_uv(enabled, over || selected),
        s,
    );
    push_centered_button_label(
        out,
        x,
        y,
        w,
        20,
        text,
        if selected {
            [1., 0.93, 0.52, 1.]
        } else {
            button_text_color(enabled, over)
        },
        s,
    );
}
pub(super) fn tabs(
    out: &mut ScreenDrawBatches,
    r: ScaledResolution,
    m: Option<(i32, i32)>,
    events: bool,
) {
    button(out, r, m, Categories, "Categories", true, !events);
    button(out, r, m, Events, "Individual sounds", true, events);
}
fn fit(text: &str, w: f32) -> String {
    if crate::quad::measure_unicode_text(1., text) <= w {
        return text.to_owned();
    }
    let mut s: String = text.chars().take(40).collect();
    while !s.is_empty() && crate::quad::measure_unicode_text(1., &s) > w - 10. {
        s.pop();
    }
    s + "..."
}
pub fn build_event_screen(
    r: ScaledResolution,
    state: &EventMixer,
    x: f32,
    y: f32,
    now: f64,
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    let s = r.scale_factor as f32;
    let m = mouse_to_gui(r, x, y);
    let l = left(r);
    push_scrolled_background(
        out.batch_mut(ScreenTexture::OptionsBackground),
        0,
        0,
        r.scaled_width as i32,
        r.scaled_height as i32,
        s,
        false,
        0,
    );
    let rows = state.results();
    let hover = m
        .filter(|(mx, my)| {
            *mx >= l && *mx < l + 302 && *my >= FIRST && *my < FIRST + ROW * VISIBLE_SOUNDS as i32
        })
        .and_then(|(_, my)| rows.get(state.first + ((my - FIRST) / ROW) as usize));
    let title = if !state.notice.is_empty() {
        state.notice.as_str()
    } else {
        hover.map_or("Music & Sound Options", |&i| state.names[i].as_str())
    };
    push_centered_title_screen(&mut out, r.scaled_width as i32, 6, &fit(title, 302.), s);
    tabs(&mut out, r, m, true);
    state.search.render_into(&mut out, r, now);
    if state.search.text.is_empty() && !state.search.is_focused {
        crate::screens::push_screen_text(
            &mut out,
            (l + 5) as f32 * s,
            51. * s,
            s,
            "Search sounds  (Ctrl+F)",
            [0.7, 0.7, 0.7, 1.],
            false,
        );
    }
    button(
        &mut out,
        r,
        m,
        Changed,
        if state.changed_only {
            "Show all"
        } else {
            "Modified only"
        },
        true,
        state.changed_only,
    );
    for (i, &idx) in rows
        .iter()
        .skip(state.first)
        .take(VISIBLE_SOUNDS)
        .enumerate()
    {
        let name = &state.names[idx];
        let v = state.levels.get(name).copied().unwrap_or(100);
        let play = state.playing.as_ref() == Some(name);
        let [bx, by, bw] = rect(r, Volume(i));
        let ink = if play {
            [0.57, 1., 0.64, 1.]
        } else if v != 100 {
            [1., 0.87, 0.50, 1.]
        } else {
            [1.; 4]
        };
        let text = fit(&label(name), 121.);
        if !crate::options_view::push_modern_label(&mut out, [l, by, 122, 20], s, &text, ink) {
            crate::screens::push_screen_text(
                &mut out,
                l as f32 * s,
                (by + 6) as f32 * s,
                s,
                &text,
                ink,
                true,
            );
        }
        button(
            &mut out,
            r,
            m,
            Preview(i),
            if play { "Stop" } else { "Play" },
            true,
            play,
        );
        push_vanilla_slider(
            out.batch_mut(ScreenTexture::GuiWidgets),
            bx,
            by,
            bw,
            20,
            v as f32 / 100.,
            s,
        );
        let val = if v == 0 {
            "OFF".into()
        } else {
            format!("{v}%")
        };
        push_centered_button_label(
            &mut out,
            bx,
            by,
            bw,
            20,
            &val,
            button_text_color(true, hit(r, m, Volume(i))),
            s,
        );
        button(&mut out, r, m, Reset(i), "Reset", v != 100, false);
    }
    if rows.is_empty() {
        push_centered_title_screen(
            &mut out,
            r.scaled_width as i32,
            125,
            if state.names.is_empty() {
                "No sounds loaded"
            } else {
                "No matching sounds"
            },
            s,
        );
    }
    if rows.len() > VISIBLE_SOUNDS {
        let [x, y, w] = rect(r, Scroll);
        let (t, h) = state.scroll_thumb(rows.len());
        let d = out.batch_mut(ScreenTexture::Solid);
        d.push_rect(
            x as f32 * s,
            y as f32 * s,
            w as f32 * s,
            (ROW * VISIBLE_SOUNDS as i32 - 3) as f32 * s,
            [0., 0., 0., 0.55],
        );
        d.push_rect(
            x as f32 * s,
            t as f32 * s,
            w as f32 * s,
            h as f32 * s,
            [0.78, 0.78, 0.84, 1.],
        );
    }
    let count = if rows.is_empty() {
        "0 sounds".to_string()
    } else {
        format!(
            "{}-{} / {}",
            state.first + 1,
            (state.first + VISIBLE_SOUNDS).min(rows.len()),
            rows.len()
        )
    };
    push_centered_button_label(&mut out, l, 211, 100, 20, &count, [0.85, 0.85, 0.9, 1.], s);
    button(
        &mut out,
        r,
        m,
        ResetAll,
        if state.confirm_until > now {
            "Reset all?"
        } else {
            "Reset all"
        },
        !state.levels.is_empty(),
        false,
    );
    button(&mut out, r, m, Done, "Done", true, false);
    out.prune_empty();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_mute_reset_and_scroll_endpoints() {
        let mut state = EventMixer::default();
        state.names = (0..246).map(|i| format!("mob.cat.sound{i}")).collect();
        state.scroll_to(300, 246, 0);
        assert_eq!(state.first, 240);
        state.scroll_to(0, 246, 0);
        assert_eq!(state.first, 0);
        state.index_names();
        state.search.set_text("SOUND19 Cat");
        assert_eq!(state.results().len(), 11);
        state.set("mob.cat.sound19", 0);
        state.changed_only = true;
        let hits=state.results();
        assert_eq!(hits.len(), 1);
        assert_eq!(state.names[hits[0]], "mob.cat.sound19");
        state.set("mob.cat.sound19", 100);
        assert!(state.results().is_empty() && state.levels.is_empty());
    }
    #[test]
    fn every_row_hit_matches_drawn_rect_for_each_scale() {
        let m = EventMixer::default();
        for scale in [1, 2, 3] {
            let r = ScaledResolution::new(340 * scale, 240 * scale, scale as _, false);
            let s = r.scale_factor as f32;
            for a in [Categories, Changed, Scroll, ResetAll, Done]
                .into_iter()
                .chain((0..6).flat_map(|i| [Preview(i), Reset(i), Volume(i)]))
            {
                let [x, y, w] = rect(r, a);
                assert_eq!(
                    m.action(r, (x + w / 2) as f32 * s, (y + 10) as f32 * s, 246),
                    Some(a)
                );
            }
            assert!(event_tab_hit(r, 200. * s, 30. * s));
            let [x, _, w] = rect(r, Volume(3));
            assert_eq!(event_percent(r, x as f32 * s), 0);
            assert_eq!(event_percent(r, (x + w) as f32 * s), 100);
            assert_eq!(event_percent(r, (x as f32 + w as f32 / 2.) * s), 50);
        }
    }
}
