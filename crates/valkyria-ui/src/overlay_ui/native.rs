//! Soft Flat mod browser. The menu owns only the selection and layout;
//! all changes go through the same actions as the HUD and full settings pages.
use super::canvas::LabelRole;
use super::{
    icons::{self, IconKind, draw_icon},
    motion::alpha,
    *,
};
use crate::modern_font::{PINNED_MODERN_FONT_ATLAS_KEY, wing_uv};
use crate::overlay_state::{config::ReticleOptions, pretty_key_name, rgb_u8};
use NativeAction::*;
#[path = "controls.rs"]
pub(super) mod controls;

pub const NATIVE_SCENES: [u64; 4] = [
    u64::from_be_bytes(*b"VlkDusk0"),
    u64::from_be_bytes(*b"VlkSnow1"),
    u64::from_be_bytes(*b"VlkNite2"),
    u64::from_be_bytes(*b"VlkLake3"),
];
const PALETTE: [[u8; 3]; 6] = [
    [123, 228, 193],
    [155, 182, 255],
    [188, 159, 255],
    [253, 153, 181],
    [255, 184, 113],
    [255, 255, 255],
];
type Ink = [f32; 4];
const H: f32 = 704.;
const RAIL: f32 = 108.;
const LIST: f32 = 375.;
fn visible_rows(rt: &OverlayRuntime) -> usize { (9 - rt.store.prefs.menu_density.clamp(-1, 1)) as usize }
const BASE: Ink = [0.107, 0.118, 0.145, 1.];
const BLACK: Ink = [0.061, 0.070, 0.089, 1.];
const PLATE: Ink = [0.145, 0.158, 0.193, 1.];
const HOVER: Ink = [0.205, 0.222, 0.262, 1.];
const TRACK: Ink = [0.275, 0.298, 0.35, 1.];
const PAPER: Ink = [0.935, 0.945, 0.969, 1.];
const GREY: Ink = [0.71, 0.733, 0.794, 1.];
const EDGE: Ink = [0.205, 0.219, 0.257, 1.];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NativeAction {
    Catalog(bool),
    SoftFlat,
    Choose(ModId),
}

pub(super) fn library(rt: &OverlayRuntime) -> bool {
    rt.store.prefs.native_menu
        && rt.mode == OverlayMode::Menu
        && rt.page == OverlayPage::Mods
        && rt.active_mod_settings.is_none()
}
fn has_preview(id: ModId) -> bool {
    id.meta().is_hud || id == ModId::Crosshair || has_avatar_preview(id)
}

/// Share the preview policy with the texture uploader in the game client.
pub fn native_preview_scene(rt: &OverlayRuntime) -> Option<usize> {
    if rt.mode == OverlayMode::HudEditor {
        return super::hud_edit::scene(rt);
    }
    if rt.mode == OverlayMode::Menu && rt.active_mod_settings == Some(ModId::WeatherChanger) {
        return Some(3);
    }
    if let Some(scene) = super::effect_preview::scene(rt) {
        return Some(scene);
    }
    None
}

pub(super) fn inline_avatar(rt:&OverlayRuntime)->Option<ModId> {
    (library(rt) && has_avatar_preview(rt.native_selected))
        .then_some(rt.native_selected)
}

pub(super) fn apply(a: NativeAction, r: &mut OverlayRuntime, t: f64) {
    let p = &mut r.store.prefs;
    match a {
        SoftFlat | Catalog(_) => {
            p.native_menu = matches!(a, SoftFlat);
            if let Catalog(glass) = a {
                p.glass_menu = glass;
            }
            p.menu_style = crate::overlay_state::MenuStyle::Modern;
            p.tabbed_menu = false;
            r.scroll_y = 0.;
            r.grid_return_y = 0.;
            r.search_focused = false;
            r.dragging_glass = false;
            r.keyboard_mod = None;
        }
        Choose(id) => {
            r.native_selected = id;
            r.invalidate();
            return;
        }
    }
    r.mark_changed(t);
}
fn results(rt: &OverlayRuntime, host: &str) -> Vec<ModId> {
    let query = rt.search_query.trim().to_lowercase();
    menu::ordered_mods(rt, rt.category, &query, host)
}
pub(super) fn wheel(rt: &mut OverlayRuntime, ui: &OverlayUiState, input: &OverlayInput) -> bool {
    let Some([x, y, w, h]) = ui.scroll_area else {
        return false;
    };
    if input.scroll_delta == 0
        || input.ctrl_down
        || input.mouse_x < x
        || input.mouse_x > x + w
        || input.mouse_y < y
        || input.mouse_y > y + h
    {
        return false;
    }
    rt.scroll_y =
        (rt.scroll_y - input.scroll_delta as f32 * h / visible_rows(rt) as f32).clamp(0., ui.max_scroll_y);
    rt.keyboard_mod = None;
    rt.invalidate();
    true
}
pub(super) fn keys(
    rt: &mut OverlayRuntime,
    _ui: &OverlayUiState,
    input: &OverlayInput,
    host: &str,
) -> bool {
    if input.ctrl_down {
        return false;
    }
    let key = input.last_pressed_key.unwrap_or("");
    if rt.search_focused && !matches!(key, "ArrowDown" | "ArrowUp") {
        return false;
    }
    if !matches!(
        key,
        "ArrowDown" | "ArrowUp" | "KeyF" | "KeyR" | "Enter" | "NumpadEnter" | "Slash"
    ) && !input.enter_pressed
    {
        return false;
    }
    if key == "Slash" {
        rt.search_focused = true;
        rt.invalidate();
        return true;
    }
    let mods = results(rt, host);
    if mods.is_empty() {
        return false;
    }
    let idx = mods
        .iter()
        .position(|m| *m == rt.native_selected)
        .unwrap_or(0);
    let id = mods[idx];
    rt.search_focused = false;
    match key {
        "ArrowDown" | "ArrowUp" => {
            let next = if key == "ArrowDown" {
                (idx + 1).min(mods.len() - 1)
            } else {
                idx.saturating_sub(1)
            };
            rt.native_selected = mods[next];
            rt.keyboard_mod = Some(mods[next]);
            rt.invalidate();
        }
        "KeyF" => actions::apply(
            HitAction::ToggleFavorite(id),
            rt,
            input,
            host,
            &mut Default::default(),
        ),
        "KeyR" => actions::apply(
            HitAction::ResetMod(id),
            rt,
            input,
            host,
            &mut Default::default(),
        ),
        _ => rt.toggle_mod(id, host, input.now_secs),
    }
    true
}

#[derive(Clone, Copy)]
pub(super) struct Theme {
    pub(super) base: Ink,
    pub(super) card: Ink,
    pub(super) sidebar: Ink,
    list: Ink,
    hover: Ink,
}

impl Theme {
    pub(super) fn new(rt: &OverlayRuntime) -> Self {
        let surface = |target| rgb_u8(widgets::theme_rgb(rt, target), 1.);
        let base = surface(ColorTarget::MenuBackground);
        let card = surface(ColorTarget::CardBackground);
        let sidebar = surface(ColorTarget::Sidebar);
        Self {
            base,
            card,
            sidebar,
            list: motion::mix(base, card, 0.42),
            hover: motion::mix(card, if rt.store.prefs.light_menu(){BLACK}else{WHITE}, 0.11),
        }
    }
}

struct Draw<'a, 'b> {
    c: &'a mut Canvas<'b>,
    ui: &'a mut OverlayUiState,
    s: f32,
    mouse: [f32; 2],
    accent: Ink,
    theme: Theme,
    selected_level: Option<f32>,
}
impl Draw<'_, '_> {
    fn area(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        [x * self.s, y * self.s, w * self.s, h * self.s]
    }
    fn hit(&mut self, box_: [f32; 4], action: HitAction) -> bool {
        let [x, y, w, h] = self.area(box_);
        let hit = HitRegion { x, y, w, h, action };
        let hot = hit.contains(self.mouse[0], self.mouse[1]);
        self.ui.hits.push(hit);
        hot
    }
    fn rect(&mut self, r: [f32; 4], color: Ink) {
        let color = if self.c.light && color==EDGE {crate::menus::TitleTheme::Light.colors().border} else {color};
        let [x, y, w, h] = self.area(r);
        self.c.push_solid(|d| d.push_rect(x, y, w, h, color));
    }
    fn text(
        &mut self,
        x: f32,
        y: f32,
        size: f32,
        max: f32,
        bold: bool,
        label: &str,
        col: Ink,
    ) -> f32 {
        let role = if bold { LabelRole::Label } else { LabelRole::Description };
        self.typed(x,y,size,max,role,label,col)
    }

