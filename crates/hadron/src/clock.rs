//! Physical decay clocks are separate from illustrative color-flow animation seconds.
#[cfg(test)]
use crate::meson_decay::MesonMode;
use crate::{decay::ProductKind, model::Hadron};
use rand::{Rng, SeedableRng, rngs::StdRng};

/// Planck constant in MeV·s: total width gives τ = ℏ/Γ.
const HBAR: f64 = 6.582_119_569e-22;

/// Mean proper lifetime. None denotes a stable particle in this model.
/// Mesons: nominal PDG 2024 values, rpp2024-sum-mesons.pdf.
/// Broad f₀ and a₀ use the width-range midpoint, not an exact measurement.
pub(crate) fn lifetime(kind: ProductKind, long_kaon: bool) -> Option<f64> {
    if let Some(baryon) = kind.baryon() {
        let s = baryon.state();
        return s.lifetime.or_else(|| s.width.map(|w| HBAR / w));
    }
    Some(match kind {
        ProductKind::Tau | ProductKind::Antitau => 290.3e-15,
        ProductKind::Muon | ProductKind::Antimuon => 2.196_981_1e-6,
        ProductKind::Meson(m) => match m.state().key {
            "pi+" | "pi-" => 2.6033e-8,
            "pi0" => 8.43e-17,
            "K+" | "K-" => 1.2380e-8,
            "K0" | "Kbar0" => {
                if long_kaon {
                    51.16e-9
                } else {
                    0.08954e-9
                }
            }
            "eta" => HBAR / 0.00131,
            "eta^'" => HBAR / 0.188,
            "rho0" => HBAR / 147.4,
            "rho+" | "rho-" => HBAR / 149.1,
            "omega" => HBAR / 8.68,
            "phi" => HBAR / 4.249,
            "sigma" => HBAR / 550.0,
            "K^*(892)+" | "K^*(892)-" => HBAR / 51.4,
            "K^*(892)0" | "Kbar^*(892)0" => HBAR / 47.3,
            "a_0(980)+" | "a_0(980)0" | "a_0(980)-" => HBAR / 75.0,
            _ => return None,
        },
        _ => return None,
    })
}

/// Quick-scale button: one screen second corresponds to the example's τ.
/// A category has no universal τ, so name a representative carrier.
#[derive(Clone, Copy)]
pub(crate) struct TimePreset {
    pub name: &'static str,
    pub key: Option<&'static str>,
    pub long_kaon: bool,
}
impl TimePreset {
    /// Real-time scale or a representative process τ from the catalog.
    pub fn log_rate(self) -> f64 {
        self.key
            .and_then(ProductKind::from_key)
            .and_then(|kind| lifetime(kind, self.long_kaon))
            .map_or(0.0, f64::log10)
    }
    /// The full example label explains which physical process sets the scale.
    pub fn description(self) -> String {
        self.key.and_then(ProductKind::from_key).map_or_else(
            || physbox_common::tr!("1:1 · one physical second per second").into(),
            |kind| {
                format!(
                    "{} · {} · {}",
                    physbox_common::i18n::translate(self.name),
                    kind.name(),
                    duration(10.0_f64.powf(self.log_rate()))
                )
            },
        )
    }
}
/// Quick presets cover short resonances, EM and a wide range of weak decays.
pub(crate) const TIME_PRESETS: [TimePreset; 10] = [
    TimePreset {
        name: "1:1",
        key: None,
        long_kaon: false,
    },
    TimePreset {
        name: "Strong",
        key: Some("Delta(1232)++"),
        long_kaon: false,
    },
    TimePreset {
        name: "EM",
        key: Some("pi0"),
        long_kaon: false,
    },
    TimePreset {
        name: "Weak",
        key: Some("Lambda0"),
        long_kaon: false,
    },
    TimePreset {
        name: "π±",
        key: Some("pi+"),
        long_kaon: false,
    },
    TimePreset {
        name: "μ±",
        key: Some("mu-"),
        long_kaon: false,
    },
    TimePreset {
        name: "τ±",
        key: Some("tau-"),
        long_kaon: false,
    },
    TimePreset {
        name: "Kₛ",
        key: Some("K0"),
        long_kaon: false,
    },
    TimePreset {
        name: "Kₗ",
        key: Some("K0"),
        long_kaon: true,
    },
    TimePreset {
        name: "Neutron",
        key: Some("n"),
        long_kaon: false,
    },
];

