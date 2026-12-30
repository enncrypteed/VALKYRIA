//! Creative Mode Inventory (`GuiContainerCreative`)

use super::{
    CREATIVE_GRID_COLS, CREATIVE_GRID_ROWS, CREATIVE_HEIGHT, CREATIVE_SCROLL_THUMB_H, CREATIVE_SCROLL_THUMB_W,
    CREATIVE_SEARCH_MAX_LEN, CREATIVE_TAB_WIDTH, CREATIVE_VISIBLE_SLOTS, CREATIVE_WIDTH, UV_CREATIVE_BG,
    UV_CREATIVE_SCROLL_DISABLED, UV_CREATIVE_SCROLL_ENABLED, WHITE,
};
use crate::book_and_tooltips::{format_enchantment_line, item_has_glint};
use crate::components::{point_in_rect, push_scaled_rect, push_scaled_textured_rect};
use crate::components::background::push_screen_backdrop;
use crate::components::items::{draw_cursor_and_tooltip, draw_items_in_slots, push_slot_layers};
use crate::components::slots::{is_point_in_slot, item_tooltip_lines};
use crate::components::text::draw_text_input_overlay;
use crate::i18n_bridge::tr;
use crate::screens::{
    ActiveEffectCard, CONTAINER_LABEL_COLOR, ItemIconAtlas, SLOT_HOVER_COLOR, ScreenDrawBatches, ScreenTexture,
    SlotItem, draw_single_item_with_glint, mouse_to_gui, push_inventory_potion_cards, push_item_tooltip, push_screen_text,
};
use crate::vanilla_hud::{ScaledResolution, sprite_uv};
use std::collections::HashMap;
#[cfg(test)]
use super::{calc_gui_scale, CREATIVE_TAB_HEIGHT};

mod catalog;
pub use catalog::CREATIVE_CATALOG;

// Tab order controls both inventory layout and the selected-tab sprite.
// Keep each localized caption paired with its English fallback and icon.
macro_rules! creative_tabs {
    ($($tab:ident => ($title:literal, $key:literal, $icon:expr),)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum CreativeTab {
            $($tab),+
        }

        impl CreativeTab {
            pub const ALL: [Self; 12] = [$(Self::$tab),+];

            pub const fn title(self) -> &'static str {
                match self { $(Self::$tab => $title),+ }
            }

            pub const fn i18n_key(self) -> &'static str {
                match self { $(Self::$tab => $key),+ }
            }

            pub const fn icon_item_id_damage(self) -> (u16, u16) {
                match self { $(Self::$tab => $icon),+ }
            }
        }
    };
}

creative_tabs! {
    BuildingBlocks => ("Building Blocks", "itemGroup.buildingBlocks", (45, 0)), // Bricks (Blocks.brick_block)
    Decorations => ("Decoration Blocks", "itemGroup.decorations", (175, 5)), // Peony (Blocks.double_plant, PAEONIA=5)
    Redstone => ("Redstone", "itemGroup.redstone", (331, 0)), // Redstone Dust (Items.redstone)
    Transportation => ("Transportation", "itemGroup.transportation", (27, 0)), // Powered Rail (Blocks.golden_rail)
    Misc => ("Miscellaneous", "itemGroup.misc", (327, 0)), // Lava Bucket (Items.lava_bucket)
    Search => ("Search Items", "itemGroup.search", (345, 0)), // Compass (Items.compass)
    Food => ("Foodstuffs", "itemGroup.food", (260, 0)), // Apple (Items.apple)
    Tools => ("Tools", "itemGroup.tools", (258, 0)), // Iron Axe (Items.iron_axe)
    Combat => ("Combat", "itemGroup.combat", (283, 0)), // Golden Sword (Items.golden_sword)
    Brewing => ("Brewing", "itemGroup.brewing", (373, 0)), // Potion (Items.potionitem)
    Materials => ("Materials", "itemGroup.materials", (280, 0)), // Stick (Items.stick)
    SurvivalInventory => ("Survival Inventory", "itemGroup.inventory", (54, 0)), // Chest (Blocks.chest)
}

impl CreativeTab {
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn is_top_row(self) -> bool {
        self.index() < 6
    }

    /// The right-aligned search and survival tabs occupy column five.
    pub const fn column(self) -> i32 {
        (self.index() % 6) as i32
    }

    pub fn localized_title(self) -> std::borrow::Cow<'static, str> {
        tr(self.i18n_key(), self.title())
    }
}

/// Curated Minecraft 1.8.9 item entry inside the Creative Mode catalog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreativeCatalogItem {
    /// Vanilla 1.8.9 numeric item/block ID.
    pub item_id: u16,
    /// Vanilla 1.8.9 damage / metadata / potion / spawn-egg value.
    pub damage: u16,
    /// Vanilla 1.8.9 display name.
    pub name: &'static str,
    /// Owning Creative tab.
    pub tab: CreativeTab,
    /// Representative swatch color for untextured rendering.
    pub color: [f32; 4],
    /// `true` for placeable blocks, `false` for items.
    pub is_block: bool,
    /// Optional `(enchantment_id, level)` for Creative Enchanted Book (`403`) entries.
    pub enchantment: Option<(u16, i16)>,
}

