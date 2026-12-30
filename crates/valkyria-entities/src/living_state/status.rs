//! Status events, mount relationships and leashes.
use crate::FastIntMap;

/// Decoded Minecraft 1.8.9 `S19PacketEntityStatus` (`0x1A`) status code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntityStatusEvent {
    /// `1`: Rabbit jump animation (`EntityRabbit.handleStatusUpdate(1)`).
    RabbitJump,
    /// `2`: Living entity hurt animation + hurt sound.
    Hurt,
    /// `3`: Living entity death animation + death sound.
    Death,
    /// `4`: Iron Golem attack arm-swing animation.
    IronGolemAttack,
    /// `6`: Tame failure smoke particles (`EntityTameable` / `EntityHorse`).
    TameFailSmoke,
    /// `7`: Tame success heart particles (`EntityTameable` / `EntityHorse`).
    TameSuccessHearts,
    /// `8`: Wolf shaking water off after swimming.
    WolfShakeWater,
    /// `9`: Player finished consuming/using item.
    ItemUseFinished,
    /// `10`: Sheep eating grass animation (or Minecart TNT fuse).
    SheepEatGrass,
    /// `11`: Iron Golem holding out poppy/rose (`EntityIronGolem.handleStatusUpdate(11)`).
    IronGolemRose,
    /// `12`: Villager mating hearts (`EntityVillager.handleStatusUpdate(12)`).
    VillagerHearts,
    /// `13`: Villager angry particles (`EntityVillager.handleStatusUpdate(13)`).
    VillagerAngry,
    /// `14`: Villager happy particles (`EntityVillager.handleStatusUpdate(14)`).
    VillagerHappy,
    /// `15`: Witch magic spell particles (`EntityWitch.handleStatusUpdate(15)`).
    WitchMagic,
    /// `16`: Zombie villager cure sound (`EntityZombie.handleStatusUpdate(16)`).
    ZombieCure,
    /// `17`: Firework rocket explosion burst (`EntityFireworkRocket.handleStatusUpdate(17)`).
    FireworkExplode,
    /// `18`: Animal breeding / love-mode heart particles.
    BreedHearts,
    /// `19`: Squid rotation reset (`EntitySquid.handleStatusUpdate(19)`).
    SquidResetRotation,
    /// `20`: Mob spawn / explosion smoke particles.
    ExplosionSmoke,
    /// `21`: Guardian attack sound (`EntityGuardian.handleStatusUpdate(21)`).
    GuardianAttackSound,
    /// `22`: Enable reduced F3 debug info (`EntityPlayerSP.handleStatusUpdate(22)`).
    ReducedDebugOn,
    /// `23`: Disable reduced F3 debug info (`EntityPlayerSP.handleStatusUpdate(23)`).
    ReducedDebugOff,
    /// `24..=28`: Client op permission level `0..=4` (`EntityPlayerSP.handleStatusUpdate(24..=28)`).
    OpLevel(u8),
    /// Any other vanilla or server-specific status code.
    Unknown(u8),
}

impl EntityStatusEvent {
    /// Decode the signed byte from `S19PacketEntityStatus` (`0x1A`).
    #[inline]
    pub const fn from_status_byte(status: i8) -> Self {
        match status as u8 {
            1 => Self::RabbitJump,
            2 => Self::Hurt,
            3 => Self::Death,
            4 => Self::IronGolemAttack,
            6 => Self::TameFailSmoke,
            7 => Self::TameSuccessHearts,
            8 => Self::WolfShakeWater,
            9 => Self::ItemUseFinished,
            10 => Self::SheepEatGrass,
            11 => Self::IronGolemRose,
            12 => Self::VillagerHearts,
            13 => Self::VillagerAngry,
            14 => Self::VillagerHappy,
            15 => Self::WitchMagic,
            16 => Self::ZombieCure,
            17 => Self::FireworkExplode,
            18 => Self::BreedHearts,
            19 => Self::SquidResetRotation,
            20 => Self::ExplosionSmoke,
            21 => Self::GuardianAttackSound,
            22 => Self::ReducedDebugOn,
            23 => Self::ReducedDebugOff,
            code @ 24..=28 => Self::OpLevel(code - 24),
            other => Self::Unknown(other),
        }
    }

    /// Convert back to the wire status byte.
    #[inline]
    pub const fn to_status_byte(self) -> u8 {
        match self {
            Self::RabbitJump => 1,
            Self::Hurt => 2,
            Self::Death => 3,
            Self::IronGolemAttack => 4,
            Self::TameFailSmoke => 6,
            Self::TameSuccessHearts => 7,
            Self::WolfShakeWater => 8,
            Self::ItemUseFinished => 9,
            Self::SheepEatGrass => 10,
            Self::IronGolemRose => 11,
            Self::VillagerHearts => 12,
            Self::VillagerAngry => 13,
            Self::VillagerHappy => 14,
            Self::WitchMagic => 15,
            Self::ZombieCure => 16,
            Self::FireworkExplode => 17,
            Self::BreedHearts => 18,
            Self::SquidResetRotation => 19,
            Self::ExplosionSmoke => 20,
            Self::GuardianAttackSound => 21,
            Self::ReducedDebugOn => 22,
            Self::ReducedDebugOff => 23,
            Self::OpLevel(lvl) => {
                if lvl <= 4 {
                    24 + lvl
                } else {
                    28
                }
            }
            Self::Unknown(code) => code,
        }
    }
}

