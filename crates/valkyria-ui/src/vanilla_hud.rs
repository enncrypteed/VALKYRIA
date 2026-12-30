//! Minecraft 1.8.9 HUD layout and GUI scaling. Sprite coordinates refer to
//! the 256×256 widgets and icons sheets unless otherwise stated.

use crate::quad::{UiDrawList, measure_text};
use crate::screens::push_item_durability_bar;

/// Visual item descriptor for one slot of the 9-slot vanilla hotbar.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HotbarSlot {
    /// Non-zero item identifier (`0` means empty slot).
    pub item_id: u16,
    /// Stack count (`> 1` renders a bottom-right count number).
    pub count: u8,
    /// Optional `[u0, v0, u1, v1]` sprite atlas UV for rendering an item icon.
    pub uv: Option<[f32; 4]>,
    /// Atlas kind: `0` = ItemAtlas, `1` = BlockAtlas, `2` = 3D Isometric BlockIconAtlas.
    pub atlas_kind: u8,
    /// Tint color (for textured icons) or fallback block swatch color when `uv` is `None`.
    pub color: [f32; 4],
    /// Optional second sprite layer drawn directly on top (e.g. potion glass over tinted liquid).
    pub overlay_uv: Option<[f32; 4]>,
    /// Multiplicative tint for [`Self::overlay_uv`].
    pub overlay_color: [f32; 4],
    /// Remaining durability fraction (`0.0..=1.0`) when damaged; `None` when undamaged or non-damageable.
    pub durability_frac: Option<f32>,
    /// `true` when the item should render an enchantment glint sheen overlay.
    pub has_glint: bool,
    /// Remaining item pickup/update pop animation ticks (`stack.animationsToGo - partialTicks`,
    /// `GuiIngame.java:812-824`). Values `<= 0.0` disable the bounce transform.
    pub pop_anim: f32,
}

/// Right-side vanilla sidebar scoreboard data (`GuiIngame.renderScoreboard`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScoreboardData {
    pub title: String,
    pub lines: Vec<String>,
}

/// Single chat line shown in the bottom-left vanilla `GuiNewChat` overlay.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatMessage {
    pub text: String,
    /// Age of this message in seconds (fades out over vanilla's 200-tick / 10.0s lifetime).
    pub age_secs: f32,
}

/// Side length of `widgets.png` and `icons.png` in pixels.
pub const GUI_SHEET_SIZE: f32 = 256.0;

/// XP level text color (`0x80FF20`).
pub const XP_LEVEL_COLOR: [f32; 4] = [128.0 / 255.0, 255.0 / 255.0, 32.0 / 255.0, 1.0];

/// Negative alpha requests the same item mask used by container icons.
pub const ITEM_GLINT_MASK_COLOR: [f32; 4] = crate::quad::ITEM_GLINT_MASKED_COLOR;

/// Demo expiration in world ticks (`GuiIngame.renderDemo`).
pub const DEMO_TOTAL_TICKS: i64 = 120_500;

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// Converts a GUI sprite from sheet pixels to normalized `[u0, v0, u1, v1]`.
#[inline]
pub const fn sprite_uv(u: u32, v: u32, w: u32, h: u32) -> [f32; 4] {
    let inv = 1.0 / GUI_SHEET_SIZE;
    [
        (u as f32) * inv,
        (v as f32) * inv,
        ((u + w) as f32) * inv,
        ((v + h) as f32) * inv,
    ]
}

/// Hotbar background in `widgets.png`.
pub const UV_HOTBAR: [f32; 4] = sprite_uv(0, 0, 182, 22);
/// Active hotbar slot selector in `widgets.png`.
pub const UV_HOTBAR_SELECTOR: [f32; 4] = sprite_uv(0, 22, 24, 22);

/// Center crosshair in `icons.png`.
pub const UV_CROSSHAIR: [f32; 4] = sprite_uv(0, 0, 16, 16);
/// XP bar empty background in `icons.png`.
pub const UV_XP_BAR_BG: [f32; 4] = sprite_uv(0, 64, 182, 5);
/// Heart container outline in `icons.png`.
pub const UV_HEART_CONTAINER: [f32; 4] = sprite_uv(16, 0, 9, 9);
/// Full red heart in `icons.png`.
pub const UV_HEART_FULL: [f32; 4] = sprite_uv(52, 0, 9, 9);
/// Half red heart in `icons.png`.
pub const UV_HEART_HALF: [f32; 4] = sprite_uv(61, 0, 9, 9);
/// Full golden absorption heart in `icons.png`.
pub const UV_HEART_ABSORPTION_FULL: [f32; 4] = sprite_uv(160, 0, 9, 9);
/// Half golden absorption heart in `icons.png`.
pub const UV_HEART_ABSORPTION_HALF: [f32; 4] = sprite_uv(169, 0, 9, 9);
/// Full poison green heart in `icons.png`.
pub const UV_HEART_POISON_FULL: [f32; 4] = sprite_uv(88, 0, 9, 9);
/// Half poison green heart in `icons.png`.
pub const UV_HEART_POISON_HALF: [f32; 4] = sprite_uv(97, 0, 9, 9);
/// Full wither dark heart in `icons.png`.
pub const UV_HEART_WITHER_FULL: [f32; 4] = sprite_uv(124, 0, 9, 9);
/// Half wither dark heart in `icons.png`.
pub const UV_HEART_WITHER_HALF: [f32; 4] = sprite_uv(133, 0, 9, 9);
/// Hardcore heart container in `icons.png`.
pub const UV_HEART_HARDCORE_CONTAINER: [f32; 4] = sprite_uv(16, 45, 9, 9);
/// Full hardcore heart in `icons.png`.
pub const UV_HEART_HARDCORE_FULL: [f32; 4] = sprite_uv(52, 45, 9, 9);
/// Half hardcore heart in `icons.png`.
pub const UV_HEART_HARDCORE_HALF: [f32; 4] = sprite_uv(61, 45, 9, 9);
/// Full hardcore golden absorption heart in `icons.png`.
pub const UV_HEART_HARDCORE_ABSORPTION_FULL: [f32; 4] = sprite_uv(160, 45, 9, 9);
/// Half hardcore golden absorption heart in `icons.png`.
pub const UV_HEART_HARDCORE_ABSORPTION_HALF: [f32; 4] = sprite_uv(169, 45, 9, 9);
/// Empty armor icon in `icons.png`.
pub const UV_ARMOR_EMPTY: [f32; 4] = sprite_uv(16, 9, 9, 9);
/// Half armor icon in `icons.png`.
pub const UV_ARMOR_HALF: [f32; 4] = sprite_uv(25, 9, 9, 9);
/// Full armor icon in `icons.png`.
pub const UV_ARMOR_FULL: [f32; 4] = sprite_uv(34, 9, 9, 9);
/// Food / hunger container in `icons.png`.
pub const UV_FOOD_CONTAINER: [f32; 4] = sprite_uv(16, 27, 9, 9);
/// Full hunger shank in `icons.png`.
pub const UV_FOOD_FULL: [f32; 4] = sprite_uv(52, 27, 9, 9);
/// Half hunger shank in `icons.png`.
pub const UV_FOOD_HALF: [f32; 4] = sprite_uv(61, 27, 9, 9);
/// Hunger potion effect food container in `icons.png`.
pub const UV_FOOD_HUNGER_CONTAINER: [f32; 4] = sprite_uv(133, 27, 9, 9);
/// Full green hunger-effect shank in `icons.png`.
pub const UV_FOOD_HUNGER_FULL: [f32; 4] = sprite_uv(88, 27, 9, 9);
/// Half green hunger-effect shank in `icons.png`.
pub const UV_FOOD_HUNGER_HALF: [f32; 4] = sprite_uv(97, 27, 9, 9);
/// Full underwater air bubble in `icons.png`.
pub const UV_BUBBLE_FULL: [f32; 4] = sprite_uv(16, 18, 9, 9);
/// Popping underwater air bubble in `icons.png`.
pub const UV_BUBBLE_POPPING: [f32; 4] = sprite_uv(25, 18, 9, 9);
/// Boss bar empty background in `icons.png`.
pub const UV_BOSS_BAR_BG: [f32; 4] = sprite_uv(0, 74, 182, 5);
/// Horse jump bar empty background in `icons.png`.
pub const UV_HORSE_JUMP_BAR_BG: [f32; 4] = sprite_uv(0, 84, 182, 5);
/// Blinking heart container outline in `icons.png` (`GuiIngame.java:567`).
pub const UV_HEART_CONTAINER_BLINK: [f32; 4] = sprite_uv(25, 0, 9, 9);
/// Hardcore blinking heart container in `icons.png`.
pub const UV_HEART_HARDCORE_CONTAINER_BLINK: [f32; 4] = sprite_uv(25, 45, 9, 9);
/// Mount heart container in `icons.png` (`GuiIngame.java:662`).
pub const UV_MOUNT_HEART_CONTAINER: [f32; 4] = sprite_uv(52, 9, 9, 9);
/// Full mount heart in `icons.png` (`GuiIngame.java:664`).
pub const UV_MOUNT_HEART_FULL: [f32; 4] = sprite_uv(88, 9, 9, 9);
/// Half mount heart in `icons.png` (`GuiIngame.java:668`).
pub const UV_MOUNT_HEART_HALF: [f32; 4] = sprite_uv(97, 9, 9, 9);

/// Damage and healing flashes (`GuiIngame.java:478–495`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VanillaHudHealthTracker {
    pub player_health: i32,
    pub last_player_health: i32,
    pub last_system_time_ms: i64,
    pub health_update_counter: i64,
}

impl VanillaHudHealthTracker {
    /// Returns `(blinking, previous_health)`. Damage flashes for 20 ticks and
    /// healing for 10. After a second without changes, the two health values agree.
    pub fn update(
        &mut self,
        health: f32,
        hurt_resistant_time: i32,
        update_counter: i32,
        system_time_ms: i64,
    ) -> (bool, i32) {
        let health_int = if health.is_finite() {
            health.ceil() as i32
        } else {
            0
        };
        let uc = update_counter as i64;
        let blinking = self.health_update_counter > uc
            && ((self.health_update_counter - uc) / 3) % 2 == 1;

        if health_int < self.player_health && hurt_resistant_time > 0 {
            self.last_system_time_ms = system_time_ms;
            self.health_update_counter = uc + 20;
        } else if health_int > self.player_health && hurt_resistant_time > 0 {
            self.last_system_time_ms = system_time_ms;
            self.health_update_counter = uc + 10;
        }

        if system_time_ms - self.last_system_time_ms > 1000 {
            self.player_health = health_int;
            self.last_player_health = health_int;
            self.last_system_time_ms = system_time_ms;
        }

        self.player_health = health_int;
        (blinking, self.last_player_health)
    }
}

/// Remaining demo time or the expiration message.
pub fn format_demo_timer(total_world_time: i64) -> String {
    if total_world_time >= DEMO_TOTAL_TICKS {
        crate::i18n_bridge::tr("demo.demoExpired", "Demo time has expired!").into_owned()
    } else {
        let remaining_ticks = (DEMO_TOTAL_TICKS - total_world_time).max(0) as i32;
        let total_secs = remaining_ticks / 20;
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        let elapsed = format!("{mins}:{secs:02}");
        crate::i18n_bridge::tr_fmt("demo.remainingTime", "Remaining time: %s", &[&elapsed])
    }
}

/// Texture atlas bound when drawing a [`TexturedUiBatch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UiTexture {
    /// Solid colored quads (`uv.x < 0.0`, no texture sampling needed).
    Solid,
    /// `textures/font/ascii.png` (16x16 glyph grid).
    FontAscii,
    /// `textures/gui/widgets.png` (256x256).
    GuiWidgets,
    /// `textures/gui/icons.png` (256x256).
    GuiIcons,
}

/// A single texture-keyed GPU draw list ready for a `wgpu` draw call.
#[derive(Clone, Debug)]
pub struct TexturedUiBatch {
    pub texture: UiTexture,
    pub list: UiDrawList,
}

impl TexturedUiBatch {
    #[inline]
    pub fn new(texture: UiTexture, list: UiDrawList) -> Self {
        Self { texture, list }
    }
}

/// Separate per-texture draw lists produced by the vanilla 1.8.9 HUD builder.
///
/// Recommended draw order: `widgets` -> `item_icons`/`block_icons`/`block_iso_icons` ->
/// `crosshair` (vanilla inversion blend `OneMinusDstColor, OneMinusSrcColor`) -> `icons` ->
/// `solid` -> `font`.
#[derive(Clone, Debug, Default)]
pub struct VanillaHudBatches {
    pub chat_wings: UiDrawList,
    pub chat_faces: Vec<(u64,UiDrawList)>,
    pub widgets: UiDrawList,
    pub icons: UiDrawList,
    /// Dedicated center crosshair batch (`icons.png`, `(0, 0, 16, 16)`) rendered with vanilla
    /// 1.8.9 `GL_ONE_MINUS_DST_COLOR, GL_ONE_MINUS_SRC_COLOR` inversion blending (`GuiIngame.java:127`).
    pub crosshair: UiDrawList,
    pub solid: UiDrawList,
    pub font: UiDrawList,
    pub font_unicode04: UiDrawList,
    /// Full 256-page BMP Unicode glyph draw lists (`unicode_page_00.png..ff.png`, excluding
    /// page `0x04` which routes to `font_unicode04`) for HUD chat, scoreboards, boss bars, and
    /// held-item tooltips (`FontRenderer.java:150-218`).
    pub font_unicode_pages: std::collections::BTreeMap<u8, UiDrawList>,
    pub item_icons: UiDrawList,
    pub block_icons: UiDrawList,
    pub block_iso_icons: UiDrawList,
}

impl VanillaHudBatches {
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn with_capacity() -> Self {
        Self {
            chat_wings: UiDrawList::new(),
            chat_faces: Vec::new(),
            widgets: UiDrawList::with_capacity(16),
            icons: UiDrawList::with_capacity(96),
            crosshair: UiDrawList::with_capacity(2),
            solid: UiDrawList::with_capacity(32),
            font: UiDrawList::with_capacity(128),
            font_unicode04: UiDrawList::with_capacity(32),
            font_unicode_pages: std::collections::BTreeMap::new(),
            item_icons: UiDrawList::with_capacity(18),
            block_icons: UiDrawList::with_capacity(9),
            block_iso_icons: UiDrawList::with_capacity(9),
        }
    }

