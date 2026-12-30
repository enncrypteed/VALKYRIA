//! S44 updates, interpolation, interaction bounds and HUD warnings all use the same border.
use super::GameSession;
use valkyria_core::BlockPos;
use valkyria_physics::{Aabb, PhysicsWorld};
use valkyria_world::ClientWorld;
use valkyria_protocol::{WorldBorderEvent, decode_world_border_tail};
use valkyria_render::client_extras::{WorldBorderParams, WorldBorderStatus};

pub(super) struct WorldBorder {
    pub(super) params: WorldBorderParams,
    pub(super) player_outside: bool,
    warning_blocks: f64,
    warning_time: i32,
    start_diameter: f64,
    end_diameter: f64,
    start_ms: f64,
    end_ms: f64,
}

impl Default for WorldBorder {
    fn default() -> Self {
        let params = WorldBorderParams::default();
        Self {
            params,
            player_outside: false,
            warning_blocks: 5.0,
            warning_time: 15,
            start_diameter: params.radius * 2.0,
            end_diameter: params.radius * 2.0,
            start_ms: 0.0,
            end_ms: 0.0,
        }
    }
}

impl WorldBorder {
    pub(super) fn apply(&mut self, event: WorldBorderEvent, now_ms: f64) {
        match event {
            WorldBorderEvent::SetSize { diameter } => self.resize(diameter, diameter, 0, now_ms),
            WorldBorderEvent::LerpSize {
                old_diameter,
                new_diameter,
                speed,
            } => {
                self.resize(old_diameter, new_diameter, speed, now_ms);
            }
            WorldBorderEvent::SetCenter { x, z } => {
                self.params.center_x = x;
                self.params.center_z = z;
            }
            WorldBorderEvent::Initialize {
                x,
                z,
                old_diameter,
                new_diameter,
                speed,
                portal_boundary,
                warning_blocks,
                warning_time,
            } => {
                self.params.center_x = x;
                self.params.center_z = z;
                self.params.world_size = portal_boundary.max(1) as f64;
                self.warning_time = warning_time.max(0);
                self.warning_blocks = warning_blocks.max(0) as f64;
                self.resize(old_diameter, new_diameter, speed, now_ms);
            }
            WorldBorderEvent::SetWarningBlocks { warning_blocks } => {
                self.warning_blocks = warning_blocks.max(0) as f64;
            }
            WorldBorderEvent::SetWarningTime { warning_time } => self.warning_time = warning_time.max(0),
        }
    }

    fn resize(&mut self, from: f64, to: f64, duration_ms: i64, now_ms: f64) {
        self.start_diameter = from.max(1.0);
        self.end_diameter = to.max(1.0);
        self.start_ms = now_ms;
        self.end_ms = now_ms + duration_ms.max(0) as f64;
        if duration_ms > 0 && (self.end_diameter - self.start_diameter).abs() > 1e-6 {
            self.params.radius = self.start_diameter * 0.5;
            self.params.status = if self.end_diameter > self.start_diameter {
                WorldBorderStatus::Growing
            } else {
                WorldBorderStatus::Shrinking
            };
        } else {
            self.params.radius = self.end_diameter * 0.5;
            self.params.status = WorldBorderStatus::Stationary;
        }
    }

    pub(super) fn tick(&mut self, now_ms: f64) {
        if self.end_ms <= self.start_ms {
            return;
        }
        if now_ms >= self.end_ms {
            self.params.radius = (self.end_diameter * 0.5).max(0.5);
            self.params.status = WorldBorderStatus::Stationary;
            self.start_diameter = self.end_diameter;
            self.start_ms = self.end_ms;
        } else {
            let frac = ((now_ms - self.start_ms) / (self.end_ms - self.start_ms)).clamp(0.0, 1.0);
            let diameter = self.start_diameter + (self.end_diameter - self.start_diameter) * frac;
            self.params.radius = (diameter * 0.5).max(0.5);
        }
    }

