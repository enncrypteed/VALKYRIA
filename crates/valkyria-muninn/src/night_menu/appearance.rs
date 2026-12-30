//! Local title-screen preferences and the Settings popover.
use super::{NightMenu, Scene, model, studio::Exhibit, valley};
use glam::{Vec3, vec3};
use valkyria_assets::RgbaTexture;
use valkyria_render::{FrameExtras, FrameInput};
use valkyria_ui::menus::{TitleColors, TitleTheme};
use valkyria_ui::modern_font::{ModernFontAtlas, PINNED_MODERN_FONT_ATLAS_KEY};
use valkyria_ui::options_view::ButtonStyle;
use valkyria_ui::overlay_state::MenuStyle;
use valkyria_ui::{
    ScaledResolution, ScreenDrawBatches, ScreenTexture, UiDrawList, quad::measure_text,
};
use valkyria_world::ClientWorld;
use serde::{Deserialize, Serialize};

use std::{
    fs,
    path::Path,
    sync::{Arc, mpsc},
};

pub(super) const ROTATION_SECONDS: f64 = 45.;
const PREFS: &str = "menu_appearance.json";
const PHOTO: &str = "menu_background.png";
type Photo = Arc<RgbaTexture>;
type PhotoResult = Result<Option<Photo>, &'static str>;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub(super) hide_player: bool,
    pub(super) rotate: bool,
    pub(super) theme: Option<TitleTheme>,
    pub(super) night: bool,
    matched: Option<GuiColors>,
}

#[derive(Default)]
pub(super) struct Panel {
    pub(super) open: bool,
    pub(super) design: bool,
    pub(super) launcher_theme: TitleTheme,
    uploaded: bool,
    pub(super) settings: Preferences,
    pub(super) photo: Option<Photo>,
    gui_card: [u8; 3],
    anim: PanelMotion,

    pending: Option<mpsc::Receiver<PhotoResult>>,
    pub(super) status: &'static str,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct GuiColors {
    card: [u8; 3],
    accent: [u8; 3],
}
impl GuiColors {
    fn ink(rgb: [u8; 3]) -> [f32; 4] {
        let [r, g, b] = rgb.map(|v| v as f32 / 255.);
        [r, g, b, 1.]
    }
    fn theme(self) -> TitleTheme {
        let [r, g, b, _] = Self::ink(self.card);
        if r * 0.299 + g * 0.587 + b * 0.114 > 0.54 {
            TitleTheme::Light
        } else {
            TitleTheme::Black
        }
    }
}
const PANEL_W: f32 = 240.;
const PANEL_H: f32 = 306.;
const ATLAS: u64 = valkyria_ui::menus::TITLE_WORLD_ATLAS;

fn panel_scale(res: ScaledResolution) -> f32 {
    // At 1280x720, GUI scale 2, the panel uses 370x471 physical pixels.
    // Keep controls usable on smaller displays and avoid crowding the preview.
    let width =
        (res.scaled_width as f32 / 508.).min((res.scaled_height as f32 / 610.).clamp(0.77, 1.12));
    let height = (res.scaled_height as f32 - 40.) / PANEL_H;
    width.min(height).max(0.1)
}
fn local_point([x, y]: [f32; 2], scale: f32) -> [f32; 2] {
    [7. + (x - 7.) / scale, 29. + (y - 29.) / scale]
}

const NORMAL: [f32; 4] = [0.93, 0.94, 1., 1.];
const INK: [f32; 4] = [0.04, 0.05, 0.09, 1.];

struct Labels<'a> {
    list: UiDrawList,
    font: Option<&'a ModernFontAtlas>,
    scale: f32,
    offset: [f32; 2],
}

impl Labels<'_> {
    fn icon(&mut self, name: &str, x: f32, y: f32, size: f32, color: [f32; 4]) {
        if self.font.is_none() {
            return;
        }
        let px = (size * self.scale).round();
        if let Some(uv) = valkyria_ui::modern_font::menu_icon_uv(name, px) {
            self.list.push_textured_rect(
                (self.offset[0] + x * self.scale - px * 0.5).round(),
                (self.offset[1] + y * self.scale - px * 0.5).round(),
                px,
                px,
                uv,
                color,
            );
        }
    }
    fn label(&mut self, label: &str, x: f32, y: f32, size: f32, bold: bool, ink: [f32; 4]) {
        if let Some(font) = self.font {
            font.push_label(
                &mut self.list,
                self.offset[0] + x * self.scale,
                self.offset[1] + y * self.scale,
                size * self.scale,
                bold,
                label,
                ink,
            );
        } else {
            self.at(label, x, y, ink);
        }
    }
    fn width(&self, label: &str) -> f32 {
        self.font.map_or_else(
            || measure_text(1., label),
            |font| font.measure_text(10.5, true, label),
        )
    }

    fn at(&mut self, label: &str, x: f32, mid: f32, color: [f32; 4]) {
        if let Some(font) = self.font {
            font.push_label(
                &mut self.list,
                self.offset[0] + x * self.scale,
                self.offset[1] + mid * self.scale,
                10.5 * self.scale,
                true,
                label,
                color,
            );
        } else {
            self.list
                .push_text(x.round(), (mid - 4.).round(), 1., label, color, false);
        }
    }

    fn center(&mut self, label: &str, [x, y, w, h]: [f32; 4], color: [f32; 4]) {
        self.at(label, x + (w - self.width(label)) * 0.5, y + h * 0.5, color);
    }
}

// Shared Right Shift painters use physical pixel units, including their strokes.
fn physical(list: &mut UiDrawList, scale: f32, draw: impl FnOnce(&mut UiDrawList)) {
    let start = list.vertices.len();
    draw(list);
    for v in &mut list.vertices[start..] {
        v.pos = v.pos.map(|x| x / scale);
    }
}

fn surface(
    bg: &mut UiDrawList,
    [x, y, w, h]: [f32; 4],
    radius: f32,
    fill: [f32; 4],
    edge: [f32; 4],
    scale: f32,
) {
    bg.push_rounded_rect(x, y, w, h, radius, fill);
    if radius > 0. {
        // SDF corners use a physical-pixel stroke. Compute the straight edges at the same scale.
        let first = bg.vertices.len();
        bg.push_rounded_border(
            x * scale,
            y * scale,
            w * scale,
            h * scale,
            radius * scale,
            false,
            edge,
        );
        for v in &mut bg.vertices[first..] {
            v.pos = v.pos.map(|p| p / scale);
        }
    } else {
        bg.push_border(x, y, w, h, 0.65, edge);
    }
}

