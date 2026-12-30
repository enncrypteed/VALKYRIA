//! Block selection, shared collision bounds, and liquid flow.
//! Selection uses one envelope. Entities can collide with multiple pieces
//! of the same block, as defined in `physics_bridge`.

use valkyria_core::BlockPos;
#[cfg(test)]
use valkyria_core::jmath;
use valkyria_physics::Aabb;

use crate::{BlockShape, ClientWorld, block_props, blocks};

/// `World.handleMaterialAcceleration` push scale (`0.014` blocks/tick²).
pub const FLUID_PUSH_ACCELERATION: f64 = 0.014;

#[inline]
fn offset_aabb(
    x: i32,
    y: i32,
    z: i32,
    min_x: f64,
    min_y: f64,
    min_z: f64,
    max_x: f64,
    max_y: f64,
    max_z: f64,
) -> Aabb {
    let fx = x as f64;
    let fy = y as f64;
    let fz = z as f64;
    Aabb::from_raw(
        fx + min_x,
        fy + min_y,
        fz + min_z,
        fx + max_x,
        fy + max_y,
        fz + max_z,
    )
}

/// `Block.isFullBlock()` approximation for neighbor connection checks.
#[inline]
const fn is_full_block(state: u16) -> bool {
    let props = block_props(state);
    props.opaque && matches!(props.shape, BlockShape::FullCube)
}

/// Return connections in north, south, west, east order.
pub(crate) fn connections(
    world: &impl BlockStateLookup,
    x: i32,
    y: i32,
    z: i32,
    connects: impl Fn(u16) -> bool,
) -> [bool; 4] {
    [
        connects(world.lookup_block_state(x, y, z - 1)),
        connects(world.lookup_block_state(x, y, z + 1)),
        connects(world.lookup_block_state(x - 1, y, z)),
        connects(world.lookup_block_state(x + 1, y, z)),
    ]
}

/// Panes also connect to leaves, glass and translucent full blocks.
#[inline]
pub(crate) const fn can_pane_connect(state: u16) -> bool {
    is_full_block(state) || matches!(blocks::block_id(state), 18 | 20 | 46 | 89 | 95 | 101 | 102 | 160 | 161 | 169)
}

// Fences and walls share the material check. Spawners, portal frames and
// slime count as solid supports even though their rendering differs.
const fn connects_to_support(state: u16) -> bool {
    let id = blocks::block_id(state);
    crate::block_registry::is_fence_gate_id(id)
        || ((is_full_block(state) || matches!(id, 52 | 120 | 165))
            && !matches!(id, 46 | 86 | 89 | 91 | 103 | 166 | 169))
}

#[inline]
pub(crate) const fn can_fence_connect(self_id: u16, state: u16) -> bool {
    let id = blocks::block_id(state);
    let same_material = if self_id == 113 {
        id == 113
    } else {
        crate::block_registry::is_wood_fence_id(id)
    };
    same_material || connects_to_support(state)
}

#[inline]
pub(crate) const fn can_wall_connect(state: u16) -> bool {
    blocks::block_id(state) == 139 || connects_to_support(state)
}

/// `BlockEndPortalFrame.addCollisionBoxesToList`:
/// - Base frame bounds: `[0.0, 0.0, 0.0] .. [1.0, 0.8125, 1.0]` (`13/16` tall)
/// - When `(meta & 4) != 0` (`BlockEndPortalFrame.EYE == true`), adds a second collision box
///   for the inserted Eye of Ender: `[0.3125, 0.8125, 0.3125] .. [0.6875, 1.0, 0.6875]`.
#[inline]
pub const fn end_portal_frame_collision_boxes(
    x: i32,
    y: i32,
    z: i32,
    meta: u8,
) -> (Aabb, Option<Aabb>) {
    let fx = x as f64;
    let fy = y as f64;
    let fz = z as f64;
    let base = Aabb::from_raw(fx, fy, fz, fx + 1.0, fy + 0.8125, fz + 1.0);
    let eye = if (meta & 4) != 0 {
        Some(Aabb::from_raw(
            fx + 0.3125,
            fy + 0.8125,
            fz + 0.3125,
            fx + 0.6875,
            fy + 1.0,
            fz + 0.6875,
        ))
    } else {
        None
    };
    (base, eye)
}

/// `BlockVine.canPlaceOn` (`isFullCube() && blockMaterial.blocksMovement()`).
#[inline]
const fn can_vine_attach_to(neighbor_state: u16) -> bool {
    let id = blocks::block_id(neighbor_state);
    if matches!(id, 20 | 29 | 33 | 78 | 95 | 138) {
        return false;
    }
    let props = block_props(neighbor_state);
    matches!(props.shape, BlockShape::FullCube) && material_blocks_movement(neighbor_state)
}

/// Facing and open state come from the lower half, hinge from the upper half.
fn door_bounds(world: &impl BlockStateLookup, x: i32, y: i32, z: i32, meta: u8) -> Aabb {
    let (lower, upper) = if meta & 8 == 0 {
        (meta, blocks::meta(world.lookup_block_state(x, y + 1, z)))
    } else {
        (blocks::meta(world.lookup_block_state(x, y - 1, z)), meta)
    };
    // Index the occupied edge clockwise, starting with the west side.
    // Opening rotates the panel a quarter turn around its hinge.
    let turn = match (lower & 4 != 0, upper & 1 != 0) {
        (false, _) => 0,
        (true, false) => 1,
        (true, true) => 3,
    };
    const T: f64 = 3.0 / 16.0;
    match (lower + turn) & 3 {
        0 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, T, 1.0, 1.0),
        1 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 1.0, T),
        2 => offset_aabb(x, y, z, 1.0 - T, 0.0, 0.0, 1.0, 1.0, 1.0),
        _ => offset_aabb(x, y, z, 0.0, 0.0, 1.0 - T, 1.0, 1.0, 1.0),
    }
}

