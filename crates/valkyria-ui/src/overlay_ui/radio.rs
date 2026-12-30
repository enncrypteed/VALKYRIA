mod atlas;
mod places;
use places::{PLACES, Pick};

use super::{
    DARK_INK, HitAction, HitRegion, INK, INK_2, OverlayInput, OverlayUiState, WHITE,
    canvas::Canvas,
    catalog,
    motion::{alpha, mix},
};
use crate::overlay_state::{OverlayMode, OverlayPage, OverlayRuntime};

#[derive(Clone, Debug)]
pub struct Station {
    pub coord: Option<[f32; 2]>,
    pub name: String,
    pub country: String,
    pub stream: String,
    pub detail: String,
}
#[derive(Clone, Debug)]
pub enum Request {
    Countries,
    List(String),
    Search(String),
    Area(&'static str),
    Play(String),
    Toggle,
    Stop,
    Volume(u8),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Drawer,
    Locate,
    ToggleMap,
    Country(usize),
    City(usize),
    Station(usize),

    Stop,
    Search,
    Go,
    Reload,
}
#[derive(Clone, Debug)]
pub struct Radio {
    pub countries: Vec<(String, String)>,
    pub stations: Vec<Station>,
    pub selected: usize,
    pub playing: Option<Station>,
    pub status: String,
    pub message: String,
    pub queue: Vec<Request>,
    pub volume: u8,
    pub query: String,
    pub focus: bool,
    pub drawer: bool,
    panel: Rect,
    picks: Vec<(Rect, Pick)>,
    volume_rect: Rect,
    volume_drag: bool,
    pub pin: Option<[f32; 2]>,
    pub offset: [usize; 2],
    pub rows: usize,
    pub map: bool,
    pub points: Vec<Point>,
    pub local: Option<String>,
    marker: Option<[f32; 2]>,
    radius: f32,
    center: [f32; 2],
    zoom: f32,
    bounds: Rect,
    ready: bool,
    target_zoom: f32,
    anchor: [f32; 2],
    list_area: Rect,
    row_scroll: f32,
    thumb_drag: Option<f32>,
    drag: Option<([f32; 2], [f32; 2])>,
}
impl Default for Radio {
    fn default() -> Self {
        Self {
            countries: vec![("Worldwide".into(), String::new())],
            stations: vec![],
            selected: 0,
            playing: None,
            status: String::new(),
            message: String::new(),
            queue: vec![],
            volume: 35,
            query: String::new(),
            focus: false,
            drawer: false,
            panel: [0.; 4],
            picks: Vec::new(),
            volume_rect: [0.; 4],
            volume_drag: false,
            pin: None,
            offset: [0; 2],
            rows: 6,
            map: true,
            points: vec![],
            local: None,
            marker: None,
            radius: 16.,
            center: [13., 48.],
            zoom: 5.2,
            bounds: [0.; 4],
            ready: false,
            target_zoom: 5.2,
            anchor: [0.; 2],
            list_area: [0.; 4],
            row_scroll: 0.,
            thumb_drag: None,
            drag: None,
        }
    }
}
impl Radio {
    pub fn load(&mut self, req: Request) {
        self.local = None;
        self.marker = None;
        self.message = "Finding stations...".into();
        self.offset[1] = 0;
        self.row_scroll = 0.;
        self.thumb_drag = None;
        self.stations.clear();
        self.queue.push(req);
    }
    fn count(&self) -> usize {
        if self.map {
            self.stations.len()
        } else {
            self.countries.len()
        }
    }
    fn scroll(&mut self, right: bool, d: i32) {
        let idx = right as usize;
        let len = if right {
            self.stations.len()
        } else {
            self.countries.len()
        };
        self.offset[idx] =
            (self.offset[idx] as i32 + d).clamp(0, len.saturating_sub(self.rows) as i32) as usize;
    }
}
pub(super) fn apply(rt: &mut OverlayRuntime, a: Action) {
    let r = &mut rt.radio;
    r.focus = false;
    match a {
        Action::Drawer => {
            r.map = true;
            r.drawer = !r.drawer;
            if r.drawer {
                r.query.clear();
            }
            r.row_scroll = r.offset[1] as f32;
            r.focus = r.drawer;
            r.drag = None;
            r.thumb_drag = None;
        }
        Action::Locate => {
            if let Some(coord) = r.pin {
                r.center = coord;
                r.bound();
                r.map = true;
                r.drawer = false;
                r.target_zoom = r.zoom.max(14.);
                r.anchor = [0.; 2];
            } else {
                r.drawer = true;
                r.map = true;
            }
        }
        Action::ToggleMap => {
            r.map = !r.map;
            r.row_scroll = r.offset[r.map as usize] as f32;
            r.thumb_drag = None;
            r.drag = None;
        }
        Action::Search => r.focus = true,
        Action::City(i) => r.open_city(i),
        Action::Country(i) if i < r.countries.len() => {
            r.selected = i;
            r.map = true;
            r.drawer = true;
            r.query.clear();
            if i == 0 {
                r.world_view();
            } else {
                r.center_on_country(i);
            }
            r.load(Request::List(r.countries[i].1.clone()));
        }
        Action::Station(i) if i < r.stations.len() => {
            let st = r.stations[i].clone();
            r.pin = st.coord.or_else(|| {
                r.points
                    .iter()
                    .find(|pt| pt.station.stream == st.stream)
                    .map(|p| p.coord)
            });
            if let Some(coord) = r.pin {
                r.center = coord;
                r.bound();
                r.anchor = [0.; 2];
                r.target_zoom = r.zoom.max(14.);
            }
            r.drawer = false;
            r.map = true;
            r.queue.push(Request::Play(st.stream.clone()));
            r.playing = Some(st);
            r.status = "Connecting...".into();
        }
        Action::Stop => {
            r.queue.push(Request::Stop);
            r.playing = None;
            r.pin = None;
            r.status.clear();
        }
        Action::Go | Action::Reload => {
            r.map = true;
            if a == Action::Go
                && !r.query.trim().is_empty()
                && let Some(i) = PLACES
                    .iter()
                    .position(|p| p.city && p.name.eq_ignore_ascii_case(r.query.trim()))
            {
                r.open_city(i);
                rt.invalidate();
                return;
            }
            if a == Action::Reload && (!r.stations.is_empty() || r.local.is_some()) {
                r.query.clear();
                r.selected = 0;
                r.offset[0] = 0;
            }
            if r.countries.len() == 1 {
                r.queue.push(Request::Countries);
            }
            if let Some(i) = r.countries.iter().position(|(name, code)| {
                !r.query.trim().is_empty()
                    && (name.eq_ignore_ascii_case(r.query.trim())
                        || code.eq_ignore_ascii_case(r.query.trim()))
            }) {
                r.selected = i;
                r.offset[0] = i;
                r.center_on_country(i);
                r.load(Request::List(r.countries[i].1.clone()));
            } else if r.query.trim().is_empty() {
                r.load(Request::List(r.countries[r.selected].1.clone()));
            } else {
                r.selected = 0;
                r.offset[0] = 0;
                r.load(Request::Search(r.query.trim().to_owned()));
            }
        }

        _ => return,
    }
    rt.invalidate();
}
pub(super) fn input(rt: &mut OverlayRuntime, ui: &OverlayUiState, i: &OverlayInput<'_>) -> bool {
    if rt.mode != OverlayMode::Menu || rt.page != OverlayPage::Radio {
        rt.radio.drag = None;
        rt.radio.thumb_drag = None;
        rt.radio.volume_drag = false;
        return false;
    }
    let r = &mut rt.radio;
    let [x, y, w, h] = r.bounds;
    let cursor = [i.mouse_x, i.mouse_y];
    let inside = |[px, py, pw, ph]: Rect| {
        pw > 0. && (px..px + pw).contains(&cursor[0]) && (py..py + ph).contains(&cursor[1])
    };
    if i.left_pressed && inside(r.volume_rect) {
        r.volume_drag = true;
        r.focus = false;
    }
    if r.volume_drag || (inside(r.volume_rect) && i.scroll_delta != 0) {
        let v = if r.volume_drag {
            ((cursor[0] - r.volume_rect[0]) / r.volume_rect[2] * 100.)
                .round()
                .clamp(0., 100.) as u8
        } else {
            (r.volume as i32 + 5 * i.scroll_delta.signum() as i32).clamp(0, 100) as u8
        };
        if v != r.volume {
            r.volume = v;
            r.queue.push(Request::Volume(v));
        }
        if i.left_released || !i.left_down {
            r.volume_drag = false;
        }
        rt.invalidate();
        return true;
    }
    if i.escape_pressed && r.drawer {
        r.drawer = false;
        r.focus = false;
        r.thumb_drag = None;
        rt.invalidate();
        return true;
    }
    if !r.drawer
        && i.left_pressed
        && let Some(([px, py], true)) = r.indicator()
        && (cursor[0] - px).hypot(cursor[1] - py) < r.radius
    {
        apply(rt, Action::Locate);
        return true;
    }
    if r.drawer && i.left_pressed && inside(r.bounds) && !inside(r.panel) {
        r.drawer = false;
        r.focus = false;
        r.thumb_drag = None;
        rt.invalidate();
        return true;
    }
    if w > 0. {
        let over = inside(r.bounds) && !(r.drawer && inside(r.panel));
        let [lx, ly, lw, lh] = r.list_area;
        let max = r.count().saturating_sub(r.rows);
        if r.drawer && max > 0 && lh > 0. {
            let thumb = (lh * r.rows as f32 / r.count() as f32).max(22. * r.radius / 17.);
            let travel = (lh - thumb).max(1.);
            if i.left_pressed
                && cursor[0] > lx + lw - 8. * r.radius / 17.
                && cursor[0] < lx + lw + 8. * r.radius / 17.
                && (ly..ly + lh).contains(&cursor[1])
            {
                let pos = cursor[1] - ly - travel * r.row_scroll / max as f32;
                r.thumb_drag = Some(if (0.0..=thumb).contains(&pos) {
                    pos
                } else {
                    thumb * 0.5
                });
                r.focus = false;
            }
            if let Some(grab) = r.thumb_drag {
                r.row_scroll = ((cursor[1] - ly - grab) / travel).clamp(0., 1.) * max as f32;
                r.offset[r.map as usize] = r.row_scroll.round() as usize;
                if !i.left_down || i.left_released {
                    r.thumb_drag = None;
                }
                rt.invalidate();
                return true;
            }
        } else {
            r.thumb_drag = None;
        }
        if r.drawer
            && i.scroll_delta != 0
            && (lx..lx + lw).contains(&cursor[0])
            && (ly..ly + lh).contains(&cursor[1])
        {
            r.scroll(r.map, -(i.scroll_delta as i32).clamp(-4, 4));
            rt.invalidate();
            return true;
        }
        if i.left_pressed
            && over
            && let Some(pick @ (Pick::World | Pick::Zoom(_))) = r.pick(cursor)
        {
            r.pick_map(pick);
            rt.invalidate();
            return true;
        }
        if i.left_pressed && over {
            r.focus = false;
            r.target_zoom = r.zoom;
            if i.left_released || !i.left_down {
                if let Some(pick) = r.pick(cursor) {
                    r.pick_map(pick);
                }
                rt.invalidate();
            } else {
                r.drag = Some((cursor, r.center));
            }
            return true;
        }
        if let Some(([sx, sy], [lon, lat])) = r.drag {
            let dx = cursor[0] - sx;
            let dy = cursor[1] - sy;
            if i.left_released || !i.left_down {
                r.drag = None;
                if over {
                    if dx.hypot(dy) < 5. {
                        if let Some(pick) = r.pick(cursor) {
                            r.pick_map(pick);
                        }
                    } else if r.playing.is_none()
                        && let Some(n) = r.under_ring()
                    {
                        r.tune(n, false);
                    }
                }
            } else {
                let unit = r.scale();
                let angular = (1. / unit).to_degrees();
                r.center = [
                    lon - dx * angular / lat.to_radians().cos().max(0.35),
                    lat + dy * angular,
                ];
                r.bound();
                let old = [(sx - x - w * 0.5) / unit, (y + h * 0.5 - sy) / unit];
                let new = [old[0] + dx / unit, old[1] - dy / unit];
                if old[0].hypot(old[1]) < 0.995 && new[0].hypot(new[1]) < 0.995 {
                    r.center = [lon, lat];
                    r.reanchor(old, new);
                }
            }
            rt.invalidate();
            return true;
        }
        if over && i.scroll_delta != 0 {
            r.scroll_globe(
                [cursor[0] - x - w * 0.5, cursor[1] - y - h * 0.5],
                (i.scroll_delta as f32).clamp(-3., 3.),
            );
            rt.invalidate();
            return true;
        }
    }
    if i.left_pressed {
        rt.radio.focus = false;
    }
    if i.scroll_delta != 0 {
        for hit in &ui.hits {
            if !hit.contains(i.mouse_x, i.mouse_y) {
                continue;
            }
            let right = match hit.action {
                HitAction::Radio(Action::Station(_)) => true,
                HitAction::Radio(Action::Country(_)) => false,
                _ => continue,
            };
            rt.radio.scroll(right, -i.scroll_delta.signum() as i32);
            rt.invalidate();
            return true;
        }
    }
    if !rt.radio.focus {
        return false;
    }
    if i.escape_pressed {
        rt.radio.focus = false;
    } else if matches!(i.last_pressed_key, Some("Enter" | "Return")) {
        apply(rt, Action::Go);
    } else {
        if i.backspace_pressed {
            rt.radio.query.pop();
        }
        for ch in i
            .typed_chars
            .iter()
            .copied()
            .chain(i.paste_text.unwrap_or("").chars())
        {
            if !ch.is_control() && rt.radio.query.len() < 64 {
                rt.radio.query.push(ch);
            }
        }
    }
    rt.invalidate();
    true
}
type Rect = [f32; 4];
fn label(c: &mut Canvas<'_>, [x, y, w, h]: Rect, text: &str, px: f32, color: [f32; 4]) {
    let mut end = text.len();
    while end > 0 && c.measure(px, true, c.modern_menu, &text[..end]) > w {
        end = text[..end].char_indices().last().unwrap().0;
    }
    c.label(
        x,
        y + (h - px) * 0.5,
        px,
        super::canvas::LabelRole::Label,
        &text[..end],
        color,
    );
}
// Both menu styles supply the same content rectangle, below their header.
pub(super) fn draw(
    c: &mut Canvas<'_>,
    rt: &mut OverlayRuntime,
    ui: &mut OverlayUiState,
    [ox, oy, w, h]: Rect,
    mouse: [f32; 2],
    s: f32,
) {
    let accent = catalog::accent(rt);
    let edge = if c.light { DARK_INK } else { WHITE };
    let card = super::native::Theme::new(rt).card;
    let s = s.min(w / 810.).min(h / 480.).max(0.1);
    let rail = (w * 0.36).clamp(310. * s, 390. * s);
    let x = ox + w - rail;
    let gap = 10. * s;
    let left = x + 12. * s;
    let width = rail - 24. * s;
    let r = &mut rt.radio;
    let dt = ui.motion.layout_dt();
    let mut button =
        |c: &mut Canvas<'_>, rect: Rect, action: HitAction, text: &str, active: bool| {
            let [x, y, w, h] = rect;
            let hit = HitRegion { x, y, w, h, action };
            let hot = hit.contains(mouse[0], mouse[1]);
            ui.hits.push(hit);
            let fill = if active {
                accent
            } else {
                alpha(edge, if hot { 0.14 } else { 0.055 })
            };
            c.panel(
                rect,
                10. * s,
                s,
                fill,
                alpha(edge, if hot { 0.25 } else { 0.105 }),
            );
            if !text.is_empty() {
                c.text_centered_in(
                    x,
                    y,
                    w,
                    h,
                    15. * s,
                    true,
                    c.modern_menu,
                    text,
                    if active {
                        catalog::on_fill(accent)
                    } else {
                        WHITE
                    },
                    false,
                );
            }
        };
    let action = HitAction::Radio;
    let bottom = oy + h;
    r.bounds = [ox, oy, w, h];
    r.panel = [x, oy, rail, h];
    r.radius = 17. * s;
    ui.live_preview = r.advance(dt, rt.store.prefs.reduce_motion);
    let theme = c.light;
    c.light = false;
    r.draw_map(c, if r.drawer { [-100., -100.] } else { mouse }, s, accent);
    c.light = theme;
    if !r.drawer {
        r.list_area = [0.; 4];
        return;
    }

