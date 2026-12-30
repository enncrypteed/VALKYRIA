//! Built-in mods, default layout, search terms and category membership.
use super::OverlayRuntime;
use serde::{Deserialize, Serialize};

// Keep enum discriminants, menu order and the lookup table together. The
// overlay uses the ordinal as an array index and serializes the name.
macro_rules! built_in_mods {
    ($($id:ident [$($category:ident),+] {
        name: $name:literal,
        desc: $description:literal,
        keywords: $keywords:literal,
        $($field:ident: $value:expr,)*
    })+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum ModId {
            $($id),+
        }

        impl ModId {
            pub const ALL: [ModId; [$(ModId::$id),+].len()] = [$(ModId::$id),+];

            #[inline]
            const fn entry(self) -> &'static Entry {
                static ENTRIES: [Entry; ModId::ALL.len()] = [$(
                    Entry {
                        keywords: $keywords,
                        visuals: matches!(ModCategory::Visuals, $(ModCategory::$category)|+),
                        meta: ModMeta {
                            $($field: $value,)*
                            ..ModMeta::new(
                                ModId::$id, $name, $description,
                                matches!(ModCategory::Hud, $(ModCategory::$category)|+),
                                matches!(ModCategory::Pvp, $(ModCategory::$category)|+),
                                matches!(ModCategory::Qol, $(ModCategory::$category)|+),
                            )
                        },
                    }
                ),+];
                &ENTRIES[self as usize]
            }
        }
    };
}

