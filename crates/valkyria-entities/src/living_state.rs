//! Client-side entity state and animation for protocol 47.
mod accessors;
mod decode;
mod equipment;
mod metadata;
mod status;
#[cfg(test)]
mod tests;
mod tracking;

pub use equipment::EntityEquipment;
pub use metadata::*;
pub use status::{EntityStatusEvent, RidingTracker};
pub use tracking::{DroppedItemFast, ExtendedEntityMap};

use crate::FastIntMap;
use crate::entity::{EntityKind, default_dimensions, wrap_angle_delta_f32};
use valkyria_core::JavaLcg;
use valkyria_nbt::{ItemStack, item::stack_has_glint};

/// Inline per-entity revision stamp ignored by structural `PartialEq` so cache invalidation
/// stays strictly per-entity without altering value-equality semantics in tests.
#[derive(Debug, Clone, Copy, Default)]
#[repr(transparent)]
pub(crate) struct EntityRev(pub(crate) u32);

impl PartialEq for EntityRev {
    #[inline]
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for EntityRev {}

/// Complete client-side Minecraft 1.8.9 `DataWatcher` & living status state for one entity.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityExtendedState {
    /// Entity kind used to disambiguate polymorphic `DataWatcher` indices `10..=22`.
    pub kind: Option<EntityKind>,
    pub(crate) rev: EntityRev,

    // Base Entity flags (DataWatcher index 0)
    /// Bit `0x01`: entity is burning / on fire.
    pub on_fire: bool,
    /// Bit `0x02`: entity is sneaking / crouched.
    pub sneaking: bool,
    /// Bit `0x08`: entity is sprinting.
    pub sprinting: bool,
    /// Bit `0x10`: entity is eating, drinking, drawing a bow, or blocking with a sword.
    pub using_item: bool,
    /// Bit `0x20`: entity is invisible.
    pub invisible: bool,

    // Base Entity properties (indices 1..=4)
    /// Remaining air supply ticks (`index 1`, default `300`).
    pub air_ticks: i16,
    /// Custom display name tag (`index 2`; `None` when empty).
    pub custom_name: Option<String>,
    /// Whether the custom name tag always renders (`index 3 != 0`).
    pub always_show_name_tag: bool,
    /// Whether entity sounds are muted (`index 4 != 0`).
    pub silent: bool,

    // EntityLivingBase properties (indices 6..=9)
    /// Current health (`index 6`, `Float`).
    pub health: f32,
    /// Whether an explicit health value (`index 6`) has been received from the server.
    pub health_received: bool,
    /// Active potion swirl particle RGB color (`index 7`, `0x00RRGGBB`; `0` = none).
    pub potion_effect_color: u32,
    /// Whether active potion particles are ambient/translucent (`index 8 != 0`, e.g. beacon).
    pub ambient_potion: bool,
    /// Number of arrows visibly stuck in the entity model (`index 9`).
    pub stuck_arrow_count: u8,
    /// `EntityLiving` AI disabled flag (`index 15 != 0`, `EntityLiving.java:123`).
    pub no_ai: bool,

    // Ageable / baby flag (index 12)
    /// Raw byte from `DataWatcher` index `12` (`< 0` for `EntityAgeable` babies, `1` for baby zombies).
    pub age_raw: i8,
    /// `true` if this entity is a baby (effective render scale `0.5`).
    pub is_baby: bool,

    // Dropped Item (`EntityItem`, index 10)
    /// Item stack carried by a dropped item entity (`EntityKind::Item`, index `10`).
    pub dropped_item: Option<ItemStack>,
    /// Pre-decoded enchantment glint flag for `dropped_item` (zero NBT lookup on 1,750+ item loops!).
    pub dropped_item_glint: bool,

    // Non-living object DataWatcher fields using indices 8..=9
    /// Displayed item stack inside an `EntityItemFrame` (`Object(71)`, index `8`, Type 5).
    pub item_frame_item: Option<ItemStack>,
    /// Pre-decoded enchantment glint flag for `item_frame_item`.
    pub item_frame_glint: bool,
    /// Item rotation step `0..=7` inside an `EntityItemFrame` (`Object(71)`, index `9`, Type 0).
    pub item_frame_rotation: u8,
    /// Health integer of an `EntityEnderCrystal` (`Object(51)`, index `8`, Type 2, default `5`).
    pub ender_crystal_health: i32,
    /// Firework rocket `ItemStack` payload (`EntityFireworkRocket`, `Object(76)`, index `8`, Type 5).
    pub firework_item: Option<ItemStack>,

    // Mob / ArmorStand / Player specific DataWatcher fields
    pub mob_data: MobMetadata,

    // Status / animation timers driven by S19PacketEntityStatus
    /// Most recent `S19PacketEntityStatus` event received for this entity.
    pub last_status: Option<EntityStatusEvent>,
    /// Remaining ticks of red hurt flash (`10 -> 0`).
    pub hurt_ticks: u8,
    /// `true` once `EntityStatusEvent::Death` (`3`) has been received.
    pub dead: bool,
    /// Death animation tick counter (`0 -> 20`).
    pub death_ticks: u8,

