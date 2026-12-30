//! Animated mob meshes, texture selection and GPU box instances.
//! Pose transforms live in `pose`. Farm animals and creepers share box
//! definitions with their overlay layers in `animals`.

use core::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use glam::{Mat4, Vec3};

#[path = "player.rs"]
pub mod player;
pub(crate) mod pose;
pub(crate) mod animals;

use pose::{
    box64x32, box64x64, head_angles_rad, mob_root, mob_world_transform, mob_world_transform_variant,
    vertex_color,
};

use crate::biped::{
    HURT_FLASH_COLOR, LIVING_ENTITY_Y_OFFSET, ModelBiped, PLAYER_RENDER_SCALE,
    PlayerAnimState, build_player_mesh, wrap_degrees,
};
use crate::box_mesh::{
    EntityVertex, GpuEntityBoxInstance, MODEL_SCALE, ModelBoxPart, pack_rgba8_unorm,
};
use crate::extra_mobs::{
    MOB_ID_BAT, MOB_ID_BLAZE, MOB_ID_ENDER_DRAGON, MOB_ID_GHAST, MOB_ID_GUARDIAN, MOB_ID_HORSE,
    MOB_ID_IRON_GOLEM, MOB_ID_OCELOT, MOB_ID_RABBIT, MOB_ID_SILVERFISH, MOB_ID_SNOWMAN,
    MOB_ID_WITCH, MOB_ID_WITHER, OBJ_ID_ARMOR_STAND, OBJ_ID_ARROW, OBJ_ID_BOAT, OBJ_ID_MINECART,
    OBJ_ID_WITHER_SKULL, build_extra_mob_mesh,
};
pub use crate::extra_mobs::{
    build_throwable_sprite_mesh, s0e_object_item_sprite, s0e_object_sprite_scale,
};

/// Standard legacy mob texture width (`64` px).
pub const MOB_TEX_WIDTH: f32 = 64.0;
/// Standard legacy mob texture height (`32` px), used by Pig, Cow, Sheep, Chicken, Creeper,
/// Skeleton, Spider, Enderman, Wolf, Slime, Squid, Blaze, Ghast, Silverfish, Ocelot, Rabbit,
/// Boat, Minecart, and Sign.
pub const MOB_TEX_HEIGHT_32: f32 = 32.0;
/// Modern 64x64 mob texture height (`64` px), used by Steve, Zombie, Villager, Bat, Snowman,
/// Wither, Guardian, and ChestNormal.
pub const MOB_TEX_HEIGHT_64: f32 = 64.0;

/// Vanilla 1.8.9 `EntityList` mob type IDs supported by [`build_mob_mesh`].
pub use valkyria_core::entities::{
    MOB_ID_CREEPER, MOB_ID_SKELETON, MOB_ID_SPIDER, MOB_ID_GIANT, MOB_ID_ZOMBIE, MOB_ID_SLIME,
    MOB_ID_PIG_ZOMBIE, MOB_ID_ENDERMAN, MOB_ID_CAVE_SPIDER, MOB_ID_MAGMA_CUBE, MOB_ID_ENDERMITE,
    MOB_ID_PIG, MOB_ID_SHEEP, MOB_ID_COW, MOB_ID_CHICKEN, MOB_ID_SQUID, MOB_ID_WOLF,
    MOB_ID_MOOSHROOM, MOB_ID_VILLAGER,
};

/// Identifies which vanilla 1.8.9 entity / tile-entity texture sheet to bind for rendering.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum MobTextureKey {
    Steve,
    Pig,
    Cow,
    Sheep,
    Chicken,
    Creeper,
    Zombie,
    Skeleton,
    Spider,
    Enderman,
    Villager,
    Wolf,
    Slime,
    Squid,
    Horse,
    IronGolem,
    Blaze,
    Ghast,
    Witch,
    Silverfish,
    Bat,
    Ocelot,
    Rabbit,
    Snowman,
    Wither,
    Guardian,
    EnderDragon,
    Boat,
    Minecart,
    Arrow,
    ChestNormal,
    Sign,
}

impl MobTextureKey {
    /// All 32 vanilla 1.8.9 entity, vehicle, projectile, and tile-entity texture keys in canonical order.
    pub const ALL: [MobTextureKey; 32] = [
        Self::Steve,
        Self::Pig,
        Self::Cow,
        Self::Sheep,
        Self::Chicken,
        Self::Creeper,
        Self::Zombie,
        Self::Skeleton,
        Self::Spider,
        Self::Enderman,
        Self::Villager,
        Self::Wolf,
        Self::Slime,
        Self::Squid,
        Self::Horse,
        Self::IronGolem,
        Self::Blaze,
        Self::Ghast,
        Self::Witch,
        Self::Silverfish,
        Self::Bat,
        Self::Ocelot,
        Self::Rabbit,
        Self::Snowman,
        Self::Wither,
        Self::Guardian,
        Self::EnderDragon,
        Self::Boat,
        Self::Minecart,
        Self::Arrow,
        Self::ChestNormal,
        Self::Sign,
    ];

    /// Canonical index in [`MobTextureKey::ALL`] (`0..32`).
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Exact lookup key used in `VanillaMobTextures` (core 14) and `ExtendedMobTextures` (extended 18).
    #[must_use]
    pub const fn asset_key(self) -> &'static str {
        match self {
            Self::Steve => "steve",
            Self::Pig => "pig",
            Self::Cow => "cow",
            Self::Sheep => "sheep",
            Self::Chicken => "chicken",
            Self::Creeper => "creeper",
            Self::Zombie => "zombie",
            Self::Skeleton => "skeleton",
            Self::Spider => "spider",
            Self::Enderman => "enderman",
            Self::Villager => "villager",
            Self::Wolf => "wolf",
            Self::Slime => "slime",
            Self::Squid => "squid",
            Self::Horse => "horse",
            Self::IronGolem => "iron_golem",
            Self::Blaze => "blaze",
            Self::Ghast => "ghast",
            Self::Witch => "witch",
            Self::Silverfish => "silverfish",
            Self::Bat => "bat",
            Self::Ocelot => "ocelot",
            Self::Rabbit => "rabbit",
            Self::Snowman => "snowman",
            Self::Wither => "wither",
            Self::Guardian => "guardian",
            Self::EnderDragon => "ender_dragon",
            Self::Boat => "boat",
            Self::Minecart => "minecart",
            Self::Arrow => "arrow",
            Self::ChestNormal => "chest_normal",
            Self::Sign => "sign",
        }
    }

    /// Returns the exact vanilla 1.8.9 texture dimensions `(width, height)` in pixels.
    #[must_use]
    pub const fn texture_dimensions(self) -> (f32, f32) {
        match self {
            Self::Steve
            | Self::Zombie
            | Self::Villager
            | Self::Bat
            | Self::Snowman
            | Self::Wither
            | Self::Guardian
            | Self::ChestNormal => (MOB_TEX_WIDTH, MOB_TEX_HEIGHT_64),
            Self::Pig
            | Self::Cow
            | Self::Sheep
            | Self::Chicken
            | Self::Creeper
            | Self::Skeleton
            | Self::Spider
            | Self::Enderman
            | Self::Wolf
            | Self::Slime
            | Self::Squid
            | Self::Blaze
            | Self::Ghast
            | Self::Silverfish
            | Self::Ocelot
            | Self::Rabbit
            | Self::Boat
            | Self::Minecart
            | Self::Sign => (MOB_TEX_WIDTH, MOB_TEX_HEIGHT_32),
            Self::Horse | Self::IronGolem => (128.0, 128.0),
            Self::Witch => (64.0, 128.0),
            Self::EnderDragon => (256.0, 256.0),
            Self::Arrow => (32.0, 32.0),
        }
    }
}

/// Maps every vanilla 1.8.9 `S0F SpawnMob` entity type ID (`50..=120`) to its real [`MobTextureKey`].
#[must_use]
pub const fn mob_texture_key(mob_type: u8) -> MobTextureKey {
    match mob_type {
        MOB_ID_CREEPER => MobTextureKey::Creeper,
        MOB_ID_SKELETON => MobTextureKey::Skeleton,
        MOB_ID_SPIDER | MOB_ID_CAVE_SPIDER => MobTextureKey::Spider,
        MOB_ID_GIANT | MOB_ID_ZOMBIE | MOB_ID_PIG_ZOMBIE => MobTextureKey::Zombie,
        MOB_ID_SLIME | MOB_ID_MAGMA_CUBE => MobTextureKey::Slime,
        MOB_ID_GHAST => MobTextureKey::Ghast,
        MOB_ID_ENDERMAN => MobTextureKey::Enderman,
        MOB_ID_SILVERFISH | MOB_ID_ENDERMITE => MobTextureKey::Silverfish,
        MOB_ID_BLAZE => MobTextureKey::Blaze,
        MOB_ID_ENDER_DRAGON => MobTextureKey::EnderDragon,
        MOB_ID_WITHER => MobTextureKey::Wither,
        MOB_ID_BAT => MobTextureKey::Bat,
        MOB_ID_WITCH => MobTextureKey::Witch,
        MOB_ID_GUARDIAN => MobTextureKey::Guardian,
        MOB_ID_PIG => MobTextureKey::Pig,
        MOB_ID_SHEEP => MobTextureKey::Sheep,
        MOB_ID_COW | MOB_ID_MOOSHROOM => MobTextureKey::Cow,
        MOB_ID_CHICKEN => MobTextureKey::Chicken,
        MOB_ID_SQUID => MobTextureKey::Squid,
        MOB_ID_WOLF => MobTextureKey::Wolf,
        MOB_ID_SNOWMAN => MobTextureKey::Snowman,
        MOB_ID_OCELOT => MobTextureKey::Ocelot,
        MOB_ID_IRON_GOLEM => MobTextureKey::IronGolem,
        MOB_ID_HORSE => MobTextureKey::Horse,
        MOB_ID_RABBIT => MobTextureKey::Rabbit,
        MOB_ID_VILLAGER => MobTextureKey::Villager,
        _ => MobTextureKey::Steve,
    }
}

/// Maps a vanilla 1.8.9 `S0EPacketSpawnObject` object type ID to its [`MobTextureKey`].
#[must_use]
pub const fn object_texture_key(obj_type: u8) -> MobTextureKey {
    match obj_type {
        OBJ_ID_BOAT => MobTextureKey::Boat,
        OBJ_ID_MINECART => MobTextureKey::Minecart,
        OBJ_ID_ARROW => MobTextureKey::Arrow,
        OBJ_ID_WITHER_SKULL => MobTextureKey::Wither,
        OBJ_ID_ARMOR_STAND => MobTextureKey::ChestNormal,
        _ => MobTextureKey::Steve,
    }
}

/// Builds and appends exact animated Minecraft 1.8.9 geometry for `mob_type` at `world_pos`,
/// returning the [`MobTextureKey`] texture sheet to bind when drawing the appended vertices.
///
/// Handles all core mobs, extended mobs (`Horse`, `IronGolem`, `Blaze`, `Ghast`, `Witch`,
/// `Silverfish`, `Bat`, `Ocelot`, `Rabbit`, `Snowman`, `Wither`, `Guardian`, `EnderDragon`),
/// `Giant` (`53`), and `Endermite` (`67`). Unknown mob IDs fall back to the Steve biped player
/// model (`MobTextureKey::Steve`).
pub fn build_mob_mesh(
    mob_type: u8,
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) -> MobTextureKey {
    let key = mob_texture_key(mob_type);
    if build_extra_mob_mesh(mob_type, world_pos, anim, vertices, indices) {
        return key;
    }
    match mob_type {
        MOB_ID_PIG | MOB_ID_COW | MOB_ID_MOOSHROOM | MOB_ID_SHEEP | MOB_ID_CHICKEN => {
            animals::append(mob_type, world_pos, anim, &MobVariantVisual::default(), vertices, indices);
        }
        MOB_ID_CREEPER => {
            let parts = animals::creeper_parts(anim, 0.0);
            append_parts(&parts, world_pos, anim, 1.0, vertices, indices);
        }
        MOB_ID_GIANT => build_zombie_mesh_scaled(world_pos, anim, 6.0, vertices, indices),
        MOB_ID_ZOMBIE | MOB_ID_PIG_ZOMBIE => {
            build_zombie_mesh_scaled(world_pos, anim, 1.0, vertices, indices)
        }
        MOB_ID_SKELETON => {
            let base = mob_world_transform(world_pos, anim, 1.0);
            append_skeleton(anim, base, false, vertices, indices);
        }
        MOB_ID_SPIDER => build_spider_mesh(world_pos, anim, 1.0, vertices, indices),
        MOB_ID_CAVE_SPIDER => build_spider_mesh(world_pos, anim, 0.7, vertices, indices),
        MOB_ID_ENDERMAN => build_enderman_mesh(world_pos, anim, vertices, indices),
        MOB_ID_ENDERMITE => build_endermite_mesh(world_pos, anim, vertices, indices),
        MOB_ID_VILLAGER => build_villager_mesh(world_pos, anim, vertices, indices),
        MOB_ID_WOLF => build_wolf_mesh(world_pos, anim, vertices, indices),
        MOB_ID_SLIME => build_slime_mesh(world_pos, anim, vertices, indices),
        MOB_ID_MAGMA_CUBE => build_magma_cube_mesh(world_pos, anim, vertices, indices),
        MOB_ID_SQUID => build_squid_mesh(world_pos, anim, vertices, indices),
        _ => build_player_mesh(world_pos, anim, vertices, indices),
    }
    key
}

fn append_parts(
    parts: &[ModelBoxPart],
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    render_scale: f32,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let base = mob_world_transform(world_pos, anim, render_scale);
    let color = vertex_color(anim);
    for part in parts {
        part.append_mesh(base, MODEL_SCALE, color, vertices, indices);
    }
}

/// ModelZombie sets both arm angles after ModelBiped, including for skeletons.
#[inline]
fn undead_arm_angles(anim: &PlayerAnimState) -> (f32, f32) {
    let swing = anim.swing_progress.clamp(0.0, 1.0);
    let (f, f1) = if swing > 0.0 {
        let f = crate::box_mesh::fast_sin_f32(swing * PI);
        let f1 = crate::box_mesh::fast_sin_f32((1.0 - (1.0 - swing) * (1.0 - swing)) * PI);
        (f, f1)
    } else {
        (0.0, 0.0)
    };
    (-FRAC_PI_2 - (f * 1.2 - f1 * 0.4), 0.1 - f * 0.6)
}

fn apply_zombie_arm_angles(model: &mut ModelBiped, anim: &PlayerAnimState) {
    let (arm_x, arm_y) = undead_arm_angles(anim);
    let sway_z = crate::box_mesh::fast_cos_f32(anim.age_in_ticks * 0.09) * 0.05 + 0.05;
    let sway_x = crate::box_mesh::fast_sin_f32(anim.age_in_ticks * 0.067) * 0.05;

    model.right_arm.rotate_y = -arm_y;
    model.left_arm.rotate_y = arm_y;
    model.right_arm.rotate_x = arm_x + sway_x;
    model.left_arm.rotate_x = arm_x - sway_x;
    model.right_arm.rotate_z = sway_z;
    model.left_arm.rotate_z = -sway_z;
}

// The plain mesh uses ModelBiped order, while the variant path groups
// headwear with the head so it follows the baby head transform.
fn build_posed_zombie_model(anim: &PlayerAnimState) -> ModelBiped {
    let mut model = ModelBiped {
        head: box64x64(0, 0, [-4.0, -8.0, -4.0], [8, 8, 8], 0.0, [0.0, 0.0, 0.0]),
        headwear: box64x64(32, 0, [-4.0, -8.0, -4.0], [8, 8, 8], 0.5, [0.0, 0.0, 0.0]),
        body: box64x64(16, 16, [-4.0, 0.0, -2.0], [8, 12, 4], 0.0, [0.0, 0.0, 0.0]),
        right_arm: box64x64(40, 16, [-3.0, -2.0, -2.0], [4, 12, 4], 0.0, [-5.0, 2.0, 0.0]),
        left_arm: box64x64(40, 16, [-1.0, -2.0, -2.0], [4, 12, 4], 0.0, [5.0, 2.0, 0.0])
            .with_mirror(true),
        right_leg: box64x64(0, 16, [-2.0, 0.0, -2.0], [4, 12, 4], 0.0, [-1.9, 12.0, 0.0]),
        left_leg: box64x64(0, 16, [-2.0, 0.0, -2.0], [4, 12, 4], 0.0, [1.9, 12.0, 0.0])
            .with_mirror(true),
    };
    model.set_rotation_angles(anim);
    apply_zombie_arm_angles(&mut model, anim);
    model
}

