//! Chat Settings (`ScreenChatOptions.java`)

use super::{
    CHAT_HEIGHT_MAX_PX, CHAT_HEIGHT_MIN_PX, CHAT_WIDTH_MAX_PX, CHAT_WIDTH_MIN_PX, DEFAULT_CHAT_HEIGHT_UNFOCUSED,
};
use crate::components::buttons::{clamp_unit_ratio, set_ratio};

/// Vanilla 1.8.9 `EntityPlayer.EnumChatVisibility`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ChatVisibility {
    #[default]
    Full = 0,
    System = 1,
    Hidden = 2,
}

impl ChatVisibility {
    /// Cycles `Shown -> Commands Only -> Hidden -> Shown`.
    #[inline]
    pub const fn next(self) -> Self {
        match self {
            Self::Full => Self::System,
            Self::System => Self::Hidden,
            Self::Hidden => Self::Full,
        }
    }

    /// Exact vanilla 1.8.9 `en_US.lang` label (`options.chat.visibility.*`).
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Full => "Shown",
            Self::System => "Commands Only",
            Self::Hidden => "Hidden",
        }
    }
}

/// Exact 10 vanilla 1.8.9 controls in `ScreenChatOptions.java:7-18`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatSettingsOption {
    Visibility,
    Color,
    Links,
    Opacity,
    LinksPrompt,
    Scale,
    HeightFocused,
    HeightUnfocused,
    Width,
    ReducedDebugInfo,
}

pub const CHAT_SETTINGS_OPTIONS: [ChatSettingsOption; 10] = [
    ChatSettingsOption::Visibility,
    ChatSettingsOption::Color,
    ChatSettingsOption::Links,
    ChatSettingsOption::Opacity,
    ChatSettingsOption::LinksPrompt,
    ChatSettingsOption::Scale,
    ChatSettingsOption::HeightFocused,
    ChatSettingsOption::HeightUnfocused,
    ChatSettingsOption::Width,
    ChatSettingsOption::ReducedDebugInfo,
];

impl ChatSettingsOption {
    #[inline]
    pub const fn is_slider(self) -> bool {
        matches!(
            self,
            Self::Opacity | Self::Scale | Self::HeightFocused | Self::HeightUnfocused | Self::Width
        )
    }
}

/// Live values displayed and edited by the vanilla 1.8.9 Chat Settings screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatSettingsValues {
    pub visibility: ChatVisibility,
    pub colors: bool,
    pub web_links: bool,
    /// `0.0..=1.0`, displayed as `10%..=100%` (`GameSettings.java:574`).
    pub opacity: f32,
    pub prompt_on_links: bool,
    /// `0.0..=1.0`, displayed as `OFF` / `1%..=100%`.
    pub scale: f32,
    /// `0.0..=1.0`, displayed as `20px..=180px` (`GuiNewChat.calculateChatboxHeight`).
    pub height_focused: f32,
    /// `0.0..=1.0`, default `0.44366196` (`90px`).
    pub height_unfocused: f32,
    /// `0.0..=1.0`, displayed as `40px..=320px` (`GuiNewChat.calculateChatboxWidth`).
    pub width: f32,
    pub reduced_debug_info: bool,
}

impl Default for ChatSettingsValues {
    fn default() -> Self {
        Self {
            visibility: ChatVisibility::Full,
            colors: true,
            web_links: true,
            opacity: 1.0,
            prompt_on_links: true,
            scale: 1.0,
            height_focused: 1.0,
            height_unfocused: DEFAULT_CHAT_HEIGHT_UNFOCUSED,
            width: 1.0,
            reduced_debug_info: false,
        }
    }
}

/// Interactive action for the chat settings screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChatSettingsAction {
    CycleVisibility(ChatVisibility),
    ToggleColors(bool),
    ToggleWebLinks(bool),
    SetOpacity(f32),
    ToggleLinksPrompt(bool),
    SetScale(f32),
    SetHeightFocused(f32),
    SetHeightUnfocused(f32),
    SetWidth(f32),
    ToggleReducedDebugInfo(bool),
    Done,
}

impl ChatSettingsValues {
    /// Applies a [`ChatSettingsAction`] directly to `self`. Returns `true` when `Done`.
    pub fn apply(&mut self, action: ChatSettingsAction) -> bool {
        match action {
            ChatSettingsAction::CycleVisibility(value) => self.visibility = value,
            ChatSettingsAction::ToggleColors(value) => self.colors = value,
            ChatSettingsAction::ToggleWebLinks(value) => self.web_links = value,
            ChatSettingsAction::SetOpacity(value) => set_ratio(&mut self.opacity, value),
            ChatSettingsAction::ToggleLinksPrompt(value) => self.prompt_on_links = value,
            ChatSettingsAction::SetScale(value) => set_ratio(&mut self.scale, value),
            ChatSettingsAction::SetHeightFocused(value) => set_ratio(&mut self.height_focused, value),
            ChatSettingsAction::SetHeightUnfocused(value) => set_ratio(&mut self.height_unfocused, value),
            ChatSettingsAction::SetWidth(value) => set_ratio(&mut self.width, value),
            ChatSettingsAction::ToggleReducedDebugInfo(value) => self.reduced_debug_info = value,
            ChatSettingsAction::Done => return true,
        }
        false
    }
}

/// Exact vanilla `GuiNewChat.calculateChatboxWidth(float)` (`40..=320` px).
#[inline]
pub fn calculate_chatbox_width(ratio: f32) -> i32 {
    let r = clamp_unit_ratio(ratio);
    (r * ((CHAT_WIDTH_MAX_PX - CHAT_WIDTH_MIN_PX) as f32) + (CHAT_WIDTH_MIN_PX as f32)).floor()
        as i32
}

/// Exact vanilla `GuiNewChat.calculateChatboxHeight(float)` (`20..=180` px).
#[inline]
pub fn calculate_chatbox_height(ratio: f32) -> i32 {
    let r = clamp_unit_ratio(ratio);
    (r * ((CHAT_HEIGHT_MAX_PX - CHAT_HEIGHT_MIN_PX) as f32) + (CHAT_HEIGHT_MIN_PX as f32)).floor()
        as i32
}
