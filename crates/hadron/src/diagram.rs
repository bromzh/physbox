//! Interactive light-hadron diagrams in I₃/Y coordinates.

use super::{baryon_ui::BaryonControls, decay::ProductKind, model::Hadron};
use bevy_egui::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use physbox_common::{
    latex,
    ui::{CYAN, GOLD, MUTED, PANEL_FILL},
};

const OCTET: &[&str] = &[
    "n", "p", "Sigma+", "Xi0", "Xi-", "Sigma-", "Sigma0", "Lambda0",
];
const DECUPLET: &[&str] = &[
    "Delta(1232)-",
    "Delta(1232)++",
    "Omega-",
    "Delta(1232)0",
    "Delta(1232)+",
    "Sigma(1385)-",
    "Sigma(1385)0",
    "Sigma(1385)+",
    "Xi(1530)-",
    "Xi(1530)0",
];
const PSEUDOSCALARS: &[&str] = &[
    "K0", "K+", "pi+", "Kbar0", "K-", "pi-", "pi0", "eta", "eta^'",
];
const VECTORS: &[&str] = &[
    "K^*(892)0",
    "K^*(892)+",
    "rho+",
    "Kbar^*(892)0",
    "K^*(892)-",
    "rho-",
    "rho0",
    "omega",
    "phi",
];

/// Open selection in the scene and retain the chosen multiplet until closed.
#[derive(Default)]
pub struct Picker {
    group: usize,
}

impl Picker {
    /// Object panel: multiplets, resonance catalog and leptons; opacity follows
    /// the Catalog opacity preference.
    pub fn show(
        &mut self,
        ui: &egui::Ui,
        sim: &mut Hadron,
        catalog: &mut BaryonControls,
        transparency: f32,
    ) {
        physbox_common::workspace::menu_with_opacity(
            ui.ctx(),
            physbox_common::workspace::Menu::Object,
            1.0 - transparency / 100.0,
            |ui| {
                self.content(
                    ui,
                    ui.cursor().top()
                        + physbox_common::workspace::content_height(
                            ui.ctx(),
                            physbox_common::workspace::Menu::Object,
                        )
                        - 8.0,
                    sim,
                    catalog,
                );
            },
        );
    }

    /// Place selectors above the diagram in the work area.
    fn content(
        &mut self,
        ui: &mut egui::Ui,
        bottom: f32,
        sim: &mut Hadron,
        catalog: &mut BaryonControls,
    ) {
        let names = [
            physbox_common::tr!("Octet"),
            physbox_common::tr!("Decuplet"),
            physbox_common::tr!("Pseudoscalar mesons"),
            physbox_common::tr!("Vector mesons"),
            physbox_common::tr!("Resonances"),
            physbox_common::tr!("Leptons"),
        ];
        egui::ComboBox::from_id_salt("hadron-multiplet")
            .width(175.0)
            .selected_text(names[self.group])
            .show_ui(ui, |ui| {
                for (i, name) in names.into_iter().enumerate() {
                    ui.selectable_value(&mut self.group, i, name);
                }
            });
        if self.group == 5 {
            crate::ui::lepton_buttons(ui, sim);
            return;
        }
        let groups = [(OCTET, 6), (DECUPLET, 3), (PSEUDOSCALARS, 6), (VECTORS, 6)];
        if let Some(&(keys, corners)) = groups.get(self.group) {
            let active = sim
                .meson
                .map_or(ProductKind::Baryon(sim.species()), ProductKind::Meson);
            // The diagram grows with its panel, preserving wide-column proportions.
            let tallest = (ui.available_width() * 0.88).max(258.0);
            let height = (bottom - ui.cursor().top()).clamp(175.0, tallest);
            if let Some(particle) = ui
                .vertical_centered(|ui| diagram(ui, keys, corners, active, height))
                .inner
            {
                match particle {
                    ProductKind::Meson(meson) => sim.prepare_meson(meson),
                    other => sim.prepare(other.baryon().expect("diagram baryon")),
                }
            }
        } else {
            catalog.picker(ui, sim);
        }
    }
}

