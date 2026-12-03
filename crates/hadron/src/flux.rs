//! Transport visual field samples along strings; these are not extra QCD events.
use crate::model::{FluxBranch, Motion, StrongMotion};
use bevy::math::DVec3;
use physbox_common::noise::unit_hash;

/// Moving sample center; fading hides the path restart near a quark.
pub(crate) struct FlowSample {
    pub motion: Motion,
    pub opacity: f32,
    pub generation: u32,
    pub junction_weight: f64,
}

/// Triangular widening between three string directions without a spherical packet.
pub(crate) struct JunctionFlare {
    arms: [DVec3; 3],
}
impl JunctionFlare {
    pub fn new(motion: &StrongMotion) -> Self {
        Self {
            arms: std::array::from_fn(|i| {
                (motion.branches[i].sample(0.22, 0.0).position - motion.junction.position)
                    .clamp_length_max(0.16)
                    * params().thickness
            }),
        }
    }
    /// Shift samples between neighboring branches; the effect vanishes away from the junction.
    pub fn offset(&self, weight: f64, index: usize, normal: DVec3) -> DVec3 {
        let arm = (index / 3) % 3;
        let blend = (0.5 + 0.25 * normal.x).clamp(0.0, 1.0);
        let stretch = (0.4 * normal.y.abs()).min(1.0) * weight;
        self.arms[arm].lerp(self.arms[(arm + 1) % 3], blend) * stretch
    }
}

fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// Staggered phases and speeds prevent a synchronized wave.
fn clock(time: f64, index: usize) -> (f64, f64, u32) {
    let seed = (index as u32).wrapping_mul(731);
    let rate = 0.55 + 0.45 * unit_hash(seed + 13);
    let cycle = time * rate + unit_hash(seed + 41);
    (cycle.rem_euclid(1.0), rate, cycle.floor() as u32)
}

/// Quark → junction → another quark, without stopping or accumulating at the junction.
pub(crate) fn baryon(motion: &StrongMotion, time: f64, index: usize) -> FlowSample {
    let (age, rate, generation) = clock(time, index);
    let source = index % 3;
    let target = (source + 1 + (index / 3) % 2) % 3;
    let fraction = if age < 0.5 {
        1.0 - 2.0 * age
    } else {
        2.0 * age - 1.0
    };
    let motion = if age < 0.5 {
        motion.branches[source].sample(1.0 - 2.0 * age, -2.0 * rate)
    } else {
        motion.branches[target].sample(2.0 * age - 1.0, 2.0 * rate)
    };
    FlowSample {
        motion,
        generation,
        junction_weight: 1.0 - smooth((fraction / 0.28).min(1.0)),
        opacity: visibility(age),
    }
}

/// Bidirectional transport along the single meson string.
pub(crate) fn meson(branch: &FluxBranch, time: f64, index: usize) -> FlowSample {
    let (age, rate, generation) = clock(time, index);
    let direction = if index.is_multiple_of(2) { 1.0 } else { -1.0 };
    let fraction = if direction > 0.0 { age } else { 1.0 - age };
    FlowSample {
        motion: branch.sample(fraction, direction * rate),
        generation,
        junction_weight: 0.0,
        opacity: visibility(age),
    }
}

