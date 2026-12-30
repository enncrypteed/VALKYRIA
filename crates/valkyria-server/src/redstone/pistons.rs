use std::collections::{HashMap, HashSet};

use valkyria_core::BlockPos;

use crate::*;
/// Finalize and remove an active `ServerMovingPiston` at `(dim, pos)` immediately
/// (matches vanilla `TileEntityPiston.clearPistonTileEntity`, `TileEntityPiston.java:95-105`).
/// Returns `true` if a moving piston block `36` was finalized into its stored state.
pub(super) fn clear_moving_piston_at(
    dimension: i32,
    pos: BlockPos,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
) -> bool {
    if let Some(idx) = world
        .moving_pistons
        .iter()
        .position(|mp| mp.dimension == dimension && mp.pos == pos)
    {
        let mp = world.moving_pistons.remove(idx);
        if (world.get_block_in_dim(dimension, pos) >> 4) == 36 {
            world.set_and_broadcast_block(dimension, pos, mp.stored_state, players);
            return true;
        }
    }
    false
}

/// Collision-safe single-axis displacement for non-slime piston pushing (`Entity.moveEntity`),
/// preventing entities from clipping into solid walls.
fn clamp_piston_push_axis(
    dimension: i32,
    e_min: [f64; 3],
    e_max: [f64; 3],
    dx: i32,
    dy: i32,
    dz: i32,
    move_amount: f64,
    world: &mut ServerWorld,
) -> (f64, f64, f64) {
    let mut ox = f64::from(dx) * move_amount;
    let mut oy = f64::from(dy) * move_amount;
    let mut oz = f64::from(dz) * move_amount;
    let sweep_min = [
        e_min[0].min(e_min[0] + ox),
        e_min[1].min(e_min[1] + oy),
        e_min[2].min(e_min[2] + oz),
    ];
    let sweep_max = [
        e_max[0].max(e_max[0] + ox),
        e_max[1].max(e_max[1] + oy),
        e_max[2].max(e_max[2] + oz),
    ];
    let bx0 = (sweep_min[0].floor() as i32) - 1;
    let bx1 = (sweep_max[0].floor() as i32) + 1;
    let by0 = ((sweep_min[1].floor() as i32) - 1).max(0);
    let by1 = ((sweep_max[1].floor() as i32) + 1).min(255);
    let bz0 = (sweep_min[2].floor() as i32) - 1;
    let bz1 = (sweep_max[2].floor() as i32) + 1;
    for by in by0..=by1 {
        for bx in bx0..=bx1 {
            for bz in bz0..=bz1 {
                let block_pos = BlockPos::new(bx, by, bz);
                let block_state = world.get_block_in_dim(dimension, block_pos);
                let block_id = block_state >> 4;
                if block_id == 0 || block_id == 36 {
                    continue;
                }
                let Some((bmin, bmax)) = block_collision_box(block_id, block_state & 0x0F, block_pos) else {
                    continue;
                };
                if dx != 0
                    && e_max[1] > bmin[1]
                    && e_min[1] < bmax[1]
                    && e_max[2] > bmin[2]
                    && e_min[2] < bmax[2]
                {
                    if ox > 0.0 && e_max[0] <= bmin[0] + 1e-4 {
                        ox = ox.min((bmin[0] - e_max[0]).max(0.0));
                    } else if ox < 0.0 && e_min[0] >= bmax[0] - 1e-4 {
                        ox = ox.max((bmax[0] - e_min[0]).min(0.0));
                    }
                }
                if dy != 0
                    && e_max[0] > bmin[0]
                    && e_min[0] < bmax[0]
                    && e_max[2] > bmin[2]
                    && e_min[2] < bmax[2]
                {
                    if oy > 0.0 && e_max[1] <= bmin[1] + 1e-4 {
                        oy = oy.min((bmin[1] - e_max[1]).max(0.0));
                    } else if oy < 0.0 && e_min[1] >= bmax[1] - 1e-4 {
                        oy = oy.max((bmax[1] - e_min[1]).min(0.0));
                    }
                }
                if dz != 0
                    && e_max[0] > bmin[0]
                    && e_min[0] < bmax[0]
                    && e_max[1] > bmin[1]
                    && e_min[1] < bmax[1]
                {
                    if oz > 0.0 && e_max[2] <= bmin[2] + 1e-4 {
                        oz = oz.min((bmin[2] - e_max[2]).max(0.0));
                    } else if oz < 0.0 && e_min[2] >= bmax[2] - 1e-4 {
                        oz = oz.max((bmax[2] - e_min[2]).min(0.0));
                    }
                }
            }
        }
    }
    (ox, oy, oz)
}

