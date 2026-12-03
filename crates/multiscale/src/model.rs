//! One atom's state, camera and independent internal nucleon details.
use crate::{nuclide::Nuclide, scale};
use bevy::prelude::*;
use physbox_common::{cloud::CloudDisplay, exposure::Exposure, linear::Motion, viewport::Orbit};
use physbox_hadron::embedded::NucleonDetail;
use physbox_nucleus::embedded::NuclearStructure;

/// Persistent preferences for the full atom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MultiscalePreferences {
    pub camera: Orbit,
    pub log_span: f64,
    pub nuclide: Nuclide,
    pub selected: usize,
    pub highlighted: bool,
    pub background_opacity: f32,
    pub exposure: Exposure,
    pub p_shell: bool,
    pub pauli_current: bool,
    pub spin_up: bool,
    /// Nine spatial orbitals: 1s, 2s, 2p(x/y/z), 3s, 3p(x/y/z).
    pub orbital_mask: u16,
    pub display: CloudDisplay,
    pub envelope_opacity: f32,
    pub core: bool,
    pub valence: bool,
    pub quarks: bool,
    pub pions: bool,
    pub point_multiplier: f32,
    pub auto_points: bool,
    pub pion_shell_opacity: f32,
    pub time_speed: f64,
}
impl Default for MultiscalePreferences {
    fn default() -> Self {
        Self {
            camera: Orbit::new(-0.52, 0.48),
            log_span: scale::ATOM_LOG,
            nuclide: Nuclide::default(),
            selected: 0,
            highlighted: false,
            background_opacity: 0.15,
            exposure: Exposure(1.0),
            p_shell: true,
            pauli_current: true,
            spin_up: true,
            orbital_mask: 511,
            display: CloudDisplay::default(),
            envelope_opacity: 0.16,
            core: true,
            valence: true,
            quarks: true,
            pions: true,
            point_multiplier: 1.0,
            auto_points: false,
            pion_shell_opacity: 0.18,
            time_speed: 1.0,
        }
    }
}
/// One atomic composition. Motion and detail survive all camera changes.
#[derive(Resource)]
pub(crate) struct Explorer {
    pub prefs: MultiscalePreferences,
    pub log: f64,
    pub center: bevy::math::DVec3,
    pub playing: bool,
    /// Transient inspection focus; its identifier does not replace the selected nucleon index.
    pub inspected: Option<u64>,
    pub inspection_camera: bevy::math::DVec3,
    pub time: f64,
    pub nucleus: NuclearStructure,
    pub details: Vec<NucleonDetail>,
}
impl Explorer {
    pub fn new(prefs: MultiscalePreferences) -> Self {
        let mut sim = Self {
            log: prefs.log_span,
            center: bevy::math::DVec3::ZERO,
            playing: true,
            inspected: None,
            inspection_camera: bevy::math::DVec3::ZERO,
            time: 0.0,
            nucleus: NuclearStructure::new(prefs.nuclide.z as usize, prefs.nuclide.a as usize),
            details: Vec::new(),
            prefs,
        };
        sim.prepare(prefs.nuclide);
        sim.prefs.highlighted = prefs.highlighted;
        sim
    }
    /// Change atom composition while preserving camera angle and metric span.
    pub fn prepare(&mut self, nuclide: Nuclide) {
        self.inspected = None;
        self.inspection_camera = bevy::math::DVec3::ZERO;
        if nuclide.z > 10 && self.prefs.nuclide.z <= 10 {
            self.prefs.orbital_mask |= 480;
        }
        self.prefs.nuclide = nuclide;
        self.prefs.highlighted = false;
        self.nucleus = NuclearStructure::new(nuclide.z as usize, nuclide.a as usize);
        self.details = self
            .nucleus
            .nucleons()
            .iter()
            .enumerate()
            .map(|(i, (p, _))| NucleonDetail::seeded(*p, i as u32 + 1))
            .collect();
        self.prefs.selected = self.prefs.selected.min(self.details.len() - 1);
        self.time = 0.0;
    }
    /// The camera uses real time; pause stops all physical scene layers.
    pub fn tick(&mut self, dt: f64) {
        let dt = dt.min(0.1);
        if self.playing {
            self.advance(dt * self.prefs.time_speed);
        }
        let blend = 1.0 - (-9.0 * dt).exp();
        self.log += (self.prefs.log_span - self.log) * blend;
        let nucleons = self.nucleons();
        let target = scale::focus(
            self.log,
            nucleons[self.prefs.selected].1.position * scale::FM,
        );
        self.center += (target - self.center) * blend;
    }
    /// Shared step for every layer. Subdivision preserves duration at higher speeds.
    pub fn advance(&mut self, seconds: f64) {
        let _profile = physbox_common::profile::scope("multiscale simulation");
        if seconds <= 0.0 {
            return;
        }
        let steps = (seconds / 0.025).ceil() as usize;
        let dt = seconds / steps as f64;
        for _ in 0..steps {
            self.time += dt;
            self.nucleus.tick(dt);
            for (detail, (proton, _)) in self.details.iter_mut().zip(self.nucleus.nucleons()) {
                detail.set_proton(proton);
                detail.tick(dt);
            }
        }
    }
    /// Centers in femtometers shared by rendering, picking and camera control.
    pub fn nucleons(&self) -> Vec<(bool, Motion)> {
        let live = self.nucleus.nucleons();
        crate::radii::calibrate(self.prefs.nuclide, &self.nucleus.reference_nucleons())
            .into_iter()
            .zip(live)
            .map(|((_, m), (p, _))| (p, m))
            .collect()
    }
    pub fn background(&self, index: usize) -> f32 {
        if self.prefs.highlighted && index != self.prefs.selected {
            self.prefs.background_opacity
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Verify the entire catalog, including neutron-rich nuclei and Li-3.
    #[test]
    fn isotope_tree_keeps_composition_and_center_of_mass() {
        for z in 1..=18 {
            for a in Nuclide::isotopes(z) {
                let nuclide = Nuclide { z, a };
                let mut sim = Explorer::new(MultiscalePreferences {
                    nuclide,
                    ..Default::default()
                });
                for _ in 0..10 {
                    sim.tick(1.0 / 60.0);
                }
                let nucleons = sim.nucleus.nucleons();
                assert_eq!(nucleons.len(), a as usize);
                assert_eq!(nucleons.iter().filter(|(p, _)| *p).count(), z as usize);
                assert_eq!(sim.details.len(), a as usize);
                assert!(
                    nucleons
                        .iter()
                        .all(|(_, n)| n.position.is_finite() && n.position.length() < 3.0)
                );
                assert!(
                    nucleons
                        .iter()
                        .map(|(_, n)| n.position)
                        .sum::<bevy::math::DVec3>()
                        .length()
                        < 1e-9
                );
            }
        }
    }
    /// Scale and nucleon selection do not reset object time or positions.
    #[test]
    fn zoom_and_selection_preserve_the_same_paused_object() {
        let mut sim = Explorer::new(Default::default());
        sim.tick(0.1);
        sim.playing = false;
        let before = sim.nucleons();
        let time = sim.time;
        sim.prefs.selected = 2;
        sim.prefs.log_span = scale::HADRON_LOG;
        for _ in 0..120 {
            sim.tick(1.0 / 60.0);
        }
        assert_eq!(sim.time, time);
        assert!((sim.log - scale::HADRON_LOG).abs() < 1e-6);
        let target = before[2].1.position * scale::FM;
        assert!(sim.center.distance(target) < scale::FM * 1e-5);
        for ((_, a), (_, b)) in before.iter().zip(sim.nucleons()) {
            assert_eq!(a.position, b.position);
        }
    }

    /// Selection changes observation weights only; no nucleon is privileged by default.
    #[test]
    fn highlighting_is_explicit_reversible_and_restored() {
        let mut sim = Explorer::new(Default::default());
        let before = sim.nucleons();
        for i in 0..before.len() {
            assert_eq!(sim.background(i), 1.0);
        }
        sim.prefs.highlighted = true;
        sim.prefs.selected = 1;
        sim.prefs.background_opacity = 0.2;
        assert_eq!(sim.background(1), 1.0);
        assert_eq!(sim.background(0), 0.2);
        let restored = Explorer::new(sim.prefs);
        assert!(restored.prefs.highlighted);
        sim.prefs.highlighted = false;
        for (i, (_, old)) in before.iter().enumerate() {
            assert_eq!(sim.background(i), 1.0);
            assert_eq!(sim.nucleons()[i].1.position, old.position);
        }
    }
}

#[cfg(test)]
mod time_tests {
    use super::*;
    #[test]
    fn accelerated_clock_matches_small_steps_and_pause() {
        let mut fast = Explorer::new(MultiscalePreferences {
            time_speed: 4.0,
            ..Default::default()
        });
        let mut slow = Explorer::new(Default::default());
        fast.tick(0.1);
        for _ in 0..16 {
            slow.tick(0.025);
        }
        assert!((fast.time - 0.4).abs() < 1e-10);
        for ((_, a), (_, b)) in fast.nucleons().iter().zip(slow.nucleons()) {
            assert!(a.position.distance(b.position) < 1e-10);
        }
        fast.playing = false;
        fast.tick(0.1);
        assert!((fast.time - 0.4).abs() < 1e-10);
        fast.advance(1.0 / 60.0);
        assert!((fast.time - 0.4 - 1.0 / 60.0).abs() < 1e-10);
    }
}

#[cfg(test)]
mod exchange_selection_tests {
    use super::*;
    #[test]
    fn selected_nucleon_retains_identity_and_updates_quark_flavors() {
        let mut sim = Explorer::new(Default::default());
        sim.prefs.selected = 0;
        sim.prefs.highlighted = true;
        let initial = sim.nucleons()[0].0;
        let mut changed = false;
        for _ in 0..600 {
            sim.advance(0.01);
            assert_eq!(sim.prefs.selected, 0);
            assert!(sim.prefs.highlighted);
            let live = sim.nucleons();
            assert_eq!(sim.details[0].is_proton(), live[0].0);
            changed |= live[0].0 != initial;
            // Charge changes do not change the metric reference or cause scale jumps.
            let reference =
                crate::radii::calibrate(sim.prefs.nuclide, &sim.nucleus.reference_nucleons());
            assert_eq!(live[0].1.position, reference[0].1.position);
        }
        assert!(changed);
    }
}