    // Smooth client-side EntityHorse animation timers (EntityHorse.java:898-938)
    /// Current grass-eating head lean (`0.0..=1.0`, `EntityHorse.headLean`).
    pub horse_head_lean: f32,
    /// Previous-tick grass-eating head lean (`EntityHorse.prevHeadLean`).
    pub horse_prev_head_lean: f32,
    /// Current rearing amount (`0.0..=1.0`, `EntityHorse.rearingAmount`).
    pub horse_rearing_amount: f32,
    /// Previous-tick rearing amount (`EntityHorse.prevRearingAmount`).
    pub horse_prev_rearing_amount: f32,
    /// Current mouth openness (`0.0..=1.0`, `EntityHorse.mouthOpenness`).
    pub horse_mouth_openness: f32,
    /// Previous-tick mouth openness (`EntityHorse.prevMouthOpenness`).
    pub horse_prev_mouth_openness: f32,
    /// Horse tail swish countdown (`0..=8`, `EntityHorse.field_110278_bp`).
    pub horse_tail_counter: u8,
    /// Deterministic per-entity Java LCG state for `EntityHorse` `1/200` tail swish triggers.
    horse_rng: JavaLcg,

    // Smooth client-side EntityWolf animation timers (EntityWolf.java:182-243)
    pub wolf_head_rotation_course: f32,
    pub wolf_prev_head_rotation_course: f32,
    pub wolf_is_wet: bool,
    pub wolf_is_shaking: bool,
    pub wolf_time_shaking: f32,
    pub wolf_prev_time_shaking: f32,
    wolf_wet_managed: bool,

    // Client-side Slime / MagmaCube squishFactor (EntitySlime.java:98-131)
    pub slime_squish_amount: f32,
    pub slime_squish_factor: f32,
    pub slime_prev_squish_factor: f32,
    pub slime_was_on_ground: bool,

    // Client-side S19 EntityStatus animation timers (1.8.9)
    /// `EntityRabbit.field_175540_bm` (`0..=10`) & `field_175535_bn` (`10`) on S19 opcode `1`.
    pub rabbit_jump_ticks: u8,
    pub rabbit_jump_duration: u8,
    /// `EntitySheep.sheepTimer` (`40 -> 0`) on S19 opcode `10` (grass-eating head dip).
    pub sheep_eat_timer: u8,
    /// `EntityMinecartTNT.minecartTNTFuse` (`-1` idle, `80 -> 0` ignited) on S19 opcode `10`.
    pub minecart_tnt_fuse: i16,
    /// `EntitySquid.squidRotation` / `prevSquidRotation` reset to `0.0` on S19 opcode `19`.
    pub squid_rotation: f32,
    pub prev_squid_rotation: f32,
    /// `EntitySquid` full client-side orientation & tentacle timers (`EntitySquid.java:14-35, 93-171`).
    pub squid_pitch: f32,
    pub prev_squid_pitch: f32,
    pub squid_yaw: f32,
    pub prev_squid_yaw: f32,
    pub squid_tentacle_angle: f32,
    pub prev_squid_tentacle_angle: f32,
    pub squid_rotation_velocity: f32,
    pub squid_field_70871_bb: f32,
    pub squid_initialized: bool,
    /// `EntityChicken` airborne wing-flap timers (`EntityChicken.java:25-29, 60-75`).
    pub chicken_wing_rotation: f32,
    pub chicken_prev_wing_rotation: f32,
    pub chicken_dest_pos: f32,
    pub chicken_prev_dest_pos: f32,
    pub chicken_wing_rot_delta: f32,
    /// `EntityGuardian` tail, spikes, and laser charge timers (`EntityGuardian.java:40-47, 177-187, 239-335`).
    pub guardian_tail_anim: f32,
    pub guardian_prev_tail_anim: f32,
    pub guardian_tail_speed: f32,
    pub guardian_spikes_anim: f32,
    pub guardian_prev_spikes_anim: f32,
    pub guardian_attack_time: i32,
    pub guardian_last_target_id: i32,
    pub guardian_initialized: bool,
    guardian_rng: JavaLcg,
    /// `EntityIronGolem.attackTimer` (`10 -> 0`) on S19 opcode `4`.
    pub iron_golem_attack_timer: u8,
    /// `EntityIronGolem.holdRoseTick` (`400 -> 0`) on S19 opcode `11`.
    pub iron_golem_rose_timer: u16,
}

