//! Load one consistent set of textures, models, languages and audio metadata.
//! The highest-priority pack wins, with the vanilla archive as the fallback.
//! Rebuild dependent resources such as block icons from that same atlas.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use image::RgbaImage;
use serde::Deserialize;

use crate::block_icons::{
    BLOCK_ICON_TILE_SIZE, BlockIconAtlas, BlockIconEntry, BlockIconShape, banner_icon_key,
    build_block_icon_atlas_with_mobs, render_banner_icon_tile, render_resolved_item_into_gui,
    vanilla_item_model_name,
};
use crate::extra_entity_textures::{
    ArmorTextures, BANNER_PATTERN_PATHS, EntityVariantTextures,
    ExtraEntityAssetBundle, ExtraGuiTextures, SpecialWorldTextures,
};
use crate::extra_textures::{
    BiomeColormaps, ENCHANTED_ITEM_GLINT_TEXTURE_PATH, EnvironmentTextures, ExtendedMobTextures,
    MiscHudTextures, MobVariantTextures, PARTICLES_TEXTURE_PATH, PUMPKINBLUR_TEXTURE_PATH,
    SHADOW_TEXTURE_PATH, SPLASHES_TEXT_PATH, UnicodeFontAssets, VIGNETTE_TEXTURE_PATH, parse_splashes,
};
pub use crate::extra_textures::{
    TextureMcmeta, compute_ascii_char_widths, compute_sga_char_widths,
    load_biome_colormaps_from_pack_stack, load_texture_mcmeta_for,
};
use crate::flipbook::{
    AtlasDomain, BLOCK_TEXTURES_PREFIX, FlipbookAnimator, ITEM_TEXTURES_PREFIX,
};
use crate::i18n::{
    I18n, LanguageInfo, discover_assets_dir, discover_languages_with_assets_dir,
};
use crate::models::{ItemCameraTransforms, ModelResolver, RawBlockModel, TransformType};
use crate::resource_packs::{
    MergedSoundEvent, ResourcePackError, ResourcePackStack,
    SOUNDS_JSON_ASSET_PATH, SoundEntryType, merge_sounds_json_layer, parse_sounds_json,
};
use crate::stitcher::build_stitched_atlas_from_stack;
use crate::{
    AssetError, BlockAtlas, RgbaTexture, VANILLA_MOB_SKIN_PATHS, VanillaGuiTextures,
    VanillaMobTextures, VanillaScreenTextures, vanilla_missing_texture,
};

const GUI_TEXTURES_PREFIX: &str = "assets/minecraft/textures/gui/";
const GLINT_TEXTURE_PATH: &str = ENCHANTED_ITEM_GLINT_TEXTURE_PATH;

/// Complete, atomic snapshot of all 12 vanilla Minecraft 1.8.9 resource domains produced by a
/// single reload pass over a [`ResourcePackStack`].
pub struct ResourceReloadSnapshot {
    /// Stitched power-of-two block texture atlas preserving native sprite resolutions.
    pub block_atlas: Arc<BlockAtlas>,
    /// Exact `(x_px, y_px, w_px, h_px)` pixel rects for every tile in `block_atlas`.
    pub block_tile_rects: HashMap<String, (u32, u32, u32, u32)>,
    /// Clamped mipmap level for `block_atlas` (`TextureMap.java:122-140`).
    pub block_effective_mipmaps: u32,

    /// Stitched power-of-two item texture atlas preserving native sprite resolutions.
    pub item_atlas: Arc<BlockAtlas>,
    /// Exact `(x_px, y_px, w_px, h_px)` pixel rects for every tile in `item_atlas`.
    pub item_tile_rects: HashMap<String, (u32, u32, u32, u32)>,
    /// Clamped mipmap level for `item_atlas` (`TextureMap.java:122-140`).
    pub item_effective_mipmaps: u32,

    /// Pre-rendered 64×64 3D isometric GUI block icons re-baked from the active `block_atlas`,
    /// `mob_textures`, `biome_colormaps`, entity chest/banner textures, and overlaid JSON models.
    pub block_icon_atlas: Arc<BlockIconAtlas>,

    /// Core GUI, ASCII bitmap font, and Steve skin textures (`widgets.png`, `icons.png`, `ascii.png`, `steve.png`).
    pub gui_textures: Arc<VanillaGuiTextures>,
    /// Core 15 vanilla container GUI and title/options screen textures.
    pub screen_textures: Arc<VanillaScreenTextures>,
    /// Every non-panorama PNG under `assets/minecraft/textures/gui/` (all 37 vanilla GUI PNGs +
    /// any custom pack additions), keyed by path relative to `assets/minecraft/textures/gui/`.
    pub gui_all_textures: HashMap<String, RgbaTexture>,
    /// All 11 misc/HUD/font/explosion/footprint textures overlaid from `ResourcePackStack`.
    pub misc_hud_textures: Arc<MiscHudTextures>,
    /// Paired `.png.mcmeta` `"texture"` metadata for `vignette.png` (`blur`/`clamp`).
    pub vignette_mcmeta: TextureMcmeta,
    /// Paired `.png.mcmeta` `"texture"` metadata for `pumpkinblur.png` (`blur`/`clamp`).
    pub pumpkinblur_mcmeta: TextureMcmeta,
    /// Paired `.png.mcmeta` `"texture"` metadata for `shadow.png` (`blur`/`clamp`).
    pub shadow_mcmeta: TextureMcmeta,
    /// Paired `.png.mcmeta` `"texture"` metadata for `enchanted_item_glint.png` (`blur`/`clamp`).
    pub glint_mcmeta: TextureMcmeta,

    /// Core 15 vanilla mob skins overlaid from `ResourcePackStack`.
    pub mob_textures: Arc<VanillaMobTextures>,
    /// Extended 18 mob/vehicle/chest_normal/sign textures overlaid from `ResourcePackStack`.
    pub extended_mobs: Arc<ExtendedMobTextures>,
    /// Additional 8 mob variant/overlay skins overlaid from `ResourcePackStack`.
    pub mob_variants: Arc<MobVariantTextures>,
    /// Complete 126-texture bundle of 12 armor layers, 12 special world/chest/painting/glint/book
    /// textures, 8 extra GUI textures, 55 entity variants, and 39 banner pattern masks.
    pub extra_entity_assets: Arc<ExtraEntityAssetBundle>,

    /// Sky, weather, particles, and 6-face panorama skybox textures.
    pub environment_textures: Arc<EnvironmentTextures>,
    /// Decoded `assets/minecraft/textures/particle/particles.png` (if present in stack).
    pub particles_texture: Option<Arc<RgbaTexture>>,
    /// Decoded `assets/minecraft/textures/misc/enchanted_item_glint.png` (if present in stack).
    pub glint_texture: Option<RgbaTexture>,

    /// Decoded grass and foliage biome colormaps (`256x256` in vanilla).
    pub biome_colormaps: Arc<BiomeColormaps>,
    /// Formatting (0..16), shadows (16..32), XP level and boss title.
    pub text_colors: [Option<u32>; 34],
    pub ascii_char_widths: [f32; 256],
    /// Per-glyph width table for all 256 Standard Galactic Alphabet slots computed from the
    /// active `ascii_sga.png` alpha-column scan (`FontRenderer.java:88-135`).
    pub sga_glyph_advances: [f32; 256],
    /// Full Unicode font assets (all present `unicode_page_XX.png` sheets, pre-decoded Cyrillic
    /// `unicode_page_04.png`, and 65536-byte `glyph_sizes.bin`).
    pub unicode_font: Arc<UnicodeFontAssets>,

    /// Live 20 TPS flipbook animator loaded across the entire `ResourcePackStack` (picking up
    /// both vanilla and custom pack `.png.mcmeta` animations).
    pub flipbooks: FlipbookAnimator,

    /// Ready-to-use vanilla `I18n` localization engine for `active_lang`.
    pub i18n: I18n,
    /// Active locale code (e.g. `"en_US"`, `"it_IT"`, `"ru_RU"`).
    pub active_lang: String,
    /// All languages discovered from vanilla `pack.mcmeta` + active resource packs, sorted by code.
    pub available_languages: Vec<LanguageInfo>,

    /// Merged `sounds.json` sound event definitions honoring `"replace": true` across base
    /// `.local/assets` and every `ResourcePackStack` layer.
    pub merged_sounds: HashMap<String, MergedSoundEvent>,

    /// Title screen splash lines from `assets/minecraft/texts/splashes.txt`.
    pub splashes: Vec<String>,
    /// Decoded `pack.png` icon thumbnails keyed by resource pack name.
    pub pack_icons: HashMap<String, RgbaTexture>,
    /// Loaded overlay pack names ordered highest priority first.
    pub active_pack_names: Vec<String>,
}

impl ResourceReloadSnapshot {
    /// Borrow both original color maps, excluding generated fallback textures.
    pub fn biome_pixels(&self) -> Option<(&[u8], &[u8])> {
        let maps = &self.biome_colormaps;
        if maps.missing_entries.iter().any(|k| matches!(k.as_str(), "colormap_grass" | "colormap_foliage")) {
            return None;
        }
        let (grass, foliage) = (&maps.grass.rgba, &maps.foliage.rgba);
        (grass.len() == 256 * 256 * 4 && foliage.len() == grass.len())
            .then_some((grass, foliage))
    }

