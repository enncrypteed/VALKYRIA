//! DataWatcher values. The entity kind determines how to interpret each index.
use crate::entity::EntityKind;
use valkyria_core::BlockPos;
use valkyria_nbt::ItemStack;

/// Vanilla 1.8.9 `EntityList` mob ID constants used for polymorphic `DataWatcher` decoding.
pub mod mob_id {
    pub const ARMOR_STAND: u8 = 30;
    pub const CREEPER: u8 = 50;
    pub const SKELETON: u8 = 51;
    pub const SPIDER: u8 = 52;
    pub const GIANT: u8 = 53;
    pub const ZOMBIE: u8 = 54;
    pub const SLIME: u8 = 55;
    pub const GHAST: u8 = 56;
    pub const PIG_ZOMBIE: u8 = 57;
    pub const ENDERMAN: u8 = 58;
    pub const CAVE_SPIDER: u8 = 59;
    pub const SILVERFISH: u8 = 60;
    pub const BLAZE: u8 = 61;
    pub const MAGMA_CUBE: u8 = 62;
    pub const ENDER_DRAGON: u8 = 63;
    pub const WITHER: u8 = 64;
    pub const BAT: u8 = 65;
    pub const WITCH: u8 = 66;
    pub const ENDERMITE: u8 = 67;
    pub const GUARDIAN: u8 = 68;
    pub const PIG: u8 = 90;
    pub const SHEEP: u8 = 91;
    pub const COW: u8 = 92;
    pub const CHICKEN: u8 = 93;
    pub const SQUID: u8 = 94;
    pub const WOLF: u8 = 95;
    pub const MOOSHROOM: u8 = 96;
    pub const SNOWMAN: u8 = 97;
    pub const OCELOT: u8 = 98;
    pub const IRON_GOLEM: u8 = 99;
    pub const HORSE: u8 = 100;
    pub const RABBIT: u8 = 101;
    pub const VILLAGER: u8 = 120;
}

/// Vanilla 1.8.9 `S0EPacketSpawnObject` type ID for `EntityBoat`.
pub const OBJECT_ID_BOAT: u8 = 1;
/// Vanilla 1.8.9 `S0EPacketSpawnObject` type ID for `EntityItem`.
pub const OBJECT_ID_ITEM: u8 = 2;
/// Vanilla 1.8.9 `S0EPacketSpawnObject` type ID for `EntityMinecart`.
pub const OBJECT_ID_MINECART: u8 = 10;
/// Vanilla 1.8.9 `S0EPacketSpawnObject` type ID for `EntityEnderCrystal`.
pub const OBJECT_ID_ENDER_CRYSTAL: u8 = 51;
/// Vanilla 1.8.9 `S0EPacketSpawnObject` type ID for `EntityArrow`.
pub const OBJECT_ID_ARROW: u8 = 60;
/// Vanilla 1.8.9 `S0EPacketSpawnObject` type ID for `EntityWitherSkull`.
pub const OBJECT_ID_WITHER_SKULL: u8 = 66;
/// Vanilla 1.8.9 `S0EPacketSpawnObject` type ID for `EntityItemFrame`.
pub const OBJECT_ID_ITEM_FRAME: u8 = 71;
/// Vanilla 1.8.9 `S0EPacketSpawnObject` type ID for `EntityFireworkRocket`.
pub const OBJECT_ID_FIREWORK_ROCKET: u8 = 76;
/// Vanilla 1.8.9 `S0EPacketSpawnObject` type ID for `EntityArmorStand`.
pub const OBJECT_ID_ARMOR_STAND: u8 = 78;

/// Vanilla 1.8.9 default EnderCrystal health (`EntityEnderCrystal` constructor: `this.health = 5`).
pub const DEFAULT_ENDER_CRYSTAL_HEALTH: i32 = 5;

/// Returns `true` if `kind` inherits from vanilla 1.8.9 `EntityLivingBase`
/// (which registers `DataWatcher` indices `6..=9` for health, potion color, ambient potion,
/// and stuck arrow count): `EntityPlayer`, living mobs, and `EntityArmorStand`.
#[inline]
pub const fn is_living_entity_kind(kind: &EntityKind) -> bool {
    matches!(
        kind,
        EntityKind::Player { .. }
            | EntityKind::Mob(_)
            | EntityKind::Object(OBJECT_ID_ARMOR_STAND)
    )
}

