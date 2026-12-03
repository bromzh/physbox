//! Effective classical light-nucleus model in arbitrary units.

use bevy_math::DVec3;
use physbox_common::{linear::Motion, noise::unit_hash};
use std::f64::consts::TAU;

const STEP: f64 = 1.0 / 240.0;
const MAX_NUCLEONS: usize = 7;
const CORE: f64 = 6.0;
const CORE_WIDTH: f64 = 0.65;
const PION_COUPLING: f64 = 2.2;
const PION_RANGE: f64 = 1.4;
const PION_SOFTENING: f64 = 0.45;
const COULOMB: f64 = 0.18;
const SOFTENING: f64 = 0.12;
const EXCHANGE_PERIOD: f64 = 1.25;
const EXCHANGE_DURATION: f64 = 0.78;
/// Fraction of initial potential-well depth assigned to internal motion.
const MOTION_ENERGY: f64 = 0.18;

/// Selectable isotope with a fixed nucleon count and charge.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Isotope {
    He3,
    He4,
    Li6,
    Li7,
}

impl Isotope {
    pub const ALL: [Self; 4] = [Self::He3, Self::He4, Self::Li6, Self::Li7];

    /// Element name and isotope number.
    pub fn name(self) -> &'static str {
        match self {
            Self::He3 => physbox_common::tr!("Helium-3"),
            Self::He4 => physbox_common::tr!("Helium-4"),
            Self::Li6 => physbox_common::tr!("Lithium-6"),
            Self::Li7 => physbox_common::tr!("Lithium-7"),
        }
    }

    /// Set compact initial geometry and distribute protons across its vertices.
    fn seed(self) -> (Vec<DVec3>, &'static [usize]) {
        let ring = |count, radius| {
            (0..count).map(move |i| {
                let angle = TAU * f64::from(i) / f64::from(count);
                DVec3::new(radius * angle.cos(), radius * angle.sin(), 0.0)
            })
        };
        match self {
            Self::He3 => (ring(3, 0.72).collect(), &[0, 1]),
            Self::He4 => (
                vec![
                    DVec3::new(0.46, 0.46, 0.46),
                    DVec3::new(-0.46, -0.46, 0.46),
                    DVec3::new(-0.46, 0.46, -0.46),
                    DVec3::new(0.46, -0.46, -0.46),
                ],
                &[0, 1],
            ),
            Self::Li6 => (
                [
                    DVec3::X,
                    -DVec3::X,
                    DVec3::Y,
                    -DVec3::Y,
                    DVec3::Z,
                    -DVec3::Z,
                ]
                .map(|axis| 0.93 * axis)
                .into(),
                &[0, 2, 4],
            ),
            Self::Li7 => (
                ring(5, 1.04)
                    .chain([0.92 * DVec3::Z, -0.92 * DVec3::Z])
                    .collect(),
                &[0, 2, 5],
            ),
        }
    }
}

/// One nucleon with equal effective mass. Charge enters the Coulomb term.
pub struct Nucleon {
    pub proton: bool,
    pub position: DVec3,
    velocity: DVec3,
}

impl Nucleon {
    /// Cloud center and velocity in nuclear model coordinates.
    pub fn motion(&self) -> Motion {
        Motion {
            position: self.position,
            velocity: self.velocity,
        }
    }
}

/// Virtual pion charge. Charged channels require a p–n pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pion {
    Neutral,
    Plus,
    Minus,
}

impl Pion {
    const ALL: [Self; 3] = [Self::Neutral, Self::Plus, Self::Minus];

    /// Check whether the nucleon can emit the selected charge.
    fn can_emit(self, nucleon: &Nucleon) -> bool {
        match self {
            Self::Neutral => true,
            Self::Plus => nucleon.proton,
            Self::Minus => !nucleon.proton,
        }
    }
}

/// Identify a nucleon pair and virtual-exchange animation start time.
#[derive(Clone, Copy)]
pub struct Exchange {
    pub pion: Pion,
    pub from: usize,
    pub to: usize,
    start: f64,
}

impl Exchange {
    /// Fraction of the exchange path traversed.
    pub fn progress(self, time: f64) -> f64 {
        ((time - self.start) / EXCHANGE_DURATION).clamp(0.0, 1.0)
    }
}

/// Calibrate internal dynamics units to screen seconds.
pub(super) const TIME_RATE: f64 = 4.0;

