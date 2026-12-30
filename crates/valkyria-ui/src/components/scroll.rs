//! Integer geometry shared by scrolling lists and their drag targets.
use super::background::push_scrolled_background;
use super::{push_scaled_gradient_rect, push_scaled_rect};
use crate::debug_and_widgets::{
    SCROLLBAR_THUMB_BASE_COLOR, SCROLLBAR_THUMB_HIGHLIGHT_COLOR, SCROLLBAR_TRACK_COLOR,
    SLOT_SCROLLBAR_MIN_THUMB_HEIGHT, SLOT_SCROLLBAR_WIDTH,
};
use crate::{ScaledResolution, ScreenDrawBatches, ScreenTexture, UiDrawList};

type Rect = (i32, i32, i32, i32);

fn thumb(x: i32, top: i32, bottom: i32, content: i32, offset: i32, max_scroll: i32) -> Rect {
    let view = bottom - top;
    let max_height = (view - 8).max(1);
    let min_height = SLOT_SCROLLBAR_MIN_THUMB_HEIGHT.min(max_height);
    // Widen both products before dividing. Preserve GuiSlot integer truncation.
    let height = (i64::from(view) * i64::from(view) / i64::from(content)) as i32;
    let height = height.clamp(min_height, max_height);
    let travel = i64::from((view - height).max(0));
    let dy = (i64::from(offset) * travel / i64::from(max_scroll)) as i32;
    (x, (top + dy).clamp(top, bottom - height), SLOT_SCROLLBAR_WIDTH, height)
}

pub(crate) fn compute_scrollbar_thumb_rect(
    x: i32,
    top: i32,
    bottom: i32,
    content: i32,
    scroll: f32,
    max_scroll: f32,
) -> Option<Rect> {
    if max_scroll <= 0. || bottom <= top || content <= 0 {
        return None;
    }
    let offset = if scroll.is_finite() { scroll.clamp(0., max_scroll) as i32 } else { 0 };
    Some(thumb(x, top, bottom, content, offset, (max_scroll as i32).max(1)))
}

pub(crate) fn draw_scrollbar(
    solid: &mut UiDrawList,
    [top, bottom]: [i32; 2],
    (x, y, w, h): Rect,
    scale: f32,
    min_highlight: i32,
) {
    push_scaled_rect(solid, x, top, w, bottom - top, SCROLLBAR_TRACK_COLOR, scale);
    push_scaled_rect(solid, x, y, w, h, SCROLLBAR_THUMB_BASE_COLOR, scale);
    // World and pack lists keep a highlight on one-pixel thumbs.
    if h > 1 || min_highlight > 0 {
        push_scaled_rect(
            solid, x, y, (w - 1).max(1), (h - 1).max(min_highlight),
            SCROLLBAR_THUMB_HIGHLIGHT_COLOR, scale,
        );
    }
}

pub(crate) enum SlotStyle {
    Classic,
    Settings,
}

pub(crate) fn list_overlays(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    [top, bottom]: [i32; 2],
    content_height: i32,
    [offset, max_scroll]: [i32; 2],
    scrollbar_x: i32,
    style: SlotStyle,
) {
    let width = res.scaled_width as i32;
    let height = res.scaled_height as i32;
    let scale = res.scale_factor as f32;
    let caps = out.batch_mut(ScreenTexture::OptionsBackground);
    push_scrolled_background(caps, 0, 0, width, top, scale, false, 0);
    push_scrolled_background(caps, 0, bottom, width, (height - bottom).max(0), scale, false, 0);
    if bottom <= top {
        return;
    }
    let settings = matches!(style, SlotStyle::Settings);
    let shadow = if settings { 4.min(bottom - top) } else { 4 };
    let solid = out.batch_mut(ScreenTexture::Solid);
    let black = SCROLLBAR_TRACK_COLOR;
    let clear = [0.; 4];
    push_scaled_gradient_rect(solid, 0, top, width, shadow, black, clear, scale);
    push_scaled_gradient_rect(solid, 0, bottom - shadow, width, shadow, clear, black, scale);

    if max_scroll <= 0 || (settings && content_height <= 0) {
        return;
    }
    let x = scrollbar_x.clamp(0, (width - SLOT_SCROLLBAR_WIDTH).max(0));
    let rect = thumb(x, top, bottom, content_height.max(1), offset, max_scroll);
    if settings && crate::options_view::modern_controls() {
        let (x, y, w, h) = rect;
        crate::options_view::scroll_thumb(solid, x, w, y, h, scale);
    } else {
        draw_scrollbar(solid, [top, bottom], rect, scale, 0);
    }
}

#[test]
fn thumb_clamps_to_short_tracks_and_uses_whole_scroll_pixels() {
    let at = |bottom, scroll| compute_scrollbar_thumb_rect(18, 30, bottom, 480, scroll, 360.);
    assert_eq!(at(30, 0.), None);
    assert_eq!(at(31, 360.), Some((18, 30, 6, 1)));
    assert_eq!(at(150, f32::NAN), Some((18, 30, 6, 32)));
    assert_eq!(at(150, 179.99), Some((18, 73, 6, 32)));
    assert_eq!(at(150, 180.), Some((18, 74, 6, 32)));
    assert_eq!(at(150, 400.), Some((18, 118, 6, 32)));
}
