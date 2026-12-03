//! Shared clouds, samples and transparent shells for 3D scenes.

mod adaptive;
#[cfg(feature = "gpu")]
pub mod gpu;
mod layer;
pub use adaptive::{AutoPoints, auto_points_controls};
mod surface;

use crate::{linear::Motion, noise::unit_hash};
use bevy_math::DVec3;
use rand::{Rng, rngs::StdRng};
use std::f64::consts::TAU;

pub use layer::{
    CloudBatch, CloudDisplay, CloudLabel, CloudLayer, cloud_controls, cloud_controls_with,
    label_formula, paint_points,
};
pub use surface::{MAX_RADIUS, ShellDetail};

pub const POINT_LIMIT: f64 = 3.3;
const LIFETIMES: usize = 64;
const LOBE_COUNT: usize = 14;

/// Packet pulsation with independent local protrusions and depressions.
#[derive(Clone, Copy)]
pub struct Deformation {
    scale: f64,
    rate: f64,
    lobes: Option<[Lobe; LOBE_COUNT]>,
}

/// Radial deformation of one region and its time derivative.
#[derive(Clone, Copy)]
struct Lobe {
    height: f64,
    rate: f64,
}

impl Deformation {
    /// Set weak radial pulsation shared across all directions.
    pub fn at(time: f64, phase: f64) -> Self {
        let frequency = 2.2;
        let amplitude = 0.035;
        let (sine, cosine) = (frequency * time + phase).sin_cos();
        Self {
            scale: 1.0 + amplitude * sine,
            rate: amplitude * frequency * cosine,
            lobes: None,
        }
    }

    /// Neighboring regions change at different rates with short transitions.
    pub fn irregular(time: f64, index: usize) -> Self {
        let mut shape = Self::at(time, 1.3 * index as f64);
        shape.lobes = Some(std::array::from_fn(|i| {
            let seed = (1 + i + LOBE_COUNT * index) as u32;
            let frequency = 6.7 + 0.53 * (i * 5 % 11) as f64 + 0.24 * index as f64;
            let clock = time * frequency + f64::from(seed) * 0.371;
            let step = clock.floor() as u32;
            // Short smooth transitions alternate with holds independently of FPS.
            let blend = ((clock.fract() - 0.14) / 0.68).clamp(0.0, 1.0);
            let value = |step: u32| {
                let key = step.wrapping_add(seed.wrapping_mul(0x9E37_79B9));
                0.98 * unit_hash(key) - 0.42
            };
            let from = value(step);
            let delta = value(step.wrapping_add(1)) - from;
            Lobe {
                height: from + delta * blend.powi(2) * (3.0 - 2.0 * blend),
                rate: delta * 6.0 * blend * (1.0 - blend) * frequency / 0.68,
            }
        }));
        shape
    }

    /// Shape descriptor with fast surface relief.
    pub fn is_irregular(self) -> bool {
        self.lobes.is_some()
    }

    /// Radial scale and rate of change; the cloud core changes less than the surface.
    fn radial(&self, offset: DVec3) -> (f64, f64) {
        let Some(lobes) = &self.lobes else {
            return (self.scale, self.rate);
        };
        let r2 = offset.length_squared();
        let direction = offset / r2.max(1e-24).sqrt();
        // Regions point toward cube faces/corners; normalization limits depression depth.
        let DVec3 { x, y, z } = direction;
        let k = 1.0 / 3.0_f64.sqrt();
        let axes = [
            k * (x + y + z),
            k * (x + y - z),
            k * (x - y + z),
            k * (-x + y + z),
            x,
            y,
            z,
        ];
        let mut weight_sum = 0.0;
        let mut height = 0.0;
        let mut height_rate = 0.0;
        for (cosine, lobe) in axes.into_iter().chain(axes.map(|d| -d)).zip(lobes) {
            let weight = ((cosine - 0.58).max(0.0) / 0.42).powi(2);
            weight_sum += weight;
            height += weight * lobe.height;
            height_rate += weight * lobe.rate;
        }
        let gain = r2 / (r2 + 0.9) / weight_sum.max(1.0);
        let local = 1.0 + gain * height;
        (
            self.scale * local,
            self.rate * local + self.scale * gain * height_rate,
        )
    }
}

/// Packet with deformed Gaussian samples and current ρv.
///
/// r = R + σs(ξ,t)ξ, v = dR/dt + σ(∂s/∂t)ξ for a fixed sample ξ.
#[derive(Clone, Copy)]
pub struct Gaussian {
    center: Motion,
    sigma: f64,
    deformation: Deformation,
}