impl Default for EntityExtendedState {
    fn default() -> Self {
        Self {
            kind: None,
            rev: EntityRev(0),
            on_fire: false,
            sneaking: false,
            sprinting: false,
            using_item: false,
            invisible: false,
            air_ticks: DEFAULT_AIR_TICKS,
            custom_name: None,
            always_show_name_tag: false,
            silent: false,
            health: DEFAULT_HEALTH,
            health_received: false,
            potion_effect_color: 0,
            ambient_potion: false,
            stuck_arrow_count: 0,
            no_ai: false,
            age_raw: 0,
            is_baby: false,
            dropped_item: None,
            dropped_item_glint: false,
            item_frame_item: None,
            item_frame_glint: false,
            item_frame_rotation: 0,
            ender_crystal_health: DEFAULT_ENDER_CRYSTAL_HEALTH,
            firework_item: None,
            mob_data: MobMetadata::None,
            last_status: None,
            hurt_ticks: 0,
            dead: false,
            death_ticks: 0,
            horse_head_lean: 0.0,
            horse_prev_head_lean: 0.0,
            horse_rearing_amount: 0.0,
            horse_prev_rearing_amount: 0.0,
            horse_mouth_openness: 0.0,
            horse_prev_mouth_openness: 0.0,
            horse_tail_counter: 0,
            horse_rng: JavaLcg::new(1),
            wolf_head_rotation_course: 0.0,
            wolf_prev_head_rotation_course: 0.0,
            wolf_is_wet: false,
            wolf_is_shaking: false,
            wolf_time_shaking: 0.0,
            wolf_prev_time_shaking: 0.0,
            wolf_wet_managed: false,
            slime_squish_amount: 0.0,
            slime_squish_factor: 0.0,
            slime_prev_squish_factor: 0.0,
            slime_was_on_ground: false,
            rabbit_jump_ticks: 0,
            rabbit_jump_duration: 0,
            sheep_eat_timer: 0,
            minecart_tnt_fuse: -1,
            squid_rotation: 0.0,
            prev_squid_rotation: 0.0,
            squid_pitch: 0.0,
            prev_squid_pitch: 0.0,
            squid_yaw: 0.0,
            prev_squid_yaw: 0.0,
            squid_tentacle_angle: 0.0,
            prev_squid_tentacle_angle: 0.0,
            squid_rotation_velocity: 0.0,
            squid_field_70871_bb: 0.0,
            squid_initialized: false,
            chicken_wing_rotation: 0.0,
            chicken_prev_wing_rotation: 0.0,
            chicken_dest_pos: 0.0,
            chicken_prev_dest_pos: 0.0,
            chicken_wing_rot_delta: 1.0,
            guardian_tail_anim: 0.0,
            guardian_prev_tail_anim: 0.0,
            guardian_tail_speed: 0.0,
            guardian_spikes_anim: 0.0,
            guardian_prev_spikes_anim: 0.0,
            guardian_attack_time: 0,
            guardian_last_target_id: 0,
            guardian_initialized: false,
            guardian_rng: JavaLcg::new(1),
            iron_golem_attack_timer: 0,
            iron_golem_rose_timer: 0,
        }
    }
}

impl EntityExtendedState {
    /// Per-entity monotonic metadata revision stamped by [`ExtendedEntityMap`] on every
    /// spawn, `S1C` metadata update, status update, or mutable borrow (`0` when unset).
    #[inline]
    pub fn rev(&self) -> u32 {
        self.rev.0
    }

    /// Create a new extended state initialized with vanilla defaults for `kind`.
    pub fn for_kind(kind: EntityKind) -> Self {
        let mob_data = MobMetadata::for_kind(&kind);
        Self {
            kind: Some(kind),
            mob_data,
            ..Self::default()
        }
    }

    /// Set or update the entity's [`EntityKind`], initializing its default [`MobMetadata`] variant
    /// if the kind changed.
    pub fn set_kind(&mut self, kind: EntityKind) {
        if self.kind.as_ref() != Some(&kind) {
            self.mob_data = MobMetadata::for_kind(&kind);
            self.kind = Some(kind);
        }
    }

    /// Apply a decoded `S19PacketEntityStatus` event to this entity's timers/flags.
    pub fn apply_status_event(&mut self, event: EntityStatusEvent) {
        self.last_status = Some(event);
        match event {
            EntityStatusEvent::RabbitJump => {
                // Vanilla `EntityRabbit.handleStatusUpdate(1)` (`EntityRabbit.java:382-385`)
                self.rabbit_jump_duration = 10;
                self.rabbit_jump_ticks = 0;
            }
            EntityStatusEvent::Hurt => {
                self.hurt_ticks = HURT_FLASH_TICKS;
            }
            EntityStatusEvent::Death => {
                self.dead = true;
                self.health = 0.0;
                self.health_received = true;
            }
            EntityStatusEvent::IronGolemAttack => {
                // Vanilla `EntityIronGolem.handleStatusUpdate(4)` (`EntityIronGolem.java:174-176`)
                self.iron_golem_attack_timer = 10;
            }
            EntityStatusEvent::WolfShakeWater => {
                // Vanilla `EntityWolf.handleStatusUpdate(8)` (`EntityWolf.java:365-368`)
                self.wolf_is_shaking = true;
                self.wolf_time_shaking = 0.0;
                self.wolf_prev_time_shaking = 0.0;
            }
            EntityStatusEvent::ItemUseFinished => {
                // Vanilla `EntityPlayer.handleStatusUpdate(9)` (`EntityPlayer.java:381-382`)
                self.using_item = false;
            }
            EntityStatusEvent::SheepEatGrass => {
                // Vanilla `EntityMinecartTNT.handleStatusUpdate(10)` (`EntityMinecartTNT.java:112-120`)
                // and `EntitySheep.handleStatusUpdate(10)` (`EntitySheep.java:120-121`).
                if matches!(self.kind, Some(EntityKind::Object(OBJECT_ID_MINECART))) {
                    self.minecart_tnt_fuse = 80;
                } else {
                    self.sheep_eat_timer = 40;
                }
            }
            EntityStatusEvent::IronGolemRose => {
                // Vanilla `EntityIronGolem.handleStatusUpdate(11)` (`EntityIronGolem.java:177-178`)
                self.iron_golem_rose_timer = 400;
            }
            EntityStatusEvent::SquidResetRotation => {
                // Vanilla `EntitySquid.handleStatusUpdate(19)` (`EntitySquid.java:166-167`)
                self.squid_rotation = 0.0;
            }
            EntityStatusEvent::TameFailSmoke
            | EntityStatusEvent::TameSuccessHearts
            | EntityStatusEvent::VillagerHearts
            | EntityStatusEvent::VillagerAngry
            | EntityStatusEvent::VillagerHappy
            | EntityStatusEvent::WitchMagic
            | EntityStatusEvent::ZombieCure
            | EntityStatusEvent::FireworkExplode
            | EntityStatusEvent::BreedHearts
            | EntityStatusEvent::ExplosionSmoke
            | EntityStatusEvent::GuardianAttackSound
            | EntityStatusEvent::ReducedDebugOn
            | EntityStatusEvent::ReducedDebugOff
            | EntityStatusEvent::OpLevel(_)
            | EntityStatusEvent::Unknown(_) => {}
        }
    }

