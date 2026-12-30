//! Inventory, chest, chat and pause screens, tooltips and ordered draw batches.
//! Screen input starts in display pixels. [`mouse_to_gui`] converts to scaled GUI coordinates.

use crate::components::items::{
    draw_container_slots_and_overlays, draw_cursor_and_slot_tooltip, draw_cursor_and_tooltip,
    draw_slots_and_labels,
};
use crate::components::{is_valid_resolution, push_scaled_gradient_rect, push_scaled_rect, push_scaled_textured_rect};
use crate::components::background::push_screen_backdrop;
use crate::components::buttons::push_vanilla_button_bg;
use crate::components::slots::{centered_origin, fill_player_slots, fill_slot_grid, hit_test_slots, standard_slots};
use crate::components::text::char_to_byte_idx;
use crate::quad::{UiDrawList, measure_text};
use crate::vanilla_hud::{HotbarSlot, ScaledResolution, sprite_uv};

// Dimensions in scaled GUI pixels.

/// Vanilla `GuiContainer.xSize` (`176`).
pub const CONTAINER_WIDTH: i32 = 176;
/// Vanilla `GuiInventory` (`GuiContainer.ySize = 166`).
pub const INVENTORY_HEIGHT: i32 = 166;
/// Number of slots in `ContainerPlayer` (`0..=44`).
pub const INVENTORY_SLOT_COUNT: usize = 45;
/// Special vanilla window-click slot index returned when clicking outside a container panel.
pub const OUTSIDE_CONTAINER_SLOT: i16 = -999;

/// Vanilla `GuiButton` default width (`200`).
pub const BUTTON_WIDTH: i32 = 200;
/// Vanilla `GuiButton` height (`20`).
pub const BUTTON_HEIGHT: i32 = 20;
/// Maximum chat message length in vanilla 1.8.9 (`GuiChat.java:40`).
pub const CHAT_MAX_LEN: usize = 100;

// GUI sprite sheet UVs.

/// `textures/gui/container/inventory.png` main panel `(0, 0, 176, 166)`.
pub const UV_INVENTORY_BG: [f32; 4] = sprite_uv(0, 0, 176, 166);
/// `textures/gui/container/inventory.png` active potion effect card `(0, 166, 140, 32)` (`InventoryEffectRenderer.java:53`).
pub const UV_EFFECT_CARD_BG: [f32; 4] = sprite_uv(0, 166, 140, 32);
/// Width of a vanilla `InventoryEffectRenderer` potion card in scaled GUI pixels (`140`).
pub const EFFECT_CARD_WIDTH: i32 = 140;
/// Height of a vanilla `InventoryEffectRenderer` potion card in scaled GUI pixels (`32`).
pub const EFFECT_CARD_HEIGHT: i32 = 32;
/// `textures/gui/container/generic_54.png` bottom player inventory section `(0, 126, 176, 96)`.
pub const UV_GENERIC_54_BOTTOM: [f32; 4] = sprite_uv(0, 126, 176, 96);
/// `textures/gui/widgets.png` disabled button `(0, 46, 200, 20)`.
pub const UV_BUTTON_DISABLED: [f32; 4] = sprite_uv(0, 46, 200, 20);
/// `textures/gui/widgets.png` normal button `(0, 66, 200, 20)`.
pub const UV_BUTTON_NORMAL: [f32; 4] = sprite_uv(0, 66, 200, 20);
/// `textures/gui/widgets.png` hovered button `(0, 86, 200, 20)`.
pub const UV_BUTTON_HOVERED: [f32; 4] = sprite_uv(0, 86, 200, 20);

// Screen colors.

/// Translucent dark screen backdrop top `#C0101010` (`GuiScreen.drawWorldBackground`, `-1072689136`).
pub const SCREEN_BACKDROP_COLOR: [f32; 4] = [16.0 / 255.0, 16.0 / 255.0, 16.0 / 255.0, 192.0 / 255.0];
/// Translucent dark screen backdrop bottom `#D0101010` (`GuiScreen.drawWorldBackground`, `-804253680`).
pub const SCREEN_BACKDROP_BOTTOM_COLOR: [f32; 4] =
    [16.0 / 255.0, 16.0 / 255.0, 16.0 / 255.0, 208.0 / 255.0];
/// Vanilla container hovered-slot white highlight `0x80FFFFFF` (`GuiContainer.java:96`, `-2130706433`).
pub const SLOT_HOVER_COLOR: [f32; 4] = [1.0, 1.0, 1.0, 128.0 / 255.0];
/// Vanilla tooltip background `0xF0100010` (`GuiScreen.java:154`, `-267386864`).
pub const TOOLTIP_BG_COLOR: [f32; 4] = [16.0 / 255.0, 0.0, 16.0 / 255.0, 240.0 / 255.0];
/// Vanilla tooltip purple border top `0x505000FF` (`GuiScreen.java:160`, `1347420415`).
pub const TOOLTIP_BORDER_TOP_COLOR: [f32; 4] = [80.0 / 255.0, 0.0, 1.0, 80.0 / 255.0];
/// Vanilla tooltip purple border bottom `0x5028007F` (`GuiScreen.java:161`).
pub const TOOLTIP_BORDER_BOTTOM_COLOR: [f32; 4] = [40.0 / 255.0, 0.0, 127.0 / 255.0, 80.0 / 255.0];
/// Vanilla container foreground label color `#404040` (`4210752`).
pub const CONTAINER_LABEL_COLOR: [f32; 4] = [64.0 / 255.0, 64.0 / 255.0, 64.0 / 255.0, 1.0];
/// Vanilla `GuiChat` input bar background `0x80000000` (`GuiChat.java:203`, `-2147483648`).
pub const CHAT_INPUT_BG_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 128.0 / 255.0];
/// Vanilla `GuiButton` normal text color `#E0E0E0` (`14737632`).
pub const BUTTON_TEXT_NORMAL: [f32; 4] = [224.0 / 255.0, 224.0 / 255.0, 224.0 / 255.0, 1.0];
/// Vanilla `GuiButton` hovered text color `#FFFFA0` (`16777120`).
pub const BUTTON_TEXT_HOVERED: [f32; 4] = [1.0, 1.0, 160.0 / 255.0, 1.0];
/// Vanilla `GuiButton` disabled text color `#A0A0A0` (`10526880`).
pub const BUTTON_TEXT_DISABLED: [f32; 4] = [160.0 / 255.0, 160.0 / 255.0, 160.0 / 255.0, 1.0];
/// Translucent purple-magenta enchantment glint sheen color (retained for backwards compatibility).
pub const ITEM_GLINT_COLOR: [f32; 4] = [148.0 / 255.0, 68.0 / 255.0, 232.0 / 255.0, 72.0 / 255.0];
/// A negative alpha tells `ui.wgsl` to mask the glint with the item sprite.
pub const ITEM_GLINT_MASKED_COLOR: [f32; 4] = crate::quad::ITEM_GLINT_MASKED_COLOR;
/// Vanilla `InventoryEffectRenderer` potion duration text color `#7F7F7F` (`8355711`).
pub const EFFECT_DURATION_COLOR: [f32; 4] = [127.0 / 255.0, 127.0 / 255.0, 127.0 / 255.0, 1.0];
/// Vanilla drag-splitting slot highlight color `0x80FFFFFF` (`GuiContainer.java:217`, `-2130706433`).
pub const DRAG_SPLIT_HIGHLIGHT_COLOR: [f32; 4] = [1.0, 1.0, 1.0, 0.5];

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const CHAT_CURSOR_BAR_COLOR: [f32; 4] = [208.0 / 255.0, 208.0 / 255.0, 208.0 / 255.0, 1.0];

/// ContainerPlayer slot order: crafting result and inputs (0–4), armor
/// from helmet to boots (5–8), inventory (9–35) and hotbar (36–44).
pub const INVENTORY_SLOT_POSITIONS: [(i32, i32); INVENTORY_SLOT_COUNT] = standard_slots(&[
    (144, 36),
    (88, 26), (106, 26), (88, 44), (106, 44),
    (8, 8), (8, 26), (8, 44), (8, 62),
]);

/// Texture binding required for each batch in [`ScreenDrawBatches`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenTexture {
    Solid,
    FontAscii,
    FontUnicode04,
    GuiWidgets,
    GuiIcons,
    GuiInventory,
    GuiGeneric54,
    ItemAtlas,
    BlockAtlas,
    BlockIconAtlas,
    OptionsBackground,
    TitleMinecraft,
    ValkLogo,
    TabWing,
    CraftingTable,
    Furnace,
    CreativeItems,
    CreativeSearch,
    CreativeTabs,
    CreativeInventory,
    Anvil,
    EnchantingTable,
    BrewingStand,
    Dispenser,
    Hopper,
    Villager,
    Beacon,
    Horse,
    Book,
    AchievementBackground,
    StatsIcons,
    ResourcePacks,
    ServerSelection,
    UnknownServer,
    UnknownPack,
    DynamicUiIcon(u64),
    SpectatorWidgets,
    PumpkinBlur,
    Vignette,
    Underwater,
    FontSga,
    /// Multi-page vanilla Unicode BMP font sheet (`textures/font/unicode_page_{page:02x}.png`).
    FontUnicodePage(u8),
    /// Vanilla 64×32 oak wooden sign entity sheet (`textures/entity/sign.png`, `ModelSign.java`).
    EntitySign,
}

impl ScreenTexture {
    /// Maps a Unicode BMP page index (`0x00..=0xFF`) to its canonical [`ScreenTexture`],
    /// preserving [`ScreenTexture::FontUnicode04`] for Cyrillic (`0x04`) and emitting
    /// [`ScreenTexture::FontUnicodePage`] for all other pages (`0x00..=0xFF`).
    #[inline]
    pub const fn for_unicode_page(page: u8) -> Self {
        if page == 0x04 {
            Self::FontUnicode04
        } else {
            Self::FontUnicodePage(page)
        }
    }
}

/// Editable screen geometry, stored inline until an overlay explicitly
/// freezes it for a page transition or a subsequent frame. Any mutable
/// access detaches the geometry and discards the immutable identity.
#[derive(Clone, Debug)]
pub struct ScreenBatch(BatchStorage);

#[derive(Clone, Debug)]
enum BatchStorage {
    Editable(UiDrawList),
    Frozen(std::sync::Arc<FrozenBatch>),
}

#[derive(Debug)]
struct FrozenBatch {
    list: UiDrawList,
    id: u64,
    glint: std::sync::OnceLock<bool>,
}

impl From<UiDrawList> for ScreenBatch {
    #[inline]
    fn from(list: UiDrawList) -> Self {
        Self(BatchStorage::Editable(list))
    }
}

impl std::ops::Deref for ScreenBatch {
    type Target = UiDrawList;
    #[inline]
    fn deref(&self) -> &Self::Target {
        match &self.0 {
            BatchStorage::Editable(list) => list,
            BatchStorage::Frozen(batch) => &batch.list,
        }
    }
}

impl std::ops::DerefMut for ScreenBatch {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        if let BatchStorage::Frozen(batch) = &self.0 {
            self.0 = BatchStorage::Editable(batch.list.clone());
        }
        let BatchStorage::Editable(list) = &mut self.0 else {
            unreachable!()
        };
        list
    }
}

impl ScreenBatch {
    #[inline]
    pub fn is_frozen(&self) -> bool {
        matches!(self.0, BatchStorage::Frozen(_))
    }

    pub(crate) fn same_geometry(&self, other: &Self) -> bool {
        if let (BatchStorage::Frozen(a), BatchStorage::Frozen(b)) = (&self.0, &other.0)
            && std::sync::Arc::ptr_eq(a, b)
        {
            return true;
        }
        self.vertex_bytes() == other.vertex_bytes() && self.index_bytes() == other.index_bytes()
    }

    pub(crate) fn freeze(&mut self) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        if let BatchStorage::Editable(list) = &mut self.0 {
            let list = std::mem::take(list);
            let glint = std::sync::OnceLock::new();
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            self.0 = BatchStorage::Frozen(std::sync::Arc::new(FrozenBatch { list, id, glint }));
        }
    }

    /// Identity and glint presence for an immutable draw list. Different
    /// textures can still use the same vertices and indices.
    #[inline]
    pub fn frozen(&self) -> Option<(u64, bool)> {
        match &self.0 {
            BatchStorage::Editable(_) => None,
            BatchStorage::Frozen(batch) => {
                let glint = batch.glint.get_or_init(|| batch.list.vertices.iter().any(|v| v.color[3] < 0.));
                Some((batch.id, *glint))
            }
        }
    }
}

#[test]
fn shared_screen_geometry_detaches_before_mutation() {
    let mut list = UiDrawList::new();
    list.push_rect(1., 2., 3., 4., [1.; 4]);
    let mut first: ScreenBatch = list.into();
    first.freeze();
    let (id, glint) = first.frozen().unwrap();
    assert!(!glint);
    let mut next = first.clone();
    assert!(first.same_geometry(&next));
    assert_eq!(next.frozen(), first.frozen());

    next.vertices[0].color[3] = -1.;
    assert!(!next.is_frozen());
    assert_eq!(first.vertices[0].color[3], 1.);
    next.freeze();
    let (changed, glint) = next.frozen().unwrap();
    assert_ne!(id, changed);
    assert!(glint);
    assert!(!first.same_geometry(&next));
    let mut reordered = first.clone();
    reordered.indices.swap(0, 1);
    assert!(!first.same_geometry(&reordered));
    assert_eq!(first.indices, [0, 1, 2, 0, 2, 3]);
}

