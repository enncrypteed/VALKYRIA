//! Local wardrobe and fitting room. Only equipped items are saved.
use super::{
    AvatarRequest, DARK_INK, HitAction, HitRegion, INK, INK_2, OverlayInput, OverlayUiState, WHITE,
    canvas::Canvas,
    catalog,
    motion::{alpha, mix},
};
use crate::{
    overlay_state::{ModId, OverlayMode, OverlayPage, OverlayRuntime, OverlayTelemetry, rgb_u8},
    screens::ScreenTexture,
};

pub const FITTING_ATLAS: u64 = u64::from_be_bytes(*b"VlkFit01");
pub const FITTING_TILE: usize = 256;
pub type FittingTiles = [Option<Item>; 9];
const FILTERS: [(usize, &str); 6] = [
    (7, "New"), (0, "All"), (5, "Capes"), (1, "Wings"), (2, "Back"), (3, "Hats"),
];

pub const ATLAS: u64 = u64::from_be_bytes(*b"VlkWear1");
const START: u16 = 1200;
type Color = [f32; 4];
type Rect = [f32; 4];
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Item {
    Aurora,
    Seraph,
    Monarch,
    Mochi,
    Koi,
    Ivory,
    Cinder,
    Raven,
    Rose,
    Summit,
    Ember,
    Tide,
    Poppy,
    Solstice,
    Wisteria,
    Lotus,
    Bells,
    Hanami,
    Frostbite,
    Sunbird,
    Mantis,
    Voidfin,
    Honeycomb,
    Moonmoth,
    Coral,
    Thunder,
    Evergreen,
    Prism,
    Batwing,
    Sakura,
    Eclipse,
    Kitsune,
    Glacier,
    Lantern,
    Nebula,
    Toadstool,
    Kraken,
    Sandstorm,
    Snowfox,
    Bonsai,
    Tempest,
    Starfall,
    Crown,
    FoxEars,
    Sprout,
    Halo,
    Headphones,
    Antlers,
    Wizard,
    Axolotl,
    Duskwing,
    Pitch,
    Blackout,
    Gossamer,
    Duplex,
    Fledgling,
    Serpent,
    Fallen,
    Ascend,
    Singularity,
    Fracture,
    Lucky,
    Receipt,
    Offline,
    Onyx,
    Porcelain,
    Egg,
    Battery,
    Detour,
    Shades,
    Sardine,
    Loading,
    Heaven,
    Cherub,
    NightCherub,
    Obsidian,
    PearlBow,
    Ribbon,
    NoirBow,
    LoveSpecs,
    WhiteSteel,
    Blame,
    StarCross,
    RedDigits,
    Sleep,
    Risk,
    Daydream,
    Adore,
    Coronation,
    Rift,
    Mercy,
    NightRose,
    Spades,
    FourLeaf,
    Snowfall,
    Silk,
    Widow,
    Chapel,
    RiskPaper,
    Honor,
    VioletPeak,
    BlankStare,
    Balance,
    Amethyst,
    BlueMoon,
    Blink,
    IceDigits,
    BlackTie,
    BlueCave,
    Lilies,
    Doodle,
    InfinityIce,
    LonelyStar,
    Infinity,
    Bunny,
    BloodMoon,
    Midnight,
    Voyage,
    Indigo,
    SixSeven,
    RoseSky,
    PinkTie,
    RainCode,
    Cathedral,
    GoldLeaf,
    KingBlade,
    StormSigil,
    MuchWow,
    Checkpoint,
    ExtraLife,
    TapeDeck,
    PocketFrog,
    LavaLamp,
    GameOver,
    CatNap,
    BitSword,
    GhostTrain,
    SnackRun,
    Meteor,
    ArcadeCar,
    NeonKoi,
    BossKey,
    BitCastle,
    StayOffline,
    ThornHeart,
    LunarMoth,
    BlackLotus,
    Halberd,
    TwoRavens,
    Unchained,
    SilverFang,
    CrownOfThorns,
    PaleSwan,
    Spinal,
    SunDial,
    CathedralKey,
    Veiled,
    BlackSails,
    Ouroboros,
    SnowLeopard,
    NightExpress,
    EmberFalls,
    KyotoRain,
    DeepDive,
    BlossomBridge,
    WinterCabin,
    SunkenCity,
    RocketLaunch,
    ShatteredSky,
    SandSea,
    PinkDawn,
    FireTower,
    WhaleSong,
    Windmill,
    PolarLight,
    LostTemple,
    Yurei,
    VoidBloom,
    AstralKnight,
    LastEmber,
    PingTimeout,
    BlueScreen,
    OneHP,
    Away,
    BlindLuck,
    BrokenBed,
    DeadEyes,
    RainCity,
    Ronin,
    FrostRune,
    PlumRain,
    Origami,
    Local01, Local02, Local03, Local04, Local05, Local06, Local07, Local08, Local09, Local10, Local11, Local12,
    BunnyPack, Kickflip, Rotor, Amp, Nocturne, TrailPack, NightBlade, SleepFox, Reaper,
    PandaPack, Swallowtail, BucketHat, Longbow, IvoryFan, Lapin, CourierBag, Parasol, CardHat,
    TapePlayer, RookWing, PilotCap, TwinSteel, PaperFlight, SaucerHat, PenguinBag, CrescentStaff, KittenCap, NineEleven,
    Print001, Print002, Print003, Print004, Print005, Print006, Print007, Print008,
    Print009, Print010, Print011, Print012, Print013, Print014, Print015, Print016,
    Print017, Print018, Print019, Print020, Print021, Print022, Print023, Print024,
    Print025, Print026, Print027, Print028, Print029, Print030, Print031, Print032,
    Print033, Print034, Print035, Print036, Print037, Print038, Print039, Print040,
    Print041, Print042, Print043, Print044, Print045, Print046, Print047, Print048,
    Print049, Print050, Print051, Print052, Print053, Print054, Print055, Print056,
    Print057, Print058, Print059, Print060, Print061, Print062, Print063, Print064,
    Print065, Print066, Print067, Print068, Print069, Print070, Print071, Print072,
    Print073, Print074, Print075, Print076, Print077, Print078, Print079, Print080,
    Print081, Print082, Print083, Print084, Print085, Print086, Print087, Print088,
    Print089, Print090, Print091, Print092, Print093, Print094, Print095, Print096,
    Print097, Print098, Print099, Print100, Print101, Print102, Print103, Print104,
    Print105, Print106,
}
use Item::*;
include!("collection.rs");
pub const BUNDLED_PRINT:usize = LOCAL_PRINT + LOCAL_CAPES.len();
pub const ATLAS_HEIGHT:usize = 768 + (ITEMS.len()+COLLECTION.len()).div_ceil(16)*48;
const PORTRAIT_V:f32 = 768. / ATLAS_HEIGHT as f32;
pub fn bundled() -> impl Iterator<Item=Item> + Clone { COLLECTION.iter().map(|row|row.0) }

pub const ITEMS: [Item; 192] = [
    Aurora, Seraph, Monarch, Mochi, Koi, Ivory, Cinder, Raven, Rose, Summit, Ember, Tide, Poppy,
    Solstice, Wisteria, Lotus, Bells, Hanami,
    Frostbite, Sunbird, Mantis, Voidfin, Honeycomb, Moonmoth, Coral, Thunder, Evergreen, Prism, Batwing, Sakura,
    Eclipse, Kitsune, Glacier, Lantern, Nebula, Toadstool, Kraken, Sandstorm, Snowfox, Bonsai, Tempest, Starfall,
    Crown, FoxEars, Sprout, Halo, Headphones, Antlers, Wizard, Axolotl, Duskwing,
    Pitch, Blackout, Gossamer, Duplex, Fledgling,
    Serpent, Fallen, Ascend, Singularity, Fracture, Lucky, Receipt, Offline,
    Onyx, Porcelain, Egg, Battery, Detour, Shades, Sardine, Loading,
    Heaven, Cherub, NightCherub, Obsidian, PearlBow, Ribbon, NoirBow,
    LoveSpecs, WhiteSteel, Blame, StarCross, RedDigits, Sleep, Risk,
    Daydream, Adore, Coronation, Rift, Mercy, NightRose, Spades,
    FourLeaf, Snowfall, Silk, Widow, Chapel, RiskPaper, Honor,
    VioletPeak, BlankStare, Balance, Amethyst, BlueMoon, Blink, IceDigits,
    BlackTie, BlueCave, Lilies, Doodle, InfinityIce, LonelyStar, Infinity,
    Bunny, BloodMoon, Midnight, Voyage, Indigo, SixSeven, RoseSky,
    PinkTie, RainCode, Cathedral, GoldLeaf, KingBlade, StormSigil, MuchWow,
    Checkpoint, ExtraLife, TapeDeck, PocketFrog, LavaLamp, GameOver,
    CatNap, BitSword, GhostTrain, SnackRun, Meteor, ArcadeCar,
    NeonKoi, BossKey, BitCastle, StayOffline, ThornHeart, LunarMoth,
    BlackLotus, Halberd, TwoRavens, Unchained, SilverFang, CrownOfThorns,
    PaleSwan, Spinal, SunDial, CathedralKey, Veiled, BlackSails,
    Ouroboros, SnowLeopard, NightExpress, EmberFalls, KyotoRain, DeepDive,
    BlossomBridge, WinterCabin, SunkenCity, RocketLaunch, ShatteredSky, SandSea,
    PinkDawn, FireTower, WhaleSong, Windmill, PolarLight, LostTemple,
    Yurei, VoidBloom, AstralKnight, LastEmber, PingTimeout, BlueScreen,
    OneHP, Away, BlindLuck, BrokenBed, DeadEyes, RainCity,
    Ronin, FrostRune, PlumRain, Origami,
];
pub type Outfit = [Option<Item>; 3];

