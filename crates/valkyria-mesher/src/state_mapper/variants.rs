//! Blockstate names and variant keys in metadata order, shared by mapping and preload.

// The mask bits are N=1, S=2, W=4, E=8. JSON keys sort properties by
// name, so extra properties go before east, before north, or before west.
// Expand the same 16 masks for each group at compile time.
macro_rules! cardinal_keys {
    ($(($prefix:literal, $before_north:literal, $before_west:literal)),+ $(,)?) => {
        [$(
            concat!($prefix, "east=false,", $before_north, "north=false,south=false,", $before_west, "west=false"),
            concat!($prefix, "east=false,", $before_north, "north=true,south=false,", $before_west, "west=false"),
            concat!($prefix, "east=false,", $before_north, "north=false,south=true,", $before_west, "west=false"),
            concat!($prefix, "east=false,", $before_north, "north=true,south=true,", $before_west, "west=false"),
            concat!($prefix, "east=false,", $before_north, "north=false,south=false,", $before_west, "west=true"),
            concat!($prefix, "east=false,", $before_north, "north=true,south=false,", $before_west, "west=true"),
            concat!($prefix, "east=false,", $before_north, "north=false,south=true,", $before_west, "west=true"),
            concat!($prefix, "east=false,", $before_north, "north=true,south=true,", $before_west, "west=true"),
            concat!($prefix, "east=true,", $before_north, "north=false,south=false,", $before_west, "west=false"),
            concat!($prefix, "east=true,", $before_north, "north=true,south=false,", $before_west, "west=false"),
            concat!($prefix, "east=true,", $before_north, "north=false,south=true,", $before_west, "west=false"),
            concat!($prefix, "east=true,", $before_north, "north=true,south=true,", $before_west, "west=false"),
            concat!($prefix, "east=true,", $before_north, "north=false,south=false,", $before_west, "west=true"),
            concat!($prefix, "east=true,", $before_north, "north=true,south=false,", $before_west, "west=true"),
            concat!($prefix, "east=true,", $before_north, "north=false,south=true,", $before_west, "west=true"),
            concat!($prefix, "east=true,", $before_north, "north=true,south=true,", $before_west, "west=true"),
        )+]
    };
}

/// All 13 vanilla 1.8.9 stair blockstate file names.
pub(crate) const ALL_STAIR_BLOCKSTATES: [&str; 13] = [
    "oak_stairs",
    "stone_stairs",
    "brick_stairs",
    "stone_brick_stairs",
    "nether_brick_stairs",
    "sandstone_stairs",
    "spruce_stairs",
    "birch_stairs",
    "jungle_stairs",
    "quartz_stairs",
    "acacia_stairs",
    "dark_oak_stairs",
    "red_sandstone_stairs",
];

/// All 40 stair variant keys indexed by `(shape as usize) * 8 + (meta & 7)`
/// where `shape`: `0=straight, 1=inner_left, 2=inner_right, 3=outer_left, 4=outer_right`,
/// and `meta & 7`: `0..4 = bottom E/W/S/N`, `4..8 = top E/W/S/N`.
pub(crate) const STAIR_VARIANTS: [&str; 40] = [
    // straight
    "facing=east,half=bottom,shape=straight",
    "facing=west,half=bottom,shape=straight",
    "facing=south,half=bottom,shape=straight",
    "facing=north,half=bottom,shape=straight",
    "facing=east,half=top,shape=straight",
    "facing=west,half=top,shape=straight",
    "facing=south,half=top,shape=straight",
    "facing=north,half=top,shape=straight",
    // inner_left
    "facing=east,half=bottom,shape=inner_left",
    "facing=west,half=bottom,shape=inner_left",
    "facing=south,half=bottom,shape=inner_left",
    "facing=north,half=bottom,shape=inner_left",
    "facing=east,half=top,shape=inner_left",
    "facing=west,half=top,shape=inner_left",
    "facing=south,half=top,shape=inner_left",
    "facing=north,half=top,shape=inner_left",
    // inner_right
    "facing=east,half=bottom,shape=inner_right",
    "facing=west,half=bottom,shape=inner_right",
    "facing=south,half=bottom,shape=inner_right",
    "facing=north,half=bottom,shape=inner_right",
    "facing=east,half=top,shape=inner_right",
    "facing=west,half=top,shape=inner_right",
    "facing=south,half=top,shape=inner_right",
    "facing=north,half=top,shape=inner_right",
    // outer_left
    "facing=east,half=bottom,shape=outer_left",
    "facing=west,half=bottom,shape=outer_left",
    "facing=south,half=bottom,shape=outer_left",
    "facing=north,half=bottom,shape=outer_left",
    "facing=east,half=top,shape=outer_left",
    "facing=west,half=top,shape=outer_left",
    "facing=south,half=top,shape=outer_left",
    "facing=north,half=top,shape=outer_left",
    // outer_right
    "facing=east,half=bottom,shape=outer_right",
    "facing=west,half=bottom,shape=outer_right",
    "facing=south,half=bottom,shape=outer_right",
    "facing=north,half=bottom,shape=outer_right",
    "facing=east,half=top,shape=outer_right",
    "facing=west,half=top,shape=outer_right",
    "facing=south,half=top,shape=outer_right",
    "facing=north,half=top,shape=outer_right",
];