    /// Only diagnostics and exporters need a serialized copy of the merged events.
    pub fn merged_sounds_json(&self) -> Option<String> {
        (!self.merged_sounds.is_empty()).then(|| serialize_merged_sounds_json(&self.merged_sounds))
    }
}

/// Build a unified [`ResourceReloadSnapshot`] across all 12 vanilla Minecraft 1.8.9 asset domains
/// from `base_jar` (`1.8.9.jar` / `client.zip`) and `pack_paths_highest_first` (highest-priority
/// user resource pack at index `0`).
pub fn build_resource_reload_snapshot(
    base_jar: &Path,
    pack_paths_highest_first: &[PathBuf],
    assets_dir: Option<&Path>,
    active_lang: &str,
    mipmap_levels: u32,
) -> Result<ResourceReloadSnapshot, AssetError> {
    let stack = ResourcePackStack::open_paths(base_jar, pack_paths_highest_first).map_err(map_pack_err)?;
    build_resource_reload_snapshot_from_stack(&stack, base_jar, assets_dir, active_lang, mipmap_levels)
}

/// Build a unified [`ResourceReloadSnapshot`] from an already-constructed [`ResourcePackStack`].
pub fn build_resource_reload_snapshot_from_stack(
    stack: &ResourcePackStack,
    base_jar: &Path,
    assets_dir: Option<&Path>,
    active_lang: &str,
    mipmap_levels: u32,
) -> Result<ResourceReloadSnapshot, AssetError> {
    // Stitch block and item atlases at native resolution via vanilla Stitcher.
    let mut stitched_blocks =
        build_stitched_atlas_from_stack(stack, BLOCK_TEXTURES_PREFIX, mipmap_levels);
    let mut stitched_items =
        build_stitched_atlas_from_stack(stack, ITEM_TEXTURES_PREFIX, mipmap_levels);

    // Load all flipbooks across the entire stack (base + custom pack `.png.mcmeta`).
    let (flipbooks, _skipped_flipbook_errors) = FlipbookAnimator::load_from_stack_lenient(stack);
    flipbooks.apply_initial_to_atlas(AtlasDomain::Blocks, &mut stitched_blocks.atlas);
    flipbooks.apply_initial_to_atlas(AtlasDomain::Items, &mut stitched_items.atlas);

    let block_atlas = Arc::new(stitched_blocks.atlas);
    let item_atlas = Arc::new(stitched_items.atlas);

    // Load ALL non-panorama GUI PNGs (all 37 vanilla GUI PNGs + pack additions) once.
    let gui_all_textures = load_all_gui_textures_from_stack(stack);
    let gui_textures = load_gui_textures_from_stack(stack, &gui_all_textures)?;
    let screen_textures = load_screen_textures_from_stack(stack, &gui_all_textures)?;
    let misc_hud_textures = load_misc_hud_textures_from_stack(stack, &gui_all_textures);

    // Load core mobs, extended mobs, mob variants, and the 126-texture extra entity bundle.
    let mob_textures = load_mob_textures_from_stack(stack)?;
    let load = |key: &str, path: &str, missing: &mut Vec<String>| {
        load_stack_texture_or_missing(stack, key, path, missing)
    };
    let extended_mobs = ExtendedMobTextures::load_with(load);
    let mob_variants = MobVariantTextures::load_with(load);
    let extra_entity_assets = load_extra_entity_assets_from_stack(stack, &gui_all_textures, &item_atlas.rules);

    // Environment, particles, and enchantment glint (+ paired `.png.mcmeta` `"texture"` flags).
    let environment_textures = EnvironmentTextures::load_with(load);
    let particles_texture = decode_stack_rgba_opt(stack, PARTICLES_TEXTURE_PATH);
    let glint_texture = decode_stack_rgba_opt(stack, GLINT_TEXTURE_PATH);
    let vignette_mcmeta = misc_hud_textures.vignette_mcmeta.clone();
    let pumpkinblur_mcmeta = misc_hud_textures.pumpkinblur_mcmeta.clone();
    let shadow_mcmeta = misc_hud_textures.shadow_mcmeta.clone();
    let glint_mcmeta = load_texture_mcmeta_for(stack, GLINT_TEXTURE_PATH);

    // Biome colormaps (`grass.png` & `foliage.png`).
    let biome_colormaps = load_biome_colormaps_from_pack_stack(stack);
    // Icons depend on the newly stitched atlas, mob textures and biome colors.
    let block_icon_atlas = Arc::new(bake_block_icon_atlas_from_stack(
        stack,
        &block_atlas,
        &mob_textures,
        &extended_mobs,
        &extra_entity_assets,
        &biome_colormaps,
    ));

    // Font metrics: ASCII & SGA widths (`FontRenderer.java:88-135`), all Unicode pages, & `glyph_sizes.bin`.
    let mut ascii_char_widths = compute_ascii_char_widths(&gui_textures.font_ascii);
    if let Some(bytes) = stack.read_entry("assets/minecraft/textures/font/ascii.properties") {
        for (k,v) in pack_properties(&String::from_utf8_lossy(&bytes)) {
            if let Some(i) = k.strip_prefix("width.").and_then(|n| n.parse::<u8>().ok())
                && let Ok(w) = v.parse::<f32>()
                && (0.1..=25.5).contains(&w)
            {
                ascii_char_widths[i as usize] = w;
            }
        }
    }
    let text_colors = stack.read_entry("assets/minecraft/optifine/color.properties")
        .or_else(|| stack.read_entry("assets/minecraft/mcpatcher/color.properties"))
        .map_or([None; 34], |bytes| parse_text_colors(&String::from_utf8_lossy(&bytes)));
    let sga_glyph_advances = misc_hud_textures.sga_glyph_advances;
    let unicode_font = UnicodeFontAssets::load_from_pack_stack(stack);

    // Localization (`en_US.lang` + active `<lang>.lang` across stack + `.local/assets`).
    let discovered_assets;
    let resolved_assets_dir = match assets_dir {
        Some(dir) => Some(dir),
        None => {
            discovered_assets = discover_assets_dir(base_jar);
            discovered_assets.as_deref()
        }
    };
    let available_languages = discover_languages_with_assets_dir(stack, resolved_assets_dir);
    let i18n = I18n::load_language(base_jar, resolved_assets_dir, Some(stack), active_lang);
    let active_lang_resolved = i18n.active_lang().to_owned();

    // Sounds (`sounds.json` honoring `"replace": true` across `.local/assets` + stack).
    let merged_sounds = load_merged_sounds(stack, resolved_assets_dir)?;

    let splashes = match stack.read_entry(SPLASHES_TEXT_PATH) {
        Some(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            parse_splashes(&text)
        }
        None => Vec::new(),
    };

    let mut pack_icons = HashMap::new();
    let mut active_pack_names = Vec::with_capacity(stack.overlays().len());
    for pack in stack.overlays() {
        active_pack_names.push(pack.name().to_owned());
        if let Ok(Some(icon)) = pack.decode_pack_icon() {
            pack_icons.insert(
                pack.name().to_owned(),
                RgbaTexture {
                    width: icon.width,
                    height: icon.height,
                    rgba: icon.rgba,
                },
            );
        }
    }
    if let Ok(Some(base_icon)) = stack.base().decode_pack_icon() {
        let base_tex = RgbaTexture {
            width: base_icon.width,
            height: base_icon.height,
            rgba: base_icon.rgba,
        };
        pack_icons.insert("__default__".to_owned(), base_tex.clone());
        pack_icons
            .entry(stack.base().name().to_owned())
            .or_insert(base_tex);
    } else if let Some(bytes) = stack.base().read_entry("pack.png")
        && let Ok(img) = image::load_from_memory(&bytes)
    {
        let rgba = img.to_rgba8();
        if rgba.width() > 0 && rgba.height() > 0 {
            let base_tex = RgbaTexture {
                width: rgba.width(),
                height: rgba.height(),
                rgba: rgba.into_raw(),
            };
            pack_icons.insert("__default__".to_owned(), base_tex.clone());
            pack_icons
                .entry(stack.base().name().to_owned())
                .or_insert(base_tex);
        }
    }

    Ok(ResourceReloadSnapshot {
        block_atlas,
        block_tile_rects: stitched_blocks.tile_rects,
        block_effective_mipmaps: stitched_blocks.effective_mipmaps,
        item_atlas,
        item_tile_rects: stitched_items.tile_rects,
        item_effective_mipmaps: stitched_items.effective_mipmaps,
        block_icon_atlas,
        gui_textures: Arc::new(gui_textures),
        screen_textures: Arc::new(screen_textures),
        gui_all_textures,
        misc_hud_textures: Arc::new(misc_hud_textures),
        vignette_mcmeta,
        pumpkinblur_mcmeta,
        shadow_mcmeta,
        glint_mcmeta,
        mob_textures: Arc::new(mob_textures),
        extended_mobs: Arc::new(extended_mobs),
        mob_variants: Arc::new(mob_variants),
        extra_entity_assets: Arc::new(extra_entity_assets),
        environment_textures: Arc::new(environment_textures),
        particles_texture: particles_texture.map(Arc::new),
        glint_texture,
        biome_colormaps: Arc::new(biome_colormaps),
        text_colors,
        ascii_char_widths,
        sga_glyph_advances,
        unicode_font: Arc::new(unicode_font),
        flipbooks,
        i18n,
        active_lang: active_lang_resolved,
        available_languages,
        merged_sounds,
        splashes,
        pack_icons,
        active_pack_names,
    })
}