impl Gaussian {
    /// Set center motion, rest width and its modulation.
    #[inline]
    pub fn new(center: Motion, sigma: f64, deformation: Deformation) -> Self {
        Self {
            center,
            sigma,
            deformation,
        }
    }
    /// Inertia in packet-local coordinates does not stretch a small packet beyond its shell.
    /// Boundary clearance keeps the outer shape fixed while interior points lag slightly.
    pub(crate) fn transported_normal(&self, normal: DVec3, displacement: DVec3) -> DVec3 {
        if displacement == DVec3::ZERO || self.sigma <= 0.0 {
            return normal;
        }
        let margin = (POINT_LIMIT - normal.length()).max(0.0) * 0.5;
        let drift = displacement / (self.sigma * self.deformation.scale);
        normal + drift.clamp_length_max(0.35_f64.min(margin))
    }

    /// Transform a point or shell-vertex offset.
    pub fn offset(&self, normal: DVec3) -> DVec3 {
        self.sigma * self.deformation.radial(normal).0 * normal
    }

    /// Calculate sample position and instantaneous velocity j/ρ there.
    #[inline]
    pub fn sample(&self, normal: DVec3) -> Motion {
        let (scale, rate) = self.deformation.radial(normal);
        Motion {
            position: self.position(self.sigma * scale * normal),
            velocity: self.center.velocity + self.sigma * rate * normal,
        }
    }

    /// Convert a shell vertex from offset to model coordinates.
    #[inline]
    pub fn position(&self, offset: DVec3) -> DVec3 {
        self.center.position + offset
    }

    /// Mark packets whose shell changes rapidly.
    pub fn is_irregular(&self) -> bool {
        self.deformation.is_irregular()
    }

    /// Bound trace length by instantaneous speed and visible packet region.
    #[inline]
    pub fn trace_start(&self, sample: Motion, offset_radius: f64) -> DVec3 {
        let speed = (sample.velocity / (self.sigma * self.deformation.scale)).length();
        let lag = ((POINT_LIMIT - offset_radius) / speed.max(1e-12)).min(0.14);
        let tail = sample.at(-lag);
        if self.is_irregular() {
            let local = tail - self.center.position;
            if local.length_squared()
                > self
                    .offset(local.normalize_or_zero() * POINT_LIMIT)
                    .length_squared()
            {
                return sample.position;
            }
        }
        tail
    }
}

/// Two independent normal offsets of one sample.
#[derive(Clone, Copy)]
pub struct Sample {
    pub first: DVec3,
    pub second: DVec3,
}

impl Sample {
    /// Orthogonal mixing preserves the standard normal distribution.
    pub fn offset(self, phase: SamplePhase) -> DVec3 {
        phase.cosine * self.first + phase.sine * self.second
    }
}

/// Orthogonal rotations of normal-vector pairs add samples without narrowing the cloud.
pub trait SampleGroup: Copy {
    fn rotated(self, s: f64, c: f64) -> Self;
}
impl SampleGroup for Sample {
    fn rotated(self, s: f64, c: f64) -> Self {
        Self {
            first: c * self.first + s * self.second,
            second: -s * self.first + c * self.second,
        }
    }
}
impl SampleGroup for [Sample; 3] {
    fn rotated(self, s: f64, c: f64) -> Self {
        self.map(|p| p.rotated(s, c))
    }
}
/// The virtual bank preserves the ×1 sample set and extends it up to ×4.
static SAMPLE_ROTATIONS: std::sync::LazyLock<[(f64, f64); 4]> =
    std::sync::LazyLock::new(|| std::array::from_fn(|i| (i as f64 * 2.3999632297).sin_cos()));
pub struct ScaledSamples<'a, T> {
    data: &'a [T],
    next: usize,
    end: usize,
}
impl<'a, T: SampleGroup> ScaledSamples<'a, T> {
    pub(super) fn new(data: &'a [T], end: usize) -> Self {
        Self { data, next: 0, end }
    }
}
impl<T: SampleGroup> Iterator for ScaledSamples<'_, T> {
    type Item = (usize, T);
    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.end || self.data.is_empty() {
            return None;
        }
        let index = self.next;
        self.next += 1;
        if index < self.data.len() {
            return Some((index, self.data[index]));
        }
        let replica = index / self.data.len();
        let sample = self.data[index % self.data.len()];
        let sample = if replica == 0 {
            sample
        } else {
            let (s, c) = SAMPLE_ROTATIONS[replica];
            sample.rotated(s, c)
        };
        Some((index, sample))
    }
    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        self.next = self.next.saturating_add(n).min(self.end);
        self.next()
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.end - self.next;
        (n, Some(n))
    }
}

/// Two-offset blend and sample visibility at the current lifetime phase.
#[derive(Clone, Copy)]
pub struct SamplePhase {
    /// Sample lifetime number; visual state changes only at rebirth.
    pub generation: u32,
    sine: f64,
    cosine: f64,
    pub opacity: f32,
}

/// Compute phases once per frame and distribute them among points.
pub struct SampleAnimation([SamplePhase; LIFETIMES]);