/// Vanilla 1.8.9 `ModelZombie` (`64x64`, classic mirrored biped UVs + outstretched `-PI/2` arms).
/// Also used by `RenderGiantZombie` (`MOB_ID_GIANT`) at `render_scale = 6.0`.
fn build_zombie_mesh_scaled(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    render_scale: f32,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let model = build_posed_zombie_model(anim);
    let base = mob_world_transform(world_pos, anim, render_scale);
    let color = vertex_color(anim);
    for part in model.parts() {
        part.append_mesh(base, MODEL_SCALE, color, vertices, indices);
    }
}

/// Appends a cuboid part with both outward CCW and inward CW triangle indices sharing the same
/// 24 outward-normal vertices so alpha-cutout hollow torsos (e.g., `ModelSkeleton` ribcage/spine
/// on `skeleton.png`) remain visible from both sides even when backface culling is enabled.
fn append_part_double_sided(
    part: &ModelBoxPart,
    base: Mat4,
    color: [f32; 4],
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let idx_start = indices.len();
    part.append_mesh(base, MODEL_SCALE, color, vertices, indices);
    let idx_end = indices.len();
    indices.reserve(idx_end - idx_start);
    let mut k = idx_start;
    while k + 2 < idx_end {
        let i0 = indices[k];
        let i1 = indices[k + 1];
        let i2 = indices[k + 2];
        indices.push(i0);
        indices.push(i2);
        indices.push(i1);
        k += 3;
    }
}

/// Builds the posed vanilla 1.8.9 `ModelSkeleton` (`ModelSkeleton.java` + `ModelBiped.java`):
/// - `bipedHead`: `(0, 0)` `8x8x8` at `[-4, -8, -4]`, pivot `[0, 0, 0]`
/// - `bipedHeadwear`: `(32, 0)` `8x8x8` inflated `0.5` at `[-4, -8, -4]`, pivot `[0, 0, 0]`
/// - `bipedBody`: `(16, 16)` `8x12x4` at `[-4, 0, -2]`, pivot `[0, 0, 0]` (ribcage + spine)
/// - `bipedRightArm`: `(40, 16)` `2x12x2` at `[-1, -2, -1]`, pivot `[-5, 2, 0]`
/// - `bipedLeftArm`: `(40, 16)` mirrored `2x12x2` at `[-1, -2, -1]`, pivot `[5, 2, 0]`
/// - `bipedRightLeg`: `(0, 16)` `2x12x2` at `[-1, 0, -1]`, pivot `[-2, 12, 0]`
/// - `bipedLeftLeg`: `(0, 16)` mirrored `2x12x2` at `[-1, 0, -1]`, pivot `[2, 12, 0]`
fn build_posed_skeleton_model(anim: &PlayerAnimState) -> ModelBiped {
    let mut model = ModelBiped {
        head: box64x32(0, 0, [-4.0, -8.0, -4.0], [8, 8, 8], 0.0, [0.0, 0.0, 0.0]),
        headwear: box64x32(32, 0, [-4.0, -8.0, -4.0], [8, 8, 8], 0.5, [0.0, 0.0, 0.0]),
        body: box64x32(16, 16, [-4.0, 0.0, -2.0], [8, 12, 4], 0.0, [0.0, 0.0, 0.0]),
        right_arm: box64x32(40, 16, [-1.0, -2.0, -1.0], [2, 12, 2], 0.0, [-5.0, 2.0, 0.0]),
        left_arm: box64x32(40, 16, [-1.0, -2.0, -1.0], [2, 12, 2], 0.0, [5.0, 2.0, 0.0])
            .with_mirror(true),
        right_leg: box64x32(0, 16, [-1.0, 0.0, -1.0], [2, 12, 2], 0.0, [-2.0, 12.0, 0.0]),
        left_leg: box64x32(0, 16, [-1.0, 0.0, -1.0], [2, 12, 2], 0.0, [2.0, 12.0, 0.0])
            .with_mirror(true),
    };
    model.set_rotation_angles(anim);
    // ModelSkeleton inherits ModelZombie's final arm rotations, even with a bow.
    apply_zombie_arm_angles(&mut model, anim);
    model
}

// Emit headwear last. The cutout ribcage needs both triangle windings.
fn append_skeleton(
    anim: &PlayerAnimState,
    base: Mat4,
    is_baby: bool,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let model = build_posed_skeleton_model(anim);
    let color = vertex_color(anim);
    let (head, body) = mob_baby_bases(base, is_baby, true, 0.0, 0.0);
    model.head.append_mesh(head, MODEL_SCALE, color, vertices, indices);
    append_part_double_sided(&model.body, body, color, vertices, indices);
    for limb in [model.right_arm, model.left_arm, model.right_leg, model.left_leg] {
        limb.append_mesh(body, MODEL_SCALE, color, vertices, indices);
    }
    model.headwear.append_mesh(head, MODEL_SCALE, color, vertices, indices);
}

/// Vanilla 1.8.9 `ModelEnderMite` (`64x32`, 4 undulating segments).
fn build_endermite_mesh(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    const BOX_SIZES: [[u32; 3]; 4] = [[4, 3, 2], [6, 4, 5], [3, 3, 1], [1, 2, 1]];
    const TEX_POS: [[u32; 2]; 4] = [[0, 0], [0, 5], [0, 14], [0, 18]];

    let mut z_cursor = -3.5_f32;
    let mut parts = [box64x32(0, 0, [0.0; 3], [1, 1, 1], 0.0, [0.0; 3]); 4];
    for i in 0..4 {
        let [dx, dy, dz] = BOX_SIZES[i];
        let [u, v] = TEX_POS[i];
        let wave = anim.age_in_ticks * 0.9 + (i as f32) * 0.15 * PI;
        let (ws, wc) = crate::box_mesh::fast_sin_cos_f32(wave);
        let dist_from_mid = (i as i32 - 2).unsigned_abs() as f32;
        let mut seg = box64x32(
            u,
            v,
            [dx as f32 * -0.5, 0.0, dz as f32 * -0.5],
            [dx, dy, dz],
            0.0,
            [ws * PI * 0.1 * dist_from_mid, (24 - dy) as f32, z_cursor],
        );
        seg.rotate_y = wc * PI * 0.01 * (1.0 + dist_from_mid);
        parts[i] = seg;
        if i < 3 {
            z_cursor += (dz + BOX_SIZES[i + 1][2]) as f32 * 0.5;
        }
    }

    append_parts(&parts, world_pos, anim, 1.0, vertices, indices);
}

/// Vanilla 1.8.9 `ModelSpider` (`64x32`, used for Spider at `1.0` and Cave Spider at `0.7`).
fn build_spider_mesh(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    render_scale: f32,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let (head_rx, head_ry) = head_angles_rad(anim);
    let y = 15.0;

    let mut head = box64x32(32, 4, [-4.0, -4.0, -8.0], [8, 8, 8], 0.0, [0.0, y, -3.0]);
    head.rotate_x = head_rx;
    head.rotate_y = head_ry;

    let neck = box64x32(0, 0, [-3.0, -3.0, -3.0], [6, 6, 6], 0.0, [0.0, y, 0.0]);
    let body = box64x32(0, 12, [-5.0, -4.0, -6.0], [10, 8, 12], 0.0, [0.0, y, 9.0]);

    let mut leg1 = box64x32(18, 0, [-15.0, -1.0, -1.0], [16, 2, 2], 0.0, [-4.0, y, 2.0]);
    let mut leg2 = box64x32(18, 0, [-1.0, -1.0, -1.0], [16, 2, 2], 0.0, [4.0, y, 2.0]);
    let mut leg3 = box64x32(18, 0, [-15.0, -1.0, -1.0], [16, 2, 2], 0.0, [-4.0, y, 1.0]);
    let mut leg4 = box64x32(18, 0, [-1.0, -1.0, -1.0], [16, 2, 2], 0.0, [4.0, y, 1.0]);
    let mut leg5 = box64x32(18, 0, [-15.0, -1.0, -1.0], [16, 2, 2], 0.0, [-4.0, y, 0.0]);
    let mut leg6 = box64x32(18, 0, [-1.0, -1.0, -1.0], [16, 2, 2], 0.0, [4.0, y, 0.0]);
    let mut leg7 = box64x32(18, 0, [-15.0, -1.0, -1.0], [16, 2, 2], 0.0, [-4.0, y, -1.0]);
    let mut leg8 = box64x32(18, 0, [-1.0, -1.0, -1.0], [16, 2, 2], 0.0, [4.0, y, -1.0]);

    // Exact ModelSpider.setRotationAngles (lines 77-119).
    let z_base = FRAC_PI_4;
    let y_base = FRAC_PI_4 * 0.5;
    let phase = anim.limb_swing * 0.6662;
    let amp = anim.limb_swing_amount;

    let (dy1, dy2, dy3, dy4, dz1, dz2, dz3, dz4) = if amp == 0.0 {
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
    } else {
        // cos(a+PI)=-cos(a), cos(a+PI/2)=-sin(a), cos(a+3PI/2)=sin(a)
        let (s2, c2) = crate::box_mesh::fast_sin_cos_f32(phase * 2.0);
        let (s1, c1) = crate::box_mesh::fast_sin_cos_f32(phase);
        let dy_a = -(c2 * 0.4) * amp;
        let dy_b = (s2 * 0.4) * amp;
        let dz_a = (s1 * 0.4).abs() * amp;
        let dz_b = (c1 * 0.4).abs() * amp;
        (dy_a, -dy_a, dy_b, -dy_b, dz_a, dz_a, dz_b, dz_b)
    };

    leg1.rotate_z = -z_base + dz1;
    leg2.rotate_z = z_base - dz1;
    leg3.rotate_z = -z_base * 0.74 + dz2;
    leg4.rotate_z = z_base * 0.74 - dz2;
    leg5.rotate_z = -z_base * 0.74 + dz3;
    leg6.rotate_z = z_base * 0.74 - dz3;
    leg7.rotate_z = -z_base + dz4;
    leg8.rotate_z = z_base - dz4;

    leg1.rotate_y = y_base * 2.0 + dy1;
    leg2.rotate_y = -y_base * 2.0 - dy1;
    leg3.rotate_y = y_base + dy2;
    leg4.rotate_y = -y_base - dy2;
    leg5.rotate_y = -y_base + dy3;
    leg6.rotate_y = y_base - dy3;
    leg7.rotate_y = -y_base * 2.0 + dy4;
    leg8.rotate_y = y_base * 2.0 - dy4;

    append_parts(
        &[head, neck, body, leg1, leg2, leg3, leg4, leg5, leg6, leg7, leg8],
        world_pos,
        anim,
        render_scale,
        vertices,
        indices,
    );
}

/// Vanilla 1.8.9 `ModelEnderman` (`64x32`, tall `2x30x2` arms & legs, `y_offset = -14.0`)
/// with explicit `is_carrying` (arms held forward at `rotate_x = -0.5, rotate_z = ±0.05`),
/// `is_screaming` (upper skull raised 5 px above `bipedHeadwear` jaw drop), and `death_time`
/// sideways 90° tip-over matching `RendererLivingEntity.rotateCorpse`.
pub fn build_enderman_mesh_with_state_ex(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    is_carrying: bool,
    is_screaming: bool,
    death_time: f32,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let y_off = -14.0;
    let mut model = ModelBiped {
        head: box64x32(0, 0, [-4.0, -8.0, -4.0], [8, 8, 8], 0.0, [0.0, y_off, 0.0]),
        headwear: box64x32(0, 16, [-4.0, -8.0, -4.0], [8, 8, 8], -0.5, [0.0, y_off, 0.0]),
        body: box64x32(32, 16, [-4.0, 0.0, -2.0], [8, 12, 4], 0.0, [0.0, y_off, 0.0]),
        right_arm: box64x32(56, 0, [-1.0, -2.0, -1.0], [2, 30, 2], 0.0, [-3.0, 2.0 + y_off, 0.0]),
        left_arm: box64x32(56, 0, [-1.0, -2.0, -1.0], [2, 30, 2], 0.0, [5.0, 2.0 + y_off, 0.0])
            .with_mirror(true),
        right_leg: box64x32(56, 0, [-1.0, 0.0, -1.0], [2, 30, 2], 0.0, [-2.0, 12.0 + y_off, 0.0]),
        left_leg: box64x32(56, 0, [-1.0, 0.0, -1.0], [2, 30, 2], 0.0, [2.0, 12.0 + y_off, 0.0])
            .with_mirror(true),
    };

    // Exact ModelEnderman.setRotationAngles (lines 35-105).
    model.set_rotation_angles(anim);
    model.body.rotate_x = 0.0;
    model.body.pivot = [0.0, y_off, 0.0];

    let max_limb_rx = 0.4;
    model.right_arm.rotate_x = (model.right_arm.rotate_x * 0.5).clamp(-max_limb_rx, max_limb_rx);
    model.left_arm.rotate_x = (model.left_arm.rotate_x * 0.5).clamp(-max_limb_rx, max_limb_rx);
    model.right_leg.rotate_x = (model.right_leg.rotate_x * 0.5).clamp(-max_limb_rx, max_limb_rx);
    model.left_leg.rotate_x = (model.left_leg.rotate_x * 0.5).clamp(-max_limb_rx, max_limb_rx);

    if is_carrying {
        model.right_arm.rotate_x = -0.5;
        model.left_arm.rotate_x = -0.5;
        model.right_arm.rotate_z = 0.05;
        model.left_arm.rotate_z = -0.05;
    }

    // Exact `ModelBiped.setRotationAngles` (`swingProgress > -9990.0F`) sets symmetric
    // `right_arm.pivot.x = -5.0`, `left_arm.pivot.x = +5.0`, and `ModelEnderman.setRotationAngles`
    // only clears `rotationPointZ = 0.0` without restoring the constructor's `-3.0`.
    model.right_arm.pivot = [-5.0, 2.0 + y_off, 0.0];
    model.left_arm.pivot = [5.0, 2.0 + y_off, 0.0];
    model.right_leg.pivot = [-2.0, 9.0 + y_off, 0.0];
    model.left_leg.pivot = [2.0, 9.0 + y_off, 0.0];
    model.head.pivot = [0.0, y_off + 1.0, 0.0];
    model.headwear.copy_angles_from(&model.head);

    if is_screaming {
        // ModelEnderman.java:102-105: raise upper skull 5px to drop open the jaw (`headwear`).
        model.head.pivot[1] -= 5.0;
    }

    let base = mob_world_transform_variant(world_pos, anim, Vec3::ONE, death_time);
    let color = vertex_color(anim);
    for part in model.parts() {
        part.append_mesh(base, MODEL_SCALE, color, vertices, indices);
    }
}

/// Vanilla 1.8.9 `ModelEnderman` (`64x32`, tall `2x30x2` arms & legs, `y_offset = -14.0`)
/// with explicit `is_carrying` and `is_screaming` state flags.
pub fn build_enderman_mesh_with_state(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    is_carrying: bool,
    is_screaming: bool,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    build_enderman_mesh_with_state_ex(
        world_pos,
        anim,
        is_carrying,
        is_screaming,
        0.0,
        vertices,
        indices,
    );
}

/// Vanilla 1.8.9 `ModelEnderman` (`64x32`, tall `2x30x2` arms & legs, `y_offset = -14.0`).
fn build_enderman_mesh(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let is_carrying = anim.held_item_right > 0;
    let is_screaming = anim.aimed_bow;
    build_enderman_mesh_with_state(
        world_pos,
        anim,
        is_carrying,
        is_screaming,
        vertices,
        indices,
    );
}

