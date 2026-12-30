//! Minecraft 1.8.9 `PhysicsWorld` bridge for [`ClientWorld`] and exact 3D voxel DDA block raycasting.

use valkyria_core::{BlockPos, ChunkPos, Face, jmath};
use valkyria_physics::{Aabb, PhysicsWorld, vehicles::VehicleAabb};

use crate::block_registry::is_stairs_id;
use crate::block_shapes::{
    BlockStateLookup, can_fence_connect, can_pane_connect, connections, selection_bounds_for_block,
};
use crate::{BlockShape, ClientWorld, block_props, blocks};

/// Result of a voxel DDA block raycast ([`raycast_blocks`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockHit {
    /// Integer coordinates of the hit block.
    pub pos: BlockPos,
    /// Face of the block through which the ray entered.
    pub face: Face,
    /// Exact world-space impact coordinates along the ray.
    pub hit_pos: [f64; 3],
    /// Euclidean distance from the ray origin to `hit_pos`.
    pub distance: f64,
}

#[inline]
fn push_if_intersects(aabb: Aabb, query: Aabb, out: &mut Vec<Aabb>) {
    if aabb.intersects(&query) {
        out.push(aabb);
    }
}

#[inline]
fn is_same_stair(world: &impl BlockStateLookup, x: i32, y: i32, z: i32, self_meta: u8) -> bool {
    let state = world.lookup_block_state(x, y, z);
    is_stairs_id(blocks::block_id(state)) && (blocks::meta(state) & 7) == (self_meta & 7)
}

#[inline]
fn stair_facing_same_half(
    world: &impl BlockStateLookup,
    x: i32,
    y: i32,
    z: i32,
    upside_down: bool,
) -> Option<u8> {
    let state = world.lookup_block_state(x, y, z);
    if is_stairs_id(blocks::block_id(state)) {
        let nm = blocks::meta(state);
        if ((nm & 4) != 0) == upside_down {
            return Some(nm & 3);
        }
    }
    None
}

/// Exact vanilla 1.8.9 `BlockStairs` collision / sub-block raycast AABBs:
/// - Base half slab (`setBaseCollisionBounds`)
/// - Upper/lower step (`func_176306_h`), shrunk to 1/4 block on outer corners
/// - Optional 3rd 1/4-block inner-corner step (`func_176304_i`), present only when not an outer corner
#[inline]
fn stair_sub_boxes(
    world: &impl BlockStateLookup,
    x: i32,
    y: i32,
    z: i32,
    meta: u8,
) -> (Aabb, Aabb, Option<Aabb>) {
    let fx = x as f64;
    let fy = y as f64;
    let fz = z as f64;
    let upside_down = (meta & 4) != 0;
    let facing = meta & 3; // 0 = East, 1 = West, 2 = South, 3 = North

    let (base_min_y, base_max_y, step_min_y, step_max_y) = if upside_down {
        (fy + 0.5, fy + 1.0, fy, fy + 0.5)
    } else {
        (fy, fy + 0.5, fy + 0.5, fy + 1.0)
    };

    let base_bb = Aabb::from_raw(fx, base_min_y, fz, fx + 1.0, base_max_y, fz + 1.0);

    // `BlockStairs.func_176306_h`:
    let mut min_x = 0.0_f64;
    let mut max_x = 1.0_f64;
    let mut min_z = 0.0_f64;
    let mut max_z = 0.5_f64;
    let mut not_outer = true;

    match facing {
        // East (+X)
        0 => {
            min_x = 0.5;
            max_z = 1.0;
            if let Some(nf) = stair_facing_same_half(world, x + 1, y, z, upside_down) {
                if nf == 3 && !is_same_stair(world, x, y, z + 1, meta) {
                    max_z = 0.5;
                    not_outer = false;
                } else if nf == 2 && !is_same_stair(world, x, y, z - 1, meta) {
                    min_z = 0.5;
                    not_outer = false;
                }
            }
        }
        // West (-X)
        1 => {
            max_x = 0.5;
            max_z = 1.0;
            if let Some(nf) = stair_facing_same_half(world, x - 1, y, z, upside_down) {
                if nf == 3 && !is_same_stair(world, x, y, z + 1, meta) {
                    max_z = 0.5;
                    not_outer = false;
                } else if nf == 2 && !is_same_stair(world, x, y, z - 1, meta) {
                    min_z = 0.5;
                    not_outer = false;
                }
            }
        }
        // South (+Z)
        2 => {
            min_z = 0.5;
            max_z = 1.0;
            if let Some(nf) = stair_facing_same_half(world, x, y, z + 1, upside_down) {
                if nf == 1 && !is_same_stair(world, x + 1, y, z, meta) {
                    max_x = 0.5;
                    not_outer = false;
                } else if nf == 0 && !is_same_stair(world, x - 1, y, z, meta) {
                    min_x = 0.5;
                    not_outer = false;
                }
            }
        }
        // North (-Z)
        _ => {
            if let Some(nf) = stair_facing_same_half(world, x, y, z - 1, upside_down) {
                if nf == 1 && !is_same_stair(world, x + 1, y, z, meta) {
                    max_x = 0.5;
                    not_outer = false;
                } else if nf == 0 && !is_same_stair(world, x - 1, y, z, meta) {
                    min_x = 0.5;
                    not_outer = false;
                }
            }
        }
    }

    let step_bb = Aabb::from_raw(
        fx + min_x,
        step_min_y,
        fz + min_z,
        fx + max_x,
        step_max_y,
        fz + max_z,
    );

    // `BlockStairs.func_176304_i` (only evaluated when `not_outer == true`):
    let inner_bb = if not_outer {
        let mut imin_x = 0.0_f64;
        let mut imax_x = 0.5_f64;
        let mut imin_z = 0.5_f64;
        let mut imax_z = 1.0_f64;
        let mut has_inner = false;

        match facing {
            // East (+X): check West neighbor
            0 => {
                if let Some(nf) = stair_facing_same_half(world, x - 1, y, z, upside_down) {
                    if nf == 3 && !is_same_stair(world, x, y, z - 1, meta) {
                        imin_z = 0.0;
                        imax_z = 0.5;
                        has_inner = true;
                    } else if nf == 2 && !is_same_stair(world, x, y, z + 1, meta) {
                        imin_z = 0.5;
                        imax_z = 1.0;
                        has_inner = true;
                    }
                }
            }
            // West (-X): check East neighbor
            1 => {
                if let Some(nf) = stair_facing_same_half(world, x + 1, y, z, upside_down) {
                    imin_x = 0.5;
                    imax_x = 1.0;
                    if nf == 3 && !is_same_stair(world, x, y, z - 1, meta) {
                        imin_z = 0.0;
                        imax_z = 0.5;
                        has_inner = true;
                    } else if nf == 2 && !is_same_stair(world, x, y, z + 1, meta) {
                        imin_z = 0.5;
                        imax_z = 1.0;
                        has_inner = true;
                    }
                }
            }
            // South (+Z): check North neighbor
            2 => {
                if let Some(nf) = stair_facing_same_half(world, x, y, z - 1, upside_down) {
                    imin_z = 0.0;
                    imax_z = 0.5;
                    if nf == 1 && !is_same_stair(world, x - 1, y, z, meta) {
                        has_inner = true;
                    } else if nf == 0 && !is_same_stair(world, x + 1, y, z, meta) {
                        imin_x = 0.5;
                        imax_x = 1.0;
                        has_inner = true;
                    }
                }
            }
            // North (-Z): check South neighbor
            _ => {
                if let Some(nf) = stair_facing_same_half(world, x, y, z + 1, upside_down) {
                    if nf == 1 && !is_same_stair(world, x - 1, y, z, meta) {
                        has_inner = true;
                    } else if nf == 0 && !is_same_stair(world, x + 1, y, z, meta) {
                        imin_x = 0.5;
                        imax_x = 1.0;
                        has_inner = true;
                    }
                }
            }
        }

        if has_inner {
            Some(Aabb::from_raw(
                fx + imin_x,
                step_min_y,
                fz + imin_z,
                fx + imax_x,
                step_max_y,
                fz + imax_z,
            ))
        } else {
            None
        }
    } else {
        None
    };

    (base_bb, step_bb, inner_bb)
}

