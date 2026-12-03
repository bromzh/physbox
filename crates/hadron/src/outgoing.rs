//! Free-product flights in the observation region and secondary decays.

use super::{
    decay::{DecayRecord, FourMomentum, Product, ProductKind, sample_products, two_body},
    meson_decay::MesonMode,
    model::Motion,
};
use bevy::math::DVec3;
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::f64::consts::TAU;

// Flight volume with room for a distant camera view.
const VIEW_RADIUS: f64 = 4.2;
const EXIT_FADE: f64 = 0.38;

/// Which products may disappear beyond the observation boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExitPolicy {
    All,
    #[default]
    Stable,
    Nobody,
}
impl ExitPolicy {
    pub const ALL: [Self; 3] = [Self::All, Self::Stable, Self::Nobody];
    pub fn name(self) -> &'static str {
        match self {
            Self::All => physbox_common::tr!("All particles"),
            Self::Stable => physbox_common::tr!("Stable particles only"),
            Self::Nobody => physbox_common::tr!("Nobody"),
        }
    }
}

/// Final particles of the primary meson or muon branch.
#[derive(Clone, Copy)]
enum DecayProducts {
    Meson(&'static MesonMode),
    Muon([ProductKind; 3]),
    Branch(crate::branching::Mode),
}

/// Scheduled secondary decay within the visible path segment.
struct FlightDecay {
    at: f64,
    products: DecayProducts,
}

impl FlightDecay {
    /// Flight duration/volume are chosen to reveal daughter separation.
    fn new(kind: ProductKind, start: f64) -> Option<Self> {
        use ProductKind::*;
        let (delay, products): (f64, _) = match kind {
            Meson(meson) => {
                let delay = match meson.pion_charge() {
                    Some(0) => 0.62,
                    Some(_) => 0.86,
                    None => 0.72,
                };
                (
                    delay,
                    DecayProducts::Meson(MesonMode::for_meson(meson).first()?),
                )
            }
            Tau => (
                1.0,
                DecayProducts::Muon([Muon, MuonAntineutrino, TauNeutrino]),
            ),
            Antitau => (
                1.0,
                DecayProducts::Muon([Antimuon, MuonNeutrino, TauAntineutrino]),
            ),
            Muon => (
                1.12,
                DecayProducts::Muon([Electron, Antineutrino, MuonNeutrino]),
            ),
            Antimuon => (
                1.12,
                DecayProducts::Muon([Positron, Neutrino, MuonAntineutrino]),
            ),
            _ => {
                crate::clock::lifetime(kind, false)?;
                let branch = crate::branching::branches(kind).first()?;
                (0.9, DecayProducts::Branch(branch.mode))
            }
        };
        Some(Self {
            at: start + delay,
            products,
        })
    }
}

/// A departed product retains its card without its cloud or scene hit-testing.
pub struct PastParticle {
    pub id: u64,
    pub product: Product,
    pub parent: u64,
    pub position: DVec3,
    pub status: &'static str,
}

/// One free product with exact kinematics and a finite screen trajectory.
pub struct Outgoing {
    pub product: Product,
    pub parent: u64,
    pub bank: usize,
    origin: DVec3,
    velocity: DVec3,
    observer: DVec3,
    start: f64,
    born: f64,
    identity: u64,
    exit: f64,
    decay: Option<FlightDecay>,
    physical: Option<f64>,
    real_clock: bool,
    selected: Option<usize>,
    long: bool,
    policy: ExitPolicy,
    exit_delay: f64,
}

impl Outgoing {
    /// Find the path to the spherical boundary independently of camera angle and zoom.
    pub fn new(product: Product, origin: DVec3, observer: DVec3, start: f64, index: usize) -> Self {
        let relative = product.four.velocity() - observer;
        let direction = relative.normalize_or_zero();
        let mut speed = 1.0 + 0.95 * relative.length();
        let decay = FlightDecay::new(product.kind, start);
        if let Some(decay) = &decay
            && direction != DVec3::ZERO
        {
            let radius: f64 = match decay.products {
                DecayProducts::Meson(_) => 1.35,
                DecayProducts::Muon(_) | DecayProducts::Branch(_) => 1.8,
            };
            // Even for inward flight, decay occurs after leaving the shell.
            // The outer boundary leaves path length for daughter clouds.
            let duration = decay.at - start;
            let near = radius.max(origin.length() + 0.15);
            let far = near.max(2.7);
            let min_speed = distance_to_boundary(origin, direction, near) / duration;
            let max_speed = distance_to_boundary(origin, direction, far) / duration;
            speed = speed.clamp(min_speed, max_speed);
        }
        let exit = start + distance_to_boundary(origin, direction, VIEW_RADIUS) / speed.max(1e-12);
        Self {
            product,
            parent: crate::inspection::ROOT_ID,
            bank: 9 + index % 3,
            origin,
            velocity: speed * direction,
            observer,
            start,
            born: start,
            identity: crate::inspection::FLIGHT_ID
                | ((start.to_bits().rotate_left(19)
                    ^ product.four.energy.to_bits()
                    ^ product.four.momentum.x.to_bits().rotate_left(7)
                    ^ product.four.momentum.y.to_bits().rotate_left(31)
                    ^ product.four.momentum.z.to_bits())
                    & ((1 << 56) - 1)),
            exit,
            decay,
            physical: None,
            real_clock: false,
            selected: None,
            long: false,
            policy: ExitPolicy::Stable,
            exit_delay: 0.0,
        }
    }