/// All 15 vanilla 1.8.9 single-slab blockstate file names.
pub(crate) const ALL_SLAB_BLOCKSTATES: [&str; 15] = [
    "stone_slab",
    "sandstone_slab",
    "wood_old_slab",
    "cobblestone_slab",
    "brick_slab",
    "stone_brick_slab",
    "nether_brick_slab",
    "quartz_slab",
    "oak_slab",
    "spruce_slab",
    "birch_slab",
    "jungle_slab",
    "acacia_slab",
    "dark_oak_slab",
    "red_sandstone_slab",
];

pub(crate) const SLAB_VARIANTS: [&str; 2] = ["half=bottom", "half=top"];

/// All 3 vanilla 1.8.9 torch blockstate file names.
pub(crate) const ALL_TORCH_BLOCKSTATES: [&str; 3] =
    ["torch", "redstone_torch", "unlit_redstone_torch"];

pub(crate) const TORCH_VARIANTS: [&str; 5] = [
    "facing=up",
    "facing=east",
    "facing=west",
    "facing=south",
    "facing=north",
];

/// All 7 vanilla 1.8.9 fence blockstate file names.
pub(crate) const ALL_FENCE_BLOCKSTATES: [&str; 7] = [
    "fence",
    "nether_brick_fence",
    "spruce_fence",
    "birch_fence",
    "jungle_fence",
    "dark_oak_fence",
    "acacia_fence",
];

/// Cardinal NSEW connection variant keys indexed by `neighbors_solid & 0x0F`
/// (`N = 1, S = 2, W = 4, E = 8`). Shared by fences, glass panes, stained glass panes, and iron bars.
pub(crate) const NSEW_VARIANTS: [&str; 16] = cardinal_keys![("", "", "")];

/// Cobblestone wall variant keys indexed by `(up << 4) | (neighbors_solid & 0x0F)` (`N=1, S=2, W=4, E=8`).
/// Matches vanilla `BlockWall`: `up=true` when `!is_air(above)` or corner/end/post; `up=false` only
/// for straight N-S or straight E-W segments with air directly above.
pub(crate) const WALL_VARIANTS: [&str; 32] = cardinal_keys![
    ("", "", "up=false,"),
    ("", "", "up=true,"),
];

/// All 6 vanilla 1.8.9 fence gate blockstate file names.
pub(crate) const ALL_FENCE_GATE_BLOCKSTATES: [&str; 6] = [
    "fence_gate",
    "spruce_fence_gate",
    "birch_fence_gate",
    "jungle_fence_gate",
    "dark_oak_fence_gate",
    "acacia_fence_gate",
];

/// Fence gate variant keys indexed by `(in_wall << 3) | (meta & 7)` (`meta & 3`: 0=S, 1=W, 2=N, 3=E; bit 2 = open).
pub(crate) const FENCE_GATE_VARIANTS: [&str; 16] = [
    "facing=south,in_wall=false,open=false",
    "facing=west,in_wall=false,open=false",
    "facing=north,in_wall=false,open=false",
    "facing=east,in_wall=false,open=false",
    "facing=south,in_wall=false,open=true",
    "facing=west,in_wall=false,open=true",
    "facing=north,in_wall=false,open=true",
    "facing=east,in_wall=false,open=true",
    "facing=south,in_wall=true,open=false",
    "facing=west,in_wall=true,open=false",
    "facing=north,in_wall=true,open=false",
    "facing=east,in_wall=true,open=false",
    "facing=south,in_wall=true,open=true",
    "facing=west,in_wall=true,open=true",
    "facing=north,in_wall=true,open=true",
    "facing=east,in_wall=true,open=true",
];

/// All 7 vanilla 1.8.9 door blockstate file names.
pub(crate) const ALL_DOOR_BLOCKSTATES: [&str; 7] = [
    "wooden_door",
    "iron_door",
    "spruce_door",
    "birch_door",
    "jungle_door",
    "acacia_door",
    "dark_oak_door",
];

