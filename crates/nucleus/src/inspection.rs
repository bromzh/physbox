//! Properties of large nuclear particles for cards in nuclear viewports.
//! Quark composition and spin: PDG Quark Model (2025), sections 15.3 and 15.5.

use bevy_math::DVec3;
use physbox_common::inspection::{Relation, Target};

/// Stable pion identifier range separate from nucleon indices.
pub const PION_ID: u64 = 1 << 63;
pub const NUCLEUS_ID: u64 = 1 << 60;

/// Parent of nucleons and virtual pions, with current nuclear composition.
pub fn nucleus(name: String, protons: usize, neutrons: usize) -> Target {
    Target {
        id: NUCLEUS_ID,
        priority: 0,
        shell: None,
        position: DVec3::ZERO,
        radius: 0.0,
        title: physbox_common::tr_format!("{name} nucleus"),
        fields: vec![(
            physbox_common::tr!("Composition"),
            format!("{protons} p + {neutrons} n"),
        )],
        endpoints: None,
        links: vec![],
        note: physbox_common::tr!(
            "Composite nucleons are bound by the residual strong interaction. Virtual pions show active exchanges."
        ),
        parent: None,
        decayed: false,
    }
}

/// Current nucleon type card, including charge changes during virtual exchange.
pub fn nucleon(index: usize, proton: bool, position: DVec3, radius: f64) -> Target {
    Target {
        id: index as u64,
        endpoints: None,
        links: vec![(NUCLEUS_ID, physbox_common::tr!("Parent: nucleus").into())],
        priority: 0,
        shell: None,
        position,
        radius,
        title: physbox_common::tr_format!(
            "{} #{}",
            if proton {
                physbox_common::tr!("Proton")
            } else {
                physbox_common::tr!("Neutron")
            },
            index + 1
        ),
        fields: vec![
            (
                physbox_common::tr!("Class"),
                physbox_common::tr!("Nucleon · baryon").into(),
            ),
            (
                physbox_common::tr!("Charge"),
                if proton { "+1 e" } else { "0" }.into(),
            ),
            (physbox_common::tr!("Spin"), "½ ℏ".into()),
            (
                physbox_common::tr!("Valence quarks"),
                if proton { "uud" } else { "udd" }.into(),
            ),
            (
                physbox_common::tr!("Role"),
                physbox_common::tr!("Constituent of the nucleus").into(),
            ),
        ],
        note: physbox_common::tr!(
            "The type and quark composition refer to the current instant. Charged-pion exchange can turn protons into neutrons and vice versa."
        ),
        parent: Some((NUCLEUS_ID, Relation::Constituent)),
        decayed: false,
    }
}

/// Virtual exchange card. Do not assign a free pion's mass or lifetime to it.
pub fn pion(id: u64, charge: i8, position: DVec3, radius: f64, ends: (usize, usize)) -> Target {
    let (symbol, quarks) = match charge {
        1 => ("π⁺", "u d̄"),
        -1 => ("π⁻", "d ū"),
        _ => ("π⁰", "(u ū − d d̄) / √2"),
    };
    Target {
        id: PION_ID | id,
        endpoints: Some([ends.0 as u64, ends.1 as u64]),
        links: vec![
            (NUCLEUS_ID, physbox_common::tr!("Parent: nucleus").into()),
            (
                ends.0 as u64,
                physbox_common::tr_format!("Source: nucleon #{}", ends.0 + 1),
            ),
            (
                ends.1 as u64,
                physbox_common::tr_format!("Recipient: nucleon #{}", ends.1 + 1),
            ),
        ],
        priority: 0,
        shell: None,
        position,
        radius,
        title: physbox_common::tr_format!("Pion {symbol}"),
        fields: vec![
            (
                physbox_common::tr!("Class"),
                physbox_common::tr!("Virtual meson").into(),
            ),
            (physbox_common::tr!("Charge"), format!("{charge:+} e")),
            (physbox_common::tr!("Spin"), "0".into()),
            (physbox_common::tr!("Valence quarks"), quarks.into()),
            (
                physbox_common::tr!("Exchange"),
                physbox_common::tr_format!("Nucleon #{} → #{}", ends.0 + 1, ends.1 + 1),
            ),
        ],
        note: physbox_common::tr!(
            "Carrier of the residual strong interaction in the effective model. The displayed path illustrates virtual exchange rather than a free pion trajectory."
        ),
        parent: Some((NUCLEUS_ID, Relation::Constituent)),
        decayed: false,
    }
}
