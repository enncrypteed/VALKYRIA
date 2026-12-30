use super::canvas::Canvas;
use super::icons::{IconKind, draw_icon};
use super::motion::alpha;
use super::{
    ColorField, DARK_INK, HitAction, HitRegion, INK, INK_2, INK_3, OverlayActionOutput,
    OverlayInput, OverlayUiState, WARN, WHITE,
};
use crate::overlay_state::{ModConfig, ModId, OverlayProfile, OverlayRuntime, rgb_u8};
use crate::quad::UiDrawList;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorTarget {
    Widget(ModId, ColorField),
    Accent,
    MenuBackground,
    CardBackground,
    Sidebar,
}

impl ColorField {
    pub(super) fn read(self, cfg: &ModConfig) -> [u8; 3] {
        match self {
            ColorField::Gradient => cfg.style.gradient_end.unwrap_or(cfg.style.bg_color),
            ColorField::Edge => cfg.style.edge_color,
            ColorField::Fill => cfg.effects.fill_color,
            ColorField::OutlineEnd => cfg.effects.outline_end,
            ColorField::Effect => cfg.effects.color,
            ColorField::TextColor => cfg.style.text_color,
            ColorField::PrefixColor => cfg.style.prefix_color.unwrap_or(cfg.style.text_color),
            ColorField::SuffixColor => cfg.style.suffix_color.unwrap_or(cfg.style.text_color),
            ColorField::PressColor => cfg.keystrokes.press_color,
            ColorField::Background => cfg.style.bg_color,
            ColorField::CrosshairColor => cfg.reticle.color,
        }
    }
}

impl ColorTarget {
    fn link(self) -> u8 {
        match self {
            Self::Accent => 1,
            Self::MenuBackground => 2,
            Self::CardBackground => 4,
            Self::Sidebar => 8,
            Self::Widget(..) => 0,
        }
    }

    pub(super) fn inherit(self, rt: &mut OverlayRuntime) {
        rt.store.prefs.launcher_colors |= self.link();
        rt.store.prefs.sync_launcher_colors(rt.launcher_theme);
    }