/// Ordered sequence of texture-keyed 2D draw lists for rendering an interactive GUI screen.
///
/// Render each `(texture, draw_list)` in order using the same `UiVertex` / `UI_SHADER_WGSL`
/// pipeline as the HUD.
#[derive(Clone, Debug, Default)]
pub struct ScreenDrawBatches {
    pub batches: Vec<(ScreenTexture, ScreenBatch)>,
}

impl ScreenDrawBatches {
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn clear(&mut self) {
        self.batches.clear();
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.batches.iter().all(|(_, list)| list.is_empty())
    }

    /// Total number of quads across all texture batches.
    #[inline]
    pub fn total_quad_count(&self) -> usize {
        self.batches.iter().map(|(_, list)| list.quad_count()).sum()
    }

    /// Appends a non-empty draw list, merging into the last batch if its texture matches.
    pub fn push(&mut self, texture: ScreenTexture, list: impl Into<ScreenBatch>) {
        let list = list.into();
        if list.is_empty() {
            return;
        }
        if let Some((last_tex, last_list)) = self.batches.last_mut()
            && *last_tex == texture
        {
            let base = last_list.vertices.len() as u32;
            last_list.vertices.extend_from_slice(&list.vertices);
            last_list
                .indices
                .extend(list.indices.iter().map(|&idx| idx + base));
            return;
        }
        self.batches.push((texture, list));
    }

    /// Returns a mutable reference to the active draw list for `texture`, creating a new
    /// batch if the trailing batch targets a different texture.
    pub fn batch_mut(&mut self, texture: ScreenTexture) -> &mut UiDrawList {
        let same_tex = self.batches.last().is_some_and(|(t, _)| *t == texture);
        if !same_tex {
            self.batches.push((texture, UiDrawList::new().into()));
        }
        &mut self.batches.last_mut().unwrap().1
    }

    /// Drops any batches that ended up with zero quads.
    pub fn prune_empty(&mut self) {
        self.batches.retain(|(_, list)| !list.is_empty());
    }
}

/// Which interactive vanilla 1.8.9 GUI screen (if any) is currently open.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum ActiveScreen {
    #[default]
    None,
    Inventory,
    Chest {
        title: String,
        rows: u8,
    },
    ChatInput,
    PauseMenu,
}

impl ActiveScreen {
    /// Returns `true` when any interactive screen is open (cursor should be ungrabbed).
    #[inline]
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Which item/block sprite atlas a [`SlotItem`]'s UV rect references.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ItemIconAtlas {
    #[default]
    Items,
    Blocks,
    BlockIcons,
}

impl ItemIconAtlas {
    #[inline]
    pub const fn screen_texture(self) -> ScreenTexture {
        match self {
            Self::Items => ScreenTexture::ItemAtlas,
            Self::Blocks => ScreenTexture::BlockAtlas,
            Self::BlockIcons => ScreenTexture::BlockIconAtlas,
        }
    }
}

/// Visual representation of an item stack inside a container slot or held on the mouse cursor.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotItem {
    /// Item/block numeric ID (`0` = empty slot).
    pub item_id: u16,
    /// Stack count (`0` = empty; `> 1` renders white shadowed stack count in bottom-right).
    pub count: u8,
    /// Optional `[u0, v0, u1, v1]` UV rect in [`Self::atlas`]; `None` draws a solid `color` swatch.
    pub uv: Option<[f32; 4]>,
    /// Atlas texture targeted when `uv` is `Some(_)`.
    pub atlas: ItemIconAtlas,
    /// Multiplicative tint (for textured icons) or fallback swatch color when `uv` is `None`.
    pub color: [f32; 4],
    /// Optional second sprite layer drawn directly on top (e.g. potion glass over tinted liquid, spawn egg spots).
    pub overlay_uv: Option<[f32; 4]>,
    /// Multiplicative tint for [`Self::overlay_uv`].
    pub overlay_color: [f32; 4],
    /// Tooltip title line (supports Minecraft `§` formatting codes).
    pub display_name: String,
    /// Additional tooltip lore / enchantment lines rendered beneath `display_name`.
    pub lore: Vec<String>,
    /// Remaining durability fraction (`0.0..=1.0`) when damaged; `None` when undamaged or non-damageable.
    pub durability_frac: Option<f32>,
    /// `true` when the item should render an enchantment glint sheen overlay.
    pub has_glint: bool,
    /// `true` when this slot is part of an active 2+ slot drag-split preview
    /// (`GuiContainer.java:184, 216-218`): renders `0x80FFFFFF` highlight BEHIND the item icon.
    pub drag_highlight: bool,
    /// Optional formatted stack count override (`RenderItem.renderItemOverlayIntoGUI`,
    /// `GuiContainer.java:118-120, 186-194`): e.g. `"§e64"` when capped by max/slot limit,
    /// or `"§e0"` on the cursor stack when drag-splitting leaves zero remnant.
    pub count_override: Option<String>,
}

impl Default for SlotItem {
    fn default() -> Self {
        Self {
            item_id: 0,
            count: 0,
            uv: None,
            atlas: ItemIconAtlas::Items,
            color: WHITE,
            overlay_uv: None,
            overlay_color: WHITE,
            display_name: String::new(),
            lore: Vec::new(),
            durability_frac: None,
            has_glint: false,
            drag_highlight: false,
            count_override: None,
        }
    }
}

impl SlotItem {
    /// Returns `true` when the slot contains no item.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.item_id == 0 || self.count == 0
    }

    /// Creates a solid-color swatch item (useful when an atlas UV is not bound).
    pub fn swatch(
        item_id: u16,
        count: u8,
        color: [f32; 4],
        display_name: impl Into<String>,
    ) -> Self {
        Self {
            item_id,
            count,
            uv: None,
            atlas: ItemIconAtlas::Items,
            color,
            overlay_uv: None,
            overlay_color: WHITE,
            display_name: display_name.into(),
            lore: Vec::new(),
            durability_frac: None,
            has_glint: false,
            drag_highlight: false,
            count_override: None,
        }
    }

    /// Creates a textured atlas item with white multiplicative tint.
    pub fn textured(
        item_id: u16,
        count: u8,
        atlas: ItemIconAtlas,
        uv: [f32; 4],
        display_name: impl Into<String>,
    ) -> Self {
        Self {
            item_id,
            count,
            uv: Some(uv),
            atlas,
            color: WHITE,
            overlay_uv: None,
            overlay_color: WHITE,
            display_name: display_name.into(),
            lore: Vec::new(),
            durability_frac: None,
            has_glint: false,
            drag_highlight: false,
            count_override: None,
        }
    }

    /// Converts an existing [`HotbarSlot`] into a [`SlotItem`].
    pub fn from_hotbar_slot(slot: &HotbarSlot, display_name: impl Into<String>) -> Self {
        Self {
            item_id: slot.item_id,
            count: slot.count,
            uv: slot.uv,
            atlas: match slot.atlas_kind {
                1 => ItemIconAtlas::Blocks,
                2 => ItemIconAtlas::BlockIcons,
                _ => ItemIconAtlas::Items,
            },
            color: slot.color,
            overlay_uv: slot.overlay_uv,
            overlay_color: slot.overlay_color,
            display_name: display_name.into(),
            lore: Vec::new(),
            durability_frac: slot.durability_frac,
            has_glint: slot.has_glint,
            drag_highlight: false,
            count_override: None,
        }
    }
}

mod draft;

/// Interactive state for the vanilla 1.8.9 `GuiChat` input bar (`T` / `/` key).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatInputState {
    edit: draft::Editing,
    pub text: String,
    pub cursor: usize,
    pub history: Vec<String>,
    pub history_idx: Option<usize>,
    /// Unsent draft saved when navigating upward into `history` (`GuiChat.historyBuffer`, `GuiChat.java:19, 187-194`).
    pub history_buffer: String,
}

impl ChatInputState {
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens chat pre-populated with `initial` (e.g. `"/"` when pressing `/` key).
    pub fn open_with(&mut self, initial: &str) {
        self.edit=Default::default();
        self.text.clear();
        for ch in initial.chars().take(CHAT_MAX_LEN) {
            if !ch.is_control() {
                self.text.push(ch);
            }
        }
        self.cursor = self.text.chars().count();
        self.history_idx = None;
        self.history_buffer.clear();
    }

    /// Clears the current input text without clearing sent message history.
    pub fn clear_input(&mut self) {
        self.edit=Default::default();
        self.text.clear();
        self.cursor = 0;
        self.history_idx = None;
        self.history_buffer.clear();
    }

    pub fn move_left(&mut self) { self.navigate(false,false,None); }
    pub fn move_right(&mut self) { self.navigate(true,false,None); }
    pub fn move_home(&mut self) { self.place_cursor(0,false); }
    pub fn move_end(&mut self) { self.place_cursor(self.text.chars().count(),false); }

    /// Submits the current trimmed message, recording it in `history` and clearing input.
    ///
    /// Returns `None` if the input is empty or whitespace-only (matching `GuiChat.java:70-73`).
    pub fn submit(&mut self) -> Option<String> {
        let trimmed = self.text.trim().to_string();
        self.clear_input();
        if trimmed.is_empty() {
            return None;
        }
        if self.history.last() != Some(&trimmed) {
            self.history.push(trimmed.clone());
        }
        Some(trimmed)
    }

    /// Walks backward (older) through previously submitted chat messages (`Up` arrow, `GuiChat.java:182-199`).
    pub fn history_up(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let next_idx = match self.history_idx {
            None => {
                // Exact GuiChat.java:187-189: snapshot unsent draft before stepping into history.
                self.history_buffer = self.text.clone();
                self.history.len() - 1
            }
            Some(idx) => idx.saturating_sub(1),
        };
        self.edit=Default::default();
        self.history_idx = Some(next_idx);
        self.text = self.history[next_idx].clone();
        self.cursor = self.text.chars().count();
    }

    /// Walks forward (newer) through chat history (`Down` arrow, `GuiChat.java:182-199`),
    /// restoring the unsent `history_buffer` draft when stepping past the newest entry.
    pub fn history_down(&mut self) {
        let Some(idx) = self.history_idx else {
            return;
        };
        self.edit=Default::default();
        if idx + 1 < self.history.len() {
            let next_idx = idx + 1;
            self.history_idx = Some(next_idx);
            self.text = self.history[next_idx].clone();
            self.cursor = self.text.chars().count();
        } else {
            self.history_idx = None;
            self.text = self.history_buffer.clone();
            self.cursor = self.text.chars().count();
        }
    }
}

/// Exact vanilla 1.8.9 `GuiIngameMenu` button actions (`Esc`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PauseAction {
    /// `id = 4` — `"Back to Game"` (`menu.returnToGame`).
    BackToGame,
    /// `id = 5` — `"Achievements"` (`gui.achievements`).
    Achievements,
    /// `id = 6` — `"Statistics"` (`gui.stats`).
    Statistics,
    /// `id = 0` — `"Options..."` (`menu.options`).
    Options,
    /// `id = 7` — `"Open to LAN"` (`menu.shareToLan`).
    OpenToLan,
    /// `id = 1` — `"Disconnect"` (`menu.disconnect`) / `"Save and Quit to Title"` (`menu.returnToMenu`).
    Disconnect,
}

impl PauseAction {
    /// Exact vanilla 1.8.9 `GuiIngameMenu` button ID (`GuiIngameMenu.java:18-28`).
    #[inline]
    pub const fn button_id(self) -> i32 {
        match self {
            Self::BackToGame => 4,
            Self::Achievements => 5,
            Self::Statistics => 6,
            Self::Options => 0,
            Self::OpenToLan => 7,
            Self::Disconnect => 1,
        }
    }
}

/// Vanilla 1.8.9 `GuiIngameMenu` session flags controlling button labels and enabled state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PauseMenuState {
    /// `true` when playing on a local integrated server (`mc.isSingleplayer()` / `mc.isIntegratedServerRunning()`).
    pub is_singleplayer: bool,
    /// `true` when the integrated server is already open to LAN (`mc.getIntegratedServer().getPublic()`).
    pub is_lan_open: bool,
}

impl PauseMenuState {
    /// Exact `GuiIngameMenu.java:29`: `var3.enabled = this.mc.isSingleplayer() && !this.mc.getIntegratedServer().getPublic();`
    #[inline]
    pub const fn open_to_lan_enabled(self) -> bool {
        self.is_singleplayer && !self.is_lan_open
    }

    /// Exact `GuiIngameMenu.java:18-21`: `"Save and Quit to Title"` in singleplayer, `"Disconnect"` in multiplayer.
    #[inline]
    pub const fn disconnect_label(self) -> &'static str {
        if self.is_singleplayer {
            "Save and Quit to Title"
        } else {
            "Disconnect"
        }
    }

    /// Returns whether `action`'s button is enabled in vanilla `GuiIngameMenu`.
    #[inline]
    pub const fn is_button_enabled(self, action: PauseAction) -> bool {
        match action {
            PauseAction::OpenToLan => self.open_to_lan_enabled(),
            _ => true,
        }
    }
}

/// Active status effect card rendered left of the inventory (`InventoryEffectRenderer.java`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveEffectCard {
    /// Vanilla Minecraft 1.8.9 potion effect ID (`1..=23`).
    pub effect_id: u8,
    /// Display name (e.g. `"Speed"`, `"Strength"`, `"Fire Resistance"`).
    pub name: String,
    /// Zero-based amplifier (`0` = I, `1` = II, `2` = III, `3` = IV).
    pub amplifier: u8,
    /// Remaining duration in 20 Hz ticks (`>= 32767` formats as `"**:**"`).
    pub duration_ticks: i32,
    /// Optional explicit `inventory.png` 18×18 status icon index (`0..=23`);
    /// when `None`, resolved automatically from `effect_id` via [`potion_id_to_icon_index`].
    pub icon_index: Option<u8>,
}

