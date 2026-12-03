//! Effective three-body dynamics and schematic color-exchange vertices.

use super::{
    baryon::{Baryon, Meson},
    decay::{Decay, DecayChannel, DecayRecord, FourMomentum, ProductKind, sample_products},
    kaon::{KaonFlavor, NS_PER_SCENE_SECOND},
    meson_decay::{MesonEvent, MesonMode},
    outgoing::{self, Outgoing},
    reaction::{BEAM_TRAVEL, DecayMode, Event, Formation, PRODUCT_RELEASE},
    weak::{Collision, IMPACT, Reaction},
};
use bevy::{math::DVec3, prelude::Resource};
use physbox_common::noise::unit_hash;
use std::f64::consts::{PI, TAU};

const EDGES: [(usize, usize); 3] = [(0, 1), (1, 2), (2, 0)];
const STEP: f64 = 1.0 / 240.0;
const TENSION: f64 = 1.75;
const COULOMB: f64 = 0.16;
const CORE: f64 = 0.42;
const SOFTENING: f64 = 0.075;
const EXCHANGE_PAUSE: f64 = 0.47;
const DIRECT_TIME: f64 = 0.36;
const PAIR_IN: f64 = 0.14;
const PAIR_TIME: f64 = 0.48;
const PAIR_OUT: f64 = 0.13;
const FUSION_IN: f64 = 0.25;
const FUSION_OUT: f64 = 0.22;
const MOTION_DELTA: f64 = 1e-4;
// With gust components in [-1, 1], midpoint deflection stays below 12% of chord length.
const FLUX_BEND_GAIN: f64 = 0.135;
// Emitter order visits every edge and all three anticolors.
const SOURCES: [usize; 6] = [0, 1, 1, 0, 2, 2];

/// Three color-charge labels in the color-flow schematic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorCharge {
    Red,
    Green,
    Blue,
}

impl ColorCharge {
    /// Letter for color-flow formulas.
    pub fn symbol(self) -> char {
        match self {
            Self::Red => 'r',
            Self::Green => 'g',
            Self::Blue => 'b',
        }
    }

    /// Color label in the particle panel.
    pub fn name(self) -> &'static str {
        match self {
            Self::Red => physbox_common::tr!("red"),
            Self::Green => physbox_common::tr!("green"),
            Self::Blue => physbox_common::tr!("blue"),
        }
    }
}

/// Valence and virtual quark flavors in the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavor {
    Up,
    Down,
    Strange,
}

impl Flavor {
    /// Visual flavor-marker size, not a measured elementary-quark radius.
    pub fn display_scale(self) -> f64 {
        match self {
            Self::Up => 0.8,
            Self::Down => 1.2,
            Self::Strange => 1.0,
        }
    }
    /// Flavor symbol for particle and antiparticle.
    pub fn symbol(self) -> char {
        match self {
            Self::Up => 'u',
            Self::Down => 'd',
            Self::Strange => 's',
        }
    }

    /// Quark charge in thirds of the elementary charge.
    fn charge_in_thirds(self) -> i32 {
        match self {
            Self::Up => 2,
            Self::Down | Self::Strange => -1,
        }
    }
}

/// One valence quark with phase-space coordinates in arbitrary units.
#[derive(Clone, Copy)]
pub struct Quark {
    pub flavor: Flavor,
    pub color: ColorCharge,
    pub position: DVec3,
    pub(crate) velocity: DVec3,
}

impl Quark {
    /// Mean position and velocity of a spatial quark packet.
    pub fn motion(self) -> Motion {
        Motion {
            position: self.position,
            velocity: self.velocity,
        }
    }
}

pub use physbox_common::linear::Motion;

/// Point-packet centers and curved branches around the common junction for one frame.
pub struct StrongMotion {
    pub quarks: [Motion; 3],
    pub junction: Motion,
    pub branches: [FluxBranch; 3],
}

/// One quadratic arc between junction and quark with a moving midpoint.
pub struct FluxBranch {
    junction: Motion,
    quark: Motion,
    bend: Motion,
    wander: Motion,
}

impl FluxBranch {
    /// Deflect the branch midpoint with one weak transverse gust.
    pub(crate) fn new(junction: Motion, quark: Motion, time: f64, index: usize) -> Self {
        let chord = quark.position - junction.position;
        let drift = quark.velocity - junction.velocity;
        // Soft projection and deflection damping preserve continuity as endpoints approach.
        let length_squared = chord.length_squared();
        let norm = length_squared + 0.01;
        let inverse_span = norm.sqrt().recip();
        let chord_rate = chord.dot(drift);
        let span = length_squared * inverse_span;
        let span_rate = (2.0 - length_squared / norm) * chord_rate * inverse_span;
        let stream = index as u32 * 64;
        let gust = flux_gust(time, stream, 1.6 + 0.31 * index as f64);
        // Rotating an independent spatial gust prevents the branch from visually
        // sticking in the valence-quark plane. The derivative includes rotation.
        let axis = DVec3::new(
            unit_hash(stream + 411) - 0.5,
            unit_hash(stream + 733) - 0.5,
            unit_hash(stream + 919) - 0.5,
        )
        .normalize();
        let omega = 0.73 + 0.11 * index as f64;
        let (s, c) = (omega * time + index as f64 * 1.37).sin_cos();
        let rotate = |p: DVec3| p * c + axis.cross(p) * s + axis * axis.dot(p) * (1.0 - c);
        let p = rotate(gust.position);
        let v = rotate(gust.velocity) + omega * axis.cross(p);
        let inv = (0.25 + p.length_squared()).sqrt().recip();
        let gust = Motion {
            position: p * inv,
            velocity: v * inv - p * p.dot(v) * inv.powi(3),
        };
        let offset = FLUX_BEND_GAIN * span * gust.position;
        let speed = FLUX_BEND_GAIN * (span * gust.velocity + span_rate * gust.position);
        let along = chord.dot(offset) / norm;
        let along_rate = (drift.dot(offset) + chord.dot(speed) - 2.0 * along * chord_rate) / norm;
        // A separate fast gust keeps the carrier near the string but off its axis.
        let gust = flux_gust(time, stream + 521, 3.7 + 0.21 * index as f64);
        let inv = (0.25 + gust.position.length_squared()).sqrt().recip();
        let p = gust.position * inv;
        let v =
            gust.velocity * inv - gust.position * gust.position.dot(gust.velocity) * inv.powi(3);
        let wander = 0.10 * span * p;
        let wander_rate = 0.10 * (span * v + span_rate * p);
        let parallel = chord.dot(wander) / norm;
        let parallel_rate =
            (drift.dot(wander) + chord.dot(wander_rate) - 2.0 * parallel * chord_rate) / norm;
        Self {
            junction,
            quark,
            bend: Motion {
                position: offset - along * chord,
                velocity: speed - along * drift - along_rate * chord,
            },
            wander: Motion {
                position: wander - parallel * chord,
                velocity: wander_rate - parallel * drift - parallel_rate * chord,
            },
        }
    }

    /// Return position/velocity including curve fluctuations and progress along it.
    pub fn sample(&self, fraction: f64, rate: f64) -> Motion {
        // Weight is zero at endpoints and has a single midpoint maximum.
        let weight = 4.0 * fraction * (1.0 - fraction);
        let weight_rate = 4.0 * (1.0 - 2.0 * fraction) * rate;
        let base = self.junction.interpolate(self.quark, fraction, rate);
        Motion {
            position: base.position + weight * self.bend.position,
            velocity: base.velocity
                + weight * self.bend.velocity
                + weight_rate * self.bend.position,
        }
    }
    /// Active-gluon path near the field axis; transverse offset is bounded and pinned at endpoints.
    pub fn carrier(&self, fraction: f64, rate: f64) -> Motion {
        let base = self.sample(fraction, rate);
        let weight = 4.0 * fraction * (1.0 - fraction);
        let weight_rate = 4.0 * (1.0 - 2.0 * fraction) * rate;
        Motion {
            position: base.position + weight * self.wander.position,
            velocity: base.velocity
                + weight * self.wander.velocity
                + weight_rate * self.wander.position,
        }
    }
}

/// Interpolate pseudorandom targets and calculate transition velocity on each axis.
fn flux_gust(time: f64, stream: u32, frequency: f64) -> Motion {
    let components: [(f64, f64); 3] = std::array::from_fn(|axis| {
        let seed = stream + axis as u32;
        let phase = unit_hash(seed ^ 0xC7A1_583B) * 2048.0;
        let clock = time * frequency + phase;
        let step = clock.floor();
        let t = clock - step;
        let key = (step as i64 as u32).wrapping_add(seed.wrapping_mul(0x9E37_79B9));
        let from = unit_hash(key);
        let to = unit_hash(key.wrapping_add(1));
        let delta = 2.0 * (to - from);
        // The quintic transition moves quickly in the middle without boundary jumps.
        let blend = t * t * t * (10.0 + t * (6.0 * t - 15.0));
        let slope = 30.0 * t * t * (1.0 - t).powi(2) * frequency;
        (2.0 * from - 1.0 + delta * blend, delta * slope)
    });
    Motion {
        position: DVec3::from_array(components.map(|point| point.0)),
        velocity: DVec3::from_array(components.map(|point| point.1)),
    }
}

/// Color flow or diagonal octet component; equal dummy endpoints yield zero color transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorFlow {
    pub color: ColorCharge,
    pub anticolor: ColorCharge,
    pub diagonal: Option<crate::gluon::Gluon>,
}