    pub(super) fn unlink(self, rt: &mut OverlayRuntime) {
        rt.store.prefs.launcher_colors &= !self.link();
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Widget(_, ColorField::Gradient) => "Gradient end",
            Self::Widget(_, ColorField::Edge) => "Outline color",
            Self::Widget(_, ColorField::Fill) => "Fill color",
            Self::Widget(_, ColorField::OutlineEnd) => "Bottom color",
            Self::Widget(_, ColorField::Effect) => "Effect color",
            Self::Widget(_, ColorField::TextColor) => "Text color",
            Self::Widget(_, ColorField::PrefixColor) => "Prefix color",
            Self::Widget(_, ColorField::SuffixColor) => "Suffix color",
            Self::Widget(_, ColorField::PressColor) => "Pressed key color",
            Self::Widget(_, ColorField::Background) => "Background color",
            Self::Widget(_, ColorField::CrosshairColor) => "Crosshair color",
            Self::Accent => "Accent color",
            Self::MenuBackground => "Menu background",
            Self::CardBackground => "Mod cards",
            Self::Sidebar => "Sidebar",
        }
    }

    pub(super) fn current(self, rt: &OverlayRuntime) -> [u8; 3] {
        let (id, field) = match self {
            Self::Accent
                if rt.store.prefs.accent_idx == 0 && rt.store.prefs.custom_accent.is_none() =>
            {
                return super::catalog::DEFAULT_ACCENT;
            }
            Self::Accent => return rt.store.accent_rgb(),
            Self::MenuBackground => return rt.store.prefs.menu_background,
            Self::CardBackground => return rt.store.prefs.card_background,
            Self::Sidebar => return rt.store.prefs.sidebar_background,
            Self::Widget(id, field) => (id, field),
        };
        field.read(rt.store.profile().get(id))
    }

    fn update_widget(self, profile: &mut OverlayProfile, rgb: [u8; 3]) {
        if let Self::Widget(id, field) = self {
            Self::set_field(profile.get_mut(id), field, rgb);
        }
    }

    fn set_field(cfg: &mut ModConfig, field: ColorField, rgb: [u8; 3]) {
        match field {
            ColorField::Effect => {
                cfg.effects.color = rgb;
                cfg.style.chroma = false;
            }
            ColorField::PrefixColor => cfg.style.prefix_color = Some(rgb),
            ColorField::SuffixColor => cfg.style.suffix_color = Some(rgb),
            ColorField::TextColor => {
                cfg.style.text_color = rgb;
                cfg.style.chroma = false;
            }
            ColorField::CrosshairColor => {
                cfg.reticle.color = rgb;
                cfg.style.chroma = false;
            }
            ColorField::Fill => cfg.effects.fill_color = rgb,
            ColorField::OutlineEnd => cfg.effects.outline_end = rgb,
            ColorField::PressColor => cfg.keystrokes.press_color = rgb,
            ColorField::Gradient => {
                cfg.style.gradient_end = Some(rgb);
                cfg.style.show_bg = true;
            }
            ColorField::Edge => cfg.style.edge_color = rgb,
            ColorField::Background => cfg.style.bg_color = rgb,
        }
    }

    pub(super) fn apply(self, rt: &mut OverlayRuntime, rgb: [u8; 3], now: f64) {
        self.unlink(rt);
        match self {
            Self::Accent => rt.store.prefs.custom_accent = Some(rgb),
            Self::MenuBackground => rt.store.prefs.menu_background = rgb,
            Self::CardBackground => rt.store.prefs.card_background = rgb,
            Self::Sidebar => rt.store.prefs.sidebar_background = rgb,
            Self::Widget(id, field) if rt.mode == crate::overlay_state::OverlayMode::HudEditor => {
                let targets = super::hud_edit::targets(rt, id);
                for target in targets {
                    if field != ColorField::PressColor || target == id {
                        Self::set_field(rt.store.profile_mut().get_mut(target), field, rgb);
                    }
                }
            }
            Self::Widget(..) => self.update_widget(rt.store.profile_mut(), rgb),
        }
        rt.mark_changed(now);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerControl {
    Area,
    Hue,
    Swatch([u8; 3]),
    Channel(usize),
    Hex,
    Copy,
    Cancel,
    Apply,
    Original,
}

#[derive(Clone, Debug)]
pub struct ColorPicker {
    pub(super) anchor:Option<[f32;4]>,
    target: ColorTarget,
    original: [u8; 3],
    rgb: [u8; 3],
    hsv: [f32; 3],
    hex: String,
    typing: bool,
    select_all: bool,
    drag: Option<PickerControl>,
    copied_until: f64,
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("{r:02X}{g:02X}{b:02X}")
}

type Palette = [[u8; 3]; 4];

fn palette(rt: &OverlayRuntime) -> Palette {
    use ColorTarget::*;
    [Accent, MenuBackground, CardBackground, Sidebar].map(|target| target.current(rt))
}

fn apply_palette(rt: &mut OverlayRuntime, [accent, background, card, sidebar]: Palette, now: f64) {
    let prefs = &mut rt.store.prefs;
    prefs.launcher_colors = 0;
    prefs.custom_accent = Some(accent);
    prefs.menu_background = background;
    prefs.card_background = card;
    prefs.sidebar_background = sidebar;
    rt.mark_changed(now);
}

pub(super) fn slot(rt: &mut OverlayRuntime, index: usize, replace: bool, now: f64) {
    let Some(&saved) = rt.store.prefs.saved_palettes.get(index) else {
        return;
    };
    if let Some(colors) = saved.filter(|_| !replace) {
        apply_palette(rt, colors, now);
        rt.push_toast("Palette applied. Shift-click a slot to replace it.", now);
    } else {
        rt.store.prefs.saved_palettes[index] = Some(palette(rt));
        rt.mark_changed(now);
        rt.push_toast(
            "Palette saved. Click to apply or Shift-click to replace.",
            now,
        );
    }
}

pub(super) fn palette_code(rt: &OverlayRuntime) -> String {
    format!("VALK-COLORS-1-{}", palette(rt).map(hex).join(""))
}

pub(super) fn paste_palette(rt: &mut OverlayRuntime, code: &str, now: f64) {
    if code.len() != 24 || !code.bytes().all(|b| b.is_ascii_hexdigit()) {
        rt.push_toast("Invalid palette code", now);
        return;
    }
    let colors = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let start = 6 * i + 2 * j;
            u8::from_str_radix(&code[start..start + 2], 16).expect("two validated hex digits")
        })
    });
    apply_palette(rt, colors, now);
    rt.push_toast("Palette applied. Click an empty slot to save.", now);
}

