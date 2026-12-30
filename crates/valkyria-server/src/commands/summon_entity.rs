use std::collections::HashMap;

use valkyria_core::BlockPos;
use valkyria_nbt::combat_and_enchants::DamageSourceKind;
use valkyria_nbt::commands_and_loot::{SelectorKind, TargetSelector};
use valkyria_nbt::{ItemStack, NbtCompound, NbtTag};

use super::nbt_helpers::{apply_mob_nbt, snapshot_entity_nbt};
use super::scoreboard_stats::entity_score_entry;
use super::CommandInput;
use crate::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResolvedEntity {
    Player(u64),
    Mob(i32),
    Item(i32),
    XpOrb(i32),
    Vehicle(i32),
    Projectile(i32),
    PrimedTnt(i32),
    FallingBlock(i32),
    EnderCrystal(i32),
    ArmorStand(i32),
    ItemFrame(i32),
    Painting(i32),
}

pub(super) fn vehicle_entity_type_name(kind: VehicleKind) -> &'static str {
    match kind {
        VehicleKind::Boat => "Boat",
        VehicleKind::Minecart => "MinecartRideable",
        VehicleKind::ChestMinecart => "MinecartChest",
        VehicleKind::FurnaceMinecart => "MinecartFurnace",
        VehicleKind::TntMinecart => "MinecartTNT",
        VehicleKind::HopperMinecart => "MinecartHopper",
        VehicleKind::CommandBlockMinecart => "MinecartCommandBlock",
    }
}

pub(super) fn projectile_entity_type_name(kind: ProjectileKind) -> &'static str {
    match kind {
        ProjectileKind::Arrow => "Arrow",
        ProjectileKind::Snowball => "Snowball",
        ProjectileKind::Egg => "ThrownEgg",
        ProjectileKind::EnderPearl => "ThrownEnderpearl",
        ProjectileKind::SplashPotion => "ThrownPotion",
        ProjectileKind::ExpBottle => "ThrownExpBottle",
        ProjectileKind::EyeOfEnder => "EyeOfEnderSignal",
        ProjectileKind::Fireball => "Fireball",
        ProjectileKind::WitherSkull => "WitherSkull",
        ProjectileKind::Firework => "FireworksRocketEntity",
    }
}