/// A smooth window hides the jump from the path end to its restart.
fn visibility(age: f64) -> f32 {
    (smooth((age / 0.06).min(1.0)) * smooth(((1.0 - age) / 0.06).min(1.0))) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_checkbox_changes_the_diagnostic_flag() {
        use bevy_egui::egui;
        let ctx = egui::Context::default();
        let mut values = params();
        values.show_paths = false;
        let mut draw = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    debug_controls(ui, &mut values);
                },
            );
            output.textures_delta.clear();
            output
        };
        let output = draw(vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Show gluon trajectories" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            draw(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        assert!(values.show_paths);
    }

    #[test]
    fn debug_window_expands_to_expose_parameters() {
        std::thread::Builder::new().stack_size(16 * 1024 * 1024).spawn(|| {
        use bevy_egui::egui;
        let ctx = egui::Context::default();
        let draw = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1500.0, 1000.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| { physbox_common::workspace::set_open(ui.ctx(), physbox_common::workspace::Menu::Debug, true); debug_params(ui.ctx()) },
            );
            output.textures_delta.clear();
            output
        };
        draw(vec![]);
        let output = draw(vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "▸" => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            draw(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        for _ in 0..30 { draw(vec![]); }
        let output = draw(vec![]);
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "Center attraction")));
        }).unwrap().join().unwrap();
    }
    #[test]
    fn direct_arc_has_exact_endpoints_and_continuous_velocity_at_center() {
        let motion = crate::model::Hadron::default().strong_motion();
        for from in 0..3 {
            for to in 0..3 {
                if from == to {
                    continue;
                }
                assert!(
                    direct(&motion, from, to, 0.0, 1.0)
                        .position
                        .distance(motion.quarks[from].position)
                        < 1e-12
                );
                assert!(
                    direct(&motion, from, to, 1.0, 1.0)
                        .position
                        .distance(motion.quarks[to].position)
                        < 1e-12
                );
                let before = direct(&motion, from, to, 0.5 - 1e-7, 1.0);
                let after = direct(&motion, from, to, 0.5 + 1e-7, 1.0);
                assert!(before.velocity.distance(after.velocity) < 1e-5);
                assert!(before.position.distance(after.position) < 1e-5);
            }
        }
    }
    #[test]
    fn junction_flare_follows_three_arms_and_is_zero_outside_the_join() {
        let flare = JunctionFlare {
            arms: [
                DVec3::X * 0.16,
                DVec3::new(-0.08, 0.138, 0.0),
                DVec3::new(-0.08, -0.138, 0.0),
            ],
        };
        let mut low = DVec3::splat(f64::INFINITY);
        let mut high = DVec3::splat(f64::NEG_INFINITY);
        for index in 0..18 {
            for x in [-2.0, 0.0, 2.0] {
                let normal = DVec3::new(x, 2.0, 1.0);
                let offset = flare.offset(1.0, index, normal);
                assert_eq!(
                    offset.z, 0.0,
                    "no spherical expansion perpendicular to the arms"
                );
                assert!(offset.length() <= 0.16);
                assert_eq!(flare.offset(0.0, index, normal), DVec3::ZERO);
                low = low.min(offset);
                high = high.max(offset);
            }
        }
        assert!((high - low).x > 0.15 && (high - low).y > 0.15);
        let model = crate::model::Hadron::default();
        for index in 0..10 {
            let seed = index as u32 * 731;
            let rate = 0.55 + 0.45 * unit_hash(seed + 13);
            let offset = unit_hash(seed + 41);
            let far = baryon(&model.strong_motion(), (1.1 - offset) / rate, index);
            assert_eq!(far.junction_weight, 0.0);
        }
    }
    #[test]
    fn junction_is_crossed_without_dwell_and_cycle_reset_is_hidden() {
        let model = crate::model::Hadron::default();
        let motion = model.strong_motion();
        for index in 0..12 {
            let seed = index as u32 * 731;
            let rate = 0.55 + 0.45 * unit_hash(seed + 13);
            let offset = unit_hash(seed + 41);
            let time = (1.5 - offset) / rate;
            let before = baryon(&motion, time - 1e-7, index);
            let after = baryon(&motion, time + 1e-7, index);
            assert!(before.motion.position.distance(after.motion.position) < 1e-5);
            assert!(before.motion.velocity.length() > 0.1 && after.motion.velocity.length() > 0.1);
            let time = (2.0 - offset) / rate;
            assert!(baryon(&motion, time - 1e-7, index).opacity < 1e-8);
            assert!(baryon(&motion, time + 1e-7, index).opacity < 1e-8);
        }
        // Time near the junction follows path length, not a separate delay.
        let near = (0..1000)
            .filter(|i| {
                let t = *i as f64 / 1000.0;
                let seed = 0;
                let rate = 0.55 + 0.45 * unit_hash(seed + 13);
                let offset = unit_hash(seed + 41);
                baryon(&motion, (1.0 + t - offset) / rate, 0)
                    .motion
                    .position
                    .distance(motion.junction.position)
                    < 0.1
            })
            .count();
        assert!(near < 200);
    }
    #[test]
    fn meson_flow_is_bidirectional() {
        let branch = FluxBranch::new(
            Motion::stationary(DVec3::ZERO),
            Motion::stationary(DVec3::X),
            0.0,
            0,
        );
        for index in 0..2 {
            let sample = meson(&branch, 0.0, index);
            let direction = if index == 0 { 1.0 } else { -1.0 };
            assert!(sample.motion.velocity.x * direction > 0.0);
        }
    }
    #[test]
    fn transport_moves_with_fixed_endpoints_and_matches_its_derivative() {
        let model = crate::model::Hadron::default();
        let motion = model.strong_motion();
        for index in 0..36 {
            for step in 1..100 {
                let time = step as f64 * 0.013;
                let sample = baryon(&motion, time, index);
                let dt = 1e-6;
                let velocity = (baryon(&motion, time + dt, index).motion.position
                    - baryon(&motion, time - dt, index).motion.position)
                    / (2.0 * dt);
                let age = clock(time, index).0;
                let geometry_velocity = if age < 0.5 {
                    motion.branches[index % 3]
                        .sample(1.0 - 2.0 * age, 0.0)
                        .velocity
                } else {
                    let target = (index % 3 + 1 + (index / 3) % 2) % 3;
                    motion.branches[target]
                        .sample(2.0 * age - 1.0, 0.0)
                        .velocity
                };
                assert!((velocity - (sample.motion.velocity - geometry_velocity)).length() < 1e-5);
                assert!((0.0..=1.0).contains(&sample.opacity));
            }
        }
        assert!(
            baryon(&motion, 0.0, 0)
                .motion
                .position
                .distance(baryon(&motion, 0.1, 0).motion.position)
                > 0.01
        );
    }
}

