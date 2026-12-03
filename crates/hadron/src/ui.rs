//! Hadron, color-exchange, decay and weak-collision controls.

use super::{
    HadronDisplay,
    baryon::{Baryon, Meson},
    baryon_ui::{self, BaryonControls},
    decay::{DecayChannel, ProductKind},
    diagram::Picker,
    kaon::{KaonFlavor, NS_PER_SCENE_SECOND},
    meson_decay::MesonMode,
    model::{Carriers, Channel, ColorFlow, Hadron},
    scene::{self, Camera, charge_color},
    weak::{KINETIC_MEV, PARTICLES, Reaction, WeakMode},
};
use bevy::{
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    prelude::*,
};
use bevy_egui::{EguiContexts, egui};
use physbox_common::{
    cloud::cloud_controls,
    latex,
    ui::{BodyRect, CYAN, GOLD, MUTED, SCENE_FILL, pause_pressed, row, section, slider_row, small},
};

/// Selected panel preferences retained between frames and tabs.
#[derive(Default)]
pub(super) struct PanelState {
    decay_channel: DecayChannel,
    weak: WeakControls,
    baryons: BaryonControls,
    picker: Picker,
    meson_channel: Option<(Meson, usize)>,
    inspection: physbox_common::inspection::Inspection,
}

/// Fill the tab region with panel, scene and control hint.
pub fn interface(
    mut contexts: EguiContexts,
    body: Res<BodyRect>,
    mut sim: ResMut<Hadron>,
    mut camera: ResMut<Camera>,
    mut display: ResMut<HadronDisplay>,
    diagnostics: Res<DiagnosticsStore>,
    mut panel: Local<PanelState>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let Some(mut root) = body.ui(ctx, "hadron") else {
        return Ok(());
    };
    if pause_pressed(ctx) {
        sim.playing = !sim.playing;
    }
    let panel = &mut *panel;
    physbox_common::workspace::begin(&mut root, physbox_common::ui::Tab::Hadron);
    crate::flux::debug_params_with(ctx, |ui| model_state(ui, &sim));
    physbox_common::workspace::menu_with_help(
        ctx,
        physbox_common::workspace::Menu::Interaction,
        interaction_help,
        |ui| controls(ui, &mut sim, panel),
    );
    physbox_common::workspace::menu(ctx, physbox_common::workspace::Menu::Appearance, |ui| {
        slider_row(
            ui,
            physbox_common::tr!("Hadron brightness"),
            egui::Slider::new(&mut sim.brightness, 0.1..=2.0),
        );
        slider_row(
            ui,
            physbox_common::tr!("Catalog opacity"),
            egui::Slider::new(&mut display.picker_transparency, 0.0..=90.0).suffix("%"),
        )
        .on_hover_text(physbox_common::tr!(
            "Opacity of the selection diagram and its panel"
        ));
        egui::CollapsingHeader::new(physbox_common::tr!("Observation boundary")).id_salt("Observation boundary").show(ui, |ui| {
            row(ui, physbox_common::tr!("Products"), |ui| {
                egui::ComboBox::from_id_salt("exit-policy")
                    .selected_text(sim.exit_policy.name())
                    .show_ui(ui, |ui| {
                        for p in super::ExitPolicy::ALL {
                            ui.selectable_value(&mut sim.exit_policy, p, p.name());
                        }
                    });
            });
            slider_row(
                ui,
                physbox_common::tr!("Earliest exit"),
                egui::Slider::new(&mut sim.exit_delay, 0.0..=120.0).suffix(physbox_common::tr!(" s")),
            );
            let policy = sim.exit_policy;
            let delay = sim.exit_delay;
            for f in &mut sim.outgoing {
                f.set_boundary(policy, delay);
            }
            small(ui,physbox_common::tr!("Screen flight time. Retained products follow smooth paths inside the boundary; their physical momenta and decays are preserved."));
        });
        cloud_controls(ui, &mut display.cloud);
        physbox_common::exposure::exposure_control(ui, &mut display.exposure);
    });

    physbox_common::workspace::footer(&mut root, |ui| {
        ui.label(physbox_common::tr!("Effective model · arbitrary units"));
    });
    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed());
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(SCENE_FILL))
        .show(&mut root, |ui| {
            let viewport = ui.available_rect_before_wrap();
            // Legacy span calibration: scene height above the scale bar plus 20 px.
            let h = (viewport.height() - physbox_common::navigation::SCALE_HEIGHT + 20.0).max(1.0);
            let base =
                f64::from(h / (viewport.width().min(h).max(1.0) * 0.030)) * 1.55 / 16.0 * 1e-15;
            physbox_common::navigation::scale_panel(ui, |ui| {
                let mut log = (base / f64::from(camera.0.zoom)).log10();
                if physbox_common::navigation::scale(
                    ui,
                    &mut log,
                    (base / 2.4).log10(),
                    (base / 0.19).log10(),
                    &[(base.log10(), "1×")],
                ) {
                    camera.0.zoom = (base / 10.0_f64.powf(log)) as f32;
                }
            });
            {
                let sim = &mut *sim;
                // Physical time lives in the shared band; a switch expands its block.
                let details = std::cell::Cell::new(time_details(ui.ctx(), sim));
                let (mut playing, mut speed) = (sim.playing, sim.speed);
                let action = physbox_common::workspace::time_bar_ext(
                    ui,
                    &mut playing,
                    &mut speed,
                    |ui| time_details_toggle(ui, &details),
                    |ui| {
                        if details.get() {
                            physical_time(ui, sim);
                        }
                    },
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
                    sim.reset();
                }
            }
            scene::draw(
                ui,
                &mut sim,
                &mut camera,
                (display.cloud, display.exposure),
                fps,
                &mut panel.inspection,
            );
            panel.picker.show(
                ui,
                &mut sim,
                &mut panel.baryons,
                display.picker_transparency,
            );
        });
    Ok(())
}

