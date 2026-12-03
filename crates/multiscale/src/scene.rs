//! One point/surface layer with a shared metric camera.
use crate::{
    electrons,
    model::Explorer,
    scale::{self, BOHR, FM},
};
use bevy::math::DVec3;
use bevy_egui::egui::{self, Color32, Rect, Vec2};
use physbox_common::{
    cloud::{CloudBatch, CloudLayer, Deformation, Gaussian, PacketSamples, ShellDetail},
    linear::Motion,
    noise::unit_hash,
    viewport::View,
};
use physbox_nucleus::NucleonSurface;
use std::sync::LazyLock;
static SAMPLES: LazyLock<PacketSamples> = LazyLock::new(|| PacketSamples::seeded(7318, 24, 768));
const PROTON: Color32 = Color32::from_rgb(255, 151, 124);
const NEUTRON: Color32 = Color32::from_rgb(118, 198, 255);
/// Shared render/picking camera: positions and radii use the same perspective.
pub(crate) fn view(rect: Rect, sim: &Explorer) -> View {
    let mut view = View {
        origin: DVec3::ZERO,
        center: rect.center(),
        scale: rect.height() / 16.0,
        yaw: sim.prefs.camera.yaw,
        pitch: sim.prefs.camera.pitch,
        extent: scale::span(sim.log),
    };
    // Geometry is already shifted by sim.center. Compensate its depth shift,
    // so automatic nucleon focus does not change perspective scale.
    view.pan_to(sim.center + sim.inspection_camera);
    view.origin -= sim.center;
    view
}

/// The list and card can select nucleons at atomic scale without hit-testing them.
pub(crate) fn selection_targets(sim: &Explorer) -> Vec<physbox_common::inspection::Target> {
    let mut targets = inspection_targets(sim);
    for (index, (proton, motion)) in sim.nucleons().into_iter().enumerate() {
        if !targets.iter().any(|t| t.id == index as u64) {
            let mut target = physbox_nucleus::inspection::nucleon(
                index,
                proton,
                motion.position * FM - sim.center,
                1.1 * FM,
            );
            target.radius = 0.0;
            targets.push(target);
        }
    }
    targets
}