    /// The outside flag belongs to the player. A border moving over the
    /// player must allow them to walk back in. Use vanilla's one-block
    /// hysteresis so the edge does not switch sides after a correction.
    pub(super) fn walking_world<'a>(
        &mut self,
        world: &'a ClientWorld,
        x: f64,
        z: f64,
    ) -> WalkingWorld<'a> {
        let distance = self.params.closest_distance(x, z);
        let threshold = if self.player_outside { 1. } else { -1. };
        self.player_outside = distance <= threshold;
        WalkingWorld {
            world,
            bounds: (!self.player_outside).then(|| self.columns()),
        }
    }

    fn columns(&self) -> Columns {
        Columns {
            min_x: self.params.min_x().floor() as i32,
            max_x: self.params.max_x().ceil() as i32,
            min_z: self.params.min_z().floor() as i32,
            max_z: self.params.max_z().ceil() as i32,
        }
    }

    /// The warning starts at the larger of the block threshold and the distance
    /// the moving border can cover in warning_time seconds.
    fn warning(&self, x: f64, z: f64) -> f32 {
        let closest = self.params.closest_distance(x, z);
        let resize_speed = if self.end_ms > self.start_ms {
            (self.start_diameter - self.end_diameter).abs() / (self.end_ms - self.start_ms)
        } else {
            0.0
        };
        let current_diameter = self.params.radius * 2.0;
        let time_warning =
            (resize_speed * self.warning_time as f64 * 1000.0).min((self.end_diameter - current_diameter).abs());
        let warning_dist = self.warning_blocks.max(time_warning);
        if warning_dist > 0.0 && closest < warning_dist {
            (1.0 - (closest.max(0.0) / warning_dist) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

impl GameSession {
    pub fn apply_world_border_packet(&mut self, action: i32, raw_tail: &[u8]) {
        if let Some(event) = decode_world_border_tail(action, raw_tail) {
            self.world_border.apply(event, self.elapsed_secs * 1000.0);
        }
    }

    pub(crate) fn compute_world_border_warning(&self) -> f32 {
        self.world_border.warning(self.physics.pos_x, self.physics.pos_z)
    }

    /// A block intersects the exact (potentially fractional) border bounds.
    #[inline]
    pub fn world_border_contains_block(&self, pos: BlockPos) -> bool {
        self.world_border.columns().contains(pos.x, pos.z)
    }
}

/// Every column that overlaps a fractional border remains usable.
#[derive(Clone, Copy)]
struct Columns {
    min_x: i32,
    max_x: i32,
    min_z: i32,
    max_z: i32,
}

impl Columns {
    fn contains(self, x: i32, z: i32) -> bool {
        (self.min_x..self.max_x).contains(&x) && (self.min_z..self.max_z).contains(&z)
    }
}

/// A player-local view. Water currents, material checks and all other
/// entities continue to see the actual contents of the world.
pub(super) struct WalkingWorld<'a> {
    world: &'a ClientWorld,
    bounds: Option<Columns>,
}

impl PhysicsWorld for WalkingWorld<'_> {
    fn collect_block_aabbs(&self, query: Aabb, out: &mut Vec<Aabb>) {
        if let Some(b) = self.bounds
            && (query.min_x < b.min_x as f64 || query.max_x > b.max_x as f64
                || query.min_z < b.min_z as f64 || query.max_z > b.max_z as f64)
        {
            self.world.collect_bounded_aabbs(query, out, |x, z| b.contains(x, z));
        } else {
            self.world.collect_block_aabbs(query, out);
        }
    }

    #[inline]
    fn block_slipperiness(&self, x: i32, y: i32, z: i32) -> f32 {
        self.world.block_slipperiness(x, y, z)
    }

    #[inline]
    fn is_chunk_loaded(&self, x: i32, z: i32) -> bool {
        self.world.is_chunk_loaded(x, z)
    }

    #[inline]
    fn is_in_water(&self, bb: Aabb) -> bool {
        self.world.is_in_water(bb)
    }

    #[inline]
    fn is_in_lava(&self, bb: Aabb) -> bool {
        self.world.is_in_lava(bb)
    }

    #[inline]
    fn is_on_ladder(&self, x: i32, y: i32, z: i32) -> bool {
        self.world.is_on_ladder(x, y, z)
    }

    #[inline]
    fn is_in_web(&self, bb: Aabb) -> bool {
        self.world.is_in_web(bb)
    }

    #[inline]
    fn is_any_liquid(&self, bb: Aabb) -> bool {
        self.world.is_any_liquid(bb)
    }

    #[inline]
    fn water_flow_vector_in_aabb(&self, bb: Aabb) -> Option<(f64, f64, f64)> {
        self.world.water_flow_vector_in_aabb(bb)
    }

    #[inline]
    fn is_soul_sand_at(&self, x: i32, y: i32, z: i32) -> Option<bool> {
        self.world.is_soul_sand_at(x, y, z)
    }

    #[inline]
    fn is_normal_cube_at(&self, x: i32, y: i32, z: i32) -> Option<bool> {
        self.world.is_normal_cube_at(x, y, z)
    }

    #[inline]
    fn is_air_at(&self, x: i32, y: i32, z: i32) -> Option<bool> {
        self.world.is_air_at(x, y, z)
    }

    #[inline]
    fn is_fence_like_at(&self, x: i32, y: i32, z: i32) -> Option<bool> {
        self.world.is_fence_like_at(x, y, z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn border_collision_uses_whole_columns_and_leaves_the_world_untouched() {
        let mut world = ClientWorld::new();
        // Keep both chunks loaded on opposite sides of x=0.
        world.set_block(0, 63, 0, 16);
        world.set_block(-1, 63, 0, 16);
        let mut border = WorldBorder::default();
        border.apply(WorldBorderEvent::SetSize { diameter: 5.5 }, 0.);
        let view = border.walking_world(&world, 0., 0.);
        for (start, end) in [(2.5, 2.98), (-2.98, -2.5), (2.9, 3.2), (-3.2, -2.9)] {
            let query = Aabb::new(start, 64.1, 0.1, end, 64.8, 0.9);
            let mut out = Vec::new();
            view.collect_block_aabbs(query, &mut out);
            assert_eq!(out.len(), usize::from(start < -3. || end > 3.));
            out.clear();
            world.collect_block_aabbs(query, &mut out);
            assert!(out.is_empty());
        }
    }

    #[test]
    fn correction_outside_can_return_before_border_collision_reengages() {
        let mut world = ClientWorld::new();
        world.set_block(0, 63, 0, 16);
        let mut border = WorldBorder::default();
        border.apply(WorldBorderEvent::SetSize { diameter: 6. }, 0.);
        let mut blocked = |x| {
            let mut out = Vec::new();
            let query = Aabb::new(2.9, 64.1, 0.1, 3.1, 64.8, 0.9);
            border.walking_world(&world, x, 0.).collect_block_aabbs(query, &mut out);
            !out.is_empty()
        };
        assert!(blocked(2.5));
        assert!(!blocked(4.5));
        assert!(!blocked(2.5));
        assert!(blocked(1.5));
        assert!(blocked(2.5));
    }

    #[test]
    fn border_interpolates_then_stops_and_respects_new_packets() {
        let mut border = WorldBorder::default();
        border.apply(
            WorldBorderEvent::LerpSize {
                old_diameter: 100.,
                new_diameter: 200.,
                speed: 500,
            },
            100.,
        );
        assert_eq!(border.params.status, WorldBorderStatus::Growing);
        border.tick(350.);
        assert_eq!(border.params.radius, 75.);
        border.tick(600.);
        assert_eq!(border.params.radius, 100.);
        assert_eq!(border.params.status, WorldBorderStatus::Stationary);
        border.apply(
            WorldBorderEvent::LerpSize {
                old_diameter: 200.,
                new_diameter: 120.,
                speed: 1000,
            },
            610.,
        );
        assert_eq!(border.params.status, WorldBorderStatus::Shrinking);
        border.apply(WorldBorderEvent::SetSize { diameter: 40. }, 700.);
        border.tick(1000.);
        assert_eq!(border.params.status, WorldBorderStatus::Stationary);
        assert_eq!(border.params.radius, 20.);
    }
}