/// Internal nuclear integrator state; playback is controlled by the full atom.
pub struct Nucleus {
    pub isotope: Isotope,
    pub nucleons: Vec<Nucleon>,
    pub time: f64,
    pub exchange: Option<Exchange>,
    remainder: f64,
    next_exchange: f64,
    exchange_index: usize,
}

impl Default for Nucleus {
    fn default() -> Self {
        Self::new(Isotope::He4)
    }
}

impl Nucleus {
    /// Excite independent three-dimensional motion with zero total momentum.
    fn new(isotope: Isotope) -> Self {
        let (positions, protons) = isotope.seed();
        let center = positions.iter().sum::<DVec3>() / positions.len() as f64;
        let angular_velocity = DVec3::new(0.12, -0.19, 0.22);
        let mut nucleons: Vec<_> = positions
            .into_iter()
            .enumerate()
            .map(|(i, position)| {
                let position = position - center;
                // Different directions break the symmetry of the initial configuration:
                // nucleons exchange positions rather than only rotating as a group.
                let random = |axis| 2.0 * unit_hash(3571 + 37 * i as u32 + axis) - 1.0;
                Nucleon {
                    proton: protons.contains(&i),
                    position,
                    velocity: angular_velocity.cross(position)
                        + DVec3::new(random(0), random(11), random(23)),
                }
            })
            .collect();
        let drift = nucleons.iter().map(|n| n.velocity).sum::<DVec3>() / nucleons.len() as f64;
        for nucleon in &mut nucleons {
            nucleon.velocity -= drift;
        }
        let kinetic = nucleons
            .iter()
            .map(|n| 0.5 * n.velocity.length_squared())
            .sum::<f64>();
        let (_, potential) = interactions(&nucleons);
        // The shared energy budget keeps even the lightest isotope bound.
        // After preparation, the existing pair potential fully determines motion.
        let scale = (MOTION_ENERGY * (-potential).max(0.0) / kinetic.max(1e-12)).sqrt();
        for nucleon in &mut nucleons {
            nucleon.velocity *= scale;
        }
        Self {
            isotope,
            nucleons,
            time: 0.0,
            exchange: None,
            remainder: 0.0,
            next_exchange: 0.3,
            exchange_index: 0,
        }
    }

    /// Prepare the isotope's initial configuration and integrator clock again.
    pub fn prepare(&mut self, isotope: Isotope) {
        *self = Self::new(isotope);
    }

    /// Numbers of protons and neutrons in the current nucleus.
    pub fn composition(&self) -> (usize, usize) {
        let protons = self.nucleons.iter().filter(|n| n.proton).count();
        (protons, self.nucleons.len() - protons)
    }

    /// Root-mean-square radius about the center of mass, in model units.
    pub fn radius(&self) -> f64 {
        let count = self.nucleons.len() as f64;
        let center = self.nucleons.iter().map(|n| n.position).sum::<DVec3>() / count;
        (self
            .nucleons
            .iter()
            .map(|n| n.position.distance_squared(center))
            .sum::<f64>()
            / count)
            .sqrt()
    }

    /// Total model energy excluding rest energy.
    pub fn energy(&self) -> f64 {
        let (_, potential) = interactions(&self.nucleons);
        potential
            + self
                .nucleons
                .iter()
                .map(|n| 0.5 * n.velocity.length_squared())
                .sum::<f64>()
    }

    /// Apply velocity Verlet with a fixed step independent of FPS.
    pub fn tick(&mut self, seconds: f64) {
        if !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        self.remainder += seconds.min(0.1) * TIME_RATE;
        while self.remainder >= STEP {
            let (forces, _) = interactions(&self.nucleons);
            for (particle, force) in self.nucleons.iter_mut().zip(forces) {
                particle.velocity += 0.5 * STEP * force;
                particle.position += STEP * particle.velocity;
            }
            let (forces, _) = interactions(&self.nucleons);
            for (particle, force) in self.nucleons.iter_mut().zip(forces) {
                particle.velocity += 0.5 * STEP * force;
            }
            self.time += STEP;
            self.remainder -= STEP;
            self.advance_exchange();
        }
    }

    /// The embedded scene manages multiple exchange vertices itself.
    pub(super) fn external_exchanges(&mut self) {
        self.exchange = None;
        self.next_exchange = f64::INFINITY;
    }

