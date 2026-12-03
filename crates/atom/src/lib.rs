//! Hydrogen tab: physical state, controls and scene.

mod notation;
mod physics;
mod scene;
mod simulation;
mod ui;

use bevy::{
    ecs::{schedule::common_conditions::resource_equals, system::SystemParam},
    prelude::*,
};
use bevy_egui::EguiPrimaryContextPass;
use physbox_common::ui::{ContentSet, Tab};
pub use physics::CurrentModel;
use physics::{State, Wave};
pub use simulation::Coloring;
use simulation::Sandbox;

/// Atom preferences persisted between launches by the shell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtomPreferences {
    pub vacuum: bool,
    pub time_speed: f64,
    pub auto_fit: bool,
    pub zoom: f32,
    pub camera_extent: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub current: CurrentModel,
    pub spin: i32,
    pub count: usize,
    pub point_size: f32,
    pub opacity: f32,
    pub coloring: Coloring,
    pub flow: bool,
    pub trails: bool,
    pub arrows: bool,
    pub cutaway: bool,
    pub orbital_forms: bool,
    pub forms_shell: usize,
}

impl Default for AtomPreferences {
    fn default() -> Self {
        Self {
            vacuum: true,
            time_speed: 1.0,
            auto_fit: false,
            zoom: 1.0,
            camera_extent: physics::HALF_BOX,
            yaw: -0.45,
            pitch: 0.85,
            current: CurrentModel::Schrodinger,
            spin: 1,
            count: 22_000,
            point_size: 0.8,
            opacity: 0.24,
            coloring: Coloring::Phase,
            flow: true,
            trails: true,
            arrows: false,
            cutaway: false,
            orbital_forms: false,
            forms_shell: 3,
        }
    }
}

/// Expose atom preferences and log to the persistence system.
#[derive(SystemParam)]
pub struct AtomSettings<'w> {
    sim: ResMut<'w, Sandbox>,
}

impl AtomSettings<'_> {
    /// Read current camera/vacuum values.
    pub fn snapshot(&self) -> AtomPreferences {
        AtomPreferences {
            vacuum: self.sim.vacuum,
            time_speed: self.sim.speed,
            auto_fit: self.sim.auto_fit,
            zoom: self.sim.zoom,
            camera_extent: self.sim.camera_extent,
            yaw: self.sim.yaw,
            pitch: self.sim.pitch,
            current: self.sim.current,
            spin: self.sim.spin,
            count: self.sim.count,
            point_size: self.sim.point_size,
            opacity: self.sim.opacity,
            coloring: self.sim.coloring,
            flow: self.sim.flow,
            trails: self.sim.trails,
            arrows: self.sim.arrows,
            cutaway: self.sim.cutaway,
            orbital_forms: self.sim.orbital_forms,
            forms_shell: self.sim.forms_shell,
        }
    }

    /// Add a persistence message to the atomic-scene log.
    pub fn note(&mut self, message: String) {
        self.sim.note(message);
    }
}

/// Register the atom model, update systems and egui UI.
#[derive(Default)]
pub struct AtomPlugin {
    pub preferences: AtomPreferences,
    pub preview: Option<String>,
}

impl Plugin for AtomPlugin {
    fn build(&self, app: &mut App) {
        let initial = initial_state(self.preferences, self.preview.as_deref());
        app.insert_resource(initial)
            .add_systems(Update, advance.run_if(resource_equals(Tab::Atom)))
            .add_systems(
                EguiPrimaryContextPass,
                ui::interface
                    .in_set(ContentSet::Content)
                    .run_if(resource_equals(Tab::Atom)),
            );
    }
}

/// Load preferences and prepare the requested orbital for reference launches.
fn initial_state(preferences: AtomPreferences, preview: Option<&str>) -> Sandbox {
    let mut initial = Sandbox {
        vacuum: preferences.vacuum,
        speed: preferences.time_speed,
        auto_fit: preferences.auto_fit,
        zoom: preferences.zoom,
        camera_extent: preferences.camera_extent,
        yaw: preferences.yaw,
        pitch: preferences.pitch,
        current: preferences.current,
        spin: preferences.spin,
        count: preferences.count,
        point_size: preferences.point_size,
        opacity: preferences.opacity,
        coloring: preferences.coloring,
        flow: preferences.flow,
        trails: preferences.trails,
        arrows: preferences.arrows,
        cutaway: preferences.cutaway,
        orbital_forms: preferences.orbital_forms,
        forms_shell: preferences.forms_shell,
        ..Sandbox::default()
    };
    if let Some(preview) = preview {
        initial.orbital_forms = std::env::var("PHYSBOX_PREPARATION").as_deref() == Ok("forms");
        initial.set_vacuum(false);
        if let Ok(count) = std::env::var("PHYSBOX_POINTS")
            .unwrap_or_default()
            .parse::<usize>()
        {
            initial.count = count.clamp(3000, 40000);
        }
        initial.prepare(match preview {
            "1s" => Wave::ground(),
            "coherent" => Wave::coherent(State::GROUND, State::new(2, 1, 0)),
            "current" => Wave::pure(State::new(2, 1, 1)),
            "5g" => Wave::pure(State::new(5, 4, 4)),
            "real5g" => Wave::real_orbital(State::new(5, 4, 4), false),
            "4f" => Wave::pure(State::new(4, 3, 3)),
            "4d" => Wave::pure(State::new(4, 2, 0)),
            "real2p" => Wave::real_orbital(State::new(2, 1, 1), false),
            "real3d" => Wave::real_orbital(State::new(3, 2, 2), false),
            _ => Wave::pure(State::new(2, 1, 0)),
        });
        if std::env::var("PHYSBOX_CURRENT").as_deref() == Ok("pauli") {
            initial.current = CurrentModel::Pauli;
        }
        initial.selected = initial.wave.dominant();
        if preview == "coherent" {
            initial.clock = simulation::Clock::Atomic;
        }
        if preview == "pauli" {
            initial.prepare(Wave::ground());
            initial.current = CurrentModel::Pauli;
            initial.coloring = Coloring::Current;
            initial.zoom = 2.0;
        }
        if preview == "real2p" {
            initial.pitch = 0.12;
            initial.yaw = 0.0;
            initial.zoom = 1.15;
        }
        if preview == "real3d" {
            initial.pitch = std::f32::consts::FRAC_PI_2;
            initial.yaw = 0.0;
            initial.zoom = 1.15;
        }
        if preview == "current" {
            initial.pitch = std::f32::consts::FRAC_PI_2;
        }
        if preview == "route" {
            initial.prepare(Wave::ground());
            initial.route_target = State::new(4, 3, 3);
        }
        initial.polarization = initial.selected.m.clamp(-1, 1);
        if preview == "current" {
            initial.coloring = Coloring::Current;
        }
        initial.note(physbox_common::tr!(
            "Reference render frame. EM vacuum is off."
        ));
        initial.camera_extent = initial.extent();
        initial.playing = std::env::var_os("PHYSBOX_ANIMATED").is_some();
    }
    initial
}

/// Advance the model once per frame while the atom tab is open.
fn advance(time: Res<Time>, mut sim: ResMut<Sandbox>) {
    sim.tick(time.delta_secs_f64());
}

/// Short model summary in the header.
pub fn summary() -> String {
    physbox_common::tr_format!("H / n ≤ {} / {} states", physics::MAX_N, physics::N_STATES)
}

pub mod electrons;