/// A slime launch replaces just the velocity component along the piston axis.
fn launch_velocity(
    direction: [f64; 3],
    [vx, vy, vz]: [&mut f64; 3],
) -> [f64; 3] {
    for (speed, component) in [&mut *vx, &mut *vy, &mut *vz].into_iter().zip(direction) {
        if component != 0.0 {
            *speed = component;
        }
    }
    [*vx, *vy, *vz]
}

/// Ordinary pushes stop at solid blocks. Extending slime pistons launch
/// entities instead (TileEntityPiston.java:58–93).
fn push_entities_for_moving_piston(
    mp: &ServerMovingPiston,
    eval_progress: f32,
    move_amount: f64,
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
) {
    let Some((dx, dy, dz)) = piston_facing_offset(mp.facing) else {
        return;
    };
    let stored_block_id = mp.stored_state >> 4;
    let stored_meta = mp.stored_state & 0x0F;
    if stored_block_id == 0 || stored_block_id == 36 {
        return;
    }
    let Some((bmin, bmax)) = block_collision_box(stored_block_id, stored_meta, mp.pos) else {
        return;
    };
    let offset_t = if mp.extending {
        1.0 - f64::from(eval_progress)
    } else {
        f64::from(eval_progress) - 1.0
    };
    let direction = [f64::from(dx), f64::from(dy), f64::from(dz)];
    let (mut p_min, mut p_max) = (bmin, bmax);
    for (axis, component) in direction.into_iter().enumerate() {
        if component < 0.0 {
            p_min[axis] -= component * offset_t;
        } else {
            p_max[axis] -= component * offset_t;
        }
        if p_min[axis] > p_max[axis] {
            std::mem::swap(&mut p_min[axis], &mut p_max[axis]);
        }
    }
    let is_slime_launch = stored_block_id == 165 && mp.extending;

    // Send players their own velocity first. Other clients receive position
    // updates after the mutable player iteration finishes.
    let mut pushed_players: Vec<(u64, i32, f64, f64, f64, f32, f32, bool)> = Vec::new();
    for p in players.values_mut() {
        if p.is_dead || p.gamemode == 3 || p.dimension != mp.dimension {
            continue;
        }
        let e_min = [p.x - 0.3, p.y, p.z - 0.3];
        let e_max = [p.x + 0.3, p.y + 1.8, p.z + 0.3];
        if aabb_intersects(e_min, e_max, p_min, p_max) {
            if is_slime_launch {
                if dy > 0 {
                    p.fall_distance = 0.0;
                    p.on_ground = false;
                }
                let pex = world.player_extra.entry(p.conn_id).or_default();
                let [nvx, nvy, nvz] = launch_velocity(direction, [&mut pex.vx, &mut pex.vy, &mut pex.vz]);
                p.send(pkt_entity_velocity(p.entity_id, nvx, nvy, nvz));
            } else {
                let (ox, oy, oz) = clamp_piston_push_axis(
                    mp.dimension,
                    e_min,
                    e_max,
                    dx,
                    dy,
                    dz,
                    move_amount,
                    world,
                );
                p.x += ox;
                p.y += oy;
                p.z += oz;
                p.send(pkt_entity_velocity(p.entity_id, ox, oy, oz));
                pushed_players.push((
                    p.conn_id,
                    p.entity_id,
                    p.x,
                    p.y,
                    p.z,
                    p.yaw,
                    p.pitch,
                    p.on_ground,
                ));
            }
        }
    }
    for (cid, eid, x, y, z, yaw, pitch, on_ground) in pushed_players {
        broadcast_dim_except(
            players,
            mp.dimension,
            cid,
            &pkt_entity_teleport(eid, x, y, z, yaw, pitch, on_ground),
        );
    }

    // The entity collections use distinct concrete types. Snapshot each group
    // before moving it because collision checks can load chunks and spawn mobs.
    // The call order below determines the order of the outgoing packets.
    macro_rules! push_group {
        ($field:ident, $entity:ident, $size:expr, $pose:expr, $velocity:expr $(, $on_contact:block)?) => {{
            let contacts: Vec<_> = world.$field.iter().enumerate()
                .filter(|(_, entity)| entity.dimension == mp.dimension)
                .filter_map(|(index, $entity)| {
                    let (half_width, height) = $size;
                    let min = [$entity.x - half_width, $entity.y, $entity.z - half_width];
                    let max = [$entity.x + half_width, $entity.y + height, $entity.z + half_width];
                    aabb_intersects(min, max, p_min, p_max).then_some((index, min, max))
                })
                .collect();
            for (index, min, max) in contacts {
                let offset = (!is_slime_launch).then(|| {
                    clamp_piston_push_axis(mp.dimension, min, max, dx, dy, dz, move_amount, world)
                });
                let $entity = &mut world.$field[index];
                $($on_contact)?
                let packet = if let Some((ox, oy, oz)) = offset {
                    $entity.x += ox;
                    $entity.y += oy;
                    $entity.z += oz;
                    let (yaw, pitch, grounded) = $pose;
                    pkt_entity_teleport($entity.entity_id, $entity.x, $entity.y, $entity.z, yaw, pitch, grounded)
                } else {
                    let [vx, vy, vz] = $velocity;
                    pkt_entity_velocity($entity.entity_id, vx, vy, vz)
                };
                broadcast_dim(players, mp.dimension, &packet);
            }
        }};
    }

    push_group!(
        mobs, mob,
        {
            let size = world.mob_extra.get(&mob.entity_id).map_or(1, |e| e.slime_size.max(1));
            let (width, height) = mob_hitbox_size(mob.mob_type, mob.is_baby, size);
            (width * 0.5, height)
        },
        (mob.yaw, mob.pitch, mob.on_ground),
        {
            if dy > 0 {
                mob.on_ground = false;
            }
            launch_velocity(direction, [&mut mob.vx, &mut mob.vy, &mut mob.vz])
        }
    );
    push_group!(
        dropped_items, item, (0.125, 0.25), (0.0, 0.0, false),
        launch_velocity(direction, [&mut item.vx, &mut item.vy, &mut item.vz])
    );
    push_group!(
        primed_tnts, tnt, (0.49, 0.98), (0.0, 0.0, false),
        launch_velocity(direction, [&mut tnt.vx, &mut tnt.vy, &mut tnt.vz])
    );
    push_group!(
        vehicles, vehicle,
        if vehicle.kind == VehicleKind::Boat { (0.75, 0.6) } else { (0.49, 0.7) },
        (vehicle.yaw, 0.0, false),
        launch_velocity(direction, [&mut vehicle.vx, &mut vehicle.vy, &mut vehicle.vz])
    );
    // Armor stands have no stored velocity. Only send the launch packet.
    push_group!(
        armor_stands, stand,
        {
            if stand.marker {
                return None;
            }
            if stand.small { (0.125, 0.9875) } else { (0.25, 1.975) }
        },
        (stand.yaw, 0.0, false),
        direction
    );
    push_group!(
        projectiles, projectile,
        {
            let half_width = if projectile.kind == ProjectileKind::Arrow { 0.25 } else { 0.125 };
            (half_width, half_width * 2.0)
        },
        (projectile.yaw, projectile.pitch, false),
        launch_velocity(direction, [&mut projectile.vx, &mut projectile.vy, &mut projectile.vz]),
        {
            projectile.in_ground = false;
            projectile.stuck_block = None;
        }
    );
    push_group!(
        xp_orbs, orb, (0.25, 0.5), (0.0, 0.0, false),
        launch_velocity(direction, [&mut orb.vx, &mut orb.vy, &mut orb.vz])
    );
    push_group!(
        falling_blocks, block, (0.49, 0.98), (0.0, 0.0, false),
        launch_velocity(direction, [&mut block.vx, &mut block.vy, &mut block.vz])
    );
}

