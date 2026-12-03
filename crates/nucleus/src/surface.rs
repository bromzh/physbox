//! Compact scene coordinates and smoothly merging nucleon surfaces.

use bevy_math::DVec3;
use egui::Color32;
use physbox_common::{isosurface::Isosurface, linear::Motion};

/// Bring centers closer visually without changing cloud radii.
/// Scale velocities too, keeping points and pion exchange consistent.
pub const SPACING: f64 = 0.48;
const RADIUS: f64 = 0.39;
const BLEND: f64 = 0.23;

/// Convert effective-model center motion into scene coordinates.
pub fn compact(motion: Motion) -> Motion {
    Motion {
        position: SPACING * motion.position,
        velocity: SPACING * motion.velocity,
    }
}

/// Spherical fields with shared small, temporally continuous relief.
pub struct NucleonSurface {
    centers: Vec<DVec3>,
    colors: Vec<Color32>,
    ripple: DVec3,
    radius: f64,
    blend: f64,
}

impl NucleonSurface {
    /// Store centers and colors for the field and smooth tint blending.
    pub fn new(particles: impl Iterator<Item = (DVec3, Color32)>, time: f64) -> Self {
        Self::with_radius(particles, time, RADIUS)
    }
    /// Allow metric scenes to use the physical 95%-shell size.
    pub fn with_radius(
        particles: impl Iterator<Item = (DVec3, Color32)>,
        time: f64,
        radius: f64,
    ) -> Self {
        let (centers, colors) = particles.unzip();
        Self {
            centers,
            colors,
            radius,
            blend: BLEND * radius / RADIUS,
            ripple: DVec3::new(
                (time * 2.7).sin(),
                (time * 3.1 + 1.2).sin(),
                (time * 2.3 + 3.4).cos(),
            ),
        }
    }

    /// A polynomial smooth distance union removes internal walls.
    /// Away from contact the field matches an individual sphere with fine relief.
    fn field(&self, point: DVec3) -> f64 {
        self.centers
            .iter()
            .fold(f64::INFINITY, |distance, &center| {
                let offset = point - center;
                let length = offset.length();
                let direction = offset / length.max(1e-12);
                let noise = self.ripple.dot(DVec3::new(
                    direction.x * direction.y,
                    direction.y * direction.z,
                    direction.z * direction.x,
                ));
                let sphere = length - self.radius - 0.035 * self.radius / RADIUS * noise;
                let h = (self.blend - (distance - sphere).abs()).max(0.0) / self.blend;
                distance.min(sphere) - self.blend * h * h * 0.25
            })
    }

    /// Derivative of the same field, including relief and smooth-union weights.
    fn gradient(&self, point: DVec3) -> DVec3 {
        let mut distance = f64::INFINITY;
        let mut gradient = DVec3::ZERO;
        let amplitude = 0.035 * self.radius / RADIUS;
        for &center in &self.centers {
            let d = point - center;
            let r2 = d.length_squared().max(1e-24);
            let r = r2.sqrt();
            let q = self.ripple.dot(DVec3::new(d.x * d.y, d.y * d.z, d.z * d.x));
            let dq = DVec3::new(
                self.ripple.x * d.y + self.ripple.z * d.z,
                self.ripple.x * d.x + self.ripple.y * d.z,
                self.ripple.y * d.y + self.ripple.z * d.x,
            );
            let sphere = r - self.radius - amplitude * q / r2;
            let g = d / r - amplitude * (dq / r2 - 2.0 * q * d / (r2 * r2));
            let h = (self.blend - (distance - sphere).abs()).max(0.0) / self.blend;
            let weight = 0.5 * h;
            gradient = if distance < sphere {
                gradient * (1.0 - weight) + g * weight
            } else {
                g * (1.0 - weight) + gradient * weight
            };
            distance = distance.min(sphere) - self.blend * h * h * 0.25;
        }
        gradient
    }

    /// Bound the grid by actual centers; 30 cells per axis suffice for a smooth contour.
    pub fn mesh(&self) -> Isosurface {
        self.mesh_with_cells(30)
    }
    /// Reduce cell count for distant views of large nuclei while retaining smooth normals.
    pub fn mesh_with_cells(&self, cells: usize) -> Isosurface {
        let _profile = physbox_common::profile::scope("merged surface");
        if self.centers.is_empty() {
            return Isosurface::default();
        }
        let padding = DVec3::splat(self.radius + self.blend);
        let min = self.centers.iter().copied().reduce(DVec3::min).unwrap() - padding;
        let max = self.centers.iter().copied().reduce(DVec3::max).unwrap() + padding;
        Isosurface::extract_with_gradient(min, max, cells, |p| self.field(p), |p| self.gradient(p))
    }