/// Vanilla 1.8.9 `ModelVillager` (`64x64`, `RenderVillager` scale `0.9375`).
fn build_villager_mesh(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let (head_rx, head_ry) = head_angles_rad(anim);
    let phase = anim.limb_swing * 0.6662;

    let mut head = box64x64(0, 0, [-4.0, -10.0, -4.0], [8, 10, 8], 0.0, [0.0, 0.0, 0.0]);
    head.rotate_x = head_rx;
    head.rotate_y = head_ry;

    // villagerNose is a child of villagerHead at rotationPoint (0, -2, 0) with box (-1, -1, -6, 2, 4, 2).
    let mut nose = box64x64(24, 0, [-1.0, -3.0, -6.0], [2, 4, 2], 0.0, [0.0, 0.0, 0.0]);
    nose.rotate_x = head_rx;
    nose.rotate_y = head_ry;

    let body = box64x64(16, 20, [-4.0, 0.0, -3.0], [8, 12, 6], 0.0, [0.0, 0.0, 0.0]);
    let robe = box64x64(0, 38, [-4.0, 0.0, -3.0], [8, 18, 6], 0.5, [0.0, 0.0, 0.0]);

    // Crossed villager arms (3 boxes sharing pivot [0, 3, -1], rotate_x = -0.75).
    let mut arm_right = box64x64(44, 22, [-8.0, -2.0, -2.0], [4, 8, 4], 0.0, [0.0, 3.0, -1.0]);
    let mut arm_left = box64x64(44, 22, [4.0, -2.0, -2.0], [4, 8, 4], 0.0, [0.0, 3.0, -1.0]);
    let mut arm_mid = box64x64(40, 38, [-4.0, 2.0, -2.0], [8, 4, 4], 0.0, [0.0, 3.0, -1.0]);
    arm_right.rotate_x = -0.75;
    arm_left.rotate_x = -0.75;
    arm_mid.rotate_x = -0.75;

    let mut right_leg = box64x64(0, 22, [-2.0, 0.0, -2.0], [4, 12, 4], 0.0, [-2.0, 12.0, 0.0]);
    let mut left_leg = box64x64(0, 22, [-2.0, 0.0, -2.0], [4, 12, 4], 0.0, [2.0, 12.0, 0.0])
        .with_mirror(true);
    let leg_a = if anim.limb_swing_amount == 0.0 {
        0.0
    } else {
        crate::box_mesh::fast_cos_f32(phase) * 1.4 * anim.limb_swing_amount * 0.5
    };
    right_leg.rotate_x = leg_a;
    left_leg.rotate_x = -leg_a;

    append_parts(
        &[head, nose, body, robe, right_leg, left_leg, arm_right, arm_left, arm_mid],
        world_pos,
        anim,
        PLAYER_RENDER_SCALE,
        vertices,
        indices,
    );
}

/// `RenderSkeleton.preRenderCallback` Wither Skeleton scale (`1.2F`).
pub const WITHER_SKELETON_SCALE: f32 = 1.2;

/// Builds and appends a Wither Skeleton mesh (`RenderSkeleton.java:22-28`: `1.2×` scale over
/// `ModelSkeleton` with double-sided ribcage body) with optional `death_time` 90° sideways tip-over.
pub fn build_wither_skeleton_mesh_ex(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    death_time: f32,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let model = build_posed_skeleton_model(anim);
    let base =
        mob_world_transform_variant(world_pos, anim, Vec3::splat(WITHER_SKELETON_SCALE), death_time);
    let color = vertex_color(anim);
    model.head.append_mesh(base, MODEL_SCALE, color, vertices, indices);
    append_part_double_sided(&model.body, base, color, vertices, indices);
    model.right_arm.append_mesh(base, MODEL_SCALE, color, vertices, indices);
    model.left_arm.append_mesh(base, MODEL_SCALE, color, vertices, indices);
    model.right_leg.append_mesh(base, MODEL_SCALE, color, vertices, indices);
    model.left_leg.append_mesh(base, MODEL_SCALE, color, vertices, indices);
    model.headwear.append_mesh(base, MODEL_SCALE, color, vertices, indices);
}

/// Builds and appends a Wither Skeleton mesh (`RenderSkeleton.java:22-28`: `1.2×` scale over
/// `ModelSkeleton` with double-sided ribcage body).
#[cfg(test)]
pub(crate) fn build_wither_skeleton_mesh(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    build_wither_skeleton_mesh_ex(world_pos, anim, 0.0, vertices, indices);
}

/// Appends a `ModelBoxPart` using `Y-X-Z` Euler order (`T(pivot) * Ry * Rx * Rz`) matching
/// `ModelWolf.java` head/tail rotation behavior.
fn append_part_yxz(
    part: &ModelBoxPart,
    parent_transform: Mat4,
    color: [f32; 4],
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let mut m = Mat4::from_translation(Vec3::from(part.pivot) * MODEL_SCALE);
    if part.rotate_y != 0.0 {
        m *= crate::box_mesh::fast_rot_y(part.rotate_y);
    }
    if part.rotate_x != 0.0 {
        m *= crate::box_mesh::fast_rot_x(part.rotate_x);
    }
    if part.rotate_z != 0.0 {
        m *= crate::box_mesh::fast_rot_z(part.rotate_z);
    }
    let mut unrotated = *part;
    unrotated.pivot = [0.0; 3];
    unrotated.rotate_x = 0.0;
    unrotated.rotate_y = 0.0;
    unrotated.rotate_z = 0.0;
    unrotated.append_mesh(parent_transform * m, MODEL_SCALE, color, vertices, indices);
}

/// Builds posed `ModelWolf` parts (`ModelWolf.java:59-136`) with explicit sitting, angry,
/// tail pitch (`getTailRotation()`), begging head roll (`getInterestedAngle`), wet-shake Z rolls
/// (`shake_angles = [head_z, mane_z, body_z, tail_z]`).
/// Returns `(head_parts_yxz, body_parts_zyx, tail_yxz)` matching `ModelWolf.render`:
/// `wolfHeadMain` and `wolfTail` use `renderWithRotation` (`Y-X-Z`), while `wolfBody`,
/// `wolfMane`, and `wolfLeg1..4` use standard `render` (`Z-Y-X`).
#[allow(clippy::too_many_arguments)]
fn build_posed_wolf_parts_full(
    anim: &PlayerAnimState,
    is_sitting: bool,
    is_angry: bool,
    tail_angle_rad: f32,
    begging_angle_rad: f32,
    shake_angles: [f32; 4],
) -> ([ModelBoxPart; 4], [ModelBoxPart; 6], ModelBoxPart) {
    let (head_rx, head_ry) = head_angles_rad(anim);
    let head_rz = begging_angle_rad + shake_angles[0];
    let phase = anim.limb_swing * 0.6662;
    let leg_a = if anim.limb_swing_amount == 0.0 {
        0.0
    } else {
        crate::box_mesh::fast_cos_f32(phase) * 1.4 * anim.limb_swing_amount
    };
    let leg_b = -leg_a;

    let head_pivot = [-1.0, 13.5, -7.0];
    let mut head = box64x32(0, 0, [-3.0, -3.0, -2.0], [6, 6, 4], 0.0, head_pivot);
    let mut ear_r = box64x32(16, 14, [-3.0, -5.0, 0.0], [2, 2, 1], 0.0, head_pivot);
    let mut ear_l = box64x32(16, 14, [1.0, -5.0, 0.0], [2, 2, 1], 0.0, head_pivot);
    let mut snout = box64x32(0, 10, [-1.5, 0.0, -5.0], [3, 3, 4], 0.0, head_pivot);
    for p in [&mut head, &mut ear_r, &mut ear_l, &mut snout] {
        p.rotate_x = head_rx;
        p.rotate_y = head_ry;
        p.rotate_z = head_rz;
    }

    let mut body = box64x32(18, 14, [-4.0, -2.0, -3.0], [6, 9, 6], 0.0, [0.0, 14.0, 2.0]);
    let mut mane = box64x32(21, 0, [-4.0, -3.0, -3.0], [8, 6, 7], 0.0, [-1.0, 14.0, -3.0]);
    let mut leg1 = box64x32(0, 18, [-1.0, 0.0, -1.0], [2, 8, 2], 0.0, [-2.5, 16.0, 7.0]);
    let mut leg2 = box64x32(0, 18, [-1.0, 0.0, -1.0], [2, 8, 2], 0.0, [0.5, 16.0, 7.0]);
    let mut leg3 = box64x32(0, 18, [-1.0, 0.0, -1.0], [2, 8, 2], 0.0, [-2.5, 16.0, -4.0]);
    let mut leg4 = box64x32(0, 18, [-1.0, 0.0, -1.0], [2, 8, 2], 0.0, [0.5, 16.0, -4.0]);
    let mut tail = box64x32(9, 18, [-1.0, 0.0, -1.0], [2, 8, 2], 0.0, [-1.0, 12.0, 8.0]);

    // ModelWolf.java:87-91: tail Y wag applies in BOTH standing and sitting unless angry.
    tail.rotate_y = if is_angry { 0.0 } else { leg_a };
    tail.rotate_x = tail_angle_rad;

    if is_sitting {
        // `ModelWolf.setLivingAnimations` sitting branch (`ModelWolf.java:93-107`).
        mane.pivot = [-1.0, 16.0, -3.0];
        mane.rotate_x = PI * 2.0 / 5.0;
        mane.rotate_y = 0.0;
        body.pivot = [0.0, 18.0, 0.0];
        body.rotate_x = FRAC_PI_4;
        tail.pivot = [-1.0, 21.0, 6.0];
        leg1.pivot = [-2.5, 22.0, 2.0];
        leg1.rotate_x = PI * 1.5;
        leg2.pivot = [0.5, 22.0, 2.0];
        leg2.rotate_x = PI * 1.5;
        leg3.rotate_x = 5.811_947;
        leg3.pivot = [-2.49, 17.0, -4.0];
        leg4.rotate_x = 5.811_947;
        leg4.pivot = [0.51, 17.0, -4.0];
    } else {
        body.rotate_x = FRAC_PI_2;
        mane.rotate_x = FRAC_PI_2;
        leg1.rotate_x = leg_a;
        leg2.rotate_x = leg_b;
        leg3.rotate_x = leg_b;
        leg4.rotate_x = leg_a;
    }

    // ModelWolf.java:124-127: wet shake Z rolls.
    mane.rotate_z = shake_angles[1];
    body.rotate_z = shake_angles[2];
    tail.rotate_z = shake_angles[3];

    ([head, ear_r, ear_l, snout], [body, mane, leg1, leg2, leg3, leg4], tail)
}

/// Vanilla 1.8.9 `ModelWolf` + `RenderWolf` (`64x32`) with full vanilla animation state:
/// sitting, angry tail lock, tail pitch (`getTailRotation()`), begging head tilt
/// (`getInterestedAngle`), wet-shake Z rolls (`[head_z, mane_z, body_z, tail_z]`),
/// wet-fur shading (`wet_shade` in `0.75..=1.0`), baby split scale, and `death_time` tip-over.
///
/// Uses exact `ModelWolf.java:59-81` Euler orders: `Y-X-Z` (`renderWithRotation`) on head parts
/// and tail, and standard `Z-Y-X` (`render`) on body, mane, and legs.
#[allow(clippy::too_many_arguments)]
pub fn build_wolf_mesh_full(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    is_sitting: bool,
    is_angry: bool,
    tail_angle_rad: f32,
    begging_angle_rad: f32,
    shake_angles: [f32; 4],
    wet_shade: f32,
    is_baby: bool,
    death_time: f32,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let (heads, body_parts, tail) = build_posed_wolf_parts_full(
        anim,
        is_sitting,
        is_angry,
        tail_angle_rad,
        begging_angle_rad,
        shake_angles,
    );
    let base = mob_world_transform_variant(world_pos, anim, Vec3::ONE, death_time);
    let shade = wet_shade.clamp(0.0, 1.0);
    let color = tint_with_hurt([shade, shade, shade], 1.0, anim);
    if is_baby {
        let head_base =
            base * Mat4::from_translation(Vec3::new(0.0, 5.0 * MODEL_SCALE, 2.0 * MODEL_SCALE));
        let body_base = base
            * Mat4::from_scale(Vec3::splat(0.5))
            * Mat4::from_translation(Vec3::new(0.0, 24.0 * MODEL_SCALE, 0.0));
        for p in &heads {
            append_part_yxz(p, head_base, color, vertices, indices);
        }
        for p in &body_parts {
            p.append_mesh(body_base, MODEL_SCALE, color, vertices, indices);
        }
        append_part_yxz(&tail, body_base, color, vertices, indices);
    } else {
        for p in &heads {
            append_part_yxz(p, base, color, vertices, indices);
        }
        for p in &body_parts {
            p.append_mesh(base, MODEL_SCALE, color, vertices, indices);
        }
        append_part_yxz(&tail, base, color, vertices, indices);
    }
}

/// Vanilla 1.8.9 `ModelWolf` (`64x32`) with explicit sitting, tail pitch (`getTailRotation()`),
/// begging head roll, and baby split scale support.
#[allow(clippy::too_many_arguments)]
pub fn build_wolf_mesh_ex(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    is_sitting: bool,
    tail_angle_rad: f32,
    is_begging: bool,
    is_baby: bool,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let begging_angle_rad = if is_begging { 0.35 } else { 0.0 };
    build_wolf_mesh_full(
        world_pos,
        anim,
        is_sitting,
        false,
        tail_angle_rad,
        begging_angle_rad,
        [0.0; 4],
        1.0,
        is_baby,
        0.0,
        vertices,
        indices,
    );
}

/// Vanilla 1.8.9 `ModelWolf` (`64x32`), supporting sitting pose (`anim.is_sneaking`) and `Y-X-Z`
/// Euler order (`ModelWolf.java:59-107`).
fn build_wolf_mesh(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    build_wolf_mesh_ex(world_pos, anim, anim.is_sneaking, PI / 5.0, false, false, vertices, indices);
}

/// Vanilla 1.8.9 `ModelSlime(16)` opaque inner body/face (`64x32`).
/// Render the translucent outer shell separately via [`build_slime_gel_mesh`] (`LayerSlimeGel`).
fn build_slime_mesh(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let inner_body = box64x32(0, 16, [-3.0, 17.0, -3.0], [6, 6, 6], 0.0, [0.0, 0.0, 0.0]);
    let right_eye = box64x32(32, 0, [-3.25, 18.0, -3.5], [2, 2, 2], 0.0, [0.0, 0.0, 0.0]);
    let left_eye = box64x32(32, 4, [1.25, 18.0, -3.5], [2, 2, 2], 0.0, [0.0, 0.0, 0.0]);
    let mouth = box64x32(32, 8, [0.0, 21.0, -3.5], [1, 1, 1], 0.0, [0.0, 0.0, 0.0]);

    append_parts(
        &[inner_body, right_eye, left_eye, mouth],
        world_pos,
        anim,
        1.0,
        vertices,
        indices,
    );
}

/// Vanilla 1.8.9 `LayerSlimeGel` (`ModelSlime(0)`) translucent outer gel shell (`64x32`).
pub fn build_slime_gel_mesh(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let outer_gel = box64x32(0, 0, [-4.0, 16.0, -4.0], [8, 8, 8], 0.0, [0.0, 0.0, 0.0]);
    append_parts(&[outer_gel], world_pos, anim, 1.0, vertices, indices);
}

/// Vanilla 1.8.9 `ModelMagmaCube` (`64x32`, `4x4x4` glowing core + 8 stacked `8x1x8` slices).
///
/// Matches `ModelMagmaCube.java:12-29` 1-to-1: slice `i` uses UV `(24, 10)` for `i == 2`,
/// `(24, 19)` for `i == 3`, and `(0, i)` for all other slices.
fn build_magma_cube_mesh(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let squish = crate::box_mesh::fast_sin_f32(anim.age_in_ticks * 0.2).max(0.0)
        * anim.limb_swing_amount
        * 2.0;
    let core = box64x32(0, 16, [-2.0, 18.0, -2.0], [4, 4, 4], 0.0, [0.0; 3]);
    let mut parts = [core; 9];
    for i in 0..8_u32 {
        let (u, v) = if i == 2 {
            (24, 10)
        } else if i == 3 {
            (24, 19)
        } else {
            (0, i)
        };
        let slice_y = -(4.0 - i as f32) * squish * 1.7;
        parts[(i + 1) as usize] = box64x32(
            u,
            v,
            [-4.0, (16 + i) as f32, -4.0],
            [8, 1, 8],
            0.0,
            [0.0, slice_y, 0.0],
        );
    }
    append_parts(&parts, world_pos, anim, 1.0, vertices, indices);
}

