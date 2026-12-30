//! Compact controls for Preferences and the custom hotbar.
use super::*;
use crate::vanilla_hud::{HotbarStyle, draw_custom_hotbar};
use crate::{
    customization::Adjustment,
    details::Field,
    overlay_state::{
        ACCENT_THEMES, COLOR_SWATCHES, INTERFACE_SCALES, OverlayPrefs,
        SidebarLayout,
    },
};
const BAR: ModId = ModId::Hotbar;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Scale,
    Sidebar,
    SidebarStyle,
    Pref(PrefField),
    Color(ColorTarget),
    Number(SliderTarget),
}

impl Setting {
    pub(in crate::overlay_ui) fn reset(self, rt: &mut OverlayRuntime, now: f64) {
        match self {
            Self::Scale => return set_interface_scale(rt, 100, now),
            Self::Sidebar => rt.store.prefs.sidebar_layout = SidebarLayout::Auto,
            Self::SidebarStyle => rt.store.prefs.sidebar_categories = None,
            Self::Pref(f) => {
                if f.read(&rt.store.prefs) != f.read(&OverlayPrefs::default()) {
                    f.toggle(&mut rt.store.prefs);
                }
            }
            Self::Color(ColorTarget::Widget(id, field)) => {
                return ColorTarget::Widget(id, field).apply(
                    rt,
                    field.read(&ModConfig::default_for(id)),
                    now,
                );
            }
            Self::Color(t) => t.inherit(rt),
            Self::Number(t) => {
                return studio::act(
                    rt,
                    StudioAction::ResetSlider(t),
                    now,
                    &mut Default::default(),
                );
            }
        }
        rt.mark_changed(now);
    }
}

impl Studio {
    pub(crate) fn clear_controls(&mut self) {
        self.value_edit = None;
        self.label_edit = None;
        self.pixels.release();
        self.palette = None;
        self.card_drag = None;
        self.shortcuts = None;
        self.world=Default::default();
        self.effect=Default::default();
        self.press=None;
        self.viewer=Default::default();
    }
}

fn numeric(cfg: &ModConfig, t: SliderTarget) -> (i16, i16, i16, &'static str, i16) {
    match t {
        SliderTarget::Fine(f) => {
            let (min, _, max, unit) = f.spec();
            (cfg.val(f), min, max, unit, 1)
        }
        SliderTarget::BgOpacity => (cfg.style.bg_opacity as i16, 0, 90, "%", 1),
        SliderTarget::Adjust(Adjustment::Smooth) => (cfg.custom.smooth * 10, 0, 300, " ms", 10),
        _ => unreachable!("Only hotbar fields provide numeric editors"),
    }
}

