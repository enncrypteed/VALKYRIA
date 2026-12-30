//! Map Minecraft 1.8.9 block IDs to the sound groups used by the live audio engine.

/// Block IDs run from 0 through 197.
pub const BLOCK_ID_COUNT: usize = 198;

/// Material sound groups shared by blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockSoundGroup {
    Stone,
    Wood,
    Grass,
    Gravel,
    Sand,
    Glass,
    Metal,
    Snow,
    Cloth,
    Ladder,
    Slime,
    Anvil,
}

impl BlockSoundGroup {
    /// All 12 supported 1.8.9 block sound groups.
    pub const ALL: [Self; 12] = [
        Self::Stone,
        Self::Wood,
        Self::Grass,
        Self::Gravel,
        Self::Sand,
        Self::Glass,
        Self::Metal,
        Self::Snow,
        Self::Cloth,
        Self::Ladder,
        Self::Slime,
        Self::Anvil,
    ];

    /// `SoundType.getBreakSound()` event name.
    #[inline]
    pub const fn break_sound(self) -> &'static str {
        match self {
            Self::Stone | Self::Metal | Self::Anvil => "dig.stone",
            Self::Wood | Self::Ladder => "dig.wood",
            Self::Grass => "dig.grass",
            Self::Gravel => "dig.gravel",
            Self::Sand => "dig.sand",
            Self::Glass => "dig.glass",
            Self::Snow => "dig.snow",
            Self::Cloth => "dig.cloth",
            Self::Slime => "mob.slime.big",
        }
    }

    /// `SoundType.getPlaceSound()` event name.
    #[inline]
    pub const fn place_sound(self) -> &'static str {
        match self {
            Self::Stone | Self::Metal => "dig.stone",
            Self::Wood | Self::Ladder => "dig.wood",
            Self::Grass => "dig.grass",
            Self::Gravel => "dig.gravel",
            Self::Sand => "dig.sand",
            Self::Glass => "step.stone",
            Self::Snow => "dig.snow",
            Self::Cloth => "dig.cloth",
            Self::Slime => "mob.slime.big",
            Self::Anvil => "random.anvil_land",
        }
    }

    /// `SoundType.getStepSound()` event name.
    ///
    /// Note: `Block.soundTypeAnvil` (`Block.java:66`) produces `"step.anvil"`, which has no
    /// entry in vanilla 1.8.9 `sounds.json` and is therefore silent (`""`).
    #[inline]
    pub const fn step_sound(self) -> &'static str {
        match self {
            Self::Stone | Self::Glass | Self::Metal => "step.stone",
            Self::Wood => "step.wood",
            Self::Grass => "step.grass",
            Self::Gravel => "step.gravel",
            Self::Sand => "step.sand",
            Self::Snow => "step.snow",
            Self::Cloth => "step.cloth",
            Self::Ladder => "step.ladder",
            Self::Slime => "mob.slime.small",
            Self::Anvil => "",
        }
    }

    /// Base vanilla `SoundType.volume`.
    #[inline]
    pub const fn volume(self) -> f32 {
        match self {
            Self::Anvil => 0.3,
            _ => 1.0,
        }
    }

    /// Base vanilla `SoundType.frequency` (pitch).
    #[inline]
    pub const fn pitch(self) -> f32 {
        match self {
            Self::Metal => 1.5,
            _ => 1.0,
        }
    }

    /// Vanilla break/place volume formula: `(volume + 1.0) / 2.0`.
    #[inline]
    pub const fn break_volume(self) -> f32 {
        (self.volume() + 1.0) * 0.5
    }

    /// Vanilla break/place pitch formula: `frequency * 0.8`.
    #[inline]
    pub const fn break_pitch(self) -> f32 {
        self.pitch() * 0.8
    }

    /// Vanilla placement volume formula: `(volume + 1.0) / 2.0`.
    #[inline]
    pub const fn place_volume(self) -> f32 {
        (self.volume() + 1.0) * 0.5
    }

    /// Vanilla placement pitch formula: `frequency * 0.8`.
    #[inline]
    pub const fn place_pitch(self) -> f32 {
        self.pitch() * 0.8
    }

    /// Vanilla footstep volume formula: `volume * 0.15`.
    #[inline]
    pub const fn step_volume(self) -> f32 {
        self.volume() * 0.15
    }

    /// Vanilla footstep pitch formula: `frequency`.
    #[inline]
    pub const fn step_pitch(self) -> f32 {
        self.pitch()
    }
}

