//! Connect the quantum core to the interactive sandbox and its events.
//! Physical clocks, slowed point transport and photon-indicator flight are distinct.
//! Points sample possible positions; their traces are not sequential measurements.

use super::physics::{self, AU_SECONDS, CurrentModel, HARTREE_EV, Model, Sampler, State, Wave};
use bevy::{math::DVec3, prelude::Resource};
use std::collections::VecDeque;

/// Physical clock scale: phase resolution, fixed nanoseconds or level lifetime.
#[derive(Clone, Copy, PartialEq)]
pub enum Clock {
    Atomic,
    Radiative,
    Lifetime,
}
/// Coloring of the same points: ψ phase, single density tint or current direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coloring {
    Phase,
    Density,
    Current,
}
/// Preset views: along axes, between axis pairs and a shared diagonal.
#[derive(Clone, Copy)]
pub enum CameraView {
    X,
    Y,
    Z,
    Xy,
    Xz,
    Yz,
    Isometric,
}
/// Illustrative graphic indicator of an incoming/outgoing photon.
/// Its screen flight marks an event; light speed and photon wavefunctions are not modeled.
pub struct Photon {
    /// Indicator age in screen seconds; determines interaction and removal time.
    pub age: f64,
    /// Incoming indicators trigger interaction; outgoing ones only display the result.
    pub incoming: bool,
    /// Spherical-component polarization: -1, 0 or +1.
    pub q: i32,
    /// Photon energy in electronvolts.
    pub energy: f64,
    /// Unit direction of illustrative scene flight.
    pub direction: DVec3,
}
pub const TRACER_COUNT: usize = 64;
/// Sparse flow-marker history before transport and duration of that step.
/// Used for short traces without connecting unrelated resamples.
pub struct TrailFrame {
    /// Small subset of pre-transport positions in a₀.
    pub points: Vec<DVec3>,
    /// Transport duration in atomic visual-clock units.
    pub dt: f64,
}