/// All 32 door variant keys indexed by `(upper << 4) | (hinge_right << 3) | (open << 2) | (facing_meta & 3)`
/// where `facing_meta` matches 1.8.9 `BlockDoor`: `0=east, 1=south, 2=west, 3=north`.
pub(crate) const ALL_DOOR_VARIANTS: [&str; 32] = [
    // lower, hinge=left, open=false
    "facing=east,half=lower,hinge=left,open=false",
    "facing=south,half=lower,hinge=left,open=false",
    "facing=west,half=lower,hinge=left,open=false",
    "facing=north,half=lower,hinge=left,open=false",
    // lower, hinge=left, open=true
    "facing=east,half=lower,hinge=left,open=true",
    "facing=south,half=lower,hinge=left,open=true",
    "facing=west,half=lower,hinge=left,open=true",
    "facing=north,half=lower,hinge=left,open=true",
    // lower, hinge=right, open=false
    "facing=east,half=lower,hinge=right,open=false",
    "facing=south,half=lower,hinge=right,open=false",
    "facing=west,half=lower,hinge=right,open=false",
    "facing=north,half=lower,hinge=right,open=false",
    // lower, hinge=right, open=true
    "facing=east,half=lower,hinge=right,open=true",
    "facing=south,half=lower,hinge=right,open=true",
    "facing=west,half=lower,hinge=right,open=true",
    "facing=north,half=lower,hinge=right,open=true",
    // upper, hinge=left, open=false
    "facing=east,half=upper,hinge=left,open=false",
    "facing=south,half=upper,hinge=left,open=false",
    "facing=west,half=upper,hinge=left,open=false",
    "facing=north,half=upper,hinge=left,open=false",
    // upper, hinge=left, open=true
    "facing=east,half=upper,hinge=left,open=true",
    "facing=south,half=upper,hinge=left,open=true",
    "facing=west,half=upper,hinge=left,open=true",
    "facing=north,half=upper,hinge=left,open=true",
    // upper, hinge=right, open=false
    "facing=east,half=upper,hinge=right,open=false",
    "facing=south,half=upper,hinge=right,open=false",
    "facing=west,half=upper,hinge=right,open=false",
    "facing=north,half=upper,hinge=right,open=false",
    // upper, hinge=right, open=true
    "facing=east,half=upper,hinge=right,open=true",
    "facing=south,half=upper,hinge=right,open=true",
    "facing=west,half=upper,hinge=right,open=true",
    "facing=north,half=upper,hinge=right,open=true",
];

/// Trapdoor variant keys indexed by `meta & 15`:
/// `meta & 3`: `0=north, 1=south, 2=west, 3=east`; bit 2 (`& 4`): `open`; bit 3 (`& 8`): `half=top`.
pub(crate) const TRAPDOOR_VARIANTS: [&str; 16] = [
    // bottom, closed
    "facing=north,half=bottom,open=false",
    "facing=south,half=bottom,open=false",
    "facing=west,half=bottom,open=false",
    "facing=east,half=bottom,open=false",
    // bottom, open
    "facing=north,half=bottom,open=true",
    "facing=south,half=bottom,open=true",
    "facing=west,half=bottom,open=true",
    "facing=east,half=bottom,open=true",
    // top, closed
    "facing=north,half=top,open=false",
    "facing=south,half=top,open=false",
    "facing=west,half=top,open=false",
    "facing=east,half=top,open=false",
    // top, open
    "facing=north,half=top,open=true",
    "facing=south,half=top,open=true",
    "facing=west,half=top,open=true",
    "facing=east,half=top,open=true",
];

/// Regular rail variant keys indexed by `meta` (`0..=9`).
pub(crate) const RAIL_VARIANTS: [&str; 10] = [
    "shape=north_south",
    "shape=east_west",
    "shape=ascending_east",
    "shape=ascending_west",
    "shape=ascending_north",
    "shape=ascending_south",
    "shape=south_east",
    "shape=south_west",
    "shape=north_west",
    "shape=north_east",
];

/// Powered/detector/activator rail variant keys indexed by `(powered * 6) + shape_idx (0..6)`.
pub(crate) const POWERED_RAIL_VARIANTS: [&str; 12] = [
    "powered=false,shape=north_south",
    "powered=false,shape=east_west",
    "powered=false,shape=ascending_east",
    "powered=false,shape=ascending_west",
    "powered=false,shape=ascending_north",
    "powered=false,shape=ascending_south",
    "powered=true,shape=north_south",
    "powered=true,shape=east_west",
    "powered=true,shape=ascending_east",
    "powered=true,shape=ascending_west",
    "powered=true,shape=ascending_north",
    "powered=true,shape=ascending_south",
];

/// Bed variant keys indexed by `((is_head) << 2) | (meta & 3)` where `0=S, 1=W, 2=N, 3=E`.
pub(crate) const BED_VARIANTS: [&str; 8] = [
    "facing=south,part=foot",
    "facing=west,part=foot",
    "facing=north,part=foot",
    "facing=east,part=foot",
    "facing=south,part=head",
    "facing=west,part=head",
    "facing=north,part=head",
    "facing=east,part=head",
];

