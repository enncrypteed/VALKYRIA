use super::*;

// Keep each accessor paired with its variant and payload type.
macro_rules! mob_accessors {
    ($($method:ident => $variant:ident($ty:ty)),* $(,)?) => {
        $(
            #[inline]
            pub fn $method(&self) -> Option<&$ty> {
                match &self.mob_data {
                    MobMetadata::$variant(value) => Some(value),
                    _ => None,
                }
            }
        )*
    };
}

impl EntityExtendedState {
    mob_accessors! {
        sheep => Sheep(SheepMetadata),
        creeper => Creeper(CreeperMetadata),
        slime => Slime(SlimeMetadata),
        villager => Villager(VillagerMetadata),
        wolf => Wolf(WolfMetadata),
        horse => Horse(HorseMetadata),
        enderman => Enderman(EndermanMetadata),
        armor_stand => ArmorStand(ArmorStandMetadata),
        zombie => Zombie(ZombieMetadata),
        skeleton => Skeleton(SkeletonMetadata),
        guardian => Guardian(GuardianMetadata),
        player => Player(PlayerMetadata),
        pig => Pig(PigMetadata),
        ocelot => Ocelot(OcelotMetadata),
        rabbit => Rabbit(RabbitMetadata),
        bat => Bat(BatMetadata),
        blaze => Blaze(BlazeMetadata),
        ghast => Ghast(GhastMetadata),
        spider => Spider(SpiderMetadata),
        witch => Witch(WitchMetadata),
        iron_golem => IronGolem(IronGolemMetadata),
        wither => Wither(WitherMetadata),
        arrow => Arrow(ArrowMetadata),
        wither_skull => WitherSkull(WitherSkullMetadata),
        boat => Boat(BoatMetadata),
        minecart => Minecart(MinecartMetadata),
    }
}