pub fn to_hsv(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|x| x as f32 / 255.);
    let v = r.max(g).max(b);
    let delta = v - r.min(g).min(b);
    if delta == 0. {
        return [0., 0., v];
    }
    let h = if v == r {
        (g - b) / delta
    } else if v == g {
        2. + (b - r) / delta
    } else {
        4. + (r - g) / delta
    };
    [h.rem_euclid(6.) / 6., delta / v, v]
}

pub fn hsv_rgb([h, s, v]: [f32; 3]) -> [f32; 4] {
    let hue = h.rem_euclid(1.) * 6.;
    let c = v * s;
    let x = c * (1. - (hue % 2. - 1.).abs());
    let m = v - c;
    let (r, g, b) = match hue as u8 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    [r + m, g + m, b + m, 1.]
}

impl ColorPicker {
    pub(super) fn previews_grid(&self) -> bool {
        matches!(
            self.target,
            ColorTarget::MenuBackground | ColorTarget::CardBackground
        )
    }

    pub(super) fn preview_rgb(&self, target: ColorTarget) -> Option<[u8; 3]> {
        (self.target == target).then_some(self.rgb)
    }

    pub(super) fn preview_config(&self, id: ModId, cfg: &ModConfig) -> Option<ModConfig> {
        let ColorTarget::Widget(target, field) = self.target else {
            return None;
        };
        if target != id {
            return None;
        }
        let mut sample = cfg.clone();
        ColorTarget::set_field(&mut sample, field, self.rgb);
        Some(sample)
    }

    pub(super) fn preview(&self, profile: &mut OverlayProfile, rt: &OverlayRuntime) {
        if let ColorTarget::Widget(id, field) = self.target {
            for target in super::hud_edit::targets(rt, id) {
                if field != ColorField::PressColor || target == id {
                    ColorTarget::set_field(profile.get_mut(target), field, self.rgb);
                }
            }
        }
    }
    pub(super) fn preview_key(&self) -> bool {
        self.target == ColorTarget::Widget(ModId::Keystrokes, ColorField::PressColor)
    }

    pub(super) fn new(rt: &OverlayRuntime, target: ColorTarget) -> Self {
        let rgb = target.current(rt);
        Self {
            target,
            anchor:None,
            original: rgb,
            rgb,
            hsv: to_hsv(rgb),
            hex: hex(rgb),
            typing: false,
            select_all: false,
            drag: None,
            copied_until: 0.,
        }
    }

    fn set(&mut self, rgb: [u8; 3]) {
        self.rgb = rgb;
        let previous_hue = self.hsv[0];
        self.hsv = to_hsv(rgb);
        if self.hsv[1] == 0. {
            self.hsv[0] = previous_hue;
        }
        self.hex = hex(rgb);
    }

    fn track(&mut self, hit: &HitRegion, inp: &OverlayInput<'_>) {
        let x = ((inp.mouse_x - hit.x) / hit.w).clamp(0., 1.);
        let y = ((inp.mouse_y - hit.y) / hit.h).clamp(0., 1.);
        match self.drag {
            Some(PickerControl::Area) => {
                self.hsv[1] = x;
                self.hsv[2] = 1. - y;
            }
            Some(PickerControl::Hue) => self.hsv[0] = x,
            Some(PickerControl::Channel(i)) => {
                let mut rgb = self.rgb;
                rgb[i] = (255. * x).round() as u8;
                self.set(rgb);
                return;
            }
            _ => return,
        }
        let [r, g, b, _] = hsv_rgb(self.hsv);
        self.rgb = [r, g, b].map(|v| (255. * v).round() as u8);
        self.hex = hex(self.rgb);
    }
}

