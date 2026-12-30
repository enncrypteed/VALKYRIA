//! ScreenChatOptions

use super::{DEFAULT_CHAT_UNFOCUSED_HEIGHT, OPTION_BUTTON_WIDTH};
use crate::components::point_in_rect;
use crate::components::buttons::{clamp_unit_ratio, on_off_label, set_ratio, slider_ratio_at};
use crate::components::text::push_centered_title_screen;
use crate::settings_screens::grid::{self, Control};
use crate::i18n_bridge::tr;
use crate::screens::{BUTTON_HEIGHT, BUTTON_WIDTH, ScreenDrawBatches, mouse_to_gui};
use crate::vanilla_hud::ScaledResolution;

pub use crate::settings_screens::ChatVisibility;

/// All 10 vanilla 1.8.9 `ScreenChatOptions` controls in exact grid order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatOptionControl {
    Visibility,
    Colors,
    WebLinks,
    Opacity,
    PromptLinks,
    Scale,
    FocusedHeight,
    UnfocusedHeight,
    Width,
    ReducedDebugInfo,
}

pub const CHAT_OPTION_CONTROLS: [ChatOptionControl; 10] = [
    ChatOptionControl::Visibility,
    ChatOptionControl::Colors,
    ChatOptionControl::WebLinks,
    ChatOptionControl::Opacity,
    ChatOptionControl::PromptLinks,
    ChatOptionControl::Scale,
    ChatOptionControl::FocusedHeight,
    ChatOptionControl::UnfocusedHeight,
    ChatOptionControl::Width,
    ChatOptionControl::ReducedDebugInfo,
];

impl ChatOptionControl {
    /// Returns `true` if this control renders as a `GuiOptionSlider`.
    #[inline]
    pub const fn is_slider(self) -> bool {
        matches!(
            self,
            Self::Opacity
                | Self::Scale
                | Self::FocusedHeight
                | Self::UnfocusedHeight
                | Self::Width
        )
    }
}

/// Vanilla 1.8.9 `ScreenChatOptions` state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatOptionsState {
    pub visibility: ChatVisibility,
    pub colors: bool,
    pub web_links: bool,
    /// `0.0..=1.0`, rendered as `10%..=100%`.
    pub opacity: f32,
    pub prompt_links: bool,
    /// `0.0..=1.0`, rendered as `OFF` / `1%..=100%`.
    pub scale: f32,
    /// `0.0..=1.0`, rendered as `20px..=180px` (default `0.44366196` = `90px`).
    pub unfocused_height: f32,
    /// `0.0..=1.0`, rendered as `20px..=180px` (default `1.0` = `180px`).
    pub focused_height: f32,
    /// `0.0..=1.0`, rendered as `40px..=320px` (default `1.0` = `320px`).
    pub width: f32,
    pub reduced_debug_info: bool,
}

impl Default for ChatOptionsState {
    fn default() -> Self {
        Self {
            visibility: ChatVisibility::Full,
            colors: true,
            web_links: true,
            opacity: 1.0,
            prompt_links: true,
            scale: 1.0,
            unfocused_height: DEFAULT_CHAT_UNFOCUSED_HEIGHT,
            focused_height: 1.0,
            width: 1.0,
            reduced_debug_info: false,
        }
    }
}

/// Interactive action emitted by [`chat_options_click_at`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChatOptionsAction {
    CycleVisibility(ChatVisibility),
    ToggleColors(bool),
    ToggleWebLinks(bool),
    SetOpacity(f32),
    TogglePromptLinks(bool),
    SetScale(f32),
    SetFocusedHeight(f32),
    SetUnfocusedHeight(f32),
    SetWidth(f32),
    ToggleReducedDebugInfo(bool),
    Done,
}

impl ChatOptionsState {
    /// Applies a [`ChatOptionsAction`] to `self`. Returns `true` on `Done`.
    pub fn apply(&mut self, action: ChatOptionsAction) -> bool {
        match action {
            ChatOptionsAction::CycleVisibility(value) => self.visibility = value,
            ChatOptionsAction::ToggleColors(value) => self.colors = value,
            ChatOptionsAction::ToggleWebLinks(value) => self.web_links = value,
            ChatOptionsAction::SetOpacity(value) => set_ratio(&mut self.opacity, value),
            ChatOptionsAction::TogglePromptLinks(value) => self.prompt_links = value,
            ChatOptionsAction::SetScale(value) => set_ratio(&mut self.scale, value),
            ChatOptionsAction::SetFocusedHeight(value) => set_ratio(&mut self.focused_height, value),
            ChatOptionsAction::SetUnfocusedHeight(value) => set_ratio(&mut self.unfocused_height, value),
            ChatOptionsAction::SetWidth(value) => set_ratio(&mut self.width, value),
            ChatOptionsAction::ToggleReducedDebugInfo(value) => self.reduced_debug_info = value,
            ChatOptionsAction::Done => return true,
        }
        false
    }

