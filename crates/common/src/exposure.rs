//! Observation parameter shared by standalone hadrons and nucleons inside nuclei.
/// Illustrative exposure: 0 resolves quarks; 0.5 shows the sea; 1 shows averaged density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exposure(pub f32);
impl Default for Exposure {
    fn default() -> Self {
        Self(0.5)
    }
}
impl Exposure {
    /// Filling grows across the entire range without a separate late threshold.
    pub fn cloud_fraction(self) -> f32 {
        smooth(self.0)
    }
    /// Shared resolved-detail visibility: 87.5% at midpoint, followed by stronger fading.
    pub fn resolved(self) -> f32 {
        1.0 - smooth(self.0).powi(3)
    }
    /// Visual packet/string width; does not change coordinates or physical model.
    pub fn resolved_width(self) -> f64 {
        0.65 + 0.35 * f64::from(self.resolved())
    }
    /// Strings and moving gluons fade consistently with valence quarks.
    pub fn jets(self) -> f32 {
        self.resolved()
    }
    pub fn weights(self) -> [f32; 3] {
        let g = self.cloud_fraction();
        let long = g * g;
        let sea = smooth(self.0 / 0.35) * (1.0 - long);
        let valence = self.resolved();
        [valence, sea, long]
    }
}
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
/// Population boundary 128 samples wide: new points do not appear as one batch.
pub fn population_weight(fraction: f32, index: usize, count: usize) -> f32 {
    smooth((fraction * (count + 128) as f32 - index as f32) / 128.0)
}
/// Slider and labels styled identically in both tabs.
/// Exposure is one group: slider in the settings row, presets directly below,
/// aligned to its right edge; highlight the selected preset.
pub fn exposure_control(ui: &mut egui::Ui, value: &mut Exposure) {
    crate::ui::row(ui, physbox_common::tr!("Exposure"), |ui| {
        ui.spacing_mut().slider_width = ui.available_width().max(40.0);
        ui.add(egui::Slider::new(&mut value.0, 0.0..=1.0).show_value(false))
    })
    .inner
    .on_hover_text(physbox_common::tr!("Short: quarks and gluon strings; medium: quarks, strings and virtual-pair cloud; long: dense cloud only. Illustrative visual exposure."));
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (name, v) in [
                (physbox_common::tr!("Long"), 1.0),
                (physbox_common::tr!("Medium"), 0.5),
                (physbox_common::tr!("Short"), 0.0),
            ] {
                if ui
                    .add(
                        egui::Button::new(name)
                            .small()
                            .selected((value.0 - v).abs() < 1e-3),
                    )
                    .clicked()
                {
                    value.0 = v;
                }
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strings_remain_visible_in_medium_exposure_and_fade_smoothly() {
        assert_eq!(Exposure(0.0).jets(), 1.0);
        assert_eq!(Exposure(0.5).jets(), 0.875);
        assert_eq!(Exposure(1.0).jets(), 0.0);
        assert!(Exposure(0.5).weights()[1] > 0.7);
        for i in 0..1000 {
            let x = i as f32 / 1000.0;
            assert!((Exposure(x + 0.001).jets() - Exposure(x).jets()).abs() < 0.004);
        }
    }
    #[test]
    fn cloud_fills_early_while_resolved_details_fade_together_after_midpoint() {
        assert_eq!(Exposure(0.5).cloud_fraction(), 0.5);
        assert!(Exposure(0.25).cloud_fraction() > 0.15);
        assert_eq!(Exposure(0.5).weights()[0], 0.875);
        assert!(Exposure(0.8).weights()[0] < 0.3);
        assert!(Exposure(0.9).weights()[0] < 0.1);
        assert!(Exposure(0.5).resolved_width() > 0.95);
        assert_eq!(Exposure(0.0).weights(), [1.0, 0.0, 0.0]);
        assert_eq!(Exposure(1.0).weights(), [0.0, 0.0, 1.0]);
        let mut previous = Exposure(0.0).weights()[0];
        for i in 0..=1000 {
            let e = Exposure(i as f32 / 1000.0);
            let weights = e.weights();
            assert!(weights[0] <= previous + 1e-6);
            previous = weights[0];
            assert_eq!(weights[0], e.jets());
            assert!(
                weights
                    .iter()
                    .all(|w| w.is_finite() && *w >= 0.0 && *w <= 1.0)
            );
            assert!((e.cloud_fraction() - Exposure(e.0 + 0.001).cloud_fraction()).abs() < 0.002);
        }
        assert_eq!(population_weight(0.0, 0, 16384), 0.0);
        assert_eq!(population_weight(1.0, 16383, 16384), 1.0);
    }
}
