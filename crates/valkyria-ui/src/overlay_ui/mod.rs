//! Valk overlay, HUD editor and mods menu.
//!
//! The public entry points are the HUD pass, the composed overlay and input handling.
//! Screen-space hit regions are recorded while painting, then tested in reverse order.

use crate::modern_font::ModernFontAtlas;
#[cfg(test)]
use crate::overlay_state::CrosshairStyle;
use crate::overlay_state::{
    HudAnchor, KeybindSlot, ModCategory, ModConfig, ModId, OverlayMode, OverlayPage,
    OverlayRuntime, OverlayTelemetry, SliderTarget,
};
use crate::screens::{ScreenDrawBatches, ScreenTexture};
use crate::vanilla_hud::ScaledResolution;

mod actions;
mod canvas;
mod catalog;
mod card_art;
mod retained;
pub use retained::build_retained_catalog;
mod color;
mod counter;
mod item_sample;
mod editor;
mod hud_edit;
mod links;
mod snap;
#[cfg(test)]
mod hud_edit_tests;
mod hud_panels;
pub(crate) use hud_edit::HudEdit;
pub use hud_edit::HudAction;
mod hud;
pub mod layers;
mod icons;
mod instruments;
pub mod readouts;
mod input;
mod keybinds;
pub mod media;
pub mod radio;
mod scroll_grid;
mod library;
mod menu;
mod motion;
mod tokens;
mod status;
mod focus;
pub(crate) mod frost;
pub mod wardrobe;
mod avatar_panel;
pub use avatar_panel::{AVATAR_PREVIEW_KEY,AvatarAction, AvatarInfo, AvatarRequest, avatar_request,has_avatar_preview};
mod effect_preview;
mod effect_list;
pub const WEATHER_RAIN: u64 = u64::from_be_bytes(*b"VlkRain1");
pub const WEATHER_SNOW: u64 = u64::from_be_bytes(*b"VlkSnow1");
mod weather;
pub use effect_preview::{EffectAction, GRADED_SCENE, ROOM_KEY, ROOM_WIDTH};
mod world_preview;
pub use world_preview::{BlockSkin, WorldFrame, PreviewFace, PreviewRequest, preview_request};
mod regroup;
mod detail;
#[cfg(test)]
mod gallery_tests;
mod navigation;
mod native;
pub use native::{NativeAction, NATIVE_SCENES, native_preview_scene};
mod preferences;
mod ram;
pub use ram::RamEditor;
mod profiles;
mod profile_head;
mod palette;
mod resize;
mod rows;
mod refine;
mod shortcuts;
mod values;
pub use refine::Restore;
mod scroll_edges;
mod settings;
mod studio;
mod pixel_tools;
mod switches;
#[cfg(test)]
mod tests;
mod widgets;
pub use widgets::paint_switch;
pub use frost::{pane as glass_pane,button as glass_button};

pub use color::{ColorPicker, ColorTarget, PickerControl, hsv_rgb, to_hsv, wheel as color_wheel};
pub use counter::CounterAction;
pub use hud::{GameplayHud, build_overlay_hud_batches};
pub use input::handle_overlay_input;
pub use library::{HudLibrary, LibraryAction, LibraryFilter};
pub use resize::HudResize;
pub use studio::{Studio, StudioAction};
pub use native::controls::Setting;
pub use switches::{BoolField, PrefField};

use canvas::Canvas;
pub(crate) use canvas::clip_quads_y;
use editor::build_hud_editor_foreground;
use menu::build_mod_menu;
use motion::{Motion, ease};

