//! Armor, entity variants, banners, world and GUI textures.

use std::collections::HashMap;
use std::path::Path;

use image::RgbaImage;

use crate::{AssetError, RgbaTexture, VanillaAssets};
use crate::texture_group::{load_archive_texture, texture_group, texture_paths};

texture_group! {
    /// Layer 2 covers leggings. Leather also has an undyed trim overlay.
    ArmorTextures, ARMOR_TEXTURE_PATHS, 12, "models/armor/";
    leather_layer_1 => "leather_layer_1",
    leather_layer_2 => "leather_layer_2",
    leather_layer_1_overlay => "leather_layer_1_overlay",
    leather_layer_2_overlay => "leather_layer_2_overlay",
    chainmail_layer_1 => "chainmail_layer_1",
    chainmail_layer_2 => "chainmail_layer_2",
    iron_layer_1 => "iron_layer_1",
    iron_layer_2 => "iron_layer_2",
    diamond_layer_1 => "diamond_layer_1",
    diamond_layer_2 => "diamond_layer_2",
    gold_layer_1 => "gold_layer_1",
    gold_layer_2 => "gold_layer_2",
}

impl ArmorTextures {
    /// Look up an armor layer texture matching vanilla 1.8.9 `LayerArmorBase.getArmorResource`.
    ///
    /// - `tier_name`: `"leather"` (or `"cloth"`), `"chainmail"` (or `"chain"`), `"iron"`,
    ///   `"diamond"`, or `"gold"` (or `"golden"`), matched ASCII case-insensitively.
    /// - `layer`: `1` (helmet / chestplate / boots) or `2` (leggings).
    /// - `is_overlay`: `true` selects the undyed trim overlay texture (present only for leather).
    pub fn get(&self, tier_name: &str, layer: u8, is_overlay: bool) -> Option<&RgbaTexture> {
        let tier = tier_name.to_ascii_lowercase();
        match (tier.as_str(), layer, is_overlay) {
            ("leather" | "cloth", 1, false) => Some(&self.leather_layer_1),
            ("leather" | "cloth", 2, false) => Some(&self.leather_layer_2),
            ("leather" | "cloth", 1, true) => Some(&self.leather_layer_1_overlay),
            ("leather" | "cloth", 2, true) => Some(&self.leather_layer_2_overlay),
            ("chainmail" | "chain", 1, false) => Some(&self.chainmail_layer_1),
            ("chainmail" | "chain", 2, false) => Some(&self.chainmail_layer_2),
            ("iron", 1, false) => Some(&self.iron_layer_1),
            ("iron", 2, false) => Some(&self.iron_layer_2),
            ("diamond", 1, false) => Some(&self.diamond_layer_1),
            ("diamond", 2, false) => Some(&self.diamond_layer_2),
            ("gold" | "golden", 1, false) => Some(&self.gold_layer_1),
            ("gold" | "golden", 2, false) => Some(&self.gold_layer_2),
            _ => None,
        }
    }

    /// Map a vanilla 1.8.9 `LayerArmorBase` armor slot index (`1` = boots, `2` = leggings,
    /// `3` = chestplate, `4` = helmet) to its armor layer number (`2` for leggings, `1` otherwise).
    pub const fn layer_for_slot(armor_slot: u8) -> u8 {
        if armor_slot == 2 { 2 } else { 1 }
    }
}

texture_group! {
    /// World overlays, paintings, maps and block entities.
    SpecialWorldTextures, SPECIAL_WORLD_TEXTURE_PATHS, 12, "";
    paintings => "painting/paintings_kristoffer_zetterstrand",
    enchanted_item_glint => "misc/enchanted_item_glint",
    map_background => "map/map_background",
    map_icons => "map/map_icons",
    beacon_beam => "entity/beacon_beam",
    enchanting_table_book => "entity/enchanting_table_book",
    banner_base => "entity/banner_base",
    chest_normal_double => "entity/chest/normal_double",
    chest_ender => "entity/chest/ender",
    chest_trapped => "entity/chest/trapped",
    chest_trapped_double => "entity/chest/trapped_double",
    forcefield => "misc/forcefield",
}