/// Lepton preparation beside the hadron; Leptons set in the Object panel.
pub(crate) fn lepton_buttons(ui: &mut egui::Ui, sim: &mut Hadron) {
    ui.horizontal_wrapped(|ui| {
        for (name, kind) in [
            ("μ−", ProductKind::Muon),
            ("μ+", ProductKind::Antimuon),
            ("τ−", ProductKind::Tau),
            ("τ+", ProductKind::Antitau),
        ] {
            if ui
                .button(name)
                .on_hover_text(physbox_common::tr_format!("Prepare {}", kind.name()))
                .clicked()
            {
                sim.add_lepton(kind);
            }
        }
    });
}

/// Actions only: auto decay channels, decays, collisions, resonance formation
/// and color-exchange mode. Properties belong in Information; statistics in Debug.
fn controls(ui: &mut egui::Ui, sim: &mut Hadron, panel: &mut PanelState) {
    auto_channels(ui, sim);
    let leptons: Vec<_> = sim
        .outgoing
        .iter()
        .filter(|f| {
            matches!(
                f.product.kind,
                ProductKind::Muon | ProductKind::Antimuon | ProductKind::Tau | ProductKind::Antitau
            )
        })
        .map(|f| (f.id(), f.product.kind))
        .collect();
    if !leptons.is_empty() {
        egui::CollapsingHeader::new(physbox_common::tr!("Lepton decays"))
            .id_salt("Lepton decays")
            .default_open(true)
            .show(ui, |ui| {
                let mut chosen = None;
                for (id, kind) in leptons {
                    let formula = match kind {
                        ProductKind::Tau => r"\tau^-\to\mu^-+\bar{\nu}_\mu+\nu_\tau",
                        ProductKind::Antitau => r"\tau^+\to\mu^++\nu_\mu+\bar{\nu}_\tau",
                        ProductKind::Muon => r"\mu^-\to e^-+\bar{\nu}_e+\nu_\mu",
                        _ => r"\mu^+\to e^++\nu_e+\bar{\nu}_\mu",
                    };
                    latex::label(
                        ui,
                        formula,
                        kind.name(),
                        18.0,
                        decay_color(super::reaction::Force::Weak),
                    );
                    if ui
                        .button(physbox_common::tr_format!("Decay: {}", kind.name()))
                        .clicked()
                    {
                        chosen = Some(id);
                    }
                }
                if let Some(id) = chosen {
                    sim.decay_lepton(id);
                }
            });
    }
    if let Some(meson) = sim.meson {
        meson_controls(ui, sim, meson, &mut panel.meson_channel);
        return;
    }
    panel.baryons.decay_controls(ui, sim);
    egui::CollapsingHeader::new(physbox_common::tr!("Weak collisions"))
        .id_salt("Weak collisions")
        .show(ui, |ui| weak_controls(ui, sim, &mut panel.weak));
    if !sim.shows_baryon() {
        return;
    }

    if sim.collision.is_none() && (sim.species() == Baryon::NEUTRON || sim.decay.is_some()) {
        decay_controls(ui, sim, &mut panel.decay_channel);
    }
    if sim
        .collision
        .as_ref()
        .is_none_or(|c| sim.time >= c.mediator.release)
        && sim
            .decay
            .as_ref()
            .is_none_or(|d| d.channel != DecayChannel::Bound)
    {
        panel.baryons.reactions(ui, sim);
    }

    ui.separator();
    section(ui, physbox_common::tr!("INTERACTIONS"));
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut sim.channel, None, physbox_common::tr!("Auto"))
            .on_hover_text(physbox_common::tr!(
                "Alternate exchange, virtual pairs and gluon fusion"
            ));
        for (channel, tooltip) in [
            (
                Channel::Direct,
                physbox_common::tr!("Single-gluon exchange between quarks"),
            ),
            (
                Channel::Sea,
                physbox_common::tr!("Virtual quark–antiquark pair"),
            ),
            (
                Channel::Fusion,
                physbox_common::tr!("Two gluons converge at a three-gluon vertex"),
            ),
        ] {
            ui.selectable_value(&mut sim.channel, Some(channel), channel.name())
                .on_hover_text(tooltip);
        }
    });
}

/// Interactions help: auto decay, leptons, mesons, neutron and model structure.
fn interaction_help(ui: &mut egui::Ui) {
    section(ui, physbox_common::tr!("AUTO DECAY"));
    small(
        ui,
        physbox_common::tr!(
            "Random weights are normalized over supported branches. ≈ denotes a PDG estimate or range midpoint. Unknown fractions require explicit selection. For β+γ: Eγ=14.1–782 keV; the ordinary β branch includes soft photons. H(1s) is a theoretical estimate."
        ),
    );
    section(ui, physbox_common::tr!("LEPTONS"));
    small(
        ui,
        physbox_common::tr!(
            "Auto decay uses physical μ± and τ± lifetimes; electrons and neutrinos are stable in this model."
        ),
    );
    section(ui, physbox_common::tr!("MESONS"));
    small(
        ui,
        physbox_common::tr!("Unstable products continue decaying in flight."),
    );
    ui.hyperlink_to(
        physbox_common::tr!("Decay channels · PDG"),
        "https://pdg.lbl.gov/2025/tables/rpp2025-sum-mesons.pdf",
    );
    section(ui, physbox_common::tr!("FREE NEUTRON"));
    small(
        ui,
        physbox_common::tr!("One d quark turns into u through a virtual boson."),
    );
    section(ui, physbox_common::tr!("HOW THE MODEL WORKS"));
    latex::label(
        ui,
        r"V=\sigma L_Y+\sum_{i<j}(-A/s_{ij}+B/s_{ij}^{2})",
        "V = σL_Y + Σ(−A/s + B/s²)",
        16.0,
        CYAN,
    );
    small(
        ui,
        physbox_common::tr!(
            "Three branches meet at a common junction. Confinement depends on their total length; a short-range core limits quark approach."
        ),
    );
    latex::label(ui, r"\mathbf{j}_i=\rho_i\mathbf{v}_i", "j = ρv", 16.0, CYAN);
    small(
        ui,
        physbox_common::tr!(
            "Three valence-cloud centers move around a common center of mass. The current includes their motion and local cloud deformation."
        ),
    );
    small(
        ui,
        physbox_common::tr!(
            "Points fade in and out to show repeated density samples. A fluctuating shell encloses the visible region."
        ),
    );
    small(
        ui,
        physbox_common::tr!(
            "Color-field clouds, virtual carriers and weak products use illustrative model widths and speeds."
        ),
    );
}

