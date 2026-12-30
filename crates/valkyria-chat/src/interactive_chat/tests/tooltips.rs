use super::*;

/// Looks up a built-in vanilla 1.8.9 achievement or statistic by ID (`StatList.getOneShotStat`).
fn lookup_vanilla_stat(stat_id: &str) -> Option<AchievementStatInfo> {
    let (name, desc, is_achievement, is_special) = match stat_id {
        "achievement.openInventory" => ("Taking Inventory", Some("Press 'E' to open your inventory."), true, false),
        "achievement.mineWood" => ("Getting Wood", Some("Attack a tree until a block of wood pops out"), true, false),
        "achievement.buildWorkBench" => ("Benchmarking", Some("Craft a workbench with four blocks of planks"), true, false),
        "achievement.buildPickaxe" => ("Time to Mine!", Some("Use planks and sticks to make a pickaxe"), true, false),
        "achievement.buildFurnace" => ("Hot Topic", Some("Construct a furnace out of eight stone blocks"), true, false),
        "achievement.acquireIron" => ("Acquire Hardware", Some("Smelt an iron ingot"), true, false),
        "achievement.buildHoe" => ("Time to Farm!", Some("Use planks and sticks to make a hoe"), true, false),
        "achievement.makeBread" => ("Bake Bread", Some("Turn wheat into bread"), true, false),
        "achievement.bakeCake" => ("The Lie", Some("Wheat, sugar, milk and eggs!"), true, false),
        "achievement.buildBetterPickaxe" => ("Getting an Upgrade", Some("Construct a better pickaxe"), true, false),
        "achievement.cookFish" => ("Delicious Fish", Some("Catch and cook fish!"), true, false),
        "achievement.onARail" => ("On A Rail", Some("Travel by minecart at least 1 km from where you started"), true, true),
        "achievement.buildSword" => ("Time to Strike!", Some("Use planks and sticks to make a sword"), true, false),
        "achievement.killEnemy" => ("Monster Hunter", Some("Attack and destroy a monster"), true, false),
        "achievement.killCow" => ("Cow Tipper", Some("Harvest some leather"), true, false),
        "achievement.flyPig" => ("When Pigs Fly", Some("Fly a pig off a cliff"), true, true),
        "achievement.snipeSkeleton" => ("Sniper Duel", Some("Kill a skeleton with an arrow from more than 50 meters"), true, true),
        "achievement.diamonds" => ("DIAMONDS!", Some("Acquire diamonds with your iron tools"), true, false),
        "achievement.diamondsToYou" => ("Diamonds to you!", Some("Throw diamonds at another player."), true, false),
        "achievement.portal" => ("We Need to Go Deeper", Some("Build a portal to the Nether"), true, false),
        "achievement.ghast" => ("Return to Sender", Some("Destroy a Ghast with a fireball"), true, true),
        "achievement.blazeRod" => ("Into Fire", Some("Relieve a Blaze of its rod"), true, false),
        "achievement.potion" => ("Local Brewery", Some("Brew a potion"), true, false),
        "achievement.theEnd" => ("The End?", Some("Locate the End"), true, true),
        "achievement.theEnd2" => ("The End.", Some("Defeat the Ender Dragon"), true, true),
        "achievement.enchantments" => ("Enchanter", Some("Use a book, obsidian and diamonds to construct an enchantment table"), true, false),
        "achievement.overkill" => ("Overkill", Some("Deal nine hearts of damage in a single hit"), true, true),
        "achievement.bookcase" => ("Librarian", Some("Build some bookshelves to improve your enchantment table"), true, false),
        "achievement.breedCow" => ("Repopulation", Some("Breed two cows with wheat"), true, false),
        "achievement.spawnWither" => ("The Beginning?", Some("Spawn the Wither"), true, false),
        "achievement.killWither" => ("The Beginning.", Some("Kill the Wither"), true, false),
        "achievement.fullBeacon" => ("Beaconator", Some("Create a full beacon"), true, true),
        "achievement.exploreAllBiomes" => ("Adventuring Time", Some("Discover all biomes"), true, true),
        "achievement.overpowered" => ("Overpowered", Some("Build a Notch apple"), true, true),
        "stat.playOneMinute" => ("Minutes Played", None, false, false),
        "stat.walkOneCm" => ("Distance Walked", None, false, false),
        "stat.jump" => ("Jumps", None, false, false),
        "stat.deaths" => ("Number of Deaths", None, false, false),
        "stat.mobKills" => ("Mob Kills", None, false, false),
        "stat.playerKills" => ("Player Kills", None, false, false),
        _ => return None,
    };

    Some(AchievementStatInfo {
        name: name.to_owned(),
        description: desc.map(str::to_owned),
        is_achievement,
        is_special,
    })
}

