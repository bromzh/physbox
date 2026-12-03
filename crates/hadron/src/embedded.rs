//! Embeddable nucleon structure without its own camera or controls.
use crate::{baryon::Baryon, model::Hadron, scene};
use bevy::math::{DQuat, DVec3};
use physbox_common::cloud::{CloudLayer, SampleAnimation};
use physbox_common::noise::unit_hash;

/// Individual quark/exchange state of one nucleon in the shared atom.
pub struct NucleonDetail(Hadron, f64, std::sync::Mutex<scene::AverageCloudCache>);
impl NucleonDetail {
    /// Create uud or udd; disable free beta decay during structure inspection.
    pub fn new(proton: bool) -> Self {
        Self::seeded(proton, 0)
    }
    /// Each nucleon has its own orientation, phase and rate, without shared rotation.
    pub fn seeded(proton: bool, seed: u32) -> Self {
        let mut sim = Hadron::default();
        sim.prepare(if proton {
            Baryon::PROTON
        } else {
            Baryon::NEUTRON
        });
        let random = |salt| unit_hash(seed.wrapping_mul(0x9E3779B9).wrapping_add(salt));
        let axis = DVec3::new(
            2.0 * random(13) - 1.0,
            2.0 * random(71) - 1.0,
            2.0 * random(293) - 1.0,
        )
        .normalize();
        let rotation = DQuat::from_axis_angle(axis, std::f64::consts::TAU * random(43));
        for q in &mut sim.quarks {
            q.position = rotation * q.position;
            q.velocity = rotation * q.velocity;
        }
        sim.time = 100.0 * random(987);
        Self(sim, 0.7 + 0.8 * random(321), Default::default())
    }
    /// Current type of the same nucleon after an exchange vertex.
    pub fn is_proton(&self) -> bool {
        self.0.species() == Baryon::PROTON
    }
    /// Selectable packets of the same nucleon in local coordinates.
    pub fn inspection_targets(
        &self,
        exposure: physbox_common::exposure::Exposure,
    ) -> Vec<physbox_common::inspection::Target> {
        crate::inspection::targets(&self.0, exposure)
            .into_iter()
            .filter(|t| t.id != crate::inspection::ROOT_ID)
            .collect()
    }
    /// Debug paths for the selected embedded hadron's current event.
    pub fn gluon_paths(&self) -> Vec<Vec<DVec3>> {
        if crate::flux::params().show_paths {
            self.0.gluon_paths(&self.0.strong_motion())
        } else {
            Vec::new()
        }
    }
    pub fn tick(&mut self, seconds: f64) {
        self.0.tick(seconds * self.1);
    }
    /// Add the same quark visualization to a shared layer with its frame already set.
    pub fn append(&self, cloud: &mut CloudLayer<'_>, exposure: physbox_common::exposure::Exposure) {
        let saved = cloud.time;
        cloud.time = self.0.time;
        cloud.animation = SampleAnimation::new(self.0.time);
        let motion = self.0.strong_motion();
        scene::observed_clouds_cached(
            cloud,
            &self.0,
            &motion,
            self.0.interaction(&motion),
            exposure,
            Some(&mut self.2.lock().unwrap()),
        );
        cloud.time = saved;
        cloud.animation = SampleAnimation::new(saved);
    }

    /// Change charge during pion exchange, preserving quark motion and color history.
    pub fn set_proton(&mut self, proton: bool) {
        self.0.set_baryon(if proton {
            Baryon::PROTON
        } else {
            Baryon::NEUTRON
        });
    }
}

/// Embed the shared pion meson visualization in the specified local frame.
/// π⁰ remains a uū/dd̄ mixture; do not classically choose one component.
pub fn append_pion(
    cloud: &mut CloudLayer<'_>,
    charge: i8,
    seed: u32,
    exposure: physbox_common::exposure::Exposure,
    shell_opacity: f32,
) {
    let meson = crate::baryon::Meson::from_key(match charge {
        1 => "pi+",
        -1 => "pi-",
        _ => "pi0",
    })
    .unwrap();
    let saved = cloud.time;
    let colors = scene::meson_pair_colors(saved, seed);
    let transport = cloud.transport_velocity;
    let (origin, unit, opacity) = cloud.current_frame();
    cloud.frame(origin, unit, opacity * 0.42);
    // An embedded carrier must not obscure a nucleon with its surface.
    // Limit the inertial wake relative to local size; otherwise nuclear motion
    // stretches the small pion across its valence pair.
    cloud.transport_velocity = (transport * 0.2).clamp_length_max(2.0 * cloud.current_frame().1);
    cloud.time = pion_time(cloud.time, seed);
    cloud.animation = SampleAnimation::new(cloud.time);
    cloud.with_display(
        |display| {
            display.point_size *= 0.85;
        },
        |cloud| scene::meson_clouds_colored(cloud, meson, exposure, colors, false, None),
    );
    cloud.frame(origin, unit, opacity);
    // Configure the overall pion shell independently of quark shells.
    cloud.body();
    cloud.envelope(
        physbox_common::cloud::Gaussian::new(
            physbox_common::linear::Motion::stationary(DVec3::ZERO),
            0.36,
            physbox_common::cloud::Deformation::at(cloud.time, 0.0),
        ),
        seed as usize,
        scene::meson_tint(meson),
        shell_opacity,
    );
    cloud.transport_velocity = transport;
    cloud.time = saved;
    cloud.animation = SampleAnimation::new(saved);
}

