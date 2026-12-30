//! Mounted movement, horse jumps, boat physics and minecart interpolation.
//! The client sends rider input separately from the player's position.

mod boat;
mod minecart;
mod mounts;
mod rails;
mod riding;
#[cfg(test)]
mod tests;

pub use boat::*;
pub use minecart::*;
pub use mounts::*;
pub use rails::*;
pub use riding::*;

pub use crate::aabb::Aabb as VehicleAabb;
pub use valkyria_core::{Vec3d, jmath::floor_double};

/// Vanilla `MathHelper.wrapAngleTo180_double(double)`.
#[inline]
pub fn wrap_angle_to_180_double(mut value: f64) -> f64 {
    value %= 360.0;
    if value >= 180.0 {
        value -= 360.0;
    }
    if value < -180.0 {
        value += 360.0;
    }
    value
}

/// Vanilla `MathHelper.wrapAngleTo180_float(float)`.
#[inline]
pub fn wrap_angle_to_180_float(mut value: f32) -> f32 {
    value %= 360.0_f32;
    if value >= 180.0_f32 {
        value -= 360.0_f32;
    }
    if value < -180.0_f32 {
        value += 360.0_f32;
    }
    value
}