    /// Resets all draw lists while retaining allocated capacity for zero-allocation frame reuse.
    #[inline]
    pub fn clear(&mut self) {
        self.chat_wings.clear();
        self.chat_faces.clear();
        self.widgets.clear();
        self.icons.clear();
        self.crosshair.clear();
        self.solid.clear();
        self.font.clear();
        self.font_unicode04.clear();
        for list in self.font_unicode_pages.values_mut() {
            list.clear();
        }
        self.item_icons.clear();
        self.block_icons.clear();
        self.block_iso_icons.clear();
    }

    /// Consumes `self` into an ordered array of [`TexturedUiBatch`]es in painter's order.
    #[inline]
    pub fn into_batches(self) -> [TexturedUiBatch; 4] {
        [
            TexturedUiBatch::new(UiTexture::GuiWidgets, self.widgets),
            TexturedUiBatch::new(UiTexture::GuiIcons, self.icons),
            TexturedUiBatch::new(UiTexture::Solid, self.solid),
            TexturedUiBatch::new(UiTexture::FontAscii, self.font),
        ]
    }
}

/// Exact port of `net.minecraft.client.gui.ScaledResolution` (1.8.9).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaledResolution {
    pub display_width: u32,
    pub display_height: u32,
    pub scaled_width: u32,
    pub scaled_height: u32,
    pub scaled_width_d: f64,
    pub scaled_height_d: f64,
    pub scale_factor: u32,
}

impl ScaledResolution {
    /// Computes the exact Minecraft 1.8.9 integer GUI scale factor and scaled virtual dimensions.
    ///
    /// - `gui_scale_setting == 0`: Auto (largest integer scale keeping virtual size >= 320x240).
    /// - `gui_scale_setting == 1..=3`: Small / Normal / Large (capped by >= 320x240 constraint).
    /// - `force_unicode`: when `true`, forces an even scale factor (unless `scale_factor == 1`).
    pub fn new(
        display_width: u32,
        display_height: u32,
        gui_scale_setting: u32,
        force_unicode: bool,
    ) -> Self {
        let mut scale_factor = 1u32;
        let max_scale = if gui_scale_setting == 0 {
            1000
        } else {
            gui_scale_setting
        };

        while scale_factor < max_scale
            && display_width / (scale_factor + 1) >= 320
            && display_height / (scale_factor + 1) >= 240
        {
            scale_factor += 1;
        }

        if force_unicode && scale_factor % 2 != 0 && scale_factor != 1 {
            scale_factor -= 1;
        }

        let scaled_width_d = (display_width as f64) / (scale_factor as f64);
        let scaled_height_d = (display_height as f64) / (scale_factor as f64);
        let scaled_width = scaled_width_d.ceil() as u32;
        let scaled_height = scaled_height_d.ceil() as u32;

        Self {
            display_width,
            display_height,
            scaled_width,
            scaled_height,
            scaled_width_d,
            scaled_height_d,
            scale_factor,
        }
    }
}

