//! Auto decay channels and PDG data. Normalize weights only over the supported set.
use crate::{
    baryon::{Baryon, Meson},
    decay::{DecayChannel, DecayRecord, ProductKind},
    meson_decay::MesonMode,
    reaction::DecayMode,
};
use rand::{Rng, rngs::StdRng};
use std::sync::LazyLock;

/// One executable branch, including special neutron and lepton kinematics.
#[derive(Clone, Copy)]
pub enum Mode {
    Baryon(&'static DecayMode),
    Meson(&'static MesonMode),
    Neutron(DecayChannel),
    Lepton(&'static [ProductKind]),
}
impl Mode {
    /// Final-state composition is independent of the decay trigger.
    pub fn record(self, parent: ProductKind) -> DecayRecord {
        let daughters = match self {
            Self::Baryon(m) => m.products.clone(),
            Self::Meson(m) => m.decay.daughters.clone(),
            Self::Neutron(c) => match c {
                DecayChannel::Beta => vec![
                    ProductKind::Proton,
                    ProductKind::Electron,
                    ProductKind::Antineutrino,
                ],
                DecayChannel::Radiative => vec![
                    ProductKind::Proton,
                    ProductKind::Electron,
                    ProductKind::Antineutrino,
                    ProductKind::Photon,
                ],
                DecayChannel::Bound => vec![ProductKind::Hydrogen, ProductKind::Antineutrino],
            },
            Self::Lepton(k) => k.to_vec(),
        };
        DecayRecord { parent, daughters }
    }
}

/// Branching fraction and provenance; None prevents treating unknown fractions as measured.
pub struct Branch {
    pub mode: Mode,
    pub weight: Option<f64>,
    pub quality: &'static str,
    pub source: &'static str,
}
impl Branch {
    /// Final state, original PDG fraction and approximation flag.
    pub fn label(&self, parent: ProductKind) -> String {
        let label = match self.mode {
            Mode::Meson(m) => m.channel_label(),
            _ => self.mode.record(parent).label(),
        };
        format!("{label} · {}", self.fraction_label())
    }

    /// Fraction and data quality separated from the channel name for particle cards.
    pub fn fraction_label(&self) -> String {
        match self.weight {
            Some(w) => format!(
                "{}{:.4}%",
                if self.quality.starts_with("theory")
                    || self.quality.starts_with("range")
                    || self.quality.starts_with("nominal")
                {
                    "≈"
                } else {
                    ""
                },
                w * 100.0
            ),
            None => physbox_common::tr!("unknown branching fraction").into(),
        }
    }
}

/// A canonical key unifies two historical proton/neutron representations.
fn canonical(k: ProductKind) -> ProductKind {
    k.baryon().map_or(k, ProductKind::Baryon)
}

/// Build the catalog once so kinematic references and statistical weights stay consistent.
static TABLE: LazyLock<Vec<(ProductKind, Vec<Branch>)>> = LazyLock::new(|| {
    let mut table = Vec::new();
    for b in Baryon::all() {
        let parent = ProductKind::Baryon(b);
        let branches = if b == Baryon::NEUTRON {
            // RDK II: Bγ=0.00335 for Eγ=14.1–782 keV. The remaining beta branch
            // includes unresolved soft photons; Bγ cannot be added to an inclusive 100%.
            // H(1s): theoretical B(bound)≈4e-6, 1s population≈83.2% (BoB).
            const RADIATIVE: f64 = 0.00335;
            const BOUND: f64 = 4e-6;
            DecayChannel::ALL
                .into_iter()
                .map(|c| {
                    let (weight, quality, source) = match c {
                        DecayChannel::Beta => (
                            1.0 - RADIATIVE - BOUND,
                            "inclusive-soft",
                            "S017.1; remainder",
                        ),
                        DecayChannel::Radiative => {
                            (RADIATIVE, "Eγ 14.1–782 keV", "RDK II; arXiv:1603.00243")
                        }
                        DecayChannel::Bound => (
                            BOUND * 0.832,
                            "theory; H(1s)",
                            "BoB; doi:10.1016/j.phpro.2013.12.009",
                        ),
                    };
                    Branch {
                        mode: Mode::Neutron(c),
                        weight: Some(weight),
                        quality,
                        source,
                    }
                })
                .collect()
        } else {
            DecayMode::for_baryon(b)
                .iter()
                .map(|m| metadata(parent, Mode::Baryon(m), "-"))
                .collect()
        };
        table.push((parent, branches));
    }
    for m in Meson::all() {
        let parent = ProductKind::Meson(m);
        table.push((
            parent,
            MesonMode::for_meson(m)
                .iter()
                .map(|mode| metadata(parent, Mode::Meson(mode), mode.via))
                .collect(),
        ));
    }
    use ProductKind::{
        Antimuon, Antineutrino, Antitau, Electron, Muon, MuonAntineutrino, MuonNeutrino, Neutrino,
        Positron, Tau,
    };
    for (kind, daughters) in [
        (Muon, [Electron, Antineutrino, MuonNeutrino]),
        (Antimuon, [Positron, Neutrino, MuonAntineutrino]),
    ] {
        let daughters = Box::leak(Box::new(daughters));
        table.push((
            kind,
            vec![Branch {
                mode: Mode::Lepton(daughters),
                weight: Some(1.0),
                quality: "inclusive",
                source: "S004",
            }],
        ));
    }
    for kind in [Tau, Antitau] {
        let mut branches = Vec::new();
        for row in DATA.iter().filter(|r| r.parent == kind) {
            branches.push(Branch {
                mode: Mode::Lepton(&row.daughters),
                weight: row.weight,
                quality: row.quality,
                source: row.source,
            });
        }
        table.push((kind, branches));
    }
    table
});

/// Parse rows once: menu construction does not scan/parse TSV for each channel.
struct Datum {
    parent: ProductKind,
    via: &'static str,
    daughters: Vec<ProductKind>,
    weight: Option<f64>,
    quality: &'static str,
    source: &'static str,
}
static DATA: LazyLock<Vec<Datum>> = LazyLock::new(|| {
    include_str!("../data/branching.tsv")
        .lines()
        .skip(1)
        .map(|row| {
            let c: Vec<_> = row.split('\t').collect();
            Datum {
                parent: canonical(ProductKind::from_key(c[0]).expect("branch parent")),
                via: c[1],
                daughters: c[2]
                    .split_whitespace()
                    .map(|k| canonical(ProductKind::from_key(k).expect("branch product")))
                    .collect(),
                weight: c[3].parse().ok(),
                quality: c[4],
                source: c[5],
            }
        })
        .collect()
});
/// Match data by final state rather than a changing UI row index.
fn metadata(parent: ProductKind, mode: Mode, via: &str) -> Branch {
    let daughters: Vec<_> = mode
        .record(parent)
        .daughters
        .into_iter()
        .map(canonical)
        .collect();
    if let Some(r) = DATA
        .iter()
        .find(|r| r.parent == canonical(parent) && r.via == via && r.daughters == daughters)
    {
        Branch {
            mode,
            weight: r.weight,
            quality: r.quality,
            source: r.source,
        }
    } else {
        Branch {
            mode,
            weight: None,
            quality: "unknown",
            source: "",
        }
    }
}

/// All known channels, including those available only by explicit selection.
pub fn branches(kind: ProductKind) -> &'static [Branch] {
    TABLE
        .iter()
        .find(|(k, _)| *k == canonical(kind))
        .map_or(&[], |(_, b)| b)
}

/// An explicit kaon channel fixes its component and mean lifetime.
pub fn component(kind: ProductKind, selected: Option<usize>) -> Option<bool> {
    match branches(kind).get(selected?)?.mode {
        Mode::Meson(m) if m.via != "-" => Some(m.via == "K_L"),
        _ => None,
    }
}

/// Random fraction conditional on supported channels and the Kₛ/Kₗ component.
/// An explicit channel overrides channel randomness, not the exponential lifetime.
pub fn choose(
    kind: ProductKind,
    long: bool,
    forced: Option<usize>,
    rng: &mut StdRng,
) -> Option<Mode> {
    let modes = branches(kind);
    if let Some(index) = forced {
        return modes.get(index).map(|b| b.mode);
    }
    let eligible = |b: &&Branch| match b.mode {
        Mode::Meson(m) if m.via != "-" => m.via == if long { "K_L" } else { "K_S" },
        _ => true,
    };
    let total: f64 = modes.iter().filter(eligible).filter_map(|b| b.weight).sum();
    if total <= 0.0 {
        return None;
    }
    let mut draw = rng.random::<f64>() * total;
    for b in modes.iter().filter(eligible) {
        let weight = b.weight.unwrap_or(0.0);
        if draw < weight {
            return Some(b.mode);
        }
        draw -= weight;
    }
    None
}

/// The selection applies to this particle type throughout the chain, including secondaries.
#[derive(Default)]
pub struct Choices(pub Vec<(ProductKind, usize)>);
impl Choices {
    /// None requests statistical selection; nucleon aliases share a setting.
    pub fn get(&self, kind: ProductKind) -> Option<usize> {
        self.0
            .iter()
            .find(|(k, _)| *k == canonical(kind))
            .map(|(_, i)| *i)
    }
    /// Replace this species' policy without touching other links of the chain.
    pub fn set(&mut self, kind: ProductKind, value: Option<usize>) {
        self.0.retain(|(k, _)| *k != canonical(kind));
        if let Some(i) = value {
            self.0.push((canonical(kind), i));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn measured_kaon_branch_frequencies_follow_pdg_and_not_uniform_sampling() {
        let kind = ProductKind::from_key("K+").unwrap();
        let modes = branches(kind);
        let total: f64 = modes.iter().filter_map(|b| b.weight).sum();
        let mut count = vec![0; modes.len()];
        let mut rng = StdRng::seed_from_u64(8585);
        for _ in 0..80_000 {
            let Mode::Meson(mode) = choose(kind, false, None, &mut rng).unwrap() else {
                panic!()
            };
            let i = modes
                .iter()
                .position(|b| matches!(b.mode, Mode::Meson(m) if std::ptr::eq(m,mode)))
                .unwrap();
            count[i] += 1;
        }
        for (b, n) in modes.iter().zip(count) {
            assert!((n as f64 / 80_000.0 - b.weight.unwrap() / total).abs() < 0.006);
        }
    }

    #[test]
    fn delta_charge_channels_have_clebsch_gordan_weights() {
        let kind = ProductKind::from_key("Delta(1232)+").unwrap();
        let modes = branches(kind);
        let pion: Vec<_> = modes
            .iter()
            .filter(|b| matches!(b.mode,Mode::Baryon(m) if m.force==crate::reaction::Force::Strong))
            .collect();
        assert_eq!(pion.len(), 2);
        let p = pion
            .iter()
            .find(|b| b.mode.record(kind).daughters[0].baryon() == Some(Baryon::PROTON))
            .unwrap()
            .weight
            .unwrap();
        let n = pion
            .iter()
            .find(|b| b.mode.record(kind).daughters[0].baryon() == Some(Baryon::NEUTRON))
            .unwrap()
            .weight
            .unwrap();
        assert!((p / n - 2.0).abs() < 1e-10);
    }

    #[test]
    fn neutron_radiative_branch_has_measured_probability_and_bound_branch_is_explicitly_theory() {
        let modes = branches(ProductKind::Neutron);
        assert!((modes[1].weight.unwrap() - 0.00335).abs() < 1e-12);
        assert!(modes[2].quality.starts_with("theory"));
        let mut rng = StdRng::seed_from_u64(85017);
        let mut photons = 0;
        for _ in 0..100_000 {
            photons += usize::from(matches!(
                choose(ProductKind::Neutron, false, None, &mut rng),
                Some(Mode::Neutron(DecayChannel::Radiative))
            ));
        }
        assert!((photons as f64 / 100_000.0 - 0.00335).abs() < 0.0007);
    }

    #[test]
    fn unknown_fractions_are_manual_only_and_tau_has_disjoint_leptonic_and_hadronic_modes() {
        let kind = ProductKind::from_key("Xi(1950)0").unwrap();
        let mut rng = StdRng::seed_from_u64(85);
        assert!(choose(kind, false, None, &mut rng).is_none());
        assert!(choose(kind, false, Some(0), &mut rng).is_some());
        let modes = branches(ProductKind::Tau);
        assert_eq!(modes.len(), 8);
        assert!(modes.iter().all(|b| b.weight.is_some_and(|w| w > 0.0)));
        let total: f64 = modes.iter().filter_map(|b| b.weight).sum();
        assert!(total > 0.94 && total < 1.0);
    }
}