/// Ladder facing variants.
pub(crate) const LADDER_VARIANTS: [&str; 4] = [
    "facing=north",
    "facing=south",
    "facing=west",
    "facing=east",
];

/// Button variants indexed by `(powered * 6) + dir_idx (0=down,1=east,2=west,3=south,4=north,5=up)`.
pub(crate) const BUTTON_VARIANTS: [&str; 12] = [
    "facing=down,powered=false",
    "facing=east,powered=false",
    "facing=west,powered=false",
    "facing=south,powered=false",
    "facing=north,powered=false",
    "facing=up,powered=false",
    "facing=down,powered=true",
    "facing=east,powered=true",
    "facing=west,powered=true",
    "facing=south,powered=true",
    "facing=north,powered=true",
    "facing=up,powered=true",
];

/// Lever variants indexed by `meta & 15` (`meta & 7` = `EnumOrientation`, bit 3 = powered).
pub(crate) const LEVER_VARIANTS: [&str; 16] = [
    "facing=down_x,powered=false",
    "facing=east,powered=false",
    "facing=west,powered=false",
    "facing=south,powered=false",
    "facing=north,powered=false",
    "facing=up_z,powered=false",
    "facing=up_x,powered=false",
    "facing=down_z,powered=false",
    "facing=down_x,powered=true",
    "facing=east,powered=true",
    "facing=west,powered=true",
    "facing=south,powered=true",
    "facing=north,powered=true",
    "facing=up_z,powered=true",
    "facing=up_x,powered=true",
    "facing=down_z,powered=true",
];

/// Brewing stand variants indexed by `meta & 7` (bits 0, 1, 2 = bottle slots 0, 1, 2).
pub(crate) const BREWING_STAND_VARIANTS: [&str; 8] = [
    "has_bottle_0=false,has_bottle_1=false,has_bottle_2=false",
    "has_bottle_0=true,has_bottle_1=false,has_bottle_2=false",
    "has_bottle_0=false,has_bottle_1=true,has_bottle_2=false",
    "has_bottle_0=true,has_bottle_1=true,has_bottle_2=false",
    "has_bottle_0=false,has_bottle_1=false,has_bottle_2=true",
    "has_bottle_0=true,has_bottle_1=false,has_bottle_2=true",
    "has_bottle_0=false,has_bottle_1=true,has_bottle_2=true",
    "has_bottle_0=true,has_bottle_1=true,has_bottle_2=true",
];

/// Anvil variants indexed by `(damage.min(2) * 4) + (meta & 3)` where `0=S, 1=W, 2=N, 3=E`.
pub(crate) const ANVIL_VARIANTS: [&str; 12] = [
    "damage=0,facing=south",
    "damage=0,facing=west",
    "damage=0,facing=north",
    "damage=0,facing=east",
    "damage=1,facing=south",
    "damage=1,facing=west",
    "damage=1,facing=north",
    "damage=1,facing=east",
    "damage=2,facing=south",
    "damage=2,facing=west",
    "damage=2,facing=north",
    "damage=2,facing=east",
];

pub(crate) const CAULDRON_VARIANTS: [&str; 4] = ["level=0", "level=1", "level=2", "level=3"];

pub(crate) const POWER_0_15: [&str; 16] = [
    "power=0", "power=1", "power=2", "power=3", "power=4", "power=5", "power=6", "power=7",
    "power=8", "power=9", "power=10", "power=11", "power=12", "power=13", "power=14", "power=15",
];

pub(crate) const AGE_0_7: [&str; 8] = [
    "age=0", "age=1", "age=2", "age=3", "age=4", "age=5", "age=6", "age=7",
];

pub(crate) const MOISTURE_0_7: [&str; 8] = [
    "moisture=0",
    "moisture=1",
    "moisture=2",
    "moisture=3",
    "moisture=4",
    "moisture=5",
    "moisture=6",
    "moisture=7",
];

pub(crate) const SNOW_LAYERS: [&str; 8] = [
    "layers=1", "layers=2", "layers=3", "layers=4", "layers=5", "layers=6", "layers=7", "layers=8",
];

pub(crate) const CAKE_BITES: [&str; 7] = [
    "bites=0", "bites=1", "bites=2", "bites=3", "bites=4", "bites=5", "bites=6",
];

pub(crate) const END_PORTAL_FRAME_VARIANTS: [&str; 8] = [
    "eye=false,facing=south",
    "eye=false,facing=west",
    "eye=false,facing=north",
    "eye=false,facing=east",
    "eye=true,facing=south",
    "eye=true,facing=west",
    "eye=true,facing=north",
    "eye=true,facing=east",
];

