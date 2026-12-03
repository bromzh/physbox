//! Inspect valence quarks and active carriers of the effective hadron model.
use crate::{
    model::{Carriers, Channel, Flavor, Hadron},
    scene,
};
use physbox_common::{
    exposure::Exposure,
    inspection::{Relation, Target},
};

/// Nested object namespace separate from nucleon indices and pions.
pub const FLIGHT_ID: u64 = 1 << 57;
pub const MEDIATOR_ID: u64 = (1 << 58) | 1;
pub const BEAM_ID: u64 = (1 << 58) | 2;
pub const TARGET_ID: u64 = (1 << 58) | 3;
/// A short-lived pair identifier does not overlap carriers of the same exchange.
pub(crate) fn pair_id(generation: u64, index: usize) -> u64 {
    DETAIL_ID | 0x8000 | ((generation & 0xffff_ffff) << 16) | index as u64
}
pub const DETAIL_ID: u64 = 1 << 62;
pub const ROOT_ID: u64 = 1 << 61;
pub const MESON_CHILD_ID: u64 = 1 << 59;
/// Meson carrier labels change when the next virtual packet is born.
pub(crate) fn meson_carrier_id(parent: u64, slot: usize, generation: u64) -> u64 {
    (1 << 60)
        | ((parent.rotate_left(13) ^ generation.wrapping_mul(0x9E3779B97F4A7C15)) & ((1 << 56) - 1))
            << 3
        | slot as u64
}
/// Distinguish prepared objects, including mesons with the same baryon background.
pub(crate) fn scene_key(sim: &Hadron) -> u64 {
    let species = sim.meson.map_or(sim.species().index() as u64, |meson| {
        0x1_0000 + meson.index() as u64
    });
    (u64::from(sim.preparation) << 32) | species
}
/// Stable meson-subsystem id shared by selection and point samples.
pub(crate) fn meson_child_id(parent: u64, index: usize) -> u64 {
    MESON_CHILD_ID
        | (((parent.rotate_left(23).wrapping_mul(0x9E3779B97F4A7C15)) & ((1 << 57) - 1)) << 1)
        | index as u64
}
/// Current carrier only; historical traces do not receive this id.
pub(crate) fn gluon_id(generation: u64, phase: crate::model::Phase, index: usize) -> u64 {
    DETAIL_ID | 0x100 | ((phase as u64) << 9) | ((generation & 0xffff_ffff) << 16) | index as u64
}

/// Shared valence-pair cards, including the unprojected neutral-pion mixture.
pub(crate) fn meson_children(
    meson: crate::baryon::Meson,
    time: f64,
    color: crate::model::ColorCharge,
    exposure: Exposure,
    parent: u64,
) -> Vec<Target> {
    if exposure.weights()[0] < 0.001 {
        return vec![];
    }
    let labels = meson.valence().0;
    scene::meson_motion(time).into_iter().enumerate().map(|(i,m)| {
        let name=if i==0 {physbox_common::tr!("Quark")} else {physbox_common::tr!("Antiquark")};
        let neutral=meson.is_mixed();
        let flavor=if neutral {if i==0 {"q"} else {"q̄"}} else {match labels[i] {"u"=>"u","d"=>"d","s"=>"s",r"\bar u"=>"ū",r"\bar d"=>"d̄",_=>"s̄"}};
        let charge=if neutral {physbox_common::tr!("Depends on the component")} else {match labels[i] {"u"=>"+⅔ e",r"\bar u"=>"−⅔ e","d"|"s"=>"−⅓ e",_=>"+⅓ e"}};
        Target { id:meson_child_id(parent,i),
            priority:1,shell:None,position:m.position,radius:0.18*scene::meson_display_scale(meson,i)*exposure.resolved_width()*scene::mixture_width(meson,time,i),
            title:format!("{name} {flavor}"),fields:vec![(physbox_common::tr!("Class"),physbox_common::tr!("Meson valence component").into()),(physbox_common::tr!("Charge"),charge.into()),(physbox_common::tr!("Spin"),"½ ℏ".into()),(physbox_common::tr!("Color charge"),format!("{}{}",if i==0 {""} else {physbox_common::tr!("anti-")},color.name())),(physbox_common::tr!("Parent composition"),meson.valence().1.into())],
            endpoints: None,
            links:vec![(parent,physbox_common::tr_format!("Parent: {}",meson.state().name))],
            note:if neutral {physbox_common::tr!("The two clouds represent quark and antiquark subsystems of a joint state. Selecting a cloud does not select a flavor or destroy the superposition.")} else {physbox_common::tr!("Valence component of a bound meson. Color and position are taken from the currently displayed state.")},
            parent: Some((parent, Relation::Constituent)), decayed: false}
    }).collect()
}

