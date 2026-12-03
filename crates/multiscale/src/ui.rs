//! Composition panel and one viewport with continuous logarithmic navigation.
use crate::{model::Explorer, nuclide::Nuclide, scale, scene};
use bevy::{
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    prelude::*,
};
use bevy_egui::{
    EguiContexts,
    egui::{self, Color32, Rect, Vec2},
};
use physbox_common::ui::{
    BodyRect, CYAN, MUTED, SCENE_FILL, pause_pressed, row, section, slider_row, small,
};
#[cfg(test)]
use physbox_common::viewport::View;

pub(crate) fn interface(
    mut contexts: EguiContexts,
    body: Res<BodyRect>,
    diagnostics: Res<DiagnosticsStore>,
    mut sim: ResMut<Explorer>,
    mut auto_points: Local<physbox_common::cloud::AutoPoints>,
    mut inspection: Local<physbox_common::inspection::Inspection>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let Some(mut root) = body.ui(ctx, "multiscale") else {
        return Ok(());
    };
    if pause_pressed(ctx) {
        sim.playing = !sim.playing;
    }
    physbox_common::workspace::begin(&mut root, physbox_common::ui::Tab::Multiscale);
    physbox_hadron::debug_params(ctx);
    physbox_common::workspace::menu_with_help(
        ctx,
        physbox_common::workspace::Menu::Object,
        scale_help,
        |ui| controls(ui, &mut sim, &mut inspection),
    );
    physbox_common::workspace::menu_with_help(
        ctx,
        physbox_common::workspace::Menu::Appearance,
        display_help,
        |ui| {
            visibility_controls(ui, &mut sim);
            let prefs = &mut sim.prefs;
            slider_row(
                ui,
                physbox_common::tr!("Other particle opacity"),
                egui::Slider::new(&mut prefs.background_opacity, 0.0..=1.0).max_decimals(2),
            )
            .on_hover_text(physbox_common::tr!(
                "Nucleons other than the one selected in Object or in the scene"
            ));
            // All three shells—cloud, pion and nucleus—are consecutive in CLOUD.
            physbox_common::cloud::cloud_controls_with(ui, &mut prefs.display, |ui| {
                slider_row(
                    ui,
                    physbox_common::tr!("Pion shell"),
                    egui::Slider::new(&mut prefs.pion_shell_opacity, 0.0..=1.0).max_decimals(2),
                )
                .on_hover_text(physbox_common::tr!(
                    "Independent opacity of the outer pion shell; 0 hides it"
                ));
                slider_row(
                    ui,
                    physbox_common::tr!("Nuclear shell"),
                    egui::Slider::new(&mut prefs.envelope_opacity, 0.0..=0.55).max_decimals(2),
                );
            });
            physbox_common::cloud::count_controls(
                ui,
                &mut prefs.point_multiplier,
                0.25..=4.0,
                physbox_common::tr!(
                    "1× uses the automatic scale-dependent budget. Higher values increase density and workload."
                ),
            );
            physbox_common::cloud::auto_points_controls(
                ui,
                &mut prefs.auto_points,
                &mut prefs.point_multiplier,
                &mut auto_points,
            );
            physbox_common::exposure::exposure_control(ui, &mut prefs.exposure);
        },
    );

    physbox_common::workspace::footer(&mut root, |ui| {
        ui.label(physbox_common::tr!(
            "Electrons, nucleons and quarks · physical scales"
        ));
    });

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(SCENE_FILL))
        .show(&mut root, |ui| {
            physbox_common::navigation::scale_panel(ui, |ui| scale_bar(ui, &mut sim));
            {
                let sim = &mut *sim;
                let action = physbox_common::workspace::time_bar(
                    ui,
                    &mut sim.playing,
                    &mut sim.prefs.time_speed,
                );
                if action.step {
                    sim.playing = false;
                    sim.advance(1.0 / 60.0);
                }
                if action.reset {
                    let nuclide = sim.prefs.nuclide;
                    sim.prepare(nuclide);
                }
            }
            let (rect, response) =
                physbox_common::viewport::allocate(ui, egui::Sense::click_and_drag());
            viewport_input(ui, &mut sim, rect, &response, &mut inspection);
            scene::paint(
                ui,
                rect,
                &sim,
                (
                    inspection.selected_shell(&scene::inspection_targets(&sim)),
                    inspection.selected(),
                    inspection.related(&scene::selection_targets(&sim)),
                ),
            );
            let painter = ui.painter_at(rect);
            // The heading starts below the time bar even when it grows.
            let heading_at = egui::pos2(
                rect.left() + 20.0,
                physbox_common::workspace::heading_top(ui.ctx(), rect, 68.0),
            );
            let title = format!(
                "{} · {}",
                sim.prefs.nuclide.name(),
                sim.prefs.nuclide.configuration()
            );
            let heading = painter.text(
                heading_at,
                egui::Align2::LEFT_TOP,
                title,
                egui::FontId::proportional(28.0),
                Color32::WHITE,
            );
            let level = if sim.log > -12.0 {
                physbox_common::tr!("Electron density").to_owned()
            } else if sim.log > -14.2 {
                physbox_common::tr!("Nucleus and its nucleons").to_owned()
            } else {
                let proton = sim.nucleons()[sim.prefs.selected].0;
                physbox_common::tr_format!(
                    "{} #{} · {}",
                    if proton {
                        physbox_common::tr!("Proton")
                    } else {
                        physbox_common::tr!("Neutron")
                    },
                    sim.prefs.selected + 1,
                    if proton { "uud" } else { "udd" }
                )
            };
            let level = painter.text(
                heading_at + Vec2::new(0.0, 37.0),
                egui::Align2::LEFT_TOP,
                level,
                egui::FontId::proportional(12.0),
                CYAN,
            );
            // New floating windows do not cover the atom name or scale.
            physbox_common::workspace::reserve(ui.ctx(), heading.union(level).expand(6.0));
            viewport_controls(ui, &mut sim, rect);
            let targets = scene::selection_targets(&sim);
            let view = scene::view(rect, &sim);
            let inspect_scene = physbox_common::inspection::Scene {
                view: &view,
                viewport: rect,
                playing: sim.playing,
                key: (sim.prefs.nuclide.z as u64) << 8 | sim.prefs.nuclide.a as u64,
                targets: &targets,
                blocked: &[physbox_common::workspace::menu_rect(
                    ui.ctx(),
                    physbox_common::workspace::Menu::Camera,
                )],
            };
            inspection.paint_with(ui, &inspect_scene, |ui| atom_summary(ui, &sim));
            sync_selection(&mut sim, &inspection);
            if !sim.playing && sim.log < -13.0 {
                painter.text(
                    heading_at + Vec2::new(0.0, 58.0),
                    egui::Align2::LEFT_TOP,
                    physbox_common::tr!("Paused · Click a particle for information"),
                    egui::FontId::proportional(12.0),
                    CYAN,
                );
            }
            if let Some(fps) = diagnostics
                .get(&FrameTimeDiagnosticsPlugin::FPS)
                .and_then(|d| d.smoothed())
            {
                painter.text(
                    rect.right_bottom() - Vec2::splat(12.0),
                    egui::Align2::RIGHT_BOTTOM,
                    format!("FPS: {fps:.0}"),
                    egui::FontId::monospace(11.0),
                    MUTED,
                );
            }
        });
    Ok(())
}
/// Permanent panel area shared by layout and scene-input blocking.
/// Corner camera block; Fit chooses a span covering the atom's electron shells.
fn viewport_controls(ui: &mut egui::Ui, sim: &mut Explorer, scene: Rect) {
    physbox_common::workspace::camera_block(ui.ctx(), scene, |ui| {
        let action = physbox_common::navigation::camera(
            ui,
            &mut sim.prefs.camera.yaw,
            &mut sim.prefs.camera.pitch,
        );
        if action.fit {
            let radius = crate::electrons::ground(sim.prefs.nuclide.z)
                .orbitals
                .last()
                .unwrap()
                .radius(0.98);
            sim.prefs.log_span = (2.2 * radius * scale::BOHR)
                .log10()
                .clamp(scale::MIN_LOG, scale::MAX_LOG);
        }
    });
}