    fn typed(&mut self, x: f32, y: f32, size: f32, max: f32, role: LabelRole, label: &str, col: Ink) -> f32 {
        let px = size * self.s;
        let width = if role == LabelRole::Value {
            self.c.value_width(px, label)
        } else {
            self.c.measure(px, role.bold_metrics(), true, label)
        };
        let px = px * (max * self.s / width.max(1.)).min(1.);
        self.c.label(x * self.s, y * self.s - px * 0.5, px, role, label, col) / self.s
    }
    fn middle(&mut self, r: [f32; 4], size: f32, label: &str, col: Ink) {
        self.tab_text(r, size, label, col, LabelRole::Selected);
    }
    fn tab_text(&mut self, r: [f32; 4], size: f32, label: &str, col: Ink, role: LabelRole) {
        let [x, y, w, h] = self.area(r);
        let px = size * self.s;
        if label.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            let px = px * ((w - 4. * self.s) / self.c.value_width(px, label).max(1.)).min(1.);
            self.c.value([x, y, w, h], px, label, col);
        } else {
            let px = px * ((w - 4. * self.s) / self.c.measure(px, true, true, label).max(1.)).min(1.);
            let tw = self.c.measure(px, true, true, label);
            self.c
                .label(x + (w - tw) * 0.5, y + (h - px) * 0.5, px, role, label, col);
        }
    }

    fn icon(&mut self, k: IconKind, x: f32, y: f32, size: f32, color: Ink) {
        draw_icon(self.c, k, x * self.s, y * self.s, size * self.s, color);
    }

    fn panel(&mut self, r: [f32; 4], radius: f32, color: Ink) {
        let color=if self.c.glass && color == BLACK && !self.c.light {
            [0.019, 0.02, 0.039, 0.67]
        } else if self.c.light && [BLACK,BASE,PLATE,HOVER].contains(&color){
            motion::mix(self.theme.base, BLACK, if color==HOVER {0.105}else{0.045})
        } else {color};
        let [x, y, w, h] = self.area(r);
        let radius = self.c.metrics.radius(radius) * self.s;
        self.c
            .push_solid(|d| d.push_rounded_rect(x, y, w, h, radius, color));
    }

    fn circle(&mut self, x: f32, y: f32, r: f32, color: Ink) {
        let s = self.s;
        self.c
            .push_solid(|d| d.push_circle(x * s, y * s, r * s, color));
    }
    fn button(&mut self, r: [f32; 4], label: &str, action: HitAction) {
        let over = self.hit(r, action);
        self.panel(r, 8., if over { HOVER } else { PLATE });
        self.middle(r, 14.4, label, if over { WHITE } else { PAPER });
    }
    fn switch(&mut self, x: f32, y: f32, size: f32, t: f32, hot: bool) {
        let center = [(x + size * 0.91) * self.s, y * self.s];
        widgets::switch(self.c, center, size * self.s, t, self.accent, hot as u8 as f32);
    }
    fn shell(
        &mut self,
        r: &OverlayRuntime,
        tel: &OverlayTelemetry,
        [x, y, w, h]: [f32; 4],
        rail: f32,
        dp: f32,
    ) {
        let [a, b, ww, hh] = self.area([x, y, w, h]);
        let radius = self.c.metrics.radius(22.) * self.s;
        self.c.shadow([a, b, ww, hh], radius, 28. * self.s, 0.35);
        let theme = self.theme;
        let width = rail * self.s;
        self.c.push_solid(|d| {
            d.push_rounded_rect(a, b, ww, hh, radius, theme.base);
            d.push_rounded_rect_corners(
                a,
                b,
                width,
                hh,
                radius,
                true,
                false,
                false,
                true,
                theme.sidebar,
            );
        });
        if r.store.prefs.wide_sidebar() {
            let inset = (MENU_PAD * dp).round();
            catalog::sidebar(
                self.c,
                r,
                self.ui,
                tel,
                r.page,
                [a + inset, b + inset - (10. * dp).round()],
                self.mouse,
                dp,
                false,
            );
        } else {
            self.rail(r, tel, x, y, h);
        }
    }

    fn rail(&mut self, r: &OverlayRuntime, tel: &OverlayTelemetry, x: f32, y: f32, h: f32) {
        let s = self.s;
        let icons = r.store.prefs.sidebar_layout == crate::overlay_state::SidebarLayout::Icons;
        let rail = rail_width(r, H);
        if r.store.prefs.private_mode {
            let color = self.accent;
            self.c.push_solid(|d| crate::modern_font::private_mark(d,[(x+rail*0.5)*s,(y+41.)*s],(rail*0.22).min(18.)*s,color));
        } else if self.c.modern_font.is_some() {
            let (cx, cy) = (x + rail * 0.5, y + 41.);
            let size = (if icons { 40. } else { 49. } * s).round();
            self.c.current_list_mut(ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY))
                .push_textured_rect((cx*s-size*0.5).round(),(cy*s-size*0.5).round(),size,size,wing_uv(),WHITE);
        } else {
            self.middle([x, y + 20., rail, 42.], 13., "VALKYRIA", self.accent);
        }
        let cx = x + rail * 0.5;
        let search = r.store.prefs.sidebar_search;
        if search {
            let rect = [x + 10., y + 80., rail - 20., if icons { 52. } else { 60. }];
            let hot = self.hit(rect, HitAction::QuickSearch);
            let hover = self.ui.motion.nav_hover(11, hot);
            if hot { self.panel(rect,13.,PLATE); }
            let ink = motion::mix(GREY, WHITE, hover);
            self.icon(IconKind::Search, cx, rect[1] + if icons { 26. } else { 23. }, 22., ink);
            if !icons {
                self.middle([rect[0], rect[1]+38., rect[2], 20.], 13., "Search", ink);
            }
        }
        for (i, (label, kind, page)) in [
            ("Mods", IconKind::Grid, Some(OverlayPage::Mods)),
            ("Wardrobe", IconKind::Shield, Some(OverlayPage::Wardrobe)),
            ("Radio", IconKind::Signal, Some(OverlayPage::Radio)),
            ("HUD", IconKind::Layout, None),
            ("Profiles", IconKind::User, Some(OverlayPage::Profiles)),
            ("Keybinds", IconKind::Keyboard, Some(OverlayPage::Keybinds)),
            ("Preferences", IconKind::Gear, Some(OverlayPage::Preferences)),
        ]
        .into_iter()
        .enumerate()
        {
            let top = y + if search { 155. } else { 86. } + i as f32 * 64.;
            let bounds = if icons {
                [x + 9., top, rail - 18., 52.]
            } else {
                [x + 10., top, rail - 20., 60.]
            };
            let hot = self.hit(
                bounds,
                page.map_or(HitAction::EnterEditor, HitAction::NavPage),
            );
            let active = page == Some(r.page);
            if active || hot {
                self.panel(
                    bounds,
                    13.,
                    if active {
                        self.accent
                    } else {
                        PLATE
                    },
                );
            }
            let light=self.c.light;
            if active {self.c.light=false;}
            let ink = if active {
                catalog::on_fill(self.accent)
            } else if hot {
                WHITE
            } else {
                GREY
            };
            let hover = self.ui.motion.nav_hover(i, hot);
            let cy = top + if icons { 26. } else { 23. };
            icons::nav_icon(self.c, kind, [cx * self.s, cy * self.s], 23. * self.s, ink,
                self.ui.motion.icon_motion(hover));
            if !icons {
                self.middle([x + 13., top + 38., rail - 26., 20.], 13., label, ink);
            }
            self.c.light=light;
        }

        let bot = y + h;
        let hot = self.hit(
            [x + 6., bot - 94., rail - 12., 83.],
            HitAction::NavPage(OverlayPage::Profiles),
        );
        let center=[cx*s,(bot-61.)*s];
        let angles=self.ui.head.pose(center,44.*s,tel.elapsed_secs);
        super::profile_head::profile_head(self.c,tel.profile_skin,center,44.*s,self.accent,angles);
        let mut name = r.store.active_profile.as_str();
        if name.chars().count() > 13 {
            name = &name[..name.char_indices().nth(12).unwrap().0];
        }
        self.middle(
            [x + 6., bot - 35., rail - 12., 21.],
            13.,
            name,
            if hot { self.accent } else { GREY },
        );
    }
    fn footer(&mut self, r: &OverlayRuntime, [x, y, w, h]: [f32; 4], rail: f32) {
        let fy = y + h - 29.;
        self.rect([x + rail, y + h - 58., w - rail, 1.], EDGE);
        let mut xx = x + rail + 26.;
        let hints: &[(&str, &str)] = if library(r) {
            &[
                ("Ctrl K", "Search"),
                ("Enter", "Toggle"),
                ("F", "Favorite"),
                ("R", "Reset mod"),
            ]
        } else {
            &[("Esc", "Back")]
        };
        for &(key, title) in hints {
            let kw = if key.len() > 3 {
                53.
            } else if key.len() > 1 {
                36.
            } else {
                24.
            };
            self.panel([xx, fy - 12., kw, 24.], 6., PLATE);
            self.middle([xx, fy - 12., kw, 24.], 12.4, key, PAPER);
            xx += kw + 8.;
            xx += self.text(xx, fy, 13.4, 118., false, title, GREY) + 23.;
        }
    }
}

