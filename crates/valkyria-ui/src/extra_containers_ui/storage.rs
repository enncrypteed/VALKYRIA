//! Workstations and storage share a background, slot layout, labels and cursor.
//! Progress indicators and trade previews sit between the panel and slot layers.
use super::{
    BREWING_SLOT_POSITIONS, BrewingUiState, DISPENSER_SLOT_POSITIONS, HOPPER_HEIGHT, HOPPER_SLOT_POSITIONS,
    HorseInventoryState, MerchantUiState, MERCHANT_SLOT_POSITIONS, UV_CONTAINER_176X166, UV_HOPPER_BG, WHITE, resolve_container_title,
};
use crate::components::{is_valid_resolution, push_scaled_textured_rect};
use crate::components::background::push_screen_backdrop;
use crate::components::items::draw_container_slots_and_overlays;
use crate::components::slots::{centered_origin, hit_test_fixed_container};
use crate::containers_ui::{CRAFTING_SLOT_POSITIONS, FURNACE_SLOT_POSITIONS, FurnaceState};
use crate::i18n_bridge::tr;
use crate::quad::measure_unicode_text;
use crate::screens::{CONTAINER_WIDTH, INVENTORY_HEIGHT, ScreenDrawBatches, ScreenTexture, SlotItem, mouse_to_gui, push_item_tooltip};
use crate::vanilla_hud::ScaledResolution;

/// Builds `GuiDispenser` (Dispenser or Dropper) draw batches using `ScreenTexture::Dispenser`.
pub fn build_dispenser_screen(
    res: ScaledResolution,
    title: &str,
    slots: &[SlotItem],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    Storage::Dispenser(title).draw(res, slots, cursor_item, mouse_x_px, mouse_y_px)
}

/// Builds `GuiHopper` (`176×133`) draw batches using `ScreenTexture::Hopper`.
pub fn build_hopper_screen(
    res: ScaledResolution,
    title: &str,
    slots: &[SlotItem],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    Storage::Hopper(title).draw(res, slots, cursor_item, mouse_x_px, mouse_y_px)
}

#[derive(Clone, Copy)]
pub(crate) enum Storage<'a> {
    Crafting,
    Horse(&'a HorseInventoryState),
    Furnace(&'a FurnaceState),
    Merchant(&'a MerchantUiState),
    Hopper(&'a str),
    Dispenser(&'a str),
    Brewing(&'a BrewingUiState),
}

impl Storage<'_> {
    pub(crate) fn draw(
        self,
        res: ScaledResolution,
        slots: &[SlotItem],
        cursor_item: Option<&SlotItem>,
        mouse_x_px: f32,
        mouse_y_px: f32,
    ) -> ScreenDrawBatches {
        let mut out = ScreenDrawBatches::new();
        if !is_valid_resolution(res) {
            return out;
        }
        let gui_scale = res.scale_factor as f32;
        let (texture, positions, title) = match self {
            Self::Crafting => (
                ScreenTexture::CraftingTable,
                CRAFTING_SLOT_POSITIONS.as_slice(),
                tr("container.crafting", "Crafting"),
            ),
            Self::Furnace(state) => (
                ScreenTexture::Furnace,
                FURNACE_SLOT_POSITIONS.as_slice(),
                resolve_container_title(&state.title, "container.furnace", "Furnace"),
            ),
            Self::Horse(state) => (
                ScreenTexture::Horse,
                state.positions(),
                resolve_container_title(&state.title, "entity.horse.name", "Horse"),
            ),
            Self::Merchant(state) => (
                ScreenTexture::Villager,
                MERCHANT_SLOT_POSITIONS.as_slice(),
                resolve_container_title(&state.title, "entity.Villager.name", "Villager"),
            ),
            Self::Dispenser(title) => (
                ScreenTexture::Dispenser,
                DISPENSER_SLOT_POSITIONS.as_slice(),
                resolve_container_title(title, "container.dispenser", "Dispenser"),
            ),
            Self::Hopper(title) => (
                ScreenTexture::Hopper,
                HOPPER_SLOT_POSITIONS.as_slice(),
                resolve_container_title(title, "container.hopper", "Item Hopper"),
            ),
            Self::Brewing(state) => (
                ScreenTexture::BrewingStand,
                BREWING_SLOT_POSITIONS.as_slice(),
                resolve_container_title(&state.title, "container.brewing", "Brewing Stand"),
            ),
        };
        let (height, uv, title_x) = match self {
            Self::Hopper(_) => (HOPPER_HEIGHT, UV_HOPPER_BG, 8),
            Self::Crafting => (INVENTORY_HEIGHT, UV_CONTAINER_176X166, 28),
            Self::Horse(_) => (INVENTORY_HEIGHT, UV_CONTAINER_176X166, 8),
            _ => (
                INVENTORY_HEIGHT,
                UV_CONTAINER_176X166,
                (CONTAINER_WIDTH - measure_unicode_text(1., &title).round() as i32) / 2,
            ),
        };
        let (gui_left, gui_top) = centered_origin(res, CONTAINER_WIDTH, height);
        push_screen_backdrop(&mut out, res);
        let panel = out.batch_mut(texture);
        push_scaled_textured_rect(panel, gui_left, gui_top, CONTAINER_WIDTH, height, uv, WHITE, gui_scale);
        let mut recipe_tip = None;
        match self {
            Self::Brewing(state) => state.draw_progress(panel, gui_left, gui_top, gui_scale),
            Self::Horse(state) => state.draw_equipment(panel, gui_left, gui_top, gui_scale),
            Self::Furnace(state) => state.draw_progress(panel, gui_left, gui_top, gui_scale),
            Self::Merchant(state) => {
                let mouse = mouse_to_gui(res, mouse_x_px, mouse_y_px);
                let lines = state.draw_recipe(&mut out, gui_left, gui_top, gui_scale, mouse);
                recipe_tip = lines.zip(mouse);
            }
            _ => {}
        }

        let hovered_slot = match self {
            Self::Horse(state) => super::horse_slot_at(res, state, mouse_x_px, mouse_y_px),
            _ => hit_test_fixed_container(res, CONTAINER_WIDTH, height, positions, mouse_x_px, mouse_y_px),
        }.and_then(|slot| usize::try_from(slot).ok());
        let inventory = tr("container.inventory", "Inventory");
        draw_container_slots_and_overlays(
            &mut out,
            res,
            gui_left,
            gui_top,
            positions,
            slots,
            hovered_slot,
            &[(&title, title_x, 6), (&inventory, 8, height - 96 + 2)],
            cursor_item,
            mouse_x_px,
            mouse_y_px,
            true,
        );
        if cursor_item.is_none_or(SlotItem::is_empty)
            && let Some((lines, (mx, my))) = recipe_tip
        {
            push_item_tooltip(&mut out, res, &lines, mx, my);
        }
        out.prune_empty();
        out
    }
}