/// Advance all active server-side `TileEntityPiston` (Block `36`) animations at 20 TPS
/// (`TileEntityPiston.java:108-128`): steps `progress` by `+0.5` per tick (`0.0 -> 0.5 -> 1.0`),
/// pushes/launches overlapping entities, and when `last_progress >= 1.0` finalizes Block `36`
/// to `stored_state`, broadcasts `S23 BlockChange`, and triggers `on_block_changed_in_dim`.
pub(crate) fn tick_moving_pistons(
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
    next_entity_id: &mut i32,
) {
    if world.moving_pistons.is_empty() {
        return;
    }
    let active = std::mem::take(&mut world.moving_pistons);
    let mut survivors = Vec::with_capacity(active.len());
    let mut finalized: Vec<(i32, BlockPos)> = Vec::new();

    for mut mp in active {
        if (world.get_block_in_dim(mp.dimension, mp.pos) >> 4) != 36 {
            continue;
        }
        mp.last_progress = mp.progress;
        if mp.last_progress >= 1.0 {
            push_entities_for_moving_piston(&mp, 1.0, 0.25, world, players);
            if (world.get_block_in_dim(mp.dimension, mp.pos) >> 4) == 36 {
                world.set_and_broadcast_block(mp.dimension, mp.pos, mp.stored_state, players);
                finalized.push((mp.dimension, mp.pos));
            }
        } else {
            mp.progress = (mp.progress + 0.5).min(1.0);
            if mp.extending {
                let move_amt = f64::from(mp.progress - mp.last_progress) + 0.0625;
                push_entities_for_moving_piston(&mp, mp.progress, move_amt, world, players);
            }
            survivors.push(mp);
        }
    }

    world.moving_pistons = survivors;

    for (dim, pos) in finalized {
        on_block_changed_in_dim(dim, pos, world, players, next_entity_id);
    }
}