built_in_mods! {
    Keystrokes [Hud, Pvp] {
        name: "Keystrokes",
        desc: "Shows WASD, mouse buttons and space as you press them.",
        keywords: "keystrokes wasd mouse buttons cps space press color scale background opacity shadow font chroma hud pvp",
        default_pos: [0.015, 0.34],
        default_enabled: true,
    }
    Cps [Hud, Pvp] {
        name: "CPS",
        desc: "Clicks per second over the last second.",
        keywords: "cps clicks per second left right label scale background opacity shadow font chroma hud pvp",
        default_pos: [0.015, 0.25],
        default_enabled: true,
    }
    Fps [Hud] {
        name: "FPS",
        desc: "Frames rendered per second.",
        keywords: "fps frames per second label scale background opacity shadow font chroma hud",
        default_pos: [0.015, 0.03],
        default_enabled: true,
    }
    Coordinates [Hud, Qol] {
        name: "Coordinates",
        desc: "Your XYZ position and facing direction.",
        keywords: "coordinates coords xyz position facing decimals direction scale background opacity shadow font chroma hud qol",
        default_pos: [0.015, 0.09],
        default_enabled: true,
    }
    Ping [Hud] {
        name: "Ping",
        desc: "Round-trip latency to the server.",
        keywords: "ping latency ms server label scale background opacity shadow font chroma hud",
        default_pos: [0.18, 0.03],
        default_enabled: true,
    }
    Clock [Hud, Qol] {
        name: "Clock",
        desc: "Real-world local time.",
        keywords: "clock time 24h 12h seconds scale background opacity shadow font chroma hud qol",
        default_pos: [0.91, 0.03],
        default_anchor: HudAnchor::TopRight,
    }
    // Sprint draws status text but belongs in PvP and quality of life.
    ToggleSprint [Pvp, Qol] {
        name: "Toggle Sprint",
        desc: "Tap Left Ctrl once to keep sprinting.",
        keywords: "toggle sprint ctrl sprinting status text scale background opacity shadow font chroma qol pvp",
        is_hud: true,
        default_pos: [0.015, 0.205],
        default_enabled: true,
    }
    Crosshair [Pvp, Visuals] {
        name: "Crosshair",
        desc: "Custom crosshair shape, size, gap and color.",
        keywords: "crosshair reticle plus dot circle size center gap color chroma pvp",
        default_pos: [0.5, 0.5],
        default_anchor: HudAnchor::Center,
        default_enabled: true,
    }
    Zoom [Qol] {
        name: "Zoom",
        desc: "Hold C to zoom in smoothly with slower aim.",
        keywords: "zoom optifine fov smooth amount factor hold c qol",
        default_pos: [0.5, 0.5],
        default_anchor: HudAnchor::Center,
        default_enabled: true,
    }
    Fullbright [Qol, Visuals] {
        name: "Fullbright",
        desc: "Lift dark areas without changing your video settings.",
        keywords: "fullbright gamma brightness night vision cave dark qol strength fade transition night only",
        default_pos: [0.5, 0.5],
        default_anchor: HudAnchor::Center,
    }
    Freelook [Qol] {
        name: "Freelook",
        desc: "Hold Alt to look around without turning. Blocked on hypixel.net.",
        keywords: "freelook perspective 360 camera look around alt hypixel blocked qol",
        default_pos: [0.5, 0.5],
        default_anchor: HudAnchor::Center,
        blocked_suffix: Some("hypixel.net"),
    }
    ArmorStatus [Hud, Pvp] {
        name: "Armor Status",
        desc: "Shows equipped armor durability with low-durability warning colors.",
        keywords: "armor status durability helmet chestplate leggings boots percentage bar hud pvp",
        default_pos: [0.88, 0.72],
        default_anchor: HudAnchor::BottomRight,
        default_enabled: true,
    }
    PotionEffects [Hud, Pvp] {
        name: "Potion Effects",
        desc: "Active potion buffs and remaining timers on screen.",
        keywords: "potion effects buffs timers duration speed strength regen hud pvp",
        default_pos: [0.85, 0.03],
        default_anchor: HudAnchor::TopRight,
        default_enabled: true,
    }
    ScoreboardTweaks [Hud, Pvp, Qol] {
        name: "Scoreboard",
        desc: "Clean up server sidebars by hiding red numbers or toggling visibility.",
        keywords: "scoreboard sidebar red numbers hide clean hypixel hud pvp qol",
        default_pos: [0.9, 0.5],
        default_anchor: HudAnchor::MiddleRight,
        default_enabled: true,
    }
    ReachCombo [Hud, Pvp] {
        name: "Reach & Combo",
        desc: "Displays your last hit reach in blocks and live combo streak.",
        keywords: "reach combo hits distance blocks counter hud pvp",
        default_pos: [0.015, 0.54],
    }
    ItemPhysics [Qol, Visuals] {
        name: "Item Physics",
        desc: "Dropped items spin in flight and settle on the ground.",
        keywords: "item physics itemphysic lite drop spin rotation bounce water ground visual qol",
    }
    OldAnimations [Pvp, Visuals] {
        name: "1.7 Animations",
        desc: "While using an item, aim at a block and hold attack to swing.",
        keywords: "old animations 1.7 sword blockhit fishing rod bow eat drink visuals",
    }
    BlockHighlight [Visuals] {
        name: "Block Highlight",
        desc: "Customize the outline and fill of the targeted block.",
        keywords: "block highlight selection outline border fill color visuals",
    }
    DamageTint [Pvp, Visuals] {
        name: "Damage Tint",
        desc: "Color and strength of the hit flash on players and mobs.",
        keywords: "damage tint hurt flash color hit red visuals",
    }
    HurtCam [Pvp, Visuals] {
        name: "Hurt Cam",
        desc: "Adjust the camera roll when you take damage.",
        keywords: "hurt cam shake tilt camera roll damage visuals",
    }
    GlintCustomizer [Visuals] {
        name: "Glint Customizer",
        desc: "Change the glow of enchanted items and armor.",
        keywords: "glint customizer enchantment shine armor color speed visuals",
    }
    LowFire [Pvp, Visuals] {
        name: "Low Fire",
        desc: "Lower the flames when you are burning.",
        keywords: "low fire fire flames overlay visuals",
        default_pos: [0.02, 0.65],
    }
    FovChanger [Pvp, Visuals] {
        name: "FOV Changer",
        desc: "Control zoom changes from movement, effects and drawing a bow.",
        keywords: "fov changer field of view sprint bow speed visuals",
        default_pos: [0.02, 0.65],
    }
    Particles [Pvp, Visuals] {
        name: "Particle Customizer",
        desc: "Adjust particle density, scale and tint.",
        keywords: "particle customizer particle effects crit size color visuals",
        default_pos: [0.02, 0.65],
    }
    TimeChanger [Visuals] {
        name: "Time Changer",
        desc: "Lock the local sky to a time of day.",
        keywords: "time changer time day night sunset sky visuals",
        default_pos: [0.02, 0.65],
    }
    WeatherChanger [Visuals] {
        name: "Weather Changer",
        desc: "Select clear skies, rain or snow in the Overworld.",
        keywords: "weather changer weather rain snow clear visuals",
        default_pos: [0.02, 0.65],
    }
    ChatTweaks [Hud, Qol] {
        name: "Chat Tweaks",
        desc: "Timestamp messages and group identical consecutive lines.",
        keywords: "chat tweaks chat tweaks timestamp repeat qol",
        default_pos: [0.02, 0.65],
    }
    ConfirmDisconnect [Qol] {
        name: "Confirm Disconnect",
        desc: "Ask before leaving a world from the pause menu.",
        keywords: "confirm disconnect confirm disconnect quit leave qol",
        default_pos: [0.02, 0.65],
    }
    ScrollableTooltips [Qol] {
        name: "Scrollable Tooltips",
        desc: "Scroll through long item descriptions with the mouse wheel.",
        keywords: "scrollable tooltips scroll lore tooltip inventory qol",
        default_pos: [0.02, 0.65],
    }
    Exclusive [Qol] {
        name: "Exclusive Fullscreen",
        desc: "Request exclusive display access on F11. Off uses a borderless window.",
        keywords: "exclusive fullscreen borderless window f11 qol",
        default_pos: [0.02, 0.65],
    }
    SkinLayers [Visuals] {
        name: "3D Skin Layers",
        desc: "Give the outer pixels of player skins real depth.",
        keywords: "3d skin layers extrude outer jacket sleeves pants hat voxel cosmetics",
    }
    WavyCapes [Visuals] {
        name: "Wavy Capes",
        desc: "Bend capes with movement and wind. Use F5 to see your cape.",
        keywords: "wavy wavey capes cloth wind animation physics cosmetics",
    }
    InventoryHud [Hud, Pvp] {
        name: "Inventory HUD",
        desc: "Preview your inventory slots.",
        keywords: "inventory hud backpack slots",
        default_pos: [0.02, 0.65],
    }
    PlayerPreview [Hud] {
        name: "Player Preview",
        desc: "Show your skin, armor and held item on the HUD.",
        keywords: "player preview player model preview skin hud",
        default_pos: [0.02, 0.30],
    }
    GuiBlur [Visuals] {
        name: "GUI Blur",
        desc: "Blur the world behind menus. Disabled with shader packs.",
        keywords: "gui blur gui blur menu background visuals",
        default_pos: [0.02, 0.65],
    }
    MotionBlur [Visuals] {
        name: "Motion Blur",
        desc: "Frame trails or directional blur. Disabled with shaders or Weak GPU mode.",
        keywords: "motion blur phosphor trails directional camera visuals",
        default_pos: [0.02, 0.65],
    }
    Skybox [Visuals] {
        name: "Custom Skybox",
        desc: "Custom sky panorama, rotation and brightness.",
        keywords: "custom skybox sky png jpg jpeg jfif webp bmp gif tga panorama stars clouds",
    }
    Viewmodel [Pvp, Visuals] {
        name: "Viewmodel",
        desc: "Adjust your first-person hand and held item.",
        keywords: "viewmodel hand item rotation position scale",
    }
    ColorCorrection [Visuals] {
        name: "Color Correction",
        desc: "Grade the world before the HUD. Disabled with shader packs.",
        keywords: "color correction contrast temperature saturation colors",
    }
    Hotbar [Pvp, Visuals] {
        name: "Custom Hotbar",
        desc: "Style the hotbar and animate slot selection.",
        keywords: "custom hotbar slots inventory selector",
    }
    CameraTweaks [Qol, Visuals] {
        name: "Camera Tweaks",
        desc: "Adjust F5 distance and shoulder position with collision checks.",
        keywords: "camera tweaks f5 third person shoulder view",
    }
    Nametags [Pvp, Visuals] {
        name: "Custom Nametags",
        desc: "Change label size, lettering and background.",
        keywords: "custom nametags names tags background font players",
    }
    // Keep the telemetry group together in the library.
    Speed [Hud, Pvp, Qol] {
        name: "Speed",
        desc: "Show horizontal or 3D movement speed in your preferred units.",
        keywords: "speed movement velocity blocks per second bps kph mph smooth vertical parkour hud text size background opacity font label",
        default_pos: [0.185, 0.11],
    }
    Direction [Hud, Qol] {
        name: "Direction",
        desc: "Check your compass heading, bearing and travel axis.",
        keywords: "direction compass heading bearing facing north south east west axis degrees hud text size background opacity font label",
        default_pos: [0.42, 0.03],
    }
    Biome [Hud, Qol] {
        name: "Biome",
        desc: "Show your current biome and dimension.",
        keywords: "biome location region overworld nether dimension biome id hud text size background opacity font label",
        default_pos: [0.015, 0.151],
    }
    WorldClock [Hud, Qol] {
        name: "World Clock",
        desc: "Read the server clock, world day and moon phase.",
        keywords: "world clock ingame time game ticks day moon phase server time hud text size background opacity font label",
        default_pos: [0.77, 0.11],
    }
    SessionTime [Hud, Qol] {
        name: "Session Timer",
        desc: "Track time spent in the current world or server.",
        keywords: "session timer playtime play time duration elapsed hours minutes seconds hud text size background opacity font label",
        default_pos: [0.77, 0.19],
    }
    HealthHud [Hud, Pvp, Qol] {
        name: "Health",
        desc: "Track your health, maximum health and absorption.",
        keywords: "health hp hearts max absorption warning pvp hud text size background opacity font label",
        default_pos: [0.35, 0.84],
    }
    Saturation [Hud, Pvp, Qol] {
        name: "Saturation",
        desc: "Read food and saturation levels with a low-food warning.",
        keywords: "saturation hunger food exhaustion nutrition low warning pvp hud text size background opacity font label",
        default_pos: [0.54, 0.84],
    }
    FrameTime [Hud, Qol] {
        name: "Frame Time",
        desc: "Monitor average and worst frame times in milliseconds.",
        keywords: "frame time frametime performance fps milliseconds lag spike worst slow hud text size background opacity font label",
        default_pos: [0.18, 0.185],
    }
    ItemCounter [Hud, Pvp] {
        name: "Item Counter",
        desc: "Track items in your inventory and hotbar.",
        keywords: "custom item counter inventory resources wool bedwars skywars iron gold diamond emerald arrows pearls blocks",
        default_pos: [1., 1.],
        default_anchor: HudAnchor::BottomRight,
    }
    KillEffects [Pvp, Visuals] {
        name: "Kill Effects",
        desc: "Local animations for player and optional animal eliminations.",
        keywords: "kill effects finishers cosmetics elimination death drone balloon ragdoll snap dust lightning bolt animals pets black hole coffin fishing tornado soul connection blossom pinata delete",
    }
    LookBack [Qol, Visuals] {
        name: "Look Back",
        desc: "Glance behind you or switch directly to a saved perspective.",
        keywords: "look back behind snaplook rear view perspective f5 camera hold toggle shoulder оглянуться камера назад",
    }
    NowPlaying [Hud, Qol] {
        name: "Now Playing",
        desc: "Show music from Windows and control playback in menus.",
        keywords: "now playing media music song player spotify playback album cover pause desktop музыка плеер трек",
        default_pos: [1., 0.27],
        default_anchor: HudAnchor::TopRight,
    }
    TabList [Hud, Qol] {
        name: "Tab List",
        desc: "Arrange the player list, ping display and server headers.",
        keywords: "tab list player roster latency columns rows heads players пинг таб игроки",
        default_pos: [0.5, 0.05],
    }
    Picture [Hud, Visuals] {
        name: "Picture HUD",
        desc: "Place a local image on your HUD.",
        keywords: "picture photo image logo png webp jpg картинки изображение фото",
        default_pos: [0.72, 0.14],
    }
    CustomText [Hud, Qol] {
        name: "Custom Text",
        desc: "Combine your text with live game values.",
        keywords: "custom text template label variables fps ping xyz clock текст шаблон надпись",
        default_pos: [0.34, 0.18],
    }
}

