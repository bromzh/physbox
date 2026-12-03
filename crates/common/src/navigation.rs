//! Identical camera and metric-scale controls for all physical models.
use crate::{
    ui::{CYAN, GOLD, MUTED},
    viewport::View,
};
use bevy_math::DVec3;
use egui::{self, Vec2};
/// Camera actions; each visualization determines the physical fit span.
#[derive(Default)]
pub struct CameraAction {
    pub fit: bool,
}
/// Shared axial/diagonal views, fitting and orientation indicator.
pub fn camera(ui: &mut egui::Ui, yaw: &mut f32, pitch: &mut f32) -> CameraAction {
    camera_with(ui, yaw, pitch, |_| {})
}
/// Compact two-row camera beside the axis icon: X/Y/Z/3D and Fit,
/// then diagonals and tab-specific controls (`extra`, e.g. auto fit).
/// No separate Reset: use 3D and Fit.
pub fn camera_with(
    ui: &mut egui::Ui,
    yaw: &mut f32,
    pitch: &mut f32,
    extra: impl FnOnce(&mut egui::Ui),
) -> CameraAction {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    let iso = (-FRAC_PI_4, (1.0_f32 / 3.0_f32.sqrt()).asin());
    let mut action = CameraAction::default();
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(52.0), egui::Sense::hover());
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(3.0, 3.0);
            ui.horizontal(|ui| {
                for (name, a, b) in [
                    ("X", -FRAC_PI_2, 0.0),
                    ("Y", 0.0, 0.0),
                    ("Z", 0.0, FRAC_PI_2),
                    ("3D", iso.0, iso.1),
                ] {
                    if ui.small_button(name).clicked() {
                        *yaw = a;
                        *pitch = b;
                    }
                }
                action.fit = ui
                    .small_button(physbox_common::tr!("Fit"))
                    .on_hover_text(physbox_common::tr!("Fit the span to the object"))
                    .clicked();
            });
            ui.horizontal(|ui| {
                for (name, a, b) in [
                    ("XY 45°", -FRAC_PI_4, 0.0),
                    ("XZ 45°", -FRAC_PI_2, FRAC_PI_4),
                    ("YZ 45°", 0.0, FRAC_PI_4),
                ] {
                    if ui.small_button(name).clicked() {
                        *yaw = a;
                        *pitch = b;
                    }
                }
                extra(ui);
            });
        });
        let axes = View {
            origin: DVec3::ZERO,
            center: rect.center(),
            scale: 12.0,
            yaw: *yaw,
            pitch: *pitch,
            extent: 16.0,
        };
        let painter = ui.painter_at(rect);
        for (v, label, color) in [
            (DVec3::X, "x", egui::Color32::from_rgb(220, 124, 129)),
            (DVec3::Y, "y", CYAN),
            (DVec3::Z, "z", GOLD),
        ] {
            let end = axes.project(v * 1.6).0;
            painter.arrow(
                axes.center,
                end - axes.center,
                egui::Stroke::new(1.3, color),
            );
            painter.text(
                end,
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(11.0),
                color,
            );
        }
    });
    action
}
/// Compact physical label of the full span in meters.
pub fn length(m: f64) -> String {
    let (factor, unit) = if m < 1e-12 {
        (1e15, physbox_common::tr!("fm"))
    } else if m < 1e-9 {
        (1e12, physbox_common::tr!("pm"))
    } else if m < 1e-6 {
        (1e9, physbox_common::tr!("nm"))
    } else {
        (1e6, physbox_common::tr!("μm"))
    };
    format!("{:.2} {unit}", m * factor)
}
/// Bottom scale-bar height: one row plus margins.
pub const SCALE_HEIGHT: f32 = 36.0;
/// Identical single-row bottom scale bar, leaving all remaining space to the scene.
pub fn scale_panel(root: &mut egui::Ui, draw: impl FnOnce(&mut egui::Ui)) {
    egui::Panel::bottom("viewport-scale")
        .exact_size(SCALE_HEIGHT)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(crate::ui::SCENE_FILL)
                .inner_margin(egui::Margin::symmetric(8, 4)),
        )
        .show(root, draw);
}
/// Logarithmic span: overview at left, close-up at right. Model owns markers/limits.
pub fn scale(
    ui: &mut egui::Ui,
    value: &mut f64,
    min: f64,
    max: f64,
    ticks: &[(f64, &str)],
) -> bool {
    scale_with_display(ui, value, *value, min, max, ticks)
}
/// During smooth zoom, display actual span separately from the target slider position.
pub fn scale_with_display(
    ui: &mut egui::Ui,
    value: &mut f64,
    display: f64,
    min: f64,
    max: f64,
    ticks: &[(f64, &str)],
) -> bool {
    let before = *value;
    ui.horizontal(|ui| {
        ui.colored_label(CYAN, physbox_common::tr!("SCALE"));
        // Fixed-width span field keeps the track stationary when units change.
        ui.allocate_ui_with_layout(
            Vec2::new(150.0, ui.spacing().interact_size.y),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(150.0);
                ui.monospace(physbox_common::tr_format!(
                    "Span {}",
                    length(10.0_f64.powf(display))
                ));
            },
        );
        // The track shares the row: labels above the line, marker on it.
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), egui::Sense::hover());
        let left = rect.left() + 24.0;
        let width = (rect.width() - 48.0).max(1.0);
        let y = rect.bottom() - 7.0;
        let x = |log: f64| left + width * ((max - log) / (max - min)) as f32;
        let response = ui.interact(
            egui::Rect::from_min_size(egui::pos2(left, y - 7.0), Vec2::new(width, 14.0)),
            ui.id().with("scale-track"),
            egui::Sense::click_and_drag(),
        );
        if (response.clicked() || response.dragged())
            && let Some(p) = response.interact_pointer_pos()
        {
            *value = (max - f64::from((p.x - left) / width) * (max - min)).clamp(min, max);
        }
        let painter = ui.painter_at(rect);
        painter.line_segment(
            [egui::pos2(left, y), egui::pos2(left + width, y)],
            egui::Stroke::new(3.0, egui::Color32::from_rgb(34, 53, 70)),
        );
        for &(log, label) in ticks {
            let p = egui::pos2(x(log), y);
            painter.line_segment(
                [p - Vec2::Y * 4.0, p + Vec2::Y * 4.0],
                egui::Stroke::new(1.0, MUTED),
            );
            painter.text(
                p - Vec2::Y * 6.0,
                egui::Align2::CENTER_BOTTOM,
                label,
                egui::FontId::proportional(11.0),
                MUTED,
            );
            if ui
                .interact(
                    egui::Rect::from_center_size(p - Vec2::Y * 12.0, Vec2::new(65.0, 14.0)),
                    ui.id().with(label),
                    egui::Sense::click(),
                )
                .clicked()
            {
                *value = log;
            }
        }
        painter.circle_filled(egui::pos2(x(display), y), 4.0, CYAN);
        painter.circle_stroke(egui::pos2(x(display), y), 6.0, egui::Stroke::new(1.0, GOLD));
    });
    *value != before
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Label, span, ticks and marker fit in one row; the track is draggable.
    #[test]
    fn scale_fits_one_row_and_keeps_drag() {
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let (min, max) = (-15.2, -8.9);
        let mut value = max;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 300.0));
        let mut draw = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    scale_panel(ui, |ui| {
                        scale(ui, &mut value, min, max, &[(min, "Nucleus"), (max, "Atom")]);
                    });
                },
            );
            out.textures_delta.clear();
            out
        };
        draw(vec![]);
        let out = draw(vec![]);
        let band = screen.bottom() - SCALE_HEIGHT..=screen.bottom();
        let mut far = None;
        for s in &out.shapes {
            if let egui::Shape::Text(t) = &s.shape {
                let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                assert!(
                    band.contains(&rect.top()) && band.contains(&rect.bottom()),
                    "{:?} outside band {band:?}: {rect:?}",
                    t.galley.text()
                );
                if t.galley.text() == "Atom" {
                    far = Some(rect.center_bottom());
                }
            }
        }
        // Atom label sits above the track's left edge; drag from it to the right along the line.
        let start = far.unwrap() + Vec2::new(0.0, 7.0);
        let end = start + Vec2::new(200.0, 0.0);
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        draw(vec![egui::Event::PointerMoved(start), press(start, true)]);
        draw(vec![egui::Event::PointerMoved(end)]);
        draw(vec![press(end, false)]);
        assert!(value < max - 0.5, "dragging did not change span: {value}");
    }
    #[test]
    fn scale_tick_clicks_keep_each_models_physical_range() {
        for (min, max) in [(-15.2, -8.9), (-10.0, -9.0), (-15.0, -13.0)] {
            let ctx = egui::Context::default();
            let mut value = max;
            let mut draw = |events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(700.0, 150.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        scale(ui, &mut value, min, max, &[(min, "Near"), (max, "Far")]);
                    },
                );
                out.textures_delta.clear();
                out
            };
            let out = draw(vec![]);
            let pos = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Near" => {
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
            assert_eq!(value, min);
        }
    }
}