pub(super) fn input(
    rt: &mut OverlayRuntime,
    ui: &OverlayUiState,
    inp: &OverlayInput<'_>,
) -> OverlayActionOutput {
    use PickerControl::*;
    let mut out = OverlayActionOutput::default();
    let mut p = rt.color_picker.take().unwrap();
    let hit = ui
        .hits
        .iter()
        .rev()
        .find(|r| r.contains(inp.mouse_x, inp.mouse_y));
    let action = if inp.left_pressed {
        hit.and_then(|r| {
            if let HitAction::Picker(a) = r.action {
                Some(a)
            } else {
                None
            }
        })
    } else {
        None
    };
    let outside=inp.left_pressed && ui.picker_bounds.is_some_and(|[x,y,w,h]|
        !(x..=x+w).contains(&inp.mouse_x)||!(y..=y+h).contains(&inp.mouse_y));
    if outside || inp.escape_pressed || action == Some(Cancel) {
        rt.invalidate();
        return out;
    }
    if inp.left_pressed
        || inp.paste_text.is_some()
        || !inp.typed_chars.is_empty()
        || inp.backspace_pressed
    {
        p.copied_until = 0.;
    }
    if inp.left_pressed {
        p.typing = action == Some(Hex);
        p.select_all = p.typing;
        p.drag = None;
        match action {
            Some(Area | Hue | Channel(_)) => p.drag = action,
            Some(Original) => p.set(p.original),
            Some(Swatch(rgb)) => p.set(rgb),
            Some(Copy) if p.hex.len() == 6 => {
                out.copy_to_clipboard = Some(format!("#{}", hex(p.rgb)));
                p.copied_until = inp.now_secs + 1.2;
            }
            _ => {}
        }
    }
    if let Some(ctrl) = p.drag {
        if (inp.left_pressed || inp.left_down || inp.left_released)
            && let Some(r) = ui
                .hits
                .iter()
                .find(|r| matches!(r.action,HitAction::Picker(a) if a==ctrl))
        {
            p.track(r, inp);
        }
        if inp.left_released || !inp.left_down {
            p.drag = None;
        }
    }
    if let Some(t) = inp.paste_text {
        let v = t.trim().trim_start_matches('#');
        if v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()) {
            p.hex = v.to_ascii_uppercase();
            p.typing = true;
            p.select_all = true;
        }
    } else if p.typing {
        if inp.ctrl_down && inp.last_pressed_key == Some("KeyA") {
            p.select_all = true;
        }
        if inp.backspace_pressed {
            if p.select_all {
                p.hex.clear();
            } else {
                p.hex.pop();
            }
            p.select_all = false;
        }
        if !inp.ctrl_down {
            for ch in inp.typed_chars.iter().filter(|c| c.is_ascii_hexdigit()) {
                if p.select_all {
                    p.hex.clear();
                    p.select_all = false;
                }
                if p.hex.len() < 6 {
                    p.hex.push(ch.to_ascii_uppercase());
                }
            }
        }
    }
    if p.hex.len() == 6
        && let Ok(v) = u32::from_str_radix(&p.hex, 16)
    {
        let [_, r, g, b] = v.to_be_bytes();
        if p.rgb != [r, g, b] {
            p.set([r, g, b]);
        }
        if inp.enter_pressed || action == Some(Apply) {
            p.target.apply(rt, p.rgb, inp.now_secs);
            return out;
        }
    }
    if inp.left_pressed
        || inp.left_down
        || inp.left_released
        || inp.paste_text.is_some()
        || !inp.typed_chars.is_empty()
        || inp.backspace_pressed
    {
        rt.invalidate();
    }
    rt.color_picker = Some(p);
    out
}

pub(super) fn quick_colors(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    id: ModId,
    cfg: &ModConfig,
    [x, y, available]: [f32; 3],
    dp: f32,
    [mx, my]: [f32; 2],
    accent: [f32; 4],
) {
    let count = if id == ModId::Keystrokes { 3 } else { 2 };
    let gap = 6. * dp;
    let width = (available + gap) / count as f32 - gap;
    let ink = if c.light { DARK_INK } else { WHITE };
    for (i, (field, label, rgb)) in [
        (ColorField::TextColor, "Text", cfg.style.text_color),
        (
            ColorField::Background,
            if count == 2 { "Background" } else { "Base" },
            cfg.style.bg_color,
        ),
        (ColorField::PressColor, "Press", cfg.keystrokes.press_color),
    ]
    .into_iter()
    .take(count)
    .enumerate()
    {
        let left = x + i as f32 * (width + gap);
        let hit = HitRegion::new(
            [left, y, width, 33. * dp],
            HitAction::OpenColor(ColorTarget::Widget(id, field)),
        );
        let hover = ui.motion.editor_hover(6 + i, hit.contains(mx, my));
        let mid = y + hit.h * 0.5;
        let edge = super::motion::mix(ink, accent, hover);
        c.panel(
            [left, y, width, hit.h],
            9. * dp,
            dp,
            alpha(edge, 0.042 + 0.07 * hover),
            alpha(edge, 0.11 + 0.23 * hover),
        );
        c.push_solid(|d| {
            let side = 16. * dp;
            d.push_rounded_rect(
                left + 9. * dp,
                mid - side * 0.5,
                side,
                side,
                5. * dp,
                rgb_u8(rgb, 1.),
            );
            d.push_rounded_border(
                left + 9. * dp,
                mid - side * 0.5,
                side,
                side,
                5. * dp,
                false,
                alpha(ink, 0.32),
            );
            let cx = left + width - 13. * dp;
            for sign in [-1., 1.] {
                d.push_solid_line(
                    cx + 3.4 * dp * sign,
                    mid - 1.6 * dp,
                    cx,
                    mid + 1.6 * dp,
                    1.5 * dp,
                    0.35 * dp,
                    alpha(edge, 0.76),
                );
            }
        });
        let px = 13. * dp;
        let px =
            px * ((width - 54. * dp) / c.measure(px, true, c.modern_menu, label).max(1.)).min(1.);
        c.text(
            left + 32. * dp,
            mid - px * 0.5,
            px,
            true,
            c.modern_menu,
            label,
            INK,
            false,
        );
        ui.hits.push(hit);
    }
}

