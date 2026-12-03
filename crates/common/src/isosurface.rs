//! Extract a scalar field's zero surface on a regular grid.

use bevy_math::DVec3;
use std::collections::HashMap;

/// World-space geometry with outward normals.
#[derive(Default)]
pub struct Isosurface {
    pub positions: Vec<DVec3>,
    pub normals: Vec<DVec3>,
    pub triangles: Vec<[usize; 3]>,
}

impl Isosurface {
    /// Split cells into consistent tetrahedra. A negative field denotes the interior.
    /// Consistent neighboring cell splits prevent gaps as the surface moves.
    pub fn extract(min: DVec3, max: DVec3, cells: usize, field: impl Fn(DVec3) -> f64) -> Self {
        let h = ((max - min) / cells as f64).min_element() * 0.05;
        Self::extract_with_gradient(min, max, cells, &field, |p| {
            DVec3::from_array(
                [DVec3::X, DVec3::Y, DVec3::Z]
                    .map(|axis| field(p + h * axis) - field(p - h * axis)),
            )
        })
    }
    /// An analytic gradient avoids six repeated field evaluations per vertex.
    pub fn extract_with_gradient(
        min: DVec3,
        max: DVec3,
        cells: usize,
        field: impl Fn(DVec3) -> f64,
        gradient: impl Fn(DVec3) -> DVec3,
    ) -> Self {
        let step = (max - min) / cells as f64;
        let side = cells + 1;
        let index = |x, y, z| (z * side + y) * side + x;
        let point = |x, y, z| min + step * DVec3::new(x as f64, y as f64, z as f64);
        let mut values = vec![0.0; side * side * side];
        for z in 0..side {
            for y in 0..side {
                for x in 0..side {
                    values[index(x, y, z)] = field(point(x, y, z));
                }
            }
        }
        let mut mesh = Self::default();
        let mut edges = HashMap::new();
        for z in 0..cells {
            for y in 0..cells {
                for x in 0..cells {
                    let corners = [
                        (x, y, z),
                        (x + 1, y, z),
                        (x + 1, y + 1, z),
                        (x, y + 1, z),
                        (x, y, z + 1),
                        (x + 1, y, z + 1),
                        (x + 1, y + 1, z + 1),
                        (x, y + 1, z + 1),
                    ];
                    let v = corners.map(|(x, y, z)| values[index(x, y, z)]);
                    if v.iter().all(|v| *v < 0.0) || v.iter().all(|v| *v >= 0.0) {
                        continue;
                    }
                    let p = corners.map(|(x, y, z)| point(x, y, z));
                    let ids = corners.map(|(x, y, z)| index(x, y, z));
                    for tetra in [
                        [0, 1, 2, 6],
                        [0, 2, 3, 6],
                        [0, 3, 7, 6],
                        [0, 7, 4, 6],
                        [0, 4, 5, 6],
                        [0, 5, 1, 6],
                    ] {
                        mesh.tetrahedron(
                            tetra.map(|i| p[i]),
                            tetra.map(|i| v[i]),
                            tetra.map(|i| ids[i]),
                            &mut edges,
                        );
                    }
                }
            }
        }
        mesh.normals = mesh
            .positions
            .iter()
            .map(|&p| gradient(p).normalize_or_zero())
            .collect();
        mesh
    }

    /// Connect three or four edge intersections of one tetrahedron.
    fn tetrahedron(
        &mut self,
        p: [DVec3; 4],
        v: [f64; 4],
        ids: [usize; 4],
        edges: &mut HashMap<(usize, usize), usize>,
    ) {
        let mut inside = [0; 4];
        let mut outside = [0; 4];
        let (mut ni, mut no) = (0, 0);
        for (i, value) in v.iter().enumerate() {
            if *value < 0.0 {
                inside[ni] = i;
                ni += 1;
            } else {
                outside[no] = i;
                no += 1;
            }
        }
        // Neighbors share an edge vertex: calculate normal, color and projection once.
        let mut edge = |a: usize, b: usize| {
            *edges
                .entry((ids[a].min(ids[b]), ids[a].max(ids[b])))
                .or_insert_with(|| {
                    let index = self.positions.len();
                    self.positions.push(p[a].lerp(p[b], v[a] / (v[a] - v[b])));
                    index
                })
        };
        match ni {
            1 | 3 => {
                let (single, others) = if ni == 1 {
                    (inside[0], &outside[..no])
                } else {
                    (outside[0], &inside[..ni])
                };
                self.triangles.push([
                    edge(single, others[0]),
                    edge(single, others[1]),
                    edge(single, others[2]),
                ]);
            }
            2 => {
                let [a, b] = [inside[0], inside[1]];
                let [c, d] = [outside[0], outside[1]];
                let [ac, ad, bd, bc] = [edge(a, c), edge(a, d), edge(b, d), edge(b, c)];
                self.triangles.extend([[ac, ad, bd], [ac, bd, bc]]);
            }
            _ => {}
        }
    }
}