impl Panel {
    fn height(&self) -> f32 {
        if self.design { 176. } else { PANEL_H }
    }
    pub(super) fn theme(&self) -> TitleTheme {
        self.settings.theme.unwrap_or(self.launcher_theme)
    }

    pub(super) fn upload_thumbnails(&mut self, frame: &mut FrameExtras) {
        if self.design || self.uploaded {
            return;
        }
        let mut atlas = image::load_from_memory(include_bytes!("../../assets/title-worlds.png"))
            .expect("bundled world previews")
            .into_rgba8();
        let (w, h) = atlas.dimensions();
        for (x, y, px) in atlas.enumerate_pixels_mut() {
            let dx = ((x % 192) as f32 - 95.5).abs() - 82.;
            let dy = ((y % 108) as f32 - 53.5).abs() - 40.;
            px[3] = ((13.5 - dx.max(0.).hypot(dy.max(0.))).clamp(0., 1.) * 255.) as u8;
        }
        frame
            .keyed_ui_icon_uploads
            .push((ATLAS, w, h, atlas.into_raw()));
        self.uploaded = true;
    }
    pub(super) fn save(&mut self) {
        let saved = serde_json::to_vec_pretty(&self.settings)
            .map_err(std::io::Error::other)
            .and_then(|bytes| {
                fs::create_dir_all(&crate::paths().valk)?;
                valkyria_core::storage::atomic_write(&crate::paths().valk.join(PREFS), &bytes)
            });
        if saved.is_err() {
            self.status = "Cannot save settings";
        }
    }
}

pub(super) fn load_png(path: &Path, import: bool) -> PhotoResult {
    let decoded = crate::user_image::decode(path, 8192, 8192, 4096)?;
    let mut img = if decoded.width().max(decoded.height()) > 4096 {
        decoded.thumbnail(4096, 4096).into_rgba8()
    } else {
        decoded.into_rgba8()
    };
    if img.pixels().all(|p| p[3] == 0) {
        return Err("Image is transparent");
    }
    // Flatten onto charcoal so transparent pixels never reveal the world clear color.
    for p in img.pixels_mut() {
        if p[3] < 255 {
            let a = u32::from(p[3]);
            for i in 0..3 {
                p[i] = ((u32::from(p[i]) * a + 14 * (255 - a)) / 255) as u8;
            }
            p[3] = 255;
        }
    }
    if import {
        fs::create_dir_all(&crate::paths().valk).map_err(|_| "Cannot save PNG")?;
        let temp = crate::paths()
            .valk
            .join(format!("{PHOTO}.{}.tmp", std::process::id()));
        img.save_with_format(&temp, image::ImageFormat::Png)
            .map_err(|_| "Cannot save PNG")?;
        fs::rename(&temp, crate::paths().valk.join(PHOTO)).map_err(|_| "Cannot replace PNG")?;
    }
    Ok(Some(Arc::new(RgbaTexture {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })))
}

// Use the existing far-sky texture pass with a camera-facing, aspect-fill quad.
// UVs stay fixed as the title camera moves. The player still draws in front.
pub(super) fn background(
    frame_extras: &mut FrameExtras,
    photo: &Photo,
    view: &model::View,
    res: ScaledResolution,
) {
    let (yaw, pitch) = valkyria_render::mc_yaw_pitch_to_camera(view.yaw, view.pitch);
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let forward = vec3(cy * cp, sp, sy * cp);
    let right = forward.cross(Vec3::Y).normalize();
    let down = forward.cross(right);
    let aspect = res.display_width as f32 / res.display_height.max(1) as f32;
    let ratio = photo.width as f32 / photo.height as f32;
    let half = 32. * (model::FOV.to_radians() * 0.5).tan() * 1.0001;
    frame_extras.panorama = Some(photo.clone());
    valley::quad(
        &mut frame_extras.end_sky_verts,
        &mut frame_extras.end_sky_indices,
        view.eye + forward * 32.,
        right * half * aspect.max(ratio),
        down * half * (aspect / ratio).max(1.),
        [1., 1.],
        1.,
    );
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Tab(bool),
    Close,
    Exhibit(Exhibit),
    Scene(Scene),
    Browse,
    Player,
    Night,
    Theme(TitleTheme),
    MatchGui,
    Rotate,
}
use Action::{Browse, Player};
type Rect = [f32; 4];
const TABS: [(Action, Rect); 3] = [
    (Action::Tab(false), [21., 67., 105., 21.]),
    (Action::Tab(true), [128., 67., 105., 21.]),
    (Action::Close, [214., 37., 21., 21.]),
];
const WORLD_CARDS: [Action; 9] = [
    Action::Scene(Scene::Castle),
    Action::Scene(Scene::Cathedral),
    Action::Scene(Scene::Lake),
    Action::Scene(Scene::Sakura),
    Action::Scene(Scene::Frost),
    Action::Scene(Scene::Dunes),
    Action::Exhibit(Exhibit::Harbor),
    Action::Exhibit(Exhibit::Farm),
    Action::Exhibit(Exhibit::Heartwood),
];
const WORLD_ROWS: [(Action, Rect); 5] = [
    (Action::Scene(Scene::Picture), [19., 245., 142., 24.]),
    (Browse, [163., 245., 72., 24.]),
    (Player, [19., 277., 107., 23.]),
    (Action::Night, [128., 277., 107., 23.]),
    (Action::Rotate, [19., 300., 216., 24.]),
];
const DESIGN_ROWS: [(Action, Rect); 4] = [
    (Action::Theme(TitleTheme::Violet), [21., 119., 70., 22.]),
    (Action::Theme(TitleTheme::Black), [92., 119., 70., 22.]),
    (Action::Theme(TitleTheme::Light), [163., 119., 70., 22.]),
    (Action::MatchGui, [19., 154., 216., 38.]),
];

// Both the pointer tests and the moving selection use the same local rectangles.
#[derive(Default)]
struct PanelMotion {
    page: Option<bool>,
    chevron: Option<f32>,
    hover: [f32; TABS.len() + WORLD_CARDS.len() + WORLD_ROWS.len()],
    selected: [Option<Rect>; 2],
    toggles: [Option<f32>; 3],
}

fn track_index(action: Action) -> Option<usize> {
    match action {
        Action::Tab(_) => Some(0),
        Action::Theme(_) => Some(1),
        _ => None,
    }
}

fn approach(current: &mut f32, target: f32, step: f32) {
    *current += (target - *current) * step;
    if (*current - target).abs() < 0.001 {
        *current = target;
    }
}

impl NightMenu {
    fn panel_selected(&self, action: Action) -> bool {
        let p = &self.panel.settings;
        match action {
            Action::Tab(page) => self.panel.design == page,
            Action::Theme(t) => p.matched.is_none() && self.panel.theme() == t,
            Action::MatchGui => p.matched.is_some(),
            _ => false,
        }
    }