impl ColorFlow {
    /// Construct an off-diagonal color-transfer channel.
    fn new(color: ColorCharge, anticolor: ColorCharge) -> Self {
        debug_assert_ne!(color, anticolor);
        Self {
            color,
            anticolor,
            diagonal: None,
        }
    }
    /// Diagonal exchange requires nonzero coupling to both quarks.
    fn diagonal(
        component: crate::gluon::Gluon,
        source: ColorCharge,
        target: ColorCharge,
    ) -> Option<Self> {
        (component.is_diagonal()
            && component.coupling(source) != 0.0
            && component.coupling(target) != 0.0)
            .then_some(Self {
                color: source,
                anticolor: source,
                diagonal: Some(component),
            })
    }
    pub fn state_tex(self) -> String {
        self.diagonal.map_or_else(
            || {
                format!(
                    r"{}\bar{{{}}}",
                    self.color.symbol(),
                    self.anticolor.symbol()
                )
            },
            |g| g.state_tex().into(),
        )
    }
    /// Color flow is a complex combination of two Hermitian components, not a ninth gluon.
    pub fn basis_tex(self) -> String {
        if let Some(g) = self.diagonal {
            return format!(r"\mathrm{{g}}_{}", g.number());
        }
        let (a, b, sign) = match (self.color, self.anticolor) {
            (ColorCharge::Red, ColorCharge::Green) => (1, 2, "+"),
            (ColorCharge::Green, ColorCharge::Red) => (1, 2, "-"),
            (ColorCharge::Red, ColorCharge::Blue) => (4, 5, "+"),
            (ColorCharge::Blue, ColorCharge::Red) => (4, 5, "-"),
            (ColorCharge::Green, ColorCharge::Blue) => (6, 7, "+"),
            _ => (6, 7, "-"),
        };
        format!(r"\frac{{g_{a}{sign}i g_{b}}}{{\sqrt{{2}}}}")
    }
}

/// Type of completed or upcoming valence-quark exchange.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Direct,
    Sea,
    Fusion,
}

impl Channel {
    pub const ALL: [Self; 3] = [Self::Direct, Self::Sea, Self::Fusion];

    /// Short interaction-selector label.
    pub fn name(self) -> &'static str {
        match self {
            Self::Direct => physbox_common::tr!("Exchange"),
            Self::Sea => physbox_common::tr!("Pair"),
            Self::Fusion => physbox_common::tr!("Fusion"),
        }
    }

    /// Stable channel-counter index.
    fn index(self) -> usize {
        match self {
            Self::Direct => 0,
            Self::Sea => 1,
            Self::Fusion => 2,
        }
    }
}

/// Illustrative gluon transfer between moving model centers.
#[derive(Clone, Copy)]
pub struct Flight {
    pub flow: ColorFlow,
    pub motion: Motion,
    pub source: usize,
    pub target: usize,
}

/// Same-flavor quark/antiquark replacing a gluon during part of an exchange.
#[derive(Clone, Copy)]
pub struct SeaPair {
    pub flavor: Flavor,
    pub flow: ColorFlow,
    pub quark: Motion,
    pub antiquark: Motion,
}

/// Exchange content at this phase, including intermediate color carriers.
#[derive(Clone, Copy)]
pub enum Carriers {
    One(Flight),
    Two([Flight; 2]),
    Pair(SeaPair),
}

/// Visual vertex and moment of peak brightness.
#[derive(Clone, Copy)]
pub struct Vertex {
    pub position: DVec3,
    pub brightness: f32,
}

/// Exchange phase determines the label for currently present carriers.
#[derive(Clone, Copy)]
pub enum Phase {
    Transfer,
    BeforePair,
    Pair,
    AfterPair,
    BeforeFusion,
    AfterFusion,
}

impl Phase {
    /// Return a shared label for the control panel and scene.
    pub fn description(self) -> &'static str {
        match self {
            Self::Transfer => physbox_common::tr!("Gluon color transfer"),
            Self::BeforePair => physbox_common::tr!("Gluon before pair creation"),
            Self::Pair => physbox_common::tr!("Virtual quark–antiquark pair"),
            Self::AfterPair => physbox_common::tr!("Gluon after pair annihilation"),
            Self::BeforeFusion => physbox_common::tr!("Two gluons approaching the vertex"),
            Self::AfterFusion => physbox_common::tr!("Gluon after fusion"),
        }
    }
}

/// Active-exchange slice for scene and interactions panel.
#[derive(Clone, Copy)]
pub struct Interaction {
    pub phase: Phase,
    pub carriers: Carriers,
    pub vertex: Option<Vertex>,
    pub progress: f32,
}

/// Details of an exchange chosen at emission.
#[derive(Clone, Copy)]
enum Process {
    Direct,
    Sea(Flavor),
    Fusion {
        helper: usize,
        intermediate: ColorCharge,
    },
}

impl Process {
    /// Process type without instance parameters.
    fn channel(self) -> Channel {
        match self {
            Self::Direct => Channel::Direct,
            Self::Sea(_) => Channel::Sea,
            Self::Fusion { .. } => Channel::Fusion,
        }
    }

    /// Exchange schematic duration in model time units.
    fn duration(self) -> f64 {
        match self {
            Self::Direct => DIRECT_TIME,
            Self::Sea(_) => PAIR_IN + PAIR_TIME + PAIR_OUT,
            Self::Fusion { .. } => FUSION_IN + FUSION_OUT,
        }
    }
}

/// Color transfer from emission to absorption. Times are chosen to reveal phases.
#[derive(Clone, Copy)]
struct Exchange {
    from: usize,
    to: usize,
    flow: ColorFlow,
    process: Process,
    age: f64,
}

impl Exchange {
    /// Map exchange phase to color carriers and their positions relative to valence quarks.
    fn sample(self, motion: &StrongMotion) -> Interaction {
        let quarks = &motion.quarks;
        let junction = &crate::flux::direct(motion, self.from, self.to, 0.5, 0.0);
        let [a, b] = [quarks[self.from], quarks[self.to]];
        let fly_flow = |flow, index: usize, age: f64, duration: f64, inbound: bool| {
            let t = (age / duration).clamp(0.0, 1.0);
            let path = if inbound && index != self.from {
                crate::flux::arc(quarks[index], *junction, motion.junction, t, 1.0 / duration)
            } else {
                crate::flux::direct(
                    motion,
                    self.from,
                    self.to,
                    if inbound { 0.5 * t } else { 0.5 + 0.5 * t },
                    0.5 / duration,
                )
            };
            Flight {
                flow,
                motion: path,
                source: if inbound { index } else { self.from },
                target: self.to,
            }
        };
        let fly = |index, age, duration, inbound| {
            Carriers::One(fly_flow(self.flow, index, age, duration, inbound))
        };
        let (phase, carriers, vertex) = match self.process {
            Process::Direct => {
                let carriers = Carriers::One(Flight {
                    flow: self.flow,
                    motion: crate::flux::direct(
                        motion,
                        self.from,
                        self.to,
                        (self.age / DIRECT_TIME).clamp(0.0, 1.0),
                        1.0 / DIRECT_TIME,
                    ),
                    source: self.from,
                    target: self.to,
                });
                (Phase::Transfer, carriers, None)
            }
            Process::Sea(flavor) => {
                let pair_age = self.age - PAIR_IN;
                let after_pair = pair_age - PAIR_TIME;
                let (phase, carriers) = if pair_age < 0.0 {
                    (Phase::BeforePair, fly(self.from, self.age, PAIR_IN, true))
                } else if after_pair < 0.0 {
                    let spectator = quarks[3 - self.from - self.to];
                    let [quark, antiquark] = pair_motion(a, b, spectator, *junction, pair_age);
                    (
                        Phase::Pair,
                        Carriers::Pair(SeaPair {
                            flavor,
                            flow: self.flow,
                            quark,
                            antiquark,
                        }),
                    )
                } else {
                    (Phase::AfterPair, fly(self.to, after_pair, PAIR_OUT, false))
                };
                let distance = pair_age.abs().min(after_pair.abs());
                (
                    phase,
                    carriers,
                    Some(Vertex {
                        position: junction.position,
                        brightness: flash(distance),
                    }),
                )
            }
            Process::Fusion {
                helper,
                intermediate,
            } => {
                let after_merge = self.age - FUSION_IN;
                let (phase, carriers) = if after_merge < 0.0 {
                    (
                        Phase::BeforeFusion,
                        Carriers::Two([
                            fly_flow(
                                ColorFlow::new(self.flow.color, intermediate),
                                self.from,
                                self.age,
                                FUSION_IN,
                                true,
                            ),
                            fly_flow(
                                ColorFlow::new(intermediate, self.flow.anticolor),
                                helper,
                                self.age,
                                FUSION_IN,
                                true,
                            ),
                        ]),
                    )
                } else {
                    (
                        Phase::AfterFusion,
                        fly(self.to, after_merge, FUSION_OUT, false),
                    )
                };
                (
                    phase,
                    carriers,
                    Some(Vertex {
                        position: junction.position,
                        brightness: flash(after_merge.abs()),
                    }),
                )
            }
        };
        Interaction {
            phase,
            carriers,
            vertex,
            progress: (self.age / self.process.duration()) as f32,
        }
    }
}

/// A pair is born and converges at the junction. Its center moves and its axis turns in flight.
fn pair_motion(a: Motion, b: Motion, spectator: Motion, junction: Motion, age: f64) -> [Motion; 2] {
    let positions = |dt| {
        let line = (b.at(dt) - a.at(dt)).normalize_or_zero();
        let side = spectator.at(dt) - junction.at(dt);
        let transverse = side - line * side.dot(line);
        // Smooth limit for nearly collinear configurations.
        let side = transverse / (transverse.length_squared() + 1e-6).sqrt();
        let normal = line.cross(side);
        let fraction = (age + dt) / PAIR_TIME;
        let envelope = (PI * fraction).sin();
        let (sine, cosine) = (0.36 + 0.82 * TAU * fraction).sin_cos();
        let center =
            junction.at(dt) + 0.32 * envelope * ((2.0 * fraction - 1.0) * line + 0.42 * side);
        let offset = 0.215 * envelope * (cosine * side + sine * normal);
        [center + offset, center - offset]
    };
    let before = positions(-MOTION_DELTA);
    let after = positions(MOTION_DELTA);
    let now = positions(0.0);
    std::array::from_fn(|i| Motion {
        position: now[i],
        velocity: (after[i] - before[i]) / (2.0 * MOTION_DELTA),
    })
}

