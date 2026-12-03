//! Catalog of light baryons and mesons involved in their transformations.

use super::model::Flavor;
use std::sync::LazyLock;

/// Isospin families of u, d and s quarks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Nucleon,
    Delta,
    Lambda,
    Sigma,
    Xi,
    Omega,
}

impl Family {
    pub const ALL: [Self; 6] = [
        Self::Nucleon,
        Self::Delta,
        Self::Lambda,
        Self::Sigma,
        Self::Xi,
        Self::Omega,
    ];

    /// Short family label in the catalog.
    pub fn name(self) -> &'static str {
        match self {
            Self::Nucleon => physbox_common::tr!("N · nucleons"),
            Self::Delta => physbox_common::tr!("Δ · delta"),
            Self::Lambda => physbox_common::tr!("Λ · lambda"),
            Self::Sigma => physbox_common::tr!("Σ · sigma"),
            Self::Xi => physbox_common::tr!("Ξ · xi"),
            Self::Omega => physbox_common::tr!("Ω · omega"),
        }
    }

    /// Strangeness of one family member.
    pub fn strangeness(self) -> i8 {
        match self {
            Self::Nucleon | Self::Delta => 0,
            Self::Lambda | Self::Sigma => -1,
            Self::Xi => -2,
            Self::Omega => -3,
        }
    }

    /// Isospin I for the quantum-number label.
    pub fn isospin(self) -> &'static str {
        match self {
            Self::Nucleon | Self::Xi => "1/2",
            Self::Delta => "3/2",
            Self::Sigma => "1",
            Self::Lambda | Self::Omega => "0",
        }
    }

    /// Multiplet symbol in plain text and LaTeX.
    fn symbols(self) -> (&'static str, &'static str) {
        match self {
            Self::Nucleon => ("N", "N"),
            Self::Delta => ("Δ", r"\Delta"),
            Self::Lambda => ("Λ", r"\Lambda"),
            Self::Sigma => ("Σ", r"\Sigma"),
            Self::Xi => ("Ξ", r"\Xi"),
            Self::Omega => ("Ω", r"\Omega"),
        }
    }

    /// Map the table's family code to the simulation type.
    fn from_key(key: &str) -> Self {
        match key {
            "N" => Self::Nucleon,
            "Delta" => Self::Delta,
            "Lambda" => Self::Lambda,
            "Sigma" => Self::Sigma,
            "Xi" => Self::Xi,
            "Omega" => Self::Omega,
            _ => panic!("Unknown baryon family {key}"),
        }
    }
}

/// One charge component of a catalog multiplet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Baryon(usize);

impl Baryon {
    pub const PROTON: Self = Self(0);
    pub const NEUTRON: Self = Self(1);

    /// Iterate charge states in family/multiplet order.
    pub fn all() -> impl ExactSizeIterator<Item = Self> {
        (0..STATES.len()).map(Self)
    }

    /// Find a charge state by its original PDG label.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::all().find(|baryon| baryon.state().key == key)
    }

    /// Index into channel tables ordered like the catalog.
    pub(super) fn index(self) -> usize {
        self.0
    }

    /// Return particle properties shared by every instance.
    pub fn state(self) -> &'static BaryonState {
        &STATES[self.0]
    }

    /// State label in the scene.
    pub fn name(self) -> &'static str {
        physbox_common::i18n::translate(&self.state().name)
    }

    /// Charge and state notation for a reaction formula.
    pub fn tex(self) -> &'static str {
        &self.state().tex
    }

    /// Three-quark composition determined by charge and strangeness.
    pub fn flavors(self) -> [Flavor; 3] {
        let state = self.state();
        let up = (state.charge + 1) as usize;
        let light = (3 + state.family.strangeness()) as usize;
        std::array::from_fn(|index| {
            if index < up {
                Flavor::Up
            } else if index < light {
                Flavor::Down
            } else {
                Flavor::Strange
            }
        })
    }
}