pub(crate) const HOPPER_VARIANTS: [&str; 5] = [
    "facing=down",
    "facing=north",
    "facing=south",
    "facing=west",
    "facing=east",
];

pub(crate) const STAINED_GLASS_PANE_BLOCKSTATES: [&str; 16] = [
    "white_stained_glass_pane",
    "orange_stained_glass_pane",
    "magenta_stained_glass_pane",
    "light_blue_stained_glass_pane",
    "yellow_stained_glass_pane",
    "lime_stained_glass_pane",
    "pink_stained_glass_pane",
    "gray_stained_glass_pane",
    "silver_stained_glass_pane",
    "cyan_stained_glass_pane",
    "purple_stained_glass_pane",
    "blue_stained_glass_pane",
    "brown_stained_glass_pane",
    "green_stained_glass_pane",
    "red_stained_glass_pane",
    "black_stained_glass_pane",
];

pub(crate) const CARPET_BLOCKSTATES: [&str; 16] = [
    "white_carpet",
    "orange_carpet",
    "magenta_carpet",
    "light_blue_carpet",
    "yellow_carpet",
    "lime_carpet",
    "pink_carpet",
    "gray_carpet",
    "silver_carpet",
    "cyan_carpet",
    "purple_carpet",
    "blue_carpet",
    "brown_carpet",
    "green_carpet",
    "red_carpet",
    "black_carpet",
];

pub(crate) const FLOWER_BLOCKSTATES: [&str; 10] = [
    "dandelion",
    "poppy",
    "blue_orchid",
    "allium",
    "houstonia",
    "red_tulip",
    "orange_tulip",
    "white_tulip",
    "pink_tulip",
    "oxeye_daisy",
];

pub(crate) const SAPLING_BLOCKSTATES: [&str; 6] = [
    "oak_sapling",
    "spruce_sapling",
    "birch_sapling",
    "jungle_sapling",
    "acacia_sapling",
    "dark_oak_sapling",
];

pub(crate) const DOUBLE_PLANT_BLOCKSTATES: [&str; 6] = [
    "sunflower",
    "syringa",
    "double_grass",
    "double_fern",
    "double_rose",
    "paeonia",
];

/// Piston & sticky piston variant keys indexed by `(extended * 6) + dir_idx (0=D,1=U,2=N,3=S,4=W,5=E)`.
pub(crate) const PISTON_VARIANTS: [&str; 12] = [
    "extended=false,facing=down",
    "extended=false,facing=up",
    "extended=false,facing=north",
    "extended=false,facing=south",
    "extended=false,facing=west",
    "extended=false,facing=east",
    "extended=true,facing=down",
    "extended=true,facing=up",
    "extended=true,facing=north",
    "extended=true,facing=south",
    "extended=true,facing=west",
    "extended=true,facing=east",
];

/// Piston head variant keys indexed by `(sticky * 6) + dir_idx (0=D,1=U,2=N,3=S,4=W,5=E)`.
pub(crate) const PISTON_HEAD_VARIANTS: [&str; 12] = [
    "facing=down,short=false,type=normal",
    "facing=up,short=false,type=normal",
    "facing=north,short=false,type=normal",
    "facing=south,short=false,type=normal",
    "facing=west,short=false,type=normal",
    "facing=east,short=false,type=normal",
    "facing=down,short=false,type=sticky",
    "facing=up,short=false,type=sticky",
    "facing=north,short=false,type=sticky",
    "facing=south,short=false,type=sticky",
    "facing=west,short=false,type=sticky",
    "facing=east,short=false,type=sticky",
];

/// Vine variant keys indexed by `(up << 4) | (meta & 0x0F)` where vanilla `BlockVine` meta bits
/// are `1=south, 2=west, 4=north, 8=east`.
pub(crate) const VINE_VARIANTS: [&str; 32] = [
    // up=false
    "east=false,north=false,south=false,up=false,west=false",
    "east=false,north=false,south=true,up=false,west=false",
    "east=false,north=false,south=false,up=false,west=true",
    "east=false,north=false,south=true,up=false,west=true",
    "east=false,north=true,south=false,up=false,west=false",
    "east=false,north=true,south=true,up=false,west=false",
    "east=false,north=true,south=false,up=false,west=true",
    "east=false,north=true,south=true,up=false,west=true",
    "east=true,north=false,south=false,up=false,west=false",
    "east=true,north=false,south=true,up=false,west=false",
    "east=true,north=false,south=false,up=false,west=true",
    "east=true,north=false,south=true,up=false,west=true",
    "east=true,north=true,south=false,up=false,west=false",
    "east=true,north=true,south=true,up=false,west=false",
    "east=true,north=true,south=false,up=false,west=true",
    "east=true,north=true,south=true,up=false,west=true",
    // up=true
    "east=false,north=false,south=false,up=true,west=false",
    "east=false,north=false,south=true,up=true,west=false",
    "east=false,north=false,south=false,up=true,west=true",
    "east=false,north=false,south=true,up=true,west=true",
    "east=false,north=true,south=false,up=true,west=false",
    "east=false,north=true,south=true,up=true,west=false",
    "east=false,north=true,south=false,up=true,west=true",
    "east=false,north=true,south=true,up=true,west=true",
    "east=true,north=false,south=false,up=true,west=false",
    "east=true,north=false,south=true,up=true,west=false",
    "east=true,north=false,south=false,up=true,west=true",
    "east=true,north=false,south=true,up=true,west=true",
    "east=true,north=true,south=false,up=true,west=false",
    "east=true,north=true,south=true,up=true,west=false",
    "east=true,north=true,south=false,up=true,west=true",
    "east=true,north=true,south=true,up=true,west=true",
];