/// Moving pistons use a single box for the stored block. Compound blocks
/// use their selection envelope, even when their collision pieces are taller.
fn single_collision_bounding_box(
    world: &impl BlockStateLookup,
    x: i32,
    y: i32,
    z: i32,
    state: u16,
) -> Option<Aabb> {
    let props = block_props(state);
    let id = props.id;
    if id == 0 || id == 36 || (!props.solid_collision && id != 78) {
        return None;
    }
    if is_stairs_id(id) || matches!(id, 34 | 85 | 101 | 102 | 113 | 117 | 118 | 120 | 154 | 160 | 188..=192) {
        return selection_bounds_for_block(world, x, y, z, state);
    }
    single_piece_bounds(world, x, y, z, state)
}

/// Bounds for a block with one solid piece. The caller has already checked
/// solid_collision, including the open gate and single snow layer rules.
fn single_piece_bounds(
    world: &impl BlockStateLookup,
    x: i32,
    y: i32,
    z: i32,
    state: u16,
) -> Option<Aabb> {
    let id = blocks::block_id(state);
    let mut bounds = match id {
        // Blocks that collide with the same shape used for selection.
        26 | 29 | 33 | 44 | 54 | 64 | 65 | 71 | 92..=94 | 96 | 111 | 116 | 122 | 126 | 127
        | 130 | 140 | 144..=146 | 149..=151 | 167 | 171 | 178 | 182 | 193..=197 => {
            return selection_bounds_for_block(world, x, y, z, state);
        }
        // Cacti, walls and closed gates keep the outline's horizontal extent.
        81 | 107 | 139 | 183..=187 => selection_bounds_for_block(world, x, y, z, state)?,
        _ => Aabb::unit_block(x, y, z),
    };
    let height = match id {
        // Collision is one layer below the visible snow surface, even at zero.
        78 => f64::from(blocks::meta(state) & 7) / 8.0,
        81 => 15.0 / 16.0,
        88 => 14.0 / 16.0,
        107 | 139 | 183..=187 => 1.5,
        _ => return Some(bounds),
    };
    bounds.max_y = f64::from(y) + height;
    Some(bounds)
}