    c.panel(
        [x, oy, rail, h],
        14. * s,
        s,
        alpha(card, 0.99),
        alpha(edge, 0.14),
    );
    button(
        c,
        [left, oy + 12. * s, width - 58. * s, 36. * s],
        action(Action::Search),
        "",
        false,
    );
    let query = if r.focus {
        format!("{}|", r.query)
    } else {
        r.query.clone()
    };
    super::icons::draw_icon(
        c,
        super::icons::IconKind::Search,
        left + 17. * s,
        oy + 30. * s,
        16. * s,
        INK_2,
    );
    label(
        c,
        [left + 32. * s, oy + 12. * s, width - 98. * s, 36. * s],
        &query,
        15. * s,
        if r.focus { accent } else { INK_2 },
    );
    button(
        c,
        [left + width - 51. * s, oy + 12. * s, 51. * s, 36. * s],
        action(Action::Go),
        "Go",
        true,
    );
    let half = (width - gap) * 0.5;
    button(
        c,
        [left, oy + 56. * s, half, 32. * s],
        action(Action::ToggleMap),
        if r.map { "Countries" } else { "Stations" },
        false,
    );
    button(
        c,
        [left + half + gap, oy + 56. * s, half, 32. * s],
        action(Action::Reload),
        if r.stations.is_empty() {
            "Retry"
        } else {
            "All stations"
        },
        false,
    );
    if r.focus && r.query.trim().chars().count() >= 2 {
        let term = r.query.trim().to_ascii_lowercase();
        let cities: Vec<_> = PLACES
            .iter()
            .enumerate()
            .filter(|(_, city)| {
                city.city
                    && city
                        .name
                        .get(..term.len())
                        .is_some_and(|p| p.eq_ignore_ascii_case(&term))
            })
            .take(7)
            .collect();
        if !cities.is_empty() {
            label(
                c,
                [left, oy + 95. * s, width, 36. * s],
                "Cities",
                17. * s,
                WHITE,
            );
            r.list_area = [0.; 4];
            for (row, (index, city)) in cities.into_iter().enumerate() {
                let yy = oy + (136. + row as f32 * 44.) * s;
                if yy + 41. * s > bottom {
                    break;
                }
                button(
                    c,
                    [left, yy, width, 39. * s],
                    action(Action::City(index)),
                    "",
                    false,
                );
                label(
                    c,
                    [left + 12. * s, yy, width - 66. * s, 39. * s],
                    city.name,
                    15. * s,
                    WHITE,
                );
                label(
                    c,
                    [left + width - 39. * s, yy, 37. * s, 39. * s],
                    city.country,
                    13. * s,
                    INK_2,
                );
            }
            return;
        }
    }
    let title = if !r.map {
        "Countries"
    } else {
        r.local.as_deref().unwrap_or_else(|| {
            if r.selected == 0 {
                "Stations"
            } else {
                &r.countries[r.selected].0
            }
        })
    };
    label(
        c,
        [left, oy + 94. * s, width - 69. * s, 37. * s],
        title,
        18. * s,
        WHITE,
    );
    label(
        c,
        [left + width - 53. * s, oy + 94. * s, 53. * s, 37. * s],
        &r.count().to_string(),
        14. * s,
        INK_2,
    );
    let top = oy + 134. * s;
    let available = bottom - top - 12. * s;
    let rows = (available / (54. * s)).floor().clamp(3., 16.) as usize;
    let stride = available / rows as f32;
    r.rows = rows;
    r.scroll(r.map, 0);
    r.list_area = [left, top, width, available];
    let start = r.row_scroll.floor() as usize;
    if r.map && r.stations.is_empty() {
        label(c, [left, top, width, stride], &r.message, 14. * s, INK_2);
    }
    let end = top + available;
    let old_clip = c.clip_y;
    c.clip_y = Some((top, end));
    for idx in start..(start + rows + 1).min(r.count()) {
        let yy = top + (idx as f32 - r.row_scroll) * stride;
        let a = yy.max(top);
        let b = (yy + stride - 5. * s).min(end);
        if b - a < 3. * s {
            continue;
        }
        if !r.map {
            button(
                c,
                [left, a, width - 8. * s, b - a],
                action(Action::Country(idx)),
                "",
                idx == r.selected,
            );
            label(
                c,
                [left + 12. * s, yy, width - 28. * s, stride - 5. * s],
                &r.countries[idx].0,
                15. * s,
                if idx == r.selected {
                    catalog::on_fill(accent)
                } else {
                    INK
                },
            );
            continue;
        }
        let st = &r.stations[idx];
        let current = r.playing.as_ref().is_some_and(|p| p.stream == st.stream);
        button(
            c,
            [left, a, width - 8. * s, b - a],
            action(Action::Station(idx)),
            "",
            false,
        );
        label(
            c,
            [left + 11. * s, yy + 2. * s, width - 82. * s, stride * 0.47],
            &st.name,
            15. * s,
            if current { accent } else { WHITE },
        );
        label(
            c,
            [
                left + 11. * s,
                yy + stride * 0.45,
                width - 82. * s,
                stride * 0.41,
            ],
            &format!("{}  /  {}", st.country, st.detail),
            12. * s,
            INK_2,
        );
        label(
            c,
            [left + width - 56. * s, yy, 45. * s, stride - 5. * s],
            if current && r.status == "Live" {
                "Live"
            } else {
                "Play"
            },
            14. * s,
            accent,
        );
    }
    c.clip_y = old_clip;
    if r.count() > rows {
        let thumb = (available * rows as f32 / r.count() as f32).max(22. * s);
        let dy = (available - thumb) * r.row_scroll / (r.count() - rows) as f32;
        c.push_solid(|d| {
            d.push_rounded_rect(
                left + width - 3. * s,
                top + dy,
                3. * s,
                thumb,
                1.5 * s,
                accent,
            )
        });
    }
}