/// Vanilla 1.8.9 `ModelSquid` (`64x32`, `12x16x12` mantle + 8 radial `2x18x2` tentacles).
///
/// Matches `ModelSquid.java` 1-to-1:
/// - `squidBody`: `(0, 0)` box `(-6, -8, -6, 12, 16, 12)` at `rotationPointY = 8` (`24 + (-16)`)
/// - `squidTentacles[0..8]`: `(48, 0)` box `(-1, 0, -1, 2, 18, 2)` arranged in a radius-`5.0`
///   circle at `rotationPointY = 15` (`31 + (-16)`), `rotateAngleY = i * -TAU / 8 + PI / 2`,
///   and smoothly animated outward/inward `rotateAngleX` fanning with `age_in_ticks`.
///
/// Vertically grounds tentacle tips (`y_model = 33`) at `world_pos[1]` and pivots pitch/roll
/// around the squid's geometric midpoint (`+33/32 = +1.03125` blocks) so all 8 tentacles render
/// cleanly above ground/waterbed instead of clipping below `world_pos[1]`.
fn build_squid_mesh_with_angles(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    tentacle_pitch: f32,
    squid_pitch_deg: f32,
    squid_yaw_deg: f32,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let body = box64x32(0, 0, [-6.0, -8.0, -6.0], [12, 16, 12], 0.0, [0.0, 8.0, 0.0]);
    let mut parts = [body; 9];
    for i in 0..8 {
        let angle = (i as f32) * TAU / 8.0;
        let (sa, ca) = crate::box_mesh::fast_sin_cos_f32(angle);
        let px = ca * 5.0;
        let pz = sa * 5.0;
        let mut tentacle = box64x32(48, 0, [-1.0, 0.0, -1.0], [2, 18, 2], 0.0, [px, 15.0, pz]);
        tentacle.rotate_y = (i as f32) * -TAU / 8.0 + FRAC_PI_2;
        tentacle.rotate_x = tentacle_pitch;
        parts[i + 1] = tentacle;
    }

    // `RenderSquid.rotateCorpse` (`RenderSquid.java:19-27`) +
    // `RendererLivingEntity.doRender` (does NOT call `super.rotateCorpse`, so no death Z tip-over):
    // T(world_pos) * T(0, 0.5, 0) * Ry(180 - body_yaw) * Rx(squid_pitch) * Ry(squid_yaw)
    // * T(0, -1.2, 0) * S(-1, -1, 1) * T(0, -1.5078125, 0).
    let squid_pitch_rad = squid_pitch_deg.to_radians();
    let squid_roll_rad = squid_yaw_deg.to_radians();
    let base = Mat4::from_translation(Vec3::new(
        world_pos[0],
        world_pos[1] + 0.5,
        world_pos[2],
    )) * crate::box_mesh::fast_rot_y((180.0 - anim.body_yaw_deg).to_radians())
        * crate::box_mesh::fast_rot_x(squid_pitch_rad)
        * crate::box_mesh::fast_rot_y(squid_roll_rad)
        * Mat4::from_translation(Vec3::new(0.0, -1.2, 0.0))
        * Mat4::from_scale(Vec3::new(-1.0, -1.0, 1.0))
        * Mat4::from_translation(Vec3::new(0.0, LIVING_ENTITY_Y_OFFSET, 0.0));
    let color = vertex_color(anim);
    for part in &parts {
        part.append_mesh(base, MODEL_SCALE, color, vertices, indices);
    }
}

fn build_squid_mesh(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    // Smooth continuous outward/inward tentacle fanning in [0.12, PI/4] matching EntitySquid thrust.
    let tentacle_pitch =
        0.12 + crate::box_mesh::fast_sin_f32(anim.age_in_ticks * 0.12).abs() * (FRAC_PI_4 - 0.12);
    let squid_yaw_deg = wrap_degrees(anim.head_yaw_deg - anim.body_yaw_deg);
    build_squid_mesh_with_angles(
        world_pos,
        anim,
        tentacle_pitch,
        anim.head_pitch_deg,
        squid_yaw_deg,
        vertices,
        indices,
    );
}

// Distinct Mob Variant Textures, MobVariantVisual, and Variant Mesh Builder

/// Distinct vanilla 1.8.9 entity texture resolution including mob sub-variants
/// (`PigZombie`, `CaveSpider`, `Mooshroom`, `MagmaCube`, `Endermite`) and overlay layers
/// (`SheepFur`, `CreeperArmor`, `WolfCollar`) that are distinct from the 32 base [`MobTextureKey`] sheets.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ExtraEntityTexture {
    Base(MobTextureKey),
    /// `assets/minecraft/textures/entity/zombie_pigman.png` (`64×64`, mob ID `57`).
    PigZombie,
    /// `assets/minecraft/textures/entity/spider/cave_spider.png` (`64×32`, mob ID `59`).
    CaveSpider,
    /// `assets/minecraft/textures/entity/cow/mooshroom.png` (`64×32`, mob ID `96`).
    Mooshroom,
    /// `assets/minecraft/textures/entity/slime/magmacube.png` (`64×32`, mob ID `62`).
    MagmaCube,
    /// `assets/minecraft/textures/entity/endermite.png` (`64×32`, mob ID `67`).
    Endermite,
    /// `assets/minecraft/textures/entity/sheep/sheep_fur.png` (`64×32`, wool overlay).
    SheepFur,
    /// `assets/minecraft/textures/entity/creeper/creeper_armor.png` (`64×32`, charged aura).
    CreeperArmor,
    /// `assets/minecraft/textures/entity/wolf/wolf_collar.png` (`64×32`, tamed wolf collar).
    WolfCollar,
    /// `assets/minecraft/textures/entity/armorstand/wood.png` (`64×64`, Armor Stand `S0E` ID `78`).
    ArmorStand,
    /// `assets/minecraft/textures/entity/skeleton/wither_skeleton.png` (`64×32`, Wither Skeleton).
    WitherSkeleton,
}

impl ExtraEntityTexture {
    /// Canonical short asset key for texture lookup.
    #[must_use]
    pub const fn asset_key(self) -> &'static str {
        match self {
            Self::Base(k) => k.asset_key(),
            Self::PigZombie => "zombie_pigman",
            Self::CaveSpider => "cave_spider",
            Self::Mooshroom => "mooshroom",
            Self::MagmaCube => "magma_cube",
            Self::Endermite => "endermite",
            Self::SheepFur => "sheep_fur",
            Self::CreeperArmor => "creeper_armor",
            Self::WolfCollar => "wolf_collar",
            Self::ArmorStand => "armor_stand",
            Self::WitherSkeleton => "wither_skeleton",
        }
    }

    /// Vanilla 1.8.9 archive texture path inside `1.8.9.jar`.
    #[must_use]
    pub const fn texture_path(self) -> &'static str {
        match self {
            Self::PigZombie => "assets/minecraft/textures/entity/zombie_pigman.png",
            Self::CaveSpider => "assets/minecraft/textures/entity/spider/cave_spider.png",
            Self::Mooshroom => "assets/minecraft/textures/entity/cow/mooshroom.png",
            Self::MagmaCube => "assets/minecraft/textures/entity/slime/magmacube.png",
            Self::Endermite => "assets/minecraft/textures/entity/endermite.png",
            Self::SheepFur => "assets/minecraft/textures/entity/sheep/sheep_fur.png",
            Self::CreeperArmor => "assets/minecraft/textures/entity/creeper/creeper_armor.png",
            Self::WolfCollar => "assets/minecraft/textures/entity/wolf/wolf_collar.png",
            Self::ArmorStand => "assets/minecraft/textures/entity/armorstand/wood.png",
            Self::WitherSkeleton => "assets/minecraft/textures/entity/skeleton/wither_skeleton.png",
            Self::Base(k) => match k {
                MobTextureKey::Steve => "assets/minecraft/textures/entity/steve.png",
                MobTextureKey::Pig => "assets/minecraft/textures/entity/pig/pig.png",
                MobTextureKey::Cow => "assets/minecraft/textures/entity/cow/cow.png",
                MobTextureKey::Sheep => "assets/minecraft/textures/entity/sheep/sheep.png",
                MobTextureKey::Chicken => "assets/minecraft/textures/entity/chicken.png",
                MobTextureKey::Creeper => "assets/minecraft/textures/entity/creeper/creeper.png",
                MobTextureKey::Zombie => "assets/minecraft/textures/entity/zombie/zombie.png",
                MobTextureKey::Skeleton => "assets/minecraft/textures/entity/skeleton/skeleton.png",
                MobTextureKey::Spider => "assets/minecraft/textures/entity/spider/spider.png",
                MobTextureKey::Enderman => "assets/minecraft/textures/entity/enderman/enderman.png",
                MobTextureKey::Villager => "assets/minecraft/textures/entity/villager/villager.png",
                MobTextureKey::Wolf => "assets/minecraft/textures/entity/wolf/wolf.png",
                MobTextureKey::Slime => "assets/minecraft/textures/entity/slime/slime.png",
                MobTextureKey::Squid => "assets/minecraft/textures/entity/squid.png",
                MobTextureKey::Horse => "assets/minecraft/textures/entity/horse/horse_brown.png",
                MobTextureKey::IronGolem => "assets/minecraft/textures/entity/iron_golem.png",
                MobTextureKey::Blaze => "assets/minecraft/textures/entity/blaze.png",
                MobTextureKey::Ghast => "assets/minecraft/textures/entity/ghast/ghast.png",
                MobTextureKey::Witch => "assets/minecraft/textures/entity/witch.png",
                MobTextureKey::Silverfish => "assets/minecraft/textures/entity/silverfish.png",
                MobTextureKey::Bat => "assets/minecraft/textures/entity/bat.png",
                MobTextureKey::Ocelot => "assets/minecraft/textures/entity/cat/ocelot.png",
                MobTextureKey::Rabbit => "assets/minecraft/textures/entity/rabbit/brown.png",
                MobTextureKey::Snowman => "assets/minecraft/textures/entity/snowman.png",
                MobTextureKey::Wither => "assets/minecraft/textures/entity/wither/wither.png",
                MobTextureKey::Guardian => "assets/minecraft/textures/entity/guardian.png",
                MobTextureKey::EnderDragon => {
                    "assets/minecraft/textures/entity/enderdragon/dragon.png"
                }
                MobTextureKey::Boat => "assets/minecraft/textures/entity/boat.png",
                MobTextureKey::Minecart => "assets/minecraft/textures/entity/minecart.png",
                MobTextureKey::Arrow => "assets/minecraft/textures/entity/arrow.png",
                MobTextureKey::ChestNormal => "assets/minecraft/textures/entity/chest/normal.png",
                MobTextureKey::Sign => "assets/minecraft/textures/entity/sign.png",
            },
        }
    }

    /// Vanilla 1.8.9 texture sheet dimensions `(width, height)` in pixels.
    #[must_use]
    pub const fn texture_dimensions(self) -> (f32, f32) {
        match self {
            Self::Base(k) => k.texture_dimensions(),
            Self::PigZombie | Self::ArmorStand => (MOB_TEX_WIDTH, MOB_TEX_HEIGHT_64),
            Self::CaveSpider
            | Self::Mooshroom
            | Self::MagmaCube
            | Self::Endermite
            | Self::SheepFur
            | Self::CreeperArmor
            | Self::WolfCollar
            | Self::WitherSkeleton => (MOB_TEX_WIDTH, MOB_TEX_HEIGHT_32),
        }
    }

    /// Fallback compatible [`MobTextureKey`] for 32-key render pipelines.
    #[must_use]
    pub const fn base_key(self) -> MobTextureKey {
        match self {
            Self::Base(k) => k,
            Self::PigZombie => MobTextureKey::Zombie,
            Self::CaveSpider => MobTextureKey::Spider,
            Self::Mooshroom => MobTextureKey::Cow,
            Self::MagmaCube => MobTextureKey::Slime,
            Self::Endermite => MobTextureKey::Silverfish,
            Self::SheepFur => MobTextureKey::Sheep,
            Self::CreeperArmor => MobTextureKey::Creeper,
            Self::WolfCollar => MobTextureKey::Wolf,
            Self::ArmorStand => MobTextureKey::ChestNormal,
            Self::WitherSkeleton => MobTextureKey::Skeleton,
        }
    }
}

/// Maps a vanilla 1.8.9 `S0EPacketSpawnObject` ID to its exact [`ExtraEntityTexture`]
/// (resolving Armor Stand `78` to `ExtraEntityTexture::ArmorStand` `wood.png` `64×64`).
#[must_use]
pub const fn object_extra_texture(obj_type: u8) -> ExtraEntityTexture {
    match obj_type {
        OBJ_ID_ARMOR_STAND => ExtraEntityTexture::ArmorStand,
        _ => ExtraEntityTexture::Base(object_texture_key(obj_type)),
    }
}

/// Maps every vanilla 1.8.9 mob type ID to its exact distinct [`ExtraEntityTexture`], giving
/// `PigZombie` (`57`), `CaveSpider` (`59`), `Mooshroom` (`96`), `MagmaCube` (`62`), and
/// `Endermite` (`67`) their real distinct vanilla textures instead of parent mob textures.
#[must_use]
pub const fn mob_extra_texture(mob_type: u8) -> ExtraEntityTexture {
    match mob_type {
        MOB_ID_PIG_ZOMBIE => ExtraEntityTexture::PigZombie,
        MOB_ID_CAVE_SPIDER => ExtraEntityTexture::CaveSpider,
        MOB_ID_MOOSHROOM => ExtraEntityTexture::Mooshroom,
        MOB_ID_MAGMA_CUBE => ExtraEntityTexture::MagmaCube,
        MOB_ID_ENDERMITE => ExtraEntityTexture::Endermite,
        _ => ExtraEntityTexture::Base(mob_texture_key(mob_type)),
    }
}

/// `EntitySheep.DYE_TO_RGB` table for all 16 `EnumDyeColor` metadata indices
/// (`0` = White through `15` = Black).
pub const SHEEP_DYE_RGB: [[f32; 3]; 16] = [
    [1.0, 1.0, 1.0],       // 0: White
    [0.85, 0.5, 0.2],      // 1: Orange
    [0.7, 0.3, 0.85],      // 2: Magenta
    [0.4, 0.6, 0.85],      // 3: Light Blue
    [0.9, 0.9, 0.2],       // 4: Yellow
    [0.5, 0.8, 0.1],       // 5: Lime
    [0.95, 0.5, 0.65],     // 6: Pink
    [0.3, 0.3, 0.3],       // 7: Gray
    [0.6, 0.6, 0.6],       // 8: Silver / Light Gray
    [0.3, 0.5, 0.6],       // 9: Cyan
    [0.5, 0.25, 0.7],      // 10: Purple
    [0.2, 0.3, 0.7],       // 11: Blue
    [0.4, 0.3, 0.2],       // 12: Brown
    [0.4, 0.5, 0.2],       // 13: Green
    [0.6, 0.2, 0.2],       // 14: Red
    [0.1, 0.1, 0.1],       // 15: Black
];

/// Look up the vanilla 1.8.9 RGB fleece tint for sheep dye metadata `0..=15`.
#[inline]
#[must_use]
pub const fn sheep_dye_rgb(dye_meta: u8) -> [f32; 3] {
    SHEEP_DYE_RGB[(dye_meta & 0x0F) as usize]
}

/// Visual state modifiers for rendering mob variants (babies, slime/magma cube size, dyed/sheared
/// sheep wool, swelling/charged creepers, wolf collar tint, and sideways death tip-over).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MobVariantVisual {
    /// Renders baby mob proportions (full / `0.75x` head, `0.5x` body and limbs).
    pub is_baby: bool,
    /// Slime / MagmaCube size (`1` = small, `2` = medium, `4` = large; `0` clamped to `1`).
    pub slime_size: u8,
    /// Interpolated `EntitySlime.squishFactor` for jump stretch/land squash (`RenderSlime` / `ModelMagmaCube`).
    pub slime_squish: f32,
    /// Optional RGB fleece tint for sheep (`SHEEP_DYE_RGB[meta]`); defaults to white `[1, 1, 1]`.
    pub sheep_wool_rgb: Option<[f32; 3]>,
    /// When `true`, omits the fluffy `ModelSheep1` wool coat so the sheared body shows.
    pub sheep_sheared: bool,
    /// Creeper fuse inflation progress in `0.0..=1.0` (`EntityCreeper.getCreeperFlashIntensity`).
    pub creeper_swell: f32,
    /// When `true`, emits the inflated `+2.0` px charged creeper lightning aura shell.
    pub creeper_charged: bool,
    /// Optional RGB collar tint for tamed wolves (`None` = untamed, no collar emitted).
    pub wolf_collar_rgb: Option<[f32; 3]>,
    /// Elapsed death ticks (`0.0..=20.0`), rotating the mob sideways up to `90°` around local Z.
    pub death_time: f32,
    /// Sheep grass-eating head Y-drop fraction `0.0..=1.0` (`EntitySheep.getHeadRotationPointY`).
    pub sheep_head_y_drop: f32,
    /// Optional explicit Squid tentacle spread angle in radians (driven by `EntitySquid.squidRotation` / S19 opcode 19).
    pub squid_tentacle_angle: Option<f32>,
    /// Optional explicit `EntitySquid.squidPitch` (degrees) for `RenderSquid.rotateCorpse` (`Rx`).
    pub squid_pitch_deg: Option<f32>,
    /// Optional explicit `EntitySquid.squidYaw` (degrees) for `RenderSquid.rotateCorpse` (`Ry`).
    pub squid_yaw_deg: Option<f32>,
    /// Optional explicit `RenderChicken.handleRotationFloat` wing flap angle in radians.
    pub chicken_wing_flap: Option<f32>,
}

impl Default for MobVariantVisual {
    fn default() -> Self {
        Self {
            is_baby: false,
            slime_size: 1,
            slime_squish: 0.0,
            sheep_wool_rgb: None,
            sheep_sheared: false,
            creeper_swell: 0.0,
            creeper_charged: false,
            wolf_collar_rgb: None,
            death_time: 0.0,
            sheep_head_y_drop: 0.0,
            squid_tentacle_angle: None,
            squid_pitch_deg: None,
            squid_yaw_deg: None,
            chicken_wing_flap: None,
        }
    }
}