impl SpecialWorldTextures {
    pub fn get(&self, name: &str) -> Option<&RgbaTexture> {
        match name {
            "paintings" => Some(&self.paintings),
            "enchanted_item_glint" => Some(&self.enchanted_item_glint),
            "map_background" => Some(&self.map_background),
            "map_icons" => Some(&self.map_icons),
            "beacon_beam" => Some(&self.beacon_beam),
            "enchanting_table_book" => Some(&self.enchanting_table_book),
            "banner_base" => Some(&self.banner_base),
            "chest_normal_double" => Some(&self.chest_normal_double),
            "chest_ender" => Some(&self.chest_ender),
            "chest_trapped" => Some(&self.chest_trapped),
            "chest_trapped_double" => Some(&self.chest_trapped_double),
            "forcefield" => Some(&self.forcefield),
            _ => None,
        }
    }

    /// Compute normalized `(u0, v0, u1, v1)` UVs inside the 256×256 vanilla
    /// `paintings_kristoffer_zetterstrand.png` sheet for a painting motif defined by
    /// `(offset_x_px, offset_y_px, width_px, height_px)` (matching `EntityPainting.EnumArt`).
    pub fn painting_uv(
        offset_x_px: u32,
        offset_y_px: u32,
        width_px: u32,
        height_px: u32,
    ) -> (f32, f32, f32, f32) {
        const SHEET: f32 = 256.0;
        let u0 = (offset_x_px.min(256) as f32) / SHEET;
        let v0 = (offset_y_px.min(256) as f32) / SHEET;
        let u1 = (offset_x_px.saturating_add(width_px).min(256) as f32) / SHEET;
        let v1 = (offset_y_px.saturating_add(height_px).min(256) as f32) / SHEET;
        (u0, v0, u1, v1)
    }

    /// Compute normalized `(u0, v0, u1, v1)` UVs inside the 32×32 vanilla `map_icons.png`
    /// 4×4 sprite grid (`icon_type % 16`, matching `MapItemRenderer`).
    pub fn map_icon_uv(icon_type: u8) -> (f32, f32, f32, f32) {
        let idx = icon_type % 16;
        let col = (idx % 4) as f32;
        let row = (idx / 4) as f32;
        (col * 0.25, row * 0.25, (col + 1.0) * 0.25, (row + 1.0) * 0.25)
    }
}

texture_group! {
    /// Container, achievement and selection screens.
    ExtraGuiTextures, EXTRA_GUI_TEXTURE_PATHS, 8, "gui/";
    book => "book",
    villager => "container/villager",
    beacon => "container/beacon",
    horse => "container/horse",
    achievement_background => "achievement/achievement_background",
    stats_icons => "container/stats_icons",
    resource_packs => "resource_packs",
    server_selection => "server_selection",
}

impl ExtraGuiTextures {
    pub fn get(&self, name: &str) -> Option<&RgbaTexture> {
        match name {
            "book" => Some(&self.book),
            "villager" => Some(&self.villager),
            "beacon" => Some(&self.beacon),
            "horse" => Some(&self.horse),
            "achievement_background" => Some(&self.achievement_background),
            "stats_icons" => Some(&self.stats_icons),
            "resource_packs" => Some(&self.resource_packs),
            "server_selection" => Some(&self.server_selection),
            _ => None,
        }
    }
}

