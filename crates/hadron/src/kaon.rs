//! Vacuum evolution of neutral kaons in the CP-symmetric approximation.

use super::baryon::Meson;

// PDG parameters in nanoseconds and radians per nanosecond.
const TAU_SHORT_NS: f64 = 0.08954;
const TAU_LONG_NS: f64 = 51.16;
const DELTA_OMEGA_PER_NS: f64 = 5.293;
pub const NS_PER_SCENE_SECOND: f64 = 0.16;

/// Pure flavor when the neutral kaon is prepared.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KaonFlavor {
    Kaon,
    Antikaon,
}

/// Probabilities of two measurable flavors and survival of the initial ensemble.
pub struct Probabilities {
    pub flavor: [f64; 2],
    pub survival: f64,
}

impl KaonFlavor {
    /// Return initial flavor only for ground-state neutral kaons.
    pub fn of(meson: Meson) -> Option<Self> {
        match meson.state().key {
            "K0" => Some(Self::Kaon),
            "Kbar0" => Some(Self::Antikaon),
            _ => None,
        }
    }

    /// Add/subtract K_S and K_L amplitudes after vacuum evolution.
    pub fn at(self, ns: f64) -> Probabilities {
        let short = (-0.5 * ns / TAU_SHORT_NS).exp();
        let long = (-0.5 * ns / TAU_LONG_NS).exp();
        let (sin, cos) = (0.5 * DELTA_OMEGA_PER_NS * ns).sin_cos();
        let sum = short + long;
        let difference = short - long;
        // Use the relative half-phase for squared amplitudes to retain accuracy near t = 0.
        let same = 0.25 * ((sum * cos).powi(2) + (difference * sin).powi(2));
        let flipped = 0.25 * ((difference * cos).powi(2) + (sum * sin).powi(2));
        let flavor = match self {
            Self::Kaon => [same, flipped],
            Self::Antikaon => [flipped, same],
        };
        Probabilities {
            flavor,
            survival: 0.5 * (short * short + long * long),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{meson_decay::MesonMode, model::Hadron};

    #[test]
    fn flavor_mixing_and_survival_follow_the_mass_eigenstates() {
        assert_eq!(KaonFlavor::Kaon.at(0.0).flavor, [1.0, 0.0]);
        assert_eq!(KaonFlavor::Antikaon.at(0.0).flavor, [0.0, 1.0]);
        let quarter = std::f64::consts::FRAC_PI_2 / DELTA_OMEGA_PER_NS;
        let cross = KaonFlavor::Kaon.at(quarter);
        assert!((cross.flavor[0] - cross.flavor[1]).abs() < 1e-14);
        let half = KaonFlavor::Kaon.at(2.0 * quarter);
        assert!(half.flavor[0] < half.flavor[1]);
        let mut previous = 1.0;
        for i in 0..=800 {
            let time = f64::from(i) * 0.01;
            let a = KaonFlavor::Kaon.at(time);
            let b = KaonFlavor::Antikaon.at(time);
            assert_eq!(a.flavor, [b.flavor[1], b.flavor[0]]);
            assert!((a.flavor.iter().sum::<f64>() - a.survival).abs() < 1e-14);
            assert!(a.survival <= previous);
            previous = a.survival;
        }
        let late = KaonFlavor::Kaon.at(TAU_LONG_NS);
        assert!((late.survival - 0.5 * (-1.0_f64).exp()).abs() < 1e-14);
        assert!((late.flavor[0] - late.flavor[1]).abs() < 1e-14);
    }

    #[test]
    fn kaon_uses_the_scene_clock_and_freezes_at_the_manual_decay() {
        let meson = Meson::from_key("Kbar0").unwrap();
        let mut sim = Hadron::default();
        sim.prepare_meson(meson);
        let (initial, time) = sim.kaon_evolution().unwrap();
        assert_eq!(initial.at(time).flavor, [0.0, 1.0]);
        for _ in 0..10 {
            sim.tick(0.1);
        }
        let (_, time) = sim.kaon_evolution().unwrap();
        assert!(initial.at(time).flavor[0] > 0.1);
        sim.playing = false;
        sim.tick(0.1);
        assert_eq!(sim.kaon_evolution().unwrap().1, time);
        sim.decay_meson(&MesonMode::for_meson(meson)[0]);
        sim.playing = true;
        sim.tick(0.1);
        assert!((sim.kaon_evolution().unwrap().1 - time).abs() < 1e-14);
        assert_eq!(sim.decay_history.len(), 1);
        sim.reset();
        assert_eq!(sim.kaon_evolution().unwrap().1, 0.0);
    }
}
