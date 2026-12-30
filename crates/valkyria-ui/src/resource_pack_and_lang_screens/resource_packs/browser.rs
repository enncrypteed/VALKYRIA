use super::*;
use crate::debug_and_widgets::GuiTextField;
use crate::modern_font::{PINNED_MODERN_FONT_ATLAS_KEY, Symbol};
use ResourcePackColumn::{Available, Selected};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
struct Drag {
    source: ResourcePackColumn,
    index: usize,
    origin: [f32; 2],
    grab: [f32; 2],
    moving: bool,
    target: Option<(ResourcePackColumn, usize)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PackBrowser {
    pub search: GuiTextField,
    pub favorites: BTreeSet<String>,
    pub presets: [Option<Vec<String>>;3],
    feedback: Option<(f64,String)>,
    pub only_stars: bool,
    pub(super) rows: [Vec<usize>; 2],
    drag: Option<Drag>,
    pub(super) offsets: [Vec<f32>; 2],
    pointer: [f32; 2],
    now: f64,
    pub prefs_changed: bool,
}

fn field_box(res: ScaledResolution) -> (i32, i32, i32, i32) {
    (res.scaled_width as i32 / 2 - 46, 13, 136, 10)
}

fn matches(pack: &ResourcePackEntryUi, q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    let mut plain = String::new();
    for value in [&pack.name, &pack.id, &pack.description] {
        let mut chars = value.chars();
        while let Some(c) = chars.next() {
            if c == '§' {
                chars.next();
            } else {
                plain.extend(c.to_lowercase());
            }
        }
        plain.push(' ');
    }
    q.split_whitespace().all(|word| plain.contains(word))
}

impl ResourcePacksScreenState {
    pub fn enable_browser(&mut self, stars: BTreeSet<String>, order: &[String]) {
        let mut search = GuiTextField::new(72, 0, 0, 136, 10);
        search.enable_background_drawing = false;
        search.max_string_length = 96;
        let rank: std::collections::HashMap<_, _> =
            order.iter().enumerate().map(|(i, id)| (id, i)).collect();
        self.available
            .sort_by_key(|e| rank.get(&e.id).copied().unwrap_or(usize::MAX));
        self.browser = Some(PackBrowser {
            search,
            favorites: stars,
            presets: Default::default(),
            feedback: None,
            only_stars: false,
            rows: Default::default(),
            offsets: Default::default(),
            drag: None,
            pointer: [0.; 2],
            now: 0.,
            prefs_changed: false,
        });
        self.rebuild_browser();
    }

    pub fn rebuild_browser(&mut self) {
        let Some(b) = &mut self.browser else { return };
        let q = b.search.text().trim().to_lowercase();
        self.available.sort_by_key(|e| !b.favorites.contains(&e.id));
        for (i, packs) in [&self.available, &self.selected].into_iter().enumerate() {
            b.rows[i] = packs
                .iter()
                .enumerate()
                .filter(|(_, p)| (!b.only_stars || b.favorites.contains(&p.id)) && matches(p, &q))
                .map(|(index, _)| index)
                .collect();
            b.offsets[i] = vec![0.; packs.len()];
        }
        b.drag = None;
    }

    pub fn update_filter(&mut self) {
        self.available_scroll = 0.;
        self.selected_scroll = 0.;
        self.rebuild_browser();
    }

    pub(super) fn stack_neighbor(&self, index: usize, direction: isize) -> Option<usize> {
        let next = if let Some(b) = &self.browser {
            let rows = &b.rows[Selected as usize];
            let slot = rows.iter().position(|&i| i == index)?;
            *rows.get(slot.checked_add_signed(direction)?)?
        } else {
            index.checked_add_signed(direction)?
        };
        self.selected
            .get(next)
            .filter(|p| !p.is_default)
            .map(|_| next)
    }

    pub(super) fn visible_len(&self, col: ResourcePackColumn) -> usize {
        if let Some(b) = &self.browser {
            b.rows[col as usize].len()
        } else if col == Available {
            self.available.len()
        } else {
            self.selected.len()
        }
    }

    pub(super) fn row_index(&self, col: ResourcePackColumn, slot: usize) -> usize {
        self.browser
            .as_ref()
            .map_or(slot, |b| b.rows[col as usize][slot])
    }