/// Emits the exact vanilla 1.8.9 `BlockPistonMoving.getCollisionBoundingBox` AABB for Block `36`
/// (`BlockPistonMoving.java:121-200`, `TileEntityPiston.getProgress(0.0F)`):
/// uses `prev_progress`, computes `factor = extending ? (1 - p) : p`, starts from the stored
/// block's single `getCollisionBoundingBox`, and shifts ONLY `min` (if `offset < 0`) or `max`
/// (if `offset >= 0`) along `facing` before normalizing via `Aabb::new`.
fn push_moving_piston_aabbs(
    world: &impl BlockStateLookup,
    pos: BlockPos,
    query: Aabb,
    out: &mut Vec<Aabb>,
) {
    let Some(mp) = world.moving_piston_at(pos) else {
        return;
    };
    let stored_id = blocks::block_id(mp.stored_state);
    if stored_id == 0 || stored_id == 36 {
        return;
    }
    let Some(base) = single_collision_bounding_box(world, pos.x, pos.y, pos.z, mp.stored_state)
    else {
        return;
    };
    let factor = if mp.extending {
        1.0_f32 - mp.prev_progress
    } else {
        mp.prev_progress
    };
    let (dx, dy, dz) = match mp.facing {
        0 => (0_i32, -1_i32, 0_i32), // DOWN
        1 => (0, 1, 0),              // UP
        2 => (0, 0, -1),             // NORTH
        3 => (0, 0, 1),              // SOUTH
        4 => (-1, 0, 0),             // WEST
        5 => (1, 0, 0),              // EAST
        _ => (0, 0, 0),
    };
    let mut min_x = base.min_x;
    let mut min_y = base.min_y;
    let mut min_z = base.min_z;
    let mut max_x = base.max_x;
    let mut max_y = base.max_y;
    let mut max_z = base.max_z;
    if dx < 0 {
        min_x -= (dx as f32 * factor) as f64;
    } else {
        max_x -= (dx as f32 * factor) as f64;
    }
    if dy < 0 {
        min_y -= (dy as f32 * factor) as f64;
    } else {
        max_y -= (dy as f32 * factor) as f64;
    }
    if dz < 0 {
        min_z -= (dz as f32 * factor) as f64;
    } else {
        max_z -= (dz as f32 * factor) as f64;
    }
    let moved = Aabb::new(min_x, min_y, min_z, max_x, max_y, max_z);
    push_if_intersects(moved, query, out);
}

/// Pushes the exact 1.8.9 collision AABBs of a single block at `(x, y, z)` that intersect `query`
/// for a standard (non-Boat) entity.
#[inline]
pub fn push_block_collision_aabbs(
    world: &impl BlockStateLookup,
    x: i32,
    y: i32,
    z: i32,
    state: u16,
    query: Aabb,
    out: &mut Vec<Aabb>,
) {
    push_block_collision_aabbs_for_entity(world, x, y, z, state, query, false, out);
}

/// Pushes the exact 1.8.9 collision AABBs of a single block at `(x, y, z)` that intersect `query`,
/// handling entity-type collision exceptions (`BlockLilyPad` skips collision for `EntityBoat`).
#[allow(clippy::too_many_arguments)]
pub fn push_block_collision_aabbs_for_entity(
    world: &impl BlockStateLookup,
    x: i32,
    y: i32,
    z: i32,
    state: u16,
    query: Aabb,
    is_boat: bool,
    out: &mut Vec<Aabb>,
) {
    let props = block_props(state);
    let id = props.id;
    if id == 36 {
        push_moving_piston_aabbs(world, BlockPos::new(x, y, z), query, out);
        return;
    }
    if !props.solid_collision && id != 78 {
        return;
    }

    let meta = blocks::meta(state);
    let fx = x as f64;
    let fy = y as f64;
    let fz = z as f64;

    match id {
        // A piston head has a selectable plate and a separate shaft.
        34 => {
            if let Some(plate) = selection_bounds_for_block(world, x, y, z, state) {
                push_if_intersects(plate, query, out);
            }
            let core_bb = match meta & 7 {
                0 => Aabb::from_raw(fx + 0.375, fy + 0.25, fz + 0.375, fx + 0.625, fy + 1.0, fz + 0.625),
                1 => Aabb::from_raw(fx + 0.375, fy, fz + 0.375, fx + 0.625, fy + 0.75, fz + 0.625),
                2 => Aabb::from_raw(fx + 0.25, fy + 0.375, fz + 0.25, fx + 0.75, fy + 0.625, fz + 1.0),
                3 => Aabb::from_raw(fx + 0.25, fy + 0.375, fz, fx + 0.75, fy + 0.625, fz + 0.75),
                4 => Aabb::from_raw(fx + 0.375, fy + 0.25, fz + 0.25, fx + 0.625, fy + 0.75, fz + 1.0),
                5 => Aabb::from_raw(fx, fy + 0.375, fz + 0.25, fx + 0.75, fy + 0.625, fz + 0.75),
                _ => return,
            };
            push_if_intersects(core_bb, query, out);
        }

        // Fence arms meet at the central post. Emit north/south first.
        85 | 113 | 188..=192 => {
            let [north, south, west, east] = connections(world, x, y, z, |s| can_fence_connect(id, s));
            if north || south {
                let min_z = if north { 0.0 } else { 0.375 };
                let max_z = if south { 1.0 } else { 0.625 };
                push_if_intersects(
                    Aabb::from_raw(fx + 0.375, fy, fz + min_z, fx + 0.625, fy + 1.5, fz + max_z),
                    query,
                    out,
                );
            }
            if west || east || (!north && !south) {
                let min_x = if west { 0.0 } else { 0.375 };
                let max_x = if east { 1.0 } else { 0.625 };
                push_if_intersects(
                    Aabb::from_raw(fx + min_x, fy, fz + 0.375, fx + max_x, fy + 1.5, fz + 0.625),
                    query,
                    out,
                );
            }
        }

        // Isolated panes form a cross. Connected panes only reach toward
        // their neighbors, with the X strip preceding the Z strip.
        101 | 102 | 160 => {
            let [north, south, west, east] = connections(world, x, y, z, can_pane_connect);
            let isolated = !(north || south || west || east);
            let span = |negative: bool, positive: bool| match (negative, positive) {
                (false, false) if !isolated => None,
                (true, false) => Some((0.0, 0.5)),
                (false, true) => Some((0.5, 1.0)),
                _ => Some((0.0, 1.0)),
            };
            if let Some((lo, hi)) = span(west, east) {
                push_if_intersects(
                    Aabb::from_raw(fx + lo, fy, fz + 0.4375, fx + hi, fy + 1.0, fz + 0.5625),
                    query,
                    out,
                );
            }
            if let Some((lo, hi)) = span(north, south) {
                push_if_intersects(
                    Aabb::from_raw(fx + 0.4375, fy, fz + lo, fx + 0.5625, fy + 1.0, fz + hi),
                    query,
                    out,
                );
            }
        }

        _ if is_stairs_id(id) => {
            let (base_bb, step_bb, inner_bb) = stair_sub_boxes(world, x, y, z, meta);
            push_if_intersects(base_bb, query, out);
            push_if_intersects(step_bb, query, out);
            if let Some(extra_bb) = inner_bb {
                push_if_intersects(extra_bb, query, out);
            }
        }

        // Boats pass through lily pads.
        111 if is_boat => {}

        // Brewing stand (117): exact 1.8.9 `BlockBrewingStand.addCollisionBoxesToList` (rod + base).
        117 => {
            push_if_intersects(
                Aabb::from_raw(fx + 0.4375, fy, fz + 0.4375, fx + 0.5625, fy + 0.875, fz + 0.5625),
                query,
                out,
            );
            push_if_intersects(
                Aabb::from_raw(fx, fy, fz, fx + 1.0, fy + 0.125, fz + 1.0),
                query,
                out,
            );
        }

        // Cauldrons and hoppers share their four walls and differ only in floor height.
        118 | 154 => {
            let floor = if id == 118 { 0.3125 } else { 0.625 };
            for piece in [
                Aabb::from_raw(fx, fy, fz, fx + 1.0, fy + floor, fz + 1.0),
                Aabb::from_raw(fx, fy, fz, fx + 0.125, fy + 1.0, fz + 1.0),
                Aabb::from_raw(fx, fy, fz, fx + 1.0, fy + 1.0, fz + 0.125),
                Aabb::from_raw(fx + 0.875, fy, fz, fx + 1.0, fy + 1.0, fz + 1.0),
                Aabb::from_raw(fx, fy, fz + 0.875, fx + 1.0, fy + 1.0, fz + 1.0),
            ] {
                push_if_intersects(piece, query, out);
            }
        }

        // End portal frame (120): exact 1.8.9 `BlockEndPortalFrame.addCollisionBoxesToList`.
        120 => {
            let (base_bb, eye_bb) =
                crate::block_shapes::end_portal_frame_collision_boxes(x, y, z, meta);
            push_if_intersects(base_bb, query, out);
            if let Some(eye) = eye_bb {
                push_if_intersects(eye, query, out);
            }
        }

        _ => {
            if let Some(bounds) = single_piece_bounds(world, x, y, z, state) {
                push_if_intersects(bounds, query, out);
            }
        }
    }
}

