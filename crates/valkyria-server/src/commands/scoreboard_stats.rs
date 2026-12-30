use std::collections::{HashMap, HashSet};

use valkyria_core::BlockPos;

use super::summon_entity::{projectile_entity_type_name, vehicle_entity_type_name};
use super::CommandInput;
use crate::*;

/// Vanilla 1.8.9 `IScoreObjectiveCriteria.EnumRenderType`: `"hearts"` for `"health"`, `"integer"` otherwise.
#[inline]
pub(crate) fn objective_render_type(criteria: &str) -> &'static str {
    if criteria.eq_ignore_ascii_case("health") {
        "hearts"
    } else {
        "integer"
    }
}

/// `Scoreboard.getObjectiveDisplaySlotNumber` (`Scoreboard.java:303-322`):
/// supports `0=list`, `1=sidebar`, `2=belowName`, and `3..=18=sidebar.team.<color>` (all 16 colors).
pub(crate) fn parse_scoreboard_display_slot(slot_name: &str) -> Option<i8> {
    let lower = slot_name.to_ascii_lowercase();
    match lower.as_str() {
        "list" => Some(0),
        "sidebar" => Some(1),
        "belowname" => Some(2),
        _ => {
            let color_name = lower.strip_prefix("sidebar.team.")?;
            let (code, _) = scoreboard_color_code(color_name)?;
            if code >= 0 {
                Some(code + 3)
            } else {
                None
            }
        }
    }
}

pub(crate) fn scoreboard_color_code(name: &str) -> Option<(i8, &'static str)> {
    match name.to_ascii_lowercase().as_str() {
        "black" => Some((0, "§0")),
        "dark_blue" => Some((1, "§1")),
        "dark_green" => Some((2, "§2")),
        "dark_aqua" => Some((3, "§3")),
        "dark_red" => Some((4, "§4")),
        "dark_purple" => Some((5, "§5")),
        "gold" => Some((6, "§6")),
        "gray" => Some((7, "§7")),
        "dark_gray" => Some((8, "§8")),
        "blue" => Some((9, "§9")),
        "green" => Some((10, "§a")),
        "aqua" => Some((11, "§b")),
        "red" => Some((12, "§c")),
        "light_purple" => Some((13, "§d")),
        "yellow" => Some((14, "§e")),
        "white" => Some((15, "§f")),
        "reset" => Some((-1, "")),
        _ => None,
    }
}

pub(crate) fn scoreboard_color_name_by_code(code: i8) -> Option<&'static str> {
    match code {
        0 => Some("black"),
        1 => Some("dark_blue"),
        2 => Some("dark_green"),
        3 => Some("dark_aqua"),
        4 => Some("dark_red"),
        5 => Some("dark_purple"),
        6 => Some("gold"),
        7 => Some("gray"),
        8 => Some("dark_gray"),
        9 => Some("blue"),
        10 => Some("green"),
        11 => Some("aqua"),
        12 => Some("red"),
        13 => Some("light_purple"),
        14 => Some("yellow"),
        15 => Some("white"),
        _ => None,
    }
}

/// Vanilla 1.8.9 `IScoreObjectiveCriteria.INSTANCES` validation (`IScoreObjectiveCriteria.java:10-48`,
/// `GoalColor.java`, `StatList.java`).
pub(crate) fn is_valid_scoreboard_criteria(criteria: &str) -> bool {
    if matches!(
        criteria,
        "dummy"
            | "trigger"
            | "deathCount"
            | "playerKillCount"
            | "totalKillCount"
            | "health"
    ) {
        return true;
    }
    if let Some(color) = criteria
        .strip_prefix("teamkill.")
        .or_else(|| criteria.strip_prefix("killedByTeam."))
    {
        return scoreboard_color_code(color).is_some_and(|(c, _)| c >= 0);
    }
    criteria.starts_with("stat.") || criteria.starts_with("achievement.")
}

/// `IScoreObjectiveCriteria.isReadOnly()` (`ScoreHealthCriteria.java:29-31`).
#[inline]
pub(crate) fn is_readonly_scoreboard_criteria(criteria: &str) -> bool {
    criteria == "health"
}

/// `ScoreHealthCriteria.func_96635_a` (`ScoreHealthCriteria.java:20-26`):
/// `MathHelper.ceiling_float_int(player.getHealth() + player.getAbsorptionAmount())`.
pub(crate) fn sync_player_health_scoreboard(
    conn_id: u64,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) {
    let health_objs: Vec<String> = world
        .objectives
        .values()
        .filter(|o| o.criteria == "health")
        .map(|o| o.name.clone())
        .collect();
    if health_objs.is_empty() {
        return;
    }
    let Some(p) = players.get(&conn_id) else {
        return;
    };
    let absorption = world
        .player_extra
        .get(&conn_id)
        .map(|ex| ex.absorption_amount)
        .unwrap_or(0.0);
    let score_val = (p.health + absorption).ceil() as i32;
    let uname = p.username.clone();
    for obj in health_objs {
        let key = (uname.clone(), obj.clone());
        if world.scores.get(&key).copied() != Some(score_val) {
            world.scores.insert(key, score_val);
            broadcast_all(players, &pkt_update_score(&uname, 0, &obj, score_val));
        }
    }
}

/// Increment all scoreboard objectives matching `criteria` for `entry` by 1 and broadcast `S3C`.
fn increment_criteria_score(
    entry: &str,
    criteria: &str,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) {
    let matching: Vec<String> = world
        .objectives
        .values()
        .filter(|o| o.criteria == criteria)
        .map(|o| o.name.clone())
        .collect();
    for obj in matching {
        let key = (entry.to_string(), obj.clone());
        let next = world.scores.get(&key).copied().unwrap_or(0).wrapping_add(1);
        world.scores.insert(key, next);
        broadcast_all(players, &pkt_update_score(entry, 0, &obj, next));
    }
}

