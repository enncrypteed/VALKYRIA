//! Connecting Screen (`GuiConnecting.java`)

use super::{DISCONNECT_TITLE_GRAY_COLOR, FONT_LINE_HEIGHT, WHITE};
use crate::components::{is_valid_resolution, point_in_rect};
use crate::components::background::options_background;
use crate::components::buttons::{button_text_color, button_uv, push_vanilla_button_bg};
use crate::components::text::{push_centered_button_label, push_centered_text};
use crate::i18n_bridge::tr;
use crate::screens::{BUTTON_HEIGHT, BUTTON_WIDTH, ScreenDrawBatches, ScreenTexture, mouse_to_gui};
use crate::vanilla_hud::ScaledResolution;

/// Connection stage displayed on the vanilla 1.8.9 `GuiConnecting` screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConnectingPhase {
    /// TCP socket lookup / handshake (`connect.connecting`).
    #[default]
    Connecting,
    /// Login handshake & encryption / authentication (`connect.authorizing`).
    LoggingIn,
}

impl ConnectingPhase {
    /// Exact vanilla 1.8.9 status string (`GuiConnecting.java:137-139`).
    #[inline]
    pub const fn status_text(self) -> &'static str {
        match self {
            Self::Connecting => "Connecting to the server...",
            Self::LoggingIn => "Logging in...",
        }
    }
}

/// State rendered by the vanilla 1.8.9 `GuiConnecting` screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectingState {
    pub phase: ConnectingPhase,
    /// Optional status override (e.g. `"Encrypting..."`); falls back to `phase.status_text()`.
    pub custom_status: Option<String>,
}

impl ConnectingState {
    #[inline]
    pub fn new(phase: ConnectingPhase) -> Self {
        Self {
            phase,
            custom_status: None,
        }
    }

    #[inline]
    pub fn display_status(&self) -> &str {
        self.custom_status
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.phase.status_text())
    }
}

/// Interactive action on `GuiConnecting`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectingAction {
    Cancel,
}

/// Returns `(x, y, width, height)` for the `GuiConnecting` `"Cancel"` button
/// Keep the action 36 GUI units beneath the status line.
#[inline]
pub const fn connecting_cancel_button_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    (
        (res.scaled_width as i32) / 2 - 100,
        (res.scaled_height as i32) / 2 - 10,
        BUTTON_WIDTH,
        BUTTON_HEIGHT,
    )
}

/// Hit-tests the `GuiConnecting` `"Cancel"` button at physical pixel `(mouse_x_px, mouse_y_px)`.
pub fn connecting_action_at(
    res: ScaledResolution,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<ConnectingAction> {
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;
    let (bx, by, bw, bh) = connecting_cancel_button_rect(res);
    if point_in_rect(mouse_gui_x, mouse_gui_y, bx, by, bw, bh) {
        Some(ConnectingAction::Cancel)
    } else {
        None
    }
}

/// Both connection states place one centered button behind the status text.
fn status_panel(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    [mx, my]: [f32; 2],
    (x, y, w, h): (i32, i32, i32, i32),
    label: &str,
    message: impl FnOnce(&mut ScreenDrawBatches),
) {
    options_background(out, res);
    let scale = res.scale_factor as f32;
    let hovered = mouse_to_gui(res, mx, my)
        .is_some_and(|(px, py)| point_in_rect(px, py, x, y, w, h));
    let widgets = out.batch_mut(ScreenTexture::GuiWidgets);
    push_vanilla_button_bg(widgets, x, y, w, h, button_uv(true, hovered), scale);
    message(out);
    let color = button_text_color(true, hovered);
    push_centered_button_label(out, x, y, w, h, label, color, scale);
    out.prune_empty();
}

/// Builds `GuiConnecting` draw batches.
pub fn build_connecting_screen(
    res: ScaledResolution,
    state: &ConnectingState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    build_connecting_screen_into(&mut out, res, state, mouse_x_px, mouse_y_px);
    out
}

/// Appends `GuiConnecting` draw batches into `out`.
pub fn build_connecting_screen_into(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    state: &ConnectingState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) {
    if !is_valid_resolution(res) {
        return;
    }

    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    let gui_scale = res.scale_factor as f32;
    let status = if state.custom_status.as_deref().is_some_and(|status| !status.is_empty()) {
        std::borrow::Cow::Borrowed(state.display_status())
    } else {
        match state.phase {
            ConnectingPhase::Connecting => tr("connect.connecting", "Connecting to the server..."),
            ConnectingPhase::LoggingIn => tr("connect.authorizing", "Logging in..."),
        }
    };
    let cancel_label = tr("gui.cancel", "Cancel");
    status_panel(out, res, [mouse_x_px, mouse_y_px], connecting_cancel_button_rect(res), &cancel_label, |out| {
        if !crate::options_view::push_modern_label(out,[gui_width/2-110,gui_height/2-54,220,16],gui_scale,&status,WHITE) {
            push_centered_text(out, gui_width / 2, gui_height / 2 - 50, &status, WHITE, gui_scale);
        }
    });
}

// Downloading Terrain Screen (`GuiDownloadTerrain.java`)

/// State rendered by the vanilla 1.8.9 `GuiDownloadTerrain` screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadingTerrainState {
    /// Status string (vanilla default: `"Downloading terrain"`).
    pub message: String,
}

