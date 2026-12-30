use super::*;

pub(super) fn tick_lightning(world: &mut ServerWorld, players: &mut Players, next_entity_id: &mut i32) {
    // 0. Process pending tick-2 lightning strikes (`EntityLightningBolt.java:69-83`).
    if !world.pending_lightning_bolts.is_empty() {
        let bolts = std::mem::take(&mut world.pending_lightning_bolts);
        for (dim, lx, ly, lz) in bolts {
            apply_lightning_entity_strike_in_dim(dim, lx, ly, lz, world, players, next_entity_id);
        }
    }

    // 0a. Vanilla Thunderstorm Lightning (`WorldServer.java:291-293`):
    // 1/100,000 per loaded chunk near Overworld players -> S2C thunderbolt, fire, 5 dmg,
    // Charged Creepers (`DW 17 = 1`), Pig -> PigZombie (`57`), Villager -> Witch (`66`).
    if world.weather == WeatherKind::Thunder && !players.is_empty() {
        let ow_chunks: Vec<(i32, i32)> = {
            let mut seen = HashSet::new();
            for p in players.values() {
                if p.dimension == 0 && !p.is_dead {
                    let pcx = (p.x.floor() as i32) >> 4;
                    let pcz = (p.z.floor() as i32) >> 4;
                    for dcx in -7..=7 {
                        for dcz in -7..=7 {
                            if world.chunks.contains_key(&(pcx + dcx, pcz + dcz)) {
                                seen.insert((pcx + dcx, pcz + dcz));
                            }
                        }
                    }
                }
            }
            seen.into_iter().collect()
        };
        let mut strikes: Vec<(f64, f64, f64)> = Vec::new();
        for (cx, cz) in ow_chunks {
            if world.rng.next_int(100_000) == 0 {
                let lx = world.rng.next_int(16) as i32;
                let lz = world.rng.next_int(16) as i32;
                let bx = (cx << 4) + lx;
                let bz = (cz << 4) + lz;
                let by = world
                    .chunks
                    .get(&(cx, cz))
                    .map(|c| c.highest_non_air_y(lx as usize, lz as usize) + 1)
                    .unwrap_or(64)
                    .clamp(1, 254);
                strikes.push((f64::from(bx) + 0.5, f64::from(by), f64::from(bz) + 0.5));
            }
        }
        for (lx, ly, lz) in strikes {
            spawn_lightning_bolt_in_dim(0, lx, ly, lz, world, players, next_entity_id);
        }
    }
}

pub(super) fn despawn_distant_mobs(world: &mut ServerWorld, players: &Players, targets: &[AiPlayerSnap]) {
    let eligible = targets.iter().filter(|p| !p.is_dead && p.gamemode != 3);
    if eligible.clone().next().is_none() {
        return;
    }
    let ridden: Vec<_> = world.mob_extra.values().filter_map(|e| e.riding_mob_id).collect();
    let mut despawned: Option<HashMap<i32, Vec<i32>>> = None;
    world.mobs.retain(|mob| {
        if mob.persistent || mob.custom_name.is_some() {
            return true;
        }

        let mut nearest = f64::INFINITY;
        for player in eligible.clone().filter(|p| p.dim == mob.dimension) {
            let dx = player.x - mob.x;
            let dy = player.y - mob.y;
            let dz = player.z - mob.z;
            nearest = nearest.min(dx * dx + dy * dy + dz * dz);
        }

        let extra = world.mob_extra.get(&mob.entity_id);
        let idle_ticks = extra.map_or(0, |e| e.idle_ticks);
        // Roll before checking temporary protections. Even a protected mob
        // can consume this draw, which affects subsequent AI decisions.
        let roll = if idle_ticks > 600 && nearest.is_finite() {
            world.rng.next_int(800)
        } else {
            1
        };
        let jockey_chicken = mob.mob_type == MOB_ID_CHICKEN && extra.is_some_and(|e| e.is_chicken_jockey);
        let protected = mob.no_ai
            || mob.tamed
            || mob.leashed_to_player.is_some()
            || mob.leashed_to_fence.is_some()
            || mob.rider_conn_id.is_some()
            || extra.is_some_and(|e| e.conversion_ticks > 0 || e.is_elder)
            || (matches!(mob.mob_type, 95 | 98) && mob.age_ticks <= 2400)
            || (matches!(mob.mob_type, 63 | 64 | 90..=93 | 96 | 97 | 99..=101 | 120) && !jockey_chicken)
            || ridden.contains(&mob.entity_id);
        let expired = mob.mob_type == 67 && mob.age_ticks >= 2400;
        if expired || (nearest.is_finite() && should_despawn(nearest, protected, idle_ticks, roll)) {
            world.mob_extra.remove(&mob.entity_id);
            despawned.get_or_insert_with(HashMap::new)
                .entry(mob.dimension).or_default().push(mob.entity_id);
            return false;
        }
        true
    });
    if let Some(map) = despawned {
        for (dim, ids) in map {
            broadcast_dim(players, dim, &pkt_destroy_entities(&ids));
        }
    }
}

