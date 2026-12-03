//! Embeddable nuclear geometry, including isotopes outside the demonstration potential model.
use super::{
    model::{Isotope, Nucleus},
    surface::compact,
};
use bevy_math::DVec3;
use physbox_common::{linear::Motion, noise::unit_hash};

/// A virtual pion between emission and absorption vertices.
#[derive(Clone, Copy, Debug)]
pub struct PionExchange {
    pub id: u32,
    pub from: usize,
    pub to: usize,
    pub charge: i8,
    pub start: f64,
    pub duration: f64,
}
impl PionExchange {
    pub fn progress(&self, time: f64) -> f64 {
        ((time - self.start) / self.duration).clamp(0.0, 1.0)
    }
    /// Use the shared scene centers: calibration and motion preserve path endpoints.
    pub fn motion(&self, nucleons: &[(bool, Motion)], time: f64) -> Motion {
        nucleons[self.from].1.interpolate(
            nucleons[self.to].1,
            self.progress(time),
            self.duration.recip(),
        )
    }
}

/// Nuclear structure. Four isotopes use the existing dynamics;
/// the others use explicitly qualitative bounded internal motion.
pub struct NuclearStructure {
    model: Option<Nucleus>,
    seeds: Vec<DVec3>,
    pub protons: usize,
    time: f64,
    charges: Vec<bool>,
    reference: Vec<bool>,
    pub exchanges: Vec<PionExchange>,
    next_exchange: f64,
    serial: u32,
}
impl NuclearStructure {
    pub fn new(z: usize, a: usize) -> Self {
        let isotope = match (z, a) {
            (2, 3) => Some(Isotope::He3),
            (2, 4) => Some(Isotope::He4),
            (3, 6) => Some(Isotope::Li6),
            (3, 7) => Some(Isotope::Li7),
            _ => None,
        };
        let model = isotope.map(|i| {
            let mut m = Nucleus::default();
            m.prepare(i);
            m.external_exchanges();
            m
        });
        let radius = if a == 2 {
            0.6
        } else {
            0.56 * ((a as f64).cbrt() - 1.0)
        };
        let mut seeds: Vec<_> = (0..a)
            .map(|i| {
                let height = 1.0 - 2.0 * (i as f64 + 0.5) / a as f64;
                let angle = i as f64 * 2.399963229728653;
                let r = (1.0 - height * height).sqrt();
                radius * DVec3::new(r * angle.cos(), r * angle.sin(), height)
            })
            .collect();
        // Map adjacent latitudes to nonadjacent charge indices.
        // The i<Z ordering no longer selects one hemisphere.
        // Alternate opposite latitudes so the first Z sites cover both hemispheres.
        // Unlike modular permutations, this does not degenerate into the original order
        // for A=10 or A=12. Remaining neutron sites alternate too.
        let order = (0..a).map(|i| if i % 2 == 0 { i / 2 } else { a - 1 - i / 2 });
        let original = seeds.clone();
        for (i, j) in order.enumerate() {
            seeds[i] = original[j];
        }
        let charges: Vec<_> = model.as_ref().map_or_else(
            || (0..a).map(|i| i < z).collect(),
            |m| m.nucleons.iter().map(|n| n.proton).collect(),
        );
        Self {
            model,
            seeds,
            protons: z,
            time: 0.0,
            reference: charges.clone(),
            charges,
            exchanges: Vec::new(),
            next_exchange: 0.35,
            serial: 0,
        }
    }
    pub fn tick(&mut self, seconds: f64) {
        self.time += seconds.min(0.1);
        if let Some(m) = &mut self.model {
            for (n, &charge) in m.nucleons.iter_mut().zip(&self.charges) {
                n.proton = charge;
            }
            m.tick(seconds);
        }
        self.advance_exchanges();
    }
    /// Conserve charge at each vertex; occupied endpoints cannot enter another exchange.
    fn advance_exchanges(&mut self) {
        self.exchanges.retain(|e| {
            if e.progress(self.time) < 1.0 {
                return true;
            }
            if e.charge != 0 {
                self.charges[e.to] = !self.charges[e.to];
            }
            false
        });
        if self.time < self.next_exchange || self.charges.len() < 2 {
            return;
        }
        self.next_exchange = self.time + 0.18;
        let id = self.serial;
        self.serial += 1;
        let occupied = |i| self.exchanges.iter().any(|e| e.from == i || e.to == i);
        let charge = [1, 0, -1][id as usize % 3];
        let n = self.charges.len();
        let offset = (unit_hash(id.wrapping_mul(73) + 619) * n as f64) as usize;
        let pair = (0..n)
            .map(|i| (i + offset) % n)
            .filter(|&i| !occupied(i))
            .find_map(|from| {
                if (charge == 1 && !self.charges[from]) || (charge == -1 && self.charges[from]) {
                    return None;
                }
                (0..n)
                    .find(|&to| {
                        to != from
                            && !occupied(to)
                            && (charge == 0 || self.charges[to] != self.charges[from])
                    })
                    .map(|to| (from, to))
            });
        if let Some((from, to)) = pair {
            if charge != 0 {
                self.charges[from] = !self.charges[from];
            }
            self.exchanges.push(PionExchange {
                id,
                from,
                to,
                charge,
                start: self.time,
                duration: 0.5 + 0.3 * unit_hash(id + 437),
            });
        }
    }
    /// Exchange clocks use the shared illustrative scene time.
    pub fn time(&self) -> f64 {
        self.time
    }
    /// Initial charges remain the fixed metric reference while live charges change.
    pub fn reference_nucleons(&self) -> Vec<(bool, Motion)> {
        self.nucleons()
            .into_iter()
            .zip(&self.reference)
            .map(|((_, m), &p)| (p, m))
            .collect()
    }
    /// Return centers and velocities in the same local units as nucleon shells.
    pub fn nucleons(&self) -> Vec<(bool, Motion)> {
        if let Some(m) = &self.model {
            return m
                .nucleons
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    let mut motion = compact(n.motion());
                    motion.velocity *= super::model::TIME_RATE;
                    (self.charges[i], motion)
                })
                .collect();
        }
        if self.seeds.len() == 1 {
            return vec![(true, Motion::stationary(DVec3::ZERO))];
        }
        let fluctuations: Vec<_> = (0..self.seeds.len())
            .map(|i| {
                let phase = i as f64 * 1.73;
                let wave = |frequency: f64| {
                    let (s, c) = (self.time * 4.0 * frequency + phase).sin_cos();
                    (s, 4.0 * frequency * c)
                };
                let [(x, dx), (y, dy), (z, dz)] = [wave(1.7), wave(2.3), wave(1.3)];
                Motion {
                    position: 0.075 * DVec3::new(x, y, z),
                    velocity: 0.075 * DVec3::new(dx, dy, dz),
                }
            })
            .collect();
        let center =
            fluctuations.iter().map(|m| m.position).sum::<DVec3>() / self.seeds.len() as f64;
        let drift =
            fluctuations.iter().map(|m| m.velocity).sum::<DVec3>() / self.seeds.len() as f64;
        let seed_center = self.seeds.iter().sum::<DVec3>() / self.seeds.len() as f64;
        self.seeds
            .iter()
            .zip(fluctuations)
            .enumerate()
            .map(|(i, (p, m))| {
                (
                    self.charges[i],
                    Motion {
                        position: *p - seed_center + m.position - center,
                        velocity: m.velocity - drift,
                    },
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn charges_are_not_assigned_to_separate_hemispheres() {
        for z in 4..=10 {
            for a in [2 * z, 2 * z + 1] {
                let n = NuclearStructure::new(z, a).nucleons();
                assert_eq!(n.iter().filter(|(p, _)| *p).count(), z);
                for charge in [true, false] {
                    let heights: Vec<_> = n
                        .iter()
                        .filter(|(p, _)| *p == charge)
                        .map(|(_, m)| m.position.z)
                        .collect();
                    assert!(heights.iter().any(|&h| h > 0.0), "Z={z}, A={a}");
                    assert!(heights.iter().any(|&h| h < 0.0), "Z={z}, A={a}");
                }
            }
        }
    }
}

#[cfg(test)]
mod exchange_tests {
    use super::*;
    #[test]
    fn vertices_conserve_charge_with_multiple_pions() {
        for (z, a) in [(1, 2), (2, 4), (6, 12)] {
            let mut n = NuclearStructure::new(z, a);
            let mut changed = false;
            let initial: Vec<_> = n.nucleons().iter().map(|(p, _)| *p).collect();
            let mut maximum = 0;
            let mut channels = [false; 3];
            for _ in 0..1600 {
                n.tick(0.01);
                let points = n.nucleons();
                let charge = points.iter().filter(|(p, _)| *p).count() as i32
                    + n.exchanges.iter().map(|e| e.charge as i32).sum::<i32>();
                assert_eq!(charge, z as i32);
                changed |= points.iter().zip(&initial).any(|((p, _), q)| p != q);
                maximum = maximum.max(n.exchanges.len());
                for e in &n.exchanges {
                    channels[(e.charge + 1) as usize] = true;
                    if e.charge != 0 {
                        assert_eq!(points[e.from].0, e.charge < 0);
                    }
                    assert!(e.motion(&points, n.time()).position.is_finite());
                }
            }
            assert!(changed);
            assert!(channels.iter().all(|v| *v));
            if a > 2 {
                assert!(maximum >= 2);
            }
        }
    }
    #[test]
    fn neutral_exchange_does_not_change_either_nucleon() {
        let mut n = NuclearStructure::new(2, 4);
        let before = n.charges.clone();
        n.exchanges.push(PionExchange {
            id: 0,
            from: 0,
            to: 1,
            charge: 0,
            start: 0.0,
            duration: 0.1,
        });
        n.next_exchange = f64::INFINITY;
        n.tick(0.1);
        assert_eq!(n.charges, before);
        assert!(n.exchanges.is_empty());
    }
}