pub(super) fn custom_button(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    sx: f32,
    mid: f32,
    dp: f32,
    w: f32,
    rgb: [u8; 3],
    target: ColorTarget,
    [top, bottom]: [f32; 2],
    [mx, my]: [f32; 2],
) {
    let h = 29.*dp;
    let x = sx - w - 12. * dp;
    let y = mid - h * 0.5;
    let end = (y + h).min(bottom);
    let start = y.max(top);
    if end <= start {
        return;
    }
    let hit = HitRegion::new([x, start, w, end - start], HitAction::OpenColor(target));
    let hot = hit.contains(mx, my);
    let edge = if c.light { DARK_INK } else { WHITE };
    c.push_solid(|d| {
        d.push_rounded_rect(
            x,
            y,
            w,
            h,
            8. * dp,
            alpha(edge, if hot { 0.13 } else { 0.055 }),
        );
        d.push_rounded_border(
            x,
            y,
            w,
            h,
            8. * dp,
            false,
            alpha(edge, if hot { 0.45 } else { 0.16 }),
        );
        d.push_rounded_rect(
            x + 6. * dp,
            mid - 8.5 * dp,
            17. * dp,
            17. * dp,
            5. * dp,
            rgb_u8(rgb, 1.),
        );
        d.push_rounded_border(
            x + 6. * dp,
            mid - 8.5 * dp,
            17. * dp,
            17. * dp,
            5. * dp,
            false,
            alpha(edge, 0.3),
        );
    });
    let text = format!("#{}", hex(rgb));
    let px = 13. * dp;
    let px = px * ((w-57.*dp) / c.measure(px, true, c.modern_menu, &text).max(1.)).min(1.);
    c.text(
        x + 31. * dp,
        mid - px * 0.5,
        px,
        true,
        c.modern_menu,
        &text,
        INK,
        false,
    );
    draw_icon(
        c,
        IconKind::Plus,
        x + w - 15. * dp,
        mid,
        15. * dp,
        if hot { WHITE } else { INK_2 },
    );
    ui.hits.push(hit);
}

// Two triangles per segment interpolate from white at the center to pure
// hues on the rim. Use the same solid-quad layout on both rendering backends.
pub fn wheel(d: &mut UiDrawList, cx: f32, cy: f32, r: f32) {
    let point = |i: usize| {
        let hue = i as f32 / 120.;
        let (sin, cos) = (TAU * hue).sin_cos();
        ([cx + r * cos, cy + r * sin], hsv_rgb([hue, 1., 1.]))
    };
    let mut prev = point(0);
    for i in (0..120).step_by(2) {
        let mid = point(i + 1);
        let end = point(i + 2);
        let start = d.vertices.len();
        d.push_rect(cx, cy, 1., 1., WHITE);
        for (v, (pos, color)) in
            d.vertices[start..]
                .iter_mut()
                .zip([([cx, cy], WHITE), prev, mid, end])
        {
            v.pos = pos;
            v.color = color;
        }
        prev = end;
    }
}

// Tint the actual rounded geometry, including the antialiased corner quads.
fn ramp(
    d: &mut UiDrawList,
    [x, y, w, h]: [f32; 4],
    radius: f32,
    from: [f32; 4],
    to: [f32; 4],
    vertical: bool,
) {
    let start = d.vertices.len();
    d.push_rounded_rect(x, y, w, h, radius, WHITE);
    for v in &mut d.vertices[start..] {
        let t = if vertical {
            (v.pos[1] - y) / h
        } else {
            (v.pos[0] - x) / w
        };
        v.color = super::motion::mix(from, to, t.clamp(0., 1.));
    }
}