/// Handle the shared viewport mouse using the same calibrated centers.
fn viewport_input(
    ui: &egui::Ui,
    sim: &mut Explorer,
    rect: Rect,
    response: &egui::Response,
    inspection: &mut physbox_common::inspection::Inspection,
) {
    let controls =
        physbox_common::workspace::menu_rect(ui.ctx(), physbox_common::workspace::Menu::Camera);
    let (turn, approach) = physbox_common::viewport::camera_keys(ui, response);
    sim.prefs.camera.yaw += turn;
    sim.prefs.log_span = (sim.prefs.log_span - f64::from(approach) / std::f64::consts::LN_10)
        .clamp(scale::MIN_LOG, scale::MAX_LOG);
    let view = scene::view(rect, sim);
    let targets = scene::selection_targets(sim);
    let inspect_scene = physbox_common::inspection::Scene {
        view: &view,
        viewport: rect,
        playing: sim.playing,
        key: (sim.prefs.nuclide.z as u64) << 8 | sim.prefs.nuclide.a as u64,
        targets: &targets,
        blocked: &[controls],
    };
    inspection.input(ui, response, &inspect_scene);
    // Restore saved selection once, not after the user explicitly clears it.
    let explicit_clear = response.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
    if inspection.selected().is_none()
        && sim.inspected.is_none()
        && sim.prefs.highlighted
        && !explicit_clear
    {
        inspection.select(sim.prefs.selected as u64, &targets);
    }
    sync_selection(sim, inspection);
    sim.inspection_camera = inspection.animate_camera(
        &targets,
        ui.input(|i| i.unstable_dt),
        ui.ctx().cumulative_frame_nr(),
    );
    // The panel is drawn after the scene, so exclude its geometry from all gestures,
    // including the first frame and time-slider drags.
    let over_controls = ui
        .input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()))
        .is_some_and(|p| {
            controls.contains(p) || inspection.panel_rect(rect).is_some_and(|r| r.contains(p))
        });
    if over_controls {
        return;
    }
    if ui.ctx().current_pass_index() == 0 {
        if response.dragged_by(egui::PointerButton::Primary) {
            let delta = ui.input(|i| i.pointer.delta());
            sim.prefs.camera.yaw += delta.x * 0.007;
            sim.prefs.camera.pitch = (sim.prefs.camera.pitch + delta.y * 0.007).clamp(-1.55, 1.55);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            sim.prefs.log_span =
                (sim.prefs.log_span - scroll as f64 * 0.003).clamp(scale::MIN_LOG, scale::MAX_LOG);
        }
    }
}

