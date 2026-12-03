//! Perspective 3D cloud visualization in an egui mesh with camera controls.
//! Physics-core sampling determines density; this layer chooses only projection, color and indicators.

use super::{
    notation,
    physics::{CurrentModel, advect_stationary, evaluate_current, stationary_omega},
    simulation::{Coloring, Sandbox, TRACER_COUNT},
};
use bevy::math::DVec3;
use bevy_egui::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use physbox_common::{
    latex,
    ui::{CYAN, GOLD, MUTED},
    viewport::{View, orbit_input, text},
};
/// Slightly illuminate only interior faces facing the observer.
/// Test in 3D against the perspective center; near exterior faces remain transparent.
/// Draw fill before clouds/labels so points and UI are not dimmed.
fn cube_interior(painter: &egui::Painter, view: &View, corners: &[DVec3]) {
    let eye = view.eye();
    for (indices, outward) in [
        ([0, 4, 6, 2], -DVec3::X),
        ([1, 3, 7, 5], DVec3::X),
        ([0, 1, 5, 4], -DVec3::Y),
        ([2, 6, 7, 3], DVec3::Y),
        ([0, 2, 3, 1], -DVec3::Z),
        ([4, 5, 7, 6], DVec3::Z),
    ] {
        let center = indices.iter().map(|&i| corners[i]).sum::<DVec3>() / 4.0;
        if (eye - center).dot(outward) < 0.0 {
            let points = indices
                .into_iter()
                .map(|i| view.project(corners[i]).0)
                .collect();
            painter.add(egui::Shape::convex_polygon(
                points,
                Color32::from_rgba_unmultiplied(75, 110, 145, 10),
                Stroke::NONE,
            ));
        }
    }
}
/// Draw cube, cloud, flow, photon indicators, axes, log and FPS in the viewport.
/// Read the physical field for coloring/arrows without advancing physical clocks.
/// Handle mouse/view controls independently of state preparation.
pub fn draw(ui: &mut egui::Ui, sim: &mut Sandbox, fps: Option<f64>) {
    let (rect, response) = physbox_common::viewport::allocate(ui, egui::Sense::drag());
    let toolbar_rect =
        physbox_common::workspace::menu_rect(ui.ctx(), physbox_common::workspace::Menu::Camera);
    orbit_input(
        ui,
        &response,
        toolbar_rect,
        &mut sim.yaw,
        &mut sim.pitch,
        &mut sim.zoom,
        0.5..=5.0,
    );
    sim.update_auto_fit();
    let painter = ui.painter_at(rect);
    let extent = sim.extent();
    let view = View {
        origin: Default::default(),
        center: rect.center() + Vec2::new(0.0, -12.0),
        scale: rect.width().min(rect.height()) * 0.0175 * sim.zoom,
        yaw: sim.yaw,
        pitch: sim.pitch,
        extent: sim.camera_extent,
    };
    let corners: Vec<_> = (0..8)
        .map(|i| {
            DVec3::new(
                if i & 1 == 0 { -extent } else { extent },
                if i & 2 == 0 { -extent } else { extent },
                if i & 4 == 0 { -extent } else { extent },
            )
        })
        .collect();
    cube_interior(&painter, &view, &corners);
    let origin = egui::pos2(
        rect.left() + 26.0,
        physbox_common::workspace::heading_top(ui.ctx(), rect, 74.0),
    );
    let mut heading = text(
        &painter,
        origin,
        physbox_common::tr!("OBSERVATION WINDOW"),
        11.0,
        MUTED,
    );
    let active = sim.wave.active();
    let field = super::physics::Field::new(&active, sim.current, sim.spin);
    let title = if sim.atom() {
        sim.wave.label()
    } else if sim.electron {
        "e-".into()
    } else if sim.proton {
        "p+".into()
    } else {
        physbox_common::tr!("Vacuum").into()
    };
    let title_tex = if sim.atom() {
        sim.wave
            .real_form()
            .map(|(state, sine)| notation::real_orbital(state, sine))
            .or_else(|| sim.wave.pure_state().map(notation::state))
    } else if sim.electron {
        Some(r"e^{-}".into())
    } else if sim.proton {
        Some(r"p^{+}".into())
    } else {
        None
    };
    let title_origin = origin + Vec2::new(0.0, 18.0);
    let title_color = Color32::from_rgb(232, 240, 245);
    if let Some(formula) = title_tex.and_then(|tex| latex::texture(ui.ctx(), &tex, 43.0)) {
        let area = Rect::from_min_size(title_origin, formula.size);
        painter.image(
            formula.id,
            area,
            Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
            title_color,
        );
        heading = heading.union(area);
    } else {
        heading = heading.union(text(&painter, title_origin, &title, 40.0, title_color));
    }
    let detail = if sim.atom() {
        let populations = active
            .iter()
            .map(|(s, c)| format!("{}: {:.0}%", s.label(), c.norm_sqr() * 100.0))
            .collect::<Vec<_>>()
            .join("  /  ");
        physbox_common::tr_format!(
            "{populations}  ·  E={:.4} eV",
            sim.wave.energy() * super::physics::HARTREE_EV
        )
    } else if sim.proton || sim.electron {
        physbox_common::tr!("p=0 · uniform density").into()
    } else {
        physbox_common::tr!("Add a proton or electron").into()
    };
    heading = heading.union(text(
        &painter,
        origin + Vec2::new(0.0, 70.0),
        &detail,
        12.0,
        MUTED,
    ));
    // New floating windows avoid the observation-window heading.
    physbox_common::workspace::reserve(ui.ctx(), heading.expand(6.0));
    text(
        &painter,
        origin + Vec2::new(0.0, 91.0),
        if sim.vacuum {
            physbox_common::tr!("EM vacuum enabled")
        } else {
            physbox_common::tr!("EM vacuum disabled · induced transitions only")
        },
        11.0,
        if sim.vacuum { MUTED } else { GOLD },
    );
    if sim.atom() {
        let explanation = if sim.current == CurrentModel::Pauli {
            physbox_common::tr!(
                "Pauli current: the same |ψ|² distribution with an additional spin term; spin is fixed along Z."
            )
        } else if sim.wave.pure_state().is_some_and(|s| s.m != 0) {
            physbox_common::tr!(
                "Complex orbital: axially symmetric density. Textbook p_x / d_xy shapes are in Preparation."
            )
        } else if sim.zero_current() {
            physbox_common::tr!("Real stationary orbital: density nodes are visible, current j=0.")
        } else {
            physbox_common::tr!(
                "Coherent superposition: density and phase depend on the coefficients."
            )
        };
        text(
            &painter,
            origin + Vec2::new(0.0, 113.0),
            explanation,
            11.0,
            MUTED,
        );
    }
    for i in 0..8 {
        for bit in [1, 2, 4] {
            let j = i ^ bit;
            if i < j {
                painter.line_segment(
                    [view.project(corners[i]).0, view.project(corners[j]).0],
                    Stroke::new(0.8, Color32::from_rgb(35, 56, 73)),
                );
            }
        }
    }
    for k in -4..=4 {
        let x = f64::from(k) * extent / 4.0;
        for swap in [false, true] {
            let a = if swap {
                DVec3::new(-extent, x, -extent)
            } else {
                DVec3::new(x, -extent, -extent)
            };
            let b = if swap {
                DVec3::new(extent, x, -extent)
            } else {
                DVec3::new(x, extent, -extent)
            };
            painter.line_segment(
                [view.project(a).0, view.project(b).0],
                Stroke::new(0.5, Color32::from_rgb(15, 27, 39)),
            );
        }
    }
    let phase_reference = if let Some(s) = sim.wave.pure_state() {
        sim.wave.c[s.index()].arg()
    } else {
        active[0].1.arg()
    };
    let mut projected = Vec::with_capacity(sim.points.len());
    for p in &sim.points {
        if p.abs().max_element() > extent || (sim.cutaway && p.y > 0.0) {
            continue;
        }
        let (screen, depth) = view.project(*p);
        if !rect.contains(screen) {
            continue;
        }
        let color = if sim.atom() {
            match sim.coloring {
                Coloring::Phase => phase_color((field.value(*p).arg() - phase_reference) as f32),
                Coloring::Density => CYAN,
                Coloring::Current => {
                    let (_, j) = field.evaluate(*p);
                    let az = -p.y * j.x + p.x * j.y;
                    if j.length_squared() < 1e-24 {
                        Color32::from_rgb(190, 207, 223)
                    } else if az > 1e-20 {
                        GOLD
                    } else if az < -1e-20 {
                        Color32::from_rgb(139, 128, 249)
                    } else {
                        CYAN
                    }
                }
            }
        } else if sim.proton {
            GOLD
        } else {
            CYAN
        };
        let alpha = (sim.opacity * 255.0 * (if sim.atom() { 1.0 } else { 0.45 })).round() as u8;
        let color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
        let radius = sim.point_size * (90.0 / (90.0 + depth));
        projected.push((screen, depth, radius, color));
    }
    projected.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
    let visible = projected.len();
    physbox_common::cloud::paint_points(
        &painter,
        rect,
        projected.into_iter().map(|(p, _, r, c)| (p, r, c)),
    );
    // Sparse, phase-coloured short arcs. Straight chords through the interior
    // of a torus falsely filled its hole in the old overlay.
    if sim.atom() && sim.flow && sim.trails {
        let stride = sim.points.len().div_ceil(TRACER_COUNT).max(1);
        for (i, p) in sim.points.iter().step_by(stride).enumerate() {
            let mut previous = *p;
            for (age, frame) in sim.history.iter().enumerate() {
                let Some(&old) = frame.points.get(i) else {
                    break;
                };
                if old.abs().max_element() > extent
                    || previous.abs().max_element() > extent
                    || (sim.cutaway && (old.y > 0.0 || previous.y > 0.0))
                {
                    break;
                }
                let (psi, _) = evaluate_current(&active, previous, sim.current, sim.spin);
                let base = phase_color((psi.arg() - phase_reference) as f32);
                let alpha = (sim.opacity * 125.0 * (1.0 - age as f32 / 5.0)) as u8;
                let color = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha);
                if let Some(state) = sim.wave.pure_state() {
                    let angle =
                        (stationary_omega(previous, state, sim.current, sim.spin) * frame.dt).abs();
                    if angle > 1e-6 && angle < 0.5 {
                        let segments = (angle / 0.06).ceil().max(1.0) as usize;
                        let mut start = view.project(previous).0;
                        for segment in 1..=segments {
                            let point = advect_stationary(
                                previous,
                                state,
                                -frame.dt * segment as f64 / segments as f64,
                                sim.current,
                                sim.spin,
                            );
                            if sim.cutaway && point.y > 0.0 {
                                break;
                            }
                            let end = view.project(point).0;
                            painter.line_segment([start, end], Stroke::new(0.65, color));
                            start = end;
                        }
                    }
                } else if (old - previous).length() < extent * 0.015 {
                    painter.line_segment(
                        [view.project(previous).0, view.project(old).0],
                        Stroke::new(0.65, color),
                    );
                }
                previous = old;
            }
        }
    }
    if sim.atom() {
        for i in 0..36 {
            let a = f64::from(i) * 2.399963;
            let r = 0.11 * (f64::from(i) / 36.0).sqrt();
            let pos = view.project(DVec3::new(r * a.cos(), r * a.sin(), 0.0)).0;
            painter.rect_filled(Rect::from_center_size(pos, Vec2::splat(1.6)), 0.0, GOLD);
        }
        if sim.arrows {
            let stride = (sim.points.len() / 140).max(1);
            for p in sim.points.iter().step_by(stride) {
                if p.abs().max_element() > extent || (sim.cutaway && p.y > 0.0) {
                    continue;
                }
                let (psi, j) = if sim.coloring == Coloring::Current {
                    field.evaluate(*p)
                } else {
                    (field.value(*p), DVec3::ZERO)
                };
                if psi.norm_sqr() < 1e-16 || j.length_squared() < 1e-24 {
                    continue;
                }
                let start = view.project(*p).0;
                let end = view.project(*p + j.normalize() * extent * 0.04).0;
                painter.arrow(
                    start,
                    end - start,
                    Stroke::new(0.8, Color32::from_rgba_unmultiplied(130, 226, 225, 100)),
                );
            }
        }
    }
    for photon in &sim.photons {
        let distance = if photon.incoming {
            extent * (1.0 - photon.age / 0.65)
        } else {
            photon.age / 1.3 * extent * 1.5
        };
        for i in 0..25 {
            let d = f64::from(i) * extent * 0.005;
            let p = photon.direction * (distance + if photon.incoming { d } else { -d });
            let pos = view.project(p).0;
            let alpha = ((1.0 - f64::from(i) / 25.0) * 240.0) as u8;
            painter.rect_filled(
                Rect::from_center_size(pos, Vec2::splat(2.5)),
                0.0,
                Color32::from_rgba_unmultiplied(255, 218, 124, alpha),
            );
        }
    }
    let legend_y = rect.bottom() - 180.0;
    let legend = match sim.coloring {
        Coloring::Phase => {
            physbox_common::tr!("PHASE ψ · 0: cyan · π: orange · ±π/2: purple / green")
        }
        Coloring::Density => {
            physbox_common::tr!("DENSITY |ψ|² · more points mean higher probability")
        }
        Coloring::Current => {
            physbox_common::tr!("CURRENT j · +φ: orange · -φ: purple · zero: white · other: cyan")
        }
    };
    text(
        &painter,
        egui::pos2(rect.left() + 26.0, legend_y),
        legend,
        11.0,
        MUTED,
    );
    text(
        &painter,
        egui::pos2(rect.left() + 26.0, legend_y + 20.0),
        &physbox_common::tr_format!(
            "{visible} / {} points · window ±{extent:.0} a₀ · emitted: {} (induced: {})",
            sim.points.len(),
            sim.emitted,
            sim.stimulated
        ),
        11.0,
        MUTED,
    );
    // FLOW and EMISSION statuses appear only in Information.
    let log_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 18.0, rect.bottom() - 80.0),
        rect.max - Vec2::new(18.0, 12.0),
    );
    painter.rect_filled(log_rect, 6.0, Color32::from_rgb(12, 20, 30));
    for (i, event) in sim.log.iter().take(3).enumerate() {
        text(
            &painter,
            log_rect.min + Vec2::new(12.0, 8.0 + i as f32 * 18.0),
            &physbox_common::i18n::message_in(physbox_common::i18n::locale(), event),
            11.0,
            if i == 0 { CYAN } else { MUTED },
        );
    }
    if !sim.proton && !sim.electron {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            physbox_common::tr!("Add the first particle\nProton or electron: Object → Particles"),
            egui::FontId::proportional(17.0),
            MUTED,
        );
    }
    painter.text(
        egui::pos2(rect.right() - 18.0, rect.bottom() - 96.0),
        egui::Align2::RIGHT_BOTTOM,
        fps.map_or_else(|| "FPS: -".into(), |value| format!("FPS: {value:.0}")),
        egui::FontId::monospace(11.0),
        MUTED,
    );
    camera_toolbar(ui, sim, rect);
}
/// Map phase in radians to a cyclic palette; point count, not this color, encodes density.
fn phase_color(phase: f32) -> Color32 {
    let t = phase.rem_euclid(std::f32::consts::TAU) / std::f32::consts::FRAC_PI_2;
    let colors = [
        [88.0, 220.0, 223.0],
        [158.0, 124.0, 248.0],
        [255.0, 172.0, 92.0],
        [138.0, 224.0, 135.0],
        [88.0, 220.0, 223.0],
    ];
    let i = (t.floor() as usize).min(3);
    let f = t.fract();
    let c: [u8; 3] =
        std::array::from_fn(|k| (colors[i][k] * (1.0 - f) + colors[i + 1][k] * f) as u8);
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Camera block in the scene corner: views, fitting and auto fit.
fn camera_toolbar(ui: &mut egui::Ui, sim: &mut Sandbox, scene: Rect) {
    physbox_common::workspace::camera_block(ui.ctx(), scene, |ui| {
        let Sandbox {
            yaw,
            pitch,
            auto_fit,
            ..
        } = &mut *sim;
        let action = physbox_common::navigation::camera_with(ui, yaw, pitch, |ui| {
            ui.toggle_value(auto_fit, physbox_common::tr!("Auto"))
                .on_hover_text(physbox_common::tr!("Auto fit when preparing a new state"));
        });
        if action.fit {
            sim.fit_view();
        }
    });
}
#[cfg(test)]
mod camera_tests {
    use super::*;
    use crate::simulation::CameraView;
    /// Verify every preset view direction projects to center while scale is preserved.
    #[test]
    fn axis_and_diagonal_views_look_along_the_named_direction() {
        let mut sim = Sandbox {
            zoom: 2.3,
            camera_extent: 36.0,
            ..Default::default()
        };
        for (preset, direction) in [
            (CameraView::X, DVec3::X),
            (CameraView::Y, DVec3::Y),
            (CameraView::Z, DVec3::Z),
            (CameraView::Xy, DVec3::X + DVec3::Y),
            (CameraView::Xz, DVec3::X + DVec3::Z),
            (CameraView::Yz, DVec3::Y + DVec3::Z),
            (CameraView::Isometric, DVec3::ONE),
        ] {
            sim.set_view(preset);
            let view = View {
                origin: Default::default(),
                center: Pos2::new(100.0, 100.0),
                scale: 10.0,
                yaw: sim.yaw,
                pitch: sim.pitch,
                extent: sim.camera_extent,
            };
            assert!(view.project(direction * 3.0).0.distance(view.center) < 1e-4);
            assert_eq!(sim.zoom, 2.3);
            assert_eq!(sim.camera_extent, 36.0);
        }
    }
}
