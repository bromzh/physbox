//! Smooth retention of visible products: presentation geometry, not a physical force.
use crate::model::Motion;
use bevy::math::DVec3;
use physbox_common::noise::unit_hash;

/// Control points are independent of frame rate and particle iteration order.
fn control(seed: u64, index: u64, radius: f64) -> DVec3 {
    let key = (seed ^ (seed >> 32)).wrapping_add(index.wrapping_mul(0x9E3779B97F4A7C15)) as u32;
    let z = 2.0 * unit_hash(key.wrapping_add(17)) - 1.0;
    let angle = std::f64::consts::TAU * unit_hash(key.wrapping_add(91));
    let xy = (1.0 - z * z).sqrt();
    radius
        * (0.38 + 0.40 * unit_hash(key.wrapping_add(419)))
        * DVec3::new(xy * angle.cos(), xy * angle.sin(), z)
}

/// Uniform cubic B-spline: position, velocity and acceleration are continuous at knots.
fn wandering(seed: u64, phase: f64, duration: f64, radius: f64) -> Motion {
    let index = phase.floor() as u64;
    let u = phase.fract();
    let v = 1.0 - u;
    let points: [DVec3; 4] = std::array::from_fn(|i| control(seed, index + i as u64, radius));
    let weights = [
        v * v * v / 6.0,
        (3.0 * u * u * u - 6.0 * u * u + 4.0) / 6.0,
        (-3.0 * u * u * u + 3.0 * u * u + 3.0 * u + 1.0) / 6.0,
        u * u * u / 6.0,
    ];
    let derivative = [
        -0.5 * v * v,
        1.5 * u * u - 2.0 * u,
        -1.5 * u * u + u + 0.5,
        0.5 * u * u,
    ];
    Motion {
        position: points.iter().zip(weights).map(|(p, w)| *p * w).sum(),
        velocity: points
            .iter()
            .zip(derivative)
            .map(|(p, w)| *p * w / duration)
            .sum(),
    }
}

/// De Casteljau algorithm for a short bridge without accumulated error.
fn bezier<const N: usize>(mut points: [DVec3; N], u: f64) -> DVec3 {
    for count in (1..N).rev() {
        for i in 0..count {
            points[i] = points[i].lerp(points[i + 1], u);
        }
    }
    points[0]
}

/// C² bridge between two states for entering the volume and departing.
fn connect(start: Motion, a0: DVec3, end: Motion, a1: DVec3, u: f64, duration: f64) -> Motion {
    let points = [
        start.position,
        start.position + start.velocity * duration / 5.0,
        start.position
            + start.velocity * (2.0 * duration / 5.0)
            + a0 * (duration * duration / 20.0),
        end.position - end.velocity * (2.0 * duration / 5.0) + a1 * (duration * duration / 20.0),
        end.position - end.velocity * duration / 5.0,
        end.position,
    ];
    let derivative: [DVec3; 5] =
        std::array::from_fn(|i| (points[i + 1] - points[i]) * 5.0 / duration);
    Motion {
        position: bezier(points, u),
        velocity: bezier(derivative, u),
    }
}

/// With delayed exit, the particle wanders first and then smoothly reaches the edge,
/// rather than disappearing in mid-volume after its minimum flight time.
pub fn departing(
    origin: DVec3,
    velocity: DVec3,
    seed: u64,
    age: f64,
    exit_age: f64,
    radius: f64,
) -> Motion {
    let duration = (3.6 / velocity.length().max(1e-12)).min(exit_age).max(1e-6);
    let begin = (exit_age - duration).max(0.0);
    if age <= begin {
        return sample(origin, velocity, seed, age, true, radius);
    }
    let start = sample(origin, velocity, seed, begin, true, radius);
    let h = 1e-4;
    let acceleration = (sample(origin, velocity, seed, begin + h, true, radius).velocity
        - sample(origin, velocity, seed, begin - h, true, radius).velocity)
        / (2.0 * h);
    let direction = (start.position.normalize_or_zero()
        + 0.45 * start.velocity.normalize_or_zero())
    .normalize_or_zero();
    let direction = if direction.length_squared() > 0.0 {
        direction
    } else {
        velocity.normalize_or_zero()
    };
    let along = start.position.dot(direction);
    let distance = (-along
        + (along * along + radius * radius - start.position.length_squared())
            .max(0.0)
            .sqrt())
    .max(0.0);
    let end = Motion {
        position: start.position + distance * direction,
        velocity: direction * velocity.length(),
    };
    connect(
        start,
        acceleration,
        end,
        DVec3::ZERO,
        ((age - begin) / duration).clamp(0.0, 1.0),
        duration,
    )
}