const INK: [f32; 4] = [0.946, 0.951, 0.974, 1.0];
const INK_2: [f32; 4] = [0.765, 0.78, 0.835, 1.0];
const INK_3: [f32; 4] = [0.64, 0.66, 0.725, 1.0];
const RAISE: [f32; 4] = [1.0, 1.0, 1.0, 0.04];
const RAISE_2: [f32; 4] = [1.0, 1.0, 1.0, 0.08];
const RAISE_3: [f32; 4] = [1.0, 1.0, 1.0, 0.13];
const LINE: [f32; 4] = [1.0, 1.0, 1.0, 0.08];
const LINE_2: [f32; 4] = [1.0, 1.0, 1.0, 0.15];
const WARN: [f32; 4] = [1.0, 0.710, 0.278, 1.0];
const BAD: [f32; 4] = [1.0, 0.365, 0.424, 1.0];
const BAD_SOFT: [f32; 4] = [1.0, 0.365, 0.424, 0.17];
const GOOD: [f32; 4] = [0.239, 0.863, 0.592, 1.0];
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const DARK_INK: [f32; 4] = [0.07, 0.08, 0.11, 1.0];

/// Input frame snapshot passed into [`handle_overlay_input`].
#[derive(Clone, Debug, Default)]
pub struct OverlayInput<'a> {
    pub display_width: u32,
    pub display_height: u32,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub left_pressed: bool,
    pub left_down: bool,
    pub left_released: bool,
    pub right_pressed: bool,
    pub scroll_delta: i32,
    pub shift_down: bool,
    pub ctrl_down: bool,
    pub escape_pressed: bool,
    pub backspace_pressed: bool,
    pub enter_pressed: bool,
    pub last_pressed_key: Option<&'a str>,
    pub typed_chars: &'a [char],
    pub paste_text: Option<&'a str>,
    pub now_secs: f64,
}

/// Optional side-effect emitted by [`handle_overlay_input`] (e.g. clipboard write for Share Codes).
#[derive(Clone, Debug, Default)]
pub struct OverlayActionOutput {
    pub copy_to_clipboard: Option<String>,
    /// Submitted GB value. An empty string restores automatic memory management.
    pub ram_limit: Option<String>,
}

