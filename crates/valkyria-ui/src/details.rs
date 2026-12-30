//! Optional per-mod settings. Only deviations from defaults are serialized.
use crate::overlay_state::ModConfig;
use serde::{Deserialize, Serialize};

macro_rules! controls {
    ($($name:ident: ($min:expr, $default:expr, $max:expr, $suffix:literal)),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Field { $($name),+ }

        impl Field {
            /// The minimum, factory value, maximum and display suffix for this control.
            pub fn spec(self) -> (i16, i16, i16, &'static str) {
                match self {
                    $(Self::$name => ($min, $default, $max, $suffix)),+
                }
            }
        }
    };
}

controls! {
    // Widget appearance
    Padding: (0, 6, 22, " px"),
    Radius: (0, 4, 20, " px"),
    Border: (0, 0, 4, " px"),
    BorderAlpha: (0, 75, 100, "%"),
    Blur: (0, 0, 12, " px"),
    FontSize: (60, 100, 150, "%"),
    Align: (0, 0, 2, ""),

    // Crosshair and spacing
    Thickness: (1, 2, 8, " px"),
    Outline: (0, 1, 4, " px"),
    Opacity: (5, 100, 100, "%"),
    Center: (0, 0, 1, ""),
    Gap: (0, 3, 14, " px"),

    // Keystrokes
    KeySize: (30, 43, 70, " px"),
    KeySpeed: (0, 100, 240, "%"),

    // Widget content and warnings
    Vertical: (0, 0, 1, ""),
    Icons: (0, 0, 1, ""),
    Bars: (0, 1, 1, ""),
    Warning: (0, 20, 60, "%"),
    Held: (0, 0, 1, ""),
    Sort: (0, 0, 1, ""),
    Reverse: (0, 0, 1, ""),
    Countdown: (0, 10, 60, " s"),
    HideZero: (0, 0, 1, ""),
    LowCount: (0, 0, 64, ""),

    // Telemetry
    Refresh: (0, 0, 1000, " ms"),
    FpsStats: (0, 0, 3, ""),
    SplitColors: (0, 0, 1, ""),
    KeyColumns: (0, 2, 2, ""),
    LowFps: (0, 0, 500, " FPS"),
    HighPing: (0, 0, 400, " ms"),

    // Zoom
    ZoomSpeed: (1, 14, 40, ""),
    Wheel: (0, 0, 1, ""),
    Sensitivity: (10, 100, 200, "%"),

    // Scoreboard and chat
    SidebarSize: (50, 100, 150, "%"),
    SidebarX: (0, 100, 100, "%"),
    SidebarY: (0, 50, 100, "%"),
    RowGap: (0, 0, 6, " px"),
    Stamp: (0, 0, 2, ""),
    ChatAlpha: (0, 50, 100, "%"),

    // Inventory and hotbar
    SlotSize: (70, 100, 140, "%"),
    SlotGap: (0, 0, 6, " px"),

    // Particles
    Crit: (0, 100, 100, "%"),
    Magic: (0, 100, 100, "%"),
    Potions: (0, 100, 100, "%"),
    Debris: (0, 100, 100, "%"),

    // Local elimination animations
    KillDuration: (500, 1000, 1500, " ms"),
    KillLimit: (1, 2, 4, ""),
    KillSize: (50, 85, 110, "%"),
    KillShuffle: (0, 0, 1, ""),
    KillSword: (0, 0, 30, ""),
    KillBow: (0, 0, 30, ""),
    KillAxe: (0, 0, 30, ""),
    KillAnimalStyle: (0, 0, 30, ""),
    KillStreak: (0, 0, 30, ""),
    KillSound: (0, 0, 4, ""),
    KillVolume: (0, 25, 100, "%"),
    KillPitch: (50, 100, 180, "%"),
    KillAmount: (0, 70, 100, "%"),
    KillTrigger: (0, 0, 1, ""),
    KillAnimals: (0, 0, 1, ""),

    // Camera actions: Hold, Toggle, Tap / hold.
    LookMode: (0, 0, 2, ""),
    LookView: (0, 0, 2, ""),
    LookDistance: (10, 30, 40, ""),
    LookFov: (29, 29, 110, "°"),
    LookTransition: (0, 0, 300, " ms"),
    ThirdMode: (0, 0, 2, ""),
    ZoomMode: (0, 0, 2, ""),
    FreelookMode: (0, 0, 2, ""),
    TapThreshold: (100, 220, 550, " ms"),
    MissSwing: (0, 1, 1, ""),
    // Vanilla 1.7.10 only requests the extra swing for Attack held over a block.
    // Anywhere and Auto swing remain separate, opt-in visual effects.
    ClassicUseSwing: (0, 1, 2, ""),
    ClassicEatSwing: (0, 1, 2, ""),
    ClassicHitParticles: (0, 1, 1, ""),
    ClassicHeldItems: (0, 1, 1, ""),
    ChatArrivalMs: (0, 240, 600, " ms"),
    ChatScrollMs: (0, 140, 400, " ms"),
    ChatGroupWindow: (0, 1, 1, ""),
    ChatHeads: (0, 1, 2, ""),
    ShowOwnTag: (0, 1, 1, ""),
    TagPing: (0, 0, 1, ""),
    ChatPanelWidth: (0, 0, 100, "%"),
    ChatOpenHeight: (0, 0, 100, "%"),
    ChatClosedHeight: (0, 0, 100, "%"),
    TabRows: (5, 20, 20, ""),
    TabLimit: (1, 80, 80, ""),
    TabPing: (0, 1, 2, ""),
    TabHeads: (0, 1, 1, ""),
    TabHeader: (0, 1, 1, ""),
    TabFooter: (0, 1, 1, ""),
    TabAlpha: (0, 50, 100, "%"),
    TabRowAlpha: (0, 13, 100, "%"),
    ScoreTitle: (0, 1, 1, ""),
    ScoreCompact: (0, 0, 1, ""),
    ScoreAuto: (0, 0, 1, ""),
    ScoreTitleAlpha: (0, 50, 100, "%"),
    PictureAlpha: (0, 100, 100, "%"),
    PictureWidth: (32, 144, 480, " px"),
    PictureSharp: (0, 0, 1, ""),
    MediaLayout: (0, 0, 1, ""),
    MediaVisibility: (0, 0, 1, ""),
    MediaCover: (0, 1, 1, ""),
    MediaAccent: (0, 0, 1, ""),
    MediaPaused: (0, 1, 2, ""),
    MediaPrivacy: (0, 0, 1, ""),
    MediaSource: (0, 0, 2, ""),
    MediaProgress: (0, 1, 1, ""),
    // Lighting and HUD controls. Defaults are omitted from saved profiles.
    Brightness: (0, 100, 100, "%"),
    LightFade: (0, 0, 2000, " ms"),
    NightOnly: (0, 0, 1, ""),
    SpeedUnit: (0, 0, 3, ""),
    WithVertical: (0, 0, 1, ""),
    SpeedSmooth: (0, 200, 1000, " ms"),
    Precision: (0, 1, 2, ""),
    IdleHidden: (0, 0, 1, ""),
    CompassShort: (0, 0, 1, ""),
    CompassEight: (0, 1, 1, ""),
    Bearing: (0, 1, 1, ""),
    Axis: (0, 0, 1, ""),
    BiomeNumber: (0, 0, 1, ""),
    DimensionLabel: (0, 1, 1, ""),
    WorldFormat: (0, 0, 2, ""),
    DayCount: (0, 1, 1, ""),
    MoonPhase: (0, 0, 1, ""),
    TimerFormat: (0, 0, 1, ""),
    TimerSeconds: (0, 1, 1, ""),
    HeartUnits: (0, 0, 1, ""),
    ShowMax: (0, 1, 1, ""),
    Absorption: (0, 1, 1, ""),
    HealthAlert: (0, 30, 100, "%"),
    OnlyDamaged: (0, 0, 1, ""),
    ShowFood: (0, 1, 1, ""),
    FoodAlert: (0, 6, 20, ""),
    FrameWindow: (100, 500, 2000, " ms"),
    WorstFrame: (0, 1, 1, ""),
    FrameAlert: (0, 0, 100, " ms"),
    CoordDimension: (0, 0, 2, ""),
    CoordY: (0, 1, 1, ""),
    CoordAxes: (0, 0, 1, ""),
    CoordBiome: (0, 0, 1, ""),
    CoordYaw: (0, 0, 1, ""),
    RightOnly: (0, 0, 1, ""),
    ClickDivider: (0, 0, 2, ""),
    ClockOffset: (-12, 0, 14, " h"),
    ClockPad: (0, 0, 1, ""),
    HideUnknown: (0, 0, 1, ""),
    HideFast: (0, 0, 1000, " FPS"),
    ReachSeconds: (1, 4, 12, " s"),
    ReachDecimals: (0, 2, 3, ""),
    MinimumCombo: (0, 0, 20, ""),
    HideFullArmor: (0, 0, 1, ""),
    TimerLimit: (0, 0, 240, " min"),
    EffectLimit: (1, 32, 32, ""),
    EffectLevel: (0, 1, 1, ""),
    EffectTime: (0, 1, 1, ""),
    ArmorReverse: (0, 0, 1, ""),
    ConfirmSingle: (0, 1, 1, ""),
    ConfirmMulti: (0, 1, 1, ""),
    ConfirmSeconds: (1, 4, 12, " s"),
    ScrollLines: (1, 1, 8, ""),
    ReverseScroll: (0, 0, 1, ""),
    ShowVelocity: (0, 0, 1, ""),
    HudWorld: (0, 0, 2, ""),
    HideOnDebug: (0, 0, 1, ""),
    HideOnChat: (0, 0, 1, ""),
    SkyHour: (0, 12, 23, " h"),
    SkyMinute: (0, 0, 59, " min"),
    WeatherAmount: (0, 100, 100, "%"),
    CompassStrip: (0, 1, 1, ""),
    Meter: (0, 1, 1, ""),
    FrameChart: (0, 1, 1, ""),
    // Color correction
    Gamma: (-10, 0, 10, ""),
    Vibrance: (-10, 0, 10, ""),
    Exposure: (-10, 0, 10, ""),
    Highlights: (-10, 0, 10, ""),
    Shadows: (-10, 0, 10, ""),
}

