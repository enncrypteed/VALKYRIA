//! Common slot rendering for containers, the player inventory and Creative.
//! Keep the icon, glint, overlay, label and cursor passes in their original painter order.

use super::{push_scaled_rect, slots::item_tooltip_lines};
use crate::screens::{
    CONTAINER_LABEL_COLOR, DRAG_SPLIT_HIGHLIGHT_COLOR, SLOT_HOVER_COLOR, push_item_count, push_item_durability_bar,
    push_item_tooltip, push_screen_text,
};
use crate::{ItemIconAtlas, ScaledResolution, ScreenDrawBatches, ScreenTexture, SlotItem, UiDrawList, mouse_to_gui};

/// The hotbar supplies an animated rectangle. Inventory slots use a fixed square.
/// Keep glint in the same atlas to mask it to the opaque pixels of each layer.
pub(crate) fn push_item_layers(
    target: &mut UiDrawList,
    [x, y, w, h]: [f32; 4],
    uv: [f32; 4],
    color: [f32; 4],
    overlay_uv: Option<[f32; 4]>,
    overlay_color: [f32; 4],
    has_glint: bool,
) {
    target.push_textured_rect(x, y, w, h, uv, color);
    if let Some(overlay) = overlay_uv {
        target.push_textured_rect(x, y, w, h, overlay, overlay_color);
    }
    if has_glint {
        target.push_glint_rect(x, y, w, h, uv);
        if let Some(overlay) = overlay_uv {
            target.push_glint_rect(x, y, w, h, overlay);
        }
    }
}

pub(crate) fn push_slot_layers(
    target: &mut UiDrawList,
    item: &SlotItem,
    uv: [f32; 4],
    gx: i32,
    gy: i32,
    gui_scale: f32,
) {
    let rect = [gx, gy, 16, 16].map(|v| v as f32 * gui_scale);
    push_item_layers(target, rect, uv, item.color, item.overlay_uv, item.overlay_color, item.has_glint);
}

#[allow(clippy::too_many_arguments)]
fn push_item_icon(
    item: &SlotItem,
    gx: i32,
    gy: i32,
    gui_scale: f32,
    item_icons: &mut UiDrawList,
    block_icons: &mut UiDrawList,
    iso_block_icons: &mut UiDrawList,
) {
    if let Some(uv) = item.uv {
        let target = match item.atlas {
            ItemIconAtlas::Items => item_icons,
            ItemIconAtlas::Blocks => block_icons,
            ItemIconAtlas::BlockIcons => iso_block_icons,
        };

        push_slot_layers(target, item, uv, gx, gy, gui_scale);
    }
}

/// Helper to draw a single cursor/preview item icon + alpha-masked glint + durability + count.
pub fn draw_single_item_with_glint(out: &mut ScreenDrawBatches, gx: i32, gy: i32, item: &SlotItem, gui_scale: f32) {
    if item.is_empty() {
        return;
    }
    if let Some(uv) = item.uv {
        let tex = item.atlas.screen_texture();
        let batch = out.batch_mut(tex);

        push_slot_layers(batch, item, uv, gx, gy, gui_scale);
    }
    if let Some(frac) = item.durability_frac {
        let solid = out.batch_mut(ScreenTexture::Solid);
        push_item_durability_bar(solid, gx, gy, frac, gui_scale);
    }
    if item.count != 1 || item.count_override.is_some() {
        push_item_count(item, gx, gy, gui_scale, out.batch_mut(ScreenTexture::FontAscii));
    }
}

pub(crate) fn draw_items_in_slots(
    out: &mut ScreenDrawBatches,
    gui_left: i32,
    gui_top: i32,
    slot_positions: &[(i32, i32)],
    slots: &[SlotItem],
    gui_scale: f32,
) {
    let items = slot_positions.iter().copied().zip(slots);
    draw_positioned_items(out, [gui_left, gui_top], items, gui_scale, true);
}