/// Debug: effective-model statistics and color-channel counters.
fn model_state(ui: &mut egui::Ui, sim: &Hadron) {
    if sim.meson.is_some() || !sim.shows_baryon() {
        return;
    }
    ui.separator();
    section(ui, physbox_common::tr!("MODEL STATE"));
    statistic(
        ui,
        physbox_common::tr!("Mean distance"),
        sim.mean_separation(),
    );
    statistic(
        ui,
        physbox_common::tr!("Color flux length"),
        sim.flux_length(),
    );
    statistic(ui, physbox_common::tr!("Model energy"), sim.energy());
    statistic(ui, physbox_common::tr!("Time"), sim.time);
    ui.horizontal_wrapped(|ui| {
        for channel in Channel::ALL {
            ui.label(
                egui::RichText::new(format!("{} {}", channel.name(), sim.completed(channel)))
                    .color(MUTED)
                    .size(12.0),
            );
        }
    });
}

/// Information summary above the particle card: quantum numbers, quark colors,
/// current exchange, kaon oscillations and latest-event product energies.
/// The card shows charge and composition.
pub(crate) fn summary(ui: &mut egui::Ui, sim: &Hadron) {
    if let Some(meson) = sim.meson {
        let state = meson.state();
        section(ui, physbox_common::tr!("MESON"));
        let spin = usize::from(
            state.key.starts_with("rho")
                || state.key.contains("892")
                || matches!(state.key, "omega" | "phi"),
        );
        latex::label(
            ui,
            &format!(r"J^P={spin}^-\quad S={}", state.strangeness),
            &format!("J = {spin} · P = - · S = {}", state.strangeness),
            15.0,
            CYAN,
        );
        small(
            ui,
            physbox_common::tr_format!("m ≈ {:.3} MeV/c²", state.mass),
        );
        if let Some((initial, time)) = sim.kaon_evolution() {
            kaon_controls(ui, initial, time);
        }
    } else if sim.shows_baryon() {
        section(ui, physbox_common::tr!("VALENCE QUARKS"));
        ui.horizontal_wrapped(|ui| {
            for (i, quark) in sim.quarks.iter().enumerate() {
                let name = format!("{}{}", quark.flavor.symbol(), ["₁", "₂", "₃"][i]);
                ui.label(
                    egui::RichText::new(name)
                        .strong()
                        .color(charge_color(quark.color)),
                );
                ui.label(egui::RichText::new(quark.color.name()).color(MUTED));
            }
        });
        baryon_ui::properties(ui, sim.species());
        section(ui, physbox_common::tr!("COLOR EXCHANGE"));
        // The block does not shrink when phase changes, preventing content below from jumping.
        let height_id = ui.id().with("hadron-exchange-height");
        let top = ui.cursor().top();
        if let Some(active) = sim.interaction(&sim.strong_motion()) {
            ui.label(
                egui::RichText::new(active.phase.description())
                    .color(GOLD)
                    .strong(),
            );
            let (tex, fallback) = equation(active.carriers);
            latex::label(ui, &tex, fallback, 17.0, ui.visuals().text_color());
            ui.add(egui::ProgressBar::new(active.progress).desired_height(3.0));
        } else {
            small(ui, physbox_common::tr!("Preparing the next exchange"));
        }
        let used = ui.cursor().top() - top;
        let height = ui
            .ctx()
            .data(|d| d.get_temp::<f32>(height_id))
            .unwrap_or(0.0)
            .max(used);
        ui.ctx().data_mut(|d| d.insert_temp(height_id, height));
        ui.add_space(height - used);
    }
    product_energies(ui, sim);
    ui.separator();
}