/// The left list and background derive from shared selection, not separate highlights.
fn sync_selection(sim: &mut Explorer, inspection: &physbox_common::inspection::Inspection) {
    let selected = inspection.selected();
    let owner = selected.and_then(|id| {
        if id < sim.details.len() as u64 {
            Some(id as usize)
        } else if id & physbox_hadron::inspection::DETAIL_ID != 0 {
            let index = ((id >> 48) & 0xff) as usize;
            (index < sim.details.len()).then_some(index)
        } else {
            None
        }
    });
    sim.prefs.highlighted = owner.is_some();
    if let Some(index) = owner {
        sim.prefs.selected = index;
    }
    sim.inspected = selected;
}

/// Element symbols and names for Z = 1…18 selection buttons.
const ELEMENTS: [(&str, &str); 18] = [
    ("H", "Hydrogen"),
    ("He", "Helium"),
    ("Li", "Lithium"),
    ("Be", "Beryllium"),
    ("B", "Boron"),
    ("C", "Carbon"),
    ("N", "Nitrogen"),
    ("O", "Oxygen"),
    ("F", "Fluorine"),
    ("Ne", "Neon"),
    ("Na", "Sodium"),
    ("Mg", "Magnesium"),
    ("Al", "Aluminum"),
    ("Si", "Silicon"),
    ("P", "Phosphorus"),
    ("S", "Sulfur"),
    ("Cl", "Chlorine"),
    ("Ar", "Argon"),
];
/// Composition and shell selection alter one object, not separate scenes.
fn controls(
    ui: &mut egui::Ui,
    sim: &mut Explorer,
    inspection: &mut physbox_common::inspection::Inspection,
) {
    section(ui, physbox_common::tr!("UNIFIED ATOM"));
    let mut choice = sim.prefs.nuclide;
    // Element symbols occupy two or three rows; show full names on hover.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (z, (symbol, name)) in (1..).zip(ELEMENTS) {
            if ui
                .add(
                    egui::Button::new(symbol)
                        .selected(choice.z == z)
                        .min_size(egui::vec2(28.0, 0.0)),
                )
                .on_hover_text(physbox_common::i18n::translate(name))
                .clicked()
            {
                choice = Nuclide {
                    z,
                    a: Nuclide::default_mass(z),
                };
            }
        }
    });
    egui::ComboBox::from_id_salt("isotope")
        .selected_text(choice.name())
        .show_ui(ui, |ui| {
            for a in Nuclide::isotopes(choice.z) {
                let nuclide = Nuclide { a, z: choice.z };
                ui.selectable_value(
                    &mut choice,
                    nuclide,
                    format!("{} · {}", nuclide.name(), nuclide.status()),
                );
            }
        });
    if choice != sim.prefs.nuclide {
        sim.prepare(choice);
    }
    ui.label(choice.status());
    if choice.resonance() {
        small(
            ui,
            physbox_common::tr!(
                "Illustrative electron shell: this nuclear resonance does not form a stationary atom."
            ),
        );
    }
    small(ui, physbox_common::tr!("Isotope catalog: NUBASE2020"));
    ui.separator();
    let nucleons = sim.nucleons();
    egui::ComboBox::from_id_salt("nucleon")
        .selected_text(if sim.prefs.highlighted {
            physbox_common::tr_format!(
                "{} #{}",
                if nucleons[sim.prefs.selected].0 {
                    physbox_common::tr!("Proton")
                } else {
                    physbox_common::tr!("Neutron")
                },
                sim.prefs.selected + 1
            )
        } else {
            physbox_common::tr!("All nucleons").into()
        })
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(!sim.prefs.highlighted, physbox_common::tr!("All nucleons"))
                .clicked()
            {
                inspection.clear();
                sync_selection(sim, inspection);
            }
            for (i, (p, _)) in nucleons.iter().enumerate() {
                if ui
                    .selectable_label(
                        sim.prefs.highlighted && sim.prefs.selected == i,
                        physbox_common::tr_format!(
                            "{} #{} · {}",
                            if *p {
                                physbox_common::tr!("Proton")
                            } else {
                                physbox_common::tr!("Neutron")
                            },
                            i + 1,
                            if *p { "uud" } else { "udd" }
                        ),
                    )
                    .clicked()
                {
                    inspection.select(i as u64, &scene::selection_targets(sim));
                    sync_selection(sim, inspection);
                }
            }
        });
}
/// Object help: model scales and approximations.
fn scale_help(ui: &mut egui::Ui) {
    section(ui, physbox_common::tr!("SCALES AND APPROXIMATIONS"));
    small(
        ui,
        physbox_common::tr!(
            "All distances are in meters. A nucleon is ≈ 1 fm; the Bohr radius is ≈ 52,918 fm. The wheel changes the span logarithmically; dragging rotates a single object."
        ),
    );
    small(
        ui,
        physbox_common::tr!(
            "Electrons: a restricted Slater determinant without full correlation. Ground s states have zero orbital current; flickering points represent fresh measurement samples."
        ),
    );
    small(
        ui,
        physbox_common::tr!(
            "The nucleus and quark flux are effective illustrations. Nuclear radii are approximate. Layer clocks are slowed independently for observation; decays are not modeled here."
        ),
    );
}
/// Display help: current models and individual orbitals.
fn display_help(ui: &mut egui::Ui) {
    section(ui, physbox_common::tr!("CURRENT"));
    small(
        ui,
        physbox_common::tr!("Schrödinger: a real ground state, j = 0, with no transport."),
    );
    small(
        ui,
        physbox_common::tr!(
            "Pauli: spin components flow in opposite directions; filled orbitals have zero net current. Layer clocks are slowed independently."
        ),
    );
    section(ui, physbox_common::tr!("ORBITALS"));
    small(
        ui,
        physbox_common::tr!(
            "A filled 2p subshell is spherical in total. “Solo” reveals an individual orbital's dumbbell shape."
        ),
    );
}
/// Information summary: composition, charge radius and ground-state energy.
fn atom_summary(ui: &mut egui::Ui, sim: &Explorer) {
    let choice = sim.prefs.nuclide;
    section(ui, physbox_common::tr!("ATOM"));
    small(
        ui,
        format!(
            "{} p + {} n + {} e⁻",
            choice.z,
            choice.a - choice.z,
            choice.z
        ),
    );
    if !sim.nucleus.exchanges.is_empty() {
        let live = sim.nucleons();
        let protons = live.iter().filter(|(p, _)| *p).count();
        let charge: i8 = sim.nucleus.exchanges.iter().map(|p| p.charge).sum();
        small(
            ui,
            physbox_common::tr_format!(
                "Now: {protons} p + {} n · {} π · pion charge {charge:+}",
                live.len() - protons,
                sim.nucleus.exchanges.len()
            ),
        );
    }
    let radius = crate::radii::charge_radius(choice);
    small(
        ui,
        if radius.measured {
            physbox_common::tr_format!(
                "r_ch rms ≈ {:.4} ± {:.4} fm · CODATA / IAEA",
                radius.rms,
                radius.uncertainty
            )
        } else {
            physbox_common::tr_format!("r_ch rms ≈ {:.2} fm · estimate, no measurement", radius.rms)
        },
    );
    let state = crate::electrons::ground(choice.z);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(physbox_common::tr!("Ground state"))
                .size(11.0)
                .color(MUTED),
        );
        physbox_common::latex::label(
            ui,
            &format!(r"E_0\approx {:.3}\ \mathrm{{Ha}}", state.energy),
            &format!("E approx {:.3} Ha", state.energy),
            13.0,
            MUTED,
        );
    })
    .response
    .on_hover_text(if choice.z == 1 {
        physbox_common::tr!("Hydrogenic 1s with a fixed nucleus.")
    } else {
        physbox_common::tr!("Many-electron variational state with screening and exchange.")
    });
    ui.separator();
}
/// Bottom logarithmic full-vertical-span scale with physical markers.
fn scale_bar(ui: &mut egui::Ui, sim: &mut Explorer) {
    physbox_common::navigation::scale_with_display(
        ui,
        &mut sim.prefs.log_span,
        sim.log,
        scale::MIN_LOG,
        scale::MAX_LOG,
        &[
            (scale::ATOM_LOG, physbox_common::tr!("Atom")),
            (scale::NUCLEUS_LOG, physbox_common::tr!("Nucleus")),
            (scale::HADRON_LOG, physbox_common::tr!("Hadron")),
        ],
    );
}