pub(crate) fn resolve_target_entities(
    token: &str,
    origin: (f64, f64, f64),
    exec_dim: i32,
    sender_entity: Option<ResolvedEntity>,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) -> Result<Vec<ResolvedEntity>, String> {
    if !token.starts_with('@') {
        if let Some(p) = players
            .values()
            .find(|p| p.username.eq_ignore_ascii_case(token))
        {
            return Ok(vec![ResolvedEntity::Player(p.conn_id)]);
        }
        return Err(format!("Player '{token}' cannot be found"));
    }

    let sel = TargetSelector::parse(token)
        .map_err(|_| format!("Invalid target selector: {token}"))?;
    let (sx, sy, sz) = origin;
    // `PlayerSelector.func_179664_b` (`PlayerSelector.java:89-93, 448`):
    // integer BlockPos origin; distance predicates (`getDistanceSqToCenter`) measure to `(bx+0.5, by+0.5, bz+0.5)`.
    let origin_bx = sel.x.unwrap_or_else(|| sx.floor() as i32);
    let origin_by = sel.y.unwrap_or_else(|| sy.floor() as i32);
    let origin_bz = sel.z.unwrap_or_else(|| sz.floor() as i32);
    let ox = f64::from(origin_bx) + 0.5;
    let oy = f64::from(origin_by) + 0.5;
    let oz = f64::from(origin_bz) + 0.5;
    // `PlayerSelector.WORLD_BINDING_ARGS` (`PlayerSelector.java:43, 103-112, 451-459`):
    // ONLY `{x, y, z, dx, dy, dz, rm, r}` restrict selection to the command sender's dimension.
    let same_dim_only = sel.r.is_some()
        || sel.rm.is_some()
        || sel.x.is_some()
        || sel.y.is_some()
        || sel.z.is_some()
        || sel.dx.is_some()
        || sel.dy.is_some()
        || sel.dz.is_some();

    let has_volume = sel.dx.is_some() || sel.dy.is_some() || sel.dz.is_some();
    // `PlayerSelector.func_179661_a` (`PlayerSelector.java:421-432, 448`):
    // integer BlockPos origin with half-open `[min, max)` bounds where `max = origin + max(0, d) + 1`.
    let (vol_min_x, vol_max_x, vol_min_y, vol_max_y, vol_min_z, vol_max_z) = if has_volume {
        let bx = sel.x.map(f64::from).unwrap_or_else(|| sx.floor());
        let by = sel.y.map(f64::from).unwrap_or_else(|| sy.floor());
        let bz = sel.z.map(f64::from).unwrap_or_else(|| sz.floor());
        let bdx = f64::from(sel.dx.unwrap_or(0));
        let bdy = f64::from(sel.dy.unwrap_or(0));
        let bdz = f64::from(sel.dz.unwrap_or(0));
        let (min_x, max_x) = if bdx < 0.0 {
            (bx + bdx, bx + 1.0)
        } else {
            (bx, bx + bdx + 1.0)
        };
        let (min_y, max_y) = if bdy < 0.0 {
            (by + bdy, by + 1.0)
        } else {
            (by, by + bdy + 1.0)
        };
        let (min_z, max_z) = if bdz < 0.0 {
            (bz + bdz, bz + 1.0)
        } else {
            (bz, bz + bdz + 1.0)
        };
        (min_x, max_x, min_y, max_y, min_z, max_z)
    } else {
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
    };

    let teams_ref = &world.teams;
    let scores_ref = &world.scores;

    #[allow(clippy::too_many_arguments)]
    let matches_filters = |edim: i32,
                           x: f64,
                           y: f64,
                           z: f64,
                           yaw: f32,
                           pitch: f32,
                           name: &str,
                           etype: &str,
                           is_living: bool,
                           gm: Option<u8>,
                           xp_level: Option<i32>,
                           score_entry: &str|
     -> Option<f64> {
        if same_dim_only && edim != exec_dim {
            return None;
        }
        let dx = x - ox;
        let dy = y - oy;
        let dz = z - oz;
        let dist_sq = dx * dx + dy * dy + dz * dz;
        // `PlayerSelector.func_180698_a` (`PlayerSelector.java:287-297`):
        // negative `r` or `rm` is ignored (`var3 < 0 || dist >= rm*rm`, `var4 < 0 || dist <= r*r`),
        // and distance is truncated `(int)getDistanceSqToCenter(originPos)`.
        let dist_sq_int = dist_sq as i64;
        if let Some(r) = sel.r
            && r >= 0
            && dist_sq_int > i64::from(r) * i64::from(r)
        {
            return None;
        }
        if let Some(rm) = sel.rm
            && rm >= 0
            && dist_sq_int < i64::from(rm) * i64::from(rm)
        {
            return None;
        }
        if has_volume
            && (x < vol_min_x
                || x >= vol_max_x
                || y < vol_min_y
                || y >= vol_max_y
                || z < vol_min_z
                || z >= vol_max_z)
        {
            return None;
        }
        if let Some(m) = sel.m
            && m >= 0
        {
            if sel.m_negated {
                if gm.is_some_and(|g| i32::from(g) == m) {
                    return None;
                }
            } else if !gm.is_some_and(|g| i32::from(g) == m) {
                return None;
            }
        }
        // `PlayerSelector.getRotationsPredicates` (`PlayerSelector.java:303-328, 434-445`):
        // Both `rym`/`ry` (yaw) and `rxm`/`rx` (pitch) wrap via `func_179650_a` (`rem_euclid(360)`),
        // defaulting `min=0`, `max=359`, comparing `(int)Math.floor(angle)` with wrap-around `lo > hi`.
        if sel.rym.is_some() || sel.ry.is_some() {
            let lo = sel.rym.unwrap_or(0).rem_euclid(360);
            let hi = sel.ry.unwrap_or(359).rem_euclid(360);
            let y_norm = (yaw.floor() as i32).rem_euclid(360);
            let ok = if lo > hi {
                y_norm >= lo || y_norm <= hi
            } else {
                y_norm >= lo && y_norm <= hi
            };
            if !ok {
                return None;
            }
        }
        if sel.rxm.is_some() || sel.rx.is_some() {
            let lo = sel.rxm.unwrap_or(0).rem_euclid(360);
            let hi = sel.rx.unwrap_or(359).rem_euclid(360);
            let p_norm = (pitch.floor() as i32).rem_euclid(360);
            let ok = if lo > hi {
                p_norm >= lo || p_norm <= hi
            } else {
                p_norm >= lo && p_norm <= hi
            };
            if !ok {
                return None;
            }
        }
        // XP level min/max (`l` max, `lm` min)
        if sel.l.is_some() || sel.lm.is_some() {
            let lvl = xp_level?;
            if let Some(max_l) = sel.l
                && lvl > max_l
            {
                return None;
            }
            if let Some(min_l) = sel.lm
                && lvl < min_l
            {
                return None;
            }
        }
        // Team filter (`team=foo`, `team=!foo`, `team=`, `team=!`): `PlayerSelector.java:206`
        // only matches living entities (`EntityLivingBase`).
        if let Some(ref want_team) = sel.team {
            if !is_living {
                return None;
            }
            let ent_team = teams_ref
                .iter()
                .find(|(_, t)| t.members.contains(score_entry))
                .map(|(k, _)| k.as_str());
            if want_team.is_empty() {
                if sel.team_negated {
                    if ent_team.is_none() {
                        return None;
                    }
                } else if ent_team.is_some() {
                    return None;
                }
            } else {
                let on_want = ent_team == Some(want_team.as_str());
                if sel.team_negated == on_want {
                    return None;
                }
            }
        }
        // Scoreboard filters (`score_<objective>` max and `score_<objective>_min` min;
        // `PlayerSelector.java:232`: only strip `_min` when `score_key.len() > 4`).
        for (score_key, bound) in &sel.scores {
            let (obj, is_min) = if score_key.len() > 4
                && let Some(base) = score_key.strip_suffix("_min")
            {
                (base, true)
            } else {
                (score_key.as_str(), false)
            };
            let Some(&val) = scores_ref.get(&(score_entry.to_string(), obj.to_string())) else {
                return None;
            };
            if is_min {
                if val < *bound {
                    return None;
                }
            } else if val > *bound {
                return None;
            }
        }
        // `PlayerSelector.java:277`: `name=` filter is case-sensitive exact equality.
        if let Some(ref want_name) = sel.name {
            let eq = name == want_name;
            if sel.name_negated == eq {
                return None;
            }
        }
        // `PlayerSelector.java:135-151`: `type=` filter ONLY applies to `@e` and `@r`.
        if let Some(ref want_type) = sel.entity_type
            && matches!(sel.kind, SelectorKind::AllEntities | SelectorKind::RandomPlayer)
        {
            let clean_want = want_type.strip_prefix("minecraft:").unwrap_or(want_type);
            let eq = etype.eq_ignore_ascii_case(clean_want);
            if sel.entity_type_negated == eq {
                return None;
            }
        }
        Some(dist_sq)
    };

    let include_non_players =
        sel.kind == SelectorKind::AllEntities || (sel.kind == SelectorKind::RandomPlayer && sel.entity_type.is_some());

    let mut candidates: Vec<(f64, ResolvedEntity)> = Vec::new();
    for p in players.values() {
        // Vanilla `PlayerSelector`: `@p`, `@r`, `@e` exclude dead players; only `@a` includes dead players.
        if p.is_dead && sel.kind != SelectorKind::AllPlayers {
            continue;
        }
        if let Some(d2) = matches_filters(
            p.dimension,
            p.x,
            p.y,
            p.z,
            p.yaw,
            p.pitch,
            &p.username,
            "Player",
            true,
            Some(p.gamemode),
            Some(p.xp_level),
            &p.username,
        ) {
            candidates.push((d2, ResolvedEntity::Player(p.conn_id)));
        }
    }
    if include_non_players {
        // Preserve collection order for equal distances and seeded random selectors.
        // Only mobs and armor stands participate in living-entity team filters.
        let mut consider = |target: ResolvedEntity,
                            dimension: i32,
                            [x, y, z]: [f64; 3],
                            [yaw, pitch]: [f32; 2],
                            kind: &str,
                            custom_name: Option<&str>| {
            let living = matches!(target, ResolvedEntity::Mob(_) | ResolvedEntity::ArmorStand(_));
            let Some(score) = entity_score_entry(target, players) else { return };
            if let Some(distance) = matches_filters(
                dimension, x, y, z, yaw, pitch, custom_name.unwrap_or(kind), kind,
                living, None, None, &score,
            ) {
                candidates.push((distance, target));
            }
        };
        for m in &world.mobs {
            consider(
                ResolvedEntity::Mob(m.entity_id), m.dimension,
                [m.x, m.y, m.z], [m.yaw, m.pitch],
                mob_spec(m.mob_type).map(|spec| spec.name).unwrap_or("Mob"), m.custom_name.as_deref(),
            );
        }
        for it in &world.dropped_items {
            consider(
                ResolvedEntity::Item(it.entity_id), it.dimension,
                [it.x, it.y, it.z], [0.0, 0.0],
                "Item", None,
            );
        }
        for orb in &world.xp_orbs {
            consider(
                ResolvedEntity::XpOrb(orb.entity_id), orb.dimension,
                [orb.x, orb.y, orb.z], [0.0, 0.0],
                "XPOrb", None,
            );
        }
        for v in &world.vehicles {
            consider(
                ResolvedEntity::Vehicle(v.entity_id), v.dimension,
                [v.x, v.y, v.z], [v.yaw, 0.0],
                vehicle_entity_type_name(v.kind), None,
            );
        }
        for pr in &world.projectiles {
            consider(
                ResolvedEntity::Projectile(pr.entity_id), pr.dimension,
                [pr.x, pr.y, pr.z], [pr.yaw, pr.pitch],
                projectile_entity_type_name(pr.kind), None,
            );
        }
        for tnt in &world.primed_tnts {
            consider(
                ResolvedEntity::PrimedTnt(tnt.entity_id), tnt.dimension,
                [tnt.x, tnt.y, tnt.z], [0.0, 0.0],
                "PrimedTnt", None,
            );
        }
        for fb in &world.falling_blocks {
            consider(
                ResolvedEntity::FallingBlock(fb.entity_id), fb.dimension,
                [fb.x, fb.y, fb.z], [0.0, 0.0],
                "FallingSand", None,
            );
        }
        for ec in &world.ender_crystals {
            consider(
                ResolvedEntity::EnderCrystal(ec.entity_id), ec.dimension,
                [ec.x, ec.y, ec.z], [0.0, 0.0],
                "EnderCrystal", None,
            );
        }
        for ast in &world.armor_stands {
            consider(
                ResolvedEntity::ArmorStand(ast.entity_id), ast.dimension,
                [ast.x, ast.y, ast.z], [ast.yaw, 0.0],
                "ArmorStand", None,
            );
        }
        for frame in &world.item_frames {
            consider(
                ResolvedEntity::ItemFrame(frame.entity_id), frame.dimension,
                frame.center_pos(), [f32::from(frame.facing & 3) * 90.0, 0.0],
                "ItemFrame", None,
            );
        }
        for painting in &world.paintings {
            consider(
                ResolvedEntity::Painting(painting.entity_id), painting.dimension,
                painting.center_pos(), [f32::from(painting.facing & 3) * 90.0, 0.0],
                "Painting", None,
            );
        }
    }

    if candidates.is_empty() {
        return Err(format!("No targets matched selector '{token}'"));
    }

    let limit = sel.c.unwrap_or(match sel.kind {
        SelectorKind::NearestPlayer | SelectorKind::RandomPlayer => 1,
        SelectorKind::AllPlayers | SelectorKind::AllEntities => 0,
    });

    match sel.kind {
        SelectorKind::RandomPlayer => {
            // Deterministic Fisher-Yates shuffle using world.rng
            for i in (1..candidates.len()).rev() {
                let j = world.rng.next_int((i + 1) as u32) as usize;
                candidates.swap(i, j);
            }
        }
        _ => {
            candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
            if limit < 0 {
                candidates.reverse();
            }
        }
    }

    // `PlayerSelector.java:405-408`: when `c == 1` and selector is not `@r`,
    // if the command sender entity itself matches all filters, prioritize/return the sender.
    if limit == 1
        && sel.kind != SelectorKind::RandomPlayer
        && let Some(se) = sender_entity
        && candidates.iter().any(|(_, e)| *e == se)
    {
        return Ok(vec![se]);
    }

    let take_n = if limit == 0 {
        candidates.len()
    } else {
        (limit.unsigned_abs() as usize).min(candidates.len())
    };
    Ok(candidates.into_iter().take(take_n).map(|(_, e)| e).collect())
}