/// Vanilla 1.8.9 default air supply ticks (`Entity.entityInit` index 1).
pub const DEFAULT_AIR_TICKS: i16 = 300;

/// Vanilla 1.8.9 default living entity health before explicit metadata arrives.
pub const DEFAULT_HEALTH: f32 = 20.0;

/// Vanilla 1.8.9 hurt flash duration in ticks (`EntityLivingBase.maxHurtTime`).
pub const HURT_FLASH_TICKS: u8 = 10;

/// Vanilla 1.8.9 death animation duration in ticks (`EntityLivingBase.deathTime`).
pub const DEATH_ANIM_TICKS: u8 = 20;

/// Returns `true` if `mob_type` inherits from vanilla 1.8.9 `EntityAgeable`
/// (where `DataWatcher` index `12 < 0` indicates a baby with scale `0.5`).
#[inline]
pub const fn is_ageable_mob(mob_type: u8) -> bool {
    matches!(
        mob_type,
        mob_id::PIG
            | mob_id::SHEEP
            | mob_id::COW
            | mob_id::CHICKEN
            | mob_id::WOLF
            | mob_id::MOOSHROOM
            | mob_id::OCELOT
            | mob_id::HORSE
            | mob_id::RABBIT
            | mob_id::VILLAGER
    )
}

// Protocol 47 DataWatcher entry types

/// Decoded value of a single Protocol 47 `DataWatcher` entry (`DataWatcher.readWatchedListFromPacketBuffer`).
#[derive(Debug, Clone, PartialEq)]
pub enum MetadataValue {
    /// Type 0: signed byte (`Byte`).
    Byte(i8),
    /// Type 1: signed 16-bit integer (`Short`).
    Short(i16),
    /// Type 2: signed 32-bit integer (`Integer`).
    Int(i32),
    /// Type 3: 32-bit IEEE 754 float (`Float`).
    Float(f32),
    /// Type 4: UTF-8 string (`String`).
    String(String),
    /// Type 5: optional `ItemStack` (`ItemStack`).
    ItemStack(Option<ItemStack>),
    /// Type 6: block coordinates (`3 * i32` -> `BlockPos`).
    BlockPos(BlockPos),
    /// Type 7: Euler angles in degrees (`3 * f32` -> `Rotations`).
    Rotations([f32; 3]),
}

impl MetadataValue {
    #[inline]
    pub fn as_byte(&self) -> Option<i8> {
        match *self {
            Self::Byte(v) => Some(v),
            _ => None,
        }
    }

    #[inline]
    pub fn as_short(&self) -> Option<i16> {
        match *self {
            Self::Short(v) => Some(v),
            Self::Byte(v) => Some(v as i16),
            _ => None,
        }
    }

    #[inline]
    pub fn as_int(&self) -> Option<i32> {
        match *self {
            Self::Int(v) => Some(v),
            Self::Short(v) => Some(v as i32),
            Self::Byte(v) => Some(v as i32),
            _ => None,
        }
    }

    #[inline]
    pub fn as_float(&self) -> Option<f32> {
        match *self {
            Self::Float(v) => Some(v),
            _ => None,
        }
    }

    #[inline]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    #[inline]
    pub fn as_rotations(&self) -> Option<[f32; 3]> {
        match *self {
            Self::Rotations(r) => Some(r),
            _ => None,
        }
    }
}

/// Single decoded `DataWatcher` entry (`index` in `0..=31`, plus typed `value`).
#[derive(Debug, Clone, PartialEq)]
pub struct MetadataEntry {
    pub index: u8,
    pub value: MetadataValue,
}

impl MetadataEntry {
    #[inline]
    pub const fn new(index: u8, value: MetadataValue) -> Self {
        Self { index, value }
    }
}

// Mob-specific & ArmorStand DataWatcher state structs

/// `EntitySheep` (`mob_id::SHEEP`, index `16`) metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SheepMetadata {
    /// Vanilla wool/dye color `0..=15` (`index 16 & 0x0F`, `0` = white).
    pub wool_color: u8,
    /// `true` if sheared (`(index 16 & 0x10) != 0`).
    pub sheared: bool,
}