impl ModConfig {
    pub fn val(&self, field: Field) -> i16 {
        // Existing profiles and the native UI store the master switch separately.
        if field == Field::ClassicEatSwing && !self.animations.classic_eat {
            return 0;
        }
        let (min, default, max, _) = field.spec();
        self.details.get(&field).copied().unwrap_or(default).clamp(min, max)
    }

    pub fn set(&mut self, field: Field, value: i16) {
        let (min, default, max, _) = field.spec();
        let value = value.clamp(min, max);
        if field == Field::ClassicEatSwing {
            self.animations.classic_eat = value != 0;
            // Keep the last enabled style for the native on/off switch.
            if value == 0 {
                return;
            }
        }
        if value == default {
            self.details.remove(&field);
        } else {
            self.details.insert(field, value);
        }
    }

    pub fn text_scale(&self) -> f32 {
        self.val(Field::FontSize) as f32 * 0.01
    }
}

pub const RETICLE_KEY: u64 = 0x5245_5449_434c_4531;

/// Blend the finished light levels so half strength really is halfway from
/// the user's normal brightness to the previous gamma-15 setting.
#[inline]
pub fn light_channel(base: f32, curved: f32, gamma: f32, strength: f32) -> f32 {
    let output = |g: f32| ((base * (1. - g) + curved * g) * 0.96 + 0.03).clamp(0., 1.);
    let normal = output(gamma);
    if strength <= 0. {
        return normal;
    }
    let bright = output(15.);
    if strength >= 1. {
        return bright;
    }
    normal + (bright - normal) * strength
}