/// Decode `pack.png` directly from a resource pack `.zip`/`.jar` archive or directory on disk.
///
/// Works for both selected and unselected packs in `resourcepacks/` as well as vanilla `1.8.9.jar`.
pub fn load_pack_icon_png(path: &Path) -> Option<RgbaTexture> {
    let bytes = if path.is_dir() {
        std::fs::read(path.join("pack.png")).ok()?
    } else if path.is_file() {
        use std::io::Read as _;
        let file = std::fs::File::open(path).ok()?;
        let mut archive = zip::ZipArchive::new(file).ok()?;
        let mut buf = Vec::new();
        if let Ok(mut entry) = archive.by_name("pack.png") {
            entry.read_to_end(&mut buf).ok()?;
        } else {
            let matched = (0..archive.len()).find_map(|idx| {
                let raw = archive.name_for_index(idx)?.ok()?;
                let trimmed = raw.replace('\\', "/");
                let clean = trimmed.trim_start_matches("./").trim_start_matches('/');
                (clean == "pack.png").then(|| raw.into_owned())
            })?;
            let mut entry = archive.by_name(&matched).ok()?;
            entry.read_to_end(&mut buf).ok()?;
        }
        buf
    } else {
        return None;
    };
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    Some(RgbaTexture {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })
}

/// Decode raw PNG/image bytes (e.g. a 64×64 multiplayer server `favicon`) into an [`RgbaTexture`].
pub fn decode_png_rgba(bytes: &[u8]) -> Option<RgbaTexture> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    Some(RgbaTexture {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })
}

fn map_pack_err(err: ResourcePackError) -> AssetError {
    match err {
        ResourcePackError::Io(e) => AssetError::Io(e),
        ResourcePackError::Zip(e) => AssetError::Zip(e),
        ResourcePackError::Json(e) => AssetError::Json(e),
        ResourcePackError::Image(e) => AssetError::Image(e),
        other => AssetError::Missing(other.to_string()),
    }
}

fn decode_stack_rgba(stack: &ResourcePackStack, asset_path: &str) -> Result<RgbaTexture, AssetError> {
    let bytes = stack
        .read_entry(asset_path)
        .ok_or_else(|| AssetError::Missing(asset_path.to_owned()))?;
    let img = image::load_from_memory(&bytes)?.to_rgba8();
    Ok(RgbaTexture {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })
}

fn decode_stack_rgba_opt(stack: &ResourcePackStack, asset_path: &str) -> Option<RgbaTexture> {
    let bytes = stack.read_entry(asset_path)?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    Some(RgbaTexture {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })
}

fn load_stack_texture_or_missing(
    stack: &ResourcePackStack,
    key: &str,
    asset_path: &str,
    missing_entries: &mut Vec<String>,
) -> RgbaTexture {
    match decode_stack_rgba_opt(stack, asset_path) {
        Some(tex) => tex,
        None => {
            missing_entries.push(key.to_owned());
            vanilla_missing_texture()
        }
    }
}

fn load_all_gui_textures_from_stack(stack: &ResourcePackStack) -> HashMap<String, RgbaTexture> {
    let mut out = HashMap::new();
    for entry in stack.list_entries(GUI_TEXTURES_PREFIX) {
        if !entry.ends_with(".png") {
            continue;
        }
        if entry.starts_with("assets/minecraft/textures/gui/title/background/panorama_") {
            continue;
        }
        let Some(rel) = entry.strip_prefix(GUI_TEXTURES_PREFIX) else {
            continue;
        };
        if let Some(tex) = decode_stack_rgba_opt(stack, &entry) {
            out.insert(rel.to_owned(), tex);
        }
    }
    out
}

fn take_gui_or_decode(
    stack: &ResourcePackStack,
    gui_cache: &HashMap<String, RgbaTexture>,
    asset_path: &str,
) -> Result<RgbaTexture, AssetError> {
    if let Some(rel) = asset_path.strip_prefix(GUI_TEXTURES_PREFIX)
        && let Some(cached) = gui_cache.get(rel)
    {
        return Ok(cached.clone());
    }
    decode_stack_rgba(stack, asset_path)
}

fn take_gui_or_missing(
    stack: &ResourcePackStack,
    gui_cache: &HashMap<String, RgbaTexture>,
    key: &str,
    asset_path: &str,
    missing_entries: &mut Vec<String>,
) -> RgbaTexture {
    if let Some(rel) = asset_path.strip_prefix(GUI_TEXTURES_PREFIX)
        && let Some(cached) = gui_cache.get(rel)
    {
        return cached.clone();
    }
    load_stack_texture_or_missing(stack, key, asset_path, missing_entries)
}

fn load_gui_textures_from_stack(
    stack: &ResourcePackStack,
    gui_cache: &HashMap<String, RgbaTexture>,
) -> Result<VanillaGuiTextures, AssetError> {
    Ok(VanillaGuiTextures {
        font_ascii: decode_stack_rgba(stack, "assets/minecraft/textures/font/ascii.png")?,
        gui_widgets: take_gui_or_decode(
            stack,
            gui_cache,
            "assets/minecraft/textures/gui/widgets.png",
        )?,
        gui_icons: take_gui_or_decode(stack, gui_cache, "assets/minecraft/textures/gui/icons.png")?,
        skin_steve: decode_stack_rgba(stack, "assets/minecraft/textures/entity/steve.png")?,
    })
}

fn load_screen_textures_from_stack(
    stack: &ResourcePackStack,
    gui_cache: &HashMap<String, RgbaTexture>,
) -> Result<VanillaScreenTextures, AssetError> {
    let get = |path: &str| take_gui_or_decode(stack, gui_cache, path);
    Ok(VanillaScreenTextures {
        inventory: get("assets/minecraft/textures/gui/container/inventory.png")?,
        generic_54: get("assets/minecraft/textures/gui/container/generic_54.png")?,
        crafting_table: get("assets/minecraft/textures/gui/container/crafting_table.png")?,
        furnace: get("assets/minecraft/textures/gui/container/furnace.png")?,
        options_background: get("assets/minecraft/textures/gui/options_background.png")?,
        title_minecraft: get("assets/minecraft/textures/gui/title/minecraft.png")?,
        creative_items: get(
            "assets/minecraft/textures/gui/container/creative_inventory/tab_items.png",
        )?,
        creative_search: get(
            "assets/minecraft/textures/gui/container/creative_inventory/tab_item_search.png",
        )?,
        creative_tabs: get("assets/minecraft/textures/gui/container/creative_inventory/tabs.png")?,
        creative_inventory: get(
            "assets/minecraft/textures/gui/container/creative_inventory/tab_inventory.png",
        )?,
        anvil: get("assets/minecraft/textures/gui/container/anvil.png")?,
        enchanting_table: get("assets/minecraft/textures/gui/container/enchanting_table.png")?,
        brewing_stand: get("assets/minecraft/textures/gui/container/brewing_stand.png")?,
        dispenser: get("assets/minecraft/textures/gui/container/dispenser.png")?,
        hopper: get("assets/minecraft/textures/gui/container/hopper.png")?,
    })
}

fn load_mob_textures_from_stack(
    stack: &ResourcePackStack,
) -> Result<VanillaMobTextures, AssetError> {
    let mut skins = HashMap::with_capacity(VANILLA_MOB_SKIN_PATHS.len());
    for &(name, inner_path) in &VANILLA_MOB_SKIN_PATHS {
        let tex = decode_stack_rgba(stack, inner_path)?;
        skins.insert(name.to_owned(), tex);
    }
    Ok(VanillaMobTextures { skins })
}

fn load_misc_hud_textures_from_stack(
    stack: &ResourcePackStack,
    gui_cache: &HashMap<String, RgbaTexture>,
) -> MiscHudTextures {
    let metadata = [
        load_texture_mcmeta_for(stack, VIGNETTE_TEXTURE_PATH),
        load_texture_mcmeta_for(stack, PUMPKINBLUR_TEXTURE_PATH),
        load_texture_mcmeta_for(stack, SHADOW_TEXTURE_PATH),
    ];
    MiscHudTextures::load_with(metadata, |key, path, missing| {
        take_gui_or_missing(stack, gui_cache, key, path, missing)
    })
}

fn load_extra_entity_assets_from_stack(
    stack: &ResourcePackStack,
    gui_cache: &HashMap<String, RgbaTexture>,
    rules: &crate::pack_rules::Rules,
) -> ExtraEntityAssetBundle {
    let load = |key: &str, path: &str, missing: &mut Vec<String>| {
        load_stack_texture_or_missing(stack, key, path, missing)
    };
    let armor = ArmorTextures::load_with(|key, path, missing| {
        rules.armor.get(key)
            .and_then(|asset| decode_stack_rgba_opt(stack, asset))
            .unwrap_or_else(|| load(key, path, missing))
    });
    let special_world = SpecialWorldTextures::load_with(load);
    let extra_gui = ExtraGuiTextures::load_with(|key, path, missing| {
        take_gui_or_missing(stack, gui_cache, key, path, missing)
    });
    let entity_variants = EntityVariantTextures::load_with(load);

    let mut banner_patterns: HashMap<String, RgbaImage> =
        HashMap::with_capacity(BANNER_PATTERN_PATHS.len());
    let mut missing_banner_patterns = Vec::new();
    for &(code, path) in &BANNER_PATTERN_PATHS {
        match stack
            .read_entry(path)
            .and_then(|bytes| image::load_from_memory(&bytes).ok().map(|i| i.to_rgba8()))
        {
            Some(img) if img.width() > 0 && img.height() > 0 => {
                banner_patterns.insert(code.to_owned(), img);
            }
            _ => {
                missing_banner_patterns.push(format!("banner_{code}"));
            }
        }
    }

    ExtraEntityAssetBundle {
        armor,
        special_world,
        extra_gui,
        entity_variants,
        banner_patterns,
        missing_banner_patterns,
    }
}