/// Additional skins, overlays, beams, horse coats and armor.
pub const ENTITY_VARIANT_TEXTURE_PATHS: [(&str, &str); 55] = texture_paths! {
    "entity/";
    "armorstand_wood" => "armorstand/wood",
    "wither_skeleton" => "skeleton/wither_skeleton",
    "zombie_villager" => "zombie/zombie_villager",
    "villager_farmer" => "villager/farmer",
    "villager_librarian" => "villager/librarian",
    "villager_priest" => "villager/priest",
    "villager_smith" => "villager/smith",
    "villager_butcher" => "villager/butcher",
    "cat_black" => "cat/black",
    "cat_red" => "cat/red",
    "cat_siamese" => "cat/siamese",
    "rabbit_white" => "rabbit/white",
    "rabbit_black" => "rabbit/black",
    "rabbit_gold" => "rabbit/gold",
    "rabbit_salt" => "rabbit/salt",
    "rabbit_white_splotched" => "rabbit/white_splotched",
    "rabbit_toast" => "rabbit/toast",
    "rabbit_caerbannog" => "rabbit/caerbannog",
    "wolf_tame" => "wolf/wolf_tame",
    "wolf_angry" => "wolf/wolf_angry",
    "pig_saddle" => "pig/pig_saddle",
    "spider_eyes" => "spider_eyes",
    "enderman_eyes" => "enderman/enderman_eyes",
    "ghast_shooting" => "ghast/ghast_shooting",
    "guardian_elder" => "guardian_elder",
    "guardian_beam" => "guardian_beam",
    "wither_invulnerable" => "wither/wither_invulnerable",
    "wither_armor" => "wither/wither_armor",
    "endercrystal_beam" => "endercrystal/endercrystal_beam",
    "dragon_exploding" => "enderdragon/dragon_exploding",
    "horse_white" => "horse/horse_white",
    "horse_creamy" => "horse/horse_creamy",
    "horse_chestnut" => "horse/horse_chestnut",
    "horse_black" => "horse/horse_black",
    "horse_gray" => "horse/horse_gray",
    "horse_darkbrown" => "horse/horse_darkbrown",
    "horse_markings_white" => "horse/horse_markings_white",
    "horse_markings_whitefield" => "horse/horse_markings_whitefield",
    "horse_markings_whitedots" => "horse/horse_markings_whitedots",
    "horse_markings_blackdots" => "horse/horse_markings_blackdots",
    "donkey" => "horse/donkey",
    "mule" => "horse/mule",
    "horse_zombie" => "horse/horse_zombie",
    "horse_skeleton" => "horse/horse_skeleton",
    "horse_armor_iron" => "horse/armor/horse_armor_iron",
    "horse_armor_gold" => "horse/armor/horse_armor_gold",
    "horse_armor_diamond" => "horse/armor/horse_armor_diamond",
    "lead_knot" => "lead_knot",
    "alex" => "alex",
    "chest_christmas" => "chest/christmas",
    "chest_christmas_double" => "chest/christmas_double",
    "end_portal" => "end_portal",
    "endercrystal" => "endercrystal/endercrystal",
    "dragon_eyes" => "enderdragon/dragon_eyes",
    "experience_orb" => "experience_orb",
};

/// Vanilla pattern codes and their mask textures.
pub const BANNER_PATTERN_PATHS: [(&str, &str); 39] = texture_paths! {
    "entity/banner/";
    "b" => "base",
    "bl" => "square_bottom_left",
    "br" => "square_bottom_right",
    "tl" => "square_top_left",
    "tr" => "square_top_right",
    "bs" => "stripe_bottom",
    "ts" => "stripe_top",
    "ls" => "stripe_left",
    "rs" => "stripe_right",
    "cs" => "stripe_center",
    "ms" => "stripe_middle",
    "drs" => "stripe_downright",
    "dls" => "stripe_downleft",
    "ss" => "small_stripes",
    "cr" => "cross",
    "sc" => "straight_cross",
    "bt" => "triangle_bottom",
    "tt" => "triangle_top",
    "bts" => "triangles_bottom",
    "tts" => "triangles_top",
    "ld" => "diagonal_left",
    "rd" => "diagonal_up_right",
    "lud" => "diagonal_up_left",
    "rud" => "diagonal_right",
    "mc" => "circle",
    "mr" => "rhombus",
    "vh" => "half_vertical",
    "hh" => "half_horizontal",
    "vhr" => "half_vertical_right",
    "hhb" => "half_horizontal_bottom",
    "bo" => "border",
    "cbo" => "curly_border",
    "cre" => "creeper",
    "gra" => "gradient",
    "gru" => "gradient_up",
    "bri" => "bricks",
    "sku" => "skull",
    "flo" => "flower",
    "moj" => "mojang",
};

