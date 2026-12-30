//! GuiConfirmOpenLink

use super::LINK_WARNING_RED;
use crate::components::{is_valid_resolution, point_in_rect};
use crate::components::background::options_background;
use crate::components::controls::{Control, draw_controls};
use crate::components::text::push_centered_title_screen;
use crate::i18n_bridge::tr;
use crate::quad::measure_unicode_text;
use crate::screens::{BUTTON_HEIGHT, ScreenDrawBatches, mouse_to_gui, push_screen_text};
use crate::vanilla_hud::ScaledResolution;

/// Vanilla 1.8.9 `GuiConfirmOpenLink` state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmLinkState {
    pub url: String,
    /// Whether to display the red trust warning (`"Never open links from people that you don't trust!"`).
    pub show_security_warning: bool,
}

impl ConfirmLinkState {
    /// Creates a new `GuiConfirmOpenLink` prompt for `url` with security warning enabled.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            show_security_warning: true,
        }
    }
}

/// Interactive action emitted by [`confirm_link_click_at`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConfirmLinkAction {
    Open,
    Copy,
    Cancel,
}

pub(super) const CONFIRM_LINK_ACTIONS: [ConfirmLinkAction; 3] = [
    ConfirmLinkAction::Open,
    ConfirmLinkAction::Copy,
    ConfirmLinkAction::Cancel,
];

/// Returns `(x, y, width, height)` in scaled GUI pixels for a `GuiConfirmOpenLink` button
/// (`GuiConfirmOpenLink.java:27-29`: three `100×20` buttons at `y = sh / 6 + 96`).
#[inline]
pub const fn confirm_link_button_rect(
    res: ScaledResolution,
    action: ConfirmLinkAction,
) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    let y = gui_height / 6 + 96;
    match action {
        ConfirmLinkAction::Open => (gui_width / 2 - 50 - 105, y, 100, BUTTON_HEIGHT),
        ConfirmLinkAction::Copy => (gui_width / 2 - 50, y, 100, BUTTON_HEIGHT),
        ConfirmLinkAction::Cancel => (gui_width / 2 - 50 + 105, y, 100, BUTTON_HEIGHT),
    }
}

/// Hit-tests `GuiConfirmOpenLink` at physical display pixel `(mouse_x_px, mouse_y_px)`.
pub fn confirm_link_click_at(
    res: ScaledResolution,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<ConfirmLinkAction> {
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;
    for action in CONFIRM_LINK_ACTIONS {
        let (bx, by, bw, bh) = confirm_link_button_rect(res, action);
        if point_in_rect(mouse_gui_x, mouse_gui_y, bx, by, bw, bh) {
            return Some(action);
        }
    }
    None
}

/// Builds `GuiConfirmOpenLink` draw batches.
pub fn build_confirm_link_screen(
    res: ScaledResolution,
    state: &ConfirmLinkState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    if !is_valid_resolution(res) {
        return out;
    }

    let gui_width = res.scaled_width as i32;
    let gui_scale = res.scale_factor as f32;
    let mouse_gui = mouse_to_gui(res, mouse_x_px, mouse_y_px);

    options_background(&mut out, res);

    let buttons = CONFIRM_LINK_ACTIONS.map(|action| {
        let label = match action {
            ConfirmLinkAction::Open => tr("gui.yes", "Yes"),
            ConfirmLinkAction::Copy => tr("chat.copy", "Copy to Clipboard"),
            ConfirmLinkAction::Cancel => tr("gui.no", "No"),
        };
        Control::new(confirm_link_button_rect(res, action), label)
    });
    draw_controls(&mut out, mouse_gui, gui_scale, buttons.iter(), |out| {
        let prompt = tr(
            "chat.link.confirm",
            "Are you sure you want to open the following website?",
        );
        push_centered_title_screen(out, gui_width, 70, &prompt, gui_scale);
        push_centered_title_screen(out, gui_width, 90, &state.url, gui_scale);
        if state.show_security_warning {
            let warning = tr(
                "chat.link.warning",
                "Never open links from people that you don't trust!",
            );
            let ww = measure_unicode_text(1.0, &warning);
            push_screen_text(
                out,
                (((gui_width as f32) - ww) * 0.5) * gui_scale,
                110.0 * gui_scale,
                gui_scale,
                &warning,
                LINK_WARNING_RED,
                true,
            );
        }
    });

    out.prune_empty();
    out
}

// GuiDownloadTerrain

/// Builds `GuiDownloadTerrain` draw batches:
/// localized `"Downloading terrain"` centered at `y = sh / 2 - 50` over tiled `OptionsBackground`.
pub fn build_download_terrain_screen(res: ScaledResolution) -> ScreenDrawBatches {
    crate::world_and_server_screens::build_downloading_terrain_screen(
        res,
        &crate::world_and_server_screens::DownloadingTerrainState::default(),
    )
}
