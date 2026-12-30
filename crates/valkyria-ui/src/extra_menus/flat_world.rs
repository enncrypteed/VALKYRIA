//! GuiCreateFlatWorld + GuiFlatPresets

use crate::components::scroll::{SlotStyle, list_overlays};
use super::{
    BLACK, FLAT_LIST_BOTTOM_MARGIN, FLAT_LIST_TOP, FLAT_PRESETS_LIST_BOTTOM_MARGIN, FLAT_PRESETS_LIST_TOP,
    FLAT_PRESETS_ROW_HEIGHT, FLAT_ROW_HEIGHT, LABEL_GRAY, OPTION_BUTTON_WIDTH, SELECTION_BORDER_GRAY,
    UV_STATS_SLOT_BG, WHITE, vanilla_189_biome_name,
};
use crate::components::{
    clamped_scroll_i32, is_valid_resolution, point_in_rect, push_scaled_rect, push_scaled_textured_rect,
};
use crate::components::background::push_scrolled_background;
use crate::components::controls::{Control, draw_controls};
use crate::components::text::push_centered_title_screen;
use crate::debug_and_widgets::GuiTextField;
use crate::i18n_bridge::tr;
use crate::quad::{UiDrawList, measure_text, measure_unicode_text};
use crate::screens::{BUTTON_HEIGHT, ScreenDrawBatches, ScreenTexture, mouse_to_gui, push_screen_text};
use crate::vanilla_hud::ScaledResolution;

/// A single Superflat layer entry displayed in `GuiCreateFlatWorld`.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatLayerEntry {
    /// Namespaced block identifier (e.g. `"minecraft:grass"`).
    pub block_id: String,
    /// Human-readable display name (e.g. `"Grass Block"`).
    pub display_name: String,
    /// Layer thickness in blocks (`>= 1`).
    pub layer_count: u16,
    /// Representative RGB swatch color shown inside the 18×18 icon slot.
    pub swatch_color: [f32; 4],
}

impl FlatLayerEntry {
    /// Creates a new Superflat layer entry.
    pub fn new(
        block_id: impl Into<String>,
        display_name: impl Into<String>,
        layer_count: u16,
        swatch_color: [f32; 4],
    ) -> Self {
        Self {
            block_id: block_id.into(),
            display_name: display_name.into(),
            layer_count: layer_count.max(1),
            swatch_color,
        }
    }

    /// Formats the right-column height string (`"1"` or `"{count}"`).
    pub fn height_label(&self) -> String {
        self.layer_count.to_string()
    }
}

/// All 8 vanilla Minecraft 1.8.9 `GuiFlatPresets` Superflat presets in canonical order
/// (`GuiFlatPresets.java:141-221`; `"The Void"` was added in 1.9 and is excluded).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlatPreset {
    ClassicFlat,
    TunnelersDream,
    WaterWorld,
    Overworld,
    SnowyKingdom,
    BottomlessPit,
    Desert,
    RedstoneReady,
}

impl FlatPreset {
    /// All 8 vanilla 1.8.9 Superflat presets (`GuiFlatPresets.java:141-221`).
    pub const ALL: [Self; 8] = [
        Self::ClassicFlat,
        Self::TunnelersDream,
        Self::WaterWorld,
        Self::Overworld,
        Self::SnowyKingdom,
        Self::BottomlessPit,
        Self::Desert,
        Self::RedstoneReady,
    ];