fn read_slots<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[Outfit;3], D::Error> {
    let rows = <[Vec<Option<Item>>;3] as serde::Deserialize>::deserialize(d)?;
    let mut result = [[None;3];3];
    for (outfit,row) in result.iter_mut().zip(rows) {
        if !(2..=3).contains(&row.len()) { return Err(serde::de::Error::custom("Invalid outfit")); }
        outfit[..row.len()].copy_from_slice(&row);
        if outfit[1].is_some_and(Item::retired) {
            outfit[1] = None;
        }
    }
    Ok(result)
}
/// Shared local equipment. A fitting-room selection is never a committed outfit.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SavedWardrobe {
    #[serde(deserialize_with = "read_slots")]
    pub slots: [Outfit; 3],
    pub index: usize,
    #[serde(deserialize_with = "read_owned",serialize_with="write_owned")]
    pub owned: [bool; ITEMS.len()],
    pub credits: u16,
}
// Legacy ownership masks validate the save format. All current items are available.
fn write_owned<S:serde::Serializer>(owned:&[bool; ITEMS.len()],s:S)->Result<S::Ok,S::Error> {
    serde::Serialize::serialize(&owned[..],s)
}
fn read_owned<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[bool; ITEMS.len()], D::Error> {
    let old = <Vec<bool> as serde::Deserialize>::deserialize(d)?;
    if !matches!(old.len(), 6 | 12 | 18 | 50 | 51 | 72 | 128) && old.len() != ITEMS.len() {
        return Err(serde::de::Error::custom("Unexpected wardrobe size"));
    }
    Ok([true; ITEMS.len()])
}
impl Default for SavedWardrobe {
    fn default() -> Self {
        Self {
            slots: [[None; 3]; 3],
            index: 0,
            credits: START,
            owned: [true; ITEMS.len()],
        }
    }
}
impl SavedWardrobe {
    fn valid(&self) -> bool {
        self.index < 3
            && self.slots.iter().all(|slot| {
                slot.iter()
                    .enumerate()
                    .all(|(i, item)| item.is_none_or(|v| v.slot() == i))
            })
    }
    pub fn load(root: &std::path::Path) -> std::io::Result<Self> {
        let path = root.join("wardrobe.json");
        match std::fs::read(path) {
            Ok(raw) => {
                let saved: Self = serde_json::from_slice(&raw)?;
                if !saved.valid() {
                    return Err(std::io::Error::other("Invalid local wardrobe"));
                }
                Ok(saved)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self, root: &std::path::Path) -> std::io::Result<()> {
        if !self.valid() {
            return Err(std::io::Error::other("Invalid local wardrobe"));
        }
        valkyria_core::storage::atomic_write(
            &root.join("wardrobe.json"),
            &serde_json::to_vec_pretty(self)?,
        )
    }
}

// Separate from the stable built-in IDs, ownership list and network catalog.
pub const LOCAL_CAPES: [Item; 12] = [Local01, Local02, Local03, Local04, Local05, Local06, Local07, Local08, Local09, Local10, Local11, Local12];
pub const LOCAL_PRINT: usize = 144;
pub const GEAR: [Item; 28] = [
    TapePlayer, RookWing, PilotCap, TwinSteel, PaperFlight, SaucerHat, PenguinBag, CrescentStaff, KittenCap,
    PandaPack, Swallowtail, BucketHat, Longbow, IvoryFan, Lapin, CourierBag, Parasol, CardHat,
    BunnyPack, Kickflip, Rotor, Amp, Nocturne, TrailPack, NightBlade, SleepFox, Reaper, NineEleven];

impl Item {
    pub fn bundled_index(self)->Option<usize> {
        (self as usize).checked_sub(Print001 as usize)
            .filter(|&i|COLLECTION.get(i).is_some_and(|row|row.0==self))
    }
    pub fn local_index(self) -> Option<usize> {
        (self as usize).checked_sub(Local01 as usize)
            .filter(|&i| LOCAL_CAPES.get(i) == Some(&self))
    }

    pub fn modeled_wing(self) -> bool {
        matches!(self, Nocturne | Swallowtail | IvoryFan | RookWing | PaperFlight)
    }

    pub fn modeled_hat(self) -> bool {
        matches!(self, Rotor | SleepFox | BucketHat | Lapin | CardHat | PilotCap | SaucerHat | KittenCap)
    }

    pub fn back_gear(self) -> bool {
        matches!(self, BunnyPack | Kickflip | Amp | TrailPack | NightBlade | Reaper | PandaPack | Longbow | CourierBag | Parasol | TapePlayer | TwinSteel | PenguinBag | CrescentStaff | NineEleven)
    }
    pub fn tile(self) -> usize {
        if let Some(i)=self.bundled_index(){return ITEMS.len()+i;}
        const GEAR_TILES: [Item; GEAR.len()] = [
            Ouroboros, StormSigil, KingBlade, GoldLeaf, Balance, VioletPeak, Coronation, Fracture, Hanami,
            ArcadeCar, Indigo, KyotoRain, EmberFalls, NeonKoi, BossKey, BitCastle, BitSword, GhostTrain,
            BlueMoon, CathedralKey, Blink, CrownOfThorns, SilverFang, BrokenBed, Unchained, ShatteredSky, PaleSwan, Snowfall];
        if let Some(i) = GEAR.iter().position(|&v| v == self) {
            return GEAR_TILES[i] as usize;
        }
        // Retired tiles can host new artwork, but their saved IDs stay reserved.
        const FREE: [Item; 12] = [BlueCave, InfinityIce, Infinity, LastEmber,
            RainCity, DeadEyes, FrostRune, PlumRain, Origami, Yurei, LostTemple, WinterCabin];
        self.local_index().map_or(self as usize, |i| FREE[i] as usize)
    }

    pub fn retired(self) -> bool {
        matches!(self,
            BlueCave | InfinityIce | Infinity | LastEmber | RainCity | DeadEyes |
            FrostRune | PlumRain | Origami | Yurei | LostTemple | WinterCabin |
            Ouroboros | BlueMoon | CathedralKey | Blink | CrownOfThorns |
            SilverFang | BrokenBed | Unchained |
            ShatteredSky | PaleSwan | ArcadeCar | Indigo | KyotoRain | EmberFalls |
            NeonKoi | BossKey | BitCastle | BitSword | GhostTrain | StormSigil |
            KingBlade | GoldLeaf | Balance | VioletPeak | Coronation | Fracture |
            Hanami | Snowfall | VoidBloom |
            Sleep | Daydream | Chapel | Amethyst | Lilies |
            Ivory | Wisteria | Serpent | WhiteSteel | StarCross | FourLeaf |
            Honor | BloodMoon | SixSeven | ThornHeart | LunarMoth | TwoRavens |
            SunDial | DeepDive | NightExpress | BlossomBridge | SunkenCity |
            RocketLaunch | SandSea | PinkDawn | WhaleSong | Windmill | PolarLight |
            BlindLuck | Ronin)
    }
    pub fn cape(self) -> Option<usize> {
        if let Some(i)=self.bundled_index(){return Some(BUNDLED_PRINT+i);}
        match self {
            Mochi => Some(0),
            Koi => Some(1),
            Ivory => Some(2),
            Summit => Some(3),
            Ember => Some(4),
            Tide => Some(5),
            Poppy => Some(6),
            Solstice => Some(7),
            Wisteria => Some(8),
            Lotus => Some(9),
            Bells => Some(10),
            Hanami => Some(11),
            Eclipse => Some(12),
            Kitsune => Some(13),
            Glacier => Some(14),
            Lantern => Some(15),
            Nebula => Some(16),
            Toadstool => Some(17),
            Kraken => Some(18),
            Sandstorm => Some(19),
            Snowfox => Some(20),
            Bonsai => Some(21),
            Tempest => Some(22),
            Starfall => Some(23),
            Serpent => Some(24),
            Fallen => Some(25),
            Ascend => Some(26),
            Singularity => Some(27),
            Fracture => Some(28),
            Lucky => Some(29),
            Receipt => Some(30),
            Offline => Some(31),
            item if item as usize >= Local01 as usize => item.local_index().map(|i| LOCAL_PRINT + i),
            item if item as usize >= WhiteSteel as usize => Some(32+item as usize-WhiteSteel as usize),
            _ => None,
        }
    }
    pub fn feather(self) -> bool { matches!(self,Heaven|Cherub|NightCherub) }
    pub fn compact_wing(self) -> bool {
        matches!(self,Pitch|Blackout|Gossamer|Duplex|Fledgling|Obsidian)
    }
    pub fn garden(self) -> bool {
        self.cape().is_some_and(|id| (6..12).contains(&id))
    }
    pub fn slot(self) -> usize {
        if self.back_gear() { return 1; }
        if self.modeled_hat() || matches!(self,Crown | FoxEars | Sprout | Halo | Headphones | Antlers | Wizard | Axolotl | Onyx | Porcelain | Egg | Battery | Detour | Shades | Sardine | Loading | PearlBow | Ribbon | NoirBow | LoveSpecs) { 2 } else { usize::from(self.cape().is_some()) }
    }
    pub fn details(self) -> (&'static str, [u8; 3]) {
        match self {
            Aurora => ("Aurora", [170, 131, 255]),
            Seraph => ("Seraph", [245, 206, 124]),
            Monarch => ("Monarch", [246, 144, 63]),
            Mochi => ("Mochi", [246, 164, 188]),
            Koi => ("Koi", [109, 189, 241]),
            Ivory => ("Ivory", [211, 208, 198]),
            Cinder => ("Cinder", [240, 75, 71]),
            Raven => ("Raven", [145, 138, 209]),
            Rose => ("Rose", [246, 151, 192]),
            Summit => ("Summit", [156, 141, 255]),
            Ember => ("Ember", [246, 111, 63]),
            Tide => ("Tide", [81, 180, 220]),
            Poppy => ("Poppy", [255, 103, 111]),
            Solstice => ("Solstice", [255, 203, 85]),
            Wisteria => ("Wisteria", [185, 146, 255]),
            Lotus => ("Lotus", [241, 128, 187]),
            Bells => ("Snowdrop", [174, 228, 190]),
            Hanami => ("Hanami", [255, 167, 174]),
            Frostbite => ("Frostbite", [140, 230, 255]),
            Sunbird => ("Sunbird", [255, 144, 64]),
            Mantis => ("Mantis", [153, 231, 97]),
            Voidfin => ("Voidfin", [162, 130, 255]),
            Honeycomb => ("Honeycomb", [255, 198, 80]),
            Moonmoth => ("Moonmoth", [178, 197, 255]),
            Coral => ("Coral", [255, 139, 123]),
            Thunder => ("Thunder", [102, 202, 255]),
            Evergreen => ("Evergreen", [67, 206, 148]),
            Prism => ("Prism", [252, 157, 255]),
            Batwing => ("Batwing", [150, 111, 201]),
            Sakura => ("Sakura", [255, 156, 206]),
            Eclipse => ("Eclipse", [255, 189, 96]),
            Kitsune => ("Kitsune", [255, 114, 80]),
            Glacier => ("Glacier", [155, 228, 255]),
            Lantern => ("Lantern", [255, 148, 57]),
            Nebula => ("Nebula", [190, 128, 255]),
            Toadstool => ("Toadstool", [255, 96, 87]),
            Kraken => ("Kraken", [70, 213, 203]),
            Sandstorm => ("Sandstorm", [241, 191, 109]),
            Snowfox => ("Snowfox", [232, 248, 255]),
            Bonsai => ("Bonsai", [112, 212, 135]),
            Tempest => ("Tempest", [102, 138, 252]),
            Starfall => ("Starfall", [255, 229, 141]),
            Crown => ("Crown", [255, 212, 108]),
            FoxEars => ("Fox Ears", [255, 141, 67]),
            Sprout => ("Sprout", [176, 237, 103]),
            Halo => ("Halo", [255, 249, 153]),
            Headphones => ("Headphones", [164, 142, 255]),
            Antlers => ("Antlers", [215, 138, 90]),
            Wizard => ("Wizard", [156, 130, 255]),
            Axolotl => ("Axolotl", [255, 142, 190]),
            Duskwing => ("Duskwing", [56, 221, 202]),
            Pitch => ("Pitch Black", [133, 133, 150]),
            Blackout => ("Dark Matter", [167, 139, 250]),
            Gossamer => ("Silk Web", [215, 233, 255]),
            Duplex => ("Split Tone", [246, 242, 236]),
            Fledgling => ("Fledgling", [250, 247, 237]),
            Serpent => ("Coiled Blade", [229, 230, 244]),
            Fallen => ("Afterimage", [166, 171, 193]),
            Ascend => ("Negative", [251, 246, 238]),
            Singularity => ("Singularity", [147, 130, 191]),
            Fracture => ("Blue Ruin", [87, 159, 254]),
            Lucky => ("Lucky Break", [137, 207, 153]),
            Receipt => ("Job Application", [251, 247, 234]),
            Offline => ("Triptych", [228, 87, 99]),
            Onyx => ("Onyx Horns", [184, 174, 200]),
            Porcelain => ("Ivory Horns", [255, 238, 218]),
            Egg => ("Sunny Side", [255, 191, 50]),
            Battery => ("1% Left", [255, 85, 102]),
            Detour => ("Road Work", [255, 119, 66]),
            Shades => ("Deal With It", [115, 149, 229]),
            Sardine => ("Fish Out", [114, 190, 212]),
            Loading => ("Buffering", [176, 197, 239]),
            Heaven => ("Angel Wings", [203, 206, 222]),
            Cherub => ("Cherub", [203, 206, 222]),
            NightCherub => ("Night Cherub", [203, 206, 222]),
            Obsidian => ("Baby Dragon", [203, 206, 222]),
            PearlBow => ("White Bow", [255, 170, 203]),
            Ribbon => ("Pink Bow", [255, 170, 203]),
            NoirBow => ("Black Bow", [203, 206, 222]),
            LoveSpecs => ("Heart Glasses", [255, 170, 203]),
            WhiteSteel => ("White Steel", [203, 206, 222]),
            Blame => ("I Blame U", [203, 206, 222]),
            StarCross => ("Cross Stars", [203, 206, 222]),
            RedDigits => ("Red Numbers", [255, 103, 111]),
            Sleep => ("Zzz", [203, 206, 222]),
            Risk => ("No Risk", [203, 206, 222]),
            Daydream => ("Dreamy Skies", [255, 170, 203]),
            Adore => ("I Adore U", [203, 206, 222]),
            Coronation => ("Crown Print", [255, 191, 97]),
            Rift => ("Glitch", [153, 120, 239]),
            Mercy => ("Angel Black", [203, 206, 222]),
            NightRose => ("Black Rose", [203, 206, 222]),
            Spades => ("Ace of Spades", [203, 206, 222]),
            FourLeaf => ("Clover", [103, 222, 155]),
            Snowfall => ("Winter Moon", [104, 181, 255]),
            Silk => ("White Waves", [203, 206, 222]),
            Widow => ("Spiderweb", [203, 206, 222]),
            Chapel => ("Cathedral Glass", [255, 103, 111]),
            RiskPaper => ("Paper Risk", [203, 206, 222]),
            Honor => ("Honor", [203, 206, 222]),
            VioletPeak => ("Purple Storm", [153, 120, 239]),
            BlankStare => ("Blank Face", [203, 206, 222]),
            Balance => ("Yin Yang", [203, 206, 222]),
            Amethyst => ("Amethyst", [153, 120, 239]),
            BlueMoon => ("Blue Moon", [104, 181, 255]),
            Blink => ("Blink", [203, 206, 222]),
            IceDigits => ("Ice Numbers", [203, 206, 222]),
            BlackTie => ("Black Ribbon", [203, 206, 222]),
            BlueCave => ("Dragon Cave", [104, 181, 255]),
            Lilies => ("Water Lilies", [203, 206, 222]),
            Doodle => ("Doodle", [203, 206, 222]),
            InfinityIce => ("Infinity Ice", [203, 206, 222]),
            LonelyStar => ("Solo Star", [203, 206, 222]),
            Infinity => ("Infinity", [203, 206, 222]),
            Bunny => ("Bunny", [255, 170, 203]),
            BloodMoon => ("Crimson Moon", [255, 103, 111]),
            Midnight => ("Midnight", [203, 206, 222]),
            Voyage => ("Sea Ship", [104, 181, 255]),
            Indigo => ("Indigo Waves", [153, 120, 239]),
            SixSeven => ("6 7", [203, 206, 222]),
            RoseSky => ("Pink Sky", [255, 170, 203]),
            PinkTie => ("Pink Ribbon", [255, 170, 203]),
            RainCode => ("Matrix", [103, 222, 155]),
            Cathedral => ("Gothic", [203, 206, 222]),
            GoldLeaf => ("Gold Clover", [255, 191, 97]),
            KingBlade => ("Royal Sword", [255, 191, 97]),
            StormSigil => ("Blue Sigil", [104, 181, 255]),
            MuchWow => ("Doge", [255, 191, 97]),
            Checkpoint => ("Checkpoint", [255, 152, 91]),
            ExtraLife => ("Extra Life", [255, 71, 117]),
            TapeDeck => ("Tape Deck", [229, 152, 254]),
            PocketFrog => ("Pocket Frog", [137, 203, 81]),
            LavaLamp => ("Lava Lamp", [251, 138, 61]),
            GameOver => ("Game Over", [86, 241, 152]),
            CatNap => ("Cat Nap", [253, 230, 152]),
            BitSword => ("Bit Sword", [91, 233, 239]),
            GhostTrain => ("Ghost Train", [151, 188, 247]),
            SnackRun => ("Snack Run", [246, 185, 96]),
            Meteor => ("Meteor", [241, 107, 84]),
            ArcadeCar => ("Arcade Car", [255, 107, 165]),
            NeonKoi => ("Neon Koi", [83, 233, 223]),
            BossKey => ("Boss Key", [238, 180, 57]),
            BitCastle => ("Bit Castle", [132, 154, 255]),
            StayOffline => ("Stay Offline", [176, 144, 255]),
            ThornHeart => ("Thorn Heart", [255, 50, 92]),
            LunarMoth => ("Lunar Moth", [146, 218, 202]),
            BlackLotus => ("Black Lotus", [225, 85, 72]),
            Halberd => ("Halberd", [162, 182, 204]),
            TwoRavens => ("Two Ravens", [219, 32, 51]),
            Unchained => ("Unchained", [174, 130, 254]),
            SilverFang => ("Silver Fang", [181, 234, 255]),
            CrownOfThorns => ("Crown of Thorns", [211, 152, 68]),
            PaleSwan => ("Pale Swan", [219, 224, 255]),
            Spinal => ("Spinal", [153, 170, 218]),
            SunDial => ("Sundial", [236, 170, 57]),
            CathedralKey => ("Cathedral Key", [238, 186, 144]),
            Veiled => ("Veiled", [135, 175, 202]),
            BlackSails => ("Black Sails", [146, 164, 213]),
            Ouroboros => ("Ouroboros", [103, 214, 144]),
            SnowLeopard => ("Snow Leopard", [222, 243, 255]),
            NightExpress => ("Night Express", [255, 209, 110]),
            EmberFalls => ("Ember Falls", [236, 116, 37]),
            KyotoRain => ("Kyoto Rain", [243, 95, 123]),
            DeepDive => ("Deep Dive", [54, 226, 232]),
            BlossomBridge => ("Blossom Bridge", [243, 147, 171]),
            WinterCabin => ("Winter Cabin", [130, 190, 241]),
            SunkenCity => ("Sunken City", [39, 196, 194]),
            RocketLaunch => ("Rocket Launch", [255, 135, 61]),
            ShatteredSky => ("Shattered Sky", [199, 149, 251]),
            SandSea => ("Sand Sea", [233, 194, 133]),
            PinkDawn => ("Pink Dawn", [252, 172, 195]),
            FireTower => ("Fire Tower", [251, 116, 51]),
            WhaleSong => ("Whale Song", [66, 168, 234]),
            Windmill => ("Windmill", [232, 189, 91]),
            PolarLight => ("Polar Light", [106, 250, 179]),
            LostTemple => ("Lost Temple", [145, 218, 169]),
            Yurei => ("Yūrei", [247, 72, 40]),
            VoidBloom => ("Void Bloom", [56, 194, 255]),
            AstralKnight => ("Astral Knight", [215, 212, 203]),
            LastEmber => ("Last Ember", [244, 100, 36]),
            PingTimeout => ("999 ms", [255, 61, 88]),
            BlueScreen => ("Blue Screen", [98, 135, 255]),
            OneHP => ("1 HP", [235, 26, 69]),
            Away => ("AFK", [234, 216, 175]),
            BlindLuck => ("Blind Luck", [245, 141, 175]),
            BrokenBed => ("Broken Bed", [255, 83, 84]),
            DeadEyes => ("Dead Eyes", [250, 49, 63]),
            RainCity => ("Rain City", [252, 131, 213]),
            Ronin => ("Ronin", [229, 42, 47]),
            FrostRune => ("Frost Rune", [170, 239, 255]),
            PlumRain => ("Plum Rain", [236, 100, 118]),
            Origami => ("Origami", [236, 203, 127]),
            TapePlayer => ("Boombox", [121, 121, 125]),
            RookWing => ("Rook Wings", [88, 88, 92]),
            PilotCap => ("Snow Goggles", [198, 198, 202]),
            TwinSteel => ("Twin Blades", [157, 157, 161]),
            PaperFlight => ("Paper Wings", [226, 226, 230]),
            SaucerHat => ("Flying Saucer", [169, 169, 173]),
            PenguinBag => ("Penguin Pack", [134, 134, 138]),
            CrescentStaff => ("Moon Staff", [173, 173, 177]),
            KittenCap => ("Tuxedo Cat", [104, 104, 108]),
            NineEleven => ("911 GT3", [46, 47, 53]),
            PandaPack => ("Panda Pack", [169, 167, 168]),
            Swallowtail => ("Ink Moth", [104, 104, 116]),
            BucketHat => ("Bucket Hat", [99, 100, 107]),
            Longbow => ("Ash Bow", [160, 160, 169]),
            IvoryFan => ("Snow Dove", [218, 221, 227]),
            Lapin => ("Bunny Beanie", [236, 232, 224]),
            CourierBag => ("Messenger", [98, 99, 102]),
            Parasol => ("Parasol", [205, 202, 199]),
            CardHat => ("Ace Hat", [128, 129, 135]),
            BunnyPack => ("Bunny Pack", [253, 156, 194]),
            Kickflip => ("Skateboard", [154, 155, 163]),
            Rotor => ("Propeller", [187, 185, 182]),
            Amp => ("Black Guitar", [102, 101, 109]),
            Nocturne => ("Nocturne", [83, 83, 89]),
            TrailPack => ("Trail Pack", [252, 160, 63]),
            NightBlade => ("Night Katana", [170, 61, 65]),
            SleepFox => ("Fox Nap", [250, 128, 60]),
            Reaper => ("Moon Scythe", [193, 214, 254]),
            Local01 => ("Local 01", [125, 202, 255]),
            Local02 => ("Local 02", [125, 202, 255]),
            Local03 => ("Local 03", [125, 202, 255]),
            Local04 => ("Local 04", [125, 202, 255]),
            Local05 => ("Local 05", [125, 202, 255]),
            Local06 => ("Local 06", [125, 202, 255]),
            Local07 => ("Local 07", [125, 202, 255]),
            Local08 => ("Local 08", [125, 202, 255]),
            Local09 => ("Local 09", [125, 202, 255]),
            Local10 => ("Local 10", [125, 202, 255]),
            Local11 => ("Local 11", [125, 202, 255]),
            Local12 => ("Local 12", [125, 202, 255]),
            print => (COLLECTION[print.bundled_index().expect("missing catalog row")].1,[163,155,228]),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ImportCape,
    DeleteCape,
    Filter(usize),
    Try(Item),
    Wear(Item),
    Reset,
    Done,
    Orbit,
    Outfit(i8),
    Clear,
    Slot(usize),
}
#[derive(Clone, Debug)]
pub struct Wardrobe {
    fitting: Option<f64>,
    returning: Option<(f64, f32)>,
    grid: super::scroll_grid::Scroll,
    first_row: usize,
    track_drag: Option<f32>,
    saved: SavedWardrobe,
    local: LocalLibrary,
    next_read: f64,
    pending_save: bool,
    save_error: bool,
    credits: u16,
    equipped: Outfit,
    selected: Item,
    trying: bool,
    filter: usize,
    yaw: f32,
    pitch: f32,
    target: f32,
    zoom: f32,
    drag: Option<[f32; 2]>,
    last: Option<f64>,
    time: f64,
    changed: f64,
}
impl Default for Wardrobe {
    fn default() -> Self {
        Self {
            fitting: None,
            returning: None,
            grid: Default::default(),
            first_row: 0,
            track_drag: None,
            saved: SavedWardrobe::default(),
            local: LocalLibrary::default(),
            next_read: 0.,
            pending_save: false,
            save_error: false,
            credits: START,
            equipped: [None; 3],
            selected: Mochi,
            trying: true,
            filter: 5,
            yaw: 174.,
            pitch: 6.,
            target: 174.,
            zoom: 1.,
            drag: None,
            last: None,
            time: 0.,
            changed: -1.,
        }
    }
}
#[derive(Clone, Debug, Default)]
struct LocalLibrary {
    available: [bool; LOCAL_CAPES.len()],
    request: Option<LocalAction>,
    busy: bool,
    confirm: Option<Item>,
    message: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub enum LocalAction {
    Import,
    Delete(usize),
}

fn in_category(item: Item, filter: usize) -> bool {
    if item.retired() { return false; }
    match filter {
        0 => true,
        1..=3 => item.cape().is_none() && item.slot() + 1 == filter,
        5 => item.cape().is_some(),
        7 => (item as usize) >= Checkpoint as usize,
        _ => false,
    }
}

/// Each category has a fixed order. Imported capes are merged at read time.
fn catalog_for(filter: usize) -> &'static [Item] {
    use std::sync::OnceLock;
    static CATEGORIES: [OnceLock<Vec<Item>>; FILTERS.len()] =
        [const { OnceLock::new() }; FILTERS.len()];
    let Some(index) = FILTERS.iter().position(|&(id, _)| id == filter) else {
        return &[];
    };
    CATEGORIES[index].get_or_init(|| {
        let (first, second) = if matches!(filter, 0 | 1 | 5) {
            (ITEMS.as_slice(), GEAR.as_slice())
        } else {
            (GEAR.as_slice(), ITEMS.as_slice())
        };
        first.iter().chain(second).copied().chain(bundled())
            .filter(|&item| in_category(item, filter))
            .collect()
    })
}

impl Wardrobe {
    fn import_label(&self) -> &'static str {
        if self.local.busy { "Loading..." } else { "Import cape" }
    }

    fn delete_label(&self) -> &'static str {
        if self.local.confirm == Some(self.selected) { "Confirm" } else { "Delete" }
    }

    pub fn local_request(&mut self) -> Option<LocalAction> {
        self.local.request.take()
    }

    pub fn local_result(&mut self, available: [bool; LOCAL_CAPES.len()], result: Result<Option<usize>, &'static str>) {
        self.local.available = available;
        self.local.busy = false;
        self.local.message = result.as_ref().err().copied();
        self.check_local_slots();
        if let Ok(Some(index)) = result {
            self.filter = 5;
            self.select(LOCAL_CAPES[index]);
        } else if self.selected.local_index().is_some_and(|i| !available[i]) {
            self.filter = 5;
            self.select(self.equipped[1].unwrap_or(Mochi));
            self.trying = false;
        }
    }

    fn check_local_slots(&mut self) {
        for slot in self.saved.slots.iter_mut().chain(std::iter::once(&mut self.equipped)) {
            if slot[1].and_then(Item::local_index).is_some_and(|i| !self.local.available[i]) {
                slot[1] = None;
            }
        }
    }

    fn visible(&self) -> impl Iterator<Item = Item> + '_ {
        let local = LOCAL_CAPES.into_iter().zip(self.local.available)
            .filter_map(|(item, available)| (available && matches!(self.filter, 0 | 5)).then_some(item));
        local.chain(catalog_for(self.filter).iter().copied())
    }

    pub fn enter_scene(&mut self, now: f64) {
        self.first_row = 0;
        self.open_fitting();
        self.fitting = Some(now);
        self.returning = None;
        self.yaw = -16.;
        self.target = -16.;
        self.pitch = 7.;
    }
    pub fn approach(&self, now: f64, reduced: bool) -> Option<f32> {
        let start = self.fitting?;
        if let Some((at, from)) = self.returning {
            let t = ((now - at) / 0.42).clamp(0., 1.) as f32;
            return Some(if reduced {
                0.
            } else {
                from * (1. - t * t * (3. - 2. * t))
            });
        }
        let t = if reduced {
            1.
        } else {
            ((now - start) / 0.54).clamp(0., 1.) as f32
        };
        Some(t * t * (3. - 2. * t))
    }
    pub fn open_fitting(&mut self) {
        if let Some(item) = self.equipped[1].or(self.equipped[0]).or(self.equipped[2]) {
            self.filter = if item.cape().is_some() { 5 } else { item.slot()+1 };
            self.select(item);
        } else if self.shows(self.selected) {
            self.select(self.selected);
        }
        self.trying = false;
        self.drag = None;
        self.zoom = 1.;
        self.target = if self.equipped[0].is_none() && self.equipped[1].is_none() {
            12.
        } else {
            161.
        };
        if self.fitting.is_none(){self.yaw=self.target;}
        else{self.target=self.yaw+(self.target-self.yaw+180.).rem_euclid(360.)-180.;}
    }

    /// Orbit the same world actor from the title scene, including uncommitted try-ons.
    pub fn scene_view(&self)->Option<(Outfit,[f32;3])>{
        self.fitting?;
        let outfit=if self.returning.is_some(){self.equipped}else{self.preview()};
        Some((outfit,[self.yaw,self.pitch,self.zoom]))
    }

    pub fn equipped(&self) -> Outfit {
        self.equipped
    }

    pub fn sync_local(&mut self, root: &std::path::Path, now: f64) {
        if self.pending_save {
            self.saved.slots[self.saved.index] = self.equipped;
            self.saved.credits = self.credits;
            if self.save_error && now < self.next_read {
                return;
            }
            self.save_error = self.saved.save(root).is_err();
            self.pending_save = self.save_error;
            self.next_read = now + 1.;
        } else if now >= self.next_read {
            self.next_read = now + 1.;
            match SavedWardrobe::load(root) {
                Ok(mut saved) => {
                    self.save_error = false;
                    for slot in &mut saved.slots {
                        if slot[1].and_then(Item::local_index).is_some_and(|i| !self.local.available[i]) {
                            slot[1] = None;
                            self.pending_save = true;
                        }
                    }
                    if saved != self.saved {
                        self.equipped = saved.slots[saved.index];
                        self.credits = saved.credits;
                        self.saved = saved;
                        self.check_local_slots();
                        if let Some(item) = self.equipped[1].or(self.equipped[0]).or(self.equipped[2]) {
                            self.filter = if item.cape().is_some() { 5 } else { item.slot()+1 };
                            self.select(item);
                        }
                        self.trying = false;
                    }
                }
                Err(_) => self.save_error = true,
            }
        }
    }
    fn shows(&self, item: Item) -> bool {
        if let Some(i) = item.local_index() {
            return self.local.available[i] && matches!(self.filter, 0 | 5);
        }
        in_category(item, self.filter)
    }

    // Portrait prints use three columns. Wide accessories use two.
    fn fitting_grid(&self) -> (usize, usize) {
        if self.filter == 5 { (3, 2) } else { (2, 3) }
    }

    fn max_row(&self) -> usize {
        let (cols, rows) = self.fitting_grid();
        self.visible().count().div_ceil(cols).saturating_sub(rows)
    }

    // Keep an explicit try-on active while the user scrolls past it.
    fn keep_selection_visible(&mut self) {
        if self.fitting.is_none() || self.trying { return; }
        let page = self.fitting_tiles();
        if !page[..6].contains(&Some(self.selected)) && let Some(item) = page[0] {
            self.selected = item;
            self.local.confirm = None;
        }
    }

    fn fitting_tiles(&self) -> FittingTiles {
        let (cols, _) = self.fitting_grid();
        let mut tiles = [None; 9];
        let first = self.first_row.min(self.max_row()) * cols;
        for (slot, item) in tiles[..6].iter_mut().zip(self.visible().skip(first)) {
            *slot = Some(item);
        }
        tiles[6..].copy_from_slice(&self.equipped);
        tiles
    }
    fn preview(&self) -> Outfit {
        let mut outfit = self.equipped;
        if self.trying {
            outfit[self.selected.slot()] = Some(self.selected);
        }
        outfit
    }
    pub(crate) fn leave(&mut self) {
        self.local.confirm = None;
        self.fitting = None;
        self.returning = None;
        self.track_drag = None;
        self.grid = Default::default();
        self.drag = None;
        self.last = None;
    }
    fn select(&mut self, item: Item) {
        self.local.confirm = None;
        self.selected = item;
        let index = self.visible()
            .position(|v| v == item)
            .unwrap_or(0);
        let row = index / 3;
        self.grid.target = self
            .grid
            .target
            .clamp(row.saturating_sub(1) as f32, row as f32);
        let (cols, rows) = self.fitting_grid();
        let row = index / cols;
        self.first_row = self
            .first_row
            .clamp(row.saturating_sub(rows - 1), row)
            .min(self.max_row());
        self.trying = true;
        self.changed = self.time;
        self.zoom = 1.;
        self.pitch = 6.;
        let angle = if matches!(item,PearlBow|Ribbon|NoirBow){165.}else if item.slot()==2 { 16. } else if item.slot()==1 { 174. } else { 159. };
        self.target = self.yaw + (angle - self.yaw + 180.).rem_euclid(360.) - 180.;
    }
    pub(super) fn request(&mut self, now: f64, reduced: bool) -> AvatarRequest {
        let dt = (now - self.last.replace(now).unwrap_or(now)).clamp(0., 0.08);
        if !reduced {
            self.time += dt;
        }
        self.yaw += (self.target - self.yaw)
            * if reduced {
                1.
            } else {
                1. - (-12. * dt as f32).exp()
            };
        let t = if reduced { 0. } else { self.time };
        AvatarRequest {
            id: ModId::SkinLayers,
            outfit: Some(self.preview()),
            fitting_tiles: self.fitting.map(|_| self.fitting_tiles()),
            equipped_cape: None,
            time: t,
            jump_start: None,
            speed: 0,
            yaw: self.yaw,
            pitch: self.pitch,
            zoom: (if self.fitting.is_some() {
                1.
            } else {
                self.zoom
            }) * if self.preview()[0]==Some(Heaven) {0.76} else if self.preview()[0].is_some() {
                0.84
            } else if self.preview()[2].is_some() {
                0.96
            } else {
                1.08
            },
            head: false,
            custom: true,
            strength: 0.65,
            account_only: false,
            cape_motion: [0.; 3],
            layer_depth: 0.,
            impact: None,
            finisher: None,
            animal: false,
        }
    }
}
impl OverlayRuntime {
    pub fn exit_title_overlay(&mut self, now: f64) {
        if self.wardrobe.returning.is_some() {
            return;
        }
        if let Some(from) = self.wardrobe.approach(now, false)
            && !self.store.prefs.reduce_motion
            && from > 0.
        {
            self.wardrobe.returning = Some((now, from));
            self.wardrobe.drag = None;
            self.wardrobe.track_drag = None;
            self.invalidate();
        } else {
            self.close();
        }
    }
    pub fn finish_fitting_exit(&mut self, now: f64) -> bool {
        if self.wardrobe.returning.is_some()
            && self.wardrobe.approach(now, self.store.prefs.reduce_motion) == Some(0.)
        {
            self.close();
            return true;
        }
        false
    }
}
pub(super) fn apply(rt: &mut OverlayRuntime, a: Action, i: &OverlayInput<'_>) {
    if rt.page != OverlayPage::Wardrobe || rt.mode != OverlayMode::Menu {
        return;
    }
    let s = &mut rt.wardrobe;
    if a != Action::DeleteCape { s.local.confirm = None; }
    s.local.message = None;
    match a {
        Action::ImportCape if !s.local.busy => {
            if s.local.available.iter().all(|&v| v) {
                s.local.message = Some("12 full. Delete a local cape");
            } else {
                s.local.request = Some(LocalAction::Import);
                s.local.busy = true;
            }
        }
        Action::DeleteCape if !s.local.busy => {
            let item = s.selected;
            let Some(i) = item.local_index() else { return };
            if s.equipped[1] == Some(item) || s.saved.slots.iter().any(|slot| slot[1] == Some(item)) {
                s.local.message = Some("Remove from outfits first");
                s.local.confirm = None;
            } else if s.local.confirm == Some(item) {
                s.local.request = Some(LocalAction::Delete(i));
                s.local.confirm = None;
                s.local.busy = true;
            } else {
                s.local.confirm = Some(item);
            }
        }
        Action::Done => {
            rt.exit_title_overlay(i.now_secs);
            return;
        }
        Action::Filter(f) if FILTERS.iter().any(|&(id, _)| id == f) => {
            s.filter = f;
            if !s.shows(s.selected) {
                let first = s.visible().next();
                if let Some(item) = first {
                    s.select(item);
                }
            } else {
                s.select(s.selected);
            }
        }
        Action::Try(item) if s.shows(item) => s.select(item),
        Action::Wear(item) if item == s.selected && s.shows(item) && !s.local.busy => {
            let slot = item.slot();
            s.equipped[slot] = if s.equipped[slot] == Some(item) {
                None
            } else {
                Some(item)
            };
            s.trying = false;
            s.changed = s.time;
        }
        Action::Slot(slot) if slot < 3 => {
            let item = s.equipped[slot].unwrap_or([Aurora, Mochi, Crown][slot]);
            s.filter = if item.cape().is_some() { 5 } else { slot + 1 };
            s.select(item);
        }
        Action::Reset => {
            *s = Wardrobe { local: s.local.clone(), ..Default::default() };
        }
        Action::Clear => {
            s.equipped = [None; 3];
            s.trying = false;
        }
        Action::Outfit(step) => {
            s.saved.slots[s.saved.index] = s.equipped;
            s.saved.index = (s.saved.index as i32 + step as i32)
                .rem_euclid(s.saved.slots.len() as i32) as usize;
            s.equipped = s.saved.slots[s.saved.index];
            s.open_fitting();
        }
        Action::Orbit if i.left_pressed => {
            s.drag = Some([i.mouse_x, i.mouse_y]);
            s.target = s.yaw;
        }
        _ => return,
    }
    if matches!(
        a,
        Action::Wear(_) | Action::Reset | Action::Clear | Action::Outfit(_)
    ) {
        s.pending_save = true;
        s.save_error = false;
    }
    s.keep_selection_visible();
    rt.invalidate();
}
pub(super) fn input(rt: &mut OverlayRuntime, ui: &OverlayUiState, i: &OverlayInput<'_>) -> bool {
    let s = &mut rt.wardrobe;
    if rt.mode != OverlayMode::Menu || rt.page != OverlayPage::Wardrobe {
        s.leave();
        return false;
    }
    if s.returning.is_some() {
        return true;
    }
    if s.fitting.is_some() && i.escape_pressed {
        rt.exit_title_overlay(i.now_secs);
        return true;
    }
    if i.left_released || !i.left_down || i.escape_pressed {
        s.drag = None;
        s.track_drag = None;
    }
    if s.fitting.is_some()
        && let Some([x, y, w, h]) = ui.scroll_area
        && s.max_row() > 0
    {
        let scale = h / FIT_GRID_H;
        let max = s.max_row() as f32;
        let thumb = fit_thumb(s, h, scale);
        if i.left_pressed
            && (x + w - 15. * scale..x + w).contains(&i.mouse_x)
            && (y..y + h).contains(&i.mouse_y)
        {
            let delta = i.mouse_y - y - (h - thumb) * s.first_row as f32 / max;
            s.track_drag = Some(if (0.0..=thumb).contains(&delta) {
                delta
            } else {
                thumb * 0.5
            });
        }
        if let Some(grab) = s.track_drag {
            s.first_row = ((i.mouse_y - y - grab) * max / (h - thumb))
                .round()
                .clamp(0., max) as usize;
            s.keep_selection_visible();
            rt.invalidate();
            return true;
        }
    }
    if s.fitting.is_some()
        && i.scroll_delta != 0
        && ui.scroll_area.is_some_and(|[x, y, w, h]| {
            (x..x + w).contains(&i.mouse_x) && (y..y + h).contains(&i.mouse_y)
        })
    {
        s.first_row = (s.first_row as i32 - i.scroll_delta.signum() as i32)
            .clamp(0, s.max_row() as i32) as usize;
        s.keep_selection_visible();
        rt.invalidate();
        return true;
    }
    if s.fitting.is_none() && s.grid.input(&ui.wardrobe_grid, i, true) {
        rt.invalidate();
        return true;
    }
    if i.scroll_delta != 0
        && ui.hits.iter().any(|h| {
            h.action == HitAction::Wardrobe(Action::Orbit) && h.contains(i.mouse_x, i.mouse_y)
        })
    {
        s.zoom = (s.zoom + i.scroll_delta as f32 * 0.1).clamp(0.7, 1.65);
    } else if let Some([x, y]) = s.drag {
        s.yaw += (i.mouse_x - x) * 0.85;
        s.target = s.yaw;
        // Keep the virtual camera above the floor when turning the outfit.
        s.pitch = (s.pitch + (i.mouse_y - y) * 0.12).clamp(2., 14.);
        s.drag = Some([i.mouse_x, i.mouse_y]);
    } else {
        return false;
    }
    rt.invalidate();
    true
}

fn hit(ui: &mut OverlayUiState, [x, y, w, h]: Rect, a: Action, m: [f32; 2]) -> bool {
    let r = HitRegion::new([x, y, w, h], HitAction::Wardrobe(a));
    let hot = r.contains(m[0], m[1]);
    ui.hits.push(r);
    hot
}
fn label(c: &mut Canvas<'_>, [x, y, w, h]: Rect, size: f32, text: &str, color: Color) {
    let size = size.min(size * w / c.measure(size, true, c.modern_menu, text).max(1.));
    c.text_centered_in(x, y, w, h, size, true, c.modern_menu, text, color, false);
}
// Accent buttons select their foreground from the actual fill, including in Light.
fn button_label(
    c: &mut Canvas<'_>,
    r: Rect,
    size: f32,
    text: &str,
    fill: Option<Color>,
    fallback: Color,
) {
    let light = c.light;
    if fill.is_some() {
        c.light = false;
    }
    label(
        c,
        r,
        size,
        text,
        fill.map(catalog::on_fill).unwrap_or(fallback),
    );
    c.light = light;
}
fn texture(c: &mut Canvas<'_>, x: f32, y: f32, [w, h]: [f32; 2], mut uv: Rect) {
    uv[1] += 0.5 / (ATLAS_HEIGHT as f32);
    uv[3] -= 0.5 / (ATLAS_HEIGHT as f32);
    uv[0] += 0.5 / 768.;
    uv[2] -= 0.5 / 768.;
    c.current_list_mut(ScreenTexture::DynamicUiIcon(ATLAS))
        .push_textured_rect(x - w * 0.5, y - h * 0.5, w, h, uv, WHITE);
}
fn tile_uv(idx: usize) -> Rect {
    let x = (idx % 16 * 48) as f32;
    let y = (768 + idx / 16 * 48) as f32;
    [x/768.,y/(ATLAS_HEIGHT as f32),(x+48.)/768.,(y+48.)/(ATLAS_HEIGHT as f32)]
}
include!("fitting.rs");

pub(super) fn draw(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    [x, y, w, h]: Rect,
    m: [f32; 2],
    s: f32,
) {
    let state = &rt.wardrobe;
    let accent = catalog::accent(rt);
    let muted = if c.light { DARK_INK } else { WHITE };
    let card = super::native::Theme::new(rt).card;
    let reduced = rt.store.prefs.reduce_motion;
    let t = if reduced { 0. } else { state.time as f32 };
    ui.live_preview = !reduced;
    let gap = 12. * s;
    let right = (w * 0.34).min(390. * s);
    let rx = x + w - right;
    let cx = rx + right * 0.5;
    let left = w - right - 18. * s;
    let top = y + 52. * s;
    let head = 39. * s;
    wardrobe_tabs(c, ui, state, [x, y, left, head], m, s, reduced);
    let outfit_bar = [rx, y, right, head];
    c.panel(outfit_bar, 10. * s, s, alpha(card, 0.85), alpha(muted, 0.10));

    let reset = [rx + right - 78. * s, y + 4. * s, 74. * s, head - 8. * s];
    let hot = hit(ui, reset, Action::Reset, m);
    c.panel(
        reset,
        7. * s,
        s,
        alpha(muted, if hot { 0.16 } else { 0.06 }),
        [0.; 4],
    );
    label(c, reset, 14. * s, "Reset", if hot { WHITE } else { INK_2 });
    let local = state.selected.local_index().is_some();
    let space = right - 86.*s;
    let width = if local { space * 0.58 } else { space };
    fit_button(c,ui,m,[rx+4.*s,y+4.*s,width,head-8.*s],Action::ImportCape,state.import_label(),false,s);
    if local {
        fit_button(c,ui,m,[rx+8.*s+width,y+4.*s,space-width-4.*s,head-8.*s],Action::DeleteCape,state.delete_label(),false,s);
    }
    let cols = 3;
    let count = state.visible().count();
    let ch = ((y + h - top - 134. * s) * 0.5).max(64. * s);
    let viewport = 2. * ch + gap;
    ui.live_preview |= ui.wardrobe_grid.begin(
        &state.grid,
        [x, top, left, viewport],
        2,
        count.div_ceil(cols),
        s,
        state.filter as u64,
        tel.elapsed_secs,
        reduced,
    );
    let cw = (left - ui.wardrobe_grid.gutter() - 2. * gap) / 3.;
    let offset = ui.wardrobe_grid.offset;
    let first = ui.hits.len();
    let mark = c.vertex_mark();
    let ready = tel.avatar.available;
    // The two-row viewport can intersect a third row during smooth scrolling.
    let first_item = offset.floor() as usize * cols;
    for (i, item) in state.visible().enumerate().skip(first_item).take(3 * cols) {
        let tx = x + (cw + gap) * (i % cols) as f32;
        let ty = top + (ch + gap) * ((i / cols) as f32 - offset);
        if ty + ch <= top || ty >= top + viewport {
            continue;
        }
        let idx = item.tile();
        let (name, rgb) = item.details();
        let tint = rgb_u8(rgb, 1.);
        let r = [tx, ty, cw, ch];
        let hot = hit(ui, r, Action::Try(item), m) && (top..top + viewport).contains(&m[1]);
        let focus = ui.motion.settings_hover(idx, hot);
        let on = state.selected == item;
        let worn = state.equipped[item.slot()] == Some(item);
        let base = mix(card, tint, 0.045 + 0.07 * focus);
        let edge = if on {
            accent
        } else {
            mix(alpha(muted, 0.13), alpha(tint, 0.80), focus)
        };
        c.panel(r, 15. * s, s, alpha(base, 0.93), edge);
        let mid = tx + cw * 0.5;
        let art = ch - 34. * s;
        let center = ty + art * 0.5;
        let radius = c.metrics.radius(15.) * s;
        c.push_solid(|d| {
            d.push_clipped_glow([mid, center], cw.min(art * 1.35) * 0.65, r, radius,
                alpha(tint, 0.15 + focus * 0.12));
            if on {
                d.push_rounded_border(tx, ty, cw, ch, radius, true, accent);
            }
        });
        if ready {
            let side = (art - 9. * s).min(cw - 12. * s);
            let shape = if item.cape().is_some() { [side * 0.625, side] } else { [side; 2] };
            texture(c, mid, center + 2. * s, shape, tile_uv(idx));
        }
        let sy=ty+art;
        let space = cw - if worn { 86.*s } else { 18.*s };
        label(c, [tx + 9.*s, sy, space, ch - art], 15.*s, name, WHITE);
        if worn {
            let pill=[tx+cw-68.*s,sy+(ch-art-22.*s)*0.5,60.*s,22.*s];
            c.panel(pill,7.*s,s,accent,[0.;4]);
            button_label(c,pill,12.*s,"Wearing",Some(accent),INK);
        }
    }
    super::scroll_grid::clip(c, ui, mark, first, top, top + viewport);
    ui.wardrobe_grid.bar(c, accent);
    {
        let sy = top + viewport + gap;
        let sh = (y + h - sy - 36. * s).max(0.);
        c.text(
            x,
            sy + 6. * s,
            16. * s,
            true,
            c.modern_menu,
            if state.save_error { "Save failed" } else {
                state.local.message.unwrap_or(if state.selected.local_index().is_some() {
                    "Your outfit  /  Local only"
                } else if state.trying { "Your outfit  /  Preview" } else { "Your outfit" })
            },
            WHITE,
            false,
        );
        let cw = (left - 2.*gap) / 3.;
        for (slot, title) in ["Wings", "Back", "Hat"].into_iter().enumerate() {
            let tx = x + slot as f32 * (cw + gap);
            let r = [tx, sy + 36. * s, cw, sh];
            let hot = hit(ui, r, Action::Slot(slot), m);
            c.panel(
                r,
                12. * s,
                s,
                alpha(card, 0.84),
                if hot { accent } else { alpha(muted, 0.13) },
            );
            let center = tx + cw * 0.5;
            let art = sh - 29. * s;
            if let Some(piece) = state.equipped[slot] {
                let idx = piece.tile();
                if ready {
                    texture(
                        c,
                        center,
                        r[1] + art * 0.5,
                        if piece.cape().is_some() { [art * 0.625, art] } else { [art.min(cw * 0.62); 2] },
                        tile_uv(idx),
                    );
                }
                label(
                    c,
                    [tx + 5. * s, r[1] + art, cw - 10. * s, 24. * s],
                    14. * s,
                    piece.details().0,
                    INK,
                );
            } else {
                super::icons::draw_icon(
                    c,
                    super::icons::IconKind::Plus,
                    center,
                    r[1] + art * 0.53,
                    22. * s,
                    if hot { accent } else { INK_2 },
                );
                label(c, [tx, r[1] + art, cw, 24. * s], 14. * s, title, INK_2);
            }
        }
    }
    let item = state.selected;
    let (name, rgb) = item.details();
    let tint = rgb_u8(rgb, 1.);
    let stage = [rx, top, right, y + h - top];
    let foot = y + h;
    let primary = [rx + gap, foot - 59. * s, right - 2. * gap, 46. * s];
    let modes = primary[1] - 6. * s;
    let stage_h = modes - top;
    let orbit = [rx, top, right, stage_h];
    hit(ui, orbit, Action::Orbit, m);
    let radius = 17. * s;
    c.panel(
        stage,
        radius,
        s,
        alpha(mix(card, tint, 0.048), 0.94),
        alpha(muted, 0.15),
    );
    let side = (stage_h - 68. * s).min(right - 4. * s);
    let cy = top + stage_h * 0.514;
    let flash = if reduced {
        0.
    } else {
        (1. - (state.time - state.changed) as f32 / 0.55)
            .clamp(0., 1.)
            .powi(2)
    };
    c.push_solid(|d| {
        d.push_clipped_glow(
            [cx, cy],
            right * 0.72,
            stage,
            radius,
            alpha(tint, 0.24 + 0.15 * flash),
        );
        // Opposed pools of light keep the outline readable on dark outfits.
        d.push_clipped_glow([cx-side*0.27,cy-side*0.24],side*0.54,stage,radius,
            alpha(mix(tint,WHITE,0.44),0.19+flash*0.1));
        d.push_clipped_glow([cx+side*0.32,cy+side*0.18],side*0.44,stage,radius,
            alpha([0.38,0.64,1.,1.],0.14));
        for n in 0..22 {
            let u = ((n * 67) % 103) as f32 / 103.;
            let v = ((n * 37) % 101) as f32 / 101.;
            let k = (t * 1.8 + n as f32).sin();
            d.push_circle(
                rx + right * (0.08 + 0.84 * u),
                cy + side * (v - 0.5) * 0.82 + k * 3. * s,
                (1.2 + 0.4 * k) * s,
                alpha(muted, 0.23 + 0.14 * k),
            );
        }
        let start = d.vertices.len();
        d.push_glow(cx, cy, side * 0.32, alpha(DARK_INK, 0.64));
        for v in &mut d.vertices[start..] {
            v.pos[1] = cy + side * 0.366 + (v.pos[1] - cy) * 0.13;
        }
    });
    if ready {
        texture(c, cx, cy, [side; 2], [0., 0., 1., PORTRAIT_V]);
    } else {
        label(c, orbit, 16. * s, "Loading outfit", INK_2);
    }
    label(
        c,
        [rx + 80. * s, top + 10. * s, right - 160. * s, 29. * s],
        14. * s,
        &format!("Outfit {}", state.saved.index + 1),
        INK,
    );
    for (dx, step, icon) in [(-62., -1, "<"), (38., 1, ">")] {
        let r = [cx + dx * s, top + 10. * s, 24. * s, 29. * s];
        let hot = hit(ui, r, Action::Outfit(step), m);
        label(c, r, 16. * s, icon, if hot { accent } else { INK_2 });
    }
    let clear = [rx + 12. * s, top + 10. * s, 64. * s, 29. * s];
    let hot = hit(ui, clear, Action::Clear, m);
    c.panel(clear, 9. * s, s, alpha(muted, if hot { 0.17 } else { 0.06 }), alpha(muted, 0.09));
    label(c, clear, 13.5 * s, "Clear", if hot { WHITE } else { INK_2 });
    let worn = state.equipped[item.slot()] == Some(item);
    let text = if worn { format!("Remove {name}") } else { format!("Wear {name}") };
    let hot = hit(ui,primary,Action::Wear(item),m);
    let fill=mix(accent,WHITE,if hot {0.12} else {0.});
    c.panel(primary, 10. * s, s, fill, alpha(muted, 0.10));
    button_label(
        c,
        [
            primary[0] + gap,
            primary[1],
            primary[2] - 2. * gap,
            primary[3],
        ],
        17. * s,
        &text,
        Some(fill),
        INK_2,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    fn open() -> OverlayRuntime {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.page = OverlayPage::Wardrobe;
        rt
    }
    fn act(rt: &mut OverlayRuntime, a: Action) {
        apply(rt, a, &OverlayInput::default());
    }
    #[test]
    fn local_wardrobe_previews_then_commits_and_protects_saved_slots() {
        let mut rt = open();
        let mut available = [false; LOCAL_CAPES.len()];
        act(&mut rt, Action::Wear(Mochi));
        let original = rt.wardrobe.equipped();
        act(&mut rt, Action::ImportCape);
        assert!(matches!(rt.wardrobe.local_request(), Some(LocalAction::Import)));
        rt.wardrobe.local_result(available, Ok(None));
        assert_eq!(rt.wardrobe.equipped(), original);
        rt.wardrobe.local_result(available, Err("Invalid image"));
        assert_eq!(rt.wardrobe.equipped(), original);
        available[0] = true;
        rt.wardrobe.local_result(available, Ok(Some(0)));
        assert_eq!(rt.wardrobe.preview()[1], Some(Local01));
        assert_eq!(rt.wardrobe.visible().next(), Some(Local01));
        assert_eq!(rt.wardrobe.equipped(), original);
        act(&mut rt, Action::Wear(Local01));
        assert_eq!(rt.wardrobe.equipped()[1], Some(Local01));
        act(&mut rt, Action::Outfit(1));
        act(&mut rt, Action::Try(Local01));
        act(&mut rt, Action::DeleteCape);
        assert_eq!(rt.wardrobe.local.message, Some("Remove from outfits first"));
        act(&mut rt, Action::Outfit(-1));
        act(&mut rt, Action::Wear(Local01));
        rt.wardrobe.saved.slots[0] = rt.wardrobe.equipped();
        act(&mut rt, Action::DeleteCape);
        assert!(rt.wardrobe.local_request().is_none());
        act(&mut rt, Action::DeleteCape);
        assert!(matches!(rt.wardrobe.local_request(), Some(LocalAction::Delete(0))));
        available[0] = false;
        rt.wardrobe.local_result(available, Ok(None));
        assert!(!rt.wardrobe.shows(Local01));
        assert_ne!(rt.wardrobe.selected, Local01);
    }

    #[test]
    fn local_wardrobe_tiles_only_use_unique_retired_coordinates() {
        let mut tiles = std::collections::HashSet::new();
        for item in GEAR.into_iter().chain(LOCAL_CAPES) {
            assert!(tiles.insert(item.tile()) && ITEMS[item.tile()].retired());
        }
        for (i,item) in bundled().enumerate() {
            assert_eq!(item.cape(), Some(BUNDLED_PRINT+i));
            assert_eq!(item.slot(),1);
            assert!(tiles.insert(item.tile()) && tile_uv(item.tile())[3] <= 1.);
            assert_eq!(serde_json::from_slice::<Item>(&serde_json::to_vec(&item).unwrap()).unwrap(),item);
        }
        for item in GEAR {
            assert_eq!(item.cape(), None);
            assert_eq!(item.slot() == 1, item.back_gear());
        }
        for (i, item) in LOCAL_CAPES.into_iter().enumerate() {
            assert!(ITEMS[item.tile()].retired());
            assert!(LOCAL_CAPES[..i].iter().all(|other| other.tile() != item.tile()));
            assert_eq!(item.cape(), Some(LOCAL_PRINT + i));
            assert_eq!(item.slot(), 1);
        }
    }

    fn scroll_catalog(rt: &mut OverlayRuntime, delta: i32) {
        let mut ui = OverlayUiState::default();
        ui.scroll_area = Some([100., 100., FIT_RIGHT, FIT_GRID_H]);
        let event = OverlayInput {
            mouse_x: 150.,
            mouse_y: 100. + FIT_GRID_H - 5.,
            scroll_delta: delta,
            ..Default::default()
        };
        assert!(input(rt, &ui, &event));
    }

    #[test]
    fn fitting_grid_reaches_every_item_and_preserves_equipment() {
        let mut rt = open();
        rt.wardrobe.enter_scene(0.);
        assert_eq!(rt.wardrobe.fitting_tiles()[0], Some(Mochi));
        act(&mut rt, Action::Wear(Mochi));
        let outfit = rt.wardrobe.equipped();
        for (filter, _) in FILTERS {
            act(&mut rt, Action::Filter(filter));
            rt.wardrobe.first_row = 0;
            let expected: Vec<_> = rt.wardrobe.visible().collect();
            let mut seen = Vec::new();
            loop {
                let tiles = rt.wardrobe.fitting_tiles();
                assert_eq!(&tiles[6..], &outfit);
                for &item in tiles[..6].iter().flatten() {
                    if !seen.contains(&item) { seen.push(item); }
                }
                let row = rt.wardrobe.first_row;
                scroll_catalog(&mut rt, -1);
                if row == rt.wardrobe.first_row { break; }
            }
            assert_eq!(seen, expected);
            assert_eq!(rt.wardrobe.equipped(), outfit);
            let last = *expected.last().unwrap();
            act(&mut rt, Action::Try(last));
            assert!(rt.wardrobe.fitting_tiles()[..6].contains(&Some(last)));
            act(&mut rt, Action::Try(expected[0]));
            assert_eq!(rt.wardrobe.first_row, 0);
        }
        let current = rt.wardrobe.filter;
        act(&mut rt, Action::Filter(6));
        assert_eq!(rt.wardrobe.filter, current);
    }

    #[test]
    fn fitting_grid_scrolling_keeps_try_on_and_wear_actions_in_sync() {
        let mut rt = open();
        rt.wardrobe.enter_scene(0.);
        for _ in 0..2 { scroll_catalog(&mut rt, -1); }
        let next = rt.wardrobe.fitting_tiles()[0].unwrap();
        assert_ne!(next, Mochi);
        assert_eq!(rt.wardrobe.selected, next);
        act(&mut rt, Action::Try(next));
        for _ in 0..2 { scroll_catalog(&mut rt, 1); }
        assert_eq!(rt.wardrobe.preview()[1], Some(next));
        assert_eq!(rt.wardrobe.equipped()[1], None);
        act(&mut rt, Action::Wear(next));
        assert_eq!(rt.wardrobe.equipped()[1], Some(next));
        assert_eq!(rt.wardrobe.selected, Mochi);
        for _ in 0..2 { scroll_catalog(&mut rt, -1); }
        assert_eq!(rt.wardrobe.selected, next);
        act(&mut rt, Action::Wear(next));
        assert_eq!(rt.wardrobe.equipped()[1], None);
    }

    #[test]
    fn fitting_panels_align_and_stay_inside_the_screen() {
        for (w, h) in [(640, 360), (854, 480), (1280, 720), (2560, 1385), (3440, 1440)] {
            let regions = fitting_glass_regions(w, h, 1.);
            assert_eq!(regions.len(), 2);
            let (left, right) = (regions[0], regions[1]);
            assert_eq!((left[1],left[3]), (right[1],right[3]));
            assert!(left[0] + left[2] < right[0]);
            assert!(right[0] + right[2] <= w && right[1] + right[3] <= h);
            assert!(fitting_glass_regions(w, h, 0.).is_empty());
        }
    }

    #[test]
    fn scrolling_the_scene_catalog_preserves_try_on_and_zoom() {
        let mut rt = open();
        rt.wardrobe.enter_scene(0.);
        let mut ui = OverlayUiState::default();
        ui.scroll_area = Some([100., 100., FIT_RIGHT, FIT_GRID_H]);
        let before = rt.wardrobe.preview();
        let last = (73 + COLLECTION.len()).div_ceil(3)-2;
        assert_eq!(rt.wardrobe.max_row(), last);
        for row in (1..=last).chain([last]) {
            assert!(input(
                &mut rt,
                &ui,
                &OverlayInput {
                    mouse_x: 150.,
                    mouse_y: 180.,
                    scroll_delta: -1,
                    ..Default::default()
                }
            ));
            assert_eq!(rt.wardrobe.first_row, row);
        }
        assert_eq!(before, rt.wardrobe.preview());
        assert_eq!(rt.wardrobe.zoom, 1.);
        assert!(input(
            &mut rt,
            &ui,
            &OverlayInput {
                mouse_x: 100. + FIT_RIGHT - 9.,
                mouse_y: 101.,
                left_pressed: true,
                left_down: true,
                ..Default::default()
            }
        ));
        assert_eq!(rt.wardrobe.first_row, 0);
    }
    #[test]
    fn title_approach_is_timed_and_escape_restores_the_menu() {
        let mut rt = open();
        rt.wardrobe.enter_scene(1.);
        assert_eq!(rt.wardrobe.approach(1., false), Some(0.));
        assert_eq!(rt.wardrobe.approach(1.27, false), Some(0.5));
        assert_eq!(rt.wardrobe.approach(1., true), Some(1.));
        assert_eq!(rt.wardrobe.approach(2., false), Some(1.));
        assert!(input(
            &mut rt,
            &OverlayUiState::default(),
            &OverlayInput {
                escape_pressed: true,
                now_secs: 2.,
                ..Default::default()
            }
        ));
        assert!(rt.is_open());
        assert_eq!(rt.wardrobe.approach(2.21, false), Some(0.5));
        assert!(rt.finish_fitting_exit(2.43));
        assert!(!rt.is_open());
        assert_eq!(rt.wardrobe.approach(3., false), None);
    }
    #[test]
    fn done_reverses_partial_entry_and_respects_reduced_motion() {
        let mut rt = open();
        rt.wardrobe.enter_scene(1.);
        apply(
            &mut rt,
            Action::Done,
            &OverlayInput {
                now_secs: 1.27,
                ..Default::default()
            },
        );
        assert_eq!(rt.wardrobe.approach(1.27, false), Some(0.5));
        rt.exit_title_overlay(1.4);
        assert!(rt.finish_fitting_exit(1.71));
        let mut rt = open();
        rt.store.prefs.reduce_motion = true;
        rt.wardrobe.enter_scene(0.);
        apply(
            &mut rt,
            Action::Done,
            &OverlayInput {
                now_secs: 1.,
                ..Default::default()
            },
        );
        assert!(!rt.is_open());
    }
    #[test]
    fn outfit_switch_keeps_equipment_and_discards_try_on() {
        let mut rt = open();
        act(&mut rt, Action::Try(Koi));
        act(&mut rt, Action::Wear(Koi));
        act(&mut rt, Action::Try(Mochi));
        act(&mut rt, Action::Outfit(-1));
        assert_eq!(rt.wardrobe.saved.index, 2);
        assert_eq!(rt.wardrobe.preview(), [None; 3]);
        act(&mut rt, Action::Outfit(1));
        assert_eq!(rt.wardrobe.preview(), [None, Some(Koi), None]);
        assert!(rt.wardrobe.pending_save);
    }
    #[test]
    fn garden_preserves_equipment_when_scrolling() {
        let mut rt = open();
        let data = SavedWardrobe::default();
        let mut old = serde_json::to_value(data).unwrap();
        old["owned"].as_array_mut().unwrap().truncate(12);
        let saved: SavedWardrobe = serde_json::from_value(old).unwrap();
        for item in ITEMS.into_iter().filter(|it| it.garden()) {
            assert!(saved.owned[item as usize]);
        }
        act(&mut rt, Action::Filter(5));
        act(&mut rt, Action::Try(Poppy));
        assert_eq!(rt.wardrobe.selected, Poppy);
        act(&mut rt, Action::Wear(Poppy));
        act(&mut rt, Action::Filter(0));
        let mut ui = OverlayUiState::default();
        ui.wardrobe_grid.begin(
            &rt.wardrobe.grid,
            [0., 0., 600., 300.],
            2,
            6,
            1.,
            0,
            1.,
            false,
        );
        for delta in [10, -10, -1] {
            assert!(input(
                &mut rt,
                &ui,
                &OverlayInput {
                    mouse_x: 20.,
                    mouse_y: 20.,
                    scroll_delta: delta,
                    ..Default::default()
                }
            ));
            assert_eq!(rt.wardrobe.selected, Poppy);
        }
        assert_eq!(rt.wardrobe.grid.target, 4.);
        assert_eq!(rt.wardrobe.equipped[1], Some(Poppy));
        assert_eq!(rt.wardrobe.credits, START);
    }
    #[test]
    fn six_item_save_clears_retired_ivory_and_retains_credits() {
        let saved:SavedWardrobe=serde_json::from_str(r#"{"slots":[[null,"Ivory"],[null,null],[null,null]],"index":0,"owned":[false,false,true,false,false,true],"credits":1200}"#).unwrap();
        assert_eq!(saved.slots[0][1], None);
        assert_eq!(saved.credits, 1200);
        assert!(saved.owned[Cinder as usize] && saved.owned[Summit as usize]);
    }
    #[test]
    fn equipped_only_is_shared_and_reloads_after_restart() {
        let root = std::env::temp_dir().join(format!(
            "valk-wardrobe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut rt = open();
        rt.wardrobe.sync_local(&root, 0.);
        act(&mut rt, Action::Try(Koi));
        rt.wardrobe.sync_local(&root, 1.);
        assert_eq!(rt.wardrobe.equipped(), [None; 3]);
        assert!(!root.join("wardrobe.json").exists());
        act(&mut rt, Action::Wear(Koi));
        rt.wardrobe.sync_local(&root, 1.1);
        let mut saved = SavedWardrobe::load(&root).unwrap();
        assert_eq!(saved.slots[0], [None, Some(Koi), None]);
        saved.slots[1] = [Some(Monarch), Some(Tide), None];
        saved.index = 1;
        saved.save(&root).unwrap();
        rt.wardrobe.sync_local(&root, 2.2);
        assert_eq!(rt.wardrobe.equipped(), saved.slots[1]);
        act(&mut rt, Action::Clear);
        rt.wardrobe.sync_local(&root, 2.3);
        let mut next = open();
        next.wardrobe.sync_local(&root, 0.);
        assert_eq!(next.wardrobe.equipped(), [None; 3]);
        assert_eq!(next.wardrobe.saved.slots[0], [None, Some(Koi), None]);
        assert_eq!(next.wardrobe.credits, START);
        std::fs::remove_file(root.join("wardrobe.json")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn retired_capes_clear_only_their_slot_and_leave_no_filter_entries() {
        let mut state = Wardrobe::default();
        for (filter, count) in [(0, 149+COLLECTION.len()), (5, 73+COLLECTION.len()), (6, 0), (2, 15), (7, 50+COLLECTION.len())] {
            state.filter = filter;
            assert_eq!(state.visible().count(), count);
        }
        for item in ITEMS.into_iter().filter(|item| item.retired()) {
            for filter in [0, 1, 3, 5, 6, 7] {
                state.filter = filter;
                assert!(!state.shows(item));
            }
            let mut saved = SavedWardrobe::default();
            saved.slots = [[Some(Heaven), Some(item), Some(LoveSpecs)],
                           [None, Some(MuchWow), None], [None, Some(item), None]];
            let data = serde_json::to_vec(&saved).unwrap();
            let loaded: SavedWardrobe = serde_json::from_slice(&data).unwrap();
            saved.slots[0][1] = None;
            saved.slots[2][1] = None;
            assert_eq!(saved, loaded);
        }
    }
    #[test]
    fn every_item_can_be_previewed_worn_and_removed_with_no_balance() {
        let mut rt=open();
        let before=rt.store.clone();
        rt.wardrobe.credits=0;
        act(&mut rt,Action::Filter(0));
        for item in ITEMS.into_iter().chain(GEAR).filter(|item| !item.retired()) {
            let prior=rt.wardrobe.equipped();
            act(&mut rt,Action::Try(item));
            assert_eq!(rt.wardrobe.equipped(),prior);
            act(&mut rt,Action::Wear(item));
            assert_eq!(rt.wardrobe.equipped()[item.slot()],Some(item));
            act(&mut rt,Action::Wear(item));
            assert_eq!(rt.wardrobe.equipped(),prior);
        }
        assert_eq!(rt.wardrobe.credits,0);
        assert_eq!(rt.store,before);
    }
    #[test]
    fn sidebar_opens_store_and_camera_input_is_scoped_to_the_portrait() {
        use super::super::{build_overlay_full_batches, handle_overlay_input};
        use crate::vanilla_hud::ScaledResolution;
        let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
        for (native, categories) in [(true, false), (false, true), (false, false)] {
            let mut rt = open();
            rt.page = OverlayPage::Mods;
            rt.store.prefs.native_menu = native;
            rt.store.prefs.sidebar_categories = Some(categories);
            rt.store.prefs.reduce_motion = true;
            let mut ui = OverlayUiState::default();
            let draw = |rt: &mut OverlayRuntime, ui: &mut OverlayUiState| {
                build_overlay_full_batches(
                    rt,
                    ui,
                    &OverlayTelemetry::default(),
                    ScaledResolution::new(854, 480, 0, false),
                    0.,
                    0.,
                    Some(&font),
                );
            };
            draw(&mut rt, &mut ui);
            let nav = ui
                .hits
                .iter()
                .find(|r| r.action == HitAction::NavPage(OverlayPage::Wardrobe))
                .unwrap();
            let mut input = OverlayInput {
                mouse_x: nav.x + nav.w * 0.5,
                mouse_y: nav.y + nav.h * 0.5,
                left_pressed: true,
                left_down: true,
                ..Default::default()
            };
            handle_overlay_input(&mut rt, &ui, &input, "");
            assert_eq!(rt.page, OverlayPage::Wardrobe);
            draw(&mut rt, &mut ui);
            let view = ui
                .hits
                .iter()
                .find(|r| r.action == HitAction::Wardrobe(Action::Orbit))
                .unwrap();
            input.mouse_x = view.x + view.w * 0.5;
            input.mouse_y = view.y + view.h * 0.5;
            handle_overlay_input(&mut rt, &ui, &input, "");
            input.left_pressed = false;
            input.mouse_x += 40.;
            handle_overlay_input(&mut rt, &ui, &input, "");
            assert!(rt.wardrobe.yaw > 0.);
            input.left_down = false;
            input.scroll_delta = 1;
            handle_overlay_input(&mut rt, &ui, &input, "");
            assert!(rt.wardrobe.zoom > 1.);
            input.mouse_x = 1.;
            handle_overlay_input(&mut rt, &ui, &input, "");
            assert_eq!(rt.wardrobe.zoom, 1.1);
        }
    }

    #[test]
    fn reduced_motion_and_leaving_the_page_stop_the_preview() {
        let mut rt = open();
        rt.store.prefs.reduce_motion = true;
        act(&mut rt, Action::Filter(1));
        act(&mut rt, Action::Try(Aurora));
        let req = super::super::avatar_request(&mut rt, 1.).unwrap();
        assert!((req.yaw - 159.).abs() < 0.01);
        assert_eq!(req, super::super::avatar_request(&mut rt, 2.).unwrap());
        rt.page = OverlayPage::Mods;
        assert!(super::super::avatar_request(&mut rt, 3.).is_none());
    }
}

#[test]
fn pixel_collection_migrates_all_previous_slots_and_roundtrips() {
    let source=serde_json::json!({"index":1,"credits":1200,"owned":vec![true;18],
        "slots":[["Raven","Hanami"],[null,"Koi"],[null,null]]});
    let mut state:SavedWardrobe=serde_json::from_value(source).unwrap();
    assert_eq!(state.slots[0], [Some(Raven),None,None]);
    assert!(state.owned.iter().all(|b|*b));
    state.slots[1]=[Some(Moonmoth),Some(Bonsai),Some(Sprout)];
    assert!(state.valid());
    let saved=serde_json::to_string(&state).unwrap();
    assert_eq!(serde_json::from_str::<SavedWardrobe>(&saved).unwrap(),state);
    assert_eq!(ITEMS.iter().filter(|i|i.slot()==2).count(),20);
    for (i,item) in ITEMS.iter().enumerate(){assert_eq!(*item as usize,i);}
}

#[test]
fn legacy_fifty_piece_save_keeps_batwing_and_three_equipped_slots() {
    let v=serde_json::json!({"index":0,"credits":1200,"owned":vec![true;50],
        "slots":[["Batwing","Eclipse","Crown"],[null,null,null],[null,null,null]]});
    let state:SavedWardrobe=serde_json::from_value(v).unwrap();
    assert!(state.valid());
    assert_eq!(state.slots[0], [Some(Batwing),Some(Eclipse),Some(Crown)]);
    assert!(state.owned[Duskwing as usize]);
}

#[test]
fn afterhours_migrates_all_previous_gear_and_stays_within_the_atlas() {
    let v=serde_json::json!({"index":0,"credits":1200,"owned":vec![true;51],
        "slots":[["Duskwing","Glacier","Headphones"],[null,null,null],[null,null,null]]});
    let saved:SavedWardrobe=serde_json::from_value(v).unwrap();
    assert_eq!(saved.slots[0], [Some(Duskwing),Some(Glacier),Some(Headphones)]);
    let state=Wardrobe{filter:7,..Default::default()};
    assert_eq!(ITEMS.iter().filter(|&&i|state.shows(i)).count(),22);
    for item in ITEMS {
        let [x,y,r,b]=tile_uv(item as usize);
        assert!(x>=0. && y>=PORTRAIT_V && r<=1. && b<=1.);
    }
}

#[test]
fn wardrobe_previous_72_items_keep_indices_and_custom_heads() {
    let v=serde_json::json!({"index":0,"credits":1200,"owned":vec![true;72],
        "slots":[["Duskwing","Glacier","Headphones"],[null,null,null],[null,null,null]]});
    let saved:SavedWardrobe=serde_json::from_value(v).unwrap();
    assert_eq!(saved.slots[0], [Some(Duskwing),Some(Glacier),Some(Headphones)]);
    assert_eq!(ITEMS[71],Loading);
    assert_eq!(ITEMS.iter().filter(|x|x.slot()==1).count(),144);
    for (i,piece) in ITEMS[80..].iter().enumerate(){assert_eq!(piece.cape(),Some(32+i));}
}

#[test]
fn studio_caps_preserve_old_outfits_and_use_new_filter(){
    let v=serde_json::json!({"index":0,"credits":1200,"owned":vec![true;128],
        "slots":[["Heaven","SixSeven","LoveSpecs"],[null,null,null],[null,null,null]]});
    let saved:SavedWardrobe=serde_json::from_value(v).unwrap();
    assert_eq!(saved.slots[0], [Some(Heaven),None,Some(LoveSpecs)]);
    assert_eq!(ITEMS[127],MuchWow);
    let state=Wardrobe{filter:7,..Default::default()};
    assert!(ITEMS[..128].iter().all(|&item|!state.shows(item)));
    for &item in &ITEMS[128..] {assert_eq!(state.shows(item), !item.retired()); assert!(saved.owned[item as usize]);}
}
