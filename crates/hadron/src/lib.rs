//! Hadron plugin independent of the atomic state.

mod baryon;
mod baryon_ui;
mod branching;
mod clock;
mod cloud;
mod decay;
mod diagram;
pub mod embedded;
mod flight_path;
mod flux;
pub use flux::debug_params;
pub mod gluon;
pub mod inspection;
mod kaon;
mod meson_decay;
mod model;
mod outgoing;
pub use outgoing::ExitPolicy;
mod reaction;
mod scene;
mod ui;
mod weak;

use baryon::Baryon;
use bevy::{
    ecs::{schedule::common_conditions::resource_equals, system::SystemParam},
    prelude::*,
};
use bevy_egui::EguiPrimaryContextPass;
use decay::{DecayChannel, ProductKind};
use model::{Channel, Hadron};
use physbox_common::{
    cloud::CloudDisplay,
    ui::{ContentSet, Tab},
    viewport::Orbit,
};
use reaction::{DecayMode, Formation};
use weak::{Reaction, WeakMode};

/// Register the hadron simulation, camera and panels.
#[derive(Default)]
pub struct HadronPlugin {
    pub preview: Option<String>,
    pub preferences: HadronPreferences,
}

/// Display preferences of the Hadron tab.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HadronPreferences {
    pub time_speed: f64,
    pub brightness: f32,
    pub auto_decay: bool,
    pub auto_fit: bool,
    pub pause_on_decay: bool,
    pub time_log_rate: f64,
    pub auto_time_seconds: f64,
    pub exit_policy: ExitPolicy,
    pub exit_delay: f64,
    pub camera: Orbit,
    pub cloud: CloudDisplay,
    pub picker_transparency: f32,
    pub exposure: physbox_common::exposure::Exposure,
}

impl Default for HadronPreferences {
    fn default() -> Self {
        Self {
            time_speed: 1.0,
            brightness: 1.0,
            auto_decay: false,
            auto_fit: false,
            pause_on_decay: false,
            time_log_rate: 0.0,
            auto_time_seconds: 10.0,
            exit_policy: Default::default(),
            exit_delay: 3.0,
            camera: scene::Camera::default().0,
            cloud: CloudDisplay::default(),
            picker_transparency: 12.0,
            exposure: Default::default(),
        }
    }
}

/// Hadron rendering preferences updated by the Display panel.
#[derive(Resource)]
struct HadronDisplay {
    cloud: CloudDisplay,
    picker_transparency: f32,
    exposure: physbox_common::exposure::Exposure,
}

/// Read display preferences for persistence by the application shell.
#[derive(SystemParam)]
pub struct HadronSettings<'w> {
    sim: Res<'w, model::Hadron>,
    camera: Res<'w, scene::Camera>,
    display: Res<'w, HadronDisplay>,
}

impl HadronSettings<'_> {
    /// Snapshot of camera, points, shells and traces.
    pub fn snapshot(&self) -> HadronPreferences {
        HadronPreferences {
            time_speed: self.sim.speed,
            brightness: self.sim.brightness,
            auto_decay: self.sim.clock.enabled,
            auto_fit: self.sim.clock.auto_fit,
            pause_on_decay: self.sim.clock.pause_on_decay,
            time_log_rate: self.sim.clock.log_rate,
            auto_time_seconds: self.sim.clock.target_seconds,
            exit_policy: self.sim.exit_policy,
            exit_delay: self.sim.exit_delay,
            camera: self.camera.0,
            cloud: self.display.cloud,
            picker_transparency: self.display.picker_transparency,
            exposure: self.display.exposure,
        }
    }
}

impl Plugin for HadronPlugin {
    fn build(&self, app: &mut App) {
        let mut sim = initial_state(self.preview.as_deref());
        sim.speed = self.preferences.time_speed;
        sim.brightness = self.preferences.brightness;
        if !matches!(
            self.preview.as_deref(),
            Some("scalar-decay" | "decay-pause")
        ) {
            sim.clock.enabled = self.preferences.auto_decay;
            sim.clock.auto_fit = self.preferences.auto_fit;
            sim.clock.pause_on_decay = self.preferences.pause_on_decay;
            sim.clock.log_rate = self.preferences.time_log_rate;
            sim.clock.target_seconds = self.preferences.auto_time_seconds;
        }
        sim.exit_policy = self.preferences.exit_policy;
        sim.exit_delay = self.preferences.exit_delay;
        app.insert_resource(sim)
            .insert_resource(scene::Camera(self.preferences.camera))
            .insert_resource(HadronDisplay {
                cloud: self.preferences.cloud,
                picker_transparency: self.preferences.picker_transparency,
                exposure: self.preferences.exposure,
            })
            .add_systems(Update, advance.run_if(resource_equals(Tab::Hadron)))
            .add_systems(
                EguiPrimaryContextPass,
                ui::interface
                    .in_set(ContentSet::Content)
                    .run_if(resource_equals(Tab::Hadron)),
            );
    }
}

