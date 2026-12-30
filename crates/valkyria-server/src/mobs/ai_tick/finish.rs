//! Apply effects after every mob has observed the same pre-tick snapshots.
use std::collections::{HashMap, HashSet};

use valkyria_core::BlockPos;
use valkyria_entities::mob_ai::{MOB_ID_CHICKEN, MOB_ID_SHEEP, MOB_ID_SPIDER, MOB_ID_VILLAGER};
use valkyria_nbt::combat_and_enchants::{DamageSourceKind, EnchantmentId, applied_enchantment_level};
use valkyria_nbt::ItemStack;

use super::{Pending, Players};
use super::super::combat_damage::finalize_mob_death;
use super::super::specs::pkt_md_horse;
use crate::*;

/// Resolve jockeys against a snapshot, so moving one rider cannot change
/// another rider's mount position. Most ticks have no riders to resolve.
fn sync_riders(survivors: &mut [ServerMob], world: &mut ServerWorld, players: &Players) {
    let riders: Vec<_> = survivors.iter().enumerate().filter_map(|(index, mob)| {
        let mount = world.mob_extra.get(&mob.entity_id)?.riding_mob_id?;
        Some((index, mount))
    }).collect();
    if riders.is_empty() {
        return;
    }
    let mount_pos: HashMap<i32, (i32, u8, f64, f64, f64)> = survivors
        .iter()
        .filter(|m| {
            m.hp > 0.0
                && m.dragon_death_ticks == 0
                && !world
                    .mob_extra
                    .get(&m.entity_id)
                    .is_some_and(|e| e.death_ticks > 0)
        })
        .map(|m| (m.entity_id, (m.dimension, m.mob_type, m.x, m.y, m.z)))
        .collect();
    for (index, mount_eid) in riders {
        let rider = &mut survivors[index];
        if let Some(&(mdim, mtype, mx, my, mz)) = mount_pos.get(&mount_eid)
            && mdim == rider.dimension
        {
            let y_off = match mtype {
                MOB_ID_SPIDER => 0.45,  // `EntitySpider.getMountedYOffset`: height * 0.5
                MOB_ID_CHICKEN => 0.525, // `Entity.getMountedYOffset`: height * 0.75
                _ => mob_hitbox_size(mtype, false, 1).1 * 0.75,
            };
            rider.x = mx;
            rider.y = my + y_off;
            rider.z = mz;
            rider.vx = 0.0;
            rider.vy = 0.0;
            rider.vz = 0.0;
            sync_mob_entity_tracker(rider, players, false);
        } else {
            if let Some(ex) = world.mob_extra.get_mut(&rider.entity_id) {
                ex.riding_mob_id = None;
            }
            broadcast_dim(
                players,
                rider.dimension,
                &pkt_entity_attach(rider.entity_id, -1, false),
            );
        }
    }
}

