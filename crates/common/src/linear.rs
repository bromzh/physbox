//! Reusable three-dimensional vector transformations.

use bevy_math::DVec3;

/// Rotate a vector around Z by an angle in radians.
#[inline]
pub fn rotate_z(p: DVec3, angle: f64) -> DVec3 {
    let (sin, cos) = angle.sin_cos();
    DVec3::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y, p.z)
}

/// Distribution center position and its derivative by model time.
#[derive(Clone, Copy)]
pub struct Motion {
    pub position: DVec3,
    pub velocity: DVec3,
}

impl Motion {
    /// A center at rest in the scene frame.
    pub fn stationary(position: DVec3) -> Self {
        Self {
            position,
            velocity: DVec3::ZERO,
        }
    }

    /// Local linear approximation for a small time offset.
    pub fn at(self, offset: f64) -> DVec3 {
        self.position + offset * self.velocity
    }

    /// The interpolation derivative includes moving endpoints and interpolation fraction.
    pub fn interpolate(self, end: Self, fraction: f64, rate: f64) -> Self {
        Self {
            position: self.position.lerp(end.position, fraction),
            velocity: self.velocity.lerp(end.velocity, fraction)
                + rate * (end.position - self.position),
        }
    }
}
