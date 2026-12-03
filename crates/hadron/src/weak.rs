//! Low-energy two-body weak-interaction channels.

use super::{
    decay::{FourMomentum, Product, ProductKind, two_body},
    model::Motion,
};
use bevy::math::DVec3;
use std::ops::RangeInclusive;

/// Particles selectable as target and beam.
pub const PARTICLES: [ProductKind; 6] = [
    ProductKind::Proton,
    ProductKind::Neutron,
    ProductKind::Electron,
    ProductKind::Positron,
    ProductKind::Neutrino,
    ProductKind::Antineutrino,
];
pub const KINETIC_MEV: RangeInclusive<f64> = 0.001..=50.0;

// Phase boundaries in arbitrary scene time units.
pub const IMPACT: f64 = 0.8;
pub const OUTGOING: f64 = 1.45;

/// Interaction mechanism of two selected particles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeakMode {
    #[default]
    Charged,
    Neutral,
    Annihilation,
}

/// Intermediate virtual carrier. W sign is defined on the target side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mediator {
    WPlus,
    WMinus,
    Z,
}

/// Observable weak-vertex schematic, not an extra on-shell particle.
pub struct DecayVertex {
    pub id: u64,
    pub parent: u64,
    pub born: f64,
    pub record: crate::decay::DecayRecord,
    pub flight: MediatorFlight,
}
impl DecayVertex {
    /// Charged lepton/pion and s→u currents; neutral collision currents remain in Collision.
    pub fn new(
        record: crate::decay::DecayRecord,
        parent: u64,
        origin: DVec3,
        momentum: DVec3,
        time: f64,
        sequence: usize,
    ) -> Option<Self> {
        if record.force() != crate::reaction::Force::Weak {
            return None;
        }
        let positive = if record.parent.baryon().is_some() {
            false
        } else if record.parent.charge() != 0 {
            record.parent.charge() > 0
        } else {
            record.parent.strangeness() > 0
        };
        let kind = if positive {
            Mediator::WPlus
        } else {
            Mediator::WMinus
        };
        let momentum = if momentum.length_squared() > 1e-12 {
            momentum
        } else {
            let angle = sequence as f64 * 2.39996;
            DVec3::new(angle.cos(), angle.sin(), 0.6)
        };
        Some(Self {
            id: (1 << 54) | sequence as u64,
            parent,
            born: time,
            record,
            flight: MediatorFlight::new(kind, origin, momentum, time, time + 1.1),
        })
    }
}

impl Mediator {
    /// Short name for a text graph node; the formula is rendered separately with LaTeX.
    pub fn name(self) -> &'static str {
        match self {
            Self::WPlus => "W+*",
            Self::WMinus => "W-*",
            Self::Z => "Z0*",
        }
    }
    /// Formula marked as virtual.
    pub fn tex(self) -> &'static str {
        match self {
            Self::WPlus => r"W^{+*}",
            Self::WMinus => r"W^{-*}",
            Self::Z => r"Z^{0*}",
        }
    }
}

/// Illustrative virtual-carrier path between the weak process's two vertices.
pub struct MediatorFlight {
    pub kind: Mediator,
    pub release: f64,
    origin: DVec3,
    direction: DVec3,
    start: f64,
}

impl MediatorFlight {
    /// Flight length is chosen for the scene; transferred momentum sets direction.
    pub fn new(kind: Mediator, origin: DVec3, momentum: DVec3, start: f64, release: f64) -> Self {
        Self {
            kind,
            release,
            origin,
            direction: momentum.normalize_or_zero(),
            start,
        }
    }

    /// Cloud position and velocity during the active transfer phase.
    pub fn sample(&self, time: f64) -> Option<Motion> {
        if !(self.start..self.release).contains(&time) {
            return None;
        }
        let offset = self.vertex() - self.origin;
        let duration = self.release - self.start;
        Some(Motion {
            position: self.origin + (time - self.start) / duration * offset,
            velocity: offset / duration,
        })
    }

    /// Point from which free products must start.
    pub fn vertex(&self) -> DVec3 {
        self.origin + 0.48 * self.direction
    }
}

/// Initial and final particles of one channel.
#[derive(Clone, Copy)]
pub struct Reaction {
    pub incoming: [ProductKind; 2],
    pub outgoing: [ProductKind; 2],
    pub mediator: Mediator,
}

impl Reaction {
    /// Select an allowed channel from the laboratory particle set.
    pub fn find(mode: WeakMode, target: ProductKind, beam: ProductKind) -> Option<Self> {
        use ProductKind::*;
        if !PARTICLES.contains(&target) || !PARTICLES.contains(&beam) {
            return None;
        }
        let (outgoing, mediator) = match mode {
            WeakMode::Charged => match (target, beam) {
                (Proton, Electron) => ([Neutron, Neutrino], Mediator::WPlus),
                (Proton, Antineutrino) => ([Neutron, Positron], Mediator::WPlus),
                (Neutron, Neutrino) => ([Proton, Electron], Mediator::WMinus),
                (Neutron, Positron) => ([Proton, Antineutrino], Mediator::WMinus),
                (Proton, Neutron) => ([Neutron, Proton], Mediator::WPlus),
                (Neutron, Proton) => ([Proton, Neutron], Mediator::WMinus),
                _ => return None,
            },
            WeakMode::Neutral => ([target, beam], Mediator::Z),
            WeakMode::Annihilation => match (target, beam) {
                (Electron, Positron) | (Positron, Electron) => {
                    ([Neutrino, Antineutrino], Mediator::Z)
                }
                (Neutrino, Antineutrino) | (Antineutrino, Neutrino) => {
                    ([Electron, Positron], Mediator::Z)
                }
                _ => return None,
            },
        };
        Some(Self {
            incoming: [target, beam],
            outgoing,
            mediator,
        })
    }

