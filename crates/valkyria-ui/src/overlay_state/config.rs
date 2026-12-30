//! In-memory option groups with flat, backwards-compatible profile keys.
//! The existing JSON keys are also used by HIL1 profiles and AIM1 presets.

mod counter;
mod hud;
mod reticle;
mod selection;
pub use selection::SelectionStyle;
#[cfg(test)]
mod tests;
mod visuals;

pub use counter::{BEDWARS_ITEMS, COUNTER_LIMIT, SKYWARS_ITEMS, counter_catalog};
pub use hud::{ChatOptions, HudOptions, HudStyle, KeystrokeOptions, ScoreboardOptions};
pub use reticle::{CrosshairStyle, ReticleOptions};
pub use visuals::{AnimationOptions, EffectOptions, ItemPhysicsOptions, ZoomOptions};

use super::{HudAnchor, ModId, chroma_rgba, rgb_u8};
use crate::customization::Customization;
use crate::details::Field;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Item families for the 1.8.9 first-person renderer. An empty hand
/// always uses the base pose. Item IDs are shared across damage variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandGroup {
    Swords, Tools, Blocks, Bows, Rods, Throws, Food, Other,
}

impl HandGroup {
    pub fn of(id: i16) -> Option<Self> {
        Some(match id {
            ..=0 => return None,
            1..=255 => Self::Blocks,
            267 | 268 | 272 | 276 | 283 => Self::Swords,
            256..=258 | 269..=271 | 273..=275 | 277..=279 | 284..=286 |
                290..=294 | 359 | 259 => Self::Tools,
            261 => Self::Bows,
            346 | 398 => Self::Rods,
            332 | 344 | 368 | 384 => Self::Throws,
            260 | 282 | 297 | 319 | 320 | 322 | 349 | 350 | 357 | 360 | 363..=367 |
                375 | 391..=394 | 396 | 400 | 411..=413 | 423 | 424 => Self::Food,
            _ => Self::Other,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Swords => "Swords", Self::Tools => "Tools", Self::Blocks => "Blocks",
            Self::Bows => "Bows", Self::Rods => "Rods", Self::Throws => "Throwables",
            Self::Food => "Food", Self::Other => "Other items",
        }
    }
}

/// Shared mod identity, placement and settings. Flatten only at the JSON boundary.
/// Each nested type supplies its own defaults for missing legacy keys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModConfig {
    pub enabled: bool,
    pub locked: bool,
    pub mode: u8,
    #[serde(skip_serializing_if="is_zero_mask")]
    pub effect_favorites: u32,
    #[serde(skip_serializing_if="String::is_empty")]
    pub media_pin:String,
    #[serde(default,skip_serializing_if="String::is_empty")]
    pub picture_id:String,
    #[serde(default,skip_serializing_if="String::is_empty")]
    pub template:String,
    /// Normalized screen position relative to the selected anchor.
    pub x: f32,
    pub y: f32,
    pub anchor: HudAnchor,
    #[serde(skip_serializing_if="Option::is_none")]
    pub pin: Option<HudPin>,
    pub scale: f32,
    /// Independent width and height multipliers applied after uniform scaling.
    pub stretch: [f32; 2],
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub details: BTreeMap<Field, i16>,
    #[serde(skip_serializing_if = "Customization::is_default")]
    pub custom: Customization,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hand_presets: BTreeMap<i16, Customization>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hand_groups: BTreeMap<HandGroup, Customization>,

    #[serde(flatten)]
    pub style: HudStyle,
    #[serde(flatten)]
    pub hud: HudOptions,
    #[serde(flatten)]
    pub keystrokes: KeystrokeOptions,
    #[serde(flatten)]
    pub scoreboard: ScoreboardOptions,
    #[serde(flatten)]
    pub chat: ChatOptions,
    #[serde(flatten)]
    pub reticle: ReticleOptions,
    #[serde(flatten)]
    pub zoom: ZoomOptions,
    #[serde(flatten)]
    pub items: ItemPhysicsOptions,
    #[serde(flatten)]
    pub effects: EffectOptions,
    #[serde(flatten)]
    pub animations: AnimationOptions,
}

/// Anchor factors are encoded in half-width and half-height steps.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct HudPin {
    /// Close-width widgets dropped in a stack. Ordinary drag separates them again.
    #[serde(default,skip_serializing_if="pin_not_stacked")]
    pub stack: bool,
    pub parent: Option<ModId>,
    pub own: [u8; 2],
    pub target: [u8; 2],
    pub offset: [f32; 2],
}

fn pin_not_stacked(v:&bool)->bool { !*v }

impl Default for ModConfig {
    fn default() -> Self {
        Self::default_for(ModId::Fps)
    }
}