pub(in crate::overlay_ui) fn input(
    rt: &mut OverlayRuntime,
    ui: &OverlayUiState,
    i: &OverlayInput<'_>,
) -> bool {
    if rt.mode != OverlayMode::Menu || rt.color_picker.is_some() || rt.capturing_keybind.is_some() {
        return false;
    }
    let owner = rt.active_mod_settings.unwrap_or(BAR);
    if rt.active_mod_settings.is_none() || rt.studio.value_edit.as_ref().is_some_and(|(t, _)| {
        if owner == BAR {
            !matches!(t, SliderTarget::Fine(_) | SliderTarget::BgOpacity | SliderTarget::Adjust(Adjustment::Smooth))
        } else {
            t.precision_range(owner).is_none()
        }
    }) {
        rt.studio.value_edit = None;
    }
    let under = || {
        ui.hits
            .iter()
            .rev()
            .filter(|h| h.contains(i.mouse_x, i.mouse_y))
    };
    if let Some((t, mut text)) = rt.studio.value_edit.take() {
        if i.escape_pressed
            || i.right_pressed
            || i.left_pressed
            || i.enter_pressed
            || i.backspace_pressed
            || i.ctrl_down
            || !i.typed_chars.is_empty()
            || i.paste_text.is_some()
        {
            rt.invalidate();
        }
        if i.escape_pressed {
            return true;
        }
        if i.left_pressed && under().next().is_some_and(|h|h.action == HitAction::ModalConsume) {
            rt.studio.value_edit=Some((t,text));
            return true;
        }
        if i.right_pressed {
            if let Some(key) = under().find_map(|h| match h.action {
                HitAction::SettingRow(setting) => Some(setting),
                HitAction::EditValue(target) => Some(Setting::Number(target)),
                _ => None,
            }) {
                key.reset(rt, i.now_secs);
            }
            return true;
        }
        if i.backspace_pressed {
            text.pop();
        }
        if i.ctrl_down && i.last_pressed_key == Some("KeyA") {
            text.clear();
        }
        let (current, lo, hi, step) = if let Some((lo, hi)) = t.precision_range(owner) {
            (values::current(rt,t).unwrap_or(lo), lo, hi, 1)
        } else {
            let (n,lo,hi,_,step) = numeric(rt.store.profile().get(BAR), t);
            (n,lo,hi,step)
        };
        let valid = |c:char| c.is_ascii_digit() || "+-*/().".contains(c);
        if let Some(s) = i.paste_text {
            let s = s.trim().trim_end_matches(['%', '°']).trim_end();
            if s.len() <= 64 && s.chars().all(|c| valid(c) || c.is_ascii_whitespace()) {
                let digits: String=s.chars().filter(|c|!c.is_ascii_whitespace()).collect();
                if text.len()+digits.len() <= 24 { text.push_str(&digits); }
            }
        }
        for &ch in i.typed_chars {
            if valid(ch) && text.len() < 24 { text.push(ch); }
        }
        if let Some(key @ ("ArrowUp"|"ArrowDown")) = i.last_pressed_key {
            let n = values::evaluate(&text,lo,hi,step).unwrap_or(current);
            let d = if key == "ArrowUp" {step} else {-step};
            text = (n + d * if i.shift_down {10} else {1}).clamp(lo,hi).to_string();
            rt.invalidate();
        }
        if i.enter_pressed || i.left_pressed {
            if let Some(n) = values::evaluate(&text,lo,hi,step) {
                let frac = (n-lo) as f32 / (hi-lo).max(1) as f32;
                actions::apply_slider_drag(rt, owner, t, 0., 1., frac, i.now_secs);
            } else if i.enter_pressed && !text.is_empty() {
                rt.studio.value_edit=Some((t,text));
                rt.push_toast("Check the calculation", i.now_secs);
                return true;
            }
            return !i.left_pressed;
        }
        rt.studio.value_edit = Some((t, text));
        return true;
    }
    if i.right_pressed {
        let target = under().find_map(|h| match h.action {
            HitAction::SettingRow(setting) => Some(setting),
            HitAction::EditValue(target) => Some(Setting::Number(target)),
            _ => None,
        });
        if let Some(setting) = target {
            setting.reset(rt, i.now_secs);
            return true;
        }
    }
    false
}

fn draw<'a, 'b>(
    c: &'a mut Canvas<'b>,
    ui: &'a mut OverlayUiState,
    rt: &OverlayRuntime,
    mouse: [f32; 2],
    s: f32,
) -> Draw<'a, 'b> {
    let accent = catalog::accent(rt);
    Draw {
        c,
        ui,
        mouse,
        s,
        accent,
        theme: Theme::new(rt),
        selected_level: None,
    }
}

impl Draw<'_, '_> {
    fn group(&mut self, [x, y, w, h]: [f32; 4], title: &str, icon: IconKind) {
        self.preference_surface([x,y,w,h]);
        self.icon(icon, x + 26., y + 18., 17., self.accent);
        self.typed(x + 43., y + 18., crate::overlay_ui::tokens::SECTION, w - 61., LabelRole::Section, title, WHITE);
        self.rect([x + 18., y + 34., w - 36., 1.], alpha(INK, 0.115));
    }
    pub(super) fn preference_surface(&mut self, [x,y,w,h]:[f32;4]){
        let edge = if self.c.light { BLACK } else { WHITE };
        let area = self.area([x, y, w, h]);
        if self.c.glass {
            let radius = self.c.metrics.radius(crate::overlay_ui::tokens::PANEL) * self.s;
            let light = self.c.light;
            let fill = alpha(self.theme.card, if light { 0.85 } else { 0.73 });
            let accent = self.accent;
            let s = self.s;
            self.c.push_solid(|d| {
                crate::overlay_ui::frost::pane(d, area, radius, fill, accent, light, 0.11);
                crate::overlay_ui::frost::glint(d, area[0] + radius, area[1],
                    area[2] * 0.42, 1.15, alpha(WHITE, 0.52));
                d.push_radial_fade(area[0] + 4. * s, area[1] + s, 112. * s, 36. * s, alpha(accent, 0.16));
            });
        } else {
            self.c.panel(area, crate::overlay_ui::tokens::PANEL * self.s, self.s, self.theme.card, alpha(edge, 0.085));
        }
    }
    fn line(&mut self, bounds: [f32; 4], index: usize, key: Setting, label: &str, max: f32) {
        self.line_with_state(bounds, index, key, label, max, None);
    }