/// For light hadrons, Y = B + S and I₃ = Q − Y/2.
fn coordinates(particle: ProductKind) -> (f32, f32) {
    let y = f32::from(u8::from(particle.baryon().is_some())) + f32::from(particle.strangeness());
    (f32::from(particle.charge()) - 0.5 * y, y)
}

/// Show particle properties and its diagram position.
fn particle_tooltip(ui: &mut egui::Ui, particle: ProductKind) {
    let (i3, y) = coordinates(particle);
    ui.heading(particle.name());
    ui.label(physbox_common::tr_format!(
        "Mass · {:.3} MeV/c²",
        particle.mass()
    ));
    ui.label(physbox_common::tr_format!(
        "Charge Q = {:+}e · Strangeness S = {:+}",
        particle.charge(),
        particle.strangeness()
    ));
    ui.label(physbox_common::tr_format!(
        "Isospin I₃ = {i3} · Hypercharge Y = {y}"
    ));
    if let Some(baryon) = particle.baryon() {
        let state = baryon.state();
        let flavors: String = baryon
            .flavors()
            .into_iter()
            .map(|flavor| flavor.symbol())
            .collect();
        ui.label(physbox_common::tr_format!("Composition · {flavors}"));
        ui.label(physbox_common::tr_format!(
            "Spin J = {} · Parity P = {}",
            state.spin,
            state.parity
        ));
        if let Some(width) = state.width {
            ui.label(physbox_common::tr_format!("Width Γ ≈ {width:.2} MeV"));
        }
    } else if let ProductKind::Meson(meson) = particle {
        latex::label(
            ui,
            meson.valence().1,
            physbox_common::tr!("Quark and antiquark"),
            17.0,
            CYAN,
        );
    }
}