impl CreativeCatalogItem {
    /// Converts this catalog item into a [`SlotItem`] with stack size `count`.
    ///
    /// Leaves `uv = None` with `WHITE` tint until [`CreativeInventoryState::resolve_catalog_item`]
    /// binds its real atlas UV from `icon_overrides` (never draws a fake solid-color square).
    pub fn to_slot_item(&self, count: u8) -> SlotItem {
        let mut item = SlotItem {
            item_id: self.item_id,
            count,
            uv: None,
            atlas: if self.is_block {
                ItemIconAtlas::Blocks
            } else {
                ItemIconAtlas::Items
            },
            color: WHITE,
            overlay_uv: None,
            overlay_color: WHITE,
            display_name: self.name.to_string(),
            lore: Vec::new(),
            durability_frac: None,
            has_glint: item_has_glint(
                self.item_id as i16,
                self.damage as i16,
                self.enchantment.is_some(),
            ),
            drag_highlight: false,
            count_override: None,
        };
        if let Some((ench_id, level)) = self.enchantment
            && let Some(line) = format_enchantment_line(ench_id, level)
        {
            item.lore.push(line);
        }
        item
    }
}

/// Returns all catalog items belonging to `tab` (or filtered across all tabs when `tab == Search`).
pub fn creative_catalog_for_tab(
    tab: CreativeTab,
    search_query: &str,
) -> Vec<&'static CreativeCatalogItem> {
    match tab {
        CreativeTab::SurvivalInventory => Vec::new(),
        CreativeTab::Search => {
            let trimmed = search_query.trim().to_ascii_lowercase();
            if trimmed.is_empty() {
                CREATIVE_CATALOG.iter().collect()
            } else {
                let parsed_id = trimmed.parse::<u16>().ok();
                CREATIVE_CATALOG
                    .iter()
                    .filter(|item| {
                        item.name.to_ascii_lowercase().contains(&trimmed)
                            || item.tab.title().to_ascii_lowercase().contains(&trimmed)
                            || parsed_id == Some(item.item_id)
                            || item.enchantment.is_some_and(|(eid, lvl)| {
                                format_enchantment_line(eid, lvl)
                                    .is_some_and(|line| line.to_ascii_lowercase().contains(&trimmed))
                            })
                    })
                    .collect()
            }
        }
        other => CREATIVE_CATALOG
            .iter()
            .filter(|item| item.tab == other)
            .collect(),
    }
}

/// Interactive state for the vanilla 1.8.9 Creative Mode Inventory (`GuiContainerCreative`).
#[derive(Clone, Debug)]
pub struct CreativeInventoryState {
    pub active_tab: CreativeTab,
    /// Scrollbar position normalized to `0.0..=1.0`.
    pub scroll_ratio: f32,
    /// Active text filter used on [`CreativeTab::Search`].
    pub search_query: String,
    /// Whether the search input box currently has keyboard focus.
    pub search_focused: bool,
    /// Vanilla `GuiContainerCreative.clearSearch` (`field_147057_D`): clears `search_query` on the
    /// next typed character when the Search tab was entered via hotkey.
    pub clear_search_on_next_type: bool,
    /// Bottom 9-slot player hotbar (`0..9`).
    pub hotbar: [SlotItem; 9],
    /// Optional 45-slot survival inventory mirror shown on [`CreativeTab::SurvivalInventory`].
    pub survival_slots: Vec<SlotItem>,
    /// Optional real `BlockAtlas`/`ItemAtlas` icon overrides keyed by `(item_id, damage)`
    /// for all Creative catalog entries and tab button icons.
    pub icon_overrides: HashMap<(u16, u16), SlotItem>,
    /// Optional authentic vanilla `empty_armor_slot_*` (`helmet`, `chestplate`, `leggings`, `boots`)
    /// `ItemAtlas` UV rectangles rendered in empty armor slots `5..=8` on [`CreativeTab::SurvivalInventory`].
    pub empty_armor_uvs: Option<[[f32; 4]; 4]>,
}

impl Default for CreativeInventoryState {
    fn default() -> Self {
        Self {
            active_tab: CreativeTab::BuildingBlocks,
            scroll_ratio: 0.0,
            search_query: String::new(),
            search_focused: false,
            clear_search_on_next_type: false,
            hotbar: std::array::from_fn(|_| SlotItem::default()),
            survival_slots: vec![SlotItem::default(); 45],
            icon_overrides: HashMap::new(),
            empty_armor_uvs: None,
        }
    }
}

impl CreativeInventoryState {
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Switches to `tab`, resetting scroll offset to top, clearing search query when entering
    /// `Search` (`GuiContainerCreative.java:382`), and focusing search on the `Search` tab.
    pub fn select_tab(&mut self, tab: CreativeTab) {
        self.active_tab = tab;
        self.scroll_ratio = 0.0;
        self.search_focused = tab == CreativeTab::Search;
        if tab == CreativeTab::Search {
            self.search_query.clear();
            self.clear_search_on_next_type = false;
        }
    }

