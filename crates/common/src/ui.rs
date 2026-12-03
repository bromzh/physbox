//! Shell/plugin contract, theme and controls.

use bevy_ecs::prelude::{Resource, SystemSet};

pub const CYAN: egui::Color32 = egui::Color32::from_rgb(104, 222, 222);
pub const MUTED: egui::Color32 = egui::Color32::from_rgb(125, 145, 162);
pub const GOLD: egui::Color32 = egui::Color32::from_rgb(255, 184, 96);
pub const PANEL_FILL: egui::Color32 = egui::Color32::from_rgb(13, 19, 28);
pub const SCENE_FILL: egui::Color32 = egui::Color32::from_rgb(6, 11, 18);

/// The selected tab determines which systems update and render.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Atom,
    Hadron,
    Multiscale,
}

/// System ordering within one egui pass.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContentSet {
    Header,
    Content,
}

/// Window remainder after placing the header.
#[derive(Resource, Default)]
pub struct BodyRect(Option<egui::Rect>);

impl BodyRect {
    /// Update work-area bounds after header placement.
    pub fn set(&mut self, rect: egui::Rect) {
        self.0 = Some(rect);
    }

    /// Create a plugin root UI with an independent identifier namespace.
    pub fn ui(&self, ctx: &egui::Context, id: &'static str) -> Option<egui::Ui> {
        Some(root_ui(ctx, id, self.0?))
    }
}

/// Create a root constrained to its assigned window region.
pub fn root_ui(ctx: &egui::Context, id: &'static str, rect: egui::Rect) -> egui::Ui {
    egui::Ui::new(
        ctx.clone(),
        id.into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(rect),
    )
}

/// Configure identical colors, sizes and spacing for all tabs.
pub fn style(ctx: &egui::Context) {
    if ctx.data_mut(|data| {
        data.get_temp::<bool>("physbox-styled".into())
            .unwrap_or(false)
    }) {
        return;
    }
    // Fallback only for missing glyphs: keep the main UI font.
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "physbox-math".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/NotoSansMath-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "physbox-text".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/NotoSans-Regular.ttf"
        ))),
    );
    for family in fonts.families.values_mut() {
        family.push("physbox-text".into());
        family.push("physbox-math".into());
    }
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = PANEL_FILL;
    style.visuals.override_text_color = Some(egui::Color32::from_rgb(217, 227, 235));
    style.visuals.selection.bg_fill = egui::Color32::from_rgb(24, 82, 86);
    style.visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(24, 34, 47);
    style.spacing.item_spacing = egui::vec2(7.0, 6.0);
    style.spacing.button_padding = egui::vec2(8.0, 5.0);
    style.spacing.slider_width = 110.0;
    ctx.set_style_of(egui::Theme::Dark, style);
    ctx.data_mut(|data| data.insert_temp("physbox-styled".into(), true));
}

/// Control-group heading.
pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(title).size(11.0).strong().color(MUTED));
}

/// One label-column width per panel keeps setting labels aligned.
pub const LABEL_WIDTH: f32 = 116.0;
/// Reserve slider-value space so panel sliders end on one line.
const VALUE_WIDTH: f32 = 52.0;

/// Current panel label-column width, at most 45% of the row.
pub fn label_width(ui: &egui::Ui) -> f32 {
    LABEL_WIDTH.min(ui.available_width() * 0.45)
}

/// Setting row: fixed shared-width label column on the left, control on the right.
/// Truncate long labels and show full text on hover.
pub fn row<R>(
    ui: &mut egui::Ui,
    label: &str,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    ui.horizontal(|ui| {
        let width = label_width(ui);
        ui.allocate_ui_with_layout(
            egui::vec2(width, ui.spacing().interact_size.y),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(width);
                ui.add(egui::Label::new(label).truncate());
            },
        );
        add(ui)
    })
}

/// Setting slider: label left, slider in remaining width, value right.
pub fn slider_row(ui: &mut egui::Ui, label: &str, slider: egui::Slider<'_>) -> egui::Response {
    row(ui, label, |ui| {
        let spacing = ui.spacing().item_spacing.x;
        ui.spacing_mut().slider_width = (ui.available_width() - VALUE_WIDTH - spacing).max(40.0);
        ui.add(slider)
    })
    .inner
}

/// Wrapping explanatory text in a side panel.
pub fn small(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(egui::RichText::new(text.into()).size(11.0).color(MUTED)).wrap());
}

/// Fire once per frame and leave Space to the widget owning keyboard focus.
pub fn pause_pressed(ctx: &egui::Context) -> bool {
    ctx.current_pass_index() == 0
        && ctx.input(|input| input.key_pressed(egui::Key::Space))
        && !ctx.egui_wants_keyboard_input()
}

#[cfg(test)]
mod row_tests {
    /// Labels of different lengths share a column; sliders start and end
    /// on the same lines with values on the right.
    #[test]
    fn slider_rows_align_labels_tracks_and_values() {
        let ctx = egui::Context::default();
        super::style(&ctx);
        let mut values = [0.8_f32, 0.58, 12.0, 0.28];
        let mut rects = Vec::new();
        for _ in 0..2 {
            rects.clear();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(292.0, 400.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    for (label, value) in
                        ["Size", "Opacity", "Catalog opacity", "Target attraction"]
                            .into_iter()
                            .zip(values.iter_mut())
                    {
                        rects.push(
                            super::slider_row(ui, label, egui::Slider::new(value, 0.0..=100.0))
                                .rect,
                        );
                    }
                },
            );
            out.textures_delta.clear();
        }
        let left = rects[0].left();
        for rect in &rects {
            assert!((rect.left() - left).abs() < 0.5, "{rects:?}");
            assert!(
                rect.right() <= 292.0 + 0.5,
                "{rect:?} is wider than the panel"
            );
            assert!((rect.right() - rects[0].right()).abs() < 12.0, "{rects:?}");
        }
        assert!(
            left >= super::LABEL_WIDTH,
            "label column on the left: {left}"
        );
    }
}

#[cfg(test)]
mod font_tests {
    #[test]
    fn math_symbols_exist_in_both_ui_font_families() {
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| super::style(ui.ctx()));
            out.textures_delta.clear();
        }
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            let id = egui::FontId::new(14.0, family);
            ctx.fonts_mut(|f| {
                let missing = f
                    .layout_no_wrap("\u{10ffff}".into(), id.clone(), egui::Color32::WHITE)
                    .rows[0]
                    .glyphs[0]
                    .uv_rect;
                for c in "ℏħψρσπνμηΛΣΞΩ±−×√∞→↔⁰¹²³⁺⁻₀₁₂ₓᵧ½⅓⅔ūd̄q̄ℓ".chars()
                {
                    let glyph = f
                        .layout_no_wrap(c.to_string(), id.clone(), egui::Color32::WHITE)
                        .rows[0]
                        .glyphs[0]
                        .uv_rect;
                    assert_ne!(glyph, missing, "missing glyph {c} U+{:04X}", c as u32);
                }
            });
        }
    }
}