pub(super) fn header(
    c: &mut Canvas<'_>,
    rt: &mut OverlayRuntime,
    ui: &mut OverlayUiState,
    [x, y, w, h]: Rect,
    mouse: [f32; 2],
    dp: f32,
) {
    let s = dp.min(w / 505.);
    let accent = catalog::accent(rt);
    let edge = if c.light { DARK_INK } else { WHITE };
    let r = &mut rt.radio;
    let end = x + w;
    let mid = y + h * 0.5;
    let vx = end - 421. * s;
    let length = 157. * s;
    r.volume_rect = [vx, mid - 17. * s, length, 34. * s];
    let knob = vx + length * r.volume as f32 / 100.;
    let hot = r.volume_drag
        || (vx..vx + length).contains(&mouse[0])
            && (mid - 17. * s..mid + 17. * s).contains(&mouse[1]);
    c.push_solid(|d| {
        d.push_rounded_rect(vx, mid - 2.5 * s, length, 5. * s, 2.5 * s, alpha(edge, 0.2));
        if knob > vx {
            d.push_rounded_rect(vx, mid - 2.5 * s, knob - vx, 5. * s, 2.5 * s, accent);
        }
        if hot {
            d.push_circle(knob, mid, 12. * s, alpha(accent, 0.2));
        }
        d.push_circle(knob, mid, if hot { 7.5 * s } else { 6.5 * s }, accent);
    });
    label(
        c,
        [vx + length + 14. * s, y, 52. * s, h],
        &format!("{}%", r.volume),
        15. * s,
        INK,
    );
    let mut hit = |x: f32, w: f32, a: Action| {
        let region = HitRegion::new([x, y, w, h], HitAction::Radio(a));
        let hot = region.contains(mouse[0], mouse[1]);
        ui.hits.push(region);
        hot
    };
    if let Some(st) = r.playing.as_ref() {
        let hot = hit(x, vx - x - 14. * s, Action::Locate);
        c.push_solid(|d| d.push_circle(x + 6. * s, mid, 4. * s, accent));
        label(
            c,
            [x + 19. * s, y, vx - x - 35. * s, h * 0.54],
            &st.name,
            15. * s,
            if hot { accent } else { INK },
        );
        let detail = if r.status == "Live" {
            format!("Live  /  {}", st.country)
        } else {
            r.status.clone()
        };
        label(
            c,
            [x + 19. * s, y + h * 0.54, vx - x - 35. * s, h * 0.46],
            &detail,
            12. * s,
            INK_2,
        );
    }
    for (dx, width, a, title, active) in [
        (196., 78., Action::Stop, "Stop", false),
        (
            108.,
            108.,
            Action::Drawer,
            if r.drawer { "Close" } else { "Search" },
            r.drawer,
        ),
    ] {
        let px = end - dx * s;
        let over = hit(px, width * s, a);
        c.panel(
            [px, y, width * s, h],
            10. * s,
            s,
            if active {
                accent
            } else {
                alpha(edge, if over { 0.16 } else { 0.065 })
            },
            alpha(edge, 0.14),
        );
        c.text_centered_in(
            px,
            y,
            width * s,
            h,
            15. * s,
            true,
            c.modern_menu,
            title,
            if active {
                catalog::on_fill(accent)
            } else if a == Action::Stop && r.playing.is_none() {
                INK_2
            } else {
                INK
            },
            false,
        );
    }
}