impl SampleAnimation {
    /// Stagger births in time and change offsets during the hidden cycle portion.
    pub fn new(time: f64) -> Self {
        let smooth = |x: f64| {
            let x = x.clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        Self(std::array::from_fn(|i| {
            let rate = 0.52 + ((i * 7) % 13) as f64 * 0.028;
            let clock = time * rate + i as f64 / LIFETIMES as f64;
            let age = clock.fract();
            let angle = 2.399_963_23 * (i as f64 + clock.floor()) + age * 1.3;
            let (sine, cosine) = angle.sin_cos();
            let opacity = smooth(age / 0.17) * smooth((0.91 - age) / 0.23);
            SamplePhase {
                generation: clock.floor() as u32,
                sine,
                cosine,
                opacity: opacity as f32,
            }
        }))
    }

    /// Select a sample phase; use a common phase for a valence triple.
    pub fn phase(&self, index: usize) -> SamplePhase {
        self.0[index % LIFETIMES]
    }
}

/// Independent sample set for equally sized packets.
pub struct PacketSamples {
    data: Vec<Sample>,
    count: usize,
}

impl PacketSamples {
    /// Create a separate reproducible packet bank with a specified seed.
    pub fn seeded(seed: u64, packets: usize, count: usize) -> Self {
        use rand::SeedableRng;
        Self::new(&mut StdRng::seed_from_u64(seed), packets, count)
    }

    /// Generate two 3D normal samples per sample point.
    pub fn new(rng: &mut StdRng, packets: usize, count: usize) -> Self {
        let data = (0..packets * count).map(|_| Sample::normal(rng)).collect();
        Self { data, count }
    }