/// Resolves the hover tooltip lines for a hovered [`ChatSpan`], matching
/// `GuiScreen.handleComponentHover` using built-in vanilla 1.8.9 achievement/stat definitions.
pub(super) fn resolve_chat_hover(span: &ChatSpan, options: ChatHoverOptions) -> Option<ChatHoverTooltip> {
    resolve_chat_hover_with_lookup(span, options, lookup_vanilla_stat)
}

/// Like [`resolve_chat_hover`], accepting a custom achievement/statistic lookup closure.
fn resolve_chat_hover_with_lookup<F>(
    span: &ChatSpan,
    options: ChatHoverOptions,
    stat_lookup: F,
) -> Option<ChatHoverTooltip>
where
    F: Fn(&str) -> Option<AchievementStatInfo>,
{
    let hover = span.hover_event.as_ref()?;

    match hover {
        HoverEvent::ShowText(spans) => {
            let lines = split_spans_by_newline(spans);
            if lines.is_empty() {
                None
            } else {
                Some(ChatHoverTooltip::from_styled_lines(lines))
            }
        }
        HoverEvent::ShowItem(snbt) => {
            let lines = build_show_item_tooltip(snbt, options.advanced_item_tooltips);
            Some(ChatHoverTooltip::from_styled_lines(lines))
        }
        HoverEvent::ShowAchievement(stat_id) => {
            let lines = build_show_achievement_tooltip(stat_id, &stat_lookup);
            Some(ChatHoverTooltip::from_styled_lines(lines))
        }
        HoverEvent::ShowEntity(snbt) => {
            if !options.advanced_item_tooltips {
                return None;
            }
            let lines = build_show_entity_tooltip(snbt);
            Some(ChatHoverTooltip::from_styled_lines(lines))
        }
    }
}

fn parse_snbt_i64(val: &valkyria_nbt::NbtTag) -> Option<i64> {
    if let Some(v) = val.as_i64_lossy() {
        return Some(v);
    }
    let valkyria_nbt::NbtTag::String(raw) = val else {
        return None;
    };
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_suffix(['b', 'B', 's', 'S', 'l', 'L'])
        .unwrap_or(trimmed);
    stripped.parse::<i64>().ok()
}

fn parse_snbt_f64(val: &valkyria_nbt::NbtTag) -> Option<f64> {
    if let Some(v) = valkyria_nbt::snbt::nbt_tag_as_f64(val) {
        return Some(v);
    }
    let valkyria_nbt::NbtTag::String(raw) = val else {
        return None;
    };
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_suffix(['f', 'F', 'd', 'D', 'b', 'B', 's', 'S', 'l', 'L'])
        .unwrap_or(trimmed);
    stripped.parse::<f64>().ok()
}

fn parse_snbt_bool(val: &valkyria_nbt::NbtTag) -> bool {
    if let Some(v) = val.as_i64_lossy() {
        return v != 0;
    }
    let valkyria_nbt::NbtTag::String(raw) = val else {
        return false;
    };
    let t = raw.trim();
    if t.eq_ignore_ascii_case("true") {
        return true;
    }
    if t.eq_ignore_ascii_case("false") {
        return false;
    }
    parse_snbt_i64(val).unwrap_or(0) != 0
}