#[derive(Clone, Debug)]
pub struct Point {
    pub coord: [f32; 2],
    pub city: String,
    pub station: Station,
}
impl Radio {
    pub fn world_view(&mut self) {
        self.pick_map(Pick::World);
    }

    pub fn city_for_station([lon, lat]: [f32; 2], country: &str) -> Option<&'static str> {
        static CITIES: std::sync::LazyLock<Vec<&places::Place>> = std::sync::LazyLock::new(|| {
            let mut rows: Vec<_> = PLACES.iter().filter(|p| p.city).collect();
            rows.sort_by(|a, b| a.coord[1].total_cmp(&b.coord[1]));
            rows
        });
        let start = CITIES.partition_point(|p| p.coord[1] < lat - 0.6);
        let mut nearest = None;
        let mut best = 0.36;
        let k = lat.to_radians().cos();
        for p in &CITIES[start..] {
            let [x, y] = p.coord;
            if y > lat + 0.6 {
                break;
            }
            if !country.is_empty() && !p.country.eq_ignore_ascii_case(country) {
                continue;
            }
            let dx = (lon - x + 180.).rem_euclid(360.) - 180.;
            let dist = (dx * k).powi(2) + (lat - y).powi(2);
            if dist < best {
                best = dist;
                nearest = Some(p.name);
            }
        }
        nearest
    }

    pub fn show_city(&mut self, name: &str) -> bool {
        if let Some(i) = PLACES
            .iter()
            .position(|p| p.city && p.name.eq_ignore_ascii_case(name.trim()))
        {
            self.open_city(i);
            return true;
        }
        false
    }

    pub fn add_points(&mut self, points: Vec<Point>) {
        self.ready = true;
        let mut seen: std::collections::HashSet<_> = self
            .points
            .iter()
            .map(|p| p.station.stream.clone())
            .collect();
        self.points.extend(
            points
                .into_iter()
                .filter(|p| seen.insert(p.station.stream.clone())),
        );
        if self.pin.is_none()
            && let Some(st) = &self.playing
        {
            self.pin = self
                .points
                .iter()
                .find(|pt| pt.station.stream == st.stream)
                .map(|pt| pt.coord);
        }
        if let Some(point) = self.marker {
            self.nearby(point);
        }
    }

    fn scale(&self) -> f32 {
        let [_, _, w, h] = self.bounds;
        (w.min(h) * 0.46).max(1.) * self.zoom
    }
    fn bound(&mut self) {
        self.center[0] = (self.center[0] + 180.).rem_euclid(360.) - 180.;
        self.center[1] = self.center[1].clamp(-90., 90.);
    }
    fn scroll_globe(&mut self, anchor: [f32; 2], step: f32) {
        self.anchor = anchor;
        self.target_zoom = (self.target_zoom * 1.22_f32.powf(step)).clamp(1., 256.);
    }
    fn advance(&mut self, dt: f32, reduced: bool) -> bool {
        let ease = if reduced {
            1.
        } else {
            1. - (-19. * dt.clamp(0.001, 0.08)).exp()
        };
        let delta = (self.target_zoom / self.zoom).ln();
        if delta != 0. {
            self.zoom_at(
                self.anchor,
                delta * (if delta.abs() < 0.001 { 1. } else { ease }) / 1.35_f32.ln(),
            );
        }
        if self.thumb_drag.is_some() {
            return true;
        }
        let dy = self.offset[self.map as usize] as f32 - self.row_scroll;
        self.row_scroll += dy * if dy.abs() < 0.005 { 1. } else { ease };
        delta.abs() > 0.0001 || dy.abs() > 0.001
    }
    fn zoom_at(&mut self, [dx, dy]: [f32; 2], step: f32) {
        let old = self.scale();
        self.zoom = (self.zoom * 1.35_f32.powf(step)).clamp(1., 256.);
        let new = self.scale();
        if new == old || dx.hypot(dy) >= old.min(new) {
            return;
        }
        self.reanchor([dx / old, -dy / old], [dx / new, -dy / new]);
    }
    // Solve the spherical rotation that moves the grabbed point to the pointer.
    fn reanchor(&mut self, old: [f32; 2], new: [f32; 2]) {
        let (a, b) = self.center[1].to_radians().sin_cos();
        let [x, y] = old;
        let z = (1. - x * x - y * y).max(0.).sqrt();
        let lat_sin = y * b + z * a;
        let lon = self.center[0] + x.atan2(z * b - y * a).to_degrees();
        let [x, y] = new;
        let z = (1. - x * x - y * y).max(0.).sqrt();
        let pitch = (lat_sin / y.hypot(z).max(0.00001)).clamp(-1., 1.).asin() - y.atan2(z);
        self.center = [
            lon - x.atan2(z * pitch.cos() - y * pitch.sin()).to_degrees(),
            pitch.to_degrees(),
        ];
        self.bound();
    }
    fn locate(&self, [lon, lat]: [f32; 2]) -> Option<[f32; 2]> {
        let [x, y, w, h] = self.bounds;
        let (sl, cl) = (lon - self.center[0]).to_radians().sin_cos();
        let (sa, ca) = lat.to_radians().sin_cos();
        let (sp, cp) = self.center[1].to_radians().sin_cos();
        if sa * sp + ca * cl * cp <= 0. {
            return None;
        }
        let r = self.scale();
        let px = x + w * 0.5 + r * ca * sl;
        let py = y + h * 0.5 - r * (sa * cp - ca * cl * sp);
        (px >= x && px <= x + w && py >= y && py <= y + h).then_some([px, py])
    }
    fn indicator(&self) -> Option<([f32; 2], bool)> {
        let coord = self.pin?;
        let [x, y, w, h] = self.bounds;
        let margin = 1.3 * self.radius;
        if let Some([px, py]) = self.locate(coord)
            && px > x + margin
            && px < x + w - margin
            && py > y + margin
            && py < y + h - margin
        {
            return Some(([px, py], false));
        }
        let (sl, cl) = (coord[0] - self.center[0]).to_radians().sin_cos();
        let (sa, ca) = coord[1].to_radians().sin_cos();
        let (sp, cp) = self.center[1].to_radians().sin_cos();
        let (mut dx, dy) = (ca * sl, ca * cl * sp - sa * cp);
        if dx.hypot(dy) < 0.0001 {
            dx = 1.;
        }
        let distance = ((w * 0.5 - margin) / dx.abs())
            .min((h * 0.5 - margin) / dy.abs())
            .min(self.scale() / dx.hypot(dy));
        Some((
            [x + w * 0.5 + distance * dx, y + h * 0.5 + distance * dy],
            true,
        ))
    }
    #[cfg(test)]
    fn nearest(&self, [mx, my]: [f32; 2]) -> Option<usize> {
        self.closest([mx, my], (self.radius * 0.7).max(7.))
    }
    fn closest(&self, [mx, my]: [f32; 2], range: f32) -> Option<usize> {
        let mut best = range.powi(2);
        let mut hit = None;
        for (i, p) in self.points.iter().enumerate() {
            let Some([x, y]) = self.locate(p.coord) else {
                continue;
            };
            let dist = (mx - x).powi(2) + (my - y).powi(2);
            if dist < best {
                best = dist;
                hit = Some(i);
            }
        }
        hit
    }
    fn under_ring(&self) -> Option<usize> {
        let [x, y, w, h] = self.bounds;
        self.closest([x + w * 0.5, y + h * 0.5], self.radius)
    }
    fn tune(&mut self, i: usize, focus: bool) {
        let zoom = self.zoom;
        self.select_place(i);
        if !focus {
            self.zoom = zoom;
            self.target_zoom = zoom;
            self.bound();
        }
        self.pin = Some(self.points[i].coord);
        let st = self.points[i].station.clone();
        if self.playing.as_ref().is_some_and(|p| p.stream == st.stream) && self.status == "Live" {
            return;
        }
        self.queue.push(Request::Play(st.stream.clone()));
        self.playing = Some(st);
        self.status = "Connecting...".into();
    }
    pub fn select_place(&mut self, i: usize) {
        let p = &self.points[i];
        self.center = p.coord;
        self.zoom = self.zoom.max(14.);
        self.target_zoom = self.zoom;
        self.bound();
        let p = &self.points[i];
        self.marker = Some(p.coord);
        self.local = Some(p.city.clone());
        self.offset[1] = 0;
        self.row_scroll = 0.;
        self.thumb_drag = None;
        self.query.clear();
        self.nearby(p.coord);
    }
    fn nearby(&mut self, point: [f32; 2]) {
        let mut nearby = Vec::new();
        let k = point[1].to_radians().cos();
        for other in &self.points {
            let dx = (other.coord[0] - point[0] + 180.).rem_euclid(360.) - 180.;
            let dist = (dx * k).hypot(other.coord[1] - point[1]);
            if dist < 0.42 {
                nearby.push((dist, other));
            }
        }
        nearby.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.stations = nearby.into_iter().map(|(_, v)| v.station.clone()).collect();
        self.message = if !self.ready {
            "Locating stations..."
        } else {
            "No mapped stations nearby"
        }
        .to_owned();
    }
    fn center_on_country(&mut self, i: usize) {
        let code = self.countries[i].1.clone();
        if let Some(p) = PLACES.iter().find(|p| !p.city && p.country == code) {
            self.center = p.coord;
            self.bound();
            self.anchor = [0.; 2];
            self.target_zoom = match code.as_str() {
                "RU" | "CA" | "US" | "BR" | "AU" | "CN" | "IN" => 3.,
                _ if p.rank >= 5 => 16.,
                _ => 8.,
            };
        }
    }

    fn draw_map(&mut self, c: &mut Canvas<'_>, mouse: [f32; 2], s: f32, accent: [f32; 4]) {
        let [x, y, w, h] = self.bounds;
        let (cx, cy) = (x + w * 0.5, y + h * 0.5);
        let unit = self.scale();
        let target = if self.playing.is_none() || self.drag.is_some() {
            self.under_ring()
        } else {
            None
        };
        let accent = mix(
            accent,
            WHITE,
            if catalog::luminance(accent) < 0.12 {
                0.45
            } else {
                0.06
            },
        );
        let ocean = mix([0.003, 0.004, 0.009, 1.], accent, 0.012);
        let corner = (18. * s).min(w.min(h) * 0.5);
        c.push_solid(|d| {
            let water = [0.046, 0.093, 0.174, 1.];
            if unit >= w.hypot(h) * 0.5 + 1. {
                // A single antialiased edge avoids a black seam at deep zoom.
                d.push_rounded_rect(x, y, w, h, corner, water);
            } else {
                d.push_rounded_rect(x, y, w, h, corner, ocean);
                for i in (1..=10).rev() {
                    map_disk(
                        d,
                        self.bounds,
                        corner,
                        cx,
                        cy,
                        unit + i as f32 * s,
                        alpha(accent, 0.018),
                    );
                }
                map_disk(
                    d,
                    self.bounds,
                    corner,
                    cx,
                    cy,
                    unit + 1.3 * s,
                    alpha(accent, 0.76),
                );
                map_disk(d, self.bounds, corner, cx, cy, unit, water);
            }
        });
        atlas::draw(self, c, s, accent, corner);
        self.annotations(c, mouse, s, accent);
        let hover = if self.drag.is_none() {
            self.pick(mouse)
        } else {
            None
        };
        let station_ink = mix(accent, WHITE, 0.30);
        c.push_solid(|d| {
            if let Some(([px, py], outside)) = self.indicator() {
                d.push_clipped_glow([px, py], 22. * s, self.bounds, corner, alpha(accent, 0.65));
                d.push_circle(px, py, if outside { 12. * s } else { 6. * s }, ocean);
                d.push_circle_ring(px, py, 12. * s, true, station_ink);
                if outside {
                    let a = (py - cy).atan2(px - cx);
                    for side in [-1., 1.] {
                        d.push_solid_line(
                            px + 4. * s * a.cos(),
                            py + 4. * s * a.sin(),
                            px + 6. * s * (a + side * 2.2).cos(),
                            py + 6. * s * (a + side * 2.2).sin(),
                            1.8 * s,
                            0.,
                            WHITE,
                        );
                    }
                } else {
                    d.push_circle(px, py, 3.5 * s, WHITE);
                }
            }
            if self.playing.is_none()
                && self.drag.is_some()
                && !matches!(
                    self.pick([cx, cy]),
                    Some(Pick::Cluster(..) | Pick::Station(_))
                )
            {
                let ink = if target.is_some() {
                    station_ink
                } else {
                    alpha(accent, 0.94)
                };
                d.push_circle_ring(cx, cy, self.radius, true, ink);
                for dir in [-1., 1.] {
                    d.push_rounded_rect(
                        cx + dir * 21. * s - 2. * s,
                        cy - s,
                        4. * s,
                        2. * s,
                        s,
                        ink,
                    );
                    d.push_rounded_rect(
                        cx - s,
                        cy + dir * 21. * s - 2. * s,
                        2. * s,
                        4. * s,
                        s,
                        ink,
                    );
                }
                if target.is_none() {
                    d.push_circle(cx, cy, 1.6 * s, ink);
                }
            }
        });
        c.push_solid(|d| {
            d.push_rounded_border(x, y, w, h, corner, false, alpha(accent, 0.42));
        });
        let text = if let Some(Pick::Cluster(index, n)) = hover {
            format!(
                "{}  /  {n} stations  /  {}",
                self.points[index].city,
                if self.zoom >= 36. {
                    "Show nearby"
                } else {
                    "Zoom in"
                }
            )
        } else if let Some(Pick::Place(i)) = hover {
            format!(
                "{} · {}  /  Nearby stations",
                PLACES[i].name, PLACES[i].country
            )
        } else if let Some(Pick::Station(i)) =
            hover.or_else(|| self.drag.and(target).map(Pick::Station))
        {
            format!(
                "{}  /  {}",
                self.points[i].city, self.points[i].station.name
            )
        } else if !self.ready {
            "Locating stations...".into()
        } else if self.points.is_empty() {
            "No map data. Try the country list.".into()
        } else {
            return;
        };
        let width = (c.measure(14. * s, true, c.modern_menu, &text) + 30. * s)
            .min(w - 402. * s)
            .max(1.);
        let tx = cx - width / 2.;
        let ty = y + h - 49. * s;
        c.panel(
            [tx, ty, width, 34. * s],
            9. * s,
            s,
            [0.024, 0.034, 0.07, 0.96],
            alpha(WHITE, 0.2),
        );
        label(
            c,
            [tx + 15. * s, ty, width - 27. * s, 34. * s],
            &text,
            14. * s,
            WHITE,
        );
    }
}
#[test]
fn station_map_zoom_pan_and_pick() {
    let mut r = Radio::default();
    r.bounds = [10., 10., 600., 300.];
    r.pick_map(Pick::World);
    let p = Point {
        coord: [20., 40.],
        city: "Test".into(),
        station: Station {
            coord: Some([20., 40.]),
            name: "Test FM".into(),
            country: "Testland".into(),
            stream: String::new(),
            detail: "MP3".into(),
        },
    };
    r.add_points(vec![p]);
    let pos = r.locate([20., 40.]).unwrap();
    r.zoom_at([pos[0] - 310., pos[1] - 160.], 1.);
    let pinned = r.locate([20., 40.]).unwrap();
    assert!((pos[0] - pinned[0]).hypot(pos[1] - pinned[1]) < 0.01);
    assert_eq!(r.nearest(pos), Some(0));
    r.select_place(0);
    assert_eq!(r.stations.len(), 1);
    assert_eq!(r.local.as_deref(), Some("Test"));
    assert!(r.queue.is_empty());
    assert_eq!(r.under_ring(), Some(0));
    r.zoom = 1.;
    r.bound();
    assert_eq!(r.under_ring(), Some(0));
    r.tune(0, false);
    assert!(matches!(r.queue.pop(), Some(Request::Play(_))));
    r.center = [179., 0.];
    assert!(r.locate([-179., 0.]).unwrap()[0] > 310.);
    assert!(r.locate([-1., 0.]).is_none());
    r.center = [-160., -40.];
    assert!(r.under_ring().is_none());
}