    /// Advance one 20 Hz client tick for status timers (`hurt_ticks`, `death_ticks`) and
    /// smooth client-side `EntityHorse` animation ramps (`EntityHorse.java:898-938`).
    pub fn tick(&mut self) {
        if self.hurt_ticks > 0 {
            self.hurt_ticks -= 1;
        }
        // Exact vanilla 1.8.9: Ender Dragon death animation lasts 200 ticks (`EntityDragon.deathTicks`),
        // whereas standard living mobs last `DEATH_ANIM_TICKS` (20 ticks).
        let max_death_ticks = if matches!(self.kind, Some(EntityKind::Mob(mob_id::ENDER_DRAGON))) {
            200u8
        } else {
            DEATH_ANIM_TICKS
        };
        if self.dead && self.death_ticks < max_death_ticks {
            self.death_ticks += 1;
        }
        if let MobMetadata::Horse(h) = &self.mob_data {
            let eating = h.is_eating();
            let rearing = h.is_rearing();
            let mouth_open = h.is_mouth_open();

            self.horse_prev_head_lean = self.horse_head_lean;
            if eating {
                self.horse_head_lean =
                    (self.horse_head_lean + (1.0 - self.horse_head_lean) * 0.4 + 0.05).min(1.0);
            } else {
                self.horse_head_lean =
                    (self.horse_head_lean + (0.0 - self.horse_head_lean) * 0.4 - 0.05).max(0.0);
            }

            self.horse_prev_rearing_amount = self.horse_rearing_amount;
            if rearing {
                self.horse_prev_head_lean = 0.0;
                self.horse_head_lean = 0.0;
                self.horse_rearing_amount = (self.horse_rearing_amount
                    + (1.0 - self.horse_rearing_amount) * 0.4
                    + 0.05)
                    .min(1.0);
            } else {
                let r = self.horse_rearing_amount;
                self.horse_rearing_amount =
                    (r + (0.8 * r * r * r - r) * 0.6 - 0.05).max(0.0);
            }

            self.horse_prev_mouth_openness = self.horse_mouth_openness;
            if mouth_open {
                self.horse_mouth_openness = (self.horse_mouth_openness
                    + (1.0 - self.horse_mouth_openness) * 0.7
                    + 0.05)
                    .min(1.0);
            } else {
                self.horse_mouth_openness = (self.horse_mouth_openness
                    + (0.0 - self.horse_mouth_openness) * 0.7
                    - 0.05)
                    .max(0.0);
            }
            if self.horse_tail_counter > 0 {
                self.horse_tail_counter = if self.horse_tail_counter >= 8 {
                    0
                } else {
                    self.horse_tail_counter + 1
                };
            } else if self.horse_rng.next_int(200) == 0 {
                // Exact `EntityHorse.onLivingUpdate()` (`EntityHorse.java:834-837`):
                // 1/200 chance per tick to start an 8-tick tail swish.
                self.horse_tail_counter = 1;
            }
        }
        if let MobMetadata::Wolf(w) = &self.mob_data {
            self.wolf_prev_head_rotation_course = self.wolf_head_rotation_course;
            let target = if w.begging { 1.0 } else { 0.0 };
            self.wolf_head_rotation_course += (target - self.wolf_head_rotation_course) * 0.4;
            if !self.wolf_wet_managed && self.wolf_is_shaking {
                self.wolf_prev_time_shaking = self.wolf_time_shaking;
                self.wolf_time_shaking += 0.05;
                if self.wolf_prev_time_shaking >= 2.0 {
                    self.wolf_is_wet = false;
                    self.wolf_is_shaking = false;
                    self.wolf_prev_time_shaking = 0.0;
                    self.wolf_time_shaking = 0.0;
                }
            }
        }
        // Vanilla `EntityBoat.onUpdate` & `EntityMinecart.onUpdate`: decrement hit-rocking timers & damage.
        match &mut self.mob_data {
            MobMetadata::Boat(b) => {
                if b.time_since_hit > 0 {
                    b.time_since_hit -= 1;
                }
                if b.damage_taken > 0.0 {
                    b.damage_taken = (b.damage_taken - 1.0).max(0.0);
                }
            }
            MobMetadata::Minecart(m) => {
                if m.shaking_power > 0 {
                    m.shaking_power -= 1;
                }
                if m.damage_taken > 0.0 {
                    m.damage_taken = (m.damage_taken - 1.0).max(0.0);
                }
            }
            _ => {}
        }
        // Vanilla S19 animation timers:
        // `EntityRabbit.onLivingUpdate` (`EntityRabbit.java:204-213`)
        if self.rabbit_jump_ticks != self.rabbit_jump_duration {
            self.rabbit_jump_ticks = self.rabbit_jump_ticks.saturating_add(1);
        } else if self.rabbit_jump_duration != 0 {
            self.rabbit_jump_ticks = 0;
            self.rabbit_jump_duration = 0;
        }
        // `EntitySheep.onLivingUpdate` (`EntitySheep.java:76-78`)
        if self.sheep_eat_timer > 0 {
            self.sheep_eat_timer -= 1;
        }
        // `EntityMinecartTNT.onUpdate` (`EntityMinecartTNT.java:42-46`)
        if self.minecart_tnt_fuse > 0 {
            self.minecart_tnt_fuse -= 1;
        }
        // `EntitySquid.onLivingUpdate` (`EntitySquid.java:97-103`):
        // Keep fallback rotation step only when `tick_squid_client` has not taken ownership.
        if matches!(self.kind, Some(EntityKind::Mob(mob_id::SQUID))) && !self.squid_initialized {
            self.prev_squid_rotation = self.squid_rotation;
            self.squid_rotation = (self.squid_rotation + 0.2).min(std::f32::consts::TAU);
        }
        // `EntityIronGolem.onLivingUpdate` (`EntityIronGolem.java:104-112`)
        if self.iron_golem_attack_timer > 0 {
            self.iron_golem_attack_timer -= 1;
        }
        if self.iron_golem_rose_timer > 0 {
            self.iron_golem_rose_timer -= 1;
        }
    }