impl Default for DownloadingTerrainState {
    fn default() -> Self {
        Self {
            message: "Downloading terrain".to_string(),
        }
    }
}

/// Builds `GuiDownloadTerrain` draw batches.
pub fn build_downloading_terrain_screen(
    res: ScaledResolution,
    state: &DownloadingTerrainState,
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    build_downloading_terrain_screen_into(&mut out, res, state);
    out
}

/// Appends `GuiDownloadTerrain` draw batches into `out`.
pub fn terrain_transition(res: ScaledResolution, accent: [f32;4], time: f64, still: bool) -> ScreenDrawBatches {
    if !crate::options_view::modern_controls() || !is_valid_resolution(res) {
        return build_downloading_terrain_screen(res,&DownloadingTerrainState::default());
    }
    let mut out = ScreenDrawBatches::new();
    let s = res.scale_factor as f32;
    let (w,h) = (res.display_width as f32,res.display_height as f32);
    let mid = [w*0.5,h*0.5];
    let d = out.batch_mut(ScreenTexture::Solid);
    d.push_gradient_rect(0.,0.,w,h,[0.037,0.041,0.076,1.],[0.012,0.014,0.024,1.]);
    let mut bloom = accent;
    bloom[3] = 0.14;
    d.push_glow(mid[0],mid[1],h*0.62,bloom);
    // Offset contour lines suggest terrain without claiming a completion percentage.
    for layer in 0..3 {
        for col in -18..=18 {
            let x = col as f32;
            let phase = if still {0.} else {time as f32*0.8};
            let ridge = 6.*(x*0.22+layer as f32*0.65+phase).sin()+3.*(x*0.54-phase).sin();
            let mut ink = accent;
            ink[3] = (1.-(x/19.).powi(2))*(0.88-0.25*layer as f32);
            d.push_circle(mid[0]+x*4.2*s,mid[1]+(ridge+layer as f32*4.-18.)*s,1.18*s,ink);
        }
    }
    let label = tr("multiplayer.downloadingTerrain","Downloading terrain");
    let (cx,cy) = (res.scaled_width as i32/2,res.scaled_height as i32/2+12);
    if !crate::options_view::push_modern_label(&mut out,[cx-120,cy-5,240,16],s,&label,WHITE) {
        push_centered_text(&mut out,cx,cy,&label,WHITE,s);
    }
    out
}

pub fn build_downloading_terrain_screen_into(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    state: &DownloadingTerrainState,
) {
    if !is_valid_resolution(res) {
        return;
    }

    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    let gui_scale = res.scale_factor as f32;

    // 1. Real tiled `options_background.png` backdrop (`GuiDownloadTerrain.java:34`)
    options_background(out, res);

    // 2. Centered `"Downloading terrain"` at `(sw/2, sh/2 - 50)` (`GuiDownloadTerrain.java:35`)
    let msg = if state.message.is_empty() || state.message == "Downloading terrain" {
        tr("multiplayer.downloadingTerrain", "Downloading terrain")
    } else {
        std::borrow::Cow::Borrowed(state.message.as_str())
    };
    push_centered_text(out, gui_width / 2, gui_height / 2 - 50, &msg, WHITE, gui_scale);

    out.prune_empty();
}