/// Selected meson's parent card and visible valence subsystems.
fn meson_targets(sim: &Hadron, meson: crate::baryon::Meson, exposure: Exposure) -> Vec<Target> {
    let mut children = meson_children(
        meson,
        sim.time,
        scene::meson_pair_charge(sim.time, 0),
        exposure,
        ROOT_ID,
    );
    let root = Target {
        id: ROOT_ID,
        priority: 0,
        shell: None,
        position: bevy::math::DVec3::ZERO,
        radius: 1.3,
        title: meson.state().name.into(),
        fields: vec![
            (
                physbox_common::tr!("Class"),
                physbox_common::tr!("Meson").into(),
            ),
            (
                physbox_common::tr!("Charge"),
                format!("{:+} e", meson.state().charge),
            ),
            (physbox_common::tr!("Composition"), meson.valence().1.into()),
        ],
        endpoints: None,
        links: children
            .iter()
            .map(|t| (t.id, physbox_common::tr_format!("Composition: {}", t.title)))
            .collect(),
        note: physbox_common::tr!(
            "A bound quark–antiquark system. The component cards describe the same state."
        ),
        parent: None,
        decayed: false,
    };
    for carrier in scene::meson_carriers(sim.time, exposure, ROOT_ID) {
        let mut target = simple_target(
            carrier.id,
            carrier.title,
            carrier.motion.position,
            carrier.class,
        );
        target.radius = 3.0 * carrier.sigma;
        target.links = vec![(
            ROOT_ID,
            physbox_common::tr_format!("Parent: {}", meson.state().name),
        )];
        target.parent = Some((ROOT_ID, Relation::Constituent));
        children.push(target);
    }
    children.push(root);
    children
}

/// Build local cards from the same instantaneous slice and calibration as rendering.
/// Exposure history and random flux points are not separate active gluons.
fn base_targets(sim: &Hadron, exposure: Exposure) -> Vec<Target> {
    if let Some(meson) = sim.meson.filter(|_| sim.meson_decay.is_none()) {
        return meson_targets(sim, meson, exposure);
    }
    if !sim.shows_baryon() {
        return Vec::new();
    }
    let root = Target {
        id: ROOT_ID,
        priority: 0,
        shell: None,
        position: bevy::math::DVec3::ZERO,
        radius: 1.55,
        title: sim.species().name().into(),
        fields: vec![
            (
                physbox_common::tr!("Class"),
                physbox_common::tr!("Baryon").into(),
            ),
            (
                physbox_common::tr!("Charge"),
                format!("{:+} e", sim.species().state().charge),
            ),
            (
                physbox_common::tr!("Composition"),
                sim.quarks.iter().map(|q| q.flavor.symbol()).collect(),
            ),
        ],
        endpoints: None,
        links: (0..3)
            .map(|i| {
                (
                    DETAIL_ID | i,
                    physbox_common::tr_format!(
                        "Constituent: quark {} #{}",
                        sim.quarks[i as usize].flavor.symbol(),
                        i + 1
                    ),
                )
            })
            .collect(),
        note: physbox_common::tr!("A bound three-quark system with a gluon field and virtual sea."),
        parent: None,
        decayed: false,
    };
    if exposure.weights()[0] < 0.001 {
        return vec![root];
    }
    let motion = sim.strong_motion();
    let scale = scene::detail_scale(&motion);
    let mut targets: Vec<_> = sim.quarks.iter().enumerate().map(|(index,q)| {
        let (name,charge) = match q.flavor {
            Flavor::Up => (physbox_common::tr!("Up quark u"), "+⅔ e"),
            Flavor::Down => (physbox_common::tr!("Down quark d"), "−⅓ e"),
            Flavor::Strange => (physbox_common::tr!("Strange quark s"), "−⅓ e"),
        };
        Target {
            id: DETAIL_ID | index as u64,
            priority: 1,
            endpoints: None,
            links: vec![(ROOT_ID,physbox_common::tr_format!("Parent: {}",sim.species().name()))],
            shell: None,
            position: motion.quarks[index].position * scale,
            radius: 0.16 * scale * q.flavor.display_scale() * exposure.resolved_width(),
            title: physbox_common::tr_format!("{name} · #{}", index+1),
            fields: vec![(physbox_common::tr!("Class"), physbox_common::tr!("Valence quark").into()), (physbox_common::tr!("Charge"),charge.into()), (physbox_common::tr!("Spin"),"½ ℏ".into()), (physbox_common::tr!("Color charge"),q.color.name().into())],
            note: physbox_common::tr!("The current color labels the effective exchange model. The cloud shows the quark position distribution inside the hadron; free quarks are not modeled here."),
            parent: Some((ROOT_ID, Relation::Constituent)),
            decayed: false,
        }
    }).collect();
    if exposure.jets() < 0.001 {
        targets.push(root);
        return targets;
    }
    if let Some(event) = sim.interaction(&motion) {
        let flights = match event.carriers {
            Carriers::One(flight) => vec![flight],
            Carriers::Two(flights) => flights.to_vec(),
            Carriers::Pair(pair) => {
                let generation: u64 = Channel::ALL.into_iter().map(|c| sim.completed(c)).sum();
                for (i, motion) in [pair.quark, pair.antiquark].into_iter().enumerate() {
                    targets.push(Target {
                        id: pair_id(generation, i),
                        priority: 2,
                        shell: None,
                        position: motion.position * scale,
                        radius: 0.095 * scale * exposure.resolved_width(),
                        title: physbox_common::tr_format!(
                            "Virtual {} {}",
                            if i == 0 {
                                physbox_common::tr!("quark")
                            } else {
                                physbox_common::tr!("antiquark")
                            },
                            pair.flavor.symbol()
                        ),
                        fields: vec![
                            (
                                physbox_common::tr!("Class"),
                                physbox_common::tr!("Sea pair q–q̄").into(),
                            ),
                            (
                                physbox_common::tr!("Color charge"),
                                format!(
                                    "{}{}",
                                    if i == 0 {
                                        ""
                                    } else {
                                        physbox_common::tr!("anti-")
                                    },
                                    if i == 0 {
                                        pair.flow.color.name()
                                    } else {
                                        pair.flow.anticolor.name()
                                    }
                                ),
                            ),
                        ],
                        endpoints: None,
                        links: vec![(ROOT_ID, physbox_common::tr!("Parent: hadron").into())],
                        note: physbox_common::tr!(
                            "A short-lived virtual pair in the effective color-exchange model."
                        ),
                        parent: Some((ROOT_ID, Relation::Constituent)),
                        decayed: false,
                    });
                }
                Vec::new()
            }
        };
        let generation: u64 = Channel::ALL.into_iter().map(|c| sim.completed(c)).sum();
        for (index, flight) in flights.iter().enumerate() {
            targets.push(Target {
                id: gluon_id(generation,event.phase,index),
                priority: 2,
                endpoints: None,
                links: vec![(ROOT_ID,physbox_common::tr_format!("Parent: {}",sim.species().name()))],
                shell: None,
                position: flight.motion.position * scale,
                radius: 0.074 * scale * exposure.resolved_width(),
                title: physbox_common::tr_format!("Gluon #{}",index+1),
                fields: vec![(physbox_common::tr!("Class"),physbox_common::tr!("Active carrier").into()),(physbox_common::tr!("Charge"),"0".into()),(physbox_common::tr!("Spin"),"1 ℏ".into()),(physbox_common::tr!("Color state"),flight.flow.state_tex()),(physbox_common::tr!("SU(3) basis"),flight.flow.basis_tex()),(physbox_common::tr!("Process"),event.phase.description().into())],
                note: physbox_common::tr!("Current virtual carrier in the effective model. The formula specifies the color state; RGB is only a label. Source and target are the exchange quarks; selection clears after absorption."),
                parent: Some((ROOT_ID, Relation::Constituent)),
                decayed: false,
            });
            let item = targets.last_mut().unwrap();
            item.endpoints = Some([
                DETAIL_ID | flight.source as u64,
                DETAIL_ID | flight.target as u64,
            ]);
            item.links.push((
                DETAIL_ID | flight.source as u64,
                physbox_common::tr_format!(
                    "Source: quark {} #{}",
                    sim.quarks[flight.source].flavor.symbol(),
                    flight.source + 1
                ),
            ));
            item.links.push((
                DETAIL_ID | flight.target as u64,
                physbox_common::tr_format!(
                    "Target: quark {} #{}",
                    sim.quarks[flight.target].flavor.symbol(),
                    flight.target + 1
                ),
            ));
            if let Some(g) = flight.flow.diagonal {
                let source = sim.quarks[flight.source].color;
                let target = sim.quarks[flight.target].color;
                let factor = g.coupling(source) * g.coupling(target);
                item.fields.push((
                    physbox_common::tr!("Color change"),
                    physbox_common::tr!("None · diagonal component").into(),
                ));
                item.fields.push((
                    physbox_common::tr!("Color factor"),
                    format!(
                        r"\mathrm{{T}}^{{{}}}_{{{}{}}}\mathrm{{T}}^{{{}}}_{{{}{}}}={factor:+.6}",
                        g.number(),
                        source.symbol(),
                        source.symbol(),
                        g.number(),
                        target.symbol(),
                        target.symbol()
                    ),
                ));
                let sum: f64 = crate::gluon::Gluon::CARTAN
                    .into_iter()
                    .map(|a| a.coupling(source) * a.coupling(target))
                    .sum();
                item.fields.push((
                    physbox_common::tr!("Diagonal sum"),
                    format!(r"\sum_{{a=3,8}} T^a_{{cc}}T^a_{{dd}}={sum:+.6}"),
                ));
            }
        }
    }
    targets.push(root);
    targets
}