/// Latest-event product kinetic energies: neutron, meson,
/// baryon decay or weak collision.
fn product_energies(ui: &mut egui::Ui, sim: &Hadron) {
    let mut rows: Vec<(String, &'static str)> = Vec::new();
    if let Some(decay) = &sim.decay {
        rows.extend(decay.products.iter().map(|p| {
            (
                physbox_common::tr_format!("{} · {:.3} keV", p.kind.name(), p.kinetic_kev()),
                "",
            )
        }));
        rows.push((
            "".into(),
            physbox_common::tr!("Kinetic energies for the displayed decay example."),
        ));
    }
    if let Some(event) = &sim.meson_decay {
        rows.extend(event.products.iter().map(|p| {
            (
                physbox_common::tr_format!("{} · {:.3} MeV", p.kind.name(), p.kinetic_mev()),
                "",
            )
        }));
    }
    if let Some(super::reaction::Event::Decay { products, .. }) = &sim.event {
        rows.extend(products.iter().map(|p| {
            (
                physbox_common::tr_format!("{} · {:.3} MeV", p.kind.name(), p.kinetic_mev()),
                "",
            )
        }));
        rows.push((
            "".into(),
            physbox_common::tr!("Kinetic energies in the event's initial reference frame."),
        ));
    }
    if let Some(event) = sim
        .collision
        .as_ref()
        .filter(|event| sim.time >= event.mediator.release)
    {
        rows.extend(event.products.iter().map(|p| {
            (
                physbox_common::tr_format!("{} · {:.3} keV", p.kind.name(), p.kinetic_kev()),
                "",
            )
        }));
    }
    if rows.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(physbox_common::tr!("Product energies"))
        .id_salt("hadron-product-energies")
        .show(ui, |ui| {
            for (row, note) in rows {
                if note.is_empty() {
                    ui.label(row);
                } else {
                    small(ui, note);
                }
            }
        });
}

/// Select an independent channel and energy for the next collision.
struct WeakControls {
    mode: WeakMode,
    target: ProductKind,
    beam: ProductKind,
    energy: f64,
}

impl Default for WeakControls {
    fn default() -> Self {
        Self {
            mode: WeakMode::Charged,
            target: ProductKind::Proton,
            beam: ProductKind::Antineutrino,
            energy: 2.0,
        }
    }
}

/// Show pairs and threshold for the selected mechanism.
fn weak_controls(ui: &mut egui::Ui, sim: &mut Hadron, weak: &mut WeakControls) {
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(
            &mut weak.mode,
            WeakMode::Charged,
            physbox_common::tr!("W exchange"),
        );
        ui.selectable_value(
            &mut weak.mode,
            WeakMode::Neutral,
            physbox_common::tr!("Z exchange"),
        );
        ui.selectable_value(
            &mut weak.mode,
            WeakMode::Annihilation,
            physbox_common::tr!("Annihilation through Z"),
        );
    });
    particle_choice(ui, physbox_common::tr!("Target"), &mut weak.target);
    particle_choice(ui, physbox_common::tr!("Projectile"), &mut weak.beam);
    ui.horizontal(|ui| {
        ui.label(physbox_common::tr!("Kinetic energy in CM"))
            .on_hover_text(physbox_common::tr!(
                "Total initial kinetic energy in the pair's center-of-mass frame"
            ));
        ui.add(
            egui::DragValue::new(&mut weak.energy)
                .range(KINETIC_MEV)
                .speed(0.02)
                .suffix(physbox_common::tr!(" MeV")),
        );
    });
    let reaction = Reaction::find(weak.mode, weak.target, weak.beam);
    if let Some(reaction) = reaction {
        latex::label(
            ui,
            &reaction.equation(),
            physbox_common::tr!("Initial → final particles"),
            17.0,
            GOLD,
        );
        small(
            ui,
            physbox_common::tr_format!("Center-of-mass threshold {:.3} MeV", reaction.threshold()),
        );
        if !reaction.accepts(weak.energy) {
            small(
                ui,
                physbox_common::tr!("Increase energy to the reaction threshold."),
            );
        }
    } else {
        small(
            ui,
            physbox_common::tr!("The selected channel is unavailable for this pair."),
        );
    }
    let allowed = reaction.is_some_and(|r| r.accepts(weak.energy));
    if ui
        .add_enabled(
            allowed,
            egui::Button::new(physbox_common::tr!("Launch particle")),
        )
        .clicked()
        && let Some(reaction) = reaction
    {
        sim.launch_weak(reaction, weak.energy);
    }
    if let Some(event) = &sim.collision {
        if !sim.playing && sim.time < event.mediator.release {
            small(
                ui,
                physbox_common::tr!("Resume time to animate the collision."),
            );
        }
        if ui
            .button(physbox_common::tr!("Return to nucleon"))
            .clicked()
        {
            sim.collision = None;
        }
    }
}

/// Meson channel selection/decay; meson properties and kaon oscillations are in Information.
fn meson_controls(
    ui: &mut egui::Ui,
    sim: &mut Hadron,
    meson: Meson,
    selection: &mut Option<(Meson, usize)>,
) {
    let state = meson.state();
    let modes = MesonMode::for_meson(meson);
    if modes.is_empty() {
        return;
    }
    ui.separator();
    section(ui, physbox_common::tr!("MESON DECAY"));
    let (previous, index) = selection.get_or_insert((meson, 0));
    if *previous != meson {
        (*previous, *index) = (meson, 0);
    }
    if sim.meson_decay.is_none() {
        egui::ComboBox::from_id_salt("meson-decay-channel")
            .selected_text(modes[*index].channel_label())
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for (i, mode) in modes.iter().enumerate() {
                    ui.selectable_value(index, i, mode.channel_label());
                }
            });
    }
    let mode = sim
        .meson_decay
        .as_ref()
        .map_or(&modes[*index], |event| event.mode);
    latex::label(
        ui,
        &mode.equation(),
        &mode.label(),
        17.0,
        decay_color(mode.force),
    );
    if matches!(state.key, "K0" | "Kbar0") {
        small(
            ui,
            physbox_common::tr!("A manual channel sets the short- or long-lived component."),
        );
    }
    if sim.meson_decay.is_some() {
        if ui
            .button(physbox_common::tr!("Prepare a new meson"))
            .clicked()
        {
            sim.prepare_meson(meson);
        }
    } else if ui.button(physbox_common::tr!("Force decay")).clicked() {
        sim.decay_meson(mode);
    }
}

/// Compare initial-ensemble probabilities and mark current proper time.
fn kaon_controls(ui: &mut egui::Ui, initial: KaonFlavor, time: f64) {
    ui.separator();
    section(ui, physbox_common::tr!("KAON OSCILLATIONS"));
    let current = initial.at(time);
    let violet = egui::Color32::from_rgb(193, 155, 248);
    let colors = [CYAN, violet, GOLD];
    ui.horizontal_wrapped(|ui| {
        for (tex, label, value, color) in [
            ("K^0", "K0", current.flavor[0], CYAN),
            (
                r"\bar K^0",
                physbox_common::tr!("anti-K0"),
                current.flavor[1],
                violet,
            ),
        ] {
            latex::label(ui, tex, label, 16.0, color);
            ui.colored_label(color, format!("{:.1}%", 100.0 * value));
        }
    });
    ui.colored_label(
        GOLD,
        physbox_common::tr_format!("Survival · {:.1}%", 100.0 * current.survival),
    );
    let horizon = 1.2_f64.max(time);
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 77.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let plot = rect.shrink(2.0);
    let project = |ns: f64, probability: f64| {
        egui::pos2(
            plot.left() + plot.width() * (ns / horizon) as f32,
            plot.bottom() - plot.height() * probability as f32,
        )
    };
    for level in [0.0, 0.5, 1.0] {
        painter.line_segment(
            [project(0.0, level), project(horizon, level)],
            egui::Stroke::new(1.0, MUTED.gamma_multiply(0.36)),
        );
    }
    for (series, color) in colors.into_iter().enumerate() {
        let points = (0..=96)
            .map(|i| {
                let ns = horizon * f64::from(i) / 96.0;
                let p = initial.at(ns);
                project(ns, [p.flavor[0], p.flavor[1], p.survival][series])
            })
            .collect();
        painter.add(egui::Shape::line(points, egui::Stroke::new(1.5, color)));
    }
    painter.line_segment(
        [project(time, 0.0), project(time, 1.0)],
        egui::Stroke::new(1.0, egui::Color32::WHITE.gamma_multiply(0.55)),
    );
    for (value, color) in [current.flavor[0], current.flavor[1], current.survival]
        .into_iter()
        .zip(colors)
    {
        painter.circle_filled(project(time, value), 2.7, color);
    }
    small(
        ui,
        physbox_common::tr_format!("t = {time:.3} ns · scale 0–{horizon:.2} ns"),
    );
    small(
        ui,
        physbox_common::tr_format!(
            "Vacuum, CP symmetry · {NS_PER_SCENE_SECOND:.2} ns per model second"
        ),
    );
}

