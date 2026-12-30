//! Game settings for video, controls, sound, chat and player models.
//! GUI layouts, bindings and slider values use the Minecraft 1.8.9 conventions.

pub use crate::components::background::{OPTIONS_BG_RECESSED_TINT, OPTIONS_BG_TINT};
pub use crate::components::buttons::{UV_SLIDER_KNOB_LEFT, UV_SLIDER_KNOB_RIGHT, slider_ratio_at};
use crate::quad::{UiDrawList, measure_unicode_text, push_unicode_text};
use crate::screens::{ScreenDrawBatches, ScreenTexture};
#[cfg(test)]
use crate::vanilla_hud::ScaledResolution;

// Vanilla 1.8.9 Constants & Colors

/// Vanilla `GuiOptionButton` / `GuiOptionSlider` column width (`150` scaled GUI px).
pub const OPTION_BUTTON_WIDTH: i32 = 150;
/// Vanilla `GuiScreenOptionsSounds` full-width Master Volume slider (`310` scaled GUI px).
pub const SOUND_MASTER_SLIDER_WIDTH: i32 = 310;

/// Vanilla render distance range (`2..=32` chunks on 64-bit JVM, `GameSettings.java:210`).
pub const RENDER_DISTANCE_MIN: u8 = 2;
pub const RENDER_DISTANCE_MAX: u8 = 32;
/// Vanilla max framerate range (`10..=260`, step `10`; `260` = Unlimited, `GameSettings.java:1089`).
pub const FRAMERATE_MIN: u16 = 10;
pub const FRAMERATE_MAX: u16 = 260;
pub const FRAMERATE_STEP: u16 = 10;
/// Vanilla mipmap levels range (`0..=4`, `GameSettings.java:1110`).
pub const MIPMAP_MIN: u8 = 0;
pub const MIPMAP_MAX: u8 = 4;

/// Vanilla `GuiKeyBindingList` vertical layout constants (`GuiKeyBindingList.java:18, 55, 60`).
pub const CONTROLS_LIST_TOP: i32 = 63;
pub const CONTROLS_LIST_BOTTOM_MARGIN: i32 = 32;
pub const CONTROLS_ROW_HEIGHT: i32 = 20;
pub const CONTROLS_LIST_WIDTH: i32 = 252;
/// Vanilla `GuiKeyBindingList.getScrollBarX() = width / 2 + 124 + 15`.
pub const CONTROLS_SCROLLBAR_X_OFFSET: i32 = 139;
/// Vanilla `GuiKeyBindingList.KeyEntry` change-key button width (`75` px).
pub const KEYBIND_BUTTON_WIDTH: i32 = 75;
/// Vanilla `GuiKeyBindingList.KeyEntry` per-row reset button width (`50` px).
pub const KEYBIND_RESET_WIDTH: i32 = 50;
/// Total number of vanilla 1.8.9 keybindings in `GameSettings.keyBindings` (`24 + 9 = 33`).
pub const VANILLA_KEYBIND_COUNT: usize = 33;

/// Number of vanilla 1.8.9 sound categories (`SoundCategory.values().length = 9`).
pub const SOUND_CATEGORY_COUNT: usize = 9;
/// Number of vanilla 1.8.9 skin model parts (`EnumPlayerModelParts.values().length = 7`).
pub const SKIN_MODEL_PART_COUNT: usize = 7;
/// Bitmask with all 7 vanilla 1.8.9 skin model parts enabled (`0b0111_1111`).
pub const SKIN_ALL_PARTS_MASK: u8 = 0x7F;

/// Vanilla `GuiNewChat.calculateChatboxWidth` pixel bounds (`40..=320`).
pub const CHAT_WIDTH_MIN_PX: i32 = 40;
pub const CHAT_WIDTH_MAX_PX: i32 = 320;
/// Vanilla `GuiNewChat.calculateChatboxHeight` pixel bounds (`20..=180`).
pub const CHAT_HEIGHT_MIN_PX: i32 = 20;
pub const CHAT_HEIGHT_MAX_PX: i32 = 180;
/// Vanilla default `GameSettings.chatHeightUnfocused` (`0.44366196F`, yields `90px`).
pub const DEFAULT_CHAT_HEIGHT_UNFOCUSED: f32 = 0.443_661_96;

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

pub(crate) mod grid;
mod video;
pub use video::*;
mod key_names;
pub use key_names::{format_lwjgl_key, parse_lwjgl_key};
mod controls;
pub use controls::*;
mod events;
pub use events::*;
mod sound;
pub use sound::*;
mod chat;
pub use chat::*;
mod skin;
pub use skin::*;

#[derive(Default)]
struct SettingsTextLists {
    modern: UiDrawList,
    ascii: UiDrawList,
    unicode04: UiDrawList,
    solid: UiDrawList,
}

impl SettingsTextLists {
    fn push_text(&mut self, x: f32, y: f32, gui_scale: f32, text: &str, color: [f32; 4], shadow: bool) {
        push_unicode_text(
            &mut self.ascii,
            &mut self.unicode04,
            Some(&mut self.solid),
            x,
            y,
            gui_scale,
            text,
            color,
            shadow,
        );
    }

    fn push_centered_title(&mut self, gui_width: i32, y: i32, title: &str, gui_scale: f32) {
        if crate::options_view::modern_label(&mut self.modern, [0, y, gui_width, 8], gui_scale, title, WHITE) {
            return;
        }
        let w = measure_unicode_text(1.0, title);
        self.push_text(
            ((gui_width as f32) * 0.5 - w * 0.5) * gui_scale,
            (y as f32) * gui_scale,
            gui_scale,
            title,
            WHITE,
            true,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_centered_button_label(
        &mut self,
        bx: i32,
        by: i32,
        bw: i32,
        bh: i32,
        label: &str,
        color: [f32; 4],
        gui_scale: f32,
    ) {
        if crate::options_view::modern_label(&mut self.modern, [bx, by, bw, bh], gui_scale, label, color) {
            return;
        }
        let label_w = measure_unicode_text(1.0, label);
        let lx = ((bx as f32) + ((bw as f32) - label_w) * 0.5) * gui_scale;
        let ly = ((by + (bh - 8) / 2) as f32) * gui_scale;
        self.push_text(lx, ly, gui_scale, label, color, true);
    }

    fn flush_into(self, out: &mut ScreenDrawBatches) {
        out.push(ScreenTexture::DynamicUiIcon(crate::modern_font::PINNED_MODERN_FONT_ATLAS_KEY), self.modern);
        out.push(ScreenTexture::FontAscii, self.ascii);
        out.push(ScreenTexture::FontUnicode04, self.unicode04);
        out.push(ScreenTexture::Solid, self.solid);
    }
}

#[cfg(test)]
mod tests;