    /// Exact vanilla `GuiNewChat.calculateChatboxWidth` (`40..=320` px).
    #[inline]
    pub fn width_px(&self) -> i32 {
        chatbox_width_px(self.width)
    }

    /// Exact vanilla `GuiNewChat.calculateChatboxHeight` for focused height (`20..=180` px).
    #[inline]
    pub fn focused_height_px(&self) -> i32 {
        chatbox_height_px(self.focused_height)
    }

    /// Exact vanilla `GuiNewChat.calculateChatboxHeight` for unfocused height (`20..=180` px).
    #[inline]
    pub fn unfocused_height_px(&self) -> i32 {
        chatbox_height_px(self.unfocused_height)
    }
}

pub use crate::settings_screens::{
    calculate_chatbox_height as chatbox_height_px,
    calculate_chatbox_width as chatbox_width_px,
};

/// Returns `(x, y, width, height)` in scaled GUI pixels for a `ScreenChatOptions` control.
#[inline]
pub const fn chat_option_rect(
    res: ScaledResolution,
    control: ChatOptionControl,
) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let base_y = (res.scaled_height as i32) / 6;
    let idx = match control {
        ChatOptionControl::Visibility => 0,
        ChatOptionControl::Colors => 1,
        ChatOptionControl::WebLinks => 2,
        ChatOptionControl::Opacity => 3,
        ChatOptionControl::PromptLinks => 4,
        ChatOptionControl::Scale => 5,
        ChatOptionControl::FocusedHeight => 6,
        ChatOptionControl::UnfocusedHeight => 7,
        ChatOptionControl::Width => 8,
        ChatOptionControl::ReducedDebugInfo => 9,
    };
    let x = gui_width / 2 - 155 + (idx % 2) * 160;
    let y = base_y + 24 * (idx / 2);
    (x, y, OPTION_BUTTON_WIDTH, BUTTON_HEIGHT)
}

/// Returns `(x, y, width, height)` for the `ScreenChatOptions` `"Done"` button.
#[inline]
pub const fn chat_options_done_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    (gui_width / 2 - BUTTON_WIDTH / 2, gui_height / 6 + 120, BUTTON_WIDTH, BUTTON_HEIGHT)
}

/// Formats the exact vanilla 1.8.9 localized label for a [`ChatOptionControl`].
pub fn format_chat_option_text(control: ChatOptionControl, state: &ChatOptionsState) -> String {
    match control {
        ChatOptionControl::Visibility => {
            let prefix = tr("options.chat.visibility", "Chat");
            let val = match state.visibility {
                ChatVisibility::Full => tr("options.chat.visibility.full", "Shown"),
                ChatVisibility::System => tr("options.chat.visibility.system", "Commands Only"),
                ChatVisibility::Hidden => tr("options.chat.visibility.hidden", "Hidden"),
            };
            format!("{prefix}: {val}")
        }
        ChatOptionControl::Colors => {
            let prefix = tr("options.chat.color", "Colors");
            on_off_label(&prefix, state.colors)
        }
        ChatOptionControl::WebLinks => {
            let prefix = tr("options.chat.links", "Web Links");
            on_off_label(&prefix, state.web_links)
        }
        ChatOptionControl::Opacity => {
            let prefix = tr("options.chat.opacity", "Opacity");
            let pct = (clamp_unit_ratio(state.opacity) * 90.0 + 10.0).round() as i32;
            format!("{prefix}: {pct}%")
        }
        ChatOptionControl::PromptLinks => {
            let prefix = tr("options.chat.links.prompt", "Prompt on Links");
            on_off_label(&prefix, state.prompt_links)
        }
        ChatOptionControl::Scale => {
            let prefix = tr("options.chat.scale", "Scale");
            let chat_scale = clamp_unit_ratio(state.scale);
            if chat_scale <= 0.0001 {
                format!("{prefix}: {}", tr("options.off", "OFF"))
            } else {
                let pct = (chat_scale * 100.0).round() as i32;
                format!("{prefix}: {pct}%")
            }
        }
        ChatOptionControl::FocusedHeight => {
            let prefix = tr("options.chat.height.focused", "Focused Height");
            format!("{prefix}: {}px", state.focused_height_px())
        }
        ChatOptionControl::UnfocusedHeight => {
            let prefix = tr("options.chat.height.unfocused", "Unfocused Height");
            format!("{prefix}: {}px", state.unfocused_height_px())
        }
        ChatOptionControl::Width => {
            let prefix = tr("options.chat.width", "Width");
            format!("{prefix}: {}px", state.width_px())
        }
        ChatOptionControl::ReducedDebugInfo => {
            let prefix = tr("options.reducedDebugInfo", "Reduced Debug Info");
            on_off_label(&prefix, state.reduced_debug_info)
        }
    }
}