    pub(super) fn advance_panel(&mut self, res: ScaledResolution, cursor: [f32; 2], dt: f32) {
        let point = local_point(
            cursor.map(|v| v / res.scale_factor.max(1) as f32),
            panel_scale(res),
        );
        let next = self.panel.design;
        let open = self.panel.open;
        let step = if self.reduce_motion || dt <= 0. {
            1.
        } else {
            1. - (-30. * dt).exp()
        };
        let expanded = open as u8 as f32;
        let anim = &mut self.panel.anim;
        approach(anim.chevron.get_or_insert(expanded), expanded, step);
        if !open {
            anim.page = None;
            return;
        }
        let fresh = anim.page.is_none();
        if anim.page != Some(next) {
            anim.hover.fill(0.);
            anim.selected[1..].fill(None);
            anim.toggles.fill(None);
            if fresh {
                anim.selected[0] = None;
            }
            anim.page = Some(next);
        }
        for (index, (action, rect)) in rows(next).enumerate() {
            let on = self.panel_selected(action);
            let anim = &mut self.panel.anim;
            let hot = inside(rect, point) as u8 as f32;
            approach(&mut anim.hover[index], hot, step);
            if let Some(track) = track_index(action).filter(|_| on) {
                let from = anim.selected[track].get_or_insert(rect);
                for (value, target) in from.iter_mut().zip(rect) {
                    approach(value, target, step);
                }
            }
        }
        let values = [
            !self.panel.settings.hide_player && !self.uses_cinema_menu(),
            self.panel.settings.night,
            self.panel.settings.rotate,
        ];
        for (slot, on) in self.panel.anim.toggles.iter_mut().zip(values) {
            let target = on as u8 as f32;
            approach(slot.get_or_insert(target), target, step);
        }
    }

    fn draw_tracks(&self, bg: &mut UiDrawList, c: TitleColors, scale: f32) {
        // Derive each rail from the same rectangles that receive clicks.
        let mut tracks: [Option<(Rect, Option<Rect>)>; 2] = [None; 2];
        for (action, rect) in rows(self.panel.design) {
            let Some(index) = track_index(action) else {
                continue;
            };
            let (bounds, choice) = tracks[index].get_or_insert((rect, None));
            bounds[2] = rect[0] + rect[2] - bounds[0];
            if self.panel_selected(action) {
                *choice = Some(rect);
            }
        }
        for (index, track) in tracks.into_iter().enumerate() {
            let Some(([x, y, width, h], Some(active))) = track else {
                continue;
            };
            let rail = [x - 2., y - 2., width + 4., h + 4.];
            let track = std::array::from_fn(|i| c.surface[i] * 0.78 + c.base[i] * 0.22);
            surface(bg, rail, 6., track, c.border, scale);
            let [a, b, w, height] = self.panel.anim.selected[index].unwrap_or(active);
            let fill = if index == 0 { c.primary } else { c.selected };
            let upper = std::array::from_fn(|i| fill[i] * 0.83 + 0.17);
            physical(bg, scale, |d| {
                valkyria_ui::overlay_ui::glass_button(
                    d,
                    [a, b, w, height].map(|v| v * scale),
                    5. * scale,
                    upper,
                    fill,
                    self.panel.theme() == TitleTheme::Light,
                    0.,
                )
            });
        }
    }
}

fn card_rect(i: usize) -> Rect {
    [
        19. + (i % 3) as f32 * 74.,
        100. + (i / 3) as f32 * 48.,
        68.,
        42.,
    ]
}