    /// Exact vanilla 1.8.9 preset name (`GuiFlatPresets.java:141-220`).
    #[inline]
    pub const fn name(self) -> &'static str {
        match self {
            Self::ClassicFlat => "Classic Flat",
            Self::TunnelersDream => "Tunnelers' Dream",
            Self::WaterWorld => "Water World",
            Self::Overworld => "Overworld",
            Self::SnowyKingdom => "Snowy Kingdom",
            Self::BottomlessPit => "Bottomless Pit",
            Self::Desert => "Desert",
            Self::RedstoneReady => "Redstone Ready",
        }
    }

    /// Vanilla 1.8.9 biome ID used by this preset.
    #[inline]
    pub const fn biome_id(self) -> u8 {
        match self {
            Self::ClassicFlat | Self::Overworld | Self::BottomlessPit => 1,
            Self::TunnelersDream => 3,
            Self::WaterWorld => 24,
            Self::SnowyKingdom => 12,
            Self::Desert | Self::RedstoneReady => 2,
        }
    }

    /// Display name from the shared biome registry.
    #[inline]
    pub const fn biome_name(self) -> &'static str {
        vanilla_189_biome_name(self.biome_id())
    }

    /// Exact vanilla 1.8.9 preset generator string (`GuiFlatPresets.java:141-221`).
    #[inline]
    pub const fn preset_code(self) -> &'static str {
        match self {
            Self::ClassicFlat => "3;minecraft:bedrock,2*minecraft:dirt,minecraft:grass;1;village",
            Self::TunnelersDream => {
                "3;minecraft:bedrock,230*minecraft:stone,5*minecraft:dirt,minecraft:grass;3;biome_1,dungeon,decoration,stronghold,mineshaft"
            }
            Self::WaterWorld => {
                "3;minecraft:bedrock,5*minecraft:stone,5*minecraft:dirt,5*minecraft:sand,90*minecraft:water;24;biome_1,oceanmonument"
            }
            Self::Overworld => {
                "3;minecraft:bedrock,59*minecraft:stone,3*minecraft:dirt,minecraft:grass;1;village,biome_1,decoration,stronghold,mineshaft,lake,lava_lake,dungeon"
            }
            Self::SnowyKingdom => {
                "3;minecraft:bedrock,59*minecraft:stone,3*minecraft:dirt,minecraft:grass,minecraft:snow_layer;12;village,biome_1"
            }
            Self::BottomlessPit => {
                "3;2*minecraft:cobblestone,3*minecraft:dirt,minecraft:grass;1;village,biome_1"
            }
            Self::Desert => {
                "3;minecraft:bedrock,3*minecraft:stone,52*minecraft:sandstone,8*minecraft:sand;2;village,biome_1,decoration,stronghold,mineshaft,dungeon"
            }
            Self::RedstoneReady => {
                "3;minecraft:bedrock,3*minecraft:stone,52*minecraft:sandstone;2;"
            }
        }
    }

    /// Representative icon color shown next to the preset row in `GuiFlatPresets`.
    #[inline]
    pub const fn icon_color(self) -> [f32; 4] {
        match self {
            Self::ClassicFlat => [0.35, 0.65, 0.25, 1.0],
            Self::TunnelersDream => [0.50, 0.50, 0.52, 1.0],
            Self::WaterWorld => [0.18, 0.42, 0.85, 1.0],
            Self::Overworld => [0.28, 0.58, 0.22, 1.0],
            Self::SnowyKingdom => [0.92, 0.96, 1.0, 1.0],
            Self::BottomlessPit => [0.46, 0.46, 0.46, 1.0],
            Self::Desert => [0.86, 0.80, 0.56, 1.0],
            Self::RedstoneReady => [0.82, 0.14, 0.12, 1.0],
        }
    }

    /// Returns the Superflat layer list ordered top-to-bottom (matching `GuiCreateFlatWorld` display).
    pub fn layers(self) -> Vec<FlatLayerEntry> {
        let bedrock = || FlatLayerEntry::new("minecraft:bedrock", "Bedrock", 1, [0.28, 0.28, 0.28, 1.0]);
        let stone = |n| FlatLayerEntry::new("minecraft:stone", "Stone", n, [0.50, 0.50, 0.52, 1.0]);
        let cobble = |n| FlatLayerEntry::new("minecraft:cobblestone", "Cobblestone", n, [0.45, 0.45, 0.45, 1.0]);
        let dirt = |n| FlatLayerEntry::new("minecraft:dirt", "Dirt", n, [0.52, 0.36, 0.24, 1.0]);
        let grass = || FlatLayerEntry::new("minecraft:grass", "Grass Block", 1, [0.35, 0.65, 0.25, 1.0]);
        let sand = |n| FlatLayerEntry::new("minecraft:sand", "Sand", n, [0.86, 0.80, 0.56, 1.0]);
        let sandstone = |n| FlatLayerEntry::new("minecraft:sandstone", "Sandstone", n, [0.84, 0.78, 0.58, 1.0]);
        let water = |n| FlatLayerEntry::new("minecraft:water", "Water", n, [0.18, 0.42, 0.85, 1.0]);
        let snow = || FlatLayerEntry::new("minecraft:snow_layer", "Snow", 1, [0.94, 0.97, 1.0, 1.0]);

        match self {
            Self::ClassicFlat => vec![grass(), dirt(2), bedrock()],
            Self::TunnelersDream => vec![grass(), dirt(5), stone(230), bedrock()],
            Self::WaterWorld => vec![water(90), sand(5), dirt(5), stone(5), bedrock()],
            Self::Overworld => vec![grass(), dirt(3), stone(59), bedrock()],
            Self::SnowyKingdom => vec![snow(), grass(), dirt(3), stone(59), bedrock()],
            Self::BottomlessPit => vec![grass(), dirt(3), cobble(2)],
            Self::Desert => vec![sand(8), sandstone(52), stone(3), bedrock()],
            Self::RedstoneReady => vec![sandstone(52), stone(3), bedrock()],
        }
    }
}