    /// Blend proton/neutron colors only near touching surfaces.
    pub fn color(&self, point: DVec3) -> Color32 {
        let mut sum = DVec3::ZERO;
        let mut total = 0.0;
        for (&center, &color) in self.centers.iter().zip(&self.colors) {
            let weight = 1.0 / point.distance_squared(center).max(0.001).powi(4);
            sum += weight * DVec3::new(color.r() as f64, color.g() as f64, color.b() as f64);
            total += weight;
        }
        let rgb = sum / total.max(1e-12);
        Color32::from_rgb(rgb.x as u8, rgb.y as u8, rgb.z as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fast normals match the original field derivative even at mergers.
    #[test]
    fn analytic_normals_match_finite_difference_field() {
        let surface = NucleonSurface::with_radius(
            [
                (-0.6 * DVec3::X, Color32::RED),
                (0.6 * DVec3::X, Color32::BLUE),
            ]
            .into_iter(),
            0.73,
            1.5,
        );
        for i in 0..200 {
            let angle = i as f64 * 2.39996323;
            let p = DVec3::new(
                1.8 * angle.cos(),
                1.2 * angle.sin(),
                0.9 * (angle * 1.7).sin(),
            );
            let h = 1e-5;
            let numeric = DVec3::from_array([DVec3::X, DVec3::Y, DVec3::Z].map(|axis| {
                (surface.field(p + h * axis) - surface.field(p - h * axis)) / (2.0 * h)
            }));
            assert!(surface.gradient(p).distance(numeric) < 1e-6);
        }
    }

    /// Verify a closed mesh and component count through shared edges.
    fn closed_components(mesh: &Isosurface) -> usize {
        use std::collections::HashMap;
        let mut edges = HashMap::new();
        let mut neighbors = vec![Vec::new(); mesh.positions.len()];
        for &[a, b, c] in &mesh.triangles {
            for (a, b) in [(a, b), (b, c), (c, a)] {
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                neighbors[a].push(b);
                neighbors[b].push(a);
            }
        }
        assert!(
            edges.values().all(|&count| count == 2),
            "open or internal face"
        );
        let mut seen = vec![false; mesh.positions.len()];
        let mut components = 0;
        for start in 0..seen.len() {
            if seen[start] {
                continue;
            }
            components += 1;
            let mut pending = vec![start];
            while let Some(i) = pending.pop() {
                if std::mem::replace(&mut seen[i], true) {
                    continue;
                }
                pending.extend(&neighbors[i]);
            }
        }
        components
    }

    /// Contact is filled by the combined field; a distant pair keeps an empty gap.
    #[test]
    fn nearby_shells_merge_without_internal_walls() {
        let pair = |distance: f64| {
            NucleonSurface::new(
                [-distance * DVec3::X, distance * DVec3::X]
                    .into_iter()
                    .map(|p| (p, Color32::WHITE)),
                0.0,
            )
        };
        let close = pair(0.38);
        assert!(close.field(DVec3::ZERO) < 0.0);
        for i in 0..=100 {
            assert!(close.field(DVec3::X * (i as f64 / 100.0 - 0.5)) < 0.0);
        }
        assert!(pair(0.7).field(DVec3::ZERO) > 0.0);
        let mesh = close.mesh();
        assert!(!mesh.triangles.is_empty());
        assert_eq!(closed_components(&mesh), 1);
        assert_eq!(closed_components(&pair(0.7).mesh()), 2);
        for (&p, &normal) in mesh.positions.iter().zip(&mesh.normals) {
            assert!(close.field(p).abs() < 0.006);
            assert!(normal.is_finite() && (normal.length() - 1.0).abs() < 1e-9);
        }
    }

    /// Use the same display scale for centers, velocities and virtual exchange.
    #[test]
    fn compact_motion_preserves_relative_motion() {
        let motion = Motion {
            position: DVec3::new(1.0, -0.3, 0.7),
            velocity: DVec3::new(0.2, 0.4, -0.1),
        };
        assert!((SPACING * motion.at(0.1)).distance(compact(motion).at(0.1)) < 1e-12);
        assert_eq!(compact(motion).position, SPACING * motion.position);
    }
}