    /// Clamps and sets the normalized scrollbar ratio (`0.0..=1.0`, NaN-safe).
    pub fn set_scroll_ratio(&mut self, ratio: f32) {
        self.scroll_ratio = if ratio.is_finite() {
            ratio.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    /// Appends a printable character to the search filter and resets scroll to top.
    pub fn push_search_char(&mut self, ch: char) {
        if ch.is_control() {
            return;
        }
        if self.clear_search_on_next_type {
            self.search_query.clear();
            self.clear_search_on_next_type = false;
        }
        if self.search_query.chars().count() >= CREATIVE_SEARCH_MAX_LEN {
            return;
        }
        self.search_query.push(ch);
        self.scroll_ratio = 0.0;
    }

    /// Deletes the last character from the search filter and resets scroll to top.
    pub fn backspace_search(&mut self) {
        if self.clear_search_on_next_type {
            self.search_query.clear();
            self.clear_search_on_next_type = false;
        } else {
            self.search_query.pop();
        }
        self.scroll_ratio = 0.0;
    }

    /// Clears the search filter string and resets scroll to top.
    pub fn clear_search(&mut self) {
        self.search_query.clear();
        self.clear_search_on_next_type = false;
        self.scroll_ratio = 0.0;
    }

    /// Clears all 9 hotbar slots (triggered by clicking the Trash / Destroy Item slot).
    pub fn clear_hotbar(&mut self) {
        for slot in &mut self.hotbar {
            *slot = SlotItem::default();
        }
    }

    /// Returns the active catalog list for `self.active_tab` and `self.search_query`.
    pub fn filtered_items(&self) -> Vec<&'static CreativeCatalogItem> {
        creative_catalog_for_tab(self.active_tab, &self.search_query)
    }

    /// Total number of 9-column rows in the current filtered catalog.
    pub fn total_rows(&self) -> usize {
        self.filtered_items().len().div_ceil(CREATIVE_GRID_COLS)
    }

    /// Maximum top-row scroll index (`0` when all items fit in 5 rows).
    pub fn max_scroll_rows(&self) -> usize {
        self.total_rows().saturating_sub(CREATIVE_GRID_ROWS)
    }

    /// Current top visible row index, matching vanilla `ContainerCreative.scrollTo`.
    pub fn top_row(&self) -> usize {
        let max_rows = self.max_scroll_rows();
        if max_rows == 0 || !self.scroll_ratio.is_finite() {
            return 0;
        }
        let clamped = self.scroll_ratio.clamp(0.0, 1.0);
        (((clamped * (max_rows as f32)) + 0.5).floor() as usize).min(max_rows)
    }

    /// Scrolls the catalog by `delta_rows` (positive scrolls down, negative scrolls up).
    pub fn scroll_by_rows(&mut self, delta_rows: i32) {
        let max_rows = self.max_scroll_rows();
        if max_rows == 0 {
            self.scroll_ratio = 0.0;
            return;
        }
        let next_row = (self.top_row() as i32 + delta_rows).clamp(0, max_rows as i32) as usize;
        self.scroll_ratio = (next_row as f32) / (max_rows as f32);
    }

    /// Resolves a [`CreativeCatalogItem`] into a [`SlotItem`], applying real `BlockAtlas` /
    /// `ItemAtlas` UVs from [`Self::icon_overrides`] when populated.
    pub fn resolve_catalog_item(&self, cat: &CreativeCatalogItem, count: u8) -> SlotItem {
        let mut item = cat.to_slot_item(count);
        if let Some(over) = self.icon_overrides.get(&(cat.item_id, cat.damage))
            && over.uv.is_some()
        {
            item.atlas = over.atlas;
            item.uv = over.uv;
            item.color = over.color;
            item.overlay_uv = over.overlay_uv;
            item.overlay_color = over.overlay_color;
        }
        item
    }

    /// Resolves the catalog item currently displayed in visible grid slot `0..45`.
    pub fn visible_item_at(&self, grid_slot: usize) -> Option<&'static CreativeCatalogItem> {
        if grid_slot >= CREATIVE_VISIBLE_SLOTS || self.active_tab == CreativeTab::SurvivalInventory
        {
            return None;
        }
        let items = self.filtered_items();
        let idx = self.top_row() * CREATIVE_GRID_COLS + grid_slot;
        items.get(idx).copied()
    }
}

/// Interactive click outcome returned by [`creative_click_at_with_origin`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CreativeClickAction {
    /// Clicked one of the 12 Creative tabs.
    SelectTab(CreativeTab),
    /// Clicked a populated item in the 9×5 scrollable catalog grid.
    PickCatalogItem { item_id: u16, damage: u16 },
    /// Clicked an empty cell (`0..45`) in the 9×5 scrollable catalog grid (deletes held cursor item).
    ClickEmptyCatalogSlot,
    /// Clicked outside the `195×136` Creative panel and outside all 12 tab hitboxes (drop cursor item).
    ClickOutside,
    /// Clicked one of the 9 bottom hotbar slots (`0..9`).
    ClickHotbarSlot(usize),
    /// Clicked the Trash / Destroy Item slot `(173, 112)` on [`CreativeTab::SurvivalInventory`].
    ClearHotbar,
    /// Clicked or dragged on the scrollbar track, yielding normalized scroll ratio `0.0..=1.0`.
    DragScrollbar(f32),
    /// Clicked the search text input box while on [`CreativeTab::Search`].
    FocusSearchBar,
    /// Clicked an armor (`5..=8`) or main inventory (`9..=35`) slot on [`CreativeTab::SurvivalInventory`].
    ClickSurvivalSlot(usize),
}

