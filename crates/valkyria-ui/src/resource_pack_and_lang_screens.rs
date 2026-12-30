//! Resource pack ordering, language selection and confirmation dialogs.
//! The default resource pack stays pinned to the bottom of the selected list.

pub use crate::components::background::{OPTIONS_BG_RECESSED_TINT, OPTIONS_BG_TINT};
use crate::components::scroll::{compute_scrollbar_thumb_rect, draw_scrollbar};
use crate::quad::{UiDrawList, measure_unicode_text};
#[cfg(test)]
use crate::screens::{ScreenDrawBatches, ScreenTexture};
#[cfg(test)]
use crate::vanilla_hud::ScaledResolution;

// Vanilla 1.8.9 Constants & Colors

/// Vanilla `FontRenderer.FONT_HEIGHT` (9 scaled GUI pixels).
pub const FONT_LINE_HEIGHT: i32 = 9;
/// Vanilla `GuiOptionButton` width (`150` scaled GUI pixels).
pub const OPTION_BUTTON_WIDTH: i32 = 150;


/// Exact vanilla 1.8.9 `GuiResourcePackList` geometry (`GuiScreenResourcePacks.java`,
/// `GuiResourcePackList.java:14-18`).
pub const RESOURCE_PACK_LIST_WIDTH: i32 = 200;
pub const RESOURCE_PACK_LIST_TOP: i32 = 32;
pub const RESOURCE_PACK_LIST_BOTTOM_MARGIN: i32 = 51; // `height - 55 + 4`
pub const RESOURCE_PACK_SLOT_HEIGHT: i32 = 36;
/// Exact `(int)(FONT_HEIGHT * 1.5F) = (int)(9 * 1.5F) = 13` (`GuiResourcePackList.java:18`).
pub const RESOURCE_PACK_HEADER_PADDING: i32 = 13;
pub const RESOURCE_PACK_ICON_SIZE: i32 = 32;
/// Vanilla 1.8.9 expected `pack.mcmeta` `pack_format` value (`ResourcePackListEntry.java:31`).
pub const VANILLA_189_PACK_FORMAT: i32 = 1;
/// Maximum text pixel width inside a 200px resource pack slot (`ResourcePackListEntry.java:89`).
pub const RESOURCE_PACK_TEXT_MAX_WIDTH: i32 = 157;

/// Exact vanilla 1.8.9 `GuiLanguage.List` geometry (`GuiLanguage.java:87`, `GuiSlot.java:314, 352`).
pub const LANGUAGE_LIST_TOP: i32 = 32;
pub const LANGUAGE_LIST_BOTTOM_MARGIN: i32 = 61; // `height - 65 + 4`
pub const LANGUAGE_SLOT_HEIGHT: i32 = 18;
pub const LANGUAGE_LIST_WIDTH: i32 = 220;
pub const LANGUAGE_SCROLLBAR_X_OFFSET: i32 = 124;

/// Exact vanilla `ResourcePackListEntry` incompatible pack backdrop (`-8978432` = `0xFF770000`).
pub const INCOMPATIBLE_PACK_BG_COLOR: [f32; 4] = [119.0 / 255.0, 0.0, 0.0, 1.0];
/// Exact vanilla `ResourcePackListEntry` hovered icon overlay (`-1601138544` = `0xA0909090`).
pub const PACK_ICON_HOVER_OVERLAY_COLOR: [f32; 4] = [
    144.0 / 255.0,
    144.0 / 255.0,
    144.0 / 255.0,
    160.0 / 255.0,
];
/// Vanilla secondary subtitle gray (`#808080`, Java `8421504`).
pub const SUBTEXT_GRAY_COLOR: [f32; 4] = [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0];
/// Vanilla red warning text (`§c`, `#FF5555`).
pub const WARNING_RED_COLOR: [f32; 4] = [1.0, 85.0 / 255.0, 85.0 / 255.0, 1.0];

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const TRANSPARENT_BLACK: [f32; 4] = [0.0, 0.0, 0.0, 0.0];

mod resource_packs;
pub use resource_packs::*;
mod language;
pub use language::*;
mod confirmation;
pub use confirmation::*;

// Internal Shared Geometry, Icon, Arrow & Text Helpers

#[inline]
fn sanitize_scroll(scroll: f32, max_scroll: f32) -> f32 {
    if scroll.is_finite() && max_scroll.is_finite() && max_scroll > 0.0 {
        scroll.clamp(0.0, max_scroll)
    } else {
        0.0
    }
}

#[allow(clippy::too_many_arguments)]
fn push_vanilla_scrollbar(
    solid: &mut UiDrawList,
    sb_x: i32,
    top: i32,
    bottom: i32,
    thumb_y: i32,
    sb_w: i32,
    thumb_h: i32,
    gui_scale: f32,
) {
    if crate::options_view::modern_controls() {
        crate::options_view::scroll_thumb(solid,sb_x,sb_w,thumb_y,thumb_h,gui_scale);
        return;
    }
    draw_scrollbar(solid, [top, bottom], (sb_x, thumb_y, sb_w, thumb_h), gui_scale, 1);
}

/// Trims `text` to fit within `max_width` scaled GUI pixels, appending `"..."` if truncated
/// (`ResourcePackListEntry.java:89-91`).
fn trim_text_with_ellipsis(text: &str, max_width: i32) -> String {
    let limit = max_width.max(0) as f32;
    if measure_unicode_text(1.0, text) <= limit {
        return text.to_string();
    }
    let ellipsis = "...";
    let ellipsis_w = measure_unicode_text(1.0, ellipsis);
    let budget = (limit - ellipsis_w).max(0.0);
    let mut end_byte = 0usize;
    let mut iter = text.char_indices().peekable();
    while let Some((byte_idx, ch)) = iter.next() {
        let mut next_byte = byte_idx + ch.len_utf8();
        if ch == '§'
            && let Some(&(code_idx, code_ch)) = iter.peek()
        {
            iter.next();
            next_byte = code_idx + code_ch.len_utf8();
        }
        if measure_unicode_text(1.0, &text[..next_byte]) > budget {
            break;
        }
        end_byte = next_byte;
    }
    format!("{}{ellipsis}", &text[..end_byte])
}

#[cfg(test)]
mod tests;