/// Choose a specific exchange/transformation phase for reference captures.
fn initial_state(preview: Option<&str>) -> Hadron {
    let mut sim = Hadron::default();
    match preview {
        Some(name @ ("scalar-decay" | "decay-pause")) => {
            let m = crate::baryon::Meson::from_key(if name == "scalar-decay" {
                "sigma"
            } else {
                "K+"
            })
            .unwrap();
            sim.prepare_meson(m);
            sim.decay_choices.set(ProductKind::Meson(m), Some(0));
            sim.clock.enabled = true;
            sim.clock.auto_fit = true;
            sim.clock.pause_on_decay = true;
            sim.clock.target_seconds = 5.0;
            sim.tick(6.0);
        }

        Some(
            preview @ ("neutron" | "neutron-beta" | "neutron-radiative" | "neutron-bound"
            | "neutron-w"),
        ) => {
            sim.prepare(Baryon::NEUTRON);
            let decay = match preview {
                "neutron-beta" | "neutron-w" => Some(DecayChannel::Beta),
                "neutron-radiative" => Some(DecayChannel::Radiative),
                "neutron-bound" => Some(DecayChannel::Bound),
                _ => None,
            };
            if let Some(channel) = decay {
                sim.decay_neutron(channel);
            }
            let steps = if preview == "neutron-w" { 5 } else { 27 };
            for _ in 0..steps {
                sim.tick(0.05);
            }
        }
        Some(name @ ("weak-w" | "weak-z" | "weak-w-result")) => {
            let (mode, target, beam) = if name == "weak-z" {
                (
                    WeakMode::Neutral,
                    ProductKind::Electron,
                    ProductKind::Neutrino,
                )
            } else {
                (
                    WeakMode::Charged,
                    ProductKind::Proton,
                    ProductKind::Antineutrino,
                )
            };
            sim.launch_weak(Reaction::find(mode, target, beam).unwrap(), 2.0);
            let steps = if name == "weak-w-result" { 41 } else { 22 };
            for _ in 0..steps {
                sim.tick(0.05);
            }
        }
        Some(name @ ("proton" | "proton-sea" | "proton-fusion")) => {
            let (channel, steps) = match name {
                "proton-sea" => (Channel::Sea, 11),
                "proton-fusion" => (Channel::Fusion, 5),
                _ => (Channel::Direct, 7),
            };
            sim.channel = Some(channel);
            for _ in 0..steps {
                sim.tick(0.05);
            }
        }
        Some("baryon-formation") => {
            let delta = Baryon::from_key("Delta(1232)++").unwrap();
            let channel = Formation::for_target(Baryon::PROTON)
                .iter()
                .copied()
                .find(|channel| channel.resonance == delta)
                .unwrap();
            sim.launch_formation(channel);
            for _ in 0..12 {
                sim.tick(0.05);
            }
        }
        Some("baryon-cascade") => {
            let omega = Baryon::from_key("Omega-").unwrap();
            sim.prepare(omega);
            sim.decay_baryon(&DecayMode::for_baryon(omega)[0], true);
            for _ in 0..57 {
                sim.tick(0.05);
            }
        }
        Some(name @ ("pion-charged" | "pion-neutral" | "pion-exit")) => {
            let (parent, pion, steps) = match name {
                "pion-charged" => ("Omega-", "pi-", 22),
                "pion-neutral" => ("Xi0", "pi0", 19),
                _ => ("Omega-", "pi-", 80),
            };
            let baryon = Baryon::from_key(parent).unwrap();
            let pion = ProductKind::from_key(pion).unwrap();
            let decay = DecayMode::for_baryon(baryon)
                .iter()
                .find(|mode| mode.products[1..] == [pion])
                .unwrap();
            sim.prepare(baryon);
            sim.force_decay_baryon(decay);
            for _ in 0..steps {
                sim.tick(0.05);
            }
        }
        _ => return sim,
    }
    sim.playing = std::env::var_os("PHYSBOX_ANIMATED").is_some();
    sim
}

/// Do not drop real seconds at low FPS; the model limits animation steps itself.
/// Hidden tabs and user pause do not accumulate experiment time.
fn advance(time: Res<Time<Real>>, mut sim: ResMut<Hadron>) {
    sim.tick(time.delta_secs_f64());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Switching tabs freezes the hidden model and preserves its state.
    #[test]
    fn hadron_plugin_advances_only_on_its_tab() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .insert_resource(Tab::Atom)
            .add_plugins(HadronPlugin::default());
        app.world_mut().resource_mut::<Hadron>().playing = true;
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(50));

        let before = app.world().resource::<Hadron>().time;
        app.world_mut().run_schedule(Update);
        assert_eq!(app.world().resource::<Hadron>().time, before);

        app.insert_resource(Tab::Hadron);
        app.world_mut().run_schedule(Update);
        let after = app.world().resource::<Hadron>().time;
        assert!(after > before);

        app.insert_resource(Tab::Atom);
        app.world_mut().run_schedule(Update);
        assert_eq!(app.world().resource::<Hadron>().time, after);
    }
}