/// All active objects share cloud positions; the list includes products until departure.
pub(crate) fn targets(sim: &Hadron, exposure: Exposure) -> Vec<Target> {
    let mut list = base_targets(sim, exposure);
    if !list.iter().any(|t| t.id == ROOT_ID) {
        list.push(Target {
            id: ROOT_ID,
            priority: 0,
            shell: None,
            position: bevy::math::DVec3::ZERO,
            radius: 0.0,
            title: sim.meson.map_or_else(
                || sim.species().name().to_owned(),
                |m| m.state().name.to_owned(),
            ),
            fields: vec![(
                physbox_common::tr!("State"),
                physbox_common::tr!("Primary particle has decayed").into(),
            )],
            endpoints: None,
            links: vec![],
            note: physbox_common::tr!(
                "The primary experimental object; products are listed below."
            ),
            parent: None,
            decayed: true,
        });
    }
    for flight in &sim.outgoing {
        let sampled = flight.sample(sim.time);
        let (position, status, radius) = sampled.map_or(
            (
                flight.birth_position(),
                if sim.time < flight.start_time() {
                    physbox_common::tr!("Before release")
                } else {
                    physbox_common::tr!("Outside the observation region")
                },
                0.0,
            ),
            |(m, _)| (m.position, physbox_common::tr!("In flight"), 0.14),
        );
        list.push(product_target(
            flight.id(),
            flight.parent,
            flight.product,
            position,
            status,
            radius,
        ));
        if let (crate::decay::ProductKind::Meson(m), Some((motion, _))) =
            (flight.product.kind, sampled)
        {
            let time = scene::product_meson_time(sim.time, flight.start_time(), flight.id());
            let mut children = meson_children(
                m,
                time,
                scene::meson_pair_charge(time, flight.bank as u32),
                exposure,
                flight.id(),
            );
            for t in &mut children {
                t.position = motion.position + scene::PRODUCT_MESON_SCALE * t.position;
                t.radius *= scene::PRODUCT_MESON_SCALE;
            }
            list.extend(children);
        }
    }
    for past in &sim.past_particles {
        list.push(product_target(
            past.id,
            past.parent,
            past.product,
            past.position,
            past.status,
            0.0,
        ));
        if let Some(t) = list.last_mut() {
            t.decayed = past.status == physbox_common::tr!("Decayed");
        }
    }
    // The beam and nonbaryonic target are visible before the virtual weak vertex.
    if let Some(c) = &sim.collision {
        let age = sim.time - c.start;
        if age < crate::weak::IMPACT {
            list.push(simple_target(
                BEAM_ID,
                c.reaction.incoming[1].name(),
                scene::incoming(age, crate::weak::IMPACT).position,
                physbox_common::tr!("Incoming particle"),
            ));
            if c.reaction.incoming[0].baryon().is_none() {
                list.push(simple_target(
                    TARGET_ID,
                    c.reaction.incoming[0].name(),
                    bevy::math::DVec3::ZERO,
                    physbox_common::tr!("Target"),
                ));
            }
        }
    }
    if let Some(crate::reaction::Event::Formation { channel, start }) = &sim.event
        && sim.time < start + crate::reaction::BEAM_TRAVEL
    {
        list.push(simple_target(
            BEAM_ID,
            channel.beam.name(),
            scene::incoming(sim.time - start, crate::reaction::BEAM_TRAVEL).position,
            physbox_common::tr!("Incoming particle"),
        ));
    }
    let mediator = sim
        .decay
        .as_ref()
        .map(|d| &d.mediator)
        .or_else(|| sim.collision.as_ref().map(|c| &c.mediator));
    if let Some(m) = mediator
        && let Some(motion) = m.sample(sim.time)
    {
        list.push(Target {
            id: MEDIATOR_ID,
            priority: 3,
            shell: None,
            position: motion.position,
            radius: 0.1,
            title: m.kind.name().into(),
            fields: vec![(
                physbox_common::tr!("Class"),
                physbox_common::tr!("Virtual weak boson").into(),
            )],
            endpoints: None,
            links: vec![(ROOT_ID, physbox_common::tr!("Primary particle").into())],
            note: physbox_common::tr!("Virtual intermediate carrier, not a free on-shell boson."),
            parent: Some((ROOT_ID, Relation::Product)),
            decayed: false,
        });
    }
    for vertex in &sim.weak_vertices {
        if let Some(motion) = vertex.flight.sample(sim.time) {
            let mut links = vec![(
                vertex.parent,
                physbox_common::tr!("Source of the weak vertex").into(),
            )];
            links.extend(
                sim.outgoing
                    .iter()
                    .filter(|f| f.parent == vertex.parent && f.birth_time() >= vertex.born)
                    .map(|f| {
                        (
                            f.id(),
                            physbox_common::tr_format!("Product: {}", f.product.kind.name()),
                        )
                    }),
            );
            list.push(Target {id:vertex.id,priority:3,shell:None,position:motion.position,radius:0.1,
                title:vertex.flight.kind.name().into(),fields:vec![(physbox_common::tr!("Class"),physbox_common::tr!("Virtual weak carrier").into()),(physbox_common::tr!("Decay"),vertex.record.equation()),(physbox_common::tr!("Initial particle"),vertex.record.parent.name().into())],endpoints:None,links,
                note:physbox_common::tr!("Charged weak-current schematic, not a free W. Flight time is illustrative; the final-state kinematics do not include a real W mass. For nonleptonic decays this illustrates an effective vertex, not a full amplitude diagram."),
                parent: Some((vertex.parent, Relation::Product)), decayed: false});
        }
    }
    let links: Vec<_> = list
        .iter()
        .filter(|t| t.id != ROOT_ID)
        .map(|t| (t.id, physbox_common::tr_format!("Particle: {}", t.title)))
        .collect();
    if let Some(root) = list.iter_mut().find(|t| t.id == ROOT_ID) {
        if sim
            .decay
            .as_ref()
            .is_some_and(|d| d.channel == crate::decay::DecayChannel::Bound)
        {
            root.title = crate::decay::ProductKind::Hydrogen.name().into();
            root.fields.push((
                physbox_common::tr!("Decay product"),
                physbox_common::tr!("Bound hydrogen atom H(1s)").into(),
            ));
        }
        if let Some(tau) = sim.clock.mean(sim) {
            root.fields
                .push((physbox_common::tr!("Lifetime"), crate::clock::duration(tau)));
        }
        let kind = if sim
            .decay
            .as_ref()
            .is_some_and(|d| d.channel == crate::decay::DecayChannel::Bound)
        {
            crate::decay::ProductKind::Hydrogen
        } else {
            sim.meson.map_or(
                crate::decay::ProductKind::Baryon(sim.species()),
                crate::decay::ProductKind::Meson,
            )
        };
        composition_fields(root, kind);
        decay_fields(root, kind);
        root.links = links;
    }
    // The incoming particle is selectable before the collision vertex too.
    if let Some(beam) = list.iter_mut().find(|t| t.id == BEAM_ID) {
        let kind = sim
            .collision
            .as_ref()
            .map(|c| c.reaction.incoming[1])
            .or(match &sim.event {
                Some(crate::reaction::Event::Formation { channel, .. }) => Some(channel.beam),
                _ => None,
            });
        if let Some(kind) = kind {
            composition_fields(beam, kind);
            decay_fields(beam, kind);
        }
    }
    if let Some(target) = list.iter_mut().find(|t| t.id == TARGET_ID)
        && let Some(collision) = &sim.collision
    {
        composition_fields(target, collision.reaction.incoming[0]);
        decay_fields(target, collision.reaction.incoming[0]);
    }
    list
}