#[test]
fn globe_scroll_and_drag_keep_geography_under_cursor() {
    let mut r = Radio::default();
    r.bounds = [0., 0., 900., 600.];
    r.pick_map(Pick::World);
    let place = [35., 49.];
    let [x, y] = r.locate(place).unwrap();
    r.scroll_globe([x - 450., y - 300.], 2.);
    for _ in 0..60 {
        r.advance(1. / 60., false);
        let [a, b] = r.locate(place).unwrap();
        assert!((x - a).hypot(y - b) < 0.02);
    }
    let radius = r.scale();
    r.reanchor([(x - 450.) / radius, (300. - y) / radius], [0., 0.]);
    let [a, b] = r.locate(place).unwrap();
    assert!((450. - a).hypot(300. - b) < 0.02);
    r.scroll_globe([0.; 2], -5.);
    r.advance(0., true);
    assert!((r.zoom - 1.).abs() < 0.001);
}

#[test]
fn pin_survives_drag_and_header_volume_controls() {
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    rt.page = OverlayPage::Radio;
    rt.radio.bounds = [0., 50., 900., 500.];
    rt.radio.volume_rect = [200., 5., 200., 30.];
    rt.radio.stations.push(Station {
        coord: Some([10., 30.]),
        name: "Test".into(),
        country: "".into(),
        stream: "test".into(),
        detail: "".into(),
    });
    apply(&mut rt, Action::Drawer);
    assert!(rt.radio.drawer);
    apply(&mut rt, Action::Station(0));
    assert!(!rt.radio.drawer);
    rt.radio.center = [-170., -30.];
    assert!(rt.radio.indicator().unwrap().1);
    apply(&mut rt, Action::Locate);
    assert!(!rt.radio.indicator().unwrap().1);
    let ui = OverlayUiState::default();
    for (mouse_x, down) in [(240., true), (360., false)] {
        assert!(input(
            &mut rt,
            &ui,
            &OverlayInput {
                mouse_x,
                mouse_y: 20.,
                left_pressed: down,
                left_down: down,
                left_released: !down,
                ..Default::default()
            }
        ));
    }
    assert_eq!(rt.radio.volume, 80);
    rt.radio.scroll_globe([0.; 2], 40.);
    rt.radio.advance(0., true);
    assert!((rt.radio.zoom - 256.).abs() < 0.01);
    apply(&mut rt, Action::Stop);
    assert!(rt.radio.indicator().is_none());
}