/// Combined state for `GuiCreateFlatWorld` and its `GuiFlatPresets` sub-screen.
#[derive(Clone, Debug)]
pub struct FlatWorldState {
    /// Layers ordered top-to-bottom as displayed in `GuiCreateFlatWorld`.
    pub layers: Vec<FlatLayerEntry>,
    /// Currently selected layer index in [`Self::layers`].
    pub selected_layer: Option<usize>,
    /// When `true`, displays `GuiFlatPresets`; when `false`, displays `GuiCreateFlatWorld`.
    pub showing_presets: bool,
    /// Index of the highlighted preset in `GuiFlatPresets`.
    pub selected_preset: usize,
    /// Editable shareable preset string field in `GuiFlatPresets`.
    pub preset_field: GuiTextField,
    /// Vertical scroll offset in scaled GUI pixels for the active list.
    pub scroll_offset: f32,
    /// Current Superflat biome name.
    pub biome_name: String,
}

impl Default for FlatWorldState {
    fn default() -> Self {
        Self::new()
    }
}

/// Interactive action emitted by [`flat_world_click_at`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatWorldAction {
    SelectLayer(usize),
    RemoveLayer,
    OpenPresets,
    SelectPreset(FlatPreset),
    UsePreset(FlatPreset),
    CancelPresets,
    Done,
    Cancel,
}

impl FlatWorldState {
    /// Creates a new [`FlatWorldState`] initialized with vanilla `Classic Flat`.
    pub fn new() -> Self {
        let preset = FlatPreset::ClassicFlat;
        let mut preset_field = GuiTextField::new(0, 50, 40, 300, 20);
        preset_field.set_max_string_length(1230);
        preset_field.set_text(preset.preset_code());
        Self {
            layers: preset.layers(),
            selected_layer: None,
            showing_presets: false,
            selected_preset: 0,
            preset_field,
            scroll_offset: 0.0,
            biome_name: preset.biome_name().to_string(),
        }
    }

    /// Loads a preset into `self.layers` and updates biome & preset code.
    pub fn apply_preset(&mut self, preset: FlatPreset) {
        self.layers = preset.layers();
        self.selected_layer = None;
        self.biome_name = preset.biome_name().to_string();
        if let Some(idx) = FlatPreset::ALL.iter().position(|&p| p == preset) {
            self.selected_preset = idx;
        }
        self.preset_field.set_text(preset.preset_code());
        self.scroll_offset = 0.0;
    }

