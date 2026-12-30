//! Sleep Screen (`GuiSleepMP.java`)

use super::push_centered_button_label;
use crate::components::{is_valid_resolution, point_in_rect};
use crate::components::buttons::{button_text_color, button_uv, push_vanilla_button_bg};
use crate::i18n_bridge::tr;
use crate::screens::{BUTTON_HEIGHT, BUTTON_WIDTH, ScreenDrawBatches, ScreenTexture, mouse_to_gui};
use crate::vanilla_hud::ScaledResolution;

/// Interactive action on the vanilla 1.8.9 Sleeping overlay screen (`GuiSleepMP.java`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SleepScreenAction {
    /// Clicked the `"Leave Bed"` button (`GuiSleepMP.java:14`, sends stop-sleeping entity action).
    LeaveBed,
}

/// Returns `(x, y, width, height)` in scaled GUI pixels for the `"Leave Bed"` button
/// (`GuiSleepMP.java:14`: `width / 2 - 100, height - 40, 200, 20`).
#[inline]
pub const fn sleep_leave_bed_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    (
        (res.scaled_width as i32) / 2 - BUTTON_WIDTH / 2,
        (res.scaled_height as i32) - 40,
        BUTTON_WIDTH,
        BUTTON_HEIGHT,
    )
}

/// Hit-tests the `"Leave Bed"` button on `GuiSleepMP` at display pixel `(mouse_x_px, mouse_y_px)`.
pub fn sleep_click_at(
    res: ScaledResolution,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<SleepScreenAction> {
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;
    let (bx, by, bw, bh) = sleep_leave_bed_rect(res);
    if point_in_rect(mouse_gui_x, mouse_gui_y, bx, by, bw, bh) {
        Some(SleepScreenAction::LeaveBed)
    } else {
        None
    }
}

fn draw_leave_bed(
    mut out: ScreenDrawBatches,
    res: ScaledResolution,
    mouse_x: f32,
    mouse_y: f32,
) -> ScreenDrawBatches {
    if !is_valid_resolution(res) {
        return out;
    }
    let scale = res.scale_factor as f32;
    let (x, y, w, h) = sleep_leave_bed_rect(res);
    let hovered = sleep_click_at(res, mouse_x, mouse_y).is_some();
    push_vanilla_button_bg(
        out.batch_mut(ScreenTexture::GuiWidgets),
        x, y, w, h, button_uv(true, hovered), scale,
    );
    let label = tr("multiplayer.stopSleeping", "Leave Bed");
    push_centered_button_label(
        &mut out, x, y, w, h, &label, button_text_color(true, hovered), scale,
    );
    out.prune_empty();
    out
}

/// The sleep screen uses the live chat editor, including selection and scrolling.
pub fn build_sleep_screen_with_chat_state(
    res: ScaledResolution,
    mouse_x: f32,
    mouse_y: f32,
    chat: &crate::screens::ChatInputState,
    time_secs: f64,
) -> ScreenDrawBatches {
    let chat = crate::screens::build_chat_screen(res, chat, time_secs);
    draw_leave_bed(chat, res, mouse_x, mouse_y)
}

#[cfg(test)]
pub(crate) fn build_sleep_screen(
    res: ScaledResolution,
    mouse_x: f32,
    mouse_y: f32,
) -> ScreenDrawBatches {
    draw_leave_bed(ScreenDrawBatches::new(), res, mouse_x, mouse_y)
}
