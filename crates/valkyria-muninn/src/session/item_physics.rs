//! Client-only drop animation. Advance on game ticks and sample at the render fraction.
//! No changes to collision, pickup, item positions or server data.
use valkyria_entities::TrackedEntity;
use valkyria_models::item_entities::DropMotion;
use valkyria_ui::overlay_state::ModConfig;
use valkyria_world::{ClientWorld, FastHashMap};
use std::f32::consts::TAU;

#[cfg(test)]
const RADIANS_PER_TICK: f32 = 40_f32.to_radians();

/// Floor response shared by world entities and the isolated menu drop.
/// The caller has already checked that the supporting surface is solid.
pub(super) fn land_on_solid(ent:&mut TrackedEntity,floor_y:f64) {
    if ent.y <= floor_y + 0.05 && ent.prev_y >= floor_y - 0.25 {
        ent.y = floor_y;
        ent.vy = 0.0;
        ent.on_ground = true;
        ent.vx *= 0.7;
        ent.vz *= 0.7;
    }
}

#[derive(Default)]
pub(super) struct ItemPhysics {
    enabled: bool,
    speed: f32,
    options: valkyria_ui::overlay_state::config::ItemPhysicsOptions,
    settle: bool,
    bounce: bool,
    moving: FastHashMap<i32, Spin>,
}

#[derive(Default)]
struct Spin {
    tick: u64,
    age: u32,
    angle: f32,
    rate: f32,
    fall: f32,
    landing: Option<u32>,
}

impl ItemPhysics {
    pub fn configure(&mut self, cfg: &ModConfig) {
        self.enabled = cfg.enabled;
        self.options = cfg.items;
        self.speed = cfg.items.spin_per_tick();
        self.settle = cfg.items.settle;
        self.bounce = cfg.items.bounce;
        if !self.enabled {
            self.clear();
        }
    }

    #[inline]
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn clear(&mut self) {
        self.moving.clear();
    }

    pub fn prune(&mut self, tick: u64) {
        if tick % 20 == 0 && !self.moving.is_empty() {
            self.moving.retain(|_, spin| spin.tick == tick);
        }
    }

    pub fn update(&mut self, ent: &TrackedEntity, world: &ClientWorld, tick: u64) {
        if !self.enabled {
            return;
        }
        let wet = !ent.on_ground
            && matches!(
                world.get_block(ent.x.floor() as i32, ent.y.floor() as i32, ent.z.floor() as i32) >> 4,
                8 | 9
            );
        self.advance(ent, tick, wet);
    }

    pub(super) fn advance(&mut self, ent: &TrackedEntity, tick: u64, wet: bool) {
        let age = ent.age_ticks;
        if ent.on_ground {
            // Items already resting when first seen never play a phantom landing.
            let Some(spin) = self.moving.get_mut(&ent.id) else {
                return;
            };
            if age < spin.age
                || tick > spin.tick + 1
                || spin.landing.is_some_and(|start| age >= start.saturating_add(self.options.landing_ticks() as u32))
            {
                self.moving.remove(&ent.id);
                return;
            }
            if spin.landing.is_none() {
                spin.angle =
                    (spin.angle + spin.rate * (age - spin.age) as f32 + TAU * 0.5).rem_euclid(TAU) - TAU * 0.5;
                spin.landing = Some(age);
            }
            spin.age = age;
            spin.tick = tick;
        } else {
            let spin = self.moving.entry(ent.id).or_default();
            if age < spin.age || tick > spin.tick + 1 || spin.landing.is_some() {
                *spin = Spin::default();
            }
            spin.angle = (spin.angle + spin.rate * (age - spin.age) as f32).rem_euclid(TAU);
            spin.rate = self.speed * if wet { 0.1 } else { 1. };
            spin.fall = (-ent.vy as f32).clamp(0., 0.5);
            spin.age = age;
            spin.tick = tick;
        }
    }