pub(super) fn rail_width(rt: &OverlayRuntime, height: f32) -> f32 {
    let width = if rt.store.prefs.sidebar_layout == crate::overlay_state::SidebarLayout::Icons {
        70.
    } else {
        RAIL
    };
    width * height / H
}

pub(super) fn catalog_rail(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    rt: &OverlayRuntime,
    tel: &OverlayTelemetry,
    [x, y, _, h]: [f32; 4],
    mouse: [f32; 2],
) {
    let s = h / H;
    let mut draw = Draw {
        c,
        ui,
        mouse,
        s,
        accent: catalog::accent(rt),
        theme: Theme::new(rt),
        selected_level: None,
    };
    draw.rail(rt, tel, x / s, y / s, H);
}

/// Fixed bottom row shared by the three Preferences layouts.
/// The right edge stays anchored when switching between wide and narrow sidebars.
pub(super) fn appearance(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    rt: &OverlayRuntime,
    [left, right, bottom]: [f32; 3],
    mouse: [f32; 2],
    s: f32,
) {
    let prefs = &rt.store.prefs;
    let accent = if prefs.native_menu {
        accent(rt, 1.)
    } else {
        catalog::accent(rt)
    };
    let mut d = Draw {
        c,
        ui,
        mouse,
        s,
        accent,
        theme: Theme::new(rt),
        selected_level: None,
    };
    let mid = bottom / s - 31.;
    let start = left / s;
    let x = right / s - 332.;
    d.preference_surface([start,mid-31.,(right-left)/s,62.]);
    if d.c.glass {
        let a = start + 146.;
        let b = x - 89.;
        let value = prefs.glass_opacity;
        let end = a + (b - a) * ((value as f32 - 34.) / 58.).clamp(0., 1.);
        let hot = d.hit([a, mid - 20., b - a, 40.], HitAction::GlassOpacity);
        d.text(start + 18., mid, 15., 118., true, "Glass opacity", PAPER);
        d.panel([a, mid - 2., b - a, 4.], 2., alpha(if d.c.light { accent } else { WHITE }, 0.2));
        if end > a {
            d.panel([a, mid - 2., end - a, 4.], 2., accent);
        }
        if hot {
            d.circle(end, mid, 12., alpha(accent, 0.18));
        }
        d.circle(end, mid, 7.5, accent);
        d.circle(end, mid, 4.5, catalog::on_fill(accent));
        d.middle(
            [b + 10., mid - 16., 54., 32.],
            14.,
            &format!("{value}%"),
            catalog::accent_ink(accent,d.c.light),
        );
        d.rect([x - 15., mid - 13., 1., 26.], alpha(INK, 0.13));
    } else {
        let (label, toggle_x) = if prefs.native_menu || prefs.catalog_layout() {
            ("Dim the menu backdrop", start + 239.)
        } else {
            ("Dim and blur the menu backdrop", start + 286.)
        };
        let hot = d.hit(
            [start + 6., mid - 23., toggle_x - start + 46., 46.],
            HitAction::TogglePref(PrefField::DimBackdrop),
        );
        let level = d.ui.motion.preference_switch(PrefField::DimBackdrop, prefs.dim_backdrop);
        let hover = d.ui.motion.toolbar_hover(2, hot);
        d.text(start + 18., mid, 15., toggle_x - start - 28., true, label,
            widgets::state_label(level, hover));
        d.switch(toggle_x, mid, 22., level, hot);
    }
    let selected = if prefs.native_menu { 2 } else { usize::from(!prefs.glass_menu) };
    let position = d.ui.motion.surface_position(selected);
    let styles = [Catalog(true), Catalog(false), SoftFlat];
    d.preferences_tabs([x, mid - 21., 320., 42.], position, selected,
        &["Glass", "Matte", "Soft Flat"], |i| HitAction::Native(styles[i]));
}

impl Draw<'_, '_> {
    fn selection_colors(&self) -> (Ink, Ink) {
        let fill = self.accent;
        (fill, catalog::on_fill(fill))
    }

    fn tab_pixels(&self,r:[f32;4])->[f32;4] {
        let [x,y,w,h]=r;
        let x0=(x*self.s).round();
        let x1=((x+w)*self.s).round();
        [x0,y*self.s,x1-x0,h*self.s]
    }

    fn tab_hit(&mut self, r:[f32;4],action:HitAction)->bool {
        let [x,y,w,h]=self.tab_pixels(r);
        let hit=HitRegion{x,y,w,h,action};
        let hot=hit.contains(self.mouse[0],self.mouse[1]);
        self.ui.hits.push(hit);
        hot
    }

    fn selected_tab(&mut self, r:[f32;4], track:[f32;4], fill:Ink) {
        let area=self.tab_pixels(r);
        let radius=self.c.metrics.radius(10.)*self.s;
        let left=r[0]-track[0]<radius/self.s;
        let right=track[0]+track[2]-r[0]-r[2]<radius/self.s;
        super::detail::segment_fill(self.c,area,radius,left,right,fill);
    }

    fn preferences_tabs(
        &mut self,
        [x, y, w, h]: [f32; 4],
        position: f32,
        active: usize,
        labels: &[impl AsRef<str>],
        action: impl Fn(usize) -> HitAction,
    ) {
        let step = w / labels.len() as f32;
        let cell = |i:f32| {
            let start=x+step*i;
            [start,y,(x+step*(i+1.))-start,h]
        };
        let (fill, ink) = self.selection_colors();
        self.panel([x, y, w, h], 10., BLACK);
        self.selected_tab(cell(position.clamp(0., (labels.len() - 1) as f32)), [x,y,w,h], fill);
        for (i, label) in labels.iter().enumerate() {
            let rect = cell(i as f32);
            let hot = self.tab_hit(rect, action(i));
            if hot && i != active {
                self.selected_tab(rect,[x,y,w,h],alpha(self.accent,0.10));
            }
            let color = if i == active { ink } else if hot { WHITE } else { GREY };
            // Selected text already has contrast against the slider fill.
            let light = self.c.light;
            self.c.light = light && i != active;
            self.tab_text(rect, if h > 36. { 15. } else { 14. }, label.as_ref(), color,
                if i == active {LabelRole::Selected} else {LabelRole::Label});
            self.c.light = light;
        }
    }