fn format_roman_level(lvl: i64) -> String {
    match lvl {
        1 => "I".to_owned(),
        2 => "II".to_owned(),
        3 => "III".to_owned(),
        4 => "IV".to_owned(),
        5 => "V".to_owned(),
        6 => "VI".to_owned(),
        7 => "VII".to_owned(),
        8 => "VIII".to_owned(),
        9 => "IX".to_owned(),
        10 => "X".to_owned(),
        other => format!("enchantment.level.{other}"),
    }
}

fn lookup_189_enchantment(id: i64) -> Option<(&'static str, i64)> {
    Some(match id {
        0 => ("Protection", 4),
        1 => ("Fire Protection", 4),
        2 => ("Feather Falling", 4),
        3 => ("Blast Protection", 4),
        4 => ("Projectile Protection", 4),
        5 => ("Respiration", 3),
        6 => ("Aqua Affinity", 1),
        7 => ("Thorns", 3),
        8 => ("Depth Strider", 3),
        16 => ("Sharpness", 5),
        17 => ("Smite", 5),
        18 => ("Bane of Arthropods", 5),
        19 => ("Knockback", 2),
        20 => ("Fire Aspect", 2),
        21 => ("Looting", 3),
        32 => ("Efficiency", 5),
        33 => ("Silk Touch", 1),
        34 => ("Unbreaking", 3),
        35 => ("Fortune", 3),
        48 => ("Power", 5),
        49 => ("Punch", 2),
        50 => ("Flame", 1),
        51 => ("Infinity", 1),
        61 => ("Luck of the Sea", 3),
        62 => ("Lure", 3),
        _ => return None,
    })
}

fn item_rarity_color(item_id: &str, damage: i64, is_enchanted: bool) -> SpanColor {
    let bare = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
    // Base rarity tier: 0 = Common (White), 1 = Uncommon (Yellow), 2 = Rare (Aqua), 3 = Epic (LightPurple)
    let base_tier: u8 = match bare {
        "golden_apple" if damage >= 1 => 3,
        "golden_apple" => 2,
        "beacon" => 2,
        "nether_star" | "experience_bottle" | "enchanted_book" | "skull" => 1,
        name if name.starts_with("record_") => 2,
        _ => 0,
    };
    // Vanilla Item.getRarity(ItemStack): enchanted items upgrade Common/Uncommon -> Rare (2), Rare -> Epic (3).
    let effective = if is_enchanted {
        match base_tier {
            0 | 1 => 2,
            2 => 3,
            other => other,
        }
    } else {
        base_tier
    };
    match effective {
        1 => SpanColor::Yellow,
        2 => SpanColor::Aqua,
        3 => SpanColor::LightPurple,
        _ => SpanColor::White,
    }
}

fn attribute_display_name(attr: &str) -> &str {
    match attr {
        "generic.attackDamage" => "Attack Damage",
        "generic.maxHealth" => "Max Health",
        "generic.followRange" => "Follow Range",
        "generic.knockbackResistance" => "Knockback Resistance",
        "generic.movementSpeed" => "Speed",
        other => other,
    }
}

