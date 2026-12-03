//! Baryon selection, quantum numbers and transformation controls.

use super::{
    baryon::{Baryon, Family},
    model::Hadron,
    reaction::{DecayMode, Formation},
};
use bevy_egui::egui;
use physbox_common::{
    latex,
    ui::{CYAN, GOLD, section, small},
};

/// Catalog selection and channel indices for the current state.
#[derive(Default)]
pub struct BaryonControls {
    selected: Baryon,
    current: Baryon,
    decay_index: usize,
    formation_index: usize,
}

impl BaryonControls {
    /// Select family, level and charge before preparing the scene.
    pub fn picker(&mut self, ui: &mut egui::Ui, sim: &mut Hadron) {
        ui.vertical(|ui| {
            let mut family = self.selected.state().family;
            ui.horizontal(|ui| {
                ui.label(physbox_common::tr!("Family"));
                egui::ComboBox::from_id_salt("baryon-family")
                    .selected_text(family.name())
                    .show_ui(ui, |ui| {
                        for value in Family::ALL {
                            ui.selectable_value(&mut family, value, value.name());
                        }
                    });
            });
            let members = || Baryon::all().filter(|baryon| baryon.state().family == family);
            if family != self.selected.state().family {
                self.selected = members().next().expect("baryon family");
            }
            ui.horizontal(|ui| {
                ui.label(physbox_common::tr!("State"));
                egui::ComboBox::from_id_salt("baryon-level")
                    .selected_text(physbox_common::i18n::translate(
                        &self.selected.state().level_name,
                    ))
                    .show_ui(ui, |ui| {
                        let mut previous = None;
                        for baryon in members() {
                            let state = baryon.state();
                            if previous == Some(state.level) {
                                continue;
                            }
                            previous = Some(state.level);
                            if ui
                                .selectable_label(
                                    state.level == self.selected.state().level,
                                    physbox_common::i18n::translate(&state.level_name),
                                )
                                .clicked()
                            {
                                self.selected = baryon;
                            }
                        }
                    });
            });
            let level = self.selected.state().level;
            ui.horizontal(|ui| {
                ui.label(physbox_common::tr!("Charge"));
                egui::ComboBox::from_id_salt("baryon-charge")
                    .selected_text(self.selected.name())
                    .show_ui(ui, |ui| {
                        for baryon in members().filter(|baryon| baryon.state().level == level) {
                            ui.selectable_value(&mut self.selected, baryon, baryon.name());
                        }
                    });
            });
            if ui.button(physbox_common::tr!("Prepare selected")).clicked() {
                sim.prepare(self.selected);
            }
        });
    }

    /// Reset channel indices when the current baryon changes.
    fn sync_baryon(&mut self, current: Baryon) {
        if self.current != current {
            self.current = current;
            self.decay_index = 0;
            self.formation_index = 0;
        }
    }

    /// Form a resonance from the current target; Information shows product energies.
    pub fn reactions(&mut self, ui: &mut egui::Ui, sim: &mut Hadron) {
        self.sync_baryon(sim.species());
        let channels = Formation::for_target(sim.species());
        if !channels.is_empty() {
            self.formation_controls(ui, sim, channels);
        }
    }

