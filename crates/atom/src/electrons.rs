//! Variational Slater determinant in a normalized 1s/2s/2p/3s/3p basis.
//! Total energy includes direct/exchange integrals with exact s/p angular
//! coefficients, but no correlation beyond the determinant.
use bevy::math::DVec3;
use std::sync::OnceLock;
const STEP: f64 = 0.006;
const N: usize = 6000;
/// Occupied spatial orbital u=rR and its radial distribution.
pub struct Orbital {
    pub u: Vec<f64>,
    pub occupancy: usize,
    pub axis: Option<usize>,
    pub n: usize,
    cdf: Vec<f64>,
}
impl Orbital {
    /// Occupied spatial-orbital name for the shared UI.
    pub fn label(&self) -> String {
        match self.axis {
            Some(a) => format!("{}p_{}", self.n, ["x", "y", "z"][a]),
            None => format!("{}s", self.n),
        }
    }
    /// Single-spin-component density in atomic units.
    pub fn density(&self, p: DVec3) -> f64 {
        let r = p.length().max(1e-9);
        let (u, _) = self.radial(r);
        let angular = self.axis.map_or(1.0, |a| 3.0 * (p[a] / r).powi(2));
        (u / r).powi(2) * angular / (4.0 * std::f64::consts::PI)
    }
    fn radial(&self, r: f64) -> (f64, f64) {
        let t = (r / STEP).clamp(0.0, (N - 1) as f64 - 1e-6);
        let i = t.floor() as usize;
        (
            self.u[i] + (self.u[i + 1] - self.u[i]) * t.fract(),
            (self.u[i + 1] - self.u[i]) / STEP,
        )
    }
    /// j/ρ for a real orbital: Schr=0; Pauli=½∇lnρ×σ in atomic units, without A.
    pub fn velocity(&self, p: DVec3, pauli: bool, spin: f64) -> DVec3 {
        if !pauli {
            return DVec3::ZERO;
        }
        let r = p.length().max(1e-8);
        let (u, du) = self.radial(r);
        if u.abs() < 1e-100 {
            return DVec3::ZERO;
        }
        let mut grad = 2.0 * (du / u - 1.0 / r) * p / r;
        if let Some(a) = self.axis {
            if p[a].abs() < 1e-10 {
                return DVec3::ZERO;
            }
            grad += 2.0 * (DVec3::AXES[a] / p[a] - p / (r * r));
        }
        0.5 * grad.cross(DVec3::Z * spin)
    }
    /// Transport along the current. Rotation exactly preserves axially symmetric density.
    /// For px/py use RK4 with node-adjacent step limiting (τ in atomic units).
    pub fn advect(&self, mut p: DVec3, tau: f64, spin: f64) -> DVec3 {
        if self.axis.is_none() || self.axis == Some(2) {
            let v = self.velocity(p, true, spin);
            let rho2 = p.x * p.x + p.y * p.y;
            let omega = if rho2 > 1e-20 {
                (p.x * v.y - p.y * v.x) / rho2
            } else {
                0.0
            };
            let (s, c) = (omega * tau).sin_cos();
            return DVec3::new(c * p.x - s * p.y, s * p.x + c * p.y, p.z);
        }
        let mut remaining = tau;
        for _ in 0..128 {
            if remaining <= 1e-12 {
                break;
            }
            let k1 = self.velocity(p, true, spin);
            let dt = remaining
                .min(tau / 4.0)
                .min(0.1 * p.length() / k1.length().max(1e-12));
            let k2 = self.velocity(p + 0.5 * dt * k1, true, spin);
            let k3 = self.velocity(p + 0.5 * dt * k2, true, spin);
            let k4 = self.velocity(p + dt * k3, true, spin);
            let next = p + dt / 6.0 * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
            if !next.is_finite() || next[self.axis.unwrap()] * p[self.axis.unwrap()] <= 0.0 {
                break;
            }
            p = next;
            remaining -= dt;
        }
        p
    }
    pub fn radius(&self, probability: f64) -> f64 {
        let p = probability.clamp(1e-10, 1.0 - 1e-10);
        let i = self.cdf.partition_point(|&x| x < p).clamp(1, N - 1);
        STEP * (i as f64 - 1.0 + (p - self.cdf[i - 1]) / (self.cdf[i] - self.cdf[i - 1]).max(1e-20))
    }
    pub fn norm(&self) -> f64 {
        dot(&self.u, &self.u)
    }
    /// For a p orbital, cos(theta) has density 3cos²(theta)/2.
    /// The inverse CDF gives two lobes and an exact node without rejection sampling.
    pub fn direction(&self, u: f64, v: f64) -> DVec3 {
        let z = if self.axis.is_some() {
            (2.0 * u - 1.0).cbrt()
        } else {
            2.0 * u - 1.0
        };
        let r = (1.0 - z * z).max(0.0).sqrt();
        let phi = std::f64::consts::TAU * v;
        let p = DVec3::new(r * phi.cos(), r * phi.sin(), z);
        match self.axis {
            Some(0) => DVec3::new(p.z, p.x, p.y),
            Some(1) => DVec3::new(p.y, p.z, p.x),
            _ => p,
        }
    }
}
pub struct GroundState {
    pub orbitals: Vec<Orbital>,
    pub energy: f64,
}
static STATES: [OnceLock<GroundState>; 18] = [const { OnceLock::new() }; 18];
pub fn ground(z: u8) -> &'static GroundState {
    STATES[(z - 1) as usize].get_or_init(|| solve(z))
}
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b * STEP).sum()
}
fn normalize(u: &mut [f64]) {
    let n = dot(u, u).sqrt();
    for v in u {
        *v /= n;
    }
}
fn basis(p: [f64; 5]) -> [Vec<f64>; 5] {
    let mut core: Vec<_> = (0..N)
        .map(|i| {
            let r = i as f64 * STEP;
            r * (-p[0] * r).exp()
        })
        .collect();
    normalize(&mut core);
    let mut s: Vec<_> = (0..N)
        .map(|i| {
            let r = i as f64 * STEP;
            r * (1.0 - p[1] * r / 2.0) * (-p[1] * r / 2.0).exp()
        })
        .collect();
    let overlap = dot(&core, &s);
    for (u, c) in s.iter_mut().zip(&core) {
        *u -= overlap * c;
    }
    normalize(&mut s);
    let mut v: Vec<_> = (0..N)
        .map(|i| {
            let r = i as f64 * STEP;
            r * r * (-p[2] * r / 2.0).exp()
        })
        .collect();
    normalize(&mut v);
    let mut s3: Vec<_> = (0..N)
        .map(|i| {
            let r = i as f64 * STEP;
            let x = p[3] * r;
            r * (1.0 - 2.0 * x / 3.0 + 2.0 * x * x / 27.0) * (-x / 3.0).exp()
        })
        .collect();
    for lower in [&core, &s] {
        let overlap = dot(lower, &s3);
        for (u, c) in s3.iter_mut().zip(lower) {
            *u -= overlap * c;
        }
    }
    normalize(&mut s3);
    let mut p3: Vec<_> = (0..N)
        .map(|i| {
            let r = i as f64 * STEP;
            r * r * (1.0 - p[4] * r / 6.0) * (-p[4] * r / 3.0).exp()
        })
        .collect();
    let overlap = dot(&v, &p3);
    for (u, c) in p3.iter_mut().zip(&v) {
        *u -= overlap * c;
    }
    normalize(&mut p3);
    [core, s, v, s3, p3]
}
fn one(u: &[f64], z: f64, l: usize) -> f64 {
    let kinetic = u
        .windows(2)
        .map(|p| 0.5 * (p[1] - p[0]).powi(2) / STEP)
        .sum::<f64>();
    kinetic
        + u.iter()
            .enumerate()
            .skip(1)
            .map(|(i, u)| {
                let r = i as f64 * STEP;
                u * u * STEP * ((l * (l + 1)) as f64 / (2.0 * r * r) - z / r)
            })
            .sum::<f64>()
}
/// Radial Slater integral r<^k/r>^(k+1), O(N).
fn integral(f: &[f64], g: &[f64], k: i32) -> f64 {
    match k {
        0 => integral_k::<0>(f, g),
        1 => integral_k::<1>(f, g),
        2 => integral_k::<2>(f, g),
        _ => unreachable!("s/p multipoles"),
    }
}
fn integral_k<const K: i32>(f: &[f64], g: &[f64]) -> f64 {
    let mut inner = 0.0;
    let mut outer = g
        .iter()
        .enumerate()
        .skip(1)
        .map(|(i, v)| v * STEP / (i as f64 * STEP).powi(K + 1))
        .sum::<f64>();
    let mut value = 0.0;
    for i in 1..N {
        let r = i as f64 * STEP;
        outer -= g[i] * STEP / r.powi(K + 1);
        value += f[i] * (inner / r.powi(K + 1) + r.powi(K) * outer + g[i] * STEP / r) * STEP;
        inner += g[i] * STEP * r.powi(K);
    }
    value
}
/// (Radial type 1s/2s/2p/3s/3p, p axis, spin). Fill by Hund's rule.
fn occupied(z: u8) -> Vec<(usize, usize, usize)> {
    let mut list = vec![(0, 0, 0)];
    if z >= 2 {
        list.push((0, 0, 1));
    }
    if z >= 3 {
        list.push((1, 0, 0));
    }
    if z >= 4 {
        list.push((1, 0, 1));
    }
    for i in 0..z.saturating_sub(4).min(6) as usize {
        list.push((2, i % 3, i / 3));
    }
    for i in 0..z.saturating_sub(10).min(2) as usize {
        list.push((3, 0, i));
    }
    for i in 0..z.saturating_sub(12).min(6) as usize {
        list.push((4, i % 3, i / 3));
    }
    list
}
fn is_p(r: usize) -> bool {
    r == 2 || r == 4
}
fn energy(z: u8, u: &[Vec<f64>; 5]) -> f64 {
    let density = u
        .each_ref()
        .map(|u| u.iter().map(|x| x * x).collect::<Vec<_>>());
    let h = std::array::from_fn::<_, 5, _>(|i| one(&u[i], z as f64, usize::from(i == 2 || i == 4)));
    let mut direct = [[0.0; 5]; 5];
    let mut exchange = [[0.0; 5]; 5];
    let types = if z > 12 {
        5
    } else if z > 10 {
        4
    } else {
        3
    };
    for a in 0..types {
        for b in a..types {
            direct[a][b] = integral(&density[a], &density[b], 0);
            direct[b][a] = direct[a][b];
            let mixed: Vec<_> = u[a].iter().zip(&u[b]).map(|(a, b)| a * b).collect();
            exchange[a][b] = integral(&mixed, &mixed, i32::from(is_p(a) != is_p(b)));
            exchange[b][a] = exchange[a][b];
        }
    }
    let mut f2 = [[0.0; 5]; 5];
    let mut g2 = [[0.0; 5]; 5];
    for a in [2, 4] {
        for b in [2, 4] {
            if a < types && b < types {
                f2[a][b] = integral(&density[a], &density[b], 2);
                let mixed: Vec<_> = u[a].iter().zip(&u[b]).map(|(a, b)| a * b).collect();
                g2[a][b] = integral(&mixed, &mixed, 2);
            }
        }
    }

    let list = occupied(z);
    let mut e = list.iter().map(|(r, _, _)| h[*r]).sum::<f64>();
    for (i, &(a, axis, spin)) in list.iter().enumerate() {
        for &(b, other, spin2) in list.iter().skip(i + 1) {
            let (j, k) = if is_p(a) && is_p(b) {
                if axis == other {
                    (
                        direct[a][b] + 4.0 / 25.0 * f2[a][b],
                        exchange[a][b] + 4.0 / 25.0 * g2[a][b],
                    )
                } else {
                    (direct[a][b] - 2.0 / 25.0 * f2[a][b], 3.0 / 25.0 * g2[a][b])
                }
            } else {
                (
                    direct[a][b],
                    exchange[a][b] * if is_p(a) != is_p(b) { 1.0 / 3.0 } else { 1.0 },
                )
            };
            e += j - if spin == spin2 { k } else { 0.0 };
        }
    }
    e
}
fn solve(z: u8) -> GroundState {
    let mut p = match z {
        1 => [1.0, 1.0, 1.0, 1.0, 1.0],
        2 => [1.6875, 1.0, 1.0, 1.0, 1.0],
        3 => [2.7, 1.3, 1.3, 1.0, 1.0],
        _ => [
            z as f64 - 0.31,
            0.65 * z as f64 - 1.0,
            0.65 * z as f64 - 1.0,
            (z as f64 - 10.0).max(1.0) * 0.65 + 1.55,
            (z as f64 - 10.0).max(1.0) * 0.65 + 1.55,
        ],
    };
    let mut best = energy(z, &basis(p));
    let mut step = 0.28;
    if z > 1 {
        for _ in 0..32 {
            let mut improved = false;
            for axis in 0..if z > 12 {
                5
            } else if z > 10 {
                4
            } else if z >= 5 {
                3
            } else if z >= 3 {
                2
            } else {
                1
            } {
                for sign in [-1.0, 1.0] {
                    let mut q = p;
                    q[axis] += step * sign;
                    if q[axis] < 0.2 {
                        continue;
                    }
                    let next = energy(z, &basis(q));
                    if next < best {
                        best = next;
                        p = q;
                        improved = true;
                    }
                }
            }
            if !improved {
                step *= 0.5;
            }
        }
    }
    let radial = basis(p);
    let list = occupied(z);
    let mut orbitals = Vec::new();
    for (r, radial_function) in radial.iter().enumerate() {
        for axis in 0..if is_p(r) { 3 } else { 1 } {
            let occupancy = list
                .iter()
                .filter(|&&(a, b, _)| a == r && b == axis)
                .count();
            if occupancy == 0 {
                continue;
            }
            let u = radial_function.clone();
            let mut total = 0.0;
            let cdf = u
                .iter()
                .map(|x| {
                    total += x * x * STEP;
                    total
                })
                .collect();
            orbitals.push(Orbital {
                u,
                cdf,
                occupancy,
                axis: if is_p(r) { Some(axis) } else { None },
                n: if r == 0 {
                    1
                } else if r <= 2 {
                    2
                } else {
                    3
                },
            });
        }
    }
    GroundState {
        orbitals,
        energy: best,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn states_obey_pauli_charge_orthogonality_and_variational_bounds() {
        for z in 1..=18 {
            let s = ground(z);
            assert_eq!(
                s.orbitals.iter().map(|o| o.occupancy).sum::<usize>(),
                z as usize
            );
            for o in &s.orbitals {
                assert!((o.norm() - 1.0).abs() < 1e-10);
                assert!(o.occupancy <= 2);
            }
            if z >= 3 {
                assert!(dot(&s.orbitals[0].u, &s.orbitals[1].u).abs() < 1e-12);
            }
            assert!(s.energy.is_finite() && s.energy < 0.0);
        }
        assert!((ground(1).energy + 0.5).abs() < 0.001);
        assert!((ground(2).energy + 729.0 / 256.0).abs() < 0.002);
        assert!(ground(3).energy < -7.3 && ground(3).energy > -7.48);
        assert!(
            ground(6).energy < -37.0 && ground(6).energy > -37.85,
            "{}",
            ground(6).energy
        );
        assert!(
            ground(10).energy < -127.0 && ground(10).energy > -129.0,
            "{}",
            ground(10).energy
        );
    }
    #[test]
    fn sampling_preserves_hydrogen_radius_and_p_lobes() {
        let mean = (0..10000)
            .map(|i| ground(1).orbitals[0].radius((i as f64 + 0.5) / 10000.0))
            .sum::<f64>()
            / 10000.0;
        assert!((mean - 1.5).abs() < 0.01);
        let p = &ground(5).orbitals[2];
        let second = (0..10000)
            .map(|i| p.direction((i as f64 + 0.5) / 10000.0, 0.37).x.powi(2))
            .sum::<f64>()
            / 10000.0;
        assert!((second - 0.6).abs() < 0.001);
        assert_eq!(
            ground(7)
                .orbitals
                .iter()
                .filter(|o| o.axis.is_some())
                .map(|o| o.occupancy)
                .collect::<Vec<_>>(),
            vec![1, 1, 1]
        );
        assert_eq!(
            ground(10)
                .orbitals
                .iter()
                .filter(|o| o.axis.is_some())
                .map(|o| o.occupancy)
                .collect::<Vec<_>>(),
            vec![2, 2, 2]
        );
    }
}

#[cfg(test)]
mod current_tests {
    use super::*;
    #[test]
    fn pauli_current_is_solenoidal_and_spin_pairs_cancel() {
        for z in [1, 6, 18] {
            for o in &ground(z).orbitals {
                let p = o.radius(0.6) * o.direction(0.82, 0.13);
                assert_eq!(o.velocity(p, false, 1.0), DVec3::ZERO);
                assert!((o.velocity(p, true, 1.0) + o.velocity(p, true, -1.0)).length() < 1e-12);
                let h = 1e-6;
                let mut div = 0.0;
                for axis in 0..3 {
                    let d = DVec3::AXES[axis] * h;
                    let j = |p| o.density(p) * o.velocity(p, true, 1.0);
                    div += (j(p + d)[axis] - j(p - d)[axis]) / (2.0 * h);
                }
                assert!(
                    div.abs() < 1e-3 * (1.0 + o.density(p) * o.velocity(p, true, 1.0).length()),
                    "z={z} {} {div}",
                    o.label()
                );
                let q = o.advect(p, 0.04 * o.radius(0.5).powi(2), 1.0);
                assert!(q.distance(p) > 1e-6);
                assert!(
                    (o.density(q) / o.density(p) - 1.0).abs() < 0.02,
                    "{}",
                    o.label()
                );
            }
        }
    }
    #[test]
    fn third_period_has_orthogonal_radials_and_correct_hund_filling() {
        for z in 11..=18 {
            let state = ground(z);
            assert_eq!(
                state
                    .orbitals
                    .iter()
                    .filter(|o| o.n == 3)
                    .map(|o| o.occupancy)
                    .sum::<usize>(),
                (z - 10) as usize
            );
            for (i, a) in state.orbitals.iter().enumerate() {
                for b in state.orbitals.iter().skip(i + 1) {
                    if a.axis == b.axis {
                        assert!(dot(&a.u, &b.u).abs() < 1e-10);
                    }
                }
            }
        }
        assert_eq!(
            ground(15)
                .orbitals
                .iter()
                .filter(|o| o.n == 3 && o.axis.is_some())
                .map(|o| o.occupancy)
                .collect::<Vec<_>>(),
            vec![1, 1, 1]
        );
        assert_eq!(ground(18).orbitals.len(), 9);
        assert!(ground(18).orbitals.iter().all(|o| o.occupancy == 2));
    }
}