impl SheepMetadata {
    /// Decode `EntitySheep` `DataWatcher` index `16` byte.
    #[inline]
    pub const fn from_byte(raw: i8) -> Self {
        let b = raw as u8;
        Self {
            wool_color: b & 0x0F,
            sheared: (b & 0x10) != 0,
        }
    }
}

/// `EntityCreeper` (`mob_id::CREEPER`, indices `16`, `17`, `18`) metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreeperMetadata {
    /// Fuse state (`index 16`: `-1` = idle, `1` = swelling).
    pub state: i8,
    /// Charged/powered lightning aura (`index 17 == 1`).
    pub powered: bool,
    /// Ignited via flint and steel (`index 18 != 0`).
    pub ignited: bool,
}

impl Default for CreeperMetadata {
    fn default() -> Self {
        Self {
            state: -1,
            powered: false,
            ignited: false,
        }
    }
}

impl CreeperMetadata {
    /// Returns `true` when the creeper fuse is actively swelling (`state > 0`).
    #[inline]
    pub const fn is_swelling(&self) -> bool {
        self.state > 0
    }
}

/// `EntitySlime` / `EntityMagmaCube` (`mob_id::SLIME` / `mob_id::MAGMA_CUBE`, index `16`) metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlimeMetadata {
    /// Vanilla slime size (`1` tiny, `2` small, `4` big).
    pub size: u8,
}

impl Default for SlimeMetadata {
    fn default() -> Self {
        Self { size: 1 }
    }
}

impl SlimeMetadata {
    /// Render scale multiplier matching `RenderSlime.preRenderCallback`.
    #[inline]
    pub fn scale(&self) -> f32 {
        self.size.max(1) as f32
    }

    /// Vanilla 1.8.9 hitbox width & height (`0.51000005F * size`).
    #[inline]
    pub fn hitbox_size(&self) -> f32 {
        0.51000005 * self.scale()
    }
}

/// Vanilla 1.8.9 `EntityVillager` profession (`DataWatcher` index `16`: `0..=4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum VillagerProfession {
    #[default]
    Farmer = 0,
    Librarian = 1,
    Priest = 2,
    Blacksmith = 3,
    Butcher = 4,
}

impl VillagerProfession {
    #[inline]
    pub const fn from_id(id: i32) -> Option<Self> {
        match id {
            0 => Some(Self::Farmer),
            1 => Some(Self::Librarian),
            2 => Some(Self::Priest),
            3 => Some(Self::Blacksmith),
            4 => Some(Self::Butcher),
            _ => None,
        }
    }
}

/// `EntityVillager` (`mob_id::VILLAGER`, index `16`) metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VillagerMetadata {
    /// Raw profession ID (`0..=4` in vanilla 1.8.9).
    pub profession: u8,
}

impl VillagerMetadata {
    #[inline]
    pub const fn profession_enum(&self) -> Option<VillagerProfession> {
        VillagerProfession::from_id(self.profession as i32)
    }
}

/// `EntityWolf` (`mob_id::WOLF`, indices `16..=20`) metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct WolfMetadata {
    /// Sitting flag (`index 16 & 0x01`).
    pub sitting: bool,
    /// Angry/hostile flag (`index 16 & 0x02`).
    pub angry: bool,
    /// Tamed flag (`index 16 & 0x04`).
    pub tamed: bool,
    /// Owner UUID string (`index 17`).
    pub owner: Option<String>,
    /// Synced wolf health (`index 18`, controls tail elevation in 1.8.9).
    pub wolf_health: f32,
    /// Begging/tilted head (`index 19 == 1`).
    pub begging: bool,
    /// Collar dye color (`index 20 & 0x0F`, default `14` = red).
    pub collar_color: u8,
}

impl Default for WolfMetadata {
    fn default() -> Self {
        Self {
            sitting: false,
            angry: false,
            tamed: false,
            owner: None,
            wolf_health: 8.0,
            begging: false,
            collar_color: 14,
        }
    }
}

/// Vanilla 1.8.9 `EntityHorse` subtype (`DataWatcher` index `19`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum HorseType {
    #[default]
    Horse = 0,
    Donkey = 1,
    Mule = 2,
    Zombie = 3,
    Skeleton = 4,
}

impl HorseType {
    #[inline]
    pub const fn from_id(id: u8) -> Self {
        match id {
            1 => Self::Donkey,
            2 => Self::Mule,
            3 => Self::Zombie,
            4 => Self::Skeleton,
            _ => Self::Horse,
        }
    }
}

