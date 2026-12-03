//! Metric scales and a smooth camera without switching coordinate systems.
use bevy::math::DVec3;
/// Bohr radius in meters (CODATA 2022).
pub const BOHR: f64 = 5.291_772_105_44e-11;
pub const FM: f64 = 1e-15;
pub const ATOM_LOG: f64 = -9.4;
pub const NUCLEUS_LOG: f64 = -13.65;
pub const HADRON_LOG: f64 = -14.65;
pub const MIN_LOG: f64 = -15.2;
pub const MAX_LOG: f64 = -8.9;

/// C1-continuous detail fade that does not move geometry.
pub fn smooth(from: f64, to: f64, value: f64) -> f64 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Span is the full vertical scene width in meters.
pub fn span(log: f64) -> f64 {
    10.0_f64.powf(log)
}
/// The center moves from the nucleus to the selected nucleon before quarks appear.
pub fn focus(log: f64, nucleon: DVec3) -> DVec3 {
    nucleon * smooth(-13.8, -14.65, log)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn physical_scale_and_focus_are_continuous() {
        assert!((BOHR / FM - 52917.7210544).abs() < 1e-6);
        let p = DVec3::new(1.2, -0.5, 0.4) * FM;
        assert_eq!(focus(ATOM_LOG, p), DVec3::ZERO);
        assert_eq!(focus(HADRON_LOG, p), p);
        for i in 1..1000 {
            let x = MAX_LOG + (MIN_LOG - MAX_LOG) * i as f64 / 1000.0;
            assert!(focus(x, p).distance(focus(x + 1e-7, p)) < FM * 1e-6);
        }
    }

    /// The screen segment in femtometers agrees with the stated full span.
    #[test]
    fn metric_projection_matches_the_scale_bar() {
        let view = physbox_common::viewport::View {
            origin: Default::default(),
            center: bevy_egui::egui::Pos2::ZERO,
            scale: 800.0 / 16.0,
            yaw: 0.0,
            pitch: 0.0,
            extent: 10.0 * FM,
        };
        let pixels = view.project(DVec3::X * FM).0.x;
        assert!((pixels - 80.0).abs() < 1e-5);
    }
}