/// Computes exact vanilla `RendererLivingEntity.rotateCorpse` (`RendererLivingEntity.java:340-347`)
/// death roll in degrees (`0.0..=max_deg`) from `death_time` and `getDeathMaxRotation` (`90.0`
/// default; `180.0` for arthropods: Spider, CaveSpider, Silverfish, Endermite).
#[inline]
#[must_use]
pub fn death_tip_angle_max_deg(death_time: f32, max_deg: f32) -> f32 {
    if !death_time.is_finite() || death_time <= 1.0 {
        return 0.0;
    }
    let f = (((death_time - 1.0).max(0.0) / 20.0) * 1.6).sqrt().min(1.0);
    f * max_deg
}

/// Vanilla `getDeathMaxRotation` (`180.0°` for `Spider`, `CaveSpider`, `Silverfish`, and
/// `Endermite` per `RenderSpider.java:16-18`, `RenderSilverfish.java:14-16`,
/// `RenderEndermite.java:14-16`; `90.0°` for all other living mobs).
#[inline]
const fn mob_death_max_rotation_deg(mob_type: u8) -> f32 {
    match mob_type {
        MOB_ID_SPIDER | MOB_ID_CAVE_SPIDER | MOB_ID_SILVERFISH | MOB_ID_ENDERMITE => 180.0,
        _ => 90.0,
    }
}

// The inner cube and translucent gel must stay aligned throughout the bounce.
fn slime_scale(variant: &MobVariantVisual) -> Vec3 {
    let size = variant.slime_size.max(1) as f32;
    let squish = variant.slime_squish / (size * 0.5 + 1.0);
    let stretch = (1.0 / (squish + 1.0).max(0.1)).clamp(0.4, 2.5);
    Vec3::new(stretch * size, (1.0 / stretch) * size, stretch * size)
}

/// Computes exact vanilla `RenderCreeper.preRenderCallback` `(scale_xz, scale_y)` factors from
/// `creeper_swell` in `0.0..=1.0`:
/// `f1 = 1.0 + sin(f * 100.0) * f * 0.01`, `scale_xz = (1 + f^4 * 0.4) * f1`,
/// `scale_y = (1 + f^4 * 0.1) / f1`.
#[inline]
#[must_use]
pub fn creeper_swell_scales(creeper_swell: f32) -> (f32, f32) {
    let f = creeper_swell.clamp(0.0, 1.0);
    if f <= 0.0 {
        return (1.0, 1.0);
    }
    let f1 = 1.0 + crate::box_mesh::fast_sin_f32(f * 100.0) * f * 0.01;
    let f2 = f * f;
    let f4 = f2 * f2;
    let scale_xz = (1.0 + f4 * 0.4) * f1;
    let scale_y = (1.0 + f4 * 0.1) / f1;
    (scale_xz, scale_y)
}

#[inline]
fn tint_with_hurt(rgb: [f32; 3], alpha: f32, anim: &PlayerAnimState) -> [f32; 4] {
    if anim.hurt_flash {
        [
            rgb[0] * HURT_FLASH_COLOR[0],
            rgb[1] * HURT_FLASH_COLOR[1],
            rgb[2] * HURT_FLASH_COLOR[2],
            alpha,
        ]
    } else {
        [rgb[0], rgb[1], rgb[2], alpha]
    }
}

/// Appends head parts and body/limb parts applying exact vanilla baby scaling when `is_baby` is true:
/// - `biped_head_scale = true`: head scaled `0.75x` (`ModelBiped.render` for Zombie/Skeleton/Villager)
/// - `biped_head_scale = false`: head kept at `1.0x` (`ModelQuadruped.render` for Pig/Cow/Sheep/Chicken/Wolf)
/// - body & limbs scaled `0.5x` and translated down by `24 * MODEL_SCALE` so feet stay grounded.
#[allow(clippy::too_many_arguments)]
fn append_parts_baby_aware(
    head_parts: &[ModelBoxPart],
    body_parts: &[ModelBoxPart],
    base: Mat4,
    is_baby: bool,
    biped_head_scale: bool,
    child_y_offset: f32,
    child_z_offset: f32,
    color: [f32; 4],
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let (head_base, body_base) = mob_baby_bases(base, is_baby, biped_head_scale, child_y_offset, child_z_offset);
    for p in head_parts {
        p.append_mesh(head_base, MODEL_SCALE, color, vertices, indices);
    }
    for p in body_parts {
        p.append_mesh(body_base, MODEL_SCALE, color, vertices, indices);
    }
}

/// Applies post-hoc world-space `death_time` tip-over (`max_death_deg` = `90°` default or `180°`
/// for arthropods) and optional uniform `0.5x` baby shrink around `world_pos` to vertices appended
/// in `start_vert..vertices.len()`.
fn transform_appended_range_around_pos(
    world_pos: [f32; 3],
    body_yaw_deg: f32,
    is_baby: bool,
    death_time: f32,
    max_death_deg: f32,
    vertices: &mut [EntityVertex],
) {
    let death_deg = death_tip_angle_max_deg(death_time, max_death_deg);
    if !is_baby && death_deg <= 0.0 {
        return;
    }

    let origin = Vec3::from(world_pos);
    let yaw_rad = (180.0 - body_yaw_deg).to_radians();
    let mut local_xform = Mat4::IDENTITY;
    if death_deg > 0.0 {
        local_xform *= crate::box_mesh::fast_rot_y(yaw_rad)
            * crate::box_mesh::fast_rot_z(death_deg.to_radians())
            * crate::box_mesh::fast_rot_y(-yaw_rad);
    }
    if is_baby {
        local_xform *= Mat4::from_scale(Vec3::splat(0.5));
    }

    for v in vertices {
        let rel = Vec3::from(v.pos) - origin;
        v.pos = (origin + local_xform.transform_point3(rel)).to_array();
        v.normal = local_xform
            .transform_vector3(Vec3::from(v.normal))
            .normalize_or_zero()
            .to_array();
    }
}

/// Append a posed mob and return its texture. Size, age, death rotation and
/// species-specific animation come from `variant`. Wool, collars, charged
/// creeper armor and slime gel use separate layer meshes.
pub fn build_mob_mesh_with_variant(
    mob_type: u8,
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    variant: &MobVariantVisual,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) -> ExtraEntityTexture {
    let tex = mob_extra_texture(mob_type);
    let start_vert = vertices.len();

    if build_extra_mob_mesh(mob_type, world_pos, anim, vertices, indices) {
        transform_appended_range_around_pos(
            world_pos,
            anim.body_yaw_deg,
            variant.is_baby,
            variant.death_time,
            mob_death_max_rotation_deg(mob_type),
            &mut vertices[start_vert..],
        );
        return tex;
    }

    let color = vertex_color(anim);
    match mob_type {
        MOB_ID_PIG | MOB_ID_COW | MOB_ID_MOOSHROOM | MOB_ID_SHEEP | MOB_ID_CHICKEN => {
            animals::append(mob_type, world_pos, anim, variant, vertices, indices);
        }
        MOB_ID_CREEPER => {
            let (xz, y) = creeper_swell_scales(variant.creeper_swell);
            let base = mob_world_transform_variant(world_pos, anim, Vec3::new(xz, y, xz), variant.death_time);
            for part in animals::creeper_parts(anim, 0.0) {
                part.append_mesh(base, MODEL_SCALE, color, vertices, indices);
            }
        }
        MOB_ID_SKELETON => {
            let base = mob_world_transform_variant(world_pos, anim, Vec3::ONE, variant.death_time);
            append_skeleton(anim, base, variant.is_baby, vertices, indices);
        }
        MOB_ID_ZOMBIE | MOB_ID_PIG_ZOMBIE | MOB_ID_GIANT => {
            let render_scale = if mob_type == MOB_ID_GIANT { 6.0 } else { 1.0 };
            let model = build_posed_zombie_model(anim);
            let base = mob_world_transform_variant(
                world_pos,
                anim,
                Vec3::splat(render_scale),
                variant.death_time,
            );
            append_parts_baby_aware(
                &[model.head, model.headwear],
                &[model.body, model.right_arm, model.left_arm, model.right_leg, model.left_leg],
                base,
                variant.is_baby && mob_type != MOB_ID_GIANT,
                true,
                0.0,
                0.0,
                color,
                vertices,
                indices,
            );
        }
        MOB_ID_WOLF => {
            build_wolf_mesh_full(
                world_pos,
                anim,
                anim.is_sneaking,
                false,
                PI / 5.0,
                0.0,
                [0.0; 4],
                1.0,
                variant.is_baby,
                variant.death_time,
                vertices,
                indices,
            );
            // Wolf collar renders exclusively via dedicated `build_wolf_collar_layer_mesh`
            // (`wolf_collar.png`) so it is never baked onto `wolf.png`.
        }
        MOB_ID_SLIME => {
            let scale = slime_scale(variant);
            let base = mob_world_transform_variant(world_pos, anim, scale, variant.death_time);
            let inner_body = box64x32(0, 16, [-3.0, 17.0, -3.0], [6, 6, 6], 0.0, [0.0; 3]);
            let right_eye = box64x32(32, 0, [-3.25, 18.0, -3.5], [2, 2, 2], 0.0, [0.0; 3]);
            let left_eye = box64x32(32, 4, [1.25, 18.0, -3.5], [2, 2, 2], 0.0, [0.0; 3]);
            let mouth = box64x32(32, 8, [0.0, 21.0, -3.5], [1, 1, 1], 0.0, [0.0; 3]);
            for p in [&inner_body, &right_eye, &left_eye, &mouth] {
                p.append_mesh(base, MODEL_SCALE, color, vertices, indices);
            }
        }
        MOB_ID_MAGMA_CUBE => {
            // `RenderMagmaCube.preRenderCallback` (`RenderMagmaCube.java:19-25`) +
            // `ModelMagmaCube` (8 stacked horizontal slices + glowing core).
            let scale = slime_scale(variant);
            let base = mob_world_transform_variant(world_pos, anim, scale, variant.death_time);
            let squish = variant.slime_squish.max(0.0);

            let core = box64x32(0, 16, [-2.0, 18.0, -2.0], [4, 4, 4], 0.0, [0.0; 3]);
            core.append_mesh(base, MODEL_SCALE, color, vertices, indices);

            for i in 0..8_u32 {
                let (u, v) = if i == 2 {
                    (24, 10)
                } else if i == 3 {
                    (24, 19)
                } else {
                    // Exact ModelMagmaCube.java:14: var3 = var1 (keeps max V <= 28/32 <= 1.0).
                    (0, i)
                };
                let slice_y = -(4.0 - i as f32) * squish * 1.7;
                let slice = box64x32(
                    u,
                    v,
                    [-4.0, (16 + i) as f32, -4.0],
                    [8, 1, 8],
                    0.0,
                    [0.0, slice_y, 0.0],
                );
                slice.append_mesh(base, MODEL_SCALE, color, vertices, indices);
            }
        }
        MOB_ID_SQUID => {
            // `RenderSquid.rotateCorpse` (`RenderSquid.java:19-27`):
            // overrides `rotateCorpse` without calling `super.rotateCorpse` (no death Z tip-over).
            let tentacle_pitch = variant.squid_tentacle_angle.unwrap_or_else(|| {
                0.12 + crate::box_mesh::fast_sin_f32(anim.age_in_ticks * 0.12).abs()
                    * (FRAC_PI_4 - 0.12)
            });
            let squid_pitch_deg = variant.squid_pitch_deg.unwrap_or(anim.head_pitch_deg);
            let squid_yaw_deg = variant
                .squid_yaw_deg
                .unwrap_or_else(|| wrap_degrees(anim.head_yaw_deg - anim.body_yaw_deg));
            build_squid_mesh_with_angles(
                world_pos,
                anim,
                tentacle_pitch,
                squid_pitch_deg,
                squid_yaw_deg,
                vertices,
                indices,
            );
        }
        _ => {
            build_mob_mesh(mob_type, world_pos, anim, vertices, indices);
            transform_appended_range_around_pos(
                world_pos,
                anim.body_yaw_deg,
                variant.is_baby,
                variant.death_time,
                mob_death_max_rotation_deg(mob_type),
                &mut vertices[start_vert..],
            );
        }
    }

    tex
}

/// Dedicated `LayerSheepWool` (`ModelSheep1`) mesh for `ExtraEntityTexture::SheepFur`
/// (`sheep_fur.png`), supporting grazing `sheep_head_y_drop` (`ModelSheep1.java:36`).
#[allow(clippy::too_many_arguments)]
pub fn build_sheep_wool_layer_mesh_ex(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    wool_rgb: [f32; 3],
    is_baby: bool,
    death_time: f32,
    sheep_head_y_drop: f32,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) -> ExtraEntityTexture {
    let base = mob_world_transform_variant(world_pos, anim, Vec3::ONE, death_time);
    let wool_color = tint_with_hurt(wool_rgb, 1.0, anim);
    let parts = animals::sheep_parts(anim, sheep_head_y_drop, true);
    append_parts_baby_aware(
        &parts[..1],
        &parts[1..],
        base,
        is_baby,
        false,
        8.0,
        4.0,
        wool_color,
        vertices,
        indices,
    );
    ExtraEntityTexture::SheepFur
}

/// Dedicated `LayerCreeperCharge` (`ModelCreeper(2.0)`) mesh for `ExtraEntityTexture::CreeperArmor` (`creeper_armor.png`).
///
/// Uses exact `RenderCreeper.java:22-26` `f^4` fuse swell via [`creeper_swell_scales`] and scrolls
/// UVs by `anim.age_in_ticks * 0.01` (`LayerCreeperCharge.java:27`).
pub fn build_creeper_armor_layer_mesh(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    swell: f32,
    death_time: f32,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) -> ExtraEntityTexture {
    let (sxz, sy) = creeper_swell_scales(swell);
    let base = mob_world_transform_variant(world_pos, anim, Vec3::new(sxz, sy, sxz), death_time);
    let start_vert = vertices.len();
    for p in animals::creeper_parts(anim, 2.0) {
        p.append_mesh(base, MODEL_SCALE, [0.5, 0.5, 0.5, 1.0], vertices, indices);
    }
    let uv_scroll = anim.age_in_ticks * 0.01;
    for v in &mut vertices[start_vert..] {
        v.uv[0] += uv_scroll;
        v.uv[1] += uv_scroll;
    }
    ExtraEntityTexture::CreeperArmor
}

/// Vanilla 1.8.9 `LayerSlimeGel` (`ModelSlime(0)`) translucent outer gel shell (`64x32`),
/// scaled by `variant.slime_size` and tipped by `variant.death_time` for rendering in the
/// translucent alpha-blended entity pass.
pub fn build_slime_gel_mesh_with_variant(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    variant: &MobVariantVisual,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let scale = slime_scale(variant);
    let base = mob_world_transform_variant(world_pos, anim, scale, variant.death_time);
    let color = vertex_color(anim);
    let outer_gel = box64x32(0, 0, [-4.0, 16.0, -4.0], [8, 8, 8], 0.0, [0.0; 3]);
    outer_gel.append_mesh(base, MODEL_SCALE, color, vertices, indices);
}

#[inline]
fn mat_translate_pivot(base: Mat4, pivot: [f32; 3]) -> Mat4 {
    let mut w = base.w_axis;
    if pivot[0] != 0.0 {
        w += base.x_axis * (pivot[0] * MODEL_SCALE);
    }
    if pivot[1] != 0.0 {
        w += base.y_axis * (pivot[1] * MODEL_SCALE);
    }
    if pivot[2] != 0.0 {
        w += base.z_axis * (pivot[2] * MODEL_SCALE);
    }
    Mat4::from_cols(base.x_axis, base.y_axis, base.z_axis, w)
}

#[inline]
fn mat_rot_x_sc(base: Mat4, pivot: [f32; 3], sin_x: f32, cos_x: f32) -> Mat4 {
    let x = base.x_axis;
    let y = base.y_axis;
    let z = base.z_axis;
    let mut w = base.w_axis;
    if pivot[0] != 0.0 {
        w += x * (pivot[0] * MODEL_SCALE);
    }
    if pivot[1] != 0.0 {
        w += y * (pivot[1] * MODEL_SCALE);
    }
    if pivot[2] != 0.0 {
        w += z * (pivot[2] * MODEL_SCALE);
    }
    Mat4::from_cols(x, y * cos_x + z * sin_x, z * cos_x - y * sin_x, w)
}