/// Main Bevy resource: atom state, event queue, cloud and view parameters.
/// Physical time uses atomic units; indicator/update time uses screen seconds.
#[derive(Resource)]
pub struct Sandbox {
    /// Whether a proton exists; together with an electron, enables the atom model.
    pub proton: bool,
    /// Whether an electron exists.
    pub electron: bool,
    /// Allow physics, flow and photon indicators to advance.
    pub playing: bool,
    pub speed: f64,
    /// Selected physical clock scale.
    pub clock: Clock,
    /// Accumulated physical time in atomic units.
    pub time: f64,
    /// Current normalized electronic quantum state.
    pub wave: Wave,
    /// Absolute next spontaneous-jump time; infinity means no event.
    pub jump_at: f64,
    /// Enable spontaneous transitions and conditional evolution between them.
    pub vacuum: bool,
    /// Immutable basis, transition and radial-distribution tables.
    pub model: Model,
    /// Active incoming/outgoing graphical indicators.
    pub photons: Vec<Photon>,
    /// Additional emitted photons: spontaneous and stimulated.
    pub emitted: usize,
    /// Stimulated-emission count.
    pub stimulated: usize,
    /// Polarization of the next launched photon.
    pub polarization: i32,
    /// Energy of the last launched photon in eV.
    pub energy: f64,
    /// Principal quantum number for manual-launch energy calculation.
    pub target_n: usize,
    /// Replace resonant energy with an 8 eV probe.
    pub detuned: bool,
    /// Selected preparation state.
    pub selected: State,
    /// Photon-route target eigenstate.
    pub route_target: State,
    /// Reproducible generator for random events and directions.
    pub rng: Sampler,
    /// Current cloud coordinate sample in a₀.
    pub points: Vec<DVec3>,
    /// Short sparse-marker history for trace animation.
    pub history: VecDeque<TrailFrame>,
    /// Request resampling with the current Born distribution.
    pub dirty: bool,
    /// Screen seconds since the last cloud resampling.
    pub refresh: f64,
    /// Desired cloud point count.
    pub count: usize,
    /// Horizontal camera angle in radians.
    pub yaw: f32,
    /// Vertical camera angle in radians.
    pub pitch: f32,
    /// Dimensionless user zoom multiplier.
    pub zoom: f32,
    /// Physical camera half-span in a₀, independent of the current orbital size.
    pub camera_extent: f64,
    /// Automatically fit the cube when its physical size changes.
    pub auto_fit: bool,
    /// Point-coloring rule without changing position distribution.
    pub coloring: Coloring,
    /// Current selected for transport, coloring and optional arrows.
    pub current: CurrentModel,
    /// Uniform ±Z spin projection for Pauli current.
    pub spin: i32,
    /// Display extra current-field arrows.
    pub arrows: bool,
    /// Allow point transport along probability current.
    pub flow: bool,
    /// Display short traces of sparse moving markers.
    pub trails: bool,
    /// Point radius in logical egui pixels.
    pub point_size: f32,
    /// Per-point opacity multiplier.
    pub opacity: f32,
    /// Hide y > 0 cloud half to inspect internal nodes.
    pub cutaway: bool,
    /// Preparation panel mode and selected shell in the shapes list.
    pub orbital_forms: bool,
    pub forms_shell: usize,
    /// Recent preparation, absorption and emission messages.
    pub log: VecDeque<String>,
}
impl Default for Sandbox {
    /// Create a 1s atom with proton/electron, initial preferences and model tables.
    /// Load user preferences separately in main.
    fn default() -> Self {
        Self {
            proton: true,
            electron: true,
            playing: true,
            speed: 1.0,
            clock: Clock::Lifetime,
            time: 0.0,
            wave: Wave::ground(),
            jump_at: f64::INFINITY,
            vacuum: true,
            model: Model::new(),
            photons: Vec::new(),
            emitted: 0,
            stimulated: 0,
            polarization: 1,
            energy: (State::new(2, 1, 0).energy() - State::GROUND.energy()) * HARTREE_EV,
            target_n: 2,
            detuned: false,
            selected: State::new(2, 1, 1),
            route_target: State::new(5, 4, 4),
            rng: Sampler::new(2026),
            points: Vec::new(),
            history: VecDeque::new(),
            dirty: true,
            refresh: 0.0,
            count: 22000,
            yaw: -0.45,
            pitch: 0.85,
            zoom: 1.0,
            camera_extent: physics::HALF_BOX,
            auto_fit: false,
            coloring: Coloring::Phase,
            current: CurrentModel::Schrodinger,
            spin: 1,
            arrows: false,
            flow: true,
            trails: true,
            point_size: 0.8,
            opacity: 0.24,
            cutaway: false,
            orbital_forms: false,
            forms_shell: 3,
            log: VecDeque::from([physbox_common::tr!(
                "Hydrogen 1s is ready. Proton and electron are included by default."
            )
            .into()]),
        }
    }
}
impl Sandbox {
    /// Set preset camera angles only, preserving zoom and physical scale.
    pub fn set_view(&mut self, view: CameraView) {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
        (self.yaw, self.pitch) = match view {
            CameraView::X => (-FRAC_PI_2, 0.0),
            CameraView::Y => (0.0, 0.0),
            CameraView::Z => (0.0, FRAC_PI_2),
            CameraView::Xy => (-FRAC_PI_4, 0.0),
            CameraView::Xz => (-FRAC_PI_2, FRAC_PI_4),
            CameraView::Yz => (0.0, FRAC_PI_4),
            CameraView::Isometric => (-FRAC_PI_4, (1.0_f32 / 3.0_f32.sqrt()).asin()),
        };
    }
    /// Fit the camera span to the current cube and reset zoom, preserving view direction.
    pub fn fit_view(&mut self) {
        self.camera_extent = self.extent();
        self.zoom = 1.0;
    }
    /// When auto fit is enabled, adjust scale only after cube-size changes.
    /// Preserve manual zoom between size changes; never alter camera angles.
    pub fn update_auto_fit(&mut self) {
        if self.auto_fit && self.camera_extent != self.extent() {
            self.fit_view();
        }
    }
    /// Return physical atomic time units per screen second.
    /// Automatic mode scales by the current mean decay rate.
    pub fn physical_units_per_second(&self) -> f64 {
        match self.clock {
            Clock::Atomic => 8.0,
            Clock::Radiative => 0.25e-9 / AU_SECONDS,
            Clock::Lifetime => {
                let rate: f64 = self
                    .wave
                    .active()
                    .iter()
                    .map(|(s, c)| c.norm_sqr() * self.model.rates[s.index()])
                    .sum();
                if rate > 0.0 {
                    1.0 / (6.0 * rate)
                } else {
                    0.25e-9 / AU_SECONDS
                }
            }
        }
    }
    /// Recognize guaranteed zero Schrödinger current for a real stationary state.
    /// This criterion does not apply to Pauli due to its extra spin contribution.
    pub fn zero_current(&self) -> bool {
        if self.current == CurrentModel::Pauli {
            return false;
        }
        if let Some(s) = self.wave.pure_state() {
            return s.m == 0;
        }
        // A degenerate eigenstate can be real up to one global phase.
        let active = self.wave.active();
        if active.iter().any(|(s, _)| s.n != active[0].0.n) {
            return false;
        }
        let (first, c) = active[0];
        let sign = if first.m % 2 == 0 { 1.0 } else { -1.0 };
        let factor =
            self.wave.c[State::new(first.n, first.l, -first.m).index()] / (sign * c.conj());
        if (factor.norm_sqr() - 1.0).abs() > 1e-10 {
            return false;
        }
        active.iter().all(|(s, c)| {
            let sign = if s.m % 2 == 0 { 1.0 } else { -1.0 };
            (self.wave.c[State::new(s.n, s.l, -s.m).index()] - sign * factor * c.conj()).norm()
                < 1e-10
        })
    }
    /// Explain the current transport mode, pause or absence of motion in the UI.
    pub fn flow_status(&self) -> String {
        if !self.atom() {
            return physbox_common::tr!("FLOW: no atom; free state p=0, j=0.").into();
        }
        if self.zero_current() {
            return physbox_common::tr!(
                "FLOW: j=0; density is stationary, no probability transport."
            )
            .into();
        }
        if !self.flow {
            return physbox_common::tr!("FLOW: animation is disabled in cloud settings.").into();
        }
        if !self.playing {
            return physbox_common::tr!("FLOW: paused.").into();
        }
        let active = self.wave.active();
        let stationary = active.iter().all(|(s, _)| s.n == active[0].0.n);
        if !stationary && self.clock != Clock::Atomic {
            return physbox_common::tr!("FLOW: enable the Phase clock for a superposition.").into();
        }
        physbox_common::tr_format!(
            "FLOW: {} · j/|ψ|² · 1 s = {:.0} atomic transport units",
            if self.current == CurrentModel::Pauli {
                if self.spin > 0 {
                    physbox_common::tr!("Pauli (+Z)")
                } else {
                    physbox_common::tr!("Pauli (-Z)")
                }
            } else {
                physbox_common::tr!("Schrödinger")
            },
            self.flow_units_per_second()
        )
    }
    /// Explain absent emission or show characteristic screen scale `1/Γ`.
    /// Do not reveal the preselected random jump time.
    pub fn decay_status(&self) -> String {
        if !self.atom() {
            return physbox_common::tr!("EMISSION: no atom.").into();
        }
        if !self.vacuum {
            return physbox_common::tr!("EMISSION: EM vacuum is off.").into();
        }
        let rate: f64 = self
            .wave
            .active()
            .iter()
            .map(|(s, c)| c.norm_sqr() * self.model.rates[s.index()])
            .sum();
        if rate == 0.0 {
            return if self.wave.pure_state() == Some(State::GROUND) {
                physbox_common::tr!("EMISSION: 1s is the ground state; no lower levels.").into()
            } else {
                physbox_common::tr!("EMISSION: no E1 channel. Two-photon 2s decay is not modeled.")
                    .into()
            };
        }
        if !self.playing {
            return physbox_common::tr!("EMISSION: paused.").into();
        }
        let screen = 1.0 / (rate * self.physical_units_per_second());
        if self.clock == Clock::Atomic {
            physbox_common::tr!("EMISSION: the Phase clock is too slow; select Auto decay clock.")
                .into()
        } else {
            physbox_common::tr_format!("EMISSION: random time · 1/Γ scale ≈ {screen:.1} screen s")
        }
    }
    /// Find the next route step to the selected level, configure and launch one photon.
    /// Do not directly alter the wavefunction; do nothing if an incoming photon is already flying.
    pub fn launch_next(&mut self) {
        if self.photons.iter().any(|p| p.incoming) {
            return;
        }
        let Some(from) = self.wave.pure_state() else {
            return;
        };
        let Some(path) = self.model.photon_path(from, self.route_target) else {
            return;
        };
        let Some(&to) = path.get(1) else {
            return;
        };
        self.target_n = to.n;
        self.polarization = if to.n > from.n {
            to.m - from.m
        } else {
            from.m - to.m
        };
        self.detuned = false;
        self.launch();
    }
    /// Check both particles exist; cloud point count does not affect atomic composition.
    pub fn atom(&self) -> bool {
        self.proton && self.electron
    }
    /// Return observation half-width in a₀ independently of saved camera scale.
    pub fn extent(&self) -> f64 {
        if self.atom() {
            self.wave.extent()
        } else {
            physics::HALF_BOX
        }
    }
    /// Prepend a log message and retain the latest five events.
    pub fn note(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.log.push_front(
            physbox_common::i18n::message_in(physbox_common::i18n::Locale::English, &message)
                .into_owned(),
        );
        self.log.truncate(5);
    }
    /// Resample the absolute next spontaneous-jump time after state/vacuum changes.
    /// Set infinity if there is no atom or vacuum.
    pub fn reschedule(&mut self) {
        self.jump_at = if self.vacuum && self.atom() {
            self.time + self.model.waiting_time(self.wave, &mut self.rng)
        } else {
            f64::INFINITY
        };
    }
    /// Replace quantum state, reschedule the jump and request a new cloud.
    /// Preserve particle composition/camera; remove old-sample traces.
    pub fn prepare(&mut self, wave: Wave) {
        self.wave = wave;
        self.reschedule();
        self.dirty = true;
        self.history.clear();
    }
    /// Restart the current state while preserving composition and camera preferences.
    pub fn restart(&mut self) {
        self.time = 0.0;
        self.refresh = 0.0;
        self.photons.clear();
        self.emitted = 0;
        self.stimulated = 0;
        self.prepare(self.wave);
    }
    /// Enable/disable spontaneous processes and resample the jump wait.
    /// Photon launching and the selected current model remain available.
    pub fn set_vacuum(&mut self, enabled: bool) {
        self.vacuum = enabled;
        self.reschedule();
        self.note(if enabled {
            physbox_common::tr!("EM vacuum enabled: spontaneous E1 transitions are allowed.")
        } else {
            physbox_common::tr!("EM vacuum disabled. Only induced transitions remain.")
        });
    }
    /// Add/remove one particle and prepare 1s when composition changes.
    /// Ideal state preparation replaces capture dynamics and binding-energy removal.
    pub fn toggle_particle(&mut self, proton: bool) {
        if proton {
            self.proton = !self.proton;
        } else {
            self.electron = !self.electron;
        }
        self.prepare(Wave::ground());
        self.note(if self.atom() {
            physbox_common::tr!("Hydrogen 1s prepared.")
        } else {
            physbox_common::tr!("Free particle: p=0, uniform density.")
        });
    }
    /// Determine the next photon energy in eV from selected n and dominant current level.
    /// Return 8 eV rather than resonant energy when detuning is enabled.
    pub fn photon_energy(&self) -> f64 {
        if self.detuned {
            8.0
        } else {
            (self.wave.dominant().energy() + 0.5 / (self.target_n * self.target_n) as f64).abs()
                * HARTREE_EV
        }
    }
    /// Add an incoming indicator with current energy/polarization.
    /// Freeze parameters at launch; interaction occurs on arrival.
    pub fn launch(&mut self) {
        if !self.atom() || self.photons.len() >= 24 {
            return;
        }
        self.energy = self.photon_energy();
        let a = self.rng.uniform() * std::f64::consts::TAU;
        self.photons.push(Photon {
            age: 0.0,
            incoming: true,
            q: self.polarization,
            energy: self.energy,
            direction: DVec3::new(a.cos(), a.sin(), 0.25).normalize(),
        });
        self.note(physbox_common::tr_format!(
            "Incoming photon: {:.5} eV, q={:+}.",
            self.energy,
            self.polarization
        ));
    }
    /// Add an outgoing indicator; the caller handles the quantum event itself.
    fn outgoing(&mut self, energy: f64, q: i32, direction: DVec3) {
        self.photons.push(Photon {
            age: 0.0,
            incoming: false,
            q,
            energy,
            direction,
        });
    }
    /// Advance physical state by dt atomic time units, processing every jump in the interval.
    /// Use conditional evolution between events; sample the next cascade branch after a jump.
    fn radiation(&mut self, dt: f64) {
        let end = self.time + dt;
        while self.atom() && self.vacuum && self.jump_at <= end {
            self.wave
                .evolve((self.jump_at - self.time).max(0.0), &self.model.rates, true);
            self.time = self.jump_at;
            if let Some((a, b)) = self.model.decay_channel(self.wave, &mut self.rng) {
                self.prepare(Wave::pure(b));
                self.emitted += 1;
                let phi = self.rng.uniform() * std::f64::consts::TAU;
                let direction = DVec3::new(phi.cos(), phi.sin(), 0.2).normalize();
                let energy = (a.energy() - b.energy()) * HARTREE_EV;
                self.outgoing(energy, a.m - b.m, direction);
                self.note(physbox_common::tr_format!(
                    "Spontaneous: {} -> {}, {:.5} eV.",
                    a.label(),
                    b.label(),
                    energy
                ));
            } else {
                self.jump_at = f64::INFINITY;
                break;
            }
        }
        if self.atom() {
            self.wave
                .evolve((end - self.time).max(0.0), &self.model.rates, self.vacuum);
        }
        self.time = end;
    }
    /// Set a separate visual-transport slowdown in atomic units per screen second.
    /// This makes stationary flow and radiation events distinguishable simultaneously.
    pub fn flow_units_per_second(&self) -> f64 {
        if let Some(s) = self.wave.pure_state() {
            8.0 * (s.n * s.n * s.n) as f64
        } else {
            8.0
        }
    }
    /// Transport samples by `v=j/|ψ|²` at the chosen visual timescale.
    /// Use exact rotation for eigenstates and numerical midpoint integration for superpositions.
    /// Unprepared clouds do not move; process large independent blocks in parallel.
    fn transport(&mut self, seconds: f64) {
        if !self.flow || !self.atom() || self.dirty || self.points.is_empty() || self.zero_current()
        {
            return;
        }
        let dt = seconds * self.flow_units_per_second();
        let stride = self.points.len().div_ceil(TRACER_COUNT).max(1);
        if self.trails {
            self.history.push_front(TrailFrame {
                points: self.points.iter().step_by(stride).copied().collect(),
                dt,
            });
            self.history.truncate(5);
        }
        if let Some(s) = self.wave.pure_state() {
            // Exact integration of j/rho for a stationary complex hydrogen orbital.
            for p in &mut self.points {
                *p = physics::advect_stationary(*p, s, dt, self.current, self.spin);
            }
        } else if self.clock == Clock::Atomic
            || self
                .wave
                .active()
                .iter()
                .all(|(s, _)| s.n == self.wave.dominant().n)
        {
            // Short midpoint steps, periodically refreshed from exact Born density.
            let active = self.wave.active();
            let field = physics::Field::new(&active, self.current, self.spin);
            let steps = (dt / 0.05).ceil().clamp(1.0, 16.0) as usize;
            let h = dt / steps as f64;
            let velocity = |p: DVec3| {
                let (psi, j) = field.evaluate(p);
                if psi.norm_sqr() > 1e-14 {
                    j / psi.norm_sqr()
                } else {
                    DVec3::ZERO
                }
            };
            let integrate = |chunk: &mut [DVec3]| {
                for p in chunk {
                    for _ in 0..steps {
                        let v = velocity(*p);
                        let next = *p + h * velocity(*p + 0.5 * h * v);
                        if next.is_finite() && (next - *p).length() < 0.5 {
                            *p = next;
                        }
                    }
                }
            };
            if self.points.len() >= 4096 {
                bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new).scope(
                    |scope| {
                        for chunk in self.points.chunks_mut(2048) {
                            let integrate = &integrate;
                            scope.spawn(async move {
                                integrate(chunk);
                            });
                        }
                    },
                );
            } else {
                integrate(&mut self.points);
            }
        } else {
            self.history.clear();
        }
    }
    /// Run one simulation step: transport, physical evolution, photon flight and interactions.
    /// Pause stops these processes but leaves UI camera control available.
    pub fn tick(&mut self, seconds: f64) {
        if !self.playing {
            return;
        }
        let seconds = seconds * self.speed;
        self.transport(seconds);
        self.refresh += seconds;
        let dt = seconds * self.physical_units_per_second();
        self.radiation(dt);
        if self.wave.pure_state().is_none() && self.refresh >= 1.0 / 24.0 {
            self.dirty = true;
        }
        let mut arrivals = Vec::new();
        for photon in &mut self.photons {
            let old = photon.age;
            photon.age += seconds;
            if photon.incoming && old < 0.65 && photon.age >= 0.65 {
                arrivals.push((photon.q, photon.energy, -photon.direction));
            }
        }
        self.photons.retain(|p| {
            if p.incoming {
                p.age < 0.65
            } else {
                p.age < 1.3
            }
        });
        for (q, energy, direction) in arrivals {
            let event = if self.atom() {
                self.model
                    .interact(&mut self.wave, energy, q, &mut self.rng)
            } else {
                None
            };
            if let Some((a, b)) = event {
                let emission = b.n < a.n;
                self.reschedule();
                self.dirty = true;
                self.history.clear();
                if emission {
                    self.emitted += 1;
                    self.stimulated += 1;
                    self.outgoing(energy, q, direction);
                    // The trigger photon survives; a second photon is emitted into its mode.
                    self.outgoing(energy, q, direction);
                }
                self.note(format!(
                    "{}: {} -> {}.",
                    if emission {
                        physbox_common::tr!("Stimulated emission (+1 photon)")
                    } else {
                        physbox_common::tr!("Absorption")
                    },
                    a.label(),
                    b.label()
                ));
            } else {
                self.reschedule();
                self.dirty = true;
                self.outgoing(energy, q, direction);
                self.note(physbox_common::tr!(
                    "Photon passed through: no allowed resonant channel."
                ));
            }
        }
    }
    /// When dirty, rebuild the cloud from current density or a uniform free sample.
    /// Clear old traces and update timer; preserve atom state and camera.
    pub fn resample(&mut self) {
        if !self.dirty {
            return;
        }
        self.points = if self.atom() {
            self.model.sample(self.wave, self.count)
        } else if self.electron || self.proton {
            let mut rng = Sampler::new(3917);
            (0..self.count).map(|_| rng.free_point()).collect()
        } else {
            Vec::new()
        };
        self.history.clear();
        self.refresh = 0.0;
        self.dirty = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Verify 1s spin transport appears without changing ψ, radial distribution or camera.
    #[test]
    fn pauli_toggle_animates_1s_without_changing_wave_or_camera() {
        let mut s = Sandbox {
            count: 200,
            ..Default::default()
        };
        s.resample();
        let wave = s.wave.c;
        let camera = (s.yaw, s.pitch, s.zoom, s.camera_extent);
        let points = s.points.clone();
        s.tick(0.02);
        assert_eq!(s.points, points);
        s.current = CurrentModel::Pauli;
        assert!(!s.zero_current());
        s.tick(0.02);
        assert_ne!(s.points, points);
        assert_eq!(s.wave.c, wave);
        assert_eq!((s.yaw, s.pitch, s.zoom, s.camera_extent), camera);
        for (a, b) in points.iter().zip(&s.points) {
            assert!((a.length() - b.length()).abs() < 1e-12);
        }
        s.current = CurrentModel::Schrodinger;
        let points = s.points.clone();
        s.tick(0.02);
        assert_eq!(s.points, points);
    }
    /// Verify camera angles/scale survive every state-preparation method.
    #[test]
    fn all_preparations_preserve_camera_and_world_scale() {
        let mut s = atom();
        s.yaw = 1.2;
        s.pitch = -0.3;
        s.zoom = 2.7;
        s.camera_extent = 48.0;
        for state in State::all() {
            for wave in [
                Wave::pure(state),
                Wave::real_orbital(state, false),
                Wave::coherent(State::GROUND, state),
            ] {
                s.prepare(wave);
                assert_eq!(
                    (s.yaw, s.pitch, s.zoom, s.camera_extent),
                    (1.2, -0.3, 2.7, 48.0)
                );
            }
        }
    }
    /// Create a ready 1s atom for simulation scenario tests.
    fn atom() -> Sandbox {
        Sandbox::default()
    }
    /// Verify induced transitions without vacuum and an extra photon on emission.
    #[test]
    fn vacuum_switch_preserves_induced_transitions_and_photon_number() {
        let mut s = atom();
        s.set_vacuum(false);
        s.launch();
        s.tick(0.7);
        assert_eq!(s.wave.pure_state(), Some(State::new(2, 1, 1)));
        s.tick(1000.0);
        assert_eq!(s.wave.dominant().n, 2);
        assert_eq!(s.emitted, 0);
        s.target_n = 1;
        s.launch();
        s.tick(0.7);
        assert_eq!(s.wave.pure_state(), Some(State::GROUND));
        assert_eq!(s.stimulated, 1);
        assert_eq!(s.photons.len(), 2);
    }
    /// Verify the cascade after vacuum enabling and cancel decay when the electron is removed.
    #[test]
    fn enabling_vacuum_starts_decay_and_deleting_cancels_it() {
        let mut s = atom();
        s.set_vacuum(false);
        s.prepare(Wave::pure(State::new(4, 3, 3)));
        s.tick(1000.0);
        assert_eq!(s.wave.dominant().n, 4);
        s.set_vacuum(true);
        s.tick(1000.0);
        assert_eq!(s.wave.pure_state(), Some(State::GROUND));
        assert_eq!(s.emitted, 3);
        s.prepare(Wave::pure(State::new(3, 1, 0)));
        s.toggle_particle(false);
        s.tick(1000.0);
        assert_eq!(s.emitted, 3);
    }
    /// Verify circular transport, density preservation and paused cloud/clock immobility.
    #[test]
    fn animated_cloud_moves_preserves_density_and_pauses() {
        let mut s = atom();
        s.set_vacuum(false);
        s.prepare(Wave::pure(State::new(4, 3, 3)));
        s.count = 100;
        s.resample();
        let before = s.points.clone();
        s.tick(0.02);
        assert_ne!(before, s.points);
        for (a, b) in before.iter().zip(&s.points) {
            assert!((a.length() - b.length()).abs() < 1e-10);
            assert!(
                (s.wave.evaluate(*a).0.norm_sqr() - s.wave.evaluate(*b).0.norm_sqr()).abs() < 1e-12
            );
        }
        s.playing = false;
        let time = s.time;
        let before = s.points.clone();
        s.launch();
        s.tick(50.0);
        assert_eq!(s.time, time);
        assert_eq!(s.points, before);
        assert_eq!(s.photons.last().unwrap().age, 0.0);
    }
    /// Verify stationary Schrödinger 1s and independent animation disabling.
    #[test]
    fn zero_current_cloud_does_not_move_and_flow_toggle_stops_motion() {
        let mut s = atom();
        s.count = 100;
        s.resample();
        let before = s.points.clone();
        s.tick(0.02);
        assert_eq!(s.points, before);
        s.prepare(Wave::pure(State::new(3, 2, -2)));
        s.set_vacuum(false);
        s.resample();
        s.flow = false;
        let before = s.points.clone();
        s.tick(0.02);
        assert_eq!(s.points, before);
    }

    /// Reach 4f through sequential absorption without directly preparing the target.
    #[test]
    fn reach_4f_by_three_absorbed_photons_without_preparing_it() {
        let mut s = atom();
        s.set_vacuum(false);
        s.route_target = State::new(4, 3, 3);
        let path = s.model.photon_path(State::GROUND, s.route_target).unwrap();
        assert_eq!(
            path,
            vec![
                State::GROUND,
                State::new(2, 1, 1),
                State::new(3, 2, 2),
                State::new(4, 3, 3)
            ]
        );
        for target in path.into_iter().skip(1) {
            s.launch_next();
            assert_eq!(s.polarization, 1);
            assert_eq!(s.photons.iter().filter(|p| p.incoming).count(), 1);
            s.launch_next();
            assert_eq!(s.photons.iter().filter(|p| p.incoming).count(), 1);
            s.tick(0.7);
            assert_eq!(s.wave.pure_state(), Some(target));
        }
        assert_eq!(s.emitted, 0);
    }

    /// Reach 5g with four absorptions; verify stimulated return and spontaneous cascade.
    #[test]
    fn fifth_shell_photon_route_stimulated_emission_and_cascade() {
        let mut s = atom();
        s.set_vacuum(false);
        s.route_target = State::new(5, 4, 4);
        let path = s.model.photon_path(State::GROUND, s.route_target).unwrap();
        assert_eq!(path.len(), 5);
        for (n, target) in path.into_iter().enumerate().skip(1) {
            assert_eq!(target, State::new(n + 1, n, n as i32));
            s.launch_next();
            s.tick(0.7);
            assert_eq!(s.wave.pure_state(), Some(target));
        }
        assert_eq!(s.emitted, 0);
        s.target_n = 4;
        s.polarization = 1;
        s.launch();
        s.tick(0.7);
        assert_eq!(s.wave.pure_state(), Some(State::new(4, 3, 3)));
        assert_eq!(s.stimulated, 1);
        assert_eq!(s.emitted, 1);
        // Separate preparation checks the full vacuum cascade from the fifth shell's top.
        s.prepare(Wave::pure(State::new(5, 4, 4)));
        s.set_vacuum(true);
        s.radiation(1e18);
        assert_eq!(s.wave.pure_state(), Some(State::GROUND));
        assert_eq!(s.emitted, 5);
    }

    /// Verify auto fit as the cube grows/shrinks and manual zoom preservation between transitions.
    #[test]
    fn auto_fit_tracks_cube_size_without_overwriting_manual_camera() {
        let mut s = Sandbox {
            auto_fit: true,
            ..Default::default()
        };
        let angles = (s.yaw, s.pitch);
        s.prepare(Wave::pure(State::new(5, 4, 4)));
        s.update_auto_fit();
        assert_eq!(s.camera_extent, 100.0);
        assert_eq!(s.zoom, 1.0);
        s.zoom = 2.5;
        s.update_auto_fit();
        assert_eq!(s.zoom, 2.5);
        s.prepare(Wave::pure(State::new(5, 1, 0)));
        s.update_auto_fit();
        assert_eq!(s.zoom, 2.5);
        s.prepare(Wave::ground());
        s.update_auto_fit();
        assert_eq!(s.camera_extent, 16.0);
        assert_eq!(s.zoom, 1.0);
        assert_eq!((s.yaw, s.pitch), angles);
        s.auto_fit = false;
        s.zoom = 1.7;
        s.prepare(Wave::pure(State::new(5, 4, 4)));
        s.update_auto_fit();
        assert_eq!(s.camera_extent, 16.0);
        assert_eq!(s.zoom, 1.7);
    }

    /// Verify lifetime scale and explanations for stable/slow states.
    #[test]
    fn automatic_clock_rescales_lifetimes_but_not_probabilities() {
        let mut s = atom();
        for state in State::all() {
            s.prepare(Wave::pure(state));
            let gamma = s.model.rates[state.index()];
            if gamma > 0.0 {
                assert!((gamma * s.physical_units_per_second() - 1.0 / 6.0).abs() < 1e-12);
                assert!(s.jump_at.is_finite());
            } else {
                assert!(s.jump_at.is_infinite());
            }
        }
        s.prepare(Wave::pure(State::new(2, 1, 0)));
        assert!(s.zero_current());
        assert!(s.flow_status().contains("j=0"));
        s.clock = Clock::Atomic;
        assert!(s.decay_status().contains("too slow"));
        s.prepare(Wave::pure(State::new(2, 0, 0)));
        assert!(s.decay_status().contains("Two-photon"));
        s.prepare(Wave::ground());
        assert!(s.decay_status().contains("ground"));
    }

    /// Recognize real stationary combinations up to an overall phase.
    #[test]
    fn real_orbitals_have_zero_current_but_coherent_beating_does_not() {
        let mut s = atom();
        let a = State::new(4, 2, 1);
        let b = State::new(4, 2, -1);
        let mut real = Wave::coherent(a, b);
        real.c[a.index()] *= -1.0;
        s.prepare(real);
        assert!(s.zero_current());
        s.wave.evolve(1e6, &s.model.rates, false);
        assert!(s.zero_current());
        s.prepare(Wave::pure(a));
        assert!(!s.zero_current());
        s.prepare(Wave::coherent(State::GROUND, State::new(2, 1, 0)));
        assert!(!s.zero_current());
    }
}
#[cfg(test)]
mod performance {
    use super::*;
    /// Manual transport/resampling/current microbenchmark with 22,000 points.
    /// Run separately with `--ignored --nocapture`; no fixed performance thresholds are asserted.
    #[test]
    #[ignore = "manual benchmark, run with --ignored --nocapture"]
    fn cloud_profile() {
        use std::time::Instant;
        for (name, wave) in [
            ("real 3d", Wave::real_orbital(State::new(3, 2, 2), false)),
            (
                "coherent",
                Wave::coherent(State::GROUND, State::new(2, 1, 0)),
            ),
        ] {
            let mut sim = Sandbox {
                vacuum: false,
                current: CurrentModel::Pauli,
                clock: Clock::Atomic,
                ..Default::default()
            };
            sim.prepare(wave);
            let t = Instant::now();
            sim.resample();
            let sample = t.elapsed();
            let mut transport = 0.0;
            let mut sampling = 0.0;
            let mut shading = 0.0;
            for _ in 0..3 {
                let t = Instant::now();
                sim.tick(1.0 / 30.0);
                transport += t.elapsed().as_secs_f64();
                let t = Instant::now();
                sim.resample();
                sampling += t.elapsed().as_secs_f64();
                let a = sim.wave.active();
                let field = physics::Field::new(&a, sim.current, sim.spin);
                let t = Instant::now();
                for p in &sim.points {
                    std::hint::black_box(field.evaluate(*p));
                }
                shading += t.elapsed().as_secs_f64();
            }
            println!(
                "{name}: initial sample {:.2} ms; tick {:.2} ms; resample {:.2} ms; shading {:.2} ms (22000 points)",
                sample.as_secs_f64() * 1000.0,
                transport * 1000.0 / 3.0,
                sampling * 1000.0 / 3.0,
                shading * 1000.0 / 3.0
            );
        }
    }
}

#[cfg(test)]
mod playback_ui_tests {
    use super::*;
    #[test]
    fn restart_keeps_wave_camera_and_playback_settings() {
        let mut sim = Sandbox {
            time: 12.0,
            emitted: 3,
            stimulated: 2,
            zoom: 2.5,
            speed: 4.0,
            playing: false,
            ..Default::default()
        };
        let wave = sim.wave.c;
        sim.restart();
        assert_eq!(sim.time, 0.0);
        assert_eq!(sim.emitted, 0);
        assert_eq!(sim.stimulated, 0);
        assert_eq!(sim.wave.c, wave);
        assert_eq!(sim.zoom, 2.5);
        assert_eq!(sim.speed, 4.0);
        assert!(!sim.playing);
        assert!(sim.jump_at.is_infinite());
    }
}
