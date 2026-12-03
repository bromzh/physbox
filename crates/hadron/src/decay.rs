//! Reaction particles and relativistic kinematics shared by decays and collisions.

use super::{
    baryon::{Baryon, Meson},
    weak::{Mediator, MediatorFlight},
};
use bevy::math::{DQuat, DVec3};
use rand::{Rng, SeedableRng, rngs::StdRng};

const NEUTRON_MASS: f64 = 939.565_421_94;
const PROTON_MASS: f64 = 938.272_089_43;
const ELECTRON_MASS: f64 = 0.510_998_95;
const MUON_MASS: f64 = 105.658_375_5;
const HYDROGEN_MASS: f64 = PROTON_MASS + ELECTRON_MASS - 13.6e-6;
const DECAY_PRODUCTS: f64 = 0.65;

/// Three channel families with a daughter proton.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DecayChannel {
    #[default]
    Beta,
    Radiative,
    Bound,
}

impl DecayChannel {
    pub const ALL: [Self; 3] = [Self::Beta, Self::Radiative, Self::Bound];

    /// Channel name for UI selection.
    pub fn name(self) -> &'static str {
        match self {
            Self::Beta => physbox_common::tr!("Ordinary beta decay"),
            Self::Radiative => physbox_common::tr!("Radiative beta decay"),
            Self::Bound => physbox_common::tr!("Bound beta decay"),
        }
    }

    /// Final-state formula with a fallback text label.
    pub fn equation(self) -> (&'static str, &'static str) {
        match self {
            Self::Beta => (r"n\to p+e^-+\bar{\nu}_e", "n → p + e⁻ + ν̄ₑ"),
            Self::Radiative => (r"n\to p+e^-+\bar{\nu}_e+\gamma", "n → p + e⁻ + ν̄ₑ + γ"),
            Self::Bound => (r"n\to \mathrm{H}(1s)+\bar{\nu}_e", "n → H(1s) + ν̄ₑ"),
        }
    }
}

/// Weak-collision particles and decay products, including bound hydrogen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductKind {
    Proton,
    Neutron,
    Baryon(Baryon),
    Meson(Meson),
    Electron,
    Positron,
    Neutrino,
    Antineutrino,
    Tau,
    Antitau,
    TauNeutrino,
    TauAntineutrino,
    Muon,
    Antimuon,
    MuonNeutrino,
    MuonAntineutrino,
    Photon,
    Hydrogen,
}

impl ProductKind {
    /// Return a tracked baryon if the product contains one free baryon.
    pub fn baryon(self) -> Option<Baryon> {
        match self {
            Self::Proton => Some(Baryon::PROTON),
            Self::Neutron => Some(Baryon::NEUTRON),
            Self::Baryon(baryon) => Some(baryon),
            _ => None,
        }
    }

