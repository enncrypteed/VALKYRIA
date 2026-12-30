//! Pack-local texture rules, built once when the atlases are stitched.
use crate::{AtlasTile, resource_packs::ResourcePackStack, stitcher::StitchSprite};
use std::collections::HashMap;

#[derive(Default)]
pub struct Rules {
    items: Vec<ItemRule>,
    pub connected: HashMap<u32, Vec<AtlasTile>>,
    pub armor: HashMap<String, String>,
}
struct ItemRule {
    ids: Vec<String>,
    name: Option<regex::Regex>,
    damage: Option<u16>,
    weight: i32,
    tile: AtlasTile,
}

impl Rules {
    pub fn has_items(&self) -> bool {
        !self.items.is_empty()
    }
    pub fn item(
        &self,
        id: i16,
        registry: &str,
        damage: i16,
        name: Option<&str>,
    ) -> Option<AtlasTile> {
        if self.items.is_empty() {
            return None;
        }
        self.items
            .iter()
            .find(|r| {
                r.ids
                    .iter()
                    .any(|key| key == registry || key.parse() == Ok(id))
                    && r.damage.is_none_or(|d| d == damage as u16)
                    && r.name
                        .as_ref()
                        .is_none_or(|pattern| name.is_some_and(|s| pattern.is_match(s)))
            })
            .map(|r| r.tile)
    }
}

fn pattern(value: &str) -> Option<regex::Regex> {
    let (kind, body) = value.split_once(':').unwrap_or(("", value));
    let p = match kind {
        "regex" | "iregex" => body.to_string(),
        "pattern" | "ipattern" => regex::escape(body).replace("\\*", ".*").replace("\\?", "."),
        _ => regex::escape(value),
    };
    regex::RegexBuilder::new(&format!("^(?:{p})$"))
        .case_insensitive(matches!(kind, "iregex" | "ipattern"))
        .size_limit(256 * 1024)
        .build()
        .ok()
}

fn path(root: &str, value: &str) -> Option<String> {
    let value = value.trim_end_matches(".png").trim_start_matches("./");
    if value.contains("..") || value.contains('\\') || value.is_empty() {
        return None;
    }
    Some(if let Some(p) = value.strip_prefix("~/") {
        format!("assets/minecraft/mcpatcher/{p}.png")
    } else if value.starts_with("textures/")
        || value.starts_with("optifine/")
        || value.starts_with("mcpatcher/")
    {
        format!("assets/minecraft/{value}.png")
    } else {
        format!("{root}/{value}.png")
    })
}

#[derive(Default)]
pub(crate) struct Pending {
    rules: Rules,
    item_names: Vec<String>,
    blocks: Vec<(Vec<String>, Vec<String>)>,
}
impl Pending {
    pub fn finish(mut self, tiles: &HashMap<String, AtlasTile>) -> Rules {
        let mut names = self.item_names.iter();
        self.rules.items.retain_mut(|r| {
            if let Some(tile) = names.next().and_then(|n| tiles.get(n)) {
                r.tile = *tile;
                true
            } else {
                false
            }
        });
        self.rules
            .items
            .sort_by_key(|r| std::cmp::Reverse(r.weight));
        for (targets, names) in self.blocks {
            let Some(set) = names
                .iter()
                .map(|n| tiles.get(n).copied())
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            for target in targets {
                if let Some(t) = tiles.get(&target) {
                    self.rules
                        .connected
                        .entry(t.tile_index)
                        .or_insert_with(|| set.clone());
                }
            }
        }
        self.rules
    }
}
fn load_sprite(
    stack: &ResourcePackStack,
    full: String,
    sprites: &mut Vec<StitchSprite>,
    loaded: &mut HashMap<String, String>,
    budget: &mut usize,
) -> Option<String> {
    if let Some(n) = loaded.get(&full) {
        return Some(n.clone());
    }
    let bytes = stack.read_entry(&full)?;
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    if w == 0 || w > 2048 || h != w || w as usize * h as usize > *budget {
        return None;
    }
    let pixels = image::load_from_memory(&bytes).ok()?.to_rgba8().into_raw();
    *budget -= w as usize * h as usize;
    let key = format!("__pack_rule_{}", loaded.len());
    sprites.push(StitchSprite::new(&key, w, h, pixels));
    loaded.insert(full, key.clone());
    Some(key)
}