/// Select one particle from the weak-laboratory set.
fn particle_choice(ui: &mut egui::Ui, label: &str, particle: &mut ProductKind) {
    ui.label(label);
    egui::ComboBox::from_id_salt(label)
        .selected_text(particle.name())
        .show_ui(ui, |ui| {
            for kind in PARTICLES {
                ui.selectable_value(particle, kind, kind.name());
            }
        });
}

/// Show available branches and one event result in the neutron rest frame.
fn decay_controls(ui: &mut egui::Ui, sim: &mut Hadron, channel: &mut DecayChannel) {
    ui.separator();
    section(ui, physbox_common::tr!("FREE NEUTRON DECAY"));
    if let Some(decay) = &sim.decay {
        ui.label(decay.channel.name());
        let (tex, fallback) = decay.channel.equation();
        latex::label(
            ui,
            tex,
            fallback,
            19.0,
            decay_color(super::reaction::Force::Weak),
        );
        if ui
            .button(physbox_common::tr!("Prepare a new neutron"))
            .clicked()
        {
            sim.prepare(Baryon::NEUTRON);
        }
        return;
    }

    egui::ComboBox::from_id_salt("weak-decay-channel")
        .selected_text(channel.name())
        .show_ui(ui, |ui| {
            for value in DecayChannel::ALL {
                ui.selectable_value(channel, value, value.name());
            }
        });
    let (tex, fallback) = channel.equation();
    latex::label(
        ui,
        tex,
        fallback,
        19.0,
        decay_color(super::reaction::Force::Weak),
    );
    if ui
        .add_enabled(
            !sim.reaction_busy(),
            egui::Button::new(physbox_common::tr!("Show decay")),
        )
        .on_hover_text(physbox_common::tr!(
            "Sample one example of the selected branch"
        ))
        .clicked()
    {
        sim.decay_neutron(*channel);
    }
}

/// Carrier/vertex formula using the colors active in this phase.
fn equation(carriers: Carriers) -> (String, &'static str) {
    match carriers {
        Carriers::One(flight) => (gluon_tex(flight.flow), physbox_common::tr!("gluon g")),
        Carriers::Pair(pair) => {
            let flavor = pair.flavor.symbol();
            let color = pair.flow.color.symbol();
            let anti = pair.flow.anticolor.symbol();
            (
                format!(
                    r"{}\leftrightarrow {flavor}_{{{color}}}+\bar{{{flavor}}}_{{\bar{{{anti}}}}}",
                    gluon_tex(pair.flow),
                ),
                "g ↔ q + q̄",
            )
        }
        Carriers::Two([a, b]) => (
            format!(
                r"{}+{}\to {}",
                gluon_tex(a.flow),
                gluon_tex(b.flow),
                gluon_tex(ColorFlow {
                    color: a.flow.color,
                    anticolor: b.flow.anticolor,
                    diagonal: None,
                }),
            ),
            "g + g → g",
        ),
    }
}

/// Typeset color and anticolor in a gluon subscript.
fn gluon_tex(flow: ColorFlow) -> String {
    if let Some(g) = flow.diagonal {
        return format!("g_{}", g.number());
    }
    format!(
        r"g_{{{}\bar{{{}}}}}",
        flow.color.symbol(),
        flow.anticolor.symbol()
    )
}

/// Measurement row in the integrator's arbitrary units.
fn statistic(ui: &mut egui::Ui, label: &str, value: f64) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!("{value:.3}"))
                    .monospace()
                    .color(CYAN),
            );
        });
    });
}