/// Exact 1.8.9 `Block.getSelectedBoundingBox` (after `setBlockBoundsBasedOnState`) for any block.
///
/// Returns `None` for air (`id == 0`), liquids (`8..=11`), and unknown block IDs (`>= 198`).
/// Covers all vanilla 1.8.9 special blocks including chests, doors, trapdoors, cake, beds,
/// enchanting tables, brewing stands, anvils, cauldrons, hoppers, skulls, flower pots,
/// torches, levers, buttons, pressure plates, repeaters/comparators, glass panes & iron bars,
/// slabs, stairs, snow layers, carpets, soul sand, fences, cobblestone walls, fence gates,
/// ladders, signs, banners, rails, pistons, vines, cocoa, portals, tripwires, and plants.
pub fn selection_bounds_for_block(
    world: &impl BlockStateLookup,
    x: i32,
    y: i32,
    z: i32,
    state: u16,
) -> Option<Aabb> {
    let id = blocks::block_id(state);
    if id == 0 || id >= crate::BLOCK_ID_COUNT as u16 || matches!(id, 8..=11) {
        return None;
    }

    let meta = blocks::meta(state);

    let bb = match id {
        // Sapling (6), Tall Grass (31), Dead Bush (32): 0.1..0.9, 0.0..0.8, 0.1..0.9
        6 | 31 | 32 => offset_aabb(x, y, z, 0.1, 0.0, 0.1, 0.9, 0.8, 0.9),

        // Bed (26): 0.0..0.5625
        26 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.5625, 1.0),

        // Rails: golden_rail (27), detector_rail (28), rail (66), activator_rail (157).
        // Ascending shapes have shape index 2..=5 -> height 0.625; flat/curved -> 0.125.
        27 | 28 | 157 => {
            let shape = meta & 7;
            let h = if (2..=5).contains(&shape) { 0.625 } else { 0.125 };
            offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, h, 1.0)
        }
        66 => {
            let h = if (2..=5).contains(&meta) { 0.625 } else { 0.125 };
            offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, h, 1.0)
        }

        // Sticky piston (29) and Piston (33): shrunk by 0.25 on facing side when extended (meta & 8).
        29 | 33 => {
            if (meta & 8) != 0 {
                match meta & 7 {
                    0 => offset_aabb(x, y, z, 0.0, 0.25, 0.0, 1.0, 1.0, 1.0), // DOWN
                    1 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.75, 1.0), // UP
                    2 => offset_aabb(x, y, z, 0.0, 0.0, 0.25, 1.0, 1.0, 1.0), // NORTH
                    3 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 1.0, 0.75), // SOUTH
                    4 => offset_aabb(x, y, z, 0.25, 0.0, 0.0, 1.0, 1.0, 1.0), // WEST
                    5 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 0.75, 1.0, 1.0), // EAST
                    _ => Aabb::unit_block(x, y, z),
                }
            } else {
                Aabb::unit_block(x, y, z)
            }
        }

        // Piston head (34): 0.25-thick plate on the facing side.
        34 => match meta & 7 {
            0 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.25, 1.0), // DOWN
            1 => offset_aabb(x, y, z, 0.0, 0.75, 0.0, 1.0, 1.0, 1.0), // UP
            2 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 1.0, 0.25), // NORTH
            3 => offset_aabb(x, y, z, 0.0, 0.0, 0.75, 1.0, 1.0, 1.0), // SOUTH
            4 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 0.25, 1.0, 1.0), // WEST
            5 => offset_aabb(x, y, z, 0.75, 0.0, 0.0, 1.0, 1.0, 1.0), // EAST
            _ => Aabb::unit_block(x, y, z),
        },

        // Piston moving block (36): exact 1.8.9 `BlockPistonMoving.setBlockBoundsBasedOnState`
        // (`BlockPistonMoving.java:136-163`), shifting the stored block's bounds by `-facing * factor`
        // using `prev_progress` (`getProgress(0.0F)`), with `factor = 0.0` when storing piston base.
        36 => {
            if let Some(mp) = world.moving_piston_at(BlockPos::new(x, y, z)) {
                let stored_id = blocks::block_id(mp.stored_state);
                if stored_id != 0 && stored_id != 36 {
                    let mut factor = if mp.extending {
                        1.0_f32 - mp.prev_progress
                    } else {
                        mp.prev_progress
                    };
                    if stored_id == 29 || stored_id == 33 {
                        factor = 0.0;
                    }
                    let base = selection_bounds_for_block(world, x, y, z, mp.stored_state)
                        .unwrap_or_else(|| Aabb::unit_block(x, y, z));
                    let (dx, dy, dz) = match mp.facing {
                        0 => (0.0_f32, -1.0_f32, 0.0_f32), // DOWN
                        1 => (0.0_f32, 1.0_f32, 0.0_f32),  // UP
                        2 => (0.0_f32, 0.0_f32, -1.0_f32), // NORTH
                        3 => (0.0_f32, 0.0_f32, 1.0_f32),  // SOUTH
                        4 => (-1.0_f32, 0.0_f32, 0.0_f32), // WEST
                        5 => (1.0_f32, 0.0_f32, 0.0_f32),  // EAST
                        _ => (0.0_f32, 0.0_f32, 0.0_f32),
                    };
                    let ox = -(dx * factor) as f64;
                    let oy = -(dy * factor) as f64;
                    let oz = -(dz * factor) as f64;
                    Aabb::from_raw(
                        base.min_x + ox,
                        base.min_y + oy,
                        base.min_z + oz,
                        base.max_x + ox,
                        base.max_y + oy,
                        base.max_z + oz,
                    )
                } else {
                    Aabb::unit_block(x, y, z)
                }
            } else {
                Aabb::unit_block(x, y, z)
            }
        }

        // Flowers (37, 38): 0.3..0.7, 0.0..0.6, 0.3..0.7 (exact 1:1 vanilla 1.8.9 `BlockFlower`!)
        37 | 38 => offset_aabb(x, y, z, 0.3, 0.0, 0.3, 0.7, 0.6, 0.7),

        // Mushrooms (39, 40): 0.3..0.7, 0.0..0.4, 0.3..0.7
        39 | 40 => offset_aabb(x, y, z, 0.3, 0.0, 0.3, 0.7, 0.4, 0.7),

        // Slabs: stone_slab (44), wooden_slab (126), stone_slab2 (182).
        44 | 126 | 182 => {
            if (meta & 8) != 0 {
                offset_aabb(x, y, z, 0.0, 0.5, 0.0, 1.0, 1.0, 1.0)
            } else {
                offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.5, 1.0)
            }
        }

        // Torches: torch (50), unlit_redstone_torch (75), redstone_torch (76).
        50 | 75 | 76 => match meta {
            1 => offset_aabb(x, y, z, 0.0, 0.2, 0.35, 0.3, 0.8, 0.65), // EAST
            2 => offset_aabb(x, y, z, 0.7, 0.2, 0.35, 1.0, 0.8, 0.65), // WEST
            3 => offset_aabb(x, y, z, 0.35, 0.2, 0.0, 0.65, 0.8, 0.3), // SOUTH
            4 => offset_aabb(x, y, z, 0.35, 0.2, 0.7, 0.65, 0.8, 1.0), // NORTH
            _ => offset_aabb(x, y, z, 0.4, 0.0, 0.4, 0.6, 0.6, 0.6),   // UP (floor)
        },

        // Stairs (all 13 vanilla 1.8.9 stair blocks):
        // BlockStairs.getSelectedBoundingBox delegates to modelBlock -> full unit cube.
        53 | 67 | 108 | 109 | 114 | 128 | 134 | 135 | 136 | 156 | 163 | 164 | 180 => {
            Aabb::unit_block(x, y, z)
        }

        // Chest (54) and Trapped Chest (146): 0.0625..0.9375, 0..0.875, expanding to 0.0 or 1.0
        // toward an adjacent chest of the same block ID (exact N -> S -> W -> E priority).
        54 | 146 => {
            if blocks::block_id(world.lookup_block_state(x, y, z - 1)) == id {
                offset_aabb(x, y, z, 0.0625, 0.0, 0.0, 0.9375, 0.875, 0.9375)
            } else if blocks::block_id(world.lookup_block_state(x, y, z + 1)) == id {
                offset_aabb(x, y, z, 0.0625, 0.0, 0.0625, 0.9375, 0.875, 1.0)
            } else if blocks::block_id(world.lookup_block_state(x - 1, y, z)) == id {
                offset_aabb(x, y, z, 0.0, 0.0, 0.0625, 0.9375, 0.875, 0.9375)
            } else if blocks::block_id(world.lookup_block_state(x + 1, y, z)) == id {
                offset_aabb(x, y, z, 0.0625, 0.0, 0.0625, 1.0, 0.875, 0.9375)
            } else {
                offset_aabb(x, y, z, 0.0625, 0.0, 0.0625, 0.9375, 0.875, 0.9375)
            }
        }

        // Ender Chest (130): never connects, always 0.0625..0.9375, 0..0.875.
        130 => offset_aabb(x, y, z, 0.0625, 0.0, 0.0625, 0.9375, 0.875, 0.9375),

        // Redstone wire (55): 0..0.0625
        55 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.0625, 1.0),

        // Crops (wheat=59, carrots=141, potatoes=142) and Nether Wart (115): 0..0.25
        59 | 115 | 141 | 142 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.25, 1.0),

        // Farmland (60): 0..0.9375
        60 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.9375, 1.0),

        // Standing Sign (63) and Standing Banner (176): 0.25..0.75, 0.0..1.0, 0.25..0.75
        63 | 176 => offset_aabb(x, y, z, 0.25, 0.0, 0.25, 0.75, 1.0, 0.75),

        // Doors: wooden_door (64), iron_door (71), spruce..dark_oak (193..=197).
        64 | 71 | 193..=197 => door_bounds(world, x, y, z, meta),

        // Ladder (65): 0.125-thick strip on the backing wall.
        // Exact 1.8.9 `BlockLadder.getStateFromMeta` calls `EnumFacing.getFront(meta)` (`meta % 6`),
        // mapping Y-axis (`0, 1`) to NORTH.
        65 => match meta % 6 {
            3 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 1.0, 0.125), // SOUTH
            4 => offset_aabb(x, y, z, 0.875, 0.0, 0.0, 1.0, 1.0, 1.0), // WEST
            5 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 0.125, 1.0, 1.0), // EAST
            _ => offset_aabb(x, y, z, 0.0, 0.0, 0.875, 1.0, 1.0, 1.0), // NORTH (2, 0, 1)
        },

        // Wall Sign (68): y = 0.28125..0.78125, 0.125 thick on backing wall (`EnumFacing.getFront(meta)`).
        68 => match meta % 6 {
            3 => offset_aabb(x, y, z, 0.0, 0.28125, 0.0, 1.0, 0.78125, 0.125), // SOUTH
            4 => offset_aabb(x, y, z, 0.875, 0.28125, 0.0, 1.0, 0.78125, 1.0), // WEST
            5 => offset_aabb(x, y, z, 0.0, 0.28125, 0.0, 0.125, 0.78125, 1.0), // EAST
            _ => offset_aabb(x, y, z, 0.0, 0.28125, 0.875, 1.0, 0.78125, 1.0), // NORTH (2, 0, 1)
        },

        // Wall Banner (177): y = 0.0..0.78125, 0.125 thick on backing wall (`EnumFacing.getFront(meta)`).
        177 => match meta % 6 {
            3 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.78125, 0.125), // SOUTH
            4 => offset_aabb(x, y, z, 0.875, 0.0, 0.0, 1.0, 0.78125, 1.0), // WEST
            5 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 0.125, 0.78125, 1.0), // EAST
            _ => offset_aabb(x, y, z, 0.0, 0.0, 0.875, 1.0, 0.78125, 1.0), // NORTH (2, 0, 1)
        },

        // Lever (69): exact BlockLever.setBlockBoundsBasedOnState.
        69 => match meta & 7 {
            1 => offset_aabb(x, y, z, 0.0, 0.2, 0.3125, 0.375, 0.8, 0.6875),   // EAST
            2 => offset_aabb(x, y, z, 0.625, 0.2, 0.3125, 1.0, 0.8, 0.6875),   // WEST
            3 => offset_aabb(x, y, z, 0.3125, 0.2, 0.0, 0.6875, 0.8, 0.375),   // SOUTH
            4 => offset_aabb(x, y, z, 0.3125, 0.2, 0.625, 0.6875, 0.8, 1.0),   // NORTH
            5 | 6 => offset_aabb(x, y, z, 0.25, 0.0, 0.25, 0.75, 0.6, 0.75),   // UP_Z / UP_X
            _ => offset_aabb(x, y, z, 0.25, 0.4, 0.25, 0.75, 1.0, 0.75),       // DOWN_X (0) / DOWN_Z (7)
        },

        // Pressure plates: stone (70), wooden (72), weighted light (147), weighted heavy (148).
        70 | 72 => {
            let max_y = if meta == 1 { 0.03125 } else { 0.0625 };
            offset_aabb(x, y, z, 0.0625, 0.0, 0.0625, 0.9375, max_y, 0.9375)
        }
        147 | 148 => {
            let max_y = if meta > 0 { 0.03125 } else { 0.0625 };
            offset_aabb(x, y, z, 0.0625, 0.0, 0.0625, 0.9375, max_y, 0.9375)
        }

        // Buttons: stone_button (77), wooden_button (143).
        77 | 143 => {
            let depth = if (meta & 8) != 0 { 0.0625 } else { 0.125 };
            match meta & 7 {
                0 => offset_aabb(x, y, z, 0.3125, 1.0 - depth, 0.375, 0.6875, 1.0, 0.625), // DOWN
                1 => offset_aabb(x, y, z, 0.0, 0.375, 0.3125, depth, 0.625, 0.6875),       // EAST
                2 => offset_aabb(x, y, z, 1.0 - depth, 0.375, 0.3125, 1.0, 0.625, 0.6875), // WEST
                3 => offset_aabb(x, y, z, 0.3125, 0.375, 0.0, 0.6875, 0.625, depth),       // SOUTH
                4 => offset_aabb(x, y, z, 0.3125, 0.375, 1.0 - depth, 0.6875, 0.625, 1.0), // NORTH
                _ => offset_aabb(x, y, z, 0.3125, 0.0, 0.375, 0.6875, depth, 0.625),       // UP (5+)
            }
        }

        // Snow layer (78): BlockSnow.setBlockBoundsBasedOnState uses LAYERS = (meta & 7) + 1 -> LAYERS / 8.0.
        78 => {
            let layers = (meta & 7) + 1;
            offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, (layers as f64) * 0.125, 1.0)
        }

        // Cactus (81): exact BlockCactus.getSelectedBoundingBox (0.0625..0.9375 horizontally, 0..1 vertically).
        81 => offset_aabb(x, y, z, 0.0625, 0.0, 0.0625, 0.9375, 1.0, 0.9375),

        // Sugar cane / Reeds (83): 0.125..0.875, 0..1, 0.125..0.875.
        83 => offset_aabb(x, y, z, 0.125, 0.0, 0.125, 0.875, 1.0, 0.875),

        // Fences: oak (85), nether_brick (113), spruce..acacia (188..=192).
        85 | 113 | 188..=192 => {
            let [north, south, west, east] = connections(world, x, y, z, |state| can_fence_connect(id, state));
            let min_x = if west { 0.0 } else { 0.375 };
            let max_x = if east { 1.0 } else { 0.625 };
            let min_z = if north { 0.0 } else { 0.375 };
            let max_z = if south { 1.0 } else { 0.625 };
            offset_aabb(x, y, z, min_x, 0.0, min_z, max_x, 1.0, max_z)
        }

        // Soul sand (88): exact BlockSoulSand.getSelectedBoundingBox is full cube (collision is 0..0.875).
        88 => Aabb::unit_block(x, y, z),

        // Nether portal (90): exact 1.8.9 `BlockPortal.getStateFromMeta` (`BlockPortal.java:202`):
        // `(meta & 3) == 2 ? EnumFacing.Axis.Z : EnumFacing.Axis.X` (metas 0, 1, 3 are all Axis X!).
        90 => {
            if (meta & 3) == 2 {
                offset_aabb(x, y, z, 0.375, 0.0, 0.0, 0.625, 1.0, 1.0)
            } else {
                offset_aabb(x, y, z, 0.0, 0.0, 0.375, 1.0, 1.0, 0.625)
            }
        }

        // Cake (92): min_x = (1 + bites * 2) / 16 = 0.0625 + bites * 0.125, y = 0..0.5, z = 0.0625..0.9375.
        92 => {
            let bites = (meta & 7).min(6);
            let min_x = 0.0625 + (bites as f64) * 0.125;
            offset_aabb(x, y, z, min_x, 0.0, 0.0625, 0.9375, 0.5, 0.9375)
        }

        // Redstone repeaters (93, 94) and comparators (149, 150): 0..0.125.
        93 | 94 | 149 | 150 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.125, 1.0),

        // Trapdoors: wooden (96), iron (167).
        96 | 167 => {
            let open = (meta & 4) != 0;
            if open {
                match meta & 3 {
                    0 => offset_aabb(x, y, z, 0.0, 0.0, 0.8125, 1.0, 1.0, 1.0), // NORTH
                    1 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 1.0, 0.1875), // SOUTH
                    2 => offset_aabb(x, y, z, 0.8125, 0.0, 0.0, 1.0, 1.0, 1.0), // WEST
                    _ => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 0.1875, 1.0, 1.0), // EAST
                }
            } else if (meta & 8) != 0 {
                offset_aabb(x, y, z, 0.0, 0.8125, 0.0, 1.0, 1.0, 1.0) // TOP
            } else {
                offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.1875, 1.0) // BOTTOM
            }
        }

        // Iron bars (101), glass pane (102), stained glass pane (160):
        // Exact 1.8.9 BlockPane.setBlockBoundsBasedOnState (isolated pane spans 0..1 on both axes).
        101 | 102 | 160 => {
            let [north, south, west, east] = connections(world, x, y, z, can_pane_connect);

            let (mut min_x, mut max_x) = (0.4375, 0.5625);
            let (mut min_z, mut max_z) = (0.4375, 0.5625);

            if (!west || !east) && (west || east || north || south) {
                if west {
                    min_x = 0.0;
                } else if east {
                    max_x = 1.0;
                }
            } else {
                min_x = 0.0;
                max_x = 1.0;
            }

            if (!north || !south) && (west || east || north || south) {
                if north {
                    min_z = 0.0;
                } else if south {
                    max_z = 1.0;
                }
            } else {
                min_z = 0.0;
                max_z = 1.0;
            }

            offset_aabb(x, y, z, min_x, 0.0, min_z, max_x, 1.0, max_z)
        }

        // Pumpkin / Melon stems (104, 105): 0.375..0.625, height = (age * 2 + 2) / 16.
        104 | 105 => {
            let age = (meta & 7) as f64;
            let max_y = (age * 2.0 + 2.0) / 16.0;
            offset_aabb(x, y, z, 0.375, 0.0, 0.375, 0.625, max_y, 0.625)
        }

        // Vine (106): exact BlockVine.setBlockBoundsBasedOnState (meta bits: 1=S, 2=W, 4=N, 8=E).
        106 => {
            let mut min_x = 1.0_f64;
            let mut min_y = 1.0_f64;
            let mut min_z = 1.0_f64;
            let mut max_x = 0.0_f64;
            let mut max_y = 0.0_f64;
            let mut max_z = 0.0_f64;
            let mut has_side = false;

            if (meta & 2) != 0 {
                // WEST
                max_x = max_x.max(0.0625);
                min_x = 0.0;
                min_y = 0.0;
                max_y = 1.0;
                min_z = 0.0;
                max_z = 1.0;
                has_side = true;
            }
            if (meta & 8) != 0 {
                // EAST
                min_x = min_x.min(0.9375);
                max_x = 1.0;
                min_y = 0.0;
                max_y = 1.0;
                min_z = 0.0;
                max_z = 1.0;
                has_side = true;
            }
            if (meta & 4) != 0 {
                // NORTH
                max_z = max_z.max(0.0625);
                min_z = 0.0;
                min_x = 0.0;
                max_x = 1.0;
                min_y = 0.0;
                max_y = 1.0;
                has_side = true;
            }
            if (meta & 1) != 0 {
                // SOUTH
                min_z = min_z.min(0.9375);
                max_z = 1.0;
                min_x = 0.0;
                max_x = 1.0;
                min_y = 0.0;
                max_y = 1.0;
                has_side = true;
            }
            if !has_side && can_vine_attach_to(world.lookup_block_state(x, y + 1, z)) {
                min_y = min_y.min(0.9375);
                max_y = 1.0;
                min_x = 0.0;
                max_x = 1.0;
                min_z = 0.0;
                max_z = 1.0;
            }
            // Exact 1.8.9 `BlockVine.setBlockBoundsBasedOnState` (`BlockVine.java:74-133`):
            // when no side is attached and ceiling is not solid, bounds remain inverted `[1,1,1,0,0,0]`.
            offset_aabb(x, y, z, min_x, min_y, min_z, max_x, max_y, max_z)
        }

        // Fence gates: oak (107), spruce..acacia (183..=187).
        107 | 183..=187 => {
            if (meta & 1) == 0 {
                // Facing SOUTH (0) or NORTH (2) -> Axis Z
                offset_aabb(x, y, z, 0.0, 0.0, 0.375, 1.0, 1.0, 0.625)
            } else {
                // Facing WEST (1) or EAST (3) -> Axis X
                offset_aabb(x, y, z, 0.375, 0.0, 0.0, 0.625, 1.0, 1.0)
            }
        }

        // Lily pad (111): 0..0.015625
        111 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.015625, 1.0),

        // Enchanting table (116): 0..0.75
        116 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.75, 1.0),

        // Brewing stand (117): exact 1.8.9 base plate selection bounds (0..0.125).
        117 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.125, 1.0),

        // Cauldron (118) & Hopper (154): exact 1.8.9 selection bounds are full unit cube.
        118 | 154 => Aabb::unit_block(x, y, z),

        // End portal (119): 0..0.0625
        119 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.0625, 1.0),

        // End portal frame (120): 0..0.8125
        120 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.8125, 1.0),

        // Dragon egg (122): 0.0625..0.9375 horizontally, 0..1 vertically.
        122 => offset_aabb(x, y, z, 0.0625, 0.0, 0.0625, 0.9375, 1.0, 0.9375),

        // Cocoa (127): exact BlockCocoa.setBlockBoundsBasedOnState.
        127 => {
            let age = ((meta >> 2) & 3).min(2) as f64;
            let width = 4.0 + age * 2.0;
            let height = 5.0 + age * 2.0;
            let half_w = width / 2.0;
            let min_y = (12.0 - height) / 16.0;
            match meta & 3 {
                // SOUTH (0)
                0 => offset_aabb(
                    x,
                    y,
                    z,
                    (8.0 - half_w) / 16.0,
                    min_y,
                    (15.0 - width) / 16.0,
                    (8.0 + half_w) / 16.0,
                    0.75,
                    0.9375,
                ),
                // WEST (1)
                1 => offset_aabb(
                    x,
                    y,
                    z,
                    0.0625,
                    min_y,
                    (8.0 - half_w) / 16.0,
                    (1.0 + width) / 16.0,
                    0.75,
                    (8.0 + half_w) / 16.0,
                ),
                // NORTH (2)
                2 => offset_aabb(
                    x,
                    y,
                    z,
                    (8.0 - half_w) / 16.0,
                    min_y,
                    0.0625,
                    (8.0 + half_w) / 16.0,
                    0.75,
                    (1.0 + width) / 16.0,
                ),
                // EAST (3)
                _ => offset_aabb(
                    x,
                    y,
                    z,
                    (15.0 - width) / 16.0,
                    min_y,
                    (8.0 - half_w) / 16.0,
                    0.9375,
                    0.75,
                    (8.0 + half_w) / 16.0,
                ),
            }
        }

        // Tripwire hook (131): facing = EnumFacing.getHorizontal(meta & 3).
        131 => match meta & 3 {
            0 => offset_aabb(x, y, z, 0.3125, 0.2, 0.0, 0.6875, 0.8, 0.375),   // SOUTH
            1 => offset_aabb(x, y, z, 0.625, 0.2, 0.3125, 1.0, 0.8, 0.6875),   // WEST
            2 => offset_aabb(x, y, z, 0.3125, 0.2, 0.625, 0.6875, 0.8, 1.0),   // NORTH
            _ => offset_aabb(x, y, z, 0.0, 0.2, 0.3125, 0.375, 0.8, 0.6875),   // EAST
        },

        // Tripwire (132): exact BlockTripWire.setBlockBoundsBasedOnState.
        132 => {
            let suspended = (meta & 2) != 0;
            let attached = (meta & 4) != 0;
            if !suspended {
                offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.09375, 1.0)
            } else if !attached {
                offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.5, 1.0)
            } else {
                offset_aabb(x, y, z, 0.0, 0.0625, 0.0, 1.0, 0.15625, 1.0)
            }
        }

        // Cobblestone wall (139): exact BlockWall.setBlockBoundsBasedOnState.
        139 => {
            let [north, south, west, east] = connections(world, x, y, z, can_wall_connect);

            let mut min_x = if west { 0.0 } else { 0.25 };
            let mut max_x = if east { 1.0 } else { 0.75 };
            let mut min_z = if north { 0.0 } else { 0.25 };
            let mut max_z = if south { 1.0 } else { 0.75 };
            let mut max_y = 1.0;

            if north && south && !west && !east {
                max_y = 0.8125;
                min_x = 0.3125;
                max_x = 0.6875;
            } else if !north && !south && west && east {
                max_y = 0.8125;
                min_z = 0.3125;
                max_z = 0.6875;
            }

            offset_aabb(x, y, z, min_x, 0.0, min_z, max_x, max_y, max_z)
        }

        // Flower pot (140): 0.3125..0.6875, 0..0.375, 0.3125..0.6875.
        140 => offset_aabb(x, y, z, 0.3125, 0.0, 0.3125, 0.6875, 0.375, 0.6875),

        // Skull (144): exact BlockSkull.setBlockBoundsBasedOnState.
        144 => match meta & 7 {
            2 => offset_aabb(x, y, z, 0.25, 0.25, 0.5, 0.75, 0.75, 1.0), // NORTH
            3 => offset_aabb(x, y, z, 0.25, 0.25, 0.0, 0.75, 0.75, 0.5), // SOUTH
            4 => offset_aabb(x, y, z, 0.5, 0.25, 0.25, 1.0, 0.75, 0.75), // WEST
            5 => offset_aabb(x, y, z, 0.0, 0.25, 0.25, 0.5, 0.75, 0.75), // EAST
            _ => offset_aabb(x, y, z, 0.25, 0.0, 0.25, 0.75, 0.5, 0.75), // UP (floor)
        },

        // Anvil (145): facing = EnumFacing.getHorizontal(meta & 3).
        // Axis X (WEST=1, EAST=3) -> z 0.125..0.875; Axis Z (SOUTH=0, NORTH=2) -> x 0.125..0.875.
        145 => {
            if (meta & 1) == 1 {
                offset_aabb(x, y, z, 0.0, 0.0, 0.125, 1.0, 1.0, 0.875)
            } else {
                offset_aabb(x, y, z, 0.125, 0.0, 0.0, 0.875, 1.0, 1.0)
            }
        }

        // Daylight detectors (151, 178): 0..0.375
        151 | 178 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.375, 1.0),

        // Carpet (171): 0..0.0625
        171 => offset_aabb(x, y, z, 0.0, 0.0, 0.0, 1.0, 0.0625, 1.0),

        // All other blocks: full unit cube.
        _ => Aabb::unit_block(x, y, z),
    };

    Some(bb)
}