impl ModId {
    pub const fn is_readout(self) -> bool {
        matches!(self, ModId::Speed | ModId::Direction | ModId::Biome | ModId::WorldClock | ModId::SessionTime | ModId::HealthHud | ModId::Saturation | ModId::FrameTime)
    }

    pub const fn meta(self) -> ModMeta {
        self.entry().meta
    }

    pub const fn is_visual(self) -> bool {
        self.entry().visuals
    }

    pub const fn search_haystack(self) -> &'static str {
        self.entry().keywords
    }
}

struct Entry {
    meta: ModMeta,
    keywords: &'static str,
    visuals: bool,
}

/// Static metadata for a built-in mod.
#[derive(Clone, Copy, Debug)]
pub struct ModMeta {
    pub id: ModId,
    pub name: &'static str,
    pub desc: &'static str,
    pub is_hud: bool,
    pub cat_hud: bool,
    pub cat_pvp: bool,
    pub cat_qol: bool,
    pub default_pos: [f32; 2],
    pub default_anchor: HudAnchor,
    pub default_enabled: bool,
    /// If set, this mod is automatically locked/blocked whenever connected to a host
    /// matching this domain suffix (e.g. `"hypixel.net"`).
    pub blocked_suffix: Option<&'static str>,
}

impl ModMeta {
    const fn new(
        id: ModId,
        name: &'static str,
        desc: &'static str,
        cat_hud: bool,
        cat_pvp: bool,
        cat_qol: bool,
    ) -> Self {
        Self {
            id,
            name,
            desc,
            is_hud: cat_hud,
            cat_hud,
            cat_pvp,
            cat_qol,
            default_pos: [0., 0.],
            default_anchor: HudAnchor::TopLeft,
            default_enabled: false,
            blocked_suffix: None,
        }
    }
}