    /// Returns `true` if a valid layer is currently selected and can be removed.
    #[inline]
    pub fn can_remove_layer(&self) -> bool {
        self.selected_layer.is_some_and(|i| i < self.layers.len()) && !self.layers.is_empty()
    }

    /// Removes the currently selected layer. Returns `true` if a layer was removed.
    pub fn remove_selected_layer(&mut self) -> bool {
        let Some(idx) = self.selected_layer else {
            return false;
        };
        if idx >= self.layers.len() {
            self.selected_layer = None;
            return false;
        }
        self.layers.remove(idx);
        if self.layers.is_empty() {
            self.selected_layer = None;
        } else {
            self.selected_layer = Some(idx.min(self.layers.len() - 1));
        }
        true
    }

    /// Sum of block heights across all configured layers.
    pub fn total_height(&self) -> u32 {
        self.layers.iter().map(|l| l.layer_count as u32).sum()
    }

    /// Returns the currently highlighted preset in `GuiFlatPresets`.
    #[inline]
    pub fn active_preset(&self) -> FlatPreset {
        FlatPreset::ALL[self.selected_preset.min(FlatPreset::ALL.len() - 1)]
    }

    /// Applies a [`FlatWorldAction`] to `self`. Returns `true` on screen exit (`Done` or `Cancel`).
    pub fn apply(&mut self, action: FlatWorldAction) -> bool {
        match action {
            FlatWorldAction::SelectLayer(idx) => {
                if idx < self.layers.len() {
                    self.selected_layer = Some(idx);
                }
                false
            }
            FlatWorldAction::RemoveLayer => {
                self.remove_selected_layer();
                false
            }
            FlatWorldAction::OpenPresets => {
                self.showing_presets = true;
                self.scroll_offset = 0.0;
                self.preset_field
                    .set_text(self.active_preset().preset_code());
                false
            }
            FlatWorldAction::SelectPreset(preset) => {
                if let Some(idx) = FlatPreset::ALL.iter().position(|&p| p == preset) {
                    self.selected_preset = idx;
                }
                self.preset_field.set_text(preset.preset_code());
                false
            }
            FlatWorldAction::UsePreset(preset) => {
                let code = self.preset_field.text().trim().to_string();
                if code.is_empty() || code == preset.preset_code() {
                    self.apply_preset(preset);
                } else if let Some((layers, biome_name)) = parse_flat_preset_code(&code) {
                    self.layers = layers;
                    self.selected_layer = None;
                    if let Some(b) = biome_name {
                        self.biome_name = b;
                    }
                    self.scroll_offset = 0.0;
                } else {
                    self.apply_preset(preset);
                }
                self.showing_presets = false;
                false
            }
            FlatWorldAction::CancelPresets => {
                self.showing_presets = false;
                self.scroll_offset = 0.0;
                false
            }
            FlatWorldAction::Done | FlatWorldAction::Cancel => true,
        }
    }
}

