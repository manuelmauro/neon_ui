//! The faces the kit writes in ([`Fonts`]), its type scale, and text
//! nodes in those faces.

use std::borrow::Cow;

use bevy::{
    ecs::template::template,
    prelude::*,
    text::{FontSource, LetterSpacing},
};

use super::{Tint, tinted};

/// Body face embedded by [`crate::NeonUiPlugin`]: the default
/// [`Fonts::body`].
pub const FONT: &str = "embedded://neon_ui/fonts/Rajdhani-SemiBold.ttf";
/// Display face embedded by [`crate::NeonUiPlugin`], for titles and numbers
/// that matter: the default [`Fonts::display`].
pub const FONT_DISPLAY: &str = "embedded://neon_ui/fonts/Rajdhani-Bold.ttf";

/// The faces the kit writes in. Insert your own before spawning to change
/// them; each is an asset path.
#[derive(Resource, Clone, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default)]
pub struct Fonts {
    /// Body text: [`text`], and the text of tables and charts.
    pub body: Cow<'static, str>,
    /// Display text: [`display`], [`caption`], buttons' labels and values.
    pub display: Cow<'static, str>,
}

impl Default for Fonts {
    fn default() -> Self {
        Self {
            body: Cow::Borrowed(FONT),
            display: Cow::Borrowed(FONT_DISPLAY),
        }
    }
}

/// One of the [`Fonts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Body,
    Display,
}

impl Fonts {
    /// The asset path of `face`.
    pub fn path(&self, face: Face) -> &str {
        match face {
            Face::Body => &self.body,
            Face::Display => &self.display,
        }
    }
}

/// A `TextFont` in `face` at `size`, its handle loaded as the scene spawns.
pub fn font(face: Face, size: FontSize) -> impl Scene {
    template(move |context| {
        let world = context.entity.world();
        let font = match (
            world.get_resource::<Fonts>(),
            world.get_resource::<AssetServer>(),
        ) {
            (Some(fonts), Some(server)) => {
                FontSource::Handle(server.load(fonts.path(face).to_owned()))
            }
            (None, Some(server)) => {
                FontSource::Handle(server.load(Fonts::default().path(face).to_owned()))
            }
            _ => FontSource::default(),
        };
        Ok(TextFont {
            font,
            font_size: size,
            ..default()
        })
    })
}

pub const FONT_XS: FontSize = FontSize::Px(16.0);
pub const FONT_SM: FontSize = FontSize::Px(20.0);
pub const FONT_MD: FontSize = FontSize::Px(24.0);
pub const FONT_LG: FontSize = FontSize::Px(28.0);
pub const FONT_XL: FontSize = FontSize::Px(34.0);
pub const FONT_2XL: FontSize = FontSize::Px(44.0);
pub const FONT_3XL: FontSize = FontSize::Px(64.0);

/// A text node in the body face.
pub fn text(content: impl Into<String>, size: FontSize, color: impl Into<Tint>) -> impl Scene {
    styled_text(
        content.into(),
        Face::Body,
        size,
        LetterSpacing::Px(0.5),
        color.into(),
    )
}

/// A text node in the display face, spaced out like a label on a console.
pub fn display(content: impl Into<String>, size: FontSize, color: impl Into<Tint>) -> impl Scene {
    styled_text(
        content.into(),
        Face::Display,
        size,
        tracking(size, 0.08),
        color.into(),
    )
}

/// A small spaced-out caption above a group of controls.
pub fn caption(content: impl Into<String>) -> impl Scene {
    styled_text(
        content.into(),
        Face::Display,
        FONT_XS,
        LetterSpacing::Px(3.0),
        Tint::TEXT_MUTED,
    )
}

/// Letter spacing of `em` times the font size. Only pixel and rem sizes
/// can be followed; viewport-relative sizes get no extra spacing.
fn tracking(size: FontSize, em: f32) -> LetterSpacing {
    match size {
        FontSize::Px(px) => LetterSpacing::Px(px * em),
        FontSize::Rem(rem) => LetterSpacing::Rem(rem * em),
        _ => LetterSpacing::Px(0.0),
    }
}

fn styled_text(
    content: String,
    face: Face,
    size: FontSize,
    spacing: LetterSpacing,
    color: Tint,
) -> impl Scene {
    let font = font(face, size);
    let color = tinted(color, TextColor);
    bsn! {
        Text(content)
        @{font}
        spacing
        @{color}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Display text is spaced out in proportion to its size, in the unit
    /// the size is given in; a size relative to the viewport gets none.
    #[test]
    fn display_spacing_follows_the_font_size() {
        assert_eq!(
            tracking(FontSize::Px(20.0), 0.08),
            LetterSpacing::Px(20.0 * 0.08)
        );
        assert_eq!(
            tracking(FontSize::Rem(2.0), 0.08),
            LetterSpacing::Rem(2.0 * 0.08)
        );
        assert_eq!(tracking(FontSize::Vh(5.0), 0.08), LetterSpacing::Px(0.0));
    }
}