/// Marker brightness increases near carrier-count changes.
fn flash(distance: f64) -> f32 {
    (1.0 - distance / 0.09).clamp(0.0, 1.0) as f32
}

/// Slow drift and fast endpoint jitter with velocities for current traces.
fn valence_fluctuation(time: f64, index: usize) -> Motion {
    let phase = 2.4 * index as f64;
    let mut displacement = [0.0; 3];
    let mut velocity = [0.0; 3];
    for (axis, base) in [16.7, 22.3, 18.2].into_iter().enumerate() {
        let frequency = base + 1.61 * index as f64;
        let fast = 1.83 * frequency + 1.4;
        let sway = 2.5 + 0.94 * index as f64 + 0.44 * axis as f64;
        let phase = phase + 1.83 * axis as f64;
        let (a, da) = (frequency * time + phase).sin_cos();
        let (b, db) = (fast * time - 1.3 * phase).sin_cos();
        let (c, dc) = (sway * time + 1.2 * phase).sin_cos();
        displacement[axis] = 0.084 * a + 0.033 * b + 0.14 * c;
        velocity[axis] = 0.084 * frequency * da + 0.033 * fast * db + 0.14 * sway * dc;
    }
    // Independent random targets on three axes break nearly circular motion.
    let wander = flux_gust(time, 7919 + index as u32 * 137, 1.6 + index as f64 * 0.19);
    Motion {
        position: DVec3::from_array(displacement) + 0.38 * wander.position,
        velocity: DVec3::from_array(velocity) + 0.38 * wander.velocity,
    }
}

/// Bounded valence-subsystem motion relative to the fixed field junction.
/// This is a visual mode, not an added force in the effective Y potential.
fn valence_collective_motion(time: f64) -> Motion {
    let gust = flux_gust(time, 0x529A_10F0, 0.83);
    let inv = (0.35 + gust.position.length_squared()).sqrt().recip();
    Motion {
        position: 0.32 * inv * gust.position,
        velocity: 0.32
            * (inv * gust.velocity
                - inv.powi(3) * gust.position.dot(gust.velocity) * gust.position),
    }
}

/// Three-quark phase-space state and color-exchange event sequence.
#[derive(Resource)]
pub struct Hadron {
    /// Preparation generation for clearing stale UI particle selection.
    pub preparation: u32,
    /// Baryon restored when the model is reset.
    pub prepared: Baryon,
    /// Light meson selected for inspection.
    pub meson: Option<Meson>,
    /// Completed decay of the prepared meson.
    pub meson_decay: Option<MesonEvent>,
    /// Weak-decay result retained until a new nucleon is prepared.
    pub decay: Option<Decay>,
    pub collision: Option<Collision>,
    /// Latest resonance formation or baryon cascade step.
    pub event: Option<Event>,
    /// Free products still in the observation region.
    pub outgoing: Vec<Outgoing>,
    /// Completed decays in this session, in event order.
    pub decay_history: Vec<DecayRecord>,
    pub weak_vertices: Vec<crate::weak::DecayVertex>,
    /// Experiment history is independent of clearing the text log.
    pub timeline: Vec<crate::clock::TimedDecay>,
    pub decay_choices: crate::branching::Choices,
    pub(crate) physical_event_time: Option<f64>,
    /// Product archive for inspecting the full chain after clouds disappear.
    pub past_particles: Vec<outgoing::PastParticle>,
    /// Physical decay timescale independent of quark animation.
    pub clock: crate::clock::Clock,
    /// Intrinsic primary-hadron brightness independent of information selection.
    pub brightness: f32,
    pub exit_policy: outgoing::ExitPolicy,
    pub exit_delay: f64,
    species: Baryon,
    pub quarks: [Quark; 3],
    pub playing: bool,
    pub speed: f64,
    /// None cycles through all three channels.
    pub channel: Option<Channel>,
    pub time: f64,
    /// Recent carrier observations for medium exposure without changing dynamics.
    pub exposure_history: Vec<(f64, Interaction)>,
    exchange: Option<Exchange>,
    waiting: f64,
    step_remainder: f64,
    next_auto: usize,
    next_source: usize,
    completed: [u64; 3],
}

impl Default for Hadron {
    /// Prepare uud with zero net momentum and three distinct colors.
    fn default() -> Self {
        let positions = [
            DVec3::new(-0.58, 0.04, -0.28),
            DVec3::new(0.57, -0.20, -0.24),
            DVec3::new(0.01, 0.16, 0.52),
        ];
        let colors = [ColorCharge::Red, ColorCharge::Green, ColorCharge::Blue];
        let angular_velocity = DVec3::new(0.18, 0.62, -0.23);
        let flavors = Baryon::PROTON.flavors();
        Self {
            prepared: Baryon::PROTON,
            preparation: 0,
            meson: None,
            meson_decay: None,
            decay: None,
            collision: None,
            event: None,
            outgoing: Vec::new(),
            decay_history: Vec::new(),
            weak_vertices: Vec::new(),
            timeline: Vec::new(),
            decay_choices: Default::default(),
            physical_event_time: None,
            past_particles: Vec::new(),
            clock: Default::default(),
            brightness: 1.0,
            exit_policy: Default::default(),
            exit_delay: 3.0,
            species: Baryon::PROTON,
            quarks: std::array::from_fn(|i| Quark {
                flavor: flavors[i],
                color: colors[i],
                position: positions[i],
                velocity: angular_velocity.cross(positions[i]),
            }),
            playing: true,
            speed: 1.0,
            channel: None,
            time: 0.0,
            exposure_history: Vec::new(),
            exchange: None,
            waiting: 0.12,
            step_remainder: 0.0,
            next_auto: 0,
            next_source: 0,
            completed: [0; 3],
        }
    }
}

impl Hadron {
    /// Current baryon after all transformations so far.
    pub fn species(&self) -> Baryon {
        self.species
    }

    /// A baryon is displayed in the main scene or selected as the collision target.
    pub fn shows_baryon(&self) -> bool {
        self.meson.is_none()
            && self
                .collision
                .as_ref()
                .is_none_or(|c| c.reaction.incoming[0].baryon().is_some())
    }

    /// Prepare a state while preserving color-exchange rate and channel.
    pub fn prepare(&mut self, species: Baryon) {
        *self = Self {
            preparation: self.preparation.wrapping_add(1),
            prepared: species,
            playing: self.playing,
            speed: self.speed,
            channel: self.channel,
            clock: self.clock.reset(self.preparation.wrapping_add(1)),
            brightness: self.brightness,
            exit_policy: self.exit_policy,
            exit_delay: self.exit_delay,

            ..Self::default()
        };
        self.set_baryon(species);
    }

    /// Change quantum state and valence composition at the transition point.
    pub(crate) fn set_baryon(&mut self, species: Baryon) {
        self.species = species;
        for (quark, flavor) in self.quarks.iter_mut().zip(species.flavors()) {
            quark.flavor = flavor;
        }
    }

    /// Return the prepared baryon and initial configuration.
    pub fn reset(&mut self) {
        if let Some(meson) = self.meson {
            self.prepare_meson(meson);
        } else {
            self.prepare(self.prepared);
        }
    }

    /// Change scene object while preserving playback preferences.
    pub fn prepare_meson(&mut self, meson: Meson) {
        self.prepare(self.prepared);
        self.meson = Some(meson);
    }

    /// Return the oscillation clock frozen at manual decay.
    pub fn kaon_evolution(&self) -> Option<(KaonFlavor, f64)> {
        let initial = KaonFlavor::of(self.meson?)?;
        let elapsed = self
            .meson_decay
            .as_ref()
            .map_or(self.time, |event| event.release - PRODUCT_RELEASE);
        Some((initial, elapsed * NS_PER_SCENE_SECOND))
    }

    /// Replace a resting meson with daughter clouds sharing one vertex.
    pub fn decay_meson(&mut self, mode: &'static MesonMode) {
        if self.meson.map(ProductKind::Meson) != Some(mode.decay.parent)
            || self.meson_decay.is_some()
        {
            return;
        }
        let products = sample_products(
            &mode.decay.daughters,
            FourMomentum::rest(mode.decay.parent.mass()),
            self.time + f64::from(self.preparation) * 0.6180339887498949,
        );
        let release = self.time + PRODUCT_RELEASE;
        self.outgoing.extend(
            products
                .iter()
                .copied()
                .enumerate()
                .map(|(i, product)| Outgoing::new(product, DVec3::ZERO, DVec3::ZERO, release, i)),
        );
        self.record_decay(DecayRecord {
            parent: mode.decay.parent,
            daughters: mode.decay.daughters.clone(),
        });
        self.meson_decay = Some(MesonEvent {
            mode,
            products,
            release,
        });
    }

    /// Turn one valence d into u and retain the selected channel's products.
    /// Preserve color and geometry at the weak vertex.
    pub fn decay_neutron(&mut self, channel: DecayChannel) {
        if self.species() == Baryon::NEUTRON {
            let origin = self.strong_motion().quarks[1].position;
            self.set_baryon(Baryon::PROTON);
            self.collision = None;
            self.event = None;
            let decay = Decay::seeded(
                channel,
                origin,
                self.time,
                self.time.to_bits() ^ u64::from(self.preparation).rotate_left(31),
            );
            let recoil = decay.products[0].four.velocity();
            let release = decay.mediator.release;
            let vertex = decay.mediator.vertex();
            self.outgoing.extend(
                decay.products[1..]
                    .iter()
                    .enumerate()
                    .map(|(i, &product)| Outgoing::new(product, vertex, recoil, release, i)),
            );
            self.record_decay(DecayRecord {
                parent: ProductKind::Neutron,
                daughters: decay.products.iter().map(|p| p.kind).collect(),
            });
            self.decay = Some(decay);
        }
    }

    /// Check whether the visible beam flight or product separation has finished.
    pub fn reaction_busy(&self) -> bool {
        self.event
            .as_ref()
            .is_some_and(|event| self.time < event.ready_at())
    }