#[inline]
fn mat_rot_z_sc(base: Mat4, pivot: [f32; 3], sin_z: f32, cos_z: f32) -> Mat4 {
    let x = base.x_axis;
    let y = base.y_axis;
    let z = base.z_axis;
    let mut w = base.w_axis;
    if pivot[0] != 0.0 {
        w += x * (pivot[0] * MODEL_SCALE);
    }
    if pivot[1] != 0.0 {
        w += y * (pivot[1] * MODEL_SCALE);
    }
    if pivot[2] != 0.0 {
        w += z * (pivot[2] * MODEL_SCALE);
    }
    Mat4::from_cols(x * cos_z + y * sin_z, y * cos_z - x * sin_z, z, w)
}

#[inline]
fn mat_rot_x_pi_2(base: Mat4, pivot: [f32; 3]) -> Mat4 {
    let x = base.x_axis;
    let y = base.y_axis;
    let z = base.z_axis;
    let mut w = base.w_axis;
    if pivot[0] != 0.0 {
        w += x * (pivot[0] * MODEL_SCALE);
    }
    if pivot[1] != 0.0 {
        w += y * (pivot[1] * MODEL_SCALE);
    }
    if pivot[2] != 0.0 {
        w += z * (pivot[2] * MODEL_SCALE);
    }
    Mat4::from_cols(x, z, -y, w)
}

#[inline]
fn mob_baby_bases(
    base: Mat4,
    is_baby: bool,
    biped_head_scale: bool,
    child_y: f32,
    child_z: f32,
) -> (Mat4, Mat4) {
    if !is_baby {
        return (base, base);
    }
    let head_base = if biped_head_scale {
        base * Mat4::from_scale(Vec3::splat(0.75))
            * Mat4::from_translation(Vec3::new(0.0, 16.0 * MODEL_SCALE, 0.0))
    } else {
        base * Mat4::from_translation(Vec3::new(0.0, child_y * MODEL_SCALE, child_z * MODEL_SCALE))
    };
    let body_base = base
        * Mat4::from_scale(Vec3::splat(0.5))
        * Mat4::from_translation(Vec3::new(0.0, 24.0 * MODEL_SCALE, 0.0));
    (head_base, body_base)
}

struct UndeadBipedTemplate {
    head: ModelBoxPart,
    headwear: ModelBoxPart,
    body: ModelBoxPart,
    right_arm: ModelBoxPart,
    left_arm: ModelBoxPart,
    right_leg: ModelBoxPart,
    left_leg: ModelBoxPart,
    leg_piv_x: f32,
}

static SKELETON_TEMPLATE: UndeadBipedTemplate = UndeadBipedTemplate {
    head: box64x32(0, 0, [-4.0, -8.0, -4.0], [8, 8, 8], 0.0, [0.0, 0.0, 0.0]),
    headwear: box64x32(32, 0, [-4.0, -8.0, -4.0], [8, 8, 8], 0.5, [0.0, 0.0, 0.0]),
    body: box64x32(16, 16, [-4.0, 0.0, -2.0], [8, 12, 4], 0.0, [0.0, 0.0, 0.0]),
    right_arm: box64x32(40, 16, [-1.0, -2.0, -1.0], [2, 12, 2], 0.0, [-5.0, 2.0, 0.0]),
    left_arm: box64x32(40, 16, [-1.0, -2.0, -1.0], [2, 12, 2], 0.0, [5.0, 2.0, 0.0])
        .with_mirror(true),
    right_leg: box64x32(0, 16, [-1.0, 0.0, -1.0], [2, 12, 2], 0.0, [-2.0, 12.0, 0.0]),
    left_leg: box64x32(0, 16, [-1.0, 0.0, -1.0], [2, 12, 2], 0.0, [2.0, 12.0, 0.0])
        .with_mirror(true),
    leg_piv_x: 2.0,
};

static ZOMBIE_TEMPLATE: UndeadBipedTemplate = UndeadBipedTemplate {
    head: box64x64(0, 0, [-4.0, -8.0, -4.0], [8, 8, 8], 0.0, [0.0, 0.0, 0.0]),
    headwear: box64x64(32, 0, [-4.0, -8.0, -4.0], [8, 8, 8], 0.5, [0.0, 0.0, 0.0]),
    body: box64x64(16, 16, [-4.0, 0.0, -2.0], [8, 12, 4], 0.0, [0.0, 0.0, 0.0]),
    right_arm: box64x64(40, 16, [-3.0, -2.0, -2.0], [4, 12, 4], 0.0, [-5.0, 2.0, 0.0]),
    left_arm: box64x64(40, 16, [-1.0, -2.0, -2.0], [4, 12, 4], 0.0, [5.0, 2.0, 0.0])
        .with_mirror(true),
    right_leg: box64x64(0, 16, [-2.0, 0.0, -2.0], [4, 12, 4], 0.0, [-1.9, 12.0, 0.0]),
    left_leg: box64x64(0, 16, [-2.0, 0.0, -2.0], [4, 12, 4], 0.0, [1.9, 12.0, 0.0])
        .with_mirror(true),
    leg_piv_x: 1.9,
};