    /// `EntitySheep.getHeadRotationPointY` & `getHeadRotationAngleX` (`EntitySheep.java:127-144`).
    /// Returns `Some((head_y_drop_frac, head_pitch_rad))` while eating grass (`sheep_eat_timer > 0`).
    #[inline]
    pub fn sheep_eat_head_pose(&self, partial_ticks: f32) -> Option<(f32, f32)> {
        if self.sheep_eat_timer == 0 {
            return None;
        }
        let t = self.sheep_eat_timer as f32;
        let y_drop = if (4..=36).contains(&self.sheep_eat_timer) {
            1.0
        } else if self.sheep_eat_timer < 4 {
            (t - partial_ticks) / 4.0
        } else {
            -(t - 40.0 - partial_ticks) / 4.0
        };
        let pitch_rad = if self.sheep_eat_timer > 4 && self.sheep_eat_timer <= 36 {
            let f = (t - 4.0 - partial_ticks) / 32.0;
            0.628_318_55 + 0.219_911_49 * (f * 28.7).sin()
        } else {
            0.628_318_55
        };
        Some((y_drop.clamp(0.0, 1.0), pitch_rad))
    }

    /// `EntityRabbit.func_175521_o(partialTicks)` (`0.0..=1.0` jump arc completion).
    #[inline]
    pub fn rabbit_jump_completion(&self, partial_ticks: f32) -> f32 {
        if self.rabbit_jump_duration == 0 {
            0.0
        } else {
            ((self.rabbit_jump_ticks as f32 + partial_ticks) / self.rabbit_jump_duration as f32)
                .clamp(0.0, 1.0)
        }
    }

    /// `EntitySquid.onLivingUpdate()` client-side animation & orientation tick
    /// (`EntitySquid.java:14-35, 93-171`), returning the updated `render_yaw_offset` in degrees.
    pub fn tick_squid_client(
        &mut self,
        entity_id: i32,
        in_water: bool,
        mx: f64,
        my: f64,
        mz: f64,
        cur_render_yaw: f32,
    ) -> f32 {
        if !self.squid_initialized {
            let mut rng = JavaLcg::new(1i64 + i64::from(entity_id));
            self.squid_rotation_velocity = 1.0 / (rng.next_float() + 1.0) * 0.2;
            self.squid_initialized = true;
        }

        self.prev_squid_pitch = self.squid_pitch;
        self.prev_squid_yaw = self.squid_yaw;
        self.prev_squid_rotation = self.squid_rotation;
        self.prev_squid_tentacle_angle = self.squid_tentacle_angle;

        self.squid_rotation += self.squid_rotation_velocity;
        if self.squid_rotation > std::f32::consts::TAU {
            self.squid_rotation = std::f32::consts::TAU;
        }

        let mut new_render_yaw = cur_render_yaw;
        if in_water {
            if self.squid_rotation < std::f32::consts::PI {
                let f = self.squid_rotation / std::f32::consts::PI;
                self.squid_tentacle_angle =
                    (f * f * std::f32::consts::PI).sin() * std::f32::consts::PI * 0.25;
                if f > 0.75 {
                    self.squid_field_70871_bb = 1.0;
                } else {
                    self.squid_field_70871_bb *= 0.8;
                }
            } else {
                self.squid_tentacle_angle = 0.0;
                self.squid_field_70871_bb *= 0.99;
            }

            let has_horiz = mx.abs() > 1e-6 || mz.abs() > 1e-6;
            let has_vel = has_horiz || my.abs() > 1e-6;
            if has_vel {
                if has_horiz {
                    let target_yaw =
                        -((mx.atan2(mz) as f32) * 180.0 / std::f32::consts::PI);
                    new_render_yaw =
                        cur_render_yaw + wrap_angle_delta_f32(target_yaw - cur_render_yaw) * 0.1;
                }
                let horiz = (mx * mx + mz * mz).sqrt();
                let target_pitch =
                    -((horiz.atan2(my) as f32) * 180.0 / std::f32::consts::PI);
                self.squid_pitch += (target_pitch - self.squid_pitch) * 0.1;
            } else {
                self.squid_pitch += (0.0 - self.squid_pitch) * 0.1;
            }

            self.squid_yaw += std::f32::consts::PI * self.squid_field_70871_bb * 1.5;
        } else {
            self.squid_tentacle_angle =
                self.squid_rotation.sin().abs() * std::f32::consts::PI * 0.25;
            self.squid_pitch += (-90.0 - self.squid_pitch) * 0.02;
        }

        new_render_yaw
    }