fn details_id() -> egui::Id {
    egui::Id::new("hadron-time-details")
}
/// Show physical time by explicit switch selection or, by default,
/// when unstable particles exist, clocks are enabled or the timeline has events.
fn time_details(ctx: &egui::Context, sim: &Hadron) -> bool {
    let relevant =
        sim.clock.enabled || !sim.timeline.is_empty() || sim.clock.fitting_target(sim).is_some();
    ctx.data(|d| d.get_temp::<bool>(details_id()))
        .unwrap_or(relevant)
}
/// Physical-time block switch in the playback row.
fn time_details_toggle(ui: &mut egui::Ui, shown: &std::cell::Cell<bool>) {
    if ui
        .selectable_label(shown.get(), physbox_common::tr!("Physical time"))
        .on_hover_text(physbox_common::tr!(
            "Auto decay, physical clock scale, Auto and event timeline"
        ))
        .clicked()
    {
        shown.set(!shown.get());
        ui.ctx()
            .data_mut(|d| d.insert_temp(details_id(), shown.get()));
    }
}
/// Physical clocks in the shared time bar: auto decay, 1 s → … scale, presets,
/// Auto wait and a logarithmic event timeline.
fn physical_time(ui: &mut egui::Ui, sim: &mut Hadron) {
    ui.spacing_mut().slider_width = 100.0;
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut sim.clock.enabled,physbox_common::tr!("Auto decay"))
            .on_hover_text(physbox_common::tr!("Physical lifetimes τ and ℏ/Γ. Lifetimes are sampled randomly; channels use PDG fractions within supported branches. Select a channel in Interactions. Flights and color exchange are slowed for observation."));
        ui.checkbox(&mut sim.clock.pause_on_decay,physbox_common::tr!("Pause on decay"));
        ui.monospace(format!("t {}",super::clock::duration(sim.clock.elapsed)));
        ui.separator();
        ui.label(physbox_common::tr_format!("1 s → {}",super::clock::duration(10.0_f64.powf(sim.clock.log_rate))));
        physbox_common::workspace::wrap_before(ui, ui.spacing().slider_width + 8.0);
        if ui.add(egui::Slider::new(&mut sim.clock.log_rate,-30.0..=4.0).show_value(false))
            .on_hover_text(physbox_common::tr!("Manual scaling disables persistent Auto")).changed() {sim.clock.auto_fit=false;}
        characteristic_time_controls(ui,sim);
    });
    decay_timeline(ui, sim);
}

/// Persistent logarithmic timeline shows the full chain, including brief first steps.
fn decay_timeline(ui: &mut egui::Ui, sim: &Hadron) {
    let physical = sim.clock.enabled || sim.timeline.iter().any(|e| e.physical);
    let target = sim.clock.fitting_target(sim);
    let now = if physical {
        sim.clock.elapsed
    } else if target.is_some() {
        sim.time
    } else {
        sim.timeline.last().map_or(0.0, |e| e.time)
    };
    let events = &sim.timeline;
    let event_time = |e: &super::clock::TimedDecay| if physical { e.clock_time } else { e.time };
    let horizon = if physical {
        target.map_or(now, |(_, tau)| now + 4.0 * tau)
    } else {
        now + if target.is_some() { 3.0 } else { 0.0 }
    };
    let end = horizon
        .max(events.iter().map(event_time).fold(0.0, f64::max))
        .max(f64::MIN_POSITIVE);
    let unit = events
        .iter()
        .map(event_time)
        .filter(|t| *t > 0.0)
        .fold(end / 100.0, f64::min)
        .max(f64::MIN_POSITIVE);
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::hover());
    let left = rect.left() + 6.0;
    let width = (rect.width() - 12.0).max(1.0);
    let y = rect.top() + 6.0;
    let project =
        |t: f64| left + width * ((t / unit).ln_1p() / (end / unit).ln_1p()).clamp(0.0, 1.0) as f32;
    let p = ui.painter_at(rect);
    p.line_segment(
        [egui::pos2(left, y), egui::pos2(left + width, y)],
        egui::Stroke::new(3.0, egui::Color32::from_rgb(34, 53, 70)),
    );
    for event in events {
        let x = project(event_time(event));
        p.line_segment(
            [egui::pos2(x, y - 5.0), egui::pos2(x, y + 5.0)],
            egui::Stroke::new(2.0, decay_color(event.record.force())),
        );
    }
    ui.interact(rect,ui.id().with("timeline-scale"),egui::Sense::hover()).on_hover_ui(|ui| {
        ui.label(physbox_common::tr!("Logarithmic scale for the entire chain"));
        if let Some(pointer)=ui.ctx().pointer_hover_pos() {
            for event in events.iter().filter(|e|(project(event_time(e))-pointer.x).abs()<7.0) {
                ui.colored_label(decay_color(event.record.force()),format!("{}{} · {}",if event.physical {""} else {physbox_common::tr!("illustrative: ")},super::clock::duration(event.time),event.record.label()));
            }
        }
        ui.small(physbox_common::tr!("Markers persist until a new particle is prepared. Illustrative events are instantaneous on the physical clock."));
    });
    p.circle_filled(egui::pos2(project(now), y), 3.5, CYAN);
    if physical && let Some((_, tau)) = target {
        let x = project(now + tau);
        p.line_segment(
            [egui::pos2(x, y - 3.0), egui::pos2(x, y + 3.0)],
            egui::Stroke::new(1.0, MUTED),
        );
    }
    let caption = if let Some((kind, tau)) = target {
        if physical {
            physbox_common::tr_format!(
                "{} · τ ≈ {} · events: {}",
                kind.name(),
                super::clock::duration(tau),
                events.len()
            )
        } else {
            physbox_common::tr_format!(
                "τ ≈ {} · illustrative time · events: {}",
                super::clock::duration(tau),
                events.len()
            )
        }
    } else {
        physbox_common::tr_format!(
            "Stable particles · events: {} · clock stopped",
            events.len()
        )
    };
    p.text(
        egui::pos2(left, y + 7.0),
        egui::Align2::LEFT_TOP,
        caption,
        egui::FontId::proportional(11.0),
        MUTED,
    );
    p.text(
        egui::pos2(left + width, y + 7.0),
        egui::Align2::RIGHT_TOP,
        super::clock::duration(end),
        egui::FontId::proportional(11.0),
        MUTED,
    );
}