    /// Shift only visual animation that has not started, not physical clocks.
    pub fn reveal_at(&mut self, time: f64) {
        if self.start >= time {
            // A short visual separation distinguishes clouds when paused at a vertex.
            // Four-momenta, physical deadline and stable id do not change.
            let age = 0.18_f64.min(0.5 * (self.exit - self.start).max(0.0));
            let shift = self.start - time + age;
            self.start -= shift;
            self.exit -= shift;
            if let Some(d) = &mut self.decay {
                d.at -= shift;
            }
        }
    }
    /// Original birth time links the weak vertex independently of visual separation.
    pub fn birth_time(&self) -> f64 {
        self.born
    }
    /// Birth identifier is independent of vector index and subsequent frames.
    pub fn id(&self) -> u64 {
        self.identity
    }
    /// Visual release time distinguishes pending from departed products.
    pub fn start_time(&self) -> f64 {
        self.start
    }
    /// The initial vertex is available in the card before release animation.
    pub fn birth_position(&self) -> DVec3 {
        self.origin
    }
    /// Visible path portion and opacity. Cloud and label fade together.
    pub fn sample(&self, time: f64) -> Option<(Motion, f32)> {
        if time < self.start || self.finished(time) {
            return None;
        }
        let opacity = if !self.can_leave() {
            1.0
        } else {
            ((self.exit_at() - time) / EXIT_FADE).min(1.0) as f32
        };
        Some((self.motion(time), opacity))
    }

    /// Position along the illustrative trajectory at any flight time.
    fn motion(&self, time: f64) -> Motion {
        let age = time - self.start;
        if self.can_leave() && self.exit_delay > (self.exit - self.start) {
            return crate::flight_path::departing(
                self.origin,
                self.velocity,
                self.identity,
                age,
                self.exit_at() - self.start,
                VIEW_RADIUS,
            );
        }
        crate::flight_path::sample(
            self.origin,
            self.velocity,
            self.identity,
            age,
            !self.can_leave(),
            VIEW_RADIUS,
        )
    }

    /// Apply settings to already flying products without restarting clocks.
    pub fn set_boundary(&mut self, policy: ExitPolicy, delay: f64) {
        self.policy = policy;
        self.exit_delay = delay.max(0.0);
    }
    fn can_leave(&self) -> bool {
        match self.policy {
            ExitPolicy::All => true,
            ExitPolicy::Stable => self.mean_lifetime().is_none(),
            ExitPolicy::Nobody => false,
        }
    }
    fn exit_at(&self) -> f64 {
        self.exit.max(self.start + self.exit_delay)
    }
    /// Decay deadline is independent of retention and exit time.
    fn finished(&self, time: f64) -> bool {
        (self.can_leave() && time >= self.exit_at())
            || (!self.real_clock && self.decay.as_ref().is_some_and(|d| time >= d.at))
    }