/// Returns `(gui_left, gui_top)` for the centered 195×136 `GuiContainerCreative` panel.
#[inline]
pub const fn creative_origin(res: ScaledResolution) -> (i32, i32) {
    (
        (res.scaled_width as i32 - CREATIVE_WIDTH) / 2,
        (res.scaled_height as i32 - CREATIVE_HEIGHT) / 2,
    )
}

/// Returns `(rel_x, rel_y, w, h)` relative to `(gui_left, gui_top)` for a Creative tab's
/// click/hover hitbox matching the drawn `tabs.png` tab geometry:
/// - Column 5 (rightmost: Search / Survival) is flush-right at `167` (`195 - 28`)
/// - Top row spans `y = -32..=0` (`h = 33`), bottom row spans `y = 136..=168` (`h = 33`).
#[inline]
pub const fn creative_tab_click_rect(tab: CreativeTab) -> (i32, i32, i32, i32) {
    let col = tab.column();
    let x = if col == 5 {
        CREATIVE_WIDTH - CREATIVE_TAB_WIDTH
    } else {
        col * (CREATIVE_TAB_WIDTH + 1)
    };
    let y = if tab.is_top_row() {
        -32
    } else {
        CREATIVE_HEIGHT
    };
    (x, y, CREATIVE_TAB_WIDTH, 33)
}

/// Returns `(rel_x, rel_y, w, h)` relative to `(gui_left, gui_top)` for a Creative tab's hit box.
///
/// Exact 1.8.9 `GuiContainerCreative`: 6 top tabs (`y = -28..0`) and 6 bottom tabs (`y = 136..164`),
/// with columns `0..=4` spaced by `29px` (`28px` wide + `1px` gap) and column `5` flush-right at `167`.
#[cfg(test)]
#[inline]
pub(super) const fn creative_tab_rect(tab: CreativeTab) -> (i32, i32, i32, i32) {
    let col = tab.column();
    let x = if col == 5 {
        CREATIVE_WIDTH - CREATIVE_TAB_WIDTH
    } else {
        col * (CREATIVE_TAB_WIDTH + 1)
    };
    let y = if tab.is_top_row() {
        -CREATIVE_TAB_HEIGHT
    } else {
        CREATIVE_HEIGHT
    };
    (x, y, CREATIVE_TAB_WIDTH, CREATIVE_TAB_HEIGHT)
}

/// Returns `(x, y)` relative to `(gui_left, gui_top)` for a 9×5 Creative catalog slot (`0..45`).
#[inline]
pub const fn creative_catalog_slot_pos(slot: usize) -> Option<(i32, i32)> {
    if slot < CREATIVE_VISIBLE_SLOTS {
        let row = (slot / CREATIVE_GRID_COLS) as i32;
        let col = (slot % CREATIVE_GRID_COLS) as i32;
        Some((9 + col * 18, 18 + row * 18))
    } else {
        None
    }
}

/// Returns `(x, y)` relative to `(gui_left, gui_top)` for a bottom Creative hotbar slot (`0..9`).
#[inline]
pub const fn creative_hotbar_slot_pos(slot: usize) -> Option<(i32, i32)> {
    if slot < 9 {
        Some((9 + (slot as i32) * 18, 112))
    } else {
        None
    }
}

/// Returns `(x, y)` relative to `(gui_left, gui_top)` for the Creative Trash / Destroy Item slot.
#[inline]
pub const fn creative_trash_slot_pos() -> (i32, i32) {
    (173, 112)
}

/// Returns `(x, y, w, h)` relative to `(gui_left, gui_top)` for the Creative scrollbar track.
///
/// Exact vanilla 1.8.9 `GuiContainerCreative.java:420-423`: `(175, 18, 14, 112)`
/// (knob travel `112 - 17 = 95px` on all non-Survival tabs).
#[inline]
pub const fn creative_scrollbar_rect() -> (i32, i32, i32, i32) {
    (175, 18, 14, 112)
}

/// Smoothly updates `state.scroll_ratio` from physical display `mouse_y_px` while holding LMB
/// on the Creative scrollbar thumb, matching exact vanilla `GuiContainerCreative.drawScreen`.
pub fn creative_scrollbar_set_from_res_mouse_y(
    state: &mut CreativeInventoryState,
    res: ScaledResolution,
    mouse_y_px: f32,
) {
    if state.active_tab == CreativeTab::SurvivalInventory
        || state.max_scroll_rows() == 0
        || res.scale_factor == 0
        || !mouse_y_px.is_finite()
    {
        return;
    }
    let (_, gui_top) = creative_origin(res);
    let (_, sb_y, _, sb_h) = creative_scrollbar_rect();
    let mouse_gui_y = mouse_y_px / (res.scale_factor as f32);
    let track_top = (gui_top + sb_y) as f32;
    let travel = (sb_h - CREATIVE_SCROLL_THUMB_H).max(1) as f32;
    let ratio = ((mouse_gui_y - track_top - (CREATIVE_SCROLL_THUMB_H as f32) * 0.5) / travel)
        .clamp(0.0, 1.0);
    state.set_scroll_ratio(ratio);
}