/// `EntityPlayerMP.onDeath` scoreboard updates (`EntityPlayerMP.java:395-406`):
/// `deathCount` for victim; if slain by another player, `playerKillCount`, `totalKillCount`,
/// `teamkill.<victimColor>` for killer, and `killedByTeam.<killerColor>` for victim.
pub(crate) fn on_player_death_scoreboards(
    victim_conn: u64,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) -> Option<u64> {
    let Some(victim_name) = players.get(&victim_conn).map(|p| p.username.clone()) else {
        return None;
    };
    increment_criteria_score(&victim_name, "deathCount", world, players);
    let killer_conn = world
        .player_extra
        .get_mut(&victim_conn)
        .and_then(|ex| ex.last_attacker_player.take())
        .map(|(k, _)| k);
    if let Some(kconn) = killer_conn
        && kconn != victim_conn
        && let Some(killer_name) = players.get(&kconn).map(|p| p.username.clone())
    {
        increment_criteria_score(&killer_name, "playerKillCount", world, players);
        increment_criteria_score(&killer_name, "totalKillCount", world, players);
        let victim_color = world
            .teams
            .values()
            .find(|t| t.members.contains(&victim_name))
            .and_then(|t| scoreboard_color_name_by_code(t.color));
        if let Some(vc) = victim_color {
            let crit = format!("teamkill.{vc}");
            increment_criteria_score(&killer_name, &crit, world, players);
        }
        let killer_color = world
            .teams
            .values()
            .find(|t| t.members.contains(&killer_name))
            .and_then(|t| scoreboard_color_name_by_code(t.color));
        if let Some(kc) = killer_color {
            let crit = format!("killedByTeam.{kc}");
            increment_criteria_score(&victim_name, &crit, world, players);
        }
        return Some(kconn);
    }
    None
}

/// `EntityPlayerMP.addScore` (`totalKillCount`) when a player kills a mob.
pub(crate) fn on_mob_killed_by_player_scoreboards(
    killer_conn: u64,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) {
    if let Some(killer_name) = players.get(&killer_conn).map(|p| p.username.clone()) {
        increment_criteria_score(&killer_name, "totalKillCount", world, players);
    }
}

/// Vanilla 1.8.9 `CommandResultStats.Type` (`CommandResultStats.java:181-212`).
pub(crate) fn normalize_command_stat_type(raw: &str) -> Option<&'static str> {
    match raw {
        "SuccessCount" => Some("SuccessCount"),
        "AffectedBlocks" => Some("AffectedBlocks"),
        "AffectedEntities" => Some("AffectedEntities"),
        "AffectedItems" => Some("AffectedItems"),
        "QueryResult" => Some("QueryResult"),
        _ => None,
    }
}

/// Write back a stored `CommandResultStats` binding if and only if the target score holder
/// already exists on that objective (`CommandResultStats.java:86` `entityHasObjective`!).
pub(super) fn apply_command_stats_for_prefix(
    prefix: &str,
    exec_origin: (f64, f64, f64),
    exec_dim: i32,
    sender_entity: Option<ResolvedEntity>,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) {
    const STAT_TYPES: [&str; 5] = [
        "SuccessCount",
        "AffectedBlocks",
        "AffectedEntities",
        "AffectedItems",
        "QueryResult",
    ];
    let stat_values = [
        world.last_command_success_count,
        world.last_command_affected_blocks,
        world.last_command_affected_entities,
        world.last_command_affected_items,
        world.last_command_query_result,
    ];
    let bindings: Vec<(String, String, i32)> = STAT_TYPES
        .iter()
        .zip(stat_values)
        .filter_map(|(st, val)| {
            let key = format!("{prefix}:{st}");
            world
                .command_stats
                .get(&key)
                .map(|(sel, obj)| (sel.clone(), obj.clone(), val))
        })
        .collect();
    for (sel, obj, val) in bindings {
        if !world.objectives.contains_key(&obj) {
            continue;
        }
        let entries: Vec<String> = if sel.starts_with('@') {
            resolve_target_entities(&sel, exec_origin, exec_dim, sender_entity, world, players)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|e| entity_score_entry(e, players))
                .collect()
        } else {
            vec![sel]
        };
        for entry in entries {
            let skey = (entry.clone(), obj.clone());
            // `CommandResultStats.java:86`: only update if `entityHasObjective(name, obj)`.
            if let Some(slot) = world.scores.get_mut(&skey) {
                *slot = val;
                broadcast_all(players, &pkt_update_score(&entry, 0, &obj, val));
            }
        }
    }
}

/// Apply stored `/stats block <x> <y> <z>` bindings after a command block executes.
pub(crate) fn apply_command_block_stats(
    dim: i32,
    pos: BlockPos,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) {
    let prefix = format!("block:{dim}:{}:{}:{}", pos.x, pos.y, pos.z);
    apply_command_stats_for_prefix(
        &prefix,
        (
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        ),
        dim,
        None,
        world,
        players,
    );
}

pub(super) fn entity_score_entry(
    ent: ResolvedEntity,
    players: &HashMap<u64, ConnectedPlayer>,
) -> Option<String> {
    match ent {
        ResolvedEntity::Player(cid) => players.get(&cid).map(|p| p.username.clone()),
        ResolvedEntity::Mob(eid)
        | ResolvedEntity::Item(eid)
        | ResolvedEntity::XpOrb(eid)
        | ResolvedEntity::Vehicle(eid)
        | ResolvedEntity::Projectile(eid)
        | ResolvedEntity::PrimedTnt(eid)
        | ResolvedEntity::FallingBlock(eid)
        | ResolvedEntity::EnderCrystal(eid)
        | ResolvedEntity::ArmorStand(eid)
        | ResolvedEntity::ItemFrame(eid)
        | ResolvedEntity::Painting(eid) => Some(eid.to_string()),
    }
}

pub(super) fn resolved_entity_display_name(
    ent: ResolvedEntity,
    world: &ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) -> Option<String> {
    match ent {
        ResolvedEntity::Player(cid) => players.get(&cid).map(|p| p.username.clone()),
        ResolvedEntity::Mob(eid) => world.mobs.iter().find(|m| m.entity_id == eid).map(|m| {
            m.custom_name
                .clone()
                .unwrap_or_else(|| mob_spec(m.mob_type).map(|s| s.name).unwrap_or("Mob").to_string())
        }),
        ResolvedEntity::Vehicle(eid) => world
            .vehicles
            .iter()
            .find(|v| v.entity_id == eid)
            .map(|v| {
                world
                    .vehicle_extra
                    .get(&eid)
                    .and_then(|e| e.custom_name.clone())
                    .unwrap_or_else(|| vehicle_entity_type_name(v.kind).to_string())
            }),
        ResolvedEntity::ArmorStand(eid) => world
            .armor_stands
            .iter()
            .find(|a| a.entity_id == eid)
            .map(|_| "Armor Stand".to_string()),
        ResolvedEntity::Projectile(eid) => world
            .projectiles
            .iter()
            .find(|p| p.entity_id == eid)
            .map(|p| projectile_entity_type_name(p.kind).to_string()),
        ResolvedEntity::Item(_) => Some("Item".to_string()),
        ResolvedEntity::XpOrb(_) => Some("Experience Orb".to_string()),
        ResolvedEntity::PrimedTnt(_) => Some("Block of TNT".to_string()),
        ResolvedEntity::FallingBlock(_) => Some("Falling Block".to_string()),
        ResolvedEntity::EnderCrystal(_) => Some("Ender Crystal".to_string()),
        ResolvedEntity::ItemFrame(_) => Some("Item Frame".to_string()),
        ResolvedEntity::Painting(_) => Some("Painting".to_string()),
    }
}

