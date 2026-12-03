//! egui mathematical labels. RaTeX formulas are rasterized on first display.
use egui::{Color32, load::SizedTexture};
use ratex_layout::{LayoutOptions, layout, to_display_list};
use ratex_render::{RenderOptions, render_to_png};
use ratex_types::{color::Color, math_style::MathStyle};

const PIXELS_PER_POINT: f32 = 3.0;

/// Convert mathematical card values into TeX without parsing ordinary prose.
pub fn formula(value: &str) -> Option<String> {
    // Do not mistake translated English prose containing a fraction for a formula.
    if !value.contains('\\')
        && value
            .split(|c: char| !c.is_ascii_alphabetic())
            .any(|word| word.len() > 2 && !word.chars().all(|c| "udscbtq".contains(c)))
    {
        return None;
    }
    if value
        .chars()
        .any(|c| ('\u{0410}'..='\u{044f}').contains(&c) || c == '\u{0451}' || c == '\u{0401}')
    {
        return None;
    }
    let math = value.contains(['\\', 'ℏ', 'ħ', '½', '⅓', '⅔', '√', 'ū', '\u{0304}'])
        || (value.len() > 1 && value.chars().all(|c| "udscbtq ".contains(c)));
    if !math {
        return None;
    }
    let mut tex = value.to_owned();
    for (from, to) in [
        ("ℏ", r"\hbar"),
        ("ħ", r"\hbar"),
        ("½", r"\frac{1}{2}"),
        ("⅓", r"\frac{1}{3}"),
        ("⅔", r"\frac{2}{3}"),
        ("ū", r"\bar{u}"),
        ("d̄", r"\bar{d}"),
        ("s̄", r"\bar{s}"),
        ("q̄", r"\bar{q}"),
        ("√2", r"\sqrt{2}"),
        ("−", "-"),
    ] {
        tex = tex.replace(from, to);
    }
    Some(tex)
}

/// Readable fallback without rare mathematical glyphs if rasterization fails.
pub fn safe_fallback(text: &str) -> String {
    let mut text = text.to_owned();
    for (from, to) in [
        ("ℏ", "hbar"),
        ("ħ", "hbar"),
        ("½", "1/2"),
        ("⅓", "1/3"),
        ("⅔", "2/3"),
        ("√", "sqrt"),
        ("ū", "anti-u"),
        ("d̄", "anti-d"),
        ("s̄", "anti-s"),
        ("q̄", "anti-q"),
        ("ψ", "psi"),
        ("ρ", "rho"),
        ("σ", "sigma"),
        ("π", "pi"),
        ("−", "-"),
        ("⁺", "+"),
        ("⁻", "-"),
        ("⁰", "0"),
        ("¹", "1"),
        ("²", "2"),
        ("³", "3"),
        ("₀", "0"),
        ("₁", "1"),
        ("₂", "2"),
        ("\u{0304}", "-bar"),
    ] {
        text = text.replace(from, to);
    }
    text
}

/// Render mathematical values through the shared cache; ordinary descriptions remain text.
pub fn value(ui: &mut egui::Ui, text: &str) {
    if let Some(tex) = formula(text) {
        label(
            ui,
            &tex,
            &safe_fallback(text),
            14.0,
            ui.visuals().text_color(),
        );
    } else {
        ui.add(egui::Label::new(text).wrap());
    }
}

/// Typeset white on a transparent background for later egui tinting.
pub fn rasterize(tex: &str, size: f32) -> Result<egui::ColorImage, String> {
    let ast = ratex_parser::parser::parse(tex).map_err(|error| error.to_string())?;
    let options = LayoutOptions::default()
        .with_style(MathStyle::Text)
        .with_color(Color::WHITE);
    let formula = to_display_list(&layout(&ast, &options));
    let png = render_to_png(
        &formula,
        &RenderOptions {
            font_size: size,
            padding: 1.0,
            background_color: Color::new(0.0, 0.0, 0.0, 0.0),
            device_pixel_ratio: PIXELS_PER_POINT,
            ..Default::default()
        },
    )?;
    let rgba = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|error| error.to_string())?
        .into_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}

/// Return texture and logical size. The cache serves a finite set of labels.
pub fn texture(ctx: &egui::Context, tex: &str, size: f32) -> Option<SizedTexture> {
    let id = egui::Id::new(("latex", tex, size.to_bits()));
    let cached = ctx.data_mut(|data| data.get_temp::<Option<egui::TextureHandle>>(id));
    let handle = cached.unwrap_or_else(|| {
        let result = match rasterize(tex, size) {
            Ok(image) => Some(ctx.load_texture(tex, image, egui::TextureOptions::LINEAR)),
            Err(error) => {
                tracing::warn!("Could not render formula {tex}: {error}");
                None
            }
        };
        ctx.data_mut(|data| data.insert_temp(id, result.clone()));
        result
    })?;
    Some(SizedTexture::new(
        handle.id(),
        handle.size_vec2() / PIXELS_PER_POINT,
    ))
}

/// Add a formula to a UI row with a plain-text fallback.
pub fn label(ui: &mut egui::Ui, tex: &str, fallback: &str, size: f32, color: Color32) {
    if let Some(texture) = texture(ui.ctx(), tex, size) {
        ui.add(
            egui::Image::new(texture)
                .max_width(ui.available_width().max(1.0))
                .tint(color)
                .alt_text(fallback),
        );
    } else {
        ui.label(
            egui::RichText::new(safe_fallback(fallback))
                .size(size)
                .color(color),
        );
    }
}

/// Create a regular egui button with a formula and accessible image label.
pub fn button(ctx: &egui::Context, tex: &str, fallback: &str) -> egui::Button<'static> {
    texture(ctx, tex, 17.0).map_or_else(
        || egui::Button::new(safe_fallback(fallback)),
        |texture| egui::Button::image(egui::Image::new(texture).alt_text(fallback.to_owned())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spin_charges_and_superpositions_render_and_cache() {
        let ctx = egui::Context::default();
        for value in [
            "½ ℏ",
            "1 ℏ",
            "+⅔ e",
            "−⅓ e",
            "u d̄",
            "(u ū − d d̄) / √2",
            r"(u\bar u-d\bar d)/\sqrt{2}",
            "uud",
        ] {
            let tex = formula(value).unwrap();
            let image = rasterize(&tex, 14.0).unwrap_or_else(|e| panic!("{tex}: {e}"));
            assert!(image.pixels.iter().any(|p| p.a() > 0));
            let a = texture(&ctx, &tex, 14.0).unwrap();
            let b = texture(&ctx, &tex, 14.0).unwrap();
            assert_eq!(a.id, b.id);
            assert!(!safe_fallback(value).contains(['ℏ', '⅓', '⅔', '½', '\u{0304}']));
        }
        assert!(formula("Virtual meson").is_none());
        assert!(formula("Spin projection ½ along the axis").is_none());
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
    }
}