/// Maps a vanilla Minecraft 1.8.9 potion effect ID (`1..=23`) to its 18×18 status icon index
/// in `textures/gui/container/inventory.png` (`Potion.java` `statusIconIndex`).
#[inline]
pub const fn potion_id_to_icon_index(effect_id: u8) -> Option<u8> {
    match effect_id {
        1 => Some(0),   // Speed
        2 => Some(1),   // Slowness
        3 => Some(2),   // Haste
        4 => Some(3),   // Mining Fatigue
        5 => Some(4),   // Strength
        8 => Some(10),  // Jump Boost
        9 => Some(11),  // Nausea
        10 => Some(7),  // Regeneration
        11 => Some(14), // Resistance
        12 => Some(15), // Fire Resistance
        13 => Some(16), // Water Breathing
        14 => Some(8),  // Invisibility
        15 => Some(13), // Blindness
        16 => Some(12), // Night Vision
        17 => Some(9),  // Hunger
        18 => Some(5),  // Weakness
        19 => Some(6),  // Poison
        20 => Some(17), // Wither
        21 => Some(18), // Health Boost
        22 => Some(18), // Absorption
        _ => None,
    }
}

/// Computes the exact 18×18 `[u0, v0, u1, v1]` UV rectangle in `inventory.png` starting at `(0, 198)`
/// for a vanilla potion `statusIconIndex` (`8` icons per row).
#[inline]
pub const fn potion_effect_icon_uv(icon_index: u8) -> [f32; 4] {
    let col = (icon_index % 8) as u32;
    let row = (icon_index / 8) as u32;
    sprite_uv(col * 18, 198 + row * 18, 18, 18)
}

/// Formats remaining potion duration in 20 Hz ticks as vanilla `MM:SS` (or `"**:**"` when permanent).
pub fn format_potion_duration(duration_ticks: i32) -> String {
    if duration_ticks >= 32767 {
        return "**:**".to_string();
    }
    crate::book_and_tooltips::format_potion_duration(duration_ticks)
}

/// Fits effect cards beside the inventory, reducing their spacing after five
/// effects and hiding them entirely if the margin cannot fit an icon.
pub fn push_inventory_potion_cards(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    gui_left: i32,
    gui_top: i32,
    effects: &[ActiveEffectCard],
) {
    if effects.is_empty() || !is_valid_resolution(res) {
        return;
    }

    let gui_scale = res.scale_factor as f32;
    let card_width = (gui_left - 4).min(120);
    if card_width < 28 {
        return;
    }
    let card_x = gui_left - 4 - card_width;
    let (width, uv) = if card_width < 120 {
        (card_width, sprite_uv(0, 166, 120, 32))
    } else {
        (EFFECT_CARD_WIDTH, UV_EFFECT_CARD_BG)
    };
    let step_y = if effects.len() > 5 {
        132 / ((effects.len() as i32) - 1)
    } else {
        33
    };

    // Finish each card before starting the next. With more than five effects,
    // the following background covers part of the preceding text.
    for (idx, effect) in effects.iter().enumerate() {
        let card_y = gui_top + (idx as i32) * step_y;
        {
            let inv = out.batch_mut(ScreenTexture::GuiInventory);
            push_scaled_textured_rect(
                inv,
                card_x,
                card_y,
                width,
                EFFECT_CARD_HEIGHT,
                uv,
                WHITE,
                gui_scale,
            );
            if let Some(icon_idx) = effect
                .icon_index
                .or_else(|| potion_id_to_icon_index(effect.effect_id))
            {
                push_scaled_textured_rect(
                    inv,
                    card_x + 6,
                    card_y + 7,
                    18,
                    18,
                    potion_effect_icon_uv(icon_idx),
                    WHITE,
                    gui_scale,
                );
            }
        }
        {
            let title = match effect.amplifier {
                0 => effect.name.clone(),
                1 => format!("{} II", effect.name),
                2 => format!("{} III", effect.name),
                3 => format!("{} IV", effect.name),
                _ => effect.name.clone(), // Exact `InventoryEffectRenderer.java:65-71`
            };
            let text_width = (card_width - 32).max(0) as f32;
            let text_scale = |text: &str| gui_scale * (text_width / measure_text(1., text).max(1.)).min(1.);
            push_screen_text(
                out,
                ((card_x + 28) as f32) * gui_scale,
                ((card_y + 6) as f32) * gui_scale,
                text_scale(&title),
                &title,
                WHITE,
                true,
            );
            let duration = format_potion_duration(effect.duration_ticks);
            push_screen_text(
                out,
                ((card_x + 28) as f32) * gui_scale,
                ((card_y + 16) as f32) * gui_scale,
                text_scale(&duration),
                &duration,
                EFFECT_DURATION_COLOR,
                true,
            );
        }
    }
}

/// Builds standalone vanilla 1.8.9 `InventoryEffectRenderer` potion effect card batches
/// positioned to the left of an inventory panel at `(gui_left, gui_top)`.
#[cfg(test)]
fn build_inventory_potion_cards(
    res: ScaledResolution,
    gui_left: i32,
    gui_top: i32,
    effects: &[ActiveEffectCard],
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    push_inventory_potion_cards(&mut out, res, gui_left, gui_top, effects);
    out.prune_empty();
    out
}

/// Borrowed frame snapshot for rendering any [`ActiveScreen`] via [`build_active_screen`].
#[derive(Clone, Debug, Default)]
pub struct ScreenRenderState<'a> {
    pub mouse_x_px: f32,
    pub mouse_y_px: f32,
    pub time_secs: f64,
    pub slots: &'a [SlotItem],
    pub cursor_item: Option<&'a SlotItem>,
    pub chat: Option<&'a ChatInputState>,
    pub pause: PauseMenuState,
}

// Coordinate & Hit-Testing Helpers (Exact 1.8.9 Math)

/// Converts physical display pixel coordinates into vanilla scaled GUI integer coordinates.
#[inline]
pub fn mouse_to_gui(res: ScaledResolution, mouse_x_px: f32, mouse_y_px: f32) -> Option<(i32, i32)> {
    if !is_valid_resolution(res) || !mouse_x_px.is_finite() || !mouse_y_px.is_finite() {
        return None;
    }
    let gui_scale = res.scale_factor as f32;
    Some(((mouse_x_px / gui_scale).floor() as i32, (mouse_y_px / gui_scale).floor() as i32))
}

/// Returns `(gui_left, gui_top)` for the centered 176×166 `GuiInventory` panel.
#[inline]
pub const fn inventory_origin(res: ScaledResolution) -> (i32, i32) {
    centered_origin(res, CONTAINER_WIDTH, INVENTORY_HEIGHT)
}

/// Returns `(x, y)` relative to `(gui_left, gui_top)` for a `ContainerPlayer` slot (`0..45`).
#[cfg(test)]
#[inline]
pub(crate) const fn inventory_slot_pos(slot: usize) -> Option<(i32, i32)> {
    if slot < INVENTORY_SLOT_COUNT {
        Some(INVENTORY_SLOT_POSITIONS[slot])
    } else {
        None
    }
}

/// `GuiContainer.isPointInRegion` expands the half-open hit box by one GUI
/// pixel on every side (GuiContainer.java:485–491).
#[inline]
pub const fn is_point_in_region(
    rect_x: i32,
    rect_y: i32,
    rect_w: i32,
    rect_h: i32,
    rel_x: i32,
    rel_y: i32,
) -> bool {
    rel_x >= rect_x - 1
        && rel_x < rect_x + rect_w + 1
        && rel_y >= rect_y - 1
        && rel_y < rect_y + rect_h + 1
}