// Disconnected Screen (`GuiDisconnected.java`)

/// State rendered by the vanilla 1.8.9 `GuiDisconnected` screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisconnectedState {
    /// Header title in `#AAAAAA` (vanilla default: `"Connection Lost"`, or `"Failed to connect to the server"`).
    pub title: String,
    /// Full kick / disconnect message (wrapped to `sw - 50`, supports Minecraft `§` codes & `\n`).
    pub reason: String,
    /// Bottom button label (vanilla default: `"Back to server list"`).
    pub button_label: String,
}

impl Default for DisconnectedState {
    fn default() -> Self {
        Self::connection_lost("")
    }
}

impl DisconnectedState {
    /// Creates a `"Connection Lost"` screen with the given kick reason.
    pub fn connection_lost(reason: impl Into<String>) -> Self {
        Self {
            title: "Connection Lost".to_string(),
            reason: reason.into(),
            button_label: "Back to server list".to_string(),
        }
    }

    /// Creates a `"Failed to connect to the server"` screen with the given error reason.
    pub fn connect_failed(reason: impl Into<String>) -> Self {
        Self {
            title: "Failed to connect to the server".to_string(),
            reason: reason.into(),
            button_label: "Back to server list".to_string(),
        }
    }
}

/// Interactive action on `GuiDisconnected`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisconnectedAction {
    BackToServerList,
}

/// Keep wrapping, drawing and the clickable button on the same metrics.
/// The menu font is proportional, so bitmap line lengths cannot be reused.
struct DisconnectLayout {
    lines: Vec<Vec<valkyria_chat::StyledSpan>>,
    font: Option<std::sync::Arc<crate::modern_font::ModernFontAtlas>>,
    line_height: i32,
    size: f32,
}

impl DisconnectLayout {
    fn new(res: ScaledResolution, reason: &str) -> Self {
        let spans = valkyria_chat::parse_legacy_codes(reason);
        let font = crate::options_view::menu_font().filter(|font| {
            spans.iter().all(|s| {
                !s.style.obfuscated && !s.style.italic && s.text.split('\n').all(|line| font.supports(line))
            })
        });
        let width = (res.scaled_width as i32 - 50).max(50) as u32;
        let wrap = |size| {
            // Fixed-point units retain fractional glyph advances until the line breaks.
            valkyria_chat::wrap_spans_with_measurer(&spans, width * 64, true, |ch, bold| {
                let mut bytes = [0; 4];
                let text = ch.encode_utf8(&mut bytes);
                let advance = if let Some(font) = &font {
                    font.measure_text(size, bold, text)
                } else {
                    crate::quad::measure_unicode_text(1., text) + u8::from(bold) as f32
                };
                (advance * 64.).ceil() as u32
            })
        };
        let mut size = 12.;
        let mut line_height = if font.is_some() { 13 } else { FONT_LINE_HEIGHT };
        let mut lines = wrap(size);
        // Keep the full reason above the return button on small GUI scales.
        while font.is_some() && size > 9. && lines.len() as i32 * line_height + 76 > res.scaled_height as i32 {
            size -= 1.;
            line_height -= 1;
            lines = wrap(size);
        }
        Self { lines, font, line_height, size }
    }

    fn height(&self) -> i32 {
        self.lines.len() as i32 * self.line_height
    }

    fn button(&self, res: ScaledResolution) -> (i32, i32, i32, i32) {
        let h = res.scaled_height as i32;
        (res.scaled_width as i32 / 2 - 100, (h / 2 + self.height() / 2 + self.line_height).min(h - 30),
            BUTTON_WIDTH, BUTTON_HEIGHT)
    }