/// Visible large particles and internal details; only these enter scene hit-testing.
pub(crate) fn inspection_targets(sim: &Explorer) -> Vec<physbox_common::inspection::Target> {
    if sim.log >= -13.0 {
        return Vec::new();
    }
    let nucleons = sim.nucleons();
    let mut targets: Vec<_> = nucleons
        .iter()
        .enumerate()
        .filter(|(i, _)| sim.background(*i) > 0.01)
        .map(|(i, (proton, m))| {
            physbox_nucleus::inspection::nucleon(i, *proton, m.position * FM - sim.center, 1.1 * FM)
        })
        .collect();
    if sim.prefs.quarks {
        for (index, (_, motion)) in nucleons
            .iter()
            .enumerate()
            .filter(|(i, _)| sim.background(*i) > 0.01)
        {
            for mut target in sim.details[index].inspection_targets(sim.prefs.exposure) {
                target.id |= (index as u64) << 48;
                target.position = (motion.position + target.position) * FM - sim.center;
                target.radius *= FM;
                target.fields.push((
                    physbox_common::tr!("Nucleon"),
                    physbox_common::tr_format!("#{}", index + 1),
                ));
                for (id, label) in &mut target.links {
                    if *id == physbox_hadron::inspection::ROOT_ID {
                        *id = index as u64;
                        *label = physbox_common::tr_format!(
                            "Parent: {} #{}",
                            if nucleons[index].0 {
                                physbox_common::tr!("Proton")
                            } else {
                                physbox_common::tr!("Neutron")
                            },
                            index + 1
                        );
                    } else if *id & physbox_hadron::inspection::DETAIL_ID != 0 {
                        *id |= (index as u64) << 48;
                    }
                }
                if let Some(parent) = targets.iter_mut().find(|t| t.id == index as u64) {
                    parent.links.push((
                        target.id,
                        physbox_common::tr_format!("Composition: {}", target.title),
                    ));
                }
                if let Some(ends) = &mut target.endpoints {
                    for id in ends {
                        *id |= (index as u64) << 48;
                    }
                }
                targets.push(target);
            }
        }
    }
    if sim.prefs.pions {
        for e in &sim.nucleus.exchanges {
            let t = e.progress(sim.nucleus.time());
            if t > 0.01 && t < 0.99 && sim.background(e.from).max(sim.background(e.to)) > 0.01 {
                let mut parent = physbox_nucleus::inspection::pion(
                    e.id as u64,
                    e.charge,
                    e.motion(&nucleons, sim.nucleus.time()).position * FM - sim.center,
                    0.28 * FM,
                    (e.from, e.to),
                );
                let motion = e.motion(&nucleons, sim.nucleus.time());
                let mut children = physbox_hadron::embedded::pion_targets(
                    e.charge,
                    e.id,
                    sim.time,
                    sim.prefs.exposure,
                    parent.id,
                );
                for child in &mut children {
                    child.position = (motion.position + 0.28 * child.position) * FM - sim.center;
                    child.radius *= 0.28 * FM;
                    parent.links.push((
                        child.id,
                        physbox_common::tr_format!("Composition: {}", child.title),
                    ));
                }
                targets.push(parent);
                targets.extend(children);
            }
        }
    }
    let protons = nucleons.iter().filter(|(p, _)| *p).count();
    let mut root = physbox_nucleus::inspection::nucleus(
        sim.prefs.nuclide.name(),
        protons,
        nucleons.len() - protons,
    );
    root.position = -sim.center;
    if sim.prefs.envelope_opacity > 0.0 && nucleons.len() > 1 {
        root.shell = Some(physbox_common::inspection::ShellSelection {
            center: root.position,
            radius: (nucleons
                .iter()
                .map(|(_, m)| m.position.length())
                .fold(0.0, f64::max)
                + 1.6)
                * FM,
            merged: false,
        });
    }
    root.links = targets
        .iter()
        .filter(|t| t.priority == 0)
        .map(|t| (t.id, physbox_common::tr_format!("Composition: {}", t.title)))
        .collect();
    targets.push(root);
    for target in &mut targets {
        if target.id == physbox_nucleus::inspection::NUCLEUS_ID {
            continue;
        }
        let pion = target.id & physbox_nucleus::inspection::PION_ID != 0;
        let detail = !pion && target.id & physbox_hadron::inspection::DETAIL_ID != 0;
        let meson_child =
            !pion && !detail && target.id & physbox_hadron::inspection::MESON_CHILD_ID != 0;
        let visible = if meson_child {
            sim.prefs.display.shell_opacity > 0.0
        } else if pion {
            sim.prefs.pion_shell_opacity > 0.0
        } else if detail {
            let owner = ((target.id >> 48) & 0xff) as usize;
            sim.prefs.display.shell_opacity > 0.0
                && point_density(
                    sim.log,
                    nucleons.len(),
                    sim.prefs.exposure.0,
                    owner == sim.prefs.selected,
                ) > 0.5
        } else {
            sim.prefs.display.shell_opacity > 0.0
        };
        if visible {
            target.shell = Some(physbox_common::inspection::ShellSelection {
                center: target.position,
                radius: target.radius,
                merged: !pion && !detail && !meson_child,
            });
        }
    }
    targets
}