/// Check if a block state cannot be pushed or pulled by a Piston
/// (Obsidian, Bedrock, Anvil `145`, non-destroy TileEntities, Extended Piston).
#[inline]
pub(crate) fn is_piston_immovable(st_val: u16) -> bool {
    let block_id = st_val >> 4;
    let m = st_val & 0x0F;
    matches!(
        block_id,
        7 | 23 | 25 | 34 | 36 | 49 | 52 | 54 | 61 | 62 | 63 | 68 | 84 | 90 | 116 | 117 | 119
            | 120 | 130 | 137 | 138 | 145 | 146 | 151 | 154 | 158 | 166 | 176 | 177 | 178
    ) || ((block_id == 29 || block_id == 33) && (m & 8) != 0)
}

/// `Block.getMobilityFlag() == 1` (`EnumPushReaction.DESTROY`):
/// blocks popped/broken (dropping loot) when pushed by a Piston, and never pulled by a Sticky Piston.
/// Note: Carpet (`171`) has mobility flag 0 (`Material.carpet`) and IS pushable in vanilla 1.8.9.
#[inline]
pub(crate) fn is_piston_destroyed_block(block_id: u16) -> bool {
    matches!(
        block_id,
        6 | 8..=11
            | 18
            | 26
            | 30..=32
            | 37..=40
            | 50
            | 51
            | 55
            | 59
            | 64
            | 65
            | 69
            | 70
            | 71
            | 72
            | 75..=78
            | 81
            | 83
            | 86
            | 91..=94
            | 103..=106
            | 111
            | 115
            | 122
            | 127
            | 131
            | 132
            | 140..=144
            | 147..=150
            | 161
            | 175
            | 193..=197
    )
}