/// Use one composition in the main card, flying product and archive.
fn composition_fields(target: &mut Target, kind: crate::decay::ProductKind) {
    use crate::decay::ProductKind;
    let composition = if let Some(b) = kind.baryon() {
        Some(b.flavors().iter().map(|f| f.symbol()).collect::<String>())
    } else {
        match kind {
            ProductKind::Meson(m) => Some(m.valence().1.into()),
            ProductKind::Hydrogen => Some(r"p+e^-\qquad p=uud".into()),
            _ => None,
        }
    };
    if let Some(value) = composition {
        if let Some((_, text)) = target
            .fields
            .iter_mut()
            .find(|(key, _)| *key == physbox_common::tr!("Composition"))
        {
            *text = value;
        } else {
            target
                .fields
                .push((physbox_common::tr!("Composition"), value));
        }
    }
    if let ProductKind::Meson(m) = kind {
        target.fields.push((
            physbox_common::tr!("About composition"),
            m.composition_note().into(),
        ));
        if matches!(m.state().key, "eta" | "eta^'") {
            target.fields.push((
                physbox_common::tr!("Octet basis"),
                r"\eta_8=(u\bar u+d\bar d-2s\bar s)/\sqrt6".into(),
            ));
            target.fields.push((
                physbox_common::tr!("Singlet basis"),
                r"\eta_1=(u\bar u+d\bar d+s\bar s)/\sqrt3".into(),
            ));
        }
        if crate::kaon::KaonFlavor::of(m).is_some() {
            target.fields.push((
                physbox_common::tr!("Flavor evolution"),
                r"a(t)d\bar s+b(t)s\bar d".into(),
            ));
        }
    }
}