/// Shared visual-model parameters, not measurable QCD constants.
#[derive(Clone, Copy)]
pub(crate) struct DebugParams {
    pub show_paths: bool,
    pub thickness: f64,
    pub center_pull: f64,
    pub target_pull: f64,
}
static PARAMS: std::sync::RwLock<DebugParams> = std::sync::RwLock::new(DebugParams {
    show_paths: false,
    thickness: 2.5,
    center_pull: 0.65,
    target_pull: 0.25,
});
pub(crate) fn params() -> DebugParams {
    *PARAMS.read().unwrap()
}

/// Shared visual-field preferences, also applied to embedded nucleons.
pub fn debug_params(ctx: &bevy_egui::egui::Context) {
    debug_params_with(ctx, |_| {});
}
/// Debug panel: visual-field parameters and extra hadron model statistics.
pub(crate) fn debug_params_with(
    ctx: &bevy_egui::egui::Context,
    extra: impl FnOnce(&mut bevy_egui::egui::Ui),
) {
    let mut values = params();
    let mut changed = false;
    physbox_common::workspace::menu(ctx, physbox_common::workspace::Menu::Debug, |ui| {
        changed = debug_controls(ui, &mut values);
        extra(ui);
    });
    if changed {
        *PARAMS.write().unwrap() = values;
    }
}

/// Edit a local copy; publish parameters to the shared model after UI drawing.
fn debug_controls(ui: &mut bevy_egui::egui::Ui, values: &mut DebugParams) -> bool {
    let mut changed = false;
    physbox_common::ui::section(ui, physbox_common::tr!("GLUON FIELD VISUAL MODEL"));
    changed |= ui
        .checkbox(
            &mut values.show_paths,
            physbox_common::tr!("Show gluon trajectories"),
        )
        .changed();
    use physbox_common::ui::slider_row;
    changed |= slider_row(
        ui,
        physbox_common::tr!("Junction width"),
        bevy_egui::egui::Slider::new(&mut values.thickness, 0.5..=5.0),
    )
    .changed();
    changed |= slider_row(
        ui,
        physbox_common::tr!("Center attraction"),
        bevy_egui::egui::Slider::new(&mut values.center_pull, 0.0..=1.0),
    )
    .changed();
    changed |= slider_row(
        ui,
        physbox_common::tr!("Target attraction"),
        bevy_egui::egui::Slider::new(&mut values.target_pull, 0.0..=0.8),
    )
    .changed();
    if ui.button(physbox_common::tr!("Reset")).clicked() {
        *values = DebugParams {
            show_paths: false,
            thickness: 2.5,
            center_pull: 0.65,
            target_pull: 0.25,
        };
        changed = true;
    }

    changed
}

/// One cubic arc instead of two branches with a tangent discontinuity at the center.
/// Control points bend toward junction and target; derivatives include quark motion.
pub(crate) fn direct(motion: &StrongMotion, from: usize, to: usize, t: f64, rate: f64) -> Motion {
    arc(
        motion.quarks[from],
        motion.quarks[to],
        motion.junction,
        t,
        rate,
    )
}

/// Cubic arc between moving endpoints, including a fusion vertex.
pub(crate) fn arc(a: Motion, b: Motion, j: Motion, t: f64, rate: f64) -> Motion {
    let p = params();
    let blend = |x: Motion, y: Motion, w: f64| Motion {
        position: x.position.lerp(y.position, w),
        velocity: x.velocity.lerp(y.velocity, w),
    };
    let c = blend(blend(a, j, p.center_pull), b, p.target_pull);
    let d = blend(blend(b, j, p.center_pull), a, p.target_pull);
    let u = 1.0 - t;
    Motion {
        position: a.position * u.powi(3)
            + c.position * (3.0 * u * u * t)
            + d.position * (3.0 * u * t * t)
            + b.position * t.powi(3),
        velocity: a.velocity * u.powi(3)
            + c.velocity * (3.0 * u * u * t)
            + d.velocity * (3.0 * u * t * t)
            + b.velocity * t.powi(3)
            + rate
                * 3.0
                * ((c.position - a.position) * u * u
                    + 2.0 * (d.position - c.position) * u * t
                    + (b.position - d.position) * t * t),
    }
}