fn thumb(d: &mut UiDrawList, x: f32, y: f32, r: f32, fill: [f32; 4]) {
    d.push_circle(x, y + r * 0.12, r * 1.12, alpha(DARK_INK, 0.28));
    d.push_circle(x, y, r, alpha(DARK_INK, 0.8));
    d.push_circle(x, y, r * 0.86, WHITE);
    d.push_circle(x, y, r * 0.61, fill);
}

const SWATCHES: [[u8; 3]; 8] = [
    [255; 3],
    [0; 3],
    [255, 104, 121],
    [255, 186, 87],
    [86, 219, 153],
    [82, 202, 255],
    [128, 123, 255],
    [215, 142, 255],
];

/// The HUD editor swaps the inspector's contents without moving its frame.
pub(super) fn inline_picker(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    p: &ColorPicker,
    [x, y, w, h]: [f32; 4],
    [mx, my]: [f32; 2],
    rt: &OverlayRuntime,
    now: f64,
) {
    use super::motion::mix;
    use PickerControl::*;
    let s = w / 340.;
    let xx = |a: f32| x + a * s;
    let yy = |a: f32| y + a * s;
    let rect = |a, b, width: f32, height: f32| [xx(a), yy(b), width * s, height * s];
    let mut hit = |control, [x, y, w, h]: [f32; 4]| {
        let r = HitRegion::new([x, y, w, h], HitAction::Picker(control));
        let over = r.contains(mx, my);
        ui.hits.push(r);
        over
    };
    let modern = c.modern_menu;
    let theme = super::native::Theme::new(rt);
    let accent = super::catalog::accent(rt);
    let light = c.light;
    let edge = if light { DARK_INK } else { WHITE };
    let rim = alpha(edge, 0.14);
    let base = if light {
        theme.card
    } else {
        mix(theme.card, theme.base, 0.22)
    };
    let field = alpha(edge, 0.06);
    let current = rgb_u8(p.rgb, 1.);
    let valid = p.hex.len() == 6;
    let extra = (h / s - 247.).max(0.);
    let warning = if light { [0.75, 0.12, 0.18, 1.] } else { WARN };
    c.shadow([x, y, w, h], 16. * s, 20. * s, 0.48);
    c.push_solid(|d| {
        super::frost::pane(
            d,
            [x, y, w, h],
            16. * s,
            alpha(base, 0.98),
            accent,
            light,
            0.16,
        )
    });
    let back = hit(Cancel, rect(8., 7., 30., 30.));
    draw_icon(
        c,
        IconKind::Back,
        xx(23.),
        yy(22.),
        18. * s,
        if back { accent } else { INK },
    );
    c.text(
        xx(42.),
        yy(14.),
        15. * s,
        true,
        modern,
        p.target.label(),
        INK,
        false,
    );
    for (i, rgb) in [p.original, p.rgb].into_iter().enumerate() {
        let left = 264. + i as f32 * 32.;
        let r = rect(left, 11., 30., 22.);
        let restore = i == 0 && hit(Original, r);
        c.push_solid(|d| {
            d.push_rounded_rect(r[0], r[1], r[2], r[3], 6. * s, rgb_u8(rgb, 1.));
            d.push_rounded_border(
                r[0],
                r[1],
                r[2],
                r[3],
                6. * s,
                false,
                if restore { accent } else { alpha(edge, 0.35) },
            );
        });
        if i == 0 {
            c.text_centered_in(
                xx(197.),
                yy(10.),
                62. * s,
                24. * s,
                11.5 * s,
                true,
                modern,
                if restore { "Restore" } else { "Original" },
                INK_2,
                false,
            );
        }
    }
    let [hue, sat, value] = p.hsv;
    let area = rect(14., 46., 169., 108. + extra);
    let hot = hit(Area, area);
    let hue_y = 171. + extra;
    let over = hit(Hue, rect(14., hue_y - 11., 169., 22.));
    c.push_solid(|d| {
        ramp(d, area, 9. * s, WHITE, hsv_rgb([hue, 1., 1.]), false);
        ramp(d, area, 9. * s, [0.; 4], [0., 0., 0., 1.], true);
        d.push_rounded_border(area[0], area[1], area[2], area[3], 9. * s, false, rim);
        thumb(
            d,
            area[0] + area[2] * sat,
            area[1] + area[3] * (1. - value),
            s * if hot { 7. } else { 6. },
            current,
        );
        for i in 0..6 {
            let start = d.vertices.len();
            d.push_rounded_rect_corners(
                area[0] + area[2] * i as f32 / 6.,
                yy(hue_y - 4.5),
                area[2] / 6.,
                9. * s,
                4.5 * s,
                i == 0,
                i == 5,
                i == 5,
                i == 0,
                WHITE,
            );
            for v in &mut d.vertices[start..] {
                v.color = hsv_rgb([((v.pos[0] - area[0]) / area[2]).clamp(0., 1.), 1., 1.]);
            }
        }
        thumb(
            d,
            area[0] + area[2] * hue,
            yy(hue_y),
            s * if over { 7. } else { 6. },
            hsv_rgb([hue, 1., 1.]),
        );
    });
    let code_box = rect(195., 46., 86., 29.);
    let hot = hit(Hex, code_box);
    c.panel(
        code_box,
        7. * s,
        s,
        field,
        if !valid {
            warning
        } else if hot || p.typing {
            accent
        } else {
            rim
        },
    );
    let code = format!("#{}", p.hex);
    let px = 13. * s;
    let len = c.measure(px, true, modern, &code);
    if p.typing {
        c.push_solid(|d| {
            if p.select_all {
                d.push_rounded_rect(
                    xx(201.),
                    yy(51.),
                    len + 5. * s,
                    19. * s,
                    3. * s,
                    alpha(accent, 0.25),
                );
            } else {
                d.push_rect(xx(206.) + len, yy(53.), s, 15. * s, accent);
            }
        });
    }
    c.text(
        xx(204.),
        yy(54.),
        px,
        true,
        modern,
        &code,
        if valid { INK } else { warning },
        false,
    );
    for (i, label) in ["R", "G", "B"].into_iter().enumerate() {
        let mid = 94. + i as f32 * (30. + extra / 3.);
        let value = p.rgb[i];
        let hot = hit(Channel(i), rect(211., mid - 12., 80., 24.));
        let mut a = current;
        let mut b = current;
        a[i] = 0.;
        b[i] = 1.;
        c.text_centered_in(
            xx(193.),
            yy(mid - 11.),
            14. * s,
            22. * s,
            12. * s,
            true,
            modern,
            label,
            INK_2,
            false,
        );
        c.push_solid(|d| {
            ramp(d, rect(211., mid - 3., 80., 6.), 3. * s, a, b, false);
            d.push_rounded_border(xx(211.), yy(mid - 3.), 80. * s, 6. * s, 3. * s, false, rim);
            thumb(
                d,
                xx(211. + 80. * value as f32 / 255.),
                yy(mid),
                s * if hot { 6. } else { 5. },
                current,
            );
        });
        c.text_centered_in(
            xx(296.),
            yy(mid - 11.),
            30. * s,
            22. * s,
            12. * s,
            true,
            modern,
            &value.to_string(),
            INK,
            false,
        );
    }
    c.push_solid(|d| d.push_rect(xx(14.), yy(190. + extra), 312. * s, s, rim));
    if valid {
        for (i, rgb) in SWATCHES.into_iter().enumerate() {
            let cx = 23. + i as f32 * 20.;
            let hot = hit(Swatch(rgb), rect(cx - 9.5, 203. + extra, 19., 28.));
            c.push_solid(|d| {
                let cy = yy(217. + extra);
                d.push_circle(xx(cx), cy, 7.3 * s, rgb_u8(rgb, 1.));
                d.push_circle_ring(xx(cx), cy, 7.3 * s, false, rim);
                if hot || rgb == p.rgb {
                    d.push_circle_ring(xx(cx), cy, 9. * s, false, accent);
                }
            });
        }
    } else {
        c.text(
            xx(14.),
            yy(211. + extra),
            12. * s,
            true,
            modern,
            "Enter 6 hex digits",
            warning,
            false,
        );
    }
    for (action, r, label) in [
        (
            Copy,
            rect(285., 46., 41., 29.),
            if now < p.copied_until {
                "Copied"
            } else {
                "Copy"
            },
        ),
        (Cancel, rect(182., 202. + extra, 67., 30.), "Cancel"),
        (Apply, rect(255., 202. + extra, 71., 30.), "Apply"),
    ] {
        let enabled = valid || action == Cancel;
        let hot = enabled && hit(action, r);
        let primary = enabled && action == Apply;
        if primary {
            c.push_solid(|d| {
                super::frost::button(
                    d,
                    r,
                    8. * s,
                    mix(accent, WHITE, 0.16),
                    accent,
                    light,
                    hot as u8 as f32,
                )
            });
        } else {
            c.panel(r, 8. * s, s, field, if hot { accent } else { rim });
        }
        let ink = if !enabled {
            INK_3
        } else if primary {
            super::catalog::on_fill(accent)
        } else {
            INK
        };
        let px = if action == Copy { 10.7 } else { 13. };
        let px = (px * s).min((r[2] - 5. * s) * px / c.measure(px, true, modern, label).max(1.));
        if primary {c.light=false;}
        c.text_centered_in(r[0], r[1], r[2], r[3], px, true, modern, label, ink, false);
        c.light=light;
    }
}