// Merged sounds.json across `.local/assets` index + `ResourcePackStack`

#[derive(Deserialize)]
struct AssetsIndexFile {
    #[serde(default)]
    objects: HashMap<String, AssetsIndexObj>,
}

#[derive(Deserialize)]
struct AssetsIndexObj {
    hash: String,
}

fn read_sounds_json_from_assets_dir(assets_dir: &Path) -> Option<String> {
    let indexes_dir = assets_dir.join("indexes");
    let preferred = indexes_dir.join("1.8.json");
    let index_path = if preferred.is_file() {
        preferred
    } else {
        let mut jsons: Vec<PathBuf> = std::fs::read_dir(&indexes_dir)
            .ok()?
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            })
            .collect();
        jsons.sort();
        jsons.into_iter().next()?
    };

    let idx_bytes = std::fs::read(index_path).ok()?;
    let idx: AssetsIndexFile = serde_json::from_slice(&idx_bytes).ok()?;
    let obj = idx
        .objects
        .get("minecraft/sounds.json")
        .or_else(|| idx.objects.get("assets/minecraft/sounds.json"))?;
    if obj.hash.len() < 2 {
        return None;
    }
    let obj_path = assets_dir
        .join("objects")
        .join(&obj.hash[..2])
        .join(&obj.hash);
    let bytes = std::fs::read(obj_path).ok()?;
    String::from_utf8(bytes).ok()
}

fn load_merged_sounds(
    stack: &ResourcePackStack,
    assets_dir: Option<&Path>,
) -> Result<HashMap<String, MergedSoundEvent>, AssetError> {
    let mut merged: HashMap<String, MergedSoundEvent> = HashMap::new();

    // Layer 0 (lowest): vanilla Mojang `.local/assets` `minecraft/sounds.json` when available.
    if let Some(dir) = assets_dir
        && let Some(text) = read_sounds_json_from_assets_dir(dir)
        && let Ok(layer) = parse_sounds_json(&text)
    {
        merge_sounds_json_layer(&mut merged, layer);
    }

    // Layer 1..N (lowest-to-highest): every pack's `assets/minecraft/sounds.json` via ResourcePackStack.
    for (_pack_name, bytes) in stack.read_all_entries(SOUNDS_JSON_ASSET_PATH) {
        let text = std::str::from_utf8(&bytes)
            .map_err(|e| AssetError::Missing(format!("invalid UTF-8 in sounds.json: {e}")))?;
        let layer = parse_sounds_json(text).map_err(map_pack_err)?;
        merge_sounds_json_layer(&mut merged, layer);
    }

    Ok(merged)
}

fn serialize_merged_sounds_json(merged: &HashMap<String, MergedSoundEvent>) -> String {
    let mut sorted = BTreeMap::new();
    for (event_name, def) in merged {
        let sounds_json: Vec<serde_json::Value> = def
            .sounds
            .iter()
            .map(|entry| {
                let is_simple = entry.entry_type == SoundEntryType::File
                    && (entry.volume - 1.0).abs() < 1e-6
                    && (entry.pitch - 1.0).abs() < 1e-6
                    && entry.weight == 1
                    && !entry.stream;
                if is_simple {
                    serde_json::Value::String(entry.name.clone())
                } else {
                    let mut obj = serde_json::Map::new();
                    obj.insert(
                        "name".to_owned(),
                        serde_json::Value::String(entry.name.clone()),
                    );
                    if entry.entry_type == SoundEntryType::Event {
                        obj.insert(
                            "type".to_owned(),
                            serde_json::Value::String("event".to_owned()),
                        );
                    }
                    if (entry.volume - 1.0).abs() >= 1e-6 {
                        obj.insert("volume".to_owned(), serde_json::json!(entry.volume));
                    }
                    if (entry.pitch - 1.0).abs() >= 1e-6 {
                        obj.insert("pitch".to_owned(), serde_json::json!(entry.pitch));
                    }
                    if entry.weight != 1 {
                        obj.insert("weight".to_owned(), serde_json::json!(entry.weight));
                    }
                    if entry.stream {
                        obj.insert("stream".to_owned(), serde_json::Value::Bool(true));
                    }
                    serde_json::Value::Object(obj)
                }
            })
            .collect();
        sorted.insert(
            event_name.as_str(),
            serde_json::json!({
                "category": def.category,
                "sounds": sounds_json,
            }),
        );
    }
    serde_json::to_string(&sorted).unwrap_or_else(|_| "{}".to_owned())
}

// Stack-backed 3D BlockIconAtlas Re-baker

fn ensure_block_model_loaded(
    stack: &ResourcePackStack,
    resolver: &mut ModelResolver<'static>,
    raw_name: &str,
    visited: &mut HashSet<String>,
) {
    let normalized = raw_name
        .strip_prefix("minecraft:")
        .unwrap_or(raw_name)
        .trim_start_matches('/');
    if normalized.starts_with("builtin/") {
        return;
    }
    let stem = normalized.strip_prefix("block/").unwrap_or(normalized);
    let key = format!("block/{stem}");
    if !visited.insert(key) {
        return;
    }
    let asset_path = format!("assets/minecraft/models/block/{stem}.json");
    let Some(bytes) = stack.read_entry(&asset_path) else {
        return;
    };
    let Ok(raw) = serde_json::from_slice::<RawBlockModel>(&bytes) else {
        return;
    };
    let parent = raw.parent.clone();
    resolver.insert_raw_model(stem, raw);
    if let Some(parent_name) = parent {
        ensure_block_model_loaded(stack, resolver, &parent_name, visited);
    }
}

fn ensure_item_model_loaded(
    stack: &ResourcePackStack,
    resolver: &mut ModelResolver<'static>,
    item_model_name: &str,
    visited: &mut HashSet<String>,
) {
    let normalized = item_model_name
        .strip_prefix("minecraft:")
        .unwrap_or(item_model_name)
        .trim_start_matches('/');
    if normalized.starts_with("builtin/") {
        return;
    }
    let stem = normalized.strip_prefix("item/").unwrap_or(normalized);
    let key = format!("item/{stem}");
    if !visited.insert(key) {
        return;
    }
    let asset_path = format!("assets/minecraft/models/item/{stem}.json");
    let Some(bytes) = stack.read_entry(&asset_path) else {
        return;
    };
    let Ok(raw) = serde_json::from_slice::<RawBlockModel>(&bytes) else {
        return;
    };
    let parent = raw.parent.clone();
    resolver.insert_raw_item_model(stem, raw);
    if let Some(parent_name) = parent {
        let p_norm = parent_name
            .strip_prefix("minecraft:")
            .unwrap_or(&parent_name)
            .trim_start_matches('/');
        if p_norm.starts_with("item/") {
            ensure_item_model_loaded(stack, resolver, p_norm, visited);
        } else {
            ensure_block_model_loaded(stack, resolver, p_norm, visited);
        }
    }
}

/// Collect canonical vanilla 1.8.9 `(item_id, damage)` block icon keys covering every 3D block
/// mapped by `vanilla_item_model_name`, plus skulls (`144`/`397`) and banners (`425`).
fn collect_vanilla_block_icon_keys() -> Vec<(u16, u16)> {
    let mut keys: Vec<(u16, u16)> = Vec::with_capacity(280);
    let mut seen: HashSet<(u16, u16)> = HashSet::with_capacity(280);
    let mut push = |id: u16, dmg: u16| {
        if seen.insert((id, dmg)) {
            keys.push((id, dmg));
        }
    };

    for id in 1u16..=197 {
        if vanilla_item_model_name(id, 0).is_some() {
            push(id, 0);
        }
    }
    for &(id, max_m) in &[
        (1u16, 6u16),
        (3, 2),
        (5, 5),
        (12, 1),
        (17, 3),
        (18, 3),
        (19, 1),
        (24, 2),
        (35, 15),
        (44, 7),
        (95, 15),
        (97, 5),
        (98, 3),
        (126, 5),
        (139, 1),
        (145, 2),
        (155, 2),
        (159, 15),
        (161, 1),
        (162, 1),
        (168, 2),
        (171, 15),
        (179, 2),
    ] {
        for m in 0..=max_m {
            push(id, m);
        }
    }
    for item_id in [144u16, 397u16] {
        for dmg in 0u16..=4 {
            push(item_id, dmg);
        }
    }
    for dmg in 0u16..=15 {
        push(425, dmg);
    }
    keys
}