pub(crate) fn resolve_target_players(
    token: &str,
    origin: (f64, f64, f64),
    exec_dim: i32,
    sender_entity: Option<ResolvedEntity>,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) -> Result<Vec<u64>, String> {
    let player_sender = sender_entity.filter(|e| matches!(e, ResolvedEntity::Player(_)));
    let all = resolve_target_entities(token, origin, exec_dim, player_sender, world, players)?;
    let out: Vec<u64> = all
        .into_iter()
        .filter_map(|e| match e {
            ResolvedEntity::Player(cid) => Some(cid),
            _ => None,
        })
        .collect();
    if out.is_empty() {
        Err(format!("No players matched target '{token}'"))
    } else {
        Ok(out)
    }
}


/// Normalize vanilla 1.8.9 `/tp` pitch & yaw (`CommandTeleport.java:101-116`):
/// wraps angles into `[-180, 180)`, and if `|pitch| > 90` flips pitch & adds 180° to yaw.
fn normalize_tp_angles(yaw: f32, pitch: f32) -> (f32, f32) {
    let wrap180 = |a: f32| -> f32 {
        let mut r = a % 360.0;
        if r >= 180.0 {
            r -= 360.0;
        }
        if r < -180.0 {
            r += 360.0;
        }
        r
    };
    let mut y = wrap180(yaw);
    let mut p = wrap180(pitch);
    if p > 90.0 || p < -90.0 {
        p = wrap180(180.0 - p);
        y = wrap180(y + 180.0);
    }
    (y, p)
}

/// Get `(dim, x, y, z, yaw, pitch)` for any `ResolvedEntity` (used by `/tp [target] <dest>`).
fn entity_pose_and_dim(
    ent: ResolvedEntity,
    world: &ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) -> Option<(i32, f64, f64, f64, f32, f32)> {
    match ent {
        ResolvedEntity::Player(cid) => players
            .get(&cid)
            .map(|p| (p.dimension, p.x, p.y, p.z, p.yaw, p.pitch)),
        ResolvedEntity::Mob(eid) => world
            .mobs
            .iter()
            .find(|m| m.entity_id == eid)
            .map(|m| (m.dimension, m.x, m.y, m.z, m.yaw, m.pitch)),
        ResolvedEntity::Item(eid) => world
            .dropped_items
            .iter()
            .find(|i| i.entity_id == eid)
            .map(|i| (i.dimension, i.x, i.y, i.z, 0.0, 0.0)),
        ResolvedEntity::XpOrb(eid) => world
            .xp_orbs
            .iter()
            .find(|o| o.entity_id == eid)
            .map(|o| (o.dimension, o.x, o.y, o.z, 0.0, 0.0)),
        ResolvedEntity::Vehicle(eid) => world
            .vehicles
            .iter()
            .find(|v| v.entity_id == eid)
            .map(|v| (v.dimension, v.x, v.y, v.z, v.yaw, 0.0)),
        ResolvedEntity::Projectile(eid) => world
            .projectiles
            .iter()
            .find(|p| p.entity_id == eid)
            .map(|p| (p.dimension, p.x, p.y, p.z, p.yaw, p.pitch)),
        ResolvedEntity::PrimedTnt(eid) => world
            .primed_tnts
            .iter()
            .find(|t| t.entity_id == eid)
            .map(|t| (t.dimension, t.x, t.y, t.z, 0.0, 0.0)),
        ResolvedEntity::FallingBlock(eid) => world
            .falling_blocks
            .iter()
            .find(|f| f.entity_id == eid)
            .map(|f| (f.dimension, f.x, f.y, f.z, 0.0, 0.0)),
        ResolvedEntity::EnderCrystal(eid) => world
            .ender_crystals
            .iter()
            .find(|c| c.entity_id == eid)
            .map(|c| (c.dimension, c.x, c.y, c.z, 0.0, 0.0)),
        ResolvedEntity::ArmorStand(eid) => world
            .armor_stands
            .iter()
            .find(|a| a.entity_id == eid)
            .map(|a| (a.dimension, a.x, a.y, a.z, a.yaw, 0.0)),
        ResolvedEntity::ItemFrame(eid) => world
            .item_frames
            .iter()
            .find(|f| f.entity_id == eid)
            .map(|f| {
                let c = f.center_pos();
                (f.dimension, c[0], c[1], c[2], f32::from(f.facing & 3) * 90.0, 0.0)
            }),
        ResolvedEntity::Painting(eid) => world
            .paintings
            .iter()
            .find(|p| p.entity_id == eid)
            .map(|p| {
                let c = p.center_pos();
                (p.dimension, c[0], c[1], c[2], f32::from(p.facing & 3) * 90.0, 0.0)
            }),
    }
}