/// Smoothly updates `state.scroll_ratio` from `(screen_w, screen_h, mouse_y)` while holding LMB
/// on the Creative scrollbar thumb. Works identically for both physical display coordinates (auto-scaled
/// via `calc_gui_scale(..., 0)`) and already-scaled GUI coordinates (`< 640×480` -> scale 1).
#[cfg(test)]
pub(super) fn creative_scrollbar_set_from_mouse_y(
    state: &mut CreativeInventoryState,
    screen_w: f32,
    screen_h: f32,
    mouse_y: f32,
) {
    if !screen_w.is_finite()
        || !screen_h.is_finite()
        || screen_w <= 0.0
        || screen_h <= 0.0
        || !mouse_y.is_finite()
    {
        return;
    }
    let res = calc_gui_scale(screen_w.round() as u32, screen_h.round() as u32, 0);
    creative_scrollbar_set_from_res_mouse_y(state, res, mouse_y);
}

/// Returns the full [`CreativeCatalogItem`] under display pixel `(mouse_x_px, mouse_y_px)` if
/// hovering a populated catalog grid cell (`0..45`), using an explicit `(gui_left, gui_top)` origin.
pub fn creative_catalog_item_at_with_origin(
    res: ScaledResolution,
    gui_left: i32,
    gui_top: i32,
    state: &CreativeInventoryState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<&'static CreativeCatalogItem> {
    if state.active_tab == CreativeTab::SurvivalInventory {
        return None;
    }
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;
    let rel_x = mouse_gui_x - gui_left;
    let rel_y = mouse_gui_y - gui_top;
    for grid_slot in 0..CREATIVE_VISIBLE_SLOTS {
        if let Some((sx, sy)) = creative_catalog_slot_pos(grid_slot)
            && is_point_in_slot(rel_x, rel_y, sx, sy)
        {
            return state.visible_item_at(grid_slot);
        }
    }
    None
}

/// Returns `(x, y, w, h)` relative to `(gui_left, gui_top)` for the Creative Search input box
/// (`GuiContainerCreative.java:194`: `(82, 6, 89, fontRendererObj.FONT_HEIGHT = 9)`).
#[inline]
pub const fn creative_search_box_rect() -> (i32, i32, i32, i32) {
    (82, 6, 89, 9)
}

/// Returns `(x, y)` relative to `(gui_left, gui_top)` for a Survival-tab armor or main inv slot.
///
/// Matches `GuiContainerCreative.setCurrentCreativeTab` (`5..=8` armor, `9..=35` main inventory).
#[inline]
pub const fn creative_survival_slot_pos(slot: usize) -> Option<(i32, i32)> {
    match slot {
        5 => Some((9, 6)),
        6 => Some((9, 33)),
        7 => Some((63, 6)),
        8 => Some((63, 33)),
        9..=35 => {
            let rel = slot - 9;
            let row = (rel / 9) as i32;
            let col = (rel % 9) as i32;
            Some((9 + col * 18, 54 + row * 18))
        }
        _ => None,
    }
}