fn block_icon_tint(item_id: u16, damage: u16, biome_colormaps: &BiomeColormaps) -> [f32; 3] {
    match item_id {
        // BlockGrass.getBlockColor() -> ColorizerGrass.getGrassColor(0.5, 1.0)
        2 => biome_colormaps.sample_grass(0.5, 1.0),
        // BlockLeaves: pine (#619961), birch (#80A755), otherwise ColorizerFoliage(0.5, 1.0)
        18 => match damage & 3 {
            1 => [0x61 as f32 / 255.0, 0x99 as f32 / 255.0, 0x61 as f32 / 255.0],
            2 => [0x80 as f32 / 255.0, 0xA7 as f32 / 255.0, 0x55 as f32 / 255.0],
            _ => biome_colormaps.sample_foliage(0.5, 1.0),
        },
        161 => biome_colormaps.sample_foliage(0.5, 1.0),
        _ => [1.0, 1.0, 1.0],
    }
}

fn bake_block_icon_atlas_from_stack(
    stack: &ResourcePackStack,
    block_atlas: &BlockAtlas,
    mob_textures: &VanillaMobTextures,
    extended_mobs: &ExtendedMobTextures,
    extra_entity_assets: &ExtraEntityAssetBundle,
    biome_colormaps: &BiomeColormaps,
) -> BlockIconAtlas {
    let keys = collect_vanilla_block_icon_keys();
    if keys.is_empty() {
        return BlockIconAtlas::empty();
    }

    let tile_size = BLOCK_ICON_TILE_SIZE;
    let tile_size_usize = tile_size as usize;

    // Pre-bake the 5 skull variants once using the NEW `mob_textures` via `block_icons`.
    let skull_entries: Vec<BlockIconEntry<'static>> = (0u16..=4)
        .map(|dmg| BlockIconEntry {
            item_id: 397,
            damage: dmg,
            shape: BlockIconShape::Skull,
            top_tex: "",
            left_tex: "",
            right_tex: "",
            side_overlay_tex: None,
            top_tint: [1.0; 3],
            side_tint: [1.0; 3],
            side_overlay_tint: [1.0; 3],
        })
        .collect();
    let skull_mini_atlas =
        build_block_icon_atlas_with_mobs(block_atlas, &skull_entries, Some(mob_textures));
    let skull_tiles: Vec<Vec<u8>> = (0u16..=4)
        .map(|dmg| extract_icon_tile(&skull_mini_atlas, 397, dmg, tile_size))
        .collect();

    let mut resolver = ModelResolver::in_memory();
    let mut visited_models: HashSet<String> = HashSet::with_capacity(512);

    let cols = (keys.len() as f32).sqrt().ceil().max(1.0) as u32;
    let rows = (keys.len() as u32).div_ceil(cols);
    let atlas_w = (cols * tile_size).next_power_of_two();
    let atlas_h = (rows * tile_size).next_power_of_two()
        .max((rows + crate::block_icons::HEAD_TILES.div_ceil(atlas_w / tile_size)) * tile_size);
    let mut atlas_rgba = vec![0u8; (atlas_w as usize) * (atlas_h as usize) * 4];
    let mut uvs = HashMap::with_capacity(keys.len() + 32);
    let mut named_uvs = HashMap::with_capacity(24);

    let inv_w = 1.0_f32 / (atlas_w as f32);
    let inv_h = 1.0_f32 / (atlas_h as f32);
    let row_bytes = (tile_size as usize) * 4;

    // Resolve parent chains in key order. The resolver is mutable, but the
    // resolved models and all texture inputs can be read by many workers.
    // Limit temporary model clones and pixel buffers regardless of atlas size.
    let pixels = keys.chunks(96).flat_map(|batch| {
        let models = batch.iter().map(|&(id, damage)| {
            if matches!(id, 144 | 397 | 176 | 177 | 425 | 54 | 130 | 146) {
                return None;
            }
            let name = vanilla_item_model_name(id, damage)?;
            ensure_item_model_loaded(stack, &mut resolver, name, &mut visited_models);
            resolver.resolve_item_model(name).ok()
                .filter(|model| !model.is_built_in_renderer && !model.model.elements.is_empty())
        });
        let tiles: Vec<_> = batch.iter().copied().zip(models).collect();
        valkyria_core::cpu::map_ordered(&tiles, 12, |&((item_id, damage), ref model)| {
            if matches!(item_id, 144 | 397) {
                skull_tiles[(damage.min(4)) as usize].clone()
            } else if matches!(item_id, 176 | 177 | 425) {
                render_banner_icon_tile(
                    damage,
                    Some(&extra_entity_assets.special_world.banner_base),
                    tile_size_usize,
                )
            } else if matches!(item_id, 54 | 130 | 146) {
                let chest_tex = match item_id {
                    130 => &extra_entity_assets.special_world.chest_ender,
                    146 => &extra_entity_assets.special_world.chest_trapped,
                    _ => &extended_mobs.chest_normal,
                };
                render_chest_icon_from_rgba(chest_tex, tile_size_usize)
            } else if let Some(model) = model {
                let tint = block_icon_tint(item_id, damage, biome_colormaps);
                render_resolved_item_into_gui(model, block_atlas, tint, tile_size_usize)
            } else {
                vec![0u8; (tile_size * tile_size * 4) as usize]
            }
        })
    });
    for (idx, (&(item_id, damage), tile_rgba)) in keys.iter().zip(pixels).enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let ox = col * tile_size;
        let oy = row * tile_size;

        for y in 0..tile_size {
            let src_off = (y as usize) * row_bytes;
            let dst_off = (((oy + y) * atlas_w + ox) * 4) as usize;
            if src_off + row_bytes <= tile_rgba.len() && dst_off + row_bytes <= atlas_rgba.len() {
                atlas_rgba[dst_off..dst_off + row_bytes]
                    .copy_from_slice(&tile_rgba[src_off..src_off + row_bytes]);
            }
        }

        let rect = [
            ox as f32 * inv_w,
            oy as f32 * inv_h,
            (ox + tile_size) as f32 * inv_w,
            (oy + tile_size) as f32 * inv_h,
        ];
        uvs.insert((item_id, damage), rect);

        if matches!(item_id, 176 | 177 | 425) {
            let dmg = damage & 15;
            named_uvs.insert(banner_icon_key(dmg).to_owned(), rect);
            if item_id == 425 {
                uvs.entry((176, dmg)).or_insert(rect);
                uvs.entry((177, dmg)).or_insert(rect);
            }
        } else if matches!(item_id, 144 | 397) {
            let key = match damage {
                1 => "skull_wither",
                2 => "skull_zombie",
                3 => "skull_char",
                4 => "skull_creeper",
                _ => "skull_skeleton",
            };
            named_uvs.entry(key.to_owned()).or_insert(rect);
        } else if matches!(item_id, 54 | 130 | 146) {
            let key = match item_id {
                130 => "ender_chest",
                146 => "trapped_chest",
                _ => "chest",
            };
            named_uvs.entry(key.to_owned()).or_insert(rect);
        }
    }

    BlockIconAtlas {
        texture: RgbaTexture {
            width: atlas_w,
            height: atlas_h,
            rgba: atlas_rgba,
        },
        uvs,
        named_uvs,
    }
}

fn extract_icon_tile(atlas: &BlockIconAtlas, item_id: u16, damage: u16, tile_size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (tile_size * tile_size * 4) as usize];
    let Some(uv) = atlas.get(item_id, damage) else {
        return out;
    };
    let ox = (uv[0] * atlas.texture.width as f32).round() as u32;
    let oy = (uv[1] * atlas.texture.height as f32).round() as u32;
    let row_bytes = (tile_size as usize) * 4;
    for y in 0..tile_size {
        let src_off = (((oy + y) * atlas.texture.width + ox) * 4) as usize;
        let dst_off = (y as usize) * row_bytes;
        if src_off + row_bytes <= atlas.texture.rgba.len() {
            out[dst_off..dst_off + row_bytes]
                .copy_from_slice(&atlas.texture.rgba[src_off..src_off + row_bytes]);
        }
    }
    out
}