    fn line_with_state(&mut self, [x, y, w, h]: [f32; 4], index: usize, key: Setting,
                       label: &str, max: f32, state: Option<f32>) {
        let hot = self.hit([x, y, w, h], HitAction::SettingRow(key));
        // Register the whole row before the reset icon so the icon captures clicks first.
        if let Setting::Pref(field) = key {
            self.hit([x, y, w, h], HitAction::TogglePref(field));
        }
        let level = self.ui.motion.row_hover(index, hot);
        let mid = y + h * 0.5;
        self.text(
            x + 18.,
            mid,
            16.4,
            max,
            true,
            label,
            match state {
                Some(t) => widgets::state_label(t, level),
                None => motion::mix(PAPER, WHITE, level),
            },
        );
        if hot {
            let at = x
                + 18.
                + self
                    .c
                    .measure(16.4 * self.s, true, true, label)
                    .min(max * self.s)
                    / self.s
                + 16.;
            let over = self.hit(
                [at - 12., mid - h.min(28.) * 0.5, 25., h.min(28.)],
                HitAction::ResetSetting(key),
            );
            self.icon(
                IconKind::Reset,
                at,
                mid,
                15.,
                if over { self.accent } else { GREY },
            );
        }
    }

    fn option_row(
        &mut self,
        rt: &OverlayRuntime,
        bounds: [f32; 4],
        idx: usize,
        f: PrefField,
        label: &str,
    ) {
        let [x, y, w, h] = bounds;
        let level = self.ui.motion.preference_switch(f, f.read(&rt.store.prefs));
        self.line_with_state(bounds, idx, Setting::Pref(f), label, w - 111., Some(level));
        let hover = self.ui.motion.controls[idx].unwrap_or_default();
        let center = [(x + w - 37.) * self.s, (y + h * 0.5) * self.s];
        widgets::switch(self.c, center, tokens::SWITCH * self.s, level, self.accent, hover);
    }