/// Nominal charge-state parameters from the PDG 2026 summary.
pub struct BaryonState {
    pub key: &'static str,
    pub family: Family,
    /// Resonance designation number. Zero denotes the ground state.
    pub level: u16,
    pub level_name: String,
    pub charge: i8,
    pub mass: f64,
    pub spin: &'static str,
    pub parity: &'static str,
    pub stars: u8,
    pub width: Option<f64>,
    pub lifetime: Option<f64>,
    pub pdg: &'static str,
    name: String,
    tex: String,
}

static STATES: LazyLock<Vec<BaryonState>> = LazyLock::new(|| {
    include_str!("../data/baryons.tsv")
        .lines()
        .skip(1)
        .map(|line| {
            let [
                key,
                family,
                level,
                charge,
                mass,
                spin,
                parity,
                stars,
                width,
                lifetime,
                pdg,
            ] = fields(line);
            let family = Family::from_key(family);
            let level = level.parse().expect("baryon level");
            let charge = charge.parse().expect("baryon charge");
            let (symbol, tex_symbol) = family.symbols();
            let charge_label = match charge {
                -1 => "-",
                0 => "0",
                1 => "+",
                2 => "++",
                _ => panic!("Invalid light-baryon charge {charge}"),
            };
            // Cached catalog data stays canonical; translate names when presenting it.
            let (level_name, name, tex) = match key {
                "p" => ("Ground".into(), "Proton".into(), "p".into()),
                "n" => ("Ground".into(), "Neutron".into(), "n".into()),
                _ if level == 0 => (
                    "Ground".into(),
                    format!("{symbol}{charge_label}"),
                    format!("{tex_symbol}^{{{charge_label}}}"),
                ),
                _ => (
                    format!("{symbol}({level})"),
                    format!("{symbol}({level}){charge_label}"),
                    format!("{tex_symbol}({level})^{{{charge_label}}}"),
                ),
            };
            BaryonState {
                key,
                family,
                level,
                level_name,
                charge,
                mass: mass.parse().expect("baryon mass"),
                spin,
                parity,
                stars: stars.parse().expect("baryon status"),
                width: width.parse().ok(),
                lifetime: lifetime.parse().ok(),
                pdg,
                name,
                tex,
            }
        })
        .collect()
});

/// A meson in decay products or the incoming beam.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meson(usize);

impl Meson {
    /// All supported mesons in catalog order.
    pub fn all() -> impl ExactSizeIterator<Item = Self> {
        (0..MESONS.len()).map(Self)
    }
    /// Stable catalog index for the scene object key.
    pub(super) fn index(self) -> usize {
        self.0
    }
    /// Find a meson by its reaction-table key.
    pub fn from_key(key: &str) -> Option<Self> {
        MESONS.iter().position(|meson| meson.key == key).map(Self)
    }