fn inside_map([x, y, w, h]: Rect, r: f32, px: f32, py: f32, pad: f32) -> bool {
    let dx = (px - x - w * 0.5).abs() - (w * 0.5 - r);
    let dy = (py - y - h * 0.5).abs() - (h * 0.5 - r);
    dx.max(0.).powi(2) + dy.max(0.).powi(2) <= (r - pad).max(0.).powi(2)
}

// Subdivide only the two curved edge bands. Preserve each circle's UVs
// so the globe keeps its shape when its limb crosses the viewport.
fn map_disk(
    d: &mut crate::quad::UiDrawList,
    bounds: Rect,
    corner: f32,
    cx: f32,
    cy: f32,
    rad: f32,
    color: [f32; 4],
) {
    let [x, y, w, h] = bounds;
    let left = x.max(cx - rad);
    let right = (x + w).min(cx + rad);
    let top = y.max(cy - rad);
    let bottom = (y + h).min(cy + rad);
    if right <= left || bottom <= top {
        return;
    }
    let mut strip = |a: f32, b: f32, ia: f32, ib: f32| {
        let a = a.max(top);
        let b = b.min(bottom);
        if a >= b {
            return;
        }
        let first = d.vertices.len();
        d.push_circle(cx, cy, rad, color);
        for v in &mut d.vertices[first..] {
            let (py, inset) = if v.pos[1] < cy { (a, ia) } else { (b, ib) };
            let px = if v.pos[0] < cx {
                left.max(x + inset)
            } else {
                right.min(x + w - inset)
            };
            v.uv[0] += (px - v.pos[0]) / rad;
            v.uv[1] += (py - v.pos[1]) / rad;
            v.pos = [px, py];
        }
    };
    if (left >= x + corner && right <= x + w - corner)
        || (top >= y + corner && bottom <= y + h - corner)
    {
        strip(top, bottom, 0., 0.);
        return;
    }
    strip(y + corner, y + h - corner, 0., 0.);
    let mut last = (0., corner);
    for n in 1..=12 {
        let (sn, cs) = (n as f32 * std::f32::consts::FRAC_PI_2 / 12.).sin_cos();
        let next = (corner * (1. - cs), corner * (1. - sn));
        strip(y + last.0, y + next.0, last.1, next.1);
        strip(y + h - next.0, y + h - last.0, next.1, last.1);
        last = next;
    }
}
#[test]
fn globe_layers_respect_rounded_corners() {
    let bounds = [12., 15., 840., 500.];
    for zoom in [1., 1.4, 1.95, 2.1, 3., 96.] {
        let mut d = crate::quad::UiDrawList::new();
        map_disk(&mut d, bounds, 18., 432., 265., 230. * zoom, WHITE);
        assert!(!d.vertices.is_empty());
        assert!(
            d.vertices
                .iter()
                .all(|v| inside_map(bounds, 18., v.pos[0], v.pos[1], -0.01))
        );
    }
}

