//! Light-baryon channels, resonance formation and decay chains.

use super::{
    baryon::{Baryon, fields},
    decay::{FourMomentum, Product, ProductKind, sample_products},
};
use bevy::math::DVec3;
use std::sync::LazyLock;

// Animation intervals in arbitrary time units.
pub const BEAM_TRAVEL: f64 = 0.85;
pub const PRODUCT_RELEASE: f64 = 0.23;
const DECAY_DURATION: f64 = 2.10;

/// Interaction responsible for a baryon transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Force {
    Strong,
    Electromagnetic,
    Weak,
}

impl Force {
    /// Decay-status name.
    pub fn decay_name(self) -> &'static str {
        match self {
            Self::Strong => physbox_common::tr!("Strong decay"),
            Self::Electromagnetic => physbox_common::tr!("Electromagnetic decay"),
            Self::Weak => physbox_common::tr!("Weak decay"),
        }
    }
}

/// One exclusive charge channel from the PDG summary.
pub struct DecayMode {
    pub parent: Baryon,
    pub products: Vec<ProductKind>,
    pub force: Force,
    pub pdg: &'static str,
}

impl DecayMode {
    /// Available channels at the selected baryon's nominal mass.
    pub fn for_baryon(parent: Baryon) -> &'static [Self] {
        &TABLE.decays[parent.index()]
    }

    /// The single daughter baryon remaining at the scene center.
    pub fn daughter(&self) -> Baryon {
        self.products[0].baryon().expect("baryon daughter")
    }

    /// Products in the text channel list.
    pub fn label(&self) -> String {
        self.products
            .iter()
            .map(|product| product.name())
            .collect::<Vec<_>>()
            .join(" + ")
    }

    /// Full equation for a panel formula.
    pub fn equation(&self) -> String {
        let products = self
            .products
            .iter()
            .map(|product| product.tex())
            .collect::<Vec<_>>()
            .join("+");
        format!(r"{}\to {products}", self.parent.tex())
    }

    /// Construct a kinematically allowed decay example.
    pub(super) fn sample(&self, parent: FourMomentum, time: f64) -> Vec<Product> {
        sample_products(&self.products, parent, time)
    }

    /// Check that the catalog row applies to scene kinematics.
    fn is_valid(&self) -> bool {
        let state = self.parent.state();
        let charge: i8 = self.products.iter().map(|kind| kind.charge()).sum();
        let strangeness: i8 = self.products.iter().map(|kind| kind.strangeness()).sum();
        let mass: f64 = self.products.iter().map(|kind| kind.mass()).sum();
        self.products.len() >= 2
            && self.products[0].baryon().is_some()
            && self.products[1..]
                .iter()
                .all(|kind| kind.baryon().is_none())
            && mass < state.mass
            && charge == state.charge
            && (strangeness - state.family.strangeness()).abs()
                <= i8::from(self.force == Force::Weak)
    }
}

/// Inverse two-body channel on a resting target at nominal resonance mass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Formation {
    pub target: Baryon,
    pub beam: ProductKind,
    pub resonance: Baryon,
}

impl Formation {
    /// Formation channels with pion, kaon or photon beams.
    pub fn for_target(target: Baryon) -> &'static [Self] {
        &TABLE.formations[target.index()]
    }

    /// Total projectile energy in the target rest frame.
    fn beam_energy(self) -> f64 {
        let target = self.target.state().mass;
        let parent = self.resonance.state().mass;
        (parent.powi(2) - target.powi(2) - self.beam.mass().powi(2)) / (2.0 * target)
    }

    /// Beam kinetic energy in the target rest frame.
    pub fn kinetic_mev(self) -> f64 {
        self.beam_energy() - self.beam.mass()
    }

    /// Resulting four-momentum after beam absorption.
    pub(super) fn four(self) -> FourMomentum {
        let energy = self.beam_energy();
        let mass = self.beam.mass();
        let momentum = ((energy - mass) * (energy + mass)).sqrt() * DVec3::X;
        FourMomentum {
            energy: self.target.state().mass + energy,
            momentum,
        }
    }

    /// Catalog entry label for the current target.
    pub fn label(self) -> String {
        format!("{} / {}", self.beam.name(), self.resonance.name())
    }

    /// Equation for incoming beam and resonance.
    pub fn equation(self) -> String {
        format!(
            r"{}+{}\to {}",
            self.target.tex(),
            self.beam.tex(),
            self.resonance.tex()
        )
    }
}

/// Precomputed direct channels and inverse reactions by baryon.
struct ChannelTable {
    decays: Vec<Vec<DecayMode>>,
    formations: Vec<Vec<Formation>>,
}

