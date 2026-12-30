//! Visual effects, item physics, camera zoom and animation preferences.

use super::ModId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZoomOptions {
    #[serde(rename = "zoom_factor")]
    pub factor: f32,
    #[serde(rename = "smooth_zoom")]
    pub smooth: bool,
}

impl Default for ZoomOptions {
    fn default() -> Self {
        Self {
            factor: 4.0,
            smooth: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemPhysicsOptions {
    #[serde(rename = "item_spin_speed")]
    pub spin_speed: u16,
    #[serde(rename = "item_bounce")]
    pub bounce: bool,
    #[serde(rename = "item_settle")]
    pub settle: bool,
    pub item_reverse: bool,
    pub item_fixed_yaw: bool,
    pub item_yaw: i16,
    pub item_land_ticks: u8,
    pub item_bounce_height: u16,
}

impl ItemPhysicsOptions {
    pub fn landing_ticks(self) -> u8 { self.item_land_ticks.clamp(1, 12) }
    pub fn bounce_scale(self) -> f32 { self.item_bounce_height.min(200) as f32 / 100. }
    pub fn yaw(self, original: f32) -> f32 {
        if self.item_fixed_yaw { (self.item_yaw.clamp(-180, 180) as f32).to_radians() } else { original }
    }
    pub fn spin_per_tick(self) -> f32 {
        let rate = 40_f32.to_radians() * self.spin_speed.min(200) as f32 * 0.01;
        if self.item_reverse { -rate } else { rate }
    }
}

impl Default for ItemPhysicsOptions {
    fn default() -> Self {
        Self {
            spin_speed: 100,
            bounce: true,
            settle: true,
            item_reverse: false,
            item_fixed_yaw: false,
            item_yaw: 0,
            item_land_ticks: 5,
            item_bounce_height: 100,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimationOptions {
    pub classic_block: bool,
    pub classic_eat: bool,
    pub classic_bow: bool,
    pub classic_rod: bool,
    pub bow_fov: bool,
}

impl Default for AnimationOptions {
    fn default() -> Self {
        Self {
            classic_block: true,
            classic_eat: true,
            classic_bow: true,
            classic_rod: true,
            bow_fov: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectOptions {
    #[serde(rename = "effect_color")]
    pub color: [u8; 3],
    #[serde(rename = "effect_strength")]
    pub strength: u8,
    pub glint_speed: u16,
    pub outline_width: u8,
    pub fill_opacity: u8,
    pub outline_gap: u8,
    pub outline_target: bool,
    pub fill_target: bool,
    pub custom_fill: bool,
    pub fill_color: [u8; 3],
    pub outline_gradient: bool,
    pub outline_end: [u8; 3],
    pub outline_cycle: u16,
    pub cape_speed: u8,
    pub cape_lift: u8,
    pub cape_wind: u8,
    pub particle_scale: u16,
    pub tint_particles: bool,
}

impl Default for EffectOptions {
    fn default() -> Self {
        Self::default_for(ModId::Fps)
    }
}

impl EffectOptions {
    /// Wave frequency, lift multiplier and maximum wind angle in degrees.
    pub fn cape_motion(&self) -> [f32; 3] {
        [self.cape_speed.clamp(10, 200) as f32 / 100.,
         self.cape_lift.clamp(50, 150) as f32 / 100.,
         self.cape_wind.min(20) as f32]
    }

    /// Keep persisted percentages and the directional slider compatible.
    /// The phosphor method has seven active levels and zero disables it.
    pub fn phosphor_level(&self) -> u8 {
        match self.strength {
            0 => 0,
            value => ((u16::from(value.min(100)) * 7 + 50) / 100).max(1) as u8,
        }
    }

    pub fn strength_display(&self, phosphor: bool) -> (f32, String) {
        if phosphor {
            let level = self.phosphor_level();
            (level as f32 / 7., format!("{level} / 7"))
        } else {
            (self.strength.min(100) as f32 / 100., format!("{}%", self.strength))
        }
    }

    pub(super) fn default_for(id: ModId) -> Self {
        Self {
            color: match id {
                ModId::BlockHighlight => [106, 209, 255],
                ModId::DamageTint => [255, 66, 94],
                _ => [173, 112, 255],
            },
            strength: match id {
                ModId::DamageTint => 40,
                ModId::HurtCam | ModId::LowFire => 30,
                ModId::FovChanger => 0,
                ModId::Particles | ModId::GuiBlur => 60,
                ModId::MotionBlur => 35,
                ModId::SkinLayers => 70,
                ModId::WavyCapes => 60,
                _ => 100,
            },
            glint_speed: 100,
            outline_width: 2,
            fill_opacity: 16,
            outline_gap: 0,
            outline_target: false,
            fill_target: false,
            custom_fill: false,
            fill_color: [106, 209, 255],
            outline_gradient: false,
            outline_end: [180, 120, 255],
            outline_cycle: 100,
            cape_speed: 100,
            cape_lift: 100,
            cape_wind: 0,
            particle_scale: 100,
            tint_particles: false,
        }
    }
}