/// Tracks `S1BPacketEntityAttach` (`0x1B`) riding (vehicle mount) and leash holder relationships.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RidingTracker {
    /// Map of `rider_entity_id -> vehicle_entity_id`.
    riding: FastIntMap<i32, i32>,
    /// Keep the reverse occupancy test constant-time, including transient
    /// multi-passenger links during transfers.
    passenger_counts: FastIntMap<i32, usize>,
    /// Map of `leashed_entity_id -> leash_holder_entity_id`.
    leashed_to: FastIntMap<i32, i32>,
}

impl RidingTracker {
    /// Create an empty attachment tracker.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply a `S1BPacketEntityAttach` packet (`0x1B`).
    ///
    /// Matches vanilla `NetHandlerPlayClient.handleEntityAttach`:
    /// - When `leash == false`: attaches `entity_id` as rider of `vehicle_id`, or dismounts if `vehicle_id < 0`.
    /// - When `leash == true`: attaches `entity_id`'s leash to `vehicle_id`, or unleashes if `vehicle_id < 0`.
    pub fn apply_attach(&mut self, entity_id: i32, vehicle_id: i32, leash: bool) {
        if leash {
            if vehicle_id < 0 {
                self.leashed_to.remove(&entity_id);
            } else {
                self.leashed_to.insert(entity_id, vehicle_id);
            }
        } else {
            self.dismount(entity_id);
            if vehicle_id >= 0 {
                self.riding.insert(entity_id, vehicle_id);
                *self.passenger_counts.entry(vehicle_id).or_default() += 1;
            }
        }
    }

    fn dismount(&mut self, entity_id: i32) {
        if let Some(vehicle) = self.riding.remove(&entity_id)
            && let Some(n) = self.passenger_counts.get_mut(&vehicle)
        {
            *n -= 1;
            if *n == 0 {
                self.passenger_counts.remove(&vehicle);
            }
        }
    }

    pub fn is_ridden(&self, vehicle_id: i32) -> bool {
        self.passenger_counts.contains_key(&vehicle_id)
    }

    /// Return the vehicle entity ID that `entity_id` is currently riding, if any.
    #[inline]
    pub fn vehicle_of(&self, entity_id: i32) -> Option<i32> {
        if self.riding.is_empty() {
            return None;
        }
        self.riding.get(&entity_id).copied()
    }

    /// Return the rider currently mounted on `vehicle_id` (in 1.8.9 vehicles hold a single rider).
    pub fn rider_of(&self, vehicle_id: i32) -> Option<i32> {
        if self.riding.is_empty() {
            return None;
        }
        self.riding
            .iter()
            .find_map(|(&rider, &veh)| (veh == vehicle_id).then_some(rider))
    }

    /// Return all riders mounted on `vehicle_id` (sorted for deterministic iteration).
    pub fn passengers_of(&self, vehicle_id: i32) -> Vec<i32> {
        if self.riding.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<i32> = self
            .riding
            .iter()
            .filter_map(|(&rider, &veh)| (veh == vehicle_id).then_some(rider))
            .collect();
        out.sort_unstable();
        out
    }

    /// Return the leash holder entity ID for `entity_id`, if leashed.
    #[inline]
    pub fn leash_holder_of(&self, entity_id: i32) -> Option<i32> {
        if self.leashed_to.is_empty() {
            return None;
        }
        self.leashed_to.get(&entity_id).copied()
    }

    /// Return all entities currently leashed to `holder_id` (sorted for deterministic iteration).
    pub fn leashed_entities_of(&self, holder_id: i32) -> Vec<i32> {
        if self.leashed_to.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<i32> = self
            .leashed_to
            .iter()
            .filter_map(|(&entity, &holder)| (holder == holder_id).then_some(entity))
            .collect();
        out.sort_unstable();
        out
    }

    /// Returns `true` if `entity_id` is currently riding a vehicle.
    #[inline]
    pub fn is_riding(&self, entity_id: i32) -> bool {
        !self.riding.is_empty() && self.riding.contains_key(&entity_id)
    }

    /// Returns `true` if `entity_id` is currently attached to a leash holder.
    #[inline]
    pub fn is_leashed(&self, entity_id: i32) -> bool {
        !self.leashed_to.is_empty() && self.leashed_to.contains_key(&entity_id)
    }

    /// Remove all riding and leash links involving `entity_id` (as rider, vehicle, leashed mob,
    /// or leash holder), called on `S13PacketDestroyEntities`.
    pub fn remove_entity(&mut self, entity_id: i32) {
        self.dismount(entity_id);
        if self.passenger_counts.remove(&entity_id).is_some() {
            self.riding.retain(|_, &mut veh| veh != entity_id);
        }
        self.leashed_to.remove(&entity_id);
        self.leashed_to.retain(|_, &mut holder| holder != entity_id);
    }

    /// Clear all riding and leash links (e.g. on respawn or disconnect).
    #[inline]
    pub fn clear(&mut self) {
        self.riding.clear();
        self.passenger_counts.clear();
        self.leashed_to.clear();
    }

    /// Number of active riding links.
    #[inline]
    pub fn riding_count(&self) -> usize {
        self.riding.len()
    }

    /// Number of active leash links.
    #[inline]
    pub fn leash_count(&self) -> usize {
        self.leashed_to.len()
    }
}