/// Describe every supported channel, not only the selected auto decay branch.
/// Confinement subsystems and virtual carriers are not passed here.
fn decay_fields(target: &mut Target, kind: crate::decay::ProductKind) {
    let modes = crate::branching::branches(kind);
    if modes.is_empty() {
        target.fields.push((
            physbox_common::tr!("Decays"),
            if crate::clock::lifetime(kind, false).is_some() {
                physbox_common::tr!(
                    "Unstable particle; no supported channels are currently cataloged."
                )
            } else {
                physbox_common::tr!("Stable particle in this model.")
            }
            .into(),
        ));
        return;
    }
    target.fields.push((
        physbox_common::tr!("Decay channels"),
        physbox_common::tr_format!("{} · all supported branches", modes.len()),
    ));
    if let crate::decay::ProductKind::Meson(m) = kind
        && m.is_scalar()
    {
        target.fields.push((physbox_common::tr!("Scalar model"),physbox_common::tr!("Fixed nominal mass. Strong weights estimate the dominant open sector; they are not measured absolute fractions. The rare γγ channel with unknown fraction is available explicitly.").into()));
        if m.state().key.starts_with("a_0(980)") {
            target.fields.push((physbox_common::tr!("Thresholds"),physbox_common::tr!("At the selected 980 MeV, KK and η′π are closed. Observing them on the mass tail requires a spectral-function model.").into()));
        }
    }
    for mode in modes {
        let equation = match mode.mode {
            crate::branching::Mode::Meson(m) => m.equation(),
            _ => mode.mode.record(kind).equation(),
        };
        target
            .fields
            .push((physbox_common::tr!("Decay channel"), equation));
        let detail = if mode.quality.starts_with("theory") {
            physbox_common::tr!(" · theoretical estimate")
        } else if mode.quality.starts_with("range") {
            physbox_common::tr!(" · PDG range midpoint")
        } else if mode.quality.starts_with("nominal") {
            physbox_common::tr!(" · nominal estimate")
        } else if mode.quality.starts_with("Eγ") {
            physbox_common::tr!(" · Eγ = 14.1–782 keV")
        } else {
            ""
        };
        target.fields.push((
            physbox_common::tr!("Branching fraction"),
            format!("{}{detail}", mode.fraction_label()),
        ));
    }
    target.fields.push((physbox_common::tr!("About fractions"),physbox_common::tr!("≈ denotes an estimate; an unknown fraction does not mean a forbidden channel. The model catalog is shown; other physical branches may exist.").into()));
}
/// Shared card for an individual beam cloud or meson carrier.
fn simple_target(id: u64, title: &str, position: bevy::math::DVec3, class: &str) -> Target {
    Target {
        id,
        priority: 2,
        shell: None,
        position,
        radius: 0.14,
        title: title.into(),
        fields: vec![(physbox_common::tr!("Class"), class.into())],
        endpoints: None,
        links: vec![(ROOT_ID, physbox_common::tr!("Primary particle").into())],
        note: physbox_common::tr!("Position matches the current cloud in the scene."),
        parent: None,
        decayed: false,
    }
}
/// Live and archived products share properties; archived objects are not hit-tested.
fn product_target(
    id: u64,
    parent: u64,
    product: crate::decay::Product,
    position: bevy::math::DVec3,
    status: &str,
    radius: f64,
) -> Target {
    let mut t = simple_target(
        id,
        product.kind.name(),
        position,
        physbox_common::tr!("Decay / interaction product"),
    );
    t.radius = radius;
    t.parent = Some((parent, Relation::Product));
    t.fields.extend([
        (physbox_common::tr!("State"), status.into()),
        (
            physbox_common::tr!("Mass"),
            physbox_common::tr_format!("{:.6} MeV/c²", product.kind.mass()),
        ),
        (
            physbox_common::tr!("Kinetic energy"),
            physbox_common::tr_format!("{:.5} MeV", product.kinetic_mev()),
        ),
    ]);
    t.links = vec![(
        parent,
        if parent == ROOT_ID {
            physbox_common::tr!("Primary experimental object")
        } else {
            physbox_common::tr!("Parent particle")
        }
        .into(),
    )];
    composition_fields(&mut t, product.kind);
    decay_fields(&mut t, product.kind);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weak_meson_and_secondary_lepton_vertices_are_moving_and_selectable() {
        use crate::{baryon::Meson, decay::ProductKind, meson_decay::MesonMode, weak::Mediator};
        for (key, expected) in [
            ("pi+", Mediator::WPlus),
            ("pi-", Mediator::WMinus),
            ("K+", Mediator::WPlus),
            ("K-", Mediator::WMinus),
        ] {
            let mut sim = Hadron::default();
            let m = Meson::from_key(key).unwrap();
            sim.prepare_meson(m);
            sim.decay_meson(&MesonMode::for_meson(m)[0]);
            assert_eq!(sim.weak_vertices.len(), 1);
            let v = &sim.weak_vertices[0];
            assert_eq!(v.flight.kind, expected);
            assert!(
                (v.flight.sample(sim.time + 0.2).unwrap().position
                    - v.flight.sample(sim.time).unwrap().position)
                    .length()
                    > 0.01
            );
            assert!(
                targets(&sim, Exposure::default())
                    .iter()
                    .any(|t| t.id == v.id)
            );
        }
        let mut sim = Hadron::default();
        sim.add_lepton(ProductKind::Muon);
        sim.tick(0.3);
        let id = sim.outgoing[0].id();
        sim.decay_lepton(id);
        let v = sim.weak_vertices.last().unwrap();
        assert_eq!(v.parent, id);
        assert!(v.flight.sample(sim.time).unwrap().position.length() > 0.01);
        let list = targets(&sim, Exposure::default());
        let card = list.iter().find(|t| t.id == v.id).unwrap();
        assert!(card.links.iter().any(|(parent, _)| *parent == id));
        assert!(list.iter().any(|t| t.id == id));
    }

    #[test]
    fn electromagnetic_and_strong_decays_do_not_create_weak_bosons() {
        use crate::{
            baryon::{Baryon, Meson},
            meson_decay::MesonMode,
            reaction::DecayMode,
        };
        let mut sim = Hadron::default();
        let pi = Meson::from_key("pi0").unwrap();
        sim.prepare_meson(pi);
        sim.decay_meson(&MesonMode::for_meson(pi)[0]);
        assert!(sim.weak_vertices.is_empty());
        let delta = Baryon::from_key("Delta(1232)++").unwrap();
        sim.prepare(delta);
        sim.force_decay_baryon(&DecayMode::for_baryon(delta)[0]);
        assert!(sim.weak_vertices.is_empty());
    }

    #[test]
    fn composites_have_composition_in_flight_archive_and_primary_cards() {
        use crate::decay::ProductKind;
        let mut sim = Hadron::default();
        for key in [
            "p",
            "n",
            "Lambda0",
            "pi0",
            "eta",
            "eta^'",
            "sigma",
            "a_0(980)+",
        ] {
            let kind = ProductKind::from_key(key).unwrap();
            let mut target = simple_target(99, "test", bevy::math::DVec3::ZERO, "test");
            composition_fields(&mut target, kind);
            assert!(
                target
                    .fields
                    .iter()
                    .any(|(key, value)| *key == "Composition" && !value.is_empty()),
                "{key}"
            );
        }
        sim.add_lepton(ProductKind::Tau);
        sim.decay_choices.set(ProductKind::Tau, Some(2));
        sim.decay_lepton(sim.outgoing[0].id());
        let pion = sim
            .outgoing
            .iter()
            .find(|f| matches!(f.product.kind, ProductKind::Meson(_)))
            .unwrap();
        let parent = pion.id();
        let list = targets(&sim, Exposure::default());
        assert!(
            list.iter()
                .find(|t| t.id == parent)
                .unwrap()
                .fields
                .iter()
                .any(|(k, _)| *k == "Composition")
        );
        assert!(list.iter().any(|t| t.id == meson_child_id(parent, 0)));
    }

    #[test]
    fn all_meson_composition_formulas_render_as_latex() {
        for m in crate::baryon::Meson::all() {
            let mut target = simple_target(99, "test", bevy::math::DVec3::ZERO, "test");
            composition_fields(&mut target, crate::decay::ProductKind::Meson(m));
            for (_, value) in target.fields {
                if let Some(tex) = physbox_common::latex::formula(&value) {
                    assert!(
                        physbox_common::latex::rasterize(&tex, 14.0).is_ok(),
                        "{}: {tex}",
                        m.state().key
                    );
                }
            }
        }
    }

    #[test]
    fn decay_cards_follow_species_and_keep_channels_for_archived_products() {
        use crate::{baryon::Baryon, branching, decay::ProductKind};
        let mut sim = Hadron::default();
        for key in ["n", "Delta(1232)+", "N(1440)+", "K0", "pi+"] {
            let kind = ProductKind::from_key(key).unwrap();
            if let Some(b) = kind.baryon() {
                sim.prepare(b);
            } else if let ProductKind::Meson(m) = kind {
                sim.prepare_meson(m);
            }
            let list = targets(&sim, Exposure::default());
            let root = list.iter().find(|t| t.id == ROOT_ID).unwrap();
            assert_eq!(
                root.fields
                    .iter()
                    .filter(|(label, _)| *label == "Decay channel")
                    .count(),
                branching::branches(kind).len(),
                "{key}"
            );
            if key == "N(1440)+" {
                assert!(
                    root.fields
                        .iter()
                        .any(|(_, value)| value == "unknown branching fraction")
                );
            }
        }
        sim.prepare(Baryon::PROTON);
        sim.add_lepton(ProductKind::Tau);
        let id = sim.outgoing[0].id();
        sim.decay_lepton(id);
        let list = targets(&sim, Exposure::default());
        let past = list.iter().find(|t| t.id == id).unwrap();
        assert_eq!(
            past.fields
                .iter()
                .filter(|(key, _)| *key == "Decay channel")
                .count(),
            8
        );
        let root = list.iter().find(|t| t.id == ROOT_ID).unwrap();
        assert!(
            root.fields
                .iter()
                .any(|(_, value)| value == "Stable particle in this model.")
        );
        let mut missing = simple_target(99, "sigma", bevy::math::DVec3::ZERO, "Meson");
        decay_fields(&mut missing, ProductKind::from_key("sigma").unwrap());
        assert!(
            missing
                .fields
                .iter()
                .any(|(key, _)| *key == "Decay channels")
        );
    }

    #[test]
    fn selected_pion_card_renders_both_decay_formulas_and_fractions() {
        use physbox_common::{
            inspection::{Inspection, Scene},
            viewport::View,
        };
        let ctx = bevy_egui::egui::Context::default();
        let mut sim = Hadron::default();
        let kind = crate::decay::ProductKind::from_key("pi+").unwrap();
        let crate::decay::ProductKind::Meson(meson) = kind else {
            panic!()
        };
        sim.prepare_meson(meson);
        let list = targets(&sim, Exposure::default());
        let mut inspection = Inspection::default();
        inspection.select(ROOT_ID, &list);
        let rect = bevy_egui::egui::Rect::from_min_size(
            bevy_egui::egui::Pos2::ZERO,
            bevy_egui::egui::vec2(1000.0, 1000.0),
        );
        let view = View {
            origin: bevy::math::DVec3::ZERO,
            center: rect.center(),
            scale: 10.0,
            yaw: 0.0,
            pitch: 0.0,
            extent: 4.0,
        };
        let mut draw = || {
            let mut output = ctx.run_ui(
                bevy_egui::egui::RawInput {
                    screen_rect: Some(rect),
                    ..Default::default()
                },
                |ui| {
                    inspection.paint(
                        ui,
                        &Scene {
                            view: &view,
                            viewport: rect,
                            playing: false,
                            key: 1,
                            targets: &list,
                            blocked: &[],
                        },
                    );
                },
            );
            output.textures_delta.clear();
            output
        };
        draw();
        let output = draw();
        for branch in crate::branching::branches(kind) {
            let equation = branch.mode.record(kind).equation();
            let texture = physbox_common::latex::texture(&ctx, &equation, 22.0).unwrap();
            assert!(output.shapes.iter().any(|s|matches!(&s.shape,bevy_egui::egui::Shape::Rect(r) if r.brush.as_ref().is_some_and(|b|b.fill_texture_id==texture.id))));
            assert!(output.shapes.iter().any(|s|matches!(&s.shape,bevy_egui::egui::Shape::Text(t) if t.galley.text()==branch.fraction_label())));
        }
    }
    #[test]
    fn current_gluon_cards_link_actual_endpoints_and_render_color_states() {
        let mut sim = Hadron::default();
        sim.channel = Some(Channel::Direct);
        let mut diagonal_seen = [false; 2];
        for _ in 0..16000 {
            sim.tick(1.0 / 120.0);
            let motion = sim.strong_motion();
            if let Some(event) = sim.interaction(&motion)
                && let Carriers::One(f) = event.carriers
            {
                let list = targets(&sim, Exposure(0.0));
                let card = list.iter().find(|t| t.priority == 2).unwrap();
                assert_eq!(
                    card.endpoints,
                    Some([DETAIL_ID | f.source as u64, DETAIL_ID | f.target as u64])
                );
                assert!(
                    card.links
                        .iter()
                        .any(|(id, _)| *id == DETAIL_ID | f.source as u64)
                );
                assert!(
                    card.links
                        .iter()
                        .any(|(id, _)| *id == DETAIL_ID | f.target as u64)
                );
                if let Some(g) = f.flow.diagonal {
                    let slot = usize::from(g.number() == 8);
                    assert!(
                        g.coupling(sim.quarks[f.source].color) != 0.0
                            && g.coupling(sim.quarks[f.target].color) != 0.0
                    );
                    if !diagonal_seen[slot] {
                        for (_, value) in &card.fields {
                            if let Some(tex) = physbox_common::latex::formula(value) {
                                assert!(
                                    physbox_common::latex::rasterize(&tex, 14.0).is_ok(),
                                    "{tex}"
                                );
                            }
                        }
                    }
                    diagonal_seen[slot] = true;
                }
            }
            if diagonal_seen == [true, true] {
                break;
            }
        }
        assert_eq!(diagonal_seen, [true, true]);
    }
    #[test]
    fn meson_hierarchy_preserves_neutral_superposition_and_current_geometry() {
        let mut sim = Hadron::default();
        let meson = crate::baryon::Meson::from_key("pi0").unwrap();
        sim.prepare_meson(meson);
        let list = targets(&sim, Exposure(0.0));
        let root = list.iter().find(|t| t.id == ROOT_ID).unwrap();
        assert_eq!(root.links.len(), 2);
        for child in list.iter().filter(|t| t.id != ROOT_ID) {
            assert_eq!(child.links[0].0, ROOT_ID);
            assert!(
                child
                    .fields
                    .iter()
                    .any(|(k, v)| *k == "Charge" && v == "Depends on the component")
            );
            assert!(root.links.iter().any(|(id, _)| *id == child.id));
        }
        let (time, seed, parent) = (0.52, 17, 1 << 63 | 91);
        let children = crate::embedded::pion_targets(1, seed, time, Exposure(0.0), parent);
        let motion = scene::meson_motion(crate::embedded::pion_time(time, seed));
        for (i, child) in children.iter().enumerate() {
            assert_eq!(child.position, motion[i].position);
            assert_eq!(child.links[0].0, parent);
        }
        assert_ne!(children[0].id, children[1].id);
        assert!(crate::embedded::pion_targets(1, seed, time, Exposure(1.0), parent).is_empty());
    }
    #[test]
    fn targets_match_live_geometry_and_only_current_gluons() {
        let mut sim = Hadron::default();
        assert_eq!(targets(&sim, Exposure(0.0)).len(), 4);
        let mut seen = [false; 4];
        for channel in Channel::ALL {
            sim.channel = Some(channel);
            for _ in 0..900 {
                sim.tick(1.0 / 120.0);
                let motion = sim.strong_motion();
                let current = sim.interaction(&motion);
                let count = match current.map(|e| e.carriers) {
                    None => {
                        seen[0] = true;
                        0
                    }
                    Some(Carriers::One(_)) => {
                        seen[1] = true;
                        1
                    }
                    Some(Carriers::Two(_)) => {
                        seen[2] = true;
                        2
                    }
                    Some(Carriers::Pair(_)) => {
                        seen[3] = true;
                        2
                    }
                };
                let list = targets(&sim, Exposure(0.5));
                assert_eq!(list.len(), 4 + count);
                let scale = scene::detail_scale(&motion);
                for (i, t) in list.iter().take(3).enumerate() {
                    assert_eq!(t.position, motion.quarks[i].position * scale);
                    assert_eq!(t.priority, 1);
                    assert!(
                        t.fields
                            .iter()
                            .any(|(k, v)| *k == "Color charge" && v == sim.quarks[i].color.name())
                    );
                }
                for (i, t) in list.iter().enumerate() {
                    assert!(list[..i].iter().all(|other| other.id != t.id));
                }
                if let Some(e) = current {
                    let flights = match e.carriers {
                        Carriers::One(f) => vec![f],
                        Carriers::Two(f) => f.to_vec(),
                        Carriers::Pair(_) => vec![],
                    };
                    for (t, f) in list.iter().skip(3).zip(flights) {
                        assert_eq!(t.position, f.motion.position * scale);
                    }
                }
            }
        }
        assert!(seen.into_iter().all(|yes| yes));
        assert_eq!(targets(&sim, Exposure(1.0)).len(), 1);
        sim.prepare_meson(crate::baryon::Meson::from_key("pi+").unwrap());
        assert_eq!(targets(&sim, Exposure(0.0)).len(), 3);
    }
    #[test]
    fn products_and_their_parents_remain_selectable_after_leaving_the_scene() {
        use crate::{baryon::Baryon, decay::ProductKind, reaction::DecayMode};
        let mut sim = Hadron::default();
        let omega = Baryon::from_key("Omega-").unwrap();
        sim.prepare(omega);
        sim.force_decay_baryon(&DecayMode::for_baryon(omega)[0]);
        let first = targets(&sim, Exposure::default());
        for f in &sim.outgoing {
            assert!(first.iter().any(|t| t.id == f.id()));
        }
        for _ in 0..150 {
            sim.tick(0.1);
        }
        let list = targets(&sim, Exposure::default());
        assert!(!sim.past_particles.is_empty());
        assert!(
            sim.past_particles
                .iter()
                .any(|p| matches!(p.product.kind, ProductKind::Muon))
        );
        let mut selection = physbox_common::inspection::Inspection::default();
        for past in &sim.past_particles {
            let card = list.iter().find(|t| t.id == past.id).unwrap();
            assert_eq!(card.radius, 0.0);
            assert!(list.iter().any(|t| t.id == past.parent));
            selection.select(card.id, &list);
            assert_eq!(selection.selected(), Some(card.id));
        }
        sim.prepare(Baryon::NEUTRON);
        assert!(sim.past_particles.is_empty());
        assert!(sim.decay_history.is_empty());
    }
    #[test]
    fn meson_carriers_and_weak_bosons_have_cards_at_their_rendered_positions() {
        use crate::{baryon::Meson, decay::DecayChannel};
        let mut sim = Hadron::default();
        sim.prepare_meson(Meson::from_key("pi+").unwrap());
        sim.tick(0.1);
        let list = targets(&sim, Exposure::default());
        for c in scene::meson_carriers(sim.time, Exposure::default(), ROOT_ID) {
            assert!(
                list.iter()
                    .any(|t| t.id == c.id && t.position == c.motion.position)
            );
        }
        sim.prepare(crate::baryon::Baryon::NEUTRON);
        sim.decay_neutron(DecayChannel::Beta);
        sim.tick(0.1);
        let position = sim
            .decay
            .as_ref()
            .unwrap()
            .mediator
            .sample(sim.time)
            .unwrap()
            .position;
        assert!(
            targets(&sim, Exposure::default())
                .iter()
                .any(|t| t.id == MEDIATOR_ID && t.position == position)
        );
    }
}