    /// Map a PDG key to a particle for a catalog channel.
    pub(super) fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "p" => Self::Proton,
            "n" => Self::Neutron,
            "e-" => Self::Electron,
            "e+" => Self::Positron,
            "nu_e" => Self::Neutrino,
            "nubar_e" => Self::Antineutrino,
            "tau-" => Self::Tau,
            "tau+" => Self::Antitau,
            "nu_tau" => Self::TauNeutrino,
            "nubar_tau" => Self::TauAntineutrino,
            "mu-" => Self::Muon,
            "mu+" => Self::Antimuon,
            "nu_mu" => Self::MuonNeutrino,
            "nubar_mu" => Self::MuonAntineutrino,
            "gamma" => Self::Photon,
            _ => {
                if let Some(baryon) = Baryon::from_key(key) {
                    Self::Baryon(baryon)
                } else {
                    Self::Meson(Meson::from_key(key)?)
                }
            }
        })
    }

    /// Product list name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Proton => physbox_common::tr!("Proton"),
            Self::Neutron => physbox_common::tr!("Neutron"),
            Self::Baryon(baryon) => baryon.name(),
            Self::Meson(meson) => physbox_common::i18n::translate(meson.state().name),
            Self::Positron => physbox_common::tr!("Positron"),
            Self::Neutrino => physbox_common::tr!("Electron neutrino"),
            Self::Electron => physbox_common::tr!("Electron"),
            Self::Antineutrino => physbox_common::tr!("Electron antineutrino"),
            Self::Tau => physbox_common::tr!("Tau lepton"),
            Self::Antitau => physbox_common::tr!("Antitau lepton"),
            Self::TauNeutrino => physbox_common::tr!("Tau neutrino"),
            Self::TauAntineutrino => physbox_common::tr!("Tau antineutrino"),
            Self::Muon => physbox_common::tr!("Muon"),
            Self::Antimuon => physbox_common::tr!("Antimuon"),
            Self::MuonNeutrino => physbox_common::tr!("Muon neutrino"),
            Self::MuonAntineutrino => physbox_common::tr!("Muon antineutrino"),
            Self::Photon => physbox_common::tr!("Photon"),
            Self::Hydrogen => physbox_common::tr!("Hydrogen (1s)"),
        }
    }

    /// Particle symbol in equations and markers.
    pub fn tex(self) -> &'static str {
        match self {
            Self::Proton => "p",
            Self::Neutron => "n",
            Self::Baryon(baryon) => baryon.tex(),
            Self::Meson(meson) => meson.state().tex,
            Self::Electron => "e^-",
            Self::Positron => "e^+",
            Self::Neutrino => r"\nu_e",
            Self::Antineutrino => r"\bar{\nu}_e",
            Self::Tau => r"\tau^-",
            Self::Antitau => r"\tau^+",
            Self::TauNeutrino => r"\nu_\tau",
            Self::TauAntineutrino => r"\bar{\nu}_\tau",
            Self::Muon => r"\mu^-",
            Self::Antimuon => r"\mu^+",
            Self::MuonNeutrino => r"\nu_\mu",
            Self::MuonAntineutrino => r"\bar{\nu}_\mu",
            Self::Photon => r"\gamma",
            Self::Hydrogen => r"\mathrm{H}",
        }
    }

    /// Rest mass in MeV at c=1. Neglect neutrino and antineutrino masses.
    pub(super) fn mass(self) -> f64 {
        match self {
            Self::Proton => PROTON_MASS,
            Self::Neutron => NEUTRON_MASS,
            Self::Baryon(baryon) => baryon.state().mass,
            Self::Meson(meson) => meson.state().mass,
            Self::Electron | Self::Positron => ELECTRON_MASS,
            Self::Tau | Self::Antitau => 1776.93,
            Self::Muon | Self::Antimuon => MUON_MASS,
            Self::Hydrogen => HYDROGEN_MASS,
            Self::Neutrino
            | Self::Antineutrino
            | Self::MuonNeutrino
            | Self::MuonAntineutrino
            | Self::TauNeutrino
            | Self::TauAntineutrino
            | Self::Photon => 0.0,
        }
    }

    /// Charge in units of e for channel validation.
    pub(super) fn charge(self) -> i8 {
        match self {
            Self::Proton | Self::Positron | Self::Antimuon | Self::Antitau => 1,
            Self::Electron | Self::Muon | Self::Tau => -1,
            Self::Baryon(baryon) => baryon.state().charge,
            Self::Meson(meson) => meson.state().charge,
            _ => 0,
        }
    }

    /// Meson/baryon strangeness for strong and EM channel validation.
    pub(super) fn strangeness(self) -> i8 {
        match self {
            Self::Baryon(baryon) => baryon.state().family.strangeness(),
            Self::Meson(meson) => meson.state().strangeness,
            _ => 0,
        }
    }
}

/// Product momentum in MeV/c and total energy in MeV.
#[derive(Clone, Copy)]
pub(super) struct FourMomentum {
    pub energy: f64,
    pub momentum: DVec3,
}

impl FourMomentum {
    /// Particle four-momentum in its rest frame.
    pub fn rest(mass: f64) -> Self {
        Self {
            energy: mass,
            momentum: DVec3::ZERO,
        }
    }

    /// Laboratory velocity in units of c. At threshold, zero energy gives zero displacement.
    pub fn velocity(self) -> DVec3 {
        if self.energy > 0.0 {
            self.momentum / self.energy
        } else {
            DVec3::ZERO
        }
    }

    /// Boost daughter momentum from the parent rest frame into the laboratory.
    pub(super) fn boost_from(self, parent: Self, parent_mass: f64) -> Self {
        let beta = parent.velocity();
        let gamma = parent.energy / parent_mass;
        let parallel = beta.dot(self.momentum);
        Self {
            energy: gamma * (self.energy + parallel),
            momentum: self.momentum
                + beta * (gamma * self.energy + gamma * gamma / (gamma + 1.0) * parallel),
        }
    }
}

/// Event product with calculated energy and momentum.
#[derive(Clone, Copy)]
pub struct Product {
    pub kind: ProductKind,
    pub(super) four: FourMomentum,
}

/// One completed transition for the tab log.
#[derive(Clone)]
pub struct DecayRecord {
    pub parent: ProductKind,
    pub daughters: Vec<ProductKind>,
}