    /// Render-interpolated `EntitySquid.squidPitch` in degrees (`RenderSquid.java:20`).
    #[inline]
    pub fn squid_pitch_deg(&self, partial_ticks: f32) -> f32 {
        self.prev_squid_pitch + (self.squid_pitch - self.prev_squid_pitch) * partial_ticks
    }

    /// Render-interpolated `EntitySquid.squidYaw` in degrees (`RenderSquid.java:21`).
    #[inline]
    pub fn squid_yaw_deg(&self, partial_ticks: f32) -> f32 {
        self.prev_squid_yaw + (self.squid_yaw - self.prev_squid_yaw) * partial_ticks
    }

    /// `EntitySquid.onLivingUpdate` / `RenderSquid.handleRotationFloat`
    /// interpolated tentacle spread angle in radians.
    #[inline]
    pub fn squid_tentacle_angle(&self, partial_ticks: f32) -> f32 {
        if self.squid_initialized {
            self.prev_squid_tentacle_angle
                + (self.squid_tentacle_angle - self.prev_squid_tentacle_angle) * partial_ticks
        } else {
            let rot = self.prev_squid_rotation
                + (self.squid_rotation - self.prev_squid_rotation) * partial_ticks;
            if rot < std::f32::consts::PI {
                let f = rot / std::f32::consts::PI;
                (f * f * std::f32::consts::PI).sin() * std::f32::consts::PI * 0.25
            } else {
                0.0
            }
        }
    }

    /// Advance vanilla 1.8.9 `EntityChicken.onLivingUpdate()` airborne wing-flap timers
    /// (`EntityChicken.java:60-75`).
    pub fn tick_chicken_wings(&mut self, on_ground: bool) {
        self.chicken_prev_wing_rotation = self.chicken_wing_rotation;
        self.chicken_prev_dest_pos = self.chicken_dest_pos;
        let delta = if on_ground { -1.0_f64 } else { 4.0_f64 } * 0.3_f64;
        self.chicken_dest_pos = (((self.chicken_dest_pos as f64) + delta) as f32).clamp(0.0, 1.0);
        if !on_ground && self.chicken_wing_rot_delta < 1.0 {
            self.chicken_wing_rot_delta = 1.0;
        }
        self.chicken_wing_rot_delta = ((self.chicken_wing_rot_delta as f64) * 0.9) as f32;
        self.chicken_wing_rotation += self.chicken_wing_rot_delta * 2.0;
    }

    /// Render-interpolated `RenderChicken.handleRotationFloat()` wing flap angle in radians
    /// (`RenderChicken.java:19-23`).
    #[inline]
    pub fn chicken_wing_flap(&self, partial_ticks: f32) -> f32 {
        let wing_rot = self.chicken_prev_wing_rotation
            + (self.chicken_wing_rotation - self.chicken_prev_wing_rotation) * partial_ticks;
        let dest = self.chicken_prev_dest_pos
            + (self.chicken_dest_pos - self.chicken_prev_dest_pos) * partial_ticks;
        (wing_rot.sin() + 1.0) * dest
    }

    /// Advance vanilla 1.8.9 `EntityGuardian.onLivingUpdate()` client-side tail, spike, and
    /// beam charge animation timers (`EntityGuardian.java:40-47, 177-187, 239-335`).
    ///
    /// Returns `true` when the dry-land `"mob.guardian.flop"` sound should play.
    pub fn tick_guardian_client(
        &mut self,
        entity_id: i32,
        in_water: bool,
        on_ground: bool,
    ) -> bool {
        if !self.guardian_initialized {
            self.guardian_rng = JavaLcg::new(1i64 + i64::from(entity_id));
            let init_tail = self.guardian_rng.next_float();
            self.guardian_tail_anim = init_tail;
            self.guardian_prev_tail_anim = init_tail;
            self.guardian_initialized = true;
        }

        let (is_retracting_spikes, is_elder, target_id) = match &self.mob_data {
            MobMetadata::Guardian(g) => (
                g.is_retracting_spikes(),
                g.is_elder(),
                g.targeted_entity_id,
            ),
            _ => (false, false, 0),
        };

        self.guardian_prev_tail_anim = self.guardian_tail_anim;
        let flop_sound = if !in_water {
            self.guardian_tail_speed = 2.0;
            on_ground && !self.silent
        } else {
            if is_retracting_spikes {
                if self.guardian_tail_speed < 0.5 {
                    self.guardian_tail_speed = 4.0;
                } else {
                    self.guardian_tail_speed += (0.5 - self.guardian_tail_speed) * 0.1;
                }
            } else {
                self.guardian_tail_speed += (0.125 - self.guardian_tail_speed) * 0.2;
            }
            false
        };
        self.guardian_tail_anim += self.guardian_tail_speed;

        self.guardian_prev_spikes_anim = self.guardian_spikes_anim;
        if !in_water {
            self.guardian_spikes_anim = self.guardian_rng.next_float();
        } else if is_retracting_spikes {
            self.guardian_spikes_anim += (0.0 - self.guardian_spikes_anim) * 0.25;
        } else {
            self.guardian_spikes_anim += (1.0 - self.guardian_spikes_anim) * 0.06;
        }

        if target_id != self.guardian_last_target_id {
            self.guardian_attack_time = 0;
            self.guardian_last_target_id = target_id;
        }
        let max_charge = if is_elder { 60 } else { 80 };
        if target_id != 0 {
            if self.guardian_attack_time < max_charge {
                self.guardian_attack_time += 1;
            }
        } else {
            self.guardian_attack_time = 0;
        }

        if in_water {
            self.air_ticks = DEFAULT_AIR_TICKS;
        }

        flop_sound
    }