/// Draw the weight diagram; colocated states have separate buttons.
fn diagram(
    ui: &mut egui::Ui,
    keys: &[&str],
    corners: usize,
    active: ProductKind,
    height: f32,
) -> Option<ProductKind> {
    let particles: Vec<_> = keys
        .iter()
        .map(|key| ProductKind::from_key(key).expect("diagram key"))
        .collect();
    let is_active = |particle: ProductKind| {
        if let Some(baryon) = active.baryon() {
            particle.baryon() == Some(baryon)
        } else {
            particle == active
        }
    };
    let width = ui.available_width().min(700.0);
    // A narrow panel shrinks the diagram but never converts it to a list.
    let height = height.max(175.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    let step_x = (width - 68.0) / 3.0;
    let step_y = (height - 42.0) / 3.0;
    let center = rect.center() - Vec2::new(0.0, step_y * 0.5);
    let project = |(x, y): (f32, f32)| center + Vec2::new(x * step_x, -y * step_y);
    let painter = ui.painter_at(rect);
    let guide = Stroke::new(1.0, Color32::from_rgb(54, 75, 89));
    painter.line_segment(
        [
            Pos2::new(rect.left() + 10.0, center.y),
            Pos2::new(rect.right() - 22.0, center.y),
        ],
        guide,
    );
    painter.line_segment(
        [
            Pos2::new(center.x, rect.top() + 24.0),
            Pos2::new(center.x, rect.bottom() - 16.0),
        ],
        guide,
    );
    painter.text(
        Pos2::new(rect.right() - 10.0, center.y - 10.0),
        Align2::RIGHT_BOTTOM,
        "I₃",
        FontId::monospace(15.0),
        MUTED,
    );
    painter.text(
        Pos2::new(center.x + 9.0, rect.top() + 18.0),
        Align2::LEFT_TOP,
        "Y",
        FontId::monospace(15.0),
        MUTED,
    );
    let outline = Stroke::new(1.8, Color32::from_rgb(65, 122, 137));
    for i in 0..corners {
        painter.line_segment(
            [
                project(coordinates(particles[i])),
                project(coordinates(particles[(i + 1) % corners])),
            ],
            outline,
        );
    }
    let mut selection = None;
    for (index, &particle) in particles.iter().enumerate() {
        let coords = coordinates(particle);
        let anchor = project(coords);
        let shared = particles[..index]
            .iter()
            .filter(|&&item| coordinates(item) == coords)
            .count();
        let offset = [0.0, 1.0, -1.0][shared] * (0.5 * step_y).clamp(19.0, 23.0);
        let point = anchor + Vec2::new(0.0, offset);
        let button =
            Rect::from_center_size(point, Vec2::new((step_x - 8.0).clamp(42.0, 66.0), 19.0));
        if shared > 0 {
            painter.line_segment([anchor, point], guide);
        }
        let response = ui.interact(
            button,
            ui.id().with(("weight", index)),
            egui::Sense::click(),
        );
        let selected = is_active(particle);
        painter.rect_filled(
            button,
            5.0,
            if selected {
                Color32::from_rgb(28, 79, 84)
            } else {
                PANEL_FILL
            },
        );
        painter.rect_stroke(
            button,
            5.0,
            if selected || response.hovered() || response.has_focus() {
                Stroke::new(1.2, CYAN)
            } else {
                guide
            },
            egui::StrokeKind::Inside,
        );
        let color = if selected {
            GOLD
        } else {
            ui.visuals().text_color()
        };
        if matches!(particle, ProductKind::Proton | ProductKind::Neutron) {
            painter.text(
                point,
                Align2::CENTER_CENTER,
                particle.tex(),
                FontId::monospace(15.0),
                color,
            );
        } else if let Some(texture) = latex::texture(ui.ctx(), particle.tex(), 16.0) {
            let scale = (button.width() - 8.0).min(texture.size.x) / texture.size.x;
            painter.image(
                texture.id,
                Rect::from_center_size(point, scale * texture.size),
                Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                color,
            );
        } else {
            painter.text(
                point,
                Align2::CENTER_CENTER,
                particle.name(),
                FontId::proportional(13.0),
                color,
            );
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, particle.name())
        });
        if response
            .on_hover_ui(|ui| particle_tooltip(ui, particle))
            .clicked()
        {
            selection = Some(particle);
        }
    }
    selection
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baryon::Baryon;

    /// Verify all nodes, weights and scene switching.
    #[test]
    fn diagram_members_use_the_expected_weights() {
        let expected = [
            (OCTET, [2, 4, 2, 0]),
            (DECUPLET, [4, 3, 2, 1]),
            (PSEUDOSCALARS, [2, 5, 2, 0]),
            (VECTORS, [2, 5, 2, 0]),
        ];
        let mut sim = Hadron::default();
        for (keys, counts) in expected {
            let mut rows = [0; 4];
            for key in keys {
                let particle = ProductKind::from_key(key).unwrap();
                let (_, y) = coordinates(particle);
                rows[(1.0 - y) as usize] += 1;
                if let ProductKind::Meson(meson) = particle {
                    assert!(!crate::meson_decay::MesonMode::for_meson(meson).is_empty());
                    sim.prepare_meson(meson);
                    assert_eq!(sim.meson, Some(meson));
                    assert!(!sim.shows_baryon());
                    sim.reset();
                    assert_eq!(sim.meson, Some(meson));
                } else {
                    sim.prepare(particle.baryon().unwrap());
                    assert!(sim.shows_baryon());
                }
            }
            assert_eq!(rows, counts);
        }
        sim.prepare(Baryon::NEUTRON);
        assert!(sim.shows_baryon());
        assert!(sim.meson.is_none());
    }
    #[test]
    fn small_catalog_keeps_a_clickable_weight_diagram() {
        let ctx = egui::Context::default();
        let draw = |events| {
            let mut selected = None;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(290.0, 400.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    selected = diagram(ui, OCTET, 6, ProductKind::Proton, 70.0);
                },
            );
            out.textures_delta.clear();
            (out, selected)
        };
        let (out, _) = draw(vec![]);
        assert!(
            out.shapes
                .iter()
                .filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. }))
                .count()
                >= 8
        );
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "n" => {
                    Some(t.pos + 0.5 * t.galley.size())
                }
                _ => None,
            })
            .unwrap();
        draw(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ]);
        let (_, selected) = draw(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        assert_eq!(selected, Some(ProductKind::Neutron));
    }
}