    fn list(
        &mut self,
        rt: &mut OverlayRuntime,
        tel: &OverlayTelemetry,
        [x, y, w, h]: [f32; 4],
    ) -> Option<ModId> {
        let mods = results(rt, &tel.server_host);
        let len = self.typed(x + 4., y + 24., 28., 160., LabelRole::Title, "Mods", WHITE);
        self.panel([x + len + 14., y + 12., 37., 24.], 8., self.theme.card);
        self.middle(
            [x + len + 14., y + 12., 37., 24.],
            13.,
            &mods.len().to_string(),
            GREY,
        );
        let sy = y + 57.;
        let hot = self.hit([x, sy, w, 44.], HitAction::FocusSearch);
        let focus = rt.search_focused;
        self.panel(
            [x, sy, w, 44.],
            11.,
            if hot || focus {
                self.theme.hover
            } else {
                self.theme.card
            },
        );
        if focus {
            let [a, b, c, h] = self.area([x, sy, w, 44.]);
            let ink = self.accent;
            let radius = 11. * self.s;
            self.c
                .push_solid(|d| d.push_rounded_border(a, b, c, h, radius, false, ink));
        }
        self.icon(
            IconKind::Search,
            x + 22.,
            sy + 22.,
            18.,
            if focus { self.accent } else { GREY },
        );
        if !rt.search_query.is_empty() || focus {
            let mut tail = rt.search_query.as_str();
            while !tail.is_empty()
                && self.c.measure(15.5 * self.s, false, true, tail) > (w - 91.) * self.s
            {
                tail = &tail[tail.chars().next().unwrap().len_utf8()..];
            }
            let end = self.text(x + 41., sy + 22., 15.5, w - 91., false, tail, WHITE);
            if focus && tel.elapsed_secs.fract() < 0.5 {
                self.rect([x + 43. + end, sy + 13., 1.4, 18.], self.accent);
            }
            if !tail.is_empty() {
                let over = self.hit([x + w - 42., sy, 42., 44.], HitAction::ClearSearch);
                self.icon(
                    IconKind::Close,
                    x + w - 21.,
                    sy + 22.,
                    17.,
                    if over { WHITE } else { GREY },
                );
            }
        }
        if !rt.store.prefs.categories_in_sidebar() {
            let ty = y + 116.;
            let tw = (w + 3.) / 7.;
            for (i, (cat, label)) in ModCategory::ALL
                .into_iter()
                .zip(["All", "", "On", "HUD", "PvP", "Visual", "QoL"])
                .enumerate()
            {
                let left = x + tw * i as f32;
                let cell = [left, ty, tw - 3., 31.];
                let hot = self.hit(cell, HitAction::SelectCategory(cat));
                let selected = rt.category == cat;
                let t = self.ui.motion.category(cat, selected);
                if t > 0.005 || hot {
                    self.panel(
                        cell,
                        8.,
                        motion::mix(
                            if hot {
                                self.theme.hover
                            } else {
                                self.theme.list
                            },
                            self.accent,
                            0.18 * t,
                        ),
                    );
                }
                let ink = if selected {
                    self.accent
                } else if hot {
                    WHITE
                } else {
                    GREY
                };
                if label.is_empty() {
                    icons::symbol(
                        self.c,
                        crate::modern_font::Symbol::Star,
                        (left + (tw - 3.) / 2.) * self.s,
                        (ty + 15.5) * self.s,
                        17. * self.s,
                        ink,
                    );
                } else {
                    self.middle(cell, 14., label, ink);
                }
            }
        }
        let header = if rt.store.prefs.categories_in_sidebar() {
            115.
        } else {
            161.
        };
        let top = y + header;
        let height = h - header;
        let rows = visible_rows(rt);
        let row = height / rows as f32;
        self.ui.scroll_area = Some(self.area([x, top, w, height]));
        self.ui.max_scroll_y = mods.len().saturating_sub(rows) as f32 * row * self.s;
        if mods.is_empty() {
            rt.scroll_y = 0.;
            self.middle([x, top, w, 76.], 16., "No matches", GREY);
            return None;
        }
        let selected = mods
            .iter()
            .position(|&id| id == rt.native_selected)
            .unwrap_or(0);
        rt.native_selected = mods[selected];
        let mut first = (rt.scroll_y / (row * self.s)).round() as usize;
        if rt.keyboard_mod.is_some() {
            first = first.clamp(selected.saturating_sub(rows - 1), selected);
        }
        first = first.min(mods.len().saturating_sub(rows));
        rt.scroll_y = first as f32 * row * self.s;
        let rows_mark = self.c.vertex_mark();
        for (i, &id) in mods.iter().skip(first).take(rows).enumerate() {
            let yy = top + i as f32 * row;
            let mid = yy + row * 0.5;
            let chosen = id == rt.native_selected;
            let blocked = rt.blocked_reason(id, &tel.server_host).is_some();
            let on = rt.is_mod_active(id, &tel.server_host);
            let hot = self.hit([x, yy, w - 88., row], HitAction::Native(Choose(id)));
            let fav = self.hit([x + w - 88., yy, 36., row], HitAction::ToggleFavorite(id));
            let toggle = self.hit([x + w - 52., yy, 52., row], HitAction::ToggleMod(id));
            let animate = !rt.store.prefs.reduce_motion && !blocked;
            let (hover, reveal, time) = self.ui.motion.card_hover(
                id, hot || fav || toggle, animate && (hot || rt.keyboard_mod == Some(id)),
            );
            let level = self.ui.motion.mod_switch(id, on);
            if chosen {
                self.selected_level = Some(level);
            }
            let bg = if chosen {
                motion::mix(self.theme.list, self.accent, 0.154 + 0.04 * hover)
            } else {
                motion::mix(self.theme.list, self.theme.hover, hover * 0.75)
            };
            if chosen || hover > 0.005 {
                self.panel([x, yy + 2., w, row - 4.], 10., bg);
            }
            if chosen {
                self.panel([x + 1., mid - 10., 3., 20.], 1.5, self.accent);
            }
            let ink = if chosen {
                self.accent
            } else {
                motion::mix(GREY, PAPER, hover)
            };
            let icon = super::card_art::Art {
                id, ink: self.c.foreground(ink), accent: self.accent, amount: reveal, time,
            };
            icon.draw(self.c, [(x + 25.) * self.s, mid * self.s], 22. * self.s);
            self.ui.live_preview |= reveal > 0.001;
            let name = id.meta().name;
            let px = tokens::MOD_NAME*self.s;
            let px = px*((w-135.)*self.s/self.c.measure(px,true,true,name).max(1.)).min(1.);
            self.c.matched_label((x+47.)*self.s,mid*self.s-px*0.5,px,
                if chosen || on {LabelRole::Selected} else {LabelRole::Label},name,
                widgets::state_label(level,if chosen {1.} else {hover}),&rt.search_query,
                widgets::search_ink(self.accent,self.c.light),LabelRole::Section);
            let pinned = rt.store.prefs.favorites.contains(&id);
            if pinned || chosen || hover > 0.01 || fav {
                let shape = if pinned {
                    crate::modern_font::Symbol::StarFilled
                } else {
                    crate::modern_font::Symbol::Star
                };
                icons::symbol(
                    self.c,
                    shape,
                    (x + w - 70.) * self.s,
                    mid * self.s,
                    16. * self.s,
                    if pinned {
                        [1., 0.78, 0.39, 1.]
                    } else if fav {
                        WHITE
                    } else {
                        alpha(GREY, if chosen { 0.8 } else { hover * 0.82 })
                    },
                );
            }
            if blocked {
                self.icon(IconKind::Lock, x + w - 29., mid, 17., GREY);
            } else {
                self.switch(x + w - 46., mid, 18., level, toggle);
            }
        }
        self.c.scroll_edges(rows_mark, [top * self.s, (top + height) * self.s],
            rt.scroll_y, self.ui.max_scroll_y, row * self.s * 0.25);
        if mods.len() > rows {
            let unit = height / mods.len() as f32;
            self.panel(
                [
                    x + w + 8.,
                    top + first as f32 * unit,
                    3.,
                    rows as f32 * unit,
                ],
                1.5,
                self.theme.hover,
            );
        }
        Some(rt.native_selected)
    }
    fn hud_preview(
        &mut self,
        rt: &OverlayRuntime,
        tel: &OverlayTelemetry,
        id: ModId,
        [x, y, w, h]: [f32; 4],
    ) {
        let c = rt.store.profile().get(id);
        let cx = x + w * 0.5;
        let cy = y + h * 0.51;
        let active = rt.is_mod_active(id, &tel.server_host);
        let area=self.area([x,y,w,h]);
        super::avatar_panel::studio_background(self.c,area,self.s,self.accent,0.,false);
        match id {
            ModId::Keystrokes => {
                let tail = match (c.keystrokes.show_mouse, c.keystrokes.show_space) {
                    (true, true) => 112.5,
                    (true, false) => 91.,
                    (false, true) => 82.5,
                    (false, false) => 61.,
                };
                let unit = (0.90 * c.scale.sqrt()).min((h - 16.) / (tail + 19.));
                let block = 38. * unit;
                let pitch = 42. * unit;
                let first = cy - (tail - 19.) * unit * 0.5;
                let pressed = rgb_u8(c.keystrokes.press_color, 1.);
                let mut key = |a: f32, b: f32, width: f32, height: f32, label: &str, held: bool| {
                    let rect = [a - width * 0.5, b - height * 0.5, width, height];
                    let fill = if held { pressed } else { BASE };
                    self.panel(rect, 6. * unit, fill);
                    let ink = if held {
                        menu::bar_ink(pressed, WHITE)
                    } else {
                        WHITE
                    };
                    if label.is_empty() {
                        self.rect([a - 17. * unit, b - unit, 34. * unit, 2. * unit], ink);
                    } else {
                        self.middle(
                            rect,
                            if label.len() == 1 {
                                20. * unit
                            } else {
                                13. * unit
                            },
                            label,
                            ink,
                        );
                    }
                };
                for (dx, dy, k, down) in [
                    (0., 0., "W", tel.key_w),
                    (-1., 1., "A", tel.key_a),
                    (0., 1., "S", tel.key_s),
                    (1., 1., "D", tel.key_d),
                ] {
                    key(
                        cx + dx * pitch,
                        first + dy * pitch,
                        block,
                        block,
                        k,
                        down && !rt.search_focused,
                    );
                }
                if c.keystrokes.show_mouse {
                    key(
                        cx - 31.5 * unit,
                        first + 78. * unit,
                        59. * unit,
                        26. * unit,
                        "M1",
                        tel.key_lmb,
                    );
                    key(
                        cx + 31.5 * unit,
                        first + 78. * unit,
                        59. * unit,
                        26. * unit,
                        "M2",
                        tel.key_rmb,
                    );
                }
                if c.keystrokes.show_space {
                    key(
                        cx,
                        first
                            + if c.keystrokes.show_mouse {
                                104. * unit
                            } else {
                                74. * unit
                            },
                        122. * unit,
                        17. * unit,
                        "",
                        tel.key_space && !rt.search_focused,
                    );
                }
            }
            ModId::Crosshair => studio::reticle(
                self.c,
                cx * self.s,
                cy * self.s,
                c,
                self.s * 2.15,
                rgb_u8(c.reticle.color, 1.),
            ),
            _ if id.meta().is_hud && id != ModId::PlayerPreview => {
                studio::hud_sample(
                    self.c,
                    self.ui,
                    rt,
                    tel,
                    id,
                    c,
                    [cx * self.s, cy * self.s, (w - 325.) * self.s, h * self.s],
                    self.s * 1.65,
                );
            }
            _ => motion::preview(
                self.c,
                rt,
                tel,
                &self.ui.motion,
                id,
                cx * self.s,
                cy * self.s,
                self.s * (h / 132.) * c.scale.clamp(0.5, 1.25),
                0.,
            ),
        }
        let hint = if !active {
            "Mod disabled"
        } else if id == ModId::Keystrokes {
            "Press W A S D or Space"
        } else {
            ""
        };
        // Preview textures can be light or dark independently of the menu palette.
        if !hint.is_empty() {
            let width = (self.c.measure(13. * self.s, true, true, hint) / self.s).min(w - 160.);
            let background = if self.c.light { [0.96, 0.96, 1., 0.92] } else { [0.03, 0.04, 0.07, 0.86] };
            self.panel([x + 11., y + h - 35., width + 16., 26.], 8., background);
            self.text(x + 19., y + h - 22., 13., width, true, hint, WHITE);
        }
    }
}