/// Vanilla 1.8.9 `EntityHorse` armor tier (`DataWatcher` index `22`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum HorseArmor {
    #[default]
    None = 0,
    Iron = 1,
    Gold = 2,
    Diamond = 3,
}

impl HorseArmor {
    #[inline]
    pub const fn from_id(id: i32) -> Self {
        match id {
            1 => Self::Iron,
            2 => Self::Gold,
            3 => Self::Diamond,
            _ => Self::None,
        }
    }
}

/// `EntityHorse` (`mob_id::HORSE`, indices `16`, `19`, `20`, `21`, `22`) metadata.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HorseMetadata {
    /// Bitmask from index `16` (`0x02` tamed, `0x04` saddled, `0x08` chest, `0x10` bred,
    /// `0x20` eating, `0x40` rearing, `0x80` mouth open).
    pub flags: u32,
    /// Horse type from index `19` (`0..=4`).
    pub horse_type: HorseType,
    /// Packed variant/color integer from index `20` (`color = variant & 0xFF`, `markings = (variant >> 8) & 0xFF`).
    pub variant: i32,
    /// Owner UUID string from index `21`.
    pub owner: Option<String>,
    /// Equipped horse armor tier from index `22` (`0..=3`).
    pub armor: HorseArmor,
}

impl HorseMetadata {
    #[inline]
    pub const fn is_tamed(&self) -> bool {
        (self.flags & 0x02) != 0
    }

    #[inline]
    pub const fn is_saddled(&self) -> bool {
        (self.flags & 0x04) != 0
    }

    #[inline]
    pub const fn has_chest(&self) -> bool {
        (self.flags & 0x08) != 0
    }

    #[inline]
    pub const fn is_bred(&self) -> bool {
        (self.flags & 0x10) != 0
    }

    #[inline]
    pub const fn is_eating(&self) -> bool {
        (self.flags & 0x20) != 0
    }

    #[inline]
    pub const fn is_rearing(&self) -> bool {
        (self.flags & 0x40) != 0
    }

    /// Mouth-open flag (`DW 16 & 0x80`, `EntityHorse.getHorseWatchableBoolean(128)`).
    #[inline]
    pub const fn is_mouth_open(&self) -> bool {
        (self.flags & 0x80) != 0
    }

    /// Returns `true` for Donkey (`1`) or Mule (`2`).
    #[inline]
    pub const fn is_donkey_or_mule(&self) -> bool {
        matches!(self.horse_type, HorseType::Donkey | HorseType::Mule)
    }

    /// Returns `true` for Zombie (`3`) or Skeleton (`4`) horses.
    #[inline]
    pub const fn is_undead(&self) -> bool {
        matches!(self.horse_type, HorseType::Zombie | HorseType::Skeleton)
    }

    /// Numeric `EntityHorse` subtype ID (`0=Horse, 1=Donkey, 2=Mule, 3=Zombie, 4=Skeleton`).
    #[inline]
    pub const fn horse_type_id(&self) -> u8 {
        self.horse_type as u8
    }

    /// Numeric `EntityHorse` armor tier ID (`0=None, 1=Iron, 2=Gold, 3=Diamond`).
    #[inline]
    pub const fn armor_id(&self) -> u8 {
        self.armor as u8
    }

    /// Base horse coat color (`0..=6`: white, creamy, chestnut, brown, black, gray, dark_brown).
    #[inline]
    pub const fn coat_color(&self) -> u8 {
        (self.variant & 0xFF) as u8
    }

    /// Horse markings pattern (`0..=4`: none, white, white_field, white_dots, black_dots).
    #[inline]
    pub const fn markings(&self) -> u8 {
        ((self.variant >> 8) & 0xFF) as u8
    }
}

/// `EntityEnderman` (`mob_id::ENDERMAN`, indices `16`, `17`, `18`) metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EndermanMetadata {
    /// Carried block state/ID (`index 16`, `i16`).
    ///
    /// In vanilla 1.8.9 this stores `Block.getStateId(state) & 0xFFFF` (block ID in bits `0..12`,
    /// block metadata in bits `12..16`), while legacy/plugin servers may put plain block ID here
    /// and metadata in `carried_block_data` (`index 17`).
    pub carried_block_id: i16,
    /// Carried block metadata byte (`index 17`).
    pub carried_block_data: u8,
    /// Screaming/aggro state (`index 18 != 0`).
    pub screaming: bool,
}

