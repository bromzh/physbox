//! Triangulated translucent shells with animated relief.

use super::Gaussian;
use crate::{noise::unit_hash, viewport::View};
use bevy_math::DVec3;
use egui::{Color32, Mesh, Pos2, epaint::Vertex};
use std::{collections::HashMap, f64::consts::FRAC_1_SQRT_2, sync::LazyLock};

const SURFACE_RADIUS: f64 = 3.72;
const COARSE_AMPLITUDE: f64 = 0.048;
const FINE_AMPLITUDE: f64 = 0.046;
pub const MAX_RADIUS: f64 = SURFACE_RADIUS * (1.0 + COARSE_AMPLITUDE + FINE_AMPLITUDE);

/// Shared shell vertices and faces for depth sorting with points.
#[derive(Default)]
pub struct Shells {
    pub vertices: Vec<Vertex>,
    pub faces: Vec<Face>,
}

/// Transparent face indexing the shared vertex array.
#[derive(Clone, Copy)]
pub struct Face {
    pub depth: f32,
    pub(super) indices: [u32; 3],
}

impl Face {
    /// Add a face without duplicating its vertices.
    pub fn append(self, mesh: &mut Mesh) {
        let [a, b, c] = self.indices;
        mesh.add_triangle(a, b, c);
    }
}

impl Shells {
    /// Merge independently prepared surfaces, remapping face indices.
    pub fn merge(&mut self, mut other: Self) {
        let start = self.vertices.len() as u32;
        for face in &mut other.faces {
            for index in &mut face.indices {
                *index += start;
            }
        }
        self.vertices.append(&mut other.vertices);
        self.faces.append(&mut other.faces);
    }
    /// Project any smooth surface into the scene's shared transparent layer.
    pub fn append_surface(
        &mut self,
        view: &View,
        mesh: &crate::isosurface::Isosurface,
        color: impl Fn(DVec3) -> Color32,
        opacity: f32,
        frame: (DVec3, f64),
        selected: Option<crate::inspection::ShellSelection>,
    ) {
        let start = self.vertices.len() as u32;
        let projection = crate::viewport::Projection::new(view);
        let eye = view.eye();
        let light = DVec3::new(0.35, -0.84, 0.41);
        let mut depths = Vec::with_capacity(mesh.positions.len());
        for (&position, &normal) in mesh.positions.iter().zip(&mesh.normals) {
            let color = color(position);
            let position = frame.0 + frame.1 * position;
            let (color, vertex_opacity) = if let Some(s) = selected.filter(|s| s.merged) {
                let weight = (1.8 - position.distance(s.center) / s.radius) as f32;
                crate::inspection::highlight_shell(color, opacity, weight)
            } else {
                (color, opacity)
            };
            let facing = normal.dot((eye - position).normalize_or_zero()).abs() as f32;
            let rim = 1.0 - facing;
            let highlight = normal.dot(light).max(0.0).powi(4) as f32;
            let tint = color.lerp_to_gamma(Color32::WHITE, 0.12 + 0.4 * highlight);
            let (pos, depth) = projection.project(position);
            self.vertices.push(Vertex {
                pos,
                uv: Pos2::new(0.5, 0.5),
                color: tint
                    .gamma_multiply(vertex_opacity * (0.12 + 0.62 * rim * rim + 0.3 * highlight)),
            });
            depths.push(depth);
        }
        self.faces.extend(
            mesh.triangles
                .iter()
                .filter(|indices| indices.iter().all(|&i| depths[i] >= -75.0))
                .map(|&indices| Face {
                    depth: indices.iter().map(|&i| depths[i]).sum::<f32>() / 3.0,
                    indices: indices.map(|i| start + i as u32),
                }),
        );
    }
}

/// Unit-sphere direction and two pairs of spatial noise fields.
struct SphereVertex {
    direction: DVec3,
    coarse: [f64; 2],
    fine: [f64; 2],
}

/// Shared sphere with similarly sized triangles across its surface.
struct Sphere {
    vertices: Vec<SphereVertex>,
    faces: Vec<[usize; 3]>,
}

static SPHERE: LazyLock<Sphere> = LazyLock::new(|| Sphere::new(4));
static COMPACT_SPHERE: LazyLock<Sphere> = LazyLock::new(|| Sphere::new(3));

/// Sphere detail for different shell counts per frame.
#[derive(Clone, Copy)]
pub enum ShellDetail {
    Full,
    Compact,
}

impl ShellDetail {
    fn sphere(self) -> &'static Sphere {
        match self {
            Self::Full => &SPHERE,
            Self::Compact => &COMPACT_SPHERE,
        }
    }
}

