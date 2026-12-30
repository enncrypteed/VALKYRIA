//! GuiRenameWorld

use super::LABEL_GRAY;
use crate::components::{is_valid_resolution, point_in_rect};
use crate::components::background::options_background;
use crate::components::controls::{Control, draw_controls};
use crate::components::text::push_centered_title_screen;
use crate::debug_and_widgets::GuiTextField;
use crate::i18n_bridge::tr;
use crate::screens::{BUTTON_HEIGHT, BUTTON_WIDTH, ScreenDrawBatches, mouse_to_gui, push_screen_text};
use crate::vanilla_hud::ScaledResolution;

/// Vanilla 1.8.9 `GuiRenameWorld` state (`GuiTextField` + Rename + Cancel).
#[derive(Clone, Debug)]
pub struct RenameWorldState {
    pub folder_name: String,
    pub name_field: GuiTextField,
}

/// Interactive action emitted by [`rename_world_click_at`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenameWorldAction {
    FocusField,
    Rename(String),
    Cancel,
}

impl RenameWorldState {
    /// Creates a new `GuiRenameWorld` state pre-filled and focused with `current_name`.
    pub fn new(folder_name: impl Into<String>, current_name: impl Into<String>) -> Self {
        let mut field = GuiTextField::new(2, 0, 60, BUTTON_WIDTH, BUTTON_HEIGHT);
        field.set_max_string_length(32);
        field.set_text(&current_name.into());
        field.set_focused(true);
        Self {
            folder_name: folder_name.into(),
            name_field: field,
        }
    }

    /// Returns `true` when the trimmed name is non-empty (vanilla disables `"Rename"` when blank).
    #[inline]
    pub fn can_rename(&self) -> bool {
        !self.name_field.text().trim().is_empty()
    }

    /// Returns the trimmed world name string.
    #[inline]
    pub fn trimmed_name(&self) -> &str {
        self.name_field.text().trim()
    }
}

/// Returns `(x, y, width, height)` for the `GuiRenameWorld` name text field.
#[inline]
pub const fn rename_world_field_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    (gui_width / 2 - 100, 60, BUTTON_WIDTH, BUTTON_HEIGHT)
}

/// Returns `(x, y, width, height)` for the `GuiRenameWorld` `"Rename"` button.
#[inline]
pub const fn rename_world_confirm_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    (gui_width / 2 - 100, gui_height / 4 + 96 + 12, BUTTON_WIDTH, BUTTON_HEIGHT)
}

/// Returns `(x, y, width, height)` for the `GuiRenameWorld` `"Cancel"` button.
#[inline]
pub const fn rename_world_cancel_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    (gui_width / 2 - 100, gui_height / 4 + 120 + 12, BUTTON_WIDTH, BUTTON_HEIGHT)
}

/// Hit-tests `GuiRenameWorld` at physical display pixel `(mouse_x_px, mouse_y_px)`.
pub fn rename_world_click_at(
    res: ScaledResolution,
    state: &RenameWorldState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<RenameWorldAction> {
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;

    let (fx, fy, fw, fh) = rename_world_field_rect(res);
    if point_in_rect(mouse_gui_x, mouse_gui_y, fx, fy, fw, fh) {
        return Some(RenameWorldAction::FocusField);
    }

    let (rx, ry, rw, rh) = rename_world_confirm_rect(res);
    if state.can_rename() && point_in_rect(mouse_gui_x, mouse_gui_y, rx, ry, rw, rh) {
        return Some(RenameWorldAction::Rename(state.trimmed_name().to_string()));
    }

    let (cx, cy, cw, ch) = rename_world_cancel_rect(res);
    if point_in_rect(mouse_gui_x, mouse_gui_y, cx, cy, cw, ch) {
        return Some(RenameWorldAction::Cancel);
    }

    None
}

/// Builds `GuiRenameWorld` draw batches.
pub fn build_rename_world_screen(
    res: ScaledResolution,
    state: &RenameWorldState,
    mouse_x_px: f32,
    mouse_y_px: f32,
    elapsed_secs: f64,
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    if !is_valid_resolution(res) {
        return out;
    }

    let gui_width = res.scaled_width as i32;
    let gui_scale = res.scale_factor as f32;
    let mouse_gui = mouse_to_gui(res, mouse_x_px, mouse_y_px);

    options_background(&mut out, res);

    // Text field positioned at exact vanilla coordinates `(sw/2 - 100, 60, 200, 20)`
    let name_rect = rename_world_field_rect(res);
    state.name_field.render_at(&mut out, res, name_rect, elapsed_secs);

    let buttons = [
        Control::new(rename_world_confirm_rect(res), tr("selectWorld.renameButton", "Rename"))
            .enabled(state.can_rename()),
        Control::new(rename_world_cancel_rect(res), tr("gui.cancel", "Cancel")),
    ];
    draw_controls(&mut out, mouse_gui, gui_scale, buttons.iter(), |out| {
        let title = tr("selectWorld.renameTitle", "Rename World");
        let label = tr("selectWorld.enterName", "World Name");
        push_centered_title_screen(out, gui_width, 20, &title, gui_scale);
        push_screen_text(out, name_rect.0 as f32 * gui_scale, 47. * gui_scale, gui_scale, &label, LABEL_GRAY, true);
    });
    out.prune_empty();
    out
}