/// Shared particle controls for gameplay and the isolated studio emitter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticleStyle {
    pub rates: [u8;4],
    pub density: u8,
    pub size: u16,
    pub tint: Option<[u8;3]>,
    pub chroma: bool,
}
impl ParticleStyle {
    pub const VANILLA: Self = Self {rates:[100;4], density:100, size:100, tint:None, chroma:false};
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finisher {
    pub kind:u8,
    pub color:[u8;3],
    pub duration_ms:u16,
    pub size:u8,
    pub amount:u8,
}
fn is_zero_mask(value:&u32)->bool { *value==0 }
impl Finisher {
    // IDs are persisted in the mode, favorite bits and one-based assignments.
    // Never renumber existing profile IDs when retiring an effect.
    pub const IDS: [u8; 13] = [0, 1, 2, 3, 5, 9, 10, 11, 12, 15, 26, 27, 28];
    pub const MASK: u32 = {
        let mut mask = 0;
        let mut i = 0;
        while i < Self::IDS.len() {
            mask |= 1 << Self::IDS[i];
            i += 1;
        }
        mask
    };
    pub const OVERRIDES: [Field; 5] = [
        Field::KillAnimalStyle, Field::KillStreak, Field::KillSword, Field::KillBow, Field::KillAxe,
    ];
    pub fn available(kind: u8) -> bool {
        kind < 32 && Self::MASK & (1 << kind) != 0
    }
    pub fn valid_or_default(kind: u8) -> u8 {
        if Self::available(kind) { kind } else { Self::IDS[0] }
    }
    pub fn seconds(self) -> f64 { self.duration_ms as f64 / 1000. }
}

impl ModConfig {
    pub fn effect_assignment(&self, field: Field) -> u8 {
        let slot = self.val(field) as u8;
        if slot > 0 && Finisher::available(slot - 1) { slot } else { 0 }
    }

    pub fn finisher(&self) -> Finisher {
        Finisher {kind:Finisher::valid_or_default(self.mode), color:self.effects.color,
            duration_ms:self.val(Field::KillDuration) as u16,
            size:self.val(Field::KillSize) as u8,
            amount:self.val(Field::KillAmount) as u8}
    }

    pub fn particle_style(&self) -> ParticleStyle {
        ParticleStyle {
            rates: [Field::Crit,Field::Magic,Field::Potions,Field::Debris].map(|f|self.val(f) as u8),
            density: self.effects.strength.min(100),
            size: self.effects.particle_scale.clamp(25,200),
            tint: self.effects.tint_particles.then_some(self.effects.color),
            chroma: self.effects.tint_particles && self.style.chroma,
        }
    }

    pub fn hand_pose(&self, item: i16) -> &Customization {
        self.hand_presets.get(&item)
            .or_else(|| HandGroup::of(item).and_then(|k| self.hand_groups.get(&k)))
            .unwrap_or(&self.custom)
    }

    pub(crate) fn hand_pose_mut(&mut self, item: i16) -> &mut Customization {
        if let Some(pose) = self.hand_presets.get_mut(&item) {return pose;}
        if let Some(group) = HandGroup::of(item)
            && let Some(pose) = self.hand_groups.get_mut(&group) {
            return pose;
        }
        &mut self.custom
    }

    pub fn default_for(id: ModId) -> Self {
        let meta = id.meta();
        Self {
            enabled: meta.default_enabled,
            locked: false,
            mode: 0,
            effect_favorites: 0,
            media_pin:String::new(),
            picture_id:String::new(),
            template:if id==ModId::CustomText {"{fps} FPS  |  {ping} ms".into()}else{String::new()},
            x: meta.default_pos[0],
            y: meta.default_pos[1],
            anchor: meta.default_anchor,
            pin: None,
            scale: 1.0,
            stretch: [1.; 2],
            details: BTreeMap::new(),
            custom: default_customization(id),
            hand_presets: BTreeMap::new(),
            hand_groups: BTreeMap::new(),

            style: HudStyle::default_for(id),
            hud: HudOptions::default_for(id),
            keystrokes: KeystrokeOptions::default(),
            scoreboard: ScoreboardOptions::default(),
            chat: ChatOptions::default(),
            reticle: ReticleOptions::default(),
            zoom: ZoomOptions::default(),
            items: ItemPhysicsOptions::default(),
            effects: EffectOptions::default_for(id),
            animations: AnimationOptions::default(),
        }
    }

    pub(crate) fn reset_placement(&mut self, id: ModId) {
        let defaults = id.meta();
        [self.x, self.y] = defaults.default_pos;
        self.anchor = defaults.default_anchor;
        self.pin = None;
        self.scale = 1.;
        self.stretch = [1.; 2];
    }

    pub fn sanitize_reticle(&mut self) {
        self.reticle.sanitize();
    }

    pub fn effect_rgba(&self, elapsed: f64) -> [f32; 4] {
        let alpha = self.effects.strength.min(100) as f32 * 0.01;
        if self.style.chroma {
            chroma_rgba(elapsed, alpha)
        } else {
            rgb_u8(self.effects.color, alpha)
        }
    }
}

fn default_customization(id: ModId) -> Customization {
    let mut custom = Customization::default();
    match id {
        ModId::ColorCorrection => {
            custom.saturation = 2;
            custom.contrast = 1;
        }
        ModId::CameraTweaks => custom.distance = -10,
        ModId::Viewmodel => custom.scale = -10,
        ModId::Hotbar => custom.smooth = 12,
        ModId::Nametags => custom.scale = 10,
        _ => {}
    }
    custom
}
