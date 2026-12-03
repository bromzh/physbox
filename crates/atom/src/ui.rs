//! State, photon and display control panel.
//! Semantic groups use the shared window framework; clocks and scale anchor to the viewport.
//! Handlers update simulation resources; physical clocks advance independently of egui passes.

use super::{
    notation,
    physics::{AU_SECONDS, CurrentModel, MAX_N, ORBITAL_NAMES, State, Wave},
    scene,
    simulation::{Clock, Coloring, Sandbox},
};
use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use physbox_common::{
    latex,
    ui::{BodyRect, CYAN, GOLD, MUTED, SCENE_FILL, row, section, slider_row, small},
};

/// Assemble state, photon and display menus with shared viewport controls.
/// Time advances in a separate Update system so repeated egui passes cannot speed physics.
/// Finish requested cloud regeneration before drawing the viewport.
pub fn interface(
    mut contexts: EguiContexts,
    mut sim: ResMut<Sandbox>,
    diagnostics: Res<bevy::diagnostic::DiagnosticsStore>,
    body: Res<BodyRect>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let Some(mut root) = body.ui(ctx, "atom") else {
        return Ok(());
    };
    if physbox_common::ui::pause_pressed(ctx) {
        sim.playing = !sim.playing;
    }
    physbox_common::workspace::begin(&mut root, physbox_common::ui::Tab::Atom);
    physbox_common::workspace::menu(ctx, physbox_common::workspace::Menu::Object, |ui| {
        session_controls(ui, &mut sim)
    });
    physbox_common::workspace::menu_with_help(
        ctx,
        physbox_common::workspace::Menu::Preparation,
        preparation_help,
        |ui| preparation_controls(ui, &mut sim),
    );
    physbox_common::workspace::menu_with_help(
        ctx,
        physbox_common::workspace::Menu::Interaction,
        interaction_help,
        |ui| {
            photon_controls(ui, &mut sim);
            route_controls(ui, &mut sim);
        },
    );
    physbox_common::workspace::menu(ctx, physbox_common::workspace::Menu::Appearance, |ui| {
        display_controls(ui, &mut sim)
    });
    // Only Information displays flow/emission statuses, not the scene.
    physbox_common::workspace::menu(ctx, physbox_common::workspace::Menu::Info, |ui| {
        for (status, color) in [(sim.flow_status(), CYAN), (sim.decay_status(), GOLD)] {
            ui.add(egui::Label::new(egui::RichText::new(status).size(12.0).color(color)).wrap());
        }
    });

    physbox_common::workspace::footer(&mut root, |ui| {
        let color = ui.visuals().text_color();
        ui.label(physbox_common::tr!("Cloud"));
        latex::label(ui, r"|\psi|^2", "|ψ|²", 16.0, color);
        ui.label(physbox_common::tr!("· Motion"));
        latex::label(ui, r"\frac{\mathbf{j}}{|\psi|^2}", "j/|ψ|²", 16.0, color);
    });
    sim.resample();
    let fps = diagnostics
        .get(&bevy::diagnostic::FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed());
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(SCENE_FILL))
        .show(&mut root, |ui| {
            let bounds = ui.available_rect_before_wrap();
            // Scene height above the scale band: the 1× span matches the visible cube.
            let h = (bounds.height() - physbox_common::navigation::SCALE_HEIGHT).max(1.0);
            let base = f64::from(h / (bounds.width().min(h).max(1.0) * 0.0175)) * sim.camera_extent
                / 16.0
                * 5.291_772_105_44e-11;
            physbox_common::navigation::scale_panel(ui, |ui| {
                let mut log = (base / f64::from(sim.zoom)).log10();
                if physbox_common::navigation::scale(
                    ui,
                    &mut log,
                    (base / 5.0).log10(),
                    (base / 0.5).log10(),
                    &[(base.log10(), "1×")],
                ) {
                    sim.zoom = (base / 10.0_f64.powf(log)) as f32;
                }
            });
            {
                let sim = &mut *sim;
                let (mut playing, mut speed) = (sim.playing, sim.speed);
                let action = physbox_common::workspace::time_bar_ext(
                    ui,
                    &mut playing,
                    &mut speed,
                    |ui| clock_controls(ui, sim),
                    |_| {},
                );
                sim.playing = playing;
                sim.speed = speed;
                if action.step {
                    let speed = sim.speed;
                    sim.speed = 1.0;
                    sim.playing = true;
                    sim.tick(1.0 / 60.0);
                    sim.speed = speed;
                    sim.playing = false;
                }
                if action.reset {
                    sim.restart();
                }
            }
            scene::draw(ui, &mut sim, fps);
        });
    Ok(())
}
/// Electronic-model physical clocks in the shared time-bar row:
/// elapsed time and clock mode; the 1 s = … ns conversion is in tooltips and mode choices.
fn clock_controls(ui: &mut egui::Ui, sim: &mut Sandbox) {
    // Keep time/mode together; wrap both to a second row if needed.
    if !physbox_common::workspace::wrap_before(ui, 230.0) {
        ui.separator();
    }
    let ns = sim.time * AU_SECONDS * 1e9;
    ui.label(
        egui::RichText::new(if ns < 0.001 {
            physbox_common::tr_format!("t = {:.3} fs", ns * 1e6)
        } else {
            physbox_common::tr_format!("t = {ns:.4} ns")
        })
        .monospace(),
    );
    let rate = physbox_common::tr_format!(
        "1 s = {:.5} ns",
        sim.physical_units_per_second() * AU_SECONDS * 1e9
    );
    egui::ComboBox::from_id_salt("clock")
        .selected_text(match sim.clock {
            Clock::Atomic => physbox_common::tr!("Phase"),
            Clock::Radiative => physbox_common::tr!("ns"),
            Clock::Lifetime => physbox_common::tr!("Auto decay clock"),
        })
        .width(105.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(
                &mut sim.clock,
                Clock::Lifetime,
                physbox_common::tr!("Auto decay clock"),
            );
            ui.selectable_value(
                &mut sim.clock,
                Clock::Radiative,
                physbox_common::tr!("0.25 ns / s"),
            );
            ui.selectable_value(&mut sim.clock, Clock::Atomic, physbox_common::tr!("Phase"));
            small(ui, &rate);
        })
        .response
        .on_hover_text(physbox_common::tr_format!("Physical clock mode · {rate}"));
}
/// Draw electronic-model vacuum and composition preferences.
/// A separate persistence system writes preferences, not button handlers.
fn session_controls(ui: &mut egui::Ui, sim: &mut Sandbox) {
    ui.horizontal(|ui| {
        let mut vacuum = sim.vacuum;
        if ui
            .checkbox(&mut vacuum, physbox_common::tr!("EM vacuum"))
            .on_hover_text(physbox_common::tr!(
                "Allow spontaneous emission. This preference is saved."
            ))
            .changed()
        {
            sim.set_vacuum(vacuum);
        }
    });
    egui::CollapsingHeader::new(physbox_common::tr!("Particles"))
        .id_salt("Particles")
        .default_open(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for (proton, name, present) in
                    [(true, "p+", sim.proton), (false, "e-", sim.electron)]
                {
                    if ui
                        .small_button(format!("{} {name}", if present { "−" } else { "+" }))
                        .on_hover_text(if present {
                            physbox_common::tr!("Remove particle")
                        } else {
                            physbox_common::tr!("Add particle")
                        })
                        .clicked()
                    {
                        sim.toggle_particle(proton);
                    }
                }
                if ui.small_button(physbox_common::tr!("Clear")).clicked() {
                    sim.proton = false;
                    sim.electron = false;
                    sim.prepare(Wave::ground());
                    sim.photons.clear();
                    sim.emitted = 0;
                    sim.stimulated = 0;
                    sim.time = 0.0;
                    sim.log.clear();
                    sim.note(physbox_common::tr!("Scene cleared."));
                }
            });
        });
    ui.separator();
}
/// Switch preparation method only: quantum numbers or named shapes.
/// Photons/display preferences remain shared and independent of the chosen tab.
fn preparation_controls(ui: &mut egui::Ui, sim: &mut Sandbox) {
    section(ui, physbox_common::tr!("STATE PREPARATION"));
    ui.horizontal(|ui| {
        ui.selectable_value(
            &mut sim.orbital_forms,
            false,
            physbox_common::tr!("Quantum numbers"),
        );
        ui.selectable_value(
            &mut sim.orbital_forms,
            true,
            physbox_common::tr!("Orbital shapes"),
        );
    });
    if sim.orbital_forms {
        preset_controls(ui, sim);
    } else {
        quantum_controls(ui, sim);
    }
}
/// Allow every valid quantum-number combination.
fn state_picker(ui: &mut egui::Ui, state: &mut State) {
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("n")
            .selected_text(format!("n={}", state.n))
            .width(65.0)
            .show_ui(ui, |ui| {
                for n in 1..=MAX_N {
                    ui.selectable_value(&mut state.n, n, format!("n={n}"));
                }
            });
        state.l = state.l.min(state.n - 1);
        egui::ComboBox::from_id_salt("l")
            .selected_text(format!("l={} ({})", state.l, ORBITAL_NAMES[state.l]))
            .width(75.0)
            .show_ui(ui, |ui| {
                for (l, name) in ORBITAL_NAMES.iter().enumerate().take(state.n) {
                    ui.selectable_value(&mut state.l, l, format!("{l} ({name})"));
                }
            });
        state.m = state.m.clamp(-(state.l as i32), state.l as i32);
        egui::ComboBox::from_id_salt("m")
            .selected_text(format!("m={:+}", state.m))
            .width(55.0)
            .show_ui(ui, |ui| {
                for m in -(state.l as i32)..=state.l as i32 {
                    ui.selectable_value(&mut state.m, m, format!("{m:+}"));
                }
            });
    });
}