static TABLE: LazyLock<ChannelTable> = LazyLock::new(|| {
    let mut decays: Vec<_> = Baryon::all().map(|_| Vec::new()).collect();
    let mut formations: Vec<_> = Baryon::all().map(|_| Vec::new()).collect();
    for line in include_str!("../data/decays.tsv").lines().skip(1) {
        let [parent, force, pdg, products] = fields(line);
        let parent = Baryon::from_key(parent).expect("decay parent in baryon catalog");
        let force = match force {
            "S" => Force::Strong,
            "E" => Force::Electromagnetic,
            "W" => Force::Weak,
            _ => panic!("Unknown decay interaction {force}"),
        };
        let mode = DecayMode {
            parent,
            products: products
                .split_whitespace()
                .map(|key| ProductKind::from_key(key).expect("decay product in particle catalog"))
                .collect(),
            force,
            pdg,
        };
        assert!(mode.is_valid(), "invalid catalog decay {line}");
        if let [_, beam] = mode.products[..]
            && force != Force::Weak
            && (beam == ProductKind::Photon
                || matches!(beam, ProductKind::Meson(meson) if meson.can_launch()))
        {
            let target = mode.daughter();
            formations[target.index()].push(Formation {
                target,
                beam,
                resonance: parent,
            });
        }
        decays[parent.index()].push(mode);
    }
    for channels in &mut formations {
        channels.sort_by(|a, b| {
            a.resonance
                .state()
                .mass
                .total_cmp(&b.resonance.state().mass)
        });
    }
    ChannelTable { decays, formations }
});

/// Reproducible record of the last event; continue tracking the daughter baryon.
pub enum Event {
    Formation {
        channel: Formation,
        start: f64,
    },
    Decay {
        mode: &'static DecayMode,
        products: Vec<Product>,
        origin: DVec3,
        start: f64,
        cascade: bool,
    },
}

impl Event {
    /// End of visible approach/separation, after which the next step may start.
    pub fn ready_at(&self) -> f64 {
        match self {
            Self::Formation { start, .. } => start + BEAM_TRAVEL + PRODUCT_RELEASE,
            Self::Decay { start, .. } => start + DECAY_DURATION,
        }
    }

    /// Transfer daughter-baryon four-momentum to the next cascade step.
    pub(super) fn tracked_four(&self) -> FourMomentum {
        match self {
            Self::Formation { channel, .. } => channel.four(),
            Self::Decay { products, .. } => products[0].four,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Hadron;
    use std::collections::HashSet;

    /// Verify summary coverage and charge agreement with each state's valence composition.
    #[test]
    fn catalog_covers_established_light_baryons() {
        let mut names = HashSet::new();
        let mut resonances = HashSet::new();
        let mut sim = Hadron::default();
        assert_eq!(Baryon::PROTON.state().key, "p");
        assert_eq!(Baryon::NEUTRON.state().key, "n");
        for baryon in Baryon::all() {
            let state = baryon.state();
            assert!(names.insert(state.key));
            if state.level != 0 {
                resonances.insert(state.level_name.as_str());
            }
            assert!((3..=4).contains(&state.stars));
            assert!(state.mass > 0.0);
            sim.prepare(baryon);
            assert_eq!(
                sim.electric_charge(),
                i32::from(state.charge),
                "{}",
                state.key
            );
            let modes = DecayMode::for_baryon(baryon);
            assert_eq!(modes.is_empty(), baryon == Baryon::PROTON, "{}", state.key);
        }
        assert_eq!(names.len(), 146);
        assert_eq!(resonances.len(), 60);
    }

    /// Verify mass shells, four-momentum and charge in every channel.
    #[test]
    fn every_decay_conserves_four_momentum_with_recoil() {
        let mut count = 0;
        for baryon in Baryon::all() {
            let mass = baryon.state().mass;
            let momentum = DVec3::new(440.0, -180.0, 110.0);
            let boosted = FourMomentum {
                energy: mass.hypot(momentum.length()),
                momentum,
            };
            for mode in DecayMode::for_baryon(baryon) {
                assert!(mode.is_valid(), "{}", mode.pdg);
                assert!(
                    mode.daughter().state().mass < mass,
                    "a cascade must lower the mass"
                );
                for parent in [FourMomentum::rest(mass), boosted] {
                    let products = mode.sample(parent, 0.5);
                    let energy: f64 = products.iter().map(|product| product.four.energy).sum();
                    let momentum: DVec3 =
                        products.iter().map(|product| product.four.momentum).sum();
                    assert!((parent.energy - energy).abs() < 1e-8, "{}", mode.pdg);
                    assert!(parent.momentum.distance(momentum) < 1e-8, "{}", mode.pdg);
                    for product in products {
                        let mass_squared =
                            product.four.energy.powi(2) - product.four.momentum.length_squared();
                        assert!(
                            (mass_squared - product.kind.mass().powi(2)).abs() < 1e-7,
                            "{}",
                            mode.pdg
                        );
                    }
                }
                count += 1;
            }
        }
        assert_eq!(count, 1314);
    }

    /// Verify invariant mass and quantum numbers for every inverse channel.
    #[test]
    fn each_beam_energy_produces_the_selected_resonance() {
        for target in Baryon::all() {
            for &channel in Formation::for_target(target) {
                let total = channel.four();
                let invariant_mass =
                    (total.energy.powi(2) - total.momentum.length_squared()).sqrt();
                let result = channel.resonance.state();
                assert!(channel.kinetic_mev() > 0.0);
                assert!((invariant_mass - result.mass).abs() < 1e-9);
                assert_eq!(target.state().charge + channel.beam.charge(), result.charge);
                assert_eq!(
                    target.state().family.strangeness() + channel.beam.strangeness(),
                    result.family.strangeness()
                );
            }
        }
    }
}