    /// Alternate virtual channels and finish charged exchange at absorption.
    fn advance_exchange(&mut self) {
        if let Some(event) = self.exchange
            && event.progress(self.time) == 1.0
        {
            if event.pion != Pion::Neutral {
                self.swap_charge(event.from, event.to);
            }
            self.exchange = None;
        }
        if self.time < self.next_exchange {
            return;
        }

        let pion = Pion::ALL[self.exchange_index % Pion::ALL.len()];
        let count = self.nucleons.len();
        let offset = self.exchange_index / Pion::ALL.len();
        let from = (0..count)
            .map(|i| (i + offset) % count)
            .find(|&i| pion.can_emit(&self.nucleons[i]));
        self.exchange = from.and_then(|from| {
            let source = &self.nucleons[from];
            let to = self
                .nucleons
                .iter()
                .enumerate()
                .filter(|(i, n)| *i != from && (pion == Pion::Neutral || n.proton != source.proton))
                .min_by(|(_, a), (_, b)| {
                    a.position
                        .distance_squared(source.position)
                        .total_cmp(&b.position.distance_squared(source.position))
                })?
                .0;
            Some(Exchange {
                pion,
                from,
                to,
                start: self.time,
            })
        });
        self.next_exchange += EXCHANGE_PERIOD;
        self.exchange_index += 1;
    }

    /// Swap p and n charges. Radial recoil compensates the Coulomb-energy change,
    /// preserving total linear and angular momentum.
    fn swap_charge(&mut self, from: usize, to: usize) -> bool {
        let a = &self.nucleons[from];
        let b = &self.nucleons[to];
        let Some(axis) = (a.position - b.position).try_normalize() else {
            return false;
        };
        let radial_speed = (a.velocity - b.velocity).dot(axis);
        let delta = self
            .nucleons
            .iter()
            .enumerate()
            .filter(|(i, n)| *i != from && *i != to && n.proton)
            .map(|(_, n)| {
                let change = coulomb(n.position.distance_squared(b.position))
                    - coulomb(n.position.distance_squared(a.position));
                if a.proton { change } else { -change }
            })
            .sum::<f64>();
        let radial_speed_squared = radial_speed.powi(2) - 4.0 * delta;
        if radial_speed_squared < 0.0 {
            return false;
        }
        let kick = 0.5 * (radial_speed_squared.sqrt().copysign(radial_speed) - radial_speed) * axis;
        self.nucleons[from].velocity += kick;
        self.nucleons[to].velocity -= kick;
        self.nucleons[from].proton = !self.nucleons[from].proton;
        self.nucleons[to].proton = !self.nucleons[to].proton;
        true
    }
}

/// Sum pair forces with opposite signs and potential energy.
fn interactions(nucleons: &[Nucleon]) -> ([DVec3; MAX_NUCLEONS], f64) {
    let mut forces = [DVec3::ZERO; MAX_NUCLEONS];
    let mut potential = 0.0;
    for (i, a) in nucleons.iter().enumerate() {
        for (j, b) in nucleons.iter().enumerate().skip(i + 1) {
            let separation = a.position - b.position;
            let (energy, strength) = pair(separation.length_squared(), a.proton && b.proton);
            let force = strength * separation;
            potential += energy;
            forces[i] += force;
            forces[j] -= force;
        }
    }
    (forces, potential)
}

/// Return V(r) and -V'(r)/r for force along the internucleon vector.
fn pair(r2: f64, both_protons: bool) -> (f64, f64) {
    let core = CORE * (-r2 / CORE_WIDTH.powi(2)).exp();
    let s = (r2 + PION_SOFTENING.powi(2)).sqrt();
    let well = PION_COUPLING * (-s / PION_RANGE).exp() / s;
    let electric = if both_protons { coulomb(r2) } else { 0.0 };
    (
        core - well + electric,
        2.0 * core / CORE_WIDTH.powi(2) - well * (1.0 / PION_RANGE + 1.0 / s) / s
            + electric / (r2 + SOFTENING.powi(2)),
    )
}