/// Hit-tests `ScreenChatOptions` at physical display pixel `(mouse_x_px, mouse_y_px)`.
pub fn chat_options_click_at(
    res: ScaledResolution,
    state: &ChatOptionsState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<ChatOptionsAction> {
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;
    let slider_gui_x = mouse_x_px / (res.scale_factor as f32);

    for control in CHAT_OPTION_CONTROLS {
        let (bx, by, bw, bh) = chat_option_rect(res, control);
        if !point_in_rect(mouse_gui_x, mouse_gui_y, bx, by, bw, bh) {
            continue;
        }
        return Some(match control {
            ChatOptionControl::Visibility => {
                ChatOptionsAction::CycleVisibility(state.visibility.next())
            }
            ChatOptionControl::Colors => ChatOptionsAction::ToggleColors(!state.colors),
            ChatOptionControl::WebLinks => ChatOptionsAction::ToggleWebLinks(!state.web_links),
            ChatOptionControl::Opacity => {
                ChatOptionsAction::SetOpacity(slider_ratio_at(slider_gui_x, bx, bw))
            }
            ChatOptionControl::PromptLinks => {
                ChatOptionsAction::TogglePromptLinks(!state.prompt_links)
            }
            ChatOptionControl::Scale => {
                ChatOptionsAction::SetScale(slider_ratio_at(slider_gui_x, bx, bw))
            }
            ChatOptionControl::FocusedHeight => {
                ChatOptionsAction::SetFocusedHeight(slider_ratio_at(slider_gui_x, bx, bw))
            }
            ChatOptionControl::UnfocusedHeight => {
                ChatOptionsAction::SetUnfocusedHeight(slider_ratio_at(slider_gui_x, bx, bw))
            }
            ChatOptionControl::Width => {
                ChatOptionsAction::SetWidth(slider_ratio_at(slider_gui_x, bx, bw))
            }
            ChatOptionControl::ReducedDebugInfo => {
                ChatOptionsAction::ToggleReducedDebugInfo(!state.reduced_debug_info)
            }
        });
    }

    let (dx, dy, dw, dh) = chat_options_done_rect(res);
    if point_in_rect(mouse_gui_x, mouse_gui_y, dx, dy, dw, dh) {
        return Some(ChatOptionsAction::Done);
    }

    None
}

/// Builds `ScreenChatOptions` draw batches.
pub fn build_chat_options_screen(
    res: ScaledResolution,
    state: &ChatOptionsState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    grid::draw(
        res,
        [mouse_x_px, mouse_y_px],
        chat_options_done_rect(res),
        || CHAT_OPTION_CONTROLS.map(|control| {
            let slider = match control {
                ChatOptionControl::Opacity => Some(state.opacity),
                ChatOptionControl::Scale => Some(state.scale),
                ChatOptionControl::FocusedHeight => Some(state.focused_height),
                ChatOptionControl::UnfocusedHeight => Some(state.unfocused_height),
                ChatOptionControl::Width => Some(state.width),
                _ => None,
            };
            Control::new(chat_option_rect(res, control), format_chat_option_text(control, state))
                .slider(slider.map(clamp_unit_ratio))
        }),
        |out, _| {
            let title = tr("options.chat.title", "Chat Settings...");
            push_centered_title_screen(out, res.scaled_width as i32, 20, &title, res.scale_factor as f32);
        },
    )
}