pub(super) fn format_selector_names_vanilla(names: &[String]) -> String {
    match names.len() {
        0 => String::new(),
        1 => names[0].clone(),
        2 => format!("{} and {}", names[0], names[1]),
        n => {
            let mut out = String::new();
            for (i, name) in names.iter().enumerate() {
                if i > 0 {
                    if i + 1 == n {
                        out.push_str(" and ");
                    } else {
                        out.push_str(", ");
                    }
                }
                out.push_str(name);
            }
            out
        }
    }
}

/// `ChatComponentProcessor.processComponent` (`ChatComponentProcessor.java:10-65`)
/// + `ChatComponentScore.getUnformattedTextForChat` (`ChatComponentScore.java:31-45`):
/// resolves `"score"` (`*` / `@selector` / objective lookup into `"value"`) and `"selector"`
/// (`PlayerSelector.matchEntitiesToChatComponent`) recursively across `"extra"`, `"with"`, and arrays.
#[allow(clippy::too_many_arguments)]
pub(crate) fn process_chat_component_json(
    raw_json: &str,
    origin: (f64, f64, f64),
    exec_dim: i32,
    sender_entity: Option<ResolvedEntity>,
    recipient_name: Option<&str>,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) -> Result<String, String> {
    let mut val: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("Invalid json: {e}"))?;
    process_chat_value_recursive(
        &mut val,
        origin,
        exec_dim,
        sender_entity,
        recipient_name,
        world,
        players,
        0,
    )?;
    serde_json::to_string(&val).map_err(|e| format!("Failed to serialize chat json: {e}"))
}