/// Softened Coulomb energy of two protons.
fn coulomb(r2: f64) -> f64 {
    COULOMB / (r2 + SOFTENING.powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify internal rearrangement: distances change within the first second,
    /// and motion is not merely bulk rotation or nuclear drift.
    #[test]
    fn independent_nucleons_rearrange_within_one_second() {
        for isotope in Isotope::ALL {
            let mut model = Nucleus::new(isotope);
            let distances = |model: &Nucleus| {
                model
                    .nucleons
                    .iter()
                    .enumerate()
                    .flat_map(|(i, a)| {
                        model
                            .nucleons
                            .iter()
                            .skip(i + 1)
                            .map(move |b| a.position.distance(b.position))
                    })
                    .collect::<Vec<_>>()
            };
            let initial = distances(&model);
            let rms_speed = (model
                .nucleons
                .iter()
                .map(|n| n.velocity.length_squared())
                .sum::<f64>()
                / model.nucleons.len() as f64)
                .sqrt();
            assert!(rms_speed > 0.4, "{}: {rms_speed}", isotope.name());
            let mut relative_change = 0.0_f64;
            for _ in 0..60 {
                model.tick(1.0 / 60.0);
                for (now, before) in distances(&model).into_iter().zip(&initial) {
                    relative_change = relative_change.max((now - before).abs() / before);
                }
            }
            assert!(
                relative_change > 0.2,
                "{}: {relative_change}",
                isotope.name()
            );
        }
    }

    /// Verify composition, motion, confinement and numerical energy/momentum conservation.
    #[test]
    fn all_isotopes_are_bound_and_move_without_center_of_mass_drift() {
        for (isotope, expected) in Isotope::ALL
            .into_iter()
            .zip([(2, 1), (2, 2), (3, 3), (3, 4)])
        {
            let mut model = Nucleus::new(isotope);
            assert_eq!(model.composition(), expected);
            let energy = model.energy();
            let position = model.nucleons[0].position;
            let mut pion_kinds = [false; 3];
            assert!(energy < 0.0);
            for _ in 0..3600 {
                model.tick(1.0 / 60.0);
                assert_eq!(model.composition(), expected);
                assert!(model.nucleons.iter().all(|n| n.position.length() < 2.5));
                assert!((model.energy() - energy).abs() < 0.001);
                if let Some(exchange) = model.exchange {
                    let source = &model.nucleons[exchange.from];
                    let target = &model.nucleons[exchange.to];
                    assert!(exchange.pion.can_emit(source));
                    if exchange.pion != Pion::Neutral {
                        assert_ne!(source.proton, target.proton);
                    }
                    pion_kinds[exchange.pion as usize] = true;
                }
            }
            assert_eq!(pion_kinds, [true; 3]);
            let momentum = model.nucleons.iter().map(|n| n.velocity).sum::<DVec3>();
            let center = model.nucleons.iter().map(|n| n.position).sum::<DVec3>();
            assert!(momentum.length() < 1e-10);
            assert!(center.length() < 1e-9);
            assert!(position.distance(model.nucleons[0].position) > 0.1);
            let time = model.time;
            model.tick(0.0);
            assert_eq!(model.time, time);
            model.prepare(isotope);
            assert_eq!(model.time, 0.0);
            assert_eq!(model.nucleons[0].position, position);
        }
    }

    /// Verify charge exchange with a nonzero Coulomb-energy change.
    #[test]
    fn charged_exchange_conserves_energy_momentum_and_charge() {
        let mut model = Nucleus::new(Isotope::He3);
        model.nucleons[0].position = DVec3::X;
        model.nucleons[1].position = -DVec3::X;
        model.nucleons[2].position = DVec3::ZERO;
        let momentum = |model: &Nucleus| model.nucleons.iter().map(|n| n.velocity).sum::<DVec3>();
        assert!(!model.swap_charge(0, 2));
        assert!(model.nucleons[0].proton);
        model.nucleons[0].velocity += DVec3::X;
        let before = (model.energy(), momentum(&model));
        assert!(model.swap_charge(0, 2));
        assert!(!model.nucleons[0].proton);
        assert!(model.nucleons[2].proton);
        assert_eq!(model.composition(), (2, 1));
        assert!((model.energy() - before.0).abs() < 1e-12);
        assert!(momentum(&model).distance(before.1) < 1e-12);
    }

    /// Verify force sign, charge contribution and agreement with the potential derivative.
    #[test]
    fn potential_has_repulsive_core_attractive_well_and_proton_repulsion() {
        assert!(pair(0.25, false).1 > 0.0);
        assert!(pair(2.25, false).1 < 0.0);
        assert!(pair(2.25, true).1 > pair(2.25, false).1);
        for both_protons in [false, true] {
            let r: f64 = 1.3;
            let h: f64 = 1e-5;
            let derivative = (pair((r + h).powi(2), both_protons).0
                - pair((r - h).powi(2), both_protons).0)
                / (2.0 * h);
            assert!((r * pair(r * r, both_protons).1 + derivative).abs() < 1e-8);
        }
    }
}