    /// Launch an allowed beam toward the current resting target.
    pub fn launch_formation(&mut self, channel: Formation) {
        if !self.shows_baryon() || self.species != channel.target || self.reaction_busy() {
            return;
        }
        self.decay = None;
        self.collision = None;
        self.event = Some(Event::Formation {
            channel,
            start: self.time,
        });
    }

    /// Start decay after the preceding animation finishes.
    pub fn decay_baryon(&mut self, mode: &'static DecayMode, cascade: bool) {
        if !self.shows_baryon() || self.species != mode.parent || self.reaction_busy() {
            return;
        }
        self.start_baryon_decay(mode, cascade);
    }

    /// Allow immediate decay of the current resonance/hyperon after beam impact.
    pub fn can_force_decay(&self, mode: &DecayMode) -> bool {
        self.shows_baryon()
            && self.species == mode.parent
            && !matches!(self.species, Baryon::PROTON | Baryon::NEUTRON)
            && !matches!(&self.event, Some(Event::Formation { start, .. }) if self.time < start + BEAM_TRAVEL)
    }

    /// Start the selected transition immediately with current baryon recoil.
    pub fn force_decay_baryon(&mut self, mode: &'static DecayMode) {
        if self.can_force_decay(mode) {
            self.start_baryon_decay(mode, false);
        }
    }

    /// Record products, transfer the daughter-baryon four-momentum and change composition.
    pub(crate) fn start_baryon_decay(&mut self, mode: &'static DecayMode, cascade: bool) {
        let parent = self.event.as_ref().map_or_else(
            || FourMomentum::rest(mode.parent.state().mass),
            Event::tracked_four,
        );
        let origin = self.junction();
        let products = mode.sample(
            parent,
            self.time + f64::from(self.preparation) * 0.6180339887498949,
        );
        self.record_decay(DecayRecord {
            parent: ProductKind::Baryon(mode.parent),
            daughters: mode.products.clone(),
        });
        let recoil = products[0].four.velocity();
        let release = self.time + PRODUCT_RELEASE;
        let index = self.outgoing.len();
        self.outgoing.extend(
            products[1..]
                .iter()
                .enumerate()
                .map(|(i, &product)| Outgoing::new(product, origin, recoil, release, index + i)),
        );
        self.set_baryon(mode.daughter());
        self.decay = None;
        self.collision = None;
        self.event = Some(Event::Decay {
            mode,
            products,
            origin,
            start: self.time,
            cascade,
        });
    }

    /// Complete absorption at collision and start the next cascade step.
    fn advance_reaction(&mut self, previous_time: f64) {
        match &self.event {
            Some(Event::Formation { channel, start })
                if previous_time < start + BEAM_TRAVEL && self.time >= start + BEAM_TRAVEL =>
            {
                self.set_baryon(channel.resonance);
            }
            Some(event @ Event::Decay { cascade: true, .. })
                if !self.clock.enabled
                    && previous_time < event.ready_at()
                    && self.time >= event.ready_at() =>
            {
                if let Some(mode) = DecayMode::for_baryon(self.species).first() {
                    self.decay_baryon(mode, true);
                }
            }
            _ => {}
        }
    }

    /// Start an event, preparing a free target if its species changes.
    pub fn launch_weak(&mut self, reaction: Reaction, kinetic: f64) {
        let Some(mut collision) = Collision::new(reaction, kinetic, self.time) else {
            return;
        };
        if let Some(target) = reaction.incoming[0].baryon()
            && (self.species != target
                || self
                    .decay
                    .as_ref()
                    .is_some_and(|d| d.channel == DecayChannel::Bound))
        {
            self.prepare(target);
            collision.set_start(self.time);
        }
        self.decay = None;
        self.event = None;
        self.collision = Some(collision);
    }

    /// Change flavor at collision and emit products after displaying the weak vertex.
    fn apply_collision(&mut self, previous_time: f64) {
        let Some(collision) = &self.collision else {
            return;
        };
        let impact = collision.start + IMPACT;
        if previous_time < impact
            && self.time >= impact
            && let Some(species) = collision.reaction.outgoing[0].baryon()
        {
            self.set_baryon(species);
        }
        let Some(collision) = self.collision.as_ref() else {
            return;
        };
        let release = collision.mediator.release;
        if previous_time < release && self.time >= release {
            let baryon = collision.reaction.outgoing[0].baryon().is_some();
            let recoil = if baryon {
                collision.products[0].four.velocity()
            } else {
                DVec3::ZERO
            };
            let vertex = collision.mediator.vertex();
            self.outgoing.extend(
                collision.products[usize::from(baryon)..]
                    .iter()
                    .enumerate()
                    .map(|(i, &product)| Outgoing::new(product, vertex, recoil, release, i)),
            );
        }
    }

    /// Valence-quark positions in the center-of-mass frame.
    pub fn positions(&self) -> [DVec3; 3] {
        self.quarks.map(|q| q.position)
    }

    /// Total electric charge of the valence subsystem in units of e.
    /// Each virtual pair adds zero net charge.
    pub fn electric_charge(&self) -> i32 {
        self.quarks
            .iter()
            .map(|q| q.flavor.charge_in_thirds())
            .sum::<i32>()
            / 3
    }

    /// Effective-potential junction in physical model coordinates.
    pub fn junction(&self) -> DVec3 {
        flux_junction(self.positions())
    }

    /// Build a spatial configuration about a fixed field junction.
    pub fn strong_motion(&self) -> StrongMotion {
        let offsets: [Motion; 3] = std::array::from_fn(|i| valence_fluctuation(self.time, i));
        let center = offsets.iter().map(|p| p.position).sum::<DVec3>() / 3.0;
        let drift = offsets.iter().map(|p| p.velocity).sum::<DVec3>() / 3.0;
        // If the three-quark center coincides with the junction, all four points are necessarily
        // coplanar. An independent mode allows the junction outside the quark plane,
        // without moving the junction itself or changing force-model coordinates.
        let collective = valence_collective_motion(self.time);
        let quarks = std::array::from_fn(|i| {
            let base = self.quarks[i].motion();
            Motion {
                position: base.position + offsets[i].position - center + collective.position,
                velocity: base.velocity + offsets[i].velocity - drift + collective.velocity,
            }
        });
        let junction = Motion::stationary(DVec3::ZERO);
        StrongMotion {
            quarks,
            junction,
            branches: std::array::from_fn(|i| FluxBranch::new(junction, quarks[i], self.time, i)),
        }
    }

    /// Total length of the three confinement branches.
    pub fn flux_length(&self) -> f64 {
        let junction = self.junction();
        self.positions()
            .into_iter()
            .map(|p| p.distance(junction))
            .sum()
    }

    /// Mean distance across the three interquark edges.
    pub fn mean_separation(&self) -> f64 {
        EDGES
            .iter()
            .map(|&(i, j)| self.quarks[i].position.distance(self.quarks[j].position))
            .sum::<f64>()
            / 3.0
    }

    /// Kinetic and potential energy in arbitrary model units.
    pub fn energy(&self) -> f64 {
        let kinetic = self
            .quarks
            .iter()
            .map(|q| 0.5 * q.velocity.length_squared())
            .sum::<f64>();
        let potential = EDGES
            .iter()
            .map(|&(i, j)| {
                let r = self.quarks[i]
                    .position
                    .distance_squared(self.quarks[j].position);
                let s = (r + SOFTENING * SOFTENING).sqrt();
                -COULOMB / s + CORE / (s * s)
            })
            .sum::<f64>();
        kinetic + TENSION * self.flux_length() + potential
    }

    /// Absorption count for the selected channel.
    pub fn completed(&self, channel: Channel) -> u64 {
        self.completed[channel.index()]
    }

    /// Intermediate charge carriers in the current step.
    /// Current-event paths: the same samples that position visual gluons.
    pub(crate) fn gluon_paths(&self, motion: &StrongMotion) -> Vec<Vec<DVec3>> {
        let Some(mut exchange) = self.exchange else {
            return Vec::new();
        };
        let mut paths = Vec::new();
        let mut current = [Vec::new(), Vec::new()];
        let mut phase = None;
        for i in 0..=160 {
            exchange.age = exchange.process.duration() * i as f64 / 160.0;
            let event = exchange.sample(motion);
            let next = std::mem::discriminant(&event.phase);
            if phase != Some(next) {
                for path in &mut current {
                    if !path.is_empty() {
                        paths.push(std::mem::take(path));
                    }
                }
                phase = Some(next);
            }
            match event.carriers {
                Carriers::One(f) => current[0].push(f.motion.position),
                Carriers::Two(fs) => {
                    for (path, f) in current.iter_mut().zip(fs) {
                        path.push(f.motion.position);
                    }
                }
                Carriers::Pair(_) => {}
            }
        }
        paths.extend(current.into_iter().filter(|p| !p.is_empty()));
        paths
    }

    pub fn interaction(&self, motion: &StrongMotion) -> Option<Interaction> {
        Some(self.exchange?.sample(motion))
    }