impl Sphere {
    /// Split each icosahedron face into four and project edge midpoints onto the sphere.
    fn new(subdivisions: usize) -> Self {
        let t = (1.0 + 5.0_f64.sqrt()) * 0.5;
        let mut directions: Vec<_> = [
            [-1.0, t, 0.0],
            [1.0, t, 0.0],
            [-1.0, -t, 0.0],
            [1.0, -t, 0.0],
            [0.0, -1.0, t],
            [0.0, 1.0, t],
            [0.0, -1.0, -t],
            [0.0, 1.0, -t],
            [t, 0.0, -1.0],
            [t, 0.0, 1.0],
            [-t, 0.0, -1.0],
            [-t, 0.0, 1.0],
        ]
        .into_iter()
        .map(|direction| DVec3::from_array(direction).normalize())
        .collect();
        let mut faces = vec![
            [0, 11, 5],
            [0, 5, 1],
            [0, 1, 7],
            [0, 7, 10],
            [0, 10, 11],
            [1, 5, 9],
            [5, 11, 4],
            [11, 10, 2],
            [10, 7, 6],
            [7, 1, 8],
            [3, 9, 4],
            [3, 4, 2],
            [3, 2, 6],
            [3, 6, 8],
            [3, 8, 9],
            [4, 9, 5],
            [2, 4, 11],
            [6, 2, 10],
            [8, 6, 7],
            [9, 8, 1],
        ];
        for _ in 0..subdivisions {
            let mut midpoints = HashMap::new();
            let mut midpoint = |a: usize, b: usize| {
                *midpoints.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let index = directions.len();
                    directions.push((directions[a] + directions[b]).normalize());
                    index
                })
            };
            let mut refined = Vec::with_capacity(4 * faces.len());
            for [a, b, c] in faces {
                let ab = midpoint(a, b);
                let bc = midpoint(b, c);
                let ca = midpoint(c, a);
                refined.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
            }
            faces = refined;
        }
        let vertices = directions
            .into_iter()
            .map(|direction| {
                // Evaluate noise in 3D so relief is continuous across the entire sphere.
                let fields = |frequency| {
                    let p = frequency * direction;
                    [
                        value_noise(p + DVec3::new(13.6, 4.2, -7.1)),
                        value_noise(p + DVec3::new(-9.4, 17.1, 6.5)),
                    ]
                };
                SphereVertex {
                    direction,
                    coarse: fields(5.8),
                    fine: fields(13.7),
                }
            })
            .collect();
        Self { vertices, faces }
    }
}

/// Smoothly interpolate pseudorandom values at a 3D cell's eight corners.
fn value_noise(point: DVec3) -> f64 {
    let origin = point.floor();
    let cell = origin.as_ivec3();
    let fraction = point - origin;
    let weight = fraction * fraction * (DVec3::splat(3.0) - 2.0 * fraction);
    let corner = |x: i32, y: i32, z: i32| {
        let key = ((cell.x + x) as u32).wrapping_mul(0x8DA6_B343)
            ^ ((cell.y + y) as u32).wrapping_mul(0xD816_3841)
            ^ ((cell.z + z) as u32).wrapping_mul(0xCB1A_B31F);
        2.0 * unit_hash(key) - 1.0
    };
    let lerp = |a, b, weight| a + weight * (b - a);
    let slice = |z| {
        let lower = lerp(corner(0, 0, z), corner(1, 0, z), weight.x);
        let upper = lerp(corner(0, 1, z), corner(1, 1, z), weight.x);
        lerp(lower, upper, weight.y)
    };
    lerp(slice(0), slice(1), weight.z)
}

/// Weights of two spatial fields at each relief scale.
struct Ripple {
    coarse: (f64, f64),
    fine: (f64, f64),
    coarse_amplitude: f64,
    fine_amplitude: f64,
}

impl Ripple {
    /// Smoothly blend precomputed fields at different rates on two scales.
    fn new(time: f64, phase: f64, irregular: bool) -> Self {
        let (coarse_speed, fine_speed, coarse_amplitude, fine_amplitude) = if irregular {
            (19.1, 32.8, 0.057, 0.037)
        } else {
            (1.7, 2.8, COARSE_AMPLITUDE, FINE_AMPLITUDE)
        };
        Self {
            coarse: (coarse_speed * time + phase).sin_cos(),
            fine: (fine_speed * time + 1.9 * phase).sin_cos(),
            coarse_amplitude,
            fine_amplitude,
        }
    }