pub(super) fn accent(rt: &OverlayRuntime, a: f32) -> Ink {
    if rt.mode == OverlayMode::Menu {
        alpha(catalog::accent(rt), a)
    } else {
        rt.store.accent_rgba(a)
    }
}
fn description(id: ModId) -> &'static str {
    use ModId::*;
    match id {
        Keystrokes => "See movement keys and mouse clicks as you play.",
        Cps => "Count mouse clicks over the last second.",
        Fps => "Show your frame rate.",
        Coordinates => "Show your coordinates and facing direction.",
        Ping => "See your connection latency.",
        Clock => "Show local time.",
        Speed | Direction | Biome | WorldClock | SessionTime | HealthHud | Saturation | FrameTime => id.meta().desc,
        ToggleSprint => "Toggle sprint with a single keystroke.",
        Crosshair => "Adjust the size and color of your crosshair against different backgrounds.",
        Zoom => "Hold the assigned key to zoom in.",
        Fullbright => "Brighten dark areas of the world.",
        Freelook => "Look around without changing direction.",
        ArmorStatus => "Track the durability of your armor.",
        PotionEffects => "See active effects and time remaining.",
        ScoreboardTweaks => "Customize the scoreboard.",
        ReachCombo => "Track hit distance and combos.",
        ItemPhysics => "Change how dropped items move and land.",
        OldAnimations => "Restore classic combat and item animations.",
        BlockHighlight => "Highlight the block under your crosshair.",
        DamageTint => "Change the flash color when you take damage.",
        HurtCam => "Adjust camera shake on impact.",
        GlintCustomizer => "Customize the shimmer on enchanted items.",
        LowFire => "Lower the flames on your screen.",
        FovChanger => "Adjust your field of view while moving.",
        Particles => "Change particle count, color and size.",
        TimeChanger => "Set the time of day on your client.",
        WeatherChanger => "Choose the weather you see.",
        ChatTweaks => "Add timestamps and group repeated messages.",
        ConfirmDisconnect => "Ask before leaving a server.",
        ScrollableTooltips => "Scroll through long tooltips.",
        Exclusive => "Manage fullscreen mode.",
        SkinLayers => "Give the outer layer of skins depth.",
        WavyCapes => "Animate your cape as you move.",
        InventoryHud => "See inventory contents while playing.",
        PlayerPreview => "Show your character on screen.",
        GuiBlur => "Soften the world behind menus.",
        MotionBlur => "Blend frames or blur camera turns.",
        Skybox => "Replace the sky.",
        Viewmodel => "Position your hand and held items.",
        ColorCorrection => "Tune saturation and contrast.",
        Hotbar => "Customize your hotbar.",
        CameraTweaks => "Adjust the third-person camera.",
        Nametags => "Change the size and style of player names.",
        ItemCounter => "Count selected items in your inventory.",
        LookBack => "Hold or toggle a temporary camera view.",
        TabList => "Customize the player list.",
        Picture => "Place your own image on screen.",
        CustomText => "Build a label with live values.",
        NowPlaying => "Control your music from the pause menu.",
        KillEffects => "Play a local animation after a player elimination.",
    }
}
impl Draw<'_, '_> {
    fn detail(
        &mut self,
        rt: &OverlayRuntime,
        tel: &OverlayTelemetry,
        id: ModId,
        [x, y, w, h]: [f32; 4],
    ) {
        let c = rt.store.profile().get(id);
        let meta = id.meta();
        let on = rt.is_mod_active(id, &tel.server_host);
        let blocked = rt.blocked_reason(id, &tel.server_host);
        let with_preview = has_preview(id);
        let model=has_avatar_preview(id);
        let r=if model {58.} else if with_preview {57.} else {64.};
        let row_count = match id {
            ModId::KillEffects => 3,

            ModId::Particles | ModId::OldAnimations | ModId::BlockHighlight => 6,
            ModId::GlintCustomizer | ModId::ItemPhysics => 5,
            ModId::Zoom
            | ModId::ChatTweaks
            | ModId::FovChanger
            | ModId::DamageTint
            | ModId::Skybox
            | ModId::ScoreboardTweaks => 4,
            ModId::MotionBlur | ModId::SkinLayers | ModId::WavyCapes => 4,
            ModId::GuiBlur | ModId::LowFire | ModId::HurtCam => 3,
            _ if with_preview => 4,
            _ => 2,
        };

        self.panel(
            [x, y + 3., 51., 51.],
            13.,
            motion::mix(self.theme.card, self.accent, 0.11),
        );
        icons::symbol(
            self.c,
            icons::mod_symbol(id),
            (x + 25.5) * self.s,
            (y + 28.5) * self.s,
            28. * self.s,
            self.accent,
        );
        self.typed(x + 66., y + 15., 26., w - 278., LabelRole::Title, meta.name, WHITE);
        let reason = blocked.map(|host| format!("Unavailable on {host}"));
        self.text(
            x + 66.,
            y + 43.,
            14.7,
            w - 266.,
            false,
            reason.as_deref().unwrap_or(description(id)),
            GREY,
        );
        let right = x + w;
        let hot = self.hit([right - 186., y + 6., 133., 42.], HitAction::ToggleMod(id));
        if blocked.is_some() {
            self.icon(IconKind::Lock, right - 84., y + 27., 19., GREY);
        } else {
            self.middle(
                [right - 185., y + 6., 78., 42.],
                14.1,
                if on {
                    "Enabled"
                } else {
                    "Disabled"
                },
                if on { self.accent } else { GREY },
            );
            let t = self
                .selected_level
                .unwrap_or_else(|| self.ui.motion.mod_switch(id, on));
            self.switch(right - 98., y + 27., 23., t, hot);
        }
        let close = [right - 35., y + 9., 35., 35.];
        let hot = self.hit(close, HitAction::CloseMenu);
        self.panel(
            close,
            10.,
            if hot {
                self.theme.hover
            } else {
                self.theme.card
            },
        );
        self.icon(
            IconKind::Close,
            right - 17.5,
            y + 26.5,
            18.,
            if hot { WHITE } else { GREY },
        );
        let split=model;
        let mut width=w;
        if split {
            let viewer_width=(0.45*w).min(396.);
            let left=right-viewer_width;
            let unit=self.s*(viewer_width/344.).min(1.);
            super::avatar_panel::viewer_panel(self.c,self.ui,rt,tel,id,
                [left*self.s,(y+87.)*self.s,viewer_width*self.s,(y+h)*self.s],
                self.mouse,unit,self.accent);
            width=w-viewer_width-24.;
        }
        // Keep the quick controls and their hit areas in the same local coordinates.
        let original_scale=self.s;
        let fit=if split {(width/425.).min(1.)} else {1.};
        self.s*=fit;
        let (x,w)=(x/fit,width/fit);
        let right=x+w;
        let ty = (y + 66.)/fit;
        if with_preview && !split {
            let top=ty+70.+row_count as f32*r+18.;
            self.hud_preview(rt,tel,id,[x,top,w,y+h-top]);
        }
        self.typed(x+1., ty+37., 18.5, w-200., LabelRole::Section, "Quick settings", WHITE);
        let advanced = [right - 145., ty + 19., 145., 36.];
        let hot = self.hit(advanced, HitAction::OpenModSettings(id));
        self.panel(
            advanced,
            9.,
            if hot {
                self.theme.hover
            } else {
                self.theme.card
            },
        );
        self.icon(IconKind::Gear, right - 125., ty + 37., 16., self.accent);
        self.middle(
            [right - 111., ty + 19., 100., 36.],
            14.,
            "All settings",
            PAPER,
        );
        let mut row = 0;
        self.panel([x, ty + 70., w, r * row_count as f32], 13., self.theme.card);
        let x = x + 18.;
        let w = w - 36.;
        let mut control = |this: &mut Self, label: &str, toggle: Option<BoolField>| {
            let y = ty + 70. + r * row as f32;
            if row != 0 {
                this.rect([x, y, w, 1.], EDGE);
            }
            row += 1;
            let mid = y + r * 0.5;
            let ink = if let Some(field) = toggle {
                let t = this.ui.motion.setting_switch(field, field.read(c));
                let hot = this.hit([x, y, w, r], HitAction::ToggleField(id, field));
                let hover = this.ui.motion.settings_hover(row - 1, hot);
                this.switch(x + w - 40., mid, 22., t, hot);
                widgets::state_label(t, hover)
            } else {
                PAPER
            };
            this.text(x, mid, 16., w * 0.46, true, label, ink);
            mid
        };
        let slider = |this: &mut Self, mid: f32, target: SliderTarget, t: f32, label: String| {
            let t = t.clamp(0., 1.);
            let (a, b) = (x + w * 0.485, x + w - 84.);
            let end = a + (b - a) * t;
            let over = this.hit(
                [a - 10., mid - 19., b - a + 20., 38.],
                HitAction::DragSlider(id, target, a * this.s, b * this.s),
            );
            this.panel([a, mid - 2.5, b - a, 5.], 2.5, TRACK);
            if t > 0. {
                this.panel([a, mid - 2.5, end - a, 5.], 2.5, this.accent);
            }
            if over {
                this.circle(
                    end,
                    mid,
                    13.,
                    motion::mix(this.theme.card, this.accent, 0.18),
                );
            }
            this.circle(end, mid, 7.6, this.accent);
            this.panel([b + 18., mid - 15., 66., 30.], 7., BASE);
            this.middle([b + 18., mid - 15., 66., 30.], 14., &label, PAPER);
        };
        let colors = |this: &mut Self, mid: f32, field: ColorField| {
            let current = field.read(c);
            if !PALETTE.contains(&current) {
                let a = x + w - 13. - 6. * 36.;
                this.circle(a, mid, 15., PAPER);
                this.circle(a, mid, 13., this.theme.card);
                this.circle(a, mid, 10.5, rgb_u8(current, 1.));
            }
            for (i, col) in PALETTE.iter().enumerate() {
                let a = x + w - 13. - (5 - i) as f32 * 36.;
                let over = this.hit(
                    [a - 17., mid - 18., 34., 36.],
                    HitAction::PickColor(id, field, *col),
                );
                if current == *col || over {
                    this.circle(a, mid, 15., if over { WHITE } else { PAPER });
                    this.circle(a, mid, 13., this.theme.card);
                }
                this.circle(a, mid, 10.5, rgb_u8(*col, 1.));
            }
        };
        use ModId::*;
        if meta.is_hud {
            let mid = control(self, "Scale", None);
            slider(
                self,
                mid,
                SliderTarget::Scale,
                (c.scale - resize::MIN_SCALE) / (resize::MAX_SCALE - resize::MIN_SCALE),
                format!("{:.0}%", 100. * c.scale),
            );
            if id == Keystrokes {
                let mid = control(self, "Pressed color", None);
                colors(self, mid, ColorField::PressColor);
                control(self, "Mouse buttons", Some(BoolField::ShowMouse));
                control(self, "Space bar", Some(BoolField::ShowSpace));
            } else {
                let mid = control(self, "Text color", None);
                colors(self, mid, ColorField::TextColor);
                control(self, "Background", Some(BoolField::ShowBg));
                let mid = control(self, "Position", None);
                self.button(
                    [x + w - 168., mid - 15., 168., 30.],
                    "Move HUD",
                    HitAction::JumpToModInEditor(id),
                );
            }
        } else if id == Fullbright {
            use crate::details::Field;
            for (field,title) in [(Field::Brightness,"Brightness"), (Field::LightFade,"Fade time")] {
                let mid=control(self,title,None);
                let (_,_,max,unit)=field.spec();
                let n=c.val(field);
                slider(self,mid,SliderTarget::Fine(field),n as f32/max as f32,format!("{n}{unit}"));
            }
        } else if id == Crosshair {
            let mid = control(self, "Size", None);
            slider(
                self,
                mid,
                SliderTarget::CrosshairSize,
                (c.reticle.size as f32 - ReticleOptions::MIN_SIZE as f32)
                    / (ReticleOptions::MAX_SIZE - ReticleOptions::MIN_SIZE) as f32,
                format!("{} px", c.reticle.size),
            );
            let mid = control(self, "Color", None);
            colors(self, mid, ColorField::CrosshairColor);
            let mid = control(self, "Gap", None);
            slider(
                self,
                mid,
                SliderTarget::CrosshairGap,
                c.reticle.gap as f32 / ReticleOptions::MAX_GAP as f32,
                format!("{} px", c.reticle.gap),
            );
            let mid = control(self, "Shape", None);
            for (i, name) in ["Plus", "Dot", "Circle"].into_iter().enumerate() {
                let rect = [x + w - 239. + 82. * i as f32, mid - 15., 75., 30.];
                let hot = self.hit(
                    rect,
                    HitAction::SetSegment(id, SegField::CrosshairStyle, i as u8),
                );
                let sel = i == c.reticle.style as usize;
                self.panel(
                    rect,
                    7.,
                    if sel {
                        self.accent
                    } else if hot {
                        EDGE
                    } else {
                        self.theme.card
                    },
                );
                self.middle(rect, 13., name, if sel { BLACK } else { PAPER });
            }
        } else {
            match id {
                KillEffects => {
                    let mid = control(self, "Animation", None);
                    let choices=crate::overlay_state::config::Finisher::IDS;
                    let kind=c.finisher().kind;
                    let current=choices.iter().position(|&i|i==kind).unwrap_or(0);
                    let left=x+w-238.;
                    for (dx,label,step) in [(0.,"<",choices.len()-1),(204.,">",1)] {
                        self.button([left+dx,mid-15.,34.,30.],label,HitAction::SetSegment(id,SegField::Mode,choices[(current+step)%choices.len()]));
                    }
                    self.middle([left+34.,mid-15.,170.,30.],14.,super::effect_list::name(kind),PAPER);
                }
                Zoom => {
                    let mid = control(self, "Zoom amount", None);
                    slider(
                        self,
                        mid,
                        SliderTarget::ZoomFactor,
                        (c.zoom.factor - 2.) / 6.,
                        format!("{:.1}x", c.zoom.factor),
                    );
                    control(self, "Smooth zoom", Some(BoolField::SmoothZoom));
                }
                GuiBlur | MotionBlur | SkinLayers | WavyCapes | LowFire | HurtCam | FovChanger | Particles
                | BlockHighlight | DamageTint | GlintCustomizer => {
                    let choices = match id {
                        MotionBlur => Some(("Method", ["Phosphor", "Turns"])),
                        SkinLayers => Some(("Players", ["Nearby", "Only me"])),
                        WavyCapes => Some(("My cape", [if rt.store.prefs.private_mode {"Automatic"} else {"Auto / VALKYRIA"}, "Account"])),
                        _ => None,
                    };
                    if let Some((label, names)) = choices {
                        let mid = control(self, label, None);
                        for (i, name) in names.into_iter().enumerate() {
                            let rect = [x + w - 239. + 123. * i as f32, mid - 15., 116., 30.];
                            let hot = self.hit(rect, HitAction::SetSegment(id, SegField::Mode, i as u8));
                            let sel = i == c.mode.min(1) as usize;
                            self.panel(rect, 7., if sel { self.accent } else if hot { EDGE } else { BASE });
                            self.middle(rect, 13., name, if sel { BLACK } else { PAPER });
                        }
                    }
                    let mid = control(
                        self,
                        match id {
                            SkinLayers => "Layer depth",
                            WavyCapes => "Wave strength",
                            Particles => "Particle density",
                            LowFire => "Fire height",
                            HurtCam => "Camera shake",
                            FovChanger => "Dynamic FOV",
                            BlockHighlight => "Outline opacity",
                            DamageTint => "Flash intensity",
                            GlintCustomizer => "Glint intensity",
                            _ => "Blur strength",
                        },
                        None,
                    );
                    let e = &c.effects;
                    let (fraction, value) = e.strength_display(id == MotionBlur && c.mode == 0);
                    slider(self, mid, SliderTarget::EffectStrength, fraction, value);
                    if id == Particles {
                        let mid = control(self, "Particle size", None);
                        slider(
                            self,
                            mid,
                            SliderTarget::ParticleScale,
                            (e.particle_scale.clamp(25, 200) - 25) as f32 / 175.,
                            format!("{}%", e.particle_scale),
                        );
                        control(self, "Tint particles", Some(BoolField::TintParticles));
                    } else if id == FovChanger {
                        control(self, "Zoom when drawing a bow", Some(BoolField::BowFov));
                    } else if id == BlockHighlight {
                        let mid = control(self, "Outline width", None);
                        slider(
                            self,
                            mid,
                            SliderTarget::OutlineWidth,
                            (e.outline_width.clamp(1, 8) - 1) as f32 / 7.,
                            e.outline_width.to_string(),
                        );
                        let mid = control(self, "Fill opacity", None);
                        slider(
                            self,
                            mid,
                            SliderTarget::FillOpacity,
                            e.fill_opacity as f32 / 100.,
                            format!("{}%", e.fill_opacity),
                        );
                    } else if id == GlintCustomizer {
                        let mid = control(self, "Cycle speed", None);
                        slider(
                            self,
                            mid,
                            SliderTarget::GlintSpeed,
                            e.glint_speed as f32 / 200.,
                            format!("{}%", e.glint_speed),
                        );
                    }
                    if matches!(
                        id,
                        Particles | BlockHighlight | DamageTint | GlintCustomizer
                    ) {
                        let mid = control(self, "Color", None);
                        colors(self, mid, ColorField::Effect);
                    }
                }
                ItemPhysics => {
                    let mid = control(self, "Spin speed", None);
                    slider(
                        self,
                        mid,
                        SliderTarget::ItemSpinSpeed,
                        c.items.spin_speed as f32 / 200.,
                        format!("{}%", c.items.spin_speed),
                    );
                    control(self, "Smooth landing", Some(BoolField::ItemSettle));
                    control(self, "Bounce on impact", Some(BoolField::ItemBounce));
                }
                OldAnimations => {
                    for (name, field) in [
                        ("Sword blocking", BoolField::ClassicBlock),
                        ("Eating", BoolField::ClassicEat),
                        ("Bow", BoolField::ClassicBow),
                        ("Fishing rod", BoolField::ClassicRod),
                    ] {
                        control(self, name, Some(field));
                    }
                }
                Skybox => {
                    control(self, "Sun, moon and stars", Some(BoolField::Celestial));
                    control(self, "Hide clouds", Some(BoolField::HideClouds));
                }
                ScoreboardTweaks => {
                    control(self, "Hide red scores", Some(BoolField::ScoreboardHideNumbers));
                    control(self, "Hide scoreboard", Some(BoolField::ScoreboardHidden));
                }
                ChatTweaks => {
                    control(self, "Timestamps", Some(BoolField::Timestamps));
                    control(self, "Group repeats", Some(BoolField::GroupRepeats));
                }
                _ => {}
            }
            let mid = control(self, "Mod keybind", None);
            let slot = KeybindSlot::ModToggle(id);
            let key = rt.keybind_value(slot);
            let label = if rt.capturing_keybind == Some(slot) {
                "Press a key".into()
            } else if key.is_empty() {
                "Assign".into()
            } else {
                pretty_key_name(key)
            };
            self.button(
                [x + w - 176., mid - 15., 176., 30.],
                &label,
                HitAction::StartRebind(slot),
            );
            let mid = control(self, "Settings", None);
            self.button(
                [x + w - 176., mid - 15., 176., 30.],
                "Reset settings",
                HitAction::ResetMod(id),
            );
        }
        self.s=original_scale;
        debug_assert_eq!(row, row_count);
    }
}