// Fluid height, flow vector, and push acceleration (BlockLiquid + World)

/// Exact Minecraft 1.8.9 `BlockLiquid.getLiquidHeightPercent(int meta)`.
///
/// Returns `((meta >= 8 ? 0 : meta) + 1) / 9.0`.
/// Note: in vanilla 1.8.9 this value is the *drop* from the top of the block, so the fluid
/// surface is at `y + 1.0 - liquid_height_percent(meta)`.
#[inline]
pub fn liquid_height_percent(meta: u8) -> f32 {
    let clamped = if meta >= 8 { 0 } else { meta };
    (clamped as f32 + 1.0) / 9.0
}

#[inline]
const fn is_matching_liquid(state: u16, is_lava: bool) -> bool {
    let id = blocks::block_id(state);
    if is_lava {
        id == 10 || id == 11
    } else {
        id == 8 || id == 9
    }
}

/// `Material.blocksMovement()` for a block state.
#[inline]
const fn material_blocks_movement(state: u16) -> bool {
    let id = blocks::block_id(state);
    if id == 0 || id >= crate::BLOCK_ID_COUNT as u16 {
        return false;
    }
    // Non-blocking materials in 1.8.9 Material.java:
    // - MaterialTransparent: air (0), fire (51)
    // - MaterialLiquid: water (8, 9), lava (10, 11)
    // - MaterialLogic: plants (6, 37..=40, 59, 83, 104, 105, 111, 115, 141, 142, 175),
    //   vine (31, 32, 106), circuits (27, 28, 50, 55, 65, 66, 69, 75..=77, 93, 94, 131, 132,
    //   140, 143, 144, 149, 150, 157), carpet (171), snow_layer (78)
    // - MaterialPortal: portal (90), end_portal (119)
    // - Material.web: web (30) overrides blocksMovement() -> false
    !matches!(
        id,
        0 | 6
            | 8..=11
            | 27
            | 28
            | 30..=32
            | 37..=40
            | 50
            | 51
            | 55
            | 59
            | 65
            | 66
            | 69
            | 75..=78
            | 83
            | 90
            | 93
            | 94
            | 104..=106
            | 111
            | 115
            | 119
            | 127
            | 131
            | 132
            | 140..=144
            | 149
            | 150
            | 157
            | 171
            | 175
    )
}

