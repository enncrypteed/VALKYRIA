//! Shared mod settings, live widget preview and local presets.
use super::{
    ColorField, ColorTarget, HitAction, HitRegion, INK, INK_2, INK_3, LINE, OverlayActionOutput, OverlayInput,
    OverlayUiState, RAISE_2, SegField, build_overlay_hud_batches,
};
use super::canvas::Canvas;
use super::rows::SettingsRowCtx;
use super::widgets::tile;
use crate::details::Field;
use crate::overlay_state::{
    CrosshairStyle, ModConfig, ModId, OverlayMode, OverlayRuntime, OverlayTelemetry, SliderTarget, chroma_rgba,
    rgb_u8,
};
use crate::screens::ScreenTexture;
use crate::vanilla_hud::ScaledResolution;
#[cfg(test)]
use super::{build_overlay_full_batches, handle_overlay_input};
use crate::overlay_state::config::{HudStyle, ReticleOptions};
use crate::overlay_state::{decode_base64url, encode_base64url};

#[derive(Clone, Debug, Default)]
pub struct Studio {
    pub(super) shortcuts: Option<super::shortcuts::Menu>,
    pub(super) card_drag: Option<super::catalog::CardDrag>,
    pub(super) palette: Option<super::palette::Palette>,
    pub(super) viewer:super::avatar_panel::Viewer,
    pub(super) world:super::world_preview::Scene,
    pub(super) effect: super::effect_preview::Preview,
    pub(super) press: Option<(f64, HitAction, Option<[f32; 2]>)>,
    pub(super) value_edit: Option<(SliderTarget,String)>,
    pub(super) sample_slot: u8,
    pub import_png: bool,
    pub(super) chat_open:bool,
    pub zoom_delta: f32,
    pub held_item: i16,
    pub preview: usize,
    pub advanced: Option<ModId>,
    pub(super) reveal_end: Option<ModId>,
    copied: Option<CopiedStyle>,
    pub(super) pixels: super::pixel_tools::PixelTools,
    capture: Option<ModId>,
    cap: usize,
    pub(super) label_edit: Option<LabelEdit>,
}

#[derive(Clone, Debug)]
pub(super) struct LabelEdit {
    id: ModId,
    suffix: bool,
    key: Option<usize>,
    text: String,
    selected: bool,
}