/// Sample the exponential law; flavor K⁰ uses an equal Kₛ/Kₗ mixture (no CP violation).
pub(crate) fn sample(kind: ProductKind, gamma: f64, rng: &mut StdRng) -> (f64, bool) {
    let long = rng.random::<bool>();
    let delay = lifetime(kind, long).map_or(f64::INFINITY, |tau| {
        -tau * gamma.max(1.0) * rng.random_range(f64::EPSILON..1.0_f64).ln()
    });
    (delay, long)
}

/// A specified neutral-kaon channel uses its Kₛ/Kₗ component's lifetime.
pub(crate) fn sample_selected(
    kind: ProductKind,
    gamma: f64,
    choices: &crate::branching::Choices,
    rng: &mut StdRng,
) -> (f64, bool) {
    if let Some(i) = choices.get(kind)
        && let Some(b) = crate::branching::branches(kind).get(i)
        && let crate::branching::Mode::Meson(m) = b.mode
        && m.via != "-"
    {
        let long = m.via == "K_L";
        return (
            -lifetime(kind, long).unwrap()
                * gamma.max(1.0)
                * rng.random_range(f64::EPSILON..1.0_f64).ln(),
            long,
        );
    }
    sample(kind, gamma, rng)
}

/// Sample a free-meson channel by PDG weights within the selected component.
#[cfg(test)]
pub(crate) fn meson_mode(meson: crate::baryon::Meson, long: bool) -> Option<&'static MesonMode> {
    match crate::branching::choose(
        ProductKind::Meson(meson),
        long,
        None,
        &mut StdRng::seed_from_u64(91),
    )? {
        crate::branching::Mode::Meson(m) => Some(m),
        _ => None,
    }
}

/// Completed-event marker: time and reaction survive the parent's disappearance.
pub struct TimedDecay {
    pub time: f64,
    pub physical: bool,
    /// Physical-clock coordinate; illustrative events are instantaneous on this scale.
    pub clock_time: f64,
    pub record: crate::decay::DecayRecord,
}

/// Real experimental seconds and the hidden random deadline of the next primary transition.
pub struct Clock {
    pub enabled: bool,
    pub auto_fit: bool,
    pub pause_on_decay: bool,
    auto_due: f64,
    auto_remaining: f64,
    auto_event: usize,
    auto_goal: f64,
    auto_speed: f64,
    /// log₁₀ physical seconds per playback second at ×1 speed.
    pub log_rate: f64,
    /// Desired mean screen wait for Auto, in seconds.
    pub target_seconds: f64,
    pub elapsed: f64,
    pub born: f64,
    kind: Option<ProductKind>,
    due: f64,
    long: bool,
    active: bool,
    rng: StdRng,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_fit: false,
            pause_on_decay: false,
            auto_due: f64::NAN,
            auto_remaining: 0.0,
            auto_event: usize::MAX,
            auto_goal: 0.0,
            auto_speed: 0.0,
            log_rate: 0.0,
            target_seconds: 10.0,
            elapsed: 0.0,
            born: 0.0,
            kind: None,
            due: f64::INFINITY,
            long: false,
            active: false,
            rng: StdRng::seed_from_u64(0xC10C_8100),
        }
    }
}