    /// Minimum initial pair kinetic energy in its center-of-mass frame.
    pub fn threshold(self) -> f64 {
        (mass_sum(self.outgoing) - mass_sum(self.incoming)).max(0.0)
    }

    /// Validate laboratory coverage and kinematic threshold.
    pub fn accepts(self, kinetic: f64) -> bool {
        KINETIC_MEV.contains(&kinetic) && kinetic >= self.threshold()
    }

    /// Reaction formula for the panel.
    pub fn equation(self) -> String {
        let [a, b] = self.incoming.map(ProductKind::tex);
        let [c, d] = self.outgoing.map(ProductKind::tex);
        format!(r"{a}+{b}\to {c}+{d}")
    }
}

/// Event with example final-state kinematics in the center-of-mass frame.
pub struct Collision {
    pub reaction: Reaction,
    pub products: [Product; 2],
    pub start: f64,
    pub mediator: MediatorFlight,
}

impl Collision {
    /// Check threshold and calculate two final particles with the pair's total four-momentum.
    pub fn new(reaction: Reaction, kinetic: f64, start: f64) -> Option<Self> {
        if !reaction.accepts(kinetic) {
            return None;
        }
        let [a, b] = reaction.outgoing;
        let energy = (mass_sum(reaction.incoming) + kinetic).max(mass_sum(reaction.outgoing));
        let parent = FourMomentum::rest(energy);
        let (first, second) = two_body(parent, a.mass(), b.mass(), DVec3::new(0.70, 0.13, -0.72));
        let transfer = match reaction.mediator {
            Mediator::WPlus | Mediator::WMinus => {
                let [target, beam] = reaction.incoming;
                let (incoming, _) = two_body(parent, target.mass(), beam.mass(), -DVec3::X);
                incoming.momentum - first.momentum
            }
            Mediator::Z => DVec3::ZERO,
        };
        Some(Self {
            reaction,
            products: [
                Product {
                    kind: a,
                    four: first,
                },
                Product {
                    kind: b,
                    four: second,
                },
            ],
            start,
            mediator: MediatorFlight::new(
                reaction.mediator,
                DVec3::ZERO,
                transfer,
                start + IMPACT,
                start + OUTGOING,
            ),
        })
    }

    /// Reset the reaction clock if target preparation reset model time.
    pub fn set_start(&mut self, start: f64) {
        self.start = start;
        self.mediator.start = start + IMPACT;
        self.mediator.release = start + OUTGOING;
    }
}

/// Sum of rest masses in MeV at c=1.
fn mass_sum(pair: [ProductKind; 2]) -> f64 {
    pair.into_iter().map(ProductKind::mass).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ProductKind::*;

    #[test]
    fn charged_conversions_and_neutral_channels_conserve_four_momentum() {
        let cases = [
            (Proton, Electron, [Neutron, Neutrino]),
            (Proton, Antineutrino, [Neutron, Positron]),
            (Neutron, Neutrino, [Proton, Electron]),
            (Neutron, Positron, [Proton, Antineutrino]),
            (Proton, Neutron, [Neutron, Proton]),
            (Neutron, Proton, [Proton, Neutron]),
        ];
        let check = |reaction: Reaction, kinetic| {
            let event = Collision::new(reaction, kinetic, 0.0).unwrap();
            let [a, b] = event.products.map(|p| p.four);
            assert!((a.energy + b.energy - mass_sum(reaction.incoming) - kinetic).abs() < 1e-9);
            assert!((a.momentum + b.momentum).length() < 1e-12);
        };
        for (a, b, outgoing) in cases {
            let reaction = Reaction::find(WeakMode::Charged, a, b).unwrap();
            assert_eq!(reaction.outgoing, outgoing);
            check(reaction, 2.0);
        }
        assert!(Reaction::find(WeakMode::Charged, Proton, Neutrino).is_none());
        let capture = Reaction::find(WeakMode::Charged, Proton, Electron).unwrap();
        assert!(Collision::new(capture, 0.7, 0.0).is_none());
        let inverse = Reaction::find(WeakMode::Charged, Proton, Antineutrino).unwrap();
        assert!(Collision::new(inverse, 1.8, 0.0).is_none());
        for a in PARTICLES {
            for b in PARTICLES {
                let reaction = Reaction::find(WeakMode::Neutral, a, b).unwrap();
                assert_eq!(reaction.outgoing, [a, b]);
                check(reaction, 2.0);
            }
        }
        for (a, b, outgoing) in [
            (Electron, Positron, [Neutrino, Antineutrino]),
            (Neutrino, Antineutrino, [Electron, Positron]),
        ] {
            let reaction = Reaction::find(WeakMode::Annihilation, a, b).unwrap();
            assert_eq!(reaction.outgoing, outgoing);
            check(reaction, 2.0);
        }
        let pair = Reaction::find(WeakMode::Annihilation, Neutrino, Antineutrino).unwrap();
        assert!(Collision::new(pair, 1.0, 0.0).is_none());
    }
}