impl LabelEdit {
    fn apply(&self, cfg: &mut ModConfig) {
        if self.id==ModId::CustomText {cfg.template.clone_from(&self.text);return;}
        if let Some(i) = self.key {
            cfg.keystrokes.cap_mut(i).label.clone_from(&self.text);
            return;
        }
        let mut parts = cfg.label_parts(self.id).map(str::to_owned);
        parts[self.suffix as usize].clone_from(&self.text);
        cfg.hud.affixes = Some(parts);
    }

}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StudioAction {
    ChatPreview(bool),
    RestorePosition,
    PictureImport,
    PictureClear,
    Token(&'static str),
    Avatar(super::AvatarAction),
    EffectTab(u8),
    StarEffect(u8),
    AssignEffect(Field),
    Select(Field, i16),
    Toggle(Field),
    Scene(usize),
    Compare(bool),
    ReplayDrop,
    Material(usize),
    Import,
    Cutout,
    TraceImage,
    Save,
    Load(usize),
    Export,
    Clear,
    Pixel(usize, usize),
    Mirror(usize),
    PixelHistory(bool),
    Copy,
    Paste,
    Advanced,
    Bind,
    RemoveKey(usize),
    ChooseCap(usize),
    NameCap(usize),
    WidenCap(usize),
    ResetCap(usize),
    Label(bool),
    Brackets,
    Order(usize, i8),
    Hand(i16),
    HandCategory(i16),
    Grade(usize),
    ResetSlider(SliderTarget),
}

const GRADES: [[i16; 8]; 4] = [
    [0, 0, 0, 0, 0, 0, 0, 0],
    [2, 1, 0, 0, 3, 0, -1, 1],
    [0, 2, 3, 1, 2, -1, -3, 2],
    [-2, 1, -2, 2, 1, 0, -2, 4],
];

const STYLE_FIELDS: &[Field] = &[
    Field::Padding,
    Field::Border,
    Field::BorderAlpha,
    Field::Radius,
    Field::FontSize,
    Field::Align,
    Field::SplitColors,
    Field::Blur,
];

/// Copy only portable settings. Text, placement, image data and item presets
/// stay with their own widgets.
#[derive(Clone, Copy, Debug)]
struct CopiedStyle {
    appearance: HudStyle,
    values: [i16; STYLE_FIELDS.len()],
}

impl CopiedStyle {
    fn capture(source: &ModConfig) -> Self {
        Self {
            appearance: source.style,
            values: std::array::from_fn(|i| source.val(STYLE_FIELDS[i])),
        }
    }

    fn apply(self, target: &mut ModConfig) {
        target.style = self.appearance;
        for (&field, value) in STYLE_FIELDS.iter().zip(self.values) {
            target.set(field, value);
        }
    }
}

pub(super) fn act(rt: &mut OverlayRuntime, a: StudioAction, now: f64, out: &mut OverlayActionOutput) {
    use StudioAction::*;
    if let Avatar(action)=a && super::native::inline_avatar(rt).is_some() {
        rt.studio.viewer.act(action);
        rt.invalidate();
        return;
    }
    let Some(id) = rt.active_mod_settings else { return };
    if id == ModId::Crosshair {
        rt.studio.pixels.sync(&rt.store.active_profile, &rt.store.profile().get(id).reticle.pixels);
    }
    let c = rt.store.profile_mut().get_mut(id);
    match a {
        ChatPreview(open)=>{rt.studio.chat_open=open;rt.invalidate();return;}
        RestorePosition=>{c.reset_placement(id);}
        PictureImport => {rt.picture.import=true;return;}
        PictureClear => { c.picture_id.clear(); rt.picture=Default::default(); }
        Token(value) => {
            if c.template.chars().count()+value.len()<=120 {c.template.push_str(value);}
        }
        EffectTab(tab) => {
            rt.studio.viewer.effect_tab=tab.min(2);
            rt.scroll_y=0.;
            rt.option_search.clear();
            rt.option_focus=false;
            rt.invalidate();
            return;
        }
        StarEffect(kind) => {
            if crate::overlay_state::config::Finisher::available(kind) {
                c.effect_favorites ^= 1u32<<kind;
            }
        }
        AssignEffect(f) => {
            let current = c.finisher().kind as i16+1;
            c.set(f, if c.val(f)==current {0} else {current});
        }
        Avatar(a) => {
            rt.studio.viewer.act(a);
            rt.invalidate();
            return;
        }
        Compare(custom) => {
            rt.studio.world.compare(custom,now);
            rt.invalidate();
            return;
        }
        ReplayDrop => {
            rt.studio.world.replay(now);
            rt.invalidate();
            return;
        }
        Material(index) => {
            rt.studio.world.material(index);
            if id==ModId::ItemPhysics { rt.studio.world.replay(now); }
            rt.invalidate();
            return;
        }
        Scene(i) => {
            rt.studio.preview=i.min(2);
            rt.invalidate();
            return;
        }
        Import => {
            rt.studio.import_png = true;
            return;
        }
        Cutout => {
            c.reticle.cutout=!c.reticle.cutout;
            if c.reticle.cutout && c.reticle.image_rgba().is_none(){
                c.reticle.cutout=false;
                rt.push_toast("No removable corner background. Original kept.",now);
                return;
            }
        }
        TraceImage => {
            if !c.reticle.trace_pixels() {
                rt.push_toast("No visible pixels to trace",now);
                return;
            }
        }
        Select(f, v) => c.set(f, v),
        Toggle(f) => c.set(f, i16::from(c.val(f) == 0)),
        Mirror(axis) => {
            if let Some(flag) = rt.studio.pixels.mirror.get_mut(axis) { *flag = !*flag; }
            rt.invalidate();
            return;
        }
        PixelHistory(forward) => {
            if !rt.studio.pixels.step(&mut c.reticle.pixels, forward) { return; }
        }
        Clear => rt.studio.pixels.clear(&mut c.reticle.pixels),
        Pixel(x, y) => {
            if x >= ReticleOptions::GRID_SIZE || y >= ReticleOptions::GRID_SIZE {
                return;
            }
            rt.studio.pixels.start(&mut c.reticle.pixels, x, y);
        }
        Save => {
            let saved = c.clone();
            let list = &mut rt.store.saved_reticles;
            list.retain(|p| p != &saved);
            list.insert(0, saved);
            list.truncate(3);
            rt.push_toast("Saved in recent presets", now);
        }
        Load(i) => {
            let Some(mut saved) = rt.store.saved_reticles.get(i).cloned() else {
                return;
            };
            saved.sanitize_reticle();
            let target = rt.store.profile_mut().get_mut(id);
            saved.enabled = target.enabled;
            *target = saved;
        }
        Export => {
            if let Ok(bytes) = serde_json::to_vec(c) {
                out.copy_to_clipboard = Some(format!("AIM1:{}", encode_base64url(&bytes)));
                rt.push_toast("Copied preset. Paste here with Ctrl+V", now);
            }
            return;
        }
        Copy => {
            rt.studio.copied = Some(CopiedStyle::capture(c));
            rt.push_toast("Style copied", now);
            return;
        }
        Paste => {
            let Some(style) = rt.studio.copied else { return };
            style.apply(c);
        }
        Advanced => {
            rt.studio.advanced = (rt.studio.advanced != Some(id)).then_some(id);
            rt.studio.reveal_end=rt.studio.advanced;
            return;
        }
        Brackets => c.hud.brackets = !c.hud.brackets,
        Label(suffix) => {
            rt.studio.label_edit = Some(LabelEdit {
                id, suffix, key: None, text: if id==ModId::CustomText {c.template.clone()}else{c.label_parts(id)[suffix as usize].to_owned()}, selected: true,
            });
            rt.option_focus = false;
            rt.invalidate();
            return;
        }
        Bind => {
            rt.studio.capture = Some(id);
            return;
        }
        ChooseCap(i) => {
            rt.studio.cap = i.min(12);
            rt.invalidate();
            return;
        }
        NameCap(i) => {
            if i >= 7+c.keystrokes.keys.len().min(6) {return;}
            rt.studio.label_edit = Some(LabelEdit {
                id, suffix: false, key: Some(i),
                text: c.keystrokes.caption(i,"").to_owned(), selected: true,
            });
            rt.option_focus = false;
            rt.invalidate();
            return;
        }
        WidenCap(i) => {
            if i>=13 {return;}
            let key = c.keystrokes.cap_mut(i);
            key.wide = !key.wide;
        }
        ResetCap(i) => {
            if let Some(key) = c.keystrokes.caps.get_mut(i) { *key=Default::default(); }
        }
        RemoveKey(i) => {
            if i < c.keystrokes.keys.len() {
                c.keystrokes.keys.remove(i);
                if 7+i < c.keystrokes.caps.len() { c.keystrokes.caps.remove(7+i); }
                rt.studio.cap=0;
            }
        }
        Order(i, d) => {
            let j = i.saturating_add_signed(d as isize);
            if i < c.hud.counter_items.len() && j < c.hud.counter_items.len() {
                c.hud.counter_items.swap(i, j);
            }
        }
        HandCategory(item) => {
            let Some(group) = crate::overlay_state::config::HandGroup::of(item) else {return;};
            if c.hand_presets.contains_key(&item) {return;}
            if c.hand_groups.remove(&group).is_none() {
                c.hand_groups.insert(group, c.custom.clone());
            }
        }
        Hand(item) => {
            if item <= 0 {
                return;
            }
            if c.hand_presets.remove(&item).is_none() {
                c.hand_presets.insert(item, c.hand_pose(item).clone());
            }
        }
        Grade(i) => {
            let Some(&[sat, con, temp, gamma, vib, exp, light, dark]) = GRADES.get(i) else {return;};
            c.custom.saturation = sat;
            c.custom.contrast = con;
            c.custom.temperature = temp;
            for (f, v) in [
                (Field::Gamma, gamma),
                (Field::Vibrance, vib),
                (Field::Exposure, exp),
                (Field::Highlights, light),
                (Field::Shadows, dark),
            ] {
                c.set(f, v);
            }
        }
        ResetSlider(target) => {
            super::refine::reset(rt, id, &[super::Restore::Slider(target)], now);
            return;
        }
    }
    rt.mark_changed(now);
}

pub(super) fn input(rt: &mut OverlayRuntime, ui: &OverlayUiState, inp: &OverlayInput<'_>) -> bool {
    if !inp.left_down {
        rt.studio.pixels.release();
    }
    if rt.mode != OverlayMode::Menu || rt.color_picker.is_some() {
        return false;
    }
    let Some(id) = rt.active_mod_settings else {
        rt.studio.label_edit = None;
        rt.studio.capture = None;
        return false;
    };
    if let Some(mut edit) = rt.studio.label_edit.take() {
        if edit.id == id {
            if inp.escape_pressed {
                rt.invalidate();
                return true;
            }
            if inp.left_pressed || inp.enter_pressed {
                let cfg = rt.store.profile_mut().get_mut(id);
                let previous = if id==ModId::CustomText {cfg.template.as_str()}else if let Some(i) = edit.key {cfg.keystrokes.caption(i,"")}
                    else {cfg.label_parts(id)[edit.suffix as usize]};
                if edit.text != previous {
                    edit.apply(cfg);
                    rt.mark_changed(inp.now_secs);
                }
                rt.invalidate();
                if !inp.left_pressed { return true; }
            } else {
                if inp.ctrl_down && inp.last_pressed_key == Some("KeyA") {
                    edit.selected = true;
                } else if inp.backspace_pressed || inp.last_pressed_key == Some("Delete") {
                    if edit.selected || inp.ctrl_down { edit.text.clear(); }
                    else { edit.text.pop(); }
                    edit.selected = false;
                } else if inp.last_pressed_key == Some("End") || inp.last_pressed_key == Some("ArrowRight") {
                    edit.selected = false;
                } else {
                    let paste = inp.paste_text.unwrap_or_default();
                    let typed = inp.typed_chars.iter().copied().filter(|_| paste.is_empty() && !inp.ctrl_down);
                    for ch in paste.chars().chain(typed).filter(|c| !c.is_control() && *c != '§') {
                        if edit.selected { edit.text.clear(); edit.selected = false; }
                        if edit.text.chars().count() >= if edit.key.is_some() {8} else if id==ModId::CustomText {120} else {16} { break; }
                        edit.text.push(ch);
                    }
                }
                rt.studio.label_edit = Some(edit);
                return true;
            }
        }
    }
    if rt.studio.capture != Some(id) {
        rt.studio.capture = None;
    }
    if rt.studio.capture == Some(id) {
        if inp.escape_pressed || inp.left_pressed {
            rt.studio.capture = None;
            return !inp.left_pressed;
        }
        let c = rt.store.profile_mut().get_mut(id);
        if id == ModId::Keystrokes {
            if let Some(key) = inp.last_pressed_key {
                if c.keystrokes.keys.len() < 6 && !c.keystrokes.keys.iter().any(|k| k == key) {
                    c.keystrokes.keys.push(key.to_owned());
                    rt.studio.cap = 6 + c.keystrokes.keys.len();
                }
                rt.studio.capture = None;
                rt.mark_changed(inp.now_secs);
            }
        }
        return true;
    }
    if id == ModId::Crosshair && !rt.option_focus && rt.capturing_keybind.is_none()
        && rt.store.profile().get(id).reticle.style == CrosshairStyle::Pixels
        && inp.ctrl_down && matches!(inp.last_pressed_key, Some("KeyZ" | "KeyY"))
    {
        let forward = inp.last_pressed_key == Some("KeyY") || inp.shift_down;
        act(rt, StudioAction::PixelHistory(forward), inp.now_secs, &mut Default::default());
        return true;
    }
    if id == ModId::Crosshair && !rt.option_focus
        && let Some(data) = inp.paste_text.and_then(|t| t.trim().strip_prefix("AIM1:"))
    {
        if data.len() < 16384
            && let Ok(json) = decode_base64url(data)
            && let Ok(mut config) = serde_json::from_slice::<ModConfig>(&json)
        {
            config.sanitize_reticle();
            let c = rt.store.profile_mut().get_mut(id);
            config.enabled = c.enabled;
            *c = config;
            rt.mark_changed(inp.now_secs);
            rt.push_toast("Preset imported", inp.now_secs);
        } else {
            rt.push_toast("Invalid preset", inp.now_secs);
        }
        return true;
    }
    let hit = ui.hits.iter().rev().find(|h| h.contains(inp.mouse_x, inp.mouse_y));
    if let Some(hit) = hit {
        if inp.right_pressed {
            match hit.action {
                HitAction::DragSlider(_, target, _, _) => {
                    act(
                        rt,
                        StudioAction::ResetSlider(target),
                        inp.now_secs,
                        &mut Default::default(),
                    );
                }
                HitAction::Studio(StudioAction::Select(f, _) | StudioAction::Toggle(f)) => {
                    act(
                        rt,
                        StudioAction::Select(f, f.spec().1),
                        inp.now_secs,
                        &mut Default::default(),
                    );
                }
                HitAction::PickColor(_, field, _) | HitAction::OpenColor(ColorTarget::Widget(_, field)) => {
                    if matches!(field, ColorField::PrefixColor | ColorField::SuffixColor) {
                        let style = &mut rt.store.profile_mut().get_mut(id).style;
                        if field == ColorField::PrefixColor {style.prefix_color=None;} else {style.suffix_color=None;}
                        rt.mark_changed(inp.now_secs);
                    } else {
                        let def = ModConfig::default_for(id);
                        let color = field.read(&def);
                        ColorTarget::Widget(id, field).apply(rt, color, inp.now_secs);
                    }
                }
                _ => return false,
            }
            return true;
        }
        if let HitAction::Studio(StudioAction::Pixel(x, y)) = hit.action
            && inp.left_down
            && !inp.left_pressed
            && id == ModId::Crosshair
        {
            let c = rt.store.profile_mut().get_mut(id);
            if rt.studio.pixels.paint(&mut c.reticle.pixels, x, y) {
                rt.mark_changed(inp.now_secs);
            }
            return true;
        }
    }
    false
}

pub(super) fn reticle(c: &mut Canvas<'_>, cx: f32, cy: f32, cfg: &ModConfig, dp: f32, mut color: [f32; 4]) {
    let size = cfg.reticle.size.clamp(ReticleOptions::MIN_SIZE, ReticleOptions::MAX_SIZE) as f32 * dp;
    let half = size * 0.5;
    let opacity = cfg.val(Field::Opacity) as f32 * 0.01;
    color[3] *= opacity;
    let outline = cfg.val(Field::Outline) as f32;
    let edge = rgb_u8(cfg.style.edge_color, 0.8 * opacity);
    let t = (cfg.val(Field::Thickness) as f32 * dp).min(half);
    if cfg.reticle.style == CrosshairStyle::Png && cfg.reticle.png.len() == ReticleOptions::ENCODED_LEN {
        c.batches
            .batch_mut(ScreenTexture::DynamicUiIcon(crate::details::RETICLE_KEY))
            .push_textured_rect(
                cx - half,
                cy - half,
                size,
                size,
                [0., 0., 1., 1.],
                [1., 1., 1., opacity],
            );
        return;
    }
    c.push_solid(|d| {
        if cfg.reticle.style == CrosshairStyle::Pixels {
            let unit = size / ReticleOptions::GRID_SIZE as f32;
            for (y, &row) in cfg.reticle.pixels.iter().take(ReticleOptions::GRID_SIZE).enumerate() {
                for x in 0..ReticleOptions::GRID_SIZE {
                    if row & (1 << x) != 0 {
                        d.push_rect(
                            cx - half + x as f32 * unit,
                            cy - half + y as f32 * unit,
                            unit,
                            unit,
                            color,
                        );
                    }
                }
            }
            return;
        }
        for (off, col) in [(outline, edge), (0., color)]
            .into_iter()
            .skip(usize::from(outline == 0.))
        {
            let dot = cfg.val(Field::Center) != 0;
            match cfg.reticle.style {
                CrosshairStyle::Circle => {
                    let r = (half - 1.).max(1.);
                    for j in 0..(t + 2. * off).ceil() as i32 {
                        d.push_circle_ring(cx, cy, (r + off - j as f32).max(0.5), false, col);
                    }
                    if !dot {
                        d.push_circle(cx, cy, t * 0.75 + off, col);
                    }
                }
                CrosshairStyle::Dot => d.push_circle(cx, cy, (size / 6.5).max(1.5 * dp) + off, col),
                _ => {
                    let gap = (cfg.reticle.gap as f32 * dp).min((half - 1.).max(0.));
                    let arm = half - gap;
                    for (x, y, w, h) in [
                        (-t / 2., -half, t, arm),
                        (-t / 2., gap, t, arm),
                        (-half, -t / 2., arm, t),
                        (gap, -t / 2., arm, t),
                    ] {
                        d.push_rect(cx + x - off, cy + y - off, w + 2. * off, h + 2. * off, col);
                    }
                    if dot {
                        d.push_circle(cx, cy, t * 0.65 + off, col);
                    }
                }
            }
        }
    });
}

impl SettingsRowCtx<'_, '_> {
    pub(super) fn button(&mut self, rect: [f32; 4], text: &str, on: bool, action: StudioAction) {
        let [x, y, w, h] = rect;
        if y + h < self.y_top || y > self.y_bottom {
            return;
        }
        let hit = HitRegion::new([x, y, w, h], HitAction::Studio(action));
        let hover = hit.contains(self.mouse_x, self.mouse_y);
        let modern = self.canvas.modern_menu;
        if modern && self.id==ModId::Crosshair && matches!(action,StudioAction::Save|StudioAction::Export|StudioAction::Import) {
            reticle_action(self,hit,text,action,hover);
            return;
        }
        let press = self.ui.motion.press(&hit.action);
        let inset = press * 1.6 * self.dp;
        let (x,y,w,h)=(x+inset,y+inset,w-2.*inset,h-2.*inset);
        if modern && on {
            let fill = if self.canvas.light { super::motion::alpha(self.accent, 0.16) } else { self.accent };
            self.canvas.panel([x, y, w, h], 8. * self.dp, self.dp, fill, LINE);
        } else {
            tile(self.canvas, x, y, w, h, self.dp, hover, on);
        }
        if on && !modern {
            self.canvas
                .push_solid(|d| d.push_rect(x, y + h - 2. * self.dp, w, 2. * self.dp, self.accent));
        }
        let size = (if modern { 13. } else { 12. }) * self.dp;
        let size = size * ((w - 6. * self.dp) / self.canvas.measure(size, true, modern, text).max(1.)).min(1.);
        self.canvas.text_centered_in(
            x,
            y,
            w,
            h,
            size,
            true,
            modern,
            text,
            if on && self.canvas.light { self.accent }
            else if on && modern { super::menu::bar_ink(self.accent, INK) }
            else if on || hover { INK } else { INK_2 },
            false,
        );
        self.ui.hits.push(hit);
    }
    fn buttons(&mut self, y: f32, opts: &[(&str, bool, StudioAction)]) -> f32 {
        if self.skip || !(self.query.is_empty() || self.group_match || opts.iter().any(|o|o.0.to_lowercase().contains(&self.query))) {return y;}
        self.found=true;
        let gap = 5. * self.dp;
        let step = (self.w + gap) / opts.len() as f32;
        for (i, &(s, on, act)) in opts.iter().enumerate() {
            self.button(
                [self.x + i as f32 * step, y + gap, step - gap, 31. * self.dp],
                s,
                on,
                act,
            );
        }
        y + 39. * self.dp
    }
    pub(super) fn fine(&mut self, y: f32, id: ModId, c: &ModConfig, f: Field, label: &str) -> f32 {
        let (lo, default, hi, unit) = f.spec();
        let v = c.val(f);
        let value=match f {
            Field::ChatPanelWidth|Field::ChatClosedHeight|Field::ChatOpenHeight if v==0=>"Game".into(),
            Field::LookDistance=>format!("{:.1} blocks",v as f32 * 0.1),
            Field::LookFov if v==29=>"Default".to_owned(),
            Field::LookFov=>format!("{}°",v.max(30)),
            _=>format!("{v}{unit}"),
        };
        self.slider_row(
            y,
            label,
            (v - lo) as f32 / (hi - lo) as f32,
            &value,
            v != default,
            id,
            SliderTarget::Fine(f),
        )
    }
    pub(super) fn choice(&mut self, y: f32, c: &ModConfig, f: Field, label: &str, opts: &[&str]) -> f32 {
        let v = c.val(f);
        let switch = self.canvas.modern_menu && (opts == ["Off", "On"] || opts == ["On", "Off"]);
        let step = (self.w * 0.55 / opts.len() as f32).min(102. * self.dp);
        let modern = self.ui.grouped_settings && self.canvas.modern_menu;
        let width = if switch {36.*self.dp} else if modern {self.option_span(opts.len())} else {step*opts.len() as f32};
        let level = switch.then(|| self.ui.motion.field_switch(f,opts[usize::from(v!=0)]=="On"));
        let start = self.ui.hits.len();
        let target = super::Restore::Slider(SliderTarget::Fine(f));
        let (h,mid) = self.row(y,label,v!=f.spec().1,"",width,true,level,Some(target),
            opts.get(f.spec().1 as usize).copied());
        if h<=0. {return y;}
        if let Some(level)=level {
            super::widgets::switch(self.canvas,[self.x+self.w-18.*self.dp,mid],
                super::tokens::SWITCH*self.dp,level,self.accent,self.hover);
            let top=y.max(self.y_top);
            let end=(y+h).min(self.y_bottom);
            if end>top {
                self.ui.hits.insert(start,HitRegion{x:self.x,y:top,w:self.w,h:end-top,
                    action:HitAction::Studio(StudioAction::Toggle(f))});
            }
            return y+h;
        }
        if modern {
            let dp=self.dp;
            super::detail::segments(self.canvas,self.ui,[self.x+self.w-width,mid-16.*dp,width,32.*dp],
                [self.mouse_x,self.mouse_y],dp,200+f as usize,opts,v.max(0) as usize,self.accent,
                |i| HitAction::Studio(StudioAction::Select(f,i as i16)));
            return y+h;
        }
        for (i, opt) in opts.iter().enumerate() {
            self.button(
                [
                    self.x + self.w - step * (opts.len() - i) as f32,
                    y + 4. * self.dp,
                    step - 4. * self.dp,
                    h - 8. * self.dp,
                ],
                opt,
                v == i as i16,
                StudioAction::Select(f, i as i16),
            );
        }
        y + h
    }
}

pub(super) fn hud_sample(canvas:&mut Canvas<'_>,ui:&mut OverlayUiState,rt:&OverlayRuntime,
    tel:&OverlayTelemetry,id:ModId,c:&ModConfig,[cx,cy,w,h]:[f32;4],dp:f32) {
        let gallery=super::catalog::active(rt);
        let thumbnail=gallery || rt.hud_library.is_some();
        if thumbnail && id==ModId::ArmorStatus {
            let armor:Vec<_>=[310,311,312,313].into_iter()
                .filter_map(|item|tel.gallery_items.get(&item).cloned()).collect();
            let scale=(w/112.).min(h/33.).min(dp*1.3);
            if armor.len()==4 && super::item_sample::draw_slots(canvas,&armor,id,cx,cy,scale) {return;}
        }
        let preview = ui.preview.get_or_insert_with(|| {
            let mut p = OverlayRuntime::new(Default::default());
            p.mode = OverlayMode::HudEditor;
            for m in ModId::ALL {
                p.store.profile_mut().get_mut(m).enabled = false;
            }
            Box::new(p)
        });
        // The editor deliberately keeps zero stacks draggable. In the settings
        // preview honor Hide empty stacks exactly as the live counter does.
        preview.mode = if id == ModId::ItemCounter { OverlayMode::Menu } else { OverlayMode::HudEditor };
        preview.active_mod_settings=Some(id);
        preview.studio.chat_open=rt.studio.chat_open;
        let sample = preview.store.profile_mut().get_mut(id);
        sample.clone_from(c);
        if let Some(edit) = rt.studio.label_edit.as_ref().filter(|edit| edit.id == id) {
            edit.apply(sample);
        }
        sample.enabled = true;
        if id==ModId::NowPlaying {
            sample.set(Field::MediaVisibility,1);
            preview.media.track.clone_from(&rt.media.track);
            preview.media.hidden=rt.media.hidden;
        } else {
            preview.media.track=None;
        }
        sample.hud.show_status_text = true;
        if id==ModId::Picture {preview.picture.clone_from(&rt.picture);}
        if id==ModId::ScoreboardTweaks {sample.scoreboard.hidden=false;}
        preview.key_motion = rt.key_motion;
        preview.lmb_clicks.clone_from(&rt.lmb_clicks);
        preview.rmb_clicks.clone_from(&rt.rmb_clicks);
        if thumbnail && matches!(id,ModId::Cps|ModId::Keystrokes) {
            preview.lmb_clicks.clear();
            preview.rmb_clicks.clear();
            preview.lmb_clicks.extend(std::iter::repeat_n(tel.elapsed_secs,12));
            preview.rmb_clicks.extend(std::iter::repeat_n(tel.elapsed_secs,3));
        }
        let mut batches = build_overlay_hud_batches(
            preview,
            tel,
            ScaledResolution::new(1280, 720, 0, false),
            canvas.modern_font,
        );
        preview.store.profile_mut().get_mut(id).enabled = false;
        if let Some(&(_, ox, oy, bw, bh)) = preview.hud_rects.first() {
            let magnify = match id {
                ModId::InventoryHud | ModId::ArmorStatus => 1.5,
                ModId::ItemCounter => 1.22,
                _ => 1.,
            };
            let fit = if gallery {
                (w/bw.max(1.)).min(h/bh.max(1.)).min(dp*magnify)
            } else {
                ((w - 24. * dp) / bw.max(1.)).min((h - 24. * dp) / bh.max(1.)).min(dp * magnify)
            };
            if fit<=0. {return;}
            // Keep short bitmap counters on integer pixels when space allows.
            let fit=if thumbnail && !c.style.modern_font && fit>=1.8 {
                fit.round().min((w/bw.max(1.)).min(h/bh.max(1.)))
            } else {fit};
            let tx=(cx-bw*fit*0.5).round();
            let ty=(cy-bh*fit*0.5).round();
            for (_, batch) in &mut batches.batches {
                for v in &mut batch.vertices {
                    v.pos = [
                        if thumbnail {tx+(v.pos[0]-ox)*fit} else {cx + (v.pos[0] - ox - bw / 2.) * fit},
                        if thumbnail {ty+(v.pos[1]-oy)*fit} else {cy + (v.pos[1] - oy - bh / 2.) * fit},
                    ];
                }
            }
            canvas.batches.batches.extend(batches.batches);
        }
}

/// Use the same plate and formatted glyphs as the world renderer.
fn nametag_sample(
    canvas: &mut Canvas<'_>, tel: &OverlayTelemetry, cfg: &ModConfig, wing:bool,
    [cx, cy, width]: [f32; 3], dp: f32,
) {
    use crate::nametags_and_signs::build_player_plate;
    let name = if tel.username.is_empty() { "Player" } else { &tel.username };
    let bold;
    let label = if cfg.mode == 1 {
        bold = format!("\u{a7}l{name}");
        bold.as_str()
    } else {
        name
    };
    let mut tag = crate::ScreenDrawBatches::new();
    build_player_plate(label, None, wing, &mut tag);
    let scale = 1. + cfg.custom.scale.clamp(-50, 60) as f32 * 0.01;
    let fit = (width - 30. * dp) / (crate::quad::measure_unicode_text(1., label) + if wing {16.} else {6.});
    let zoom = (2.55 * dp * scale).min(fit);
    let plate = rgb_u8(cfg.style.bg_color, cfg.style.bg_opacity.min(90) as f32 / 100.);
    let baseline = cy - 26. * dp;
    for (tex, batch) in &mut tag.batches {
        if *tex==ScreenTexture::Solid {
            let w=(batch.vertices[1].pos[0]-batch.vertices[0].pos[0])*zoom;
            batch.clear();
            batch.push_rounded_rect(cx-w*0.5,baseline-12.*zoom,w,12.*zoom,2.8*zoom,plate);
        } else {
            for v in &mut batch.vertices {
                v.pos = [cx + v.pos[0] * zoom, baseline + v.pos[1] * zoom];
            }
        }
    }
    canvas.batches.batches.extend(tag.batches);
    if let Some(key) = tel.profile_skin {
        let d = canvas.current_list_mut(ScreenTexture::DynamicUiIcon(key));
        for (u, radius) in [(8., 33. * dp), (40., 37. * dp)] {
            d.push_textured_rect(cx - radius, cy + 29. * dp - radius, 2. * radius, 2. * radius,
                [u / 64., 8. / 64., (u + 8.) / 64., 16. / 64.], [1.; 4]);
        }
    } else {
        super::icons::draw_icon(canvas, super::icons::IconKind::User, cx, cy + 28. * dp, 53. * dp, INK);
    }
}

pub(super) fn panel(
    ctx: &mut SettingsRowCtx<'_, '_>,
    rt: &OverlayRuntime,
    tel: &OverlayTelemetry,
    id: ModId,
    c: &ModConfig,
) {
    use StudioAction::*;
    let dp = ctx.dp;
    let (left, width) = (ctx.x, ctx.w);
    ctx.w = (width * 0.36).min(330. * dp);
    ctx.x = left + width - ctx.w;
    let x = ctx.x;
    let w = ctx.w;
    use super::detail::{self,Part};
    let aim = id == ModId::Crosshair;
    let polished=ctx.ui.grouped_settings && ctx.canvas.modern_menu;
    let example = super::item_sample::example(id, c, tel);
    let sample = example.as_ref().unwrap_or(tel);
    let mut y=if polished {
        let cy=ctx.y_top+21.*dp;
        if !aim && !super::layers::compact(id) && !matches!(id,ModId::Nametags|ModId::WeatherChanger) {
            let copied=rt.toast.as_ref().is_some_and(|toast| toast.message == "Style copied" && toast.until > tel.elapsed_secs);
            let mut end=x+w;
            let mut command=|label:&str,action:StudioAction,units:f32,slot,active| {
                let width=units*dp;
                let rect=[end-width,cy-13.*dp,width,26.*dp];
                detail::command(ctx.canvas,ctx.ui,rect,[ctx.mouse_x,ctx.mouse_y],dp,None,label,HitAction::Studio(action),ctx.accent,active,Part::Tool(slot));
                end-=width+6.*dp;
            };
            if rt.studio.copied.is_some() {
                command("Paste",Paste,50.,1,false);
            }
            command(if copied {"Copied"}else{"Copy style"},Copy,101.,0,copied);
        }
        ctx.y_top+38.*dp
    } else {
        ctx.section(ctx.y_top + if ctx.canvas.modern_menu {8.*dp} else {0.}, "LIVE PREVIEW")
    };
    let pixels = aim && c.reticle.style == CrosshairStyle::Pixels;
    let h = if id == ModId::ItemCounter {
        let rows = (c.hud.counter_items.len() + 1).min(crate::overlay_state::COUNTER_LIMIT);
        let room = (ctx.y_bottom - ctx.y_top) / dp - 124.;
        (room - rows as f32 * 33.).clamp(120., 210.)
    } else if pixels {
        80.
    } else if aim {
        192.
    } else {
        220.
    } * dp;
    if id == ModId::WeatherChanger {
        let clock=ctx.ui.motion.weather_clock(!rt.store.prefs.reduce_motion);
        super::weather::draw(ctx.canvas, [x,y,w,h], 12.*dp, c.mode, c.val(Field::WeatherAmount) as f32 * 0.01, clock);
        ctx.x=left;
        ctx.w=x-left-20.*dp;
        return;
    }
    let scene = rt.studio.preview.min(2);
    let tones = [[0.10, 0.093, 0.21, 1.], [0.40, 0.66, 0.88, 1.], [0.22, 0.49, 0.88, 1.]];
    let weights:[f32;3]=std::array::from_fn(|i|ctx.ui.motion.detail(Part::Scene(i),(scene==i) as u8 as f32,0.24));
    let blend=|colors:[[f32;4];3]| -> [f32;4] {
        let total=weights.iter().sum::<f32>().max(0.001);
        std::array::from_fn(|j|(colors[0][j]*weights[0]+colors[1][j]*weights[1]+colors[2][j]*weights[2])/total)
    };
    let background = ctx.ui.motion.preview_tint(tones[scene]);
    let radius = if ctx.canvas.modern_menu { 12. * dp } else { 0. };
    ctx.canvas.push_solid(|d| {
        let start = d.vertices.len();
        d.push_rounded_rect(x, y, w, h, radius, background);
        // Keep the crosshair over the middle tone. A stepped horizon offers
        // bright and dark edges without loading a texture or running a world.
        let horizon = blend([[0.48,0.36,0.59,1.],[0.84,0.92,0.75,1.],[0.78,0.91,1.,1.]]);
        for v in &mut d.vertices[start..] {
            v.color=super::motion::mix(background,horizon,((v.pos[1]-y)/h).clamp(0.,1.));
        }
        let light = [1.,0.92,0.77,0.88];
        let unit = (h * 0.073).max(3.*dp);
        d.push_rect(x+w*0.76-unit*0.5,y+h*0.20,unit,unit,light);
        if weights[0]>0.001 {
            for n in 0..18 {
                let px=x+w*(0.07+((n*37)%89) as f32 * 0.0095);
                let py=y+h*(0.12+((n*53)%41) as f32 * 0.007);
                d.push_rect(px,py,dp,dp,[1.,1.,1.,0.62*weights[0]]);
            }
        }
        if weights[0]<0.999 {
            for (u,v,l) in [(0.08,0.25,0.24),(0.14,0.21,0.11),(0.56,0.37,0.34),(0.66,0.33,0.15)] {
                d.push_rect(x+w*u,y+h*v,w*l,0.045*h,[1.,1.,1.,0.44*(1.-weights[0])]);
            }
        }
        let base_level=0.84-0.19*weights[1];
        let layers = [
            [[0.25,0.22,0.40,1.],[0.16,0.14,0.29,1.],[0.076,0.075,0.16,1.]],
            [[0.24,0.46,0.32,1.],[0.35,0.58,0.23,1.],[0.16,0.32,0.16,1.]],
            [[0.43,0.61,0.80,1.],[0.27,0.48,0.69,1.],[0.13,0.28,0.48,1.]],
        ];
        let layers:[[_;4];3]=std::array::from_fn(|i|blend([layers[0][i],layers[1][i],layers[2][i]]));
        for (i,col) in layers.into_iter().take(2).enumerate(){
            let baseline=0.60-0.25*weights[1];
            let bottom=y+h*base_level+0.5;
            for n in 0..28 {
                let a=n as f32/28.;
                let b=(n+1) as f32/28.;
                let ripple = ((n*17+i*13)%7) as f32*0.009;
                let top=y+h*(baseline+i as f32*0.14-(a-0.5).abs()*0.32+ripple);
                let left=(x+w*a).round().max(x);
                let right=(x+w*b).round().min(x+w);
                if top<bottom {d.push_rect(left,top,right-left,bottom-top,col);}
            }
        }
        let base=base_level;
        d.push_rounded_rect_corners(x,y+h*base,w,h*(1.-base),radius,false,false,true,true,layers[2]);
        for (u,v,l) in [(0.,0.065,0.14),(0.14,0.03,0.12),(0.82,0.058,0.18)] {
            d.push_rect(x+w*u,y+h*(base-v),w*l,h*v+0.5,layers[2]);
        }
        if weights[1]>0.001 {
            for i in 0..15{
                let u=0.07+((i*37)%87) as f32*0.01;
                let v=0.71+((i*13)%20) as f32*0.01;
                d.push_rect(x+w*u,y+h*v,w*0.032,h*0.017,[0.65,0.82,0.37,0.30*weights[1]]);
            }
        }
        d.push_rounded_border(x, y, w, h, radius, false, LINE);
    });
    let (cx, cy) = (x + w / 2., y + h / 2.);
    if aim && polished && c.reticle.style == CrosshairStyle::Png && c.reticle.png.is_empty() {
        // Until an image is chosen, a plus here would be a misleading preview.
        let width=(164.*dp).min(w-16.*dp);
        ctx.button([cx-width*0.5,cy-18.*dp,width,36.*dp],"Import image",false,Import);
    } else if aim {
        let col = if c.style.chroma {
            chroma_rgba(tel.elapsed_secs, 1.)
        } else {
            rgb_u8(c.reticle.color, 1.)
        };
        reticle(ctx.canvas, cx, cy, c, dp, col);
    } else if id == ModId::Nametags {
        nametag_sample(ctx.canvas, tel, c, !rt.store.prefs.private_mode, [cx, cy, w], dp);
    } else {
        hud_sample(ctx.canvas,ctx.ui,rt,sample,id,c,[cx,cy,w,h],dp);
    }
    if polished {
        detail::segments(ctx.canvas,ctx.ui,[x,y+h+9.*dp,w,34.*dp],[ctx.mouse_x,ctx.mouse_y],dp,100,
            &["Dark","Grass","Sky"],scene,ctx.accent,|i|HitAction::Studio(Scene(i)));
        y+=h+49.*dp;
    } else {
        y = ctx.buttons(
        y + h + 4.*dp,
        &[
            ("Dark", scene == 0, Scene(0)),
            ("Grass", scene == 1, Scene(1)),
            ("Sky", scene == 2, Scene(2)),
        ],
    );
    }
    if id==ModId::ChatTweaks && y+39.*dp<ctx.y_bottom {
        ctx.buttons(y,&[("Closed",!rt.studio.chat_open,ChatPreview(false)),("Open",rt.studio.chat_open,ChatPreview(true))]);
    }
    if pixels {
        let grid = ReticleOptions::GRID_SIZE;
        let cell = ((ctx.y_bottom - y - 43. * dp) / grid as f32)
            .min(w / grid as f32)
            .min(16. * dp)
            .floor()
            .max(1.);
        let ox = cx - grid as f32 * 0.5 * cell;
        for j in 0..grid {
            for i in 0..grid {
                let (x, y) = (ox + cell * i as f32, y + cell * j as f32);
                let hit = HitRegion::new([x, y, cell, cell], HitAction::Studio(Pixel(i, j)));
                let col = if c.reticle.pixels.get(j).is_some_and(|r| r & (1 << i) != 0) {
                    rgb_u8(c.reticle.color, 1.)
                } else if hit.contains(ctx.mouse_x, ctx.mouse_y) {
                    ctx.accent
                } else if i == grid / 2 || j == grid / 2 {
                    INK_3
                } else {
                    RAISE_2
                };
                ctx.canvas.push_solid(|d| d.push_rect(x, y, cell - 1., cell - 1., col));
                ctx.ui.hits.push(hit);
            }
        }
        ctx.buttons(y + grid as f32 * cell, &[
            ("Undo", false, PixelHistory(false)), ("Redo", false, PixelHistory(true)), ("Clear", false, Clear),
        ]);
    } else if !polished && !aim && id != ModId::Nametags {
        if rt.studio.copied.is_some() {
            ctx.buttons(y, &[("Copy style", false, Copy), ("Paste style", false, Paste)]);
        } else {
            ctx.buttons(y, &[("Copy style", false, Copy)]);
        }
    }
    if id == ModId::ItemCounter {
        super::counter::tracked(ctx, rt, tel, y);
    }
    ctx.x = left;
    ctx.w = x - left - 20. * dp;
}

fn reticle_action(
    ctx: &mut SettingsRowCtx<'_, '_>,
    hit: HitRegion,
    text: &str,
    action: StudioAction,
    hot: bool,
) {
    use super::{
        detail::Part,
        icons::{self, IconKind},
        motion::{alpha, mix},
    };
    let dp = ctx.dp;
    let [x, y, w, h] = [hit.x, hit.y, hit.w, hit.h];
    let cy = y + h * 0.5;
    let slot = match action {
        StudioAction::Save => 0,
        StudioAction::Export => 1,
        _ => 2,
    };
    let hover = ctx.ui.motion.over(Part::Preset(slot), hot);
    let primary = slot == 0 || slot == 2;
    let line = if ctx.canvas.light {
        super::DARK_INK
    } else {
        super::WHITE
    };
    let accent = super::widgets::focus_ink(ctx.accent, ctx.canvas.light);
    let tint = if primary { ctx.accent } else { line };
    let amount = if primary { 0.15 } else { 0.046 };
    ctx.canvas.panel(
        [x, y, w, h],
        8. * dp,
        dp,
        alpha(tint, amount + hover * 0.10),
        alpha(tint, amount * 1.7 + hover * 0.22),
    );
    ctx.ui
        .motion
        .click_glint(ctx.canvas, &hit.action, [x, y, w, h], 8. * dp);
    let size = 13.5 * dp;
    let px = size * ((w - 34. * dp) / ctx.canvas.measure(size, true, true, text).max(1.)).min(1.);
    let tx = x + (w - ctx.canvas.measure(px, true, true, text) + 22. * dp) * 0.5;
    let cx = tx - 14. * dp;
    let ink = if primary {
        accent
    } else {
        mix(ctx.canvas.foreground(INK_2), accent, hover)
    };
    match slot {
        0 => icons::draw_icon(ctx.canvas, IconKind::Plus, cx, cy, 17. * dp, ink),
        1 => ctx.canvas.push_solid(|d| {
            d.push_rounded_border(
                cx - 7. * dp,
                cy - 7. * dp,
                10. * dp,
                10. * dp,
                2. * dp,
                false,
                alpha(ink, 0.65),
            );
            d.push_rounded_rect(
                cx - 3. * dp,
                cy - 3. * dp,
                10. * dp,
                10. * dp,
                2. * dp,
                if line == super::WHITE {
                    super::DARK_INK
                } else {
                    super::WHITE
                },
            );
            d.push_rounded_border(
                cx - 3. * dp,
                cy - 3. * dp,
                10. * dp,
                10. * dp,
                2. * dp,
                false,
                ink,
            );
        }),
        _ => icons::symbol(
            ctx.canvas,
            crate::modern_font::Symbol::Picture,
            cx,
            cy,
            16. * dp,
            ink,
        ),
    }
    ctx.canvas
        .text(tx, cy - px * 0.5, px, true, true, text, INK, false);
    ctx.ui.hits.push(hit);
}

/// Recent slots identify the saved design rather than a position in the list.
/// Imported PNGs share a single live texture, so use a picture symbol for
/// those instead of accidentally showing a different preset's image.
fn preset_strip(ctx: &mut SettingsRowCtx<'_, '_>, rt: &OverlayRuntime, y: f32) -> f32 {
    use super::{detail::Part, motion::alpha};
    let list = &rt.store.saved_reticles;
    if list.is_empty() || ctx.skip {
        return y;
    }
    if !ctx.canvas.modern_menu {
        let opts: Vec<_> = ["Recent 1", "Recent 2", "Recent 3"]
            .into_iter()
            .enumerate()
            .take(list.len())
            .map(|(i, name)| (name, false, StudioAction::Load(i)))
            .collect();
        return ctx.buttons(y, &opts);
    }
    if !ctx.query.is_empty() && !ctx.group_match && !"recent presets".contains(&ctx.query) {
        return y;
    }
    ctx.found = true;
    let dp = ctx.dp;
    let step = (ctx.w + 6. * dp) / list.len().min(3) as f32;
    let h = 34. * dp;
    let top = y + 3. * dp;
    if top + h < ctx.y_top || top > ctx.y_bottom {
        return y + 41. * dp;
    }
    for (i, saved) in list.iter().take(3).enumerate() {
        let x = ctx.x + i as f32 * step;
        let w = step - 6. * dp;
        let cy = top + h / 2.;
        let hit = HitRegion::new([x, top, w, h], HitAction::Studio(StudioAction::Load(i)));
        let hot = hit.contains(ctx.mouse_x, ctx.mouse_y);
        let t = ctx.ui.motion.over(Part::Preset(i + 3), hot);
        let line = if ctx.canvas.light {
            super::DARK_INK
        } else {
            super::WHITE
        };
        ctx.canvas.panel(
            [x, top, w, h],
            8. * dp,
            dp,
            alpha(line, 0.048 + 0.07 * t),
            alpha(ctx.accent, 0.16 + 0.5 * t),
        );
        let name = match saved.reticle.style {
            CrosshairStyle::Plus => "Plus",
            CrosshairStyle::Dot => "Dot",
            CrosshairStyle::Circle => "Circle",
            CrosshairStyle::Pixels => "Pixels",
            CrosshairStyle::Png => "Image",
        };
        let label = format!("{name}  ·  {} px", saved.reticle.size);
        let px = 13. * dp;
        let px = px * ((w - 39. * dp) / ctx.canvas.measure(px, true, true, &label).max(1.)).min(1.);
        let tx = x + (w - ctx.canvas.measure(px, true, true, &label) + 29. * dp) * 0.5;
        let cx = tx - 18. * dp;
        ctx.canvas.push_solid(|d| {
            d.push_rounded_rect(
                cx - 12. * dp,
                cy - 12. * dp,
                24. * dp,
                24. * dp,
                6. * dp,
                alpha(super::DARK_INK, 0.84),
            )
        });
        if saved.reticle.style == CrosshairStyle::Png {
            super::icons::symbol(
                ctx.canvas,
                crate::modern_font::Symbol::Picture,
                cx,
                cy,
                16. * dp,
                super::WHITE,
            );
        } else {
            let size = saved.reticle.size.max(1) as f32;
            reticle(
                ctx.canvas,
                cx,
                cy,
                saved,
                dp * (15. / size).min(1.25),
                rgb_u8(saved.reticle.color, 1.),
            );
        }
        ctx.canvas
            .text(tx, cy - px * 0.5, px, true, true, &label, INK, false);
        ctx.ui.hits.push(hit);
    }
    y + 41. * dp
}

pub(super) fn crosshair(ctx: &mut SettingsRowCtx<'_, '_>, rt: &OverlayRuntime, c: &ModConfig, mut y: f32) -> f32 {
    use CrosshairStyle::*;
    use StudioAction::*;
    let id = ModId::Crosshair;
    let style = c.reticle.style;
    y = ctx.section(y, "RETICLE");
    y = ctx.seg_row(
        y,
        "Shape",
        &["Plus", "Dot", "Circle", "Pixels", "Image"],
        style as usize,
        style != Plus,
        id,
        SegField::CrosshairStyle,
    );
    if style == Pixels {
        y = ctx.buttons(y, &[
            ("Mirror X", rt.studio.pixels.mirror[0], Mirror(0)),
            ("Mirror Y", rt.studio.pixels.mirror[1], Mirror(1)),
            ("Import image", false, Import),
        ]);
    } else if style==Png && !c.reticle.png.is_empty() {
        y=ctx.buttons(y,&[
            ("Replace image",false,Import),
            ("Remove background",c.reticle.cutout,Cutout),
            ("Edit as pixels",false,TraceImage),
        ]);
    } else if style == Png && !(ctx.ui.grouped_settings && ctx.canvas.modern_menu) {
        y=ctx.buttons(y,&[("Import image",false,Import)]);
    }
    y = ctx.slider_row(
        y,
        "Size",
        (c.reticle.size as f32 - ReticleOptions::MIN_SIZE as f32)
            / (ReticleOptions::MAX_SIZE - ReticleOptions::MIN_SIZE) as f32,
        &format!("{} px", c.reticle.size),
        c.reticle.size != ctx.defaults.reticle.size,
        id,
        SliderTarget::CrosshairSize,
    );
    y = ctx.fine(y, id, c, Field::Opacity, "Opacity");
    if style != Png {
        y = ctx.color_row(
            y,
            "Color",
            c.reticle.color,
            c.style.chroma,
            c.reticle.color != ctx.defaults.reticle.color || c.style.chroma != ctx.defaults.style.chroma,
            id,
            ColorField::CrosshairColor,
            true,
        );
    }
    if style == Plus {
        y = ctx.slider_row(
            y,
            "Gap",
            c.reticle.gap as f32 / ReticleOptions::MAX_GAP as f32,
            &format!("{} px", c.reticle.gap),
            c.reticle.gap != ctx.defaults.reticle.gap,
            id,
            SliderTarget::CrosshairGap,
        );
    }
    if matches!(style, Plus | Circle) {
        y = ctx.fine(y, id, c, Field::Thickness, "Thickness");
        y = ctx.choice(
            y,
            c,
            Field::Center,
            "Center dot",
            if style == Circle {
                &["On", "Off"]
            } else {
                &["Off", "On"]
            },
        );
    }
    if !matches!(style, Png | Pixels) {
        y = ctx.fine(y, id, c, Field::Outline, "Outline");
        if c.val(Field::Outline) > 0 {
            y = ctx.color_row(
                y,
                "Outline color",
                c.style.edge_color,
                false,
                c.style.edge_color != ctx.defaults.style.edge_color,
                id,
                ColorField::Edge,
                false,
            );
        }
    }
    y = ctx.section(y, "PRESETS   /   CTRL+V TO IMPORT");
    y = ctx.buttons(y, &[("Save preset", false, Save), ("Copy code", false, Export)]);
    y = preset_strip(ctx,rt,y);
    y
}

// A single row edits both sides of the actual value. Drafts are scoped
// to this page and shown in the live widget before they are committed.
fn text_options(ctx: &mut SettingsRowCtx<'_, '_>, rt: &OverlayRuntime, c: &ModConfig, y: f32) -> f32 {
    if ctx.skip || !(ctx.query.is_empty() || ctx.group_match ||
        "text label prefix suffix brackets format".contains(&ctx.query)) {
        return y;
    }
    ctx.found = true;
    let dp = ctx.dp;
    let gap = 6. * dp;
    let bracket_w = (81. * dp).min(ctx.w * 0.25);
    let w = (ctx.w - bracket_w - gap * 2.) * 0.5;
    let top = y + 5. * dp;
    let h = 32. * dp;
    if top + h >= ctx.y_top && top <= ctx.y_bottom {
        for (i, label) in ["Prefix", "Suffix"].into_iter().enumerate() {
            let x = ctx.x + i as f32 * (w + gap);
            let edit = rt.studio.label_edit.as_ref().filter(|e| e.id == ctx.id && e.suffix == (i == 1));
            let hit = HitRegion { x, y: top, w, h, action: HitAction::Studio(StudioAction::Label(i==1)) };
            let hot = hit.contains(ctx.mouse_x,ctx.mouse_y);
            let edge = if edit.is_some() { ctx.accent } else { super::motion::alpha(INK_2, if hot {0.6} else {0.24}) };
            ctx.canvas.panel([x,top,w,h], 8.*dp, dp, super::motion::alpha(INK_2, 0.085), edge);
            let px = 13.*dp;
            let name_w = ctx.canvas.text(x+10.*dp, top+9.*dp, px, false, true, label, INK_2, false);
            let start = x+name_w+18.*dp;
            let room = (x+w-start-9.*dp).max(dp);
            let value = edit.map_or(c.label_parts(ctx.id)[i], |e| e.text.as_str());
            let mut shown = if value.is_empty() && edit.is_none() { "—" } else { value };
            while !shown.is_empty() && ctx.canvas.measure(px,true,true,shown) > room-2.*dp {
                shown = &shown[shown.chars().next().unwrap().len_utf8()..];
            }
            let width = ctx.canvas.measure(px,true,true,shown);
            if let Some(e) = edit {
                ctx.canvas.push_solid(|d| {
                    if e.selected && width > 0. {
                        d.push_rounded_rect(start-2.*dp,top+6.*dp,width+4.*dp,h-12.*dp,3.*dp,
                            super::motion::alpha(ctx.accent,0.28));
                    } else {
                        d.push_rect(start+width+dp,top+8.*dp,dp.max(1.),16.*dp,ctx.accent);
                    }
                });
            }
            ctx.canvas.text(start,top+9.*dp,px,true,true,shown,INK,false);
            ctx.ui.hits.push(hit);
        }
        ctx.button([ctx.x+ctx.w-bracket_w,top,bracket_w,h],"Brackets",c.hud.brackets,StudioAction::Brackets);
    }
    y + 42.*dp
}

pub(super) fn specific(
    ctx: &mut SettingsRowCtx<'_, '_>,
    rt: &OverlayRuntime,
    id: ModId,
    c: &ModConfig,
    mut y: f32,
) -> f32 {
    use ModId::*;
    use StudioAction::*;
    let off_on = &["Off", "On"];
    if matches!(id, Clock | Coordinates) || ((id.is_readout() || matches!(id, Cps | Fps | Ping)) && c.hud.show_label) {
        y = text_options(ctx, rt, c, y);
    }
    let sliders: &[(Field, &str)] = match id {
        Keystrokes => {
            y = ctx.section(y, "KEY LABELS & WIDTH");
            let mut names: Vec<_> = ["W","A","S","D","LMB","RMB","Space"].into_iter().map(str::to_owned).collect();
            names.extend(c.keystrokes.keys.iter().take(6).map(|k| crate::overlay_state::pretty_key_name(k)));
            let active = rt.studio.cap.min(names.len()-1);
            let caps: Vec<_> = names.iter().enumerate().map(|(i,name)|
                (name.as_str(),active==i,ChooseCap(i))).collect();
            y = ctx.buttons(y,&caps[..7]);
            let mut extra = caps[7..].to_vec();
            if caps.len() < 13 {
                extra.push((if rt.studio.capture == Some(id) {"Press key"} else {"+ Key"},false,Bind));
            }
            y=ctx.buttons(y,&extra);
            let draft=rt.studio.label_edit.as_ref().filter(|e|e.key==Some(active));
            let shown = if let Some(e)=draft {format!("Label   {}_",e.text)}
                else {format!("Label   {}",c.keystrokes.caption(active,&names[active]))};
            let mut actions = vec![(shown.as_str(),draft.is_some(),NameCap(active))];
            let columns = c.val(Field::KeyColumns) as usize + 1;
            let single_extra = active >= 7 && (columns == 1 ||
                ((active-7)/columns)*columns + 8 >= caps.len());
            if active != 6 && !single_extra {
                actions.push(("Wide",c.keystrokes.wide(active),WidenCap(active)));
            }
            actions.push(("Reset key",false,ResetCap(active)));
            if active>=7 { actions.push(("Remove",false,RemoveKey(active-7))); }
            y=ctx.buttons(y,&actions);
            if caps.len()>7 {
                y=ctx.choice(y,c,Field::KeyColumns,"Extra columns",&["1","2","3"]);
            }
            y=ctx.section(y,"KEY STYLE");
            &[
                (Field::KeySize, "Key size"),
                (Field::Gap, "Key spacing"),
                (Field::KeySpeed, "Animation speed"),
            ]
        }
        Cps => {
            if c.hud.cps_both_buttons {
                y = ctx.choice(y, c, Field::Vertical, "Layout", &["Row", "Column"]);
            }
            &[]
        }
        Fps => {
            y = ctx.choice(y, c, Field::FpsStats, "Statistics", &["Off","Avg","1% low","Both"]);
            &[(Field::LowFps, "Warn below"), (Field::Refresh, "Update interval")]
        }
        Ping => &[(Field::HighPing, "Warn above"), (Field::Refresh, "Update interval")],
        Zoom => {
            y = ctx.choice(y, c, Field::Wheel, "Adjust with wheel", off_on);
            &[(Field::ZoomSpeed, "Zoom speed"), (Field::Sensitivity, "Mouse sensitivity")]
        }
        ArmorStatus => {
            y = ctx.choice(y, c, Field::Icons, "Equipment", &["Text", "Icons"]);
            y = ctx.choice(y, c, Field::Vertical, "Layout", &["Column", "Row"]);
            y = ctx.choice(y, c, Field::Bars, "Durability bars", off_on);
            y = ctx.choice(y, c, Field::Held, "Held item", off_on);
            &[(Field::Warning, "Warn below")]
        }
        PotionEffects => {
            y = ctx.choice(y, c, Field::Icons, "Effect icons", off_on);
            y = ctx.choice(y, c, Field::Sort, "Sort by", &["Default", "Duration"]);
            y = ctx.choice(y, c, Field::Reverse, "Order", &["Normal", "Reverse"]);
            &[(Field::Countdown, "Pulse below")]
        }
        ItemCounter => {
            y = ctx.choice(y,c,Field::HideZero,"Hide empty stacks",&["Off","On"]);
            &[(Field::LowCount, "Warn at or below")]
        }
        ColorCorrection => {
            let current = [c.custom.saturation, c.custom.contrast, c.custom.temperature,
                c.val(Field::Gamma), c.val(Field::Vibrance), c.val(Field::Exposure),
                c.val(Field::Highlights), c.val(Field::Shadows)];
            y = ctx.buttons(
                y,
                &[
                    ("Neutral", GRADES[0] == current, Grade(0)),
                    ("Vivid", GRADES[1] == current, Grade(1)),
                    ("Warm", GRADES[2] == current, Grade(2)),
                    ("Cool", GRADES[3] == current, Grade(3)),
                ],
            );
            &[
                (Field::Gamma, "Gamma"),
                (Field::Vibrance, "Vibrance"),
                (Field::Exposure, "Exposure"),
                (Field::Highlights, "Highlights"),
                (Field::Shadows, "Shadows"),
            ]
        }
        Particles => {
            if ctx.detail_mode {
                y = ctx.section(y, "DENSITY BY EFFECT");
            }
            &[
            (Field::Crit, "Critical hits"),
            (Field::Magic, "Magic hits"),
            (Field::Potions, "Potion effects"),
            (Field::Debris, "Block debris"),
            ]
        },
        Hotbar => {
            y = ctx.color_row(
                y,
                "Slot border",
                c.style.edge_color,
                false,
                false,
                id,
                ColorField::Edge,
                false,
            );
            &[
                (Field::SlotSize, "Slot size"),
                (Field::SlotGap, "Slot spacing"),
                (Field::Border, "Border width"),
            ]
        }
        ScoreboardTweaks if !c.scoreboard.hidden => {
            y = ctx.slider_row(
                y,
                "Background opacity",
                c.style.bg_opacity.min(90) as f32 / 90.,
                &format!("{}%", c.style.bg_opacity),
                false,
                id,
                SliderTarget::BgOpacity,
            );
            if [c.x,c.y]==id.meta().default_pos {
                y=ctx.fine(y,id,c,Field::SidebarX,"Horizontal");
                y=ctx.fine(y,id,c,Field::SidebarY,"Vertical");
            }else{
                y=ctx.buttons(y,&[("Reset sidebar position",false,StudioAction::RestorePosition)]);
            }
            &[(Field::RowGap, "Line spacing")]
        }
        ChatTweaks => {
            if c.chat.timestamps {
                y = ctx.choice(y, c, Field::Stamp, "Time format", &["Seconds", "24 h", "12 h"]);
            }
            &[(Field::ChatAlpha, "Background opacity"), (Field::RowGap, "Line spacing")]
        }
        _ => &[],
    };
    for &(f, name) in sliders {
        y = ctx.fine(y, id, c, f, name);
    }
    y
}

pub(super) fn advanced(
    ctx: &mut SettingsRowCtx<'_, '_>,
    rt: &OverlayRuntime,
    id: ModId,
    c: &ModConfig,
    mut y: f32,
) -> f32 {
    use StudioAction::*;
    let open = rt.studio.advanced == Some(id) || !ctx.query.is_empty();
    let advanced = (if open { "Hide advanced style" } else { "Advanced style" }, open, Advanced);
    if ctx.detail_mode && ctx.group_layer.is_some() {
        y=ctx.section(y,"ADVANCED STYLE");
    } else if matches!(id, ModId::ItemCounter | ModId::PlayerPreview) {
        let step = 148. * ctx.dp;
        let x = ctx.x + ctx.w - step;
        let top = y + 10. * ctx.dp;
        let mut button = |at, label, on, action| {
            ctx.button([at, top, step - 6. * ctx.dp, 32. * ctx.dp], label, on, action);
        };
        button(x, advanced.0, advanced.1, advanced.2);
        if rt.studio.copied.is_some() {
            button(x - step, "Paste style", false, Paste);
            button(x - 2. * step, "Copy style", false, Copy);
        } else {
            button(x - step, "Copy style", false, Copy);
        }
        y += 50. * ctx.dp;
    } else {
        y = ctx.buttons(y, &[advanced]);
    }
    if !open && !(ctx.detail_mode && ctx.group_layer.is_some() && !ctx.skip) {
        return y;
    }
    if super::instruments::visibility_controls(id) {
        y=ctx.choice(y,c,Field::HudWorld,"Show in",&["Always","Singleplayer","Multiplayer"]);
        y=ctx.choice(y,c,Field::HideOnDebug,"Hide with F3",&["Off","On"]);
        y=ctx.choice(y,c,Field::HideOnChat,"Hide while chatting",&["Off","On"]);
    }
    if !matches!(id, ModId::InventoryHud | ModId::PlayerPreview) {
        y = ctx.fine(y, id, c, Field::FontSize, "Text size");
    }
    if id.is_readout() || matches!(id, ModId::Cps | ModId::ReachCombo | ModId::Coordinates) {
        y = ctx.choice(y, c, Field::Align, "Text alignment", &["Left", "Center", "Right"]);
    }
    if id != ModId::Keystrokes {
        y = ctx.fine(y, id, c, Field::Padding, "Padding");
    }
    y = ctx.fine(y, id, c, Field::Radius, "Corner radius");
    y = ctx.fine(y, id, c, Field::Border, "Border width");
    if c.val(Field::Border) > 0 {
        y = ctx.color_row(
            y,
            "Border color",
            c.style.edge_color,
            false,
            false,
            id,
            ColorField::Edge,
            false,
        );
        y = ctx.fine(y, id, c, Field::BorderAlpha, "Border opacity");
    }
    ctx.fine(y, id, c, Field::Blur, "World blur")
}

pub(super) fn backdrop(canvas: &mut Canvas<'_>, c: &ModConfig, rect: [f32; 4], scale: f32, col: [f32; 4]) {
    let [x, y, w, h] = rect;
    let r = (c.val(Field::Radius) as f32 * scale).min(w.min(h) / 2.);
    let edge = rgb_u8(c.style.edge_color, c.val(Field::BorderAlpha) as f32 / 100.);
    let mut span = 0..0;
    canvas.push_solid(|d| {
        let start = d.vertices.len();
        if col[3] > 0.005 {
            d.push_rounded_rect(x, y, w, h, r, col);
            if let Some(end)=c.style.gradient_end {
                let other=rgb_u8(end,col[3]);
                for v in &mut d.vertices[start..] {
                    let t=((v.pos[0]-x)/w.max(1.)).clamp(0.,1.);
                    v.color=super::motion::mix(col,other,t);
                }
            }
        }
        for i in 0..(c.val(Field::Border) as f32 * scale).ceil() as i32 {
            let a = i as f32;
            if 2. * a >= w.min(h) {
                break;
            }
            d.push_rounded_border(x + a, y + a, w - 2. * a, h - 2. * a, (r - a).max(0.), false, edge);
        }
        span=start..d.vertices.len();
    });
    if !span.is_empty() {
        canvas.backdrop_span=Some(super::hud_panels::Span{batch:canvas.batches.batches.len()-1,start:span.start,end:span.end});
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_profile_and_preset_round_trip() {
        let mut rt = OverlayRuntime::new(Default::default());
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::Crosshair);
        let c = rt.store.profile_mut().get_mut(ModId::Crosshair);
        c.enabled = true;
        c.reticle.style = CrosshairStyle::Png;
        let payload = encode_base64url(&[128; 4096]);
        c.reticle.png = payload.clone();
        c.set(Field::Opacity, 55);
        let mut out = OverlayActionOutput::default();
        act(&mut rt, StudioAction::Export, 0., &mut out);
        let code = rt.export_active_profile_share_code().unwrap();
        let mut other = OverlayRuntime::new(Default::default());
        other.import_profile_share_code(&code, 0.).unwrap();
        assert_eq!(other.store.profile().get(ModId::Crosshair).reticle.png, payload);
        let c = rt.store.profile_mut().get_mut(ModId::Crosshair);
        c.enabled = false;
        c.reticle.png.clear();
        let pasted = OverlayInput {
            paste_text: out.copy_to_clipboard.as_deref(),
            ..Default::default()
        };
        assert!(input(&mut rt, &Default::default(), &pasted));
        let c = rt.store.profile().get(ModId::Crosshair);
        assert_eq!(c.reticle.png, payload);
        assert_eq!(c.val(Field::Opacity), 55);
        assert!(!c.enabled);
    }
    #[test]
    fn grid_paints_and_erases_without_changing_other_styles() {
        let mut rt = OverlayRuntime::new(Default::default());
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::Crosshair);
        rt.store.profile_mut().get_mut(ModId::Crosshair).reticle.style = CrosshairStyle::Pixels;
        let mut ui = OverlayUiState::default();
        build_overlay_full_batches(
            &mut rt,
            &mut ui,
            &Default::default(),
            ScaledResolution::new(1280, 720, 2, false),
            0.,
            0.,
            None,
        );
        let cells: Vec<_> = ui
            .hits
            .iter()
            .filter(|h| matches!(h.action, HitAction::Studio(StudioAction::Pixel(..))))
            .collect();
        assert_eq!(cells.len(), 225);
        for expected in [3, 0] {
            for (i, h) in cells[..2].iter().enumerate() {
                let click = OverlayInput {
                    left_pressed: i == 0,
                    left_down: true,
                    mouse_x: h.x + h.w / 2.,
                    mouse_y: h.y + h.h / 2.,
                    display_width: 1280,
                    display_height: 720,
                    ..Default::default()
                };
                handle_overlay_input(&mut rt, &ui, &click, "");
            }
            assert_eq!(rt.store.profile().get(ModId::Crosshair).reticle.pixels[0], expected);
            handle_overlay_input(&mut rt, &ui, &OverlayInput::default(), "");
        }
    }
    #[test]
    fn copy_style_leaves_layout_and_data_intact() {
        let mut rt = OverlayRuntime::new(Default::default());
        let src = rt.store.profile_mut().get_mut(ModId::Cps);
        src.set(Field::Border, 99);
        src.style.edge_color = [25, 50, 100];
        rt.active_mod_settings = Some(ModId::Cps);
        act(&mut rt, StudioAction::Copy, 0., &mut Default::default());
        rt.active_mod_settings = Some(ModId::ItemCounter);
        let old = rt.store.profile().get(ModId::ItemCounter).clone();
        act(&mut rt, StudioAction::Paste, 0., &mut Default::default());
        let target = rt.store.profile().get(ModId::ItemCounter);
        assert_eq!(target.val(Field::Border), 4);
        assert_eq!(target.style.edge_color, [25, 50, 100]);
        assert_eq!(target.hud.counter_items, old.hud.counter_items);
        assert_eq!((target.x, target.y, target.scale), (old.x, old.y, old.scale));
        act(&mut rt, StudioAction::Order(1, -1), 0., &mut Default::default());
        assert_eq!(
            rt.store.profile().get(ModId::ItemCounter).hud.counter_items[0],
            old.hud.counter_items[1]
        );
    }
    #[test]
    fn old_profiles_load_without_overwriting_local_files() {
        use crate::overlay_state::OverlayStore;
        let mut data = serde_json::to_value(OverlayStore::default()).unwrap();
        data.as_object_mut().unwrap().remove("saved_reticles");
        if let Some(path) = std::env::var_os("VALKYRIA_PROFILE_TEST_FILE") {
            data = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        }
        let mut store: OverlayStore = serde_json::from_value(data).unwrap();
        let previous = store.active_profile.clone();
        store.sanitize();
        assert_eq!(previous, store.active_profile);
        let mut runtime = OverlayRuntime::new(store);
        let code = runtime.export_active_profile_share_code().unwrap();
        let original = runtime.store.profile().clone();
        runtime.import_profile_share_code(&code, 1.).unwrap();
        assert_eq!(&original, runtime.store.profile());
    }
}