impl Clock {
    /// New preparation resets the experiment while preserving clock mode.
    pub fn reset(&self, generation: u32) -> Self {
        Self {
            enabled: self.enabled,
            auto_fit: self.auto_fit,
            pause_on_decay: self.pause_on_decay,
            log_rate: self.log_rate,
            target_seconds: self.target_seconds,
            rng: StdRng::seed_from_u64(0xC10C_8100 ^ u64::from(generation)),
            ..Self::default()
        }
    }
    /// Return the physically tracked parent, not an already vanished meson.
    pub(crate) fn primary(sim: &Hadron) -> Option<ProductKind> {
        if let Some(m) = sim.meson {
            sim.meson_decay.is_none().then_some(ProductKind::Meson(m))
        } else {
            sim.shows_baryon()
                .then_some(ProductKind::Baryon(sim.species()))
        }
    }
    /// Tracked-baryon recoil dilates its laboratory lifetime to γτ.
    fn gamma(sim: &Hadron) -> f64 {
        sim.event
            .as_ref()
            .map_or(1.0, |e| {
                e.tracked_four().energy / sim.species().state().mass
            })
            .max(1.0)
    }
    fn sync(&mut self, sim: &Hadron, restart: bool) {
        let kind = Self::primary(sim);
        if restart || kind != self.kind {
            self.kind = kind;
            self.born = self.elapsed;
            let (delay, long) = kind.map_or((f64::INFINITY, false), |k| {
                sample_selected(k, Self::gamma(sim), &sim.decay_choices, &mut self.rng)
            });
            self.due = self.elapsed + delay;
            self.long = long;
        }
    }
    /// Mean lifetime and current age are guides, not promised decay times.
    pub fn mean(&self, sim: &Hadron) -> Option<f64> {
        let kind = Self::primary(sim)?;
        if let ProductKind::Meson(m) = kind
            && crate::kaon::KaonFlavor::of(m).is_some()
        {
            return if let Some(long) =
                crate::branching::component(kind, sim.decay_choices.get(kind))
            {
                lifetime(kind, long).map(|tau| tau * Self::gamma(sim))
            } else {
                Some(0.5 * (51.16e-9 + 0.08954e-9))
            };
        }
        lifetime(kind, false).map(|tau| tau * Self::gamma(sim))
    }
    /// Primary decaying object, or an unstable product after it disappears.
    pub fn fitting_target(&self, sim: &Hadron) -> Option<(ProductKind, f64)> {
        let primary = Self::primary(sim).zip(self.mean(sim));
        primary
            .into_iter()
            .chain(
                sim.outgoing
                    .iter()
                    .filter_map(|f| f.mean_lifetime().map(|tau| (f.product.kind, tau))),
            )
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Fit the scale to mean τ without inspecting the hidden random deadline.
    /// Account for current playback speed so the target means screen seconds.
    pub fn fitted_rate(&self, sim: &Hadron) -> Option<f64> {
        let (_, tau) = self.fitting_target(sim)?;
        let rate =
            (tau / (self.target_seconds.clamp(5.0, 15.0) * sim.speed.clamp(0.25, 4.0))).log10();
        rate.is_finite().then_some(rate.clamp(-30.0, 4.0))
    }
    /// Schedule a screen wait without changing physical event time or channel.
    fn pace_event(&mut self, sim: &Hadron, next: f64) {
        if !self.auto_fit || !next.is_finite() {
            return;
        }
        if self.auto_due != next
            || self.auto_event != sim.timeline.len()
            || self.auto_goal != self.target_seconds
            || self.auto_speed != sim.speed
        {
            self.auto_due = next;
            self.auto_event = sim.timeline.len();
            self.auto_goal = self.target_seconds;
            self.auto_speed = sim.speed;
            self.auto_remaining = self.target_seconds.clamp(5.0, 15.0);
            let delta = (next - self.elapsed).max(0.0);
            if delta > 0.0 {
                self.log_rate = (delta / (self.auto_remaining * sim.speed))
                    .log10()
                    .clamp(-30.0, 4.0);
            }
        }
    }
    /// Process primary and secondary events chronologically.
    /// Geometric speeds are intentionally illustrative; slowing flight does not change τ.
    pub fn advance(&mut self, sim: &mut Hadron, seconds: f64) {
        let restart = self.enabled != self.active;
        // Starting physical clocks resets time to zero. This also preserves precision
        // for 10⁻²³ s after long manual observation in illustrative seconds.
        if restart && self.enabled && sim.timeline.is_empty() {
            self.elapsed = 0.0;
            self.born = 0.0;
        }
        self.sync(sim, restart);
        if !self.due.is_finite()
            && let Some(kind) = self.kind
            && sim.decay_choices.get(kind).is_some()
            && lifetime(kind, false).is_some()
        {
            let (delay, long) =
                sample_selected(kind, Self::gamma(sim), &sim.decay_choices, &mut self.rng);
            self.due = self.elapsed + delay;
            self.long = long;
        }
        if let Some(kind) = self.kind
            && let Some(i) = sim.decay_choices.get(kind)
            && let Some(branch) = crate::branching::branches(kind).get(i)
            && let crate::branching::Mode::Meson(m) = branch.mode
            && m.via != "-"
            && self.long != (m.via == "K_L")
        {
            self.long = m.via == "K_L";
            let tau = lifetime(kind, self.long).unwrap();
            self.due = self.elapsed
                - tau * Self::gamma(sim) * self.rng.random_range(f64::EPSILON..1.0_f64).ln();
        }
        self.active = self.enabled;
        for flight in &mut sim.outgoing {
            flight.set_boundary(sim.exit_policy, sim.exit_delay);
            flight.configure_selected(
                self.enabled,
                restart,
                self.elapsed,
                sim.time,
                &mut self.rng,
                &sim.decay_choices,
            );
        }
        let mut screen_budget = seconds;
        if !self.enabled {
            return;
        }
        // The finite catalog cascade is acyclic by mass. A budget guards frames against bad data.
        for _ in 0..256 {
            let secondary = sim
                .outgoing
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.physical_due().total_cmp(&b.1.physical_due()))
                .map(|(i, f)| (i, f.physical_due()));
            let next = self.due.min(secondary.map_or(f64::INFINITY, |s| s.1));
            if !next.is_finite() {
                if self.fitting_target(sim).is_some() {
                    self.elapsed += screen_budget * sim.speed * 10.0_f64.powf(self.log_rate);
                }
                return;
            }
            let delta = (next - self.elapsed).max(0.0);
            let cost = if self.auto_fit {
                self.pace_event(sim, next);
                self.auto_remaining
            } else {
                delta / (sim.speed * 10.0_f64.powf(self.log_rate))
            };
            if screen_budget < cost {
                if self.auto_fit {
                    self.elapsed += delta * (screen_budget / cost);
                    self.auto_remaining -= screen_budget;
                } else {
                    self.elapsed += screen_budget * sim.speed * 10.0_f64.powf(self.log_rate);
                }
                return;
            }
            screen_budget = (screen_budget - cost).max(0.0);
            self.elapsed = next;
            if let Some((index, _)) = secondary.filter(|s| s.1 <= self.due) {
                let old = sim.outgoing.swap_remove(index);
                let snapshot = old.snapshot(sim.time, physbox_common::tr!("Decayed"));
                let (origin, parent, momentum) = (
                    snapshot.position,
                    snapshot.id,
                    snapshot.product.four.momentum,
                );
                sim.past_particles.push(snapshot);
                if let Some(record) = old.emit_physical(sim.time, &mut sim.outgoing) {
                    sim.physical_event_time = Some(self.elapsed);
                    sim.record_decay_at(record, origin, parent, momentum);
                    sim.physical_event_time = None;
                }
                // Daughter clocks start at the physical vertex, including γτ dilation.
            } else {
                if let Some(kind) = self.kind {
                    if let Some(mode) = crate::branching::choose(
                        kind,
                        self.long,
                        sim.decay_choices.get(kind),
                        &mut self.rng,
                    ) {
                        sim.physical_event_time = Some(self.elapsed);
                        match mode {
                            crate::branching::Mode::Meson(m) => sim.decay_meson(m),
                            crate::branching::Mode::Baryon(m) => sim.start_baryon_decay(m, false),
                            crate::branching::Mode::Neutron(c) => sim.decay_neutron(c),
                            _ => {}
                        }
                        sim.physical_event_time = None;
                    } else {
                        // Do not treat unknown branching fractions as equally probable.
                        self.due = f64::INFINITY;
                        break;
                    }
                }
                self.sync(sim, true);
            }
            for flight in &mut sim.outgoing {
                flight.set_boundary(sim.exit_policy, sim.exit_delay);
                flight.configure_selected(
                    true,
                    false,
                    self.elapsed,
                    sim.time,
                    &mut self.rng,
                    &sim.decay_choices,
                );
            }
            let next_due = self.due.min(
                sim.outgoing
                    .iter()
                    .map(|f| f.physical_due())
                    .fold(f64::INFINITY, f64::min),
            );
            self.pace_event(sim, next_due);
            if self.pause_on_decay {
                sim.pause_at_decay();
                return;
            }
        }
    }
}