/// `Material.isSolid()` for a block state.
#[inline]
const fn material_is_solid(state: u16) -> bool {
    let id = blocks::block_id(state);
    // Identical to material_blocks_movement except Material.web (30) has isSolid() == true.
    id == 30 || material_blocks_movement(state)
}

/// `BlockLiquid.isBlockSolid` for horizontal directions (`EnumFacing.Plane.HORIZONTAL`).
#[inline]
const fn is_block_solid_for_liquid(state: u16, is_lava: bool) -> bool {
    if is_matching_liquid(state, is_lava) {
        return false;
    }
    // Material.ice (79) returns false in BlockLiquid.isBlockSolid (packed_ice 174 is solid).
    if blocks::block_id(state) == 79 {
        return false;
    }
    material_is_solid(state)
}

/// Shared block queries for fluid flow, selection bounds and voxel rays.
/// A non-client view need not expose animated piston data. Moving piston
/// blocks are excluded by the ray selector regardless of this extra data.
pub trait BlockStateLookup {
    fn lookup_block_state(&self, x: i32, y: i32, z: i32) -> u16;

    fn moving_piston_at(&self, _pos: BlockPos) -> Option<&crate::MovingPistonClient> {
        None
    }
}

impl BlockStateLookup for ClientWorld {
    #[inline]
    fn lookup_block_state(&self, x: i32, y: i32, z: i32) -> u16 {
        self.get_block(x, y, z)
    }