pub(super) fn layer_controls(ctx:&mut SettingsRowCtx<'_, '_>,rt:&OverlayRuntime,id:ModId,cfg:&ModConfig,mut y:f32)->f32{
    use StudioAction::*;
    use Field as F;
    match id {
        ModId::Picture=>{
            y=ctx.section(y,"IMAGE");
            let label=if cfg.picture_id.is_empty(){"Import image"}else if rt.picture.error{"Relink image"}else{"Replace image"};
            if cfg.picture_id.is_empty() {y=ctx.buttons(y,&[(label,true,PictureImport)])}
            else {y=ctx.buttons(y,&[(label,true,PictureImport),("Clear",false,PictureClear)])}
            y=ctx.fine(y,id,cfg,F::PictureWidth,"Width");
            y=ctx.fine(y,id,cfg,F::PictureAlpha,"Opacity");
            y=ctx.choice(y,cfg,F::PictureSharp,"Sampling",&["Smooth","Sharp pixels"]);
        }
        ModId::TabList=>{
            y=ctx.section(y,"PLAYER LIST");
            y=ctx.choice(y,cfg,F::TabPing,"Latency",&["Off","Bars","Numbers"]);
            for (field,name) in [(F::TabHeads,"Player heads"),(F::TabHeader,"Header"),(F::TabFooter,"Footer")] {
                y=ctx.choice(y,cfg,field,name,&["Off","On"]);
            }
            y=ctx.fine(y,id,cfg,F::TabRows,"Rows per column");
            y=ctx.fine(y,id,cfg,F::TabLimit,"Player limit");
            y=ctx.section(y,"BACKGROUND");
            y=ctx.fine(y,id,cfg,F::TabAlpha,"Panel opacity");
            y=ctx.fine(y,id,cfg,F::TabRowAlpha,"Row opacity");
        }
        ModId::CustomText=>{
            y=ctx.section(y,"TEMPLATE");
            let edit=rt.studio.label_edit.as_ref().filter(|e|e.id==id);
            let text=edit.map_or(cfg.template.as_str(),|e|e.text.as_str());
            let mut shown=if text.is_empty(){"Type a label".to_string()}else{text.to_string()};
            let mut clipped=false;
            while shown.chars().count()>1 && ctx.canvas.measure(13.*ctx.dp,true,true,&shown)>ctx.w-42.*ctx.dp {
                shown.remove(0);clipped=true;
            }
            if clipped {shown.insert_str(0,"...");}
            if edit.is_some(){shown.push('|');}
            y=ctx.buttons(y,&[(&shown,edit.is_some(),Label(false))]);
            y=ctx.buttons(y,&[("+ FPS",false,Token("{fps}")),("+ Ping",false,Token("{ping}")),("+ Time",false,Token("{time}")),("+ XYZ",false,Token("{xyz}"))]);
            y=ctx.buttons(y,&[("+ Speed",false,Token("{speed}")),("+ Facing",false,Token("{facing}")),("+ Biome",false,Token("{biome}")),("+ World time",false,Token("{world}"))]);
            y=ctx.buttons(y,&[("+ Health",false,Token("{health}")),("+ Food",false,Token("{food}")),("+ Session",false,Token("{session}")),("+ Frame",false,Token("{frame}"))]);
        }
        _=>{}
    }
    y
}