impl EndermanMetadata {
    /// Returns `true` if the Enderman is carrying a non-air block.
    ///
    /// Uses unsigned 12-bit mask `((carried_block_id as u16) & 0x0FFF) != 0` because vanilla 1.8.9
    /// packs 4-bit block metadata into bits `12..16` (`Block.getStateId(state) & 0xFFFF`), making
    /// `carried_block_id` negative as a signed `i16` whenever block metadata is `8..=15`.
    #[inline]
    pub const fn is_carrying_block(&self) -> bool {
        ((self.carried_block_id as u16) & 0x0FFF) != 0
    }

    /// Extract the 12-bit numeric block ID from `carried_block_id`.
    #[inline]
    pub const fn block_id(&self) -> u16 {
        (self.carried_block_id as u16) & 0x0FFF
    }

    /// Extract the 4-bit block metadata (preferring the packed upper nibble of `index 16` when
    /// non-zero, falling back to `carried_block_data` from `index 17`).
    #[inline]
    pub const fn block_meta(&self) -> u8 {
        let packed = ((self.carried_block_id as u16) >> 12) & 0x0F;
        if packed != 0 {
            packed as u8
        } else {
            self.carried_block_data & 0x0F
        }
    }

    /// Unpack vanilla 1.8.9 `DataWatcher` index `16` (`Block.getStateId(state) & 0xFFFF`) into
    /// `(block_id, meta)`, returning `None` when carrying air (`id == 0`).
    #[inline]
    pub const fn carried_block_id_and_meta(&self) -> Option<(u16, u8)> {
        let raw = self.carried_block_id as u16;
        let id = raw & 0x0FFF;
        if id == 0 {
            None
        } else {
            let meta = ((raw >> 12) & 0x0F) as u8;
            Some((id, meta))
        }
    }
}

/// `EntityArmorStand` (`OBJECT_ID_ARMOR_STAND = 78`, indices `10..=16`) metadata.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmorStandMetadata {
    /// Small armor stand (`index 10 & 0x01`, scale `0.5`).
    pub is_small: bool,
    /// No gravity (`index 10 & 0x02`).
    pub no_gravity: bool,
    /// Show arms (`index 10 & 0x04`).
    pub has_arms: bool,
    /// Hide stone baseplate (`index 10 & 0x08`).
    pub no_baseplate: bool,
    /// Marker armor stand (`index 10 & 0x10`, zero-size hitbox).
    pub is_marker: bool,
    /// Head Euler rotation in degrees (`index 11`).
    pub head_rotation: [f32; 3],
    /// Body Euler rotation in degrees (`index 12`).
    pub body_rotation: [f32; 3],
    /// Left arm Euler rotation in degrees (`index 13`).
    pub left_arm_rotation: [f32; 3],
    /// Right arm Euler rotation in degrees (`index 14`).
    pub right_arm_rotation: [f32; 3],
    /// Left leg Euler rotation in degrees (`index 15`).
    pub left_leg_rotation: [f32; 3],
    /// Right leg Euler rotation in degrees (`index 16`).
    pub right_leg_rotation: [f32; 3],
}

impl Default for ArmorStandMetadata {
    /// Exact vanilla 1.8.9 `EntityArmorStand` default pose rotations.
    fn default() -> Self {
        Self {
            is_small: false,
            no_gravity: false,
            has_arms: false,
            no_baseplate: false,
            is_marker: false,
            head_rotation: [0.0, 0.0, 0.0],
            body_rotation: [0.0, 0.0, 0.0],
            left_arm_rotation: [-10.0, 0.0, -10.0],
            right_arm_rotation: [-15.0, 0.0, 10.0],
            left_leg_rotation: [-1.0, 0.0, -1.0],
            right_leg_rotation: [1.0, 0.0, 1.0],
        }
    }
}

impl ArmorStandMetadata {
    /// Apply `EntityArmorStand` flags byte (`index 10`).
    #[inline]
    pub fn apply_flags(&mut self, raw: i8) {
        let b = raw as u8;
        self.is_small = (b & 0x01) != 0;
        self.no_gravity = (b & 0x02) != 0;
        self.has_arms = (b & 0x04) != 0;
        self.no_baseplate = (b & 0x08) != 0;
        self.is_marker = (b & 0x10) != 0;
    }
}