/// Vanilla 1.8.9 `BlockPistonStructureHelper` BFS: returns `(to_move, to_destroy)` for a Piston push/pull.
/// - Only Slime Blocks (`bid == 165`) pull their 6 orthogonal movable neighbors (`BlockPistonStructureHelper.java:149`);
///   pushing a regular non-slime block past a Slime Block does NOT grab the Slime Block sideways.
/// - When `allow_destroy` is `true` (extending), `is_piston_destroyed_block` blocks (including Tall Grass, Vines,
///   Snow Layers, Fire, and Fluids) are collected into `to_destroy` rather than silently overwritten!
pub(crate) fn collect_piston_plan(
    dimension: i32,
    start: BlockPos,
    dir: (i32, i32, i32),
    piston_pos: BlockPos,
    ignore_pos: Option<BlockPos>,
    allow_destroy: bool,
    world: &mut ServerWorld,
) -> Option<(Vec<(BlockPos, u16)>, Vec<(BlockPos, u16)>)> {
    if !(0..256).contains(&start.y) || !world.world_border.contains_block_in_dim(dimension, start) {
        return None;
    }
    let start_st = world.get_block_in_dim(dimension, start);
    let start_id = start_st >> 4;
    if start_id == 0 {
        return Some((Vec::new(), Vec::new()));
    }
    if is_piston_destroyed_block(start_id) {
        return if allow_destroy {
            Some((Vec::new(), vec![(start, start_st)]))
        } else {
            None
        };
    }
    if is_piston_immovable(start_st) {
        return None;
    }

    let mut visited: HashSet<BlockPos> = HashSet::new();
    let mut destroy_set: HashSet<BlockPos> = HashSet::new();
    let mut queue: VecDeque<BlockPos> = VecDeque::new();
    let mut cluster: Vec<(BlockPos, u16)> = Vec::new();
    let mut to_destroy: Vec<(BlockPos, u16)> = Vec::new();

    visited.insert(start);
    queue.push_back(start);

    while let Some(p) = queue.pop_front() {
        if !(0..256).contains(&p.y)
            || !world.world_border.contains_block_in_dim(dimension, p)
            || p == piston_pos
            || Some(p) == ignore_pos
        {
            return None;
        }
        let block_state = world.get_block_in_dim(dimension, p);
        let block_id = block_state >> 4;
        if block_id == 0 {
            continue;
        }
        if is_piston_destroyed_block(block_id) {
            if allow_destroy {
                if destroy_set.insert(p) {
                    to_destroy.push((p, block_state));
                }
                continue;
            }
            return None;
        }
        if is_piston_immovable(block_state) {
            return None;
        }
        cluster.push((p, block_state));
        if cluster.len() > 12 {
            return None;
        }

        // Block directly in front along movement direction must also move (unless air, destroyable, or ignored piston head)
        let next = BlockPos::new(p.x + dir.0, p.y + dir.1, p.z + dir.2);
        if !(0..256).contains(&next.y)
            || !world.world_border.contains_block_in_dim(dimension, next)
            || next == piston_pos
        {
            return None;
        }
        if Some(next) != ignore_pos {
            let next_st = world.get_block_in_dim(dimension, next);
            let next_id = next_st >> 4;
            if next_id != 0 {
                if is_piston_destroyed_block(next_id) {
                    if allow_destroy {
                        if destroy_set.insert(next) {
                            to_destroy.push((next, next_st));
                        }
                    } else {
                        return None;
                    }
                } else if is_piston_immovable(next_st) {
                    return None;
                } else if visited.insert(next) {
                    queue.push_back(next);
                }
            }
        }

        // Slime Block (165): ONLY Slime Blocks pull their 6 orthogonal movable neighbors (`BlockPistonStructureHelper.java:149`).
        if block_id == 165 {
            for (ax, ay, az) in [
                (1, 0, 0),
                (-1, 0, 0),
                (0, 1, 0),
                (0, -1, 0),
                (0, 0, 1),
                (0, 0, -1),
            ] {
                let adj = BlockPos::new(p.x + ax, p.y + ay, p.z + az);
                if !(0..256).contains(&adj.y) || adj == piston_pos || Some(adj) == ignore_pos {
                    continue;
                }
                let adj_st = world.get_block_in_dim(dimension, adj);
                let adj_id = adj_st >> 4;
                if adj_id == 0
                    || is_piston_immovable(adj_st)
                    || is_piston_destroyed_block(adj_id)
                {
                    continue;
                }
                if visited.insert(adj) {
                    queue.push_back(adj);
                }
            }
        }
    }

    // Verify every block's destination is inside the cluster, ignored (retracting head), destroyable, or air.
    for &(p, _) in &cluster {
        let dst = BlockPos::new(p.x + dir.0, p.y + dir.1, p.z + dir.2);
        if !(0..256).contains(&dst.y) || dst == piston_pos {
            return None;
        }
        if visited.contains(&dst) || Some(dst) == ignore_pos || destroy_set.contains(&dst) {
            continue;
        }
        let dst_st = world.get_block_in_dim(dimension, dst);
        let dst_id = dst_st >> 4;
        if dst_id != 0 {
            if allow_destroy && is_piston_destroyed_block(dst_id) {
                if destroy_set.insert(dst) {
                    to_destroy.push((dst, dst_st));
                }
            } else {
                return None;
            }
        }
    }

    Some((cluster, to_destroy))
}