pub(crate) fn prepare(
    stack: &ResourcePackStack,
    prefix: &str,
    sprites: &mut Vec<StitchSprite>,
) -> Pending {
    let mut pending = Pending::default();
    let items = prefix.ends_with("/items/");
    if !items && !prefix.ends_with("/blocks/") {
        return pending;
    }
    let folder = if items { "cit" } else { "ctm" };
    let mut loaded = HashMap::new();
    let mut budget = 16 * 1024 * 1024;
    for domain in ["optifine", "mcpatcher"] {
        let mut files = stack.list_entries(&format!("assets/minecraft/{domain}/{folder}/"));
        files.sort();
        for file in files
            .iter()
            .filter(|s| s.ends_with(".properties"))
            .take(4096)
        {
            let Some(data) = stack.read_entry(file) else {
                continue;
            };
            if data.len() > 65536 {
                continue;
            }
            let text = String::from_utf8_lossy(&data);
            let props: HashMap<_, _> = text
                .lines()
                .filter_map(|line| {
                    let (k, v) = line.split_once('=')?;
                    Some((k.trim(), v.trim()))
                })
                .collect();
            let Some((root, leaf)) = file.rsplit_once('/') else {
                continue;
            };
            let base = leaf.trim_end_matches(".properties");
            let get = |key: &str| props.get(key).copied();
            if items {
                if props.keys().any(|k| {
                    (k.starts_with("nbt.") && *k != "nbt.display.Name")
                        || matches!(
                            *k,
                            "enchantmentIDs"
                                | "enchantments"
                                | "enchantmentLevels"
                                | "stackSize"
                                | "damageMask"
                                | "hand"
                        )
                }) {
                    continue;
                }
                let ids: Vec<_> = get("items")
                    .or(get("matchItems"))
                    .unwrap_or(base)
                    .split_whitespace()
                    .map(|s| s.trim_start_matches("minecraft:").to_string())
                    .collect();
                if get("type") == Some("armor") {
                    // A shared material layer can only be replaced by an unconditional material rule.
                    if get("nbt.display.Name").is_some() || get("damage").is_some() {
                        continue;
                    }
                    for (&k, &v) in &props {
                        if let Some(key) = k.strip_prefix("texture.")
                            && let Some((mat, layer)) = key.split_once("_layer_")
                        {
                            let (first, material) = match mat {
                                "diamond" => (310, "diamond"),
                                "iron" => (306, "iron"),
                                "gold" => (314, "golden"),
                                "chainmail" => (302, "chainmail"),
                                "leather" => (298, "leather"),
                                _ => continue,
                            };
                            let slots: &[usize] = if layer.starts_with('2') {
                                &[2]
                            } else {
                                &[0, 1, 3]
                            };
                            if slots.iter().all(|i| {
                                ids.contains(&(first + i).to_string())
                                    || ids.contains(&format!(
                                        "{}_{}",
                                        material,
                                        ["helmet", "chestplate", "leggings", "boots"][*i]
                                    ))
                            }) && let Some(asset) = path(root, v)
                            {
                                pending.rules.armor.entry(key.to_string()).or_insert(asset);
                            }
                        }
                    }
                    continue;
                }
                if get("type").unwrap_or("item") != "item" {
                    continue;
                }
                let name = if let Some(v) = get("nbt.display.Name") {
                    let Some(re) = pattern(v) else { continue };
                    Some(re)
                } else {
                    None
                };
                let damage = if let Some(v) = get("damage") {
                    let Ok(d) = v.parse() else { continue };
                    Some(d)
                } else {
                    None
                };
                let Some(full) = path(root, get("texture").unwrap_or(base)) else {
                    continue;
                };
                let Some(key) = load_sprite(stack, full, sprites, &mut loaded, &mut budget) else {
                    continue;
                };
                pending.item_names.push(key);
                pending.rules.items.push(ItemRule {
                    ids,
                    name,
                    damage,
                    weight: get("weight").and_then(|w| w.parse().ok()).unwrap_or(0),
                    tile: AtlasTile {
                        u0: 0.,
                        v0: 0.,
                        u1: 0.,
                        v1: 0.,
                        tile_index: 0,
                    },
                });
            } else {
                let method = get("method").unwrap_or("ctm");
                let count = match method {
                    "ctm" | "glass" => 47,
                    "horizontal" => 4,
                    "fixed" => 1,
                    _ => continue,
                };
                if [
                    "biomes",
                    "heights",
                    "faces",
                    "metadata",
                    "minHeight",
                    "maxHeight",
                ]
                .iter()
                .any(|k| get(k).is_some())
                {
                    continue;
                }
                let targets: Vec<_> = get("matchTiles")
                    .or(get("matchBlocks"))
                    .unwrap_or(base)
                    .split_whitespace()
                    .map(|s| {
                        let s = s
                            .trim_start_matches("minecraft:")
                            .trim_start_matches("blocks/");
                        if s == "20" { "glass" } else { s }
                    })
                    .map(str::to_owned)
                    .collect();
                let mut names = Vec::new();
                for s in get("tiles").unwrap_or("0-46").split_whitespace().take(48) {
                    if let Some((a, b)) = s.split_once('-')
                        && let (Ok(a), Ok(b)) = (a.parse::<u16>(), b.parse::<u16>())
                    {
                        names.extend((a..=b).take(48).map(|i| i.to_string()));
                    } else {
                        names.push(s.to_string())
                    }
                }
                if names.len() != count {
                    continue;
                }
                if let Some(keys) = names
                    .iter()
                    .map(|n| load_sprite(stack, path(root, n)?, sprites, &mut loaded, &mut budget))
                    .collect::<Option<Vec<_>>>()
                {
                    pending.blocks.push((targets, keys));
                }
            }
        }
    }
    if !items
        && !pending
            .blocks
            .iter()
            .any(|(targets, _)| targets.iter().any(|t| t == "glass"))
        && !stack.overlays().iter().any(|pack| {
            pack.read_entry("assets/minecraft/textures/blocks/glass.png")
                .is_some()
        })
        && let Some(base) = sprites
            .iter()
            .find(|s| s.name == "glass" && s.width == 16 && s.height == 16)
            .cloned()
    {
        // Preserve the vanilla flecks and the outside rim. Remove only shared seams.
        let mut keys = vec![base.name.clone(); 47];
        for mask in 1u8..=255 {
            let slot = ctm_slot(mask);
            if slot == 0 {
                continue;
            }
            let mut px = base.rgba.clone();
            for y in 0..16 {
                for x in 0..16 {
                    let edge = [x == 0, y == 15, x == 15, y == 0];
                    let mut remove = false;
                    for i in 0..4 {
                        if !edge[i] {
                            continue;
                        }
                        if mask & (1 << (2 * i)) == 0 {
                            remove = false;
                            break;
                        }
                        if edge[(i + 1) % 4] && mask & (2 << (2 * i)) == 0 {
                            remove = false;
                            break;
                        }
                        remove = true;
                    }
                    if remove {
                        px[(y * 16 + x) * 4 + 3] = 0;
                    }
                }
            }
            keys[slot] = format!("__joined_glass_{slot}");
            sprites.push(StitchSprite::new(&keys[slot], 16, 16, px));
        }
        pending.blocks.push((vec!["glass".into()], keys));
    }
    pending
}

// The standard 47-tile CTM layout. Bits run left, bottom-left, bottom,
// bottom-right, right, top-right, top, top-left in texture coordinates.
pub fn ctm_slot(mask: u8) -> usize {
    match mask {
        0 => 0,
        1 => 3,
        4 => 12,
        5 => 5,
        7 => 15,
        16 => 1,
        17 => 2,
        20 => 4,
        21 => 7,
        23 => 29,
        28 => 13,
        29 => 31,
        31 => 14,
        64 => 36,
        65 => 17,
        68 => 24,
        69 => 19,
        71 => 43,
        80 => 16,
        81 => 18,
        84 => 6,
        85 => 46,
        87 => 21,
        92 => 28,
        93 => 9,
        95 => 22,
        112 => 37,
        113 => 40,
        116 => 30,
        117 => 8,
        119 => 34,
        124 => 25,
        125 => 23,
        127 => 45,
        193 => 39,
        197 => 41,
        199 => 27,
        209 => 42,
        213 => 20,
        215 => 10,
        221 => 35,
        223 => 44,
        241 => 38,
        245 => 11,
        247 => 32,
        253 => 33,
        255 => 26,
        _ => 0,
    }
}