fn subpage(
    d: &mut Draw<'_, '_>,
    rt: &mut OverlayRuntime,
    tel: &OverlayTelemetry,
    [left, top, width, height]: [f32; 4],
) {
    let dp = d.s;
    let [x, y, w, h] = d.area([left, top, width, height]);
    let [mx, my] = d.mouse;
    let c = &mut *d.c;
    let ui = &mut *d.ui;
    let id = rt.active_mod_settings;
    let back = HitRegion {
        x,
        y,
        w: 48. * dp,
        h: 48. * dp,
        action: if id.is_some() {
            HitAction::BackToMods
        } else {
            HitAction::NavPage(OverlayPage::Mods)
        },
    };
    draw_icon(
        c,
        IconKind::Back,
        x + 20. * dp,
        y + 24. * dp,
        25. * dp,
        if back.contains(mx, my) {
            d.accent
        } else {
            WHITE
        },
    );
    ui.hits.push(back);
    let mut start = y + 64. * dp;
    if let Some(id) = id {
        settings::render_mod_header(
            c,
            rt,
            ui,
            id,
            [x + 52. * dp, y, w - 52. * dp, 48. * dp],
            [mx, my],
            dp,
        );
        if settings::grouped(c,id,ui.grouped_settings) && !settings::status_only(id) {
            start += 12. * dp;
        }
    } else {
        let title = match rt.page {
            OverlayPage::Radio => "Radio",
            OverlayPage::Wardrobe => "Wardrobe",
            OverlayPage::Profiles => "Profiles",
            OverlayPage::Preferences => "Preferences",
            OverlayPage::Keybinds => "Keybinds",
            _ => "Mods",
        };
        c.text(
            x + 58. * dp,
            y + 10. * dp,
            26. * dp,
            true,
            true,
            title,
            WHITE,
            false,
        );
        if rt.page==OverlayPage::Radio{
            super::radio::header(c,rt,ui,[x+161.*dp,y+4.*dp,w-224.*dp,40.*dp],[mx,my],dp);
        }
        if rt.page == OverlayPage::Preferences {
            super::preferences::preview_button(c, ui, rt,
                [x + w - 50. * dp, y + 22. * dp], [mx, my], dp);
            controls::preferences(c, ui, rt, [x, start, w], [mx, my], dp * 1.10);
            return;
        }
    }
    let bottom = y + h;
    ui.scroll_area = Some([x, start, w, bottom - start]);
    c.clip_y = Some((start, bottom));
    let idx = ui.hits.len();
    let content_mark = c.vertex_mark();
    let content = if let Some(id) = id {
        settings::render_mod_settings(c, rt, ui, tel, id, x, start, w, bottom, mx, my, dp)
    } else {
        match rt.page {
            OverlayPage::Profiles => {
                profiles::render_profiles_page(c, rt, ui, x, start, w, bottom, mx, my, dp)
            }
            OverlayPage::Keybinds => {
                keybinds::render_keybinds_page(c, rt, ui, x, start, w, bottom, mx, my, dp)
            }

            OverlayPage::Radio => {super::radio::draw(c,rt,ui,[x,start,w,bottom-start],[mx,my],dp);bottom-start}
            OverlayPage::Wardrobe => {
                super::wardrobe::draw(c, rt, ui, tel, [x, start, w, bottom - start], [mx, my], dp);
                bottom - start
            }
            OverlayPage::Mods | OverlayPage::Preferences => 0.,
        }
    };
    c.clip_y = None;
    for hit in &mut ui.hits[idx..] {
        let end = (hit.y + hit.h).min(bottom);
        hit.y = hit.y.max(start);
        hit.h = (end - hit.y).max(0.);
    }
    ui.hits.retain(|hit| hit.h > 0.);
    ui.max_scroll_y = (content - (bottom - start)).max(0.);
    rt.scroll_y = rt.scroll_y.clamp(0., ui.max_scroll_y);
    ui.motion.reveal_content(c, content_mark, start, bottom - start);
    if id.is_none() {
        c.scroll_edges(content_mark, [start, bottom], rt.scroll_y, ui.max_scroll_y, 36. * dp);
    }
    if ui.max_scroll_y > 0. {
        let length = (bottom - start).powi(2) / content;
        let y = start + (bottom - start - length) * rt.scroll_y / ui.max_scroll_y;
        c.push_solid(|l| l.push_rect(x + w + 10. * dp, y, 3. * dp, length, d.accent));
    }
}