pub(crate) fn snapshot_players(players: &Players) -> Vec<AiPlayerSnap> {
    players
        .values()
        .map(|p| AiPlayerSnap {
            conn_id: p.conn_id,
            entity_id: p.entity_id,
            dim: p.dimension,
            x: p.x,
            y: p.y,
            z: p.z,
            eye_height: p.eye_height(),
            yaw: p.yaw,
            pitch: p.pitch,
            sneaking: p.is_sneaking,
            riding_entity_id: p.riding_entity_id,
            gamemode: p.gamemode,
            is_dead: p.is_dead,
            wearing_pumpkin: p.inventory[5].as_ref().is_some_and(|s| s.item_id == 86),
            held_item_id: p.held_item().map(|s| s.item_id),
            health: p.health,
            has_slowness: p.effects.contains_key(&2),
            has_poison: p.effects.contains_key(&19),
            has_weakness: p.effects.contains_key(&18),
            is_invisible: p.effects.contains_key(&14),
            armor_visibility: (5..=8usize).filter(|&si| p.inventory[si].is_some()).count() as f64 / 4.0,
            trading_villager_eid: match p.open_window.as_ref().map(|w| &w.kind) {
                Some(OpenContainerKind::Villager { entity_id, .. }) => Some(*entity_id),
                _ => None,
            },
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Contact {
    index: usize,
    x: f64,
    width: f64,
    height: f64,
}

/// AI and collision detection use the same positions and variant hitboxes.
/// Pushes change velocity only, after every snapshot has been taken.
pub(super) fn snapshot_and_push(
    world: &ServerWorld,
    active: &mut [ServerMob],
    players: &[AiPlayerSnap],
) -> Vec<AiMobSnap> {
    let mut snaps = Vec::with_capacity(active.len());
    let mut contacts = Vec::with_capacity(active.len());
    for (index, m) in active.iter().enumerate() {
        if m.hp <= 0.0 || m.dragon_death_ticks != 0 {
            continue;
        }
        let extra = world.mob_extra.get(&m.entity_id);
        if extra.is_some_and(|e| e.death_ticks > 0) {
            continue;
        }
        let (slime_sz, is_wither, is_elder) = extra
            .map(|e| (e.slime_size.max(1), e.is_wither_skeleton, e.is_elder))
            .unwrap_or((1, false, false));
        let hostile = mob_spec(m.mob_type).is_some_and(|s| s.hostile);
        // Vanilla `IMob` interface (`EntityMob` subclasses + Slime/MagmaCube/Ghast/Shulker/Guardian/Bosses):
        // includes Enderman (58) & Zombie Pigman (57) so Iron Golems & Snow Golems target them.
        let is_imob = matches!(m.mob_type, 50..=64 | 66..=68);
        let (width, height) = mob_hitbox_size_for_mob(m.mob_type, m.is_baby, extra);
        if m.hp > 0.0 && !matches!(m.mob_type, 56 | 63 | 64 | 65) {
            contacts.push(Contact { index, x: m.x, width, height });
        }
        snaps.push(AiMobSnap {
            entity_id: m.entity_id,
            mob_type: m.mob_type,
            dim: m.dimension,
            x: m.x,
            y: m.y,
            z: m.z,
            eye_h: mob_eye_height_ex(m.mob_type, m.is_baby, slime_sz, is_wither, is_elder),
            width,
            hostile,
            is_imob,
            is_baby: m.is_baby,
            in_love: m.in_love_ticks > 0,
            sitting: m.sitting,
            tamed: m.tamed,
            owner_conn_id: m.owner_conn_id,
        });
    }
    if !crowd_pushes(&contacts, active) {
        push_pairs(&contacts, active);
    }

    for body in contacts {
        let m = &mut active[body.index];
        if m.rider_conn_id.is_some() {
            continue;
        }
        let reach = body.width * 0.5 + 0.3 + 0.2;
        for player in players {
            if player.is_dead || player.gamemode == 3 || player.dim != m.dimension
                || player.riding_entity_id.is_some()
            {
                continue;
            }
            let dx = player.x - m.x;
            let dz = player.z - m.z;
            if dx.abs() < reach && dz.abs() < reach
                && m.y < player.y + 1.8 && player.y < m.y + body.height
                && let Some((px, pz)) = contact_impulse(dx, dz)
            {
                m.vx -= px;
                m.vz -= pz;
            }
        }
    }
    snaps
}

fn push_pairs(contacts: &[Contact], active: &mut [ServerMob]) {
    visit_pairs(contacts, |left, right| {
        let (before, after) = active.split_at_mut(right.index);
        let a = &mut before[left.index];
        let b = &mut after[0];
        if a.dimension != b.dimension {
            return;
        }
        let reach = (left.width + right.width) * 0.5 + 0.2;
        let dx = b.x - a.x;
        let dz = b.z - a.z;
        if dx.abs() >= reach || dz.abs() >= reach {
            return;
        }
        if a.y < b.y + right.height && b.y < a.y + left.height
            && let Some((px, pz)) = contact_impulse(dx, dz)
        {
            if a.rider_conn_id.is_none() {
                a.vx -= px;
                a.vz -= pz;
            }
            if b.rider_conn_id.is_none() {
                b.vx += px;
                b.vz += pz;
            }
        }
    });
}

// Both sides of a collision read the same positions. Compute each body's
// new velocity independently, then commit before player pushes and mob AI.
fn crowd_pushes(contacts: &[Contact], active: &mut [ServerMob]) -> bool {
    if contacts.len() < 384 || contacts.iter().any(|body| !body.x.is_finite()) {
        return false;
    }
    // Small spread-out groups are cheaper in one sweep. Closely packed
    // farms have many more overlapping pairs at the same population.
    if contacts.len() < 768 {
        let x = contacts[0].x;
        if contacts.iter().any(|body| (body.x - x).abs() > 4.0) {
            return false;
        }
    }
    let mut by_x: Vec<_> = (0..contacts.len()).collect();
    by_x.sort_unstable_by(|&a, &b| contacts[a].x.total_cmp(&contacts[b].x));
    let widest = contacts.iter().map(|b| b.width).fold(0.0, f64::max);
    let mut output: Vec<_> = contacts.iter().map(|body| {
        let mob = &active[body.index];
        (*body, mob.vx, mob.vz)
    }).collect();
    let index = ContactIndex { contacts, by_x, widest };
    if !valkyria_core::cpu::try_parallel_slices(&mut output, 96, |part| {
        index.update(active, part);
    }) {
        return false;
    }
    for (body, vx, vz) in output {
        let mob = &mut active[body.index];
        mob.vx = vx;
        mob.vz = vz;
    }
    true
}

struct ContactIndex<'a> {
    contacts: &'a [Contact],
    by_x: Vec<usize>,
    widest: f64,
}

impl ContactIndex<'_> {
    fn update(&self, active: &[ServerMob], part: &mut [(Contact, f64, f64)]) {
        let contacts = self.contacts;
        let by_x = &self.by_x;
        let widest = self.widest;
        let mut nearby = Vec::new();
        for (body, vx, vz) in part {
            let mob = &active[body.index];
            if mob.rider_conn_id.is_some() {
                continue;
            }
            let reach = (body.width + widest) * 0.5 + 0.2;
            let start = by_x.partition_point(|&j| contacts[j].x - body.x <= -reach);
            let end = by_x.partition_point(|&j| contacts[j].x - body.x < reach);
            let overlaps = |other: Contact| {
                let b = &active[other.index];
                let reach = (body.width + other.width) * 0.5 + 0.2;
                body.index != other.index && mob.dimension == b.dimension
                    && (b.z - mob.z).abs() < reach && (b.x - mob.x).abs() < reach
                    && mob.y < b.y + other.height && b.y < mob.y + body.height
            };
            let mut push = |other: Contact| {
                let b = &active[other.index];
                if other.index < body.index {
                    if let Some((px, pz)) = contact_impulse(mob.x - b.x, mob.z - b.z) {
                        *vx += px;
                        *vz += pz;
                    }
                } else if let Some((px, pz)) = contact_impulse(b.x - mob.x, b.z - mob.z) {
                    *vx -= px;
                    *vz -= pz;
                }
            };
            // Preserve the original left-to-right accumulation, including
            // earlier neighbors. Skip sorting when nearly everyone is nearby.
            if end - start >= contacts.len() / 3 {
                for &other in contacts {
                    if overlaps(other) {
                        push(other);
                    }
                }
            } else {
                nearby.clear();
                nearby.extend(by_x[start..end].iter().copied().filter(|&j| overlaps(contacts[j])));
                nearby.sort_unstable();
                for &j in &nearby {
                    push(contacts[j]);
                }
            }
        }
    }
}

// Entity.applyEntityCollision uses the larger horizontal component and
// float constants promoted to double. Keep the order of operations intact.
fn contact_impulse(dx: f64, dz: f64) -> Option<(f64, f64)> {
    let distance = dx.abs().max(dz.abs());
    if distance >= 0.009999999776482582 {
        let d = distance.sqrt();
        let inv = (1.0 / d).min(1.0);
        Some(((dx / d) * inv * 0.05000000074505806, (dz / d) * inv * 0.05000000074505806))
    } else {
        None
    }
}

/// A sorted X index skips distant mobs. Visit candidates in their original
/// order because floating-point velocity additions are order-sensitive.
fn visit_pairs(bodies: &[Contact], mut visit: impl FnMut(Contact, Contact)) {
    let mut by_x = Vec::new();
    if bodies.len() >= 48 && bodies.iter().all(|body| body.x.is_finite()) {
        by_x.extend(0..bodies.len());
        by_x.sort_unstable_by(|&a, &b| bodies[a].x.total_cmp(&bodies[b].x));
    }
    let widest = bodies.iter().map(|b| b.width).fold(0.0, f64::max);
    let mut nearby = Vec::new();
    for (i, &body) in bodies.iter().enumerate() {
        let tail = &bodies[i + 1..];
        if !by_x.is_empty() && tail.len() > 16 {
            // Compare differences exactly as in the overlap test. Computing
            // x ± reach first could round inward at large world coordinates.
            let reach = (body.width + widest) * 0.5 + 0.2;
            let start = by_x.partition_point(|&j| bodies[j].x - body.x <= -reach);
            let end = by_x.partition_point(|&j| bodies[j].x - body.x < reach);
            // A dense group is cheaper to visit directly than to sort again.
            if end - start < tail.len() {
                nearby.clear();
                nearby.extend(by_x[start..end].iter().copied().filter(|&j| j > i));
                nearby.sort_unstable();
                for &j in &nearby {
                    visit(body, bodies[j]);
                }
                continue;
            }
        }
        for &other in tail {
            visit(body, other);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valkyria_nbt::commands_and_loot::JavaRandom;

    #[test]
    fn contact_index_preserves_pair_order_and_prunes_sparse_groups() {
        for (size, spacing, origin) in [
            (12, 0.2, 0.0), (48, 0.0, -20.0), (97, 0.17, 29_999_900.0), (512, 0.7, -180.0),
        ] {
            let bodies: Vec<_> = (0..size).map(|i| Contact {
                index: i * 2,
                x: origin + ((i * 73) % size) as f64 * spacing,
                width: if i % 19 == 0 { 4.25 } else { 0.6 },
                height: 1.8,
            }).collect();
            let overlaps = |a: Contact, b: Contact| (b.x - a.x).abs() < (a.width + b.width) * 0.5 + 0.2;
            let mut reference = Vec::new();
            for (i, &a) in bodies.iter().enumerate() {
                for &b in &bodies[i + 1..] {
                    if overlaps(a, b) {
                        reference.push((a.index, b.index));
                    }
                }
            }
            let mut actual = Vec::new();
            let mut visits = 0;
            visit_pairs(&bodies, |a, b| {
                visits += 1;
                if overlaps(a, b) {
                    actual.push((a.index, b.index));
                }
            });
            assert_eq!(actual, reference);
            if size == 512 {
                assert!(visits < size * 16);
            }
        }
    }

    fn test_world(positions: &[(i32, f64)]) -> ServerWorld {
        let mut world = ServerWorld::new(
            IntegratedServerConfig { superflat: true, ..Default::default() },
            std::sync::Arc::new(SuperflatChunkProvider),
            None,
        );
        let mut next = 100;
        let players = Players::new();
        for &(dim, x) in positions {
            spawn_server_mob_in_dim_plain(
                54, dim, x, 4., 0., &mut world, &players, &mut next,
            ).unwrap();
        }
        world
    }


    #[test]
    fn crowd_impulses_match_ordered_pairs_for_riders_and_mixed_hitboxes() {
        let mut world = test_world(&vec![(0, 0.); 800]);
        let mut active = std::mem::take(&mut world.mobs);
        for width in [2., 19., 96.] {
            let mut rng = JavaRandom::new(456);
            let mut contacts = Vec::new();
            for (index, m) in active.iter_mut().enumerate() {
                m.x = 29_999_800. + rng.next_double() * width;
                m.y = rng.next_double() * 3.;
                m.z = rng.next_double() * width;
                m.vx = rng.next_double() - 0.5;
                m.vz = rng.next_double() - 0.5;
                m.dimension = i32::from(index % 7 == 0);
                m.rider_conn_id = (index % 11 == 0).then_some(1);
                if index % 17 != 0 {
                    contacts.push(Contact {
                        index,
                        x: m.x,
                        width: if index % 19 == 0 { 4.25 } else { 0.6 },
                        height: if index % 5 == 0 { 0.9 } else { 1.8 },
                    });
                }
            }
            let mut reference = active.clone();
            push_pairs(&contacts, &mut reference);
            let mut by_x: Vec<_> = (0..contacts.len()).collect();
            by_x.sort_unstable_by(|&a, &b| contacts[a].x.total_cmp(&contacts[b].x));
            let index = ContactIndex { contacts: &contacts, by_x, widest: 4.25 };
            let mut output: Vec<_> = contacts.iter().map(|&body| {
                let m = &active[body.index];
                (body, m.vx, m.vz)
            }).collect();
            for batch in output.chunks_mut(97) {
                index.update(&active, batch);
            }
            for (body, x, z) in output {
                let expected = &reference[body.index];
                assert_eq!([x.to_bits(), z.to_bits()], [expected.vx.to_bits(), expected.vz.to_bits()]);
            }
        }
    }

    #[test]
    #[ignore = "local mob movement benchmark"]
    fn benchmark_mob_contacts() {
        use std::hash::{DefaultHasher, Hash, Hasher};
        for (size, width) in [(48, 16), (160, 12), (400, 18), (512, 96), (1024, 24), (2048, 24), (384, 2)] {
            let positions = vec![(0, 0.); size];
            let mut world = test_world(&positions);
            let mut mobs = std::mem::take(&mut world.mobs);
            let mut rng = JavaRandom::new(189);
            for m in &mut mobs {
                m.x = rng.next_double() * width as f64;
                m.z = rng.next_double() * width as f64;
                m.vx = rng.next_double() - 0.5;
                m.vz = rng.next_double() - 0.5;
            }
            let mut times = Vec::new();
            for _ in 0..55 {
                let t = std::time::Instant::now();
                std::hint::black_box(snapshot_and_push(&world, &mut mobs, &[]));
                times.push(t.elapsed().as_nanos());
                for m in &mut mobs {
                    m.x += m.vx * 0.001;
                    m.z += m.vz * 0.001;
                }
            }
            let mut digest = DefaultHasher::new();
            for m in mobs {
                [m.x, m.z, m.vx, m.vz].map(f64::to_bits).hash(&mut digest);
            }
            times[5..].sort_unstable();
            eprintln!("contacts size={size} width={width} p50={} p95={} hash={:016x}",
                times[30], times[52], digest.finish());
        }
    }

    #[test]
    fn rider_still_pushes_neighbors_but_ignores_impulses() {
        let mut world = test_world(&[(0, 0.), (0, 0.25), (0, -0.5), (1, 0.1)]);
        let mut active = std::mem::take(&mut world.mobs);
        active[1].rider_conn_id = Some(2);
        world.mob_extra.entry(102).or_default().death_ticks = 1;
        let (player, _rx) = crate::tests::test_player(1, 10, "Player", 0, 0., 4., 0.25);
        let players = Players::from([(1, player)]);
        let snaps = snapshot_and_push(&world, &mut active, &snapshot_players(&players));
        assert_eq!(snaps.iter().map(|m| m.entity_id).collect::<Vec<_>>(), [100, 101, 103]);
        // The mount pushes along X and the player along Z.
        let impulse = -0.5 * 0.05000000074505806;
        assert_eq!((active[0].vx, active[0].vz), (impulse, impulse));
        assert!(active[1..].iter().all(|mob| mob.vx == 0. && mob.vz == 0.));
    }

    #[test]
    fn despawn_preserves_survivor_order_and_seeded_draws() {
        let mut world = test_world(&[(0, 200.), (0, 200.), (0, 200.), (1, 200.), (0, 5.)]);
        let mut players = Players::new();
        for extra in world.mob_extra.values_mut() {
            extra.idle_ticks = 601;
        }
        world.mobs[0].custom_name = Some("Named".into());
        world.mobs[2].no_ai = true;
        let (player, _rx) = crate::tests::test_player(1, 10, "Player", 0, 0., 4., 0.);
        players.insert(1, player);
        world.rng = JavaRandom::new(871);
        let mut control = JavaRandom::new(871);
        // The named mob and the one in another dimension skip the roll.
        for _ in 0..3 {
            control.next_int(800);
        }
        despawn_distant_mobs(&mut world, &players, &snapshot_players(&players));
        assert_eq!(world.rng.next_int(1_000_000), control.next_int(1_000_000));
        assert_eq!(world.mobs.iter().map(|m| m.entity_id).collect::<Vec<_>>(), [100, 102, 103, 104]);
        assert!(!world.mob_extra.contains_key(&101));
    }
}