    /// Manually prepare a free lepton to study its decay chain.
    pub fn add_lepton(&mut self, kind: ProductKind) {
        let mass = kind.mass();
        // Different directions distinguish simultaneously prepared particles even when paused.
        let phase = (self.outgoing.len() + self.past_particles.len()) as f64 * 2.399963229728653;
        let momentum = DVec3::new(
            0.1 * mass * phase.cos(),
            0.1 * mass * phase.sin(),
            0.02 * mass,
        );
        self.outgoing.push(Outgoing::new(
            super::decay::Product {
                kind,
                four: FourMomentum {
                    energy: mass.hypot(momentum.length()),
                    momentum,
                },
            },
            DVec3::ZERO,
            DVec3::ZERO,
            self.time,
            self.outgoing.len(),
        ));
    }
    /// Stop observation at the vertex; new products are immediately available in the scene.
    pub(crate) fn pause_at_decay(&mut self) {
        self.playing = false;
        for f in &mut self.outgoing {
            f.reveal_at(self.time);
        }
    }
    /// Add an event to both the log and persistent timeline.
    pub(crate) fn record_decay(&mut self, record: DecayRecord) {
        self.record_decay_at(record, DVec3::ZERO, crate::inspection::ROOT_ID, DVec3::ZERO);
    }
    /// Record the shared physical vertex and its virtual carrier at the initial point.
    pub(crate) fn record_decay_at(
        &mut self,
        record: DecayRecord,
        origin: DVec3,
        parent: u64,
        momentum: DVec3,
    ) {
        // The primary neutron already has a detailed d→u vertex with the same W.
        if !(parent == crate::inspection::ROOT_ID
            && record.parent.baryon() == Some(Baryon::NEUTRON))
            && let Some(vertex) = crate::weak::DecayVertex::new(
                record.clone(),
                parent,
                origin,
                momentum,
                self.time,
                self.timeline.len(),
            )
        {
            self.weak_vertices.push(vertex);
        }
        let physical = self.physical_event_time.is_some() || self.clock.enabled;
        let time = self.physical_event_time.unwrap_or(if physical {
            self.clock.elapsed
        } else {
            self.time
        });
        self.timeline.push(crate::clock::TimedDecay {
            time,
            physical,
            clock_time: self.physical_event_time.unwrap_or(self.clock.elapsed),
            record: record.clone(),
        });
        self.decay_history.push(record);
        if self.physical_event_time.is_none() && self.clock.pause_on_decay {
            self.pause_at_decay();
        }
    }

    /// Start weak decay of the selected free μ±, preserving vertex and kinematics.
    pub fn decay_lepton(&mut self, id: u64) {
        if let Some(i) = self.outgoing.iter().position(|f| {
            f.id() == id
                && matches!(
                    f.product.kind,
                    ProductKind::Muon
                        | ProductKind::Antimuon
                        | ProductKind::Tau
                        | ProductKind::Antitau
                )
        }) {
            let mut old = self.outgoing.swap_remove(i);
            old.select_channel(&self.decay_choices);
            let snapshot = old.snapshot(self.time, physbox_common::tr!("Decayed"));
            let (origin, parent, momentum) = (
                snapshot.position,
                snapshot.id,
                snapshot.product.four.momentum,
            );
            self.past_particles.push(snapshot);
            if let Some(record) = old.emit_physical(self.time, &mut self.outgoing) {
                self.record_decay_at(record, origin, parent, momentum);
            }
        }
    }

    /// Advance the model with fixed steps independent of frame rate.
    pub fn tick(&mut self, seconds: f64) {
        if !self.playing || !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        for f in &mut self.outgoing {
            f.set_boundary(self.exit_policy, self.exit_delay);
        }
        let mut clock = std::mem::take(&mut self.clock);
        clock.advance(self, seconds);
        self.clock = clock;
        if !self.playing {
            return;
        }
        self.step_remainder += seconds.min(0.1) * self.speed.clamp(0.25, 4.0);
        while self.playing && self.step_remainder >= STEP {
            self.step_remainder -= STEP;
            let previous_time = self.time;
            self.time += STEP;
            self.apply_collision(previous_time);
            self.advance_reaction(previous_time);
            if !self.playing {
                break;
            }
            for f in &mut self.outgoing {
                f.set_boundary(self.exit_policy, self.exit_delay);
            }
            let mut records = Vec::new();
            outgoing::advance_limited(
                &mut self.outgoing,
                self.time,
                &mut records,
                &mut self.past_particles,
                self.clock.pause_on_decay,
            );
            for event in records {
                self.record_decay_at(event.record, event.position, event.parent, event.momentum);
            }
            if self.meson.is_none() {
                self.advance_positions();
                self.advance_exchange();
            }
        }
        if self
            .exposure_history
            .last()
            .is_none_or(|(t, _)| self.time - *t >= 0.06)
        {
            let motion = self.strong_motion();
            if let Some(event) = self.interaction(&motion) {
                self.exposure_history.push((self.time, event));
            }
        }
        self.weak_vertices.retain(|v| self.time < v.flight.release);
        self.exposure_history.retain(|(t, _)| self.time - *t < 1.6);
    }

    /// Velocity Verlet step with equal effective masses.
    fn advance_positions(&mut self) {
        let acceleration = accelerations(self.positions());
        for (q, a) in self.quarks.iter_mut().zip(acceleration) {
            q.velocity += 0.5 * STEP * a;
            q.position += STEP * q.velocity;
        }
        let acceleration = accelerations(self.positions());
        for (q, a) in self.quarks.iter_mut().zip(acceleration) {
            q.velocity += 0.5 * STEP * a;
        }
    }

    /// Finish absorption or begin the next emission after a short pause.
    fn advance_exchange(&mut self) {
        if let Some(mut exchange) = self.exchange {
            exchange.age += STEP;
            if exchange.age < exchange.process.duration() {
                self.exchange = Some(exchange);
            } else {
                if exchange.flow.diagonal.is_none() {
                    self.quarks[exchange.to].color = exchange.flow.color;
                }
                self.completed[exchange.process.channel().index()] += 1;
                self.exchange = None;
                self.waiting = EXCHANGE_PAUSE;
            }
            return;
        }
        self.waiting -= STEP;
        if self.waiting <= 0.0 {
            let channel = self.channel.unwrap_or_else(|| {
                let next = Channel::ALL[self.next_auto];
                self.next_auto = (self.next_auto + 1) % Channel::ALL.len();
                next
            });
            self.start_exchange(channel);
        }
    }

    /// Change emitter colors and record equivalent color transfer in carriers.
    fn start_exchange(&mut self, channel: Channel) {
        let from = SOURCES[self.next_source];
        let to = (from + 1) % self.quarks.len();
        let helper = 3 - from - to;
        self.next_source = (self.next_source + 1) % SOURCES.len();
        let mut flow = ColorFlow::new(self.quarks[from].color, self.quarks[to].color);
        if channel == Channel::Direct && self.completed(Channel::Direct) % 5 == 4 {
            let [a, b] = crate::gluon::Gluon::CARTAN;
            let source = self.quarks[from].color;
            let target = self.quarks[to].color;
            let wa = (a.coupling(source) * a.coupling(target)).abs();
            let wb = (b.coupling(source) * b.coupling(target)).abs();
            // Visual-component scheduling only: these weights are not QCD cross sections.
            let random = unit_hash(
                (self.completed(Channel::Direct) as u32)
                    .wrapping_mul(731)
                    .wrapping_add(self.next_source as u32),
            );
            let component = if random * (wa + wb) < wa { a } else { b };
            if let Some(diagonal) = ColorFlow::diagonal(component, source, target) {
                flow = diagonal;
            }
        }
        let process = match channel {
            Channel::Direct => {
                if flow.diagonal.is_none() {
                    self.quarks[from].color = flow.anticolor;
                }
                Process::Direct
            }
            Channel::Sea => {
                self.quarks[from].color = flow.anticolor;
                let flavors = [Flavor::Up, Flavor::Down, Flavor::Strange];
                Process::Sea(flavors[self.completed(Channel::Sea) as usize % flavors.len()])
            }
            Channel::Fusion => {
                let intermediate = self.quarks[helper].color;
                self.quarks[from].color = intermediate;
                self.quarks[helper].color = flow.anticolor;
                Process::Fusion {
                    helper,
                    intermediate,
                }
            }
        };
        self.exchange = Some(Exchange {
            from,
            to,
            flow,
            process,
            age: 0.0,
        });
    }
}

/// The Fermat point minimizes total branch length; an internal junction has 120° angles.
/// At angles ≥120°, the junction lies on that vertex, including degenerate triangles.
fn flux_junction(positions: [DVec3; 3]) -> DVec3 {
    let mut weights = [0.0; 3];
    for (i, weight) in weights.iter_mut().enumerate() {
        let u = positions[(i + 1) % 3] - positions[i];
        let v = positions[(i + 2) % 3] - positions[i];
        let lengths = u.length() * v.length();
        let dot = u.dot(v);
        if lengths <= 1e-20 || 2.0 * dot <= -lengths {
            return positions[i];
        }
        // Barycentric weight a / sin(A + 60°), where a is the opposite side.
        let shifted_sine = (u.cross(v).length() + 3.0_f64.sqrt() * dot) / (2.0 * lengths);
        *weight = u.distance(v) / shifted_sine.max(1e-15);
    }
    let total: f64 = weights.iter().sum();
    positions
        .into_iter()
        .zip(weights)
        .map(|(p, w)| p * (w / total))
        .sum()
}