/// Visibility of electronic subshells and internal atomic components.
fn visibility_controls(ui: &mut egui::Ui, sim: &mut Explorer) {
    let choice = sim.prefs.nuclide;
    section(ui, physbox_common::tr!("ELECTRON SHELLS"));
    row(ui, physbox_common::tr!("Current"), |ui| {
        ui.selectable_value(
            &mut sim.prefs.pauli_current,
            false,
            physbox_common::tr!("Schrödinger"),
        );
        ui.selectable_value(
            &mut sim.prefs.pauli_current,
            true,
            physbox_common::tr!("Pauli"),
        );
    });
    if sim.prefs.pauli_current {
        row(ui, physbox_common::tr!("Hund spin"), |ui| {
            ui.selectable_value(&mut sim.prefs.spin_up, true, "+Z");
            ui.selectable_value(&mut sim.prefs.spin_up, false, "−Z");
        });
    }

    ui.checkbox(
        &mut sim.prefs.core,
        if choice.z == 1 {
            physbox_common::tr!("1s · 1 electron")
        } else {
            physbox_common::tr!("1s² · 2 electrons")
        },
    );
    if choice.z >= 3 {
        ui.checkbox(
            &mut sim.prefs.valence,
            if choice.z == 3 {
                physbox_common::tr!("2s · outer electron")
            } else {
                physbox_common::tr!("2s² · 2 electrons")
            },
        );
    }
    if choice.z >= 5 {
        ui.checkbox(
            &mut sim.prefs.p_shell,
            if choice.z <= 12 {
                format!("2p · {} e⁻", (choice.z - 4).min(6))
            } else {
                format!("2p + 3p · {} e⁻", 6 + choice.z - 12)
            },
        );
    }
    let state = crate::electrons::ground(choice.z);
    egui::CollapsingHeader::new(physbox_common::tr!(
        "Individual orbitals · colors and visibility"
    ))
    .id_salt("individual-orbitals")
    .show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui
                .small_button(physbox_common::tr!("All orbitals"))
                .clicked()
            {
                sim.prefs.orbital_mask = 511;
                sim.prefs.core = true;
                sim.prefs.valence = true;
                sim.prefs.p_shell = true;
            }
        });
        for (index, orbital) in state.orbitals.iter().enumerate() {
            let label = orbital.label();
            ui.horizontal(|ui| {
                let mut visible = sim.prefs.orbital_mask & (1 << index) != 0;
                if ui.checkbox(&mut visible, "").changed() {
                    sim.prefs.orbital_mask ^= 1 << index;
                    if index == 0 {
                        sim.prefs.core = true;
                    } else if orbital.axis.is_some() {
                        sim.prefs.p_shell = true;
                    } else {
                        sim.prefs.valence = true;
                    }
                }
                physbox_common::latex::label(
                    ui,
                    &format!(r"{}\quad {}e^-", orbital.label(), orbital.occupancy),
                    &format!("{label} · {} e-", orbital.occupancy),
                    14.0,
                    scene::orbital_color(index),
                );
                if ui.small_button(physbox_common::tr!("Solo")).clicked() {
                    sim.prefs.orbital_mask = 1 << index;
                    sim.prefs.core = true;
                    sim.prefs.valence = true;
                    sim.prefs.p_shell = true;
                }
            });
        }
    });
    ui.separator();
    section(ui, physbox_common::tr!("INSIDE THE NUCLEUS"));
    ui.checkbox(
        &mut sim.prefs.pions,
        physbox_common::tr!("Virtual pions π⁺ / π⁰ / π⁻"),
    );
    ui.checkbox(
        &mut sim.prefs.quarks,
        physbox_common::tr!("Quarks and color flux"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scale_caption_click_snaps_to_nucleus() {
        let ctx = egui::Context::default();
        let mut sim = Explorer::new(Default::default());
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1000.0, 160.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| scale_bar(ui, &mut sim),
            );
            output.textures_delta.clear();
            output
        };
        let output = frame(vec![]);
        let position = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Nucleus" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        assert_eq!(sim.prefs.log_span, scale::NUCLEUS_LOG);
    }
}