    /// Render-interpolated `EntityGuardian.func_175471_a(partialTicks)` tail animation phase.
    #[inline]
    pub fn guardian_tail_animation(&self, partial_ticks: f32) -> f32 {
        self.guardian_prev_tail_anim
            + (self.guardian_tail_anim - self.guardian_prev_tail_anim) * partial_ticks
    }

    /// Render-interpolated `EntityGuardian.func_175469_o(partialTicks)` spike extension (`0.0..=1.0`).
    #[inline]
    pub fn guardian_spikes_animation(&self, partial_ticks: f32) -> f32 {
        self.guardian_prev_spikes_anim
            + (self.guardian_spikes_anim - self.guardian_prev_spikes_anim) * partial_ticks
    }

    /// Render-interpolated `EntityGuardian.func_175477_p(partialTicks)` laser beam charge scale
    /// (divides by `60.0` for Elder Guardian, `80.0` for normal Guardian).
    #[inline]
    pub fn guardian_attack_scale(&self, partial_ticks: f32) -> f32 {
        let duration = if self.guardian().is_some_and(GuardianMetadata::is_elder) {
            60.0
        } else {
            80.0
        };
        (self.guardian_attack_time as f32 + partial_ticks) / duration
    }

    /// Update Slime/MagmaCube `squishFactor` each client tick (`EntitySlime.java:98-131`).
    pub fn tick_slime_squish(&mut self, on_ground: bool, is_magma_cube: bool) {
        self.slime_squish_factor += (self.slime_squish_amount - self.slime_squish_factor) * 0.5;
        self.slime_prev_squish_factor = self.slime_squish_factor;
        if on_ground && !self.slime_was_on_ground {
            self.slime_squish_amount = -0.5;
        } else if !on_ground && self.slime_was_on_ground {
            self.slime_squish_amount = 1.0;
        }
        self.slime_was_on_ground = on_ground;
        self.slime_squish_amount *= if is_magma_cube { 0.9 } else { 0.6 };
    }

    /// Interpolated `EntitySlime.prevSquishFactor -> squishFactor`.
    #[inline]
    pub fn interpolated_slime_squish(&self, partial_ticks: f32) -> f32 {
        self.slime_prev_squish_factor
            + (self.slime_squish_factor - self.slime_prev_squish_factor) * partial_ticks
    }

    /// Advance vanilla 1.8.9 `EntityWolf.onUpdate()` wet fur & shake-dry animation state
    /// (`EntityWolf.java:180-220`).
    pub fn tick_wolf_wet(&mut self, in_water_or_rain: bool) {
        self.wolf_wet_managed = true;
        if in_water_or_rain {
            self.wolf_is_wet = true;
            self.wolf_is_shaking = false;
            self.wolf_time_shaking = 0.0;
            self.wolf_prev_time_shaking = 0.0;
        } else {
            if self.wolf_is_wet && !self.wolf_is_shaking {
                self.wolf_is_shaking = true;
                self.wolf_time_shaking = 0.0;
                self.wolf_prev_time_shaking = 0.0;
            }
            if self.wolf_is_shaking {
                self.wolf_prev_time_shaking = self.wolf_time_shaking;
                self.wolf_time_shaking += 0.05;
                if self.wolf_prev_time_shaking >= 2.0 {
                    self.wolf_is_wet = false;
                    self.wolf_is_shaking = false;
                    self.wolf_prev_time_shaking = 0.0;
                    self.wolf_time_shaking = 0.0;
                }
            }
        }
    }

    /// `EntityWolf.getShakeAngle(partialTicks, offset)` (`EntityWolf.java:230-239`).
    ///
    /// `ModelWolf` calls this with `offset = 0.0` (head), `-0.08` (mane), `-0.16` (body), `-0.20` (tail).
    #[inline]
    pub fn wolf_shake_angle(&self, partial_ticks: f32, offset: f32) -> f32 {
        let f = ((self.wolf_prev_time_shaking
            + (self.wolf_time_shaking - self.wolf_prev_time_shaking) * partial_ticks
            + offset)
            / 1.8)
            .clamp(0.0, 1.0);
        (f * std::f32::consts::PI).sin()
            * (f * std::f32::consts::PI * 11.0).sin()
            * 0.15
            * std::f32::consts::PI
    }