    #[inline]
    pub fn pose(&self, ent: &TrackedEntity, partial: f32, yaw: f32) -> Option<DropMotion> {
        if !self.enabled {
            return None;
        }
        let mut pose = DropMotion {
            yaw: self.options.yaw(yaw),
            spin: 0.,
            airborne: 0.,
            bounce: 0.,
        };
        if let Some(spin) = self.moving.get(&ent.id) {
            let f = partial.clamp(0., 1.);
            if let Some(start) = spin.landing {
                let duration = self.options.landing_ticks() as f32;
                let t = ((ent.age_ticks.saturating_sub(start) as f32 + f) / duration).min(1.);
                if self.settle {
                    let remain = (1. - t) * (1. - t);
                    pose.airborne = remain;
                    // Ease the last bit of angular momentum into the nearest rest pose.
                    pose.spin = remain * (spin.angle * (1. + 2. * t) + spin.rate * duration * t);
                }
                if self.bounce {
                    pose.bounce = spin.fall * self.options.bounce_scale() * 0.18 * 4. * t * (1. - t);
                }
            } else {
                pose.spin = spin.angle + spin.rate * f;
                pose.airborne = 1.;
            }
        }
        Some(pose)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valkyria_entities::EntityKind;
    use valkyria_ui::overlay_state::ModId;

    #[test]
    fn reverse_and_fixed_orientation_survive_landing() {
        let mut cfg = ModConfig::default_for(ModId::ItemPhysics);
        cfg.enabled = true;
        cfg.items.item_reverse = true;
        cfg.items.item_fixed_yaw = true;
        cfg.items.item_yaw = -75;
        cfg.items.item_land_ticks = 12;
        cfg.items.item_bounce_height = 150;
        let mut anim = ItemPhysics::default();
        anim.configure(&cfg);
        let mut ent = TrackedEntity::new(1, EntityKind::Item, 0, 0, 0, 0., 0., 0.);
        ent.vy = -0.4;
        anim.advance(&ent, 0, false);
        assert!(anim.pose(&ent, 0.5, 0.).unwrap().spin < 0.);
        ent.on_ground = true;
        for tick in 1..=13 {
            ent.age_ticks = tick;
            anim.advance(&ent, tick as u64, false);
            let pose = anim.pose(&ent, 0., 1.2).unwrap();
            assert!((pose.yaw.to_degrees() + 75.).abs() < 0.001);
            if tick == 7 { assert!((pose.bounce - 0.108).abs() < 1e-5); }
            if tick == 13 { assert_eq!(pose.bounce, 0.); }
        }
        assert!(anim.moving.is_empty());
    }

    #[test]
    fn spin_is_frame_independent_and_water_slows_it_without_a_phase_jump() {
        let mut anim = ItemPhysics::default();
        let mut cfg = ModConfig::default_for(ModId::ItemPhysics);
        let mut item = TrackedEntity::new(1, EntityKind::Item, 0, 0, 0, 0., 0., 0.);
        assert!(anim.pose(&item, 0., 0.).is_none());
        cfg.enabled = true;
        anim.configure(&cfg);
        anim.advance(&item, 1, false);
        for _ in 0..500 {
            anim.pose(&item, 0.5, 0.);
        }
        let end = anim.pose(&item, 1., 0.).unwrap().spin;
        assert!((end - RADIANS_PER_TICK).abs() < 1e-5);
        item.age_ticks += 1;
        anim.advance(&item, 2, true);
        assert_eq!(anim.pose(&item, 0., 0.).unwrap().spin, end);
        assert!((anim.pose(&item, 1., 0.).unwrap().spin - end * 1.1).abs() < 1e-5);
        anim.prune(20);
        assert!(anim.moving.is_empty());
    }

    #[test]
    fn landing_is_continuous_then_stays_still_and_can_be_instant() {
        let mut anim = ItemPhysics::default();
        let mut cfg = ModConfig::default_for(ModId::ItemPhysics);
        cfg.enabled = true;
        anim.configure(&cfg);
        let mut item = TrackedEntity::new(1, EntityKind::Item, 0, 0, 0, 0., 0., 0.);
        item.vy = -0.3;
        anim.advance(&item, 1, false);
        item.age_ticks += 1;
        item.on_ground = true;
        anim.advance(&item, 2, false);
        assert!((anim.pose(&item, 0., 0.).unwrap().spin - RADIANS_PER_TICK).abs() < 1e-5);
        assert!(anim.pose(&item, 0.5, 0.).unwrap().bounce > 0.);
        cfg.items.settle = false;
        cfg.items.bounce = false;
        anim.configure(&cfg);
        let rest = anim.pose(&item, 0.5, 0.).unwrap();
        assert_eq!((rest.spin, rest.bounce, rest.airborne), (0., 0., 0.));
        for tick in 3..=8 {
            item.age_ticks += 1;
            anim.advance(&item, tick, false);
        }
        assert!(anim.moving.is_empty());
        assert_eq!(anim.pose(&item, 0., 0.).unwrap(), rest);
    }
}