/// Additional vanilla 1.8.9 entity skins, mob variants, emissive eyes, saddles, beams,
/// horse coats/markings/armor, and special entity textures loaded directly from `1.8.9.jar`.
#[derive(Debug, Clone)]
pub struct EntityVariantTextures {
    pub textures: HashMap<String, RgbaTexture>,
    /// Keys that were absent or unreadable in the archive and received vanilla's missing texture.
    pub missing_entries: Vec<String>,
}

impl EntityVariantTextures {
    /// Load all 55 entity variant/overlay PNGs from `assets`, falling back to vanilla's
    /// canonical 16×16 magenta/black missing texture if an entry is absent.
    pub fn load(assets: &mut VanillaAssets) -> Self {
        Self::load_with(|key, path, missing| load_archive_texture(assets, key, path, missing))
    }

    pub(crate) fn load_with(
        mut load: impl FnMut(&str, &str, &mut Vec<String>) -> RgbaTexture,
    ) -> Self {
        let mut missing_entries = Vec::new();
        let textures = ENTITY_VARIANT_TEXTURE_PATHS.into_iter()
            .map(|(key, path)| (key.to_owned(), load(key, path, &mut missing_entries)))
            .collect();
        Self {
            textures,
            missing_entries,
        }
    }

    /// Look up an entity variant/overlay texture by canonical key (e.g. `"wither_skeleton"`,
    /// `"villager_farmer"`, `"horse_armor_diamond"`, `"lead_knot"`).
    pub fn get(&self, name: &str) -> Option<&RgbaTexture> {
        self.textures.get(name)
    }

    /// Return all 55 entity variant texture keys sorted alphabetically.
    pub fn list_names(&self) -> Vec<&'static str> {
        let mut names: Vec<&'static str> = ENTITY_VARIANT_TEXTURE_PATHS
            .iter()
            .map(|&(k, _)| k)
            .collect();
        names.sort_unstable();
        names
    }

    /// Number of entity variant textures stored in this struct (`55`).
    pub const fn len(&self) -> usize {
        ENTITY_VARIANT_TEXTURE_PATHS.len()
    }

    /// Always `false` since all 55 slots are populated (from archive or missing texture).
    pub const fn is_empty(&self) -> bool {
        false
    }
}

fn load_banner_patterns_with_missing(
    assets: &mut VanillaAssets,
) -> (HashMap<String, RgbaImage>, Vec<String>) {
    let mut patterns = HashMap::with_capacity(BANNER_PATTERN_PATHS.len());
    let mut missing = Vec::new();
    for &(code, path) in &BANNER_PATTERN_PATHS {
        match assets
            .read_bytes(path)
            .and_then(|bytes| Ok(image::load_from_memory(&bytes)?.to_rgba8()))
        {
            Ok(img) if img.width() > 0 && img.height() > 0 => {
                patterns.insert(code.to_owned(), img);
            }
            _ => {
                missing.push(format!("banner_{code}"));
            }
        }
    }
    (patterns, missing)
}