impl DecayRecord {
    /// Read the channel mechanism from the same catalog that performed the decay.
    pub fn force(&self) -> super::reaction::Force {
        use super::reaction::{DecayMode, Force};
        if let Some(b) = self.parent.baryon() {
            if b == Baryon::NEUTRON {
                return Force::Weak;
            }
            if let Some(m) = DecayMode::for_baryon(b)
                .iter()
                .find(|m| m.products == self.daughters)
            {
                return m.force;
            }
        }
        if let ProductKind::Meson(m) = self.parent
            && let Some(mode) = super::meson_decay::MesonMode::for_meson(m)
                .iter()
                .find(|mode| mode.decay.daughters == self.daughters)
        {
            return mode.force;
        }
        // The catalog's remaining unstable free products are μ±.
        Force::Weak
    }

    /// Final-state composition formula.
    pub fn equation(&self) -> String {
        let products = self
            .daughters
            .iter()
            .map(|kind| kind.tex())
            .collect::<Vec<_>>()
            .join("+");
        format!(r"{}\to {products}", self.parent.tex())
    }

    /// Readable accessibility label and fallback when no formula texture is available.
    pub fn label(&self) -> String {
        let products = self
            .daughters
            .iter()
            .map(|kind| kind.name())
            .collect::<Vec<_>>()
            .join(" + ");
        format!("{} → {products}", self.parent.name())
    }
}

impl Product {
    /// Kinetic energy in MeV.
    pub fn kinetic_mev(&self) -> f64 {
        self.four.energy - self.kind.mass()
    }

    /// Kinetic energy in keV; total energy for photons and antineutrinos.
    pub fn kinetic_kev(&self) -> f64 {
        self.kinetic_mev() * 1000.0
    }
}

/// One decay record supplying the scene phase and product directions.
pub struct Decay {
    pub channel: DecayChannel,
    pub mediator: MediatorFlight,
    pub products: Vec<Product>,
}

impl Decay {
    /// Construct one kinematically allowed example. Intermediate masses define
    /// the energy distribution; angles are chosen for readable trajectories.
    #[cfg(test)]
    pub fn new(channel: DecayChannel, origin: DVec3, time: f64) -> Self {
        Self::seeded(channel, origin, time, time.to_bits())
    }
    /// A shared random orientation preserves energies, momentum and internal correlations.
    pub fn seeded(channel: DecayChannel, origin: DVec3, time: f64, seed: u64) -> Self {
        use ProductKind::*;
        let neutron = FourMomentum::rest(NEUTRON_MASS);
        let neutrino_direction = DVec3::new(-0.88, 0.14, 0.46);
        let product = |kind, four| Product { kind, four };
        let mut products = if channel == DecayChannel::Bound {
            let (nu, hydrogen) = two_body(neutron, 0.0, HYDROGEN_MASS, neutrino_direction);
            vec![product(Hydrogen, hydrogen), product(Antineutrino, nu)]
        } else {
            let mut beta_parent = neutron;
            let mut photon = None;
            if channel == DecayChannel::Radiative {
                // Eγ = 120 keV in the neutron rest frame.
                let remainder_mass = (NEUTRON_MASS * (NEUTRON_MASS - 0.24)).sqrt();
                let (gamma, remainder) =
                    two_body(neutron, 0.0, remainder_mass, DVec3::new(0.72, 0.22, 0.66));
                beta_parent = remainder;
                photon = Some(product(Photon, gamma));
            }
            let pe_mass = PROTON_MASS + ELECTRON_MASS + 0.29;
            let (nu, pe) = two_body(beta_parent, 0.0, pe_mass, neutrino_direction);
            let (electron, proton) = two_body(
                pe,
                ELECTRON_MASS,
                PROTON_MASS,
                DVec3::new(0.66, -0.24, -0.71),
            );
            let mut products = vec![
                product(Proton, proton),
                product(Electron, electron),
                product(Antineutrino, nu),
            ];
            products.extend(photon);
            products
        };
        let mut rng = StdRng::seed_from_u64(seed ^ 0xD3CA_7319);
        let z = rng.random_range(-1.0_f64..1.0);
        let phi = rng.random::<f64>() * std::f64::consts::TAU;
        let xy = (1.0 - z * z).sqrt();
        let axis = DVec3::new(xy * phi.cos(), xy * phi.sin(), z);
        let rotation = DQuat::from_rotation_arc(DVec3::Z, axis)
            * DQuat::from_rotation_z(rng.random::<f64>() * std::f64::consts::TAU);
        for p in &mut products {
            p.four.momentum = rotation * p.four.momentum;
        }
        // In the free channel W carries the e⁻ν̄ₑ pair's momentum. In the bound
        // channel the neutrino direction defines an illustrative segment.
        let momentum = products[1..]
            .iter()
            .filter(|product| product.kind != Photon)
            .map(|product| product.four.momentum)
            .sum();
        Self {
            channel,
            mediator: MediatorFlight::new(
                Mediator::WMinus,
                origin,
                momentum,
                time,
                time + DECAY_PRODUCTS,
            ),
            products,
        }
    }
}