/// `EntityZombie` / `EntityPigZombie` (`mob_id::ZOMBIE` / `mob_id::PIG_ZOMBIE`, indices `13`, `14`) metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ZombieMetadata {
    /// Zombie villager flag (`index 13 == 1`).
    pub is_villager: bool,
    /// Currently being cured with golden apple (`index 14 == 1`).
    pub is_converting: bool,
}

/// `EntitySkeleton` (`mob_id::SKELETON`, index `13`) metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SkeletonMetadata {
    /// Skeleton variant (`index 13`: `0` = normal skeleton, `1` = Wither Skeleton).
    pub skeleton_type: u8,
}

impl SkeletonMetadata {
    /// Returns `true` for a Wither Skeleton (`index 13 == 1`, hitbox `0.72 x 2.535`).
    #[inline]
    pub const fn is_wither(&self) -> bool {
        self.skeleton_type == 1
    }
}

/// `EntityGuardian` (`mob_id::GUARDIAN`, indices `16`, `17`) metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GuardianMetadata {
    /// Synced flag bitmask (`index 16`: `0x02` retracting spikes, `0x04` elder guardian).
    pub flags: i32,
    /// Targeted entity ID (`index 17`, `0` = none).
    pub targeted_entity_id: i32,
}

impl GuardianMetadata {
    /// Returns `true` if spikes are retracting / swimming (`index 16 & 0x02 != 0`).
    #[inline]
    pub const fn is_retracting_spikes(&self) -> bool {
        (self.flags & 0x02) != 0
    }

    /// Returns `true` for an Elder Guardian (`index 16 & 0x04 != 0`, hitbox `1.9975 x 1.9975`).
    #[inline]
    pub const fn is_elder(&self) -> bool {
        (self.flags & 0x04) != 0
    }
}

/// `EntityPlayer` (`EntityKind::Player`, indices `10`, `17`, `18`) metadata.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerMetadata {
    /// Skin layer visibility bitmask (`index 10`: cape, jacket, sleeves, pants, hat).
    pub skin_parts: u8,
    /// Golden absorption hearts (`index 17`).
    pub absorption_hearts: f32,
    /// Score value (`index 18`).
    pub score: i32,
}

impl Default for PlayerMetadata {
    fn default() -> Self {
        Self {
            // EntityPlayer.java:142: dataWatcher.addObject(10, Byte.valueOf((byte)0))
            skin_parts: 0,
            absorption_hearts: 0.0,
            score: 0,
        }
    }
}

/// `EntityPig` (`mob_id::PIG`, index `16`) metadata (`EntityPig.java:62`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PigMetadata {
    /// Saddled flag (`index 16 != 0`).
    pub saddled: bool,
}

/// `EntityOcelot` (`mob_id::OCELOT`, indices `16`, `17`, `18`) metadata (`EntityTameable` + `EntityOcelot.java:57`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OcelotMetadata {
    /// Sitting flag (`index 16 & 0x01`).
    pub sitting: bool,
    /// Tamed flag (`index 16 & 0x04`).
    pub tamed: bool,
    /// Owner UUID string (`index 17`).
    pub owner: Option<String>,
    /// Cat skin variant (`index 18`: `0` = ocelot, `1` = black/tuxedo, `2` = red/tabby, `3` = siamese).
    pub cat_type: u8,
}

/// `EntityRabbit` (`mob_id::RABBIT`, index `18`) metadata (`EntityRabbit.java:118`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RabbitMetadata {
    /// Rabbit skin type (`index 18`: `0..=5`, `99` = Killer Bunny).
    pub rabbit_type: u8,
}

/// `EntityBat` (`mob_id::BAT`, index `16`) metadata (`EntityBat.java:25`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BatMetadata {
    /// Upside-down hanging flag (`index 16 & 0x01 != 0`).
    pub hanging: bool,
}

/// `EntityBlaze` (`mob_id::BLAZE`, index `16`) metadata (`EntityBlaze.java:50`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlazeMetadata {
    /// On-fire / charging fireball flag (`index 16 & 0x01 != 0`).
    pub on_fire_attack: bool,
}

/// `EntityGhast` (`mob_id::GHAST`, index `16`) metadata (`EntityGhast.java:75`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GhastMetadata {
    /// Mouth-open shooting fireball state (`index 16 != 0`).
    pub attacking: bool,
}