/// The same local clock offset applied to the embedded pion packet.
pub(crate) fn pion_time(time: f64, seed: u32) -> f64 {
    time + unit_hash(seed.wrapping_mul(731) + 91) * 100.0
}

/// Pion quark targets in its frame, without inventing a fixed π⁰ flavor.
pub fn pion_targets(
    charge: i8,
    seed: u32,
    time: f64,
    exposure: physbox_common::exposure::Exposure,
    parent: u64,
) -> Vec<physbox_common::inspection::Target> {
    let meson = crate::baryon::Meson::from_key(match charge {
        1 => "pi+",
        -1 => "pi-",
        _ => "pi0",
    })
    .unwrap();
    crate::inspection::meson_children(
        meson,
        pion_time(time, seed),
        scene::meson_pair_charge(time, seed),
        exposure,
        parent,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pion_quark_shells_are_independent_and_highlight_without_changing_geometry() {
        use bevy_egui::egui::{self, Rect, Vec2};
        use physbox_common::{
            cloud::{CloudDisplay, PacketSamples, ShellDetail},
            exposure::Exposure,
            inspection::ShellSelection,
            viewport::View,
        };
        let ctx = egui::Context::default();
        let samples = PacketSamples::seeded(31, 24, 128);
        let render = |quark_opacity, pion_opacity, exposure, selected| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let rect = Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(600.0));
                let view = View {
                    origin: DVec3::ZERO,
                    center: rect.center(),
                    scale: 20.0,
                    yaw: 0.4,
                    pitch: 0.3,
                    extent: 1.55,
                };
                let mut cloud = CloudLayer::new(
                    &view,
                    rect,
                    CloudDisplay {
                        shell_opacity: quark_opacity,
                        ..Default::default()
                    },
                    1.0,
                    &samples,
                    ShellDetail::Full,
                    4096,
                );
                cloud.set_object_context(42, [None; 3], 0);
                if selected {
                    let target = pion_targets(1, 7, 1.0, exposure, 42).remove(0);
                    cloud.set_shell_selection(Some(ShellSelection {
                        center: target.position,
                        radius: target.radius,
                        merged: false,
                    }));
                }
                append_pion(&mut cloud, 1, 7, exposure, pion_opacity);
                cloud.paint(ui.painter());
            });
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::Mesh(mesh) => Some(mesh),
                    _ => None,
                })
                .max_by_key(|m| m.vertices.len())
                .unwrap()
        };
        for exposure in [Exposure(0.0), Exposure(0.5)] {
            let points = render(0.0, 0.0, exposure, false);
            let quarks = render(0.4, 0.0, exposure, false);
            let pion = render(0.0, 0.3, exposure, false);
            let both = render(0.4, 0.3, exposure, false);
            assert!(quarks.indices.len() > points.indices.len());
            assert!(pion.indices.len() > points.indices.len());
            assert!(both.indices.len() > quarks.indices.len());
            let selected = render(0.4, 0.0, exposure, true);
            assert_eq!(quarks.indices, selected.indices);
            assert!(
                quarks
                    .vertices
                    .iter()
                    .zip(&selected.vertices)
                    .any(|(a, b)| a.color != b.color)
            );
            for (a, b) in quarks.vertices.iter().zip(&selected.vertices) {
                assert_eq!(a.pos, b.pos);
            }
        }
        // Long exposure hides quarks; their setting does not enable the overall shell.
        assert_eq!(
            render(0.0, 0.0, Exposure(1.0), false).indices.len(),
            render(0.4, 0.0, Exposure(1.0), false).indices.len()
        );
    }
    /// Different nucleons share neither initial axes nor trajectories.
    #[test]
    fn independent_nucleons_explore_three_dimensions() {
        let mut a = NucleonDetail::seeded(true, 1);
        let mut b = NucleonDetail::seeded(false, 2);
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        let mut disagreement = 0;
        for _ in 0..600 {
            let x = a.0.strong_motion();
            let y = b.0.strong_motion();
            let p = x.quarks[0].position;
            min = min.min(p);
            max = max.max(p);
            disagreement += usize::from(p.distance(y.quarks[0].position) > 0.3);
            a.tick(1.0 / 60.0);
            b.tick(1.0 / 60.0);
        }
        assert!((max - min).min_element() > 0.6);
        assert!(disagreement > 450);
    }
}