#[cfg(test)]
mod control_tests {
    use super::*;
    /// Symbols for 18 elements fit in three rows even at minimum column width.
    #[test]
    fn element_symbols_fit_three_rows() {
        for width in [292.0, 222.0] {
            let ctx = egui::Context::default();
            physbox_common::ui::style(&ctx);
            let mut sim = Explorer::new(Default::default());
            let mut inspection = physbox_common::inspection::Inspection::default();
            let mut rows = Vec::new();
            for _ in 0..2 {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(width, 900.0),
                        )),
                        ..Default::default()
                    },
                    |ui| controls(ui, &mut sim, &mut inspection),
                );
                out.textures_delta.clear();
                rows = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t)
                            if ELEMENTS
                                .iter()
                                .any(|(symbol, _)| t.galley.text() == *symbol) =>
                        {
                            Some(t.pos.y.round() as i32)
                        }
                        _ => None,
                    })
                    .take(ELEMENTS.len())
                    .collect();
            }
            assert_eq!(rows.len(), ELEMENTS.len());
            rows.sort_unstable();
            rows.dedup();
            assert!(rows.len() <= 3, "{width}: {} lines", rows.len());
        }
    }
    #[test]
    fn p_shell_and_explicit_selection_controls_work() {
        let ctx = egui::Context::default();
        let mut sim = Explorer::new(crate::model::MultiscalePreferences {
            nuclide: Nuclide { z: 5, a: 11 },
            ..Default::default()
        });
        let mut inspection = physbox_common::inspection::Inspection::default();
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(310.0, 1300.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    controls(ui, &mut sim, &mut inspection);
                    visibility_controls(ui, &mut sim);
                },
            );
            output.textures_delta.clear();
            (output, sim.prefs)
        };
        let text_position = |output: &egui::FullOutput, label: &str| {
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing control: {label}"))
        };
        let events = |position, pressed| {
            vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        let (output, prefs) = frame(vec![]);
        assert!(!prefs.highlighted);
        let p = text_position(&output, "2p · 1 e⁻");
        frame(events(p, true));
        let (output, prefs) = frame(events(p, false));
        assert!(!prefs.p_shell);
        let p = text_position(&output, "All nucleons");
        frame(events(p, true));
        frame(events(p, false));
        let (output, _) = frame(vec![]);
        let p = text_position(&output, "Proton #2 · uud");
        frame(events(p, true));
        let (_, prefs) = frame(events(p, false));
        assert!(prefs.highlighted);
        assert_eq!(prefs.selected, 1);
        // Clear selection with All nucleons in the same list; no separate button.
        let (output, _) = frame(vec![]);
        let p = text_position(&output, "Proton #2");
        frame(events(p, true));
        frame(events(p, false));
        let (output, _) = frame(vec![]);
        let p = text_position(&output, "All nucleons");
        frame(events(p, true));
        let (_, prefs) = frame(events(p, false));
        assert!(!prefs.highlighted);
        let (output, _) = frame(vec![]);
        let ar = text_position(&output, "Ar");
        frame(events(ar, true));
        let (output, prefs) = frame(events(ar, false));
        assert_eq!(prefs.nuclide, Nuclide { z: 18, a: 40 });
        assert_eq!(prefs.orbital_mask & 480, 480);
        let sch = text_position(&output, "Schrödinger");
        frame(events(sch, true));
        let (_, prefs) = frame(events(sch, false));
        assert!(!prefs.pauli_current);
        assert!(inspection.selected().is_none());
    }
}