/// Merchant previews use the same icon and count layers as slots, without
/// drag highlights. Positions are relative to the container.
pub(crate) fn draw_positioned_items<'a>(
    out: &mut ScreenDrawBatches,
    [gui_left, gui_top]: [i32; 2],
    items: impl Iterator<Item = ((i32, i32), &'a SlotItem)>,
    gui_scale: f32,
    show_drag: bool,
) {
    // Slots never overlap. Batch by texture while keeping drag highlights
    // behind the icons and durability and count overlays above them.
    let mut drag_highlights = UiDrawList::new();
    let mut item_icons = UiDrawList::new();
    let mut block_icons = UiDrawList::new();
    let mut iso_block_icons = UiDrawList::new();
    let mut item_overlays = UiDrawList::new();
    let mut slot_counts = UiDrawList::new();

    for ((sx, sy), item) in items {
        if item.is_empty() {
            continue;
        }
        let gx = gui_left + sx;
        let gy = gui_top + sy;
        if show_drag && item.drag_highlight {
            push_scaled_rect(&mut drag_highlights, gx, gy, 16, 16, DRAG_SPLIT_HIGHLIGHT_COLOR, gui_scale);
        }
        push_item_icon(item, gx, gy, gui_scale, &mut item_icons, &mut block_icons, &mut iso_block_icons);
        if let Some(frac) = item.durability_frac {
            push_item_durability_bar(&mut item_overlays, gx, gy, frac, gui_scale);
        }
        push_item_count(item, gx, gy, gui_scale, &mut slot_counts);
    }

    out.push(ScreenTexture::Solid, drag_highlights);
    out.push(ScreenTexture::BlockAtlas, block_icons);
    out.push(ScreenTexture::BlockIconAtlas, iso_block_icons);
    out.push(ScreenTexture::ItemAtlas, item_icons);
    out.push(ScreenTexture::Solid, item_overlays);
    out.push(ScreenTexture::FontAscii, slot_counts);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_slots_and_labels(
    out: &mut ScreenDrawBatches,
    gui_left: i32,
    gui_top: i32,
    slot_positions: &[(i32, i32)],
    slots: &[SlotItem],
    hovered_slot: Option<usize>,
    labels: &[(&str, i32, i32)],
    gui_scale: f32,
) {
    draw_items_in_slots(out, gui_left, gui_top, slot_positions, slots, gui_scale);
    // Hovered slot highlight: white 50% translucent overlay (GuiContainer.java:96)
    if let Some(idx) = hovered_slot
        && let Some(&(sx, sy)) = slot_positions.get(idx)
    {
        push_scaled_rect(
            out.batch_mut(ScreenTexture::Solid),
            gui_left + sx,
            gui_top + sy,
            16,
            16,
            SLOT_HOVER_COLOR,
            gui_scale,
        );
    }

    for &(text, lx, ly) in labels {
        push_screen_text(
            out,
            ((gui_left + lx) as f32) * gui_scale,
            ((gui_top + ly) as f32) * gui_scale,
            gui_scale,
            text,
            CONTAINER_LABEL_COLOR,
            false,
        );
    }
}

pub(crate) fn draw_cursor_and_tooltip(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    cursor_item: Option<&SlotItem>,
    tooltip_lines: Option<&[String]>,
    mouse_gui: Option<(i32, i32)>,
) {
    let Some((mouse_gui_x, mouse_gui_y)) = mouse_gui else {
        return;
    };
    if let Some(item) = cursor_item.filter(|item| !item.is_empty()) {
        draw_single_item_with_glint(out, mouse_gui_x - 8, mouse_gui_y - 8, item, res.scale_factor as f32);
    } else if let Some(lines) = tooltip_lines {
        push_item_tooltip(out, res, lines, mouse_gui_x, mouse_gui_y);
    }
}

pub(crate) fn draw_cursor_and_slot_tooltip(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    slots: &[SlotItem],
    hovered_slot: Option<usize>,
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
) {
    let Some(mouse_gui) = mouse_to_gui(res, mouse_x_px, mouse_y_px) else {
        return;
    };
    let lines = hovered_slot
        .filter(|_| cursor_item.is_none_or(SlotItem::is_empty))
        .and_then(|index| slots.get(index))
        .filter(|item| !item.is_empty())
        .map(item_tooltip_lines);
    draw_cursor_and_tooltip(out, res, cursor_item, lines.as_deref(), Some(mouse_gui));
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_container_slots_and_overlays(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    gui_left: i32,
    gui_top: i32,
    slot_positions: &[(i32, i32)],
    slots: &[SlotItem],
    hovered_slot: Option<usize>,
    labels: &[(&str, i32, i32)],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
    draw_hover_tooltip: bool,
) {
    draw_slots_and_labels(out, gui_left, gui_top, slot_positions, slots, hovered_slot, labels, res.scale_factor as f32);
    draw_cursor_and_slot_tooltip(
        out,
        res,
        slots,
        hovered_slot.filter(|_| draw_hover_tooltip),
        cursor_item,
        mouse_x_px,
        mouse_y_px,
    );
}