/// Compact unit label that preserves very small times.
pub fn duration(seconds: f64) -> String {
    if seconds == 0.0 {
        physbox_common::tr!("0 s").into()
    } else if seconds >= 1.0 {
        physbox_common::tr_format!("{seconds:.3} s")
    } else if seconds >= 1e-3 {
        physbox_common::tr_format!("{:.3} ms", seconds * 1e3)
    } else if seconds >= 1e-6 {
        physbox_common::tr_format!("{:.3} μs", seconds * 1e6)
    } else if seconds >= 1e-9 {
        physbox_common::tr_format!("{:.3} ns", seconds * 1e9)
    } else {
        physbox_common::tr_format!("{seconds:.2e} s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baryon::Baryon;
    use crate::{
        baryon::Meson,
        decay::{FourMomentum, Product},
        outgoing::Outgoing,
        reaction::Force,
    };
    use bevy::math::DVec3;

    #[test]
    fn pause_and_continuous_auto_preserve_each_step_of_a_pion_chain() {
        let mut sim = Hadron::default();
        let kind = ProductKind::from_key("pi+").unwrap();
        let ProductKind::Meson(m) = kind else {
            panic!()
        };
        sim.prepare_meson(m);
        sim.decay_choices.set(kind, Some(0));
        sim.clock.enabled = true;
        sim.clock.auto_fit = true;
        sim.clock.pause_on_decay = true;
        sim.clock.target_seconds = 5.0;
        sim.tick(100.0);
        assert_eq!(sim.timeline.len(), 1);
        assert!(!sim.playing);
        assert!(sim.outgoing.iter().all(|f| f.sample(sim.time).is_some()));
        let first = sim.clock.elapsed;
        sim.playing = true;
        sim.tick(4.9);
        assert_eq!(sim.timeline.len(), 1);
        assert!(sim.clock.elapsed > first);
        sim.tick(0.2);
        assert_eq!(sim.timeline.len(), 2);
        assert!(!sim.playing);
        assert_eq!(sim.clock.elapsed, sim.timeline[1].time);
    }

    #[test]
    fn continuous_auto_spends_the_frame_in_each_new_scale() {
        let mut sim = Hadron::default();
        let ProductKind::Meson(m) = ProductKind::from_key("pi+").unwrap() else {
            panic!()
        };
        sim.prepare_meson(m);
        sim.decay_choices.set(ProductKind::Meson(m), Some(0));
        sim.clock.enabled = true;
        sim.clock.auto_fit = true;
        sim.clock.target_seconds = 5.0;
        sim.tick(5.1);
        assert_eq!(sim.timeline.len(), 1);
        sim.tick(4.8);
        assert_eq!(sim.timeline.len(), 1);
        sim.tick(0.2);
        assert_eq!(sim.timeline.len(), 2);
        let end = sim.clock.elapsed;
        sim.tick(100.0);
        assert_eq!(sim.clock.elapsed, end);
    }

    #[test]
    fn forced_channels_and_timeline_survive_primary_and_secondary_decays() {
        let mut sim = Hadron::default();
        let kind = ProductKind::from_key("pi+").unwrap();
        let ProductKind::Meson(m) = kind else {
            panic!()
        };
        sim.prepare_meson(m);
        sim.decay_choices.set(kind, Some(0));
        sim.clock.enabled = true;
        sim.clock.log_rate = -6.0;
        sim.tick(1.0);
        assert!(sim.meson_decay.is_some());
        assert!(
            sim.outgoing
                .iter()
                .any(|f| f.product.kind == ProductKind::Antimuon)
        );
        assert_eq!(sim.timeline.len(), 1);
        assert!(sim.clock.elapsed > sim.timeline[0].time);
        sim.clock.log_rate = -3.0;
        sim.tick(1.0);
        assert_eq!(sim.timeline.len(), 2);
        assert!(sim.timeline.iter().all(|e| e.physical));
        assert!(sim.timeline[1].time > sim.timeline[0].time);
        assert_eq!(sim.clock.elapsed, sim.timeline[1].time);
        sim.decay_history.clear();
        sim.tick(100.0);
        assert_eq!(sim.timeline.len(), 2);
        assert_eq!(sim.clock.elapsed, sim.timeline[1].time);

        sim.prepare_meson(m);
        sim.decay_choices.set(kind, Some(1));
        sim.tick(1.0);
        assert_eq!(sim.timeline.len(), 1);
        assert_eq!(
            sim.timeline[0].record.daughters,
            vec![ProductKind::Positron, ProductKind::Neutrino]
        );
        assert_eq!(sim.clock.elapsed, sim.timeline[0].time);
    }

    #[test]
    fn every_forced_tau_branch_conserves_momentum_and_records_the_actual_channel() {
        use crate::{branching, decay::FourMomentum};
        for kind in [ProductKind::Tau, ProductKind::Antitau] {
            for i in 0..branching::branches(kind).len() {
                let mut sim = Hadron::default();
                sim.add_lepton(kind);
                let parent = sim.outgoing[0].product.four;
                sim.decay_choices.set(kind, Some(i));
                sim.clock.enabled = true;
                // Charged π and μ survive longer than a frame; π⁰ may continue the chain immediately.
                sim.clock.log_rate = -10.0;
                sim.tick(0.1);
                assert!(!sim.timeline.is_empty());
                let expected = branching::branches(kind)[i].mode.record(kind).daughters;
                assert_eq!(sim.timeline[0].record.daughters, expected);
                let total =
                    sim.outgoing
                        .iter()
                        .fold(FourMomentum::rest(0.0), |a, f| FourMomentum {
                            energy: a.energy + f.product.four.energy,
                            momentum: a.momentum + f.product.four.momentum,
                        });
                assert!((total.energy - parent.energy).abs() < 1e-7);
                assert!((total.momentum - parent.momentum).length() < 1e-7);
            }
        }
    }

    #[test]
    fn selected_kaon_component_controls_lifetime_and_auto_scale() {
        let mut sim = Hadron::default();
        let kind = ProductKind::from_key("K0").unwrap();
        let ProductKind::Meson(m) = kind else {
            panic!()
        };
        sim.prepare_meson(m);
        for (i, branch) in crate::branching::branches(kind).iter().enumerate() {
            let crate::branching::Mode::Meson(mode) = branch.mode else {
                panic!()
            };
            sim.decay_choices.set(kind, Some(i));
            let tau = lifetime(kind, mode.via == "K_L").unwrap();
            assert_eq!(sim.clock.mean(&sim), Some(tau));
            let rate = sim.clock.fitted_rate(&sim).unwrap();
            assert!((tau / 10_f64.powf(rate) - sim.clock.target_seconds).abs() < 1e-10);
        }
    }

    #[test]
    fn free_neutron_product_decays_instead_of_silently_disappearing() {
        use crate::{
            decay::{FourMomentum, Product},
            outgoing::Outgoing,
        };
        let mut sim = Hadron::default();
        sim.outgoing.push(Outgoing::new(
            Product {
                kind: ProductKind::Neutron,
                four: FourMomentum::rest(ProductKind::Neutron.mass()),
            },
            DVec3::ZERO,
            DVec3::ZERO,
            0.0,
            0,
        ));
        sim.decay_choices.set(ProductKind::Neutron, Some(0));
        sim.clock.enabled = true;
        sim.clock.log_rate = 4.0;
        sim.tick(1.0);
        assert_eq!(sim.timeline.len(), 1);
        assert_eq!(sim.timeline[0].record.parent, ProductKind::Neutron);
        assert!(
            sim.outgoing
                .iter()
                .any(|p| p.product.kind == ProductKind::Proton)
        );
        assert!(
            sim.outgoing
                .iter()
                .any(|p| p.product.kind == ProductKind::Electron)
        );
        assert_eq!(sim.clock.elapsed, sim.timeline[0].time);
    }

    #[test]
    fn unmeasured_unstable_products_are_not_removed_or_reported_as_stable() {
        use crate::{
            decay::{FourMomentum, Product},
            outgoing::Outgoing,
        };
        let mut sim = Hadron::default();
        let kind = ProductKind::from_key("Xi(1950)0").unwrap();
        sim.outgoing.push(Outgoing::new(
            Product {
                kind,
                four: FourMomentum::rest(kind.mass()),
            },
            DVec3::ZERO,
            DVec3::ZERO,
            0.0,
            0,
        ));
        sim.clock.enabled = true;
        sim.tick(1.0);
        assert_eq!(sim.outgoing.len(), 1);
        assert!(sim.timeline.is_empty());
        assert!(sim.clock.fitting_target(&sim).is_some());
        assert_eq!(sim.clock.elapsed, 1.0);
    }

    #[test]
    fn lifetimes_cover_the_catalog_and_widths_have_the_right_units() {
        assert!(lifetime(ProductKind::Proton, false).is_none());
        assert!((lifetime(ProductKind::Neutron, false).unwrap() - 878.347449551).abs() < 1e-9);
        let delta = Baryon::from_key("Delta(1232)++").unwrap();
        assert_eq!(
            lifetime(ProductKind::Baryon(delta), false),
            Some(HBAR / delta.state().width.unwrap())
        );
        for m in include_str!("../data/mesons.tsv")
            .lines()
            .skip(1)
            .map(|l| Meson::from_key(l.split('\t').next().unwrap()).unwrap())
        {
            assert!(
                lifetime(ProductKind::Meson(m), false).is_some(),
                "{}",
                m.state().key
            );
        }
    }
    #[test]
    fn exponential_sampling_matches_mean_survival_and_time_dilation() {
        let kind = ProductKind::Muon;
        let tau = lifetime(kind, false).unwrap();
        let mut rng = StdRng::seed_from_u64(91);
        let mut total = 0.0;
        let mut survived = 0;
        for _ in 0..40000 {
            let delay = sample(kind, 3.0, &mut rng).0;
            total += delay;
            survived += usize::from(delay > 3.0 * tau);
        }
        assert!((total / 40000.0 / (3.0 * tau) - 1.0).abs() < 0.02);
        assert!((survived as f64 / 40000.0 - (-1.0_f64).exp()).abs() < 0.01);
        let mut rest = Outgoing::new(
            Product {
                kind,
                four: FourMomentum::rest(kind.mass()),
            },
            DVec3::ZERO,
            DVec3::ZERO,
            0.0,
            0,
        );
        let mut moving = Outgoing::new(
            Product {
                kind,
                four: FourMomentum {
                    energy: 3.0 * kind.mass(),
                    momentum: DVec3::X * 8.0_f64.sqrt() * kind.mass(),
                },
            },
            DVec3::ZERO,
            DVec3::ZERO,
            0.0,
            0,
        );
        rest.configure_clock(true, false, 0.0, 0.0, &mut StdRng::seed_from_u64(17));
        moving.configure_clock(true, false, 0.0, 0.0, &mut StdRng::seed_from_u64(17));
        assert!((moving.physical_due() / rest.physical_due() - 3.0).abs() < 1e-12);
    }
    #[test]
    fn real_clock_is_frame_independent_and_pause_freezes_it() {
        let mut a = Hadron::default();
        a.prepare(Baryon::NEUTRON);
        a.clock.enabled = true;
        a.clock.log_rate = 4.0;
        let mut b = Hadron::default();
        b.prepare(Baryon::NEUTRON);
        b.clock.enabled = true;
        b.clock.log_rate = 4.0;
        a.tick(2.0);
        for _ in 0..20 {
            b.tick(0.1);
        }
        assert_eq!(a.clock.elapsed, b.clock.elapsed);
        assert_eq!(a.species(), Baryon::PROTON);
        assert_eq!(a.decay_history.len(), 1);
        assert_eq!(b.decay_history.len(), 1);
        assert_eq!(a.decay_history[0].force(), Force::Weak);
        b.playing = false;
        let time = b.clock.elapsed;
        b.tick(100.0);
        assert_eq!(b.clock.elapsed, time);
    }
    #[test]
    fn primary_and_secondary_decays_use_physical_not_animation_delays() {
        let mut sim = Hadron::default();
        sim.prepare_meson(Meson::from_key("pi+").unwrap());
        sim.clock.enabled = true;
        sim.clock.log_rate = -16.0;
        sim.tick(0.1);
        assert!(sim.meson_decay.is_none());
        sim.clock.log_rate = -8.0;
        for _ in 0..10000 {
            sim.tick(0.001);
            if sim.meson_decay.is_some() {
                break;
            }
        }
        assert!(sim.meson_decay.is_some());
        assert_eq!(
            sim.decay_history[0].parent,
            ProductKind::Meson(Meson::from_key("pi+").unwrap())
        );
        // Nearly freeze physical clocks while visible animation runs its course.
        sim.clock.log_rate = -20.0;
        for _ in 0..100 {
            sim.tick(0.1);
        }
        assert!(
            sim.outgoing
                .iter()
                .any(|f| f.product.kind == ProductKind::Antimuon)
        );
        sim.clock.log_rate = -4.0;
        sim.tick(1.0);
        assert!(
            sim.decay_history
                .iter()
                .any(|r| r.parent == ProductKind::Antimuon)
        );
        assert!(
            sim.past_particles
                .iter()
                .any(|p| p.product.kind == ProductKind::Antimuon)
        );
        sim.prepare_meson(Meson::from_key("pi0").unwrap());
        assert!(sim.decay_history.is_empty());
        assert!(sim.past_particles.is_empty());
        assert_eq!(sim.clock.elapsed, 0.0);
        assert!(sim.clock.enabled);
        sim.tick(0.1);
        assert_eq!(sim.decay_history[0].force(), Force::Electromagnetic);
        assert_eq!(
            sim.outgoing
                .iter()
                .filter(|p| p.product.kind == ProductKind::Photon)
                .count(),
            2
        );
    }
    #[test]
    fn resonance_clock_can_be_slowed_to_observe_a_strong_decay() {
        let mut sim = Hadron::default();
        sim.prepare(Baryon::from_key("Delta(1232)++").unwrap());
        sim.clock.enabled = true;
        sim.clock.log_rate = -25.0;
        sim.tick(0.1);
        assert!(sim.decay_history.is_empty());
        sim.clock.log_rate = -21.0;
        for _ in 0..30 {
            sim.tick(0.1);
        }
        assert_eq!(sim.species(), Baryon::PROTON);
        assert_eq!(sim.decay_history[0].force(), Force::Strong);
    }
    #[test]
    fn neutral_kaon_clock_samples_both_components_and_matching_channels() {
        let kind = ProductKind::Meson(Meson::from_key("K0").unwrap());
        let mut rng = StdRng::seed_from_u64(83);
        let mut long_count = 0;
        for _ in 0..20000 {
            long_count += usize::from(sample(kind, 1.0, &mut rng).1);
        }
        assert!((long_count as f64 / 20000.0 - 0.5).abs() < 0.015);
        if let ProductKind::Meson(m) = kind {
            assert_eq!(meson_mode(m, false).unwrap().via, "K_S");
            assert_eq!(meson_mode(m, true).unwrap().via, "K_L");
        }
    }
    #[test]
    fn enabling_after_manual_view_starts_precise_subatomic_clock() {
        let mut sim = Hadron::default();
        sim.prepare(Baryon::from_key("Delta(1232)++").unwrap());
        for _ in 0..100 {
            sim.tick(0.1);
        }
        sim.clock.log_rate = -25.0;
        sim.clock.enabled = true;
        sim.tick(0.1);
        assert!(sim.clock.elapsed < 1e-25);
        assert!(sim.decay_history.is_empty());
        sim.clock.enabled = false;
        sim.tick(0.1);
        let paused = sim.clock.elapsed;
        sim.tick(1.0);
        assert_eq!(sim.clock.elapsed, paused);
    }
    #[test]
    fn auto_scale_matches_requested_screen_lifetime_at_every_playback_speed() {
        for key in ["Delta(1232)++", "Lambda0", "n", "pi0", "pi+"] {
            let mut sim = Hadron::default();
            let kind = ProductKind::from_key(key).unwrap();
            if let Some(b) = kind.baryon() {
                sim.prepare(b);
            } else if let ProductKind::Meson(m) = kind {
                sim.prepare_meson(m);
            }
            for target in [5.0, 10.0, 15.0] {
                sim.clock.target_seconds = target;
                for speed in [0.25, 1.0, 4.0] {
                    sim.speed = speed;
                    let rate = sim.clock.fitted_rate(&sim).unwrap();
                    let screen = sim.clock.mean(&sim).unwrap() / (10.0_f64.powf(rate) * speed);
                    assert!(
                        (screen - target).abs() < 1e-10,
                        "{key} at {speed}: {screen}"
                    );
                }
            }
        }
    }
    #[test]
    fn fitting_does_not_resample_the_hidden_decay_and_goal_survives_preparation() {
        let mut sim = Hadron::default();
        sim.prepare(Baryon::NEUTRON);
        sim.clock.enabled = true;
        sim.tick(1e-6);
        let due = sim.clock.due;
        let born = sim.clock.born;
        sim.clock.target_seconds = 13.0;
        sim.clock.log_rate = sim.clock.fitted_rate(&sim).unwrap();
        assert_eq!(sim.clock.due, due);
        assert_eq!(sim.clock.born, born);
        sim.prepare(Baryon::from_key("Lambda0").unwrap());
        assert_eq!(sim.clock.target_seconds, 13.0);
        let mut stable = Hadron::default();
        assert!(stable.clock.fitted_rate(&stable).is_none());
        stable.outgoing.push(Outgoing::new(
            Product {
                kind: ProductKind::Muon,
                four: FourMomentum::rest(ProductKind::Muon.mass()),
            },
            DVec3::ZERO,
            DVec3::ZERO,
            0.0,
            0,
        ));
        assert_eq!(
            stable.clock.fitting_target(&stable).unwrap().0,
            ProductKind::Muon
        );
        assert!(
            (stable.outgoing[0].mean_lifetime().unwrap()
                / 10.0_f64.powf(stable.clock.fitted_rate(&stable).unwrap())
                - 10.0)
                .abs()
                < 1e-10
        );
    }
    #[test]
    fn characteristic_scales_are_distinct_and_come_from_catalog_lifetimes() {
        let rates: Vec<_> = TIME_PRESETS.iter().map(|p| p.log_rate()).collect();
        assert_eq!(rates[0], 0.0);
        for (i, r) in rates.iter().enumerate() {
            assert!(r.is_finite());
            assert!(!rates[..i].contains(r));
        }
        let tau = lifetime(ProductKind::Meson(Meson::from_key("pi0").unwrap()), false).unwrap();
        assert!((10.0_f64.powf(TIME_PRESETS[2].log_rate()) / tau - 1.0).abs() < 1e-12);
    }
}