    /// Separate decay time; visual release and id remain unchanged.
    #[cfg(test)]
    pub fn configure_clock(
        &mut self,
        enabled: bool,
        restart: bool,
        now: f64,
        visual: f64,
        rng: &mut StdRng,
    ) {
        self.configure_selected(enabled, restart, now, visual, rng, &Default::default());
    }
    /// Switch branch without changing the sampled lifetime.
    pub fn configure_selected(
        &mut self,
        enabled: bool,
        restart: bool,
        now: f64,
        visual: f64,
        rng: &mut StdRng,
        choices: &crate::branching::Choices,
    ) {
        if !enabled {
            if self.real_clock {
                self.decay = FlightDecay::new(self.product.kind, visual.max(self.start));
            }
            self.physical = None;
        } else if restart || self.physical.is_none() {
            let gamma = self.product.four.energy / self.product.kind.mass().max(f64::MIN_POSITIVE);
            let (delay, long) =
                crate::clock::sample_selected(self.product.kind, gamma, choices, rng);
            self.long = long;
            self.physical = Some(if self.decay.is_some() {
                now + delay
            } else {
                f64::INFINITY
            });
            if let Some(mode) = crate::branching::choose(
                self.product.kind,
                long,
                choices.get(self.product.kind),
                rng,
            ) && let Some(decay) = &mut self.decay
            {
                decay.products = DecayProducts::Branch(mode);
            } else if self.decay.is_some() {
                // Do not turn unknown fractions into silent particle disappearance.
                self.physical = Some(f64::INFINITY);
            }
        }
        // Changing channel preserves lifetime except for physically different Kₛ/Kₗ components.
        if enabled
            && self.selected != choices.get(self.product.kind)
            && let Some(index) = choices.get(self.product.kind)
            && let Some(branch) = crate::branching::branches(self.product.kind).get(index)
            && let crate::branching::Mode::Meson(m) = branch.mode
            && m.via != "-"
            && self.long != (m.via == "K_L")
        {
            let gamma = self.product.four.energy / self.product.kind.mass();
            let (delay, long) =
                crate::clock::sample_selected(self.product.kind, gamma, choices, rng);
            self.long = long;
            self.physical = Some(now + delay);
        }
        if enabled
            && self.selected != choices.get(self.product.kind)
            && let Some(mode) = crate::branching::choose(
                self.product.kind,
                self.long,
                choices.get(self.product.kind),
                rng,
            )
            && let Some(decay) = &mut self.decay
        {
            decay.products = DecayProducts::Branch(mode);
        }
        self.selected = choices.get(self.product.kind);
        if enabled && self.physical == Some(f64::INFINITY) && self.selected.is_some() {
            let gamma = self.product.four.energy / self.product.kind.mass();
            self.physical =
                Some(now + crate::clock::sample_selected(self.product.kind, gamma, choices, rng).0);
        }
        self.real_clock = enabled;
    }
    /// Explicit branch selection also applies to immediate manual decay.
    pub fn select_channel(&mut self, choices: &crate::branching::Choices) {
        if let Some(index) = choices.get(self.product.kind)
            && let Some(branch) = crate::branching::branches(self.product.kind).get(index)
            && let Some(decay) = &mut self.decay
        {
            decay.products = DecayProducts::Branch(branch.mode);
        }
    }
    /// Laboratory mean lifetime for fitting the scale of already emitted products.
    pub fn mean_lifetime(&self) -> Option<f64> {
        let tau = if matches!(self.product.kind,ProductKind::Meson(m) if crate::kaon::KaonFlavor::of(m).is_some())
        {
            if let Some(long) = crate::branching::component(self.product.kind, self.selected) {
                crate::clock::lifetime(self.product.kind, long)?
            } else {
                0.5 * (crate::clock::lifetime(self.product.kind, false)?
                    + crate::clock::lifetime(self.product.kind, true)?)
            }
        } else {
            crate::clock::lifetime(self.product.kind, false)?
        };
        Some(tau * (self.product.four.energy / self.product.kind.mass()).max(1.0))
    }
    /// Infinity excludes stable particles from the decay queue.
    pub fn physical_due(&self) -> f64 {
        self.physical.unwrap_or(f64::INFINITY)
    }
    /// Selection-history snapshot; disappeared clouds do not return to the scene.
    pub fn snapshot(&self, time: f64, status: &'static str) -> PastParticle {
        PastParticle {
            id: self.id(),
            product: self.product,
            parent: self.parent,
            position: self
                .motion(if self.can_leave() {
                    time.max(self.start).min(self.exit_at())
                } else {
                    time.max(self.start)
                })
                .position,
            status,
        }
    }
    /// Display the physical vertex at the current slowed-flight position.
    pub fn emit_physical(mut self, visual: f64, flights: &mut Vec<Self>) -> Option<DecayRecord> {
        if let Some(decay) = &mut self.decay {
            decay.at = visual.max(self.start);
        }
        self.emit_daughters(visual.max(self.start), flights)
    }

