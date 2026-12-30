//! Skin, chat and world customization, spectator controls, credits and dialogs.

pub use crate::components::background::{OPTIONS_BG_RECESSED_TINT, OPTIONS_BG_TINT};
pub use crate::components::buttons::{UV_SLIDER_KNOB_LEFT, UV_SLIDER_KNOB_RIGHT};
#[cfg(test)]
use crate::quad::measure_text;
#[cfg(test)]
use crate::screens::{ScreenDrawBatches, ScreenTexture};
use crate::vanilla_hud::sprite_uv;
#[cfg(test)]
use crate::vanilla_hud::ScaledResolution;

// Shared Vanilla 1.8.9 Constants & Palette

/// Vanilla `GuiWinGame` dark scrolling `options_background.png` tint.
pub const WIN_GAME_BG_TINT: [f32; 4] = [44.0 / 255.0, 44.0 / 255.0, 44.0 / 255.0, 1.0];

/// Vanilla `GuiOptionButton` / `GuiOptionSlider` column width (`150` scaled GUI px).
pub const OPTION_BUTTON_WIDTH: i32 = 150;
/// Vanilla `title/minecraft.png` left-half UV `(0, 0, 155, 44)`.
pub const UV_TITLE_LEFT: [f32; 4] = sprite_uv(0, 0, 155, 44);
/// Vanilla `title/minecraft.png` right-half UV `(0, 45, 155, 44)`.
pub const UV_TITLE_RIGHT: [f32; 4] = sprite_uv(0, 45, 155, 44);

/// `C15PacketClientSettings` `displayed_skin_parts` bitmask flags (`EnumPlayerModelParts`).
pub const SKIN_PART_CAPE: u8 = 0x01;
pub const SKIN_PART_JACKET: u8 = 0x02;
pub const SKIN_PART_LEFT_SLEEVE: u8 = 0x04;
pub const SKIN_PART_RIGHT_SLEEVE: u8 = 0x08;
pub const SKIN_PART_LEFT_PANTS: u8 = 0x10;
pub const SKIN_PART_RIGHT_PANTS: u8 = 0x20;
pub const SKIN_PART_HAT: u8 = 0x40;
/// All 7 vanilla 1.8.9 skin customization parts enabled (`0x7F`).
pub const SKIN_PART_ALL: u8 = 0x7F;

/// Vanilla `GameSettings.chatHeightUnfocused` default (`0.44366196F`, yields `90px`).
pub const DEFAULT_CHAT_UNFOCUSED_HEIGHT: f32 = 0.443_661_96;
/// Vanilla `GuiNewChat.calculateChatboxWidth` pixel bounds (`40..=320`).
pub const CHAT_WIDTH_MIN_PX: i32 = 40;
pub const CHAT_WIDTH_MAX_PX: i32 = 320;
/// Vanilla `GuiNewChat.calculateChatboxHeight` pixel bounds (`20..=180`).
pub const CHAT_HEIGHT_MIN_PX: i32 = 20;
pub const CHAT_HEIGHT_MAX_PX: i32 = 180;

/// Vanilla `GuiCreateFlatWorld` list layout constants.
pub const FLAT_LIST_TOP: i32 = 43;
pub const FLAT_LIST_BOTTOM_MARGIN: i32 = 60;
pub const FLAT_ROW_HEIGHT: i32 = 24;
/// Vanilla `GuiFlatPresets` list layout constants.
pub const FLAT_PRESETS_LIST_TOP: i32 = 80;
pub const FLAT_PRESETS_LIST_BOTTOM_MARGIN: i32 = 37;
pub const FLAT_PRESETS_ROW_HEIGHT: i32 = 24;

/// Number of slots in the vanilla `GuiSpectator` hotbar wheel.
pub const SPECTATOR_SLOT_COUNT: usize = 9;

/// Vanilla `GuiWinGame` default scroll speed (`0.5` scaled GUI px per tick).
pub const WIN_GAME_DEFAULT_SPEED: f32 = 0.5;
/// Vanilla `GuiWinGame` line height (`12` scaled GUI px per line).
pub const WIN_GAME_LINE_HEIGHT: f32 = 12.0;

/// Vanilla `GuiCustomizeWorldScreen` sea level bounds (`1..=255`, default `63`).
pub const WORLD_SEA_LEVEL_MIN: i32 = 1;
pub const WORLD_SEA_LEVEL_MAX: i32 = 255;
pub const WORLD_SEA_LEVEL_DEFAULT: i32 = 63;

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const TRANSPARENT_BLACK: [f32; 4] = [0.0, 0.0, 0.0, 0.0];
const LABEL_GRAY: [f32; 4] = [160.0 / 255.0, 160.0 / 255.0, 160.0 / 255.0, 1.0];
// Exact GuiConfirmOpenLink.java:46 warning text color `16764108` (`0xFFCCCC`).
const LINK_WARNING_RED: [f32; 4] = [1.0, 204.0 / 255.0, 204.0 / 255.0, 1.0];
const SELECTION_BORDER_GRAY: [f32; 4] = [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0];
const UV_STATS_SLOT_BG: [f32; 4] = sprite_uv(0, 0, 18, 18);

mod skin;
pub use skin::*;
mod chat;
pub use chat::*;
pub use valkyria_core::biomes::{
    biome_id_by_name as vanilla_189_biome_id, biome_name as vanilla_189_biome_name,
};

mod flat_world;
pub use flat_world::*;
mod rename_world;
pub use rename_world::*;
mod spectator;
pub use spectator::*;
mod credits;
pub use credits::*;
mod dialogs;
pub use dialogs::*;
mod customize_world;
pub use customize_world::*;

#[cfg(test)]
mod tests;