    fn colors(
        &mut self,
        rt: &OverlayRuntime,
        bounds: [f32; 4],
        idx: usize,
        target: ColorTarget,
        label: &str,
        colors: &[[u8; 3]],
    ) {
        let [x, y, w, h] = bounds;
        let mid = y + h * 0.5;
        let radius = if colors.len() == 5 { 11. } else { 9. };
        let step = if colors.len() == 5 { 36. } else { 30. };
        let right = x + w - 34.;
        let first = right - 12. - step * colors.len() as f32;
        let rgb = widgets::theme_rgb(rt, target);
        let effect = target == ColorTarget::Widget(BAR, ColorField::Effect);
        let chroma = effect && rt.store.profile().get(BAR).style.chroma;
        self.line(
            bounds,
            idx,
            Setting::Color(target),
            label,
            first - x - if effect { 129. } else { 70. },
        );
        if effect {
            let pos = [first - 72., mid - 13., 48., 26.];
            let hot = self.hit(pos, HitAction::ToggleChroma(BAR));
            self.panel(
                pos,
                7.,
                if chroma {
                    self.accent
                } else if hot {
                    HOVER
                } else {
                    BASE
                },
            );
            self.middle(pos, 12.5, "RGB", if chroma { BLACK } else { PAPER });
        }
        for (i, &col) in colors.iter().enumerate() {
            let cx = first + i as f32 * step;
            let act = match target {
                ColorTarget::Widget(id, f) => HitAction::PickColor(id, f, col),
                ColorTarget::Accent => HitAction::SetAccent(i),
                _ if i == 0 => HitAction::ResetSetting(Setting::Color(target)),
                _ => HitAction::SetThemeColor(target, col),
            };
            let hot = self.hit([cx - step * 0.5, mid - 17., step, 34.], act);
            let selected = col == rgb && !chroma;
            if selected || hot {
                self.circle(cx, mid, radius + 4., if selected { if self.c.light { BLACK } else { WHITE } } else { GREY });
                self.circle(cx, mid, radius + 2.2, BASE);
            }
            self.circle(cx, mid, radius + 0.9, alpha(WHITE, 0.22));
            self.circle(cx, mid, radius, rgb_u8(col, 1.));
            if selected {
                let s = self.s;
                self.c.push_solid(|d| crate::overlay_ui::frost::check(d, cx * s, mid * s,
                    radius * s, catalog::on_fill(rgb_u8(col, 1.))));
            }
        }
        self.rect(
            [right - step * 0.5 - 6., mid - 11., 1., 22.],
            alpha(WHITE, 0.13),
        );
        let hot = self.hit(
            [right - 17., mid - 17., 34., 34.],
            HitAction::OpenColor(target),
        );
        let custom = !colors.contains(&rgb) && !chroma;
        if custom || hot {
            self.circle(right, mid, radius + 4., if custom { WHITE } else { GREY });
        }
        let fill = if custom { rgb_u8(rgb, 1.) } else { HOVER };
        self.circle(right, mid, radius + 2., BASE);
        self.circle(right, mid, radius + 1., fill);
        let ink = menu::bar_ink(fill, WHITE);
        self.rect([right - 5., mid - 0.8, 10., 1.6], ink);
        self.rect([right - 0.8, mid - 5., 1.6, 10.], ink);
    }
}
pub(in crate::overlay_ui) fn preferences(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    rt: &OverlayRuntime,
    [x, y, w]: [f32; 3],
    mouse: [f32; 2],
    s: f32,
) -> f32 {
    let mut d = draw(c, ui, rt, mouse, s);
    let (x, y, w) = (x / s, y / s, w / s);
    let col = (w - 18.) * 0.5;
    let rx = x + col + 18.;
    let start = y + 34.;
    d.group([x, y, col, 265.], "Interface", IconKind::Gear);
    d.group([rx, y, col, 265.], "Theme", IconKind::Sun);
    let reset = [rx + col - 124., y + 5., 114., 26.];
    let copy = [reset[0] - 61., y + 5., 56., 26.];
    let over_copy = d.hit(copy, HitAction::CopyPalette);
    d.middle(copy, 13., "Copy", if over_copy { d.accent } else { PAPER });
    let over = d.hit(reset, HitAction::ResetMenuColors);
    if over {
        d.panel(reset, 7., motion::mix(d.theme.card, d.accent, 0.12));
    }
    d.icon(IconKind::Reset, reset[0] + 14., y + 18., 14., d.accent);
    d.text(
        reset[0] + 28.,
        y + 18.,
        13.,
        82.,
        true,
        "Reset colors",
        d.accent,
    );
    d.group([x, y + 283., col, 175.], "HUD & camera", IconKind::Layout);
    let title = if rt.ram.is_some() { "Menu & memory" } else { "Text & motion" };
    d.group([rx, y + 283., col, 175.], title, IconKind::Gauge);
    let wide = rt.store.prefs.wide_sidebar();
    let scale_label_h = if wide { 48. } else { 60. };
    d.line(
        [x, start, col, scale_label_h],
        0,
        Setting::Scale,
        "GUI scale",
        col - 315.,
    );
    let segment_h = 34.;
    let rail = [x + col - 298., start + (scale_label_h - segment_h) * 0.5, 281., segment_h];
    d.hit(rail, HitAction::SettingRow(Setting::Scale));
    let active = INTERFACE_SCALES.iter()
        .position(|v| *v == rt.store.prefs.interface_scale)
        .unwrap_or(2);
    let selected = d.ui.motion.scale_position(active);
    d.preferences_tabs(rail, selected, active, &INTERFACE_SCALES.map(scale_label),
        |i| HitAction::SetInterfaceScale(INTERFACE_SCALES[i]));
    let sy = start + scale_label_h;
    let sidebar_h = if wide { 46. } else { 62. };
    d.line(
        [x, sy, col, sidebar_h],
        1,
        Setting::Sidebar,
        "Sidebar",
        col - 333.,
    );
    let pos = x + col - 298.;
    let segment_top = sy + (sidebar_h - segment_h) * 0.5;
    let layouts = [SidebarLayout::Auto, SidebarLayout::Wide, SidebarLayout::Compact, SidebarLayout::Icons];
    let active = rt.store.prefs.sidebar_layout as usize;
    let selected = d.ui.motion.sidebar_position(active);
    d.preferences_tabs([pos, segment_top, 281., segment_h], selected, active,
        &["Auto", "Wide", "Compact", "Icons"], |i| HitAction::SetSidebar(layouts[i]));
    // Keep sidebar options directly below the layout selector.
    let mut first = sy + sidebar_h;
    if wide {
        let bounds = [x, first, col, sidebar_h];
        d.line(bounds, 18, Setting::SidebarStyle, "Sidebar style", col - 333.);
        let categories = rt.store.prefs.categories_in_sidebar();
        let active = usize::from(categories);
        let selected = d.ui.motion.detail(crate::overlay_ui::detail::Part::Selection(731), active as f32, 0.19);
        d.preferences_tabs([pos, first + (sidebar_h-segment_h)*0.5, 281., segment_h], selected, active,
            &["Mods", "Categories"], |i| HitAction::SetSidebarCategories(i == 1));
        first += sidebar_h;
    }
    let half = col * 0.5;
    d.option_row(rt,[x,first,half,y+222.-first],16,PrefField::SidebarSearch,"Sidebar search");
    d.option_row(rt,[x+half,first,half,y+222.-first],17,PrefField::PrivateMode,"Private mode");
    let rule = alpha(if d.c.light { BLACK } else { WHITE }, 0.085);
    d.rect([x + 18., y + 222., col - 36., 1.], rule);
    for (i, (name, value, action)) in [
        ("Density", match rt.store.prefs.menu_density { -1 => "Compact", 1 => "Roomy", _ => "Normal" }, HitAction::CycleDensity),
        ("Corners", match rt.store.prefs.menu_corners { -1 => "Sharp", 1 => "Soft", _ => "Classic" }, HitAction::CycleCorners),
    ].into_iter().enumerate() {
        let left = x + i as f32 * half;
        d.text(left + 18., y + 241., 14., half - 125., true, name, PAPER);
        let cell = [left + half - 104., y + 226., 88., 30.];
        let hot = d.hit(cell, action);
        let hover = d.ui.motion.over(crate::overlay_ui::detail::Part::Metric(i), hot);
        d.panel(cell, 8., motion::mix(d.theme.card, d.accent, 0.13 + 0.11 * hover));
        let ink = if d.c.light { BLACK } else { WHITE };
        d.middle([cell[0], cell[1], cell[2] - 15., cell[3]], 13., value, ink);
        let pos = if i == 0 { rt.store.prefs.menu_density } else { rt.store.prefs.menu_corners };
        for j in -1..=1 {
            let cy = cell[1] + 15. + 5. * j as f32;
            d.circle(cell[0] + cell[2] - 11., cy, 1.45, alpha(ink, if j == pos { 1. } else { 0.26 }));
        }
    }
    // A preset sets all four rows. Subsequent swatch edits override just one.
    use crate::menus::TitleTheme;
    let palette = rt.store.prefs.menu_palette;
    let base = palette.unwrap_or(rt.launcher_theme).launcher_colors();
    let track = [rx + 16., start + 9., col - 32., 38.];
    d.panel(track, 10., BLACK);
    let cell_w = track[2] / 4.;
    let palettes = [
        (None, "Launcher"),
        (Some(TitleTheme::Violet), if rt.store.prefs.private_mode { "Violet" } else { "VALKYRIA" }),
        (Some(TitleTheme::Black), "Black"),
        (Some(TitleTheme::Light), "Light"),
    ];
    let selected = palettes.iter().position(|(value, _)| *value == palette).unwrap_or_default();
    let position = d.ui.motion.palette_position(selected);
    let following = rt.store.prefs.launcher_colors == 15;
    let (selected_fill, selected_ink) = d.selection_colors();
    if following {
        d.selected_tab([track[0] + position * cell_w, track[1], cell_w, track[3]], track, selected_fill);
    }
    for (i, (value, label)) in palettes.into_iter().enumerate() {
        let left = track[0] + cell_w * i as f32;
        let cell = [left, track[1], cell_w, track[3]];
        let hot = d.tab_hit(cell, HitAction::SetMenuPalette(value));
        let active = following && palette == value;
        if hot && !active {
            d.selected_tab(cell,track,alpha(d.accent,0.09));
        }
        let preview = value.unwrap_or(rt.launcher_theme);
        let label_size = 13.5 * s;
        let label_w = d.c.measure(label_size, true, true, label).min((cell_w - 32.) * s);
        let cx = left + (cell_w - label_w / s - 8.) * 0.5;
        let cy = cell[1] + cell[3]*0.5;
        d.circle(cx, cy, 6.7, preview.colors().accent);
        d.circle(cx, cy, 5.3, alpha(preview.glass_style().fill, 1.));
        let light = d.c.light;
        d.c.light = light && !active;
        d.typed(cx + 13., cy, 13.5, label_w / s, if active {LabelRole::Selected} else {LabelRole::Label}, label,
            if active { selected_ink } else if hot { WHITE } else { GREY });
        d.c.light = light;
    }
    let mut accents = ACCENT_THEMES.map(|v| v.0);
    accents[0] = base.accent;
    for (i, (target, colors)) in [
        (ColorTarget::Accent, accents),
        (
            ColorTarget::MenuBackground,
            [
                base.background,
                [12, 21, 42],
                [30, 16, 45],
                [8, 33, 30],
                [42, 18, 26],
            ],
        ),
        (
            ColorTarget::CardBackground,
            [
                base.card,
                [28, 44, 74],
                [51, 34, 72],
                [19, 55, 50],
                [68, 33, 44],
            ],
        ),
        (
            ColorTarget::Sidebar,
            [
                base.sidebar,
                [13, 25, 48],
                [38, 27, 64],
                [9, 44, 40],
                [56, 25, 38],
            ],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        d.colors(
            rt,
            [rx, start + 50. + 44. * i as f32, col, 44.],
            4 + i,
            target,
            target.label(),
            &colors,
        );
    }
    let shortcut = pretty_key_name(&rt.store.bindings().open_menu);
    let editor = if rt.store.bindings().open_menu.is_empty() {
        "Open HUD editor first".to_owned()
    } else {
        format!("Open editor with {shortcut}")
    };
    let row_h = 141. / 4.;
    for (i, (idx, f, label)) in [
        (8, PrefField::StartInEditor, editor.as_str()),
        (9, PrefField::Snapping, "Snap widgets while dragging"),
        (19, PrefField::ShareTabBadge, "Share badge & outfit"),
    ].into_iter().enumerate() {
        d.option_row(rt, [x, y + 317. + i as f32 * row_h, col, row_h], idx, f, label);
    }
    let sound_y = y+317.+3.5*row_h;
    let active = rt.store.prefs.interface_sound.min(2) as usize;
    let sound_w = 210.;
    d.text(x+18., sound_y, 16., col-sound_w-42., true, "Menu sounds", PAPER);
    d.preferences_tabs([x+col-sound_w-16.,sound_y-14.,sound_w,28.],active as f32,active,
        &["Off","Soft","Full"],|i| HitAction::SetInterfaceSound(i as u8));
    for (i, (field, label, hint)) in [
        (PrefField::OverlayPixelText, "Pixel menu text", "HUD widgets keep their own fonts"),
        (PrefField::ReduceMotion, "Reduce motion", "Skip menu and control transitions"),
    ].into_iter().enumerate() {
        if rt.ram.is_some() {
            d.option_row(rt, [rx, y + 317. + i as f32 * 47., col, 47.], 11 + i, field, label);
            continue;
        }
        let row = y + 317. + i as f32 * 70.;
        let bounds = [rx, row, col, 70.];
        let hot = d.hit(bounds, HitAction::SettingRow(Setting::Pref(field)));
        let hover = d.ui.motion.row_hover(11 + i, hot);
        let level = d.ui.motion.preference_switch(field, field.read(&rt.store.prefs));
        d.text(rx + 18., row + 24., 16.4, col - 110., true, label, widgets::state_label(level, hover));
        d.text(rx + 18., row + 46., 13.5, col - 110., false, hint, GREY);
        d.hit(bounds, HitAction::TogglePref(field));
        d.switch(rx + col - 56., row + 35., tokens::SWITCH, level, hot);
    }
    if let Some(editor) = &rt.ram {
        let cy = y + 434.5;
        let right = rx + col - 18.;
        let left = right - 244.;
        let editing = editor.draft.is_some();
        let value = editor.draft.as_ref().unwrap_or(&editor.current);
        let field = [left,cy-16.,104.,32.];
        let hot = d.hit(field, HitAction::RamEdit);
        let ink = if d.c.light { [0.68,0.12,0.18,1.] } else { BAD };
        let edge = if editor.error.is_some() { ink } else if hot || editing { d.accent } else { alpha(GREY,0.4) };
        let label_y = if editor.error.is_some() { cy - 9. } else { cy };
        d.text(rx+18.,label_y,16.4,left-rx-26.,true,"Game RAM limit",PAPER);
        if let Some(msg) = &editor.error {
            d.text(rx+18.,cy+10.,12.5,left-rx-25.,false,msg,ink);
        }
        d.panel(field,8.,BLACK);
        let [fx,fy,fw,fh] = d.area(field);
        let radius = d.c.metrics.radius(8.) * s;
        d.c.push_solid(|q| q.push_rounded_border(fx,fy,fw,fh,radius,false,edge));
        if editing && editor.selected && !value.is_empty() {
            d.panel([left+6.,cy-11.,65.,22.],4.,alpha(d.accent,0.25));
        }
        let shown = if value.is_empty() && !editing { "Auto" } else { value.as_str() };
        let len = d.typed(left+10.,cy,14.,58.,LabelRole::Value,shown,if value.is_empty() { GREY } else { WHITE });
        if editing && (!editor.selected || value.is_empty()) {
            d.rect([left+11.+len,cy-8.,1.3,16.],d.accent);
        }
        d.middle([left+72.,cy-16.,27.,32.],12.5,"GB",GREY);
        d.button([left+111.,cy-16.,61.,32.],"Auto",HitAction::RamAuto);
        let apply = [right-65.,cy-16.,65.,32.];
        let hot = editing && d.hit(apply,HitAction::RamApply);
        let fill = if editing { motion::mix(d.theme.card,d.accent,if hot {0.35} else {0.22}) } else { PLATE };
        d.panel(apply,8.,fill);
        d.middle(apply,14.,"Apply",if editing { d.accent } else { GREY });
    }
    458. * s
}

impl Draw<'_, '_> {
    fn number(
        &mut self,
        rt: &OverlayRuntime,
        bounds: [f32; 4],
        idx: usize,
        label: &str,
        target: SliderTarget,
    ) {
        let [x, y, w, h] = bounds;
        let (v, min, max, unit, _) = numeric(rt.store.profile().get(BAR), target);
        let mid = y + h * 0.5;
        let b = x + w - 113.;
        let a = x + w * 0.43;
        self.line(bounds, idx, Setting::Number(target), label, a - x - 50.);
        let hot = self.hit(
            [a - 8., mid - 19., b - a + 16., 38.],
            HitAction::DragSlider(BAR, target, a * self.s, b * self.s),
        );
        let end = a + (b - a) * ((v - min) as f32 / (max - min) as f32).clamp(0., 1.);
        self.panel([a, mid - 2., b - a, 4.], 2., TRACK);
        if end > a {
            self.panel([a, mid - 2., end - a, 4.], 2., self.accent);
        }
        let hover = self.ui.motion.over(detail::Part::Slider(idx), hot);
        let grip = self.ui.motion.over(detail::Part::Grip(idx), rt.dragging_slider == Some((BAR, target)));
        let ink = widgets::detail_ink(self.accent);
        self.c.push_solid(|d| widgets::slider_thumb(d, [end*self.s, mid*self.s], self.s, ink, hover.max(grip), grip));
        let box_ = [b + 18., mid - 16., 77., 32.];
        let hover = self.hit(box_, HitAction::EditValue(target));
        let edit = rt.studio.value_edit.as_ref().filter(|(t, _)| *t == target);
        if edit.is_some() {
            self.panel([box_[0] - 1.5, box_[1] - 1.5, 80., 35.], 9., self.accent);
        }
        self.panel(box_, 8., if hover { HOVER } else { BASE });
        let text = match edit {
            Some((_, text)) if text.is_empty() => format!("{min}–{max}"),
            Some((_, text)) => format!("{text}|"),
            None => format!("{v}{unit}"),
        };
        let font = (14. * (68.*self.s / self.c.measure(14.*self.s, true, true, &text).max(1.)).min(1.)).max(9.);
        let shown = if edit.is_some() && text.len()>11 { &text[text.len()-11..] } else { &text };
        self.middle(box_, font, shown, if edit.is_some() { self.accent } else { PAPER });
    }
}

pub(in crate::overlay_ui) fn hotbar(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    rt: &OverlayRuntime,
    tel: &OverlayTelemetry,
    [x, y, w]: [f32; 3],
    mouse: [f32; 2],
    s: f32,
) -> f32 {
    let mut d = draw(c, ui, rt, mouse, s);
    let (x, y, w) = (x / s, y / s, w / s);
    let cfg = rt.store.profile().get(BAR);
    let col = (w - 18.) * 0.5;
    let rx = x + col + 18.;
    let rh = 62.;
    let top = y + 34.;
    let section = 34. + 4. * rh;
    d.group([x, y, col, section], "Appearance", IconKind::Sun);
    d.group([rx, y, col, section], "Layout", IconKind::Layout);
    for (i, (field, label)) in [
        (ColorField::Effect, "Selected slot"),
        (ColorField::Background, "Background"),
        (ColorField::Edge, "Slot border"),
    ]
    .into_iter()
    .enumerate()
    {
        d.colors(
            rt,
            [x, top + rh * i as f32, col, rh],
            i,
            ColorTarget::Widget(BAR, field),
            label,
            &COLOR_SWATCHES,
        );
    }
    d.number(
        rt,
        [x, top + rh * 3., col, rh],
        3,
        "Opacity",
        SliderTarget::BgOpacity,
    );
    for (i, (f, name)) in [
        (Field::SlotSize, "Slot size"),
        (Field::SlotGap, "Slot spacing"),
        (Field::Border, "Border width"),
    ]
    .into_iter()
    .enumerate()
    {
        d.number(
            rt,
            [rx, top + rh * i as f32, col, rh],
            4 + i,
            name,
            SliderTarget::Fine(f),
        );
    }
    d.number(
        rt,
        [rx, top + rh * 3., col, rh],
        7,
        "Animation",
        SliderTarget::Adjust(Adjustment::Smooth),
    );
    let sy = y + section + 18.;
    d.group([x, sy, w, 206.], "Hotbar", IconKind::Grid);
    let center = sy + 110.;
    let gap = cfg.val(Field::SlotGap);
    let size = cfg.val(Field::SlotSize);
    let scale = 2.4 * size as f32 * 0.01;
    let step = scale * (20 + gap) as f32;
    let left = x + w * 0.5 - 4. * step - 10. * scale;
    let selected =
        d.ui.motion
            .sample_selection(rt.studio.sample_slot, cfg.custom.smooth as f32 * 0.01);
    let [r, g, b] = cfg.style.bg_color;
    let [cr, cg, cb, _] = cfg.effect_rgba(tel.elapsed_secs);
    let style = HotbarStyle {
        background: [
            r,
            g,
            b,
            (cfg.style.bg_opacity.min(90) as f32 * 2.55).round() as u8,
        ],
        size: size as u8,
        gap: gap as u8,
        edge: cfg.style.edge_color,
        border: cfg.val(Field::Border) as u8,
        selector: (selected * 100.).round() as u16,
        accent: [cr, cg, cb].map(|c| (c * 255.).round() as u8),
    };
    d.c.push_solid(|list| {
        draw_custom_hotbar(list, style, left * s, (center - 11. * scale) * s, scale * s)
    });
    for i in 0..9 {
        let rect = [
            left + i as f32 * step,
            center - 11. * scale,
            20. * scale,
            22. * scale,
        ];
        let hot = d.hit(rect, HitAction::TrySlot(i));
        if hot {
            d.rect(rect, alpha(WHITE, 0.10));
        }
        let mut ink = if i == rt.studio.sample_slot {
            WHITE
        } else {
            GREY
        };
        if cfg.style.bg_opacity > 55 && r as u16 + g as u16 + b as u16 > 490 {
            ink = BLACK;
        }
        if let Some(slot) = tel.preview_slots.get(i as usize).filter(|slot| slot.uv.is_some() && !slot.is_empty()) {
            let item_scale = scale * s;
            crate::screens::draw_single_item_with_glint(
                &mut d.c.batches,
                ((rect[0] + 2. * scale) / scale).round() as i32,
                ((center - 8. * scale) / scale).round() as i32,
                slot, item_scale,
            );
        } else {
            d.middle(rect, 7.4 * scale, &(i + 1).to_string(), ink);
        }
    }
    d.middle(
        [x, sy + 157., w, 30.],
        13.5,
        "Select a slot",
        GREY,
    );
    d.text(
        x + 2.,
        sy + 224.,
        13.,
        w - 8.,
        false,
        "Click a value to type   ·   Right-click a setting to reset it",
        GREY,
    );
    (section + 254.) * s
}