/// Complete `O(1)` lookup table mapping all 198 Minecraft 1.8.9 block IDs (`0..=197`)
/// to their [`BlockSoundGroup`].
pub const BLOCK_SOUND_GROUPS: [BlockSoundGroup; BLOCK_ID_COUNT] = {
    use BlockSoundGroup::*;
    [
        Stone,  // 0: air
        Stone,  // 1: stone
        Grass,  // 2: grass
        Gravel, // 3: dirt
        Stone,  // 4: cobblestone
        Wood,   // 5: planks
        Grass,  // 6: sapling
        Stone,  // 7: bedrock
        Stone,  // 8: flowing_water
        Stone,  // 9: water
        Stone,  // 10: flowing_lava
        Stone,  // 11: lava
        Sand,   // 12: sand
        Gravel, // 13: gravel
        Stone,  // 14: gold_ore
        Stone,  // 15: iron_ore
        Stone,  // 16: coal_ore
        Wood,   // 17: log
        Grass,  // 18: leaves
        Grass,  // 19: sponge
        Glass,  // 20: glass
        Stone,  // 21: lapis_ore
        Stone,  // 22: lapis_block
        Stone,  // 23: dispenser
        Stone,  // 24: sandstone
        Stone,  // 25: noteblock
        Wood,   // 26: bed
        Metal,  // 27: golden_rail
        Metal,  // 28: detector_rail
        Stone,  // 29: sticky_piston
        Stone,  // 30: web
        Grass,  // 31: tallgrass
        Grass,  // 32: deadbush
        Stone,  // 33: piston
        Stone,  // 34: piston_head
        Cloth,  // 35: wool
        Stone,  // 36: piston_extension
        Grass,  // 37: yellow_flower
        Grass,  // 38: red_flower
        Grass,  // 39: brown_mushroom
        Grass,  // 40: red_mushroom
        Metal,  // 41: gold_block
        Metal,  // 42: iron_block
        Stone,  // 43: double_stone_slab
        Stone,  // 44: stone_slab
        Stone,  // 45: brick_block
        Grass,  // 46: tnt
        Wood,   // 47: bookshelf
        Stone,  // 48: mossy_cobblestone
        Stone,  // 49: obsidian
        Wood,   // 50: torch
        Cloth,  // 51: fire
        Metal,  // 52: mob_spawner
        Wood,   // 53: oak_stairs
        Wood,   // 54: chest
        Stone,  // 55: redstone_wire
        Stone,  // 56: diamond_ore
        Metal,  // 57: diamond_block
        Wood,   // 58: crafting_table
        Grass,  // 59: wheat
        Gravel, // 60: farmland
        Stone,  // 61: furnace
        Stone,  // 62: lit_furnace
        Wood,   // 63: standing_sign
        Wood,   // 64: wooden_door
        Ladder, // 65: ladder
        Metal,  // 66: rail
        Stone,  // 67: stone_stairs
        Wood,   // 68: wall_sign
        Wood,   // 69: lever
        Stone,  // 70: stone_pressure_plate
        Metal,  // 71: iron_door
        Wood,   // 72: wooden_pressure_plate
        Stone,  // 73: redstone_ore
        Stone,  // 74: lit_redstone_ore
        Wood,   // 75: unlit_redstone_torch
        Wood,   // 76: redstone_torch
        Stone,  // 77: stone_button
        Snow,   // 78: snow_layer
        Glass,  // 79: ice
        Snow,   // 80: snow
        Cloth,  // 81: cactus
        Gravel, // 82: clay
        Grass,  // 83: reeds
        Stone,  // 84: jukebox
        Wood,   // 85: fence
        Wood,   // 86: pumpkin
        Stone,  // 87: netherrack
        Sand,   // 88: soul_sand
        Glass,  // 89: glowstone
        Glass,  // 90: portal
        Wood,   // 91: lit_pumpkin
        Cloth,  // 92: cake
        Wood,   // 93: unpowered_repeater
        Wood,   // 94: powered_repeater
        Glass,  // 95: stained_glass
        Wood,   // 96: trapdoor
        Stone,  // 97: monster_egg
        Stone,  // 98: stonebrick
        Wood,   // 99: brown_mushroom_block
        Wood,   // 100: red_mushroom_block
        Metal,  // 101: iron_bars
        Glass,  // 102: glass_pane
        Wood,   // 103: melon_block
        Wood,   // 104: pumpkin_stem
        Wood,   // 105: melon_stem
        Grass,  // 106: vine
        Wood,   // 107: fence_gate
        Stone,  // 108: brick_stairs
        Stone,  // 109: stone_brick_stairs
        Grass,  // 110: mycelium
        Grass,  // 111: waterlily
        Stone,  // 112: nether_brick
        Stone,  // 113: nether_brick_fence
        Stone,  // 114: nether_brick_stairs
        Stone,  // 115: nether_wart
        Stone,  // 116: enchanting_table
        Stone,  // 117: brewing_stand
        Stone,  // 118: cauldron
        Stone,  // 119: end_portal
        Glass,  // 120: end_portal_frame
        Stone,  // 121: end_stone
        Stone,  // 122: dragon_egg
        Glass,  // 123: redstone_lamp
        Glass,  // 124: lit_redstone_lamp
        Wood,   // 125: double_wooden_slab
        Wood,   // 126: wooden_slab
        Wood,   // 127: cocoa
        Stone,  // 128: sandstone_stairs
        Stone,  // 129: emerald_ore
        Stone,  // 130: ender_chest
        Stone,  // 131: tripwire_hook
        Stone,  // 132: tripwire
        Metal,  // 133: emerald_block
        Wood,   // 134: spruce_stairs
        Wood,   // 135: birch_stairs
        Wood,   // 136: jungle_stairs
        Stone,  // 137: command_block
        Stone,  // 138: beacon
        Stone,  // 139: cobblestone_wall
        Stone,  // 140: flower_pot
        Grass,  // 141: carrots
        Grass,  // 142: potatoes
        Wood,   // 143: wooden_button
        Stone,  // 144: skull
        Anvil,  // 145: anvil
        Wood,   // 146: trapped_chest
        Wood,   // 147: light_weighted_pressure_plate
        Wood,   // 148: heavy_weighted_pressure_plate
        Wood,   // 149: unpowered_comparator
        Wood,   // 150: powered_comparator
        Wood,   // 151: daylight_detector
        Metal,  // 152: redstone_block
        Stone,  // 153: quartz_ore
        Metal,  // 154: hopper
        Stone,  // 155: quartz_block
        Stone,  // 156: quartz_stairs
        Metal,  // 157: activator_rail
        Stone,  // 158: dropper
        Stone,  // 159: stained_hardened_clay
        Glass,  // 160: stained_glass_pane
        Grass,  // 161: leaves2
        Wood,   // 162: log2
        Wood,   // 163: acacia_stairs
        Wood,   // 164: dark_oak_stairs
        Slime,  // 165: slime
        Stone,  // 166: barrier
        Metal,  // 167: iron_trapdoor
        Stone,  // 168: prismarine
        Glass,  // 169: sea_lantern
        Grass,  // 170: hay_block
        Cloth,  // 171: carpet
        Stone,  // 172: hardened_clay
        Stone,  // 173: coal_block
        Glass,  // 174: packed_ice
        Grass,  // 175: double_plant
        Wood,   // 176: standing_banner
        Wood,   // 177: wall_banner
        Wood,   // 178: daylight_detector_inverted
        Stone,  // 179: red_sandstone
        Stone,  // 180: red_sandstone_stairs
        Stone,  // 181: double_stone_slab2
        Stone,  // 182: stone_slab2
        Wood,   // 183: spruce_fence_gate
        Wood,   // 184: birch_fence_gate
        Wood,   // 185: jungle_fence_gate
        Wood,   // 186: dark_oak_fence_gate
        Wood,   // 187: acacia_fence_gate
        Wood,   // 188: spruce_fence
        Wood,   // 189: birch_fence
        Wood,   // 190: jungle_fence
        Wood,   // 191: dark_oak_fence
        Wood,   // 192: acacia_fence
        Wood,   // 193: spruce_door
        Wood,   // 194: birch_door
        Wood,   // 195: jungle_door
        Wood,   // 196: acacia_door
        Wood,   // 197: dark_oak_door
    ]
};

/// Returns the [`BlockSoundGroup`] for any Minecraft 1.8.9 numeric block ID (`0..=197`).
///
/// Out-of-range block IDs safely fall back to [`BlockSoundGroup::Stone`].
#[inline]
pub const fn block_sound_group(block_id: u16) -> BlockSoundGroup {
    let idx = block_id as usize;
    if idx < BLOCK_ID_COUNT {
        BLOCK_SOUND_GROUPS[idx]
    } else {
        BlockSoundGroup::Stone
    }
}

/// Returns the [`BlockSoundGroup`] for a packed 1.8.9 block state (`(id << 4) | meta`).
#[cfg(test)]
#[inline]
pub(super) const fn block_state_sound_group(block_state: u16) -> BlockSoundGroup {
    block_sound_group(block_state >> 4)
}