#[allow(clippy::too_many_arguments)]
fn process_chat_value_recursive(
    val: &mut serde_json::Value,
    origin: (f64, f64, f64),
    exec_dim: i32,
    sender_entity: Option<ResolvedEntity>,
    recipient_name: Option<&str>,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
    depth: usize,
) -> Result<(), String> {
    if depth > 32 {
        return Ok(());
    }
    match val {
        serde_json::Value::Array(items) => {
            for item in items.iter_mut() {
                process_chat_value_recursive(
                    item,
                    origin,
                    exec_dim,
                    sender_entity,
                    recipient_name,
                    world,
                    players,
                    depth + 1,
                )?;
            }
        }
        serde_json::Value::Object(obj) => {
            if let Some(serde_json::Value::Object(score_obj)) = obj.get_mut("score") {
                let raw_name = score_obj
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let objective = score_obj
                    .get("objective")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let resolved_name = if raw_name.starts_with('@') {
                    let matched = resolve_target_entities(
                        &raw_name,
                        origin,
                        exec_dim,
                        sender_entity,
                        world,
                        players,
                    )?;
                    if matched.len() != 1 {
                        return Err("That entity cannot be found".to_string());
                    }
                    entity_score_entry(matched[0], players)
                        .ok_or_else(|| "That entity cannot be found".to_string())?
                } else if raw_name == "*" {
                    recipient_name.unwrap_or("*").to_string()
                } else {
                    raw_name
                };
                score_obj.insert(
                    "name".to_string(),
                    serde_json::Value::String(resolved_name.clone()),
                );
                let has_explicit_val = score_obj
                    .get("value")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|s| !s.is_empty());
                if !has_explicit_val {
                    let score_str = if world.objectives.contains_key(&objective) {
                        world
                            .scores
                            .get(&(resolved_name, objective))
                            .map(|pts| pts.to_string())
                            .unwrap_or_default()
                    } else {
                        String::new()
                    };
                    score_obj.insert("value".to_string(), serde_json::Value::String(score_str));
                }
            } else if let Some(selector) = obj
                .get("selector")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
            {
                let matched = resolve_target_entities(
                    &selector,
                    origin,
                    exec_dim,
                    sender_entity,
                    world,
                    players,
                )
                .unwrap_or_default();
                let names: Vec<String> = matched
                    .into_iter()
                    .filter_map(|e| resolved_entity_display_name(e, world, players))
                    .collect();
                obj.remove("selector");
                obj.insert(
                    "text".to_string(),
                    serde_json::Value::String(format_selector_names_vanilla(&names)),
                );
            } else if let Some(serde_json::Value::Array(with_args)) = obj.get_mut("with") {
                for arg in with_args.iter_mut() {
                    process_chat_value_recursive(
                        arg,
                        origin,
                        exec_dim,
                        sender_entity,
                        recipient_name,
                        world,
                        players,
                        depth + 1,
                    )?;
                }
            }

            if let Some(serde_json::Value::Array(extra)) = obj.get_mut("extra") {
                for sib in extra.iter_mut() {
                    process_chat_value_recursive(
                        sib,
                        origin,
                        exec_dim,
                        sender_entity,
                        recipient_name,
                        world,
                        players,
                        depth + 1,
                    )?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn handle_scoreboard_command(
    input: CommandInput<'_>,
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
) -> Result<(), String> {
    let CommandInput { conn_id, sender_entity, cmd, args, sender_name, exec_origin, exec_dim, .. } = input;
    let (sender_x, sender_y, sender_z) = exec_origin;
    match cmd {
        "scoreboard" => {
            input.require_cheats(world)?;
            let Some(&cat) = args.first() else {
                return Err("Usage: /scoreboard <objectives|players|teams> ...".into());
            };
            match cat.to_ascii_lowercase().as_str() {
                "objectives" => {
                    let Some(&sub) = args.get(1) else {
                        return Err("Usage: /scoreboard objectives <add|remove|list|setdisplay> ...".into());
                    };
                    match sub.to_ascii_lowercase().as_str() {
                        "add" if args.len() >= 4 => {
                            let name = args[2].to_string();
                            let criteria = args[3].to_string();
                            let disp = if args.len() > 4 {
                                args[4..].join(" ")
                            } else {
                                name.clone()
                            };
                            // Protocol 47 wire-length & duplicate checks (`CommandScoreboard.java:280-296`):
                            // duplicate S3B(0) crashes vanilla 1.8.9 clients.
                            if world.objectives.contains_key(&name) {
                                return Err(format!("An objective with the name '{name}' already exists"));
                            }
                            if name.len() > 16 {
                                return Err(format!("The name '{name}' is too long for an objective, it can be at most 16 characters long"));
                            }
                            if disp.len() > 32 {
                                return Err(format!("The display name '{disp}' is too long for an objective, it can be at most 32 characters long"));
                            }
                            if !is_valid_scoreboard_criteria(&criteria) {
                                return Err(format!("Invalid objective criteria type '{criteria}'"));
                            }
                            let is_health = criteria == "health";
                            let rtype = objective_render_type(&criteria);
                            world.objectives.insert(
                                name.clone(),
                                ScoreboardObjective {
                                    name: name.clone(),
                                    criteria,
                                    display_name: disp.clone(),
                                },
                            );
                            broadcast_all(
                                players,
                                &pkt_scoreboard_objective(&name, 0, Some(&disp), Some(rtype)),
                            );
                            if is_health {
                                let cids: Vec<u64> = players.keys().copied().collect();
                                for cid in cids {
                                    sync_player_health_scoreboard(cid, world, players);
                                }
                            }
                            world.last_command_success_count = 1;
                            input.reply(players, &format!("Added new objective '{name}' successfully"));
                        }
                        "remove" if args.len() >= 3 => {
                            let name = args[2];
                            if world.objectives.remove(name).is_some() {
                                world.scores.retain(|(_, obj), _| obj != name);
                                for slot in &mut world.display_slots {
                                    if slot.as_deref() == Some(name) {
                                        *slot = None;
                                    }
                                }
                                broadcast_all(
                                    players,
                                    &pkt_scoreboard_objective(name, 1, None, None),
                                );
                                input.reply(players, &format!("Removed objective '{name}' successfully"));
                            } else {
                                send_error(
                                    conn_id,
                                    players,
                                    &format!("No objective was found by the name '{name}'"),
                                );
                            }
                        }
                        "list" => {
                            if let Some(sp) = players.get(&conn_id) {
                                sp.send(pkt_chat_text(
                                    &format!(
                                        "Showing {} objective(s) on scoreboard:",
                                        world.objectives.len()
                                    ),
                                    Some("dark_green"),
                                    0,
                                ));
                                for obj in world.objectives.values() {
                                    sp.send(pkt_chat_text(
                                        &format!(
                                            "- {}: displays as '{}' and is type '{}'",
                                            obj.name, obj.display_name, obj.criteria
                                        ),
                                        None,
                                        0,
                                    ));
                                }
                            }
                        }
                        "setdisplay" if args.len() >= 3 => {
                            let Some(slot_id) = parse_scoreboard_display_slot(args[2]) else {
                                return Err(format!("No such display slot '{}'", args[2]));
                            };
                            let obj_name = args.get(3).copied().unwrap_or("");
                            if !obj_name.is_empty() && !world.objectives.contains_key(obj_name) {
                                return Err(format!("No objective was found by the name '{obj_name}'"));
                            }
                            world.display_slots[slot_id as usize] = if obj_name.is_empty() {
                                None
                            } else {
                                Some(obj_name.to_string())
                            };
                            broadcast_all(players, &pkt_display_scoreboard(slot_id, obj_name));
                            input.reply(players, &format!(
                                "Set the display objective in slot '{}' to '{obj_name}'",
                                args[2]
                            ));
                        }
                        _ => send_error(
                            conn_id,
                            players,
                            "Usage: /scoreboard objectives <add|remove|list|setdisplay> ...",
                        ),
                    }
                }
                "players" => {
                    let Some(&sub) = args.get(1) else {
                        return Err("Usage: /scoreboard players <set|add|remove|reset|list|enable> ...".into());
                    };
                    // `CommandScoreboard.java:207-248, 645`: resolve `@e`/all entities
                    // (`Player -> username`, non-player -> `entity_id.to_string()`) AND `*` wildcard.
                    let resolve_score_names = |tok: &str,
                                               world: &mut ServerWorld,
                                               players: &HashMap<u64, ConnectedPlayer>|
                     -> Vec<String> {
                        if tok == "*" {
                            let mut holders: Vec<String> = world
                                .scores
                                .keys()
                                .map(|(e, _)| e.clone())
                                .collect();
                            holders.sort();
                            holders.dedup();
                            holders
                        } else if tok.starts_with('@') {
                            resolve_target_entities(tok, exec_origin, exec_dim, sender_entity, world, players)
                                .unwrap_or_default()
                                .into_iter()
                                .filter_map(|e| entity_score_entry(e, players))
                                .collect()
                        } else {
                            vec![tok.to_string()]
                        }
                    };
                    match sub.to_ascii_lowercase().as_str() {
                        "set" | "add" | "remove" if args.len() >= 5 => {
                            let obj = args[3];
                            let Some(obj_def) = world.objectives.get(obj) else {
                                return Err(format!("No objective was found by the name '{obj}'"));
                            };
                            // `CommandScoreboard.java:259, 649`: reject read-only criteria (`health`).
                            if is_readonly_scoreboard_criteria(&obj_def.criteria) {
                                return Err(format!("The objective '{obj}' is read-only and cannot be set"));
                            }
                            let Ok(val) = args[4].parse::<i32>() else {
                                return Err("Invalid score value".into());
                            };
                            // `CommandScoreboard.java:650`: `add`/`remove` reject negative values.
                            let sub_l = sub.to_ascii_lowercase();
                            if matches!(sub_l.as_str(), "add" | "remove") && val < 0 {
                                return Err(format!("The number you have entered ({val}) is too small, it must be at least 0"));
                            }
                            let names = resolve_score_names(args[2], world, players);
                            for entry in names {
                                if entry.len() > 40 {
                                    return Err(format!("The name '{entry}' is too long for a player, it can be at most 40 characters long"));
                                }
                                let key = (entry.clone(), obj.to_string());
                                let cur = *world.scores.get(&key).unwrap_or(&0);
                                let next = match sub_l.as_str() {
                                    "set" => val,
                                    "add" => cur.wrapping_add(val),
                                    _ => cur.wrapping_sub(val),
                                };
                                world.scores.insert(key, next);
                                broadcast_all(players, &pkt_update_score(&entry, 0, obj, next));
                                world.last_command_success_count += 1;
                                input.reply(players, &format!("Set score of {obj} for player {entry} to {next}"));
                            }
                        }
                        "reset" if args.len() >= 3 => {
                            let names = resolve_score_names(args[2], world, players);
                            let obj_filter = args.get(3).copied();
                            for entry in names {
                                if let Some(obj) = obj_filter {
                                    world.scores.remove(&(entry.clone(), obj.to_string()));
                                    broadcast_all(players, &pkt_update_score(&entry, 1, obj, 0));
                                } else {
                                    world.scores.retain(|(e, _), _| e != &entry);
                                    broadcast_all(players, &pkt_update_score(&entry, 1, "", 0));
                                }
                                input.reply(players, &format!("Reset all scores of player {entry}"));
                            }
                        }
                        "enable" if args.len() >= 4 => {
                            let obj = args[3];
                            let Some(objective) = world.objectives.get(obj) else {
                                return Err(format!("No objective was found by the name '{obj}'"));
                            };
                            if !objective.criteria.eq_ignore_ascii_case("trigger") {
                                return Err(format!("Objective '{obj}' is not a trigger"));
                            }
                            let names = resolve_score_names(args[2], world, players);
                            for entry in names {
                                if entry.len() > 40 {
                                    return Err(format!("The name '{entry}' is too long for a player, it can be at most 40 characters long"));
                                }
                                let key = (entry.clone(), obj.to_string());
                                world.enabled_triggers.insert(key.clone());
                                // `CommandScoreboard.java:703-704`: `getValueFromObjective`
                                // initializes a `0` score on enable if the holder had none yet.
                                if !world.scores.contains_key(&key) {
                                    world.scores.insert(key, 0);
                                    broadcast_all(players, &pkt_update_score(&entry, 0, obj, 0));
                                }
                                world.last_command_success_count += 1;
                                input.reply(players, &format!("Enabled trigger {obj} for {entry}"));
                            }
                        }
                        "test" if args.len() >= 5 => {
                            let obj = args[3];
                            if !world.objectives.contains_key(obj) {
                                return Err(format!("No objective was found by the name '{obj}'"));
                            }
                            let min_val = if args[4] == "*" {
                                i32::MIN
                            } else {
                                let Ok(v) = args[4].parse::<i32>() else {
                                    return Err("Invalid minimum score value".into());
                                };
                                v
                            };
                            let max_val = match args.get(5).copied() {
                                None | Some("*") => i32::MAX,
                                Some(s) => {
                                    let Ok(v) = s.parse::<i32>() else {
                                        return Err("Invalid maximum score value".into());
                                    };
                                    if v < min_val {
                                        return Err(format!("The number you have entered ({v}) is too small, it must be at least {min_val}"));
                                    }
                                    v
                                }
                            };
                            let names = resolve_score_names(args[2], world, players);
                            for entry in names {
                                if entry.len() > 40 {
                                    return Err(format!("The name '{entry}' is too long for a player, it can be at most 40 characters long"));
                                }
                                let Some(&score) = world.scores.get(&(entry.clone(), obj.to_string())) else {
                                    return Err(format!("No score {obj} for {entry} found"));
                                };
                                if score >= min_val && score <= max_val {
                                    world.last_command_success_count += 1;
                                    input.reply(players, &format!("Score {score} is in range {min_val} to {max_val}"));
                                } else {
                                    return Err(format!("Score {score} is NOT in range {min_val} to {max_val}"));
                                }
                            }
                        }
                        "operation" if args.len() >= 7 => {
                            let target_obj = args[3];
                            let op = args[4];
                            let source_obj = args[6];
                            // `CommandScoreboard.java:217-220`: cannot use `*` for both target and source.
                            if args[2] == "*" && args[5] == "*" {
                                return Err("Cannot use '*' wildcard for both target and source in /scoreboard players operation".into());
                            }
                            let Some(t_obj_def) = world.objectives.get(target_obj) else {
                                return Err(format!("No objective was found by the name '{target_obj}'"));
                            };
                            if is_readonly_scoreboard_criteria(&t_obj_def.criteria) {
                                return Err(format!("The objective '{target_obj}' is read-only and cannot be set"));
                            }
                            let Some(s_obj_def) = world.objectives.get(source_obj) else {
                                return Err(format!("No objective was found by the name '{source_obj}'"));
                            };
                            if op == "><" && is_readonly_scoreboard_criteria(&s_obj_def.criteria) {
                                return Err(format!("The objective '{source_obj}' is read-only and cannot be set"));
                            }
                            if !matches!(op, "+=" | "-=" | "*=" | "/=" | "%=" | "=" | "<" | ">" | "><") {
                                return Err(format!("Invalid operation {op}"));
                            }
                            let target_names = resolve_score_names(args[2], world, players);
                            let source_names = resolve_score_names(args[5], world, players);
                            for t_entry in &target_names {
                                if t_entry.len() > 40 {
                                    return Err(format!("The name '{t_entry}' is too long for a player, it can be at most 40 characters long"));
                                }
                            }
                            for s_entry in &source_names {
                                if s_entry.len() > 40 {
                                    return Err(format!("The name '{s_entry}' is too long for a player, it can be at most 40 characters long"));
                                }
                            }
                            for t_entry in &target_names {
                                for s_entry in &source_names {
                                    let skey = (s_entry.clone(), source_obj.to_string());
                                    let Some(&sval) = world.scores.get(&skey) else {
                                        return Err(format!("No score {source_obj} for {s_entry} found"));
                                    };
                                    let tkey = (t_entry.clone(), target_obj.to_string());
                                    let tval = *world.scores.entry(tkey.clone()).or_insert(0);
                                    match op {
                                        "+=" => {
                                            let next = tval.wrapping_add(sval);
                                            world.scores.insert(tkey, next);
                                            broadcast_all(players, &pkt_update_score(t_entry, 0, target_obj, next));
                                        }
                                        "-=" => {
                                            let next = tval.wrapping_sub(sval);
                                            world.scores.insert(tkey, next);
                                            broadcast_all(players, &pkt_update_score(t_entry, 0, target_obj, next));
                                        }
                                        "*=" => {
                                            let next = tval.wrapping_mul(sval);
                                            world.scores.insert(tkey, next);
                                            broadcast_all(players, &pkt_update_score(t_entry, 0, target_obj, next));
                                        }
                                        "/=" => {
                                            if sval != 0 {
                                                let next = tval.wrapping_div(sval);
                                                world.scores.insert(tkey, next);
                                                broadcast_all(players, &pkt_update_score(t_entry, 0, target_obj, next));
                                            }
                                        }
                                        "%=" => {
                                            if sval != 0 {
                                                let next = tval.wrapping_rem(sval);
                                                world.scores.insert(tkey, next);
                                                broadcast_all(players, &pkt_update_score(t_entry, 0, target_obj, next));
                                            }
                                        }
                                        "=" => {
                                            world.scores.insert(tkey, sval);
                                            broadcast_all(players, &pkt_update_score(t_entry, 0, target_obj, sval));
                                        }
                                        "<" => {
                                            let next = tval.min(sval);
                                            world.scores.insert(tkey, next);
                                            broadcast_all(players, &pkt_update_score(t_entry, 0, target_obj, next));
                                        }
                                        ">" => {
                                            let next = tval.max(sval);
                                            world.scores.insert(tkey, next);
                                            broadcast_all(players, &pkt_update_score(t_entry, 0, target_obj, next));
                                        }
                                        "><" => {
                                            world.scores.insert(tkey, sval);
                                            world.scores.insert(skey, tval);
                                            broadcast_all(players, &pkt_update_score(t_entry, 0, target_obj, sval));
                                            broadcast_all(players, &pkt_update_score(s_entry, 0, source_obj, tval));
                                        }
                                        _ => {}
                                    }
                                    world.last_command_success_count += 1;
                                }
                            }
                            input.reply(players, "Operation applied successfully");
                        }
                        "list" => {
                            if let Some(&target_tok) = args.get(2) {
                                let names = resolve_score_names(target_tok, world, players);
                                for entry in names {
                                    let items: Vec<String> = world
                                        .scores
                                        .iter()
                                        .filter(|((e, _), _)| e == &entry)
                                        .map(|((_, o), v)| format!("{o}: {v}"))
                                        .collect();
                                    input.reply(players, &format!(
                                        "Showing {} tracked objective(s) for {entry}: {}",
                                        items.len(),
                                        items.join(", ")
                                    ));
                                }
                            } else {
                                let mut tracked: Vec<String> = world
                                    .scores
                                    .keys()
                                    .map(|(e, _)| e.clone())
                                    .collect();
                                tracked.sort();
                                tracked.dedup();
                                input.reply(players, &format!(
                                    "Showing {} tracked players on the scoreboard: {}",
                                    tracked.len(),
                                    tracked.join(", ")
                                ));
                            }
                        }
                        _ => send_error(
                            conn_id,
                            players,
                            "Usage: /scoreboard players <set|add|remove|reset|list|enable> ...",
                        ),
                    }
                }
                "teams" => {
                    let Some(&sub) = args.get(1) else {
                        return Err("Usage: /scoreboard teams <add|remove|join|leave|option|list> ...".into());
                    };
                    match sub.to_ascii_lowercase().as_str() {
                        "add" if args.len() >= 3 => {
                            let name = args[2].to_string();
                            let disp = if args.len() > 3 {
                                args[3..].join(" ")
                            } else {
                                name.clone()
                            };
                            // Protocol 47 wire-length & duplicate checks (`CommandScoreboard.java:309-325`):
                            // duplicate S3E(0) crashes vanilla 1.8.9 clients.
                            if world.teams.contains_key(&name) {
                                return Err(format!("A team with the name '{name}' already exists"));
                            }
                            if name.len() > 16 {
                                return Err(format!("The name '{name}' is too long for a team, it can be at most 16 characters long"));
                            }
                            if disp.len() > 32 {
                                return Err(format!("The display name '{disp}' is too long for a team, it can be at most 32 characters long"));
                            }
                            let team = ScoreboardTeam {
                                display_name: disp.clone(),
                                prefix: String::new(),
                                suffix: String::new(),
                                friendly_fire: true,
                                see_friendly_invisibles: true,
                                name_tag_visibility: "always".to_string(),
                                death_message_visibility: "always".to_string(),
                                color: -1,
                                members: HashSet::new(),
                            };
                            broadcast_all(
                                players,
                                &pkt_teams(
                                    &name,
                                    0,
                                    Some((&disp, "", "", 3, "always", -1)),
                                    &[],
                                ),
                            );
                            world.teams.insert(name.clone(), team);
                            input.reply(players, &format!("Added new team '{name}' successfully"));
                        }
                        "remove" if args.len() >= 3 => {
                            let name = args[2];
                            if world.teams.remove(name).is_some() {
                                broadcast_all(players, &pkt_teams(name, 1, None, &[]));
                                input.reply(players, &format!("Removed team {name}"));
                            } else {
                                send_error(
                                    conn_id,
                                    players,
                                    &format!("No team was found by the name '{name}'"),
                                );
                            }
                        }
                        "join" if args.len() >= 3 => {
                            let tname = args[2];
                            if !world.teams.contains_key(tname) {
                                return Err(format!("No team was found by the name '{tname}'"));
                            }
                            let mut to_add: Vec<String> = Vec::new();
                            if args.len() == 3 {
                                to_add.push(sender_name.to_string());
                            } else {
                                for &tok in &args[3..] {
                                    if tok.starts_with('@') {
                                        if let Ok(ents) = resolve_target_entities(
                                            tok,
                                            exec_origin,
                                            exec_dim,
                                            sender_entity,
                                            world,
                                            players,
                                        ) {
                                            for ent in ents {
                                                if let Some(entry) = entity_score_entry(ent, players) {
                                                    to_add.push(entry);
                                                }
                                            }
                                        }
                                    } else {
                                        to_add.push(tok.to_string());
                                    }
                                }
                            }
                            let mut valid_to_add: Vec<String> = Vec::new();
                            for m in to_add {
                                if m.len() > 40 {
                                    return Err(format!("The name '{m}' is too long for a player, it can be at most 40 characters long"));
                                }
                                if !valid_to_add.contains(&m) {
                                    valid_to_add.push(m);
                                }
                            }
                            for m in &valid_to_add {
                                for (other_name, other_team) in &mut world.teams {
                                    if other_name != tname && other_team.members.remove(m) {
                                        broadcast_all(
                                            players,
                                            &pkt_teams(other_name, 4, None, std::slice::from_ref(m)),
                                        );
                                    }
                                }
                            }
                            let mut actually_added: Vec<String> = Vec::new();
                            if let Some(team) = world.teams.get_mut(tname) {
                                for m in valid_to_add {
                                    if team.members.insert(m.clone()) {
                                        actually_added.push(m);
                                    }
                                }
                            }
                            if !actually_added.is_empty() {
                                broadcast_all(players, &pkt_teams(tname, 3, None, &actually_added));
                            }
                            input.reply(players, &format!("Added {} player(s) to team {tname}", actually_added.len()));
                        }
                        "leave" => {
                            let mut to_remove: Vec<String> = Vec::new();
                            if args.len() <= 2 {
                                to_remove.push(sender_name.to_string());
                            } else {
                                for &tok in &args[2..] {
                                    if tok.starts_with('@') {
                                        if let Ok(ents) = resolve_target_entities(
                                            tok,
                                            exec_origin,
                                            exec_dim,
                                            sender_entity,
                                            world,
                                            players,
                                        ) {
                                            for ent in ents {
                                                if let Some(entry) = entity_score_entry(ent, players) {
                                                    to_remove.push(entry);
                                                }
                                            }
                                        }
                                    } else {
                                        to_remove.push(tok.to_string());
                                    }
                                }
                            }
                            let mut removed_count = 0usize;
                            for (tname, team) in &mut world.teams {
                                let mut matched = Vec::new();
                                for m in &to_remove {
                                    if team.members.remove(m) {
                                        matched.push(m.clone());
                                    }
                                }
                                if !matched.is_empty() {
                                    removed_count += matched.len();
                                    broadcast_all(players, &pkt_teams(tname, 4, None, &matched));
                                }
                            }
                            input.reply(players, &format!("Removed {removed_count} player(s) from their teams"));
                        }
                        "option" if args.len() >= 5 => {
                            let tname = args[2];
                            let opt = args[3].to_ascii_lowercase();
                            let val = args[4];
                            let Some(team) = world.teams.get_mut(tname) else {
                                return Err(format!("No team was found by the name '{tname}'"));
                            };
                            match opt.as_str() {
                                "friendlyfire" => {
                                    if val.eq_ignore_ascii_case("true") {
                                        team.friendly_fire = true;
                                    } else if val.eq_ignore_ascii_case("false") {
                                        team.friendly_fire = false;
                                    } else {
                                        return Err("Valid values for option friendlyfire are: true, false".into());
                                    }
                                }
                                "seefriendlyinvisibles" => {
                                    if val.eq_ignore_ascii_case("true") {
                                        team.see_friendly_invisibles = true;
                                    } else if val.eq_ignore_ascii_case("false") {
                                        team.see_friendly_invisibles = false;
                                    } else {
                                        return Err("Valid values for option seeFriendlyInvisibles are: true, false".into());
                                    }
                                }
                                "nametagvisibility" => {
                                    if matches!(
                                        val,
                                        "always" | "never" | "hideForOtherTeams" | "hideForOwnTeam"
                                    ) {
                                        team.name_tag_visibility = val.to_string();
                                    } else {
                                        return Err("Valid values for option nametagVisibility are: always, never, hideForOtherTeams, hideForOwnTeam".into());
                                    }
                                }
                                "deathmessagevisibility" => {
                                    if matches!(
                                        val,
                                        "always" | "never" | "hideForOtherTeams" | "hideForOwnTeam"
                                    ) {
                                        team.death_message_visibility = val.to_string();
                                    } else {
                                        return Err("Valid values for option deathMessageVisibility are: always, never, hideForOtherTeams, hideForOwnTeam".into());
                                    }
                                }
                                "color" => {
                                    if let Some((code, pref)) = scoreboard_color_code(val) {
                                        // `CommandScoreboard.java:395-397`:
                                        // `setChatFormat`, then `setNamePrefix` (broadcasts `S3E mode=2`),
                                        // then `setNameSuffix` (broadcasts second `S3E mode=2` below).
                                        team.color = code;
                                        team.prefix = pref.to_string();
                                        let flags_pre = (u8::from(team.friendly_fire))
                                            | (u8::from(team.see_friendly_invisibles) << 1);
                                        broadcast_all(
                                            players,
                                            &pkt_teams(
                                                tname,
                                                2,
                                                Some((
                                                    &team.display_name,
                                                    &team.prefix,
                                                    &team.suffix,
                                                    flags_pre,
                                                    &team.name_tag_visibility,
                                                    team.color,
                                                )),
                                                &[],
                                            ),
                                        );
                                        team.suffix = if code >= 0 {
                                            "§r".to_string()
                                        } else {
                                            String::new()
                                        };
                                    } else {
                                        return Err(format!("Invalid team color '{val}'"));
                                    }
                                }
                                _ => {
                                    return Err(format!("Unknown team option '{opt}'"));
                                }
                            }
                            let flags = (u8::from(team.friendly_fire))
                                | (u8::from(team.see_friendly_invisibles) << 1);
                            broadcast_all(
                                players,
                                &pkt_teams(
                                    tname,
                                    2,
                                    Some((
                                        &team.display_name,
                                        &team.prefix,
                                        &team.suffix,
                                        flags,
                                        &team.name_tag_visibility,
                                        team.color,
                                    )),
                                    &[],
                                ),
                            );
                            input.reply(players, &format!("Set option {opt} for team {tname} to {val}"));
                        }
                        "empty" if args.len() >= 3 => {
                            let tname = args[2];
                            let Some(team) = world.teams.get_mut(tname) else {
                                return Err(format!("No team was found by the name '{tname}'"));
                            };
                            if team.members.is_empty() {
                                return Err(format!("Could not remove all players from team {tname}, it is already empty"));
                            }
                            let removed: Vec<String> = team.members.drain().collect();
                            let count = removed.len();
                            broadcast_all(players, &pkt_teams(tname, 4, None, &removed));
                            world.last_command_success_count = count as i32;
                            input.reply(players, &format!("Removed all {count} player(s) from team {tname}"));
                        }
                        "list" => {
                            if let Some(&tname) = args.get(2) {
                                let Some(team) = world.teams.get(tname) else {
                                    return Err(format!("No team was found by the name '{tname}'"));
                                };
                                if team.members.is_empty() {
                                    return Err(format!("Team {tname} has no players"));
                                }
                                let mut members: Vec<String> = team.members.iter().cloned().collect();
                                members.sort();
                                world.last_command_success_count = members.len() as i32;
                                if let Some(sp) = players.get(&conn_id) {
                                    sp.send(pkt_chat_text(
                                        &format!("Showing {} player(s) in team {tname}:", members.len()),
                                        Some("dark_green"),
                                        0,
                                    ));
                                    sp.send(pkt_chat_text(&members.join(", "), None, 0));
                                }
                            } else if world.teams.is_empty() {
                                send_error(conn_id, players, "There are no teams on the scoreboard");
                            } else {
                                world.last_command_success_count = world.teams.len() as i32;
                                if let Some(sp) = players.get(&conn_id) {
                                    sp.send(pkt_chat_text(
                                        &format!("Showing {} team(s) on scoreboard:", world.teams.len()),
                                        Some("dark_green"),
                                        0,
                                    ));
                                    let mut names: Vec<&String> = world.teams.keys().collect();
                                    names.sort();
                                    for name in names {
                                        let t = &world.teams[name];
                                        sp.send(pkt_chat_text(
                                            &format!(
                                                "- {name}: '{}' has {} player(s)",
                                                t.display_name,
                                                t.members.len()
                                            ),
                                            None,
                                            0,
                                        ));
                                    }
                                }
                            }
                        }
                        _ => send_error(
                            conn_id,
                            players,
                            "Usage: /scoreboard teams <add|remove|empty|join|leave|option|list> ...",
                        ),
                    }
                }
                _ => send_error(
                    conn_id,
                    players,
                    "Usage: /scoreboard <objectives|players|teams> ...",
                ),
            }
        }
        "trigger" => {
            if args.len() < 3 {
                return Err("Usage: /trigger <objective> <add|set> <value>".into());
            }
            let obj = args[0];
            let Some(obj_def) = world.objectives.get(obj) else {
                return Err(format!("Invalid trigger objective '{obj}'"));
            };
            if !obj_def.criteria.eq_ignore_ascii_case("trigger") {
                return Err(format!("Objective '{obj}' is not a trigger"));
            }
            let Ok(val) = args[2].parse::<i32>() else {
                return Err("Invalid trigger value".into());
            };
            let key = (sender_name.to_string(), obj.to_string());
            if !world.enabled_triggers.contains(&key) {
                return Err(format!("Trigger {obj} is not enabled"));
            }
            let cur = *world.scores.get(&key).unwrap_or(&0);
            let next = match args[1].to_ascii_lowercase().as_str() {
                "add" => cur.saturating_add(val),
                "set" => val,
                _ => {
                    return Err("Usage: /trigger <objective> <add|set> <value>".into());
                }
            };
            world.scores.insert(key.clone(), next);
            world.enabled_triggers.remove(&key);
            broadcast_all(players, &pkt_update_score(sender_name, 0, obj, next));
            world.last_command_success_count = 1;
            input.reply(players, &format!("Trigger {obj} changed with {} {val}", args[1]));
        }
        "stats" => {
            input.require_cheats(world)?;
            // `CommandStats.java:36-135`:
            // `/stats block <x> <y> <z> <set|clear> <stat> [selector] [objective]`
            // `/stats entity <selector> <set|clear> <stat> [selector] [objective]`
            let is_block = args
                .first()
                .is_some_and(|s| s.eq_ignore_ascii_case("block"));
            let is_entity = args
                .first()
                .is_some_and(|s| s.eq_ignore_ascii_case("entity"));
            if !is_block && !is_entity {
                return Err("Usage: /stats <block <x> <y> <z> | entity <selector>> <set|clear> <stat> [selector] [objective]".into());
            }
            let mode_idx = if is_block { 4 } else { 2 };
            if args.len() < mode_idx + 2 {
                return Err("Usage: /stats <block <x> <y> <z> | entity <selector>> <set|clear> <stat> [selector] [objective]".into());
            }
            let mode = args[mode_idx].to_ascii_lowercase();
            let Some(stat_type) = normalize_command_stat_type(args[mode_idx + 1]) else {
                send_error(
                    conn_id,
                    players,
                    &format!(
                        "Invalid stat '{}'; expected SuccessCount, AffectedBlocks, AffectedEntities, AffectedItems, or QueryResult",
                        args[mode_idx + 1]
                    ),
                );
                return Ok(());
            };
            let prefixes: Vec<String> = if is_block {
                let (Some(bx), Some(by), Some(bz)) = (
                    parse_coord(args[1], sender_x),
                    parse_coord(args[2], sender_y),
                    parse_coord(args[3], sender_z),
                ) else {
                    return Err("Invalid coordinates for /stats block".into());
                };
                let bpos = BlockPos::new(bx.floor() as i32, by.floor() as i32, bz.floor() as i32);
                let block_id = world.get_block_in_dim(exec_dim, bpos) >> 4;
                if !matches!(block_id, 63 | 68 | 137) {
                    return Err(format!(
                        "Block at {}, {}, {} is not a command block or sign",
                        bpos.x, bpos.y, bpos.z
                    ));
                }
                vec![format!("block:{exec_dim}:{}:{}:{}", bpos.x, bpos.y, bpos.z)]
            } else {
                let ents = match resolve_target_entities(
                    args[1],
                    exec_origin,
                    exec_dim,
                    sender_entity,
                    world,
                    players,
                ) {
                    Ok(e) => e,
                    Err(e) => {
                        return Err(e);
                    }
                };
                ents.into_iter()
                    .filter_map(|e| entity_score_entry(e, players))
                    .map(|entry| format!("entity:{entry}"))
                    .collect()
            };
            if mode == "clear" {
                for pref in &prefixes {
                    world.command_stats.remove(&format!("{pref}:{stat_type}"));
                }
                world.last_command_success_count = 1;
                input.reply(players, "Cleared command stat");
            } else if mode == "set" {
                if args.len() < mode_idx + 4 {
                    return Err("Usage: /stats <block <x> <y> <z> | entity <selector>> set <stat> <selector> <objective>".into());
                }
                let target_sel = args[mode_idx + 2];
                let target_obj = args[mode_idx + 3];
                if target_sel.is_empty() || target_obj.is_empty() {
                    return Err("Invalid stat target or objective".into());
                }
                for pref in &prefixes {
                    world.command_stats.insert(
                        format!("{pref}:{stat_type}"),
                        (target_sel.to_string(), target_obj.to_string()),
                    );
                }
                world.last_command_success_count = 1;
                input.reply(players, "Updated command stat");
            } else {
                send_error(
                    conn_id,
                    players,
                    "Usage: /stats <block <x> <y> <z> | entity <selector>> <set|clear> <stat> [selector] [objective]",
                );
            }
        }
        _ => {}
    }
    Ok(())
}