#[cfg(test)]
mod inspection_tests {
    use super::*;
    #[test]
    fn paused_targets_follow_live_charge_and_pion_visibility() {
        let mut sim = Explorer::new(crate::model::MultiscalePreferences {
            log_span: scale::NUCLEUS_LOG,
            exposure: physbox_common::exposure::Exposure(0.5),
            ..Default::default()
        });
        for _ in 0..20 {
            sim.advance(0.025);
        }
        assert!(!sim.nucleus.exchanges.is_empty());
        assert!(!inspection_targets(&sim).is_empty());
        sim.playing = false;
        let targets = inspection_targets(&sim);
        let nucleons = sim.nucleons();
        assert_eq!(
            targets
                .iter()
                .filter(|t| t.priority == 0 && t.id != physbox_nucleus::inspection::NUCLEUS_ID)
                .count(),
            nucleons.len() + sim.nucleus.exchanges.len()
        );
        for (t, (proton, m)) in targets.iter().zip(&nucleons) {
            assert_eq!(t.position, m.position * FM - sim.center);
            assert!(
                t.title
                    .starts_with(if *proton { "Proton" } else { "Neutron" })
            );
            assert!(
                t.fields
                    .iter()
                    .any(|(label, value)| *label == "Valence quarks"
                        && value == if *proton { "uud" } else { "udd" })
            );
        }
        let pion = targets
            .iter()
            .find(|t| t.id >= physbox_nucleus::inspection::PION_ID)
            .unwrap();
        let exchange = sim
            .nucleus
            .exchanges
            .iter()
            .find(|e| pion.id == physbox_nucleus::inspection::PION_ID | e.id as u64)
            .unwrap();
        assert_eq!(
            pion.position,
            exchange.motion(&nucleons, sim.nucleus.time()).position * FM - sim.center
        );
        assert_eq!(
            pion.endpoints,
            Some([exchange.from as u64, exchange.to as u64])
        );
        let children: Vec<_> = targets
            .iter()
            .filter(|t| t.id & physbox_hadron::inspection::MESON_CHILD_ID != 0)
            .collect();
        assert!(!children.is_empty());
        assert!(children.iter().all(|t| t.shell.is_some_and(|s| !s.merged)));
        sim.prefs.display.shell_opacity = 0.0;
        let without_quark_shells = inspection_targets(&sim);
        assert!(
            without_quark_shells
                .iter()
                .filter(|t| t.id & physbox_hadron::inspection::MESON_CHILD_ID != 0)
                .all(|t| t.shell.is_none())
        );
        assert!(
            without_quark_shells
                .iter()
                .find(|t| t.id == pion.id)
                .unwrap()
                .shell
                .is_some()
        );
        sim.prefs.pions = false;
        assert_eq!(
            inspection_targets(&sim)
                .iter()
                .filter(|t| t.priority == 0 && t.id != physbox_nucleus::inspection::NUCLEUS_ID)
                .count(),
            nucleons.len()
        );
        sim.log = scale::ATOM_LOG;
        assert!(inspection_targets(&sim).is_empty());
    }
}
/// Geometry is always in meters; all object levels share depth.
pub(crate) fn paint(
    ui: &mut egui::Ui,
    rect: Rect,
    sim: &Explorer,
    selection: (
        Option<physbox_common::inspection::ShellSelection>,
        Option<u64>,
        [Option<u64>; 2],
    ),
) {
    let _profile = physbox_common::profile::scope("multiscale rendering");
    let height = rect.height();
    let view = view(rect, sim);
    let painter = ui.painter_at(rect);
    let mut cloud = CloudLayer::new(
        &view,
        rect,
        sim.prefs.display,
        sim.time,
        &SAMPLES,
        ShellDetail::Compact,
        30000,
    );
    let electron_alpha = (1.0 - scale::smooth(-10.8, -12.1, sim.log)) as f32;
    cloud.set_shell_selection(selection.0);
    cloud.set_selection(selection.1);
    cloud.set_related(selection.2);
    cloud.set_object_context(physbox_nucleus::inspection::NUCLEUS_ID, [None; 3], 0);
    if electron_alpha > 0.001 {
        cloud.frame(-sim.center, BOHR, electron_alpha);
        electrons(&mut cloud, sim);
    }
    let nuclear_alpha = scale::smooth(-12.1, -13.5, sim.log) as f32;
    let nucleons = sim.nucleons();
    if nuclear_alpha > 0.001 {
        let nucleon_profile = physbox_common::profile::scope("parallel geometry wall");
        // Nucleons, pions and the outer shell prepare buffers on Bevy's standard pool.
        // Transparency sorting remains shared and deterministic after merging.
        #[cfg(not(target_arch = "wasm32"))]
        let pool = bevy::tasks::ComputeTaskPool::try_get()
            .filter(|p| p.thread_num() > 1 && nucleons.len() > 1);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(pool) = pool {
            let mut batches = pool.scope(|scope| {
                // Enqueue the long task first to overlap it with point preparation.
                {
                    let view = &view;
                    let nucleons = &nucleons;
                    scope.spawn(async move {
                        (
                            nucleons.len(),
                            surface_batch(view, rect, sim, nucleons, nuclear_alpha, selection.0),
                        )
                    });
                }
                for index in 0..nucleons.len() {
                    let view = &view;
                    let nucleons = &nucleons;
                    scope.spawn(async move {
                        (
                            index,
                            nucleon_batch(
                                view,
                                rect,
                                sim,
                                nucleons,
                                index,
                                nuclear_alpha,
                                selection,
                            ),
                        )
                    });
                }
                if sim.prefs.pions {
                    for index in 0..sim.nucleus.exchanges.len() {
                        let view = &view;
                        let nucleons = &nucleons;
                        scope.spawn(async move {
                            (
                                nucleons.len() + 1 + index,
                                pion_batch(
                                    view,
                                    rect,
                                    sim,
                                    nucleons,
                                    index,
                                    nuclear_alpha,
                                    selection,
                                ),
                            )
                        });
                    }
                }
            });
            batches.sort_unstable_by_key(|(index, _)| *index);
            cloud.extend_batches(batches.into_iter().map(|(_, batch)| batch));
        } else {
            for index in 0..nucleons.len() {
                cloud.extend(nucleon_batch(
                    &view,
                    rect,
                    sim,
                    &nucleons,
                    index,
                    nuclear_alpha,
                    selection,
                ));
            }
        }
        #[cfg(target_arch = "wasm32")]
        for index in 0..nucleons.len() {
            cloud.extend(nucleon_batch(
                &view,
                rect,
                sim,
                &nucleons,
                index,
                nuclear_alpha,
                selection,
            ));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let sequential = pool.is_none();
        #[cfg(target_arch = "wasm32")]
        let sequential = true;
        if sequential {
            cloud.extend(surface_batch(
                &view,
                rect,
                sim,
                &nucleons,
                nuclear_alpha,
                selection.0,
            ));
            if sim.prefs.pions {
                for index in 0..sim.nucleus.exchanges.len() {
                    cloud.extend(pion_batch(
                        &view,
                        rect,
                        sim,
                        &nucleons,
                        index,
                        nuclear_alpha,
                        selection,
                    ));
                }
            }
        }
        drop(nucleon_profile);
        cloud.set_density(1.0);
        cloud.transport_velocity = DVec3::ZERO;
        cloud.frame(-sim.center, FM, nuclear_alpha);
        if sim.prefs.envelope_opacity > 0.0 && nucleons.len() > 1 {
            let radius = nucleons
                .iter()
                .map(|(_, n)| n.position.length())
                .fold(0.0, f64::max)
                + 1.6;
            let packet = Gaussian::new(
                Motion::stationary(DVec3::ZERO),
                radius / 3.72,
                Deformation::at(sim.time * 0.22, 0.0),
            );
            let fade = 1.0 - scale::smooth(-14.1, -14.65, sim.log) as f32;
            cloud.shell_with_opacity(
                packet,
                0,
                Color32::from_rgb(153, 173, 218),
                sim.prefs.envelope_opacity * fade,
            );
        }
        cloud.set_point_scale(sim.prefs.point_multiplier);
    }
    cloud.paint(&painter);
    if sim
        .inspected
        .is_some_and(|id| id & physbox_nucleus::inspection::PION_ID == 0)
        || sim.prefs.highlighted
    {
        let index = sim.prefs.selected;
        for path in sim.details[index].gluon_paths() {
            let points = path
                .into_iter()
                .map(|p| {
                    view.project((p + nucleons[index].1.position) * FM - sim.center)
                        .0
                })
                .collect();
            painter.add(egui::Shape::line(
                points,
                egui::Stroke::new(1.2, Color32::from_rgba_unmultiplied(80, 220, 240, 160)),
            ));
        }
    }

    // A screen marker covers the empty scale gap without enlarging the nucleus.
    if nuclear_alpha < 0.65 {
        let position = view.project(-sim.center).0;
        let color = Color32::from_rgb(255, 184, 96).gamma_multiply(1.0 - nuclear_alpha);
        painter.circle_stroke(position, 4.0, egui::Stroke::new(1.0, color));
        painter.text(
            position + Vec2::new(10.0, -8.0),
            egui::Align2::LEFT_BOTTOM,
            physbox_common::tr!("Nucleus · marker"),
            egui::FontId::proportional(11.0),
            color,
        );
    }
    // A calibrated scale segment independent of LOD names.
    let span = scale::span(sim.log);
    let bar = 10.0_f64.powf((span * 0.2).log10().floor());
    let width = (height as f64 * bar / span) as f32;
    let start = rect.left_bottom() + Vec2::new(22.0, -25.0);
    painter.line_segment(
        [start, start + Vec2::new(width, 0.0)],
        egui::Stroke::new(2.0, Color32::GRAY),
    );
    painter.text(
        start + Vec2::new(0.0, -8.0),
        egui::Align2::LEFT_BOTTOM,
        length(bar),
        egui::FontId::monospace(11.0),
        Color32::GRAY,
    );
}
/// Independent exchange-pion cloud batch for parallel preparation.
fn pion_batch(
    view: &View,
    rect: Rect,
    sim: &Explorer,
    nucleons: &[(bool, Motion)],
    index: usize,
    nuclear_alpha: f32,
    selection: (
        Option<physbox_common::inspection::ShellSelection>,
        Option<u64>,
        [Option<u64>; 2],
    ),
) -> CloudBatch {
    let _profile = physbox_common::profile::scope("pion preparation");
    let mut cloud = CloudLayer::new(
        view,
        rect,
        sim.prefs.display,
        sim.time,
        &SAMPLES,
        ShellDetail::Compact,
        2048,
    );
    cloud.set_shell_selection(selection.0);
    cloud.set_selection(selection.1);
    cloud.set_related(selection.2);
    cloud.set_point_scale(sim.prefs.point_multiplier);
    let exchange = &sim.nucleus.exchanges[index];
    cloud.set_object_context(
        physbox_nucleus::inspection::PION_ID | exchange.id as u64,
        [
            Some(physbox_nucleus::inspection::NUCLEUS_ID),
            Some(exchange.from as u64),
            Some(exchange.to as u64),
        ],
        0,
    );
    let motion = exchange.motion(nucleons, sim.nucleus.time());
    let t = exchange.progress(sim.nucleus.time());
    let opacity = (t.min(1.0 - t) * 10.0).min(1.0) as f32;
    cloud.frame(
        motion.position * FM - sim.center,
        // A virtual-exchange packet is a compact marker, not a nucleon shell.
        0.28 * FM,
        // An exchange stays bright when the selected nucleon is either endpoint.
        nuclear_alpha
            * opacity
            * sim
                .background(exchange.from)
                .max(sim.background(exchange.to)),
    );
    cloud.transport_velocity = motion.velocity * FM;
    cloud.set_density(
        (0.65 * point_density(sim.log, nucleons.len(), sim.prefs.exposure.0, true)).max(0.12),
    );
    physbox_hadron::embedded::append_pion(
        &mut cloud,
        exchange.charge,
        exchange.id,
        sim.prefs.exposure,
        sim.prefs.pion_shell_opacity,
    );

    cloud.into_batch()
}

/// Prepare the same shells without UI; can run alongside nucleon cloud preparation.
fn surface_batch(
    view: &View,
    rect: Rect,
    sim: &Explorer,
    nucleons: &[(bool, Motion)],
    alpha: f32,
    selection: Option<physbox_common::inspection::ShellSelection>,
) -> CloudBatch {
    let mut cloud = CloudLayer::new(
        view,
        rect,
        sim.prefs.display,
        sim.time,
        &SAMPLES,
        ShellDetail::Compact,
        0,
    );
    cloud.set_shell_selection(selection);
    cloud.frame(-sim.center, FM, alpha);
    if sim.prefs.display.shell_opacity > 0.0 {
        let weights = sim.prefs.exposure.weights();
        let shell_weight = if sim.prefs.quarks {
            0.15 + 0.85 * (weights[1] + weights[2]).min(1.0)
        } else {
            1.0
        };
        let individual = if sim.prefs.highlighted {
            1.0
        } else {
            scale::smooth(-13.9, -14.35, sim.log) as f32
        };
        if individual < 1.0 {
            let surface = NucleonSurface::with_radius(
                nucleons
                    .iter()
                    .map(|(p, m)| (m.position, if *p { PROTON } else { NEUTRON })),
                sim.time,
                1.5,
            );
            cloud.surface(
                &surface.mesh_with_cells(if nucleons.len() > 12 { 20 } else { 30 }),
                |p| surface.color(p),
                sim.prefs.display.shell_opacity * 0.65 * shell_weight * (1.0 - individual),
            );
        }
        if individual > 0.0 {
            for (index, (proton, motion)) in nucleons.iter().enumerate() {
                let packet =
                    Gaussian::new(*motion, 0.41, Deformation::at(sim.time * 0.2, index as f64));
                cloud.shell(
                    packet,
                    index,
                    if *proton { PROTON } else { NEUTRON },
                    sim.background(index) * 0.65 * shell_weight * individual,
                );
            }
        }
    }
    cloud.into_batch()
}

/// Preparing one nucleon does not access egui context or alter physics.
fn nucleon_batch(
    view: &View,
    rect: Rect,
    sim: &Explorer,
    nucleons: &[(bool, Motion)],
    index: usize,
    alpha: f32,
    selection: (
        Option<physbox_common::inspection::ShellSelection>,
        Option<u64>,
        [Option<u64>; 2],
    ),
) -> CloudBatch {
    let density = point_density(
        sim.log,
        nucleons.len(),
        sim.prefs.exposure.0,
        index == sim.prefs.selected,
    );
    let mut cloud = CloudLayer::new(
        view,
        rect,
        sim.prefs.display,
        sim.time,
        &SAMPLES,
        ShellDetail::Compact,
        (24576.0 * density * 1.4) as usize,
    );
    cloud.set_shell_selection(selection.0);
    cloud.set_selection(selection.1);
    cloud.set_related(selection.2);
    cloud.set_object_context(
        index as u64,
        [Some(physbox_nucleus::inspection::NUCLEUS_ID), None, None],
        (index as u64) << 48,
    );
    cloud.set_point_scale(sim.prefs.point_multiplier);
    let motion = nucleons[index].1;
    cloud.frame(
        motion.position * FM - sim.center,
        FM,
        alpha * sim.background(index),
    );
    cloud.transport_velocity = motion.velocity * FM;
    cloud.set_density(density);
    let exposure = if sim.prefs.quarks {
        sim.prefs.exposure
    } else {
        physbox_common::exposure::Exposure(1.0)
    };
    sim.details[index].append(&mut cloud, exposure);
    cloud.into_batch()
}

/// Continuous sample budget by scale and exposure, without a log=-14 threshold.
fn point_density(log: f64, count: usize, exposure: f32, focused: bool) -> f64 {
    let far = if count > 12 { 1.0 / 32.0 } else { 1.0 / 8.0 };
    let long = if count > 12 { 1.0 / 16.0 } else { 1.0 / 4.0 };
    let far =
        far + (long - far) * physbox_common::exposure::Exposure(exposure).cloud_fraction() as f64;
    let near = if focused { 1.0 } else { 1.0 / 6.0 };
    far + (near - far) * scale::smooth(-13.7, -14.5, log)
}

/// Density summed over occupied orbitals; fading samples preserve 2s nodes.
fn electrons(cloud: &mut CloudLayer<'_>, sim: &Explorer) {
    let state = electrons::ground(sim.prefs.nuclide.z);
    for (orbital_index, orbital) in state.orbitals.iter().enumerate() {
        if sim.prefs.orbital_mask & (1 << orbital_index) == 0
            || (orbital_index == 0 && !sim.prefs.core)
            || (orbital_index == 1 && !sim.prefs.valence)
            || (orbital.axis.is_some() && !sim.prefs.p_shell)
        {
            continue;
        }
        let count = (20000 / sim.prefs.nuclide.z as usize).min(5000) * orbital.occupancy;
        let clock = 0.08 * orbital.radius(0.5).powi(2);
        let sample = |i: usize| {
            let age = sim.time * 0.55 + unit_hash(i as u32 * 17 + 41);
            let generation = age.floor() as u32;
            let seed = (i as u32)
                .wrapping_mul(0x9E3779B9)
                .wrapping_add(generation.wrapping_mul(731))
                .wrapping_add(37 * orbital_index as u32);
            let random = |salt: u32| unit_hash(seed.wrapping_add(salt));
            let radius = orbital.radius(random(51));
            let initial = radius * orbital.direction(random(910), random(1314));
            let spin = if orbital.occupancy == 2 && i % 2 == 1 {
                -1.0
            } else {
                1.0
            } * if sim.prefs.spin_up { 1.0 } else { -1.0 };
            // Independent shell slowdowns preserve j/ρ direction and reveal inner layers.
            let position = if sim.prefs.pauli_current {
                orbital.advect(initial, age.fract() / 0.55 * clock, spin)
            } else {
                initial
            };
            let velocity = orbital.velocity(position, sim.prefs.pauli_current, spin) * clock;
            let alpha = (age.fract() * std::f64::consts::PI).sin().sqrt() as f32;
            (Motion { position, velocity }, alpha)
        };
        // Only mathematics runs in parallel; fill egui/GPU buffers by index.
        let mut samples = vec![(Motion::stationary(DVec3::ZERO), 0.0); count];
        if sim.prefs.pauli_current && count >= 1024 {
            bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new).scope(|scope| {
                for (block, chunk) in samples.chunks_mut(512).enumerate() {
                    let sample = &sample;
                    scope.spawn(async move {
                        for (j, item) in chunk.iter_mut().enumerate() {
                            *item = sample(block * 512 + j);
                        }
                    });
                }
            });
        } else {
            for (i, item) in samples.iter_mut().enumerate() {
                *item = sample(i);
            }
        }
        let color = orbital_color(orbital_index);
        for (i, (motion, alpha)) in samples.into_iter().enumerate() {
            let packet = Gaussian::new(motion, 1.0, Deformation::at(0.0, 0.0));
            cloud.sample(&packet, DVec3::ZERO, i, color, alpha);
        }
    }
}
/// Readable length label that distinguishes picometers from femtometers.
pub(crate) fn length(meters: f64) -> String {
    if meters >= 1e-10 {
        physbox_common::tr_format!("{:.2} nm", meters / 1e-9)
    } else if meters >= 1e-12 {
        physbox_common::tr_format!("{:.1} pm", meters / 1e-12)
    } else {
        physbox_common::tr_format!("{:.2} fm", meters / FM)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MultiscalePreferences;
    #[test]
    fn automatic_nucleon_focus_keeps_world_depth_and_scale() {
        let mut sim = Explorer::new(MultiscalePreferences {
            log_span: scale::HADRON_LOG,
            ..Default::default()
        });
        let rect = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 600.0));
        let world = DVec3::new(0.4, -0.7, 0.2) * FM;
        let depth = view(rect, &sim).project(world).1;
        for fraction in [0.1, 0.5, 1.0] {
            sim.center = fraction * world;
            sim.inspection_camera = (1.0 - fraction) * world;
            let v = view(rect, &sim);
            let (pixel, current_depth) = v.project(world - sim.center);
            assert!((current_depth - depth).abs() < 1e-4);
            assert!(pixel.distance(rect.center()) < 1e-3);
            assert_eq!(v.extent, scale::span(scale::HADRON_LOG));
        }
    }
    #[test]
    fn density_has_no_jump_at_previous_zoom_or_exposure_thresholds() {
        for count in [4, 22] {
            for focused in [false, true] {
                let a = point_density(-14.0 - 1e-7, count, 0.8, focused);
                let b = point_density(-14.0 + 1e-7, count, 0.8, focused);
                assert!((a - b).abs() < 1e-6);
                let a = point_density(-13.65, count, 0.8 - 1e-6, focused);
                let b = point_density(-13.65, count, 0.8 + 1e-6, focused);
                assert!((a - b).abs() < 1e-6);
            }
        }
    }

    /// Vertices are finite at all intermediate spans; the atom contains live density,
    /// and microscopic views reveal quarks of the same selected nucleon.
    #[test]
    fn every_scale_renders_finite_geometry_and_pauses() {
        let ctx = egui::Context::default();
        let mut sim = Explorer::new(MultiscalePreferences::default());
        sim.playing = false;
        let render = |sim: &Explorer| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1000.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| paint(ui, ui.max_rect(), sim, (None, None, [None; 2])),
            );
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::Mesh(m) => Some(m),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        for log in [-9.4, -10.7, -11.9, -12.7, -13.65, -14.3, -14.65, -15.2] {
            sim.log = log;
            sim.center = scale::focus(log, sim.nucleons()[0].1.position * FM);
            let meshes = render(&sim);
            assert!(!meshes.is_empty());
            for mesh in &meshes {
                assert!(
                    mesh.vertices
                        .iter()
                        .all(|v| v.pos.x.is_finite() && v.pos.y.is_finite())
                );
            }
            let before: Vec<_> = meshes
                .iter()
                .flat_map(|m| m.vertices.iter().map(|v| v.pos))
                .collect();
            sim.tick(0.0);
            let after: Vec<_> = render(&sim)
                .iter()
                .flat_map(|m| m.vertices.iter().map(|v| v.pos))
                .collect();
            assert_eq!(before, after);
        }
    }
}