/// Spawn a single entity by vanilla 1.8.9 name + optional SNBT compound (`CommandSummon.java`),
/// returning its spawned `entity_id` (used recursively for `"Riding"` chains too!).
#[allow(clippy::too_many_arguments)]
fn summon_single_entity(
    entity_name: &str,
    exec_dim: i32,
    sx: f64,
    sy: f64,
    sz: f64,
    parsed_nbt: Option<&NbtCompound>,
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
    next_entity_id: &mut i32,
) -> Option<i32> {
    let clean = entity_name
        .strip_prefix("minecraft:")
        .unwrap_or(entity_name)
        .to_ascii_lowercase();

    let spawned_entity_id = if clean == "primedtnt" || clean == "tnt" {
        let fuse = parsed_nbt
            .and_then(|t| nbt_get_number(t, "Fuse"))
            .map(|v| (v as i16).max(0))
            .unwrap_or(80);
        let block_pos = BlockPos::new(sx.floor() as i32, sy.floor() as i32, sz.floor() as i32);
        let before_len = world.primed_tnts.len();
        spawn_primed_tnt_in_dim(exec_dim, block_pos, fuse, world, players, next_entity_id);
        world
            .primed_tnts
            .get(before_len)
            .map(|t| t.entity_id)
            .unwrap_or(*next_entity_id - 1)
    } else if matches!(
        clean.as_str(),
        "minecartrideable"
            | "minecart"
            | "minecartchest"
            | "minecartfurnace"
            | "minecarttnt"
            | "minecarthopper"
            | "minecartcommandblock"
            | "boat"
    ) {
        let vkind = match clean.as_str() {
            "minecartchest" => VehicleKind::ChestMinecart,
            "minecartfurnace" => VehicleKind::FurnaceMinecart,
            "minecarttnt" => VehicleKind::TntMinecart,
            "minecarthopper" => VehicleKind::HopperMinecart,
            "minecartcommandblock" => VehicleKind::CommandBlockMinecart,
            "boat" => VehicleKind::Boat,
            _ => VehicleKind::Minecart,
        };
        let before_len = world.vehicles.len();
        spawn_server_vehicle(
            vkind,
            exec_dim,
            sx,
            sy,
            sz,
            0.0,
            world,
            players,
            next_entity_id,
        );
        world
            .vehicles
            .get(before_len)
            .map(|v| v.entity_id)
            .unwrap_or(*next_entity_id - 1)
    } else if clean == "lightningbolt" || clean == "lightning_bolt" {
        spawn_lightning_bolt_in_dim(exec_dim, sx, sy, sz, world, players, next_entity_id);
        *next_entity_id - 1
    } else if clean == "endercrystal" || clean == "ender_crystal" {
        let ceid = *next_entity_id;
        *next_entity_id += 1;
        world.ender_crystals.push(EnderCrystal {
            entity_id: ceid,
            dimension: exec_dim,
            x: sx,
            y: sy,
            z: sz,
        });
        broadcast_dim(
            players,
            exec_dim,
            &pkt_spawn_object(ceid, 51, sx, sy, sz, 0.0, 0.0, 0, 0.0, 0.0, 0.0),
        );
        ceid
    } else if clean == "armorstand" || clean == "armor_stand" {
        let aeid = *next_entity_id;
        *next_entity_id += 1;
        let yaw = parsed_nbt
            .and_then(|t| t.get_list("Rotation"))
            .and_then(|l| l.first())
            .and_then(nbt_tag_as_f64)
            .map(|v| v as f32)
            .unwrap_or(0.0);
        let mut stand = ServerArmorStand::new(aeid, exec_dim, sx, sy, sz, yaw);
        if let Some(tag) = parsed_nbt {
            if let Some(v) = nbt_get_bool(tag, "Small") {
                stand.small = v;
            }
            if let Some(v) = nbt_get_bool(tag, "ShowArms") {
                stand.show_arms = v;
            }
            if let Some(v) = nbt_get_bool(tag, "NoBasePlate") {
                stand.no_base_plate = v;
            }
            if let Some(v) = nbt_get_bool(tag, "Marker") {
                stand.marker = v;
            }
            if let Some(v) = nbt_get_bool(tag, "Invisible") {
                stand.invisible = v;
            }
            if let Some(v) = nbt_get_bool(tag, "NoGravity") {
                stand.no_gravity = v;
            }
            if let Some(v) = nbt_get_number(tag, "DisabledSlots") {
                stand.disabled_slots = v as i32;
            }
            if let Some(eq_list) = tag.get_list("Equipment") {
                for (i, item_tag) in eq_list.iter().take(5).enumerate() {
                    if let NbtTag::Compound(ic) = item_tag {
                        stand.equipment[i] = parse_item_stack_from_nbt(ic);
                    }
                }
            }
            if let Some(pose) = tag.get_compound("Pose") {
                let read_vec3 = |k: &str| -> Option<[f32; 3]> {
                    let l = pose.get_list(k)?;
                    if l.len() >= 3 {
                        Some([
                            nbt_tag_as_f64(&l[0])? as f32,
                            nbt_tag_as_f64(&l[1])? as f32,
                            nbt_tag_as_f64(&l[2])? as f32,
                        ])
                    } else {
                        None
                    }
                };
                if let Some(p) = read_vec3("Head") {
                    stand.head_pose = p;
                }
                if let Some(p) = read_vec3("Body") {
                    stand.body_pose = p;
                }
                if let Some(p) = read_vec3("LeftArm") {
                    stand.left_arm_pose = p;
                }
                if let Some(p) = read_vec3("RightArm") {
                    stand.right_arm_pose = p;
                }
                if let Some(p) = read_vec3("LeftLeg") {
                    stand.left_leg_pose = p;
                }
                if let Some(p) = read_vec3("RightLeg") {
                    stand.right_leg_pose = p;
                }
            }
        }
        broadcast_dim(
            players,
            exec_dim,
            &pkt_spawn_object(aeid, 78, sx, sy, sz, 0.0, yaw, 0, 0.0, 0.0, 0.0),
        );
        broadcast_dim(players, exec_dim, &pkt_entity_metadata_armor_stand(&stand));
        for (slot_i, eq) in stand.equipment.iter().enumerate() {
            if eq.is_some() {
                broadcast_dim(
                    players,
                    exec_dim,
                    &pkt_entity_equipment(aeid, slot_i as i16, eq.as_ref()),
                );
            }
        }
        world.armor_stands.push(stand);
        aeid
    } else if clean == "fallingsand" || clean == "falling_block" {
        let feid = *next_entity_id;
        *next_entity_id += 1;
        let block_id = parsed_nbt
            .and_then(|t| {
                t.get_string("Block")
                    .and_then(parse_block_id)
                    .or_else(|| nbt_get_number(t, "TileID").map(|v| v as u16))
            })
            .unwrap_or(12);
        let meta = parsed_nbt
            .and_then(|t| nbt_get_number(t, "Data"))
            .map(|v| (v as u8) & 0x0F)
            .unwrap_or(0);
        let fall_time = parsed_nbt
            .and_then(|t| nbt_get_number(t, "Time"))
            .map(|v| v.max(0.0) as u16)
            .unwrap_or(1);
        world.falling_blocks.push(ActiveFallingBlock {
            entity_id: feid,
            dimension: exec_dim,
            block_id,
            meta,
            x: sx,
            y: sy,
            z: sz,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            fall_distance: 0.0,
            fall_time,
        });
        let data = i32::from(block_id) | (i32::from(meta) << 12);
        broadcast_dim(
            players,
            exec_dim,
            &pkt_spawn_object(feid, 70, sx, sy, sz, 0.0, 0.0, data, 0.0, 0.0, 0.0),
        );
        feid
    } else if clean == "itemframe" || clean == "item_frame" {
        let hanging_pos = BlockPos::new(
            parsed_nbt
                .and_then(|t| nbt_get_number(t, "TileX"))
                .map(|v| v as i32)
                .unwrap_or_else(|| sx.floor() as i32),
            parsed_nbt
                .and_then(|t| nbt_get_number(t, "TileY"))
                .map(|v| v as i32)
                .unwrap_or_else(|| sy.floor() as i32),
            parsed_nbt
                .and_then(|t| nbt_get_number(t, "TileZ"))
                .map(|v| v as i32)
                .unwrap_or_else(|| sz.floor() as i32),
        );
        let facing = parsed_nbt
            .and_then(|t| nbt_get_number(t, "Facing").or_else(|| nbt_get_number(t, "Dir")))
            .map(|v| (v as i32 & 3) as u8)
            .unwrap_or(0);
        let item = parsed_nbt
            .and_then(|t| t.get_compound("Item"))
            .and_then(parse_item_stack_from_nbt);
        let rotation = parsed_nbt
            .and_then(|t| nbt_get_number(t, "ItemRotation"))
            .map(|v| (v as i32).rem_euclid(8) as u8)
            .unwrap_or(0);
        let item_drop_chance = parsed_nbt
            .and_then(|t| nbt_get_number(t, "ItemDropChance"))
            .map(|v| v as f32)
            .unwrap_or(1.0);
        let feid = *next_entity_id;
        *next_entity_id += 1;
        world.item_frames.push(ServerItemFrame {
            entity_id: feid,
            dimension: exec_dim,
            hanging_pos,
            facing,
            item: item.clone(),
            rotation,
            item_drop_chance,
            check_ticks: 0,
        });
        world
            .dirty_chunks
            .insert((exec_dim as i8, hanging_pos.x >> 4, hanging_pos.z >> 4));
        broadcast_dim(
            players,
            exec_dim,
            &pkt_spawn_object(
                feid,
                71,
                f64::from(hanging_pos.x),
                f64::from(hanging_pos.y),
                f64::from(hanging_pos.z),
                0.0,
                f32::from(facing & 3) * 90.0,
                i32::from(facing & 3),
                0.0,
                0.0,
                0.0,
            ),
        );
        broadcast_dim(
            players,
            exec_dim,
            &pkt_entity_metadata_item_frame(feid, item.as_ref(), rotation),
        );
        update_comparators_around_in_dim(exec_dim, hanging_pos, world, players);
        feid
    } else if clean == "painting" {
        let hanging_pos = BlockPos::new(
            parsed_nbt
                .and_then(|t| nbt_get_number(t, "TileX"))
                .map(|v| v as i32)
                .unwrap_or_else(|| sx.floor() as i32),
            parsed_nbt
                .and_then(|t| nbt_get_number(t, "TileY"))
                .map(|v| v as i32)
                .unwrap_or_else(|| sy.floor() as i32),
            parsed_nbt
                .and_then(|t| nbt_get_number(t, "TileZ"))
                .map(|v| v as i32)
                .unwrap_or_else(|| sz.floor() as i32),
        );
        let facing = parsed_nbt
            .and_then(|t| nbt_get_number(t, "Facing").or_else(|| nbt_get_number(t, "Dir")))
            .map(|v| (v as i32 & 3) as u8)
            .unwrap_or(0);
        let raw_motive = parsed_nbt
            .and_then(|t| t.get_string("Motive"))
            .unwrap_or("Kebab");
        let motive = if VANILLA_PAINTING_MOTIVES.contains(&raw_motive) {
            raw_motive.to_string()
        } else {
            "Kebab".to_string()
        };
        let peid = *next_entity_id;
        *next_entity_id += 1;
        world.paintings.push(ServerPainting {
            entity_id: peid,
            dimension: exec_dim,
            hanging_pos,
            facing,
            motive: motive.clone(),
            check_ticks: 0,
        });
        world
            .dirty_chunks
            .insert((exec_dim as i8, hanging_pos.x >> 4, hanging_pos.z >> 4));
        broadcast_dim(
            players,
            exec_dim,
            &pkt_spawn_painting(peid, &motive, hanging_pos, facing),
        );
        peid
    } else if clean == "xporb" || clean == "xp_orb" {
        let val = parsed_nbt
            .and_then(|t| nbt_get_number(t, "Value"))
            .map(|v| (v as i16).max(1))
            .unwrap_or(10);
        let before_len = world.xp_orbs.len();
        spawn_xp_orb_in_dim(exec_dim, sx, sy, sz, val, world, players, next_entity_id);
        world
            .xp_orbs
            .get(before_len)
            .map(|o| o.entity_id)
            .unwrap_or(*next_entity_id - 1)
    } else if clean == "item" {
        let stack = parsed_nbt
            .and_then(|t| t.get_compound("Item"))
            .and_then(parse_item_stack_from_nbt)
            .unwrap_or_else(|| ItemStack::new(1, 1, 0));
        let delay = parsed_nbt
            .and_then(|t| nbt_get_number(t, "PickupDelay"))
            .map(|v| v.max(0.0) as u16)
            .unwrap_or(10);
        let before_len = world.dropped_items.len();
        DropSite::at(exec_dim, [sx, sy, sz]).with_delay(delay)
            .scatter(stack, world, players, next_entity_id);
        world
            .dropped_items
            .get(before_len)
            .map(|i| i.entity_id)
            .unwrap_or(*next_entity_id - 1)
    } else if let Some(mob_type) = parse_mob_type_name(entity_name) {
        // A tagged summon must not publish the random pre-NBT appearance.
        // Reuse the same metadata snapshot as a later join.
        let silent = HashMap::new();
        let meid = if parsed_nbt.is_some() && mob_type != 100 {
            spawn_server_mob_in_dim_plain(mob_type, exec_dim, sx, sy, sz, world, &silent, next_entity_id)?
        } else {
            let recipients = if parsed_nbt.is_some() { &silent } else { &*players };
            spawn_server_mob_in_dim(mob_type, exec_dim, sx, sy, sz, world, recipients, next_entity_id)?
        };
        if let Some(tag) = parsed_nbt
            && let Some(index) = world.mobs.iter().position(|m| m.entity_id == meid)
        {
            apply_mob_nbt(&mut world.mobs[index], world.mob_extra.entry(meid).or_default(), tag, &silent);
            announce_mob(players, &world.mobs[index], world);
        }
        meid
    } else {
        return None;
    };

    // `CommandSummon.java:94-103`: recursively spawn `"Riding"` mount chain and attach via `S1B`.
    if let Some(tag) = parsed_nbt {
        let mut current_rider_entity_id = spawned_entity_id;
        let mut cur_tag = tag;
        let mut depth = 0usize;
        while depth < 16 {
            let Some(riding_tag) = cur_tag.get_compound("Riding") else {
                break;
            };
            let Some(mount_id) = riding_tag.get_string("id") else {
                break;
            };
            let Some(mount_eid) = summon_single_entity(
                mount_id,
                exec_dim,
                sx,
                sy,
                sz,
                Some(riding_tag),
                world,
                players,
                next_entity_id,
            ) else {
                break;
            };
            // Attach rider onto mount (`S1B` leash=false) and wire vehicle rider if applicable.
            if let Some(v) = world.vehicles.iter_mut().find(|v| v.entity_id == mount_eid) {
                v.rider_mob_id = Some(current_rider_entity_id);
            }
            broadcast_dim(
                players,
                exec_dim,
                &pkt_entity_attach(current_rider_entity_id, mount_eid, false),
            );
            current_rider_entity_id = mount_eid;
            cur_tag = riding_tag;
            depth += 1;
        }
    }

    Some(spawned_entity_id)
}