/// Gradient of Y confinement and regularized pair corrections.
fn accelerations(positions: [DVec3; 3]) -> [DVec3; 3] {
    let junction = flux_junction(positions);
    let offsets = positions.map(|p| junction - p);
    let mut result = offsets.map(|d| TENSION * d.normalize_or_zero());
    if let Some(i) = offsets.iter().position(|d| d.length_squared() <= 1e-24) {
        // For a zero-length branch, the other two branch forces pass to the junction quark.
        result[i] = -(result[(i + 1) % 3] + result[(i + 2) % 3]);
    }
    for (i, j) in EDGES {
        let d = positions[j] - positions[i];
        let s = (d.length_squared() + SOFTENING * SOFTENING).sqrt();
        let derivative = COULOMB / (s * s) - 2.0 * CORE / s.powi(3);
        let a = d * (derivative / s);
        result[i] += a;
        result[j] -= a;
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn gluon_carrier_wanders_in_three_dimensions_near_the_field_and_hits_endpoints() {
        let mut variation = DVec3::ZERO;
        for index in 0..3 {
            for step in 0..100 {
                let branch = FluxBranch::new(
                    Motion::stationary(DVec3::ZERO),
                    Motion::stationary(DVec3::new(1.0, 0.4, 0.3)),
                    step as f64 * 0.07,
                    index,
                );
                for t in [0.0, 0.2, 0.5, 0.8, 1.0] {
                    let offset = branch.carrier(t, 0.0).position - branch.sample(t, 0.0).position;
                    assert!(offset.length() < 0.12);
                    variation = variation.max(offset.abs());
                    if t == 0.0 || t == 1.0 {
                        assert!(offset.length() < 1e-14);
                    }
                }
            }
        }
        assert!(variation.min_element() > 0.005);
    }
    #[test]
    fn cartan_exchange_preserves_both_colors_and_forbids_zero_vertices() {
        use crate::gluon::Gluon;
        let [g3, g8] = Gluon::CARTAN;
        assert!(ColorFlow::diagonal(g3, ColorCharge::Blue, ColorCharge::Red).is_none());
        assert!(ColorFlow::diagonal(g8, ColorCharge::Blue, ColorCharge::Red).is_some());
        for component in [g3, g8] {
            let mut sim = Hadron::default();
            let before = sim.quarks.map(|q| q.color);
            sim.exchange = Some(Exchange {
                from: 0,
                to: 1,
                flow: ColorFlow::diagonal(component, before[0], before[1]).unwrap(),
                process: Process::Direct,
                age: 0.0,
            });
            while sim.exchange.is_some() {
                sim.advance_exchange();
                assert_eq!(sim.quarks.map(|q| q.color), before);
                assert_eq!(color_balance(&sim), [1; 3]);
                if let Some(e) = sim.interaction(&sim.strong_motion()) {
                    let Carriers::One(f) = e.carriers else {
                        panic!("unsupported diagonal vertex")
                    };
                    assert_eq!((f.source, f.target), (0, 1));
                }
            }
        }
    }
    use super::*;
    use crate::decay::ProductKind;

    /// A resonance forms at collision and retains an available inverse-decay channel.
    #[test]
    fn pion_forms_delta_at_impact_and_pause_freezes_the_beam() {
        let mut sim = Hadron::default();
        let delta = Baryon::from_key("Delta(1232)++").unwrap();
        let formation = Formation::for_target(Baryon::PROTON)
            .iter()
            .copied()
            .find(|channel| channel.resonance == delta)
            .unwrap();
        assert_eq!(formation.beam, ProductKind::from_key("pi+").unwrap());
        sim.launch_formation(formation);
        for _ in 0..8 {
            sim.tick(0.1);
        }
        assert_eq!(sim.species(), Baryon::PROTON);
        sim.playing = false;
        sim.tick(0.1);
        assert_eq!(sim.species(), Baryon::PROTON);
        sim.playing = true;
        sim.tick(0.1);
        assert_eq!(sim.species(), delta);
        assert_eq!(sim.quarks.map(|q| q.flavor), [Flavor::Up; 3]);
        assert_eq!(sim.electric_charge(), 2);
        let mode = &DecayMode::for_baryon(delta)[0];
        sim.decay_baryon(mode, false);
        assert_eq!(sim.species(), delta, "formation is still in progress");
        for _ in 0..3 {
            sim.tick(0.1);
        }
        sim.decay_baryon(mode, false);
        assert_eq!(sim.species(), Baryon::PROTON);
    }

    /// The button accounts for collision time and permits manual cascade continuation while paused.
    #[test]
    fn forced_decay_uses_the_current_baryons_recoil_without_waiting() {
        let mut sim = Hadron::default();
        let lambda = Baryon::from_key("Lambda0").unwrap();
        let sigma = Baryon::from_key("Sigma0").unwrap();
        let lambda_decay = DecayMode::for_baryon(lambda)
            .iter()
            .find(|mode| mode.daughter() == Baryon::NEUTRON)
            .unwrap();
        let sigma_decay = &DecayMode::for_baryon(sigma)[0];
        let formation = Formation::for_target(lambda)
            .iter()
            .copied()
            .find(|channel| channel.resonance == sigma && channel.beam == ProductKind::Photon)
            .unwrap();

        sim.prepare(lambda);
        sim.launch_formation(formation);
        assert!(!sim.can_force_decay(lambda_decay));
        sim.force_decay_baryon(lambda_decay);
        assert!(matches!(sim.event, Some(Event::Formation { .. })));
        for _ in 0..9 {
            sim.tick(0.1);
        }
        assert_eq!(sim.species(), sigma);
        assert!(sim.reaction_busy());
        sim.playing = false;
        let time = sim.time;

        for mode in [sigma_decay, lambda_decay] {
            assert!(sim.can_force_decay(mode));
            let parent = sim.event.as_ref().unwrap().tracked_four();
            sim.force_decay_baryon(mode);
            let Some(Event::Decay {
                products,
                start,
                cascade: false,
                ..
            }) = &sim.event
            else {
                panic!("expected the selected forced decay");
            };
            assert_eq!(*start, time);
            assert_eq!(sim.species(), mode.daughter());
            let energy: f64 = products.iter().map(|product| product.four.energy).sum();
            let momentum: DVec3 = products.iter().map(|product| product.four.momentum).sum();
            assert!((energy - parent.energy).abs() < 1e-8);
            assert!(momentum.distance(parent.momentum) < 1e-8);
        }
        sim.tick(0.1);
        assert_eq!(sim.time, time);
        assert_eq!(sim.species(), Baryon::NEUTRON);
    }

    /// The cascade transfers recoil to the next decay; reset restores the target.
    #[test]
    fn omega_cascade_transfers_recoil_to_the_lambda_decay() {
        let mut sim = Hadron::default();
        let omega = Baryon::from_key("Omega-").unwrap();
        let lambda = Baryon::from_key("Lambda0").unwrap();
        sim.prepare(omega);
        assert_eq!(sim.quarks.map(|q| q.flavor), [Flavor::Strange; 3]);
        sim.decay_baryon(&DecayMode::for_baryon(omega)[0], true);
        assert_eq!(sim.species(), lambda);
        let recoil = sim.event.as_ref().unwrap().tracked_four();
        assert!(recoil.momentum.length() > 100.0);
        for _ in 0..23 {
            sim.tick(0.1);
        }
        assert_eq!(sim.species(), Baryon::PROTON);
        let Some(Event::Decay { products, mode, .. }) = &sim.event else {
            panic!("expected the second step of the cascade");
        };
        assert_eq!(mode.parent, lambda);
        let momentum: DVec3 = products.iter().map(|product| product.four.momentum).sum();
        let energy: f64 = products.iter().map(|product| product.four.energy).sum();
        assert!(momentum.distance(recoil.momentum) < 1e-8);
        assert!((energy - recoil.energy).abs() < 1e-8);
        sim.reset();
        assert_eq!(sim.species(), omega);
        assert!(sim.event.is_none());
    }

    /// The next cascade step preserves flying particles; pause freezes their decay lifetime.
    #[test]
    fn outgoing_pion_survives_the_next_baryon_transition_until_it_decays() {
        let mut sim = Hadron::default();
        let delta = Baryon::from_key("Delta(1600)++").unwrap();
        let daughter = Baryon::from_key("Delta(1232)+").unwrap();
        sim.prepare(delta);
        let mode = DecayMode::for_baryon(delta)
            .iter()
            .find(|mode| mode.daughter() == daughter && mode.products.len() == 2)
            .unwrap();
        sim.force_decay_baryon(mode);
        let pion = sim.outgoing[0].product.kind;
        assert_eq!(pion, ProductKind::from_key("pi+").unwrap());
        for _ in 0..5 {
            sim.tick(0.1);
        }
        let before = sim.outgoing[0].sample(sim.time).unwrap().0.position;
        sim.playing = false;
        sim.force_decay_baryon(&DecayMode::for_baryon(daughter)[0]);
        assert_eq!(sim.outgoing.len(), 2);
        for _ in 0..20 {
            sim.tick(0.1);
        }
        assert_eq!(sim.outgoing[0].sample(sim.time).unwrap().0.position, before);
        sim.playing = true;
        for _ in 0..6 {
            sim.tick(0.1);
        }
        // The first pion has left the list and the next step has emitted another particle.
        assert!(
            sim.outgoing
                .iter()
                .all(|flight| flight.product.kind != pion)
        );
        assert!(
            sim.outgoing
                .iter()
                .any(|flight| flight.product.kind == ProductKind::Antimuon)
        );
        // Account for minimum exit delay and retained daughter paths.
        for _ in 0..120 {
            sim.tick(0.1);
        }
        assert!(sim.outgoing.is_empty());
    }
    use crate::weak::WeakMode;

    /// Free weak products start at the end of the W's visible path.
    #[test]
    fn weak_products_continue_from_the_moving_mediator_vertex() {
        let mut sim = Hadron::default();
        for channel in DecayChannel::ALL {
            sim.prepare(Baryon::NEUTRON);
            let origin = sim.strong_motion().quarks[1].position;
            sim.decay_neutron(channel);
            let w = &sim.decay.as_ref().unwrap().mediator;
            let at = w.release;
            let end = w.vertex();
            assert_eq!(w.sample(sim.time).unwrap().position, origin);
            assert!(origin.distance(w.sample(sim.time + 0.3).unwrap().position) > 0.2);
            assert!(w.sample(at - 1e-6).unwrap().position.distance(end) < 1e-6);
            assert!(w.sample(at).is_none());
            assert!(
                sim.outgoing
                    .iter()
                    .all(|flight| flight.sample(at - 1e-6).is_none())
            );
            assert!(
                sim.outgoing
                    .iter()
                    .all(|flight| flight.sample(at).unwrap().0.position == end)
            );
        }
        for (target, beam) in [
            (ProductKind::Proton, ProductKind::Antineutrino),
            (ProductKind::Neutron, ProductKind::Neutrino),
        ] {
            sim.prepare(Baryon::PROTON);
            sim.tick(0.1);
            sim.launch_weak(
                Reaction::find(WeakMode::Charged, target, beam).unwrap(),
                2.0,
            );
            let collision = sim.collision.as_ref().unwrap();
            let impact = collision.start + IMPACT;
            let w = &collision.mediator;
            let at = w.release;
            let end = w.vertex();
            assert_eq!(w.sample(impact).unwrap().position, DVec3::ZERO);
            assert!(w.sample(impact + 0.3).unwrap().position.length() > 0.2);
            assert!(w.sample(at - 1e-6).unwrap().position.distance(end) < 1e-6);
            for _ in 0..16 {
                sim.tick(0.1);
            }
            assert_eq!(sim.outgoing.len(), 1);
            assert_eq!(sim.outgoing[0].sample(at).unwrap().0.position, end);
        }
    }

    /// Transformation follows approach and uses the shared simulation clock.
    #[test]
    fn weak_collision_changes_target_only_when_it_reaches_the_vertex() {
        let mut sim = Hadron::default();
        let reaction = Reaction::find(
            WeakMode::Charged,
            ProductKind::Proton,
            ProductKind::Antineutrino,
        )
        .unwrap();
        sim.launch_weak(reaction, 1.0);
        assert!(sim.collision.is_none());
        sim.launch_weak(reaction, 2.0);
        for _ in 0..7 {
            sim.tick(0.1);
        }
        sim.playing = false;
        sim.tick(0.1);
        assert_eq!(sim.species(), Baryon::PROTON);
        assert_eq!(sim.electric_charge(), 1);

        sim.playing = true;
        sim.tick(0.1);
        sim.tick(0.1);
        assert_eq!(sim.species(), Baryon::NEUTRON);
        assert_eq!(sim.electric_charge(), 0);
        assert_eq!(
            sim.quarks.map(|q| q.flavor),
            [Flavor::Up, Flavor::Down, Flavor::Down]
        );

        let elastic = Reaction::find(
            WeakMode::Neutral,
            ProductKind::Neutron,
            ProductKind::Neutrino,
        )
        .unwrap();
        sim.launch_weak(elastic, 2.0);
        for _ in 0..10 {
            sim.tick(0.1);
        }
        assert_eq!(sim.species(), Baryon::NEUTRON);
        assert_eq!(sim.electric_charge(), 0);
    }

    /// Verify one-quark transformation and restart from a neutron.
    #[test]
    fn neutron_decays_once_without_changing_color_or_positions() {
        let mut sim = Hadron::default();
        sim.prepare(Baryon::NEUTRON);
        assert_eq!(
            sim.quarks.map(|q| q.flavor),
            [Flavor::Up, Flavor::Down, Flavor::Down]
        );
        assert_eq!(sim.electric_charge(), 0);
        for channel in DecayChannel::ALL {
            sim.tick(0.1);
            sim.tick(0.1);
            let colors = sim.quarks.map(|q| q.color);
            let positions = sim.positions();
            sim.decay_neutron(channel);
            assert_eq!(sim.species(), Baryon::PROTON);
            assert_eq!(sim.electric_charge(), 1);
            assert_eq!(
                sim.quarks.map(|q| q.flavor),
                [Flavor::Up, Flavor::Up, Flavor::Down]
            );
            assert_eq!(sim.quarks.map(|q| q.color), colors);
            assert_eq!(sim.positions(), positions);
            sim.decay_neutron(DecayChannel::Beta);
            assert_eq!(sim.decay.as_ref().unwrap().channel, channel);
            sim.reset();
            assert_eq!(sim.species(), Baryon::NEUTRON);
            assert!(sim.decay.is_none());
        }
    }

    /// New preparation clears the log; secondary decays continue the current chain.
    #[test]
    fn decay_history_resets_on_preparation_and_follows_secondary_events() {
        let mut sim = Hadron::default();
        sim.prepare(Baryon::NEUTRON);
        sim.decay_neutron(DecayChannel::Beta);
        assert_eq!(sim.decay_history.len(), 1);
        for _ in 0..7 {
            sim.tick(0.1);
        }
        assert_eq!(sim.decay_history[0].parent, ProductKind::Neutron);

        let omega = Baryon::from_key("Omega-").unwrap();
        let pion = ProductKind::from_key("pi-").unwrap();
        sim.prepare(omega);
        assert!(sim.decay_history.is_empty());
        assert!(sim.past_particles.is_empty());
        let mode = DecayMode::for_baryon(omega)
            .iter()
            .find(|mode| mode.products[1..] == [pion])
            .unwrap();
        sim.force_decay_baryon(mode);
        for _ in 0..25 {
            sim.tick(0.1);
        }
        let parents: Vec<_> = sim.decay_history.iter().map(|event| event.parent).collect();
        assert_eq!(
            parents,
            [ProductKind::Baryon(omega), pion, ProductKind::Muon]
        );
        assert_eq!(
            sim.decay_history[2].daughters,
            [
                ProductKind::Electron,
                ProductKind::Antineutrino,
                ProductKind::MuonNeutrino,
            ]
        );
    }

    /// Verify junction angles and its vertex limit as the triangle opens.
    #[test]
    fn junction_minimizes_three_branch_lengths() {
        let positions = [DVec3::ZERO, DVec3::X, DVec3::Y];
        let junction = flux_junction(positions);
        let directions = positions.map(|p| (p - junction).normalize());
        for (i, j) in EDGES {
            assert!((directions[i].dot(directions[j]) + 0.5).abs() < 1e-12);
        }
        for positions in [
            [DVec3::ZERO, DVec3::X, -DVec3::X],
            [DVec3::ZERO, DVec3::X, DVec3::new(-1.0, 0.4, 0.0)],
            [DVec3::ZERO, DVec3::ZERO, DVec3::X],
        ] {
            assert_eq!(flux_junction(positions), DVec3::ZERO);
            assert!(accelerations(positions).into_iter().sum::<DVec3>().length() < 1e-10);
        }
    }

    /// Verify confinement, total momentum and energy error over extended motion.
    #[test]
    fn potential_keeps_quarks_bound_and_preserves_energy() {
        let mut proton = Hadron::default();
        let energy = proton.energy();
        for _ in 0..7200 {
            proton.tick(1.0 / 60.0);
            assert!((proton.energy() - energy).abs() < 4e-5);
            assert!(proton.positions().iter().all(|p| p.length() < 1.0));
        }
        let total_momentum = proton.quarks.iter().map(|q| q.velocity).sum::<DVec3>();
        assert!(total_momentum.length() < 1e-10);
        assert!(proton.positions().into_iter().sum::<DVec3>().length() < 1e-9);
    }

    /// Count color minus anticolor in all carriers, including both sides of a vertex.
    fn color_balance(proton: &Hadron) -> [i32; 3] {
        let mut balance = [0; 3];
        for q in proton.quarks {
            balance[q.color as usize] += 1;
        }
        let mut add_flow = |flow: ColorFlow| {
            balance[flow.color as usize] += 1;
            balance[flow.anticolor as usize] -= 1;
        };
        if let Some(event) = proton.interaction(&proton.strong_motion()) {
            match event.carriers {
                Carriers::One(g) => add_flow(g.flow),
                Carriers::Two(gs) => gs.into_iter().for_each(|g| add_flow(g.flow)),
                Carriers::Pair(pair) => add_flow(pair.flow),
            }
        }
        balance
    }

    /// Observe both fusion stages and the virtual pair, checking balance at each step.
    #[test]
    fn exchange_conserves_color_through_pair_creation_and_gluon_fusion() {
        let mut proton = Hadron::default();
        let mut saw = [false; 4];
        for _ in 0..4800 {
            proton.tick(STEP);
            assert_eq!(color_balance(&proton), [1; 3]);
            assert_eq!(proton.electric_charge(), 1);
            let motion = proton.strong_motion();
            if let Some(event) = proton.interaction(&motion) {
                let hub = motion.junction.position;
                match (event.phase, event.carriers) {
                    (Phase::Pair, Carriers::Pair(pair)) => {
                        let (quark, antiquark) = (pair.quark.position, pair.antiquark.position);
                        saw[0] |= quark.distance(antiquark) > 0.1;
                        assert_ne!(pair.flow.color, pair.flow.anticolor);
                        saw[3] |= quark.lerp(antiquark, 0.5).distance(hub) > 0.1;
                    }
                    (Phase::BeforeFusion, Carriers::Two([a, b])) => {
                        saw[1] = true;
                        assert_eq!(a.flow.anticolor, b.flow.color);
                    }
                    (Phase::AfterFusion, Carriers::One(_)) => saw[2] = true,
                    _ => {}
                }
            }
        }
        assert_eq!(saw, [true; 4]);
        assert!(Channel::ALL.into_iter().all(|c| proton.completed(c) >= 3));
    }

    /// Repeated use of one channel transfers all three anticolors.
    #[test]
    fn repeated_exchange_visits_every_anticolor() {
        let mut sim = Hadron {
            channel: Some(Channel::Direct),
            ..Hadron::default()
        };
        let mut seen = [false; 3];
        for _ in 0..1000 {
            sim.tick(STEP);
            if let Some(exchange) = sim.exchange {
                seen[exchange.flow.anticolor as usize] = true;
            }
        }
        assert_eq!(seen, [true; 3]);
    }

    /// In every mode, a pause separates emissions and flight takes less time than before.
    #[test]
    fn exchange_launches_less_often_with_shorter_flights() {
        for (channel, previous_flight, previous_period, pair) in [
            (Channel::Direct, 0.60, 0.71, 0.0),
            (Channel::Sea, 0.45, 1.04, PAIR_TIME),
            (Channel::Fusion, 0.76, 0.87, 0.0),
        ] {
            let mut sim = Hadron {
                channel: Some(channel),
                ..Hadron::default()
            };
            let mut launches = Vec::new();
            let mut end = 0.0;
            while launches.len() < 2 {
                sim.tick(STEP);
                if sim.exchange.is_some_and(|exchange| exchange.age == 0.0) {
                    launches.push(sim.time);
                } else if launches.len() == 1 && sim.exchange.is_none() && end == 0.0 {
                    end = sim.time;
                }
                assert!(sim.time < 3.0);
            }
            let period = launches[1] - launches[0];
            assert!(period > previous_period && period < previous_period + 0.22);
            assert!(end - launches[0] - pair < 0.7 * previous_flight);
        }
    }

    /// The carrier remains near its branch with the correct velocity and pinned endpoints.
    #[test]
    fn curved_flux_connects_quarks_and_guides_the_gluons() {
        let root = Motion::stationary(DVec3::ZERO);
        let quark = Motion {
            position: DVec3::new(0.42, -0.34, 0.15),
            velocity: DVec3::new(-0.41, 0.28, 1.1),
        };
        for index in 0..3 {
            let branch = FluxBranch::new(root, quark, 1.7, index);
            for (fraction, endpoint) in [(0.0, root), (1.0, quark)] {
                let sample = branch.sample(fraction, 0.0);
                assert_eq!(sample.position, endpoint.position);
                assert_eq!(sample.velocity, endpoint.velocity);
            }
        }
    }

    #[test]
    fn sea_and_fusion_meet_at_the_same_smooth_arc_vertex() {
        let motion = Hadron::default().strong_motion();
        let pivot = crate::flux::direct(&motion, 0, 1, 0.5, 0.0).position;
        for (process, arrival, departure) in [
            (Process::Sea(Flavor::Up), PAIR_IN, PAIR_IN + PAIR_TIME),
            (
                Process::Fusion {
                    helper: 2,
                    intermediate: ColorCharge::Blue,
                },
                FUSION_IN,
                FUSION_IN,
            ),
        ] {
            let event = |age| {
                Exchange {
                    from: 0,
                    to: 1,
                    flow: ColorFlow::new(ColorCharge::Red, ColorCharge::Green),
                    process,
                    age,
                }
                .sample(&motion)
            };
            let incoming = event(arrival - 1e-8);
            match incoming.carriers {
                Carriers::One(f) => assert!(f.motion.position.distance(pivot) < 1e-6),
                Carriers::Two(fs) => {
                    for f in fs {
                        assert!(f.motion.position.distance(pivot) < 1e-6);
                    }
                }
                _ => panic!("expected incoming gluons"),
            }
            if let Carriers::One(f) = event(departure + 1e-8).carriers {
                assert!(f.motion.position.distance(pivot) < 1e-6);
                assert_eq!((f.source, f.target), (0, 1));
            } else {
                panic!("expected outgoing gluon");
            }
        }
    }

    /// Deflection stays shallow and single-curved while branches sway independently.
    #[test]
    fn plotted_paths_contain_actual_gluon_samples_in_every_channel() {
        let mut model = Hadron::default();
        let motion = model.strong_motion();
        for process in [
            Process::Direct,
            Process::Sea(Flavor::Up),
            Process::Fusion {
                helper: 2,
                intermediate: ColorCharge::Blue,
            },
        ] {
            let event = Exchange {
                from: 0,
                to: 1,
                flow: ColorFlow::new(ColorCharge::Red, ColorCharge::Green),
                process,
                age: 0.0,
            };
            model.exchange = Some(event);
            let paths = model.gluon_paths(&motion);
            assert!(!paths.is_empty());
            for i in [7, 31, 80, 151] {
                let mut sample = event;
                sample.age = process.duration() * i as f64 / 160.0;
                let flights = match sample.sample(&motion).carriers {
                    Carriers::One(f) => vec![f],
                    Carriers::Two(fs) => fs.to_vec(),
                    Carriers::Pair(_) => Vec::new(),
                };
                for flight in flights {
                    assert!(
                        paths
                            .iter()
                            .flatten()
                            .any(|p| p.distance(flight.motion.position) < 1e-12)
                    );
                }
            }
        }
    }

    #[test]
    fn flux_branches_keep_one_shallow_bend_and_sway_independently() {
        let root = Motion::stationary(DVec3::ZERO);
        let quark = Motion::stationary(DVec3::X * 0.6);
        let mut divergent = [0; 3];
        let mut visible = [0; 3];
        for frame in 0..240 {
            let time = f64::from(frame) / 30.0;
            let branches: [_; 3] = std::array::from_fn(|i| FluxBranch::new(root, quark, time, i));
            let directions = branches
                .each_ref()
                .map(|branch| branch.sample(0.5, 0.0).velocity.normalize_or_zero());
            for (i, (a, b)) in EDGES.into_iter().enumerate() {
                divergent[i] += usize::from(directions[a].dot(directions[b]) < -0.25);
            }
            for (i, branch) in branches.iter().enumerate() {
                let midpoint = branch.sample(0.5, 0.0).position - 0.5 * quark.position;
                let ratio = midpoint.length() / quark.position.length();
                assert!(ratio < 0.14);
                visible[i] += usize::from(ratio > 0.04);
                for step in 0..=32 {
                    let s = f64::from(step) / 32.0;
                    let offset = branch.sample(s, 0.0).position - s * quark.position;
                    assert!(offset.distance(4.0 * s * (1.0 - s) * midpoint) < 1e-12);
                }
            }
        }
        assert!(
            divergent.into_iter().all(|count| count > 55),
            "{divergent:?}"
        );
        assert!(visible.into_iter().all(|count| count > 65), "{visible:?}");
        let collapsed = FluxBranch::new(root, root, 1.7, 0).sample(0.5, 0.0);
        assert_eq!(collapsed.position, root.position);
        assert_eq!(collapsed.velocity, root.velocity);
    }

    /// Branches leave the quark plane in both directions without becoming spirals.
    #[test]
    fn flux_bends_cover_both_transverse_axes() {
        let root = Motion::stationary(DVec3::ZERO);
        let quark = Motion::stationary(DVec3::new(0.7, 0.25, 0.0));
        let side = DVec3::new(-0.25, 0.7, 0.0).normalize();
        for i in 0..6 {
            let mut min = DVec3::splat(f64::INFINITY);
            let mut max = DVec3::splat(f64::NEG_INFINITY);
            for frame in 0..900 {
                let b = FluxBranch::new(root, quark, frame as f64 / 30.0, i);
                let offset = b.sample(0.5, 0.0).position - quark.position * 0.5;
                let transverse = DVec3::new(offset.dot(side), offset.z, 0.0);
                min = min.min(transverse);
                max = max.max(transverse);
            }
            assert!(min.x < -0.025 && min.y < -0.025, "{i}: {min:?}");
            assert!(max.x > 0.025 && max.y > 0.025, "{i}: {max:?}");
        }
    }

    /// The valence center moves within bounds relative to the junction; the base model stays fixed.
    #[test]
    fn valence_fluctuations_keep_a_stable_center() {
        let mut sim = Hadron::default();
        let mut fast_frames = 0;
        for _ in 0..720 {
            let motion = sim.strong_motion();
            let collective = valence_collective_motion(sim.time);
            assert!(collective.position.length() < 0.32);
            assert!(
                (motion.quarks.iter().map(|p| p.position).sum::<DVec3>()
                    - 3.0 * collective.position)
                    .length()
                    < 1e-10
            );
            assert!(
                (motion.quarks.iter().map(|p| p.velocity).sum::<DVec3>()
                    - 3.0 * collective.velocity)
                    .length()
                    < 1e-10
            );
            assert_eq!(motion.junction.position, DVec3::ZERO);
            assert_eq!(motion.junction.velocity, DVec3::ZERO);
            fast_frames += usize::from(motion.quarks.iter().any(|p| p.velocity.length() > 2.0));
            sim.tick(1.0 / 60.0);
        }
        assert!(fast_frames > 540, "{fast_frames} fast frames");
    }

    /// Check the volume of the junction and three endpoints, not a single string's bend.
    #[test]
    fn valence_and_junction_form_spatial_configurations() {
        let mut sim = Hadron::default();
        let mut positive = 0;
        let mut negative = 0;
        for _ in 0..1200 {
            let motion = sim.strong_motion();
            let [a, b, c] = motion.quarks.map(|q| q.position);
            let normal = (b - a).cross(c - a).normalize();
            let height = (motion.junction.position - a).dot(normal);
            positive += usize::from(height > 0.08);
            negative += usize::from(height < -0.08);
            assert!(sim.positions().iter().copied().sum::<DVec3>().length() < 1e-10);
            sim.tick(1.0 / 60.0);
        }
        assert!(positive > 120 && negative > 120, "{positive}, {negative}");
    }

    /// Current traces use the derivative of the same collective mode as cloud points.
    #[test]
    fn collective_valence_velocity_matches_displacement() {
        let dt = 1e-5;
        for i in 0..600 {
            let time = i as f64 / 30.0;
            let before = valence_collective_motion(time - dt);
            let after = valence_collective_motion(time + dt);
            let current = valence_collective_motion(time);
            let derivative = (after.position - before.position) / (2.0 * dt);
            assert!(derivative.distance(current.velocity) < 1e-6);
        }
    }

    /// Both carriers meet the gluons at vertices and move between them.
    #[test]
    fn virtual_pair_joins_the_gluon_at_both_vertices() {
        let a = Motion::stationary(DVec3::X);
        let b = Motion::stationary(DVec3::NEG_X);
        let spectator = Motion::stationary(DVec3::Z);
        let hub = Motion::stationary(DVec3::ZERO);
        for time in [0.0, PAIR_TIME] {
            let pair = pair_motion(a, b, spectator, hub, time);
            assert!(pair.iter().all(|q| q.position.length() < 1e-12));
        }
        let [q, anti] = pair_motion(a, b, spectator, hub, PAIR_TIME * 0.50);
        assert!(q.position.distance(anti.position) > 0.40);
        assert!(q.position.midpoint(anti.position).length() > 0.12);
        assert!(q.velocity.length() > 1.0 && anti.velocity.length() > 1.0);
    }
}

#[cfg(test)]
mod playback_ui_tests {
    use super::*;
    #[test]
    fn four_times_button_advances_four_times_as_much_model_time() {
        let mut slow = Hadron::default();
        let mut fast = Hadron {
            speed: 4.0,
            ..Default::default()
        };
        for _ in 0..20 {
            slow.tick(0.05);
            fast.tick(0.05);
        }
        assert!((fast.time - 4.0 * slow.time).abs() < 2.0 * STEP);
    }
}