/// Straight initial flight followed by a C² bridge and spatial wandering inside the volume.
/// An undelayed departing particle follows its momentum without reflection.
pub fn sample(
    origin: DVec3,
    velocity: DVec3,
    seed: u64,
    age: f64,
    retain: bool,
    radius: f64,
) -> Motion {
    let age = age.max(0.0);
    let speed = velocity.length();
    if !retain || speed < 1e-12 {
        return Motion {
            position: origin + age * velocity,
            velocity,
        };
    }
    let direction = velocity / speed;
    let turn_radius = 0.6 * radius;
    let delay = if origin.length() < turn_radius {
        let along = origin.dot(direction);
        (-along + (along * along + turn_radius * turn_radius - origin.length_squared()).sqrt())
            / speed
    } else {
        0.0
    };
    if age < delay {
        return Motion {
            position: origin + age * velocity,
            velocity,
        };
    }
    let duration = 2.4 / speed;
    let phase = (age - delay) / duration;
    if phase >= 1.0 {
        return wandering(seed, phase - 1.0, duration, radius);
    }
    let anchor = origin + delay * velocity;
    // New products near the wall may already have outward momentum. Their first
    // visible bend must stay inside the volume without teleportation.
    let along = anchor.dot(direction);
    let bound = 0.96 * radius;
    let room = (-along
        + (along * along + bound * bound - anchor.length_squared())
            .max(0.0)
            .sqrt())
    .max(0.0);
    let initial = velocity * (0.85 * room / (0.4 * duration * speed)).min(1.0);
    let end = wandering(seed, 0.0, duration, radius);
    let acceleration = (control(seed, 0, radius) - 2.0 * control(seed, 1, radius)
        + control(seed, 2, radius))
        / (duration * duration);
    connect(
        Motion {
            position: anchor,
            velocity: initial,
        },
        DVec3::ZERO,
        end,
        acceleration,
        phase,
        duration,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delayed_departures_reach_the_edge_smoothly() {
        let v = DVec3::new(1.6, 0.4, -0.2);
        let radius = 4.2;
        for seed in 0..32 {
            for i in 1..1600 {
                let t = i as f64 * 0.005;
                let h = 1e-5;
                let m = departing(DVec3::ZERO, v, seed, t, 8.0, radius);
                assert!(m.position.length() < radius + 1e-9);
                if t < 8.0 {
                    let numerical = (departing(DVec3::ZERO, v, seed, t + h, 8.0, radius).position
                        - departing(DVec3::ZERO, v, seed, t - h, 8.0, radius).position)
                        / (2.0 * h);
                    assert!((numerical - m.velocity).length() < 1e-5);
                }
            }
            assert!(
                (departing(DVec3::ZERO, v, seed, 8.0, 8.0, radius)
                    .position
                    .length()
                    - radius)
                    .abs()
                    < 1e-10
            );
        }
    }
    #[test]
    fn retained_paths_are_bounded_spatial_independent_and_continuous() {
        let v = DVec3::new(1.5, 0.3, 0.4);
        let origin = DVec3::new(0.2, -0.4, 0.1);
        let radius = 4.2;
        for seed in [1, 2, 731, 5017] {
            let mut previous = sample(origin, v, seed, 0.0, true, radius);
            let mut min = DVec3::splat(f64::INFINITY);
            let mut max = DVec3::splat(f64::NEG_INFINITY);
            for i in 1..12000 {
                let t = i as f64 * 0.005;
                let current = sample(origin, v, seed, t, true, radius);
                assert!(current.position.length() < radius);
                assert!((current.position - previous.position).length() < 0.04);
                assert!(
                    (current.velocity - previous.velocity).length() < 0.1,
                    "seed {seed} t {t}"
                );
                let h = 1e-5;
                let numeric = (sample(origin, v, seed, t + h, true, radius).position
                    - sample(origin, v, seed, t - h, true, radius).position)
                    / (2.0 * h);
                assert!((numeric - current.velocity).length() < 1e-6);
                min = min.min(current.position);
                max = max.max(current.position);
                previous = current;
            }
            assert!((max - min).min_element() > 1.0);
        }
        assert!(
            (sample(origin, v, 1, 12.0, true, radius).position
                - sample(origin, v, 2, 12.0, true, radius).position)
                .length()
                > 0.1
        );
        let free = sample(origin, v, 1, 20.0, false, radius);
        assert_eq!(free.position, origin + 20.0 * v);
        assert_eq!(free.velocity, v);
    }
}