/// Filter category tabs on the Mods page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModCategory {
    All,
    Favorites,
    Enabled,
    Hud,
    Pvp,
    Visuals,
    Qol,
}

impl ModCategory {
    pub const ALL: [ModCategory; 7] = [
        ModCategory::All,
        ModCategory::Favorites,
        ModCategory::Enabled,
        ModCategory::Hud,
        ModCategory::Pvp,
        ModCategory::Visuals,
        ModCategory::Qol,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            ModCategory::All => "All mods",
            ModCategory::Favorites => "Favorites",
            ModCategory::Enabled => "Enabled",
            ModCategory::Hud => "HUD",
            ModCategory::Pvp => "PvP",
            ModCategory::Visuals => "Visuals",
            ModCategory::Qol => "Quality of Life",
        }
    }

    pub fn matches(self, id: ModId, rt: &OverlayRuntime, host: &str) -> bool {
        if !rt.library().includes(id) {return false;}
        let entry = id.entry();
        let m = entry.meta;
        match self {
            ModCategory::All => true,
            ModCategory::Favorites => rt.store.prefs.favorites.contains(&id),
            ModCategory::Enabled => rt.is_mod_active(id, host),
            ModCategory::Hud => m.cat_hud,
            ModCategory::Pvp => m.cat_pvp,
            ModCategory::Visuals => entry.visuals,
            ModCategory::Qol => m.cat_qol,
        }
    }
}