#[cfg(test)]
mod viewport_tests {
    use super::*;
    #[test]
    fn clearing_card_also_clears_sidebar_and_neighbor_dimming() {
        use physbox_common::inspection::{Inspection, Scene};
        fn frame(
            ctx: &egui::Context,
            sim: &mut Explorer,
            inspection: &mut Inspection,
            events: Vec<egui::Event>,
        ) -> (egui::FullOutput, Rect) {
            let mut scene_rect = Rect::NOTHING;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1000.0, 850.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let (rect, response) =
                        physbox_common::viewport::allocate(ui, egui::Sense::click_and_drag());
                    scene_rect = rect;
                    viewport_input(ui, sim, rect, &response, inspection);
                    let targets = scene::selection_targets(sim);
                    inspection.paint(
                        ui,
                        &Scene {
                            view: &scene::view(rect, sim),
                            viewport: rect,
                            playing: sim.playing,
                            key: 0,
                            targets: &targets,
                            blocked: &[],
                        },
                    );
                    sync_selection(sim, inspection);
                },
            );
            output.textures_delta.clear();
            (output, scene_rect)
        }
        for mode in 0..3 {
            let ctx = egui::Context::default();
            physbox_common::ui::style(&ctx);
            let mut sim = Explorer::new(crate::model::MultiscalePreferences {
                log_span: scale::NUCLEUS_LOG,
                ..Default::default()
            });
            let mut inspection = Inspection::default();
            frame(&ctx, &mut sim, &mut inspection, vec![]);
            inspection.select(2, &scene::selection_targets(&sim));
            sync_selection(&mut sim, &inspection);
            let (out, rect) = frame(&ctx, &mut sim, &mut inspection, vec![]);
            assert!(sim.prefs.highlighted && sim.background(0) < 1.0);
            if mode == 1 {
                frame(
                    &ctx,
                    &mut sim,
                    &mut inspection,
                    vec![egui::Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            } else {
                let point = if mode == 0 {
                    rect.min + Vec2::new(16.0, 190.0)
                } else {
                    out.shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.text() == "Close" => {
                                Some(t.pos + t.galley.size() * 0.5)
                            }
                            _ => None,
                        })
                        .unwrap()
                };
                if mode == 0 {
                    assert_eq!(
                        physbox_common::inspection::pick(
                            point,
                            &scene::view(rect, &sim),
                            &scene::selection_targets(&sim)
                        ),
                        None
                    );
                }
                for pressed in [true, false] {
                    frame(
                        &ctx,
                        &mut sim,
                        &mut inspection,
                        vec![
                            egui::Event::PointerMoved(point),
                            egui::Event::PointerButton {
                                pos: point,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                    );
                }
            }
            assert_eq!(inspection.selected(), None);
            assert_eq!(sim.inspected, None);
            assert!(
                !sim.prefs.highlighted,
                "clear mode {mode} left stale selection"
            );
            assert!((0..sim.details.len()).all(|i| sim.background(i) == 1.0));
            // History navigation updates the left list again.
            inspection.select(1, &scene::selection_targets(&sim));
            inspection.select(2, &scene::selection_targets(&sim));
            inspection.navigate(-1, &scene::selection_targets(&sim));
            sync_selection(&mut sim, &inspection);
            assert!(sim.prefs.highlighted);
            assert_eq!(sim.prefs.selected, 1);
            inspection.navigate(1, &scene::selection_targets(&sim));
            sync_selection(&mut sim, &inspection);
            assert_eq!(sim.prefs.selected, 2);
        }
    }
    #[test]
    fn nested_quark_selection_keeps_parent_index_valid() {
        let ctx = egui::Context::default();
        let mut sim = Explorer::new(crate::model::MultiscalePreferences {
            log_span: -14.0,
            exposure: physbox_common::exposure::Exposure(0.0),
            ..Default::default()
        });
        sim.playing = false;
        let mut inspection = physbox_common::inspection::Inspection::default();
        let mut frame = |events| {
            let mut rect = Rect::NOTHING;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1000.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let (r, response) =
                        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                    rect = r;
                    viewport_input(ui, &mut sim, rect, &response, &mut inspection);
                },
            );
            out.textures_delta.clear();
            (
                rect,
                scene::view(rect, &sim),
                scene::inspection_targets(&sim),
                sim.prefs.selected,
                inspection.selected(),
            )
        };
        let (rect, view, targets, parent, _) = frame(vec![]);
        let target = targets
            .iter()
            .find(|t| {
                t.priority == 1
                    && ((t.id >> 48) & 0xff) != parent as u64
                    && rect.contains(view.project(t.position).0)
                    && physbox_common::inspection::pick(view.project(t.position).0, &view, &targets)
                        == Some(t.id)
            })
            .unwrap();
        let pos = view.project(target.position).0;
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        let (_, _, _, selected, detail) = frame(vec![]);
        assert_eq!(detail, Some(target.id));
        assert_eq!(selected, ((target.id >> 48) & 0xff) as usize);
    }
    #[test]
    fn clicking_calibrated_nucleon_selects_and_dims_neighbors() {
        let ctx = egui::Context::default();
        let mut sim = Explorer::new(crate::model::MultiscalePreferences {
            log_span: scale::NUCLEUS_LOG,
            ..Default::default()
        });
        let mut inspection = physbox_common::inspection::Inspection::default();
        let mut frame = |events| {
            let mut rect = Rect::NOTHING;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(900.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let (bounds, response) =
                        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                    rect = bounds;
                    viewport_input(ui, &mut sim, rect, &response, &mut inspection);
                },
            );
            output.textures_delta.clear();
            (rect, sim.prefs, sim.nucleons())
        };
        let (rect, prefs, nucleons) = frame(vec![]);
        let view = View {
            origin: Default::default(),
            center: rect.center(),
            scale: rect.height() / 16.0,
            yaw: prefs.camera.yaw,
            pitch: prefs.camera.pitch,
            extent: scale::span(prefs.log_span),
        };
        let position = view.project(nucleons[2].1.position * scale::FM).0;
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        let (_, prefs, _) = frame(vec![]);
        assert!(prefs.highlighted);
        assert_eq!(prefs.selected, 2);
    }
}