/// Parses a vanilla 1.8.9 `FlatGeneratorInfo.createFlatGeneratorFromString` preset string
/// (e.g. `"3;minecraft:bedrock,2*minecraft:dirt,minecraft:grass;1;village"`) into top-to-bottom
/// [`FlatLayerEntry`] layers plus optional biome name.
fn parse_flat_preset_code(code: &str) -> Option<(Vec<FlatLayerEntry>, Option<String>)> {
    let parts: Vec<&str> = code.split(';').collect();
    if parts.is_empty() {
        return None;
    }
    let layers_str = if parts.len() >= 2 && parts[0].trim().parse::<u32>().is_ok() {
        parts[1].trim()
    } else {
        parts[0].trim()
    };
    if layers_str.is_empty() {
        return None;
    }
    let mut parsed_bottom_up: Vec<FlatLayerEntry> = Vec::new();
    for token in layers_str.split(',') {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let (count, raw_block) = if let Some((c_str, b_str)) = token.split_once('*').or_else(|| token.split_once('x')) {
            let count = c_str.trim().parse::<u16>().ok()?.clamp(1, 256);
            (count, b_str.trim())
        } else {
            (1u16, token)
        };
        if raw_block.is_empty() {
            continue;
        }
        let block_id = if raw_block.contains(':') {
            raw_block.to_string()
        } else {
            format!("minecraft:{raw_block}")
        };
        let short = block_id.rsplit(':').next().unwrap_or(&block_id);
        let display_name = short
            .split('_')
            .filter(|w| !w.is_empty())
            .map(|w| {
                let mut chs = w.chars();
                match chs.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chs.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let color = match short {
            "bedrock" => [0.28, 0.28, 0.28, 1.0],
            "stone" => [0.50, 0.50, 0.52, 1.0],
            "cobblestone" => [0.45, 0.45, 0.45, 1.0],
            "dirt" => [0.52, 0.36, 0.24, 1.0],
            "grass" => [0.35, 0.65, 0.25, 1.0],
            "sand" => [0.86, 0.80, 0.56, 1.0],
            "sandstone" => [0.84, 0.78, 0.58, 1.0],
            "water" | "flowing_water" => [0.18, 0.42, 0.85, 1.0],
            "snow" | "snow_layer" => [0.94, 0.97, 1.0, 1.0],
            "air" => [0.18, 0.18, 0.22, 1.0],
            _ => [0.55, 0.55, 0.58, 1.0],
        };
        parsed_bottom_up.push(FlatLayerEntry::new(block_id, display_name, count, color));
    }
    if parsed_bottom_up.is_empty() {
        return None;
    }
    // `GuiCreateFlatWorld` displays layers top-to-bottom.
    parsed_bottom_up.reverse();
    let biome_name = parts
        .get(2)
        .and_then(|s| s.trim().parse::<u8>().ok())
        .map(|id| {
            vanilla_189_biome_name(id).to_string()
        });
    Some((parsed_bottom_up, biome_name))
}


/// Button rectangles for `GuiCreateFlatWorld` (`Remove Layer`, `Presets`, `Done`, `Cancel`).
#[inline]
pub const fn flat_remove_layer_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    (gui_width / 2 - 155, gui_height - 52, OPTION_BUTTON_WIDTH, BUTTON_HEIGHT)
}

#[inline]
pub const fn flat_presets_button_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    (gui_width / 2 + 5, gui_height - 52, OPTION_BUTTON_WIDTH, BUTTON_HEIGHT)
}

#[inline]
pub const fn flat_done_button_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    (gui_width / 2 - 155, gui_height - 28, OPTION_BUTTON_WIDTH, BUTTON_HEIGHT)
}

#[inline]
pub const fn flat_cancel_button_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    (gui_width / 2 + 5, gui_height - 28, OPTION_BUTTON_WIDTH, BUTTON_HEIGHT)
}

/// Button rectangles for `GuiFlatPresets` (`Use Preset`, `Cancel`).
#[inline]
pub const fn flat_use_preset_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    flat_done_button_rect(res)
}

#[inline]
pub const fn flat_cancel_presets_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    flat_cancel_button_rect(res)
}

/// Preset and material rows share their width, leading inset and scroll origin.
struct FlatList {
    left: i32,
    top: i32,
    bottom: i32,
    count: usize,
    row_height: i32,
    scroll: i32,
    max_scroll: i32,
}

impl FlatList {
    const WIDTH: i32 = 280;