#[cfg(test)]
mod atlas_tests {
    use super::*;

    fn station(name: &str, coord: [f32; 2]) -> Point {
        Point {
            coord,
            city: "Budapest".into(),
            station: Station {
                coord: Some(coord),
                name: name.into(),
                country: "Hungary".into(),
                stream: name.into(),
                detail: "AAC".into(),
            },
        }
    }

    #[test]
    fn search_offline_then_load_stations_by_distance() {
        let mut rt = OverlayRuntime::default();
        rt.radio.query = "  BuDaPeSt ".into();
        apply(&mut rt, Action::Go);
        let r = &mut rt.radio;
        assert!(r.drawer && r.map && !r.focus);
        assert!(r.zoom >= 32. && r.stations.is_empty());
        assert_eq!(r.local.as_deref(), Some("Budapest"));
        assert!(matches!(r.queue.last(), Some(Request::Area("HU"))));
        let coord = r.center;
        r.add_points(vec![
            station("Far", [19.32, 47.5]),
            station("Here", coord),
            station("Here", coord),
            station("Other", [5., 0.]),
        ]);
        assert_eq!(r.stations.len(), 2);
        assert_eq!(r.stations[0].name, "Here");
        assert!(r.playing.is_none());
        assert_eq!(Radio::city_for_station(coord, "hu"), Some("Budapest"));
        assert_ne!(Radio::city_for_station(coord, "AT"), Some("Budapest"));
        assert_eq!(
            Radio::city_for_station([-0.11867, 51.50194], "GB"),
            Some("London")
        );
        assert!(
            PLACES
                .iter()
                .filter(|p| p.city && p.name == "London")
                .count()
                >= 2
        );
    }