/// Like [`inventory_slot_at`] for a panel placed at a custom origin.
pub fn inventory_slot_at_with_origin(
    res: ScaledResolution,
    gui_left: i32,
    gui_top: i32,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<i16> {
    hit_test_slots(
        mouse_to_gui(res, mouse_x_px, mouse_y_px)?,
        (gui_left, gui_top),
        CONTAINER_WIDTH,
        INVENTORY_HEIGHT,
        &INVENTORY_SLOT_POSITIONS,
    )
}

/// Returns the inventory slot, [`OUTSIDE_CONTAINER_SLOT`] for a drop, or
/// `None` for panel padding and invalid display coordinates.
pub fn inventory_slot_at(
    res: ScaledResolution,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<i16> {
    let (gui_left, gui_top) = inventory_origin(res);
    inventory_slot_at_with_origin(res, gui_left, gui_top, mouse_x_px, mouse_y_px)
}

/// Clamps chest row count to vanilla `generic_54.png` bounds (`1..=6`).
#[inline]
pub const fn clamp_chest_rows(rows: u8) -> u8 {
    if rows < 1 {
        1
    } else if rows > 6 {
        6
    } else {
        rows
    }
}

/// Returns `(gui_left, gui_top, y_size)` for a vanilla `GuiChest` with `rows` (`1..=6`).
///
/// Exact `GuiChest.java:20-23`: `ySize = (222 - 108) + rows * 18 = 114 + rows * 18`.
#[inline]
pub const fn chest_layout(res: ScaledResolution, rows: u8) -> (i32, i32, i32) {
    let r = clamp_chest_rows(rows) as i32;
    let y_size = 114 + r * 18;
    let (gui_left, gui_top) = centered_origin(res, CONTAINER_WIDTH, y_size);
    (gui_left, gui_top, y_size)
}

/// Total slot count in `ContainerChest` (`rows * 9 + 36`).
#[inline]
pub const fn chest_slot_count(rows: u8) -> usize {
    (clamp_chest_rows(rows) as usize) * 9 + 36
}

// A chest has only six possible layouts. Drawing and picking use the same
// compile-time table, including the offset of the player inventory.
const fn chest_slots<const N: usize>() -> [(i32, i32); N] {
    let count = N - 36;
    let mut slots = [(0, 0); N];
    let rows = count / 9;
    fill_slot_grid(&mut slots, 0, (8, 18), 9, rows);
    let offset = (rows as i32 - 4) * 18;
    fill_player_slots(&mut slots, count, 8, 103 + offset, 161 + offset);
    slots
}

const fn chest_positions(rows: u8) -> &'static [(i32, i32)] {
    const LAYOUTS: [&[(i32, i32)]; 6] = [
        &chest_slots::<{ chest_slot_count(1) }>(),
        &chest_slots::<{ chest_slot_count(2) }>(),
        &chest_slots::<{ chest_slot_count(3) }>(),
        &chest_slots::<{ chest_slot_count(4) }>(),
        &chest_slots::<{ chest_slot_count(5) }>(),
        &chest_slots::<{ chest_slot_count(6) }>(),
    ];
    LAYOUTS[clamp_chest_rows(rows) as usize - 1]
}

/// Slot coordinates relative to the chest panel, in ContainerChest network order.
pub const fn chest_slot_pos(rows: u8, slot: usize) -> Option<(i32, i32)> {
    let slots = chest_positions(rows);
    if slot < slots.len() { Some(slots[slot]) } else { None }
}

/// Hit-test a chest and the player inventory, using the same drop and padding
/// rules as [`inventory_slot_at`].
pub fn chest_slot_at(
    res: ScaledResolution,
    rows: u8,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<i16> {
    let (left, top, height) = chest_layout(res, rows);
    hit_test_slots(
        mouse_to_gui(res, mouse_x_px, mouse_y_px)?,
        (left, top),
        CONTAINER_WIDTH,
        height,
        chest_positions(rows),
    )
}

/// The first and last pause buttons span 116 GUI pixels, including the middle gap.
/// Use the same centered origin for drawing and hit testing.
#[inline]
pub const fn pause_button_rect(res: ScaledResolution, action: PauseAction) -> (i32, i32, i32, i32) {
    let gui_center_x = (res.scaled_width as i32) / 2;
    let base_y = (res.scaled_height as i32) / 2 - 58;
    match action {
        PauseAction::BackToGame => (gui_center_x - 100, base_y, BUTTON_WIDTH, BUTTON_HEIGHT),
        PauseAction::Achievements => (gui_center_x - 100, base_y + 24, 98, BUTTON_HEIGHT),
        PauseAction::Statistics => (gui_center_x + 2, base_y + 24, 98, BUTTON_HEIGHT),
        PauseAction::Options => (gui_center_x - 100, base_y + 72, 98, BUTTON_HEIGHT),
        PauseAction::OpenToLan => (gui_center_x + 2, base_y + 72, 98, BUTTON_HEIGHT),
        PauseAction::Disconnect => (gui_center_x - 100, base_y + 96, BUTTON_WIDTH, BUTTON_HEIGHT),
    }
}

/// Layout for a live session. Non-session screens retain the original 1.8.9 geometry.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PauseLayout {
    #[default]
    Standard,
    Compact,
    PrivateStandard,
    PrivateCompact,
}

impl PauseLayout {
    pub fn private_mode(self) -> bool {
        matches!(self, Self::PrivateCompact | Self::PrivateStandard)
    }

    pub fn rect(self, res:ScaledResolution, action:PauseAction)->(i32,i32,i32,i32) {
        let (x,mut y,w,h)=pause_button_rect(res,action);
        if matches!(self,Self::Compact | Self::PrivateCompact) {
            y+=if matches!(action, PauseAction::BackToGame|PauseAction::Achievements|PauseAction::Statistics) {12}else{-12};
        }
        (x,y,w,h)
    }
    pub fn at(self,res:ScaledResolution,mx:f32,my:f32)->Option<PauseAction>{
        let (x,y)=mouse_to_gui(res,mx,my)?;
        PAUSE_ACTIONS.into_iter().find(|&action|{
            let (bx,by,w,h)=self.rect(res,action);
            (bx..bx+w).contains(&x) && (by..by+h).contains(&y)
        })
    }
}

const PAUSE_ACTIONS: [PauseAction; 6] = [
    PauseAction::BackToGame,
    PauseAction::Achievements,
    PauseAction::Statistics,
    PauseAction::Options,
    PauseAction::OpenToLan,
    PauseAction::Disconnect,
];

/// Hit-tests the vanilla 1.8.9 `GuiIngameMenu` buttons at display pixel `(mouse_x_px, mouse_y_px)`.
pub fn pause_button_at(
    res: ScaledResolution,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<PauseAction> {
    PauseLayout::Standard.at(res,mouse_x_px,mouse_y_px)
}

/// Hit-tests enabled vanilla 1.8.9 `GuiIngameMenu` buttons (matching `GuiButton.mousePressed`).
#[cfg(test)]
fn pause_button_at_for_state(
    res: ScaledResolution,
    state: &PauseMenuState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<PauseAction> {
    pause_button_at(res, mouse_x_px, mouse_y_px).filter(|&action| state.is_button_enabled(action))
}

// Screen Geometry Builders

/// Builds ordered [`ScreenDrawBatches`] for whichever [`ActiveScreen`] is open.
///
/// Returns an empty [`ScreenDrawBatches`] when `screen` is [`ActiveScreen::None`].
pub fn build_active_screen(
    res: ScaledResolution,
    screen: &ActiveScreen,
    state: &ScreenRenderState<'_>,
) -> ScreenDrawBatches {
    match screen {
        ActiveScreen::None => ScreenDrawBatches::new(),
        ActiveScreen::Inventory => build_inventory_screen(
            res,
            state.slots,
            state.cursor_item,
            state.mouse_x_px,
            state.mouse_y_px,
        ),
        ActiveScreen::Chest { title, rows } => build_chest_screen(
            res,
            title,
            *rows,
            state.slots,
            state.cursor_item,
            state.mouse_x_px,
            state.mouse_y_px,
        ),
        ActiveScreen::ChatInput => {
            let default_chat = ChatInputState::default();
            let chat = state.chat.unwrap_or(&default_chat);
            build_chat_screen(res, chat, state.time_secs)
        }
        ActiveScreen::PauseMenu => {
            build_pause_screen(res, &state.pause, state.mouse_x_px, state.mouse_y_px)
        }
    }
}

/// Player inventory with the default hover tooltip.
pub fn build_inventory_screen(
    res: ScaledResolution,
    slots: &[SlotItem],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    build_inventory_screen_ex(res, slots, cursor_item, mouse_x_px, mouse_y_px, true)
}

/// Disable the hover tooltip when a separate `F3+H` pass draws it.
pub fn build_inventory_screen_ex(
    res: ScaledResolution,
    slots: &[SlotItem],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
    draw_hover_tooltip: bool,
) -> ScreenDrawBatches {
    let (mut out, hovered) = inventory_contents(res, slots, mouse_x_px, mouse_y_px, &[], None);
    draw_cursor_and_slot_tooltip(
        &mut out, res, slots, hovered.filter(|_| draw_hover_tooltip), cursor_item, mouse_x_px, mouse_y_px,
    );
    out.prune_empty();
    out
}

/// The second batch draws the cursor or tooltip above the 3D player model.
/// Empty armor icons use helmet-to-boots order, matching slots 5 through 8.
#[allow(clippy::too_many_arguments)]
pub fn build_inventory_screen_full(
    res: ScaledResolution,
    slots: &[SlotItem],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
    draw_hover_tooltip: bool,
    effects: &[ActiveEffectCard],
    empty_armor_uvs: Option<[[f32; 4]; 4]>,
) -> (ScreenDrawBatches, Option<ScreenDrawBatches>) {
    let (mut out, hovered) = inventory_contents(res, slots, mouse_x_px, mouse_y_px, effects, empty_armor_uvs);
    out.prune_empty();

    // In the 3D view, unnamed items use only their lore. The regular inventory
    // uses the numeric ID as a fallback title.
    let mut post_doll = ScreenDrawBatches::new();
    let lines = hovered
        .filter(|_| draw_hover_tooltip && cursor_item.is_none_or(SlotItem::is_empty))
        .and_then(|idx| slots.get(idx))
        .filter(|item| !item.is_empty())
        .map(|item| {
            std::iter::once(&item.display_name)
                .filter(|name| !name.is_empty())
                .chain(&item.lore)
                .cloned()
                .collect::<Vec<_>>()
        });
    draw_cursor_and_tooltip(
        &mut post_doll, res, cursor_item, lines.as_deref().filter(|lines| !lines.is_empty()),
        mouse_to_gui(res, mouse_x_px, mouse_y_px),
    );
    post_doll.prune_empty();
    (out, (!post_doll.batches.is_empty()).then_some(post_doll))
}

fn inventory_contents(
    res: ScaledResolution,
    slots: &[SlotItem],
    mouse_x_px: f32,
    mouse_y_px: f32,
    effects: &[ActiveEffectCard],
    empty_armor_uvs: Option<[[f32; 4]; 4]>,
) -> (ScreenDrawBatches, Option<usize>) {
    let mut out = ScreenDrawBatches::new();
    if !is_valid_resolution(res) {
        return (out, None);
    }

    let gui_scale = res.scale_factor as f32;
    let (gui_left, gui_top) = inventory_origin(res);

    push_screen_backdrop(&mut out, res);

    push_scaled_textured_rect(
        out.batch_mut(ScreenTexture::GuiInventory),
        gui_left,
        gui_top,
        CONTAINER_WIDTH,
        INVENTORY_HEIGHT,
        UV_INVENTORY_BG,
        WHITE,
        gui_scale,
    );

    // Effect cards and empty armor icons belong behind the slot contents.
    push_inventory_potion_cards(&mut out, res, gui_left, gui_top, effects);
    let armor_positions = [
        INVENTORY_SLOT_POSITIONS[5],
        INVENTORY_SLOT_POSITIONS[6],
        INVENTORY_SLOT_POSITIONS[7],
        INVENTORY_SLOT_POSITIONS[8],
    ];
    push_empty_armor_icons(
        &mut out,
        gui_left,
        gui_top,
        &armor_positions,
        slots,
        empty_armor_uvs,
        gui_scale,
    );

    let hovered = inventory_slot_at_with_origin(res, gui_left, gui_top, mouse_x_px, mouse_y_px)
        .and_then(|slot| usize::try_from(slot).ok());
    let label = crate::i18n_bridge::tr("container.crafting", "Crafting");
    draw_slots_and_labels(
        &mut out, gui_left, gui_top, &INVENTORY_SLOT_POSITIONS, slots, hovered,
        &[(label.as_ref(), 86, 16)], gui_scale,
    );
    (out, hovered)
}

pub use crate::components::items::draw_single_item_with_glint;

/// Chest and player inventory with the default hover tooltip.
pub fn build_chest_screen(
    res: ScaledResolution,
    title: &str,
    rows: u8,
    slots: &[SlotItem],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    build_chest_screen_ex(res, title, rows, slots, cursor_item, mouse_x_px, mouse_y_px, true)
}

/// Disable the hover tooltip when a separate `F3+H` pass draws it.
#[allow(clippy::too_many_arguments)]
pub fn build_chest_screen_ex(
    res: ScaledResolution,
    title: &str,
    rows: u8,
    slots: &[SlotItem],
    cursor_item: Option<&SlotItem>,
    mouse_x_px: f32,
    mouse_y_px: f32,
    draw_hover_tooltip: bool,
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    if !is_valid_resolution(res) {
        return out;
    }

    let gui_scale = res.scale_factor as f32;
    let r = clamp_chest_rows(rows);
    let (gui_left, gui_top, y_size) = chest_layout(res, r);
    let top_h = (r as i32) * 18 + 17;

    push_screen_backdrop(&mut out, res);

    // The top grows with the row count. The player inventory uses a fixed slice.
    let panel = out.batch_mut(ScreenTexture::GuiGeneric54);
    push_scaled_textured_rect(
        panel,
        gui_left,
        gui_top,
        CONTAINER_WIDTH,
        top_h,
        sprite_uv(0, 0, CONTAINER_WIDTH as u32, top_h as u32),
        WHITE,
        gui_scale,
    );
    push_scaled_textured_rect(
        panel,
        gui_left,
        gui_top + top_h,
        CONTAINER_WIDTH,
        96,
        UV_GENERIC_54_BOTTOM,
        WHITE,
        gui_scale,
    );

    let positions = chest_positions(r);
    let hovered_slot = mouse_to_gui(res, mouse_x_px, mouse_y_px)
        .and_then(|mouse| hit_test_slots(mouse, (gui_left, gui_top), CONTAINER_WIDTH, y_size, positions))
        .and_then(|slot| usize::try_from(slot).ok());

    let chest_title = crate::extra_containers_ui::resolve_container_title(
        title,
        "container.chest",
        "Chest",
    );
    let inv_label = crate::i18n_bridge::tr("container.inventory", "Inventory");
    draw_container_slots_and_overlays(
        &mut out,
        res,
        gui_left,
        gui_top,
        positions,
        slots,
        hovered_slot,
        &[
            (chest_title.as_ref(), 8, 6),
            (inv_label.as_ref(), 8, y_size - 96 + 2),
        ],
        cursor_item,
        mouse_x_px,
        mouse_y_px,
        draw_hover_tooltip,
    );

    out.prune_empty();
    out
}

/// Chat input bar with horizontal scrolling and selection.
pub fn build_chat_screen(
    res: ScaledResolution,
    chat: &ChatInputState,
    time_secs: f64,
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    if !is_valid_resolution(res) {
        return out;
    }

    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    let gui_scale = res.scale_factor as f32;

    let bar_w = (gui_width - 4).max(1) as f32;
    out.batch_mut(ScreenTexture::Solid).push_rect(
        2.0 * gui_scale,
        ((gui_height - 14) as f32) * gui_scale,
        bar_w * gui_scale,
        12.0 * gui_scale,
        CHAT_INPUT_BG_COLOR,
    );

    // Use character offsets for scrolling and byte offsets for UTF-8 slicing.
    let text_x = 4.0 * gui_scale;
    let text_y = ((gui_height - 12) as f32) * gui_scale;
    let char_count = chat.text.chars().count();
    let clamped_cursor = chat.cursor.min(char_count);
    let (scroll_char,vis_end_char)=chat.visible_chars(res);
    let vis_start_byte=char_to_byte_idx(&chat.text,scroll_char);
    if let Some((a,b))=chat.selection() {
        let start=a.max(scroll_char);
        let end=b.min(vis_end_char);
        if start<end {
            let at=|i|text_x+crate::quad::measure_unicode_text(gui_scale,
                &chat.text[vis_start_byte..char_to_byte_idx(&chat.text,i)]);
            out.batch_mut(ScreenTexture::Solid).push_rect(at(start),text_y-gui_scale,
                at(end)-at(start),10.*gui_scale,[0.39,0.34,0.94,0.76]);
        }
    }
    let vis_end_byte = char_to_byte_idx(&chat.text, vis_end_char);
    let visible_slice = &chat.text[vis_start_byte..vis_end_byte];

    if !visible_slice.is_empty() {
        push_screen_text(
            &mut out,
            text_x,
            text_y,
            gui_scale,
            visible_slice,
            BUTTON_TEXT_NORMAL,
            true,
        );
    }

    // Use an underscore at the end of the line until the input reaches its limit.
    let blink_on = if time_secs.is_finite() {
        ((time_secs.abs() / 0.3) as u64).is_multiple_of(2)
    } else {
        true
    };
    if blink_on {
        let prefix_end = char_to_byte_idx(&chat.text, clamped_cursor);
        let prefix_w = crate::quad::measure_unicode_text(gui_scale, &chat.text[vis_start_byte..prefix_end]);
        let use_vertical_bar = chat.selection().is_some() || clamped_cursor < char_count || char_count >= CHAT_MAX_LEN;
        if !use_vertical_bar {
            out.batch_mut(ScreenTexture::FontAscii).push_text(
                text_x + prefix_w,
                text_y,
                gui_scale,
                "_",
                BUTTON_TEXT_NORMAL,
                true,
            );
        } else {
            out.batch_mut(ScreenTexture::Solid).push_rect(
                text_x + prefix_w - 1.0 * gui_scale,
                ((gui_height - 13) as f32) * gui_scale,
                1.0 * gui_scale,
                11.0 * gui_scale,
                CHAT_CURSOR_BAR_COLOR,
            );
        }
    }

    out.prune_empty();
    out
}

/// Builds the centered pause menu.
pub fn build_pause_screen(
    res: ScaledResolution,
    state: &PauseMenuState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    build_styled_pause_screen(res, state, mouse_x_px, mouse_y_px, None)
}

pub fn build_styled_pause_screen(
    res: ScaledResolution,
    state: &PauseMenuState,
    mouse_x_px: f32,
    mouse_y_px: f32,
    style: Option<crate::options_view::ButtonStyle>,
) -> ScreenDrawBatches {
    build_session_pause_screen(res,state,mouse_x_px,mouse_y_px,style,PauseLayout::Standard)
}

pub fn build_session_pause_screen(
    res: ScaledResolution, state:&PauseMenuState, mouse_x_px:f32, mouse_y_px:f32,
    style:Option<crate::options_view::ButtonStyle>, layout:PauseLayout,
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    if !is_valid_resolution(res) {
        return out;
    }

    let gui_width = res.scaled_width as i32;
    let gui_scale = res.scale_factor as f32;
    let hovered = layout.at(res, mouse_x_px, mouse_y_px);
    let rect=|action|layout.rect(res,action);
    push_screen_backdrop(&mut out, res);

    if let Some(s) = style.filter(|s| s.modern && s.glass) {
        let (x,top,w,_) = rect(PauseAction::BackToGame);
        let (_,bottom,_,bh) = rect(PauseAction::Disconnect);
        let d = out.batch_mut(ScreenTexture::Solid);
        crate::options_view::glass_sheet(d, [x-12,top-44,w+24,bottom+bh-top+56].map(|v|v as f32*gui_scale),gui_scale,s.accent);
        let (_,ay,_,ah) = rect(PauseAction::Achievements);
        let gap = rect(PauseAction::Options).1 - ay - ah;
        if gap > 12 {
            crate::overlay_ui::frost::glint(d,x as f32*gui_scale,(ay+ah+gap/2) as f32*gui_scale,
                w as f32*gui_scale,gui_scale,[1.,1.,1.,0.17]);
        }
    }
    let widgets = out.batch_mut(ScreenTexture::GuiWidgets);
    for action in PAUSE_ACTIONS {
        let (bx, by, bw, bh) = rect(action);
        let enabled = state.is_button_enabled(action);
        let hot = hovered==Some(action);
        if let Some(style) = style {
            let bounds = [bx, by, bw, bh].map(|v| v as f32 * gui_scale);
            let hover = f32::from(enabled && hot);
            crate::options_view::custom_button(widgets, bounds, gui_scale, style, hover, !enabled, None);
            continue;
        }
        let uv = if !enabled {
            UV_BUTTON_DISABLED
        } else if hot {
            UV_BUTTON_HOVERED
        } else {
            UV_BUTTON_NORMAL
        };
        push_vanilla_button_bg(widgets, bx, by, bw, bh, uv, gui_scale);
    }

    let top = layout.rect(res, PauseAction::BackToGame).1;
    let modern = style.filter(|s|s.modern && crate::options_view::modern_text_active());
    if let Some(s) = modern && layout.private_mode() {
        let (left,_,width,_) = rect(PauseAction::BackToGame);
        crate::modern_font::private_mark(out.batch_mut(ScreenTexture::Solid),
            [(left+width/2) as f32*gui_scale,(top-20) as f32*gui_scale],16.*gui_scale,s.accent);
    } else if let Some(s)=modern {
        // Center the entire lockup on the actual button bounds, including odd GUI widths.
        let (uv,h)=crate::modern_font::logo_at_height(18.*gui_scale);
        let width=5.*h;
        let (left,_,bw,_)=layout.rect(res,PauseAction::BackToGame);
        let center=(left as f32 + bw as f32*0.5)*gui_scale;
        let side=(1.34*h).round();
        let gap=(0.16*h).round();
        let wing_x=(center-(side+gap+width)*0.5).round();
        let x=wing_x+side+gap;
        let y=(top as f32*gui_scale-11.*gui_scale-h).round();
        let wing_y=(y+(h-side)*0.5).round();
        let mark=out.batch_mut(ScreenTexture::DynamicUiIcon(crate::modern_font::PINNED_MODERN_FONT_ATLAS_KEY));
        mark.push_textured_rect(wing_x,wing_y,side,side,crate::modern_font::wing_uv(),WHITE);
        mark.push_textured_rect(x,y+gui_scale,width,h,uv,[0.015,0.015,0.025,0.5]);
        let start=mark.vertices.len();
        mark.push_textured_rect(x,y,width,h,uv,WHITE);
        for v in &mut mark.vertices[start..] {
            let t=((v.pos[0]-x)/width).clamp(0.,1.);
            for (dst,tint) in v.color[..3].iter_mut().zip(s.accent){*dst+=(tint-*dst)*t;}
        }
    } else {
        let title=crate::i18n_bridge::tr("menu.game","Game menu");
        crate::components::text::push_centered_title_screen(&mut out,gui_width,top-22,&title,gui_scale);
    }

    let back_label = crate::i18n_bridge::tr("menu.returnToGame", "Back to Game");
    let ach_label = crate::i18n_bridge::tr("gui.achievements", "Achievements");
    let stats_label = crate::i18n_bridge::tr("gui.stats", "Statistics");
    let opts_label = crate::i18n_bridge::tr("menu.options", "Options...");
    let lan_label = crate::i18n_bridge::tr("menu.shareToLan", "Open to LAN");
    let disconnect_label = if state.is_singleplayer {
        crate::i18n_bridge::tr("menu.returnToMenu", "Save and Quit to Title")
    } else {
        crate::i18n_bridge::tr("menu.disconnect", "Disconnect")
    };
    for (action, label) in [
        (PauseAction::BackToGame, back_label.as_ref()),
        (PauseAction::Achievements, ach_label.as_ref()),
        (PauseAction::Statistics, stats_label.as_ref()),
        (PauseAction::Options, opts_label.as_ref()),
        (PauseAction::OpenToLan, lan_label.as_ref()),
        (PauseAction::Disconnect, disconnect_label.as_ref()),
    ] {
        let (bx, by, bw, bh) = rect(action);
        let hot=hovered==Some(action);
        let enabled=state.is_button_enabled(action);
        let dark = style.is_some_and(|style| style.dark_text());
        let text_color = if dark {
            [0.055, 0.06, 0.09, if enabled { 1. } else { 0.60 }]
        } else if !enabled {
            BUTTON_TEXT_DISABLED
        } else if style.is_some_and(|s| s.modern) {
            WHITE
        } else if hot {
            BUTTON_TEXT_HOVERED
        } else {
            BUTTON_TEXT_NORMAL
        };
        let decorated = modern.is_some() && bw==BUTTON_WIDTH;
        if let Some(s)=modern.filter(|_|decorated) {
            use crate::modern_font::{Symbol,PINNED_MODERN_FONT_ATLAS_KEY};
            let symbol=match action {
                PauseAction::BackToGame=>Symbol::Back,
                _=>Symbol::Close,
            };
            let size=11.*gui_scale;
            let mut ink=if s.dark_text(){text_color}else{s.accent};
            ink[3]=if hot {1.}else{0.84};
            out.batch_mut(ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY)).push_textured_rect(
                (bx as f32+8.)*gui_scale,(by as f32+4.5)*gui_scale,size,size,symbol.at_size(size),ink);
        }
        if decorated && action==PauseAction::BackToGame {
            let shortcut="Esc";
            let key=[bx+bw-28,by+4,21,12];
            let mut rim=text_color;
            rim[3]=0.28;
            let batch=out.batch_mut(ScreenTexture::Solid);
            let [x,y,w,h]=key.map(|v|v as f32*gui_scale);
            batch.push_rounded_rect(x,y,w,h,3.*gui_scale,[0.,0.,0.,0.09]);
            batch.push_rounded_border(x,y,w,h,3.*gui_scale,false,rim);
            if !crate::options_view::push_modern_label(&mut out,key,gui_scale,shortcut,text_color) {
                push_screen_text(&mut out,x+4.*gui_scale,y+2.*gui_scale,gui_scale,shortcut,text_color,!dark);
            }
        }
        let label=if modern.is_some(){label.trim_end_matches("...").trim_end_matches('…')}else{label};
        let inset=if decorated {30}else{0};
        if crate::options_view::push_modern_label(&mut out, [bx+inset, by, bw-2*inset, bh], gui_scale, label, text_color) {
            continue;
        }
        let label_w = crate::quad::measure_unicode_text(1.0, label);
        let lx = ((bx as f32) + ((bw as f32) - label_w) * 0.5) * gui_scale;
        let ly = ((by + (bh - 8) / 2) as f32) * gui_scale;
        push_screen_text(&mut out, lx, ly, gui_scale, label, text_color, !dark);
    }

    out.prune_empty();
    out
}

/// Renders mixed ASCII + multi-page Unicode BMP (`U+0000..=U+FFFF`) text with full vanilla `§`
/// formatting and `force_unicode_font()` support into [`ScreenDrawBatches`], automatically routing:
/// - CP437 glyphs (when `!force_unicode_font()`) -> [`ScreenTexture::FontAscii`] (`font/ascii.png`)
/// - Cyrillic (`U+0400..=U+04FF`) -> [`ScreenTexture::FontUnicode04`] (`font/unicode_page_04.png`)
/// - All other Unicode BMP pages -> [`ScreenTexture::FontUnicodePage`] (`font/unicode_page_XX.png`)
/// - Underline (`§n`) & strikethrough (`§m`) bars -> [`ScreenTexture::Solid`]
///
/// Returns the total horizontal advance width in pixels (matching [`crate::quad::measure_unicode_text`]).
pub fn push_screen_text(
    batches: &mut ScreenDrawBatches,
    x: f32,
    y: f32,
    scale: f32,
    text: &str,
    color: [f32; 4],
    shadow: bool,
) -> f32 {
    if text.is_empty() || !x.is_finite() || !y.is_finite() || !scale.is_finite() || scale <= 0.0 {
        return 0.0;
    }
    let mut ascii = UiDrawList::new();
    let mut unicode_pages = std::collections::BTreeMap::new();
    let mut solid = UiDrawList::new();
    let width = crate::quad::push_unicode_text_paged(
        &mut ascii,
        &mut unicode_pages,
        Some(&mut solid),
        x,
        y,
        scale,
        text,
        color,
        shadow,
    );
    batches.push(ScreenTexture::FontAscii, ascii);
    for (page, list) in unicode_pages {
        batches.push(ScreenTexture::for_unicode_page(page), list);
    }
    batches.push(ScreenTexture::Solid, solid);
    width
}

#[derive(Clone, Copy, Default, Debug)]
pub struct TooltipScroll {
    key: u64,
    offset: usize,
    pub active: bool,
}

thread_local! {
    static TOOLTIP: std::cell::Cell<Option<(TooltipScroll, i32)>> = const { std::cell::Cell::new(None) };
}

/// Only the current inventory build receives the wheel delta, including nested container renderers.
pub fn with_tooltip_scroll<R>(mut state: TooltipScroll, wheel: i32, build: impl FnOnce() -> R) -> (R, TooltipScroll) {
    state.active = false;
    let previous = TOOLTIP.replace(Some((state, wheel)));
    let result = build();
    let (state, _) = TOOLTIP.replace(previous).unwrap();
    (result, if state.active { state } else { TooltipScroll::default() })
}

fn tooltip_page(lines: &[String], height: i32, pin: bool) -> std::borrow::Cow<'_, [String]> {
    use std::hash::{Hash, Hasher};
    let limit = ((height - 16) / 10).max(1) as usize;
    if lines.len() <= limit { return lines.into(); }
    let Some((mut state, wheel)) = TOOLTIP.get() else { return lines.into() };
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    lines.hash(&mut hash);
    if state.key != hash.finish() {
        state.key = hash.finish();
        state.offset = 0;
    }
    state.active = true;
    state.offset = state.offset.saturating_add_signed(-(wheel as isize)).min(lines.len() - limit);
    TOOLTIP.set(Some((state, 0)));
    if pin && state.offset > 0 && limit > 1 {
        let mut page = Vec::with_capacity(limit);
        page.push(lines[0].clone());
        page.extend_from_slice(&lines[state.offset + 1..state.offset + limit]);
        return page.into();
    }
    (&lines[state.offset..state.offset + limit]).into()
}


/// Renders the exact vanilla 1.8.9 purple-bordered hover tooltip (`GuiScreen.drawHoveringText`).
///
/// Uses `#100010F0` notched background and `#5000FF80` -> `#28007F80` vertical gradient border.
pub fn push_vanilla_tooltip(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    lines: &[String],
    mouse_gui_x: i32,
    mouse_gui_y: i32,
) {
    draw_tooltip(out, res, lines, mouse_gui_x, mouse_gui_y, false);
}

pub fn push_item_tooltip(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    lines: &[String],
    mouse_gui_x: i32,
    mouse_gui_y: i32,
) {
    draw_tooltip(out, res, lines, mouse_gui_x, mouse_gui_y, true);
}

fn draw_tooltip(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    lines: &[String],
    mouse_gui_x: i32,
    mouse_gui_y: i32,
    item: bool,
) {
    if lines.is_empty() || res.scale_factor == 0 {
        return;
    }

    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    let gui_scale = res.scale_factor as f32;

    // Keep the entire notch and shadow on screen, using the active pack's glyph widths.
    let available = (gui_width - mouse_gui_x - 17).max(mouse_gui_x - 21).max(16);
    let wrapped;
    let lines = if item && lines.iter().any(|s| s.contains('\n') ||
        crate::quad::measure_unicode_text(1.0, s) > available as f32) {
        wrapped = lines.iter().flat_map(|s|
            crate::tab_and_overlays::wrap_formatted_lines(s, available)
        ).collect::<Vec<_>>();
        wrapped.as_slice()
    } else { lines };
    let total = lines.len();
    let page = tooltip_page(lines, gui_height, item);
    // Keep the side and width fixed while scrolling, even on pages with shorter lore.
    let mut max_w = 0i32;
    for line in if item { lines } else { page.as_ref() } {
        max_w = max_w.max(crate::quad::measure_unicode_text(1.0, line).ceil() as i32);
    }

    let lines = page;
    let mut tx = mouse_gui_x + 12;
    let mut ty = mouse_gui_y - 12;
    let mut box_h = 8i32;
    if lines.len() > 1 {
        box_h += 2 + ((lines.len() as i32) - 1) * 10;
    }

    // Exact GuiScreen.java:144-150 screen clamping + top/left safety floor
    if tx + max_w > gui_width - if item { 5 } else { 0 } {
        tx -= 28 + max_w;
    }
    if ty + box_h + 6 > gui_height {
        ty = gui_height - box_h - 6;
    }
    if tx < 4 {
        tx = 4;
    }
    if ty < 4 {
        ty = 4;
    }

    // Background (`#100010F0`): 5 notched quads matching GuiScreen.java:155-159
    let solid = out.batch_mut(ScreenTexture::Solid);
    push_scaled_rect(solid, tx - 3, ty - 4, max_w + 6, 1, TOOLTIP_BG_COLOR, gui_scale);
    push_scaled_rect(solid, tx - 3, ty + box_h + 3, max_w + 6, 1, TOOLTIP_BG_COLOR, gui_scale);
    push_scaled_rect(solid, tx - 3, ty - 3, max_w + 6, box_h + 6, TOOLTIP_BG_COLOR, gui_scale);
    push_scaled_rect(solid, tx - 4, ty - 3, 1, box_h + 6, TOOLTIP_BG_COLOR, gui_scale);
    push_scaled_rect(solid, tx + max_w + 3, ty - 3, 1, box_h + 6, TOOLTIP_BG_COLOR, gui_scale);

    // Purple vertical gradient border (`#5000FF80` -> `#28007F80`): GuiScreen.java:160-165
    push_scaled_gradient_rect(
        solid,
        tx - 3,
        ty - 2,
        1,
        box_h + 4,
        TOOLTIP_BORDER_TOP_COLOR,
        TOOLTIP_BORDER_BOTTOM_COLOR,
        gui_scale,
    );
    push_scaled_gradient_rect(
        solid,
        tx + max_w + 2,
        ty - 2,
        1,
        box_h + 4,
        TOOLTIP_BORDER_TOP_COLOR,
        TOOLTIP_BORDER_BOTTOM_COLOR,
        gui_scale,
    );
    push_scaled_rect(solid, tx - 3, ty - 3, max_w + 6, 1, TOOLTIP_BORDER_TOP_COLOR, gui_scale);
    push_scaled_rect(
        solid,
        tx - 3,
        ty + box_h + 2,
        max_w + 6,
        1,
        TOOLTIP_BORDER_BOTTOM_COLOR,
        gui_scale,
    );

    if item && total > lines.len() {
        let offset = TOOLTIP.get().map_or(0, |(s, _)| s.offset);
        let thumb = (box_h * lines.len() as i32 / total as i32).max(3);
        let y = ty + (box_h - thumb) * offset as i32 / (total - lines.len()) as i32;
        push_scaled_rect(solid, tx + max_w + 2, y, 1, thumb, [0.62, 0.44, 1.0, 0.86], gui_scale);
    }

    // Tooltip text lines with vanilla drop shadow & full Unicode/Cyrillic support: GuiScreen.java:167-175
    // Vanilla `drawHoveringText` passes `-1` (`WHITE`) for ALL lines (lore gray comes from `§7`/`§5` codes).
    let mut line_y = ty;
    for (idx, line) in lines.iter().enumerate() {
        push_screen_text(out, (tx as f32) * gui_scale, (line_y as f32) * gui_scale, gui_scale, line, WHITE, true);
        if idx == 0 {
            line_y += 2;
        }
        line_y += 10;
    }
}

// Internal Helpers

/// Draws crisp `16×16` vanilla `empty_armor_slot_*` (`helmet`, `chestplate`, `leggings`, `boots`)
/// icons from [`ScreenTexture::ItemAtlas`] into empty armor slots `5..=8` with `WHITE` color.
///
/// When `empty_armor_uvs` is `None`, draws nothing (zero fake procedural gray rectangles).
pub fn push_empty_armor_icons(
    out: &mut ScreenDrawBatches,
    gui_left: i32,
    gui_top: i32,
    armor_slot_positions: &[(i32, i32); 4],
    slots: &[SlotItem],
    empty_armor_uvs: Option<[[f32; 4]; 4]>,
    gui_scale: f32,
) {
    let Some(uvs) = empty_armor_uvs else {
        return;
    };
    let mut any_empty = false;
    for slot_idx in 5..=8 {
        if slots.get(slot_idx).is_none_or(SlotItem::is_empty) {
            any_empty = true;
            break;
        }
    }
    if !any_empty {
        return;
    }

    let atlas = out.batch_mut(ScreenTexture::ItemAtlas);
    for (armor_idx, &(sx, sy)) in armor_slot_positions.iter().enumerate() {
        let slot_idx = 5 + armor_idx;
        if slots.get(slot_idx).is_none_or(SlotItem::is_empty) {
            push_scaled_textured_rect(
                atlas,
                gui_left + sx,
                gui_top + sy,
                16,
                16,
                uvs[armor_idx],
                WHITE,
                gui_scale,
            );
        }
    }
}

/// Draws a 13-pixel indicator for remaining durability in `0.0..=1.0`.
pub fn push_item_durability_bar(
    list: &mut UiDrawList,
    gx: i32,
    gy: i32,
    durability_frac: f32,
    gui_scale: f32,
) {
    if !durability_frac.is_finite() {
        return;
    }
    let frac = durability_frac.clamp(0.0, 1.0);
    let bar_w = (frac * 13.0).round().clamp(0.0, 13.0) as i32;
    let i = (frac * 255.0).round().clamp(0.0, 255.0) as i32;
    let red = 255 - i;

    // 13×2 solid black background
    push_scaled_rect(list, gx + 2, gy + 13, 13, 2, [0.0, 0.0, 0.0, 1.0], gui_scale);
    // 12×1 dark recessed trough: rgb((255 - i) / 4, 64, 0)
    push_scaled_rect(
        list,
        gx + 2,
        gy + 13,
        12,
        1,
        [(red / 4) as f32 / 255.0, 64.0 / 255.0, 0.0, 1.0],
        gui_scale,
    );
    // Colored durability fill: rgb(255 - i, i, 0)
    if bar_w > 0 {
        push_scaled_rect(
            list,
            gx + 2,
            gy + 13,
            bar_w,
            1,
            [red as f32 / 255.0, i as f32 / 255.0, 0.0, 1.0],
            gui_scale,
        );
    }
}

/// Single items have no count unless drag splitting supplies a label override.
pub(crate) fn push_item_count(item: &SlotItem, gx: i32, gy: i32, gui_scale: f32, font: &mut UiDrawList) {
    let owned;
    let text: &str = if let Some(override_text) = item.count_override.as_deref() {
        override_text
    } else if item.count != 1 {
        owned = item.count.to_string();
        &owned
    } else {
        return;
    };
    let tw = measure_text(1.0, text);
    let tx = ((gx + 17) as f32 - tw) * gui_scale;
    let ty = ((gy + 9) as f32) * gui_scale;
    font.push_text(tx, ty, gui_scale, text, WHITE, true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_hud::calc_gui_scale;

    fn quad_uvs(list: &UiDrawList, quad_idx: usize) -> [f32; 4] {
        let base = quad_idx * 4;
        [
            list.vertices[base].uv[0],
            list.vertices[base].uv[1],
            list.vertices[base + 2].uv[0],
            list.vertices[base + 2].uv[1],
        ]
    }

    #[test]
    fn centered_pause_menu_layout_and_button_ids() {
        let res = calc_gui_scale(1280, 720, 0); // scale 3, 427x240
        let gui_width = res.scaled_width as i32; // 427
        let gui_height = res.scaled_height as i32; // 240
        let gui_scale = res.scale_factor as f32;

        // Verify exact vanilla 1.8.9 GuiIngameMenu.java button IDs and rectangles
        assert_eq!(PauseAction::BackToGame.button_id(), 4);
        assert_eq!(PauseAction::Achievements.button_id(), 5);
        assert_eq!(PauseAction::Statistics.button_id(), 6);
        assert_eq!(PauseAction::Options.button_id(), 0);
        assert_eq!(PauseAction::OpenToLan.button_id(), 7);
        assert_eq!(PauseAction::Disconnect.button_id(), 1);

        assert_eq!(
            pause_button_rect(res, PauseAction::BackToGame),
            (gui_width / 2 - 100, gui_height / 2 - 58, 200, 20)
        );
        assert_eq!(
            pause_button_rect(res, PauseAction::Achievements),
            (gui_width / 2 - 100, gui_height / 2 - 34, 98, 20)
        );
        assert_eq!(
            pause_button_rect(res, PauseAction::Statistics),
            (gui_width / 2 + 2, gui_height / 2 - 34, 98, 20)
        );
        assert_eq!(
            pause_button_rect(res, PauseAction::Options),
            (gui_width / 2 - 100, gui_height / 2 + 14, 98, 20)
        );
        assert_eq!(
            pause_button_rect(res, PauseAction::OpenToLan),
            (gui_width / 2 + 2, gui_height / 2 + 14, 98, 20)
        );
        assert_eq!(
            pause_button_rect(res, PauseAction::Disconnect),
            (gui_width / 2 - 100, gui_height / 2 + 38, 200, 20)
        );

        // Blank middle row hits no button
        let gap_y = gui_height / 2;
        assert_eq!(pause_button_at(res, ((gui_width / 2) as f32) * gui_scale, (gap_y as f32) * gui_scale), None);

        // 4px center gap between 98px paired buttons hits no button
        let pair_y = gui_height / 2 - 24;
        assert_eq!(pause_button_at(res, ((gui_width / 2) as f32) * gui_scale, (pair_y as f32) * gui_scale), None);

        // Multiplayer default: Open to LAN is disabled, Disconnect label is "Disconnect"
        let mp = PauseMenuState::default();
        assert!(!mp.open_to_lan_enabled());
        assert_eq!(mp.disconnect_label(), "Disconnect");
        let (lx, ly, lw, lh) = pause_button_rect(res, PauseAction::OpenToLan);
        assert_eq!(
            pause_button_at_for_state(
                res,
                &mp,
                ((lx + lw / 2) as f32) * gui_scale,
                ((ly + lh / 2) as f32) * gui_scale
            ),
            None
        );

        // Singleplayer (not yet LAN): Open to LAN enabled, Disconnect reads "Save and Quit to Title"
        let sp = PauseMenuState {
            is_singleplayer: true,
            is_lan_open: false,
        };
        assert!(sp.open_to_lan_enabled());
        assert_eq!(sp.disconnect_label(), "Save and Quit to Title");
        assert_eq!(
            pause_button_at_for_state(
                res,
                &sp,
                ((lx + lw / 2) as f32) * gui_scale,
                ((ly + lh / 2) as f32) * gui_scale
            ),
            Some(PauseAction::OpenToLan)
        );

        // Widgets quad count: 2 full-width buttons (1 quad each) + 4 half-width 98px buttons (2 quads each) = 10 quads
        let (ox, oy, ow, oh) = pause_button_rect(res, PauseAction::Options);
        let batches = build_pause_screen(
            res,
            &mp,
            ((ox + ow / 2) as f32) * gui_scale,
            ((oy + oh / 2) as f32) * gui_scale,
        );
        let widgets = batches
            .batches
            .iter()
            .find(|(tex, _)| *tex == ScreenTexture::GuiWidgets)
            .map(|(_, list)| list)
            .expect("pause screen must include GuiWidgets batch");
        assert_eq!(widgets.quad_count(), 10);
        // Quad 0: BackToGame (normal 200px)
        assert_eq!(quad_uvs(widgets, 0), UV_BUTTON_NORMAL);
        // Quads 1..=2: Achievements (normal 98px two-half)
        assert_eq!(quad_uvs(widgets, 1)[1], UV_BUTTON_NORMAL[1]);
        // Quads 3..=4: Statistics (normal 98px two-half)
        assert_eq!(quad_uvs(widgets, 3)[1], UV_BUTTON_NORMAL[1]);
        // Quads 5..=6: Options (hovered 98px two-half)
        assert_eq!(quad_uvs(widgets, 5)[1], UV_BUTTON_HOVERED[1]);
        assert_eq!(quad_uvs(widgets, 6)[1], UV_BUTTON_HOVERED[1]);
        // Quads 7..=8: OpenToLan (disabled 98px two-half in multiplayer)
        assert_eq!(quad_uvs(widgets, 7)[1], UV_BUTTON_DISABLED[1]);
        assert_eq!(quad_uvs(widgets, 8)[1], UV_BUTTON_DISABLED[1]);
        // Quad 9: Disconnect (normal 200px)
        assert_eq!(quad_uvs(widgets, 9), UV_BUTTON_NORMAL);
    }

    #[test]
    fn vanilla_inventory_and_chest_exact_uvs_and_tooltip_colors() {
        // Exact GuiScreen.java:154-161 ARGB constants
        assert_eq!(TOOLTIP_BG_COLOR, [16.0 / 255.0, 0.0, 16.0 / 255.0, 240.0 / 255.0]);
        assert_eq!(TOOLTIP_BORDER_TOP_COLOR, [80.0 / 255.0, 0.0, 1.0, 80.0 / 255.0]);
        assert_eq!(
            TOOLTIP_BORDER_BOTTOM_COLOR,
            [40.0 / 255.0, 0.0, 127.0 / 255.0, 80.0 / 255.0]
        );
        // Exact GuiInventory.png and generic_54.png UVs
        assert_eq!(UV_INVENTORY_BG, sprite_uv(0, 0, 176, 166));
        assert_eq!(UV_GENERIC_54_BOTTOM, sprite_uv(0, 126, 176, 96));
    }

    #[test]
    fn item_tooltip_wraps_and_pins_name_while_scrolling() {
        let res = calc_gui_scale(640, 480, 2);
        let lines = vec!["§bSword".to_string(),format!("§6§l{}", "winter ".repeat(120))];
        let mut out = ScreenDrawBatches::default();
        let (_, state) = with_tooltip_scroll(Default::default(), -3,
            || push_item_tooltip(&mut out, res, &lines, 160, 239));
        assert!(state.active);
        for (_, list) in &out.batches {
            for v in &list.vertices {
                assert!((0.0..=640.).contains(&v.pos[0]) && (0.0..=480.).contains(&v.pos[1]));
            }
        }
        let rows: Vec<_> = (0..50).map(|i| i.to_string()).collect();
        let (page, _) = with_tooltip_scroll(Default::default(), -3,
            || tooltip_page(&rows, 240, true));
        assert_eq!(page[0], "0");
        assert_eq!(page[1], "4");
    }

    #[test]
    fn slot_durability_bar_glint_and_no_double_tooltip() {
        let res = calc_gui_scale(1280, 720, 0);
        let gui_scale = res.scale_factor as f32;
        let (gui_left, gui_top) = inventory_origin(res);
        let mut slots = vec![SlotItem::default(); INVENTORY_SLOT_COUNT];
        let mut sword = SlotItem::textured(
            276,
            1,
            ItemIconAtlas::Items,
            [0.0, 0.0, 0.0625, 0.0625],
            "Diamond Sword",
        );
        sword.durability_frac = Some(0.5);
        sword.has_glint = true;
        slots[36] = sword;

        let (sx, sy) = INVENTORY_SLOT_POSITIONS[36];
        let mx = ((gui_left + sx + 8) as f32) * gui_scale;
        let my = ((gui_top + sy + 8) as f32) * gui_scale;

        let with_tt = build_inventory_screen_ex(res, &slots, None, mx, my, true);
        let without_tt = build_inventory_screen_ex(res, &slots, None, mx, my, false);

        // Negative alpha masks glint with the item sprite.
        assert!(
            !with_tt.batches.iter().any(|(t, l)| {
                *t == ScreenTexture::Solid
                    && l.vertices
                        .iter()
                        .any(|v| v.color == ITEM_GLINT_COLOR || v.color[3] < 0.0)
            }),
            "glint must never emit a solid purple square into ScreenTexture::Solid"
        );
        assert!(
            with_tt.batches.iter().any(|(t, l)| {
                *t == ScreenTexture::ItemAtlas
                    && l.vertices.chunks_exact(4).any(|q| {
                        q[0].color == ITEM_GLINT_MASKED_COLOR
                            && q[0].uv == [0.0, 0.0]
                            && q[2].uv == [0.0625, 0.0625]
                    })
            }),
            "enchanted textured item must emit alpha-masked glint quad in ItemAtlas with matching UV"
        );
        assert!(with_tt.batches.iter().any(|(t, l)| {
            *t == ScreenTexture::Solid && l.vertices.iter().any(|v| v.color == TOOLTIP_BG_COLOR)
        }));
        assert!(!without_tt.batches.iter().any(|(t, l)| {
            *t == ScreenTexture::Solid && l.vertices.iter().any(|v| v.color == TOOLTIP_BG_COLOR)
        }));

        // Potion with base liquid UV + overlay bottle UV emits alpha-masked glint on both layers in ItemAtlas,
        // and cursor-held enchanted item also emits alpha-masked glint in its own atlas (never Solid).
        let mut potion = SlotItem::textured(
            373,
            1,
            ItemIconAtlas::Items,
            [0.0625, 0.0, 0.125, 0.0625],
            "Potion of Speed",
        );
        potion.overlay_uv = Some([0.125, 0.0, 0.1875, 0.0625]);
        potion.has_glint = true;
        slots[37] = potion.clone();
        // Untextured swatch with has_glint=true must also never emit a solid purple square.
        let mut swatch_ench = SlotItem::swatch(403, 1, [0.5, 0.3, 0.8, 1.0], "Enchanted Book");
        swatch_ench.has_glint = true;
        slots[38] = swatch_ench;

        let with_potion = build_inventory_screen_ex(res, &slots, Some(&potion), mx, my, false);
        assert!(
            !with_potion.batches.iter().any(|(t, l)| {
                *t == ScreenTexture::Solid
                    && l.vertices
                        .iter()
                        .any(|v| v.color == ITEM_GLINT_COLOR || v.color[3] < 0.0)
            }),
            "potions, cursor items, and swatches must never emit solid purple glint quads"
        );
        let glint_quad_count: usize = with_potion
            .batches
            .iter()
            .filter(|(t, _)| *t == ScreenTexture::ItemAtlas)
            .map(|(_, l)| {
                l.vertices
                    .chunks_exact(4)
                    .filter(|q| q[0].color == ITEM_GLINT_MASKED_COLOR)
                    .count()
            })
            .sum();
        // 1 (sword) + 2 (slot 37 potion base+overlay) + 2 (cursor potion base+overlay) = 5 alpha-masked glint quads
        assert_eq!(glint_quad_count, 5);

        // Verify GuiContainer.isPointInRegion exact 1.8.9 bounds: [x-1, x+w+1) x [y-1, y+h+1)
        assert!(is_point_in_region(8, 84, 16, 16, 7, 83));
        assert!(is_point_in_region(8, 84, 16, 16, 24, 100));
        assert!(!is_point_in_region(8, 84, 16, 16, 6, 84));
        assert!(!is_point_in_region(8, 84, 16, 16, 25, 84));
        assert!(!is_point_in_region(8, 84, 16, 16, 8, 82));
        assert!(!is_point_in_region(8, 84, 16, 16, 8, 101));
    }

    #[test]
    fn inventory_potion_effect_cards_and_empty_armor_silhouettes() {
        let res = calc_gui_scale(1280, 720, 0); // scale 3, 427x240
        let gui_scale = res.scale_factor as f32;
        let (gui_left, gui_top) = inventory_origin(res);

        // Duration formatting
        assert_eq!(format_potion_duration(0), "0:00");
        assert_eq!(format_potion_duration(125 * 20), "2:05");
        assert_eq!(format_potion_duration(32767), "**:**");

        // Empty effects produces empty batches
        assert!(build_inventory_potion_cards(res, gui_left, gui_top, &[]).is_empty());

        // 2 active effects: Speed II + Fire Resistance (permanent)
        let effects = vec![
            ActiveEffectCard {
                effect_id: 1,
                name: "Speed".to_string(),
                amplifier: 1,
                duration_ticks: 185 * 20, // 3:05
                icon_index: None,
            },
            ActiveEffectCard {
                effect_id: 12,
                name: "Fire Resistance".to_string(),
                amplifier: 0,
                duration_ticks: 32767,
                icon_index: None,
            },
        ];
        let cards = build_inventory_potion_cards(res, gui_left, gui_top, &effects);
        assert!(!cards.is_empty());
        let inv_batches: Vec<_> = cards
            .batches
            .iter()
            .filter(|(t, _)| *t == ScreenTexture::GuiInventory)
            .map(|(_, l)| l)
            .collect();
        // Per-card painter's order: 2 separate GuiInventory batches (each 1 bg + 1 icon = 2 quads)
        assert_eq!(inv_batches.len(), 2);
        assert_eq!(inv_batches[0].quad_count(), 2);
        assert_eq!(quad_uvs(inv_batches[0], 0), UV_EFFECT_CARD_BG);
        assert_eq!(quad_uvs(inv_batches[0], 1), sprite_uv(0, 198, 18, 18)); // Speed icon index 0
        assert_eq!(inv_batches[1].quad_count(), 2);
        assert_eq!(quad_uvs(inv_batches[1], 0), UV_EFFECT_CARD_BG);
        assert_eq!(quad_uvs(inv_batches[1], 1), sprite_uv(7 * 18, 198 + 18, 18, 18)); // Fire Res icon index 15

        // Verify card 0 sits at (gl - 124, gt) with 140px width and card 1 sits 33px lower
        assert_eq!(inv_batches[0].vertices[0].pos, [((gui_left - 124) as f32) * gui_scale, (gui_top as f32) * gui_scale]);
        assert_eq!(
            inv_batches[0].vertices[2].pos[0] - inv_batches[0].vertices[0].pos[0],
            140.0 * gui_scale
        );
        assert_eq!(
            inv_batches[1].vertices[0].pos,
            [((gui_left - 124) as f32) * gui_scale, ((gui_top + 33) as f32) * gui_scale]
        );

        // Vertical compression when > 5 effects (6 effects -> step = 132 / 5 = 26)
        let six_effects: Vec<ActiveEffectCard> = (0..6)
            .map(|i| ActiveEffectCard {
                effect_id: 1 + i,
                name: format!("Buff {i}"),
                amplifier: 0,
                duration_ticks: 200,
                icon_index: Some(i),
            })
            .collect();
        let compressed = build_inventory_potion_cards(res, gui_left, gui_top, &six_effects);
        let comp_invs: Vec<_> = compressed
            .batches
            .iter()
            .filter(|(t, _)| *t == ScreenTexture::GuiInventory)
            .map(|(_, l)| l)
            .collect();
        assert_eq!(comp_invs.len(), 6);
        assert_eq!(
            comp_invs[1].vertices[0].pos[1],
            ((gui_top + 26) as f32) * gui_scale
        );

        // Armor silhouettes require an empty slot and a supplied atlas sprite.
        let empty_slots = vec![SlotItem::default(); INVENTORY_SLOT_COUNT];
        let inv_no_uvs = build_inventory_screen(res, &empty_slots, None, 0.0, 0.0);
        assert!(
            !inv_no_uvs
                .batches
                .iter()
                .any(|(t, _)| *t == ScreenTexture::ItemAtlas),
            "empty_armor_uvs = None must emit zero ItemAtlas quads"
        );
        // Only backdrop quad in Solid (no procedural gray silhouette rectangles!)
        let solid_quads_no_uvs: usize = inv_no_uvs
            .batches
            .iter()
            .filter(|(t, _)| *t == ScreenTexture::Solid)
            .map(|(_, l)| l.quad_count())
            .sum();
        assert_eq!(
            solid_quads_no_uvs, 1,
            "only the backdrop gradient quad should be in Solid when no armor icons are provided"
        );

        let armor_uvs = [
            [0.0, 0.0, 0.0625, 0.0625],
            [0.0625, 0.0, 0.125, 0.0625],
            [0.125, 0.0, 0.1875, 0.0625],
            [0.1875, 0.0, 0.25, 0.0625],
        ];
        let (inv_with_uvs, _) = build_inventory_screen_full(
            res,
            &empty_slots,
            None,
            0.0,
            0.0,
            false,
            &[],
            Some(armor_uvs),
        );
        let armor_atlas = inv_with_uvs
            .batches
            .iter()
            .find(|(t, _)| *t == ScreenTexture::ItemAtlas)
            .map(|(_, l)| l)
            .expect("empty_armor_uvs = Some must draw 4 ItemAtlas quads for empty slots 5..=8");
        assert_eq!(armor_atlas.quad_count(), 4);
        assert_eq!(quad_uvs(armor_atlas, 0), armor_uvs[0]);
        assert_eq!(quad_uvs(armor_atlas, 3), armor_uvs[3]);

        let mut full_armor_slots = vec![SlotItem::default(); INVENTORY_SLOT_COUNT];
        for idx in 5..=8 {
            full_armor_slots[idx] =
                SlotItem::swatch(310 + (idx as u16 - 5), 1, [0.3, 0.8, 0.9, 1.0], "Diamond Armor");
        }
        let (inv_equipped, _) = build_inventory_screen_full(
            res,
            &full_armor_slots,
            None,
            0.0,
            0.0,
            false,
            &[],
            Some(armor_uvs),
        );
        assert!(
            !inv_equipped
                .batches
                .iter()
                .any(|(t, _)| *t == ScreenTexture::ItemAtlas),
            "equipped armor slots must not draw empty armor icons"
        );
    }

    #[test]
    fn player_model_keeps_the_cursor_and_tooltips_in_a_separate_batch() {
        let _guard = crate::i18n_bridge::test_read_guard();
        let res = calc_gui_scale(1280, 720, 0);
        let (left, top) = inventory_origin(res);
        let (sx, sy) = INVENTORY_SLOT_POSITIONS[0];
        let x = (left + sx + 8) as f32 * res.scale_factor as f32;
        let y = (top + sy + 8) as f32 * res.scale_factor as f32;
        let mut slots = [SlotItem {
            item_id: 1,
            count: 1,
            uv: Some([0., 0., 0.1, 0.1]),
            ..SlotItem::default()
        }];

        let (base, tooltip) = build_inventory_screen_full(res, &slots, None, x, y, true, &[], None);
        assert!(tooltip.is_none(), "unnamed items have no title in the model view");
        let plain = build_inventory_screen_ex(res, &slots, None, x, y, false);
        assert_eq!(base.total_quad_count(), plain.total_quad_count());
        let fallback = build_inventory_screen(res, &slots, None, x, y);
        assert!(fallback.total_quad_count() > plain.total_quad_count());

        slots[0].lore.push("Lore".into());
        let (_, lore) = build_inventory_screen_full(res, &slots, None, x, y, true, &[], None);
        assert!(lore.is_some_and(|list| !list.is_empty()));
        let (_, cursor) = build_inventory_screen_full(res, &slots, Some(&slots[0]), x, y, true, &[], None);
        let cursor = cursor.expect("held item belongs above the model");
        assert_eq!(cursor.total_quad_count(), 1);
        assert_eq!(cursor.batches[0].0, ScreenTexture::ItemAtlas);
    }

    #[test]
    fn chest_screen_resolves_raw_enderchest_and_container_titles() {
        let _guard = crate::i18n_bridge::test_read_guard();
        let res = calc_gui_scale(1280, 720, 0);
        let slots = vec![SlotItem::default(); chest_slot_count(3)];

        let ender_raw = build_chest_screen_ex(res, "container.enderchest", 3, &slots, None, 0.0, 0.0, false);
        let ender_plain = build_chest_screen_ex(res, "Ender Chest", 3, &slots, None, 0.0, 0.0, false);
        let font_quads = |b: &ScreenDrawBatches| -> usize {
            b.batches
                .iter()
                .filter(|(t, _)| *t == ScreenTexture::FontAscii)
                .map(|(_, l)| l.quad_count())
                .sum()
        };
        assert_eq!(
            font_quads(&ender_raw),
            font_quads(&ender_plain),
            "raw 'container.enderchest' must resolve to 'Ender Chest'"
        );

        let double_raw = build_chest_screen_ex(res, "container.chestDouble", 6, &slots, None, 0.0, 0.0, false);
        let double_plain = build_chest_screen_ex(res, "Large Chest", 6, &slots, None, 0.0, 0.0, false);
        assert_eq!(font_quads(&double_raw), font_quads(&double_plain));
    }

    #[test]
    fn drag_split_preview_draws_highlight_behind_item_icon_hides_1_and_shows_yellow_cap() {
        let res = calc_gui_scale(1280, 720, 0);
        let mut slots = vec![SlotItem::default(); INVENTORY_SLOT_COUNT];

        // Single plank preview with a drag highlight.
        let mut s9 = SlotItem::textured(5, 1, ItemIconAtlas::BlockIcons, [0.0, 0.0, 0.25, 0.25], "Oak Wood Planks");
        s9.drag_highlight = true;
        slots[9] = s9;

        // Slot 10: capped preview hitting 64 -> yellow "§e64"
        let mut s10 = SlotItem::textured(5, 64, ItemIconAtlas::BlockIcons, [0.0, 0.0, 0.25, 0.25], "Oak Wood Planks");
        s10.drag_highlight = true;
        s10.count_override = Some("§e64".to_string());
        slots[10] = s10;

        // Cursor with 0 remnant -> icon visible (count=1) + yellow "§e0"
        let mut cursor = SlotItem::textured(5, 1, ItemIconAtlas::BlockIcons, [0.0, 0.0, 0.25, 0.25], "Oak Wood Planks");
        cursor.count_override = Some("§e0".to_string());

        let (inv, post_doll) = build_inventory_screen_full(
            res,
            &slots,
            Some(&cursor),
            640.0,
            360.0,
            false,
            &[],
            None,
        );

        // Find drag highlight Solid batch (after backdrop & panel) and BlockIconAtlas batch
        let drag_solid_idx = inv
            .batches
            .iter()
            .position(|(t, l)| {
                *t == ScreenTexture::Solid
                    && l.vertices.iter().any(|v| v.color == DRAG_SPLIT_HIGHLIGHT_COLOR)
            })
            .expect("missing drag_highlight Solid batch");
        let icon_idx = inv
            .batches
            .iter()
            .position(|(t, _)| *t == ScreenTexture::BlockIconAtlas)
            .expect("missing BlockIconAtlas preview icon batch");
        assert!(
            drag_solid_idx < icon_idx,
            "vanilla GuiContainer.java:216-222 draws 0x80FFFFFF highlight BEHIND preview item icon"
        );
        assert_eq!(inv.batches[drag_solid_idx].1.quad_count(), 2);
        assert_eq!(inv.batches[icon_idx].1.quad_count(), 2);

        // Only the overridden stack count emits digits, each with a shadow.
        // plus "Crafting" label is emitted separately after slots.
        let slot_count_font = inv
            .batches
            .iter()
            .skip(icon_idx + 1)
            .find(|(t, _)| *t == ScreenTexture::FontAscii)
            .map(|(_, l)| l)
            .expect("missing slot count FontAscii batch");
        // Verify yellow (§e = [1.0, 1.0, 85/255, 1.0]) foreground vertex exists for "§e64"
        let yellow = crate::quad::minecraft_color_code('e').unwrap();
        assert!(
            slot_count_font
                .vertices
                .iter()
                .any(|v| (v.color[0] - yellow[0]).abs() < 1e-3 && (v.color[2] - yellow[2]).abs() < 1e-3),
            "capped drag-split preview must render yellow §e count"
        );

        // Post-doll cursor batch must include BOTH the cursor BlockIconAtlas icon AND yellow "§e0"
        let pd = post_doll.expect("expected post_doll batch for cursor");
        assert!(pd.batches.iter().any(|(t, l)| *t == ScreenTexture::BlockIconAtlas && l.quad_count() == 1));
        let cursor_font = pd
            .batches
            .iter()
            .find(|(t, _)| *t == ScreenTexture::FontAscii)
            .map(|(_, l)| l)
            .expect("missing cursor §e0 FontAscii batch");
        assert_eq!(cursor_font.quad_count(), 2, "cursor '§e0' = 1 glyph * (shadow + fg)");
        assert!(
            cursor_font
                .vertices
                .iter()
                .any(|v| (v.color[0] - yellow[0]).abs() < 1e-3 && (v.color[2] - yellow[2]).abs() < 1e-3),
            "cursor zero-remnant must render yellow §e0"
        );
    }

    #[test]
    fn push_screen_text_routes_ascii_cyrillic_and_style_bars() {
        let mut batches = ScreenDrawBatches::new();
        let w = push_screen_text(
            &mut batches,
            10.0,
            20.0,
            2.0,
            "§bHi §e§nПривет",
            WHITE,
            false,
        );
        let expected_w = crate::quad::measure_unicode_text(2.0, "§bHi §e§nПривет");
        assert!((w - expected_w).abs() < 1e-4);

        let ascii_quads: usize = batches
            .batches
            .iter()
            .filter(|(t, _)| *t == ScreenTexture::FontAscii)
            .map(|(_, l)| l.quad_count())
            .sum();
        let cyrillic_quads: usize = batches
            .batches
            .iter()
            .filter(|(t, _)| *t == ScreenTexture::FontUnicode04)
            .map(|(_, l)| l.quad_count())
            .sum();
        let solid_quads: usize = batches
            .batches
            .iter()
            .filter(|(t, _)| *t == ScreenTexture::Solid)
            .map(|(_, l)| l.quad_count())
            .sum();

        // "Hi" -> 2 ASCII quads, "Привет" -> 6 Cyrillic quads, 6 underlined Cyrillic chars -> 6 solid quads
        assert_eq!(ascii_quads, 2);
        assert_eq!(cyrillic_quads, 6);
        assert_eq!(solid_quads, 6);

        // Pure ASCII text does NOT emit a FontUnicode04 or Solid batch
        let mut ascii_only = ScreenDrawBatches::new();
        push_screen_text(&mut ascii_only, 0.0, 0.0, 1.0, "Hello", WHITE, true);
        assert_eq!(ascii_only.batches.len(), 1);
        assert_eq!(ascii_only.batches[0].0, ScreenTexture::FontAscii);
    }

    #[test]
    fn chat_input_full_cursor_editing_home_end_delete_insert_and_cyrillic() {
        let mut chat = ChatInputState::new();
        chat.insert_str("Привет мир");
        assert_eq!(chat.text, "Привет мир");
        assert_eq!(chat.cursor, 10);

        chat.move_home();
        assert_eq!(chat.cursor, 0);
        chat.delete_forward();
        assert_eq!(chat.text, "ривет мир");
        assert_eq!(chat.cursor, 0);
        chat.push_char('П');
        assert_eq!(chat.text, "Привет мир");
        assert_eq!(chat.cursor, 1);

        chat.move_end();
        assert_eq!(chat.cursor, 10);
        chat.move_left();
        chat.move_left();
        chat.move_left();
        assert_eq!(chat.cursor, 7);
        chat.insert_str("новый ");
        assert_eq!(chat.text, "Привет новый мир");
        assert_eq!(chat.cursor, 13);

        // Delete forward in the middle of UTF-8 text
        chat.delete_forward();
        assert_eq!(chat.text, "Привет новый ир");
        chat.move_right();
        assert_eq!(chat.cursor, 14);

        // Control chars stripped & CHAT_MAX_LEN enforced in insert_str
        let long = format!("!\n\t{}", "x".repeat(CHAT_MAX_LEN + 20));
        chat.insert_str(&long);
        assert_eq!(chat.text.chars().count(), CHAT_MAX_LEN);
        assert!(!chat.text.contains('\n') && !chat.text.contains('\t'));

        // Rendering Cyrillic chat routes to FontUnicode04 and places vertical bar mid-line
        let res = calc_gui_scale(1280, 720, 0);
        let mut cyr_chat = ChatInputState::new();
        cyr_chat.insert_str("Привет");
        cyr_chat.move_home();
        cyr_chat.move_right();
        let batches = build_chat_screen(res, &cyr_chat, 0.0);
        assert!(
            batches
                .batches
                .iter()
                .any(|(t, _)| *t == ScreenTexture::FontUnicode04),
            "Cyrillic chat input must emit FontUnicode04 batch"
        );
        assert!(
            batches.batches.iter().any(|(t, l)| {
                *t == ScreenTexture::Solid
                    && l.vertices.iter().any(|v| v.color == CHAT_CURSOR_BAR_COLOR)
            }),
            "mid-line cursor must emit solid vertical bar"
        );
    }

    #[test]
    fn enchanting_sga_font_atlas_emits_textured_font_sga_batch() {
        use crate::extra_containers_ui::{EnchantingUiState, build_enchanting_screen};

        let res = calc_gui_scale(1280, 720, 0);
        let mut state = EnchantingUiState::default();
        state.xp_seed = 12345;
        state.player_level = 30;
        state.lapis_count = 3;
        state.options[0].level_cost = 4;
        state.options[1].level_cost = 12;
        state.options[2].level_cost = 30;
        let slots = vec![SlotItem::default(); 38];
        let batches = build_enchanting_screen(res, &state, &slots, None, 0.0, 0.0);

        let sga_quads: usize = batches
            .batches
            .iter()
            .filter(|(t, _)| *t == ScreenTexture::FontSga)
            .map(|(_, l)| l.quad_count())
            .sum();
        assert!(
            sga_quads >= 10,
            "expected textured FontSga rune quads across 3 enchanting rows, got {}",
            sga_quads
        );
    }

    #[test]
    fn untextured_slot_items_never_emit_fake_solid_squares() {
        let res = calc_gui_scale(1280, 720, 0);
        let mut slots = vec![SlotItem::default(); INVENTORY_SLOT_COUNT];
        slots[36] = SlotItem::swatch(276, 1, [0.2, 0.85, 0.9, 1.0], "Diamond Sword");
        let cursor = SlotItem::swatch(264, 5, [0.1, 0.9, 0.95, 1.0], "Diamond");

        let batches = build_inventory_screen(res, &slots, Some(&cursor), 100.0, 100.0);
        // Only the 1 darkened screen backdrop gradient quad should appear in Solid (0 fake item squares!).
        let solid_quads: usize = batches
            .batches
            .iter()
            .filter(|(t, _)| *t == ScreenTexture::Solid)
            .map(|(_, l)| l.quad_count())
            .sum();
        assert_eq!(
            solid_quads, 1,
            "untextured SlotItem::swatch must never emit fake colored squares into ScreenTexture::Solid"
        );

        // Hotbar with untextured swatch item also emits 0 Solid quads.
        let mut hud_state = crate::vanilla_hud::VanillaHudState::default();
        hud_state.hotbar[0] = crate::vanilla_hud::HotbarSlot {
            item_id: 276,
            count: 1,
            uv: None,
            color: [0.2, 0.85, 0.9, 1.0],
            ..Default::default()
        };
        let hud = crate::vanilla_hud::build_vanilla_hud(1280, 720, 0, &hud_state);
        assert_eq!(
            hud.solid.quad_count(),
            0,
            "hotbar slot with uv=None must never emit fake solid-color square"
        );
    }

    #[test]
    fn pass14_chat_input_history_buffer_preserves_unsent_draft() {
        let mut chat = ChatInputState::new();
        chat.open_with("");
        chat.insert_str("first");
        assert_eq!(chat.submit().as_deref(), Some("first"));
        chat.open_with("");
        chat.insert_str("second");
        assert_eq!(chat.submit().as_deref(), Some("second"));

        // Type unsent draft, navigate Up into history, then Down past newest to restore draft (`GuiChat.java:187-194`).
        chat.open_with("");
        chat.insert_str("my draft");
        chat.history_up();
        assert_eq!(chat.text, "second");
        chat.history_up();
        assert_eq!(chat.text, "first");
        chat.history_down();
        assert_eq!(chat.text, "second");
        chat.history_down();
        assert_eq!(chat.text, "my draft");
    }
}