pub(crate) fn entity_position(
    ent: ResolvedEntity,
    world: &ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) -> Option<(f64, f64, f64)> {
    entity_pose_and_dim(ent, world, players).map(|(_, x, y, z, _, _)| (x, y, z))
}

pub(super) fn handle_entity_command(
    input: CommandInput<'_>,
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
    next_entity_id: &mut i32,
) -> Result<(), String> {
    let CommandInput { conn_id, sender_entity, cmd, args, exec_origin, exec_dim, .. } = input;
    let (sender_x, sender_y, sender_z) = exec_origin;
    match cmd {
        "tp" => {
            input.require_cheats(world)?;
            match args.len() {
                // `/tp <destPlayer>`
                1 => {
                    let dest = resolve_target_entities(args[0], exec_origin, exec_dim, sender_entity, world, players)?;
                    let Some((ddim, tx, ty, tz, dyaw, dpitch)) =
                        entity_pose_and_dim(dest[0], world, players)
                    else {
                        return Err("Destination entity not found".into());
                    };
                    let sender_dim = players
                        .get(&conn_id)
                        .map(|p| p.dimension)
                        .unwrap_or(exec_dim);
                    if ddim != sender_dim {
                        return Err("Unable to teleport because the players are not in the same dimension".into());
                    }
                    let (nyaw, npitch) = normalize_tp_angles(dyaw, dpitch);
                    if let Some(uname) = teleport_player_to(
                        conn_id,
                        tx,
                        ty,
                        tz,
                        Some(nyaw),
                        Some(npitch),
                        world,
                        players,
                    ) {
                        world.last_command_success_count = 1;
                        input.reply(players, &format!("Teleported {uname} to {tx:.2}, {ty:.2}, {tz:.2}"));
                    }
                }
                // `/tp <target> <dest>`
                2 => {
                    let targets = resolve_target_entities(args[0], exec_origin, exec_dim, sender_entity, world, players)?;
                    let dest = resolve_target_entities(args[1], exec_origin, exec_dim, sender_entity, world, players)?;
                    let Some((ddim, tx, ty, tz, dyaw, dpitch)) =
                        entity_pose_and_dim(dest[0], world, players)
                    else {
                        return Err("Destination entity not found".into());
                    };
                    let (nyaw, npitch) = normalize_tp_angles(dyaw, dpitch);
                    let mut count = 0usize;
                    let mut skipped_dim = false;
                    for ent in targets {
                        match ent {
                            ResolvedEntity::Player(tcid) => {
                                if players.get(&tcid).is_some_and(|p| p.dimension != ddim) {
                                    skipped_dim = true;
                                    continue;
                                }
                                if teleport_player_to(
                                    tcid,
                                    tx,
                                    ty,
                                    tz,
                                    Some(nyaw),
                                    Some(npitch),
                                    world,
                                    players,
                                )
                                .is_some()
                                {
                                    count += 1;
                                }
                            }
                            ResolvedEntity::Mob(meid) => {
                                if let Some(m) = world.mobs.iter_mut().find(|m| m.entity_id == meid)
                                {
                                    if m.dimension != ddim {
                                        skipped_dim = true;
                                        continue;
                                    }
                                    m.x = tx;
                                    m.y = ty;
                                    m.z = tz;
                                    m.yaw = nyaw;
                                    m.head_yaw = nyaw;
                                    m.pitch = npitch;
                                    broadcast_dim(
                                        players,
                                        m.dimension,
                                        &pkt_entity_teleport(
                                            m.entity_id,
                                            m.x,
                                            m.y,
                                            m.z,
                                            m.yaw,
                                            m.pitch,
                                            false,
                                        ),
                                    );
                                    count += 1;
                                }
                            }
                            ResolvedEntity::Vehicle(veid) => {
                                if let Some(v) = world.vehicles.iter_mut().find(|v| v.entity_id == veid) {
                                    if v.dimension != ddim {
                                        skipped_dim = true;
                                        continue;
                                    }
                                    v.x = tx;
                                    v.y = ty;
                                    v.z = tz;
                                    v.yaw = nyaw;
                                    broadcast_dim(
                                        players,
                                        v.dimension,
                                        &pkt_entity_teleport(v.entity_id, v.x, v.y, v.z, v.yaw, 0.0, false),
                                    );
                                    count += 1;
                                }
                            }
                            ResolvedEntity::ArmorStand(aeid) => {
                                if let Some(a) = world.armor_stands.iter_mut().find(|a| a.entity_id == aeid) {
                                    if a.dimension != ddim {
                                        skipped_dim = true;
                                        continue;
                                    }
                                    a.x = tx;
                                    a.y = ty;
                                    a.z = tz;
                                    a.yaw = nyaw;
                                    broadcast_dim(
                                        players,
                                        a.dimension,
                                        &pkt_entity_teleport(a.entity_id, a.x, a.y, a.z, a.yaw, 0.0, false),
                                    );
                                    count += 1;
                                }
                            }
                            _ => {}
                        }
                    }
                    if count == 0 && skipped_dim {
                        return Err("Unable to teleport because the players are not in the same dimension".into());
                    }
                    world.last_command_success_count = count as i32;
                    input.reply(players, &format!("Teleported {count} entity(s) to {tx:.2}, {ty:.2}, {tz:.2}"));
                }
                // `/tp <x> <y> <z>` or `/tp <target> <x> <y> <z>` or `/tp <x> <y> <z> <yaw> <pitch>` or `/tp <target> <x> <y> <z> <yaw> <pitch>`
                3 | 4 | 5 | 6 => {
                    let has_target = args.len() == 4 || args.len() == 6;
                    let (targets, coord_args) = if has_target {
                        match resolve_target_entities(args[0], exec_origin, exec_dim, sender_entity, world, players) {
                            Ok(t) => (t, &args[1..]),
                            Err(e) => {
                                return Err(e);
                            }
                        }
                    } else {
                        (vec![ResolvedEntity::Player(conn_id)], args)
                    };
                    // Validate coordinate syntax up front (`CommandTeleport.java`), then resolve `~` per target entity.
                    let parse_rel_angle = |tok: &str, base: f32| -> Option<f32> {
                        if let Some(rest) = tok.strip_prefix('~') {
                            if rest.is_empty() {
                                Some(base)
                            } else {
                                rest.parse::<f32>().ok().map(|d| base + d)
                            }
                        } else {
                            tok.parse::<f32>().ok()
                        }
                    };
                    if parse_tp_coord(coord_args[0], sender_x, true).is_none()
                        || parse_tp_coord(coord_args[1], sender_y, false).is_none()
                        || parse_tp_coord(coord_args[2], sender_z, true).is_none()
                    {
                        return Err("Invalid coordinates for /tp".into());
                    }

                    for ent in targets {
                        match ent {
                            ResolvedEntity::Player(tcid) => {
                                let Some((bx, by, bz, byaw, bpitch)) = players
                                    .get(&tcid)
                                    .map(|p| (p.x, p.y, p.z, p.yaw, p.pitch))
                                else {
                                    continue;
                                };
                                let (Some(tx), Some(ty), Some(tz)) = (
                                    parse_tp_coord(coord_args[0], bx, true),
                                    parse_tp_coord(coord_args[1], by, false),
                                    parse_tp_coord(coord_args[2], bz, true),
                                ) else {
                                    continue;
                                };
                                let raw_yaw = coord_args
                                    .get(3)
                                    .and_then(|s| parse_rel_angle(s, byaw))
                                    .unwrap_or(byaw);
                                let raw_pitch = coord_args
                                    .get(4)
                                    .and_then(|s| parse_rel_angle(s, bpitch))
                                    .unwrap_or(bpitch);
                                let (nyaw, npitch) = normalize_tp_angles(raw_yaw, raw_pitch);
                                let yaw_opt = coord_args.get(3).map(|_| nyaw);
                                let pitch_opt = coord_args.get(4).map(|_| npitch);
                                if let Some(uname) = teleport_player_to(
                                    tcid, tx, ty, tz, yaw_opt, pitch_opt, world, players,
                                ) {
                                    world.last_command_success_count += 1;
                                    input.reply(players, &format!(
                                        "Teleported {uname} to {tx:.2}, {ty:.2}, {tz:.2}"
                                    ));
                                }
                            }
                            ResolvedEntity::Mob(meid) => {
                                if let Some(m) = world.mobs.iter_mut().find(|m| m.entity_id == meid)
                                {
                                    let (Some(tx), Some(ty), Some(tz)) = (
                                        parse_tp_coord(coord_args[0], m.x, true),
                                        parse_tp_coord(coord_args[1], m.y, false),
                                        parse_tp_coord(coord_args[2], m.z, true),
                                    ) else {
                                        continue;
                                    };
                                    m.x = tx;
                                    m.y = ty;
                                    m.z = tz;
                                    if coord_args.get(3).is_some() || coord_args.get(4).is_some() {
                                        let ry = coord_args
                                            .get(3)
                                            .and_then(|s| parse_rel_angle(s, m.yaw))
                                            .unwrap_or(m.yaw);
                                        let rp = coord_args
                                            .get(4)
                                            .and_then(|s| parse_rel_angle(s, m.pitch))
                                            .unwrap_or(m.pitch);
                                        let (ny, np) = normalize_tp_angles(ry, rp);
                                        m.yaw = ny;
                                        m.head_yaw = ny;
                                        m.pitch = np;
                                    }
                                    broadcast_dim(
                                        players,
                                        m.dimension,
                                        &pkt_entity_teleport(
                                            m.entity_id,
                                            m.x,
                                            m.y,
                                            m.z,
                                            m.yaw,
                                            m.pitch,
                                            false,
                                        ),
                                    );
                                }
                            }
                            ResolvedEntity::Vehicle(veid) => {
                                if let Some(v) = world.vehicles.iter_mut().find(|v| v.entity_id == veid) {
                                    let (Some(tx), Some(ty), Some(tz)) = (
                                        parse_tp_coord(coord_args[0], v.x, true),
                                        parse_tp_coord(coord_args[1], v.y, false),
                                        parse_tp_coord(coord_args[2], v.z, true),
                                    ) else {
                                        continue;
                                    };
                                    v.x = tx;
                                    v.y = ty;
                                    v.z = tz;
                                    if let Some(y) = coord_args.get(3).and_then(|s| parse_rel_angle(s, v.yaw)) {
                                        v.yaw = y;
                                    }
                                    broadcast_dim(
                                        players,
                                        v.dimension,
                                        &pkt_entity_teleport(v.entity_id, v.x, v.y, v.z, v.yaw, 0.0, false),
                                    );
                                }
                            }
                            ResolvedEntity::ArmorStand(aeid) => {
                                if let Some(a) = world.armor_stands.iter_mut().find(|a| a.entity_id == aeid) {
                                    let (Some(tx), Some(ty), Some(tz)) = (
                                        parse_tp_coord(coord_args[0], a.x, true),
                                        parse_tp_coord(coord_args[1], a.y, false),
                                        parse_tp_coord(coord_args[2], a.z, true),
                                    ) else {
                                        continue;
                                    };
                                    a.x = tx;
                                    a.y = ty;
                                    a.z = tz;
                                    if let Some(y) = coord_args.get(3).and_then(|s| parse_rel_angle(s, a.yaw)) {
                                        a.yaw = y;
                                    }
                                    broadcast_dim(
                                        players,
                                        a.dimension,
                                        &pkt_entity_teleport(a.entity_id, a.x, a.y, a.z, a.yaw, 0.0, false),
                                    );
                                }
                            }
                            _ => {}
                        }
                    }
                }
                _ => send_error(
                    conn_id,
                    players,
                    "Usage: /tp [target] <x> <y> <z> [yaw] [pitch]",
                ),
            }
        }
        "kill" => {
            input.require_cheats(world)?;
            let targets = if let Some(&tok) = args.first() {
                match resolve_target_entities(tok, exec_origin, exec_dim, sender_entity, world, players) {
                    Ok(t) => t,
                    Err(e) => {
                        return Err(e);
                    }
                }
            } else {
                vec![ResolvedEntity::Player(conn_id)]
            };

            let mut killed = 0usize;
            for ent in targets {
                match ent {
                    ResolvedEntity::Player(tcid) => {
                        if damage_player(
                            tcid,
                            1000.0,
                            DamageSourceKind::Void,
                            "fell out of the world",
                            true,
                            world,
                            players,
                            next_entity_id,
                        ) {
                            killed += 1;
                        }
                    }
                    ResolvedEntity::Mob(meid) => {
                        if let Some(idx) = world.mobs.iter().position(|m| m.entity_id == meid) {
                            let m = world.mobs.remove(idx);
                            if matches!(m.mob_type, 63 | 64) {
                                handle_mob_death(&m, 0, world, players, next_entity_id);
                            } else {
                                broadcast_dim(players, m.dimension, &pkt_entity_status(m.entity_id, 3));
                                broadcast_dim(players, m.dimension, &pkt_destroy_entities(&[m.entity_id]));
                            }
                            killed += 1;
                        }
                    }
                    ResolvedEntity::Item(ieid) => {
                        if let Some(idx) = world.dropped_items.iter().position(|it| it.entity_id == ieid) {
                            let it = world.dropped_items.remove(idx);
                            broadcast_dim(players, it.dimension, &pkt_destroy_entities(&[ieid]));
                            killed += 1;
                        }
                    }
                    ResolvedEntity::XpOrb(oeid) => {
                        if let Some(idx) = world.xp_orbs.iter().position(|o| o.entity_id == oeid) {
                            let o = world.xp_orbs.remove(idx);
                            broadcast_dim(players, o.dimension, &pkt_destroy_entities(&[oeid]));
                            killed += 1;
                        }
                    }
                    ResolvedEntity::Vehicle(veid) => {
                        if let Some(idx) = world.vehicles.iter().position(|v| v.entity_id == veid) {
                            let v = world.vehicles.remove(idx);
                            world.mark_chunk_dirty_at(
                                v.dimension as i8,
                                BlockPos::new(
                                    v.x.floor() as i32,
                                    v.y.floor() as i32,
                                    v.z.floor() as i32,
                                ),
                            );
                            if let Some(rcid) = v.rider_conn_id
                                && let Some(rp) = players.get_mut(&rcid)
                                && rp.riding_entity_id == Some(veid)
                            {
                                rp.riding_entity_id = None;
                            }
                            if let Some(meid) = v.rider_mob_id {
                                broadcast_dim(players, v.dimension, &pkt_entity_attach(meid, -1, false));
                            }
                            world.vehicle_extra.remove(&veid);
                            broadcast_dim(players, v.dimension, &pkt_destroy_entities(&[veid]));
                            killed += 1;
                        }
                    }
                    ResolvedEntity::Projectile(peid) => {
                        if let Some(idx) = world.projectiles.iter().position(|pr| pr.entity_id == peid) {
                            let pr = world.projectiles.remove(idx);
                            broadcast_dim(players, pr.dimension, &pkt_destroy_entities(&[peid]));
                            killed += 1;
                        }
                    }
                    ResolvedEntity::PrimedTnt(teid) => {
                        if let Some(idx) = world.primed_tnts.iter().position(|t| t.entity_id == teid) {
                            let t = world.primed_tnts.remove(idx);
                            broadcast_dim(players, t.dimension, &pkt_destroy_entities(&[teid]));
                            killed += 1;
                        }
                    }
                    ResolvedEntity::FallingBlock(feid) => {
                        if let Some(idx) = world.falling_blocks.iter().position(|f| f.entity_id == feid) {
                            let f = world.falling_blocks.remove(idx);
                            broadcast_dim(players, f.dimension, &pkt_destroy_entities(&[feid]));
                            killed += 1;
                        }
                    }
                    ResolvedEntity::EnderCrystal(ceid) => {
                        if let Some(idx) = world.ender_crystals.iter().position(|c| c.entity_id == ceid) {
                            let c = world.ender_crystals.remove(idx);
                            broadcast_dim(players, c.dimension, &pkt_destroy_entities(&[ceid]));
                            killed += 1;
                        }
                    }
                    ResolvedEntity::ArmorStand(aeid) => {
                        if let Some(idx) = world.armor_stands.iter().position(|a| a.entity_id == aeid) {
                            let a = world.armor_stands.remove(idx);
                            world.mark_chunk_dirty_at(
                                a.dimension as i8,
                                BlockPos::new(
                                    a.x.floor() as i32,
                                    a.y.floor() as i32,
                                    a.z.floor() as i32,
                                ),
                            );
                            broadcast_dim(players, a.dimension, &pkt_destroy_entities(&[aeid]));
                            killed += 1;
                        }
                    }
                    ResolvedEntity::ItemFrame(feid) => {
                        if let Some(idx) = world.item_frames.iter().position(|f| f.entity_id == feid) {
                            let f = world.item_frames.remove(idx);
                            remove_item_frame_from_map(f.entity_id, f.item.as_ref(), world);
                            broadcast_dim(players, f.dimension, &pkt_destroy_entities(&[feid]));
                            update_comparators_around_in_dim(f.dimension, f.hanging_pos, world, players);
                            killed += 1;
                        }
                    }
                    ResolvedEntity::Painting(peid) => {
                        if let Some(idx) = world.paintings.iter().position(|p| p.entity_id == peid) {
                            let p = world.paintings.remove(idx);
                            broadcast_dim(players, p.dimension, &pkt_destroy_entities(&[peid]));
                            killed += 1;
                        }
                    }
                }
            }
            input.reply(players, &format!("Killed {killed} entity(s)"));
        }
        "summon" => {
            input.require_cheats(world)?;
            let Some(&entity_name) = args.first() else {
                return Err("Usage: /summon <EntityName> [x] [y] [z] [dataTag]".into());
            };
            // `CommandSummon.java:53-55`: `parseCoordinate(x, arg, true)` centers integer X/Z by `+0.5`, NOT Y.
            let sx = if let Some(&s) = args.get(1) {
                let Some(v) = parse_tp_coord(s, sender_x, true) else {
                    return Err("Invalid coordinates for /summon".into());
                };
                v
            } else {
                sender_x
            };
            let sy = if let Some(&s) = args.get(2) {
                let Some(v) = parse_tp_coord(s, sender_y, false) else {
                    return Err("Invalid coordinates for /summon".into());
                };
                v
            } else {
                sender_y
            };
            let sz = if let Some(&s) = args.get(3) {
                let Some(v) = parse_tp_coord(s, sender_z, true) else {
                    return Err("Invalid coordinates for /summon".into());
                };
                v
            } else {
                sender_z
            };

            let parsed_nbt = if args.len() >= 5 {
                let raw_snbt = args[4..].join(" ");
                match parse_snbt_compound(&raw_snbt) {
                    Ok(tag) => Some(tag),
                    Err(e) => {
                        return Err(format!("Data tag parsing failed: {e}"));
                    }
                }
            } else {
                None
            };

            if summon_single_entity(
                entity_name,
                exec_dim,
                sx,
                sy,
                sz,
                parsed_nbt.as_ref(),
                world,
                players,
                next_entity_id,
            )
            .is_some()
            {
                world.last_command_success_count = 1;
                input.reply(players, "Object successfully summoned");
            } else {
                send_error(
                    conn_id,
                    players,
                    &format!("Unable to summon object '{entity_name}'"),
                );
            }
        }
        "entitydata" => {
            input.require_cheats(world)?;
            if args.len() < 2 {
                return Err("Usage: /entitydata <entity> <dataTag>".into());
            }
            let targets = resolve_target_entities(args[0], exec_origin, exec_dim, sender_entity, world, players)?;
            let snbt = args[1..].join(" ");
            let tag = match parse_snbt_compound(&snbt) {
                Ok(t) => t,
                Err(e) => {
                    return Err(format!("Data tag parsing failed: {e}"));
                }
            };
            let mut updated = 0usize;
            for ent in targets {
                match ent {
                    ResolvedEntity::Mob(meid) => {
                        if let Some(m) = world.mobs.iter_mut().find(|m| m.entity_id == meid) {
                            apply_mob_nbt(m, world.mob_extra.entry(meid).or_default(), &tag, players);
                            if tag.get("SkeletonType").is_some() || tag.get("NoAI").is_some() {
                                world.mob_ai.remove(&meid);
                            }
                            updated += 1;
                        }
                    }
                    ResolvedEntity::PrimedTnt(teid) => {
                        if let Some(tnt) = world.primed_tnts.iter_mut().find(|t| t.entity_id == teid) {
                            if let Some(fuse) = nbt_get_number(&tag, "Fuse") {
                                tnt.fuse = (fuse as i16).max(0);
                            }
                            updated += 1;
                        }
                    }
                    ResolvedEntity::XpOrb(oeid) => {
                        if let Some(orb) = world.xp_orbs.iter_mut().find(|o| o.entity_id == oeid) {
                            if let Some(val) = nbt_get_number(&tag, "Value") {
                                orb.value = (val as i16).max(1);
                            }
                            updated += 1;
                        }
                    }
                    ResolvedEntity::Item(ieid) => {
                        if let Some(it) = world.dropped_items.iter_mut().find(|i| i.entity_id == ieid) {
                            if let Some(ic) = tag.get_compound("Item")
                                && let Some(stack) = parse_item_stack_from_nbt(ic)
                            {
                                it.stack = stack;
                                broadcast_dim(
                                    players,
                                    it.dimension,
                                    &pkt_entity_metadata_item(ieid, &it.stack),
                                );
                            }
                            if let Some(delay) = nbt_get_number(&tag, "PickupDelay") {
                                it.pickup_delay = delay.max(0.0) as u16;
                            }
                            updated += 1;
                        }
                    }
                    _ => {}
                }
            }
            if updated == 0 {
                send_error(conn_id, players, "No non-player entities matched /entitydata");
            } else if let Some(sp) = players.get(&conn_id) {
                sp.send(pkt_chat_text(
                    &format!("The data tag of {updated} entity(s) updated: {snbt}"),
                    None,
                    0,
                ));
            }
        }
        "testfor" => {
            input.require_cheats(world)?;
            let Some(&tok) = args.first() else {
                return Err("Usage: /testfor <player|selector> [dataTag]".into());
            };
            let nbt_filter = if args.len() >= 2 {
                let raw_snbt = args[1..].join(" ");
                match parse_snbt_compound(&raw_snbt) {
                    Ok(tag) => Some(tag),
                    Err(e) => {
                        return Err(format!("Data tag parsing failed: {e}"));
                    }
                }
            } else {
                None
            };
            match resolve_target_entities(tok, exec_origin, exec_dim, sender_entity, world, players) {
                Ok(found_all) => {
                    let found: Vec<ResolvedEntity> = if let Some(ref want_tag) = nbt_filter {
                        let want = NbtTag::Compound(want_tag.clone());
                        found_all
                            .into_iter()
                            .filter(|&e| {
                                let actual = NbtTag::Compound(snapshot_entity_nbt(e, world, players));
                                nbt_tag_matches_subset(&want, &actual, true)
                            })
                            .collect()
                    } else {
                        found_all
                    };
                    if found.is_empty() {
                        return Err("Target entity did not match the required data structure".into());
                    }
                    world.last_command_affected_entities = found.len() as i32;
                    world.last_command_success_count = found.len() as i32;
                    let names: Vec<String> = found
                        .iter()
                        .map(|e| match e {
                            ResolvedEntity::Player(cid) => players
                                .get(cid)
                                .map(|p| p.username.clone())
                                .unwrap_or_else(|| "Player".to_string()),
                            ResolvedEntity::Mob(eid) => world
                                .mobs
                                .iter()
                                .find(|m| m.entity_id == *eid)
                                .and_then(|m| mob_spec(m.mob_type))
                                .map(|s| s.name.to_string())
                                .unwrap_or_else(|| "Mob".to_string()),
                            ResolvedEntity::Item(_) => "Item".to_string(),
                            ResolvedEntity::XpOrb(_) => "XPOrb".to_string(),
                            ResolvedEntity::Vehicle(eid) => world
                                .vehicles
                                .iter()
                                .find(|v| v.entity_id == *eid)
                                .map(|v| vehicle_entity_type_name(v.kind).to_string())
                                .unwrap_or_else(|| "Vehicle".to_string()),
                            ResolvedEntity::Projectile(eid) => world
                                .projectiles
                                .iter()
                                .find(|p| p.entity_id == *eid)
                                .map(|p| projectile_entity_type_name(p.kind).to_string())
                                .unwrap_or_else(|| "Projectile".to_string()),
                            ResolvedEntity::PrimedTnt(_) => "PrimedTnt".to_string(),
                            ResolvedEntity::FallingBlock(_) => "FallingSand".to_string(),
                            ResolvedEntity::EnderCrystal(_) => "EnderCrystal".to_string(),
                            ResolvedEntity::ArmorStand(_) => "ArmorStand".to_string(),
                            ResolvedEntity::ItemFrame(_) => "ItemFrame".to_string(),
                            ResolvedEntity::Painting(_) => "Painting".to_string(),
                        })
                        .collect();
                    input.reply(players, &format!("Found {}", names.join(", ")));
                }
                Err(e) => send_error(conn_id, players, &e),
            }
        }
        "spreadplayers" => {
            input.require_cheats(world)?;
            if args.len() < 6 {
                return Err("Usage: /spreadplayers <x> <z> <spreadDistance> <maxRange> <respectTeams> <targets...>".into());
            }
            let (Some(cx), Some(cz), Ok(spread_dist), Ok(max_range)) = (
                parse_tp_coord(args[0], sender_x, true),
                parse_tp_coord(args[1], sender_z, true),
                args[2].parse::<f64>(),
                args[3].parse::<f64>(),
            ) else {
                return Err("Invalid arguments for /spreadplayers".into());
            };
            // `CommandSpreadPlayers.java:46-54`: validate spreadDistance >= 0, maxRange >= spreadDistance + 1, boolean respectTeams.
            if spread_dist < 0.0 || !spread_dist.is_finite() {
                return Err("spreadDistance must be at least 0.0".into());
            }
            if max_range < spread_dist + 1.0 || !max_range.is_finite() {
                return Err(format!("maxRange must be at least {:.1}", spread_dist + 1.0));
            }
            let respect_teams = if args[4].eq_ignore_ascii_case("true") {
                true
            } else if args[4].eq_ignore_ascii_case("false") {
                false
            } else {
                return Err(format!("'{}' is not true or false", args[4]));
            };
            let mut all_targets: Vec<ResolvedEntity> = Vec::new();
            for &tok in &args[5..] {
                if let Ok(ents) = resolve_target_entities(tok, exec_origin, exec_dim, sender_entity, world, players) {
                    all_targets.extend(ents);
                }
            }
            if all_targets.is_empty() {
                return Err("No targets found for /spreadplayers".into());
            }
            // Group by team when `respectTeams == true` (`CommandSpreadPlayers.java:74-86, 200-220`).
            let mut group_keys: Vec<Option<String>> = Vec::new();
            let mut groups: Vec<Vec<ResolvedEntity>> = Vec::new();
            for ent in all_targets {
                let team_opt = if respect_teams {
                    entity_score_entry(ent, players).and_then(|entry| {
                        world
                            .teams
                            .iter()
                            .find(|(_, t)| t.members.contains(&entry))
                            .map(|(k, _)| k.clone())
                    })
                } else {
                    None
                };
                if let Some(ref tname) = team_opt
                    && let Some(idx) = group_keys.iter().position(|k| k.as_deref() == Some(tname.as_str()))
                {
                    groups[idx].push(ent);
                } else {
                    group_keys.push(team_opt);
                    groups.push(vec![ent]);
                }
            }
            let find_safe_surface_y = |world: &mut ServerWorld, dimension: i32, bx: i32, bz: i32| -> Option<i32> {
                let mut y = 255i32;
                while y > 0 {
                    let block_id = world.get_block_in_dim(dimension, BlockPos::new(bx, y, bz)) >> 4;
                    if block_id != 0 {
                        // `CommandSpreadPlayers.Position.isSafe` (`CommandSpreadPlayers.java:321-331`):
                        // reject liquid (`8|9|10|11`) and fire (`51`).
                        if matches!(block_id, 8 | 9 | 10 | 11 | 51) {
                            return None;
                        }
                        return Some((y + 1).clamp(1, 255));
                    }
                    y -= 1;
                }
                None
            };
            let mut placed: Vec<(f64, f64)> = Vec::new();
            let mut moved_count = 0usize;
            for group in groups {
                let mut chosen: Option<(f64, f64, f64)> = None;
                for _attempt in 0..64 {
                    let rx = cx + (world.rng.next_double() * 2.0 - 1.0) * max_range;
                    let rz = cz + (world.rng.next_double() * 2.0 - 1.0) * max_range;
                    let tx = rx.floor() + 0.5;
                    let tz = rz.floor() + 0.5;
                    let far_enough = placed
                        .iter()
                        .all(|&(px, pz)| (tx - px).hypot(tz - pz) >= spread_dist);
                    if !far_enough {
                        continue;
                    }
                    if let Some(safe_y) =
                        find_safe_surface_y(world, exec_dim, tx.floor() as i32, tz.floor() as i32)
                    {
                        chosen = Some((tx, f64::from(safe_y), tz));
                        break;
                    }
                }
                let (tx, ty, tz) = chosen.unwrap_or_else(|| {
                    let bx = cx.floor() as i32;
                    let bz = cz.floor() as i32;
                    let fallback_y = find_safe_surface_y(world, exec_dim, bx, bz).unwrap_or(64);
                    (f64::from(bx) + 0.5, f64::from(fallback_y), f64::from(bz) + 0.5)
                });
                placed.push((tx, tz));
                for ent in group {
                    match ent {
                        ResolvedEntity::Player(tcid) => {
                            if teleport_player_to(tcid, tx, ty, tz, None, None, world, players)
                                .is_some()
                            {
                                moved_count += 1;
                            }
                        }
                        ResolvedEntity::Mob(meid) => {
                            if let Some(m) = world.mobs.iter_mut().find(|m| m.entity_id == meid) {
                                m.x = tx;
                                m.y = ty;
                                m.z = tz;
                                broadcast_dim(
                                    players,
                                    m.dimension,
                                    &pkt_entity_teleport(meid, tx, ty, tz, m.yaw, m.pitch, true),
                                );
                                moved_count += 1;
                            }
                        }
                        _ => {}
                    }
                }
            }
            world.last_command_affected_entities = moved_count as i32;
            world.last_command_success_count = moved_count as i32;
            input.reply(players, &format!("Successfully spread {moved_count} player(s) around {cx:.1},{cz:.1}"));
        }
        _ => {}
    }
    Ok(())
}