/// Computes Minecraft 1.8.9 `ScaledResolution` with `force_unicode = false`.
#[inline]
pub fn calc_gui_scale(width: u32, height: u32, gui_scale_setting: u32) -> ScaledResolution {
    ScaledResolution::new(width, height, gui_scale_setting, false)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HotbarStyle {
    pub background: [u8;4],
    pub accent: [u8;3],
    /// In hundredths of a slot so idle HUDs retain a stable cache key.
    pub selector: u16,
    pub size:u8,
    pub gap:u8,
    pub border:u8,
    pub edge:[u8;3],
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct SidebarStyle {
    pub size:u8, pub x:u8, pub y:u8, pub gap:u8, pub alpha:u8,
    pub title_alpha:u8, pub pos:Option<[f32;2]>,pub title:bool,pub compact:bool,pub auto:bool,pub hide:bool,
}

mod motion;
pub use motion::HudMotion;

/// Gameplay snapshot for rendering the vanilla 1.8.9 `GuiIngame` HUD.
#[derive(Clone, Debug, PartialEq)]
pub struct VanillaHudState {
    pub motion: HudMotion,
    pub custom_hotbar: Option<HotbarStyle>,
    pub sidebar_style: Option<SidebarStyle>,
    pub chat_layout:Option<crate::game_hud::ChatLayout>,
    pub chat_gap:u8,
    pub chat_bg:Option<u8>,
    /// Active hotbar slot index (`0..=8`).
    pub selected_slot: u8,
    /// 9-slot hotbar items (for optional item swatches & stack counts).
    pub hotbar: [HotbarSlot; 9],
    /// Whether to draw the vanilla 16x16 center crosshair (`icons.png`).
    pub show_crosshair: bool,
    /// Whether survival HUD elements (health, armor, food, air, XP bar) are shown.
    pub show_survival_bars: bool,
    /// Current health (`0.0..=max_health`, vanilla default `20.0`).
    pub health: f32,
    /// Maximum health (vanilla default `20.0`).
    pub max_health: f32,
    /// Golden absorption hearts (`0.0..=20.0`).
    pub absorption: f32,
    /// Total armor value (`0..=20`).
    pub armor: u32,
    /// Food level (`0..=20`).
    pub food_level: u32,
    /// Experience bar progress (`0.0..=1.0`).
    pub xp_progress: f32,
    /// Current experience level (`> 0` renders green `#80FF20` level text above XP bar).
    pub xp_level: u32,
    /// Whether the player is submerged in water (renders air bubbles above hunger bar).
    pub underwater: bool,
    /// Remaining air ticks (`0..=300`, vanilla max `300`).
    pub air_ticks: i32,
    /// Remaining oxygen/air (`0..=300`, vanilla max `300`; renders air bubbles whenever `< 300`).
    pub air: i32,
    /// Whether the player has the Poison status effect (green hearts at `(88, 0)`).
    pub is_poisoned: bool,
    /// Whether the player has the Wither status effect (dark hearts at `(124, 0)`).
    pub is_withered: bool,
    /// Whether the world is in Hardcore mode (fanged hearts at `y = 45`).
    pub is_hardcore: bool,
    /// Whether the player has the Hunger status effect (green shanks at `(88, 27)`).
    pub is_hunger_effect: bool,
    /// Optional active boss name rendered centered above the top-center boss health bar.
    pub boss_name: Option<String>,
    /// Normalized remaining boss health fraction in `0.0..=1.0`.
    pub boss_health_frac: f32,
    /// Optional mounted horse jump charge in `0.0..=1.0`; replaces the XP bar when `Some`.
    pub horse_jump_bar: Option<f32>,
    /// Optional vanilla sidebar scoreboard (skipped when lines are empty).
    pub scoreboard: ScoreboardData,
    /// Optional vanilla bottom-left chat messages.
    pub chat_lines: Vec<ChatMessage>,
    pub chat_wings: Vec<bool>,
    pub chat_heads: Vec<Option<u64>>,
    pub group_chat_heads: bool,
    pub chat_enter: f32,
    pub chat_added: usize,
    pub chat_scroll_fraction: f32,
    pub chat_match: Option<usize>,
    /// Client tick counter (`GuiIngame.updateCounter`) driving low-health jitter, regen bounce, and hunger jitter.
    pub update_counter: i32,
    /// Whether health hearts are currently blinking (`GuiIngame.java:479`).
    pub heart_blinking: bool,
    /// Previous health integer drawn behind current hearts while `heart_blinking == true` (`GuiIngame.java:495`).
    pub last_player_health: i32,
    /// Whether the player has the Regeneration potion effect (bounces one heart up `-2px`).
    pub is_regenerating: bool,
    /// Current food saturation level (`<= 0.0` enables vanilla hunger bar jitter).
    pub food_saturation: f32,
    /// Optional mounted living entity health; when `Some`, replaces the food bar with mount hearts (`GuiIngame.java:638-674`).
    pub mount_health: Option<f32>,
    /// Mounted living entity maximum health (default `20.0`, capped at 30 hearts = `60.0`).
    pub mount_max_health: f32,
    /// Boats and minecarts also hide the food bar, even without mount health.
    pub riding_vehicle: bool,
    /// Optional held item display name rendered above the hotbar (`GuiIngame.renderSelectedItem`).
    pub held_item_name: Option<String>,
    /// Whether the held item has a custom anvil name (prepends `§o` italic per `GuiIngame.java:359-361`).
    pub held_item_has_custom_name: bool,
    /// Remaining held item highlight ticks (`40..=0`; fades over last 10 ticks via `min(ticks * 256 / 10, 255)`).
    pub remaining_highlight_ticks: i32,
    /// Optional Demo mode total world time in ticks (`GuiIngame.renderDemo`; `None` outside demo mode).
    pub demo_world_time: Option<i64>,
    /// Whether the chat GUI (`GuiChat`) is currently open (`GuiNewChat.getChatOpen()`).
    pub chat_open: bool,
    /// Vanilla `gameSettings.chatOpacity` in `0.0..=1.0` (effective scale `chat_opacity * 0.9 + 0.1`).
    pub chat_opacity: f32,
    /// Current chat scroll offset in lines (`GuiNewChat.scrollPos`, used for open-chat scrollbar).
    pub chat_scroll_pos: usize,
    /// Total wrapped lines in `drawnChatLines` (used for open-chat scrollbar when `> drawn_count`).
    pub chat_total_lines: usize,
    /// Whether new messages arrived while scrolled up (`GuiNewChat.isScrolled`, switches scrollbar color to red `0xCC3333`).
    pub chat_is_scrolled: bool,
    /// Newest-first row, selected start and end in chat-local pixels.
    pub chat_highlights: Vec<(usize, f32, f32)>,
    /// Vanilla `gameSettings.chatVisibility` (`0` = Shown, `1` = Commands Only, `2` = Hidden).
    pub chat_visibility: u8,
    /// Vanilla `gameSettings.chatColours` (`false` strips `§` formatting codes when rendering chat).
    pub chat_colors: bool,
    /// Vanilla `gameSettings.chatScale` in `0.0..=1.0` (default `1.0`).
    pub chat_scale: f32,
    /// Vanilla `gameSettings.chatWidth` in `0.0..=1.0` (`floor(f * 280 + 40)`, default `1.0` -> `320px`).
    pub chat_width: f32,
    /// Vanilla `gameSettings.chatHeightFocused` in `0.0..=1.0` (`floor(f * 160 + 20)`, default `1.0` -> `180px` / 20 lines).
    pub chat_height_focused: f32,
    /// Vanilla `gameSettings.chatHeightUnfocused` in `0.0..=1.0` (`floor(f * 160 + 20)`, default `0.44366196` -> `90px` / 10 lines).
    pub chat_height_unfocused: f32,
    /// When `true` (Spectator mode `gamemode == 3`), hides hotbar & held-item name (`GuiIngame.java:105`).
    pub is_spectator: bool,
}

impl Default for VanillaHudState {
    fn default() -> Self {
        Self {
            selected_slot: 0,
            motion: HudMotion::default(),
            custom_hotbar: None,
            sidebar_style:None,
            chat_layout:None,
            chat_gap:0,
            chat_bg:None,
            hotbar: [HotbarSlot::default(); 9],
            show_crosshair: true,
            show_survival_bars: true,
            health: 20.0,
            max_health: 20.0,
            absorption: 0.0,
            armor: 0,
            food_level: 20,
            xp_progress: 0.0,
            xp_level: 0,
            underwater: false,
            air_ticks: 300,
            air: 300,
            is_poisoned: false,
            is_withered: false,
            is_hardcore: false,
            is_hunger_effect: false,
            boss_name: None,
            boss_health_frac: 0.0,
            horse_jump_bar: None,
            scoreboard: ScoreboardData::default(),
            chat_lines: Vec::new(),
            chat_wings: Vec::new(),
            chat_heads: Vec::new(), group_chat_heads:true, chat_enter:1., chat_added:0,
            chat_scroll_fraction:0., chat_match:None,
            update_counter: 0,
            heart_blinking: false,
            last_player_health: 20,
            is_regenerating: false,
            food_saturation: 5.0,
            mount_health: None,
            mount_max_health: 20.0,
            riding_vehicle: false,
            held_item_name: None,
            held_item_has_custom_name: false,
            remaining_highlight_ticks: 0,
            demo_world_time: None,
            chat_open: false,
            chat_opacity: 1.0,
            chat_scroll_pos: 0,
            chat_total_lines: 0,
            chat_is_scrolled: false,
            chat_highlights: Vec::new(),
            chat_visibility: 0,
            chat_colors: true,
            chat_scale: 1.0,
            chat_width: 1.0,
            chat_height_focused: 1.0,
            chat_height_unfocused: 0.44366196,
            is_spectator: false,
        }
    }
}

/// Groups HUD geometry by texture at the configured GUI scale.
pub fn build_vanilla_hud(
    display_width: u32,
    display_height: u32,
    gui_scale_setting: u32,
    state: &VanillaHudState,
) -> VanillaHudBatches {
    let mut batches = VanillaHudBatches::with_capacity();
    let res = calc_gui_scale(display_width, display_height, gui_scale_setting);
    build_vanilla_hud_into(&mut batches, res, state);
    batches
}

/// Rebuilds the HUD while retaining the existing draw buffers.
pub fn build_vanilla_hud_into(
    out: &mut VanillaHudBatches,
    res: ScaledResolution,
    state: &VanillaHudState,
) {
    build_hud(out, res, state, None);
}

/// Reuse the sidebar while chat, hearts, or hotbar items change. The caller
/// invalidates this on font reloads and ticks with obfuscated glyphs.
#[derive(Default)]
pub struct SidebarCache {
    key: Option<(ScaledResolution, Option<SidebarStyle>, ScoreboardData)>,
    batches: VanillaHudBatches,
    animation: Option<(motion::BoardMotion, f32)>,
    fades: Vec<SidebarFade>,
    width: f32,
}

// A changed line can contain score digits, style bars and Cyrillic glyphs.
// Other Unicode pages use the full draw path during an animation.
struct SidebarFade {
    start: [usize; 3],
    end: [usize; 3],
}

fn sidebar_lengths(out: &VanillaHudBatches) -> [usize; 3] {
    [out.font.vertices.len(), out.solid.vertices.len(), out.font_unicode04.vertices.len()]
}

impl SidebarCache {
    pub fn build_hud_into(&mut self, out: &mut VanillaHudBatches, res: ScaledResolution, state: &VanillaHudState) {
        build_hud(out, res, state, Some(self));
    }

    pub fn invalidate(&mut self) {
        self.key = None;
    }

    fn append(&mut self, out: &mut VanillaHudBatches, res: ScaledResolution, state: &VanillaHudState) {
        if state.scoreboard.lines.is_empty() {
            return;
        }
        let cached = self.key.as_ref().is_some_and(|(size, style, board)| {
            *size == res && *style == state.sidebar_style && *board == state.scoreboard
        });
        let anim = state.motion.board();
        let style = state.sidebar_style;
        let scale = res.scale_factor as f32 * style.map_or(1., |v| v.size.clamp(40, 250) as f32 / 100.);
        let mut redraw = !cached;
        match (self.animation, anim) {
            (None, None) => {}
            (Some((previous, t)), Some((current, p))) if cached && previous == current => {
                // In a fixed-size sidebar, the only motion for a replaced
                // line is a two-pixel slide and an opacity ramp.
                let fixed = !current.title_changed && !current.entering
                    && current.prev_width <= self.width
                    && current.prev_rows == state.scoreboard.lines.len().min(15) as f32
                    && current.offsets.iter().all(|&offset| offset == 0.)
                    && self.batches.font_unicode_pages.values().all(|list| list.is_empty());
                redraw = !fixed || line_slide(2., scale, t) != line_slide(2., scale, p);
                if !redraw && t != p {
                    let alpha = line_alpha(p);
                    let batches = &mut self.batches;
                    for span in &self.fades {
                        for (i, list) in [&mut batches.font, &mut batches.solid, &mut batches.font_unicode04]
                            .into_iter().enumerate()
                        {
                            for vertex in &mut list.vertices[span.start[i]..span.end[i]] {
                                vertex.color[3] = alpha;
                            }
                        }
                    }
                }
            }
            _ => redraw = true,
        }
        if redraw {
            self.batches.clear();
            self.fades.clear();
            self.width = draw_sidebar(
                &mut self.batches, res.scaled_width as i32, res.scaled_height as i32,
                res.scale_factor as f32, &state.scoreboard, style, &state.motion, Some(&mut self.fades),
            );
            if !cached {
                self.key = Some((res, style, state.scoreboard.clone()));
            }
        }
        self.animation = anim;
        out.solid.append(&self.batches.solid);
        out.font.append(&self.batches.font);
        out.font_unicode04.append(&self.batches.font_unicode04);
        for (&page, list) in &self.batches.font_unicode_pages {
            if !list.is_empty() {
                out.font_unicode_pages.entry(page).or_default().append(list);
            }
        }
    }
}

fn build_hud(
    out: &mut VanillaHudBatches,
    res: ScaledResolution,
    state: &VanillaHudState,
    sidebar: Option<&mut SidebarCache>,
) {
    out.clear();
    if res.display_width == 0 || res.display_height == 0 || res.scale_factor == 0 {
        return;
    }

    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    let gui_scale = res.scale_factor as f32;

    if !state.is_spectator {
        draw_vanilla_hotbar(out, gui_width, gui_height, gui_scale, state);
    }

    // The crosshair needs a separate batch for inverted blending.
    if state.show_crosshair {
        push_modal_rect(&mut out.crosshair, gui_width / 2 - 7, gui_height / 2 - 7, 16, 16, UV_CROSSHAIR, gui_scale);
    }

    let hotbar_offset = if state.is_spectator {
        0
    } else {
        state.custom_hotbar.map_or(0, |bar| (bar.size as i32 - 100) * 22 / 100)
    };
    let stats_y = gui_height - hotbar_offset;
    if state.show_survival_bars {
        draw_vanilla_player_stats(out, gui_width, stats_y, gui_scale, state);
    }

    // A horse jump meter takes the XP slot even in Creative.
    if state.horse_jump_bar.is_some() || state.show_survival_bars {
        draw_vanilla_xp_bar(out, gui_width, stats_y, gui_scale, state);
    }

    if !state.is_spectator {
        draw_vanilla_selected_item(out, gui_width, stats_y, gui_scale, state);
    }

    draw_vanilla_demo(out, gui_width, gui_scale, state);
    draw_vanilla_boss_bar(out, gui_width, gui_scale, state);
    if let Some(cache) = sidebar {
        cache.append(out, res, state);
    } else {
        draw_vanilla_scoreboard(
            out, gui_width, gui_height, gui_scale, &state.scoreboard, state.sidebar_style, &state.motion,
        );
    }
    draw_vanilla_chat(out, gui_width, gui_height, gui_scale, state);
}

/// F3 axes follow `OpenGlHelper.renderDirections(10)`. Rotate by
/// `R_x(-pitch) * R_y(yaw) * S(-1, -1, -1)`, then draw back to front
/// so the nearest axis covers the others at the center.
pub fn push_f3_debug_crosshair(
    out_solid: &mut UiDrawList,
    res: ScaledResolution,
    yaw_deg: f32,
    pitch_deg: f32,
) {
    if res.display_width == 0
        || res.display_height == 0
        || res.scale_factor == 0
        || !yaw_deg.is_finite()
        || !pitch_deg.is_finite()
    {
        return;
    }

    let gui_scale = res.scale_factor as f32;
    let cx = ((res.scaled_width as i32 / 2) as f32) * gui_scale;
    let cy = ((res.scaled_height as i32 / 2) as f32) * gui_scale;
    let arm_len = 10.0 * gui_scale;

    let yaw_rad = yaw_deg.to_radians();
    let pitch_rad = pitch_deg.to_radians();
    let (sin_y, cos_y) = yaw_rad.sin_cos();
    let (sin_p, cos_p) = pitch_rad.sin_cos();

    // Exact vanilla `R_x(-pitch) * R_y(+yaw) * S(-1, -1, -1)` applied to world basis vectors:
    //   x1 = -vx * cos_y - vz * sin_y
    //   y1 = -vy
    //   z1 =  vx * sin_y - vz * cos_y
    //   x2 =  x1
    //   y2 =  y1 * cos_p + z1 * sin_p
    //   z2 = -y1 * sin_p + z1 * cos_p   (+z2 = toward viewer, -z2 = away into screen)
    let project_axis = |vx: f32, vy: f32, vz: f32| -> (f32, f32, f32) {
        let x1 = -vx * cos_y - vz * sin_y;
        let y1 = -vy;
        let z1 = vx * sin_y - vz * cos_y;
        let y2 = y1 * cos_p + z1 * sin_p;
        let z2 = -y1 * sin_p + z1 * cos_p;
        (x1 * arm_len, y2 * arm_len, z2)
    };

    let (xx, xy, xz) = project_axis(1.0, 0.0, 0.0);
    let (yx, yy, yz) = project_axis(0.0, 1.0, 0.0);
    let (zx, zy, zz) = project_axis(0.0, 0.0, 1.0);

    let mut axes = [
        (xx, xy, xz, [1.0, 0.0, 0.0, 1.0]), // +X Red (East)
        (yx, yy, yz, [0.0, 1.0, 0.0, 1.0]), // +Y Green (Up)
        (zx, zy, zz, [0.0, 0.0, 1.0, 1.0]), // +Z Blue (South)
    ];
    // Painter's back-to-front sort: farthest (-z2) first, closest (+z2) last on top.
    axes.sort_by(|a, b| a.2.total_cmp(&b.2));

    let fg_thick = (0.5 * gui_scale).clamp(1.0, 2.0);
    let bg_thick = fg_thick + 2.0;

    // Pass 1: black outline backing (`GL11.glLineWidth(2.0F)` in `OpenGlHelper.renderDirections`)
    for &(dx, dy, _, _) in &axes {
        out_solid.push_solid_line(cx, cy, cx + dx, cy + dy, bg_thick, 1.0, BLACK);
    }
    // Pass 2: RGB axis foreground (`GL11.glLineWidth(1.0F)` in `OpenGlHelper.renderDirections`)
    for &(dx, dy, _, color) in &axes {
        out_solid.push_solid_line(cx, cy, cx + dx, cy + dy, fg_thick, 0.0, color);
    }
}

#[inline]
fn push_modal_rect(
    list: &mut UiDrawList,
    gx: i32,
    gy: i32,
    w: u32,
    h: u32,
    uv: [f32; 4],
    scale: f32,
) {
    list.push_textured_rect(
        (gx as f32) * scale,
        (gy as f32) * scale,
        (w as f32) * scale,
        (h as f32) * scale,
        uv,
        WHITE,
    );
}

/// Shared by the game HUD and the interactive settings sample.
pub(crate) fn draw_custom_hotbar(
    widgets: &mut UiDrawList,
    style: HotbarStyle,
    hotbar_left_px: f32,
    hotbar_top_px: f32,
    hotbar_scale: f32,
) {
    let gap = style.gap as i32;
    let bg = style.background.map(|c| c as f32 / 255.);
    let [r, g, b] = style.accent.map(|c| c as f32 / 255.);
    let slot_step_px = (20 + gap) as f32 * hotbar_scale;
    let selector_left_px = hotbar_left_px + style.selector as f32 * 0.01 * slot_step_px;
    let edge = style.edge.map(|v| v as f32 / 255.);
    let border = [edge[0], edge[1], edge[2], 1.];
    let border_px = style.border as f32 * hotbar_scale * 0.5;
    for i in 0..9 {
        let slot_left_px = hotbar_left_px + i as f32 * slot_step_px;
        widgets.push_rect(slot_left_px, hotbar_top_px, 20. * hotbar_scale, 22. * hotbar_scale, bg);
        if border_px > 0. {
            for dx in [0., 20. * hotbar_scale - border_px] {
                widgets.push_rect(slot_left_px + dx, hotbar_top_px, border_px, 22. * hotbar_scale, border);
            }
            for dy in [0., 22. * hotbar_scale - border_px] {
                widgets.push_rect(slot_left_px, hotbar_top_px + dy, 20. * hotbar_scale, border_px, border);
            }
        } else if i > 0 && gap == 0 {
            widgets.push_rect(
                slot_left_px - 0.5 * hotbar_scale,
                hotbar_top_px + 4. * hotbar_scale,
                hotbar_scale,
                14. * hotbar_scale,
                [1., 1., 1., bg[3] * 0.22],
            );
        }
    }
    widgets.push_rect(
        selector_left_px,
        hotbar_top_px + hotbar_scale,
        20. * hotbar_scale,
        20. * hotbar_scale,
        [r, g, b, 0.22],
    );
    widgets.push_rect(selector_left_px, hotbar_top_px, 20. * hotbar_scale, 1.5 * hotbar_scale, [r, g, b, 1.]);
    widgets.push_rect(
        selector_left_px,
        hotbar_top_px + 21. * hotbar_scale,
        20. * hotbar_scale,
        hotbar_scale,
        [r, g, b, 0.68],
    );
}

fn draw_vanilla_hotbar(
    out: &mut VanillaHudBatches,
    gui_width: i32,
    gui_height: i32,
    gui_scale: f32,
    state: &VanillaHudState,
) {
    let gui_center_x = gui_width / 2;

    let zoom = state.custom_hotbar.map_or(1., |v| v.size.clamp(70, 140) as f32 * 0.01);
    let gap = state.custom_hotbar.map_or(0, |v| v.gap as i32);
    let hotbar_center_x = (gui_center_x as f32 / zoom).round() as i32;
    let hotbar_bottom = (gui_height as f32 / zoom).round() as i32;
    let hotbar_scale = gui_scale * zoom;
    let slot_left = hotbar_center_x - 90 - gap * 4;
    let bar_top = hotbar_bottom - 22;
    if let Some(style) = state.custom_hotbar {
        draw_custom_hotbar(
            &mut out.widgets, style, slot_left as f32 * hotbar_scale, bar_top as f32 * hotbar_scale, hotbar_scale,
        );
    } else {
        push_modal_rect(&mut out.widgets, hotbar_center_x - 91, bar_top, 182, 22, UV_HOTBAR, hotbar_scale);
        out.widgets.push_textured_rect(
            state.motion.selector_x(state.selected_slot, hotbar_center_x as f32, hotbar_scale),
            (bar_top - 1) as f32 * hotbar_scale,
            24. * hotbar_scale,
            22. * hotbar_scale,
            UV_HOTBAR_SELECTOR,
            WHITE,
        );
    }

    for (idx, slot) in state.hotbar.iter().enumerate() {
        if slot.item_id == 0 {
            continue;
        }
        let item_x = slot_left + (idx as i32) * (20 + gap) + 2;
        let item_y = bar_top + 3;
        if let Some(uv) = slot.uv {
            // Pickup animation pivots 12 px below the top of the icon (GuiIngame.java:812–824).
            let (rx, ry, rw, rh) = if slot.pop_anim.is_finite() && slot.pop_anim > 0.0 {
                let f = 1.0 + slot.pop_anim / 5.0;
                let sx = 1.0 / f;
                let sy = (f + 1.0) * 0.5;
                let px = (item_x as f32) + 8.0;
                let py = (item_y as f32) + 12.0;
                (
                    (px - 8.0 * sx) * hotbar_scale,
                    (py - 12.0 * sy) * hotbar_scale,
                    16.0 * sx * hotbar_scale,
                    16.0 * sy * hotbar_scale,
                )
            } else {
                (
                    (item_x as f32) * hotbar_scale,
                    (item_y as f32) * hotbar_scale,
                    16.0 * hotbar_scale,
                    16.0 * hotbar_scale,
                )
            };
            let target = match slot.atlas_kind {
                1 => &mut out.block_icons,
                2 => &mut out.block_iso_icons,
                _ => &mut out.item_icons,
            };
            crate::components::items::push_item_layers(
                target,
                [rx, ry, rw, rh],
                uv,
                slot.color,
                slot.overlay_uv,
                slot.overlay_color,
                slot.has_glint,
            );
        }
        if let Some(frac) = slot.durability_frac {
            push_item_durability_bar(&mut out.solid, item_x, item_y, frac, hotbar_scale);
        }
        if slot.count > 1 {
            let text = slot.count.to_string();
            let tw = measure_text(1.0, &text);
            let tx = ((item_x + 19 - 2) as f32 - tw) * hotbar_scale;
            let ty = ((item_y + 6 + 3) as f32) * hotbar_scale;
            out.font.push_text(tx, ty, hotbar_scale, &text, WHITE, true);
        }
    }
}

fn lift_icons(list: &mut UiDrawList, start: usize, height: f32) {
    if height > 0. {
        let offset = height.round();
        for vertex in &mut list.vertices[start..] {
            vertex.pos[1] -= offset;
        }
    }
}

fn draw_vanilla_player_stats(
    out: &mut VanillaHudBatches,
    gui_width: i32,
    gui_height: i32,
    gui_scale: f32,
    state: &VanillaHudState,
) {
    let left = gui_width / 2 - 91;
    let right = gui_width / 2 + 91;
    let top = gui_height - 39;

    let max_health = if state.max_health.is_finite() && state.max_health > 0.0 {
        state.max_health
    } else {
        20.0
    };
    let health_clamped = if state.health.is_finite() {
        state.health.clamp(0.0, max_health)
    } else {
        0.0
    };
    let health_int = health_clamped.ceil() as i32;
    // Exact GuiIngame.java:506: float f1 = (float)MathHelper.ceiling_float_int(entityplayer.getAbsorptionAmount());
    let absorption = if state.absorption.is_finite() && state.absorption > 0.0 {
        state.absorption.ceil()
    } else {
        0.0
    };

    // Exact GuiIngame.java:496 RNG seed: this.rand.setSeed(this.updateCounter * 312871)
    let mut rand = valkyria_core::JavaLcg::new((state.update_counter.wrapping_mul(312_871)) as i64);

    // Exact GuiIngame.java:507-509 row layout math
    let health_rows = (((max_health + absorption) / 2.0 / 10.0).ceil() as i32).max(1);
    let row_height = (10 - (health_rows - 2)).max(3);
    let armor_y = top - (health_rows - 1) * row_height - 10;

    // Exact GuiIngame.java:512-515 regeneration heart bounce index
    let regen_heart_idx = if state.is_regenerating {
        let cycle = ((max_health + 5.0).ceil() as i32).max(1);
        state.update_counter.rem_euclid(cycle)
    } else {
        -1
    };

    // Armor bar: when armor > 0, 10 icons at (left + i*8, armor_y) — GuiIngame.java:519-534
    let armor = state.armor.min(20) as i32;
    if armor > 0 {
        for i in 0..10i32 {
            let ax = left + i * 8;
            let uv = if i * 2 + 1 < armor {
                UV_ARMOR_FULL
            } else if i * 2 + 1 == armor {
                UV_ARMOR_HALF
            } else {
                UV_ARMOR_EMPTY
            };
            let start=out.icons.vertices.len();
            push_modal_rect(&mut out.icons, ax, armor_y, 9, 9, uv, gui_scale);
            lift_icons(&mut out.icons,start,state.motion.armor(i)*gui_scale);
        }
    }

    // Health + Absorption hearts: exact GuiIngame.java:538-595
    // Precedence matches Java: Poison (+36) else if Wither (+72); Hardcore v=45; Blink container u=25 & prev health +54/+63.
    let heart_v: u32 = if state.is_hardcore { 45 } else { 0 };
    let base_u: u32 = if state.is_poisoned {
        16 + 36
    } else if state.is_withered {
        16 + 72
    } else {
        16
    };
    let container_u: u32 = if state.heart_blinking { 16 + 9 } else { 16 };
    let heart_container_uv = sprite_uv(container_u, heart_v, 9, 9);
    let blink_full_uv = sprite_uv(base_u + 54, heart_v, 9, 9);
    let blink_half_uv = sprite_uv(base_u + 63, heart_v, 9, 9);
    let heart_full_uv = sprite_uv(base_u + 36, heart_v, 9, 9);
    let heart_half_uv = sprite_uv(base_u + 45, heart_v, 9, 9);
    let abs_full_uv = sprite_uv(160, heart_v, 9, 9);
    let abs_half_uv = sprite_uv(169, heart_v, 9, 9);

    let total_hearts = ((max_health + absorption) / 2.0).ceil() as i32;
    let mut abs_remaining = absorption;

    for i in (0..total_hearts).rev() {
        let row = (((i + 1) as f32) / 10.0).ceil() as i32 - 1;
        let hx = left + (i % 10) * 8;
        let mut hy = top - row * row_height;

        // Low-health jitter (`GuiIngame.java:554-556`)
        if health_int <= 4 {
            hy += rand.next_int(2);
        }
        // Regeneration bounce (`GuiIngame.java:558-560`)
        if i == regen_heart_idx {
            hy -= 2;
        }

        let start=out.icons.vertices.len();
        // Container (16 or 25 when blinking, 0 or 45 when hardcore, 9x9)
        push_modal_rect(&mut out.icons, hx, hy, 9, 9, heart_container_uv, gui_scale);

        // Previous health ghost pass during damage/heal blink (`GuiIngame.java:568-576`)
        if state.heart_blinking {
            if i * 2 + 1 < state.last_player_health {
                push_modal_rect(&mut out.icons, hx, hy, 9, 9, blink_full_uv, gui_scale);
            }
            if i * 2 + 1 == state.last_player_health {
                push_modal_rect(&mut out.icons, hx, hy, 9, 9, blink_half_uv, gui_scale);
            }
        }

        if abs_remaining > 0.0 {
            let uv = if (abs_remaining - absorption).abs() < f32::EPSILON
                && (absorption % 2.0 - 1.0).abs() < f32::EPSILON
            {
                abs_half_uv
            } else {
                abs_full_uv
            };
            push_modal_rect(&mut out.icons, hx, hy, 9, 9, uv, gui_scale);
            abs_remaining -= 2.0;
        } else if i * 2 + 1 < health_int {
            push_modal_rect(&mut out.icons, hx, hy, 9, 9, heart_full_uv, gui_scale);
        } else if i * 2 + 1 == health_int {
            push_modal_rect(&mut out.icons, hx, hy, 9, 9, heart_half_uv, gui_scale);
        }
        lift_icons(&mut out.icons,start,state.motion.health(i)*gui_scale);
    }

    // Food / Hunger bar OR Mounted living entity health — GuiIngame.java:598-674
    if let Some(mount_hp_raw) = state.mount_health {
        let mount_hp = if mount_hp_raw.is_finite() {
            mount_hp_raw.max(0.0).ceil() as i32
        } else {
            0
        };
        let mount_max = if state.mount_max_health.is_finite() && state.mount_max_health > 0.0 {
            state.mount_max_health
        } else {
            20.0
        };
        let mut remaining_hearts = (((mount_max + 0.5) as i32) / 2).min(30);
        let mut row_y = top;
        let mut hp_offset = 0i32;
        while remaining_hearts > 0 {
            let row_hearts = remaining_hearts.min(10);
            remaining_hearts -= row_hearts;
            for i in 0..row_hearts {
                let mx = right - i * 8 - 9;
                push_modal_rect(&mut out.icons, mx, row_y, 9, 9, UV_MOUNT_HEART_CONTAINER, gui_scale);
                if i * 2 + 1 + hp_offset < mount_hp {
                    push_modal_rect(&mut out.icons, mx, row_y, 9, 9, UV_MOUNT_HEART_FULL, gui_scale);
                }
                if i * 2 + 1 + hp_offset == mount_hp {
                    push_modal_rect(&mut out.icons, mx, row_y, 9, 9, UV_MOUNT_HEART_HALF, gui_scale);
                }
            }
            row_y -= 10;
            hp_offset += 20;
        }
    } else if !state.riding_vehicle {
        // Food / Hunger bar: 10 icons right-aligned at (sw/2 + 91 - i*8 - 9, top)
        // Hidden when riding a non-living vehicle (Boat/Minecart) per `GuiIngame.java:597-638`!
        let (food_container_uv, food_full_uv, food_half_uv) = if state.is_hunger_effect {
            (UV_FOOD_HUNGER_CONTAINER, UV_FOOD_HUNGER_FULL, UV_FOOD_HUNGER_HALF)
        } else {
            (UV_FOOD_CONTAINER, UV_FOOD_FULL, UV_FOOD_HALF)
        };
        let food = state.food_level.min(20) as i32;
        let jitter_food = state.food_saturation.is_finite()
            && state.food_saturation <= 0.0
            && state.update_counter.rem_euclid(food * 3 + 1) == 0;
        for i in 0..10i32 {
            let fy = if jitter_food {
                top + (rand.next_int(3) - 1)
            } else {
                top
            };
            let start=out.icons.vertices.len();
            let fx = right - i * 8 - 9;
            push_modal_rect(&mut out.icons, fx, fy, 9, 9, food_container_uv, gui_scale);

            if i * 2 + 1 < food {
                push_modal_rect(&mut out.icons, fx, fy, 9, 9, food_full_uv, gui_scale);
            } else if i * 2 + 1 == food {
                push_modal_rect(&mut out.icons, fx, fy, 9, 9, food_half_uv, gui_scale);
            }
            lift_icons(&mut out.icons,start,state.motion.food(i)*gui_scale);
        }
    }

    // Underwater air bubbles: exact GuiIngame.java:677-689 (`if (entityplayer.isInsideOfMaterial(Material.water))`)
    let bubble_y = armor_y;
    let show_bubbles = state.underwater;
    if show_bubbles {
        let raw_air = if state.air < 300 {
            state.air
        } else {
            state.air_ticks
        };
        let air = raw_air.clamp(0, 300);
        let full = (((air - 2) as f64) * 10.0 / 300.0).ceil().max(0.0) as i32;
        let popping = ((air as f64) * 10.0 / 300.0).ceil().max(0.0) as i32 - full;
        for i in 0..(full + popping) {
            let bx = right - i * 8 - 9;
            let uv = if i < full {
                UV_BUBBLE_FULL
            } else {
                UV_BUBBLE_POPPING
            };
            push_modal_rect(&mut out.icons, bx, bubble_y, 9, 9, uv, gui_scale);
        }
    }
}

fn draw_vanilla_xp_bar(
    out: &mut VanillaHudBatches,
    gui_width: i32,
    gui_height: i32,
    gui_scale: f32,
    state: &VanillaHudState,
) {
    let x = gui_width / 2 - 91;
    let y = gui_height - 32 + 3; // sh - 29

    // Mounted Horse Jump Bar replaces the XP bar & XP level number (`GuiIngame.java:149-156`)
    if let Some(jump_charge) = state.horse_jump_bar {
        push_modal_rect(&mut out.icons, x, y, 182, 5, UV_HORSE_JUMP_BAR_BG, gui_scale);
        let frac = if jump_charge.is_finite() {
            jump_charge.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let filled_w = ((frac * 183.0) as u32).min(182);
        if filled_w > 0 {
            push_modal_rect(
                &mut out.icons,
                x,
                y,
                filled_w,
                5,
                sprite_uv(0, 89, filled_w, 5),
                gui_scale,
            );
        }
        return;
    }

    // Empty XP bar background: (0, 64, 182, 5)
    push_modal_rect(&mut out.icons, x, y, 182, 5, UV_XP_BAR_BG, gui_scale);

    // Filled XP bar: (0, 69, filled_w, 5), exact Java: (int)(experience * (182 + 1))
    let filled_w = state.motion.xp_width(state.xp_progress);
    if filled_w > 0 {
        push_modal_rect(
            &mut out.icons,
            x,
            y,
            filled_w,
            5,
            sprite_uv(0, 69, filled_w, 5),
            gui_scale,
        );
    }

    // XP level number with 4-way black outline: exact GuiIngame.java:339-352
    if state.xp_level > 0 {
        let text = state.xp_level.to_string();
        let text_w = measure_text(1.0, &text) as i32;
        let gx = (gui_width - text_w) / 2;
        let gy = gui_height - 31 - 4; // sh - 35

        out.font.push_text(((gx + 1) as f32) * gui_scale, (gy as f32) * gui_scale, gui_scale, &text, BLACK, false);
        out.font.push_text(((gx - 1) as f32) * gui_scale, (gy as f32) * gui_scale, gui_scale, &text, BLACK, false);
        out.font.push_text((gx as f32) * gui_scale, ((gy + 1) as f32) * gui_scale, gui_scale, &text, BLACK, false);
        out.font.push_text((gx as f32) * gui_scale, ((gy - 1) as f32) * gui_scale, gui_scale, &text, BLACK, false);
        // Foreground green (#80FF20)
        out.font
            .push_text((gx as f32) * gui_scale, (gy as f32) * gui_scale, gui_scale, &text, crate::quad::pack_color(32, XP_LEVEL_COLOR), false);
    }
}

/// Renders mixed CP437 ASCII + full 256-page BMP Unicode text into [`VanillaHudBatches`],
/// keeping page `0x04` (Cyrillic) in `out.font_unicode04` and all other pages in `out.font_unicode_pages`.
#[allow(clippy::too_many_arguments)]
fn push_hud_text(
    out: &mut VanillaHudBatches,
    x: f32,
    y: f32,
    scale: f32,
    text: &str,
    default_color: [f32; 4],
    shadow: bool,
) -> f32 {
    let w = crate::quad::push_unicode_text_paged(
        &mut out.font,
        &mut out.font_unicode_pages,
        Some(&mut out.solid),
        x,
        y,
        scale,
        text,
        default_color,
        shadow,
    );
    if let Some(p04) = out.font_unicode_pages.get_mut(&0x04)
        && !p04.is_empty()
    {
        let base = out.font_unicode04.vertices.len() as u32;
        out.font_unicode04.vertices.extend_from_slice(&p04.vertices);
        out.font_unicode04
            .indices
            .extend(p04.indices.iter().map(|&idx| idx + base));
        p04.clear();
    }
    w
}

fn draw_vanilla_selected_item(
    out: &mut VanillaHudBatches,
    gui_width: i32,
    gui_height: i32,
    gui_scale: f32,
    state: &VanillaHudState,
) {
    if state.remaining_highlight_ticks <= 0 {
        return;
    }
    let Some(ref raw_name) = state.held_item_name else {
        return;
    };
    if raw_name.is_empty() {
        return;
    }

    // Exact GuiIngame.renderSelectedItem lines 359-378:
    let display = if state.held_item_has_custom_name {
        format!("§o{raw_name}")
    } else {
        raw_name.clone()
    };
    let text_w = crate::quad::measure_unicode_text(1.0, &display) as i32;
    let x = (gui_width - text_w) / 2;
    let mut y = gui_height - 59;
    if !state.show_survival_bars {
        y += 14;
    }
    let alpha_u8 = ((state.remaining_highlight_ticks as f32) * 256.0 / 10.0) as i32;
    let alpha_u8 = alpha_u8.min(255);
    if alpha_u8 > 0 {
        push_hud_text(
            out,
            (x as f32) * gui_scale,
            (y as f32) * gui_scale,
            gui_scale,
            &display,
            [1.0, 1.0, 1.0, (alpha_u8 as f32) / 255.0],
            true,
        );
    }
}

fn draw_vanilla_demo(
    out: &mut VanillaHudBatches,
    gui_width: i32,
    gui_scale: f32,
    state: &VanillaHudState,
) {
    let Some(total_world_time) = state.demo_world_time else {
        return;
    };
    let text = format_demo_timer(total_world_time);
    let text_w = crate::quad::measure_unicode_text(1.0, &text) as i32;
    let x = gui_width - text_w - 10;
    push_hud_text(out, (x as f32) * gui_scale, 5.0 * gui_scale, gui_scale, &text, WHITE, true);
}

fn draw_vanilla_boss_bar(
    out: &mut VanillaHudBatches,
    gui_width: i32,
    gui_scale: f32,
    state: &VanillaHudState,
) {
    let Some(ref boss_name) = state.boss_name else {
        return;
    };
    if boss_name.is_empty() {
        return;
    }

    let bar_x = gui_width / 2 - 91;
    let bar_y = 12;
    push_modal_rect(&mut out.icons, bar_x, bar_y, 182, 5, UV_BOSS_BAR_BG, gui_scale);

    let filled_w = state.motion.boss_width(state.boss_health_frac);
    if filled_w > 0 {
        push_modal_rect(
            &mut out.icons,
            bar_x,
            bar_y,
            filled_w,
            5,
            sprite_uv(0, 79, filled_w, 5),
            gui_scale,
        );
    }

    // Exact GuiIngame.java:712: drawStringWithShadow(name, sw/2 - getStringWidth(name)/2, bar_y - 10, 0xFFFFFF)
    let name_w = crate::quad::measure_unicode_text(1.0, boss_name) as i32;
    let nx = ((gui_width / 2 - name_w / 2) as f32) * gui_scale;
    let ny = ((bar_y - 10) as f32) * gui_scale;
    push_hud_text(out, nx, ny, gui_scale, boss_name, crate::quad::pack_color(33, WHITE), true);
}

fn sidebar_lines(sb:&ScoreboardData)->Vec<&str>{
    let mut visible_lines: Vec<&str> = sb.lines.iter().map(String::as_str).collect();
    let all_scored = visible_lines.iter().all(|line| {
        line.rsplit_once('\t')
            .and_then(|(_, sc)| sc.trim().parse::<i32>().ok())
            .is_some()
    });
    if all_scored {
        visible_lines.sort_by(|a, b| {
            let sa = a.rsplit_once('\t').and_then(|(_, sc)| sc.trim().parse::<i32>().ok()).unwrap_or(0);
            let sb = b.rsplit_once('\t').and_then(|(_, sc)| sc.trim().parse::<i32>().ok()).unwrap_or(0);
            sb.cmp(&sa)
        });
    }
    if visible_lines.len() > 15 {
        visible_lines.truncate(15);
    }

    visible_lines
}
fn sidebar_width(sb:&ScoreboardData,visible_lines:&[&str])->i32{
    let mut max_w = crate::quad::measure_unicode_text(1.0, &sb.title) as i32;
    for &line in visible_lines {
        let w = if let Some((entry, score)) = line.rsplit_once('\t') {
            (crate::quad::measure_unicode_text(1.0, entry)
                + crate::quad::measure_unicode_text(1.0, ": ")
                + crate::quad::measure_unicode_text(1.0, score)) as i32
        } else {
            crate::quad::measure_unicode_text(1.0, line) as i32
        };
        max_w = max_w.max(w);
    }

    max_w
}

struct SidebarGeometry {
    base_width: i32,
    sidebar_scale:f32, viewport_height:i32, line_height:i32, max_w:i32, total_lines_h:i32,
    left_x:i32, right_x:i32, bottom_y:i32,
}

fn sidebar_geometry(gui_width:i32,gui_height:i32,gui_scale:f32,sb:&ScoreboardData,
    style:Option<SidebarStyle>,motion:&HudMotion,visible_lines:&[&str])->SidebarGeometry {
    let zoom = style.map_or(1., |v| v.size.clamp(40, 250) as f32 / 100.);
    let viewport_width = (gui_width as f32 / zoom) as i32;
    let viewport_height = (gui_height as f32 / zoom) as i32;
    let sidebar_scale = gui_scale * zoom;
    let line_height = 9 + style.map_or(0, |v| v.gap as i32);
    let base_width = sidebar_width(sb, visible_lines);
    let mut max_w = base_width;
    if let Some((b,p))=motion.board() {
        // Expand immediately to fit new glyphs. Ease the trailing edge back in.
        max_w+=((b.prev_width-max_w as f32).max(0.)*(1.-p)).round() as i32;
    }

    let total_lines_h = (visible_lines.len() as i32) * line_height;
    let top_margin = line_height + 1;
    let pos=style.and_then(|v|v.pos);
    let left_x = if let Some([px,_])=pos {
        2+(px*viewport_width as f32).round().clamp(0.,(viewport_width-max_w-4).max(0) as f32) as i32
    }else{style.map_or(viewport_width-max_w-3, |v| 2+(viewport_width-max_w-5).max(0)*v.x as i32/100)};
    let right_x = left_x + max_w + 2;
    let bottom_y = style.map_or(viewport_height / 2 + total_lines_h / 3, |v| {
        let low = (total_lines_h + if sb.title.is_empty(){0}else{top_margin}).min(viewport_height);
        if let Some([_,py])=pos {return (low+(py*viewport_height as f32).round() as i32).clamp(low,viewport_height)}
        (viewport_height / 2 + total_lines_h / 3 + (v.y as i32 - 50) * viewport_height / 100)
            .clamp(low, viewport_height)
    });
    SidebarGeometry {base_width,sidebar_scale,viewport_height,line_height,max_w,total_lines_h,left_x,right_x,bottom_y}
}

/// Stable bounds for adjacent widgets. Ignore the short entrance and reordering animation.
pub fn sidebar_bounds(res:ScaledResolution,sb:&ScoreboardData,style:SidebarStyle)->Option<[f32;4]> {
    let rows=sidebar_lines(sb);
    if rows.is_empty(){return None;}
    let g=sidebar_geometry(res.scaled_width as i32,res.scaled_height as i32,res.scale_factor as f32,
        sb,Some(style),&HudMotion::default(),&rows);
    let height=g.total_lines_h+if sb.title.is_empty(){0}else{g.line_height+1};
    Some([g.left_x-2,g.bottom_y-height,g.max_w+4,height].map(|n|n as f32*g.sidebar_scale))
}

pub(crate) fn draw_vanilla_scoreboard(
    out: &mut VanillaHudBatches,
    gui_width: i32,
    gui_height: i32,
    gui_scale: f32,
    sb: &ScoreboardData,
    style: Option<SidebarStyle>,
    motion:&HudMotion,
) {
    draw_sidebar(out, gui_width, gui_height, gui_scale, sb, style, motion, None);
}

fn line_slide(distance: f32, scale: f32, progress: f32) -> f32 {
    (distance * scale * (1. - progress)).round()
}

fn line_alpha(progress: f32) -> f32 {
    0.64 + 0.36 * progress
}

#[allow(clippy::too_many_arguments)]
fn draw_sidebar(
    out: &mut VanillaHudBatches,
    gui_width: i32,
    gui_height: i32,
    gui_scale: f32,
    sb: &ScoreboardData,
    style: Option<SidebarStyle>,
    motion: &HudMotion,
    mut fades: Option<&mut Vec<SidebarFade>>,
) -> f32 {
    // Raw scoreboard names beginning with # are filtered upstream. Team prefixes
    // can add # to a visible line, so keep formatted entries intact.
    let visible_lines=sidebar_lines(sb);
    if visible_lines.is_empty() {
        return 0.;
    }

    let SidebarGeometry {base_width, sidebar_scale, viewport_height, line_height, max_w, total_lines_h,
        left_x, right_x, bottom_y}=sidebar_geometry(gui_width,gui_height,gui_scale,sb,style,motion,&visible_lines);
    let anim=motion.board();
    let pos=style.and_then(|v|v.pos);
    let body_bg = [0.0, 0.0, 0.0, style.map_or(80. / 255., |v| v.alpha as f32 / 100.)];
    let title_bg = [0.0, 0.0, 0.0, style.map_or(96. / 255., |v| v.title_alpha as f32 / 100.)];
    let score_red = [1.0, 85.0 / 255.0, 85.0 / 255.0, 1.0];

    let mut body_top_y = bottom_y - total_lines_h;
    let mut title_shift=0.;
    let mut title_color=WHITE;
    if let Some((b,p))=anim {
        let residual=1.-p;
        if pos.is_none() {
            let delta=if b.entering {4.} else {((visible_lines.len() as f32-b.prev_rows)*line_height as f32*0.66).clamp(-8.,8.)};
            body_top_y=(body_top_y+(delta*residual).round() as i32).clamp(0,(viewport_height-total_lines_h).max(0));
        }
        if b.title_changed {title_shift=(residual*2.*sidebar_scale).round(); title_color[3]=0.72+0.28*p;}
    }
    if !sb.title.is_empty() {
        let title_y = body_top_y - line_height - 1;
        out.solid.push_rect(
            ((left_x - 2) as f32) * sidebar_scale,
            (title_y as f32) * sidebar_scale,
            ((right_x - (left_x - 2)) as f32) * sidebar_scale,
            (line_height as f32) * sidebar_scale,
            title_bg,
        );
        out.solid.push_rect(
            ((left_x - 2) as f32) * sidebar_scale,
            ((body_top_y - 1) as f32) * sidebar_scale,
            ((right_x - (left_x - 2)) as f32) * sidebar_scale,
            1.0 * sidebar_scale,
            body_bg,
        );
        let title_w = crate::quad::measure_unicode_text(1.0, &sb.title) as i32;
        push_hud_text(
            out,
            ((left_x + max_w / 2 - title_w / 2) as f32) * sidebar_scale,
            ((body_top_y - line_height) as f32) * sidebar_scale+title_shift,
            sidebar_scale,
            &sb.title,
            title_color,
            false,
        );
    }

    for (idx, line) in visible_lines.iter().enumerate() {
        let line_y = body_top_y + (idx as i32) * line_height;
        out.solid.push_rect(
            ((left_x - 2) as f32) * sidebar_scale,
            (line_y as f32) * sidebar_scale,
            ((right_x - (left_x - 2)) as f32) * sidebar_scale,
            (line_height as f32) * sidebar_scale,
            body_bg,
        );
        let baseline = line_y as f32 * sidebar_scale;
        let mut ink = WHITE;
        let mut score_red = score_red;
        let mut slide = 0.;
        let mut mark = None;
        if let Some((b, p)) = anim {
            // Moving adjacent glyphs vertically during a swap would overlap the two rows.
            let distance = if b.changed[idx] { 2. } else { b.offsets[idx].abs() * 1.5 };
            slide = line_slide(distance, sidebar_scale, p);
            if b.changed[idx] {
                mark = Some(sidebar_lengths(out));
                ink[3] = line_alpha(p);
                score_red[3] = ink[3];
            }
        }
        if let Some((entry, score)) = line.rsplit_once('\t') {
            push_hud_text(
                out,
                (left_x as f32) * sidebar_scale - slide,
                baseline,
                sidebar_scale,
                entry,
                ink,
                false,
            );
            let score_w = crate::quad::measure_unicode_text(1.0, score);
            let score_x = ((right_x as f32) - score_w) * sidebar_scale;
            push_hud_text(out, score_x - slide, baseline, sidebar_scale, score, score_red, false);
        } else {
            push_hud_text(
                out,
                (left_x as f32) * sidebar_scale - slide,
                baseline,
                sidebar_scale,
                line,
                ink,
                false,
            );
        }
        if let (Some(start), Some(spans)) = (mark, &mut fades) {
            spans.push(SidebarFade { start, end: sidebar_lengths(out) });
        }
    }
    base_width as f32
}

/// Converts chat width from the settings slider to 40–320 GUI pixels.
#[inline]
pub fn calculate_chatbox_width(chat_width: f32) -> i32 {
    let f = if chat_width.is_finite() {
        chat_width.clamp(0.0, 1.0)
    } else {
        1.0
    };
    (f * (320.0 - 40.0) + 40.0).floor() as i32
}

/// Converts chat height from the settings slider to 20–180 GUI pixels.
#[inline]
pub fn calculate_chatbox_height(chat_height: f32) -> i32 {
    let f = if chat_height.is_finite() {
        chat_height.clamp(0.0, 1.0)
    } else {
        1.0
    };
    (f * (180.0 - 20.0) + 20.0).floor() as i32
}

/// Strips legacy `§<code>` formatting sequences when `gameSettings.chatColours == false`
/// (`EnumChatFormatting.getTextWithoutFormattingCodes`).
fn strip_chat_formatting(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '§' {
            let _ = chars.next();
            continue;
        }
        out.push(ch);
    }
    out
}

pub const CHAT_WING_ADVANCE:f32=10.;

pub(crate) fn draw_vanilla_chat(out: &mut VanillaHudBatches, gui_width:i32, gui_height: i32, gui_scale: f32, state: &VanillaHudState) {
    // Exact GuiNewChat.java:36: skip drawing entirely when Chat Visibility is Hidden (2).
    if state.chat_visibility >= 2 {
        return;
    }
    let lines = &state.chat_lines;
    if lines.is_empty() {
        return;
    }

    let line_height = 9 + state.chat_gap as i32;
    const FADE_END: f64 = 10.0; // 200 ticks at 20 TPS (GuiNewChat.java:50)

    let chat_scale = if state.chat_scale.is_finite() { state.chat_scale.clamp(0.0, if state.chat_layout.is_some(){2.5}else{1.0}) } else { 1.0 };
    if chat_scale <= 0.0 {
        return;
    }

    // Exact GuiNewChat.java:297-321 line count and width scaled by chatScale.
    let chat_gui_height =
        calculate_chatbox_height(if state.chat_open { state.chat_height_focused } else { state.chat_height_unfocused });
    let max_visible = (chat_gui_height / line_height).max(1) as usize;
    let chat_gui_width = calculate_chatbox_width(state.chat_width) as f32;
    let chat_width = (chat_gui_width / chat_scale).ceil();
    let chat_pixel_scale = gui_scale * chat_scale;

    let chat_opacity = if state.chat_opacity.is_finite() { state.chat_opacity.clamp(0.0, 1.0) } else { 1.0 };
    let opacity_scale = chat_opacity * 0.9 + 0.1;

    // GuiIngame.java:262 translates (0, sh - 48), GuiNewChat.java:43 translates (2, 20) then scales by chat_scale.
    let (left,bottom) = state.chat_layout.map_or((2.,gui_height as f32-28.),|layout|{
        let [left,bottom,..]=layout.bounds(gui_width as f32,gui_height as f32,state.chat_gap,state.chat_open);
        (left,bottom)
    });
    let base_x_px = left * gui_scale;
    let base_y_px = bottom * gui_scale;
    let scroll_off = if state.chat_open { state.chat_scroll_pos.min(lines.len().saturating_sub(1)) } else { 0 };
    let end = lines.len().saturating_sub(scroll_off);
    let start = end.saturating_sub(max_visible + usize::from(state.chat_scroll_fraction>0.));
    let mut visible_rows = 0i32;
    let clip = state.chat_scroll_fraction>0. || state.chat_enter<1.;
    let start_quads = [out.solid.quad_count(),out.font.quad_count(),out.font_unicode04.quad_count(),out.chat_wings.quad_count()];
    let pages:Vec<_>=if clip {out.font_unicode_pages.iter().map(|(k,list)|(*k,list.quad_count())).collect()} else {Vec::new()};

    for (index,msg) in lines[start..end].iter().enumerate().rev() {
        let base_alpha_u8 = if state.chat_open {
            255i32
        } else {
            if !msg.age_secs.is_finite() || msg.age_secs < 0.0 || (msg.age_secs as f64) >= FADE_END {
                continue;
            }
            // Exact GuiNewChat.java:51-56 IEEE-754 double curve
            let t = ((1.0 - (msg.age_secs as f64) / FADE_END) * 10.0).clamp(0.0, 1.0);
            (255.0 * t * t) as i32
        };

        let arriving = start+index >= lines.len().saturating_sub(state.chat_added) && !state.chat_open;
        let entry_alpha = if arriving {state.chat_enter.max(0.03)} else {1.};
        let alpha_u8 = ((base_alpha_u8 as f32) * opacity_scale * entry_alpha) as i32;
        if alpha_u8 <= 3 {
            continue;
        }

        let gy_px = base_y_px - (((visible_rows + 1) * line_height) as f32) * chat_pixel_scale;
        let dy = if state.chat_open {state.chat_scroll_fraction} else {(1.-state.chat_enter)*state.chat_added.min(3) as f32};
        let gy_px = gy_px + (dy*line_height as f32*chat_pixel_scale).round();
        if gy_px < 0.0 {
            break;
        }
        let bg_alpha = state.chat_bg.map_or((alpha_u8 / 2) as f32 / 255., |a| a as f32 / 100. * alpha_u8 as f32 / 255.);
        let text_alpha = (alpha_u8 as f32) / 255.0;

        // GuiNewChat.java:66: drawRect(0, -row*9 - 9, width + 4, -row*9, (alpha_u8 / 2) << 24)
        out.solid.push_rect(
            base_x_px,
            gy_px,
            ((chat_width + 4.0) * chat_pixel_scale).min((gui_width as f32*gui_scale-base_x_px).max(0.)),
            (line_height as f32) * chat_pixel_scale,
            [0.0, 0.0, 0.0, bg_alpha],
        );
        if state.chat_match==Some(lines.len()-1-start-index) {
            out.solid.push_rect(base_x_px,gy_px,(chat_width+4.)*chat_pixel_scale,
                line_height as f32*chat_pixel_scale,[0.65,0.5,1.,0.24]);
        }
        let mut text_x=base_x_px;
        if let Some(key)=state.chat_heads.get(start+index).copied().flatten() {
            if !state.group_chat_heads || index==0 || state.chat_heads[start+index-1]!=Some(key) {
                let side=(8.*chat_pixel_scale).round().max(1.);
                let y=(gy_px+chat_pixel_scale*0.5).round();
                let mut face=UiDrawList::with_capacity(2);
                for uv in [crate::tab_and_overlays::tab_head_face_uv(false),crate::tab_and_overlays::tab_head_hat_uv(false)] {
                    face.push_textured_rect(text_x.round(),y,side,side,uv,[1.,1.,1.,text_alpha]);
                }
                out.chat_faces.push((key,face));
            }
            text_x+=10.*chat_pixel_scale;
        }
        if state.chat_wings.get(start+index).copied().unwrap_or(false) {
            let side=(8.*chat_pixel_scale).round().max(1.);
            let level=(chat_pixel_scale.round().clamp(1.,7.) as u32)*8;
            out.chat_wings.push_textured_rect(text_x.round(),
                (gy_px+chat_pixel_scale*0.5).round(),side,side,
                crate::tab_and_overlays::wing_uv(level),[1.,1.,1.,text_alpha]);
            text_x+=CHAT_WING_ADVANCE*chat_pixel_scale;
        }
        if state.chat_open
            && let Some(&(_, left, right)) =
                state.chat_highlights.iter().find(|&&(idx, _, _)| idx == scroll_off + visible_rows as usize)
        {
            out.solid.push_rect(
                text_x + left * chat_pixel_scale,
                gy_px,
                (right - left) * chat_pixel_scale,
                line_height as f32 * chat_pixel_scale,
                [0.26, 0.49, 0.96, 0.62],
            );
        }
        // GuiNewChat.java:68-69: strip § formatting when chatColours == false, then drawStringWithShadow
        let stripped;
        let display_text = if state.chat_colors {
            msg.text.as_str()
        } else {
            stripped = strip_chat_formatting(&msg.text);
            stripped.as_str()
        };
        push_hud_text(
            out,
            text_x,
            gy_px + chat_pixel_scale,
            chat_pixel_scale,
            display_text,
            [1.0, 1.0, 1.0, text_alpha],
            true,
        );
        visible_rows += 1;
    }

    if clip {
        let top=(base_y_px-(max_visible as f32)*line_height as f32*chat_pixel_scale).max(0.);
        let bottom=base_y_px;
        let trim=|list:&mut UiDrawList,start|crate::overlay_ui::clip_quads_y(list,start,top,bottom);
        trim(&mut out.solid,start_quads[0]);
        trim(&mut out.font,start_quads[1]);
        trim(&mut out.font_unicode04,start_quads[2]);
        trim(&mut out.chat_wings,start_quads[3]);
        for (_,face) in &mut out.chat_faces {trim(face,0);}
        for (page,list) in &mut out.font_unicode_pages {
            let start=pages.iter().find(|(k,_)|k==page).map_or(0,|v|v.1);
            trim(list,start);
        }
        visible_rows=visible_rows.min(max_visible as i32);
    }

    // Exact GuiNewChat.java:77-90 open-chat scrollbar when history exceeds visible lines
    if state.chat_open && visible_rows > 0 {
        let total = state.chat_total_lines.max(lines.len()) as i32;
        let total_px = total * line_height + total;
        let visible_px = visible_rows * line_height + visible_rows;
        if total_px != visible_px && total > 0 && total_px > 0 {
            let scroll_y = (state.chat_scroll_pos as i32) * visible_px / total;
            let bar_h = visible_px * visible_px / total_px;
            let bar_alpha = if scroll_y > 0 { 170.0 / 255.0 } else { 96.0 / 255.0 };
            // 13382451 = 0xCC3333 when isScrolled, 3355562 = 0x3333AA otherwise
            let bar_rgb = if state.chat_is_scrolled {
                [0xCC as f32 / 255.0, 0x33 as f32 / 255.0, 0x33 as f32 / 255.0]
            } else {
                [0x33 as f32 / 255.0, 0x33 as f32 / 255.0, 0xAA as f32 / 255.0]
            };
            // GuiNewChat.java:79 translates -3.0 from base_x=2.0 -> x = -1 (clamp >= 0 for display)
            let sb_x_px = (base_x_px - 3.0 * chat_pixel_scale).max(0.0);
            let sb_top_px = base_y_px - ((scroll_y + bar_h) as f32) * chat_pixel_scale;
            out.solid.push_rect(
                sb_x_px,
                sb_top_px,
                2.0 * chat_pixel_scale,
                (bar_h as f32) * chat_pixel_scale,
                [bar_rgb[0], bar_rgb[1], bar_rgb[2], bar_alpha],
            );
            // Highlight strip: 13421772 = 0xCCCCCC (1px right half)
            out.solid.push_rect(
                sb_x_px + chat_pixel_scale,
                sb_top_px,
                chat_pixel_scale,
                (bar_h as f32) * chat_pixel_scale,
                [0xCC as f32 / 255.0, 0xCC as f32 / 255.0, 0xCC as f32 / 255.0, bar_alpha],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad_uvs(list: &UiDrawList, quad_idx: usize) -> [f32; 4] {
        let base = quad_idx * 4;
        [
            list.vertices[base].uv[0],
            list.vertices[base].uv[1],
            list.vertices[base + 2].uv[0],
            list.vertices[base + 2].uv[1],
        ]
    }

    fn quad_rect(list: &UiDrawList, quad_idx: usize) -> [f32; 4] {
        let base = quad_idx * 4;
        let x0 = list.vertices[base].pos[0];
        let y0 = list.vertices[base].pos[1];
        let x1 = list.vertices[base + 2].pos[0];
        let y1 = list.vertices[base + 2].pos[1];
        [x0, y0, x1 - x0, y1 - y0]
    }

    #[test]
    fn vanilla_hud_air_bubbles_absorption_xp_outline_and_scoreboard_exact_189() {
        let res = calc_gui_scale(1280, 720, 0); // scale 3, 427x240
        let gui_width = res.scaled_width as i32; // 427
        let gui_height = res.scaled_height as i32; // 240
        let gui_scale = res.scale_factor as f32;

        let mut state = VanillaHudState::default();
        state.selected_slot = 8;
        state.health = 20.0;
        state.max_health = 20.0;
        state.absorption = 3.0; // 1 full + 1 half golden absorption heart on row 2
        state.armor = 20;
        state.food_level = 20;
        state.underwater = true;
        // air_ticks = 151 -> full = ceil((149*10)/300) = ceil(4.966) = 5, popping = ceil(151*10/300) - 5 = 6 - 5 = 1
        state.air_ticks = 151;
        state.xp_progress = 1.0;
        state.xp_level = 7;
        state.scoreboard = ScoreboardData {
            title: "SCORE".to_string(),
            lines: vec!["Steve".to_string(), "Alex".to_string()],
        };
        state.chat_lines = vec![ChatMessage {
            text: "Hello".to_string(),
            age_secs: 1.0,
        }];

        let batches = build_vanilla_hud(1280, 720, 0, &state);

        // Hotbar selector at slot 8: (sw/2 - 91 - 1 + 8*20, sh - 23, 24x22)
        assert_eq!(
            quad_rect(&batches.widgets, 1),
            [
                ((gui_width / 2 - 91 - 1 + 8 * 20) as f32) * gui_scale,
                ((gui_height - 23) as f32) * gui_scale,
                24.0 * gui_scale,
                22.0 * gui_scale
            ]
        );

        // With 20 max_health + 3 absorption -> 12 hearts -> 2 health rows -> row_height = 10, armor_y = sh - 59
        // Exact GuiIngame.java:509,684: air bubbles use `var18` (same Y as `armor_y` = sh - 59).
        let expected_armor_y = ((gui_height - 59) as f32) * gui_scale;
        let expected_bubble_y = expected_armor_y;
        let mut full_bubbles = 0;
        let mut popping_bubbles = 0;
        let mut abs_full = 0;
        let mut abs_half = 0;
        for q in 0..batches.icons.quad_count() {
            let uv = quad_uvs(&batches.icons, q);
            let rect = quad_rect(&batches.icons, q);
            if uv == UV_ARMOR_FULL {
                assert_eq!(rect[1], expected_armor_y);
            } else if uv == UV_BUBBLE_FULL {
                assert_eq!(rect[1], expected_bubble_y);
                full_bubbles += 1;
            } else if uv == UV_BUBBLE_POPPING {
                assert_eq!(rect[1], expected_bubble_y);
                // Popping bubble is index 5 (right-aligned): sw/2 + 91 - 5*8 - 9
                assert_eq!(rect[0], ((gui_width / 2 + 91 - 5 * 8 - 9) as f32) * gui_scale);
                popping_bubbles += 1;
            } else if uv == UV_HEART_ABSORPTION_FULL {
                abs_full += 1;
            } else if uv == UV_HEART_ABSORPTION_HALF {
                abs_half += 1;
            }
        }
        assert_eq!(full_bubbles, 5);
        assert_eq!(popping_bubbles, 1);
        assert_eq!(abs_full, 1);
        assert_eq!(abs_half, 1);

        // XP level "7" positioned at ((sw - text_w)/2, sh - 35) with 4 black outline passes + 1 green pass
        let text_w = measure_text(1.0, "7") as i32;
        let gx = (gui_width - text_w) / 2;
        let gy = gui_height - 35;
        assert_eq!(batches.font.vertices[0].pos, [((gx + 1) as f32) * gui_scale, (gy as f32) * gui_scale]);
        assert_eq!(batches.font.vertices[0].color, BLACK);
        assert_eq!(batches.font.vertices[4].pos, [((gx - 1) as f32) * gui_scale, (gy as f32) * gui_scale]);
        assert_eq!(batches.font.vertices[8].pos, [(gx as f32) * gui_scale, ((gy + 1) as f32) * gui_scale]);
        assert_eq!(batches.font.vertices[12].pos, [(gx as f32) * gui_scale, ((gy - 1) as f32) * gui_scale]);
        assert_eq!(batches.font.vertices[16].pos, [(gx as f32) * gui_scale, (gy as f32) * gui_scale]);
        assert_eq!(batches.font.vertices[16].color, XP_LEVEL_COLOR);

        // Scoreboard rects (title + 1px divider + 2 lines = 4 solid quads) + 1 chat solid quad = 5 solid quads
        assert_eq!(batches.solid.quad_count(), 5);
        // Chat rect at (2, sh - 28 - 9, 324, 9) matching GuiIngame.java:262 + GuiNewChat.java:43,66
        assert_eq!(
            quad_rect(&batches.solid, 4),
            [2.0 * gui_scale, ((gui_height - 37) as f32) * gui_scale, 324.0 * gui_scale, 9.0 * gui_scale]
        );
    }

    #[test]
    fn vanilla_hotbar_renders_durability_bar_and_alpha_masked_glint() {
        let res = calc_gui_scale(1280, 720, 0); // scale 3, 427x240
        let gui_width = res.scaled_width as i32;
        let gui_height = res.scaled_height as i32;
        let gui_scale = res.scale_factor as f32;

        let sword_uv = [0.0, 0.0, 0.0625, 0.0625];
        let block_uv = [0.125, 0.0, 0.1875, 0.0625];
        let iso_uv = [0.25, 0.0, 0.3125, 0.0625];

        let mut state = VanillaHudState::default();
        state.hotbar[0] = HotbarSlot {
            item_id: 276,
            count: 1,
            uv: Some(sword_uv),
            atlas_kind: 0,
            color: WHITE,
            durability_frac: Some(0.5),
            has_glint: true,
            ..HotbarSlot::default()
        };
        state.hotbar[1] = HotbarSlot {
            item_id: 1,
            count: 1,
            uv: Some(block_uv),
            atlas_kind: 1,
            color: WHITE,
            has_glint: true,
            ..HotbarSlot::default()
        };
        state.hotbar[2] = HotbarSlot {
            item_id: 49,
            count: 1,
            uv: Some(iso_uv),
            atlas_kind: 2,
            color: WHITE,
            has_glint: true,
            ..HotbarSlot::default()
        };

        let batches = build_vanilla_hud(1280, 720, 0, &state);
        // Glint belongs in the item atlas. Only the three durability quads use the solid batch.
        assert_eq!(batches.solid.quad_count(), 3);
        let item_x = gui_width / 2 - 90 + 2;
        let item_y = gui_height - 16 - 3;

        // Slot 0 (`atlas_kind = 0` -> `item_icons`): item quad + alpha-masked glint quad with SAME UV & sentinel color
        assert_eq!(batches.item_icons.quad_count(), 2);
        assert_eq!(quad_uvs(&batches.item_icons, 0), sword_uv);
        assert_eq!(quad_uvs(&batches.item_icons, 1), sword_uv);
        assert_eq!(
            quad_rect(&batches.item_icons, 1),
            [(item_x as f32) * gui_scale, (item_y as f32) * gui_scale, 16.0 * gui_scale, 16.0 * gui_scale]
        );
        for v in &batches.item_icons.vertices[4..8] {
            assert_eq!(v.color, ITEM_GLINT_MASK_COLOR);
            assert_eq!(v.color, [0.502, 0.251, 0.800, -1.0]);
        }

        // Slot 1 (`atlas_kind = 1` -> `block_icons`): block quad + alpha-masked glint quad
        assert_eq!(batches.block_icons.quad_count(), 2);
        assert_eq!(quad_uvs(&batches.block_icons, 1), block_uv);
        assert_eq!(batches.block_icons.vertices[4].color, ITEM_GLINT_MASK_COLOR);

        // Slot 2 (`atlas_kind = 2` -> `block_iso_icons`): iso block quad + alpha-masked glint quad
        assert_eq!(batches.block_iso_icons.quad_count(), 2);
        assert_eq!(quad_uvs(&batches.block_iso_icons, 1), iso_uv);
        assert_eq!(batches.block_iso_icons.vertices[4].color, ITEM_GLINT_MASK_COLOR);

        // Durability bar black bg at (item_x + 2, item_y + 13, 13, 2)
        assert_eq!(
            quad_rect(&batches.solid, 0),
            [((item_x + 2) as f32) * gui_scale, ((item_y + 13) as f32) * gui_scale, 13.0 * gui_scale, 2.0 * gui_scale]
        );
        // Durability bar dark trough 12x1
        assert_eq!(
            quad_rect(&batches.solid, 1),
            [((item_x + 2) as f32) * gui_scale, ((item_y + 13) as f32) * gui_scale, 12.0 * gui_scale, 1.0 * gui_scale]
        );
        // Durability bar colored fill at 50%: round(13 * 0.5) = 7px wide
        assert_eq!(
            quad_rect(&batches.solid, 2),
            [((item_x + 2) as f32) * gui_scale, ((item_y + 13) as f32) * gui_scale, 7.0 * gui_scale, 1.0 * gui_scale]
        );
    }

    #[test]
    fn vanilla_hud_poison_wither_hardcore_hunger_air_boss_and_horse_jump_bar() {
        // 1. Poison + Hunger effect + air < 300 + Boss bar + Horse jump bar
        let state = VanillaHudState {
            health: 15.0,
            max_health: 20.0,
            food_level: 17,
            air: 150,
            underwater: true,
            is_poisoned: true,
            is_hunger_effect: true,
            boss_name: Some("§5Ender Dragon".to_string()),
            boss_health_frac: 0.5,
            horse_jump_bar: Some(0.5),
            xp_progress: 0.8,
            xp_level: 42,
            ..VanillaHudState::default()
        };
        let batches = build_vanilla_hud(1280, 720, 0, &state);

        let mut poison_full = 0;
        let mut poison_half = 0;
        let mut hunger_full = 0;
        let mut hunger_half = 0;
        let mut bubbles = 0;
        let mut saw_boss_bg = false;
        let mut saw_boss_fill = false;
        let mut saw_jump_bg = false;
        let mut saw_jump_fill = false;
        let mut saw_xp_bg = false;

        for q in 0..batches.icons.quad_count() {
            let uv = quad_uvs(&batches.icons, q);
            if uv == UV_HEART_POISON_FULL {
                poison_full += 1;
            } else if uv == UV_HEART_POISON_HALF {
                poison_half += 1;
            } else if uv == UV_FOOD_HUNGER_FULL {
                hunger_full += 1;
            } else if uv == UV_FOOD_HUNGER_HALF {
                hunger_half += 1;
            } else if uv == UV_BUBBLE_FULL || uv == UV_BUBBLE_POPPING {
                bubbles += 1;
            } else if uv == UV_BOSS_BAR_BG {
                saw_boss_bg = true;
            } else if uv == sprite_uv(0, 79, 91, 5) {
                saw_boss_fill = true;
            } else if uv == UV_HORSE_JUMP_BAR_BG {
                saw_jump_bg = true;
            } else if uv == sprite_uv(0, 89, 91, 5) {
                saw_jump_fill = true;
            } else if uv == UV_XP_BAR_BG {
                saw_xp_bg = true;
            }
        }
        assert_eq!(poison_full, 7);
        assert_eq!(poison_half, 1);
        assert_eq!(hunger_full, 8);
        assert_eq!(hunger_half, 1);
        assert_eq!(bubbles, 5);
        assert!(saw_boss_bg && saw_boss_fill, "boss bar must render bg + purple fill");
        assert!(saw_jump_bg && saw_jump_fill, "horse jump bar must render bg + charge fill");
        assert!(!saw_xp_bg, "horse jump bar must replace XP bar");
        // Boss name "§5Ender Dragon" renders in font with purple color (shadow pass first, then fg)
        assert!(!batches.font.is_empty());
        assert_eq!(
            batches.font.vertices[12 * 4].color,
            [170.0 / 255.0, 0.0, 170.0 / 255.0, 1.0]
        );

        // 2. Wither + Hardcore + Absorption hearts (y = 45 row)
        let hc_state = VanillaHudState {
            health: 10.0,
            max_health: 20.0,
            absorption: 4.0,
            is_withered: true,
            is_hardcore: true,
            ..VanillaHudState::default()
        };
        let hc_batches = build_vanilla_hud(1280, 720, 0, &hc_state);
        let mut hc_containers = 0;
        let mut hc_wither = 0;
        let mut hc_abs = 0;
        for q in 0..hc_batches.icons.quad_count() {
            let uv = quad_uvs(&hc_batches.icons, q);
            if uv == UV_HEART_HARDCORE_CONTAINER {
                hc_containers += 1;
            } else if uv == sprite_uv(124, 45, 9, 9) {
                hc_wither += 1;
            } else if uv == UV_HEART_HARDCORE_ABSORPTION_FULL {
                hc_abs += 1;
            }
        }
        assert_eq!(hc_containers, 12);
        assert_eq!(hc_wither, 5);
        assert_eq!(hc_abs, 2);
    }

    #[test]
    fn gui_ingame_heart_blink_poison_precedence_regen_jitter_mount_selected_and_demo() {
        let res = calc_gui_scale(1280, 720, 0); // scale 3, 427x240
        let gui_width = res.scaled_width as i32;
        let gui_height = res.scaled_height as i32;
        let gui_scale = res.scale_factor as f32;

        // 1. Health tracker blink math (GuiIngame.java:479-495)
        let mut tracker = VanillaHudHealthTracker {
            player_health: 20,
            last_player_health: 20,
            last_system_time_ms: 1000,
            health_update_counter: 0,
        };
        let (_, prev) = tracker.update(14.0, 20, 100, 1200);
        assert_eq!(prev, 20);
        assert_eq!(tracker.health_update_counter, 120);
        // At tick 116: (120 - 116) / 3 = 1 -> 1 % 2 == 1 -> blinking!
        let (blinking, prev_blink) = tracker.update(14.0, 0, 116, 1500);
        assert!(blinking);
        assert_eq!(prev_blink, 20);

        // 2. Poison takes precedence over Wither + blinking containers & prev-health pass + regen bounce + mount health
        let state = VanillaHudState {
            health: 4.0, // <= 4 triggers low-health jitter
            max_health: 20.0,
            update_counter: 3, // regen bounce hits heart index 3 (3 % 25 = 3)
            heart_blinking: true,
            last_player_health: 10,
            is_poisoned: true,
            is_withered: true, // Poison must take precedence per GuiIngame.java:540-544!
            is_regenerating: true,
            mount_health: Some(25.0), // 12 full + 1 half mount heart across 2 rows
            mount_max_health: 30.0,   // 15 mount heart containers
            held_item_name: Some("Excalibur".to_string()),
            held_item_has_custom_name: true,
            remaining_highlight_ticks: 5, // alpha = 5 * 256 / 10 = 128
            demo_world_time: Some(DEMO_TOTAL_TICKS - 1200), // 60 seconds -> "1:00"
            ..VanillaHudState::default()
        };
        let batches = build_vanilla_hud(1280, 720, 0, &state);

        let mut blink_containers = 0;
        let mut poison_full = 0;
        let mut poison_blink_full = 0;
        let mut mount_containers = 0;
        let mut mount_full = 0;
        let mut mount_half = 0;
        let mut saw_regen_bounce = false;
        let heart_y_base = ((gui_height - 39) as f32) * gui_scale;
        let heart_3_x = ((gui_width / 2 - 91 + 3 * 8) as f32) * gui_scale;

        for q in 0..batches.icons.quad_count() {
            let uv = quad_uvs(&batches.icons, q);
            let rect = quad_rect(&batches.icons, q);
            if uv == UV_HEART_CONTAINER_BLINK {
                blink_containers += 1;
                // Heart 3 has regen bounce (-2px) and jitter (0 or +1px), so y < heart_y_base
                if (rect[0] - heart_3_x).abs() < 1e-3 && rect[1] < heart_y_base {
                    saw_regen_bounce = true;
                }
            } else if uv == UV_HEART_POISON_FULL {
                poison_full += 1;
            } else if uv == sprite_uv(52 + 54, 0, 9, 9) {
                poison_blink_full += 1;
            } else if uv == UV_MOUNT_HEART_CONTAINER {
                mount_containers += 1;
            } else if uv == UV_MOUNT_HEART_FULL {
                mount_full += 1;
            } else if uv == UV_MOUNT_HEART_HALF {
                mount_half += 1;
            }
        }
        assert_eq!(blink_containers, 10);
        assert_eq!(poison_full, 2);
        assert_eq!(poison_blink_full, 5);
        assert!(saw_regen_bounce, "regeneration heart must bounce upward by -2px");
        assert_eq!(mount_containers, 15);
        assert_eq!(mount_full, 12);
        assert_eq!(mount_half, 1);

        // Demo timer formatting
        assert_eq!(format_demo_timer(DEMO_TOTAL_TICKS - 1200), "Remaining time: 1:00");
        assert_eq!(format_demo_timer(DEMO_TOTAL_TICKS), "Demo time has expired!");
        assert!(!batches.font.is_empty());

        // 3. Creative mode held item name shifts +14px down (`sh - 45`) and horse jump bar still renders
        let creative = VanillaHudState {
            show_survival_bars: false,
            horse_jump_bar: Some(0.5),
            held_item_name: Some("Sword".to_string()),
            remaining_highlight_ticks: 40,
            ..VanillaHudState::default()
        };
        let c_batches = build_vanilla_hud(1280, 720, 0, &creative);
        assert!(
            (0..c_batches.icons.quad_count()).any(|q| quad_uvs(&c_batches.icons, q) == UV_HORSE_JUMP_BAR_BG),
            "horse jump bar must still render in Creative mode"
        );
        // Foreground quad of "Sword" (5 chars) starts at quad index 5 (quads 0..5 are drop shadow pass)
        let fg_rect = quad_rect(&c_batches.font, 5);
        assert!((fg_rect[1] - ((gui_height - 59 + 14) as f32) * gui_scale).abs() < 1e-3);

        // 4. Open chat with > visible lines emits vanilla scrollbar (2 solid quads beyond message backgrounds)
        let chat_state = VanillaHudState {
            chat_open: true,
            chat_scroll_pos: 2,
            chat_total_lines: 30,
            chat_is_scrolled: true,
            chat_lines: (0..12)
                .map(|i| ChatMessage {
                    text: format!("Msg {i}"),
                    age_secs: 50.0, // old messages still visible when chat_open == true!
                })
                .collect(),
            ..VanillaHudState::default()
        };
        let chat_batches = build_vanilla_hud(1280, 720, 0, &chat_state);
        // 12 chat_lines with chat_scroll_pos=2 shows 10 visible message background quads + 2 scrollbar quads = 12 solid quads
        assert_eq!(chat_batches.solid.quad_count(), 12);
    }

    #[test]
    fn phase8_fractional_absorption_ceil_and_vanilla_chat_settings() {
        // 1. Fractional absorption (`GuiIngame.java:506`: ceiling_float_int):
        //    2.5 -> ceil = 3.0 -> 1 full + 1 half golden absorption heart (NOT 2 full!)
        let mut st_2_5 = VanillaHudState::default();
        st_2_5.absorption = 2.5;
        let b_2_5 = build_vanilla_hud(1280, 720, 0, &st_2_5);
        let mut full = 0;
        let mut half = 0;
        for q in 0..b_2_5.icons.quad_count() {
            let uv = quad_uvs(&b_2_5.icons, q);
            if uv == UV_HEART_ABSORPTION_FULL {
                full += 1;
            } else if uv == UV_HEART_ABSORPTION_HALF {
                half += 1;
            }
        }
        assert_eq!(full, 1, "2.5 absorption (ceil=3) must draw 1 full golden heart");
        assert_eq!(half, 1, "2.5 absorption (ceil=3) must draw 1 half golden heart");

        // 0.25 -> ceil = 1.0 -> 0 full + 1 half golden absorption heart
        let mut st_0_25 = VanillaHudState::default();
        st_0_25.absorption = 0.25;
        let b_0_25 = build_vanilla_hud(1280, 720, 0, &st_0_25);
        let full_small = (0..b_0_25.icons.quad_count())
            .filter(|&q| quad_uvs(&b_0_25.icons, q) == UV_HEART_ABSORPTION_FULL)
            .count();
        let half_small = (0..b_0_25.icons.quad_count())
            .filter(|&q| quad_uvs(&b_0_25.icons, q) == UV_HEART_ABSORPTION_HALF)
            .count();
        assert_eq!(full_small, 0);
        assert_eq!(half_small, 1);

        // 2. Vanilla GuiNewChat formulas & settings:
        assert_eq!(calculate_chatbox_width(1.0), 320);
        assert_eq!(calculate_chatbox_width(0.0), 40);
        assert_eq!(calculate_chatbox_height(1.0), 180);
        assert_eq!(calculate_chatbox_height(0.44366196), 90);
        assert_eq!(calculate_chatbox_height(0.0), 20);

        // Hidden chat (chat_visibility = 2) renders zero chat quads
        let hidden = VanillaHudState {
            chat_visibility: 2,
            chat_lines: vec![ChatMessage {
                text: "§cSecret".to_string(),
                age_secs: 0.0,
            }],
            ..VanillaHudState::default()
        };
        let hidden_batches = build_vanilla_hud(1280, 720, 0, &hidden);
        assert_eq!(hidden_batches.solid.quad_count(), 0);
        assert_eq!(hidden_batches.font.quad_count(), 0);

        // chat_colors = false strips § formatting codes (renders white instead of red §c)
        let no_colors = VanillaHudState {
            chat_colors: false,
            chat_width: 0.5, // floor(0.5 * 280 + 40) = 180
            chat_scale: 0.5,
            chat_height_unfocused: 0.0, // floor(20) / 9 = 2 max lines
            chat_lines: vec![
                ChatMessage { text: "§cOne".to_string(), age_secs: 0.0 },
                ChatMessage { text: "§aTwo".to_string(), age_secs: 0.0 },
                ChatMessage { text: "§bThree".to_string(), age_secs: 0.0 },
            ],
            ..VanillaHudState::default()
        };
        let nc_batches = build_vanilla_hud(1280, 720, 0, &no_colors);
        // Unfocused height 0.0 -> 20px / 9 = 2 visible lines (2 solid bg quads)
        assert_eq!(nc_batches.solid.quad_count(), 2);
        // Foreground glyphs must be pure white (1, 1, 1) since §b/§a were stripped
        let fg_start = nc_batches.font.quad_count() - 3; // "Two" foreground pass (3 chars)
        let fg_color = nc_batches.font.vertices[fg_start * 4].color;
        assert!((fg_color[0] - 1.0).abs() < 1e-4 && (fg_color[1] - 1.0).abs() < 1e-4 && (fg_color[2] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn pass7_hotbar_pop_animation_and_non_living_vehicle_hides_food() {
        let mut state = VanillaHudState::default();
        state.hotbar[0] = HotbarSlot {
            item_id: 264,
            count: 4,
            uv: Some([0.0, 0.0, 1.0, 1.0]),
            atlas_kind: 0,
            color: [1.0; 4],
            pop_anim: 5.0, // f = 2.0 -> sx = 0.5 (w = 8), sy = 1.5 (h = 24)
            ..HotbarSlot::default()
        };
        state.riding_vehicle = true; // e.g. Boat or Minecart (mount_health == None)
        let batches = build_vanilla_hud(1280, 720, 0, &state); // scale = 3
        let gui_scale = 3.0;
        let rect = quad_rect(&batches.item_icons, 0);
        assert!((rect[2] - 8.0 * gui_scale).abs() < 1e-3, "pop_anim=5 must squish width to 8*s, got {}", rect[2]);
        assert!((rect[3] - 24.0 * gui_scale).abs() < 1e-3, "pop_anim=5 must stretch height to 24*s, got {}", rect[3]);
        // Food shanks must NOT be drawn when riding a non-living vehicle!
        let food_quads = (0..batches.icons.quad_count())
            .filter(|&q| quad_uvs(&batches.icons, q) == UV_FOOD_CONTAINER)
            .count();
        assert_eq!(food_quads, 0, "Riding Boat/Minecart must hide food bar (`GuiIngame.java:597-638`)");
    }

    #[test]
    fn hud_chat_and_scoreboard_route_full_bmp_unicode_pages() {
        let mut state = VanillaHudState::default();
        state.chat_lines.push(ChatMessage {
            text: "§6★ §fПривет §c❤".to_string(),
            age_secs: 0.0,
        });
        state.scoreboard = ScoreboardData {
            title: "§e§lBED WARS".to_string(),
            lines: vec!["§aRed ✓\t1".to_string()],
        };
        let batches = build_vanilla_hud(1280, 720, 3, &state);
        assert!(
            batches.font_unicode04.quad_count() > 0,
            "Cyrillic text in HUD chat must route to font_unicode04"
        );
        assert!(
            batches
                .font_unicode_pages
                .get(&0x26)
                .is_some_and(|l| l.quad_count() > 0),
            "Star '★' (U+2605) in HUD chat must route to unicode_page_26"
        );
        assert!(
            batches
                .font_unicode_pages
                .get(&0x27)
                .is_some_and(|l| l.quad_count() > 0),
            "Heart '❤' (U+2764) & Check '✓' (U+2713) in HUD must route to unicode_page_27"
        );
    }

    #[test]
    fn f3_debug_3d_rgb_axis_crosshair_projects_and_sorts_vanilla_directions() {
        let res = calc_gui_scale(1920, 1080, 0); // scale = 4, sw = 480, sh = 270
        let gui_scale = res.scale_factor as f32;
        let cx = ((res.scaled_width as i32 / 2) as f32) * gui_scale;
        let cy = ((res.scaled_height as i32 / 2) as f32) * gui_scale;
        let arm = 10.0 * gui_scale;

        let find_axis_quad = |list: &UiDrawList, color: [f32; 4]| -> (usize, [f32; 4]) {
            for q in 0..list.quad_count() {
                let c = list.vertices[q * 4].color;
                if (c[0] - color[0]).abs() < 1e-4
                    && (c[1] - color[1]).abs() < 1e-4
                    && (c[2] - color[2]).abs() < 1e-4
                {
                    let mut min_x = f32::INFINITY;
                    let mut min_y = f32::INFINITY;
                    let mut max_x = f32::NEG_INFINITY;
                    let mut max_y = f32::NEG_INFINITY;
                    for k in 0..4 {
                        let p = list.vertices[q * 4 + k].pos;
                        min_x = min_x.min(p[0]);
                        min_y = min_y.min(p[1]);
                        max_x = max_x.max(p[0]);
                        max_y = max_y.max(p[1]);
                    }
                    return (q, [min_x, min_y, max_x, max_y]);
                }
            }
            panic!("missing axis quad for color {color:?}");
        };

        // Facing south, +X points left and +Z draws behind both other axes.
        let mut south = UiDrawList::new();
        push_f3_debug_crosshair(&mut south, res, 0.0, 0.0);
        assert_eq!(south.quad_count(), 6, "3 black outlines + 3 RGB axes = 6 solid quads");
        for q in 0..3 {
            assert_eq!(south.vertices[q * 4].color, BLACK, "first 3 quads must be black outline");
        }
        let (rq, rb) = find_axis_quad(&south, [1.0, 0.0, 0.0, 1.0]);
        let (gq, gb) = find_axis_quad(&south, [0.0, 1.0, 0.0, 1.0]);
        let (bq, _) = find_axis_quad(&south, [0.0, 0.0, 1.0, 1.0]);
        assert!(bq < rq && bq < gq, "+Z pointing away into screen must sort behind +X and +Y");
        assert!((rb[0] - (cx - arm)).abs() < 1e-2, "+X Red must extend LEFT by 10*s when facing South");
        assert!((gb[1] - (cy - arm)).abs() < 1e-2, "+Y Green must extend UP by 10*s when level");

        // Facing north reverses +X and brings +Z to the front.
        let mut north = UiDrawList::new();
        push_f3_debug_crosshair(&mut north, res, 180.0, 0.0);
        let (rq_n, rb_n) = find_axis_quad(&north, [1.0, 0.0, 0.0, 1.0]);
        let (gq_n, _) = find_axis_quad(&north, [0.0, 1.0, 0.0, 1.0]);
        let (bq_n, _) = find_axis_quad(&north, [0.0, 0.0, 1.0, 1.0]);
        assert!(bq_n > rq_n && bq_n > gq_n, "+Z pointing toward viewer must sort on top");
        assert!((rb_n[2] - (cx + arm)).abs() < 1e-2, "+X Red must extend RIGHT by 10*s when facing North");

        // 3. Facing East (+X, yaw=-90, pitch=0): +Z Blue points RIGHT
        let mut east = UiDrawList::new();
        push_f3_debug_crosshair(&mut east, res, -90.0, 0.0);
        let (_, bb_e) = find_axis_quad(&east, [0.0, 0.0, 1.0, 1.0]);
        assert!((bb_e[2] - (cx + arm)).abs() < 1e-2, "+Z Blue must extend RIGHT by 10*s when facing East");

        // 4. Looking straight down while facing South (yaw=0, pitch=+90): +Z Blue points UP
        let mut down = UiDrawList::new();
        push_f3_debug_crosshair(&mut down, res, 0.0, 90.0);
        let (_, bb_d) = find_axis_quad(&down, [0.0, 0.0, 1.0, 1.0]);
        assert!((bb_d[1] - (cy - arm)).abs() < 1e-2, "+Z Blue must extend UP by 10*s when looking straight down facing South");
    }

    #[test]
    fn hypixel_scoreboard_with_emoji_entry_keys_emits_zero_question_marks() {
        let mut state = VanillaHudState::default();
        state.scoreboard = ScoreboardData {
            title: "§e§lARCADE GAMES".to_string(),
            lines: vec![
                "§712/10/26  §8L5\u{1F382}H\t11".to_string(),
                "  \u{1F389}\t10".to_string(),
                "§fCoins: §6335\u{1F4B0}\t3".to_string(),
                "§ewww.hypixel.ne\u{1F47E}t\t1".to_string(),
            ],
        };
        let batches = build_vanilla_hud(1280, 720, 3, &state);
        let qmark_uv = crate::quad::glyph_uv(b'?');
        for q in 0..batches.font.quad_count() {
            let v0 = batches.font.vertices[q * 4].uv;
            let v2 = batches.font.vertices[q * 4 + 2].uv;
            assert_ne!(
                [v0[0], v0[1], v2[0], v2[1]],
                qmark_uv,
                "Hypixel scoreboard non-BMP emoji keys must NEVER render '?' glyphs"
            );
        }
    }
}


#[test]
fn cached_sidebar_preserves_fades_reorders_and_resize() {
    let mut direct = VanillaHudBatches::default();
    let mut retained = VanillaHudBatches::default();
    let mut cache = SidebarCache::default();
    let mut previous = VanillaHudState::default();
    previous.scoreboard.title = "Scores".into();
    previous.scoreboard.lines = vec!["Top".into(), "B".into(), "C".into()];
    for (round, lines) in [
        ["Top", "§a§nPractice §r§lpoints", "C"],
        ["Top", "§b§mИгрок", "C"],
        ["§b§mИгрок", "C", "Top"],
        ["A", "B", "C"],
        ["A", "B", "§d紫色"],
    ].into_iter().enumerate() {
        let start = 1. + round as f64;
        let mut current = previous.clone();
        current.scoreboard.lines = lines.map(str::to_owned).into();
        current.motion = HudMotion::between(&previous, &current, start);
        for i in 0..=200 {
            current.motion.advance(start + i as f64 / 1000.);
            let res = ScaledResolution::new(1921, 1081, if i < 80 { 2 } else { 3 }, false);
            if i == 150 { cache.invalidate(); }
            build_vanilla_hud_into(&mut direct, res, &current);
            cache.build_hud_into(&mut retained, res, &current);
            for (a, b) in [
                (&direct.solid, &retained.solid),
                (&direct.font, &retained.font),
                (&direct.font_unicode04, &retained.font_unicode04),
            ] {
                assert!(a.vertex_bytes() == b.vertex_bytes(), "round={round} step={i}");
                assert_eq!(a.indices, b.indices);
            }
            for (key, a) in &direct.font_unicode_pages {
                if !a.is_empty() {
                    let b = &retained.font_unicode_pages[key];
                    assert!(a.vertex_bytes() == b.vertex_bytes());
                    assert_eq!(a.indices, b.indices);
                }
            }
        }
        previous = current;
    }
}
