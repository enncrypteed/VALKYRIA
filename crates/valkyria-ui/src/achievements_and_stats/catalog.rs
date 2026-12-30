//! All 34 Vanilla 1.8.9 Achievements (`AchievementList.java` + `en_US.lang`)

use super::VANILLA_189_ACHIEVEMENT_COUNT;

/// Metadata for a Minecraft 1.8.9 achievement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AchievementDef {
    /// Full stat identifier sent over the wire in `S37PacketStatistics` (e.g. `"achievement.openInventory"`).
    pub stat_id: &'static str,
    /// Short vanilla key matching `AchievementList` field name (e.g. `"openInventory"`).
    pub key: &'static str,
    /// Horizontal grid column (`Achievement.displayColumn`, stride 24px).
    pub col: i32,
    /// Vertical grid row (`Achievement.displayRow`, stride 24px).
    pub row: i32,
    /// Parent achievement short key (`None` only for `openInventory`).
    pub parent: Option<&'static str>,
    /// `true` for the 10 special achievements rendered with the golden spiky frame (`Achievement.setSpecial()`).
    pub is_special: bool,
    /// `true` for client-independent stats (`openInventory.initIndependentStat()`).
    pub is_independent: bool,
    /// Display icon `(item_id, damage)` matching `Achievement.theItemStack`.
    pub icon: (u16, u16),
    /// Localized English display title (`en_US.lang`).
    pub title: &'static str,
    /// Localized English description (`en_US.lang`; uses default `'E'` for `openInventory`).
    pub description: &'static str,
}

impl AchievementDef {
    /// Returns the parent [`AchievementDef`], if any.
    #[inline]
    pub fn parent_def(&self) -> Option<&'static AchievementDef> {
        self.parent.and_then(achievement_by_key)
    }

    /// Formats the achievement description, substituting the player's inventory keybind for `openInventory`.
    pub fn formatted_description(&self, inventory_key_name: &str) -> String {
        if self.key == "openInventory" {
            let key = if inventory_key_name.is_empty() {
                "E"
            } else {
                inventory_key_name
            };
            format!("Press '{key}' to open your inventory.")
        } else {
            self.description.to_string()
        }
    }
}

impl AchievementDef {
    const fn special(mut self) -> Self {
        self.is_special = true;
        self
    }
}

// One short key supplies both the lookup key and the wire ID. Only the
// root of the vanilla tree is independent of its parent's progress.
macro_rules! achievement {
    ($key:literal, $parent:expr, ($col:expr, $row:expr), $icon:expr,
     $title:literal, $description:literal $(,)?) => {{
        let parent: Option<&'static str> = $parent;
        AchievementDef {
            stat_id: concat!("achievement.", $key),
            key: $key,
            col: $col,
            row: $row,
            parent,
            is_special: false,
            is_independent: parent.is_none(),
            icon: $icon,
            title: $title,
            description: $description,
        }
    }};
}