    fn new(res: ScaledResolution, state: &FlatWorldState) -> Self {
        let (top, margin, row_height, count) = if state.showing_presets {
            (FLAT_PRESETS_LIST_TOP, FLAT_PRESETS_LIST_BOTTOM_MARGIN, FLAT_PRESETS_ROW_HEIGHT, FlatPreset::ALL.len())
        } else {
            (FLAT_LIST_TOP, FLAT_LIST_BOTTOM_MARGIN, FLAT_ROW_HEIGHT, state.layers.len())
        };
        let bottom = (res.scaled_height as i32 - margin).max(top);
        let max_scroll = (count as i32 * row_height - (bottom - top - 4).max(0)).max(0);
        Self {
            left: res.scaled_width as i32 / 2 - Self::WIDTH / 2,
            top,
            bottom,
            count,
            row_height,
            scroll: clamped_scroll_i32(state.scroll_offset, max_scroll),
            max_scroll,
        }
    }

    fn first_y(&self) -> i32 {
        self.top + 4 - self.scroll
    }

    fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        if !point_in_rect(x, y, self.left, self.top, Self::WIDTH, self.bottom - self.top) {
            return None;
        }
        let offset = y - self.first_y();
        let index = (offset / self.row_height) as usize;
        (offset >= 0 && index < self.count).then_some(index)
    }

    fn draw(&self, out: &mut ScreenDrawBatches, res: ScaledResolution, state: &FlatWorldState) {
        let scale = res.scale_factor as f32;
        let width = res.scaled_width as i32;
        push_scrolled_background(
            out.batch_mut(ScreenTexture::OptionsBackground),
            0, self.top, width, self.bottom - self.top, scale, true, self.scroll,
        );
        let mut selection = UiDrawList::new();
        let mut icons = UiDrawList::new();
        let mut text = UiDrawList::new();
        for index in 0..self.count {
            let y = self.first_y() + index as i32 * self.row_height;
            if y + self.row_height <= self.top || y >= self.bottom {
                continue;
            }
            let (selected, name, height) = if state.showing_presets {
                (index == state.selected_preset, FlatPreset::ALL[index].name(), None)
            } else {
                let layer = &state.layers[index];
                (state.selected_layer == Some(index), layer.display_name.as_str(), Some(layer.height_label()))
            };
            if selected {
                push_scaled_rect(
                    &mut selection, self.left, y - 1, Self::WIDTH, self.row_height, SELECTION_BORDER_GRAY, scale,
                );
                push_scaled_rect(
                    &mut selection, self.left + 1, y, Self::WIDTH - 2, self.row_height - 2, BLACK, scale,
                );
            }
            push_scaled_textured_rect(
                &mut icons, self.left + 4, y + 2, 18, 18, UV_STATS_SLOT_BG, WHITE, scale,
            );
            let baseline = (y + 7) as f32 * scale;
            text.push_text((self.left + 28) as f32 * scale, baseline, scale, name, WHITE, true);
            if let Some(height) = height {
                let x = (self.left + Self::WIDTH - 6) as f32 - measure_text(1., &height);
                text.push_text(x * scale, baseline, scale, &height, WHITE, true);
            }
        }
        out.push(ScreenTexture::Solid, selection);
        out.push(ScreenTexture::StatsIcons, icons);
        out.push(ScreenTexture::FontAscii, text);
        list_overlays(
            out, res, [self.top, self.bottom], self.count as i32 * self.row_height,
            [self.scroll, self.max_scroll], width / 2 + 144, SlotStyle::Classic,
        );
    }
}