    /// Emit daughters at the decay vertex with calculated momenta.
    fn emit_daughters(&self, time: f64, flights: &mut Vec<Self>) -> Option<DecayRecord> {
        let decay = self.decay.as_ref().filter(|decay| time >= decay.at)?;
        let position = self.motion(decay.at).position;
        let seed = decay.at.to_bits()
            ^ self.identity.rotate_left(13)
            ^ position.x.to_bits().rotate_left(19)
            ^ self.bank as u64;
        let mut rng = StdRng::seed_from_u64(seed);
        let mut emit = |index, kind, four| {
            let mut child = Self::new(
                Product { kind, four },
                position,
                self.observer,
                decay.at,
                self.bank + index,
            );
            child.parent = self.id();
            flights.push(child);
        };
        let parent = self.product.four;
        let daughters = match decay.products {
            DecayProducts::Meson(mode) => {
                let kinds = &mode.decay.daughters;
                if let &[first, second] = kinds.as_slice() {
                    let (a, b) = two_body(parent, first.mass(), second.mass(), isotropic(&mut rng));
                    emit(0, first, a);
                    emit(1, second, b);
                } else {
                    for (index, product) in sample_products(kinds, parent, decay.at)
                        .into_iter()
                        .enumerate()
                    {
                        emit(index, product.kind, product.four);
                    }
                }
                kinds.clone()
            }
            DecayProducts::Branch(mode) => {
                let kinds = mode.record(self.product.kind).daughters;
                if let crate::branching::Mode::Neutron(channel) = mode {
                    let rest = crate::decay::Decay::seeded(channel, DVec3::ZERO, decay.at, seed);
                    for (index, product) in rest.products.into_iter().enumerate() {
                        emit(
                            index,
                            product.kind,
                            product.four.boost_from(parent, self.product.kind.mass()),
                        );
                    }
                } else if matches!(mode, crate::branching::Mode::Lepton(_))
                    && kinds.len() == 3
                    && kinds[1..].iter().all(|k| k.mass() == 0.0)
                {
                    let four =
                        muon_products(parent, self.product.kind.mass(), kinds[0].mass(), &mut rng);
                    for (index, (kind, four)) in kinds.iter().copied().zip(four).enumerate() {
                        emit(index, kind, four);
                    }
                } else {
                    for (index, p) in sample_products(&kinds, parent, decay.at)
                        .into_iter()
                        .enumerate()
                    {
                        emit(index, p.kind, p.four);
                    }
                }
                kinds
            }
            DecayProducts::Muon(kinds) => {
                let four =
                    muon_products(parent, self.product.kind.mass(), kinds[0].mass(), &mut rng);
                for (index, (kind, four)) in kinds.into_iter().zip(four).enumerate() {
                    emit(index, kind, four);
                }
                kinds.to_vec()
            }
        };
        Some(DecayRecord {
            parent: self.product.kind,
            daughters,
        })
    }
}

/// Ray length from birth point to the spherical observation boundary.
fn distance_to_boundary(origin: DVec3, direction: DVec3, radius: f64) -> f64 {
    let along = origin.dot(direction);
    ((along * along + radius * radius - origin.length_squared())
        .max(0.0)
        .sqrt()
        - along)
        .max(0.0)
}

/// Isotropic direction in the decaying system's rest frame.
fn isotropic(rng: &mut StdRng) -> DVec3 {
    let z = rng.random_range(-1.0_f64..1.0);
    let radius = (1.0 - z * z).sqrt();
    let (y, x) = (rng.random::<f64>() * TAU).sin_cos();
    DVec3::new(radius * x, radius * y, z)
}

/// Unpolarized muon decay in the V−A approximation with massless neutrinos.
fn muon_products(
    parent: FourMomentum,
    mass: f64,
    electron: f64,
    rng: &mut StdRng,
) -> [FourMomentum; 3] {
    let floor = electron * electron;
    let span = mass * mass - floor;
    // s is the (e, νμ or ν̄μ) pair mass squared. The weight combines phase space and |M|²
    // and is proportional to (M²−s)²(s−mₑ²)²/s. In x its maximum is at most 4/27.
    let pair_mass = loop {
        let x = rng.random_range(f64::EPSILON..1.0);
        let weight = (1.0 - x).powi(2) * x * x / (x + floor / span);
        if rng.random::<f64>() * (4.0 / 27.0) < weight {
            break (floor + x * span).sqrt();
        }
    };
    let (electron_neutrino, pair) = two_body(parent, 0.0, pair_mass, isotropic(rng));
    let (charged, muon_neutrino) = two_body(pair, electron, 0.0, isotropic(rng));
    [charged, electron_neutrino, muon_neutrino]
}

/// Replace decayed particles with products and remove departed clouds from the model.
#[cfg(test)]
pub fn advance(flights: &mut Vec<Outgoing>, time: f64, history: &mut Vec<DecayRecord>) {
    advance_archived(flights, time, history, &mut Vec::new());
}
/// Retain departed and decayed products in the information list.
#[cfg(test)]
pub fn advance_archived(
    flights: &mut Vec<Outgoing>,
    time: f64,
    history: &mut Vec<DecayRecord>,
    archive: &mut Vec<PastParticle>,
) {
    let mut events = Vec::new();
    advance_limited(flights, time, &mut events, archive, false);
    history.extend(events.into_iter().map(|e| e.record));
}
/// Secondary-event context retains the vertex and parent for the weak vertex.
pub struct Emission {
    pub record: DecayRecord,
    pub position: DVec3,
    pub parent: u64,
    pub momentum: DVec3,
}
/// A one-vertex budget permits stopping before the next secondary decay.
pub fn advance_limited(
    flights: &mut Vec<Outgoing>,
    time: f64,
    history: &mut Vec<Emission>,
    archive: &mut Vec<PastParticle>,
    one_event: bool,
) {
    let mut index = 0;
    while index < flights.len() {
        if flights[index].finished(time) {
            let old = flights.swap_remove(index);
            archive.push(old.snapshot(
                time,
                if old.can_leave() && time >= old.exit_at() {
                    physbox_common::tr!("Left the region")
                } else {
                    physbox_common::tr!("Decayed")
                },
            ));
            if !(old.real_clock || old.can_leave() && time >= old.exit_at()) {
                if let Some(record) = old.emit_daughters(time, flights) {
                    let at = old.decay.as_ref().map_or(time, |d| d.at);
                    history.push(Emission {
                        record,
                        position: old.motion(at).position,
                        parent: old.id(),
                        momentum: old.product.four.momentum,
                    });
                }
                if one_event && !history.is_empty() {
                    break;
                }
            }
        } else {
            index += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ProductKind::*;

    #[test]
    fn pause_reveals_separated_products_without_changing_identity_or_physical_deadline() {
        let kind = Muon;
        let mut flight = Outgoing::new(
            Product {
                kind,
                four: FourMomentum {
                    energy: kind.mass().hypot(100.0),
                    momentum: DVec3::X * 100.0,
                },
            },
            DVec3::ZERO,
            DVec3::ZERO,
            1.0,
            0,
        );
        let id = flight.id();
        let birth = flight.birth_time();
        flight.configure_clock(true, false, 0.0, 0.0, &mut StdRng::seed_from_u64(87));
        let due = flight.physical_due();
        flight.reveal_at(0.0);
        assert_eq!(flight.id(), id);
        assert_eq!(flight.birth_time(), birth);
        assert_eq!(flight.physical_due(), due);
        assert!(flight.sample(0.0).unwrap().0.position.length() > 0.1);
    }

    /// Verify all charge states decay in motion and preserve daughter birth vertices.
    #[test]
    fn pions_produce_on_shell_daughters_at_their_decay_point() {
        for (pion, expected) in [
            ("pi0", [Photon, Photon]),
            ("pi+", [Antimuon, MuonNeutrino]),
            ("pi-", [Muon, MuonAntineutrino]),
        ] {
            let kind = ProductKind::from_key(pion).unwrap();
            let momentum = DVec3::new(110.0, 35.0, 61.0);
            let parent = Product {
                kind,
                four: FourMomentum {
                    energy: kind.mass().hypot(momentum.length()),
                    momentum,
                },
            };
            let flight = Outgoing::new(parent, DVec3::ZERO, DVec3::ZERO, 1.0, 0);
            let transition = flight.decay.as_ref().unwrap().at;
            assert!(flight.sample(0.99).is_none());
            assert!(flight.sample(transition - 0.001).is_some());
            let origin = flight.motion(transition).position;
            assert!((1.35..=2.7).contains(&origin.length()));
            let mut flights = vec![flight];
            let mut history = Vec::new();
            advance(&mut flights, transition, &mut history);
            assert_eq!(flights.len(), 2);
            assert_eq!(history[0].parent, kind);
            assert_eq!(history[0].daughters, expected);
            let (mut charge, mut energy, mut momentum) = (0, 0.0, DVec3::ZERO);
            for (flight, kind) in flights.iter().zip(expected) {
                let (motion, _) = flight.sample(transition).unwrap();
                assert_eq!(motion.position, origin);
                assert_eq!(flight.product.kind, kind);
                let four = flight.product.four;
                let mass_squared = four.energy.powi(2) - four.momentum.length_squared();
                assert!((mass_squared - kind.mass().powi(2)).abs() < 1e-8);
                charge += kind.charge();
                energy += four.energy;
                momentum += four.momentum;
            }
            assert_eq!(charge, parent.kind.charge());
            assert!((energy - parent.four.energy).abs() < 1e-8);
            assert!(momentum.distance(parent.four.momentum) < 1e-8);
            if let Some(muon) = flights.iter().find(|flight| flight.decay.is_some()) {
                let kind = muon.product.kind;
                let at = muon.decay.as_ref().unwrap().at;
                assert!(at > transition);
                advance(&mut flights, at, &mut history);
                assert!(flights.iter().all(|flight| flight.product.kind != kind));
                assert!(
                    flights
                        .iter()
                        .any(|flight| matches!(flight.product.kind, Electron | Positron))
                );
            }
            advance(&mut flights, 10.0, &mut history);
            assert!(flights.is_empty());
        }
    }

    /// Both muons decay along their paths, conserving charge and four-momentum.
    #[test]
    fn muons_produce_three_on_shell_daughters_in_flight() {
        for (kind, expected) in [
            (Muon, [Electron, Antineutrino, MuonNeutrino]),
            (Antimuon, [Positron, Neutrino, MuonAntineutrino]),
        ] {
            let momentum = DVec3::new(85.0, 27.0, 63.0);
            let four = FourMomentum {
                energy: kind.mass().hypot(momentum.length()),
                momentum,
            };
            let origin = DVec3::new(0.34, -0.47, 0.23);
            let flight = Outgoing::new(Product { kind, four }, origin, DVec3::ZERO, 1.0, 0);
            let at = flight.decay.as_ref().unwrap().at;
            let vertex = flight.motion(at).position;
            assert!((at - 1.0 - 1.12).abs() < 1e-12);
            assert!(origin.distance(vertex) > 1.0);
            assert!((1.8 - 1e-12..=2.7 + 1e-12).contains(&vertex.length()));
            let mut flights = vec![flight];
            let mut history = Vec::new();
            advance(&mut flights, at - 0.01, &mut history);
            assert_eq!(flights.len(), 1);
            advance(&mut flights, at, &mut history);
            assert_eq!(flights.len(), 3);
            assert_eq!(history.len(), 1);
            assert_eq!(history[0].parent, kind);
            assert_eq!(history[0].daughters, expected);
            let (mut charge, mut energy, mut total) = (0, 0.0, DVec3::ZERO);
            for (daughter, kind) in flights.iter().zip(expected) {
                assert_eq!(daughter.product.kind, kind);
                assert_eq!(daughter.sample(at).unwrap().0.position, vertex);
                assert!(
                    daughter
                        .sample(at + 0.01)
                        .unwrap()
                        .0
                        .position
                        .distance(vertex)
                        > 0.0
                );
                let four = daughter.product.four;
                assert!(
                    (four.energy.powi(2) - four.momentum.length_squared() - kind.mass().powi(2))
                        .abs()
                        < 1e-8
                );
                charge += kind.charge();
                energy += four.energy;
                total += four.momentum;
            }
            assert_eq!(charge, kind.charge());
            assert!((energy - four.energy).abs() < 1e-8);
            assert!(total.distance(momentum) < 1e-8);
        }
    }

    /// A free product fades near the boundary and is then removed.
    #[test]
    fn an_outgoing_packet_fades_and_leaves_the_scene() {
        let photon = Product {
            kind: Photon,
            four: FourMomentum {
                energy: 25.0,
                momentum: 25.0 * DVec3::X,
            },
        };
        let flight = Outgoing::new(photon, DVec3::Y * 0.4, DVec3::ZERO, 0.0, 0);
        assert_eq!(flight.sample(0.1).unwrap().1, 1.0);
        let (motion, opacity) = flight.sample(flight.exit - EXIT_FADE / 2.0).unwrap();
        assert!((opacity - 0.5).abs() < 1e-6);
        assert!(motion.position.length() < VIEW_RADIUS);
        assert!(flight.sample(flight.exit).is_none());
        let exit = flight.exit;
        let mut flights = vec![flight];
        let mut history = Vec::new();
        advance(&mut flights, exit, &mut history);
        assert!(flights.is_empty());
    }
    #[test]
    fn boundary_modes_keep_unstable_leptons_visible_and_release_only_allowed_products() {
        let make = |kind| {
            Outgoing::new(
                Product {
                    kind,
                    four: FourMomentum {
                        energy: kind.mass().hypot(1.0),
                        momentum: DVec3::X,
                    },
                },
                DVec3::ZERO,
                DVec3::ZERO,
                0.0,
                0,
            )
        };
        for policy in ExitPolicy::ALL {
            for kind in [Muon, Electron] {
                let mut f = make(kind);
                f.set_boundary(policy, 8.0);
                f.configure_clock(true, false, 0.0, 0.0, &mut StdRng::seed_from_u64(1));
                assert!(f.sample(6.0).is_some());
                assert!(f.motion(6.0).position.length() < VIEW_RADIUS);
                let leaves =
                    policy == ExitPolicy::All || policy == ExitPolicy::Stable && kind == Electron;
                assert_eq!(f.sample(10.0).is_none(), leaves);
            }
        }
    }
    #[test]
    fn retained_muon_decays_into_three_selectable_products() {
        let mut sim = crate::model::Hadron::default();
        sim.exit_policy = ExitPolicy::Nobody;
        let mut f = Outgoing::new(
            Product {
                kind: Muon,
                four: FourMomentum::rest(Muon.mass()),
            },
            DVec3::ZERO,
            DVec3::ZERO,
            0.0,
            0,
        );
        f.set_boundary(ExitPolicy::Nobody, 3.0);
        let id = f.id();
        sim.outgoing.push(f);
        sim.decay_lepton(id);
        assert_eq!(sim.outgoing.len(), 3);
        assert_eq!(sim.decay_history.len(), 1);
        assert_eq!(sim.decay_history[0].parent, Muon);
        assert!(sim.outgoing.iter().all(|p| p.parent == id));
    }
    #[test]
    fn tau_cascades_conserve_four_momentum_and_leave_stable_leptons() {
        for kind in [Tau, Antitau] {
            assert!(physbox_common::latex::rasterize(kind.tex(), 18.0).is_ok());
            let mut sim = crate::model::Hadron::default();
            sim.exit_policy = ExitPolicy::Nobody;
            sim.add_lepton(kind);
            let parent = sim.outgoing[0].product.four;
            let id = sim.outgoing[0].id();
            sim.decay_lepton(id);
            let energy: f64 = sim.outgoing.iter().map(|p| p.product.four.energy).sum();
            let momentum: DVec3 = sim.outgoing.iter().map(|p| p.product.four.momentum).sum();
            assert!((energy - parent.energy).abs() < 1e-8);
            assert!((momentum - parent.momentum).length() < 1e-8);
            let mu = sim
                .outgoing
                .iter()
                .find(|p| matches!(p.product.kind, Muon | Antimuon))
                .unwrap()
                .id();
            sim.decay_lepton(mu);
            assert_eq!(sim.decay_history.len(), 2);
            assert!(
                sim.outgoing
                    .iter()
                    .any(|p| matches!(p.product.kind, Electron | Positron))
            );
            for _ in 0..100 {
                sim.tick(0.1);
            }
            assert_eq!(sim.outgoing.len(), 5);
            assert!(sim.outgoing.iter().all(|p| p.sample(sim.time).is_some()));
        }
    }
}