/// Separate decay-type selection also applies to flying particles of the same species.
fn auto_channels(ui: &mut egui::Ui, sim: &mut Hadron) {
    let mut kinds = Vec::new();
    if let Some(k) = super::clock::Clock::primary(sim) {
        kinds.push(k);
    }
    for f in &sim.outgoing {
        let k = f.product.kind;
        if !kinds.contains(&k) {
            kinds.push(k);
        }
    }
    kinds.retain(|k| super::clock::lifetime(*k, false).is_some());
    if kinds.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(physbox_common::tr!("Auto decay channels"))
        .id_salt("Auto decay channels")
        .default_open(true)
        .show(ui, |ui| {
            for kind in kinds {
                let modes = super::branching::branches(kind);
                let mut choice = sim.decay_choices.get(kind);
                ui.label(kind.name());
                egui::ComboBox::from_id_salt(("auto-decay-channel", format!("{kind:?}")))
                    .width(ui.available_width())
                    .selected_text(choice.and_then(|i| modes.get(i)).map_or_else(
                        || physbox_common::tr!("Random · PDG").into(),
                        |b| b.label(kind),
                    ))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut choice, None, physbox_common::tr!("Random · PDG"));
                        for (i, b) in modes.iter().enumerate() {
                            ui.selectable_value(&mut choice, Some(i), b.label(kind))
                                .on_hover_text(format!("PDG {} · {}", b.source, b.quality));
                        }
                    });
                sim.decay_choices.set(kind, choice);
                let total: f64 = modes.iter().filter_map(|b| b.weight).sum();
                if modes.is_empty() {
                    small(
                        ui,
                        physbox_common::tr!("No supported decay channel for this particle yet."),
                    );
                } else if total == 0.0 {
                    small(
                        ui,
                        physbox_common::tr!("Fractions are unknown: choose a channel manually."),
                    );
                }
            }
        });
}

/// Characteristic times are selectable in one action; manual slider remains available.
fn characteristic_time_controls(ui: &mut egui::Ui, sim: &mut Hadron) {
    let fitted = sim.clock.fitted_rate(sim);
    let was_fitted = fitted.is_some_and(|r| (r - sim.clock.log_rate).abs() < 1e-6);
    let target_name = sim
        .clock
        .fitting_target(sim)
        .map_or(physbox_common::tr!("no unstable particles"), |(k, _)| {
            k.name()
        });
    let current = super::clock::TIME_PRESETS
        .iter()
        .find(|p| (p.log_rate() - sim.clock.log_rate).abs() < 1e-6);
    let label = if sim.clock.auto_fit {
        physbox_common::tr!("Auto")
    } else {
        current.map_or(physbox_common::tr!("Manual"), |p| {
            physbox_common::i18n::translate(p.name)
        })
    };
    physbox_common::workspace::wrap_before(ui, 96.0);
    egui::ComboBox::from_id_salt("hadron-time-preset")
        .width(80.0).selected_text(label)
        .show_ui(ui,|ui| {
            for preset in super::clock::TIME_PRESETS {
                let rate=preset.log_rate();
                if ui.selectable_label((rate-sim.clock.log_rate).abs()<1e-6,preset.description()).clicked() {sim.clock.log_rate=rate; sim.clock.auto_fit=false;}
            }
        }).response.on_hover_text(physbox_common::tr!("Quick scale: one screen second corresponds to the indicated example's characteristic τ at ×1"));
    if ui.add_enabled(fitted.is_some() || sim.clock.auto_fit,egui::Button::new(physbox_common::tr!("Auto")).small().selected(sim.clock.auto_fit))
        .on_hover_text(physbox_common::tr_format!("Persistent Auto: next event in {:.1} screen seconds. This is a presentation pace, not a prediction of physical lifetime. After each decay, the rate follows the next event among all particles. Set the wait nearby. Target: {target_name}.",sim.clock.target_seconds))
        .on_disabled_hover_text(physbox_common::tr!("No unstable particles with known lifetimes in the scene"))
        .clicked() {if let Some(rate)=fitted {sim.clock.log_rate=rate;} sim.clock.auto_fit = !sim.clock.auto_fit;}
    // Wait label and value wrap together.
    physbox_common::workspace::wrap_before(ui, 130.0);
    ui.label(physbox_common::tr!("waiting"));
    if ui
        .add(
            egui::DragValue::new(&mut sim.clock.target_seconds)
                .range(5.0..=15.0)
                .speed(0.1)
                .max_decimals(1)
                .suffix(physbox_common::tr!(" s")),
        )
        .on_hover_text(physbox_common::tr!(
            "Mean screen waiting time for Auto at the current playback speed"
        ))
        .changed()
        && was_fitted
        && let Some(rate) = sim.clock.fitted_rate(sim)
    {
        sim.clock.log_rate = rate;
    }
}

/// Shared channel log/formula palette, independent of particle charge colors.
pub(crate) fn decay_color(force: super::reaction::Force) -> egui::Color32 {
    use super::reaction::Force;
    match force {
        Force::Strong => egui::Color32::from_rgb(255, 181, 88),
        Force::Weak => egui::Color32::from_rgb(193, 155, 248),
        Force::Electromagnetic => CYAN,
    }
}
/// One legend replaces repeated mechanism labels beside every formula.
pub(crate) fn decay_legend(ui: &mut egui::Ui) {
    use super::reaction::Force;
    ui.horizontal_wrapped(|ui| {
        for (force, name) in [
            (Force::Strong, physbox_common::tr!("● Strong")),
            (Force::Weak, physbox_common::tr!("● Weak")),
            (Force::Electromagnetic, physbox_common::tr!("● EM")),
        ] {
            ui.label(
                egui::RichText::new(name)
                    .size(11.0)
                    .color(decay_color(force)),
            )
            .on_hover_text(force.decay_name());
        }
    });
}

#[cfg(test)]
mod clock_ui_tests {
    use super::*;