    /// Displace a vertex radially and return fine relief for coloring.
    fn vertex(&self, vertex: &SphereVertex) -> (DVec3, f32) {
        let mix =
            |(sine, cosine): (f64, f64), [a, b]: [f64; 2]| (sine * a + cosine * b) * FRAC_1_SQRT_2;
        let coarse = mix(self.coarse, vertex.coarse);
        let fine = mix(self.fine, vertex.fine);
        let radius =
            SURFACE_RADIUS * (1.0 + self.coarse_amplitude * coarse + self.fine_amplitude * fine);
        (radius * vertex.direction, (0.5 + 0.5 * fine) as f32)
    }
}

/// Project the shell and light relief using deformed-face normals.
pub fn append_shell(
    view: &View,
    packet: &Gaussian,
    time: f64,
    phase: f64,
    appearance: (Color32, f32, ShellDetail),
    frame: (DVec3, f64),
    output: &mut Shells,
) {
    let (color, opacity, detail) = appearance;
    if opacity <= 0.0 {
        return;
    }
    let sphere = detail.sphere();
    let ripple = Ripple::new(time, phase, packet.is_irregular());
    let vertices: Vec<_> = sphere
        .vertices
        .iter()
        .map(|vertex| {
            let (offset, grain) = ripple.vertex(vertex);
            (packet.offset(offset), grain)
        })
        .collect();
    let mut normals = vec![DVec3::ZERO; vertices.len()];
    for &[a, b, c] in &sphere.faces {
        let normal = (vertices[b].0 - vertices[a].0).cross(vertices[c].0 - vertices[a].0);
        for index in [a, b, c] {
            normals[index] += normal;
        }
    }
    let projection = crate::viewport::Projection::new(view);
    let eye = view.eye();
    let light = DVec3::new(0.35, -0.84, 0.41);
    let start = output.vertices.len() as u32;
    output.vertices.reserve(vertices.len());
    let mut depths = Vec::with_capacity(vertices.len());
    for ((offset, grain), normal) in vertices.into_iter().zip(normals) {
        let position = frame.0 + frame.1 * packet.position(offset);
        let normal = normal.normalize();
        let facing = normal.dot((eye - position).normalize_or_zero()) as f32;
        let rim = 1.0 - facing.abs();
        let highlight = normal.dot(light).max(0.0).powi(4) as f32;
        let tint = color.lerp_to_gamma(Color32::WHITE, 0.16 + 0.49 * highlight + 0.16 * grain);
        let alpha = opacity
            * (0.62 + 0.38 * facing.max(0.0))
            * (0.07 + 0.74 * rim * rim + 0.33 * highlight + 0.46 * grain);
        let (pos, depth) = projection.project(position);
        output.vertices.push(Vertex {
            pos,
            // Opaque center of the shared circular-point texture.
            uv: Pos2::new(0.5, 0.5),
            color: tint.gamma_multiply(alpha.min(1.0)),
        });
        depths.push(depth);
    }
    output.faces.extend(
        sphere
            .faces
            .iter()
            .filter(|face| face.iter().all(|&i| depths[i] >= -75.0))
            .map(|&face| {
                let [a, b, c] = face.map(|index| depths[index]);
                Face {
                    depth: (a + b + c) / 3.0,
                    indices: face.map(|index| start + index as u32),
                }
            }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::POINT_LIMIT;

    /// Relief changes with time, stays fine and does not intersect visible samples.
    #[test]
    fn rippling_surface_contains_the_visible_sampling_region() {
        let geometry = |time| {
            let ripple = Ripple::new(time, 0.4, false);
            SPHERE
                .vertices
                .iter()
                .map(|vertex| ripple.vertex(vertex).0)
                .collect::<Vec<_>>()
        };
        let start = geometry(0.0);
        for step in 0..32 {
            let vertices = geometry(step as f64 * 0.17);
            let max_change = vertices
                .iter()
                .zip(&start)
                .map(|(now, then)| now.distance(*then))
                .fold(0.0, f64::max);
            if step >= 2 {
                assert!(max_change > 0.06);
            }
            assert!(vertices.iter().all(|p| p.length() < MAX_RADIUS));
            for &[a, b, c] in &SPHERE.faces {
                // Linear projection of an entire face onto one vertex direction
                // stays outside the visible-sample sphere.
                let axis = SPHERE.vertices[a].direction;
                assert!(
                    [a, b, c]
                        .into_iter()
                        .all(|i| axis.dot(vertices[i]) > POINT_LIMIT)
                );
            }
        }
    }
}