/// Factor phase space into a two-body step with an exact Lorentz boost.
/// Intermediate subsystems calculate final-particle momenta.
pub(super) fn two_body(
    parent: FourMomentum,
    m1: f64,
    m2: f64,
    direction: DVec3,
) -> (FourMomentum, FourMomentum) {
    let mass = (parent.energy.powi(2) - parent.momentum.length_squared()).sqrt();
    let lambda =
        (mass - (m1 + m2)).max(0.0) * (mass + m1 + m2) * (mass + m1 - m2) * (mass - m1 + m2);
    let p = lambda.sqrt() / (2.0 * mass);
    let momentum = direction.normalize() * p;
    let rest1 = FourMomentum {
        energy: m1.hypot(p),
        momentum,
    };
    let rest2 = FourMomentum {
        energy: m2.hypot(p),
        momentum: -momentum,
    };
    (
        rest1.boost_from(parent, mass),
        rest2.boost_from(parent, mass),
    )
}

/// Split four-momentum through sequential two-body steps.
/// Intermediate masses define one kinematically allowed example.
pub(super) fn sample_products(
    kinds: &[ProductKind],
    mut cluster: FourMomentum,
    time: f64,
) -> Vec<Product> {
    let seed = time.to_bits().rotate_left(17)
        ^ cluster.energy.to_bits()
        ^ cluster.momentum.x.to_bits().rotate_left(7)
        ^ cluster.momentum.y.to_bits().rotate_left(31)
        ^ cluster.momentum.z.to_bits();
    let mut rng = StdRng::seed_from_u64(seed);
    let mut products = Vec::with_capacity(kinds.len());
    let (last, leading) = kinds.split_last().expect("decay products");
    for (index, &kind) in leading.iter().enumerate() {
        let remaining = &kinds[index + 1..];
        let floor: f64 = remaining.iter().map(|kind| kind.mass()).sum();
        let mass = (cluster.energy.powi(2) - cluster.momentum.length_squared()).sqrt();
        let excess = mass - kind.mass() - floor;
        let remainder_mass = if remaining.len() > 1 {
            floor + 0.52 * excess
        } else {
            floor
        };
        let z = rng.random_range(-1.0_f64..1.0);
        let phi = rng.random::<f64>() * std::f64::consts::TAU;
        let xy = (1.0 - z * z).sqrt();
        let direction = DVec3::new(xy * phi.cos(), xy * phi.sin(), z);
        let (four, remainder) = two_body(cluster, kind.mass(), remainder_mass, direction);
        products.push(Product { kind, four });
        cluster = remainder;
    }
    products.push(Product {
        kind: *last,
        four: cluster,
    });
    products
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decay_samples_have_diverse_three_dimensional_directions() {
        let kinds = [ProductKind::Electron, ProductKind::Positron];
        let parent = FourMomentum::rest(10.0);
        let mut mean = DVec3::ZERO;
        let mut variance = DVec3::ZERO;
        for i in 0..1200 {
            let products = sample_products(&kinds, parent, i as f64 * 0.0317);
            let direction = products[0].four.momentum.normalize();
            mean += direction;
            variance += direction * direction;
            assert!(
                products
                    .iter()
                    .map(|p| p.four.momentum)
                    .sum::<DVec3>()
                    .length()
                    < 1e-10
            );
        }
        assert!((mean / 1200.0).length() < 0.08);
        assert!((variance / 1200.0).min_element() > 0.27);
    }

    /// Verify composition and energy/momentum conservation for every channel.
    #[test]
    fn all_products_are_on_shell_and_conserve_four_momentum() {
        use ProductKind::*;
        for (channel, kinds) in [
            (DecayChannel::Beta, &[Proton, Electron, Antineutrino][..]),
            (
                DecayChannel::Radiative,
                &[Proton, Electron, Antineutrino, Photon][..],
            ),
            (DecayChannel::Bound, &[Hydrogen, Antineutrino][..]),
        ] {
            let decay = Decay::new(channel, DVec3::ZERO, 0.0);
            assert!(
                decay
                    .products
                    .iter()
                    .map(|p| p.kind)
                    .eq(kinds.iter().copied())
            );
            assert!(
                (decay.products.iter().map(|p| p.four.energy).sum::<f64>() - NEUTRON_MASS).abs()
                    < 1e-9
            );
            assert!(
                decay
                    .products
                    .iter()
                    .map(|p| p.four.momentum)
                    .sum::<DVec3>()
                    .length()
                    < 1e-9
            );
            for product in decay.products {
                let invariant =
                    product.four.energy.powi(2) - product.four.momentum.length_squared();
                assert!((invariant - product.kind.mass().powi(2)).abs() < 1e-8);
                assert!(product.kinetic_kev() > 0.0);
            }
        }
    }
}