    pub fn escape_browser(&mut self) -> bool {
        let Some(b) = &mut self.browser else {
            return false;
        };
        if b.drag.take().is_some() {
            return true;
        }
        if b.search.is_focused || !b.search.text().is_empty() {
            b.search.set_text("");
            b.search.set_focused(false);
            self.update_filter();
            return true;
        }
        if b.only_stars {
            b.only_stars = false;
            self.update_filter();
            return true;
        }
        false
    }

    pub fn preset_press(&mut self, res: ScaledResolution, px: f32, py: f32, shift: bool) -> bool {
        let Some((x,y)) = mouse_to_gui(res,px,py) else {return false};
        let dx = x - (res.scaled_width as i32/2 - 141);
        if !(7..28).contains(&y) || !(0..69).contains(&dx) || dx%23 >= 21 {return false}
        let Some(b) = self.browser.as_mut() else {return false};
        b.search.set_focused(false);
        let slot = (dx/23) as usize;
        let number = slot + 1;
        if shift || b.presets[slot].is_none() {
            b.presets[slot] = Some(self.selected.iter().filter(|p| !p.is_default).map(|p|p.id.clone()).collect());
            b.prefs_changed = true;
            b.feedback = Some((b.now+1.4,format!("Saved {number}")));
            return true;
        }
        let ids = b.presets[slot].as_ref().unwrap();
        if ids.iter().any(|id| !self.available.iter().chain(&self.selected).any(|p| !p.is_default && p.id == *id)) {
            b.feedback = Some((b.now+2.,"Missing pack".into()));
            return true;
        }
        self.available.extend(self.selected.drain(..).filter(|p| !p.is_default));
        for id in ids {
            if let Some(i) = self.available.iter().position(|p| &p.id==id) {
                self.selected.push(self.available.remove(i));
            }
        }
        b.feedback = Some((b.now+1.4,format!("Loaded {number}")));
        b.only_stars = false;
        b.search.set_text("");
        self.changed = true;
        self.ensure_default_pinned();
        self.update_filter();
        true
    }

    pub fn browser_press(&mut self, res: ScaledResolution, px: f32, py: f32, held: bool) -> bool {
        let Some((x, y)) = mouse_to_gui(res, px, py) else {
            return false;
        };
        let center = res.scaled_width as i32 / 2;
        let Some(b) = &mut self.browser else {
            return false;
        };
        b.search.set_gui_rect(field_box(res));
        b.search.set_focused(false);
        if (7..28).contains(&y) {
            if (center - 66..center + 112).contains(&x) {
                if x >= center + 91 && !b.search.text().is_empty() {
                    b.search.set_text("");
                    b.search.set_focused(true);
                    self.update_filter();
                } else {
                    b.search.mouse_clicked_gui(
                        x.clamp(center - 46, center + 89),
                        y.clamp(13, 22),
                        0,
                    );
                }
                return true;
            }
            if (center + 118..center + 204).contains(&x) {
                b.only_stars = !b.only_stars;
                self.update_filter();
                return true;
            }
        }
        for col in [Available, Selected] {
            let Some((idx, rx, ry)) = self.hit_slot_gui(res, col, x, y) else {
                continue;
            };
            let pack = if col == Available {
                &self.available[idx]
            } else {
                &self.selected[idx]
            };
            if pack.is_default || ry >= 32 || rx < 0 {
                continue;
            }
            let b = self.browser.as_mut().unwrap();
            if rx >= RESOURCE_PACK_LIST_WIDTH - 29 {
                if !b.favorites.remove(&pack.id) {
                    b.favorites.insert(pack.id.clone());
                }
                b.prefs_changed = true;
                self.rebuild_browser();
                self.clamp_scrolls(res);
                return true;
            }
            if held {
                b.drag = Some(Drag {
                    source: col,
                    index: idx,
                    origin: [px, py],
                    grab: [rx as f32, ry as f32],
                    moving: false,
                    target: None,
                });
                return true;
            }
        }
        false
    }