    /// Return the immutable sample set of a specified packet.
    pub fn packet(&self, index: usize) -> &[Sample] {
        let start = index * self.count;
        &self.data[start..start + self.count]
    }
}

impl Sample {
    /// Sample-rotation derivative within a lifetime; birth changes only the hidden phase.
    pub fn velocity(self, phase: SamplePhase, index: usize) -> DVec3 {
        let index = index % LIFETIMES;
        let rate = 0.52 + ((index * 7) % 13) as f64 * 0.028;
        1.3 * rate * (phase.cosine * self.second - phase.sine * self.first)
    }
    /// Create an independent pair of standard-normal offsets.
    pub fn normal(rng: &mut StdRng) -> Self {
        Self {
            first: normal(rng),
            second: normal(rng),
        }
    }
}

/// Three independent standard-normal coordinates using Box–Muller.
pub fn normal(rng: &mut StdRng) -> DVec3 {
    let mut pair = || {
        let radius = (-2.0 * (-rng.random::<f64>()).ln_1p()).sqrt();
        let (sine, cosine) = (TAU * rng.random::<f64>()).sin_cos();
        (radius * cosine, radius * sine)
    };
    let (x, y) = pair();
    DVec3::new(x, y, pair().0)
}

/// Cloud point count: uniformly styled Points × tab-budget multiplier across tabs.
/// `hint` explains this model's 1× budget.
pub fn count_controls(
    ui: &mut egui::Ui,
    points: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    hint: &str,
) -> egui::Response {
    crate::ui::slider_row(
        ui,
        physbox_common::tr!("Points"),
        egui::Slider::new(points, range)
            .logarithmic(true)
            .suffix("×")
            .max_decimals(2),
    )
    .on_hover_text(hint)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fast_transport_keeps_small_packets_inside_their_deformed_support() {
        for sigma in [0.016, 0.024, 0.055, 0.41] {
            for time in [0.0, 0.17, 1.3, 4.2] {
                for shape in [Deformation::at(time, 0.0), Deformation::irregular(time, 2)] {
                    let packet = Gaussian::new(Motion::stationary(DVec3::ZERO), sigma, shape);
                    for direction in [DVec3::X, DVec3::Y, DVec3::Z, DVec3::ONE.normalize()] {
                        for radius in [0.0, 1.0, 2.7, 3.29] {
                            let normal = direction * radius;
                            for velocity in [DVec3::ZERO, DVec3::new(1000.0, -700.0, 400.0)] {
                                let moved = packet.transported_normal(normal, velocity * 0.05);
                                assert!(moved.length() <= POINT_LIMIT);
                                assert!(moved.distance(normal) <= 0.3500001);
                                let point = packet.sample(moved).position;
                                let boundary =
                                    packet.offset(point.normalize_or_zero() * POINT_LIMIT);
                                assert!(point.length() <= boundary.length() + 1e-12);
                                if velocity == DVec3::ZERO {
                                    assert_eq!(moved, normal);
                                }
                            }
                        }
                    }
                }
            }
        }
        let big = Gaussian::new(
            Motion::stationary(DVec3::ZERO),
            1.0,
            Deformation::at(0.0, 0.0),
        );
        let drift = DVec3::new(-0.02, 0.01, 0.0);
        assert!(
            big.sample(big.transported_normal(DVec3::ZERO, drift))
                .position
                .distance(drift)
                < 1e-12
        );
    }

    #[test]
    fn extra_normal_samples_are_distinct_and_keep_the_distribution() {
        let samples = PacketSamples::seeded(19, 1, 8192);
        let animation = SampleAnimation::new(0.4);
        let original = samples.packet(0);
        let scaled: Vec<_> = ScaledSamples::new(original, 4 * original.len()).collect();
        for i in 0..original.len() {
            assert_eq!(scaled[i].1.first, original[i].first);
        }
        assert_ne!(scaled[0].1.first, scaled[original.len()].1.first);
        for bank in scaled.chunks(original.len()) {
            let variance = bank
                .iter()
                .map(|(i, s)| s.offset(animation.phase(*i)).length_squared())
                .sum::<f64>()
                / bank.len() as f64;
            assert!((variance - 3.0).abs() < 0.12);
        }
    }

    /// Verify asymmetry, rapid local changes and sample transport velocity.
    #[test]
    fn irregular_shape_changes_locally_and_transports_samples() {
        let center = Motion {
            position: DVec3::X * 0.6,
            velocity: DVec3::new(0.2, 0.7, 0.3),
        };
        let at = |time, index| {
            Gaussian::new(
                Motion {
                    position: center.at(time),
                    ..center
                },
                1.0,
                Deformation::irregular(time, index),
            )
        };
        let direction = DVec3::ONE.normalize();
        let edge = 3.0 * direction;
        let point = 0.6 * direction;
        let mut largest_asymmetry: f64 = 0.0;
        let mut largest_change: f64 = 0.0;
        let h = 1e-6;
        for i in 0..50 {
            let time = 0.029 + 0.02 * f64::from(i);
            let current = at(time, 0);
            let radius = current.offset(edge).length();
            largest_asymmetry =
                largest_asymmetry.max((radius - current.offset(-edge).length()).abs());
            largest_change =
                largest_change.max((radius - at(time + 0.07, 0).offset(edge).length()).abs());
            for offset in [point, edge] {
                let measured = (at(time + h, 0).sample(offset).position
                    - at(time - h, 0).sample(offset).position)
                    / (2.0 * h);
                assert!(current.sample(offset).velocity.distance(measured) < 1e-6);
            }
            assert!(current.offset(edge * 1.15).length() > radius);
        }
        assert!(largest_asymmetry > 0.8);
        assert!(largest_change > 0.8);
        assert!(at(0.0, 0).offset(edge).distance(at(0.0, 1).offset(edge)) > 0.1);
    }

    /// Finite differences check continuity with moving centers and changing widths.
    #[test]
    fn interpolated_packet_transport_matches_probability_current() {
        let junction = Motion {
            position: DVec3::new(0.1, 0.2, -0.1),
            velocity: DVec3::new(-0.1, 0.3, 0.25),
        };
        let quark = Motion {
            position: DVec3::new(0.5, -0.25, 0.7),
            velocity: DVec3::new(0.1, -0.2, 0.1),
        };
        let fraction = 0.4;
        let rate = 0.7;
        let sigma: f64 = 0.24;
        let motion = junction.interpolate(quark, fraction, rate);
        let offset = DVec3::new(0.4, -0.6, 0.3);
        let deformation = Deformation::at(0.0, 0.1);
        let packet = Gaussian::new(motion, sigma, deformation);
        let point = packet.sample(offset);
        let moving_center = |dt| junction.at(dt).lerp(quark.at(dt), fraction + rate * dt);
        let density = |position: DVec3, dt| {
            let width = sigma * Deformation::at(dt, 0.1).scale;
            let normal = (position - moving_center(dt)) / width;
            (-0.5 * normal.length_squared()).exp() / width.powi(3)
        };
        let h = 1e-5;
        let advected = |dt| moving_center(dt) + sigma * Deformation::at(dt, 0.1).scale * offset;
        let measured_velocity = (advected(h) - advected(-h)) / (2.0 * h);
        assert!(point.velocity.distance(measured_velocity) < 1e-9);
        let time_derivative =
            (density(point.position, h) - density(point.position, -h)) / (2.0 * h);
        let current = |position| {
            let normal = (position - motion.position) / (sigma * deformation.scale);
            density(position, 0.0) * packet.sample(normal).velocity
        };
        let divergence: f64 = [DVec3::X, DVec3::Y, DVec3::Z]
            .into_iter()
            .map(|axis| {
                (current(point.position + axis * h) - current(point.position - axis * h)).dot(axis)
                    / (2.0 * h)
            })
            .sum();
        assert!((time_derivative + divergence).abs() < 1e-6);
    }
}