pub fn flat_world_click_at(
    res: ScaledResolution,
    state: &FlatWorldState,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<FlatWorldAction> {
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;
    let clicked = |(x, y, w, h)| point_in_rect(mouse_gui_x, mouse_gui_y, x, y, w, h);
    let list = FlatList::new(res, state);
    if state.showing_presets {
        if clicked(flat_use_preset_rect(res)) {
            return Some(FlatWorldAction::UsePreset(state.active_preset()));
        }
        if clicked(flat_cancel_presets_rect(res)) {
            return Some(FlatWorldAction::CancelPresets);
        }
        return list.row_at(mouse_gui_x, mouse_gui_y)
            .map(|index| FlatWorldAction::SelectPreset(FlatPreset::ALL[index]));
    }

    if state.can_remove_layer() && clicked(flat_remove_layer_rect(res)) {
        return Some(FlatWorldAction::RemoveLayer);
    }
    for (rect, action) in [
        (flat_presets_button_rect(res), FlatWorldAction::OpenPresets),
        (flat_done_button_rect(res), FlatWorldAction::Done),
        (flat_cancel_button_rect(res), FlatWorldAction::Cancel),
    ] {
        if clicked(rect) {
            return Some(action);
        }
    }
    list.row_at(mouse_gui_x, mouse_gui_y).map(FlatWorldAction::SelectLayer)
}

/// Builds `GuiCreateFlatWorld` or `GuiFlatPresets` draw batches.
pub fn build_flat_world_screen(
    res: ScaledResolution,
    state: &FlatWorldState,
    mouse_x_px: f32,
    mouse_y_px: f32,
    elapsed_secs: f64,
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    if !is_valid_resolution(res) {
        return out;
    }

    let gui_width = res.scaled_width as i32;
    let gui_scale = res.scale_factor as f32;
    let mouse_gui = mouse_to_gui(res, mouse_x_px, mouse_y_px);
    let list = FlatList::new(res, state);
    list.draw(&mut out, res, state);

    if state.showing_presets {
        let preset_rect = (50, 40, (gui_width - 100).max(80), 20);
        state.preset_field.render_at(&mut out, res, preset_rect, elapsed_secs);

        // Exact GuiFlatPresets.java:92-94 labels (localized + Unicode)
        let presets_title = tr("createWorld.customize.presets.title", "Select a Preset");
        let presets_share = tr(
            "createWorld.customize.presets.share",
            "Want to share your preset with someone? Use the box below!",
        );
        let presets_list = tr(
            "createWorld.customize.presets.list",
            "Or use one of the presets below!",
        );
        let buttons = [
            Control::new(flat_use_preset_rect(res), tr("createWorld.customize.presets.select", "Use Preset")),
            Control::new(flat_cancel_presets_rect(res), tr("gui.cancel", "Cancel")),
        ];
        draw_controls(&mut out, mouse_gui, gui_scale, buttons.iter(), |out| {
            push_centered_title_screen(out, gui_width, 8, &presets_title, gui_scale);
            for (height, label) in [(30., &presets_share), (70., &presets_list)] {
                push_screen_text(out, 50. * gui_scale, height * gui_scale, gui_scale, label, LABEL_GRAY, true);
            }
        });
        out.prune_empty();
        return out;
    }

    let buttons = [
        Control::new(flat_remove_layer_rect(res), tr("createWorld.customize.flat.removeLayer", "Remove Layer"))
            .enabled(state.can_remove_layer()),
        Control::new(flat_presets_button_rect(res), tr("createWorld.customize.presets", "Presets")),
        Control::new(flat_done_button_rect(res), tr("gui.done", "Done")),
        Control::new(flat_cancel_button_rect(res), tr("gui.cancel", "Cancel")),
    ];
    draw_controls(&mut out, mouse_gui, gui_scale, buttons.iter(), |out| {
        let flat_title = tr("createWorld.customize.flat.title", "Superflat Customization");
        let mat_hdr = tr("createWorld.customize.flat.tile", "Layer Material");
        let height_hdr = tr("createWorld.customize.flat.height", "Height");
        push_centered_title_screen(out, gui_width, 8, &flat_title, gui_scale);
        push_screen_text(out, (list.left as f32) * gui_scale, 32.0 * gui_scale, gui_scale, &mat_hdr, WHITE, true);
        let height_hdr_w = measure_unicode_text(1.0, &height_hdr);
        push_screen_text(
            out,
            ((list.left + FlatList::WIDTH) as f32 - height_hdr_w) * gui_scale,
            32.0 * gui_scale,
            gui_scale,
            &height_hdr,
            WHITE,
            true,
        );
    });
    out.prune_empty();
    out
}