/// Complete bundle of all armor, special world/entity/misc, extra GUI, entity variant/overlay,
/// and banner pattern textures loaded from a Minecraft 1.8.9 archive.
#[derive(Debug, Clone)]
pub struct ExtraEntityAssetBundle {
    pub armor: ArmorTextures,
    pub special_world: SpecialWorldTextures,
    pub extra_gui: ExtraGuiTextures,
    pub entity_variants: EntityVariantTextures,
    /// All 39 vanilla 1.8.9 banner pattern masks keyed by pattern code (`"b"`, `"bs"`, `"cre"`, `"moj"`, etc.).
    pub banner_patterns: HashMap<String, RgbaImage>,
    /// Banner pattern keys (`banner_<code>`) that were absent or unreadable in the archive.
    pub missing_banner_patterns: Vec<String>,
}

impl ExtraEntityAssetBundle {
    /// Total number of textures in this bundle (`12 + 12 + 8 + 55 + 39 = 126`).
    pub const fn total_texture_count(&self) -> usize {
        self.armor.len()
            + self.special_world.len()
            + self.extra_gui.len()
            + self.entity_variants.len()
            + BANNER_PATTERN_PATHS.len()
    }

    /// Look up a loaded banner pattern mask by its vanilla 1.8.9 code (e.g. `"bs"`, `"cre"`, `"moj"`).
    pub fn get_banner_pattern(&self, code: &str) -> Option<&RgbaImage> {
        self.banner_patterns.get(code)
    }

    /// Number of entries that fell back or were missing because they were absent or unreadable
    /// in the archive.
    pub fn missing_count(&self) -> usize {
        self.armor.missing_entries.len()
            + self.special_world.missing_entries.len()
            + self.extra_gui.missing_entries.len()
            + self.entity_variants.missing_entries.len()
            + self.missing_banner_patterns.len()
    }

    /// Returns `true` when every single one of the 126 textures was decoded directly from the archive.
    pub fn all_loaded_from_archive(&self) -> bool {
        self.missing_count() == 0
    }

    /// Collect all missing entry keys across armor, special world, extra GUI, entity variants,
    /// and banner patterns.
    pub fn missing_entries(&self) -> Vec<&str> {
        let mut out = Vec::with_capacity(self.missing_count());
        out.extend(self.armor.missing_entries.iter().map(String::as_str));
        out.extend(
            self.special_world
                .missing_entries
                .iter()
                .map(String::as_str),
        );
        out.extend(self.extra_gui.missing_entries.iter().map(String::as_str));
        out.extend(
            self.entity_variants
                .missing_entries
                .iter()
                .map(String::as_str),
        );
        out.extend(self.missing_banner_patterns.iter().map(String::as_str));
        out
    }

    /// Verify that all 126 textures loaded directly from the archive without fallbacks.
    pub fn verify_all_present(&self) -> Result<(), AssetError> {
        let missing = self.missing_entries();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(AssetError::Missing(missing.join(", ")))
        }
    }
}

/// Open `archive_path` (`1.8.9.jar` / `client.zip`) and load all armor, special world,
/// extra GUI, entity variant/overlay, and banner pattern textures into an
/// [`ExtraEntityAssetBundle`].
///
/// Missing entries inside synthetic test archives receive vanilla's canonical 16×16 magenta/black
/// missing texture recorded in each sub-struct's `missing_entries` list.
pub fn load_extra_entity_assets(
    archive_path: impl AsRef<Path>,
) -> Result<ExtraEntityAssetBundle, AssetError> {
    let mut assets = VanillaAssets::open(archive_path)?;
    Ok(load_extra_entity_assets_from_archive(&mut assets))
}