/// Cocoa bean variant keys indexed by `age.min(2) * 4 + (meta & 3)` (`0=S, 1=W, 2=N, 3=E`).
pub(crate) const COCOA_VARIANTS: [&str; 12] = [
    "age=0,facing=south",
    "age=0,facing=west",
    "age=0,facing=north",
    "age=0,facing=east",
    "age=1,facing=south",
    "age=1,facing=west",
    "age=1,facing=north",
    "age=1,facing=east",
    "age=2,facing=south",
    "age=2,facing=west",
    "age=2,facing=north",
    "age=2,facing=east",
];

/// All 81 vanilla 1.8.9 redstone wire variant keys indexed by
/// `(east as usize) * 27 + (north as usize) * 9 + (south as usize) * 3 + (west as usize)`
/// where `0 = none, 1 = side, 2 = up`.
pub(crate) const REDSTONE_WIRE_VARIANTS: [&str; 81] = [
    // east=none
    "east=none,north=none,south=none,west=none",
    "east=none,north=none,south=none,west=side",
    "east=none,north=none,south=none,west=up",
    "east=none,north=none,south=side,west=none",
    "east=none,north=none,south=side,west=side",
    "east=none,north=none,south=side,west=up",
    "east=none,north=none,south=up,west=none",
    "east=none,north=none,south=up,west=side",
    "east=none,north=none,south=up,west=up",
    "east=none,north=side,south=none,west=none",
    "east=none,north=side,south=none,west=side",
    "east=none,north=side,south=none,west=up",
    "east=none,north=side,south=side,west=none",
    "east=none,north=side,south=side,west=side",
    "east=none,north=side,south=side,west=up",
    "east=none,north=side,south=up,west=none",
    "east=none,north=side,south=up,west=side",
    "east=none,north=side,south=up,west=up",
    "east=none,north=up,south=none,west=none",
    "east=none,north=up,south=none,west=side",
    "east=none,north=up,south=none,west=up",
    "east=none,north=up,south=side,west=none",
    "east=none,north=up,south=side,west=side",
    "east=none,north=up,south=side,west=up",
    "east=none,north=up,south=up,west=none",
    "east=none,north=up,south=up,west=side",
    "east=none,north=up,south=up,west=up",
    // east=side
    "east=side,north=none,south=none,west=none",
    "east=side,north=none,south=none,west=side",
    "east=side,north=none,south=none,west=up",
    "east=side,north=none,south=side,west=none",
    "east=side,north=none,south=side,west=side",
    "east=side,north=none,south=side,west=up",
    "east=side,north=none,south=up,west=none",
    "east=side,north=none,south=up,west=side",
    "east=side,north=none,south=up,west=up",
    "east=side,north=side,south=none,west=none",
    "east=side,north=side,south=none,west=side",
    "east=side,north=side,south=none,west=up",
    "east=side,north=side,south=side,west=none",
    "east=side,north=side,south=side,west=side",
    "east=side,north=side,south=side,west=up",
    "east=side,north=side,south=up,west=none",
    "east=side,north=side,south=up,west=side",
    "east=side,north=side,south=up,west=up",
    "east=side,north=up,south=none,west=none",
    "east=side,north=up,south=none,west=side",
    "east=side,north=up,south=none,west=up",
    "east=side,north=up,south=side,west=none",
    "east=side,north=up,south=side,west=side",
    "east=side,north=up,south=side,west=up",
    "east=side,north=up,south=up,west=none",
    "east=side,north=up,south=up,west=side",
    "east=side,north=up,south=up,west=up",
    // east=up
    "east=up,north=none,south=none,west=none",
    "east=up,north=none,south=none,west=side",
    "east=up,north=none,south=none,west=up",
    "east=up,north=none,south=side,west=none",
    "east=up,north=none,south=side,west=side",
    "east=up,north=none,south=side,west=up",
    "east=up,north=none,south=up,west=none",
    "east=up,north=none,south=up,west=side",
    "east=up,north=none,south=up,west=up",
    "east=up,north=side,south=none,west=none",
    "east=up,north=side,south=none,west=side",
    "east=up,north=side,south=none,west=up",
    "east=up,north=side,south=side,west=none",
    "east=up,north=side,south=side,west=side",
    "east=up,north=side,south=side,west=up",
    "east=up,north=side,south=up,west=none",
    "east=up,north=side,south=up,west=side",
    "east=up,north=side,south=up,west=up",
    "east=up,north=up,south=none,west=none",
    "east=up,north=up,south=none,west=side",
    "east=up,north=up,south=none,west=up",
    "east=up,north=up,south=side,west=none",
    "east=up,north=up,south=side,west=side",
    "east=up,north=up,south=side,west=up",
    "east=up,north=up,south=up,west=none",
    "east=up,north=up,south=up,west=side",
    "east=up,north=up,south=up,west=up",
];