/// Hit-tests the 1.8.9 Creative Mode Inventory at display pixel `(mouse_x_px, mouse_y_px)`
/// using an explicit `(gui_left, gui_top)` origin.
pub fn creative_click_at_with_origin(
    res: ScaledResolution,
    gui_left: i32,
    gui_top: i32,
    state: &CreativeInventoryState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<CreativeClickAction> {
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;
    let rel_x = mouse_gui_x - gui_left;
    let rel_y = mouse_gui_y - gui_top;

    // 1. All 12 top & bottom tabs (strictly outside main panel [0, 195) x [0, 136))
    for tab in CreativeTab::ALL {
        let (tx, ty, tw, th) = creative_tab_click_rect(tab);
        if point_in_rect(rel_x, rel_y, tx, ty, tw, th) {
            return Some(CreativeClickAction::SelectTab(tab));
        }
    }

    // 2. Outside the 195x136 panel AND outside all 12 tabs -> ClickOutside (drop cursor item)
    if rel_x < 0 || rel_y < 0 || rel_x >= CREATIVE_WIDTH || rel_y >= CREATIVE_HEIGHT {
        return Some(CreativeClickAction::ClickOutside);
    }

    // 3. Search input box (only active on Search tab)
    if state.active_tab == CreativeTab::Search {
        let (sx, sy, sw, sh) = creative_search_box_rect();
        if point_in_rect(rel_x, rel_y, sx, sy, sw, sh) {
            return Some(CreativeClickAction::FocusSearchBar);
        }
    }

    // 4. Bottom 9 hotbar slots
    for slot in 0..9 {
        if let Some((sx, sy)) = creative_hotbar_slot_pos(slot)
            && is_point_in_slot(rel_x, rel_y, sx, sy)
        {
            return Some(CreativeClickAction::ClickHotbarSlot(slot));
        }
    }

    // 5. Tab-specific interior: SurvivalInventory (Trash + Armor/Main Inv) vs Catalog + Scrollbar
    if state.active_tab == CreativeTab::SurvivalInventory {
        // Trash / Destroy Item slot exists exclusively on SurvivalInventory (`GuiContainerCreative.java:370`)
        let (trash_x, trash_y) = creative_trash_slot_pos();
        if is_point_in_slot(rel_x, rel_y, trash_x, trash_y) {
            return Some(CreativeClickAction::ClearHotbar);
        }
        for slot in 5..=35 {
            if let Some((sx, sy)) = creative_survival_slot_pos(slot)
                && is_point_in_slot(rel_x, rel_y, sx, sy)
            {
                return Some(CreativeClickAction::ClickSurvivalSlot(slot));
            }
        }
        return None;
    }

    // 6. Scrollbar track (175, 18, 14, 112) on scrollable non-Survival tabs
    let (sb_x, sb_y, sb_w, sb_h) = creative_scrollbar_rect();
    if state.max_scroll_rows() > 0 && point_in_rect(rel_x, rel_y, sb_x, sb_y, sb_w, sb_h) {
        let travel = (sb_h - CREATIVE_SCROLL_THUMB_H).max(1) as f32;
        let ratio = (((rel_y - sb_y) as f32 - (CREATIVE_SCROLL_THUMB_H as f32) * 0.5) / travel)
            .clamp(0.0, 1.0);
        return Some(CreativeClickAction::DragScrollbar(ratio));
    }

    // 7. 9x5 catalog grid (`0..45`): populated item -> PickCatalogItem, empty cell -> ClickEmptyCatalogSlot
    for grid_slot in 0..CREATIVE_VISIBLE_SLOTS {
        if let Some((sx, sy)) = creative_catalog_slot_pos(grid_slot)
            && is_point_in_slot(rel_x, rel_y, sx, sy)
        {
            return match state.visible_item_at(grid_slot) {
                Some(item) => Some(CreativeClickAction::PickCatalogItem {
                    item_id: item.item_id,
                    damage: item.damage,
                }),
                None => Some(CreativeClickAction::ClickEmptyCatalogSlot),
            };
        }
    }

    None
}

/// Hit-tests the 1.8.9 Creative Mode Inventory at display pixel `(mouse_x_px, mouse_y_px)`.
#[cfg(test)]
pub(super) fn creative_click_at(
    res: ScaledResolution,
    state: &CreativeInventoryState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<CreativeClickAction> {
    let (gui_left, gui_top) = creative_origin(res);
    creative_click_at_with_origin(res, gui_left, gui_top, state, mouse_x_px, mouse_y_px)
}

/// Builds `GuiContainerCreative` draw batches.
#[cfg(test)]
pub(super) fn build_creative_screen(
    res: ScaledResolution,
    state: &CreativeInventoryState,
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
    time_secs: f64,
) -> ScreenDrawBatches {
    build_creative_screen_with_effects(
        res,
        state,
        cursor_item,
        mouse_x_px,
        mouse_y_px,
        time_secs,
        &[],
        false,
    )
    .0
}

/// Draw effect cards behind the inventory. On the Survival tab, set
/// `split_post_doll` to render cursor items and tooltips above the player model.
#[allow(clippy::too_many_arguments)]
pub fn build_creative_screen_with_effects(
    res: ScaledResolution,
    state: &CreativeInventoryState,
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
    time_secs: f64,
    effects: &[ActiveEffectCard],
    split_post_doll: bool,
) -> (ScreenDrawBatches, Option<ScreenDrawBatches>) {
    let mut out = ScreenDrawBatches::new();
    if res.display_width == 0 || res.display_height == 0 || res.scale_factor == 0 {
        return (out, None);
    }

    let gui_scale = res.scale_factor as f32;
    let (gui_left, gui_top) = creative_origin(res);
    let mouse_gui = mouse_to_gui(res, mouse_x_px, mouse_y_px);

    // 1. Backdrop
    push_screen_backdrop(&mut out, res);

    // 1b. Potion effect cards drawn BEHIND tabs/panel/slots/cursor/tooltips
    if !effects.is_empty() {
        push_inventory_potion_cards(&mut out, res, gui_left, gui_top, effects);
    }

    // 2. Unselected tabs behind the main panel (exact `GuiContainerCreative.java:500-505` using `tabs.png`)
    for tab in CreativeTab::ALL {
        if tab != state.active_tab {
            draw_creative_tab(&mut out, state, gui_left, gui_top, tab, false, gui_scale);
        }
    }

    // 3. Main 195x136 vanilla panel PNG (`tab_items.png`, `tab_item_search.png`, or `tab_inventory.png`)
    let panel_tex = match state.active_tab {
        CreativeTab::Search => ScreenTexture::CreativeSearch,
        CreativeTab::SurvivalInventory => ScreenTexture::CreativeInventory,
        _ => ScreenTexture::CreativeItems,
    };
    push_scaled_textured_rect(
        out.batch_mut(panel_tex),
        gui_left,
        gui_top,
        CREATIVE_WIDTH,
        CREATIVE_HEIGHT,
        UV_CREATIVE_BG,
        WHITE,
        gui_scale,
    );

    // 4. Scrollbar knob on non-Survival tabs (`GuiContainerCreative.java:511-517` using `tabs.png`)
    if state.active_tab != CreativeTab::SurvivalInventory {
        let (sb_x, sb_y, _sb_w, sb_h) = creative_scrollbar_rect();
        let scrollable = state.max_scroll_rows() > 0;
        // Exact vanilla thumb travel: (var11 - var10 - 17) = 112 - 17 = 95px
        let thumb_travel = (sb_h - 17).max(0) as f32;
        let clamped_ratio = if scrollable && state.scroll_ratio.is_finite() {
            state.scroll_ratio.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let thumb_y = sb_y + (thumb_travel * clamped_ratio) as i32;
        let knob_uv = if scrollable {
            UV_CREATIVE_SCROLL_ENABLED
        } else {
            UV_CREATIVE_SCROLL_DISABLED
        };
        push_scaled_textured_rect(
            out.batch_mut(ScreenTexture::CreativeTabs),
            gui_left + sb_x,
            gui_top + thumb_y,
            CREATIVE_SCROLL_THUMB_W,
            CREATIVE_SCROLL_THUMB_H,
            knob_uv,
            WHITE,
            gui_scale,
        );
    }

    // 5. Selected tab on top, seamlessly merged into the panel border (`GuiContainerCreative.java:519`)
    draw_creative_tab(&mut out, state, gui_left, gui_top, state.active_tab, true, gui_scale);

    // 6. Tab header label & optional Search text inside `tab_item_search.png`'s recessed box
    if state.active_tab != CreativeTab::SurvivalInventory {
        let tab_title = state.active_tab.localized_title();
        push_screen_text(
            &mut out,
            ((gui_left + 8) as f32) * gui_scale,
            ((gui_top + 6) as f32) * gui_scale,
            gui_scale,
            &tab_title,
            CONTAINER_LABEL_COLOR,
            false,
        );
    }

    if state.active_tab == CreativeTab::Search {
        let (bx, by, bw, bh) = creative_search_box_rect();
        draw_text_input_overlay(
            &mut out,
            gui_left + bx,
            gui_top + by,
            bw,
            bh,
            &state.search_query,
            "",
            true,
            state.search_focused,
            time_secs,
            gui_scale,
        );
    }

    // 7. Slot contents & hover detection (all slot frames come from the vanilla PNG!)
    let mut tooltip_lines: Option<Vec<String>> = None;
    let mut hovered_rect: Option<(i32, i32)> = None;

    if state.active_tab == CreativeTab::SurvivalInventory {
        let armor_positions = [
            creative_survival_slot_pos(5).unwrap(),
            creative_survival_slot_pos(6).unwrap(),
            creative_survival_slot_pos(7).unwrap(),
            creative_survival_slot_pos(8).unwrap(),
        ];
        crate::screens::push_empty_armor_icons(
            &mut out,
            gui_left,
            gui_top,
            &armor_positions,
            &state.survival_slots,
            state.empty_armor_uvs,
            gui_scale,
        );
        let mut slot_positions = Vec::with_capacity(31);
        let mut slot_items = Vec::with_capacity(31);
        for slot in 5..=35 {
            if let Some(pos) = creative_survival_slot_pos(slot) {
                slot_positions.push(pos);
                slot_items.push(state.survival_slots.get(slot).cloned().unwrap_or_default());
            }
        }
        draw_items_in_slots(&mut out, gui_left, gui_top, &slot_positions, &slot_items, gui_scale);

        if let Some((mouse_gui_x, mouse_gui_y)) = mouse_gui {
            let rel_x = mouse_gui_x - gui_left;
            let rel_y = mouse_gui_y - gui_top;
            for (idx, &(sx, sy)) in slot_positions.iter().enumerate() {
                if is_point_in_slot(rel_x, rel_y, sx, sy) {
                    hovered_rect = Some((sx, sy));
                    if !slot_items[idx].is_empty() {
                        tooltip_lines = Some(item_tooltip_lines(&slot_items[idx]));
                    }
                    break;
                }
            }
        }
    } else {
        // 9x5 catalog slots with real BlockAtlas / ItemAtlas icons via `state.icon_overrides`
        let filtered = state.filtered_items();
        let top_row = state.top_row();
        let mut positions = Vec::with_capacity(CREATIVE_VISIBLE_SLOTS);
        let mut items = Vec::with_capacity(CREATIVE_VISIBLE_SLOTS);

        for grid_slot in 0..CREATIVE_VISIBLE_SLOTS {
            if let Some(pos) = creative_catalog_slot_pos(grid_slot) {
                positions.push(pos);
                let item = filtered
                    .get(top_row * CREATIVE_GRID_COLS + grid_slot)
                    .map(|cat| state.resolve_catalog_item(cat, 1))
                    .unwrap_or_default();
                items.push(item);
            }
        }
        draw_items_in_slots(&mut out, gui_left, gui_top, &positions, &items, gui_scale);

        if let Some((mouse_gui_x, mouse_gui_y)) = mouse_gui {
            let rel_x = mouse_gui_x - gui_left;
            let rel_y = mouse_gui_y - gui_top;
            for (idx, &(sx, sy)) in positions.iter().enumerate() {
                if is_point_in_slot(rel_x, rel_y, sx, sy) {
                    hovered_rect = Some((sx, sy));
                    if !items[idx].is_empty() {
                        let mut lines = item_tooltip_lines(&items[idx]);
                        if state.active_tab == CreativeTab::Search
                            && let Some(cat) = filtered.get(top_row * CREATIVE_GRID_COLS + idx)
                        {
                            // Exact `GuiContainerCreative.java:458-488`: bold blue tab category on line 2
                            lines.insert(1, format!("§l§9{}", cat.tab.localized_title()));
                        }
                        tooltip_lines = Some(lines);
                    }
                    break;
                }
            }
        }
    }

    // 8. Bottom 9 hotbar slots
    let mut hotbar_positions = Vec::with_capacity(9);
    for slot in 0..9 {
        if let Some(pos) = creative_hotbar_slot_pos(slot) {
            hotbar_positions.push(pos);
        }
    }
    draw_items_in_slots(&mut out, gui_left, gui_top, &hotbar_positions, &state.hotbar, gui_scale);

    // Trash / Destroy Item slot position (painted into the vanilla GUI PNG on Survival tab)
    let (trash_x, trash_y) = creative_trash_slot_pos();

    // Check hotbar, trash, and tab hovers
    let mut always_show_tooltip = false;
    if let Some((mouse_gui_x, mouse_gui_y)) = mouse_gui {
        let rel_x = mouse_gui_x - gui_left;
        let rel_y = mouse_gui_y - gui_top;
        if hovered_rect.is_none() {
            for (idx, &(sx, sy)) in hotbar_positions.iter().enumerate() {
                if is_point_in_slot(rel_x, rel_y, sx, sy) {
                    hovered_rect = Some((sx, sy));
                    if !state.hotbar[idx].is_empty() {
                        tooltip_lines = Some(item_tooltip_lines(&state.hotbar[idx]));
                    }
                    break;
                }
            }
        }
        if state.active_tab == CreativeTab::SurvivalInventory
            && hovered_rect.is_none()
            && is_point_in_slot(rel_x, rel_y, trash_x, trash_y)
        {
            hovered_rect = Some((trash_x, trash_y));
            tooltip_lines = Some(vec![tr("inventory.binSlot", "Destroy Item").into_owned()]);
            always_show_tooltip = true;
        }
        if tooltip_lines.is_none() {
            for tab in CreativeTab::ALL {
                let (tx, ty, tw, th) = creative_tab_click_rect(tab);
                if point_in_rect(rel_x, rel_y, tx, ty, tw, th) {
                    tooltip_lines = Some(vec![tab.localized_title().into_owned()]);
                    always_show_tooltip = true;
                    break;
                }
            }
        }
    }

    // 9. Hovered slot highlight
    if let Some((hx, hy)) = hovered_rect {
        push_scaled_rect(
            out.batch_mut(ScreenTexture::Solid),
            gui_left + hx,
            gui_top + hy,
            16,
            16,
            SLOT_HOVER_COLOR,
            gui_scale,
        );
    }

    // 10. Cursor item & tooltip (GuiContainerCreative.java:417, 424-451: Trash & Tab tooltips stay visible even when holding cursor item)
    if split_post_doll {
        out.prune_empty();
        let mut post_doll = ScreenDrawBatches::new();
        if let Some(cursor) = cursor_item
            && !cursor.is_empty()
            && let Some((mouse_gui_x, mouse_gui_y)) = mouse_gui
        {
            draw_single_item_with_glint(&mut post_doll, mouse_gui_x - 8, mouse_gui_y - 8, cursor, gui_scale);
            if always_show_tooltip && let Some(lines) = tooltip_lines.as_deref() {
                push_item_tooltip(&mut post_doll, res, lines, mouse_gui_x, mouse_gui_y);
            }
        } else if let (Some(lines), Some((mouse_gui_x, mouse_gui_y))) = (tooltip_lines.as_deref(), mouse_gui) {
            push_item_tooltip(&mut post_doll, res, lines, mouse_gui_x, mouse_gui_y);
        }
        post_doll.prune_empty();
        let post_opt = if post_doll.batches.is_empty() {
            None
        } else {
            Some(post_doll)
        };
        return (out, post_opt);
    }

    draw_cursor_and_tooltip(&mut out, res, cursor_item, tooltip_lines.as_deref(), mouse_gui);
    if always_show_tooltip
        && cursor_item.is_some_and(|item| !item.is_empty())
        && let (Some(lines), Some((mouse_gui_x, mouse_gui_y))) = (tooltip_lines.as_deref(), mouse_gui)
    {
        push_item_tooltip(&mut out, res, lines, mouse_gui_x, mouse_gui_y);
    }

    out.prune_empty();
    (out, None)
}

fn draw_creative_tab(
    out: &mut ScreenDrawBatches,
    state: &CreativeInventoryState,
    gui_left: i32,
    gui_top: i32,
    tab: CreativeTab,
    selected: bool,
    gui_scale: f32,
) {
    // Exact `GuiContainerCreative.func_147051_a` (`tabs.png`, 256x256):
    // u = col * 28, v = (selected ? 32 : 0) + (top ? 0 : 64), size = 28x32.
    let col = tab.column();
    let is_top = tab.is_top_row();
    let u = (col as u32) * 28;
    let v = (if selected { 32 } else { 0 }) + (if is_top { 0 } else { 64 });

    let gx = gui_left
        + if col == 5 {
            CREATIVE_WIDTH - CREATIVE_TAB_WIDTH
        } else {
            col * (CREATIVE_TAB_WIDTH + 1)
        };
    let gy = if is_top {
        gui_top - 28
    } else {
        gui_top + CREATIVE_HEIGHT - 4
    };

    push_scaled_textured_rect(
        out.batch_mut(ScreenTexture::CreativeTabs),
        gx,
        gy,
        28,
        32,
        sprite_uv(u, v, 28, 32),
        WHITE,
        gui_scale,
    );

    let icon_x = gx + 6;
    let icon_y = gy + 8 + if is_top { 1 } else { -1 };

    let icon_key = tab.icon_item_id_damage();
    if let Some(icon) = state.icon_overrides.get(&icon_key)
        && let Some(uv) = icon.uv
    {
        let batch = out.batch_mut(icon.atlas.screen_texture());
        push_slot_layers(batch, icon, uv, icon_x, icon_y, gui_scale);
    }
}