    /// `EntityWolf.getShadingWhileWet(partialTicks)` (`EntityWolf.java:226-228`,
    /// `RenderWolf.java:24-27`), returning `1.0` when dry and `0.75..=1.0` while wet/shaking dry.
    #[inline]
    pub fn wolf_wet_shading(&self, partial_ticks: f32) -> f32 {
        if !self.wolf_is_wet {
            return 1.0;
        }
        let t = self.wolf_prev_time_shaking
            + (self.wolf_time_shaking - self.wolf_prev_time_shaking) * partial_ticks;
        (0.75 + t / 2.0 * 0.25).clamp(0.75, 1.0)
    }

    /// Interpolated `EntityWolf.getInterestedAngle(partialTicks)` (`0.0..=0.15*PI` rad).
    #[inline]
    pub fn wolf_begging_angle(&self, partial_ticks: f32) -> f32 {
        (self.wolf_prev_head_rotation_course
            + (self.wolf_head_rotation_course - self.wolf_prev_head_rotation_course) * partial_ticks)
            * 0.15
            * std::f32::consts::PI
    }

    /// Render-interpolated `EntityHorse.getGrassEatingAmount(partialTicks)` in `0.0..=1.0`.
    #[inline]
    pub fn horse_eating_amount(&self, partial_ticks: f32) -> f32 {
        (self.horse_prev_head_lean
            + (self.horse_head_lean - self.horse_prev_head_lean) * partial_ticks)
            .clamp(0.0, 1.0)
    }

    /// Render-interpolated `EntityHorse.getRearingAmount(partialTicks)` in `0.0..=1.0`.
    #[inline]
    pub fn horse_rearing_amount(&self, partial_ticks: f32) -> f32 {
        (self.horse_prev_rearing_amount
            + (self.horse_rearing_amount - self.horse_prev_rearing_amount) * partial_ticks)
            .clamp(0.0, 1.0)
    }

    /// Previous-tick `EntityHorse.prevRearingAmount` used by `EntityHorse.updateRiderPosition()`
    /// (`EntityHorse.java:1357-1367`).
    #[inline]
    pub fn horse_prev_rearing_amount(&self) -> f32 {
        self.horse_prev_rearing_amount
    }

    /// Returns `true` while the horse is actively swishing its tail (`EntityHorse.field_110278_bp > 0`).
    #[inline]
    pub fn horse_tail_swishing(&self) -> bool {
        self.horse_tail_counter > 0
    }

    /// Render-interpolated `EntityHorse.getMouthOpennessAngle(partialTicks)` in `0.0..=1.0`.
    #[inline]
    pub fn horse_mouth_openness(&self, partial_ticks: f32) -> f32 {
        (self.horse_prev_mouth_openness
            + (self.horse_mouth_openness - self.horse_prev_mouth_openness) * partial_ticks)
            .clamp(0.0, 1.0)
    }

    /// Effective visual scale multiplier for the renderer:
    /// - Elder Guardian: `2.35` (`RenderGuardian.preRenderCallback`)
    /// - Slime / MagmaCube: `slime.size` (`1.0`, `2.0`, `4.0`, ...)
    /// - Small ArmorStand: `0.5`
    /// - Baby Ageable / Baby Zombie: `0.5`
    /// - Otherwise: `1.0`
    pub fn effective_scale(&self) -> f32 {
        match &self.mob_data {
            MobMetadata::Guardian(g) if g.is_elder() => 2.35,
            MobMetadata::Slime(slime) => slime.scale(),
            MobMetadata::ArmorStand(stand) if stand.is_small => 0.5,
            _ if self.is_baby => 0.5,
            _ => 1.0,
        }
    }

    /// Effective `(width, height)` hitbox dimensions accounting for baby scale (`0.5x`),
    /// Slime/MagmaCube size (`0.51000005 * size`), Wither Skeleton (`0.72 x 2.535`),
    /// Elder Guardian (`1.9975 x 1.9975`), and small/marker armor stands.
    /// Returns `None` if `kind` is not set.
    pub fn effective_dimensions(&self) -> Option<(f32, f32)> {
        let kind = self.kind.as_ref()?;
        match &self.mob_data {
            MobMetadata::Slime(slime) => {
                let s = slime.hitbox_size();
                Some((s, s))
            }
            MobMetadata::Skeleton(skeleton) if skeleton.is_wither() => Some((0.72, 2.535)),
            MobMetadata::Guardian(guardian) if guardian.is_elder() => Some((1.9975, 1.9975)),
            MobMetadata::ArmorStand(stand) => {
                // EntityArmorStand.java:49, 549: in 1.8.9 non-marker armor stands always keep
                // their full (0.5, 1.975) hitbox even when small (only marker shrinks to 0x0).
                if stand.is_marker {
                    Some((0.0, 0.0))
                } else {
                    Some(default_dimensions(kind))
                }
            }
            _ => {
                let (w, h) = default_dimensions(kind);
                if self.is_baby {
                    Some((w * 0.5, h * 0.5))
                } else {
                    Some((w, h))
                }
            }
        }
    }

    /// Custom name tag if present and non-empty.
    #[inline]
    pub fn custom_name(&self) -> Option<&str> {
        self.custom_name.as_deref()
    }
}
