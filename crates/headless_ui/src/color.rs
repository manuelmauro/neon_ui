//! Colour arithmetic every palette needs: 8-bit constructors, compositing
//! and the WCAG contrast its tests hold it to.

use bevy::prelude::*;

/// A colour from 8-bit sRGB components.
pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::srgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

/// A colour from 8-bit sRGB components and an alpha.
pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::srgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
}

/// The WCAG contrast ratio of `color` over `background`, from 1 (none) to
/// 21 (black on white). A translucent colour is composited over the
/// background first; composite a translucent background over what is
/// behind it with [`composite`].
pub fn contrast(color: Color, background: Color) -> f32 {
    let over = composite(color, background).to_linear();
    let background = background.to_linear();
    let luminance = |c: LinearRgba| 0.2126 * c.red + 0.7152 * c.green + 0.0722 * c.blue;
    let (a, b) = (luminance(over), luminance(background));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `color` composited over `background`, opaque.
pub fn composite(color: Color, background: Color) -> Color {
    let alpha = color.alpha();
    let (color, background) = (color.to_linear(), background.to_linear());
    Color::LinearRgba(LinearRgba::rgb(
        color.red * alpha + background.red * (1.0 - alpha),
        color.green * alpha + background.green * (1.0 - alpha),
        color.blue * alpha + background.blue * (1.0 - alpha),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_translucent_colour_composites_in_linear_light() {
        let half_white = Color::WHITE.with_alpha(0.5);
        let over = composite(half_white, Color::BLACK).to_linear();
        assert_eq!(
            (over.red, over.green, over.blue, over.alpha),
            (0.5, 0.5, 0.5, 1.0)
        );
        let quarter = composite(Color::srgba(1.0, 0.0, 0.0, 0.25), Color::WHITE).to_linear();
        assert_eq!(
            (quarter.red, quarter.green, quarter.blue),
            (1.0, 0.75, 0.75)
        );
        assert_eq!(
            composite(Color::BLACK, Color::WHITE).to_linear(),
            LinearRgba::BLACK
        );
    }

    #[test]
    fn contrast_runs_from_1_to_21() {
        assert!((contrast(Color::WHITE, Color::BLACK) - 21.0).abs() < 0.01);
        assert!((contrast(Color::BLACK, Color::WHITE) - 21.0).abs() < 0.01);
        assert_eq!(contrast(Color::WHITE, Color::WHITE), 1.0);
        // Fully transparent text has no contrast at all.
        assert_eq!(contrast(Color::NONE, Color::BLACK), 1.0);
    }
}