fn rows(design: bool) -> impl Iterator<Item = (Action, Rect)> {
    TABS.into_iter()
        .chain(
            WORLD_CARDS
                .into_iter()
                .enumerate()
                .map(|(i, a)| (a, card_rect(i)))
                .filter(move |_| !design),
        )
        .chain(WORLD_ROWS.into_iter().filter(move |_| !design))
        .chain(DESIGN_ROWS.into_iter().filter(move |_| design))
}
fn inside([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    (x..x + w).contains(&mx) && (y..y + h).contains(&my)
}

impl Preferences {
    fn seed_theme(&mut self, theme: TitleTheme) -> bool {
        if self.theme.is_some() {
            return false;
        }
        self.theme = Some(theme);
        true
    }
    fn first_night(studio: bool, scene: Scene, requested: Option<&str>) -> bool {
        match requested {
            Some("1") => true,
            Some("0") => false,
            _ => !studio && scene == Scene::Frost,
        }
    }

    fn initial(_studio: bool, night: bool) -> Self {
        Self {
            night,
            ..Default::default()
        }
    }
}

impl NightMenu {
    pub(crate) fn load() -> Self {
        let mut menu = Self::default();
        menu.panel.launcher_theme =
            TitleTheme::from_launcher(&std::env::var("VALK_MENU_THEME").unwrap_or_default());
        let path = crate::paths().valk.join(PREFS);
        let raw = fs::read(&path);
        let decoded = raw
            .as_ref()
            .ok()
            .and_then(|b| serde_json::from_slice::<Preferences>(b).ok());
        let writable =
            decoded.is_some() || raw.is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
        menu.panel.settings = decoded.unwrap_or_else(|| {
            let studio = std::env::var_os("VALK_STUDIO_FILE").is_some();
            Preferences::initial(
                studio,
                Preferences::first_night(
                    studio,
                    Scene::load().0,
                    std::env::var("VALK_MENU_NIGHT").ok().as_deref(),
                ),
            )
        });
        if menu.panel.settings.seed_theme(menu.panel.launcher_theme) && writable {
            menu.panel.save();
        }
        menu
    }
    #[cfg(test)]
    pub(crate) fn use_first_run_layout(&mut self) {
        self.panel.settings = Preferences::initial(false, false);
    }

    // A matched menu follows the live profile. Keep the saved snapshot for startup
    // and avoid writing a settings file on every color-picker drag.
    pub(crate) fn update_gui_colors(&mut self, card: [u8; 3], accent: [f32; 4]) {
        self.panel.gui_card = card;
        self.accent = accent;
        if self.panel.settings.matched.is_some() {
            self.match_gui();
        }
    }

    fn match_gui(&mut self) {
        let colors = GuiColors {
            card: self.panel.gui_card,
            accent: std::array::from_fn(|i| (self.accent[i] * 255.).round() as u8),
        };
        self.panel.settings.theme = Some(colors.theme());
        self.panel.settings.matched = Some(colors);
    }

    pub(crate) fn button_style(&self, accent: [f32; 4]) -> Option<ButtonStyle> {
        self.style_for(self.motion.menu_style, accent)
    }
    pub(crate) fn style_for(&self, mode: MenuStyle, _accent: [f32; 4]) -> Option<ButtonStyle> {
        if mode != MenuStyle::Modern {
            return None;
        }
        let mut style = self.panel.theme().glass_style();
        if let Some(colors) = self.panel.settings.matched {
            let alpha = style.fill[3];
            style.fill = GuiColors::ink(colors.card);
            style.fill[3] = alpha;
            style.accent = GuiColors::ink(colors.accent);
        }
        Some(style)
    }
    pub(super) fn rotate_world(&mut self, world: &mut ClientWorld, now: f64, show: bool) {
        if !self.panel.settings.rotate
            || self.reduce_motion
            || !show
            || self.panel.open
            || self.panel.pending.is_some()
        {
            self.next_world = now + ROTATION_SECONDS;
            return;
        }
        if now >= self.next_world {
            let next = match self.scene {
                Scene::Frost => Scene::Castle,
                Scene::Castle => Scene::Sakura,
                Scene::Sakura => Scene::Lake,
                Scene::Lake => Scene::Dunes,
                Scene::Dunes => Scene::Cathedral,
                _ => Scene::Frost,
            };
            self.install_scene(world, next, now);
        }
    }
    pub(crate) fn panel_open(&self) -> bool {
        self.panel.open
    }
    pub(crate) fn game_world<'a>(&'a mut self, world: &'a mut ClientWorld) -> &'a mut ClientWorld {
        self.previous.as_mut().unwrap_or(world)
    }
    pub(super) fn begin_photo(&mut self, choose: bool) {
        if self.panel.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.panel.pending = Some(rx);
        self.panel.status = "";
        std::thread::spawn(move || {
            let result = if choose {
                crate::session::choose_image().map_or(Ok(None), |path| load_png(&path, true))
            } else {
                load_png(&crate::paths().valk.join(PHOTO), false)
            };
            let _ = tx.send(result);
        });
    }
    pub(super) fn poll_photo(&mut self, world: &mut ClientWorld, now: f64) {
        let Some(rx) = &self.panel.pending else {
            return;
        };
        let result = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Import interrupted"),
            Ok(result) => result,
        };
        self.panel.pending = None;
        match result {
            Ok(Some(photo)) => {
                self.panel.settings.rotate = false;
                self.panel.save();
                self.panel.photo = Some(photo);
                if self.scene != Scene::Picture {
                    self.install_scene(world, Scene::Picture, now);
                }
                self.scene.save();
            }
            Ok(None) => {}
            Err(message) => {
                self.panel.status = message;
                if self.scene == Scene::Picture && self.panel.photo.is_none() {
                    self.install_scene(world, Scene::Castle, now);
                    self.scene.save();
                }
            }
        }
    }
    pub(super) fn handle_panel(
        &mut self,
        world: &mut ClientWorld,
        res: ScaledResolution,
        input: &FrameInput,
        now: f64,
    ) -> bool {
        let cursor = [input.mouse_x_px, input.mouse_y_px];
        let point = local_point(
            cursor.map(|v| v / res.scale_factor.max(1) as f32),
            panel_scale(res),
        );
        if self.panel.open && input.escape_pressed {
            self.panel.open = false;
            return true;
        }
        if !input.left_click_pressed {
            return false;
        }
        if self.settings_hovered(res, cursor) {
            self.panel.open = !self.panel.open;

            return true;
        }
        if !self.panel.open {
            return false;
        }
        let Some((action, _)) = rows(self.panel.design).find(|(_, rect)| inside(*rect, point))
        else {
            if !inside([7., 29., PANEL_W, self.panel.height()], point) {
                self.panel.open = false;
            }
            return true;
        };
        self.panel.status = "";
        if matches!(action, Action::Scene(_) | Action::Exhibit(_))
            && self.panel.pending.is_none()
            && self.panel.settings.rotate
        {
            self.panel.settings.rotate = false;
            self.panel.save();
        }
        match action {
            Player if self.uses_cinema_menu() => return true,
            Action::Scene(_) | Action::Exhibit(_) | Browse if self.panel.pending.is_some() => {
                return true;
            }
            Action::Tab(next) => self.panel.design = next,
            Action::Close => self.panel.open = false,
            Action::Theme(value) => {
                self.panel.settings.theme = Some(value);
                self.panel.settings.matched = None;
                self.panel.save();
            }
            Action::MatchGui => {
                if self.panel.settings.matched.is_some() {
                    self.panel.settings.matched = None;
                } else {
                    self.match_gui();
                }
                self.panel.save();
            }
            Action::Rotate => {
                self.panel.settings.rotate = !self.panel.settings.rotate;
                self.next_world = now + ROTATION_SECONDS;
                if !self.panel.settings.rotate {
                    if let Some(e) = self.studio.active {
                        Scene::save_label(e.label());
                    } else {
                        self.scene.save();
                    }
                }
                self.panel.save();
            }
            Action::Night => {
                self.panel.settings.night = !self.panel.settings.night;
                self.panel.save();
            }
            Action::Exhibit(which) => self.studio.exhibit(which, true),
            Browse => {
                self.studio.cancel_selection(self.scene);
                self.begin_photo(true);
            }
            Action::Scene(Scene::Picture) if self.panel.photo.is_none() => {
                self.studio.cancel_selection(self.scene);
                self.begin_photo(!crate::paths().valk.join(PHOTO).is_file());
            }
            Action::Scene(scene) => {
                self.studio.stop();
                if self.scene != scene {
                    self.install_scene(world, scene, now);
                }
                // Also persist an explicit choice of the temporary Studio fallback.
                self.scene.save();
            }
            Player => {
                self.panel.settings.hide_player = !self.panel.settings.hide_player;
                self.panel.save();
            }
        }
        true
    }

    pub(super) fn reserved_width(&self, res: ScaledResolution) -> f32 {
        if self.panel.open {
            (7. + PANEL_W * panel_scale(res) + 7.) * res.scale_factor as f32
        } else {
            0.
        }
    }

    pub(super) fn selector(
        &self,
        menu: &mut ScreenDrawBatches,
        res: ScaledResolution,
        _cursor: [f32; 2],
    ) {
        let gui = res.scale_factor.max(1) as f32;
        let fit = panel_scale(res);
        let scale = gui * fit;

        let mut bg = UiDrawList::new();
        let mut text = Labels {
            list: UiDrawList::new(),
            font: self.motion.font.as_deref(),
            scale: gui,
            offset: [0.; 2],
        };
        let mut pictures = UiDrawList::new();
        let mut badges = UiDrawList::new();
        let theme = self.panel.theme();
        let mut c = theme.colors();
        if let Some(colors) = self.panel.settings.matched {
            let [r, g, b, _] = GuiColors::ink(colors.accent);
            c.surface = GuiColors::ink(colors.card);
            let l = 0.299 * r + 0.587 * g + 0.114 * b;
            let bias = if theme == TitleTheme::Light {
                (0.48 / l.max(0.48)).min(1.)
            } else {
                1.
            };
            c.accent = [r * bias, g * bias, b * bias, 1.];
            if theme != TitleTheme::Light && l < 0.52 {
                let t = (0.52 - l) / (1. - l);
                for k in 0..3 {
                    c.accent[k] += (1. - c.accent[k]) * t;
                }
            }
            c.primary = c.accent;
            c.on_primary =
                if c.primary[0] * 0.299 + c.primary[1] * 0.587 + c.primary[2] * 0.114 > 0.54 {
                    INK
                } else {
                    NORMAL
                };
            for k in 0..3 {
                c.selected[k] = 0.79 * c.surface[k] + 0.21 * c.accent[k];
                c.border[k] = 0.58 * c.border[k] + 0.42 * c.surface[k];
            }
        }

        let open = self.panel.open;
        let design = self.panel.design;
        let mix =
            |a: [f32; 4], b: [f32; 4], v: f32| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * v);
        let over = self.scene_hover;
        let anim = &self.panel.anim;
        let edge = if open {
            c.accent
        } else {
            mix(c.border, c.accent, over)
        };
        surface(
            &mut bg,
            [7., 7., 74., 18.],
            5.,
            mix(c.base, c.selected, over * 0.68),
            edge,
            gui,
        );
        for (i, p) in [15., 11., 16.].into_iter().enumerate() {
            let y = 12. + i as f32 * 3.;
            bg.push_rect(12., y, 9., 0.9, c.muted);
            bg.push_rect(p, y - 1., 2., 3., c.accent);
        }
        text.center("Settings", [22., 7., 46., 18.], c.text);
        for side in [-1., 1.] {
            let sign = 2. * anim.chevron.unwrap_or(open as u8 as f32) - 1.;
            bg.push_solid_line(
                72.,
                16. - 1.4 * sign,
                72. + 2.8 * side,
                16. + 1.4 * sign,
                0.9,
                0.2,
                c.muted,
            );
        }
        let header_bg = bg.vertices.len();
        let header_text = text.list.vertices.len();
        text.scale = scale;
        text.offset = [7. * (gui - scale), 29. * (gui - scale)];
        if open {
            let height = self.panel.height();
            let prefs = &self.panel.settings;
            let light = theme == TitleTheme::Light;
            let pane =
                |bg: &mut UiDrawList, rect: Rect, r: f32, mut base: [f32; 4], intensity: f32| {
                    base[3] = if light { 0.98 } else { 0.952 };
                    physical(bg, scale, |list| {
                        valkyria_ui::overlay_ui::glass_pane(
                            list,
                            rect.map(|z| z * scale),
                            r * scale,
                            base,
                            c.accent,
                            light,
                            intensity,
                        )
                    });
                };
            pane(&mut bg, [7., 29., PANEL_W, height], 13., c.base, 0.10);
            text.icon("Gear", 26., 48., 14., c.accent);
            text.label("Appearance", 38., 48., 14., true, c.text);
            self.draw_tracks(&mut bg, c, scale);
            if design {
                text.icon("Theme", 26., 105., 12., c.accent);
                text.label("Glass button color", 37., 105., 10., true, c.text);
            } else {
                pane(&mut bg, [19., 245., 216., 24.], 7., c.surface, 0.);
                pane(&mut bg, [19., 277., 216., 47.], 8., c.surface, 0.);
                bg.push_rect(127., 282., 0.6, 13., c.border);
                bg.push_rect(27., 300., 200., 0.6, c.border);
                for (i, action) in WORLD_CARDS.into_iter().enumerate() {
                    let [x, y, w, h] = card_rect(i);
                    let active = match action {
                        Action::Scene(s) => self.scene == s,
                        Action::Exhibit(e) => {
                            self.scene == Scene::Studio && self.studio.active == Some(e)
                        }
                        _ => false,
                    };
                    let title = match action {
                        Action::Scene(s) => s.label(),
                        Action::Exhibit(e) => e.label(),
                        _ => unreachable!(),
                    };
                    let hover = anim.hover[TABS.len() + i];
                    let rim = if active {
                        c.accent
                    } else {
                        mix(c.border, c.accent, hover * 0.76)
                    };
                    let pad = if active { 1.65 } else { 0.65 + 0.45 * hover };
                    bg.push_rounded_rect(x, y, w, h, 7., rim);
                    let u = (i % 3) as f32 / 3.;
                    let v = (i / 3) as f32 / 3.;
                    let tint = if active { 1.08 } else { 0.97 + hover * 0.12 };
                    // Darken the foot of the image only so white captions remain legible.
                    for (a, b, top, bot) in [
                        (0., 0.42, 1., 1.),
                        (0.42, 0.79, 1., 0.36),
                        (0.79, 1., 0.36, 0.16),
                    ] {
                        let start = pictures.vertices.len();
                        let ih = h - 2. * pad;
                        pictures.push_textured_rect(
                            x + pad,
                            y + pad + a * ih,
                            w - 2. * pad,
                            (b - a) * ih,
                            [
                                u + 0.001,
                                v + (0.001 + a * 0.331),
                                u + 0.332,
                                v + (0.001 + b * 0.331),
                            ],
                            [1.; 4],
                        );
                        for vert in &mut pictures.vertices[start..] {
                            let f = if vert.pos[1] < y + pad + (a + b) * 0.5 * ih {
                                top
                            } else {
                                bot
                            };
                            vert.color = [tint * f, tint * f, tint * f, 1.];
                        }
                    }
                    if active {
                        let (cx, cy) = (x + w - 10., y + 10.);
                        badges.push_circle(cx, cy, 6., c.primary);
                        badges.push_solid_line(
                            cx - 2.9,
                            cy,
                            cx - 0.8,
                            cy + 2.2,
                            1.25,
                            0.35,
                            c.on_primary,
                        );
                        badges.push_solid_line(
                            cx - 0.8,
                            cy + 2.2,
                            cx + 3.1,
                            cy - 2.1,
                            1.25,
                            0.35,
                            c.on_primary,
                        );
                    }
                    text.label(title, x + 6., y + h - 10., 10.7, true, [1.; 4]);
                }
            }
            for (index, (action, rect)) in rows(design).enumerate() {
                if WORLD_CARDS.contains(&action) {
                    continue;
                }
                let [x, y, w, h] = rect;
                let hover = anim.hover[index];
                let (label, on) = match action {
                    Action::Close => {
                        bg.push_rounded_rect(
                            x,
                            y,
                            w,
                            h,
                            5.,
                            mix(c.base, c.surface, 0.52 + 0.48 * hover),
                        );
                        let length = 3.4 + 0.6 * hover;
                        for side in [-1., 1.] {
                            bg.push_solid_line(
                                x + 10. - length,
                                y + 10. + length * side,
                                x + 10. + length,
                                y + 10. - length * side,
                                1.,
                                0.22,
                                mix(c.muted, c.text, hover),
                            );
                        }
                        continue;
                    }
                    Action::Scene(Scene::Picture) => {
                        let selected = self.scene == Scene::Picture;
                        let ink = if selected {
                            c.accent
                        } else {
                            mix(c.text, c.accent, hover)
                        };
                        text.icon("Photo", x + 13., y + 12., 12., ink);
                        text.label(
                            if selected {
                                "Using custom image"
                            } else {
                                "Custom image"
                            },
                            x + 25.,
                            y + 12.,
                            9.8,
                            true,
                            ink,
                        );
                        continue;
                    }
                    Action::Exhibit(_) | Action::Scene(_) => continue,
                    Browse => {
                        let fill = mix(c.selected, c.primary, hover * 0.25);
                        surface(
                            &mut bg,
                            [x + 3., y + 2.5, w - 6., h - 5.],
                            5.,
                            fill,
                            mix(c.border, c.accent, 0.38 + hover * 0.5),
                            scale,
                        );
                        text.icon("Plus", x + 16., y + 12., 10., c.accent);
                        text.label("Import", x + 25., y + 12., 10., true, c.accent);
                        continue;
                    }
                    Player => ("Player", !prefs.hide_player),
                    Action::Night => ("Night", prefs.night),
                    Action::Rotate => (
                        if !self.panel.status.is_empty() {
                            self.panel.status
                        } else if !self.studio.status.is_empty() {
                            "World unavailable"
                        } else if self.panel.pending.is_some() {
                            "Loading image…"
                        } else if self.reduce_motion {
                            "Rotation paused · Reduced motion"
                        } else {
                            "Rotate worlds"
                        },
                        prefs.rotate,
                    ),
                    choice => {
                        let label = match choice {
                            Action::Tab(page) => {
                                if page {
                                    "Interface"
                                } else {
                                    "Worlds"
                                }
                            }
                            Action::Theme(TitleTheme::Black) => "Black",
                            Action::Theme(TitleTheme::Light) => "Light",
                            Action::Theme(TitleTheme::Violet) => "Violet",
                            Action::MatchGui => "Match GUI",
                            _ => unreachable!(),
                        };
                        (label, self.panel_selected(choice))
                    }
                };
                if matches!(
                    action,
                    Player | Action::Night | Action::Rotate | Action::MatchGui
                ) {
                    let matched = action == Action::MatchGui;
                    let disabled = (action == Player && self.uses_cinema_menu())
                        || (action == Action::Rotate && self.reduce_motion);
                    let mid = y + h * 0.5;
                    if matched {
                        pane(&mut bg, rect, 8., c.surface, 0.1);
                        text.label("Match GUI", x + 10., mid - 6., 10.5, true, c.text);
                        text.label(
                            if on {
                                "Following Right Shift colors"
                            } else {
                                "Use your Right Shift colors"
                            },
                            x + 10.,
                            mid + 7.,
                            8.5,
                            false,
                            c.muted,
                        );
                    } else {
                        let icon = match action {
                            Player => "User",
                            Action::Night => "Night",
                            _ => "Reset",
                        };
                        let ink = if disabled { c.muted } else { c.text };
                        text.icon(
                            icon,
                            x + 13.,
                            mid,
                            11.5,
                            mix(c.accent, c.muted, if disabled { 0.7 } else { 0.12 }),
                        );
                        let mut caption = label;
                        while !caption.is_empty() && text.width(caption) > w - 62. {
                            caption = &caption[..caption.char_indices().next_back().unwrap().0];
                        }
                        text.label(caption, x + 24., mid, 10.4, true, ink);
                        if action == Action::Rotate && label == "Rotate worlds" {
                            text.label("45 sec", x + w - 70., mid, 9., false, c.muted);
                        }
                    }
                    let level = if matched {
                        on as u8 as f32
                    } else {
                        anim.toggles[if action == Action::Rotate {
                            2
                        } else {
                            usize::from(action == Action::Night)
                        }]
                        .unwrap_or(on as u8 as f32)
                    };
                    physical(&mut bg, scale, |list| {
                        valkyria_ui::overlay_ui::paint_switch(
                            list,
                            [(x + w - 19.) * scale, mid * scale],
                            11.8 * scale,
                            level,
                            c.accent,
                            if disabled { 0. } else { hover },
                            light,
                            true,
                        )
                    });
                    continue;
                }
                let tab = matches!(action, Action::Tab(_));
                if !on && hover > 0.001 {
                    bg.push_rounded_rect(
                        x + 0.5,
                        y + 0.5,
                        w - 1.,
                        h - 1.,
                        4.5,
                        [c.accent[0], c.accent[1], c.accent[2], 0.10 * hover],
                    );
                }
                let ink = if tab {
                    let thumb = anim.selected[0].unwrap_or(TABS[usize::from(design)].1);
                    let overlap = (1. - (thumb[0] - x).abs() / w).clamp(0., 1.);
                    mix(mix(c.muted, c.text, hover), c.on_primary, overlap)
                } else if on {
                    c.accent
                } else {
                    mix(c.muted, c.text, hover)
                };
                if let Action::Theme(theme) = action {
                    let dot = theme.colors();
                    let left = x + (w - text.width(label) - 10.) * 0.5;
                    bg.push_circle(left + 3., y + h * 0.5, 3.5, dot.accent);
                    let color = if theme == TitleTheme::Violet {
                        dot.primary
                    } else {
                        dot.base
                    };
                    bg.push_circle(left + 3., y + h * 0.5, 2.8, color);
                    text.at(label, left + 10., y + h * 0.5, ink);
                } else {
                    let start = x + (w - text.width(label) - 16.) * 0.5;
                    text.icon(
                        if action == Action::Tab(true) {
                            "Layout"
                        } else {
                            "Grid"
                        },
                        start + 5.,
                        y + h * 0.5,
                        11.,
                        ink,
                    );
                    text.at(label, start + 16., y + h * 0.5, ink);
                }
            }
        }
        let font_tex = if text.font.is_some() {
            ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY)
        } else {
            ScreenTexture::FontAscii
        };
        let bitmap = text.font.is_none();
        let transform = |list: &mut UiDrawList, first: usize| {
            for vertex in &mut list.vertices[..first] {
                vertex.pos = vertex.pos.map(|v| v * gui);
            }
            for vertex in &mut list.vertices[first..] {
                let [x, y] = vertex.pos;
                vertex.pos = [7. * gui + (x - 7.) * scale, 29. * gui + (y - 29.) * scale];
            }
        };
        transform(&mut bg, header_bg);
        transform(&mut pictures, 0);
        transform(&mut badges, 0);
        if bitmap {
            transform(&mut text.list, header_text);
            for v in &mut text.list.vertices {
                v.pos = v.pos.map(f32::round);
            }
        }
        menu.push(ScreenTexture::Solid, bg);
        if !pictures.vertices.is_empty() {
            menu.push(ScreenTexture::DynamicUiIcon(ATLAS), pictures);
        }
        if !badges.vertices.is_empty() {
            menu.push(ScreenTexture::Solid, badges);
        }
        menu.push(font_tex, text.list);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_tracks_interpolate_without_moving_targets_and_respect_reduced_motion() {
        let res = ScaledResolution::new(1366, 768, 2, false);
        let mut menu = NightMenu::default();
        menu.panel.open = true;
        menu.advance_panel(res, [0.; 2], 0.016);
        let start = menu.panel.anim.selected[0].unwrap()[0];
        menu.panel.design = true;
        menu.advance_panel(res, [0.; 2], 0.016);
        let end = TABS[1].1[0];
        let mid = menu.panel.anim.selected[0].unwrap()[0];
        assert!(start < mid && mid < end);
        menu.reduce_motion = true;
        menu.advance_panel(res, [0.; 2], 0.016);
        assert_eq!(menu.panel.anim.selected[0], Some(TABS[1].1));
    }

    #[test]
    fn theme_is_seeded_once_and_legacy_options_retire() {
        let mut prefs:Preferences=serde_json::from_str(r#"{"theme":null,"camera":{},"use_pack":true,"last_location":true,"custom_buttons":true}"#).unwrap();
        assert!(prefs.seed_theme(TitleTheme::Black));
        let saved = serde_json::to_value(&prefs).unwrap();
        for old in ["camera", "use_pack", "last_location", "custom_buttons"] {
            assert!(saved.get(old).is_none());
        }
        let mut reloaded: Preferences = serde_json::from_value(saved).unwrap();
        assert!(!reloaded.seed_theme(TitleTheme::Light));
        assert_eq!(reloaded.theme, Some(TitleTheme::Black));
    }
    #[test]
    fn matched_glass_follows_gui_until_a_preset_is_selected() {
        let mut menu = NightMenu::default();
        let colors = GuiColors {
            card: [25, 32, 45],
            accent: [40, 190, 170],
        };
        menu.panel.settings.theme = Some(colors.theme());
        menu.panel.settings.matched = Some(colors);
        let style = menu.button_style([1.; 4]).unwrap();
        menu.panel.settings =
            serde_json::from_slice(&serde_json::to_vec(&menu.panel.settings).unwrap()).unwrap();
        assert!(style.glass && style.fill[3] < 1.);
        menu.panel.launcher_theme = TitleTheme::Light;
        assert_eq!(menu.button_style([0.; 4]).unwrap(), style);
        menu.update_gui_colors([247, 244, 251], [0.8, 0.2, 0.4, 1.]);
        assert_eq!(menu.panel.theme(), TitleTheme::Light);
        let live = menu.button_style([0.; 4]).unwrap();
        assert_ne!(live, style);
        assert_eq!(live.accent, [0.8, 0.2, 0.4, 1.]);
        menu.panel.settings.matched = None;
        menu.update_gui_colors([0; 3], [0.; 4]);
        assert_eq!(menu.panel.theme(), TitleTheme::Light);
    }

    #[test]
    fn appearance_panel_stays_compact_at_desktop_scale() {
        let res = ScaledResolution::new(1280, 720, 2, false);
        let scale = panel_scale(res) * res.scale_factor as f32;
        assert!((350.0..=375.0).contains(&(PANEL_W * scale)));
        assert!(PANEL_H * scale < 480.);
    }

    #[test]
    fn appearance_uploads_one_atlas_and_all_controls_fit_small_windows() {
        let mut menu = NightMenu::default();
        let mut frame = FrameExtras::default();
        menu.panel.upload_thumbnails(&mut frame);
        menu.panel.upload_thumbnails(&mut frame);
        assert_eq!(frame.keyed_ui_icon_uploads.len(), 1);
        assert_eq!(frame.keyed_ui_icon_uploads[0].0, ATLAS);
        menu.panel.open = true;

        menu.motion.font = Some(Arc::new(ModernFontAtlas::try_load_bundled().unwrap()));
        for (w, h, scale) in [
            (640, 480, 0),
            (854, 480, 2),
            (1280, 720, 3),
            (2560, 1385, 2),
        ] {
            let res = ScaledResolution::new(w, h, scale, false);
            for design in [true, false] {
                menu.panel.design = design;
                let mut out = ScreenDrawBatches::new();
                menu.selector(&mut out, res, [0., 0.]);
                for (_, list) in out.batches {
                    assert!(list.vertices.iter().all(|v| v.pos[0] >= 0.
                        && v.pos[0] <= menu.reserved_width(res)
                        && v.pos[1] >= 0.
                        && v.pos[1] <= h as f32));
                }
            }
        }
    }

    #[test]
    fn legacy_left_layout_is_ignored_and_removed_on_save() {
        let mut menu = NightMenu::default();
        for key in ["launcher_buttons", "left_layout"] {
            menu.panel.settings =
                serde_json::from_value(serde_json::json!({(key):true, "night":true})).unwrap();
            let saved = serde_json::to_value(&menu.panel.settings).unwrap();
            assert!(saved.get(key).is_none());
            assert!(menu.panel.settings.night);
            assert!(menu.style_for(MenuStyle::Modern, [1.; 4]).unwrap().glass);
        }
        menu.panel.launcher_theme = TitleTheme::Black;
        assert_eq!(menu.panel.theme(), TitleTheme::Black);
        menu.panel.settings.theme = Some(TitleTheme::Light);
        let saved = serde_json::to_vec(&menu.panel.settings).unwrap();
        menu.panel.settings = serde_json::from_slice(&saved).unwrap();
        assert_eq!(menu.panel.theme(), TitleTheme::Light);
        for theme in [TitleTheme::Violet, TitleTheme::Light, TitleTheme::Black] {
            menu.panel.settings.theme = Some(theme);
            let style = menu.style_for(MenuStyle::Modern, [1.; 4]).unwrap();
            assert!(style.glass && style.fill[3] < 1.);
            assert_eq!(style.fill, theme.glass_style().fill);
            assert_eq!(style.accent, theme.glass_style().accent);
        }
        assert!(!Preferences::initial(true, false).rotate);
    }

    #[test]
    fn fresh_frost_uses_night_without_overriding_saved_daytime_or_studio() {
        assert!(Preferences::first_night(false, Scene::Frost, None));
        assert!(!Preferences::first_night(false, Scene::Frost, Some("0")));
        assert!(!Preferences::first_night(true, Scene::Frost, None));
        assert!(!Preferences::first_night(false, Scene::Cathedral, None));
        assert!(Preferences::first_night(false, Scene::Cathedral, Some("1")));
        assert_eq!(TitleTheme::from_launcher(""), TitleTheme::Black);
        assert_eq!(TitleTheme::from_launcher("violet"), TitleTheme::Violet);
        let fresh = Preferences::initial(false, true);
        assert!(fresh.night && !fresh.hide_player && fresh.theme.is_none());
        assert!(!fresh.rotate && fresh.matched.is_none());
    }

    #[test]
    fn legacy_night_defaults_off_and_roundtrips_with_existing_settings() {
        let mut prefs: Preferences = serde_json::from_str(r#"{"hide_player":true}"#).unwrap();
        assert!(!prefs.night);
        prefs.night = true;
        let restored: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert!(restored.night && restored.hide_player);
    }

    #[test]
    fn retired_studio_selection_does_not_hide_the_bundled_worlds() {
        assert_eq!(Scene::saved_selection("Studio\n"), (Scene::Frost, None));
        for exhibit in [Exhibit::Harbor, Exhibit::Farm, Exhibit::Heartwood] {
            assert_eq!(
                Scene::saved_selection(exhibit.label()),
                (Scene::Studio, Some(exhibit))
            );
        }
    }

    #[test]
    fn worlds_tab_keeps_all_nine_worlds_without_studio() {
        let mut menu = NightMenu::default();
        menu.panel.open = true;
        let res = ScaledResolution::new(1920, 1080, 2, false);
        let mut world = ClientWorld::new();
        let click = |menu: &mut NightMenu, world: &mut ClientWorld, x: f32, y: f32| {
            let input = FrameInput {
                left_click_pressed: true,
                mouse_x_px: (7. + (x - 7.) * panel_scale(res)) * 2.,
                mouse_y_px: (29. + (y - 29.) * panel_scale(res)) * 2.,
                ..Default::default()
            };
            assert!(menu.handle_panel(world, res, &input, 0.));
        };
        let gallery = rows(false).collect::<Vec<_>>();
        let mut count = 0;
        for (i, (action, [x, y, w, h])) in gallery.iter().copied().enumerate() {
            for (_, [a, b, c, d]) in gallery.iter().copied().skip(i + 1) {
                assert!(x + w <= a || a + c <= x || y + h <= b || b + d <= y);
            }
            if let Action::Exhibit(which) = action {
                count += 1;
                assert_eq!(Exhibit::parse(which.label()), Some(which));
                click(&mut menu, &mut world, x + w / 2., y + h / 2.);
                assert!(menu.studio.requested(which));
            }
        }
        assert_eq!(count, 3);
        assert_eq!(WORLD_CARDS.len(), 9);
        assert_eq!(
            rows(false)
                .filter(|(action, _)| *action == Action::Night)
                .count(),
            1
        );
        assert!(
            !gallery
                .iter()
                .any(|(a, _)| *a == Action::Scene(Scene::Studio))
        );
        click(&mut menu, &mut world, 150., 78.);
        assert!(menu.panel.design);
        click(&mut menu, &mut world, 44., 78.);
        assert!(!menu.panel.design);
    }
    #[test]
    fn rotation_pauses_and_keeps_the_original_world() {
        let mut menu = NightMenu::default();
        let mut world = ClientWorld::new();
        world.set_block(1, 63, 1, 16);
        menu.install_scene(&mut world, Scene::Frost, 0.);
        menu.panel.settings.rotate = true;
        menu.panel.open = true;
        menu.rotate_world(&mut world, 46., true);
        assert_eq!(menu.scene, Scene::Frost);
        menu.panel.open = false;
        menu.rotate_world(&mut world, 92., true);
        assert_eq!(menu.scene, Scene::Castle);
        menu.leave(&mut world);
        assert_eq!(world.get_block(1, 63, 1), 16);
    }
    #[test]
    fn menu_preferences_and_hidden_player() {
        let mut menu = NightMenu::default();
        assert!(!menu.panel.settings.hide_player);
        menu.panel.settings.hide_player = true;

        let bytes = serde_json::to_vec(&menu.panel.settings).unwrap();
        let prefs: Preferences = serde_json::from_slice(&bytes).unwrap();
        assert!(prefs.hide_player);
        let res = ScaledResolution::new(1280, 720, 2, false);
        let frame = menu.compose(res, 2., [0.; 2], 127, "", false, &mut vec![], false);
        assert!(frame.shadow_indices.is_empty());
        assert!(!frame.lit_entity_batches.iter().any(|b| matches!(
            b.texture,
            valkyria_render::EntityBatchTexture::CachedPlayerSkin(super::super::PLAYER)
        )));
    }
    #[test]
    fn png_is_fitted_and_keeps_the_game_world_separate() {
        let mut world = ClientWorld::new();
        world.set_block(10, 64, 10, 16);
        let mut menu = NightMenu::default();
        menu.install_scene(&mut world, Scene::Picture, 0.);
        assert!(world.chunks.is_empty());
        assert_eq!(menu.game_world(&mut world).get_block(10, 64, 10), 16);
        let photo = Arc::new(RgbaTexture {
            width: 3,
            height: 2,
            rgba: vec![255; 24],
        });
        menu.panel.photo = Some(photo.clone());
        let res = ScaledResolution::new(1280, 720, 2, false);
        let frame = menu.compose(res, 1., [0.; 2], 127, "", false, &mut vec![], true);
        assert!(Arc::ptr_eq(frame.panorama.as_ref().unwrap(), &photo));
        assert_eq!(frame.end_sky_indices.len(), 6);
        let p = &frame.end_sky_verts;
        let w = Vec3::from_array(p[0].pos).distance(Vec3::from_array(p[1].pos));
        let h = Vec3::from_array(p[1].pos).distance(Vec3::from_array(p[2].pos));
        assert!((w / h - 1.5).abs() < 0.001);
        menu.leave(&mut world);
        assert_eq!(world.get_block(10, 64, 10), 16);
    }
}