pub(super) fn draw(
    c: &mut Canvas<'_>,
    rt: &mut OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    res: ScaledResolution,
    mouse: [f32; 2],
) {
    let (width, height) = (
        res.display_width.max(1) as f32,
        res.display_height.max(1) as f32,
    );
    let dp = super::interface_scale(width, height, rt.store.prefs.interface_scale, true);
    let [left, top, frame_w, frame_h] = menu::frame_bounds(width, height, dp);
    let s = frame_h / H;
    let w = width / s;
    let h = height / s;
    let x = left / s;
    let y = top / s;
    let window = frame_w / s;
    let accent = accent(rt, 1.);
    let mut d = Draw {
        c,
        ui,
        mouse,
        s,
        accent,
        theme: Theme::new(rt),
        selected_level: None,
    };
    d.rect(
        [0., 0., w, h],
        alpha(
            BLACK,
            if rt.store.prefs.dim_backdrop {
                0.66
            } else {
                0.30
            },
        ),
    );
    d.hit([0., 0., w, h], HitAction::ScrimClose);
    d.hit([x, y, window, H], HitAction::ModalConsume);
    let rail = if rt.store.prefs.wide_sidebar() {
        (207. * dp + (MENU_PAD * dp).round()) / s
    } else {
        rail_width(rt, H)
    };
    d.shell(rt, tel, [x, y, window, H], rail, dp);
    let preferences_open = rt.page == OverlayPage::Preferences && rt.active_mod_settings.is_none();
    if !preferences_open {
        d.footer(rt, [x, y, window, H], rail);
    }
    if library(rt) {
        d.rect([x + rail, y, LIST, H - 58.], d.theme.list);
        if let Some(id) = d.list(
            rt,
            tel,
            [x + rail + 18., y + 17., LIST - 36., H - 58. - 34.],
        ) {
            d.detail(
                rt,
                tel,
                id,
                [
                    x + rail + LIST + 30.,
                    y + 23.,
                    window - rail - LIST - 60.,
                    H - 58. - 46.,
                ],
            );
        } else {
            d.middle(
                [x + rail + LIST, y, window - rail - LIST, H - 58.],
                18.,
                "Try a different search or filter",
                GREY,
            );
            d.button(
                [x + window - 117., y + 22., 88., 34.],
                "Close",
                HitAction::CloseMenu,
            );
        }
    } else {
        if preferences_open {
            let inset = (MENU_PAD * dp).round();
            appearance(
                d.c,
                d.ui,
                rt,
                [
                    left + (rail + 28.) * s,
                    left + frame_w - inset,
                    top + frame_h - inset,
                ],
                mouse,
                dp,
            );
            let close = [x + window - 65., y + 23., 36., 36.];
            let hot = d.hit(close, HitAction::CloseMenu);
            d.panel(close, 9., if hot { HOVER } else { PLATE });
            d.icon(
                IconKind::Close,
                close[0] + 18.,
                close[1] + 18.,
                18.,
                if hot { WHITE } else { GREY },
            );
        }
        subpage(
            &mut d,
            rt,
            tel,
            [x + rail + 28., y + 20., window - rail - 56., H - 100.],
        );
    }
    d.c.accent_frame([left, top, frame_w, frame_h], d.c.metrics.radius(22.) * s, rt);
}