/// Repeater variant keys indexed by `(locked << 4) | (((meta >> 2) & 3) * 4 + (meta & 3))`
/// (`0=S, 1=W, 2=N, 3=E`).
pub(crate) const REPEATER_VARIANTS: [&str; 32] = [
    // locked=false
    "delay=1,facing=south,locked=false",
    "delay=1,facing=west,locked=false",
    "delay=1,facing=north,locked=false",
    "delay=1,facing=east,locked=false",
    "delay=2,facing=south,locked=false",
    "delay=2,facing=west,locked=false",
    "delay=2,facing=north,locked=false",
    "delay=2,facing=east,locked=false",
    "delay=3,facing=south,locked=false",
    "delay=3,facing=west,locked=false",
    "delay=3,facing=north,locked=false",
    "delay=3,facing=east,locked=false",
    "delay=4,facing=south,locked=false",
    "delay=4,facing=west,locked=false",
    "delay=4,facing=north,locked=false",
    "delay=4,facing=east,locked=false",
    // locked=true
    "delay=1,facing=south,locked=true",
    "delay=1,facing=west,locked=true",
    "delay=1,facing=north,locked=true",
    "delay=1,facing=east,locked=true",
    "delay=2,facing=south,locked=true",
    "delay=2,facing=west,locked=true",
    "delay=2,facing=north,locked=true",
    "delay=2,facing=east,locked=true",
    "delay=3,facing=south,locked=true",
    "delay=3,facing=west,locked=true",
    "delay=3,facing=north,locked=true",
    "delay=3,facing=east,locked=true",
    "delay=4,facing=south,locked=true",
    "delay=4,facing=west,locked=true",
    "delay=4,facing=north,locked=true",
    "delay=4,facing=east,locked=true",
];

/// Comparator variant keys indexed by `(powered << 3) | (subtract << 2) | (meta & 3)` (`0=S, 1=W, 2=N, 3=E`).
pub(crate) const COMPARATOR_VARIANTS: [&str; 16] = [
    "facing=south,mode=compare,powered=false",
    "facing=west,mode=compare,powered=false",
    "facing=north,mode=compare,powered=false",
    "facing=east,mode=compare,powered=false",
    "facing=south,mode=subtract,powered=false",
    "facing=west,mode=subtract,powered=false",
    "facing=north,mode=subtract,powered=false",
    "facing=east,mode=subtract,powered=false",
    "facing=south,mode=compare,powered=true",
    "facing=west,mode=compare,powered=true",
    "facing=north,mode=compare,powered=true",
    "facing=east,mode=compare,powered=true",
    "facing=south,mode=subtract,powered=true",
    "facing=west,mode=subtract,powered=true",
    "facing=north,mode=subtract,powered=true",
    "facing=east,mode=subtract,powered=true",
];

/// Nether portal axis variant keys.
pub(crate) const PORTAL_VARIANTS: [&str; 2] = ["axis=x", "axis=z"];