/// Load all armor, special world, extra GUI, entity variant/overlay, and banner pattern textures
/// from an already-open [`VanillaAssets`] archive.
pub fn load_extra_entity_assets_from_archive(
    assets: &mut VanillaAssets,
) -> ExtraEntityAssetBundle {
    let armor = ArmorTextures::load(assets);
    let special_world = SpecialWorldTextures::load(assets);
    let extra_gui = ExtraGuiTextures::load(assets);
    let entity_variants = EntityVariantTextures::load(assets);
    let (banner_patterns, missing_banner_patterns) = load_banner_patterns_with_missing(assets);
    ExtraEntityAssetBundle {
        armor,
        special_world,
        extra_gui,
        entity_variants,
        banner_patterns,
        missing_banner_patterns,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::Path;

    use super::*;


    fn assert_exact_texture(label: &str, tex: &RgbaTexture, expected_dims: (u32, u32)) {
        assert_eq!(
            (tex.width, tex.height),
            expected_dims,
            "texture '{label}' dimensions mismatch"
        );
        assert_eq!(
            tex.rgba.len(),
            (tex.width * tex.height * 4) as usize,
            "texture '{label}' RGBA byte length mismatch"
        );
        assert!(
            tex.rgba.iter().any(|&b| b != 0),
            "texture '{label}' must contain non-zero pixel data"
        );
    }

    #[test]
    fn loads_all_32_vanilla_189_textures_from_real_client_zip() {
        let override_path = std::env::var_os("VALK_BENCH_ASSETS");
        let jar_path = override_path.as_deref().map(Path::new).unwrap_or(crate::test_assets::client_jar());
        assert!(
            jar_path.exists(),
            "official Minecraft 1.8.9 client.zip not found at {}", jar_path.display()
        );

        let bundle = load_extra_entity_assets(jar_path).expect("load_extra_entity_assets");
        assert_eq!(bundle.total_texture_count(), 126);
        assert_eq!(bundle.missing_count(), 0);
        assert!(bundle.all_loaded_from_archive());
        assert!(bundle.missing_entries().is_empty());
        bundle
            .verify_all_present()
            .expect("all 126 PNGs must exist in official 1.8.9 client.zip");

        // 1. All 12 armor textures must be exact 64x32 vanilla dimensions.
        assert_eq!(bundle.armor.len(), 12);
        assert!(!bundle.armor.is_empty());
        assert!(bundle.armor.missing_entries.is_empty());
        for (key, tex) in bundle.armor.iter() {
            assert_exact_texture(key, tex, (64, 32));
        }

        // Verify armor lookup helper across all tiers, layers, aliases, and overlays.
        for tier in ["leather", "chainmail", "iron", "diamond", "gold"] {
            for layer in [1u8, 2u8] {
                let tex = bundle
                    .armor
                    .get(tier, layer, false)
                    .unwrap_or_else(|| panic!("missing armor texture {tier} layer {layer}"));
                assert_exact_texture(&format!("{tier}_layer_{layer}"), tex, (64, 32));
            }
        }
        assert!(bundle.armor.get("LEATHER", 1, true).is_some());
        assert!(bundle.armor.get("cloth", 2, true).is_some());
        assert!(bundle.armor.get("chain", 1, false).is_some());
        assert!(bundle.armor.get("golden", 2, false).is_some());
        assert!(bundle.armor.get("iron", 1, true).is_none());
        assert!(bundle.armor.get("diamond", 2, true).is_none());
        assert!(bundle.armor.get("diamond", 0, false).is_none());
        assert!(bundle.armor.get("diamond", 3, false).is_none());
        assert!(bundle.armor.get("netherite", 1, false).is_none());

        assert_eq!(ArmorTextures::layer_for_slot(1), 1);
        assert_eq!(ArmorTextures::layer_for_slot(2), 2);
        assert_eq!(ArmorTextures::layer_for_slot(3), 1);
        assert_eq!(ArmorTextures::layer_for_slot(4), 1);

        let armor_names = bundle.armor.list_names();
        assert_eq!(armor_names.len(), 12);
        assert!(armor_names.windows(2).all(|w| w[0] <= w[1]));

        // 2. All 12 special world textures with exact 1.8.9 pixel dimensions.
        assert_eq!(bundle.special_world.len(), 12);
        assert!(!bundle.special_world.is_empty());
        assert!(bundle.special_world.missing_entries.is_empty());

        let expected_special: [(&str, (u32, u32)); 12] = [
            ("paintings", (256, 256)),
            ("enchanted_item_glint", (64, 64)),
            ("map_background", (64, 64)),
            ("map_icons", (32, 32)),
            ("beacon_beam", (16, 16)),
            ("enchanting_table_book", (64, 32)),
            ("banner_base", (64, 64)),
            ("chest_normal_double", (128, 64)),
            ("chest_ender", (64, 64)),
            ("chest_trapped", (64, 64)),
            ("chest_trapped_double", (128, 64)),
            ("forcefield", (16, 16)),
        ];
        for (key, dims) in expected_special {
            let tex = bundle
                .special_world
                .get(key)
                .unwrap_or_else(|| panic!("missing special world texture '{key}'"));
            assert_exact_texture(key, tex, dims);
        }
        assert!(bundle.special_world.get("nonexistent").is_none());

        let special_names = bundle.special_world.list_names();
        assert_eq!(special_names.len(), 12);
        assert!(special_names.windows(2).all(|w| w[0] <= w[1]));

        // 3. All 8 extra GUI textures with exact 1.8.9 pixel dimensions.
        assert_eq!(bundle.extra_gui.len(), 8);
        assert!(!bundle.extra_gui.is_empty());
        assert!(bundle.extra_gui.missing_entries.is_empty());

        let expected_gui: [(&str, (u32, u32)); 8] = [
            ("book", (256, 256)),
            ("villager", (256, 256)),
            ("beacon", (256, 256)),
            ("horse", (256, 256)),
            ("achievement_background", (256, 256)),
            ("stats_icons", (128, 128)),
            ("resource_packs", (256, 256)),
            ("server_selection", (256, 256)),
        ];
        for (key, dims) in expected_gui {
            let tex = bundle
                .extra_gui
                .get(key)
                .unwrap_or_else(|| panic!("missing extra GUI texture '{key}'"));
            assert_exact_texture(key, tex, dims);
        }
        assert!(bundle.extra_gui.get("nonexistent").is_none());

        let gui_names = bundle.extra_gui.list_names();
        assert_eq!(gui_names.len(), 8);
        assert!(gui_names.windows(2).all(|w| w[0] <= w[1]));

        // 4. All 55 entity variant/overlay textures must load cleanly with zero fallbacks.
        assert_eq!(bundle.entity_variants.len(), 55);
        assert!(!bundle.entity_variants.is_empty());
        assert!(bundle.entity_variants.missing_entries.is_empty());
        for &(key, _) in &ENTITY_VARIANT_TEXTURE_PATHS {
            let tex = bundle
                .entity_variants
                .get(key)
                .unwrap_or_else(|| panic!("missing entity variant texture '{key}'"));
            assert!(tex.width > 0 && tex.height > 0);
            assert_eq!(tex.rgba.len(), (tex.width * tex.height * 4) as usize);
            assert!(tex.rgba.iter().any(|&b| b != 0));
        }

        // 5. All 39 banner pattern masks must load cleanly keyed by exact vanilla pattern code.
        assert_eq!(bundle.banner_patterns.len(), 39);
        assert!(bundle.missing_banner_patterns.is_empty());
        for &(code, _) in &BANNER_PATTERN_PATHS {
            let img = bundle
                .get_banner_pattern(code)
                .unwrap_or_else(|| panic!("missing banner pattern '{code}'"));
            assert_eq!((img.width(), img.height()), (64, 64));
        }
        assert!(bundle.get_banner_pattern("bs").is_some());
        assert!(bundle.get_banner_pattern("ts").is_some());
        assert!(bundle.get_banner_pattern("cre").is_some());
        assert!(bundle.get_banner_pattern("sku").is_some());
        assert!(bundle.get_banner_pattern("flo").is_some());
        assert!(bundle.get_banner_pattern("moj").is_some());
    }

    #[test]
    fn graceful_fallbacks_when_synthetic_archive_is_empty() {
        let mut tmp_path = std::env::temp_dir();
        tmp_path.push(format!(
            "valk_extra_entity_textures_empty_{}.zip",
            std::process::id()
        ));

        {
            let file = std::fs::File::create(&tmp_path).expect("create temp zip");
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            writer
                .start_file("META-INF/MANIFEST.MF", options)
                .expect("start manifest");
            writer
                .write_all(b"Manifest-Version: 1.0\n")
                .expect("write manifest");
            writer.finish().expect("finish temp zip");
        }

        let bundle = load_extra_entity_assets(&tmp_path)
            .expect("load_extra_entity_assets should fall back gracefully on empty archive");
        let _ = std::fs::remove_file(&tmp_path);

        assert_eq!(bundle.total_texture_count(), 126);
        assert_eq!(bundle.missing_count(), 126);
        assert!(!bundle.all_loaded_from_archive());
        assert_eq!(bundle.missing_entries().len(), 126);
        assert!(matches!(
            bundle.verify_all_present(),
            Err(AssetError::Missing(_))
        ));

        let assert_vanilla_missing = |key: &str, tex: &RgbaTexture| {
            assert_exact_texture(key, tex, (16, 16));
            assert_eq!(&tex.rgba[0..4], &[248, 0, 248, 255], "'{key}' top-left must be magenta");
            assert_eq!(&tex.rgba[(8 * 4)..(8 * 4 + 4)], &[0, 0, 0, 255], "'{key}' top-right must be black");
            assert_eq!(
                &tex.rgba[((8 * 16 + 8) * 4)..((8 * 16 + 8) * 4 + 4)],
                &[248, 0, 248, 255],
                "'{key}' bottom-right must be magenta"
            );
        };

        assert_eq!(bundle.armor.missing_entries.len(), 12);
        for (key, tex) in bundle.armor.iter() {
            assert_vanilla_missing(key, tex);
        }

        assert_eq!(bundle.special_world.missing_entries.len(), 12);
        for (key, tex) in bundle.special_world.iter() {
            assert_vanilla_missing(key, tex);
        }

        assert_eq!(bundle.extra_gui.missing_entries.len(), 8);
        for (key, tex) in bundle.extra_gui.iter() {
            assert_vanilla_missing(key, tex);
        }

        assert_eq!(bundle.entity_variants.missing_entries.len(), 55);
        for &(key, _) in &ENTITY_VARIANT_TEXTURE_PATHS {
            let tex = bundle.entity_variants.get(key).expect("missing fallback entry");
            assert_vanilla_missing(key, tex);
        }

        assert!(bundle.banner_patterns.is_empty());
        assert_eq!(bundle.missing_banner_patterns.len(), 39);
    }

    #[test]
    fn painting_and_map_icon_uv_helpers_match_vanilla_189() {
        // Kebab painting: offset (0, 0), size 16x16 in 256x256 sheet.
        assert_eq!(
            SpecialWorldTextures::painting_uv(0, 0, 16, 16),
            (0.0, 0.0, 0.0625, 0.0625)
        );
        // Donkey Kong painting: offset (192, 112), size 64x48 in 256x256 sheet.
        assert_eq!(
            SpecialWorldTextures::painting_uv(192, 112, 64, 48),
            (0.75, 0.4375, 1.0, 0.625)
        );

        // Map icon 0 (white player arrow) -> top-left cell of 4x4 grid.
        assert_eq!(
            SpecialWorldTextures::map_icon_uv(0),
            (0.0, 0.0, 0.25, 0.25)
        );
        // Map icon 5 -> col 1, row 1.
        assert_eq!(
            SpecialWorldTextures::map_icon_uv(5),
            (0.25, 0.25, 0.5, 0.5)
        );
        // Wraps modulo 16.
        assert_eq!(
            SpecialWorldTextures::map_icon_uv(16),
            SpecialWorldTextures::map_icon_uv(0)
        );
    }
}