/// Vanilla 1.8.9 registration order, including display positions and icon metadata.
pub const VANILLA_189_ACHIEVEMENTS: [AchievementDef; VANILLA_189_ACHIEVEMENT_COUNT] = [
    achievement!(
        "openInventory", None, (0, 0),
        (340, 0), // Items.book
        "Taking Inventory",
        "Press 'E' to open your inventory.",
    ),
    achievement!(
        "mineWood", Some("openInventory"), (2, 1),
        (17, 0), // Blocks.log
        "Getting Wood",
        "Attack a tree until a block of wood pops out",
    ),
    achievement!(
        "buildWorkBench", Some("mineWood"), (4, -1),
        (58, 0), // Blocks.crafting_table
        "Benchmarking",
        "Craft a workbench with four blocks of planks",
    ),
    achievement!(
        "buildPickaxe", Some("buildWorkBench"), (4, 2),
        (270, 0), // Items.wooden_pickaxe
        "Time to Mine!",
        "Use planks and sticks to make a pickaxe",
    ),
    achievement!(
        "buildFurnace", Some("buildPickaxe"), (3, 4),
        (61, 0), // Blocks.furnace
        "Hot Topic",
        "Construct a furnace out of eight stone blocks",
    ),
    achievement!(
        "acquireIron", Some("buildFurnace"), (1, 4),
        (265, 0), // Items.iron_ingot
        "Acquire Hardware",
        "Smelt an iron ingot",
    ),
    achievement!(
        "buildHoe", Some("buildWorkBench"), (2, -3),
        (290, 0), // Items.wooden_hoe
        "Time to Farm!",
        "Use planks and sticks to make a hoe",
    ),
    achievement!(
        "makeBread", Some("buildHoe"), (-1, -3),
        (297, 0), // Items.bread
        "Bake Bread",
        "Turn wheat into bread",
    ),
    achievement!(
        "bakeCake", Some("buildHoe"), (0, -5),
        (354, 0), // Items.cake
        "The Lie",
        "Wheat, sugar, milk and eggs!",
    ),
    achievement!(
        "buildBetterPickaxe", Some("buildPickaxe"), (6, 2),
        (274, 0), // Items.stone_pickaxe
        "Getting an Upgrade",
        "Construct a better pickaxe",
    ),
    achievement!(
        "cookFish", Some("buildFurnace"), (2, 6),
        (350, 0), // Items.cooked_fish
        "Delicious Fish",
        "Catch and cook fish!",
    ),
    achievement!(
        "onARail", Some("acquireIron"), (2, 3),
        (66, 0), // Blocks.rail
        "On A Rail",
        "Travel by minecart at least 1 km from where you started",
    ).special(),
    achievement!(
        "buildSword", Some("buildWorkBench"), (6, -1),
        (268, 0), // Items.wooden_sword
        "Time to Strike!",
        "Use planks and sticks to make a sword",
    ),
    achievement!(
        "killEnemy", Some("buildSword"), (8, -1),
        (352, 0), // Items.bone
        "Monster Hunter",
        "Attack and destroy a monster",
    ),
    achievement!(
        "killCow", Some("buildSword"), (7, -3),
        (334, 0), // Items.leather
        "Cow Tipper",
        "Harvest some leather",
    ),
    achievement!(
        "flyPig", Some("killCow"), (9, -3),
        (329, 0), // Items.saddle
        "When Pigs Fly",
        "Fly a pig off a cliff",
    ).special(),
    achievement!(
        "snipeSkeleton", Some("killEnemy"), (7, 0),
        (261, 0), // Items.bow
        "Sniper Duel",
        "Kill a skeleton with an arrow from more than 50 meters",
    ).special(),
    achievement!(
        "diamonds", Some("acquireIron"), (-1, 5),
        (56, 0), // Blocks.diamond_ore
        "DIAMONDS!",
        "Acquire diamonds with your iron tools",
    ),
    achievement!(
        "diamondsToYou", Some("diamonds"), (-1, 2),
        (264, 0), // Items.diamond
        "Diamonds to you!",
        "Throw diamonds at another player.",
    ),
    achievement!(
        "portal", Some("diamonds"), (-1, 7),
        (49, 0), // Blocks.obsidian
        "We Need to Go Deeper",
        "Build a portal to the Nether",
    ),
    achievement!(
        "ghast", Some("portal"), (-4, 8),
        (370, 0), // Items.ghast_tear
        "Return to Sender",
        "Destroy a Ghast with a fireball",
    ).special(),
    achievement!(
        "blazeRod", Some("portal"), (0, 9),
        (369, 0), // Items.blaze_rod
        "Into Fire",
        "Relieve a Blaze of its rod",
    ),
    achievement!(
        "potion", Some("blazeRod"), (2, 8),
        (373, 0), // Items.potionitem
        "Local Brewery",
        "Brew a potion",
    ),
    achievement!(
        "theEnd", Some("blazeRod"), (3, 10),
        (381, 0), // Items.ender_eye
        "The End?",
        "Locate the End",
    ).special(),
    achievement!(
        "theEnd2", Some("theEnd"), (4, 13),
        (122, 0), // Blocks.dragon_egg
        "The End.",
        "Defeat the Ender Dragon",
    ).special(),
    achievement!(
        "enchantments", Some("diamonds"), (-4, 4),
        (116, 0), // Blocks.enchanting_table
        "Enchanter",
        "Use a book, obsidian and diamonds to construct an enchantment table",
    ),
    achievement!(
        "overkill", Some("enchantments"), (-4, 1),
        (276, 0), // Items.diamond_sword
        "Overkill",
        "Deal nine hearts of damage in a single hit",
    ).special(),
    achievement!(
        "bookcase", Some("enchantments"), (-3, 6),
        (47, 0), // Blocks.bookshelf
        "Librarian",
        "Build some bookshelves to improve your enchantment table",
    ),
    achievement!(
        "breedCow", Some("killCow"), (7, -5),
        (296, 0), // Items.wheat
        "Repopulation",
        "Breed two cows with wheat",
    ),
    achievement!(
        "spawnWither", Some("theEnd2"), (7, 12),
        (397, 1), // new ItemStack(Items.skull, 1, 1) -> Wither Skeleton Skull
        "The Beginning?",
        "Spawn the Wither",
    ),
    achievement!(
        "killWither", Some("spawnWither"), (7, 10),
        (399, 0), // Items.nether_star
        "The Beginning.",
        "Kill the Wither",
    ),
    achievement!(
        "fullBeacon", Some("killWither"), (7, 8),
        (138, 0), // Blocks.beacon
        "Beaconator",
        "Create a full beacon",
    ).special(),
    achievement!(
        "exploreAllBiomes", Some("theEnd"), (4, 8),
        (313, 0), // Items.diamond_boots
        "Adventuring Time",
        "Discover all biomes",
    ).special(),
    achievement!(
        "overpowered", Some("buildBetterPickaxe"), (6, 4),
        (322, 1), // new ItemStack(Items.golden_apple, 1, 1) -> Enchanted Golden Apple
        "Overpowered",
        "Build a Notch apple",
    ).special(),
];

/// Looks up a vanilla 1.8.9 achievement by either short key (`"mineWood"`) or full `stat_id`
/// (`"achievement.mineWood"`).
#[inline]
pub fn achievement_by_key(key_or_stat_id: &str) -> Option<&'static AchievementDef> {
    let key = key_or_stat_id
        .strip_prefix("achievement.")
        .unwrap_or(key_or_stat_id);
    VANILLA_189_ACHIEVEMENTS.iter().find(|a| a.key == key)
}

/// Looks up a vanilla 1.8.9 achievement strictly by wire `stat_id` (`"achievement.<key>"`).
#[inline]
pub fn achievement_by_stat_id(stat_id: &str) -> Option<&'static AchievementDef> {
    VANILLA_189_ACHIEVEMENTS
        .iter()
        .find(|a| a.stat_id == stat_id)
}

/// Returns the index (`0..34`) in [`VANILLA_189_ACHIEVEMENTS`] for a short key or full `stat_id`.
#[cfg(test)]
#[inline]
pub(super) fn achievement_index_by_key(key_or_stat_id: &str) -> Option<usize> {
    let key = key_or_stat_id
        .strip_prefix("achievement.")
        .unwrap_or(key_or_stat_id);
    VANILLA_189_ACHIEVEMENTS.iter().position(|a| a.key == key)
}