    #[inline]
    fn moving_piston_at(&self, pos: BlockPos) -> Option<&crate::MovingPistonClient> {
        self.moving_pistons.get(&pos)
    }
}

/// `BlockLiquid.getEffectiveFlowDecay`: returns `-1` if not matching liquid,
/// `0` if level `>= 8`, otherwise `level` (`0..=7`).
#[inline]
fn effective_flow_decay<W: BlockStateLookup + ?Sized>(
    world: &W,
    x: i32,
    y: i32,
    z: i32,
    is_lava: bool,
) -> i32 {
    let state = world.lookup_block_state(x, y, z);
    if !is_matching_liquid(state, is_lava) {
        return -1;
    }
    let level = blocks::meta(state) as i32;
    if level >= 8 { 0 } else { level }
}

/// `Vec3.normalize()` (returns zero vector when length `< 1.0e-4`).
#[inline]
fn normalize_vec3(v: [f64; 3]) -> [f64; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len < 1.0e-4 {
        [0.0, 0.0, 0.0]
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

/// Exact Minecraft 1.8.9 `BlockLiquid.getFlowVector(IBlockAccess, BlockPos)`.
///
/// Compares the block's effective flow decay against all 4 cardinal horizontal neighbors
/// (including step-down flow into `neighbor.down()` when the horizontal neighbor does not
/// block movement), adds the `(0, -6, 0)` falling-liquid downward vector when `level >= 8`
/// and any cardinal neighbor (at `y` or `y + 1`) is solid, and normalizes the result.
pub fn compute_liquid_flow_vector<W: BlockStateLookup + ?Sized>(
    world: &W,
    x: i32,
    y: i32,
    z: i32,
    is_lava: bool,
) -> [f64; 3] {
    let self_state = world.lookup_block_state(x, y, z);
    if !is_matching_liquid(self_state, is_lava) {
        return [0.0, 0.0, 0.0];
    }

    let self_level = blocks::meta(self_state);
    let my_decay = if self_level >= 8 { 0 } else { self_level as i32 };
    let mut vec = [0.0_f64; 3];

    // EnumFacing.Plane.HORIZONTAL: NORTH (0,-1), EAST (+1,0), SOUTH (0,+1), WEST (-1,0)
    const HORIZONTAL_OFFSETS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

    for (dx, dz) in HORIZONTAL_OFFSETS {
        let nx = x + dx;
        let nz = z + dz;
        let n_decay = effective_flow_decay(world, nx, y, nz, is_lava);
        if n_decay < 0 {
            let n_state = world.lookup_block_state(nx, y, nz);
            if !material_blocks_movement(n_state) {
                let down_decay = effective_flow_decay(world, nx, y - 1, nz, is_lava);
                if down_decay >= 0 {
                    let diff = down_decay - (my_decay - 8);
                    vec[0] += (dx * diff) as f64;
                    vec[2] += (dz * diff) as f64;
                }
            }
        } else {
            let diff = n_decay - my_decay;
            vec[0] += (dx * diff) as f64;
            vec[2] += (dz * diff) as f64;
        }
    }

    if self_level >= 8 {
        for (dx, dz) in HORIZONTAL_OFFSETS {
            let nx = x + dx;
            let nz = z + dz;
            if is_block_solid_for_liquid(world.lookup_block_state(nx, y, nz), is_lava)
                || is_block_solid_for_liquid(world.lookup_block_state(nx, y + 1, nz), is_lava)
            {
                vec = normalize_vec3(vec);
                vec[1] -= 6.0;
                break;
            }
        }
    }

    normalize_vec3(vec)
}

/// Exact Minecraft 1.8.9 `World.handleMaterialAcceleration(AxisAlignedBB, Material, Entity)`.
///
/// Iterates over every block cell intersecting `entity_bb` using vanilla's loop bounds
/// `[floor(min), floor(max + 1))`, checks each matching liquid block's surface height
/// `(y + 1) - liquid_height_percent(level)`, sums each liquid block's normalized flow
/// vector (`BlockLiquid.modifyAcceleration`), and if the summed vector is non-zero,
/// normalizes it and multiplies by `0.014` (`FLUID_PUSH_ACCELERATION`).
///
/// Returns `(accel_vec, in_fluid)`.
///
/// Note: `Entity.handleWaterMovement()` calls `handleMaterialAcceleration` with
/// `entity_bb.expand(0.0, -0.4000000059604645, 0.0).contract(0.001, 0.001, 0.001)`.
#[cfg(test)]
fn compute_fluid_push_acceleration(
    world: &ClientWorld,
    entity_bb: Aabb,
    is_lava: bool,
) -> ([f64; 3], bool) {
    if entity_bb.has_nan() {
        return ([0.0, 0.0, 0.0], false);
    }

    let min_x = jmath::floor_double(entity_bb.min_x);
    let max_x = jmath::floor_double(entity_bb.max_x + 1.0);
    let raw_min_y = jmath::floor_double(entity_bb.min_y);
    let raw_max_y = jmath::floor_double(entity_bb.max_y + 1.0);
    let min_y = raw_min_y.max(0);
    let max_y = raw_max_y.min(256);
    let min_z = jmath::floor_double(entity_bb.min_z);
    let max_z = jmath::floor_double(entity_bb.max_z + 1.0);

    let mut in_fluid = false;
    let mut flow_sum = [0.0_f64; 3];

    for x in min_x..max_x {
        for y in min_y..max_y {
            for z in min_z..max_z {
                let state = world.lookup_block_state(x, y, z);
                if is_matching_liquid(state, is_lava) {
                    let level = blocks::meta(state);
                    let surface_y = (y + 1) as f64 - (liquid_height_percent(level) as f64);
                    if (raw_max_y as f64) >= surface_y {
                        in_fluid = true;
                        let flow = compute_liquid_flow_vector(world, x, y, z, is_lava);
                        flow_sum[0] += flow[0];
                        flow_sum[1] += flow[1];
                        flow_sum[2] += flow[2];
                    }
                }
            }
        }
    }

    let len =
        (flow_sum[0] * flow_sum[0] + flow_sum[1] * flow_sum[1] + flow_sum[2] * flow_sum[2]).sqrt();
    if len > 0.0 {
        let dir = normalize_vec3(flow_sum);
        (
            [
                dir[0] * FLUID_PUSH_ACCELERATION,
                dir[1] * FLUID_PUSH_ACCELERATION,
                dir[2] * FLUID_PUSH_ACCELERATION,
            ],
            in_fluid,
        )
    } else {
        ([0.0, 0.0, 0.0], in_fluid)
    }
}

#[cfg(test)]
mod tests;
