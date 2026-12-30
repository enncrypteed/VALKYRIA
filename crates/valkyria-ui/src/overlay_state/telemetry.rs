//! Display data supplied by the session each frame, independent of the stored profiles.
use super::COUNTER_LIMIT;
use std::collections::BTreeMap;

/// One armor piece summary for the `Armor Status` HUD widget.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArmorPieceTelemetry {
    pub short_name: &'static str,
    pub durability_frac: f32, // 0.0..=1.0
    pub remaining: i32,
    pub max_durability: i32,
}

/// One active potion effect summary for the `Potion Effects` HUD widget.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PotionTelemetry {
    pub id: u8,
    pub name: String,
    pub amplifier: u8,
    pub duration_ticks: i32,
    pub color_rgb: [u8; 3],
}

/// Real-time gameplay state snapshot fed from `GameSession` into the overlay every frame.
#[derive(Clone, Debug, Default)]
pub struct OverlayTelemetry {
    /// Actual, prepared sidebar for editor alignment and live linked widgets.
    pub sidebar: Option<crate::vanilla_hud::ScoreboardData>,
    pub sidebar_link: Option<(u64,bool)>,
    pub sidebar_rect: Option<[f32;4]>,
    pub sidebar_key: Option<(u64,u32,u32,u32,crate::vanilla_hud::SidebarStyle)>,
    /// Updated by the session, never serialized into a profile.
    pub readings: Readings,
    pub avatar: crate::overlay_ui::AvatarInfo,
    pub world: Option<crate::overlay_ui::WorldFrame>,
    pub extra_keys: [bool; 6],
    pub armor_icons: [Option<crate::screens::SlotItem>; 4],
    pub held_icon: Option<crate::screens::SlotItem>,
    pub held_id: i16,
    pub resource_counts: [u16; COUNTER_LIMIT],
    pub counter_ids: Vec<i16>,
    pub counter_icons: Vec<crate::screens::SlotItem>,
    pub counter_catalog_icons: BTreeMap<i16, crate::screens::SlotItem>,
    pub inventory: Vec<crate::screens::SlotItem>,
    /// Separate from the inventory so illustrative counts never reach the live HUD.
    pub preview_for: Option<crate::overlay_state::ModId>,
    pub gallery_items: BTreeMap<i16, crate::SlotItem>,
    pub preview_slots: Vec<crate::SlotItem>,
    pub preview_hotbar_live: bool,
    pub inventory_revision: u64,
    pub fps: f32,
    pub fps_stats: [Option<u32>; 2],
    pub sample_secs: [Option<f64>; 2],
    pub equipment_tick: Option<u64>,
    pub pos_x: f64,
    pub pos_y: f64,
    pub pos_z: f64,
    pub yaw_deg: f32,
    pub ping_ms: i32,
    pub chat_options: Option<[f32; 4]>,
    pub server_host: String,
    pub username: String,
    /// A skin already available in the UI texture cache.
    pub profile_skin: Option<u64>,
    pub zoom_held: bool,
    pub key_w: bool,
    pub key_a: bool,
    pub key_s: bool,
    pub key_d: bool,
    pub key_space: bool,
    pub key_lmb: bool,
    pub key_rmb: bool,
    pub sprinting_vanilla: bool,
    pub armor: [Option<ArmorPieceTelemetry>; 4],
    pub potions: Vec<PotionTelemetry>,
    pub last_reach_blocks: f32,
    pub last_reach_age_secs: f32,
    pub combo_count: u32,
    pub elapsed_secs: f64,
    pub local_hour: u8,
    pub local_min: u8,
    pub local_sec: u8,
    pub f3_debug_crosshair_active: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Readings {
    pub connected: bool,
    pub gamma: f32,
    pub singleplayer: bool,
    pub debug_open: bool,
    pub chat_open: bool,
    pub horizontal: f32,
    pub vertical: f32,
    pub biome: Option<u8>,
    pub dimension: i32,
    pub time: i64,
    pub health: f32,
    pub max_health: f32,
    pub absorption: f32,
    pub food: i32,
    pub saturation: f32,
    pub frame_ms: f32,
    pub worst_ms: f32,
    pub frame_history: [f32; 24],
    pub frame_revision: u64,
    speed_tick: Option<u64>,
    frame_sum: f64,
    frame_count: u32,
    frame_peak: f32,
    frame_last: f64,
}

impl Readings {
    /// Sample displacement once per simulation tick. Ignore teleport jumps.
    pub fn motion(&mut self, tick: u64, delta: [f64; 3], smooth_ms: i16) {
        if self.speed_tick == Some(tick) {
            return;
        }
        let [dx, dy, dz] = delta;
        let distance = dx.hypot(dz);
        let discontinuity = distance.hypot(dy) > 8. || !distance.is_finite() || !dy.is_finite();
        let gap = self.speed_tick.map_or(0, |t| tick.saturating_sub(t));
        let blend = if smooth_ms <= 0 || gap == 0 || gap > 8 || discontinuity {
            1.
        } else {
            1. - (-50. * gap as f32 / smooth_ms as f32).exp()
        };
        let (h, v) = if discontinuity {
            (0., 0.)
        } else {
            (distance as f32 * 20., dy as f32 * 20.)
        };
        self.horizontal += (h - self.horizontal) * blend;
        self.vertical += (v - self.vertical) * blend;
        self.speed_tick = Some(tick);
    }

    /// Keep a bounded running aggregate instead of a per-frame history.
    pub fn frame(&mut self, now: f64, dt: f32, window_ms: i16) {
        if dt <= 0. || !dt.is_finite() {
            return;
        }
        if now < self.frame_last || now - self.frame_last > 3. {
            self.frame_sum = 0.;
            self.frame_count = 0;
            self.frame_peak = 0.;
            self.frame_last = now;
        }
        let ms = dt * 1000.;
        self.frame_sum += f64::from(ms);
        self.frame_count += 1;
        self.frame_peak = self.frame_peak.max(ms);
        if (now - self.frame_last) * 1000. >= window_ms as f64 || self.frame_ms == 0. {
            self.frame_ms = (self.frame_sum / self.frame_count as f64) as f32;
            self.frame_history.rotate_left(1);
            self.frame_history[23] = self.frame_ms;
            self.frame_revision = self.frame_revision.wrapping_add(1);
            self.worst_ms = self.frame_peak;
            self.frame_sum = 0.;
            self.frame_count = 0;
            self.frame_peak = 0.;
            self.frame_last = now;
        }
    }
}