/// Anchor corner/edge used to keep HUD layouts consistent across 720p/1080p/1440p/4K resizes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HudAnchor {
    #[default]
    TopLeft,
    TopRight,
    MiddleRight,
    BottomLeft,
    BottomRight,
    Center,
}

// Older stores put the retired screenshots ID in several different collections.
// Drop only that key and keep rejecting other unknown IDs so future stores are safe.
pub(super) fn read_mod_map<'de,D,V>(deserializer:D) -> Result<std::collections::BTreeMap<ModId,V>,D::Error>
where D:serde::Deserializer<'de>, V:Deserialize<'de> {
    let entries=std::collections::BTreeMap::<String,V>::deserialize(deserializer)?;
    entries.into_iter().filter(|(k,_)| k!="screenshots").map(|(key,value)| {
        let id=ModId::deserialize(serde::de::value::StringDeserializer::<D::Error>::new(key))?;
        Ok((id,value))
    }).collect()
}

pub(super) fn read_mod_set<'de,D:serde::Deserializer<'de>>(deserializer:D)
    -> Result<std::collections::BTreeSet<ModId>,D::Error> {
    Vec::<String>::deserialize(deserializer)?.into_iter().filter(|k| k!="screenshots")
        .map(|key|ModId::deserialize(serde::de::value::StringDeserializer::<D::Error>::new(key))).collect()
}