/// `EntitySpider` / `EntityCaveSpider` (`mob_id::SPIDER` / `mob_id::CAVE_SPIDER`, index `16`) metadata (`EntitySpider.java:59`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpiderMetadata {
    /// Climbing wall flag (`index 16 & 0x01 != 0`).
    pub climbing: bool,
}

/// `EntityWitch` (`mob_id::WITCH`, index `21`) metadata (`EntityWitch.java:53`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WitchMetadata {
    /// Aggressive / drinking potion state (`index 21 == 1`).
    pub aggressive: bool,
}

/// `EntityIronGolem` (`mob_id::IRON_GOLEM`, index `16`) metadata (`EntityIronGolem.java:64`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IronGolemMetadata {
    /// Player-created flag (`index 16 & 0x01 != 0`).
    pub player_created: bool,
}

/// `EntityWither` (`mob_id::WITHER`, indices `17..=20`) metadata (`EntityWither.java:73-76`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WitherMetadata {
    /// Watched target entity IDs for `[center, left, right]` heads (`indices 17, 18, 19`).
    pub watched_targets: [i32; 3],
    /// Spawn invulnerability timer (`index 20`).
    pub invul_time: i32,
}

/// `EntityArrow` (`OBJECT_ID_ARROW = 60`, index `16`) metadata (`EntityArrow.java:102`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ArrowMetadata {
    /// Critical particle trail flag (`index 16 & 0x01 != 0`).
    pub critical: bool,
}

/// `EntityWitherSkull` (`OBJECT_ID_WITHER_SKULL = 66`, index `10`) metadata (`EntityWitherSkull.java:100`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WitherSkullMetadata {
    /// Blue/charged invulnerable skull (`index 10 == 1`, motion factor `0.73F`).
    pub invulnerable: bool,
}

/// `EntityBoat` (`OBJECT_ID_BOAT = 1`, indices `17..=19`) metadata (`EntityBoat.java:47-49`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoatMetadata {
    /// Ticks since last hit (`index 17`).
    pub time_since_hit: i32,
    /// Rocking forward direction (`index 18`, default `1`).
    pub forward_direction: i32,
    /// Accumulated damage taken (`index 19`).
    pub damage_taken: f32,
}

impl Default for BoatMetadata {
    fn default() -> Self {
        Self {
            time_since_hit: 0,
            forward_direction: 1,
            damage_taken: 0.0,
        }
    }
}

/// `EntityMinecart` (`OBJECT_ID_MINECART = 10`, indices `16..=22`) metadata (`EntityMinecart.java:90-95` + `EntityMinecartFurnace.java:38`).
#[derive(Debug, Clone, PartialEq)]
pub struct MinecartMetadata {
    /// Furnace minecart powered flag (`index 16 != 0`).
    pub furnace_powered: bool,
    /// Shaking power / time since hit (`index 17`).
    pub shaking_power: i32,
    /// Shaking direction (`index 18`, default `1`).
    pub shaking_direction: i32,
    /// Accumulated damage taken (`index 19`).
    pub damage_taken: f32,
    /// Custom display block packed state `id | (meta << 12)` (`index 20`).
    pub display_block_state: i32,
    /// Custom display block Y offset in 1/16 blocks (`index 21`, default `6`).
    pub display_block_offset: i32,
    /// Whether custom display block is rendered (`index 22 != 0`).
    pub show_display_block: bool,
    /// `EntityMinecartCommandBlock` command string (`index 23`).
    pub command: String,
    /// `EntityMinecartCommandBlock` last output JSON (`index 24`).
    pub last_output: String,
}

impl Default for MinecartMetadata {
    fn default() -> Self {
        Self {
            furnace_powered: false,
            shaking_power: 0,
            shaking_direction: 1,
            damage_taken: 0.0,
            display_block_state: 0,
            display_block_offset: 6,
            show_display_block: false,
            command: String::new(),
            last_output: String::new(),
        }
    }
}