/// Action associated with a hit region during layout.
#[derive(Clone, Debug, PartialEq)]
pub enum HitAction {
    Radio(radio::Action),
    Wardrobe(wardrobe::Action),
    Native(NativeAction),
    Studio(StudioAction),
    Effect(EffectAction),
    Sky(crate::customization::SkyAction),
    CloseMenu,
    EnterEditor,
    ExitEditor,
    EditorOpenMods,
    AddHud,
    Library(LibraryAction),
    EditorToggleSnap,
    Hud(HudAction),
    EditorResetLayout,
    EditorToolSettings(ModId),
    ResizeHud(ModId, i8, i8),
    OpenColor(ColorTarget),
    Picker(PickerControl),
    EditorToolLock(ModId),
    EditorScale(ModId, i8),
    EditorToolReset(ModId),
    EditorToolDisable(ModId),
    NavPage(OverlayPage),
    BackToMods,
    Counter(CounterAction),
    FilterOptions,
    ClearOptions,
    FoldSection(ModId,String),
    FocusSearch,
    QuickSearch,
    QuickResult(usize),
    GlassOpacity,
    SetInterfaceSound(u8),
    CycleDensity,
    CycleCorners,
    RamEdit,
    RamApply,
    RamAuto,
    ClearSearch,
    SelectCategory(ModCategory),
    ToggleMod(ModId),
    ToggleFavorite(ModId),
    OpenModSettings(ModId),
    JumpToModInEditor(ModId),
    ResetMod(ModId),
    Restore(ModId, Restore),
    RestoreGroup(ModId, Vec<Restore>),
    UndoReset,
    ToggleField(ModId, BoolField),
    SetSegment(ModId, SegField, u8),
    DragSlider(ModId, SliderTarget, f32, f32), // (mod, target, track_x0, track_x1)
    PickColor(ModId, ColorField, [u8; 3]),
    ToggleChroma(ModId),
    SelectProfile(String),
    NewProfile,
    DuplicateProfile(String),
    DeleteProfile(String),
    CopyShareCode,
    ImportShareCodeHint,
    StartRebind(KeybindSlot),
    Unbind(KeybindSlot),
    ResetKeybind(KeybindSlot),
    ShowUnboundMods,
    Media(media::Command),
    MediaSeek(f32,f32),
    BindingScope,
    ResolveBind(crate::overlay_state::BindResolution),
    SetAccent(usize),
    SetThemeColor(ColorTarget, [u8; 3]),
    SettingRow(Setting),
    ResetSetting(Setting),
    ResetMenuColors,
    PaletteSlot(usize),
    CopyPalette,
    PreviewDefaults,
    ExitPreview,
    SetMenuPalette(Option<crate::menus::TitleTheme>),
    SetSidebar(crate::overlay_state::SidebarLayout),
    SetSidebarCategories(bool),
    EditValue(SliderTarget),
    TrySlot(u8),
    SetInterfaceScale(u16),
    TogglePref(PrefField),
    ScrimClose,
    ModalConsume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegField {
    Mode,
    Font,
    CpsFormat,
    CoordsDecimals,
    ClockFormat,
    CrosshairStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorField {
    Gradient,
    Edge,
    Effect,
    TextColor,
    PrefixColor,
    SuffixColor,
    PressColor,
    Background,
    CrosshairColor,
    Fill,
    OutlineEnd,
}

#[derive(Clone, Debug)]
pub struct HitRegion {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: HitAction,
}

impl HitRegion {
    fn new([x, y, w, h]: [f32; 4], action: HitAction) -> Self {
        Self { x, y, w, h, action }
    }

    #[inline]
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// Retained overlay state, including the previous frame’s hit regions and scroll bounds.
#[derive(Clone, Debug, Default)]
pub struct OverlayUiState {
    shortcut_owner: Option<ModId>,
    inspector_rect:Option<[f32;4]>,
    picker_bounds:Option<[f32;4]>,
    previewing_defaults: bool,
    preview: Option<Box<OverlayRuntime>>,
    pub hits: Vec<HitRegion>,
    motion: Motion,
    head: profile_head::Tracker,
    pages:regroup::Pages,
    catalog_cache: Option<Box<retained::CatalogCache>>,
    catalog_cards: Vec<Option<catalog::CardMesh>>,
    catalog_fades: scroll_edges::FadeCache,
    defer_catalog_blur: bool,
    catalog_blur: Option<scroll_edges::BlurPass>,
    live_preview: bool,
    playback_refresh: Option<f64>,
    catalog_columns: usize,
    catalog_pitch: f32,
    catalog_divider: f32,
    catalog_height: f32,
    counter_search: counter::Search,
    grouped_settings: bool,
    pub max_scroll_y: f32,
    pub scroll_area: Option<[f32; 4]>,
    wardrobe_grid:scroll_grid::View,
    hud_grid:scroll_grid::View,
    sidebar_area:Option<([f32;4],f32)>,
    pub last_vanilla_ghosts: Vec<(&'static str, f32, f32, f32, f32)>,
}

const MENU_W: f32 = 1140.;
const MENU_H: f32 = 601.;
const MENU_PAD: f32 = 22.;

/// Keep the HD layout stable on wider screens. The short axis limits
/// density, and the explicit percentage is applied before the fit cap.
fn interface_scale(width: f32, height: f32, percent: u16, menu: bool) -> f32 {
    let fit = (width / (MENU_W + 2. * MENU_PAD)).min(height / (MENU_H + 2. * MENU_PAD));
    let area = (width / 2048.) * (height / 1080.);
    let auto = if menu {
        let span = width.min(height * 1.85);
        let density = ((span / 1920.) * (height / 1080.)).sqrt().sqrt();
        (density * 1.16).min(fit * 0.86)
    } else { area.sqrt().sqrt().min(fit * 0.76) };
    (auto * percent as f32 / 100.).min(fit * 0.94)
}

#[test]
fn menu_scale_respects_short_axis_and_user_zoom() {
    for (w,h) in [(854.,480.),(1280.,720.),(1920.,1080.),(2560.,1440.),(3440.,1440.),(3840.,2160.)] {
        let mut last=0.;
        for pct in [70,85,100,115,130] {
            let dp=interface_scale(w,h,pct,true);
            assert!(dp>=last);
            let [x,y,fw,fh]=menu::frame_bounds(w,h,dp);
            assert!(x>=0. && y>=0. && x+fw<=w && y+fh<=h);
            last=dp;
        }
    }
    assert_eq!(interface_scale(2800.,1080.,100,true),interface_scale(3840.,1080.,100,true));
}

/// Fractional height of the centered menu used by the world-only glass shader.
pub fn glass_height(width: u32, height: u32, percent: u16) -> f32 {
    let (w,h)=(width.max(1) as f32,height.max(1) as f32);
    menu::frame_bounds(w,h,interface_scale(w,h,percent,true))[3] / h
}

fn scale_label(value: u16) -> String {
    if value == 100 { "Auto".to_owned() } else { format!("{value}%") }
}

fn set_interface_scale(rt: &mut OverlayRuntime, value: u16, now: f64) {
    if !crate::overlay_state::INTERFACE_SCALES.contains(&value) {
        return;
    }
    rt.store.prefs.interface_scale = value;
    rt.dragging_slider = None;
    rt.scroll_y = 0.;
    rt.mark_changed(now);
    rt.push_toast(format!("GUI scale: {}", scale_label(value)), now);
}

/// Keep the gameplay HUD independent of the window and editor scaling.

#[inline]
pub fn overlay_ui_scale(display_w: u32, display_h: u32) -> f32 {
    let screen_height_px = display_h.max(1) as f32;
    let screen_width_px = display_w.max(1) as f32;
    if screen_height_px >= 2000.0 && screen_width_px >= 3200.0 {
        1.65
    } else if screen_height_px >= 1350.0 && screen_width_px >= 2200.0 {
        1.25
    } else {
        1.0
    }
}

/// Computes invisible snap targets for vanilla HUD elements in display pixels.
pub fn compute_vanilla_ghosts(res: ScaledResolution) -> Vec<(&'static str, f32, f32, f32, f32)> {
    let gui_scale = res.scale_factor.max(1) as f32;
    let screen_width_px = res.display_width as f32;
    let screen_height_px = res.display_height as f32;
    let hotbar_width_px = 182.0 * gui_scale;
    let hotbar_height_px = 22.0 * gui_scale;
    let sidebar_width_px = (128.0 * gui_scale).min(screen_width_px * 0.24);
    let sidebar_height_px = (120.0 * gui_scale).min(screen_height_px * 0.34);
    let chat_width_px = (320.0 * gui_scale * 0.55).min(screen_width_px * 0.36);
    let chat_height_px = (110.0 * gui_scale * 0.65).min(screen_height_px * 0.28);
    vec![
        ("BOSS BAR", (screen_width_px - hotbar_width_px) * 0.5, 10.0 * gui_scale, hotbar_width_px, 16.0 * gui_scale),
        (
            "HOTBAR",
            (screen_width_px - hotbar_width_px) * 0.5,
            screen_height_px - hotbar_height_px - 1.0,
            hotbar_width_px,
            hotbar_height_px,
        ),
        (
            "HEALTH + FOOD",
            (screen_width_px - hotbar_width_px) * 0.5,
            screen_height_px - 41.0 * gui_scale,
            hotbar_width_px,
            18.0 * gui_scale,
        ),
        ("CHAT", 4.0 * gui_scale, screen_height_px - 48.0 * gui_scale - chat_height_px, chat_width_px, chat_height_px),
        (
            "SCOREBOARD",
            screen_width_px - sidebar_width_px - 4.0,
            (screen_height_px - sidebar_height_px) * 0.5,
            sidebar_width_px,
            sidebar_height_px,
        ),
        ("TITLE", screen_width_px * 0.5 - 150.0, screen_height_px * 0.5 - 115.0, 300.0, 62.0),
    ]
}

fn infer_anchor(x_px: f32, y_px: f32, w: f32, h: f32, screen_width_px: f32, screen_height_px: f32) -> HudAnchor {
    let cx = x_px + w * 0.5;
    let cy = y_px + h * 0.5;
    let right = cx > screen_width_px * 0.65;
    let bottom = cy > screen_height_px * 0.65;
    let mid_y = cy >= screen_height_px * 0.35 && cy <= screen_height_px * 0.65;
    match (right, bottom, mid_y) {
        (true, true, _) => HudAnchor::BottomRight,
        (true, false, true) => HudAnchor::MiddleRight,
        (true, false, false) => HudAnchor::TopRight,
        (false, true, _) => HudAnchor::BottomLeft,
        _ => HudAnchor::TopLeft,
    }
}

/// Resolves normalized `[0..1]` widget coordinates with anchor-safe clamping to exact screen pixels.
fn resolve_hud_pos(cfg: &ModConfig, widget_w: f32, widget_h: f32, screen_width_px: f32, screen_height_px: f32) -> (f32, f32) {
    if cfg.anchor == HudAnchor::BottomRight && cfg.x == 1. && cfg.y == 1. {
        let inset = (8. * overlay_ui_scale(screen_width_px as u32, screen_height_px as u32)).round();
        return ((screen_width_px - widget_w - inset).max(0.).round(), (screen_height_px - widget_h - inset).max(0.).round());
    }
    let x = (cfg.x * screen_width_px).clamp(0.0, (screen_width_px - widget_w).max(0.0));
    let y = (cfg.y * screen_height_px).clamp(0.0, (screen_height_px - widget_h).max(0.0));
    (x.round(), y.round())
}

/// Builds the gameplay HUD, the open menu, or the HUD editor and its hit regions.
/// The menu hides live widgets. The editor draws them above the dimmed scene.
pub fn build_overlay_full_batches(
    runtime: &mut OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    res: ScaledResolution,
    mouse_x: f32,
    mouse_y: f32,
    modern_font: Option<&ModernFontAtlas>,
) -> ScreenDrawBatches {
    let previewing = runtime.defaults_preview.is_some();
    if previewing != ui.previewing_defaults {
        ui.pages.reset();
        ui.motion = Default::default();
        ui.previewing_defaults = previewing;
    }
    let runtime = match &mut runtime.defaults_preview {
        Some(preview) => preview.as_mut(),
        None => runtime,
    };
    ui.catalog_cache = None;
    if !ui.defer_catalog_blur {
        ui.catalog_cards.clear();
        ui.catalog_fades.clear();
    }
    ui.live_preview = false;
    ui.playback_refresh = None;
    effect_preview::sync(runtime,tel.elapsed_secs);
    world_preview::Scene::sync(runtime,tel.elapsed_secs);
    avatar_request(runtime,tel.elapsed_secs);
    ui.head.observe(runtime,&ui.hits,[mouse_x,mouse_y]);
    if runtime.mode!=OverlayMode::Menu || !runtime.store.prefs.catalog_layout() || runtime.color_picker.is_some() {
        ui.pages.reset();
    }
    let hud_batches = if runtime.mode == OverlayMode::Menu {
        runtime.prune_clicks(tel.elapsed_secs);
        ScreenDrawBatches::new()
    } else {
        build_overlay_hud_batches(runtime, tel, res, modern_font)
    };
    if !runtime.is_open() {
        ui.hits.clear();
        return hud_batches;
    }

    ui.hits.clear();
    ui.scroll_area = None;
    ui.sidebar_area=None;
    ui.shortcut_owner=None;
    ui.picker_bounds=None;
    ui.max_scroll_y = 0.0;

    let screen_width_px = res.display_width.max(1) as f32;
    let screen_height_px = res.display_height.max(1) as f32;
    let dp = interface_scale(
        screen_width_px,
        screen_height_px,
        runtime.store.prefs.interface_scale,
        runtime.mode == OverlayMode::Menu,
    );

    ui.grouped_settings = runtime.store.prefs.catalog_layout();
    ui.motion.advance(runtime, tel);
    let mut result = match runtime.mode {
        OverlayMode::Closed => hud_batches,
        OverlayMode::Menu => {
            let mut out = hud_batches;
            let mut canvas = Canvas::overlay(modern_font, &runtime.store.prefs);
            canvas.light=runtime.store.prefs.light_menu();
            if runtime.page==OverlayPage::Wardrobe && runtime.wardrobe.approach(tel.elapsed_secs,runtime.store.prefs.reduce_motion).is_some(){
                canvas.modern_menu=modern_font.is_some();
                wardrobe::fitting(&mut canvas,runtime,ui,tel,[screen_width_px,screen_height_px],[mouse_x,mouse_y]);
                return canvas.finish();
            }
            if runtime.store.prefs.native_menu && modern_font.is_some() {
                canvas.modern_menu=true;
                canvas.glass=false;
                canvas.native=true;
                native::draw(&mut canvas,runtime,ui,tel,res,[mouse_x,mouse_y]);
                focus::paint(&mut canvas, runtime, ui, dp);
                draw_toast_if_active(Some((ui, [mouse_x, mouse_y])), &mut canvas,runtime,tel.elapsed_secs,screen_width_px,screen_height_px,dp);
                canvas.finish()
            } else {
            build_mod_menu(&mut canvas, runtime, ui, tel, screen_width_px, screen_height_px, mouse_x, mouse_y, dp);
            focus::paint(&mut canvas, runtime, ui, dp);
            let t = ui.motion.open;
            // Fade the backdrop and controls together.
            if canvas.glass || runtime.store.prefs.dim_backdrop {
                out.batch_mut(ScreenTexture::Solid).push_rect(
                    0.,
                    0.,
                    screen_width_px,
                    screen_height_px,
                    if canvas.glass {
                        // A constant scene dim keeps the glass slider monotonic.
                        let veil = if canvas.light { WHITE } else { [0.012, 0.018, 0.032, 1.] };
                        motion::alpha(veil, 0.17 * t)
                } else { [0.012, 0.023, 0.041, if canvas.modern_menu {0.28*t} else {0.42*t}] },
                );
            }
            if t < 1.0 {
                // Alpha only: scaling the completed glyph quads breaks pixel alignment
                // and moves hit regions under the cursor during the first frames.
                canvas.modulate_since((0, 0), |_| t);
            }
            draw_toast_if_active(Some((ui, [mouse_x, mouse_y])), &mut canvas, runtime, tel.elapsed_secs, screen_width_px, screen_height_px, dp);
            if let Some(pass) = &mut ui.catalog_blur {
                *pass = pass.shift(0, out.batches.len());
            }
            out.batches.extend(canvas.finish().batches);
            out
            }
        }
        OverlayMode::HudEditor => {
            // Keep vanilla bounds for snapping without drawing them over the game.
            ui.last_vanilla_ghosts = compute_vanilla_ghosts(res);
            ui.last_vanilla_ghosts.retain(|(name,..)| !matches!(*name,"CHAT"|"SCOREBOARD"));
            let mut out = ScreenDrawBatches::new();
            if let Some(scene) = hud_edit::scene(runtime) {
                let aspect = (screen_width_px/screen_height_px)*9./16.;
                let (u,v) = (aspect.min(1.)*0.5,(1./aspect).min(1.)*0.5);
                out.batch_mut(ScreenTexture::DynamicUiIcon(NATIVE_SCENES[scene])).push_textured_rect(
                    0.,0.,screen_width_px,screen_height_px,[0.5-u,0.5-v,0.5+u,0.5+v],WHITE);
            }
            out.batch_mut(ScreenTexture::Solid).push_rect(
                0.,
                0.,
                screen_width_px,
                screen_height_px,
                [0.02, 0.03, 0.06, 0.44],
            );
            // Dim live widgets behind the chooser until placement starts.
            let mut widgets=hud_batches.batches;
            if runtime.store.prefs.glass_menu && runtime.hud_library.as_ref().is_some_and(|lib|lib.placement().is_none()) {
                for (_,list) in &mut widgets {
                    for v in &mut list.vertices { v.color[3]*=0.24; }
                }
            }
            out.batches.extend(widgets);
            let mut fg_canvas = Canvas::overlay(modern_font, &runtime.store.prefs);
            build_hud_editor_foreground(&mut fg_canvas, runtime, ui, tel, res, mouse_x, mouse_y, dp);
            draw_toast_if_active(Some((ui, [mouse_x, mouse_y])), &mut fg_canvas, runtime, tel.elapsed_secs, screen_width_px, screen_height_px, dp);
            out.batches.extend(fg_canvas.finish().batches);
            out
        }
    };
    if runtime.bind_conflict.is_some() {
        ui.hits.clear();
        ui.scroll_area=None;
        let mut popup=Canvas::overlay(modern_font,&runtime.store.prefs);
        popup.modern_menu=true;
        popup.light=runtime.store.prefs.light_menu();
        keybinds::conflict(&mut popup,ui,runtime,[screen_width_px,screen_height_px],dp,[mouse_x,mouse_y]);
        result.batches.extend(popup.finish().batches);
    } else if runtime.studio.palette.is_some() && runtime.mode == OverlayMode::Menu {
        ui.hits.clear();
        ui.scroll_area = None;
        let mut popup = Canvas::overlay(modern_font, &runtime.store.prefs);
        popup.light = runtime.store.prefs.light_menu();
        popup.glass = false;
        popup.modern_menu = true;
        palette::draw(&mut popup, ui, runtime, [screen_width_px, screen_height_px], dp, tel.elapsed_secs);
        result.batches.extend(popup.finish().batches);
    } else if runtime.studio.shortcuts.is_some() && catalog::active(runtime) {
        ui.hits.clear();
        ui.scroll_area = None;
        let mut popup=Canvas::overlay(modern_font,&runtime.store.prefs);
        popup.modern_menu=true;
        popup.light=runtime.store.prefs.light_menu();
        shortcuts::draw(&mut popup,runtime,ui,[mouse_x,mouse_y],[screen_width_px,screen_height_px],dp);
        result.batches.extend(popup.finish().batches);
    } else if let Some(picker) = &runtime.color_picker {
        ui.hits.clear();
        ui.scroll_area = None;
        let mut popup = Canvas::overlay(modern_font, &runtime.store.prefs);
        popup.light = runtime.store.prefs.light_menu();
        popup.glass = false;
        let bounds=if runtime.mode==OverlayMode::HudEditor{ui.inspector_rect}else{None}
            .unwrap_or_else(||color::popover_bounds([screen_width_px,screen_height_px],picker.anchor,dp));
        ui.picker_bounds=Some(bounds);
        color::inline_picker(&mut popup,ui,picker,bounds,[mouse_x,mouse_y],runtime,tel.elapsed_secs);
        result.batches.extend(popup.finish().batches);
    }
    runtime.gallery_player = catalog::active(runtime) && ui.hits.iter().any(|h|
        h.action==HitAction::OpenModSettings(ModId::PlayerPreview));
    result
}

fn draw_toast_if_active(
    menu: Option<(&mut OverlayUiState, [f32; 2])>,
    canvas: &mut Canvas<'_>,
    runtime: &mut OverlayRuntime,
    now_secs: f64,
    screen_width_px: f32,
    screen_height_px: f32,
    dp: f32,
) {
    use motion::{alpha, mix};

    let Some(toast) = &runtime.toast else { return };
    let remaining = toast.until - now_secs;
    if remaining <= 0. {
        runtime.toast = None;
        return;
    }
    let fade = if runtime.store.prefs.reduce_motion {
        1.
    } else {
        ease((remaining / 0.25) as f32) * ease(((toast.duration() - remaining) / 0.18) as f32)
    };
    let msg = &toast.message;
    let modern = canvas.modern_menu || !msg.is_ascii();
    let px = 14. * dp;
    let inset = 42. * dp;
    let undo = toast.undo.is_some() && menu.is_some();
    let action_w = if undo { canvas.measure(px, true, modern, "Undo") + 22. * dp } else { 0. };
    let padding = inset + 16. * dp + action_w;
    let limit = (screen_width_px - padding - 24. * dp).max(1.);
    let px = px * (limit / canvas.measure(px, true, modern, msg).max(1.)).min(1.);
    let tw = canvas.measure(px, true, modern, msg);
    let w = tw + padding;
    let h = 40. * dp;
    let x = ((screen_width_px - w) * 0.5).round();
    let y = (screen_height_px - h - (8. + 10. * fade) * dp).round();
    let rect = [x, y, w, h];
    let radius = canvas.metrics.radius(12.) * dp;
    let accent = catalog::accent(runtime);
    let card = native::Theme::new(runtime).card;
    let fill = alpha(mix(card, accent, 0.065), if canvas.glass { 0.90 } else { 1. });
    // The card color can be customized independently of the page palette.
    let menu_light = canvas.light;
    let light = catalog::luminance(fill) > 0.18;
    canvas.light = light;
    let mark = widgets::focus_ink(accent, light);
    let cx = x + 20. * dp;
    let cy = y + h * 0.5;
    canvas.fade(fade, |c| {
        c.shadow(rect, radius, 12. * dp, 0.26);
        c.push_solid(|d| {
            frost::pane(d, rect, radius, fill, accent, light, 0.34);
            d.push_rounded_rect(cx - 13.*dp, cy - 13.*dp, 26.*dp, 26.*dp,
                radius * 0.65, alpha(accent, if light { 0.13 } else { 0.21 }));
        });
        if toast.reset {
            icons::draw_icon(c, icons::IconKind::Reset, cx, cy, 17. * dp, mark);
        } else {
            // A neutral information mark also fits errors and shortcut hints.
            c.push_solid(|d| {
                d.push_circle(cx, cy - 4. * dp, 1.35 * dp, mark);
                d.push_rounded_rect(cx - dp, cy - dp, 2. * dp, 6. * dp, dp, mark);
            });
        }
        if undo && let Some((ui, mouse)) = menu {
            let hit = HitRegion { x: x + w - action_w - 7.*dp, y: y + 6.*dp,
                w: action_w, h: h - 12.*dp, action: HitAction::UndoReset };
            let hot = hit.contains(mouse[0], mouse[1]);
            let over = ui.motion.over(detail::Part::Undo, hot);
            c.push_solid(|d| d.push_rounded_rect(hit.x, hit.y, hit.w, hit.h, 8.*dp,
                alpha(accent, 0.14 + 0.14 * over)));
            c.text_centered_in(hit.x, hit.y, hit.w, hit.h, px, true, modern, "Undo", mark, false);
            if fade > 0.1 { ui.hits.push(hit); }
        }
        let text = if light { DARK_INK } else { INK };
        c.text_centered_in(x + inset, y, tw, h, px, true, modern, msg, text, false);
    });
    canvas.light = menu_light;
}


impl OverlayUiState {
    pub fn tap_at(&self, x: f32, y: f32) -> bool {
        self.hits.iter().rev().find(|r| r.contains(x,y)).is_some_and(|r| matches!(r.action,
            HitAction::NavPage(_) | HitAction::ToggleMod(_) | HitAction::TogglePref(_)
            | HitAction::SetInterfaceSound(_) | HitAction::QuickResult(_) | HitAction::SelectCategory(_)
            | HitAction::EnterEditor | HitAction::ExitEditor | HitAction::EditorToggleSnap
            | HitAction::OpenModSettings(_) | HitAction::BackToMods | HitAction::SetSegment(..)))
    }
}

/// Launcher and in-game browser use the same 64 by 64 Lucide masks.
pub fn mod_icon_mask(id: ModId)->&'static [u8] {icons::mod_symbol(id).mask()}

/// Entry point from gameplay and the title screen. The caller consumes the shortcut.
pub fn open_command_search(rt: &mut OverlayRuntime, now: f64, cursor: [f32;2]) {
    rt.opened_at = Some(now);
    rt.open_menu();
    rt.page = crate::overlay_state::OverlayPage::Mods;
    rt.active_mod_settings = None;
    palette::open(rt, &OverlayInput { now_secs: now, mouse_x: cursor[0], mouse_y: cursor[1], ..Default::default() });
}

pub fn mod_matches_query(id: ModId, query: &str)->bool {menu::matches_query(id,query)}
