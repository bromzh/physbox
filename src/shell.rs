//! Shared header and the content region filled by the active plugin.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use physbox_common::ui::{BodyRect, CYAN, ContentSet, MUTED, PANEL_FILL, Tab, root_ui, style};

/// Register the shared theme, tab switching and content region.
pub struct ShellPlugin {
    pub initial_tab: Tab,
}

impl Plugin for ShellPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.initial_tab)
            .init_resource::<BodyRect>()
            .init_resource::<physbox_common::workspace::MenuLayout>()
            .configure_sets(
                EguiPrimaryContextPass,
                (ContentSet::Header, ContentSet::Content).chain(),
            )
            .add_systems(EguiPrimaryContextPass, header.in_set(ContentSet::Header));
    }
}

/// Draw tabs in the header before the content.
fn header(
    mut contexts: EguiContexts,
    mut active: ResMut<Tab>,
    mut body: ResMut<BodyRect>,
    layout: Res<physbox_common::workspace::MenuLayout>,
    mut windows: Query<&mut Window>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    #[cfg(target_arch = "wasm32")]
    if let Some(document) = web_sys::window().and_then(|w| w.document()) {
        document.set_title(physbox_common::tr!("Physbox · Quantum Sandbox"));
        if let Some(html) = document.document_element() {
            let _ = html.set_attribute("lang", physbox_common::i18n::locale().code());
        }
    }
    for mut window in &mut windows {
        let title = physbox_common::tr!("Physbox · Quantum Sandbox");
        if window.title != title {
            window.title = title.into();
        }
    }
    style(ctx);
    physbox_common::workspace::attach(ctx, (*layout).clone());
    let mut root = root_ui(ctx, "physbox-header", ctx.viewport_rect());
    egui::Panel::top("header")
        .resizable(false)
        .frame(egui::Frame::new().fill(PANEL_FILL).inner_margin(12.0))
        .show(&mut root, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("PHYSBOX")
                        .size(22.0)
                        .strong()
                        .color(CYAN),
                );
                ui.add_space(16.0);
                ui.label(
                    egui::RichText::new(physbox_common::tr!("QUANTUM SANDBOX"))
                        .size(11.0)
                        .color(MUTED),
                );
                ui.add_space(16.0);
                for (tab, name) in [
                    (Tab::Multiscale, physbox_common::tr!("Atom")),
                    (Tab::Atom, physbox_common::tr!("Electron shells")),
                    (Tab::Hadron, physbox_common::tr!("Hadron")),
                ] {
                    if ui
                        .add(
                            egui::Button::new(name)
                                .selected(*active == tab)
                                .min_size(egui::vec2(68.0, 26.0)),
                        )
                        .clicked()
                    {
                        *active = tab;
                    }
                }
                ui.add_space(8.0);
                let current_locale = physbox_common::i18n::locale();
                for (language, label) in [
                    (physbox_common::i18n::Locale::English, "EN"),
                    (physbox_common::i18n::Locale::Russian, "RU"),
                ] {
                    if ui
                        .selectable_label(current_locale == language, label)
                        .on_hover_text(if label == "EN" {
                            "English"
                        } else {
                            physbox_common::tr!("Russian")
                        })
                        .clicked()
                    {
                        physbox_common::i18n::set_locale(language);
                        ctx.request_repaint();
                    }
                }
                if ui.available_width() > 230.0 {
                    let summary = match *active {
                        Tab::Atom => physbox_atom::summary(),
                        Tab::Hadron => physbox_common::tr!("Light hadrons / u, d, s").into(),
                        Tab::Multiscale => physbox_common::tr!("Atom → nucleus → quarks").into(),
                    };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(summary).monospace().color(MUTED));
                    });
                }
            });
        });
    body.set(root.available_rect_before_wrap());
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{capture, settings::Preferences};
    use bevy::diagnostic::DiagnosticsStore;
    use bevy_egui::{EguiContext, EguiUserTextures, PrimaryEguiContext};
    use physbox_atom::AtomPlugin;
    use physbox_hadron::HadronPlugin;

    /// Verify rendered mathematical textures in each tab, not just rasterizer calls.
    #[test]
    fn each_plugin_renders_its_latex_texture() {
        let mut app = App::new();
        app.init_resource::<DiagnosticsStore>()
            .init_resource::<EguiUserTextures>()
            .add_plugins((
                ShellPlugin {
                    initial_tab: Tab::Atom,
                },
                AtomPlugin::default(),
                HadronPlugin::default(),
                physbox_multiscale::MultiscalePlugin::default(),
            ));
        app.world()
            .resource::<physbox_common::workspace::MenuLayout>()
            .0
            .lock()
            .unwrap()
            .panels[16]
            .open = true;
        let ctx = app
            .world_mut()
            .spawn((EguiContext::default(), PrimaryEguiContext))
            .get_mut::<EguiContext>()
            .unwrap()
            .get_mut()
            .clone();
        let energy =
            physbox_multiscale::electrons::ground(Preferences::default().multiscale.nuclide.z)
                .energy;
        for (tab, tex, size) in [
            (Tab::Atom, r"|\psi|^2".to_owned(), 16.0_f32),
            (
                Tab::Hadron,
                r"J^P=(\tfrac{1}{2})^{+}\quad I=\tfrac{1}{2}\quad S=0".to_owned(),
                18.0,
            ),
            (
                Tab::Multiscale,
                format!(r"E_0\approx {energy:.3}\ \mathrm{{Ha}}"),
                13.0,
            ),
        ] {
            app.insert_resource(tab);
            for frame_index in 0..3 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1440.0, 1800.0),
                        )),
                        ..Default::default()
                    },
                    |_| app.world_mut().run_schedule(EguiPrimaryContextPass),
                );
                output.textures_delta.clear();
                if frame_index < 2 {
                    continue;
                }
                let handle = ctx
                    .data(|d| {
                        d.get_temp::<Option<egui::TextureHandle>>(egui::Id::new((
                            "latex",
                            tex.as_str(),
                            size.to_bits(),
                        )))
                    })
                    .flatten()
                    .unwrap_or_else(|| panic!("missing formula on {tab:?}: {tex}"));
                assert!(
                    output.shapes.iter().any(
                        |s| matches!(&s.shape,egui::Shape::Mesh(m) if m.texture_id==handle.id()) || matches!(&s.shape,egui::Shape::Rect(r) if r.brush.as_ref().is_some_and(|b|b.fill_texture_id==handle.id()))
                    ),
                    "formula not displayed on {tab:?}"
                );
                output.textures_delta.clear();
            }
        }
    }

    /// Send real egui input through the header and verify the rendered plugin switches.
    #[test]
    fn header_click_switches_rendered_plugin() {
        let preferences = Preferences::parse("tab=proton");
        let mut app = App::new();
        app.init_resource::<DiagnosticsStore>()
            .init_resource::<EguiUserTextures>()
            .add_plugins((
                ShellPlugin {
                    initial_tab: capture::initial_tab(preferences.tab, None),
                },
                AtomPlugin::default(),
                HadronPlugin::default(),
                physbox_multiscale::MultiscalePlugin::default(),
            ));
        app.world()
            .resource::<physbox_common::workspace::MenuLayout>()
            .0
            .lock()
            .unwrap()
            .panels[16]
            .open = true;
        assert_eq!(*app.world().resource::<Tab>(), Tab::Hadron);
        app.insert_resource(Tab::Atom);
        let mut entity = app
            .world_mut()
            .spawn((EguiContext::default(), PrimaryEguiContext));
        let ctx = entity.get_mut::<EguiContext>().unwrap().get_mut().clone();

        let mut frame = |events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1440.0, 1800.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |_| {
                app.world_mut().run_schedule(EguiPrimaryContextPass)
            });
            // The test uses layout and input; GPU textures are unnecessary.
            output.textures_delta.clear();
            output
        };
        let initial = frame(Vec::new());
        assert!(text_position(&initial, "OBSERVATION WINDOW").is_some());
        let proton = text_position(&initial, "Hadron").unwrap();
        frame(click_events(proton, true));
        frame(click_events(proton, false));
        frame(Vec::new());
        let switched = frame(Vec::new());
        assert!(text_position(&switched, "VALENCE QUARKS").is_some());
        assert!(text_position(&switched, "OBSERVATION WINDOW").is_none());
        let ready = frame(Vec::new());
        let long = text_position(&ready, "Long").unwrap();
        frame(click_events(long, true));
        let averaged = frame(click_events(long, false));
        let vertices = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Mesh(m) => Some(m.vertices.len()),
                    _ => None,
                })
                .sum::<usize>()
        };
        assert!(
            vertices(&averaged) != vertices(&switched),
            "exposure button must change the actual hadron mesh"
        );
        let medium = text_position(&averaged, "Medium").unwrap();
        frame(click_events(medium, true));
        frame(click_events(medium, false));

        let diagram = frame(Vec::new());
        assert!(text_position(&diagram, "Octet").is_some());
        assert!(text_position(&diagram, "Proton").is_some());
        let neutron = text_position(&diagram, "n").unwrap();
        frame(click_events(neutron, true));
        frame(click_events(neutron, false));
        // The floating window fits new neutron actions within one frame.
        frame(Vec::new());
        let neutron_scene = frame(Vec::new());
        assert!(text_position(&neutron_scene, "Octet").is_some());
        assert!(text_position(&neutron_scene, "Catalog opacity").is_some());
        assert!(text_position(&neutron_scene, "FREE NEUTRON DECAY").is_some());
        // Close the diagram with its Object panel close button; no separate button exists.
        let object =
            physbox_common::workspace::menu_rect(&ctx, physbox_common::workspace::Menu::Object);
        let close = neutron_scene
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "×" => {
                    Some(t.pos + t.galley.size() * 0.5).filter(|p| object.contains(*p))
                }
                _ => None,
            })
            .unwrap();
        frame(click_events(close, true));
        frame(click_events(close, false));
        assert!(text_position(&frame(Vec::new()), "Octet").is_none());
        // The neutron expanded the physical timeline; the taller bar moved the floating
        // Interactions window down, so find its button after layout settles.
        let settled = frame(Vec::new());
        let decay = text_position(&settled, "Show decay").unwrap();
        frame(click_events(decay, true));
        let decayed = frame(click_events(decay, false));
        assert!(text_position(&decayed, "Weak vertex").is_some());

        let weak = text_position(&decayed, "Weak collisions").unwrap();
        frame(click_events(weak, true));
        let mut opened = frame(click_events(weak, false));
        for _ in 0..15 {
            opened = frame(Vec::new());
        }
        let launch = text_position(&opened, "Launch particle").unwrap();
        frame(click_events(launch, true));
        let charged = frame(click_events(launch, false));
        assert!(text_position(&charged, "WEAK COLLISION").is_some());

        let neutral = text_position(&charged, "Z exchange").unwrap();
        frame(click_events(neutral, true));
        let neutral_selected = frame(click_events(neutral, false));
        let launch = text_position(&neutral_selected, "Launch particle").unwrap();
        frame(click_events(launch, true));
        let scattered = frame(click_events(launch, false));
        assert!(text_position(&scattered, "Center-of-mass threshold 0.000 MeV").is_some());
        assert!(text_position(&scattered, "WEAK COLLISION").is_some());

        let multi = text_position(&frame(Vec::new()), "Atom").unwrap();
        frame(click_events(multi, true));
        frame(click_events(multi, false));
        frame(Vec::new());
        let unified = frame(Vec::new());
        assert!(text_position(&unified, "UNIFIED ATOM").is_some());
        assert!(text_position(&unified, "SCALE").is_some());
        let lithium = text_position(&unified, "Li").unwrap();
        frame(click_events(lithium, true));
        let li = frame(click_events(lithium, false));
        assert!(text_position(&li, "2s · outer electron").is_some());
        // Composition may be below the sidebar scroll; the scene heading is always visible.
        assert!(li.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Text(t) if t.galley.text().starts_with("Li-7"))));

        let atom = text_position(&switched, "Electron shells").unwrap();
        frame(click_events(atom, true));
        let returned = frame(click_events(atom, false));
        assert!(text_position(&returned, "OBSERVATION WINDOW").is_some());
        assert!(text_position(&returned, "VALENCE QUARKS").is_none());
    }

    /// Each tab uses the same time bar; scene headings below it remain unobscured.
    #[test]
    fn time_controls_live_in_the_single_time_bar_at_1366x768() {
        let mut app = App::new();
        app.init_resource::<DiagnosticsStore>()
            .init_resource::<EguiUserTextures>()
            .add_plugins((
                ShellPlugin {
                    initial_tab: Tab::Hadron,
                },
                AtomPlugin::default(),
                HadronPlugin::default(),
                physbox_multiscale::MultiscalePlugin::default(),
            ));
        let mut entity = app
            .world_mut()
            .spawn((EguiContext::default(), PrimaryEguiContext));
        let ctx = entity.get_mut::<EguiContext>().unwrap().get_mut().clone();
        let mut frame = |events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1366.0, 768.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |_| {
                app.world_mut().run_schedule(EguiPrimaryContextPass)
            });
            output.textures_delta.clear();
            output
        };
        let temp = |id: &str| {
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new(id)))
                .unwrap()
        };
        let inside_bar = |output: &egui::FullOutput, label: &str| {
            let bar = temp("time-overlay-rect");
            let pos = text_position(output, label).unwrap_or_else(|| panic!("missing “{label}”"));
            assert!(bar.contains(pos), "“{label}” outside band {bar:?}");
        };
        let clear_of_bar = |output: &egui::FullOutput, label: &str| {
            let bar = temp("time-overlay-rect");
            let rect = text_rect(output, label).unwrap_or_else(|| panic!("missing “{label}”"));
            assert!(
                !rect.intersects(bar),
                "“{label}” {rect:?} underneath band {bar:?}"
            );
        };

        frame(Vec::new());
        let hadron = frame(Vec::new());
        for gone in ["TIME", "Reset model", "Auto: wait"] {
            assert!(text_position(&hadron, gone).is_none(), "“{gone}” remains");
        }
        inside_bar(&hadron, "Physical time");
        // No TIME band: the scene starts immediately below the header, level with the columns.
        let column =
            physbox_common::workspace::menu_rect(&ctx, physbox_common::workspace::Menu::Object);
        assert!((temp("workspace-viewport").top() - column.top()).abs() < 1.0);
        clear_of_bar(&hadron, "STRONG INTERACTION");

        // The neutron decays: physical time expands in the same band.
        let neutron = text_position(&hadron, "n").unwrap();
        frame(click_events(neutron, true));
        frame(click_events(neutron, false));
        frame(Vec::new());
        let decaying = frame(Vec::new());
        for label in ["Auto decay", "Pause on decay", "waiting", "Physical time"] {
            inside_bar(&decaying, label);
        }
        clear_of_bar(&decaying, "STRONG INTERACTION");
        clear_of_bar(&decaying, "Decay log · 0");

        let electrons = text_position(&decaying, "Electron shells").unwrap();
        frame(click_events(electrons, true));
        frame(click_events(electrons, false));
        frame(Vec::new());
        let atom = frame(Vec::new());
        inside_bar(&atom, "Auto decay clock");
        clear_of_bar(&atom, "OBSERVATION WINDOW");
        assert!(
            !atom.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Text(t) if t.galley.text().starts_with("1 s = "))),
            "clock conversion remained in Information"
        );
    }

    /// All three tabs share the bottom control hints and localized panel names.
    #[test]
    fn every_tab_shows_the_same_control_hints() {
        let mut app = App::new();
        app.init_resource::<DiagnosticsStore>()
            .init_resource::<EguiUserTextures>()
            .add_plugins((
                ShellPlugin {
                    initial_tab: Tab::Atom,
                },
                AtomPlugin::default(),
                HadronPlugin::default(),
                physbox_multiscale::MultiscalePlugin::default(),
            ));
        let ctx = app
            .world_mut()
            .spawn((EguiContext::default(), PrimaryEguiContext))
            .get_mut::<EguiContext>()
            .unwrap()
            .get_mut()
            .clone();
        for tab in [Tab::Atom, Tab::Hadron, Tab::Multiscale] {
            app.insert_resource(tab);
            let mut output = None;
            for _ in 0..2 {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1366.0, 768.0),
                        )),
                        ..Default::default()
                    },
                    |_| app.world_mut().run_schedule(EguiPrimaryContextPass),
                );
                out.textures_delta.clear();
                output = Some(out);
            }
            let output = output.unwrap();
            assert!(
                text_position(&output, physbox_common::workspace::CONTROL_HINTS).is_some(),
                "{tab:?}: missing shared hint bar"
            );
            assert!(text_position(&output, "Debug params").is_none(), "{tab:?}");
        }
    }

    /// Final cross-check against the stage-0 inventory: with panels open and expanded,
    /// visible controls of each tab occupy their new locations; help, popup lists and
    /// collapsed sections are checked against the inventory and source.
    #[test]
    fn inventory_elements_are_present_after_regrouping() {
        let mut app = App::new();
        app.init_resource::<DiagnosticsStore>()
            .init_resource::<EguiUserTextures>()
            .add_plugins((
                ShellPlugin {
                    initial_tab: Tab::Atom,
                },
                AtomPlugin::default(),
                HadronPlugin::default(),
                physbox_multiscale::MultiscalePlugin::default(),
            ));
        for state in &mut app
            .world()
            .resource::<physbox_common::workspace::MenuLayout>()
            .0
            .lock()
            .unwrap()
            .panels
        {
            state.open = true;
            state.collapsed = false;
        }
        let ctx = app
            .world_mut()
            .spawn((EguiContext::default(), PrimaryEguiContext))
            .get_mut::<EguiContext>()
            .unwrap()
            .get_mut()
            .clone();
        let expected: [(Tab, &[&str]); 3] = [
            (
                Tab::Multiscale,
                &[
                    "UNIFIED ATOM",
                    "H",
                    "Ar",
                    "Stable",
                    "Isotope catalog",
                    "All nucleons",
                    "ELECTRON SHELLS",
                    "Schrödinger",
                    "Pauli",
                    "Individual orbitals",
                    "INSIDE THE NUCLEUS",
                    "Virtual pions",
                    "Quarks and color flux",
                    "Other particle opacity",
                    "CLOUD",
                    "Size",
                    "Opacity",
                    "Shell",
                    "Pion shell",
                    "Nuclear shell",
                    "Current traces",
                    "Points",
                    "Automatic point budget",
                    "Exposure",
                    "Short",
                    "Medium",
                    "Long",
                    "ATOM",
                    "r_ch rms",
                    "Ground state",
                    "SCALE",
                    "Span",
                    "X",
                    "3D",
                    "Fit",
                    "XY 45°",
                    "Step 1/60",
                    "Restart",
                    "GLUON FIELD VISUAL MODEL",
                    "Show gluon trajectories",
                    "Junction width",
                    "Center attraction",
                    "Target attraction",
                    "Reset",
                    "Debug",
                ],
            ),
            (
                Tab::Atom,
                &[
                    "EM vacuum",
                    "Particles",
                    "STATE PREPARATION",
                    "Quantum numbers",
                    "Orbital shapes",
                    "Coherent preparation",
                    "Target n",
                    "Off resonance",
                    "Reach a state with photons",
                    "CLOUD",
                    "Current",
                    "Points",
                    "Size",
                    "Opacity",
                    "Coloring",
                    "Flow",
                    "Current traces",
                    "Arrows",
                    "Cutaway",
                    "FLOW:",
                    "EMISSION:",
                    "Auto decay clock",
                    "t = ",
                    "OBSERVATION WINDOW",
                    "Auto",
                    "XZ 45°",
                    "SCALE",
                ],
            ),
            (
                Tab::Hadron,
                &[
                    "Octet",
                    "Weak collisions",
                    "Resonance formation",
                    "Exchange",
                    "Pair",
                    "Fusion",
                    "Hadron brightness",
                    "Catalog opacity",
                    "Observation boundary",
                    "Size",
                    "Current traces",
                    "Exposure",
                    "VALENCE QUARKS",
                    "COLOR EXCHANGE",
                    "Composition and products",
                    "Decay log",
                    "Physical time",
                    "MODEL STATE",
                    "Mean distance",
                    "Junction width",
                    "PARTICLE",
                    "YZ 45°",
                    "SCALE",
                ],
            ),
        ];
        for (tab, labels) in expected {
            app.insert_resource(tab);
            let mut output = None;
            for _ in 0..3 {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1920.0, 2400.0),
                        )),
                        ..Default::default()
                    },
                    |_| app.world_mut().run_schedule(EguiPrimaryContextPass),
                );
                out.textures_delta.clear();
                output = Some(out);
            }
            let output = output.unwrap();
            let missing: Vec<_> = labels
                .iter()
                .filter(|label| {
                    !output.shapes.iter().any(|s| {
                        matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().starts_with(**label))
                    })
                })
                .collect();
            assert!(missing.is_empty(), "{tab:?}: missing {missing:?}");
        }
    }

    /// Bounds of a rendered text label.
    fn text_rect(output: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
            }
            _ => None,
        })
    }

    /// Find a rendered label's center independently of font or scale.
    fn text_position(output: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + 0.5 * text.galley.size())
            }
            _ => None,
        })
    }

    /// Send pointer position and one button phase into an egui frame.
    fn click_events(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }
}