fn format_attr_number(val: f64) -> String {
    let rounded = (val * 100.0).round() / 100.0;
    if (rounded - rounded.trunc()).abs() < 1e-9 {
        format!("{}", rounded as i64)
    } else {
        let s = format!("{rounded:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

fn append_enchantment_lines(list: &[valkyria_nbt::NbtTag], lines: &mut Vec<Vec<ChatSpan>>) {
    for entry in list {
        let valkyria_nbt::NbtTag::Compound(comp) = entry else {
            continue;
        };
        let Some(id) = comp.get("id").and_then(parse_snbt_i64) else {
            continue;
        };
        let lvl = comp.get("lvl").and_then(parse_snbt_i64).unwrap_or(1);
        let Some((name, max_lvl)) = lookup_189_enchantment(id) else {
            continue;
        };
        let text = if max_lvl == 1 && lvl == 1 {
            name.to_owned()
        } else {
            format!("{name} {}", format_roman_level(lvl))
        };
        lines.push(vec![ChatSpan::styled(
            text,
            SpanStyle::with_color(SpanColor::Gray),
        )]);
    }
}

fn build_show_item_tooltip(snbt: &str, advanced: bool) -> Vec<Vec<ChatSpan>> {
    let Ok(root) = valkyria_nbt::snbt::parse_snbt_compound(snbt) else {
        return vec![vec![ChatSpan::styled(
            "Invalid Item!",
            SpanStyle::with_color(SpanColor::Red),
        )]];
    };

    let Some(item_id) = root.get_string("id") else {
        return vec![vec![ChatSpan::styled(
            "Invalid Item!",
            SpanStyle::with_color(SpanColor::Red),
        )]];
    };

    let damage = root.get("Damage").and_then(parse_snbt_i64).unwrap_or(0);
    let tag = root.get_compound("tag");
    let hide_flags = tag
        .and_then(|t| t.get("HideFlags"))
        .and_then(parse_snbt_i64)
        .unwrap_or(0);

    let ench_list = tag.and_then(|t| t.get_list("ench"));
    let stored_ench_list = tag.and_then(|t| t.get_list("StoredEnchantments"));
    let is_enchanted = ench_list.is_some_and(|l| !l.is_empty());
    let rarity_color = item_rarity_color(item_id, damage, is_enchanted);

    let mut lines: Vec<Vec<ChatSpan>> = Vec::new();

    let display = tag.and_then(|t| t.get_compound("display"));

    let custom_name = display.and_then(|d| d.get_string("Name"));

    if let Some(name) = custom_name {
        // Custom display names render italicized with rarity color in vanilla ItemStack.getTooltip unless reset.
        let mut base = InheritedStyle::default();
        base.style.color = rarity_color;
        base.style.italic = true;
        lines.push(parse_legacy_interactive(name, &base));
    } else {
        lines.push(vec![ChatSpan::styled(
            format_item_id_fallback(item_id),
            SpanStyle::with_color(rarity_color),
        )]);
    }

    // StoredEnchantments (ItemEnchantedBook.addInformation, hidden by HideFlags & 32)
    if (hide_flags & 32) == 0
        && let Some(stored) = stored_ench_list
    {
        append_enchantment_lines(stored, &mut lines);
    }

    // Applied enchantments (`tag.ench`, hidden by HideFlags & 1)
    if (hide_flags & 1) == 0
        && let Some(ench) = ench_list
    {
        append_enchantment_lines(ench, &mut lines);
    }

    if let Some(lore) = display.and_then(|d| d.get_list("Lore")) {
        for entry in lore {
            if let valkyria_nbt::NbtTag::String(text) = entry {
                // Vanilla ItemStack.getTooltip prefixes lore with DarkPurple + Italic.
                let mut base = InheritedStyle::default();
                base.style.color = SpanColor::DarkPurple;
                base.style.italic = true;
                lines.push(parse_legacy_interactive(text, &base));
            }
        }
    }

    // Custom AttributeModifiers (`tag.AttributeModifiers`, hidden by HideFlags & 2)
    if (hide_flags & 2) == 0
        && let Some(attr_list) = tag.and_then(|t| t.get_list("AttributeModifiers"))
    {
        let mut attr_lines: Vec<Vec<ChatSpan>> = Vec::new();
        for entry in attr_list {
            let valkyria_nbt::NbtTag::Compound(comp) = entry else {
                continue;
            };
            let Some(attr_name) = comp.get_string("AttributeName") else {
                continue;
            };
            let Some(amount) = comp.get("Amount").and_then(parse_snbt_f64) else {
                continue;
            };
            let op = comp.get("Operation").and_then(parse_snbt_i64).unwrap_or(0);
            let display_val = if op == 1 || op == 2 {
                amount * 100.0
            } else {
                amount
            };
            let suffix = if op == 1 || op == 2 { "%" } else { "" };
            let label = attribute_display_name(attr_name);
            if amount > 0.0 {
                attr_lines.push(vec![ChatSpan::styled(
                    format!("+{}{suffix} {label}", format_attr_number(display_val)),
                    SpanStyle::with_color(SpanColor::Blue),
                )]);
            } else if amount < 0.0 {
                attr_lines.push(vec![ChatSpan::styled(
                    format!("-{}{suffix} {label}", format_attr_number(-display_val)),
                    SpanStyle::with_color(SpanColor::Red),
                )]);
            }
        }
        if !attr_lines.is_empty() {
            lines.push(Vec::new());
            lines.extend(attr_lines);
        }
    }

    // Unbreakable (`tag.Unbreakable`, hidden by HideFlags & 4)
    if (hide_flags & 4) == 0
        && tag
            .and_then(|t| t.get("Unbreakable"))
            .is_some_and(parse_snbt_bool)
    {
        lines.push(vec![ChatSpan::styled(
            "Unbreakable",
            SpanStyle::with_color(SpanColor::Blue),
        )]);
    }

    if advanced {
        lines.push(vec![ChatSpan::styled(
            item_id,
            SpanStyle::with_color(SpanColor::DarkGray),
        )]);
    }

    lines
}

fn format_item_id_fallback(item_id: &str) -> String {
    let bare = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
    bare.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut word = first.to_uppercase().to_string();
                    word.push_str(chars.as_str());
                    word
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn build_show_achievement_tooltip<F>(stat_id: &str, lookup: &F) -> Vec<Vec<ChatSpan>>
where
    F: Fn(&str) -> Option<AchievementStatInfo>,
{
    let Some(info) = lookup(stat_id) else {
        return vec![vec![ChatSpan::styled(
            "Invalid statistic/achievement!",
            SpanStyle::with_color(SpanColor::Red),
        )]];
    };

    let name_color = if !info.is_achievement {
        SpanColor::White
    } else if info.is_special {
        SpanColor::DarkPurple
    } else {
        SpanColor::Green
    };

    let mut type_style = SpanStyle::plain();
    type_style.italic = true;

    let mut lines = vec![
        vec![ChatSpan::styled(info.name, SpanStyle::with_color(name_color))],
        vec![ChatSpan::styled(
            if info.is_achievement {
                "Achievement"
            } else {
                "Statistic"
            },
            type_style,
        )],
    ];

    if let Some(desc) = info.description {
        let base = InheritedStyle {
            style: SpanStyle::with_color(SpanColor::Gray),
            ..Default::default()
        };
        let desc_spans = parse_legacy_interactive(&desc, &base);
        for wrapped_line in wrap_interactive_spans(&desc_spans, ACHIEVEMENT_TOOLTIP_WRAP_WIDTH) {
            lines.push(wrapped_line.spans);
        }
    }

    lines
}

fn build_show_entity_tooltip(snbt: &str) -> Vec<Vec<ChatSpan>> {
    let Ok(root) = valkyria_nbt::snbt::parse_snbt_compound(snbt) else {
        return vec![vec![ChatSpan::styled(
            "Invalid Entity!",
            SpanStyle::with_color(SpanColor::Red),
        )]];
    };

    let mut lines = Vec::new();
    let name = root.get_string("name").unwrap_or("");
    lines.push(parse_legacy_interactive(name, &InheritedStyle::default()));

    if let Some(entity_type) = root.get_string("type") {
        lines.push(vec![ChatSpan::plain(format!("Type: {entity_type}"))]);
    }

    let id = root.get_string("id").unwrap_or("");
    lines.push(vec![ChatSpan::plain(id)]);
    lines
}