/// Select valid n,l,m and start ordinary/coherent preparation on button press.
/// Selecting numbers alone does not change ψ; particle presence does not block preparation.
fn quantum_controls(ui: &mut egui::Ui, sim: &mut Sandbox) {
    ui.push_id("prepare-state", |ui| state_picker(ui, &mut sim.selected));
    if ui
        .add(
            egui::Button::new(physbox_common::tr_format!(
                "Prepare {}",
                sim.selected.label()
            ))
            .min_size(egui::vec2(ui.available_width(), 32.0)),
        )
        .clicked()
    {
        sim.prepare(Wave::pure(sim.selected));
        sim.note(physbox_common::tr_format!(
            "Prepared {}.",
            sim.selected.label()
        ));
    }
    egui::CollapsingHeader::new(physbox_common::tr!("Coherent preparation"))
        .id_salt("Coherent preparation")
        .show(ui, |ui| {
            if ui
                .add_enabled(
                    sim.selected != State::GROUND,
                    egui::Button::new(physbox_common::tr!("1s + selected orbital (50/50)")),
                )
                .clicked()
            {
                sim.clock = Clock::Atomic;
                sim.prepare(Wave::coherent(State::GROUND, sim.selected));
                sim.note(physbox_common::tr!(
                    "Coherent superposition prepared by an external field."
                ));
            }
            if ui
                .add_enabled(
                    sim.selected.m != 0,
                    egui::Button::new(physbox_common::tr!("Real orbital: +m and -m")),
                )
                .clicked()
            {
                sim.prepare(Wave::real_orbital(sim.selected, false));
                sim.note(physbox_common::tr!(
                    "Real ±m combination prepared; its Schrödinger current is zero."
                ));
            }
        });
}
/// Show every real shape of the selected shell.
fn preset_controls(ui: &mut egui::Ui, sim: &mut Sandbox) {
    ui.horizontal(|ui| {
        ui.label(physbox_common::tr!("Shell"));
        for value in 1..=MAX_N {
            ui.selectable_value(&mut sim.forms_shell, value, value.to_string());
        }
    });
    let n = sim.forms_shell;
    for l in 0..n {
        ui.horizontal_wrapped(|ui| {
            for m in 0..=l as i32 {
                let state = State::new(n, l, m);
                for &sine in if m == 0 { &[false][..] } else { &[false, true] } {
                    let fallback = state.real_label(sine);
                    let tex = notation::real_orbital(state, sine);
                    if ui
                        .add(latex::button(ui.ctx(), &tex, &fallback))
                        .on_hover_text(&fallback)
                        .clicked()
                    {
                        sim.selected = state;
                        sim.prepare(Wave::real_orbital(state, sine));
                        sim.note(physbox_common::tr!("Real orbital prepared."));
                    }
                }
            }
        });
    }
}
/// Preparation help: coherent preparation and real-shape notation.
fn preparation_help(ui: &mut egui::Ui) {
    section(ui, physbox_common::tr!("COHERENT PREPARATION"));
    small(
        ui,
        physbox_common::tr!("External field: equal amplitudes of 1s and the selected state."),
    );
    section(ui, physbox_common::tr!("ORBITAL SHAPES"));
    small(
        ui,
        physbox_common::tr!("cos and sin denote two real combinations of the ±m pair."),
    );
}
/// Interactions help: photon transition routes.
fn interaction_help(ui: &mut egui::Ui) {
    section(ui, physbox_common::tr!("PHOTON ROUTE"));
    small(
        ui,
        physbox_common::tr!(
            "The route is recalculated after a transition. Disable EM vacuum to prevent spontaneous decay."
        ),
    );
}
/// Draw shared next-photon parameters, launch control and allowed-channel hint.
fn photon_controls(ui: &mut egui::Ui, sim: &mut Sandbox) {
    let s = sim.wave.dominant();
    ui.horizontal_wrapped(|ui| {
        ui.label(physbox_common::tr!("Target n:"));
        for n in 1..=MAX_N {
            ui.selectable_value(&mut sim.target_n, n, n.to_string());
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (q, tex, fallback) in [
            (-1, r"\sigma^{-}\ (q=-1)", "σ− (q=−1)"),
            (0, r"\pi\ (q=0)", "π (q=0)"),
            (1, r"\sigma^{+}\ (q=+1)", "σ+ (q=+1)"),
        ] {
            if ui
                .add(latex::button(ui.ctx(), tex, fallback).selected(sim.polarization == q))
                .on_hover_text(fallback)
                .clicked()
            {
                sim.polarization = q;
            }
        }
    });
    ui.checkbox(
        &mut sim.detuned,
        physbox_common::tr!("Off resonance: 8 eV photon"),
    );
    let energy = sim.photon_energy();
    ui.horizontal_wrapped(|ui| {
        latex::label(
            ui,
            &format!(r"h\nu={energy:.5}"),
            &format!("hν = {energy:.5}"),
            17.0,
            GOLD,
        );
        ui.label(egui::RichText::new(physbox_common::tr!("eV")).color(GOLD));
    });
    let emission = sim.target_n < s.n;
    if ui
        .add_enabled(
            sim.atom() && energy > 1e-6 && sim.photons.len() < 24,
            egui::Button::new(
                egui::RichText::new(if emission {
                    physbox_common::tr!("Photon: stimulate emission")
                } else {
                    physbox_common::tr!("Photon: excite atom")
                })
                .color(GOLD),
            )
            .min_size(egui::vec2(ui.available_width(), 34.0)),
        )
        .clicked()
    {
        sim.launch();
    }
    let targets: Vec<_> = sim
        .model
        .states
        .iter()
        .filter(|&&t| {
            t.n == sim.target_n
                && t.n != s.n
                && t.m - s.m
                    == if emission {
                        -sim.polarization
                    } else {
                        sim.polarization
                    }
                && sim.model.dipole[s.index()][t.index()].abs() > 1e-8
        })
        .map(|t| t.label())
        .collect();
    small(
        ui,
        if targets.is_empty() {
            physbox_common::tr!("No allowed E1 channel: the photon will pass through.").into()
        } else {
            physbox_common::tr_format!("Channels: {}", targets.join("; "))
        },
    );
}
/// Cloud at 1×; multiplier range corresponds to 3,000–40,000 points.
const BASE_POINTS: f32 = 22_000.0;
const MIN_POINTS: f32 = 3_000.0;
const MAX_POINTS: f32 = 40_000.0;
/// Draw persistent current, spin, cloud-size, coloring and auxiliary-indicator preferences.
/// Changing current clears traces; changing point count requests resampling.
fn display_controls(ui: &mut egui::Ui, sim: &mut Sandbox) {
    section(ui, physbox_common::tr!("CLOUD"));
    row(ui, physbox_common::tr!("Current"), |ui| {
        for (model, name) in [
            (
                CurrentModel::Schrodinger,
                physbox_common::tr!("Schrödinger"),
            ),
            (CurrentModel::Pauli, physbox_common::tr!("Pauli")),
        ] {
            if ui.selectable_value(&mut sim.current, model, name).changed() {
                sim.history.clear();
            }
        }
    });
    if sim.current == CurrentModel::Pauli {
        row(ui, physbox_common::tr!("Spin"), |ui| {
            for (spin, name) in [(1, "+Z"), (-1, "−Z")] {
                if ui.selectable_value(&mut sim.spin, spin, name).changed() {
                    sim.history.clear();
                }
            }
        });
    }
    // Points use a multiplier as in other tabs; 1× = BASE_POINTS, storing the absolute count.
    let mut multiplier = sim.count as f32 / BASE_POINTS;
    if physbox_common::cloud::count_controls(
        ui,
        &mut multiplier,
        MIN_POINTS / BASE_POINTS..=MAX_POINTS / BASE_POINTS,
        physbox_common::tr!("1× is 22,000 points. Higher values increase density and workload; changing this rebuilds the cloud."),
    )
    .changed()
    {
        sim.count = (multiplier * BASE_POINTS)
            .round()
            .clamp(MIN_POINTS, MAX_POINTS) as usize;
        sim.dirty = true;
    }
    slider_row(
        ui,
        physbox_common::tr!("Size"),
        egui::Slider::new(&mut sim.point_size, 0.35..=3.5).max_decimals(2),
    );
    slider_row(
        ui,
        physbox_common::tr!("Opacity"),
        egui::Slider::new(&mut sim.opacity, 0.02..=1.0).max_decimals(2),
    );
    row(ui, physbox_common::tr!("Coloring"), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(
                &mut sim.coloring,
                Coloring::Phase,
                physbox_common::tr!("Phase"),
            );
            ui.selectable_value(
                &mut sim.coloring,
                Coloring::Density,
                physbox_common::tr!("Density"),
            );
            ui.selectable_value(
                &mut sim.coloring,
                Coloring::Current,
                physbox_common::tr!("Current"),
            );
        });
    });
    ui.horizontal_wrapped(|ui| {
        if ui
            .checkbox(&mut sim.flow, physbox_common::tr!("Flow"))
            .changed()
        {
            sim.history.clear();
        }
        if ui
            .checkbox(&mut sim.trails, physbox_common::tr!("Current traces"))
            .changed()
        {
            sim.history.clear();
        }
        ui.checkbox(&mut sim.arrows, physbox_common::tr!("Arrows"));
    });
    ui.checkbox(&mut sim.cutaway, physbox_common::tr!("Cutaway: hide y > 0"));
}
/// Show a collapsible E1 transition chain to the selected eigenstate.
/// The button launches the next photon; only its interaction changes state.
fn route_controls(ui: &mut egui::Ui, sim: &mut Sandbox) {
    egui::CollapsingHeader::new(physbox_common::tr!("Reach a state with photons"))
        .id_salt("photon-route")
        .show(ui, |ui| {
            ui.label(physbox_common::tr!("Target state"));
            ui.push_id("route-target", |ui| state_picker(ui, &mut sim.route_target));
            let Some(from) = sim.wave.pure_state() else {
                small(
                    ui,
                    physbox_common::tr!("A route requires a single state with specified n, l, m."),
                );
                return;
            };
            let Some(path) = sim.model.photon_path(from, sim.route_target) else {
                small(
                    ui,
                    physbox_common::tr_format!("No route found within the basis up to n={MAX_N}."),
                );
                return;
            };
            if path.len() == 1 {
                small(ui, physbox_common::tr!("Target state already reached."));
                return;
            }
            for pair in path.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let absorption = b.n > a.n;
                let q = if absorption { b.m - a.m } else { a.m - b.m };
                let energy = (b.energy() - a.energy()).abs() * super::physics::HARTREE_EV;
                let tex = format!(r"{}\to{}", notation::state(a), notation::state(b));
                let fallback = format!("{} → {}", a.label(), b.label());
                latex::label(ui, &tex, &fallback, 15.0, MUTED);
                small(
                    ui,
                    physbox_common::tr_format!(
                        "{} {energy:.5} eV · q={q:+}",
                        if absorption {
                            physbox_common::tr!("Absorption")
                        } else {
                            physbox_common::tr!("Emission")
                        }
                    ),
                );
            }
            let ready = sim.atom() && !sim.photons.iter().any(|p| p.incoming);
            if ui
                .add_enabled(
                    ready,
                    egui::Button::new(physbox_common::tr!("Launch the next route photon")),
                )
                .clicked()
            {
                sim.launch_next();
            }
            if !sim.playing {
                small(
                    ui,
                    physbox_common::tr!("Resume time for the photon to arrive."),
                );
            }
        });
}