    /// Select a channel for immediate decay or cascade.
    pub fn decay_controls(&mut self, ui: &mut egui::Ui, sim: &mut Hadron) {
        let current = sim.species();
        self.sync_baryon(current);
        let modes = DecayMode::for_baryon(current);
        if !sim.shows_baryon() || current == Baryon::NEUTRON || modes.is_empty() {
            return;
        }
        ui.separator();
        section(ui, physbox_common::tr!("BARYON DECAY"));
        self.decay_index = self.decay_index.min(modes.len() - 1);
        egui::ComboBox::from_id_salt("baryon-decay-channel")
            .selected_text(modes[self.decay_index].label())
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for (index, mode) in modes.iter().enumerate() {
                    ui.selectable_value(&mut self.decay_index, index, mode.label());
                }
            });
        let mode = &modes[self.decay_index];
        small(ui, format!("PDG {}", mode.pdg));
        latex::label(
            ui,
            &mode.equation(),
            &mode.label(),
            17.0,
            crate::ui::decay_color(mode.force),
        );
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    sim.can_force_decay(mode),
                    egui::Button::new(physbox_common::tr!("Force decay")),
                )
                .on_hover_text(physbox_common::tr!(
                    "Perform the selected transition immediately"
                ))
                .on_disabled_hover_text(physbox_common::tr!("Wait for the beam to hit"))
                .clicked()
            {
                sim.force_decay_baryon(mode);
            }
            if ui
                .add_enabled(
                    !sim.reaction_busy() && !DecayMode::for_baryon(mode.daughter()).is_empty(),
                    egui::Button::new(physbox_common::tr!("Cascade")),
                )
                .on_hover_text(physbox_common::tr!(
                    "Use the first available channel for each subsequent baryon"
                ))
                .clicked()
            {
                sim.decay_baryon(mode, true);
            }
        });
    }

    /// Select a beam and display the state-formation energy.
    fn formation_controls(&mut self, ui: &mut egui::Ui, sim: &mut Hadron, channels: &[Formation]) {
        egui::CollapsingHeader::new(physbox_common::tr!("Resonance formation"))
            .id_salt("Resonance formation")
            .show(ui, |ui| {
                self.formation_index = self.formation_index.min(channels.len() - 1);
                egui::ComboBox::from_id_salt("baryon-formation-channel")
                    .selected_text(channels[self.formation_index].label())
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for (index, channel) in channels.iter().enumerate() {
                            ui.selectable_value(&mut self.formation_index, index, channel.label());
                        }
                    });
                let channel = channels[self.formation_index];
                latex::label(ui, &channel.equation(), &channel.label(), 17.0, GOLD);
                small(
                    ui,
                    physbox_common::tr_format!(
                        "Beam kinetic energy · {:.2} MeV",
                        channel.kinetic_mev()
                    ),
                );
                if ui
                    .add_enabled(
                        !sim.reaction_busy(),
                        egui::Button::new(physbox_common::tr!("Launch beam")),
                    )
                    .clicked()
                {
                    sim.launch_formation(channel);
                }
            });
    }
}

/// Display current baryon properties and data source.
pub fn properties(ui: &mut egui::Ui, baryon: Baryon) {
    let state = baryon.state();
    let spin_parity = if let Some(bound) = state.spin.strip_prefix(">=") {
        format!(r"J\ge {}\quad P={}", quantum_tex(bound), state.parity)
    } else if state.parity == "?" {
        format!(r"J={}\quad P=?", quantum_tex(state.spin))
    } else {
        format!(r"J^P=({})^{{{}}}", quantum_tex(state.spin), state.parity)
    };
    let iso = quantum_tex(state.family.isospin());
    let strange = state.family.strangeness();
    latex::label(
        ui,
        &format!(r"{spin_parity}\quad I={iso}\quad S={strange}"),
        &format!(
            "Jᴾ = {}{} · I = {} · S = {strange}",
            state.spin,
            state.parity,
            state.family.isospin()
        ),
        18.0,
        CYAN,
    );
    let width = state.width.map_or_else(String::new, |width| {
        physbox_common::tr_format!(" · Γ ≈ {width:.2} MeV")
    });
    small(
        ui,
        physbox_common::tr_format!("m ≈ {:.3} MeV/c²{width}", state.mass),
    );
    if let Some(life) = state.lifetime {
        small(
            ui,
            physbox_common::tr_format!("Mean lifetime · {life:.3e} s"),
        );
    }
    ui.hyperlink_to(
        format!("PDG {} · {}★", state.pdg, state.stars),
        format!("https://pdglive.lbl.gov/Particle.action?node={}", state.pdg),
    )
    .on_hover_text(physbox_common::tr!(
        "Properties and registered channels in PDG Live"
    ));
}

/// Format an integer or fractional quantum number.
fn quantum_tex(value: &str) -> String {
    value.split_once('/').map_or_else(
        || value.to_owned(),
        |(n, d)| format!(r"\tfrac{{{n}}}{{{d}}}"),
    )
}