/// Entity-class-specific `DataWatcher` payload stored inside [`EntityExtendedState`].
#[derive(Debug, Clone, PartialEq, Default)]
pub enum MobMetadata {
    #[default]
    None,
    Sheep(SheepMetadata),
    Creeper(CreeperMetadata),
    Slime(SlimeMetadata),
    Villager(VillagerMetadata),
    Wolf(WolfMetadata),
    Horse(HorseMetadata),
    Enderman(EndermanMetadata),
    ArmorStand(ArmorStandMetadata),
    Zombie(ZombieMetadata),
    Skeleton(SkeletonMetadata),
    Guardian(GuardianMetadata),
    Player(PlayerMetadata),
    Pig(PigMetadata),
    Ocelot(OcelotMetadata),
    Rabbit(RabbitMetadata),
    Bat(BatMetadata),
    Blaze(BlazeMetadata),
    Ghast(GhastMetadata),
    Spider(SpiderMetadata),
    Witch(WitchMetadata),
    IronGolem(IronGolemMetadata),
    Wither(WitherMetadata),
    Arrow(ArrowMetadata),
    WitherSkull(WitherSkullMetadata),
    Boat(BoatMetadata),
    Minecart(MinecartMetadata),
}

impl MobMetadata {
    /// Construct the vanilla default `MobMetadata` variant for an [`EntityKind`].
    pub fn for_kind(kind: &EntityKind) -> Self {
        match kind {
            EntityKind::Player { .. } => Self::Player(PlayerMetadata::default()),
            EntityKind::Mob(mob_id::SHEEP) => Self::Sheep(SheepMetadata::default()),
            EntityKind::Mob(mob_id::CREEPER) => Self::Creeper(CreeperMetadata::default()),
            EntityKind::Mob(mob_id::SLIME | mob_id::MAGMA_CUBE) => {
                Self::Slime(SlimeMetadata::default())
            }
            EntityKind::Mob(mob_id::VILLAGER) => Self::Villager(VillagerMetadata::default()),
            EntityKind::Mob(mob_id::WOLF) => Self::Wolf(WolfMetadata::default()),
            EntityKind::Mob(mob_id::HORSE) => Self::Horse(HorseMetadata::default()),
            EntityKind::Mob(mob_id::ENDERMAN) => Self::Enderman(EndermanMetadata::default()),
            EntityKind::Mob(mob_id::ZOMBIE | mob_id::PIG_ZOMBIE) => {
                Self::Zombie(ZombieMetadata::default())
            }
            EntityKind::Mob(mob_id::SKELETON) => Self::Skeleton(SkeletonMetadata::default()),
            EntityKind::Mob(mob_id::GUARDIAN) => Self::Guardian(GuardianMetadata::default()),
            EntityKind::Mob(mob_id::PIG) => Self::Pig(PigMetadata::default()),
            EntityKind::Mob(mob_id::OCELOT) => Self::Ocelot(OcelotMetadata::default()),
            EntityKind::Mob(mob_id::RABBIT) => Self::Rabbit(RabbitMetadata::default()),
            EntityKind::Mob(mob_id::BAT) => Self::Bat(BatMetadata::default()),
            EntityKind::Mob(mob_id::BLAZE) => Self::Blaze(BlazeMetadata::default()),
            EntityKind::Mob(mob_id::GHAST) => Self::Ghast(GhastMetadata::default()),
            EntityKind::Mob(mob_id::SPIDER | mob_id::CAVE_SPIDER) => {
                Self::Spider(SpiderMetadata::default())
            }
            EntityKind::Mob(mob_id::WITCH) => Self::Witch(WitchMetadata::default()),
            EntityKind::Mob(mob_id::IRON_GOLEM) => Self::IronGolem(IronGolemMetadata::default()),
            EntityKind::Mob(mob_id::WITHER) => Self::Wither(WitherMetadata::default()),
            EntityKind::Object(OBJECT_ID_ARMOR_STAND) | EntityKind::Mob(mob_id::ARMOR_STAND) => {
                Self::ArmorStand(ArmorStandMetadata::default())
            }
            EntityKind::Object(OBJECT_ID_ARROW) => Self::Arrow(ArrowMetadata::default()),
            EntityKind::Object(OBJECT_ID_WITHER_SKULL) => {
                Self::WitherSkull(WitherSkullMetadata::default())
            }
            EntityKind::Object(OBJECT_ID_BOAT) => Self::Boat(BoatMetadata::default()),
            EntityKind::Object(OBJECT_ID_MINECART) => Self::Minecart(MinecartMetadata::default()),
            _ => Self::None,
        }
    }
}