    /// The actual stack is unchanged while the pointer is held. Motion is in
    /// logical row space so filtering and edge scrolling share hit geometry.
    pub fn browser_motion(
        &mut self,
        res: ScaledResolution,
        pointer: [f32; 2],
        held: bool,
        released: bool,
        now: f64,
        still: bool,
    ) -> bool {
        let Some(b) = &mut self.browser else {
            return false;
        };
        let dt = (now - b.now).clamp(0., 0.05) as f32;
        b.now = now;
        let scale = res.scale_factor.max(1) as f32;
        let [x, y] = pointer.map(|v| v / scale);
        b.pointer = [x, y];
        let mut drag = b.drag.take();
        if let Some(d) = &mut drag {
            if !held && !released {
                return true;
            }
            d.moving |= (pointer[0] - d.origin[0]).hypot(pointer[1] - d.origin[1]) >= 5.;
            d.target = None;
            if d.moving {
                for col in [Available, Selected] {
                    let (left, top, width, bottom) = resource_pack_list_bounds(res, col);
                    if x < left as f32
                        || x >= (left + width) as f32
                        || y < top as f32
                        || y >= bottom as f32
                    {
                        continue;
                    }
                    let max = self.max_scroll(res, col);
                    let scroll = if col == Available {
                        &mut self.available_scroll
                    } else {
                        &mut self.selected_scroll
                    };
                    if held {
                        let edge =
                            (y - bottom as f32 + 22.).max(0.) - (top as f32 + 22. - y).max(0.);
                        *scroll = (*scroll + edge * dt * 14.).clamp(0., max);
                    }
                    let f = (y - d.grab[1] + *scroll
                        - (top + 4 + RESOURCE_PACK_HEADER_PADDING) as f32)
                        / RESOURCE_PACK_SLOT_HEIGHT as f32;
                    let b = self.browser.as_ref().unwrap();
                    let entries = if col == Available {
                        &self.available
                    } else {
                        &self.selected
                    };
                    let source = if d.source == Available {
                        &self.available[d.index]
                    } else {
                        &self.selected[d.index]
                    };
                    let pinned = b.favorites.contains(&source.id);
                    let slots = &b.rows[col as usize];
                    let eligible = |i: usize| {
                        !entries[i].is_default
                            && (col == Selected || b.favorites.contains(&entries[i].id) == pinned)
                    };
                    let nearest = slots
                        .iter()
                        .enumerate()
                        .filter(|&(_, &i)| eligible(i))
                        .min_by(|(a, _), (b, _)| {
                            (*a as f32 - f).abs().total_cmp(&(*b as f32 - f).abs())
                        });
                    if let Some((slot, &idx)) = nearest {
                        let after = col != d.source && f > slot as f32 + 0.5;
                        d.target = Some((col, idx + usize::from(after)));
                    } else if col != d.source {
                        let at = if col == Selected || pinned {
                            0
                        } else {
                            self.available.len()
                        };
                        d.target = Some((col, at));
                    }
                }
            }
        }
        let b = self.browser.as_mut().unwrap();
        let k = if still { 1. } else { 1. - (-24. * dt).exp() };
        for col in [Available, Selected] {
            for &i in &b.rows[col as usize] {
                let mut target = 0.;
                if let Some(d) = drag.as_ref().filter(|d| d.moving)
                    && let Some((dest, j)) = d.target
                {
                    if d.source == col && i > d.index {
                        target -= 36.;
                    }
                    if dest == col && (i > j || (i == j && (d.source != col || j < d.index))) {
                        target += 36.;
                    }
                }
                let v = &mut b.offsets[col as usize][i];
                *v += (target - *v) * k;
                if (*v - target).abs() < 0.1 {
                    *v = target;
                }
            }
        }
        let Some(d) = drag else { return false };
        if !released {
            b.drag = Some(d);
            return true;
        }
        if !d.moving && d.grab[0] <= 32. {
            // Commit the original icon action only on a click. A drag must never
            // also run the select/remove arrow under the pointer.
            resource_packs_click_at(res, self, d.origin[0], d.origin[1]);
            return true;
        }
        if let Some((dest, j)) = d.target
            && (dest != d.source || j != d.index)
        {
            let src = if d.source == Selected {
                &mut self.selected
            } else {
                &mut self.available
            };
            if d.source == dest {
                // Reorder only visible entries. A hidden pack keeps its exact slot.
                let visible = &b.rows[dest as usize];
                let a = visible.iter().position(|&i| i == d.index).unwrap();
                let z = visible.iter().position(|&i| i == j).unwrap();
                if a < z {
                    for n in a..z {
                        src.swap(visible[n], visible[n + 1]);
                    }
                } else {
                    for n in (z..a).rev() {
                        src.swap(visible[n], visible[n + 1]);
                    }
                }
            } else {
                let item = src.remove(d.index);
                let dst = if dest == Selected {
                    &mut self.selected
                } else {
                    &mut self.available
                };
                dst.insert(j, item);
            }
            if d.source == Selected || dest == Selected {
                self.changed = true;
            }
            if dest == Available {
                b.prefs_changed = true;
            }
            self.rebuild_browser();
            self.clamp_scrolls(res);
        }
        true
    }
}
const GOLD: [f32; 4] = [1., 0.79, 0.32, 1.];
const MUTED: [f32; 4] = [0.76, 0.78, 0.87, 0.86];

fn symbol(out: &mut ScreenDrawBatches, which: Symbol, x: i32, y: i32, s: f32, color: [f32; 4]) {
    if crate::options_view::modern_text_active() {
        let size = crate::modern_font::symbol_size(12. * s);
        out.batch_mut(ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY))
            .push_textured_rect(
                (x as f32 * s - size * 0.5).round(),
                (y as f32 * s - size * 0.5).round(),
                size,
                size,
                which.at_size(size),
                color,
            );
    } else {
        let text = match which {
            Symbol::StarFilled => "*",
            Symbol::Star => "+",
            Symbol::Close => "x",
            _ => "?",
        };
        push_centered_text(out, x, y - 4, text, color, s);
    }
}