/// Align the right edge with the clicked swatch and keep the preview column clear.
pub(super) fn popover_bounds([width,height]:[f32;2],anchor:Option<[f32;4]>,dp:f32)->[f32;4]{
    let s=(dp*1.04).clamp(0.7,1.44).min(width/364.).min(height/271.);
    let (w,h,g)=(340.*s,247.*s,8.*s);
    let [x,y,aw,ah]=anchor.unwrap_or([width*0.5,height*0.5,0.,0.]);
    let right=x+aw;
    let below=y+ah+g;
    let above=y-h-g;
    let (left,top)=if below+h<=height-g{(right-w,below)}
        else if above>=g{(right-w,above)}
        else if x-w>=2.*g{(x-w-g,y+(ah-h)*0.5)}
        else{(right+g,y+(ah-h)*0.5)};
    [left.clamp(g,(width-w-g).max(g)).round(),top.clamp(g,(height-h-g).max(g)).round(),w,h]
}

#[test]
fn picker_follows_swatch_and_flips_near_the_bottom(){
    let below=popover_bounds([1280.,720.],Some([710.,80.,30.,30.]),1.);
    assert!(below[1]>110. && (below[0]+below[2]-740.).abs()<1.);
    let above=popover_bounds([1280.,720.],Some([710.,620.,30.,30.]),1.);
    assert!(above[1]+above[3]<620.);
    for [w,h] in [[320.,240.],[854.,480.],[1920.,1080.]]{
        for anchor in [[0.,0.,20.,20.],[w-20.,h-20.,20.,20.]]{
            let [x,y,pw,ph]=popover_bounds([w,h],Some(anchor),2.);
            assert!(x>=0. && y>=0. && x+pw<=w && y+ph<=h);
        }
    }
}