#[allow(clippy::too_many_arguments)]
#[inline]
fn push_undead_biped_gpu(
    tpl: &UndeadBipedTemplate,
    base: Mat4,
    anim: &PlayerAnimState,
    is_baby: bool,
    color_u32: u32,
    overlay_u32: u32,
    bl: u8,
    sl: u8,
    tex_layer: u32,
    out: &mut Vec<GpuEntityBoxInstance>,
) {
    let (head_base, body_base) = mob_baby_bases(base, is_baby, true, 0.0, 0.0);
    let head_ry = wrap_degrees(anim.head_yaw_deg - anim.body_yaw_deg).to_radians();
    let head_rx = anim.head_pitch_deg.to_radians();
    let head_piv = [0.0, if anim.is_sneaking { 1.0 } else { 0.0 }, 0.0];
    let head_mat =
        ModelBoxPart::world_matrix_from_pose(head_base, MODEL_SCALE, head_piv, head_rx, head_ry, 0.0);

    let (body_ry, r_arm_piv, l_arm_piv) = if anim.swing_progress > 0.0 {
        let swing = anim.swing_progress.clamp(0.0, 1.0);
        let bry = crate::box_mesh::fast_sin_f32(swing.sqrt() * PI * 2.0) * 0.2;
        let (sb, cb) = crate::box_mesh::fast_sin_cos_f32(bry);
        (bry, [-cb * 5.0, 2.0, sb * 5.0], [cb * 5.0, 2.0, -sb * 5.0])
    } else {
        (0.0, [-5.0, 2.0, 0.0], [5.0, 2.0, 0.0])
    };
    let body_rx = if anim.is_sneaking { 0.5 } else { 0.0 };
    let body_mat = if body_rx == 0.0 && body_ry == 0.0 {
        body_base
    } else {
        ModelBoxPart::world_matrix_from_pose(body_base, MODEL_SCALE, [0.0; 3], body_rx, body_ry, 0.0)
    };

    let sway_z = crate::box_mesh::fast_cos_f32(anim.age_in_ticks * 0.09) * 0.05 + 0.05;
    let sway_x = crate::box_mesh::fast_sin_f32(anim.age_in_ticks * 0.067) * 0.05;
    let (arm_x, arm_y) = undead_arm_angles(anim);
    let (r_arm_rx, r_arm_ry, l_arm_rx, l_arm_ry) = (arm_x + sway_x, -arm_y, arm_x - sway_x, arm_y);
    let r_arm_mat = ModelBoxPart::world_matrix_from_pose(
        body_base, MODEL_SCALE, r_arm_piv, r_arm_rx, r_arm_ry, sway_z,
    );
    let l_arm_mat = ModelBoxPart::world_matrix_from_pose(
        body_base, MODEL_SCALE, l_arm_piv, l_arm_rx, l_arm_ry, -sway_z,
    );

    let (leg_y, leg_z) = if anim.is_sneaking { (9.0, 4.0) } else { (12.0, 0.1) };
    let (leg_s, leg_c) = if anim.limb_swing_amount != 0.0 {
        let leg_swing =
            crate::box_mesh::fast_cos_f32(anim.limb_swing * 0.6662) * 1.4 * anim.limb_swing_amount;
        if leg_swing != 0.0 {
            crate::box_mesh::fast_sin_cos_f32(leg_swing)
        } else {
            (0.0, 1.0)
        }
    } else {
        (0.0, 1.0)
    };
    let r_leg_mat = mat_rot_x_sc(body_base, [-tpl.leg_piv_x, leg_y, leg_z], leg_s, leg_c);
    let l_leg_mat = mat_rot_x_sc(body_base, [tpl.leg_piv_x, leg_y, leg_z], -leg_s, leg_c);

    out.reserve(7);
    out.push(tpl.head.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out.push(tpl.headwear.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out.push(tpl.body.to_gpu_instance_from_world_mat(body_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out.push(tpl.right_arm.to_gpu_instance_from_world_mat(r_arm_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out.push(tpl.left_arm.to_gpu_instance_from_world_mat(l_arm_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out.push(tpl.right_leg.to_gpu_instance_from_world_mat(r_leg_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out.push(tpl.left_leg.to_gpu_instance_from_world_mat(l_leg_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
}

/// Precomputed `age_in_ticks`-invariant Zombie / PigZombie / Skeleton arm pose so steady-pose
/// undead mobs reuse their 5 static body/head/leg boxes across frames while recomputing ONLY
/// the 2 breathing arms bit-for-bit as `partial_ticks` advances.
#[derive(Clone, Copy, Debug)]
pub struct CachedUndeadArmPose {
    pub body_base: Mat4,
    pub r_arm_w: glam::Vec4,
    pub l_arm_w: glam::Vec4,
    pub r_arm_base_rx: f32,
    pub r_arm_ry_sc: (f32, f32),
    pub l_arm_base_rx: f32,
    pub l_arm_ry_sc: (f32, f32),
    pub is_skeleton: bool,
    pub color_u32: u32,
    pub overlay_u32: u32,
    pub bl: u8,
    pub sl: u8,
    pub tex_layer: u32,
}

impl CachedUndeadArmPose {
    /// Appends ONLY the 2 `age_in_ticks`-dependent outstretched arms (bit-identical
    /// to [`append_mob_box_instances`] for `MOB_ID_ZOMBIE`, `MOB_ID_PIG_ZOMBIE`, `MOB_ID_SKELETON`).
    #[inline]
    pub fn append_dynamic_arms(&self, age_in_ticks: f32, out: &mut Vec<GpuEntityBoxInstance>) {
        let (sz, cz, sway_x) = self::player::CachedPlayerArmPose::compute_arm_sway(age_in_ticks);
        self.append_dynamic_arms_with_sway(sz, cz, sway_x, out);
    }

    /// Same as [`Self::append_dynamic_arms`], taking precomputed `(sz, cz, sway_x)`.
    #[inline]
    pub fn append_dynamic_arms_with_sway(
        &self,
        sz: f32,
        cz: f32,
        sway_x: f32,
        out: &mut Vec<GpuEntityBoxInstance>,
    ) {
        let tpl = if self.is_skeleton {
            &SKELETON_TEMPLATE
        } else {
            &ZOMBIE_TEMPLATE
        };
        // Right arm: T(r_arm_w) * Rz(+sway_z) * Ry(r_arm_ry) * Rx(r_arm_base_rx + sway_x)
        let bx = self.body_base.x_axis;
        let by = self.body_base.y_axis;
        let bz = self.body_base.z_axis;
        let rx0 = bx * cz + by * sz;
        let ry0 = by * cz - bx * sz;
        let (rsy, rcy) = self.r_arm_ry_sc;
        let rx1 = rx0 * rcy - bz * rsy;
        let rz1 = rx0 * rsy + bz * rcy;
        let r_ax = self.r_arm_base_rx + sway_x;
        let (rsx, rcx) = if r_ax != 0.0 {
            crate::box_mesh::fast_sin_cos_f32(r_ax)
        } else {
            (0.0, 1.0)
        };
        let ry2 = ry0 * rcx + rz1 * rsx;
        let rz2 = rz1 * rcx - ry0 * rsx;
        let r_arm_mat = Mat4::from_cols(rx1, ry2, rz2, self.r_arm_w);

        // Left arm: T(l_arm_w) * Rz(-sway_z) * Ry(l_arm_ry) * Rx(l_arm_base_rx - sway_x)
        let lx0 = bx * cz - by * sz;
        let ly0 = by * cz + bx * sz;
        let (lsy, lcy) = self.l_arm_ry_sc;
        let lx1 = lx0 * lcy - bz * lsy;
        let lz1 = lx0 * lsy + bz * lcy;
        let l_ax = self.l_arm_base_rx - sway_x;
        let (lsx, lcx) = if l_ax != 0.0 {
            crate::box_mesh::fast_sin_cos_f32(l_ax)
        } else {
            (0.0, 1.0)
        };
        let ly2 = ly0 * lcx + lz1 * lsx;
        let lz2 = lz1 * lcx - ly0 * lsx;
        let l_arm_mat = Mat4::from_cols(lx1, ly2, lz2, self.l_arm_w);

        let r_inst = tpl.right_arm.to_gpu_instance_from_world_mat(
            r_arm_mat, MODEL_SCALE, 64, 64, self.color_u32, self.overlay_u32, self.bl, self.sl, 0, self.tex_layer,
        );
        let l_inst = tpl.left_arm.to_gpu_instance_from_world_mat(
            l_arm_mat, MODEL_SCALE, 64, 64, self.color_u32, self.overlay_u32, self.bl, self.sl, 0, self.tex_layer,
        );
        out.extend_from_slice(&[r_inst, l_inst]);
    }
}

/// Emits ONLY the 5 `age_in_ticks`-invariant boxes (`head`, `headwear`, `body`, `right_leg`,
/// `left_leg`) for a Zombie (`54`), PigZombie (`57`), or Skeleton (`51`), returning
/// [`CachedUndeadArmPose`] to emit the 2 breathing arm boxes each frame.
#[allow(clippy::too_many_arguments)]
pub fn append_undead_biped_static_and_arm_pose(
    mob_type: u8,
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    variant: &MobVariantVisual,
    upside_down_height: Option<f32>,
    overlay: [f32; 4],
    bl: u8,
    sl: u8,
    tex_layer: u32,
    out_static: &mut Vec<GpuEntityBoxInstance>,
) -> Option<CachedUndeadArmPose> {
    let (is_skeleton, tpl) = match mob_type {
        MOB_ID_SKELETON => (true, &SKELETON_TEMPLATE),
        MOB_ID_ZOMBIE | MOB_ID_PIG_ZOMBIE => (false, &ZOMBIE_TEMPLATE),
        _ => return None,
    };
    let color_u32 = pack_rgba8_unorm(vertex_color(anim));
    let overlay_u32 = pack_rgba8_unorm(overlay);
    let base = mob_root(world_pos, anim, Vec3::ONE, variant.death_time, 90.0, upside_down_height);
    let (head_base, body_base) = mob_baby_bases(base, variant.is_baby, true, 0.0, 0.0);
    let head_ry = wrap_degrees(anim.head_yaw_deg - anim.body_yaw_deg).to_radians();
    let head_rx = anim.head_pitch_deg.to_radians();
    let head_piv = [0.0, if anim.is_sneaking { 1.0 } else { 0.0 }, 0.0];
    let head_mat =
        ModelBoxPart::world_matrix_from_pose(head_base, MODEL_SCALE, head_piv, head_rx, head_ry, 0.0);

    let (body_ry, r_arm_piv, l_arm_piv) = if anim.swing_progress > 0.0 {
        let swing = anim.swing_progress.clamp(0.0, 1.0);
        let bry = crate::box_mesh::fast_sin_f32(swing.sqrt() * PI * 2.0) * 0.2;
        let (sb, cb) = crate::box_mesh::fast_sin_cos_f32(bry);
        (bry, [-cb * 5.0, 2.0, sb * 5.0], [cb * 5.0, 2.0, -sb * 5.0])
    } else {
        (0.0, [-5.0, 2.0, 0.0], [5.0, 2.0, 0.0])
    };
    let body_rx = if anim.is_sneaking { 0.5 } else { 0.0 };
    let body_mat = if body_rx == 0.0 && body_ry == 0.0 {
        body_base
    } else {
        ModelBoxPart::world_matrix_from_pose(body_base, MODEL_SCALE, [0.0; 3], body_rx, body_ry, 0.0)
    };

    let (arm_x, arm_y) = undead_arm_angles(anim);
    let (r_arm_base_rx, r_arm_ry, l_arm_base_rx, l_arm_ry) = (arm_x, -arm_y, arm_x, arm_y);

    let (leg_y, leg_z) = if anim.is_sneaking { (9.0, 4.0) } else { (12.0, 0.1) };
    let (leg_s, leg_c) = if anim.limb_swing_amount != 0.0 {
        let leg_swing =
            crate::box_mesh::fast_cos_f32(anim.limb_swing * 0.6662) * 1.4 * anim.limb_swing_amount;
        if leg_swing != 0.0 {
            crate::box_mesh::fast_sin_cos_f32(leg_swing)
        } else {
            (0.0, 1.0)
        }
    } else {
        (0.0, 1.0)
    };
    let r_leg_mat = mat_rot_x_sc(body_base, [-tpl.leg_piv_x, leg_y, leg_z], leg_s, leg_c);
    let l_leg_mat = mat_rot_x_sc(body_base, [tpl.leg_piv_x, leg_y, leg_z], -leg_s, leg_c);

    out_static.reserve(5);
    out_static.push(tpl.head.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out_static.push(tpl.headwear.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out_static.push(tpl.body.to_gpu_instance_from_world_mat(body_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out_static.push(tpl.right_leg.to_gpu_instance_from_world_mat(r_leg_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out_static.push(tpl.left_leg.to_gpu_instance_from_world_mat(l_leg_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));

    let r_arm_w = body_base.w_axis
        + body_base.x_axis * (r_arm_piv[0] * MODEL_SCALE)
        + body_base.y_axis * (r_arm_piv[1] * MODEL_SCALE)
        + body_base.z_axis * (r_arm_piv[2] * MODEL_SCALE);
    let l_arm_w = body_base.w_axis
        + body_base.x_axis * (l_arm_piv[0] * MODEL_SCALE)
        + body_base.y_axis * (l_arm_piv[1] * MODEL_SCALE)
        + body_base.z_axis * (l_arm_piv[2] * MODEL_SCALE);
    let r_arm_ry_sc = if r_arm_ry != 0.0 {
        crate::box_mesh::fast_sin_cos_f32(r_arm_ry)
    } else {
        (0.0, 1.0)
    };
    let l_arm_ry_sc = if l_arm_ry != 0.0 {
        crate::box_mesh::fast_sin_cos_f32(l_arm_ry)
    } else {
        (0.0, 1.0)
    };
    Some(CachedUndeadArmPose {
        body_base,
        r_arm_w,
        l_arm_w,
        r_arm_base_rx,
        r_arm_ry_sc,
        l_arm_base_rx,
        l_arm_ry_sc,
        is_skeleton,
        color_u32,
        overlay_u32,
        bl,
        sl,
        tex_layer,
    })
}

static PIG_HEAD: ModelBoxPart = box64x32(0, 0, [-4.0, -4.0, -8.0], [8, 8, 8], 0.0, [0.0, 12.0, -6.0]);
static PIG_SNOUT: ModelBoxPart = box64x32(16, 16, [-2.0, 0.0, -9.0], [4, 3, 1], 0.0, [0.0, 12.0, -6.0]);
static PIG_BODY: ModelBoxPart = box64x32(28, 8, [-5.0, -10.0, -7.0], [10, 16, 8], 0.0, [0.0, 11.0, 2.0]);
static PIG_LEG: ModelBoxPart = box64x32(0, 16, [-2.0, 0.0, -2.0], [4, 6, 4], 0.0, [0.0; 3]);

static COW_HEAD: ModelBoxPart = box64x32(0, 0, [-4.0, -4.0, -6.0], [8, 8, 6], 0.0, [0.0, 4.0, -8.0]);
static COW_HORN_R: ModelBoxPart = box64x32(22, 0, [-5.0, -5.0, -4.0], [1, 3, 1], 0.0, [0.0, 4.0, -8.0]);
static COW_HORN_L: ModelBoxPart = box64x32(22, 0, [4.0, -5.0, -4.0], [1, 3, 1], 0.0, [0.0, 4.0, -8.0]);
static COW_BODY: ModelBoxPart = box64x32(18, 4, [-6.0, -10.0, -7.0], [12, 18, 10], 0.0, [0.0, 5.0, 2.0]);
static COW_UDDER: ModelBoxPart = box64x32(52, 0, [-2.0, 2.0, -8.0], [4, 6, 1], 0.0, [0.0, 5.0, 2.0]);
static QUADRUPED_LEG12: ModelBoxPart = box64x32(0, 16, [-2.0, 0.0, -2.0], [4, 12, 4], 0.0, [0.0; 3]);

static SHEEP_HEAD: ModelBoxPart = box64x32(0, 0, [-3.0, -4.0, -6.0], [6, 6, 8], 0.0, [0.0, 6.0, -8.0]);
static SHEEP_BODY: ModelBoxPart = box64x32(28, 8, [-4.0, -10.0, -7.0], [8, 16, 6], 0.0, [0.0, 5.0, 2.0]);
static SHEEP_WOOL_HEAD: ModelBoxPart = box64x32(0, 0, [-3.0, -4.0, -4.0], [6, 6, 6], 0.6, [0.0, 6.0, -8.0]);
static SHEEP_WOOL_BODY: ModelBoxPart = box64x32(28, 8, [-4.0, -10.0, -7.0], [8, 16, 6], 1.75, [0.0, 5.0, 2.0]);
static SHEEP_WOOL_LEG: ModelBoxPart = box64x32(0, 16, [-2.0, 0.0, -2.0], [4, 6, 4], 0.5, [0.0; 3]);

static CHICKEN_HEAD: ModelBoxPart = box64x32(0, 0, [-2.0, -6.0, -2.0], [4, 6, 3], 0.0, [0.0, 15.0, -4.0]);
static CHICKEN_BILL: ModelBoxPart = box64x32(14, 0, [-2.0, -4.0, -4.0], [4, 2, 2], 0.0, [0.0, 15.0, -4.0]);
static CHICKEN_CHIN: ModelBoxPart = box64x32(14, 4, [-1.0, -2.0, -3.0], [2, 2, 2], 0.0, [0.0, 15.0, -4.0]);
static CHICKEN_BODY: ModelBoxPart = box64x32(0, 9, [-3.0, -4.0, -3.0], [6, 8, 6], 0.0, [0.0, 16.0, 0.0]);
static CHICKEN_LEG: ModelBoxPart = box64x32(26, 0, [-1.0, 0.0, -3.0], [3, 5, 3], 0.0, [0.0; 3]);
static CHICKEN_R_WING: ModelBoxPart = box64x32(24, 13, [0.0, 0.0, -3.0], [1, 4, 6], 0.0, [-4.0, 13.0, 0.0]);
static CHICKEN_L_WING: ModelBoxPart = box64x32(24, 13, [-1.0, 0.0, -3.0], [1, 4, 6], 0.0, [4.0, 13.0, 0.0]);

static CREEPER_HEAD: ModelBoxPart = box64x32(0, 0, [-4.0, -8.0, -4.0], [8, 8, 8], 0.0, [0.0, 6.0, 0.0]);
static CREEPER_BODY: ModelBoxPart = box64x32(16, 16, [-4.0, 0.0, -2.0], [8, 12, 4], 0.0, [0.0, 6.0, 0.0]);

static SPIDER_HEAD: ModelBoxPart = box64x32(32, 4, [-4.0, -4.0, -8.0], [8, 8, 8], 0.0, [0.0, 15.0, -3.0]);
static SPIDER_NECK: ModelBoxPart = box64x32(0, 0, [-3.0, -3.0, -3.0], [6, 6, 6], 0.0, [0.0, 15.0, 0.0]);
static SPIDER_BODY: ModelBoxPart = box64x32(0, 12, [-5.0, -4.0, -6.0], [10, 8, 12], 0.0, [0.0, 15.0, 9.0]);
static SPIDER_LEG_L: ModelBoxPart = box64x32(18, 0, [-15.0, -1.0, -1.0], [16, 2, 2], 0.0, [0.0; 3]);
static SPIDER_LEG_R: ModelBoxPart = box64x32(18, 0, [-1.0, -1.0, -1.0], [16, 2, 2], 0.0, [0.0; 3]);

static VILLAGER_HEAD: ModelBoxPart = box64x64(0, 0, [-4.0, -10.0, -4.0], [8, 10, 8], 0.0, [0.0; 3]);
static VILLAGER_NOSE: ModelBoxPart = box64x64(24, 0, [-1.0, -3.0, -6.0], [2, 4, 2], 0.0, [0.0; 3]);
static VILLAGER_BODY: ModelBoxPart = box64x64(16, 20, [-4.0, 0.0, -3.0], [8, 12, 6], 0.0, [0.0; 3]);
static VILLAGER_ROBE: ModelBoxPart = box64x64(0, 38, [-4.0, 0.0, -3.0], [8, 18, 6], 0.5, [0.0; 3]);
static VILLAGER_ARM_R: ModelBoxPart = box64x64(44, 22, [-8.0, -2.0, -2.0], [4, 8, 4], 0.0, [0.0, 3.0, -1.0]);
static VILLAGER_ARM_L: ModelBoxPart = box64x64(44, 22, [4.0, -2.0, -2.0], [4, 8, 4], 0.0, [0.0, 3.0, -1.0]);
static VILLAGER_ARM_M: ModelBoxPart = box64x64(40, 38, [-4.0, 2.0, -2.0], [8, 4, 4], 0.0, [0.0, 3.0, -1.0]);
static VILLAGER_LEG_R: ModelBoxPart = box64x64(0, 22, [-2.0, 0.0, -2.0], [4, 12, 4], 0.0, [-2.0, 12.0, 0.0]);
static VILLAGER_LEG_L: ModelBoxPart = box64x64(0, 22, [-2.0, 0.0, -2.0], [4, 12, 4], 0.0, [2.0, 12.0, 0.0])
    .with_mirror(true);
/// Exact `sin(-0.75)` and `cos(-0.75)` for folded Villager arms (`ModelVillager.java`).
const VILLAGER_ARM_SIN: f32 = -0.681_638_76;
const VILLAGER_ARM_COS: f32 = 0.731_688_87;

static SLIME_INNER_BODY: ModelBoxPart = box64x32(0, 16, [-3.0, 17.0, -3.0], [6, 6, 6], 0.0, [0.0; 3]);
static SLIME_RIGHT_EYE: ModelBoxPart = box64x32(32, 0, [-3.25, 18.0, -3.5], [2, 2, 2], 0.0, [0.0; 3]);
static SLIME_LEFT_EYE: ModelBoxPart = box64x32(32, 4, [1.25, 18.0, -3.5], [2, 2, 2], 0.0, [0.0; 3]);
static SLIME_MOUTH: ModelBoxPart = box64x32(32, 8, [0.0, 21.0, -3.5], [1, 1, 1], 0.0, [0.0; 3]);
static SLIME_OUTER_GEL: ModelBoxPart = box64x32(0, 0, [-4.0, 16.0, -4.0], [8, 8, 8], 0.0, [0.0; 3]);

/// Appends compact 80-byte [`GpuEntityBoxInstance`] entries for common vanilla 1.8.9 mobs
/// (`Pig`, `Cow`/`Mooshroom`, `Sheep`, `Chicken`, `Creeper`, `Skeleton`, `Zombie`/`PigZombie`/`Giant`,
/// `Spider`/`CaveSpider`, `Villager`, `Slime`) directly into `out`, matching
/// [`build_mob_mesh_with_variant`] 100% 1-to-1 with ZERO CPU vertex/index tessellation
/// and ZERO per-mob stack `ModelBoxPart`/`ModelBiped` construction.
///
/// Returns `true` if `mob_type` was handled by the GPU-instanced box path, or `false` to fall back.
#[allow(clippy::too_many_arguments)]
pub fn append_mob_box_instances(
    mob_type: u8,
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    variant: &MobVariantVisual,
    upside_down_height: Option<f32>,
    overlay: [f32; 4],
    bl: u8,
    sl: u8,
    tex_layer: u32,
    out: &mut Vec<GpuEntityBoxInstance>,
) -> bool {
    let color_u32 = pack_rgba8_unorm(vertex_color(anim));
    let overlay_u32 = pack_rgba8_unorm(overlay);
    match mob_type {
        MOB_ID_PIG => {
            let (head_rx, head_ry) = head_angles_rad(anim);
            let (ls, lc) = if anim.limb_swing_amount != 0.0 {
                let leg_a = crate::box_mesh::fast_cos_f32(anim.limb_swing * 0.6662) * 1.4 * anim.limb_swing_amount;
                if leg_a != 0.0 { crate::box_mesh::fast_sin_cos_f32(leg_a) } else { (0.0, 1.0) }
            } else {
                (0.0, 1.0)
            };
            let base = mob_root(world_pos, anim, Vec3::ONE, variant.death_time, 90.0, upside_down_height);
            let (head_base, body_base) = mob_baby_bases(base, variant.is_baby, false, 4.0, 4.0);
            let head_mat = ModelBoxPart::world_matrix_from_pose(head_base, MODEL_SCALE, [0.0, 12.0, -6.0], head_rx, head_ry, 0.0);
            let body_mat = mat_rot_x_pi_2(body_base, [0.0, 11.0, 2.0]);
            out.reserve(7);
            out.push(PIG_HEAD.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(PIG_SNOUT.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(PIG_BODY.to_gpu_instance_from_world_mat(body_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(PIG_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [-3.0, 18.0, 7.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(PIG_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [3.0, 18.0, 7.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(PIG_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [-3.0, 18.0, -5.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(PIG_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [3.0, 18.0, -5.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            true
        }
        MOB_ID_COW | MOB_ID_MOOSHROOM => {
            let (head_rx, head_ry) = head_angles_rad(anim);
            let (ls, lc) = if anim.limb_swing_amount != 0.0 {
                let leg_a = crate::box_mesh::fast_cos_f32(anim.limb_swing * 0.6662) * 1.4 * anim.limb_swing_amount;
                if leg_a != 0.0 { crate::box_mesh::fast_sin_cos_f32(leg_a) } else { (0.0, 1.0) }
            } else {
                (0.0, 1.0)
            };
            let base = mob_root(world_pos, anim, Vec3::ONE, variant.death_time, 90.0, upside_down_height);
            let (head_base, body_base) = mob_baby_bases(base, variant.is_baby, false, 8.0, 6.0);
            let head_mat = ModelBoxPart::world_matrix_from_pose(head_base, MODEL_SCALE, [0.0, 4.0, -8.0], head_rx, head_ry, 0.0);
            let body_mat = mat_rot_x_pi_2(body_base, [0.0, 5.0, 2.0]);
            out.reserve(9);
            out.push(COW_HEAD.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(COW_HORN_R.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(COW_HORN_L.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(COW_BODY.to_gpu_instance_from_world_mat(body_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(COW_UDDER.to_gpu_instance_from_world_mat(body_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(QUADRUPED_LEG12.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [-4.0, 12.0, 7.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(QUADRUPED_LEG12.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [4.0, 12.0, 7.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(QUADRUPED_LEG12.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [-4.0, 12.0, -6.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(QUADRUPED_LEG12.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [4.0, 12.0, -6.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            true
        }
        MOB_ID_SHEEP => {
            let (head_rx, head_ry) = head_angles_rad(anim);
            let (ls, lc) = if anim.limb_swing_amount != 0.0 {
                let leg_a = crate::box_mesh::fast_cos_f32(anim.limb_swing * 0.6662) * 1.4 * anim.limb_swing_amount;
                if leg_a != 0.0 { crate::box_mesh::fast_sin_cos_f32(leg_a) } else { (0.0, 1.0) }
            } else {
                (0.0, 1.0)
            };
            let base = mob_root(world_pos, anim, Vec3::ONE, variant.death_time, 90.0, upside_down_height);
            let (head_base, body_base) = mob_baby_bases(base, variant.is_baby, false, 8.0, 4.0);
            let head_mat = ModelBoxPart::world_matrix_from_pose(
                head_base,
                MODEL_SCALE,
                [0.0, 6.0 + variant.sheep_head_y_drop * 9.0, -8.0],
                head_rx,
                head_ry,
                0.0,
            );
            let body_mat = mat_rot_x_pi_2(body_base, [0.0, 5.0, 2.0]);
            out.reserve(6);
            out.push(SHEEP_HEAD.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SHEEP_BODY.to_gpu_instance_from_world_mat(body_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(QUADRUPED_LEG12.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [-3.0, 12.0, 7.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(QUADRUPED_LEG12.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [3.0, 12.0, 7.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(QUADRUPED_LEG12.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [-3.0, 12.0, -5.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(QUADRUPED_LEG12.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [3.0, 12.0, -5.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            true
        }
        MOB_ID_CHICKEN => {
            let (head_rx, head_ry) = head_angles_rad(anim);
            let wing_flap = variant.chicken_wing_flap.unwrap_or(0.0);
            let (ls, lc) = if anim.limb_swing_amount != 0.0 {
                let leg_a = crate::box_mesh::fast_cos_f32(anim.limb_swing * 0.6662) * 1.4 * anim.limb_swing_amount;
                if leg_a != 0.0 { crate::box_mesh::fast_sin_cos_f32(leg_a) } else { (0.0, 1.0) }
            } else {
                (0.0, 1.0)
            };
            let (ws, wc) = if wing_flap != 0.0 {
                crate::box_mesh::fast_sin_cos_f32(wing_flap)
            } else {
                (0.0, 1.0)
            };
            let base = mob_root(world_pos, anim, Vec3::ONE, variant.death_time, 90.0, upside_down_height);
            let (head_base, body_base) = mob_baby_bases(base, variant.is_baby, false, 5.0, 2.0);
            let head_mat = ModelBoxPart::world_matrix_from_pose(head_base, MODEL_SCALE, [0.0, 15.0, -4.0], head_rx, head_ry, 0.0);
            let body_mat = mat_rot_x_pi_2(body_base, [0.0, 16.0, 0.0]);
            out.reserve(8);
            out.push(CHICKEN_HEAD.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(CHICKEN_BILL.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(CHICKEN_CHIN.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(CHICKEN_BODY.to_gpu_instance_from_world_mat(body_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(CHICKEN_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [-2.0, 19.0, 1.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(CHICKEN_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [1.0, 19.0, 1.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(CHICKEN_R_WING.to_gpu_instance_from_world_mat(mat_rot_z_sc(body_base, [-4.0, 13.0, 0.0], ws, wc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(CHICKEN_L_WING.to_gpu_instance_from_world_mat(mat_rot_z_sc(body_base, [4.0, 13.0, 0.0], -ws, wc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            true
        }
        MOB_ID_CREEPER => {
            let (head_rx, head_ry) = head_angles_rad(anim);
            let (ls, lc) = if anim.limb_swing_amount != 0.0 {
                let leg_a = crate::box_mesh::fast_cos_f32(anim.limb_swing * 0.6662) * 1.4 * anim.limb_swing_amount;
                if leg_a != 0.0 { crate::box_mesh::fast_sin_cos_f32(leg_a) } else { (0.0, 1.0) }
            } else {
                (0.0, 1.0)
            };
            let (s_xz, s_y) = creeper_swell_scales(variant.creeper_swell);
            let base = mob_root(world_pos, anim, Vec3::new(s_xz, s_y, s_xz), variant.death_time, 90.0, upside_down_height);
            let head_mat = ModelBoxPart::world_matrix_from_pose(base, MODEL_SCALE, [0.0, 6.0, 0.0], head_rx, head_ry, 0.0);
            let body_mat = mat_translate_pivot(base, [0.0, 6.0, 0.0]);
            out.reserve(6);
            out.push(CREEPER_HEAD.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(CREEPER_BODY.to_gpu_instance_from_world_mat(body_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(PIG_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(base, [-2.0, 18.0, 4.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(PIG_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(base, [2.0, 18.0, 4.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(PIG_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(base, [-2.0, 18.0, -4.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(PIG_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(base, [2.0, 18.0, -4.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            true
        }
        MOB_ID_SKELETON => {
            let base = mob_root(world_pos, anim, Vec3::ONE, variant.death_time, 90.0, upside_down_height);
            push_undead_biped_gpu(
                &SKELETON_TEMPLATE,
                base,
                anim,
                variant.is_baby,
                color_u32,
                overlay_u32,
                bl,
                sl,
                tex_layer,
                out,
            );
            true
        }
        MOB_ID_ZOMBIE | MOB_ID_PIG_ZOMBIE | MOB_ID_GIANT => {
            let render_scale = if mob_type == MOB_ID_GIANT { 6.0 } else { 1.0 };
            let base = mob_root(world_pos, anim, Vec3::splat(render_scale), variant.death_time, 90.0, upside_down_height);
            push_undead_biped_gpu(
                &ZOMBIE_TEMPLATE,
                base,
                anim,
                variant.is_baby && mob_type != MOB_ID_GIANT,
                color_u32,
                overlay_u32,
                bl,
                sl,
                tex_layer,
                out,
            );
            true
        }
        MOB_ID_SPIDER | MOB_ID_CAVE_SPIDER => {
            let base_scale = if mob_type == MOB_ID_CAVE_SPIDER { 0.7 } else { 1.0 };
            let render_scale = if variant.is_baby { base_scale * 0.5 } else { base_scale };
            let (head_rx, head_ry) = head_angles_rad(anim);
            let y = 15.0;
            let z_base = FRAC_PI_4;
            let y_base = FRAC_PI_4 * 0.5;
            let phase = anim.limb_swing * 0.6662;
            let amp = anim.limb_swing_amount;
            let (dy1, dy2, dy3, dy4, dz1, dz2, dz3, dz4) = if amp != 0.0 {
                let (s2, c2) = crate::box_mesh::fast_sin_cos_f32(phase * 2.0);
                let (s1, c1) = crate::box_mesh::fast_sin_cos_f32(phase);
                let k = 0.4 * amp;
                let dy1 = -c2 * k;
                let dy2 = c2 * k;
                let dy3 = s2 * k;
                let dy4 = -s2 * k;
                let dz12 = s1.abs() * k;
                let dz34 = c1.abs() * k;
                (dy1, dy2, dy3, dy4, dz12, dz12, dz34, dz34)
            } else {
                (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
            };
            let base = mob_root(world_pos, anim, Vec3::splat(render_scale), variant.death_time, 180.0, upside_down_height);
            out.reserve(11);
            out.push(SPIDER_HEAD.to_gpu_instance_from_world_mat(ModelBoxPart::world_matrix_from_pose(base, MODEL_SCALE, [0.0, y, -3.0], head_rx, head_ry, 0.0), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SPIDER_NECK.to_gpu_instance_from_world_mat(mat_translate_pivot(base, [0.0, y, 0.0]), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SPIDER_BODY.to_gpu_instance_from_world_mat(mat_translate_pivot(base, [0.0, y, 9.0]), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SPIDER_LEG_L.to_gpu_instance_from_world_mat(ModelBoxPart::world_matrix_from_pose(base, MODEL_SCALE, [-4.0, y, 2.0], 0.0, y_base * 2.0 + dy1, -z_base + dz1), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SPIDER_LEG_R.to_gpu_instance_from_world_mat(ModelBoxPart::world_matrix_from_pose(base, MODEL_SCALE, [4.0, y, 2.0], 0.0, -y_base * 2.0 - dy1, z_base - dz1), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SPIDER_LEG_L.to_gpu_instance_from_world_mat(ModelBoxPart::world_matrix_from_pose(base, MODEL_SCALE, [-4.0, y, 1.0], 0.0, y_base + dy2, -z_base * 0.74 + dz2), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SPIDER_LEG_R.to_gpu_instance_from_world_mat(ModelBoxPart::world_matrix_from_pose(base, MODEL_SCALE, [4.0, y, 1.0], 0.0, -y_base - dy2, z_base * 0.74 - dz2), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SPIDER_LEG_L.to_gpu_instance_from_world_mat(ModelBoxPart::world_matrix_from_pose(base, MODEL_SCALE, [-4.0, y, 0.0], 0.0, -y_base + dy3, -z_base * 0.74 + dz3), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SPIDER_LEG_R.to_gpu_instance_from_world_mat(ModelBoxPart::world_matrix_from_pose(base, MODEL_SCALE, [4.0, y, 0.0], 0.0, y_base - dy3, z_base * 0.74 - dz3), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SPIDER_LEG_L.to_gpu_instance_from_world_mat(ModelBoxPart::world_matrix_from_pose(base, MODEL_SCALE, [-4.0, y, -1.0], 0.0, -y_base * 2.0 + dy4, -z_base + dz4), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SPIDER_LEG_R.to_gpu_instance_from_world_mat(ModelBoxPart::world_matrix_from_pose(base, MODEL_SCALE, [4.0, y, -1.0], 0.0, y_base * 2.0 - dy4, z_base - dz4), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            true
        }
        MOB_ID_VILLAGER => {
            let (head_rx, head_ry) = head_angles_rad(anim);
            let (ls, lc) = if anim.limb_swing_amount != 0.0 {
                let leg_a = crate::box_mesh::fast_cos_f32(anim.limb_swing * 0.6662) * 0.7 * anim.limb_swing_amount;
                if leg_a != 0.0 { crate::box_mesh::fast_sin_cos_f32(leg_a) } else { (0.0, 1.0) }
            } else {
                (0.0, 1.0)
            };
            let scale = if variant.is_baby { PLAYER_RENDER_SCALE * 0.5 } else { PLAYER_RENDER_SCALE };
            let base = mob_root(world_pos, anim, Vec3::splat(scale), variant.death_time, 90.0, upside_down_height);
            let head_mat = ModelBoxPart::world_matrix_from_pose(base, MODEL_SCALE, [0.0; 3], head_rx, head_ry, 0.0);
            let arm_mat = mat_rot_x_sc(base, [0.0, 3.0, -1.0], VILLAGER_ARM_SIN, VILLAGER_ARM_COS);
            out.reserve(9);
            out.push(VILLAGER_HEAD.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(VILLAGER_NOSE.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(VILLAGER_BODY.to_gpu_instance_from_world_mat(base, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(VILLAGER_ROBE.to_gpu_instance_from_world_mat(base, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(VILLAGER_LEG_R.to_gpu_instance_from_world_mat(mat_rot_x_sc(base, [-2.0, 12.0, 0.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(VILLAGER_LEG_L.to_gpu_instance_from_world_mat(mat_rot_x_sc(base, [2.0, 12.0, 0.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(VILLAGER_ARM_R.to_gpu_instance_from_world_mat(arm_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(VILLAGER_ARM_L.to_gpu_instance_from_world_mat(arm_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(VILLAGER_ARM_M.to_gpu_instance_from_world_mat(arm_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            true
        }
        MOB_ID_SLIME => {
            let scale = slime_scale(variant);
            let base = mob_root(world_pos, anim, scale, variant.death_time, 90.0, upside_down_height);
            out.reserve(4);
            out.push(SLIME_INNER_BODY.to_gpu_instance_from_world_mat(base, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SLIME_RIGHT_EYE.to_gpu_instance_from_world_mat(base, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SLIME_LEFT_EYE.to_gpu_instance_from_world_mat(base, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            out.push(SLIME_MOUTH.to_gpu_instance_from_world_mat(base, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
            true
        }
        _ => false,
    }
}

/// GPU-instanced Wither Skeleton (`1.2×` scale over `ModelSkeleton`) matching
/// [`build_wither_skeleton_mesh_ex`] 100% 1-to-1.
#[allow(clippy::too_many_arguments)]
pub fn append_wither_skeleton_box_instances(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    death_time: f32,
    upside_down_height: Option<f32>,
    overlay: [f32; 4],
    bl: u8,
    sl: u8,
    tex_layer: u32,
    out: &mut Vec<GpuEntityBoxInstance>,
) {
    let base = mob_root(
        world_pos,
        anim,
        Vec3::splat(WITHER_SKELETON_SCALE),
        death_time,
        90.0,
        upside_down_height,
    );
    let color_u32 = pack_rgba8_unorm(vertex_color(anim));
    let overlay_u32 = pack_rgba8_unorm(overlay);
    push_undead_biped_gpu(
        &SKELETON_TEMPLATE,
        base,
        anim,
        false,
        color_u32,
        overlay_u32,
        bl,
        sl,
        tex_layer,
        out,
    );
}

/// GPU-instanced `LayerSheepWool` (`ModelSheep1`, `sheep_fur.png`) matching
/// [`build_sheep_wool_layer_mesh_ex`] 100% 1-to-1.
#[allow(clippy::too_many_arguments)]
pub fn append_sheep_wool_box_instances(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    wool_rgb: [f32; 3],
    is_baby: bool,
    death_time: f32,
    sheep_head_y_drop: f32,
    upside_down_height: Option<f32>,
    overlay: [f32; 4],
    bl: u8,
    sl: u8,
    tex_layer: u32,
    out: &mut Vec<GpuEntityBoxInstance>,
) {
    let (head_rx, head_ry) = head_angles_rad(anim);
    let (ls, lc) = if anim.limb_swing_amount != 0.0 {
        let leg_a = crate::box_mesh::fast_cos_f32(anim.limb_swing * 0.6662) * 1.4 * anim.limb_swing_amount;
        if leg_a != 0.0 { crate::box_mesh::fast_sin_cos_f32(leg_a) } else { (0.0, 1.0) }
    } else {
        (0.0, 1.0)
    };
    let base = mob_root(world_pos, anim, Vec3::ONE, death_time, 90.0, upside_down_height);
    let (head_base, body_base) = mob_baby_bases(base, is_baby, false, 8.0, 4.0);
    let color_u32 = pack_rgba8_unorm(tint_with_hurt(wool_rgb, 1.0, anim));
    let overlay_u32 = pack_rgba8_unorm(overlay);
    let head_mat = ModelBoxPart::world_matrix_from_pose(
        head_base,
        MODEL_SCALE,
        [0.0, 6.0 + sheep_head_y_drop * 9.0, -8.0],
        head_rx,
        head_ry,
        0.0,
    );
    let body_mat = mat_rot_x_pi_2(body_base, [0.0, 5.0, 2.0]);
    out.reserve(6);
    out.push(SHEEP_WOOL_HEAD.to_gpu_instance_from_world_mat(head_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out.push(SHEEP_WOOL_BODY.to_gpu_instance_from_world_mat(body_mat, MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out.push(SHEEP_WOOL_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [-3.0, 12.0, 7.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out.push(SHEEP_WOOL_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [3.0, 12.0, 7.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out.push(SHEEP_WOOL_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [-3.0, 12.0, -5.0], -ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
    out.push(SHEEP_WOOL_LEG.to_gpu_instance_from_world_mat(mat_rot_x_sc(body_base, [3.0, 12.0, -5.0], ls, lc), MODEL_SCALE, 64, 64, color_u32, overlay_u32, bl, sl, 0, tex_layer));
}

/// GPU-instanced translucent `LayerSlimeGel` matching [`build_slime_gel_mesh_with_variant`] 1:1.
#[allow(clippy::too_many_arguments)]
pub fn append_slime_gel_box_instances(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    variant: &MobVariantVisual,
    upside_down_height: Option<f32>,
    overlay: [f32; 4],
    bl: u8,
    sl: u8,
    tex_layer: u32,
    out: &mut Vec<GpuEntityBoxInstance>,
) {
    let scale = slime_scale(variant);
    let base = mob_root(world_pos, anim, scale, variant.death_time, 90.0, upside_down_height);
    out.push(SLIME_OUTER_GEL.to_gpu_instance_from_world_mat(
        base,
        MODEL_SCALE,
        64,
        64,
        pack_rgba8_unorm(vertex_color(anim)),
        pack_rgba8_unorm(overlay),
        bl,
        sl,
        0,
        tex_layer,
    ));
}

/// Dedicated `LayerWolfCollar` mesh for `ExtraEntityTexture::WolfCollar` (`wolf_collar.png`),
/// using exact `Z-Y-X` (`ModelRenderer.render`) Euler order matching `ModelWolf.wolfMane`,
/// explicit `is_sitting`, and wet-shake `mane_shake_z`.
#[allow(clippy::too_many_arguments)]
pub fn build_wolf_collar_layer_mesh_ex(
    world_pos: [f32; 3],
    anim: &PlayerAnimState,
    collar_rgb: [f32; 3],
    is_sitting: bool,
    is_baby: bool,
    mane_shake_z: f32,
    death_time: f32,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) -> ExtraEntityTexture {
    let base = mob_world_transform_variant(world_pos, anim, Vec3::ONE, death_time);
    let collar_color = tint_with_hurt(collar_rgb, 1.0, anim);
    let mut collar = if is_sitting {
        let mut c = box64x32(21, 0, [-4.0, -3.0, -3.0], [8, 6, 7], 0.05, [-1.0, 16.0, -3.0]);
        c.rotate_x = PI * 2.0 / 5.0;
        c
    } else {
        let mut c = box64x32(21, 0, [-4.0, -3.0, -3.0], [8, 6, 7], 0.05, [-1.0, 14.0, -3.0]);
        c.rotate_x = FRAC_PI_2;
        c
    };
    collar.rotate_z = mane_shake_z;
    if !is_baby {
        collar.append_mesh(base, MODEL_SCALE, collar_color, vertices, indices);
    } else {
        let body_base = base
            * Mat4::from_scale(Vec3::splat(0.5))
            * Mat4::from_translation(Vec3::new(0.0, 24.0 * MODEL_SCALE, 0.0));
        collar.append_mesh(body_base, MODEL_SCALE, collar_color, vertices, indices);
    }
    ExtraEntityTexture::WolfCollar
}

#[cfg(test)]
mod variant_tests;