    /// Meson properties for kinematics and labels.
    pub fn state(self) -> &'static MesonState {
        &MESONS[self.0]
    }

    /// Cloud labels and composition. Neutral mixtures share q and q̄ labels.
    pub fn valence(self) -> ([&'static str; 2], &'static str) {
        match self.state().key {
            "pi+" | "rho+" | "a_0(980)+" => (["u", r"\bar d"], r"u\bar d"),
            "pi-" | "rho-" | "a_0(980)-" => (["d", r"\bar u"], r"d\bar u"),
            "K+" | "K^*(892)+" => (["u", r"\bar s"], r"u\bar s"),
            "K0" | "K^*(892)0" => (["d", r"\bar s"], r"d\bar s"),
            "K-" | "K^*(892)-" => (["s", r"\bar u"], r"s\bar u"),
            "Kbar0" | "Kbar^*(892)0" => (["s", r"\bar d"], r"s\bar d"),
            "pi0" | "rho0" | "a_0(980)0" => (["q", r"\bar q"], r"(u\bar u-d\bar d)/\sqrt{2}"),
            "omega" => (["q", r"\bar q"], r"\approx (u\bar u+d\bar d)/\sqrt{2}"),
            "phi" => (
                ["q", r"\bar q"],
                r"\approx s\bar s+\epsilon(u\bar u+d\bar d)/\sqrt2",
            ),
            "eta" => (["q", r"\bar q"], r"\eta_8\cos\theta_P-\eta_1\sin\theta_P"),
            "eta^'" => (["q", r"\bar q"], r"\eta_8\sin\theta_P+\eta_1\cos\theta_P"),
            "sigma" => (["q", r"\bar q"], r"q\bar q+\pi\pi+\cdots"),
            _ => (["q", r"\bar q"], r"c_u u\bar u+c_d d\bar d+c_s s\bar s"),
        }
    }

    /// For light scalars, minimal qqbar does not specify a fully established composition.
    pub fn is_scalar(self) -> bool {
        self.state().key == "sigma" || self.state().key.starts_with("a_0(980)")
    }
    /// Flavor superposition or a substantially multicomponent structure.
    pub fn is_mixed(self) -> bool {
        self.valence().0[0] == "q" || self.is_scalar() || matches!(self.state().key, "K0" | "Kbar0")
    }

    /// Explain the valence basis limits without classically selecting a flavor.
    pub fn composition_note(self) -> &'static str {
        if self.is_scalar() {
            physbox_common::tr!(
                "The composition of light scalars is not uniquely established. An illustrative minimal quark basis is shown; multiparticle and meson–meson components are possible (PDG)."
            )
        } else if matches!(self.state().key, "eta" | "eta^'") {
            physbox_common::tr!(
                "η and η′ mix octet and singlet basis states. The angle depends on the description; masses and channels alone do not determine unique composition amplitudes."
            )
        } else if self.state().key == "phi" {
            physbox_common::tr!(
                "φ is mostly s–anti-s with a small nonstrange admixture. ε denotes mixing; this visualization does not calculate its exact amplitude."
            )
        } else if self.is_mixed() {
            physbox_common::tr!(
                "The joint flavor-component state is shown, rather than a fixed pair of one flavor. Cloud motion and blurring do not imply random u↔d collapse."
            )
        } else {
            physbox_common::tr!(
                "Minimal valence composition; gluons and the virtual quark sea are not excluded."
            )
        }
    }

    /// Return the charge for all three pion states.
    pub fn pion_charge(self) -> Option<i8> {
        let state = self.state();
        matches!(state.key, "pi+" | "pi0" | "pi-").then_some(state.charge)
    }

    /// Pion and kaon beams model resonance formation.
    pub fn can_launch(self) -> bool {
        matches!(
            self.state().key,
            "pi+" | "pi0" | "pi-" | "K+" | "K0" | "K-" | "Kbar0"
        )
    }
}

/// Nominal meson-packet parameters.
pub struct MesonState {
    pub(super) key: &'static str,
    pub name: &'static str,
    pub tex: &'static str,
    pub mass: f64,
    pub charge: i8,
    pub strangeness: i8,
}

static MESONS: LazyLock<Vec<MesonState>> = LazyLock::new(|| {
    include_str!("../data/mesons.tsv")
        .lines()
        .skip(1)
        .map(|line| {
            let [key, name, tex, mass, charge, strangeness] = fields(line);
            MesonState {
                key,
                name,
                tex,
                mass: mass.parse().expect("meson mass"),
                charge: charge.parse().expect("meson charge"),
                strangeness: strangeness.parse().expect("meson strangeness"),
            }
        })
        .collect()
});

/// Parse a fixed-schema row of the embedded TSV table.
pub(super) fn fields<const N: usize>(line: &str) -> [&str; N] {
    let mut fields = line.split('\t');
    let row = std::array::from_fn(|_| fields.next().expect("missing PDG column"));
    assert!(fields.next().is_none(), "extra PDG column in {line}");
    row
}

#[cfg(test)]
mod localization_tests {
    use super::*;
    use physbox_common::i18n::{Locale, translate_in};

    #[test]
    fn cached_baryon_catalog_retains_language_independent_source_names() {
        assert_eq!(Baryon::PROTON.state().name, "Proton");
        assert_eq!(Baryon::NEUTRON.state().name, "Neutron");
        for baryon in Baryon::all().filter(|b| b.state().level == 0) {
            assert_eq!(baryon.state().level_name, "Ground");
        }
        let source = Baryon::PROTON.state().name.as_str();
        assert_eq!(translate_in(Locale::English, source), "Proton");
        assert_ne!(translate_in(Locale::Russian, source), source);
        assert_eq!(Baryon::PROTON.state().name, "Proton");
    }
}