    fn draw(&self, out: &mut ScreenDrawBatches, res: ScaledResolution) {
        use crate::modern_font::PINNED_MODERN_FONT_ATLAS_KEY;
        let scale = res.scale_factor as f32;
        let mut y = res.scaled_height as i32 / 2 - self.height() / 2;
        for line in &self.lines {
            if let Some(font) = &self.font {
                let px = self.size * scale;
                let width = |s: &valkyria_chat::StyledSpan| font.measure_text(px, s.style.bold, &s.text);
                let mut x = (res.scaled_width as f32 * scale - line.iter().map(width).sum::<f32>()) * 0.5;
                let center = (y as f32 + self.line_height as f32 * 0.5) * scale;
                for span in line {
                    let style = span.style;
                    let color = style.color.rgba_f32();
                    let len = width(span);
                    font.push_menu_label(
                        out.batch_mut(ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY)),
                        x, center, px, style.bold, &span.text, color, true,
                    );
                    for (show, dy) in [(style.underlined, 0.44), (style.strikethrough, 0.)] {
                        if show {
                            out.batch_mut(ScreenTexture::Solid).push_rect(
                                x, (center + px * dy).round(), len, (px * 0.06).round().max(1.), color,
                            );
                        }
                    }
                    x += len;
                }
            } else {
                let text = valkyria_chat::spans_to_legacy_formatted(line);
                let width = crate::quad::measure_unicode_text(1., &text);
                let left = (res.scaled_width as f32 - width) * 0.5 * scale;
                crate::screens::push_screen_text(out, left, y as f32 * scale, scale, &text, WHITE, true);
            }
            y += self.line_height;
        }
    }
}

pub fn disconnected_wrapped_lines(res: ScaledResolution, reason: &str) -> Vec<String> {
    DisconnectLayout::new(res, reason).lines.iter()
        .map(|line| valkyria_chat::spans_to_legacy_formatted(line))
        .collect()
}

pub fn disconnected_button_rect(
    res: ScaledResolution,
    state: &DisconnectedState,
) -> (i32, i32, i32, i32) {
    DisconnectLayout::new(res, &state.reason).button(res)
}

/// Hit-tests the `GuiDisconnected` `"Back to server list"` button at physical pixel `(mouse_x_px, mouse_y_px)`.
pub fn disconnected_action_at(
    res: ScaledResolution,
    state: &DisconnectedState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<DisconnectedAction> {
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;
    let (bx, by, bw, bh) = disconnected_button_rect(res, state);
    if point_in_rect(mouse_gui_x, mouse_gui_y, bx, by, bw, bh) {
        Some(DisconnectedAction::BackToServerList)
    } else {
        None
    }
}

/// Builds `GuiDisconnected` draw batches.
pub fn build_disconnected_screen(
    res: ScaledResolution,
    state: &DisconnectedState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    build_disconnected_screen_into(&mut out, res, state, mouse_x_px, mouse_y_px);
    out
}

/// Appends `GuiDisconnected` draw batches into `out`.
pub fn build_disconnected_screen_into(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    state: &DisconnectedState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) {
    if !is_valid_resolution(res) {
        return;
    }

    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    let gui_scale = res.scale_factor as f32;

    let layout = DisconnectLayout::new(res, &state.reason);
    let btn_label = if state.button_label.is_empty() || state.button_label == "Back to server list" {
        tr("gui.toMenu", "Back to server list")
    } else {
        std::borrow::Cow::Borrowed(state.button_label.as_str())
    };
    status_panel(out, res, [mouse_x_px, mouse_y_px], layout.button(res), &btn_label, |out| {
        let title = if state.title.is_empty() || state.title == "Connection Lost" {
            tr("disconnect.lost", "Connection Lost")
        } else if state.title == "Failed to connect to the server" {
            tr("connect.failed", "Failed to connect to the server")
        } else {
            std::borrow::Cow::Borrowed(state.title.as_str())
        };
        let title_y = gui_height / 2 - layout.height() / 2 - FONT_LINE_HEIGHT * 2;
        push_centered_text(out, gui_width / 2, title_y, &title, DISCONNECT_TITLE_GRAY_COLOR, gui_scale);

        layout.draw(out, res);
    });
}