pub(super) fn caption(
    out: &mut ScreenDrawBatches,
    rect: [i32; 4],
    text: &str,
    color: [f32; 4],
    s: f32,
) {
    if !crate::options_view::push_modern_label(out, rect, s, text, color) {
        let [x, y, w, h] = rect;
        push_centered_text(
            out,
            x + w / 2,
            y + h / 2 - 4,
            &trim_text_with_ellipsis(text, w),
            color,
            s,
        );
    }
}

impl PackBrowser {
    pub(super) fn gap(&self, col: ResourcePackColumn) -> Option<usize> {
        let drag = self.drag.as_ref()?;
        let (target, index) = drag.target?;
        (target == col).then(|| self.rows[col as usize].partition_point(|&v| v < index))
    }
    pub(super) fn moving(&self) -> bool {
        self.drag.as_ref().is_some_and(|d| d.moving)
    }
    pub(super) fn carried(&self, col: ResourcePackColumn, i: usize) -> bool {
        self.drag
            .as_ref()
            .is_some_and(|d| d.moving && d.source == col && d.index == i)
    }
    pub(super) fn header(&self, out: &mut ScreenDrawBatches, res: ScaledResolution, _title: &str) {
        let x = res.scaled_width as i32 / 2;
        let s = res.scale_factor as f32;
        let mid = 17. * s;
        let solid = out.batch_mut(ScreenTexture::Solid);
        solid.push_rounded_rect(
            (x - 66) as f32 * s,
            7. * s,
            178. * s,
            21. * s,
            6. * s,
            [0.09, 0.09, 0.13, 0.73],
        );
        solid.push_rounded_border(
            (x - 66) as f32 * s,
            7. * s,
            178. * s,
            21. * s,
            6. * s,
            false,
            if self.search.is_focused {
                [0.74, 0.66, 1., 0.94]
            } else {
                [1., 1., 1., 0.16]
            },
        );
        solid.push_rounded_rect(
            (x + 118) as f32 * s,
            7. * s,
            86. * s,
            21. * s,
            6. * s,
            if self.only_stars {
                [0.48, 0.32, 0.08, 0.77]
            } else {
                [0.15, 0.15, 0.19, 0.68]
            },
        );
        let hover = (7.0..28.).contains(&self.pointer[1]) && ((x-141) as f32..(x-72) as f32).contains(&self.pointer[0]);
        let label = self.feedback.as_ref().filter(|(until,_)| self.now < *until)
            .map(|(_,msg)|msg.as_str()).unwrap_or(if hover {"Shift: save"} else {"Presets"});
        caption(out,[x-204,7,60,21],label,WHITE,s);
        for (i,preset) in self.presets.iter().enumerate() {
            let left = x-141 + i as i32*23;
            let fill = if preset.is_some() {[0.32,0.25,0.55,0.85]} else {[0.15,0.15,0.19,0.8]};
            out.batch_mut(ScreenTexture::Solid).push_rounded_rect(left as f32*s,7.*s,21.*s,21.*s,5.*s,fill);
            caption(out,[left,7,21,21], &format!("{}",i+1),WHITE,s);
        }
        symbol(out, Symbol::Search, x - 55, 17, s, MUTED);
        if !self.search.text().is_empty() {
            symbol(out, Symbol::Close, x + 101, 17, s, MUTED);
        }
        if self.search.text().is_empty() && !self.search.is_focused {
            if !crate::options_view::modern_caption(
                out.batch_mut(ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY)),
                (x - 46) as f32 * s,
                mid - 4. * s,
                134. * s,
                s,
                "Search packs",
            ) {
                push_screen_text(
                    out,
                    (x - 46) as f32 * s,
                    mid - 4. * s,
                    s,
                    "Search packs",
                    MUTED,
                    false,
                );
            }
        }
        self.search.render_at(out, res, field_box(res), self.now);
        symbol(
            out,
            if self.only_stars {
                Symbol::StarFilled
            } else {
                Symbol::Star
            },
            x + 131,
            17,
            s,
            GOLD,
        );
        caption(
            out,
            [x + 138, 7, 61, 21],
            "Favorites",
            if self.only_stars { GOLD } else { WHITE },
            s,
        );
    }

    pub(super) fn star(
        &self,
        out: &mut ScreenDrawBatches,
        entry: &ResourcePackEntryUi,
        x: i32,
        y: i32,
        s: f32,
        hover: bool,
    ) {
        if entry.is_default {
            return;
        }
        let on = self.favorites.contains(&entry.id);
        symbol(
            out,
            if on { Symbol::StarFilled } else { Symbol::Star },
            x,
            y,
            s,
            if on {
                GOLD
            } else if hover {
                WHITE
            } else {
                MUTED
            },
        );
    }

    pub(super) fn lifted(
        &self,
        state: &ResourcePacksScreenState,
        out: &mut ScreenDrawBatches,
        res: ScaledResolution,
    ) {
        let Some(d) = self.drag.as_ref().filter(|d| d.moving) else {
            return;
        };
        let entry = if d.source == Available {
            &state.available[d.index]
        } else {
            &state.selected[d.index]
        };
        let (_, top, width, bottom) = resource_pack_list_bounds(res, d.source);
        let s = res.scale_factor as f32;
        let x = (self.pointer[0] - d.grab[0])
            .round()
            .clamp(0., (res.scaled_width as i32 - width).max(0) as f32);
        let y = (self.pointer[1] - d.grab[1])
            .round()
            .clamp(top as f32, (bottom - 33).max(top) as f32);
        let edge = if d.target.is_some() {
            [0.77, 0.68, 1., 1.]
        } else {
            MUTED
        };
        let bg = out.batch_mut(ScreenTexture::Solid);
        bg.push_rounded_rect(
            x * s,
            y * s,
            192. * s,
            32. * s,
            5. * s,
            [0.09, 0.09, 0.15, 0.98],
        );
        bg.push_rounded_border(x * s, y * s, 192. * s, 32. * s, 5. * s, true, edge);
        let icon = entry
            .icon_key
            .map(ScreenTexture::DynamicUiIcon)
            .unwrap_or(ScreenTexture::UnknownPack);
        out.batch_mut(icon).push_textured_rect(
            (x + 3.) * s,
            (y + 2.) * s,
            28. * s,
            28. * s,
            [0., 0., 1., 1.],
            WHITE,
        );
        caption(
            out,
            [x as i32 + 32, y as i32, 156, 32],
            &trim_text_with_ellipsis(&entry.name, 145),
            WHITE,
            s,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn pack(name: &str) -> ResourcePackEntryUi {
        ResourcePackEntryUi::new(format!("{name}.zip"), name, "Night sky", 1)
    }
    fn state() -> ResourcePacksScreenState {
        let mut st = ResourcePacksScreenState::new(
            vec![pack("First"), pack("§bSnow"), pack("Red")],
            vec![pack("Mint"), pack("Blue"), pack("Mint II")],
        );
        st.enable_browser(BTreeSet::new(), &[]);
        st
    }
    fn point(res: ScaledResolution, col: ResourcePackColumn, i: i32, dx: i32) -> [f32; 2] {
        let (x, y, _, _) = resource_pack_list_bounds(res, col);
        [
            x + 2 + dx,
            y + 4 + RESOURCE_PACK_HEADER_PADDING + i * 36 + 14,
        ]
        .map(|v| v as f32 * res.scale_factor as f32)
    }
    fn drag(
        st: &mut ResourcePacksScreenState,
        res: ScaledResolution,
        from: [f32; 2],
        to: [f32; 2],
    ) {
        assert!(st.browser_press(res, from[0], from[1], true));
        let before = st.selected_pack_ids();
        assert!(st.browser_motion(res, to, true, false, 1., false));
        assert_eq!(st.selected_pack_ids(), before);
        assert!(st.browser_motion(res, to, false, true, 1.02, false));
    }
    #[test]
    fn search_maps_clicks_and_stars_without_touching_priority() {
        let res = ScaledResolution::new(1280, 720, 2, false);
        let mut st = state();
        let before = st.selected_pack_ids();
        let [x, y] = point(res, Selected, 1, 181);
        assert!(st.browser_press(res, x, y, true));
        assert_eq!(st.selected_pack_ids(), before);
        assert!(!st.changed);
        let [x, y] = point(res, Available, 2, 181);
        st.browser_press(res, x, y, true);
        assert_eq!(st.available[0].name, "Red");
        let b = st.browser.as_ref().unwrap();
        let mut reloaded = state();
        reloaded.enable_browser(b.favorites.clone(), &[]);
        assert_eq!(reloaded.available[0].name, "Red");
        assert!(reloaded.browser_press(res, ((res.scaled_width / 2 + 130) * 2) as f32, 32., true));
        assert_eq!(reloaded.visible_len(Available), 1);
        assert_eq!(reloaded.visible_len(Selected), 1);
        assert!(!reloaded.changed);
        st.browser.as_mut().unwrap().search.set_text("SNOW.zip sky");
        st.update_filter();
        assert_eq!(st.visible_len(Available), 1);
        assert_eq!(st.visible_len(Selected), 0);
        let [x, y] = point(res, Available, 0, 15);
        st.browser_press(res, x, y, true);
        assert!(st.browser_motion(res, [x, y], false, true, 0.2, false));
        assert_eq!(st.selected[0].name, "§bSnow");
    }
    #[test]
    fn filtered_moves_preserve_hidden_positions_and_default() {
        let mut st = state();
        let res = ScaledResolution::new(1280, 720, 2, false);
        st.browser.as_mut().unwrap().search.set_text("mint");
        st.update_filter();
        drag(
            &mut st,
            res,
            point(res, Selected, 1, 14),
            point(res, Selected, 0, 14),
        );
        assert_eq!(
            st.selected_pack_ids(),
            ["Mint II.zip", "Blue.zip", "Mint.zip"]
        );
        assert!(st.move_selected_down(0));
        assert_eq!(
            st.selected_pack_ids(),
            ["Mint.zip", "Blue.zip", "Mint II.zip"]
        );
        assert!(st.escape_browser());
        drag(
            &mut st,
            res,
            point(res, Selected, 0, 70),
            point(res, Selected, 3, 70),
        );
        assert_eq!(
            st.selected_pack_ids(),
            ["Blue.zip", "Mint II.zip", "Mint.zip"]
        );
        assert!(st.selected.last().unwrap().is_default);
        let [x, y] = point(res, Selected, 3, 64);
        assert!(!st.browser_press(res, x, y, true));
    }
    #[test]
    fn drag_between_lists_cancel_and_available_order() {
        let mut st = state();
        let res = ScaledResolution::new(1280, 720, 2, false);
        let a = point(res, Available, 0, 84);
        let b = point(res, Selected, 1, 84);
        st.browser_press(res, a[0], a[1], true);
        st.browser_motion(res, b, true, false, 0.01, false);
        assert!(st.escape_browser());
        assert!(!st.changed);
        drag(&mut st, res, a, point(res, Available, 2, 84));
        assert_eq!(st.available[2].name, "First");
        assert!(!st.changed);
        drag(&mut st, res, a, b);
        assert_eq!(st.selected[1].name, "§bSnow");
        assert!(st.changed);
        drag(&mut st, res, b, a);
        assert_eq!(st.available[0].name, "§bSnow");
        assert_eq!(
            st.selected_pack_ids(),
            ["Mint.zip", "Blue.zip", "Mint II.zip"]
        );
        assert_eq!(
            st.selected_pack_ids_load_order(),
            ["Mint II.zip", "Blue.zip", "Mint.zip"]
        );
    }
}