#[cfg(test)]
mod time_ui_tests {
    use super::*;
    /// Verify real clicks in the permanently visible time panel.
    #[test]
    fn time_buttons_advance_and_reset_the_object() {
        let ctx = egui::Context::default();
        ctx.style_mut_of(egui::Theme::Dark, |s| s.animation_time = 0.0);
        ctx.style_mut_of(egui::Theme::Light, |s| s.animation_time = 0.0);
        let mut sim = Explorer::new(Default::default());
        sim.log = scale::HADRON_LOG;
        sim.prefs.selected = 1;
        sim.prefs.highlighted = true;
        let camera = sim.prefs.camera;
        let mut inspection = physbox_common::inspection::Inspection::default();
        fn draw(
            ctx: &egui::Context,
            sim: &mut Explorer,
            inspection: &mut physbox_common::inspection::Inspection,
            events: Vec<egui::Event>,
        ) -> egui::FullOutput {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1440.0, 900.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    physbox_common::workspace::begin(ui, physbox_common::ui::Tab::Multiscale);
                    let mut step = false;
                    let mut reset = false;
                    physbox_common::workspace::time_bar_with(
                        ui,
                        &mut sim.playing,
                        &mut sim.prefs.time_speed,
                        |ui| {
                            step = ui.small_button("Step 1/60").clicked();
                            reset = ui.small_button("Restart").clicked();
                        },
                    );
                    if step {
                        sim.playing = false;
                        sim.advance(1.0 / 60.0);
                    }
                    if reset {
                        let nuclide = sim.prefs.nuclide;
                        sim.prepare(nuclide);
                    }
                    let (rect, response) =
                        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                    viewport_input(ui, sim, rect, &response, inspection);
                    viewport_controls(ui, sim, rect);
                },
            );
            out.textures_delta.clear();
            out
        }
        fn locate(out: &egui::FullOutput, text: &str) -> egui::Pos2 {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text == text => {
                        Some(t.pos + Vec2::new(4.0, 4.0))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {text}"))
        }
        fn click(
            ctx: &egui::Context,
            sim: &mut Explorer,
            inspection: &mut physbox_common::inspection::Inspection,
            pos: egui::Pos2,
        ) {
            for pressed in [true, false] {
                draw(
                    ctx,
                    sim,
                    inspection,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        }
        draw(&ctx, &mut sim, &mut inspection, vec![]);
        let out = draw(&ctx, &mut sim, &mut inspection, vec![]);
        click(&ctx, &mut sim, &mut inspection, locate(&out, "Step 1/60"));
        assert!(!sim.playing);
        assert_eq!(sim.prefs.selected, 1);
        assert!(sim.prefs.highlighted);
        assert_eq!(sim.prefs.camera, camera);
        let out = draw(&ctx, &mut sim, &mut inspection, vec![]);
        click(&ctx, &mut sim, &mut inspection, locate(&out, "X"));
        assert_eq!(sim.prefs.camera.yaw, -std::f32::consts::FRAC_PI_2);
        assert_eq!(sim.prefs.camera.pitch, 0.0);
        assert_eq!(sim.prefs.selected, 1);
        assert!((sim.time - 1.0 / 60.0).abs() < 1e-10);
        let out = draw(&ctx, &mut sim, &mut inspection, vec![]);
        click(&ctx, &mut sim, &mut inspection, locate(&out, "Restart"));
        assert_eq!(sim.time, 0.0);
    }
}