#[cfg(test)]
mod density_tests {
    use super::*;
    #[test]
    fn p_visibility_removes_the_actual_density() {
        let ctx = egui::Context::default();
        let mut sim = Explorer::new(crate::model::MultiscalePreferences {
            nuclide: crate::nuclide::Nuclide { z: 5, a: 11 },
            core: false,
            valence: false,
            ..Default::default()
        });
        let render = |sim: &Explorer| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(900.0))),
                    ..Default::default()
                },
                |ui| paint(ui, ui.max_rect(), sim, (None, None, [None; 2])),
            );
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Mesh(m) => Some(m.vertices.len()),
                    _ => None,
                })
                .sum::<usize>()
        };
        assert!(render(&sim) > 1000);
        sim.prefs.orbital_mask = 0;
        assert_eq!(render(&sim), 0);
        sim.prefs.orbital_mask = 4;
        assert!(render(&sim) > 1000);
        sim.prefs.p_shell = false;
        assert_eq!(render(&sim), 0);
    }
}

/// Shared legend/cloud palette: subshells and axes are distinguishable together.
pub(crate) fn orbital_color(index: usize) -> Color32 {
    [
        Color32::from_rgb(103, 202, 237),
        Color32::from_rgb(199, 147, 250),
        Color32::from_rgb(255, 171, 103),
        Color32::from_rgb(130, 220, 151),
        Color32::from_rgb(242, 139, 188),
        Color32::from_rgb(245, 218, 113),
        Color32::from_rgb(100, 220, 210),
        Color32::from_rgb(166, 175, 255),
        Color32::from_rgb(240, 154, 114),
    ][index.min(8)]
}