    #[test]
    fn clustered_streams_expand_without_starting_playback() {
        let mut r = Radio::default();
        r.bounds = [0., 0., 900., 540.];
        let pos = r.center;
        r.add_points(vec![station("A", pos), station("B", pos)]);
        let mut c = Canvas::new(None);
        r.annotations(&mut c, [-1., -1.], 1., WHITE);
        let hit = r.pick([450., 270.]).unwrap();
        assert_eq!(hit, Pick::Cluster(0, 2));
        r.pick_map(hit);
        assert!(r.target_zoom > r.zoom && r.queue.is_empty());
        r.zoom = 72.;
        r.pick_map(hit);
        assert!(r.drawer && r.stations.len() == 2 && r.queue.is_empty());
        assert!(r.picks.iter().any(|(_, p)| *p == Pick::World));
        r.world_view();
        assert_eq!((r.zoom, r.target_zoom), (1., 1.));
    }

    #[test]
    fn layers_clip_at_edges_across_antimeridian_and_poles() {
        for center in [
            [13., 48.],
            [-179.98, 60.],
            [179.95, -18.],
            [60., 89.9],
            [40., -89.9],
            [19.081, 47.502],
        ] {
            for zoom in [1., 2., 2.8, 5.2, 10., 31., 32., 72., 256.] {
                let r = Radio {
                    center,
                    zoom,
                    bounds: [12., 10., 900., 480.],
                    ..Default::default()
                };
                let mut c = Canvas::new(None);
                atlas::draw(&r, &mut c, 1., [0.6, 0.5, 0.9, 1.], 18.);
                let mut vertices = 0;
                for (_, list) in &c.batches.batches {
                    vertices += list.vertices.len();
                    for v in &list.vertices {
                        assert!(
                            inside_map(r.bounds, 18., v.pos[0], v.pos[1], -0.1),
                            "{center:?} {zoom} {:?}",
                            v.pos
                        );
                    }
                    assert!(
                        list.indices
                            .iter()
                            .all(|i| (*i as usize) < list.vertices.len())
                    );
                }
                if center[0] == 13. {
                    println!("atlas zoom {zoom} -> {vertices} vertices");
                    assert!(vertices > 0);
                }
                assert!(vertices < 400_000);
            }
        }
    }
}
