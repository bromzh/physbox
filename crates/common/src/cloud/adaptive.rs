//! One-second point-budget feedback independent of simulation time.

use egui::Ui;

/// Measure active-viewport FPS and reduce its point multiplier in steps.
/// Two bad windows filter isolated stalls; bounds match manual input.
#[derive(Default)]
pub struct AutoPoints {
    previous: Option<(f64, u64)>,
    multiplier: Option<f32>,
    elapsed: f64,
    frames: usize,
    low_windows: usize,
    pub fps: Option<f64>,
}

impl AutoPoints {
    /// Call once per active-tab frame. Time is UI time, not physics time.
    pub fn update(&mut self, enabled: bool, now: f64, frame: u64, points: &mut f32) {
        let previous = self.previous.replace((now, frame));
        let edited = self.multiplier.replace(*points) != Some(*points);
        let dt = previous.map_or(0.0, |(time, _)| now - time);
        let continuous = previous.is_some_and(|(_, last)| last.checked_add(1) == Some(frame));
        if !enabled || edited || !continuous || !(0.0..=0.5).contains(&dt) {
            self.elapsed = 0.0;
            self.frames = 0;
            self.low_windows = 0;
            self.fps = None;
            return;
        }
        if dt == 0.0 {
            return;
        }
        self.elapsed += dt;
        self.frames += 1;
        if self.elapsed < 1.0 {
            return;
        }
        let fps = self.frames as f64 / self.elapsed;
        self.fps = Some(fps);
        self.elapsed = 0.0;
        self.frames = 0;
        if fps < 60.0 {
            self.low_windows = (self.low_windows + 1).min(2);
            if self.low_windows >= 2 {
                // Target 75; limit each reduction to 10–25% to avoid collapsing density.
                *points = (*points * (fps / 75.0).clamp(0.75, 0.9) as f32).clamp(0.25, 4.0);
                self.multiplier = Some(*points);
            }
        } else {
            self.low_windows = 0;
        }
    }
}

/// Persistent switch beside the manual budget.
pub fn auto_points_controls(
    ui: &mut Ui,
    enabled: &mut bool,
    points: &mut f32,
    controller: &mut AutoPoints,
) {
    ui.checkbox(enabled, physbox_common::tr!("Automatic point budget · 60–75 FPS"))
        .on_hover_text(physbox_common::tr!("After two one-second samples below 60 FPS, reduce points in steps toward 75 FPS. Does not increase automatically. Manual input remains available."));
    if ui.ctx().current_pass_index() == 0 {
        controller.update(
            *enabled,
            ui.input(|i| i.time),
            ui.ctx().cumulative_frame_nr(),
            points,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkbox_toggles_without_overwriting_manual_points() {
        let ctx = egui::Context::default();
        let mut enabled = false;
        let mut points = 2.0;
        let mut controller = AutoPoints::default();
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    auto_points_controls(ui, &mut enabled, &mut points, &mut controller);
                },
            );
            output.textures_delta.clear();
            output
        };
        let output = frame(vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().contains("Automatic point budget") => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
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
        assert!(enabled);
        assert_eq!(points, 2.0);
    }

    /// Feed frame intervals at a specified rate, including the post-budget-change window.
    fn run(
        c: &mut AutoPoints,
        p: &mut f32,
        enabled: bool,
        fps: usize,
        seconds: usize,
        clock: &mut (f64, u64),
    ) {
        for _ in 0..fps * seconds {
            clock.0 += 1.0 / fps as f64;
            clock.1 += 1;
            c.update(enabled, clock.0, clock.1, p);
        }
    }

    #[test]
    fn sustained_low_fps_reduces_in_steps_and_stops_at_floor() {
        let (mut c, mut p, mut clock) = (AutoPoints::default(), 1.0, (0.0, 0));
        run(&mut c, &mut p, true, 40, 2, &mut clock);
        assert_eq!(p, 1.0);
        run(&mut c, &mut p, true, 40, 1, &mut clock);
        assert!((p - 0.75).abs() < 1e-6);
        run(&mut c, &mut p, true, 40, 20, &mut clock);
        assert_eq!(p, 0.25);
    }

    #[test]
    fn healthy_fps_and_disabled_controller_preserve_manual_budget() {
        let (mut c, mut p, mut clock) = (AutoPoints::default(), 2.0, (0.0, 0));
        run(&mut c, &mut p, true, 65, 8, &mut clock);
        assert_eq!(p, 2.0);
        run(&mut c, &mut p, true, 90, 4, &mut clock);
        assert_eq!(p, 2.0);
        run(&mut c, &mut p, false, 30, 8, &mut clock);
        assert_eq!(p, 2.0);
    }

    #[test]
    fn isolated_slow_window_manual_edit_and_tab_gap_reset_history() {
        let (mut c, mut p, mut clock) = (AutoPoints::default(), 1.0, (0.0, 0));
        run(&mut c, &mut p, true, 40, 1, &mut clock);
        run(&mut c, &mut p, true, 100, 3, &mut clock);
        assert_eq!(p, 1.0);
        run(&mut c, &mut p, true, 40, 1, &mut clock);
        p = 2.0;
        run(&mut c, &mut p, true, 40, 1, &mut clock);
        assert_eq!(p, 2.0);
        clock.1 += 10;
        clock.0 += 0.2;
        run(&mut c, &mut p, true, 40, 1, &mut clock);
        assert_eq!(p, 2.0);
        clock.0 += 5.0;
        run(&mut c, &mut p, true, 40, 1, &mut clock);
        assert_eq!(p, 2.0);
    }
}