    #[test]
    fn channel_picker_changes_auto_decay_and_completed_timeline_stays_visible() {
        let ctx = egui::Context::default();
        ctx.style_mut_of(egui::Theme::Dark, |s| s.animation_time = 0.0);
        let mut sim = Hadron::default();
        let kind = ProductKind::from_key("pi+").unwrap();
        let ProductKind::Meson(m) = kind else {
            panic!()
        };
        sim.prepare_meson(m);
        let draw = |sim: &mut Hadron, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(700.0, 700.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    auto_channels(ui, sim);
                    physical_time(ui, sim);
                },
            );
            out.textures_delta.clear();
            out
        };
        let click = |sim: &mut Hadron, label: &str| {
            let out = draw(sim, vec![]);
            let pos = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text().contains(label) => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .expect(label);
            draw(
                sim,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                ],
            );
            draw(
                sim,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
        };
        draw(&mut sim, vec![]);
        click(&mut sim, "Random · PDG");
        click(&mut sim, "0.0123%");
        assert_eq!(sim.decay_choices.get(kind), Some(1));
        sim.clock.enabled = true;
        sim.clock.log_rate = -3.0;
        sim.tick(1.0);
        assert_eq!(sim.timeline.len(), 1);
        assert_eq!(sim.timeline[0].record.daughters[0], ProductKind::Positron);
        let out = draw(&mut sim, vec![]);
        assert!(out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("events: 1 · clock stopped"))));
    }
    #[test]
    fn physical_time_block_follows_unstable_particles_and_the_toggle() {
        let ctx = egui::Context::default();
        let mut sim = Hadron::default();
        assert!(
            !time_details(&ctx, &sim),
            "stable proton does not need this block"
        );
        sim.prepare(Baryon::NEUTRON);
        assert!(time_details(&ctx, &sim), "neutron decays: block is visible");
        let shown = std::cell::Cell::new(time_details(&ctx, &sim));
        let frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 100.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| time_details_toggle(ui, &shown),
            );
            out.textures_delta.clear();
            out
        };
        let out = frame(vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Physical time" => {
                    Some(t.pos + 0.5 * t.galley.size())
                }
                _ => None,
            })
            .expect("switch in the timeline row");
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]);
        }
        assert!(!shown.get());
        // Explicit user choice overrides automatic visibility.
        assert!(!time_details(&ctx, &sim));
    }
    #[test]
    fn physical_time_checkbox_is_clickable_and_ruler_shows_lifetime() {
        let ctx = egui::Context::default();
        let mut sim = Hadron::default();
        sim.prepare(Baryon::NEUTRON);
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 200.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| physical_time(ui, &mut sim),
            );
            output.textures_delta.clear();
            output
        };
        let output = frame(vec![]);
        let label = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Auto decay" => {
                    Some(t.pos + 0.5 * t.galley.size())
                }
                _ => None,
            })
            .expect("autorun checkbox is visible");
        assert!(output.shapes.iter().any(
            |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("878.347"))
        ));
        frame(vec![
            egui::Event::PointerMoved(label),
            egui::Event::PointerButton {
                pos: label,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ]);
        frame(vec![egui::Event::PointerButton {
            pos: label,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        assert!(sim.clock.enabled);
        sim.tick(0.1);
        assert_eq!(sim.clock.elapsed, 0.1);
    }
    #[test]
    fn auto_button_and_characteristic_menu_change_the_actual_clock_scale() {
        let ctx = egui::Context::default();
        let mut sim = Hadron::default();
        sim.prepare(Baryon::NEUTRON);
        sim.clock.target_seconds = 12.0;
        sim.speed = 2.0;
        let draw = |sim: &mut Hadron, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 200.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| physical_time(ui, sim),
            );
            out.textures_delta.clear();
            out
        };
        let text_pos = |out: &egui::FullOutput, prefix: &str| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t)
                        if (prefix == "Auto" && t.galley.text() == prefix)
                            || (prefix != "Auto" && t.galley.text().starts_with(prefix)) =>
                    {
                        Some(t.pos + 0.5 * t.galley.size())
                    }
                    _ => None,
                })
                .unwrap()
        };
        let click = |sim: &mut Hadron, pos| {
            draw(
                sim,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                ],
            );
            draw(
                sim,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
        };
        let out = draw(&mut sim, vec![]);
        let pos = text_pos(&out, "Auto");
        // There are two labels with that prefix; use the standalone Auto button.
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Auto" => {
                    Some(t.pos + 0.5 * t.galley.size())
                }
                _ => None,
            })
            .unwrap_or(pos);
        click(&mut sim, pos);
        let screen =
            sim.clock.mean(&sim).unwrap() / (10.0_f64.powf(sim.clock.log_rate) * sim.speed);
        assert!((screen - 12.0).abs() < 1e-10);
        assert!(!sim.clock.enabled);
        let out = draw(&mut sim, vec![]);
        click(&mut sim, text_pos(&out, "Auto"));
        let out = draw(&mut sim, vec![]);
        click(&mut sim, text_pos(&out, "Strong · "));
        assert_eq!(
            sim.clock.log_rate,
            super::super::clock::TIME_PRESETS[1].log_rate()
        );
    }
    #[test]
    fn lepton_controls_prepare_tau_and_show_its_muon_decay_chain() {
        let ctx = egui::Context::default();
        ctx.style_mut_of(egui::Theme::Dark, |s| s.animation_time = 0.0);
        ctx.style_mut_of(egui::Theme::Light, |s| s.animation_time = 0.0);
        let mut sim = Hadron::default();
        let mut panel = PanelState::default();
        let draw = |sim: &mut Hadron, panel: &mut PanelState, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(700.0, 1000.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    // The Object panel's Leptons set prepares a lepton; decay actions are in Interactions.
                    lepton_buttons(ui, sim);
                    controls(ui, sim, panel);
                },
            );
            out.textures_delta.clear();
            out
        };
        let click = |sim: &mut Hadron, panel: &mut PanelState, name: &str| {
            let out = draw(sim, panel, vec![]);
            let pos = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == name => {
                        Some(t.pos + 0.5 * t.galley.size())
                    }
                    _ => None,
                })
                .unwrap();
            draw(
                sim,
                panel,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                ],
            );
            draw(
                sim,
                panel,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
        };
        click(&mut sim, &mut panel, "τ−");
        assert_eq!(sim.outgoing[0].product.kind, ProductKind::Tau);
        click(&mut sim, &mut panel, "Decay: Tau lepton");
        assert_eq!(sim.outgoing.len(), 3);
        click(&mut sim, &mut panel, "Decay: Muon");
        assert_eq!(sim.decay_history.len(), 2);
        assert!(
            sim.outgoing
                .iter()
                .any(|p| p.product.kind == ProductKind::Electron)
        );
    }
}
