//! Diagram meson decay channels from PDG summary tables.

use super::{
    baryon::{Meson, fields},
    decay::{DecayRecord, Product, ProductKind},
    reaction::Force,
};
use std::sync::LazyLock;

/// Documented channel with an optional neutral-kaon component label.
pub struct MesonMode {
    pub decay: DecayRecord,
    pub force: Force,
    pub(crate) via: &'static str,
}

impl MesonMode {
    /// Return display order. The first remains the illustrative example; physical clocks use PDG weights.
    pub fn for_meson(meson: Meson) -> &'static [Self] {
        MODES
            .iter()
            .find(|(key, _)| *key == meson.state().key)
            .map_or(&[], |(_, modes)| modes)
    }

    /// Label naming K_S or K_L for a neutral kaon.
    pub fn label(&self) -> String {
        match self.via {
            "K_S" => physbox_common::tr_format!("{} · via Kₛ", self.decay.label()),
            "K_L" => physbox_common::tr_format!("{} · via Kₗ", self.decay.label()),
            _ => self.decay.label(),
        }
    }

    /// Channel-list label where the parent is already shown above.
    pub fn channel_label(&self) -> String {
        let daughters = self
            .decay
            .daughters
            .iter()
            .map(|kind| kind.name())
            .collect::<Vec<_>>()
            .join(" + ");
        if self.via == "-" {
            daughters
        } else {
            format!("{} · {daughters}", self.via)
        }
    }

    /// Formula naming the short- or long-lived component if selected.
    pub fn equation(&self) -> String {
        let equation = self.decay.equation();
        if self.via == "-" {
            equation
        } else {
            equation.replacen(r"\to", &format!(r"\to {}^0\to", self.via), 1)
        }
    }
}

/// Last prepared-meson decay and panel kinematics.
pub struct MesonEvent {
    pub mode: &'static MesonMode,
    pub products: Vec<Product>,
    pub release: f64,
}

static MODES: LazyLock<Vec<(&'static str, Vec<MesonMode>)>> = LazyLock::new(|| {
    let mut modes: Vec<(&str, Vec<MesonMode>)> = Vec::new();
    for line in include_str!("../data/meson_decays.tsv").lines().skip(1) {
        let [key, force, via, daughters] = fields(line);
        let parent = ProductKind::Meson(Meson::from_key(key).expect("meson decay parent"));
        let daughters = daughters
            .split_whitespace()
            .map(|name| ProductKind::from_key(name).expect("meson decay product"))
            .collect();
        let force = match force {
            "S" => Force::Strong,
            "E" => Force::Electromagnetic,
            "W" => Force::Weak,
            _ => panic!("meson decay force {force}"),
        };
        if modes.last().is_none_or(|(parent, _)| *parent != key) {
            modes.push((key, Vec::new()));
        }
        modes.last_mut().unwrap().1.push(MesonMode {
            decay: DecayRecord { parent, daughters },
            force,
            via,
        });
    }
    modes
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        decay::{FourMomentum, sample_products},
        model::Hadron,
    };
    use bevy::math::DVec3;

    #[test]
    fn every_catalog_meson_has_an_automatic_decay_and_scalars_have_documented_modes() {
        for m in Meson::all() {
            let kind = ProductKind::Meson(m);
            assert!(!MesonMode::for_meson(m).is_empty(), "{}", m.state().key);
            let mut sim = Hadron::default();
            sim.prepare_meson(m);
            sim.clock.enabled = true;
            sim.clock.auto_fit = true;
            sim.clock.pause_on_decay = true;
            sim.clock.target_seconds = 5.0;
            sim.tick(6.0);
            assert_eq!(sim.timeline.len(), 1, "{}", m.state().key);
            assert_eq!(sim.timeline[0].record.parent, kind);
            assert!(!sim.outgoing.is_empty());
            assert!(!sim.playing);
            if m.is_scalar() {
                let branches = crate::branching::branches(kind);
                assert!(
                    branches
                        .iter()
                        .filter(|b| b.weight.is_some())
                        .all(|b| b.quality.starts_with("nominal"))
                );
                assert!(branches.iter().all(|b| !b.source.is_empty()));
            }
        }
        let sigma = Meson::from_key("sigma").unwrap();
        let modes = MesonMode::for_meson(sigma);
        assert_eq!(modes.len(), 3);
        assert_eq!(modes[2].force, Force::Electromagnetic);
        assert!(
            crate::branching::branches(ProductKind::Meson(sigma))[2]
                .weight
                .is_none()
        );
        let mut sim = Hadron::default();
        sim.prepare_meson(sigma);
        sim.decay_meson(&modes[2]);
        assert!(
            sim.outgoing
                .iter()
                .all(|p| p.product.kind == ProductKind::Photon)
        );
    }

    /// All channels are kinematically open and conserve required quantum numbers.
    #[test]
    fn channels_conserve_charge_and_four_momentum() {
        for mode in MODES.iter().flat_map(|(_, modes)| modes) {
            let parent = mode.decay.parent;
            let kinds = &mode.decay.daughters;
            assert!(kinds.iter().map(|kind| kind.mass()).sum::<f64>() < parent.mass());
            assert_eq!(
                kinds.iter().map(|kind| kind.charge()).sum::<i8>(),
                parent.charge()
            );
            if mode.force != Force::Weak {
                assert_eq!(
                    kinds.iter().map(|kind| kind.strangeness()).sum::<i8>(),
                    parent.strangeness()
                );
            }
            let momentum = DVec3::new(220.0, -34.0, 97.0);
            let initial = FourMomentum {
                energy: parent.mass().hypot(momentum.length()),
                momentum,
            };
            let products = sample_products(kinds, initial, 0.56);
            assert!(
                (products.iter().map(|p| p.four.energy).sum::<f64>() - initial.energy).abs() < 1e-8
            );
            assert!(
                products
                    .iter()
                    .map(|p| p.four.momentum)
                    .sum::<DVec3>()
                    .distance(momentum)
                    < 1e-8
            );
            for product in products {
                let four = product.four;
                assert!(
                    (four.energy.powi(2)
                        - four.momentum.length_squared()
                        - product.kind.mass().powi(2))
                    .abs()
                        < 1e-8
                );
            }
        }
    }

    /// ρ⁰ yields two charged pions; muons of both charges subsequently enter the log.
    #[test]
    fn meson_decay_starts_once_and_cascades_on_simulation_time() {
        let meson = Meson::from_key("rho0").unwrap();
        let mode = &MesonMode::for_meson(meson)[0];
        let mut sim = Hadron::default();
        sim.prepare_meson(meson);
        sim.playing = false;
        sim.decay_meson(mode);
        sim.decay_meson(mode);
        assert_eq!(sim.decay_history.len(), 1);
        let release = sim.meson_decay.as_ref().unwrap().release;
        sim.tick(0.1);
        assert!(
            sim.outgoing
                .iter()
                .all(|flight| flight.sample(sim.time).is_none())
        );
        assert!(
            sim.outgoing
                .iter()
                .all(|flight| flight.sample(release).unwrap().0.position == DVec3::ZERO)
        );
        sim.playing = true;
        for _ in 0..29 {
            sim.tick(0.1);
        }
        for key in ["pi+", "pi-", "mu+", "mu-"] {
            let parent = ProductKind::from_key(key).unwrap();
            assert!(
                sim.decay_history.iter().any(|entry| entry.parent == parent),
                "{key}"
            );
        }
        sim.reset();
        assert_eq!(sim.meson, Some(meson));
        assert!(sim.meson_decay.is_none());
    }
}