/// Checks whether any block whose unit cell strictly intersects `bb` matches `pred(block_id)`.
fn any_block_id_in_aabb(world: &ClientWorld, bb: Aabb, pred: impl Fn(u16) -> bool) -> bool {
    if bb.has_nan() || bb.min_x >= bb.max_x || bb.min_y >= bb.max_y || bb.min_z >= bb.max_z {
        return false;
    }

    let min_x = jmath::floor_double(bb.min_x);
    let max_x = jmath::floor_double(bb.max_x + 1.0);
    let min_y = jmath::floor_double(bb.min_y).max(0);
    let max_y = jmath::floor_double(bb.max_y + 1.0).min(256);
    let min_z = jmath::floor_double(bb.min_z);
    let max_z = jmath::floor_double(bb.max_z + 1.0);

    if min_y >= max_y {
        return false;
    }

    for x in min_x..max_x {
        let cx = x >> 4;
        let lx = (x & 15) as usize;
        for z in min_z..max_z {
            let cz = z >> 4;
            let Some(chunk) = world.chunks.get(&ChunkPos::new(cx, cz)) else {
                continue;
            };
            let lz = (z & 15) as usize;
            for y in min_y..max_y {
                let state = chunk.get_block(lx, y as usize, lz);
                if state != blocks::AIR && pred(blocks::block_id(state)) {
                    return true;
                }
            }
        }
    }

    false
}

impl ClientWorld {
    /// Gather colliders for a player within a rectangular world border.
    /// The caller supplies the same block-column test as placement and digging.
    pub fn collect_bounded_aabbs(
        &self,
        query: Aabb,
        out: &mut Vec<Aabb>,
        inside: impl Fn(i32, i32) -> bool,
    ) {
        if query.has_nan() {
            return;
        }

        // Exact 1.8.9 `World.getCollidingBoundingBoxes` loop bounds
        // (`min_y = floor(query.min_y - 1.0)` captures 1.5-tall fences/walls directly below).
        let min_x = jmath::floor_double(query.min_x);
        let max_x = jmath::floor_double(query.max_x + 1.0);
        let bottom = jmath::floor_double(query.min_y - 1.0);
        let min_y = bottom.max(0);
        let top = jmath::floor_double(query.max_y + 1.0);
        let max_y = top.min(256);
        let min_z = jmath::floor_double(query.min_z);
        let max_z = jmath::floor_double(query.max_z + 1.0);

        if min_y >= max_y && inside(min_x, min_z) && inside(max_x.saturating_sub(1), max_z.saturating_sub(1)) {
            return;
        }

        for x in min_x..max_x {
            let cx = x >> 4;
            let lx = (x & 15) as usize;
            for z in min_z..max_z {
                let cz = z >> 4;
                let Some(chunk) = self.chunks.get(&ChunkPos::new(cx, cz)) else {
                    continue;
                };
                // The player collides with virtual full cubes in loaded columns
                // outside the border. Nothing is written to terrain or raycasts.
                if !inside(x, z) {
                    for y in bottom..top {
                        let (x, y, z) = (x as f64, y as f64, z as f64);
                        let cube = Aabb::from_raw(x, y, z, x + 1., y + 1., z + 1.);
                        push_if_intersects(cube, query, out);
                    }
                    continue;
                }
                let lz = (z & 15) as usize;
                for y in min_y..max_y {
                    let state = chunk.get_block(lx, y as usize, lz);
                    if state == blocks::AIR {
                        continue;
                    }
                    push_block_collision_aabbs(self, x, y, z, state, query, out);
                }
            }
        }

        // Also check any moving piston (Block 36) outside the integer query bounds whose
        // offset swept AABB reaches into `query`.
        if !self.moving_pistons.is_empty() {
            for &mp_pos in self.moving_pistons.keys() {
                let in_loop = mp_pos.x >= min_x
                    && mp_pos.x < max_x
                    && mp_pos.y >= min_y
                    && mp_pos.y < max_y
                    && mp_pos.z >= min_z
                    && mp_pos.z < max_z;
                if !in_loop && inside(mp_pos.x, mp_pos.z)
                    && blocks::block_id(self.get_block(mp_pos.x, mp_pos.y, mp_pos.z)) == 36
                {
                    push_moving_piston_aabbs(self, mp_pos, query, out);
                }
            }
        }
    }

}