impl Pending {
    pub(super) fn finish(
        self,
        mut survivors: Vec<ServerMob>,
        world: &mut ServerWorld,
        players: &mut Players,
        next_entity_id: &mut i32,
    ) {
        sync_riders(&mut survivors, world, players);
        // AI can load a fresh column while the original mob list is taken out.
        survivors.append(&mut world.mobs);
        world.mobs = survivors;

        for (sdim, sx, sy, sz) in self.silverfish_spawns {
            let _ = spawn_server_mob_in_dim(60, sdim, sx, sy, sz, world, players, next_entity_id);
        }

        if !world.mob_ai.is_empty() {
            let alive_ids: HashSet<i32> = world.mobs.iter().map(|m| m.entity_id).collect();
            world.mob_ai.retain(|eid, _| alive_ids.contains(eid));
        }

        // Notify nearby mobs of the same type when an ally calls for help.
        for (mtype, cdim, cx, cy, cz, target) in self.call_for_help {
            for m in &world.mobs {
                if m.mob_type == mtype
                    && m.dimension == cdim
                    && m.hp > 0.0
                    && (m.x - cx).powi(2) + (m.y - cy).powi(2) + (m.z - cz).powi(2) <= 256.0
                    && let Some(ai) = world.mob_ai.get_mut(&m.entity_id)
                    && ai.attack_target.is_none()
                {
                    ai.revenge_target = Some(target);
                    ai.revenge_ticks = 100;
                    ai.attack_target = Some(target);
                }
            }
        }

        // Tamed wolves use this attacker on their next target update.
        for (pconn, attacker_eid) in self.player_hurt_by {
            world
                .player_last_hurt_by_mob
                .insert(pconn, (VanillaAiTarget::Mob(attacker_eid), 100));
        }

        // Set inherited traits before announcing each newborn to nearby players.
        for (mtype, dim, bx, by, bz, scolor, cat_skin, rtype, tamed, owner_conn, owner_uuid) in self.babies {
            if let Some(baby_eid) = spawn_server_mob_in_dim(mtype, dim, bx, by, bz, world, players, next_entity_id) {
                if let Some(baby) = world.mobs.iter_mut().find(|m| m.entity_id == baby_eid) {
                    baby.is_baby = true;
                    baby.growth_ticks = -24_000;
                    baby.sheep_color = scolor;
                    baby.cat_type = cat_skin;
                    if mtype == 101 {
                        baby.rabbit_type = rtype;
                    }
                    baby.tamed = tamed;
                    baby.owner_conn_id = owner_conn;
                    baby.owner_uuid = owner_uuid.clone();
                    if mtype == 95 && tamed {
                        baby.hp = 20.0;
                    }
                }
                // `EntityAIMate.spawnBaby` (`EntityAIMate.java:93-102`):
                // credit `stat.animalsBred` and `achievement.breedCow` (for Cow `92` / Mooshroom `96`).
                let breeder_cid = owner_conn.or_else(|| {
                    players
                        .values()
                        .filter(|p| p.dimension == dim && !p.is_dead)
                        .filter_map(|p| {
                            let distance_sq = (p.x - bx).powi(2) + (p.y - by).powi(2) + (p.z - bz).powi(2);
                            (distance_sq <= 256.0).then_some((distance_sq, p.conn_id))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(_, cid)| cid)
                });
                if let Some(bcid) = breeder_cid
                    && let Some(bp) = players.get_mut(&bcid)
                {
                    bp.add_stat("stat.animalsBred", 1);
                    if matches!(mtype, 92 | 96) {
                        grant_achievement(bp, "achievement.breedCow");
                    }
                }
                broadcast_dim(players, dim, &pkt_entity_metadata_age(baby_eid, -1));
                if mtype == MOB_ID_SHEEP {
                    broadcast_dim(players, dim, &pkt_entity_metadata_sheep(baby_eid, scolor, false));
                }
                if mtype == 98 && cat_skin != 0 {
                    broadcast_dim(players, dim, &pkt_entity_metadata_byte(baby_eid, 18, cat_skin));
                }
                if mtype == 101 {
                    broadcast_dim(players, dim, &pkt_entity_metadata_byte(baby_eid, 18, rtype));
                }
                if mtype == 95 && tamed {
                    broadcast_dim(players, dim, &pkt_entity_metadata_health(baby_eid, 20.0));
                    broadcast_dim(players, dim, &pkt_md_float(baby_eid, 18, 20.0));
                }
                if mtype == 100 {
                    let variant = world
                        .mob_extra
                        .get(&baby_eid)
                        .map(|e| e.horse_variant)
                        .unwrap_or(0);
                    broadcast_dim(
                        players,
                        dim,
                        &pkt_md_horse(baby_eid, 0, cat_skin.min(4), variant, None, 0),
                    );
                } else if tamed {
                    broadcast_dim(
                        players,
                        dim,
                        &pkt_entity_metadata_tameable(baby_eid, true, false, owner_uuid.as_deref()),
                    );
                }
                broadcast_dim(
                    players,
                    dim,
                    &pkt_particles(
                        34,
                        false,
                        bx as f32,
                        (by + 0.8) as f32,
                        bz as f32,
                        0.4,
                        0.4,
                        0.4,
                        0.0,
                        7,
                        &[],
                    ),
                );
                if world.gamerules.do_mob_loot {
                    let xp_val = 1 + world.rng.next_int(7) as i16;
                    spawn_xp_orb_in_dim(dim, bx, by + 0.5, bz, xp_val, world, players, next_entity_id);
                }
            }
        }

        for (idim, ix, iy, iz, stack) in self.item_drops {
            DropSite::at(idim, [ix, iy, iz]).scatter(stack, world, players, next_entity_id);
        }

        for (xdim, xx, xy, xz, val) in self.xp_orbs {
            spawn_xp_orb_in_dim(xdim, xx, xy, xz, val, world, players, next_entity_id);
        }

        // The exit portal appears only after the dragon's 200-tick death sequence.
        for (pdim, px, pz) in self.exit_portals {
            construct_end_exit_portal_at(pdim, px, pz, world, players);
        }

        // Resolve loot and XP after the death animation finishes.
        for (dead, looting) in self.mob_deaths {
            if dead.mob_type == 64 {
                for p in players.values_mut() {
                    if p.dimension == dead.dimension {
                        let dx = p.x - dead.x;
                        let dy = p.y - dead.y;
                        let dz = p.z - dead.z;
                        if dx * dx + dy * dy + dz * dz <= 2500.0 {
                            grant_achievement(p, "achievement.killWither");
                        }
                    }
                }
            }
            if let Some(killer_cid) = dead.last_attacker
                && (dead.recently_hit_ticks > 0 || dead.mob_type == 64)
                && let Some(kp) = players.get_mut(&killer_cid)
            {
                if let Some(spec) = mob_spec(dead.mob_type) {
                    *kp.stats_kill_entity
                        .entry(spec.name.to_string())
                        .or_insert(0) += 1;
                }
                kp.add_stat("stat.mobKills", 1);
                kp.score = kp.score.saturating_add(1);
                if matches!(
                    dead.mob_type,
                    50 | 51 | 52 | 54 | 55 | 56 | 57 | 58 | 59 | 60 | 61 | 62 | 63 | 64 | 66 | 67 | 68
                ) {
                    grant_achievement(kp, "achievement.killEnemy");
                }
                if matches!(dead.mob_type, 92 | 96) {
                    grant_achievement(kp, "achievement.killCow");
                }
                if dead.mob_type == 64 {
                    grant_achievement(kp, "achievement.killWither");
                }
            }
            finalize_mob_death(&dead, looting, true, world, players, next_entity_id);
        }

        for atk in self.mob_attacks {
            apply_mob_attack(atk, world, players, next_entity_id);
        }

        // A cured villager keeps its age and custom name.
        for (zv_eid, cdim, cx, cy, cz, is_baby, cname, cname_vis) in self.villager_cures {
            world.mob_extra.remove(&zv_eid);
            broadcast_dim(players, cdim, &pkt_destroy_entities(&[zv_eid]));
            if let Some(veid) = spawn_server_mob_in_dim(MOB_ID_VILLAGER, cdim, cx, cy, cz, world, players, next_entity_id) {
                if let Some(vm) = world.mobs.iter_mut().find(|m| m.entity_id == veid) {
                    vm.is_baby = is_baby;
                    if is_baby {
                        vm.growth_ticks = -24_000;
                    }
                    vm.custom_name = cname.clone();
                    vm.custom_name_visible = cname_vis;
                    vm.persistent = true;
                }
                if is_baby {
                    broadcast_dim(players, cdim, &pkt_entity_metadata_age(veid, -1));
                }
                if let Some(ref cn) = cname {
                    broadcast_dim(
                        players,
                        cdim,
                        &pkt_entity_metadata_custom_name_visible(veid, cn, cname_vis),
                    );
                }
                combine_potion_effect(&mut world.mob_extra.entry(veid).or_default().effects, 9, 0, 200);
                broadcast_dim(players, cdim, &pkt_entity_effect(veid, 9, 0, 200, false));
                broadcast_effect_near(
                    players,
                    cdim,
                    1017,
                    BlockPos::new(cx.floor() as i32, cy.floor() as i32, cz.floor() as i32),
                    0,
                );
            }
        }

        for (pconn, pdim) in self.elder_curses {
            if let Some(p) = players.get_mut(&pconn)
                && !p.is_dead
                && (p.gamemode == 0 || p.gamemode == 2)
            {
                let already_strong = p.effects.get(&4).is_some_and(|e| e.amplifier >= 2 && e.duration > 1200);
                if !already_strong {
                    let (eamp, edur) = combine_potion_effect(&mut p.effects, 4, 2, 6000);
                    let peid = p.entity_id;
                    p.send(pkt_change_game_state(10, 0.0));
                    broadcast_dim(players, pdim, &pkt_entity_effect(peid, 4, eamp as i8, edur, false));
                }
            }
        }

        for (meid, fdmg) in self.mob_fall_damage {
            damage_mob_by_id_with_source(
                meid,
                fdmg,
                [0.0, 0.0, 0.0],
                0.0,
                DamageSourceKind::Fall,
                0,
                None,
                None,
                0,
                world,
                players,
                next_entity_id,
            );
        }
        for (meid, edmg, esrc) in self.mob_env_damage {
            damage_mob_by_id_with_source(
                meid,
                edmg,
                [0.0, 0.0, 0.0],
                0.0,
                esrc,
                0,
                None,
                None,
                0,
                world,
                players,
                next_entity_id,
            );
        }

        for hit in self.player_hits {
            apply_player_hit(hit, world, players, next_entity_id);
        }

        self.dragon_effects.apply(world, players, next_entity_id);
        // A worn-out carrot on a stick becomes a fishing rod.
        for pconn in self.pig_rod_wear {
            if let Some(p) = players.get_mut(&pconn)
                && p.gamemode != 1
                && p.gamemode != 3
            {
                let held_slot_idx = 36 + (p.held_slot as usize).min(8);
                if let Some(stack) = p.inventory[held_slot_idx].as_mut()
                    && stack.item_id == 398
                    && !is_item_unbreakable(stack)
                {
                    let unb = applied_enchantment_level(stack, EnchantmentId::Unbreaking);
                    if unb <= 0
                        || world.rng.next_double()
                            < valkyria_nbt::combat_and_enchants::unbreaking_damage_probability(
                                unb, false,
                            )
                    {
                        stack.damage = stack.damage.saturating_add(1);
                        if stack.damage > max_tool_durability(398) {
                            let mut rod = ItemStack::new(346, 1, 0);
                            rod.nbt = stack.nbt.clone();
                            p.inventory[held_slot_idx] = Some(rod.clone());
                            p.send(pkt_set_slot(0, held_slot_idx as i16, Some(&rod)));
                        } else {
                            let updated = stack.clone();
                            p.send(pkt_set_slot(0, held_slot_idx as i16, Some(&updated)));
                        }
                    }
                }
            }
        }

        for (edim, ex, ey, ez, radius, destroy_blocks, charged_creeper, exclude_mob_eid) in self.explosions {
            trigger_explosion_full_in_dim_ex(
                edim,
                ex,
                ey,
                ez,
                radius,
                destroy_blocks,
                false,
                charged_creeper,
                false,
                exclude_mob_eid,
                world,
                players,
                next_entity_id,
            );
        }
    }
}

fn apply_mob_attack(
    atk: PendingMobAttack,
    world: &mut ServerWorld,
    players: &mut Players,
    next_entity_id: &mut i32,
) {
    {
        let extra = world.mob_extra.entry(atk.target_eid).or_default();
        extra.last_attacker_mob_eid = Some(atk.attacker_eid);
        extra.last_attacker_mob_type = Some(atk.attacker_mtype);
        if let Some(ai) = world.mob_ai.get_mut(&atk.target_eid) {
            ai.revenge_target = Some(VanillaAiTarget::Mob(atk.attacker_eid));
            ai.revenge_ticks = 100;
        }
    }
    let did_hit = damage_mob_by_id_with_source(
        atk.target_eid,
        atk.dmg,
        atk.kb,
        atk.post_clamp_kb_y,
        DamageSourceKind::Melee,
        atk.on_hit_fire,
        None,
        Some(atk.attacker_eid),
        0,
        world,
        players,
        next_entity_id,
    );
    if did_hit
        && let Some((eff_id, eff_amp, eff_dur)) = atk.on_hit_effect
        && let Some((tdim, ttype)) = world
            .mobs
            .iter()
            .find(|m| m.entity_id == atk.target_eid)
            .map(|m| (m.dimension, m.mob_type))
    {
        let immune = ttype == 63
            || ttype == 64
            || (eff_id == 19 && matches!(ttype, 52 | 59))
            || (matches!(eff_id, 10 | 19) && matches!(ttype, 51 | 54 | 57 | 64));
        if !immune {
            let (eamp, edur) = combine_potion_effect(
                &mut world.mob_extra.entry(atk.target_eid).or_default().effects,
                eff_id,
                eff_amp,
                eff_dur,
            );
            broadcast_dim(
                players,
                tdim,
                &pkt_entity_effect(atk.target_eid, eff_id as i8, eamp as i8, edur, false),
            );
        }
    }
}

fn apply_player_hit(
    hit: PendingPlayerHit,
    world: &mut ServerWorld,
    players: &mut Players,
    next_entity_id: &mut i32,
) {
    let (was_hurt, play_hurt) = damage_player_ex(
        hit.conn_id,
        hit.damage,
        hit.source,
        &hit.reason,
        false,
        world,
        players,
        next_entity_id,
    );
    // Resisted hits must not trigger knockback, effects, ignition or Thorns.
    if !was_hurt {
        return;
    }
    if play_hurt
        && let Some((dx, dz, extra_launch_y)) = hit.knockback
        && let Some(p) = players.get(&hit.conn_id)
        && !p.is_dead
    {
        let horiz = (dx * dx + dz * dz).sqrt().max(0.01);
        let kx = (dx / horiz) * 0.4;
        let ky = 0.4 + extra_launch_y;
        let kz = (dz / horiz) * 0.4;
        p.send(pkt_entity_velocity(p.entity_id, kx, ky, kz));
    }
    if let Some((edim, eff_id, amp, dur)) = hit.on_hit_effect
        && let Some(p) = players.get_mut(&hit.conn_id)
        && !p.is_dead
        && (p.gamemode == 0 || p.gamemode == 2)
    {
        let (eamp, edur) = combine_potion_effect(&mut p.effects, eff_id, amp, dur);
        let peid = p.entity_id;
        broadcast_dim(players, edim, &pkt_entity_effect(peid, eff_id as i8, eamp as i8, edur, false));
    }
    if let Some(fticks) = hit.on_hit_fire
        && let Some(p) = players.get_mut(&hit.conn_id)
        && !p.is_dead
        && (p.gamemode == 0 || p.gamemode == 2)
        && !p.effects.contains_key(&12)
    {
        let max_fire_prot = (5..=8usize)
            .filter_map(|si| p.inventory.get(si).and_then(|s| s.as_ref()))
            .map(|st| applied_enchantment_level(st, EnchantmentId::FireProtection))
            .max()
            .unwrap_or(0);
        let reduced = valkyria_nbt::combat_and_enchants::fire_protection_burn_ticks(
            i32::from(fticks.max(0)),
            max_fire_prot,
        ) as i16;
        p.fire_ticks = p.fire_ticks.max(reduced);
    }
    if let Some(mob_eid) = hit.attacker_eid {
        apply_player_thorns(hit.conn_id, Some(mob_eid), None, world, players, next_entity_id);
    }
}