/// Minimal 1:1 vanilla 1.8.9 `ModelChest` isometric GUI icon rasterizer driven directly by the
/// active `ResourcePackStack`'s 64×64 chest texture (`normal.png`, `trapped.png`, `ender.png`).
fn render_chest_icon_from_rgba(chest_tex: &RgbaTexture, size: usize) -> Vec<u8> {
    #[derive(Clone, Copy)]
    struct M4([[f32; 4]; 4]);
    impl M4 {
        const ID: Self = Self([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        fn mul(self, rhs: Self) -> Self {
            let mut out = [[0.0f32; 4]; 4];
            for col in 0..4 {
                for row in 0..4 {
                    out[col][row] = self.0[0][row] * rhs.0[col][0]
                        + self.0[1][row] * rhs.0[col][1]
                        + self.0[2][row] * rhs.0[col][2]
                        + self.0[3][row] * rhs.0[col][3];
                }
            }
            Self(out)
        }
        fn translate(self, tx: f32, ty: f32, tz: f32) -> Self {
            self.mul(Self([
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [tx, ty, tz, 1.0],
            ]))
        }
        fn scale(self, sx: f32, sy: f32, sz: f32) -> Self {
            self.mul(Self([
                [sx, 0.0, 0.0, 0.0],
                [0.0, sy, 0.0, 0.0],
                [0.0, 0.0, sz, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]))
        }
        fn rx(self, deg: f32) -> Self {
            let (s, c) = deg.to_radians().sin_cos();
            self.mul(Self([
                [1.0, 0.0, 0.0, 0.0],
                [0.0, c, s, 0.0],
                [0.0, -s, c, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]))
        }
        fn ry(self, deg: f32) -> Self {
            let (s, c) = deg.to_radians().sin_cos();
            self.mul(Self([
                [c, 0.0, -s, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [s, 0.0, c, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]))
        }
        fn pt(self, p: [f32; 3]) -> [f32; 3] {
            [
                self.0[0][0] * p[0] + self.0[1][0] * p[1] + self.0[2][0] * p[2] + self.0[3][0],
                self.0[0][1] * p[0] + self.0[1][1] * p[1] + self.0[2][1] * p[2] + self.0[3][1],
                self.0[0][2] * p[0] + self.0[1][2] * p[1] + self.0[2][2] * p[2] + self.0[3][2],
            ]
        }
        fn norm(self, n: [f32; 3]) -> [f32; 3] {
            let v = [
                self.0[0][0] * n[0] + self.0[1][0] * n[1] + self.0[2][0] * n[2],
                self.0[0][1] * n[0] + self.0[1][1] * n[1] + self.0[2][1] * n[2],
                self.0[0][2] * n[0] + self.0[1][2] * n[1] + self.0[2][2] * n[2],
            ];
            let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-7);
            [v[0] / len, v[1] / len, v[2] / len]
        }
    }

    let gui = ItemCameraTransforms::DEFAULT.get(TransformType::Gui);
    let _ = gui;
    let mv = M4::ID
        .translate(8.0, 8.0, 0.0)
        .scale(1.0, 1.0, -1.0)
        .scale(0.5, 0.5, 0.5)
        .scale(40.0, 40.0, 40.0)
        .rx(210.0)
        .ry(-135.0)
        .scale(0.5, 0.5, 0.5)
        .ry(180.0)
        .translate(-0.5, -0.5, -0.5);

    let m_light = M4::ID.ry(-30.0).rx(165.0);
    let norm3 = |v: [f32; 3]| -> [f32; 3] {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-7);
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let l0 = m_light.pt(norm3([0.2, 1.0, -0.7]));
    let l1 = m_light.pt(norm3([-0.2, 1.0, 0.7]));
    let diffuse = |n_eye: [f32; 3]| -> f32 {
        let d0 = (n_eye[0] * l0[0] + n_eye[1] * l0[1] + n_eye[2] * l0[2]).max(0.0);
        let d1 = (n_eye[0] * l1[0] + n_eye[1] * l1[1] + n_eye[2] * l1[2]).max(0.0);
        (0.4 + 0.6 * d0 + 0.6 * d1).clamp(0.0, 1.0)
    };

    let mut rgba = vec![[0.0f32; 4]; size * size];
    let mut depth = vec![f32::NEG_INFINITY; size * size];
    let slot_scale = size as f32 / 16.0;

    let mut raster_tri = |p0: [f32; 3],
                          uv0: [f32; 2],
                          p1: [f32; 3],
                          uv1: [f32; 2],
                          p2: [f32; 3],
                          uv2: [f32; 2],
                          shade: f32| {
        let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p1[1] - p0[1]) * (p2[0] - p0[0]);
        if area >= -1e-6 {
            return;
        }
        let min_x = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as usize;
        let max_x = (p0[0].max(p1[0]).max(p2[0]).ceil() as usize).min(size);
        let min_y = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as usize;
        let max_y = (p0[1].max(p1[1]).max(p2[1]).ceil() as usize).min(size);
        let denom = (p1[1] - p2[1]) * (p0[0] - p2[0]) + (p2[0] - p1[0]) * (p0[1] - p2[1]);
        if denom.abs() < 1e-6 {
            return;
        }
        let inv_denom = 1.0 / denom;
        for py in min_y..max_y {
            let fy = py as f32 + 0.5;
            for px in min_x..max_x {
                let fx = px as f32 + 0.5;
                let w0 =
                    ((p1[1] - p2[1]) * (fx - p2[0]) + (p2[0] - p1[0]) * (fy - p2[1])) * inv_denom;
                let w1 =
                    ((p2[1] - p0[1]) * (fx - p2[0]) + (p0[0] - p2[0]) * (fy - p2[1])) * inv_denom;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                let z = w0 * p0[2] + w1 * p1[2] + w2 * p2[2];
                let idx = py * size + px;
                if z < depth[idx] - 1e-5 {
                    continue;
                }
                let u = (w0 * uv0[0] + w1 * uv1[0] + w2 * uv2[0]).clamp(0.0, 0.9999);
                let v = (w0 * uv0[1] + w1 * uv1[1] + w2 * uv2[1]).clamp(0.0, 0.9999);
                let tx = ((u * chest_tex.width as f32).floor() as u32)
                    .min(chest_tex.width.saturating_sub(1));
                let ty = ((v * chest_tex.height as f32).floor() as u32)
                    .min(chest_tex.height.saturating_sub(1));
                let tidx = ((ty * chest_tex.width + tx) * 4) as usize;
                let a = chest_tex.rgba[tidx + 3] as f32 / 255.0;
                if a <= 0.1 {
                    continue;
                }
                rgba[idx] = [
                    (chest_tex.rgba[tidx] as f32 / 255.0 * shade).clamp(0.0, 1.0),
                    (chest_tex.rgba[tidx + 1] as f32 / 255.0 * shade).clamp(0.0, 1.0),
                    (chest_tex.rgba[tidx + 2] as f32 / 255.0 * shade).clamp(0.0, 1.0),
                    a,
                ];
                depth[idx] = z;
            }
        }
    };

    let mut draw_box = |from: [f32; 3], to: [f32; 3], faces: &[([f32; 3], [[f32; 3]; 4], [f32; 4])]| {
        let _ = (from, to);
        for &(normal, corners, uv_rect) in faces {
            let mut pts = [[0.0f32; 3]; 4];
            for i in 0..4 {
                let p = mv.pt([corners[i][0] / 16.0, corners[i][1] / 16.0, corners[i][2] / 16.0]);
                pts[i] = [p[0] * slot_scale, p[1] * slot_scale, p[2]];
            }
            let shade = diffuse(mv.norm(normal));
            let uvs = [
                [uv_rect[0] / 64.0, uv_rect[1] / 64.0],
                [uv_rect[0] / 64.0, uv_rect[3] / 64.0],
                [uv_rect[2] / 64.0, uv_rect[3] / 64.0],
                [uv_rect[2] / 64.0, uv_rect[1] / 64.0],
            ];
            raster_tri(pts[0], uvs[0], pts[1], uvs[1], pts[2], uvs[2], shade);
            raster_tri(pts[0], uvs[0], pts[2], uvs[2], pts[3], uvs[3], shade);
        }
    };

    // Chest body [1..15, 0..10, 1..15] + lid [1..15, 9..14, 1..15] + latch [7..9, 7..11, 15..16]
    let box_faces = |f: [f32; 3],
                     t: [f32; 3],
                     top: [f32; 4],
                     front: [f32; 4],
                     side_e: [f32; 4],
                     side_w: [f32; 4]|
     -> [([f32; 3], [[f32; 3]; 4], [f32; 4]); 4] {
        [
            // Up (+Y)
            (
                [0.0, 1.0, 0.0],
                [
                    [f[0], t[1], f[2]],
                    [f[0], t[1], t[2]],
                    [t[0], t[1], t[2]],
                    [t[0], t[1], f[2]],
                ],
                top,
            ),
            // South (+Z, visible front facing viewer after rotate_y(180))
            (
                [0.0, 0.0, 1.0],
                [
                    [f[0], t[1], t[2]],
                    [f[0], f[1], t[2]],
                    [t[0], f[1], t[2]],
                    [t[0], t[1], t[2]],
                ],
                front,
            ),
            // East (+X)
            (
                [1.0, 0.0, 0.0],
                [
                    [t[0], t[1], t[2]],
                    [t[0], f[1], t[2]],
                    [t[0], f[1], f[2]],
                    [t[0], t[1], f[2]],
                ],
                side_e,
            ),
            // West (-X)
            (
                [-1.0, 0.0, 0.0],
                [
                    [f[0], t[1], f[2]],
                    [f[0], f[1], f[2]],
                    [f[0], f[1], t[2]],
                    [f[0], t[1], t[2]],
                ],
                side_w,
            ),
        ]
    };

    // Chest base (1..15, 0..10, 1..15)
    let base = box_faces(
        [1.0, 0.0, 1.0],
        [15.0, 10.0, 15.0],
        [14.0, 19.0, 28.0, 33.0],
        [14.0, 33.0, 28.0, 43.0],
        [0.0, 33.0, 14.0, 43.0],
        [28.0, 33.0, 42.0, 43.0],
    );
    draw_box([1.0, 0.0, 1.0], [15.0, 10.0, 15.0], &base);

    // Chest lid (1..15, 9..14, 1..15)
    let lid = box_faces(
        [1.0, 9.0, 1.0],
        [15.0, 14.0, 15.0],
        [14.0, 0.0, 28.0, 14.0],
        [14.0, 14.0, 28.0, 19.0],
        [0.0, 14.0, 14.0, 19.0],
        [28.0, 14.0, 42.0, 19.0],
    );
    draw_box([1.0, 9.0, 1.0], [15.0, 14.0, 15.0], &lid);

    // Chest latch (7..9, 7..11, 15..16)
    let latch = box_faces(
        [7.0, 7.0, 15.0],
        [9.0, 11.0, 16.0],
        [1.0, 0.0, 3.0, 1.0],
        [1.0, 1.0, 3.0, 5.0],
        [0.0, 1.0, 1.0, 5.0],
        [3.0, 1.0, 4.0, 5.0],
    );
    draw_box([7.0, 7.0, 15.0], [9.0, 11.0, 16.0], &latch);

    let mut out = Vec::with_capacity(size * size * 4);
    for px in rgba {
        out.push((px[0] * 255.0).round() as u8);
        out.push((px[1] * 255.0).round() as u8);
        out.push((px[2] * 255.0).round() as u8);
        out.push((px[3] * 255.0).round() as u8);
    }
    out
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;

    use super::*;

    const TEST_PACK: &str = "!         §b§lBombies §8[§f180k§8].zip";

    #[test]
    fn live_bombies_reload_snapshot_verifies_all_12_domains_and_clean_unload() {
        let jar_path = crate::test_assets::client_jar();
        let assets_dir = crate::i18n::discover_assets_dir(jar_path);
        let assets_opt = assets_dir.as_deref();
        let packs = std::env::var_os("VALK_TEST_RESOURCEPACKS")
            .map(PathBuf::from)
            .or_else(|| Some(assets_opt?.parent()?.join("resourcepacks")));
        let Some(bombies_path) = packs.map(|dir| dir.join(TEST_PACK)) else { return };
        if !jar_path.is_file() || !bombies_path.is_file() {
            eprintln!("Skipping the optional reload fixture. Set VALK_TEST_RESOURCEPACKS to its directory.");
            return;
        }

        // 1. Fresh vanilla startup snapshot (&[] overlays).
        let vanilla = build_resource_reload_snapshot(jar_path, &[], assets_opt, "en_US", 4)
            .expect("vanilla reload snapshot must succeed");

        assert_eq!(vanilla.active_pack_names, Vec::<String>::new());
        assert_eq!(vanilla.block_effective_mipmaps, 4);
        assert_eq!(vanilla.item_effective_mipmaps, 4);
        assert!(vanilla.block_atlas.width.is_power_of_two());
        assert!(vanilla.block_atlas.height.is_power_of_two());
        assert!(vanilla.item_atlas.width.is_power_of_two());
        assert!(vanilla.item_atlas.height.is_power_of_two());

        // All 37 non-panorama vanilla GUI PNGs must be present.
        assert!(
            vanilla.gui_all_textures.len() >= 37,
            "expected all 37 vanilla GUI PNGs, got {}",
            vanilla.gui_all_textures.len()
        );
        assert!(vanilla.particles_texture.is_some());
        assert!(vanilla.glint_texture.is_some());
        assert!(vanilla.biome_pixels().unwrap().0.len() == 256 * 256 * 4);
        assert!(vanilla.biome_pixels().unwrap().1.len() == 256 * 256 * 4);
        assert_eq!(vanilla.unicode_font.glyph_sizes.len(), 65_536);
        assert!(!vanilla.splashes.is_empty());
        assert!(vanilla.i18n.entries().len() > 2000);
        if assets_opt.is_some() {
            assert!(!vanilla.merged_sounds.is_empty());
            assert!(vanilla.merged_sounds_json().is_some());
        }

        // Verify vanilla FontRenderer ASCII char widths (space=4, 'i'=2, 'l'=3, 'A'=6),
        // SGA char widths, `.png.mcmeta` `"texture"` flags, all 222 Unicode pages, and languages.
        assert_eq!(vanilla.ascii_char_widths[b' ' as usize], 4.0);
        assert_eq!(vanilla.ascii_char_widths[b'i' as usize], 2.0);
        assert_eq!(vanilla.ascii_char_widths[b'l' as usize], 3.0);
        assert_eq!(vanilla.ascii_char_widths[b'A' as usize], 6.0);
        assert_eq!(vanilla.sga_glyph_advances[b' ' as usize], 4.0);
        assert_eq!(
            vanilla.sga_glyph_advances,
            vanilla.misc_hud_textures.sga_glyph_advances
        );
        assert!(vanilla.vignette_mcmeta.blur && !vanilla.vignette_mcmeta.clamp);
        assert!(vanilla.pumpkinblur_mcmeta.blur && !vanilla.pumpkinblur_mcmeta.clamp);
        assert!(!vanilla.shadow_mcmeta.blur && vanilla.shadow_mcmeta.clamp);
        assert!(vanilla.glint_mcmeta.blur && !vanilla.glint_mcmeta.clamp);
        assert_eq!(vanilla.unicode_font.page_count(), 222);
        assert!(vanilla.available_languages.len() >= 75);

        // (a) Load Bombies resource pack with 0 errors.
        let bombies = build_resource_reload_snapshot(
            jar_path,
            std::slice::from_ref(&bombies_path),
            assets_opt,
            "en_US",
            4,
        )
        .expect("Bombies reload snapshot must succeed with 0 errors");

        assert_eq!(bombies.active_pack_names.len(), 1);
        assert!(bombies.extra_entity_assets.all_loaded_from_archive());
        assert!(bombies.vignette_mcmeta.blur && !bombies.vignette_mcmeta.clamp);
        assert!(bombies.pumpkinblur_mcmeta.blur && !bombies.pumpkinblur_mcmeta.clamp);
        assert!(!bombies.shadow_mcmeta.blur && bombies.shadow_mcmeta.clamp);
        assert!(bombies.glint_mcmeta.blur && !bombies.glint_mcmeta.clamp);
        assert_eq!(bombies.unicode_font.page_count(), 222);
        assert_eq!(
            bombies.sga_glyph_advances,
            compute_sga_char_widths(&bombies.misc_hud_textures.ascii_sga)
        );
        assert_eq!(
            bombies.sga_glyph_advances,
            bombies.misc_hud_textures.sga_glyph_advances
        );

        // (b) `diamond_sword` UV matches its exact pixel rect in the stitched `item_atlas`.
        let sword_rect = bombies
            .item_tile_rects
            .get("diamond_sword")
            .copied()
            .expect("diamond_sword must exist in item_tile_rects");
        assert_eq!(
            bombies.item_atlas.tile_rect_px("diamond_sword"),
            Some(sword_rect)
        );
        let sword_tile = bombies
            .item_atlas
            .get_opt("diamond_sword")
            .expect("diamond_sword must exist in item_atlas");
        let u_x0 = (sword_tile.u0 * bombies.item_atlas.width as f32).round() as u32;
        let v_y0 = (sword_tile.v0 * bombies.item_atlas.height as f32).round() as u32;
        let u_x1 = (sword_tile.u1 * bombies.item_atlas.width as f32).round() as u32;
        let v_y1 = (sword_tile.v1 * bombies.item_atlas.height as f32).round() as u32;
        assert_eq!(
            (u_x0, v_y0, u_x1 - u_x0, v_y1 - v_y0),
            sword_rect,
            "diamond_sword UV must match its exact pixel rect"
        );

        // (c) `water_flow` & `lava_flow` stay native 32x32 instead of crushed to 16x16.
        for flow in ["water_flow", "lava_flow"] {
            let rect = bombies
                .block_tile_rects
                .get(flow)
                .copied()
                .unwrap_or_else(|| panic!("{flow} missing from block_tile_rects"));
            assert_eq!(
                (rect.2, rect.3),
                (32, 32),
                "{flow} must remain native 32x32 (not crushed to 16x16)"
            );
            assert_eq!(bombies.block_atlas.tile_rect_px(flow), Some(rect));
            assert_eq!(bombies.block_atlas.tile_size_px(flow), Some(32));
        }

        // (d) Bombies' widgets.png, inventory.png, diamond_layer_1.png, ascii.png, particles.png,
        //     glint, chest_normal, and re-baked 3D block_icon_atlas differ from vanilla!
        assert_ne!(
            bombies.gui_textures.gui_widgets.rgba, vanilla.gui_textures.gui_widgets.rgba,
            "Bombies widgets.png must override vanilla"
        );
        assert_ne!(
            bombies.screen_textures.inventory.rgba, vanilla.screen_textures.inventory.rgba,
            "Bombies inventory.png must override vanilla"
        );
        assert_ne!(
            bombies.extra_entity_assets.armor.diamond_layer_1.rgba,
            vanilla.extra_entity_assets.armor.diamond_layer_1.rgba,
            "Bombies diamond_layer_1.png must override vanilla"
        );
        assert_ne!(
            bombies.gui_textures.font_ascii.rgba, vanilla.gui_textures.font_ascii.rgba,
            "Bombies ascii.png must override vanilla"
        );
        assert_ne!(
            bombies.block_icon_atlas.texture.rgba, vanilla.block_icon_atlas.texture.rgba,
            "re-baked 3D block_icon_atlas must reflect Bombies block & chest textures"
        );
        assert!(
            bombies.block_icon_atlas.get(2, 0).is_some()
                && bombies.block_icon_atlas.get(54, 0).is_some()
                && bombies.block_icon_atlas.get(397, 3).is_some()
                && bombies.block_icon_atlas.get_named("item_banner_1").is_some(),
            "re-baked block_icon_atlas must contain grass, chest, skulls, and banners"
        );

        // Decoded pack.png thumbnail for Bombies must be present.
        assert!(
            !bombies.pack_icons.is_empty(),
            "Bombies pack.png thumbnail must be decoded into pack_icons"
        );
        let bombies_icon = bombies
            .pack_icons
            .values()
            .next()
            .expect("Bombies pack icon");
        assert!(bombies_icon.width > 0 && bombies_icon.height > 0);

        // (e) Bombies' 15 `.mcmeta` animations are discovered (+ 3 untouched vanilla: portal, clock, compass = 18).
        assert_eq!(
            vanilla.flipbooks.len(),
            11,
            "vanilla should discover 11 flipbook animations"
        );
        assert_eq!(
            bombies.flipbooks.len(),
            18,
            "Bombies (15) + untouched vanilla (portal, clock, compass = 3) must yield 18 flipbooks, got {:?}",
            bombies.flipbooks.sprite_names()
        );
        for custom in [
            "furnace_front_on",
            "glowstone",
            "torch_on",
            "diamond",
            "emerald",
            "gold_ingot",
            "iron_ingot",
            "water_flow",
            "lava_flow",
            "portal",
            "clock",
            "compass",
        ] {
            assert!(
                bombies.flipbooks.get(custom).is_some(),
                "expected flipbook sprite '{custom}' to be discovered with Bombies loaded"
            );
        }

        // (f) Unloading back to `&[]` produces bit-identical atlases to fresh vanilla startup.
        let unloaded = build_resource_reload_snapshot(jar_path, &[], assets_opt, "en_US", 4)
            .expect("unload back to vanilla must succeed");
        assert_eq!(unloaded.block_atlas.width, vanilla.block_atlas.width);
        assert_eq!(unloaded.block_atlas.height, vanilla.block_atlas.height);
        assert_eq!(unloaded.block_atlas.rgba, vanilla.block_atlas.rgba);
        assert_eq!(unloaded.block_tile_rects, vanilla.block_tile_rects);
        assert_eq!(unloaded.item_atlas.width, vanilla.item_atlas.width);
        assert_eq!(unloaded.item_atlas.height, vanilla.item_atlas.height);
        assert_eq!(unloaded.item_atlas.rgba, vanilla.item_atlas.rgba);
        assert_eq!(unloaded.item_tile_rects, vanilla.item_tile_rects);
        assert_eq!(
            unloaded.block_icon_atlas.texture.rgba,
            vanilla.block_icon_atlas.texture.rgba
        );
        assert_eq!(unloaded.ascii_char_widths, vanilla.ascii_char_widths);
        assert_eq!(unloaded.flipbooks.sprite_names(), vanilla.flipbooks.sprite_names());
    }

    #[test]
    fn sounds_json_replace_true_and_lang_overlay_work_across_pack_stack() {
        let jar_path = crate::test_assets::client_jar();
        if !jar_path.exists() {
            return;
        }
        let temp = crate::test_dir::TestDir::new();
        let dir = temp.path().join("fixture");
        let _ = std::fs::create_dir_all(&dir);
        let overlay_zip_path = dir.join("custom_overlay.zip");

        {
            let file = std::fs::File::create(&overlay_zip_path).expect("create overlay zip");
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();

            zip.start_file("pack.mcmeta", opts).unwrap();
            zip.write_all(br#"{"pack":{"pack_format":1,"description":"Overlay Test"}}"#)
                .unwrap();

            zip.start_file("assets/minecraft/lang/en_US.lang", opts)
                .unwrap();
            zip.write_all(b"item.swordDiamond.name=Custom Blade\n")
                .unwrap();

            zip.start_file("assets/minecraft/texts/splashes.txt", opts)
                .unwrap();
            zip.write_all(b"Custom Reload Splash!\n").unwrap();

            zip.start_file("assets/minecraft/sounds.json", opts)
                .unwrap();
            zip.write_all(
                br#"{
                    "ambient.weather.rain": {
                        "category": "weather",
                        "replace": true,
                        "sounds": ["custom/soft_rain"]
                    },
                    "custom.event": {
                        "category": "master",
                        "sounds": ["custom/ping"]
                    }
                }"#,
            )
            .unwrap();
            zip.finish().unwrap();
        }

        let assets_dir = crate::i18n::discover_assets_dir(jar_path);
        let assets_opt = assets_dir.as_deref();

        let snap = build_resource_reload_snapshot(
            jar_path,
            &[overlay_zip_path.clone()],
            assets_opt,
            "en_US",
            4,
        )
        .expect("build overlay snapshot");

        // Lang override wins while preserving untouched vanilla keys.
        assert_eq!(
            snap.i18n.entries().get("item.swordDiamond.name").map(String::as_str),
            Some("Custom Blade")
        );
        assert!(snap.i18n.entries().contains_key("menu.singleplayer"));

        // Splash override wins.
        assert_eq!(snap.splashes, vec!["Custom Reload Splash!".to_owned()]);

        // sounds.json `"replace": true` replaces vanilla rain sounds completely.
        let rain = snap
            .merged_sounds
            .get("ambient.weather.rain")
            .expect("rain sound event");
        assert_eq!(rain.sounds.len(), 1);
        assert_eq!(rain.sounds[0].name, "custom/soft_rain");
        assert!(snap.merged_sounds.contains_key("custom.event"));
        assert!(
            snap.merged_sounds_json()
                .as_deref()
                .is_some_and(|s| s.contains("custom/soft_rain"))
        );

        let _ = std::fs::remove_file(&overlay_zip_path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn default_pack_icon_and_load_pack_icon_png_work_for_zip_and_dir_packs() {
        let temp = crate::test_dir::TestDir::new();
        let dir = temp.path().join("fixture");
        let folder_pack = dir.join("folder_pack");
        std::fs::create_dir_all(&folder_pack).unwrap();

        // Encode a crisp 4x4 RGBA PNG icon
        let mut png_bytes = Vec::new();
        {
            let img = RgbaImage::from_fn(4, 4, |x, y| {
                image::Rgba([(x * 60) as u8, (y * 60) as u8, 180, 255])
            });
            let mut cursor = std::io::Cursor::new(&mut png_bytes);
            img.write_to(&mut cursor, image::ImageFormat::Png).unwrap();
        }

        // 1. Folder pack `pack.png`
        std::fs::write(folder_pack.join("pack.png"), &png_bytes).unwrap();
        let folder_icon = load_pack_icon_png(&folder_pack).expect("folder pack icon");
        assert_eq!((folder_icon.width, folder_icon.height), (4, 4));
        assert_eq!(folder_icon.rgba[2], 180);

        // 2. Zip pack `pack.png`
        let zip_pack = dir.join("zip_pack.zip");
        {
            let file = std::fs::File::create(&zip_pack).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("pack.png", opts).unwrap();
            zip.write_all(&png_bytes).unwrap();
            zip.finish().unwrap();
        }
        let zip_icon = load_pack_icon_png(&zip_pack).expect("zip pack icon");
        assert_eq!((zip_icon.width, zip_icon.height), (4, 4));
        assert_eq!(zip_icon.rgba, folder_icon.rgba);

        // 3. Real vanilla jar snapshot exposes `"__default__"` icon when `pack.png` is present
        let jar_path = crate::test_assets::client_jar();
        if jar_path.exists() {
            let jar_icon = load_pack_icon_png(jar_path);
            let snap = build_resource_reload_snapshot(jar_path, &[], None, "en_US", 4)
                .expect("vanilla snapshot");
            if let Some(expected) = jar_icon {
                let default_icon = snap
                    .pack_icons
                    .get("__default__")
                    .expect("snapshot.pack_icons must contain __default__ from base jar pack.png");
                assert_eq!(
                    (default_icon.width, default_icon.height),
                    (expected.width, expected.height)
                );
            }
        }

    }
}

fn pack_properties(src: &str) -> impl Iterator<Item=(&str,&str)> {
    src.trim_start_matches('\u{feff}').lines().filter_map(|line| {
        let (key,value) = line.split_once(['=', ':'])?;
        Some((key.trim(), value.trim()))
    })
}

fn parse_text_colors(src: &str) -> [Option<u32>; 34] {
    let mut colors = [None; 34];
    for (key, value) in pack_properties(src) {
        let index = match key {
            "text.xpbar" => 32,
            "text.boss" => 33,
            _ => match key.strip_prefix("text.code.").and_then(|v| v.parse::<usize>().ok()) {
                Some(i @ 0..=31) => i,
                _ => continue,
            }
        };
        let hex = value.strip_prefix('#').unwrap_or(value);
        if hex.len() == 6 && let Ok(rgb) = u32::from_str_radix(hex,16) {
            colors[index] = Some(rgb);
        }
    }
    colors
}

#[test]
fn pack_text_colors_ignore_malformed_entries() {
    let colors = parse_text_colors("text.xpbar=62FFFF\r\ntext.boss = 8e91ff\ntext.code.0=000000\ntext.code.18=#012345\ntext.code.32=FFFFFF\ntext.code.1=ffffzz");
    assert_eq!((colors[32],colors[33]),(Some(0x62ffff),Some(0x8e91ff)));
    assert_eq!((colors[0],colors[18],colors[1]),(Some(0),Some(0x12345),None));
}