impl crate::overlay_state::OverlayPrefs {
    pub(crate) fn sync_launcher_colors(&mut self, theme: crate::menus::TitleTheme) {
        let colors = self.menu_palette.unwrap_or(theme).launcher_colors();
        let mask = self.launcher_colors;
        if mask & ColorTarget::Accent.link() != 0 {
            self.custom_accent = Some(colors.accent);
            self.accent_idx = 0;
        }
        if mask & ColorTarget::MenuBackground.link() != 0 {
            self.menu_background = colors.background;
        }
        if mask & ColorTarget::CardBackground.link() != 0 {
            self.card_background = colors.card;
        }
        if mask & ColorTarget::Sidebar.link() != 0 {
            self.sidebar_background = colors.sidebar;
        }
    }
    pub(super) fn light_menu(&self) -> bool {
        let [r, g, b] = self.menu_background.map(f32::from);
        r * 0.299 + g * 0.587 + b * 0.114 >= 145.
    }
}
impl OverlayRuntime {
    // Link the surfaces to the selected palette, optionally including its accent.
    pub(crate) fn inherit_menu_colors(&mut self, include_accent: bool) {
        self.store.prefs.launcher_colors = ColorTarget::MenuBackground.link()
            | ColorTarget::CardBackground.link()
            | ColorTarget::Sidebar.link();
        if include_accent {
            self.store.prefs.launcher_colors |= ColorTarget::Accent.link();
        }
        self.store.prefs.sync_launcher_colors(self.launcher_theme);
    }
    pub fn reset_menu_colors(&mut self, now: f64) {
        self.set_menu_palette(None, now);
    }

    pub fn set_menu_palette(&mut self, palette: Option<crate::menus::TitleTheme>, now: f64) {
        self.store.prefs.menu_palette = palette;
        self.inherit_menu_colors(true);
        self.mark_changed(now);
    }
}