impl PhysicsWorld for ClientWorld {
    fn collect_block_aabbs(&self, query: Aabb, out: &mut Vec<Aabb>) {
        self.collect_bounded_aabbs(query, out, |_, _| true);
    }

    #[inline]
    fn block_slipperiness(&self, x: i32, y: i32, z: i32) -> f32 {
        block_props(self.get_block(x, y, z)).slipperiness
    }

    #[inline]
    fn is_chunk_loaded(&self, x: i32, z: i32) -> bool {
        self.chunks.contains_key(&ChunkPos::new(x >> 4, z >> 4))
    }

    fn is_in_water(&self, bb: Aabb) -> bool {
        let min_x = jmath::floor_double(bb.min_x);
        let max_x = jmath::floor_double(bb.max_x + 1.0);
        let min_y = jmath::floor_double(bb.min_y).max(0);
        let max_y = jmath::floor_double(bb.max_y + 1.0).min(256);
        let min_z = jmath::floor_double(bb.min_z);
        let max_z = jmath::floor_double(bb.max_z + 1.0);
        for x in min_x..max_x {
            for y in min_y..max_y {
                for z in min_z..max_z {
                    let block_state = self.get_block(x, y, z);
                    if matches!(blocks::block_id(block_state), 8 | 9) {
                        let meta = blocks::meta(block_state);
                        let level = if meta >= 8 { 0 } else { meta };
                        let surface_y = (y + 1) as f64 - ((level as f64 + 1.0) / 9.0);
                        // `World.handleMaterialAcceleration` (`World.java:1480`):
                        // `if ((double)l >= d0)` where `l = floor(bb.maxY + 1.0)` (catches shallow meta 5..7!).
                        if (max_y as f64) >= surface_y {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    fn is_in_lava(&self, bb: Aabb) -> bool {
        any_block_id_in_aabb(self, bb, |id| matches!(id, 10 | 11))
    }

    fn is_any_liquid(&self, bb: Aabb) -> bool {
        any_block_id_in_aabb(self, bb, |id| matches!(id, 8..=11))
    }

    #[inline]
    fn is_on_ladder(&self, x: i32, y: i32, z: i32) -> bool {
        matches!(blocks::block_id(self.get_block(x, y, z)), 65 | 106)
    }

    fn is_in_web(&self, bb: Aabb) -> bool {
        any_block_id_in_aabb(self, bb, |id| id == 30)
    }

    #[inline]
    fn is_soul_sand_at(&self, x: i32, y: i32, z: i32) -> Option<bool> {
        Some(blocks::block_id(self.get_block(x, y, z)) == 88)
    }

    #[inline]
    fn is_normal_cube_at(&self, x: i32, y: i32, z: i32) -> Option<bool> {
        let block_state = self.get_block(x, y, z);
        Some(crate::interactions::is_normal_cube(block_state))
    }

    #[inline]
    fn is_air_at(&self, x: i32, y: i32, z: i32) -> Option<bool> {
        Some(self.get_block(x, y, z) == blocks::AIR)
    }

    #[inline]
    fn is_fence_like_at(&self, x: i32, y: i32, z: i32) -> Option<bool> {
        Some(matches!(
            blocks::block_id(self.get_block(x, y, z)),
            85 | 107 | 113 | 139 | 183..=192
        ))
    }

    fn water_flow_vector_in_aabb(&self, bb: Aabb) -> Option<(f64, f64, f64)> {
        // Exact `World.handleMaterialAcceleration` (`World.java:1454-1495`) +
        // `BlockLiquid.getFlowVector` (`BlockLiquid.java:130-162`):
        // - Respects liquid surface height `(y + 1) - (level + 1) / 9.0`
        // - Excludes `Material.ice` (`79`) and water (`8 | 9`) in `isBlockSolid` (`BlockLiquid.java:75-84`)
        // - Normalizes each block's `getFlowVector` BEFORE accumulating (and normalizes before
        //   adding `-6.0` on falling water `meta >= 8` per-block)
        let effective_decay = |x: i32, y: i32, z: i32| -> i32 {
            let block_state = self.get_block(x, y, z);
            if !matches!(blocks::block_id(block_state), 8 | 9) {
                return -1;
            }
            let m = blocks::meta(block_state) as i32;
            if m >= 8 { 0 } else { m }
        };
        let is_block_solid_for_water = |x: i32, y: i32, z: i32| -> bool {
            let block_state = self.get_block(x, y, z);
            let id = blocks::block_id(block_state);
            if matches!(id, 8 | 9 | 79) {
                return false;
            }
            crate::interactions::is_material_solid(block_state)
        };
        let min_x = jmath::floor_double(bb.min_x);
        let max_x = jmath::floor_double(bb.max_x + 1.0);
        let min_y = jmath::floor_double(bb.min_y).max(0);
        let max_y = jmath::floor_double(bb.max_y + 1.0).min(256);
        let min_z = jmath::floor_double(bb.min_z);
        let max_z = jmath::floor_double(bb.max_z + 1.0);
        let mut vx = 0.0f64;
        let mut vy = 0.0f64;
        let mut vz = 0.0f64;
        let mut any = false;
        for x in min_x..max_x {
            for y in min_y..max_y {
                for z in min_z..max_z {
                    let block_state = self.get_block(x, y, z);
                    if !matches!(blocks::block_id(block_state), 8 | 9) {
                        continue;
                    }
                    let meta = blocks::meta(block_state);
                    let level = if meta >= 8 { 0 } else { meta };
                    let surface_y = (y + 1) as f64 - ((level as f64 + 1.0) / 9.0);
                    if (max_y as f64) < surface_y {
                        continue;
                    }
                    let decay = level as i32;
                    any = true;

                    let mut bx = 0.0f64;
                    let mut by = 0.0f64;
                    let mut bz = 0.0f64;
                    for (dx, dz) in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
                        let nx = x + dx;
                        let nz = z + dz;
                        let nd = effective_decay(nx, y, nz);
                        if nd < 0 {
                            if !crate::fluid_and_crops::material_blocks_movement(
                                self.get_block(nx, y, nz),
                            ) {
                                let bd = effective_decay(nx, y - 1, nz);
                                if bd >= 0 {
                                    let diff = bd - (decay - 8);
                                    bx += (dx * diff) as f64;
                                    bz += (dz * diff) as f64;
                                }
                            }
                        } else {
                            let diff = nd - decay;
                            bx += (dx * diff) as f64;
                            bz += (dz * diff) as f64;
                        }
                    }
                    if meta >= 8 {
                        let side_solid = [(0, -1), (0, 1), (-1, 0), (1, 0)].iter().any(|&(dx, dz)| {
                            is_block_solid_for_water(x + dx, y, z + dz)
                                || is_block_solid_for_water(x + dx, y + 1, z + dz)
                        });
                        if side_solid {
                            let blen = (bx * bx + by * by + bz * bz).sqrt();
                            if blen > 0.0 {
                                bx /= blen;
                                by /= blen;
                                bz /= blen;
                            }
                            by -= 6.0;
                        }
                    }
                    // BlockLiquid.getFlowVector normalizes each block's vector before returning.
                    let blen = (bx * bx + by * by + bz * bz).sqrt();
                    if blen > 0.0 {
                        vx += bx / blen;
                        vy += by / blen;
                        vz += bz / blen;
                    }
                }
            }
        }
        if any {
            let len = (vx * vx + vy * vy + vz * vz).sqrt();
            // `Vec3.normalize()` threshold (`1.0e-4`) so canceling flow noise never amplifies.
            if len >= 1.0e-4 {
                return Some((vx / len, vy / len, vz / len));
            }
        }
        Some((0.0, 0.0, 0.0))
    }
}

/// Exact vanilla 1.8.9 `BoatWorld` bridge for [`ClientWorld`] (`EntityBoat.onUpdate`):
/// - `is_aabb_in_water` mirrors `World.isAABBInMaterial(bb, Material.water)`
/// - `collect_block_aabbs` uses `is_boat = true` so lily pads (`111`) do not block boats
/// - `is_fragile_boat_obstacle` matches `Blocks.snow_layer` (`78`) & `Blocks.waterlily` (`111`)
impl valkyria_physics::vehicles::BoatWorld for ClientWorld {
    fn is_aabb_in_water(&self, bb: VehicleAabb) -> bool {
        let aabb = Aabb::from_raw(
            bb.min_x, bb.min_y, bb.min_z, bb.max_x, bb.max_y, bb.max_z,
        );
        any_block_id_in_aabb(self, aabb, |id| matches!(id, 8 | 9))
    }

    fn collect_block_aabbs(&self, query: VehicleAabb, out: &mut Vec<VehicleAabb>) {
        let q = Aabb::from_raw(
            query.min_x,
            query.min_y,
            query.min_z,
            query.max_x,
            query.max_y,
            query.max_z,
        );
        if q.has_nan() {
            return;
        }
        let min_x = jmath::floor_double(q.min_x);
        let max_x = jmath::floor_double(q.max_x + 1.0);
        let min_y = jmath::floor_double(q.min_y - 1.0).max(0);
        let max_y = jmath::floor_double(q.max_y + 1.0).min(256);
        let min_z = jmath::floor_double(q.min_z);
        let max_z = jmath::floor_double(q.max_z + 1.0);
        if min_y >= max_y {
            return;
        }
        let mut scratch = Vec::new();
        for x in min_x..max_x {
            let cx = x >> 4;
            let lx = (x & 15) as usize;
            for z in min_z..max_z {
                let cz = z >> 4;
                let Some(chunk) = self.chunks.get(&ChunkPos::new(cx, cz)) else {
                    continue;
                };
                let lz = (z & 15) as usize;
                for y in min_y..max_y {
                    let state = chunk.get_block(lx, y as usize, lz);
                    if state == blocks::AIR {
                        continue;
                    }
                    push_block_collision_aabbs_for_entity(
                        self,
                        x,
                        y,
                        z,
                        state,
                        q,
                        true,
                        &mut scratch,
                    );
                }
            }
        }
        out.extend(scratch.into_iter().map(|b| {
            VehicleAabb::new(b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z)
        }));
    }

    #[inline]
    fn is_fragile_boat_obstacle(&self, x: i32, y: i32, z: i32) -> bool {
        crate::block_registry::is_fragile_boat_obstacle_id(blocks::block_id(
            self.get_block(x, y, z),
        ))
    }
}

/// Returns whether a 1.8.9 block state is selectable by normal block raycasts
/// (non-air, non-liquid, non-fire `BlockFire.isCollidable() == false`, and non-moving-piston
/// `BlockPistonMoving.collisionRayTrace() == null`).
#[inline]
fn is_selectable_block(state: u16) -> bool {
    if state == blocks::AIR {
        return false;
    }
    let props = block_props(state);
    props.id != 0 && props.id != 36 && props.id != 51 && props.shape != BlockShape::Liquid
}

/// `Block.collisionRayTrace` (`Vec3.getIntermediateWith{X,Y,Z}Value`)
/// ray segment (`t in [0.0, max_dist]`) vs AABB face intersection.
///
/// Tests all 6 faces of `bb` and returns the nearest face intersection with `t in [0.0, max_dist]`.
/// When `origin` starts strictly inside `bb` (e.g. inside cobwebs, tallgrass, vines, ladders,
/// portals, signs, banners, or open doors), negative entry intersections are skipped and the
/// positive **exit** face intersection (`t_exit > 0.0`) is returned, matching vanilla 1.8.9 so
/// `block_dist > 0.0` and entities within `t_exit` remain hittable.
fn ray_intersect_aabb(
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
    bb: Aabb,
) -> Option<(f64, Face)> {
    const DIR_EPS: f64 = 1e-12;
    const BOUNDS_EPS: f64 = 1e-12;
    let mut best: Option<(f64, Face)> = None;

    let mut consider = |t: f64, face: Face| {
        if t < 0.0 || t > max_dist {
            return;
        }
        if best.is_none_or(|(best_t, _)| t < best_t) {
            best = Some((t, face));
        }
    };

    // X planes: min_x (West), max_x (East)
    if dir[0].abs() >= DIR_EPS {
        let inv_x = 1.0 / dir[0];
        for (plane_x, face) in [(bb.min_x, Face::West), (bb.max_x, Face::East)] {
            let t = (plane_x - origin[0]) * inv_x;
            if t >= 0.0 && t <= max_dist {
                let y = origin[1] + dir[1] * t;
                let z = origin[2] + dir[2] * t;
                if y >= bb.min_y - BOUNDS_EPS
                    && y <= bb.max_y + BOUNDS_EPS
                    && z >= bb.min_z - BOUNDS_EPS
                    && z <= bb.max_z + BOUNDS_EPS
                {
                    consider(t, face);
                }
            }
        }
    }

    // Y planes: min_y (Down), max_y (Up)
    if dir[1].abs() >= DIR_EPS {
        let inv_y = 1.0 / dir[1];
        for (plane_y, face) in [(bb.min_y, Face::Down), (bb.max_y, Face::Up)] {
            let t = (plane_y - origin[1]) * inv_y;
            if t >= 0.0 && t <= max_dist {
                let x = origin[0] + dir[0] * t;
                let z = origin[2] + dir[2] * t;
                if x >= bb.min_x - BOUNDS_EPS
                    && x <= bb.max_x + BOUNDS_EPS
                    && z >= bb.min_z - BOUNDS_EPS
                    && z <= bb.max_z + BOUNDS_EPS
                {
                    consider(t, face);
                }
            }
        }
    }

    // Z planes: min_z (North), max_z (South)
    if dir[2].abs() >= DIR_EPS {
        let inv_z = 1.0 / dir[2];
        for (plane_z, face) in [(bb.min_z, Face::North), (bb.max_z, Face::South)] {
            let t = (plane_z - origin[2]) * inv_z;
            if t >= 0.0 && t <= max_dist {
                let x = origin[0] + dir[0] * t;
                let y = origin[1] + dir[1] * t;
                if x >= bb.min_x - BOUNDS_EPS
                    && x <= bb.max_x + BOUNDS_EPS
                    && y >= bb.min_y - BOUNDS_EPS
                    && y <= bb.max_y + BOUNDS_EPS
                {
                    consider(t, face);
                }
            }
        }
    }

    best
}

/// Variant of World.rayTraceBlocks used by a particular interaction.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BlockRayMode {
    Selection,
    /// Empty buckets and similar items can select fluid sources.
    FluidSource,
    /// Full buckets ignore liquids and blocks without collision boxes.
    CollisionOnly,
}

/// Test a single visited voxel.
fn raycast_voxel_block(
    world: &impl BlockStateLookup,
    vx: i32,
    vy: i32,
    vz: i32,
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
    mode: BlockRayMode,
) -> Option<BlockHit> {
    let state = world.lookup_block_state(vx, vy, vz);
    let id = blocks::block_id(state);
    let meta = blocks::meta(state);
    let liquid = matches!(id, 8..=11);
    if liquid {
        if mode != BlockRayMode::FluidSource || meta != 0 {
            return None;
        }
    } else if !is_selectable_block(state)
        // A single snow layer has a non-null, zero-height collision box.
        // World.rayTraceBlocks still uses its 1/8-high selection outline.
        || (mode == BlockRayMode::CollisionOnly
            && ((!block_props(state).solid_collision && id != 78)
                || (matches!(id, 107 | 183..=187) && meta & 4 != 0)))
    {
        return None;
    }

    let hit = match id {
        // Cacti have inset collision and outline boxes, but their ray uses the whole voxel.
        // Liquid sources also occupy the whole voxel for the bucket ray.
        8..=11 | 81 => {
            let (x, y, z) = (f64::from(vx), f64::from(vy), f64::from(vz));
            ray_intersect_aabb(origin, dir, max_dist, Aabb::new(x, y, z, x + 1., y + 1., z + 1.))
        }
        // BlockStairs.collisionRayTrace selects six half-size octants, including
        // their interior faces. The movement boxes still account for corner stairs.
        53 | 67 | 108 | 109 | 114 | 128 | 134 | 135 | 136 | 156 | 163 | 164 | 180 => {
            let mut best: Option<(f64, Face)> = None;
            for cell in 0u8..8 {
                let raised = match meta & 3 {
                    0 => cell & 1 != 0, // east
                    1 => cell & 1 == 0,
                    2 => cell & 2 != 0, // south
                    _ => cell & 2 == 0,
                };
                if cell & 4 != meta & 4 && !raised {
                    continue;
                }
                let x = f64::from(vx) + f64::from(cell & 1) * 0.5;
                let y = f64::from(vy) + f64::from(cell >> 2) * 0.5;
                let z = f64::from(vz) + f64::from((cell >> 1) & 1) * 0.5;
                let bb = Aabb::new(x, y, z, x + 0.5, y + 0.5, z + 0.5);
                if let Some(cand) = ray_intersect_aabb(origin, dir, max_dist, bb)
                    && cand.0 < max_dist && best.is_none_or(|b| cand.0 < b.0)
                {
                    best = Some(cand);
                }
            }
            best
        }
        _ => {
            let bb = crate::block_shapes::selection_bounds_for_block(world, vx, vy, vz, state)?;
            ray_intersect_aabb(origin, dir, max_dist, bb)
        }
    };

    hit.map(|(t, face)| BlockHit {
        pos: BlockPos::new(vx, vy, vz),
        face,
        hit_pos: [
            origin[0] + dir[0] * t,
            origin[1] + dir[1] * t,
            origin[2] + dir[2] * t,
        ],
        distance: t,
    })
}

/// Casts a ray through `world` using Amanatides & Woo 3D voxel DDA with exact sub-block
/// selection AABB intersection (`Block.collisionRayTrace`).
///
/// `dir` does not need to be normalized; it is normalized internally so `hit.distance`
/// is always exact Euclidean distance from `origin` (capped at `max_dist`).
/// Air, liquid blocks (water / lava), fire (`51`), and empty sub-voxel regions of non-full
/// blocks (slabs, stairs, carpets, fences, torches, flowers, open doors, etc.) are traversed
/// without stopping.
pub fn raycast_blocks(
    world: &impl BlockStateLookup,
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
) -> Option<BlockHit> {
    raycast_blocks_with_mode(world, origin, dir, max_dist, BlockRayMode::Selection)
}

pub fn raycast_blocks_with_mode(
    world: &impl BlockStateLookup,
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
    mode: BlockRayMode,
) -> Option<BlockHit> {
    if !max_dist.is_finite()
        || max_dist <= 0.0
        || !origin[0].is_finite()
        || !origin[1].is_finite()
        || !origin[2].is_finite()
    {
        return None;
    }

    let len_sq = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
    if !len_sq.is_finite() || len_sq <= 1e-18 {
        return None;
    }
    let inv_len = 1.0 / len_sq.sqrt();
    let dx = dir[0] * inv_len;
    let dy = dir[1] * inv_len;
    let dz = dir[2] * inv_len;
    let unit_dir = [dx, dy, dz];

    let mut vx = jmath::floor_double(origin[0]);
    let mut vy = jmath::floor_double(origin[1]);
    let mut vz = jmath::floor_double(origin[2]);

    // Check starting voxel against its actual sub-block selection bounds first.
    if let Some(hit) = raycast_voxel_block(world, vx, vy, vz, origin, unit_dir, max_dist, mode) {
        return Some(hit);
    }

    let (step_x, t_delta_x, mut t_max_x) = if dx > 0.0 {
        (1, 1.0 / dx, ((vx as f64 + 1.0) - origin[0]) / dx)
    } else if dx < 0.0 {
        (-1, -1.0 / dx, ((vx as f64) - origin[0]) / dx)
    } else {
        (0, f64::INFINITY, f64::INFINITY)
    };

    let (step_y, t_delta_y, mut t_max_y) = if dy > 0.0 {
        (1, 1.0 / dy, ((vy as f64 + 1.0) - origin[1]) / dy)
    } else if dy < 0.0 {
        (-1, -1.0 / dy, ((vy as f64) - origin[1]) / dy)
    } else {
        (0, f64::INFINITY, f64::INFINITY)
    };

    let (step_z, t_delta_z, mut t_max_z) = if dz > 0.0 {
        (1, 1.0 / dz, ((vz as f64 + 1.0) - origin[2]) / dz)
    } else if dz < 0.0 {
        (-1, -1.0 / dz, ((vz as f64) - origin[2]) / dz)
    } else {
        (0, f64::INFINITY, f64::INFINITY)
    };

    loop {
        let t_hit = if t_max_x <= t_max_y && t_max_x <= t_max_z {
            let t = t_max_x;
            vx += step_x;
            t_max_x += t_delta_x;
            t
        } else if t_max_y <= t_max_z {
            let t = t_max_y;
            vy += step_y;
            t_max_y += t_delta_y;
            t
        } else {
            let t = t_max_z;
            vz += step_z;
            t_max_z += t_delta_z;
            t
        };

        if t_hit > max_dist {
            return None;
        }

        // Early exit if ray has left the 0..256 build height and is moving away from it.
        if (vy >= 256 && dy >= 0.0) || (vy < 0 && dy <= 0.0) {
            return None;
        }

        if let Some(hit) = raycast_voxel_block(world, vx, vy, vz, origin, unit_dir, max_dist, mode) {
            return Some(hit);
        }
    }
}

#[cfg(test)]
mod tests;