/// Tripwire hook variant keys indexed by
/// `(suspended << 4) | (powered << 3) | (attached << 2) | (meta & 3)` (`0=S, 1=W, 2=N, 3=E`).
pub(crate) const TRIPWIRE_HOOK_VARIANTS: [&str; 32] = [
    // suspended=false
    "attached=false,facing=south,powered=false,suspended=false",
    "attached=false,facing=west,powered=false,suspended=false",
    "attached=false,facing=north,powered=false,suspended=false",
    "attached=false,facing=east,powered=false,suspended=false",
    "attached=true,facing=south,powered=false,suspended=false",
    "attached=true,facing=west,powered=false,suspended=false",
    "attached=true,facing=north,powered=false,suspended=false",
    "attached=true,facing=east,powered=false,suspended=false",
    "attached=false,facing=south,powered=true,suspended=false",
    "attached=false,facing=west,powered=true,suspended=false",
    "attached=false,facing=north,powered=true,suspended=false",
    "attached=false,facing=east,powered=true,suspended=false",
    "attached=true,facing=south,powered=true,suspended=false",
    "attached=true,facing=west,powered=true,suspended=false",
    "attached=true,facing=north,powered=true,suspended=false",
    "attached=true,facing=east,powered=true,suspended=false",
    // suspended=true
    "attached=false,facing=south,powered=false,suspended=true",
    "attached=false,facing=west,powered=false,suspended=true",
    "attached=false,facing=north,powered=false,suspended=true",
    "attached=false,facing=east,powered=false,suspended=true",
    "attached=true,facing=south,powered=false,suspended=true",
    "attached=true,facing=west,powered=false,suspended=true",
    "attached=true,facing=north,powered=false,suspended=true",
    "attached=true,facing=east,powered=false,suspended=true",
    "attached=false,facing=south,powered=true,suspended=true",
    "attached=false,facing=west,powered=true,suspended=true",
    "attached=false,facing=north,powered=true,suspended=true",
    "attached=false,facing=east,powered=true,suspended=true",
    "attached=true,facing=south,powered=true,suspended=true",
    "attached=true,facing=west,powered=true,suspended=true",
    "attached=true,facing=north,powered=true,suspended=true",
    "attached=true,facing=east,powered=true,suspended=true",
];

/// Pumpkin & melon stem variant keys: ages `0..=7` upright (`0..8`) + attached N/E/S/W (`8..12`).
pub(crate) const STEM_VARIANTS: [&str; 12] = [
    "age=0,facing=up",
    "age=1,facing=up",
    "age=2,facing=up",
    "age=3,facing=up",
    "age=4,facing=up",
    "age=5,facing=up",
    "age=6,facing=up",
    "age=7,facing=up",
    "facing=north",
    "facing=east",
    "facing=south",
    "facing=west",
];

/// All 192 vanilla 1.8.9 `fire.json` variant keys indexed by
/// `(((alt as usize) * 2 + (flip as usize)) * 3 + (upper.min(2) as usize)) * 16 + (mask & 0x0F)`
/// where `mask` uses `N=1, S=2, W=4, E=8`.
pub(crate) const FIRE_VARIANTS: [&str; 192] = cardinal_keys![
    ("alt=false,", "flip=false,", "upper=0,"),
    ("alt=false,", "flip=false,", "upper=1,"),
    ("alt=false,", "flip=false,", "upper=2,"),
    ("alt=false,", "flip=true,", "upper=0,"),
    ("alt=false,", "flip=true,", "upper=1,"),
    ("alt=false,", "flip=true,", "upper=2,"),
    ("alt=true,", "flip=false,", "upper=0,"),
    ("alt=true,", "flip=false,", "upper=1,"),
    ("alt=true,", "flip=false,", "upper=2,"),
    ("alt=true,", "flip=true,", "upper=0,"),
    ("alt=true,", "flip=true,", "upper=1,"),
    ("alt=true,", "flip=true,", "upper=2,"),
];

/// Tripwire variant keys indexed by `(attached << 5) | (suspended << 4) | (mask & 0x0F)` (`N=1, S=2, W=4, E=8`).
pub(crate) const TRIPWIRE_VARIANTS: [&str; 64] = cardinal_keys![
    ("attached=false,", "", "suspended=false,"),
    ("attached=false,", "", "suspended=true,"),
    ("attached=true,", "", "suspended=false,"),
    ("attached=true,", "", "suspended=true,"),
];

/// All 22 vanilla 1.8.9 `flower_pot.json` content variants.
pub(crate) const FLOWER_POT_VARIANTS: [&str; 22] = [
    "contents=empty",
    "contents=rose",
    "contents=blue_orchid",
    "contents=allium",
    "contents=houstonia",
    "contents=red_tulip",
    "contents=orange_tulip",
    "contents=white_tulip",
    "contents=pink_tulip",
    "contents=oxeye_daisy",
    "contents=dandelion",
    "contents=oak_sapling",
    "contents=spruce_sapling",
    "contents=birch_sapling",
    "contents=jungle_sapling",
    "contents=acacia_sapling",
    "contents=dark_oak_sapling",
    "contents=mushroom_red",
    "contents=mushroom_brown",
    "contents=dead_bush",
    "contents=fern",
    "contents=cactus",
];

/// Nether wart growth stages (`0..=3`).
pub(crate) const NETHER_WART_AGES: [&str; 4] = ["age=0", "age=1", "age=2", "age=3"];
