//! The faces the kit writes in ([`Fonts`]), its type scale, and text
//! nodes in those faces.

use std::borrow::Cow;

use bevy::{
    ecs::template::template,
    prelude::*,
    text::{FontSource, LetterSpacing},
};

use headless_ui::tokens::{FONT_XS, tracking};

use super::{Tint, tinted};

/// Body face embedded by [`crate::NeonUiPlugin`]: the default
/// [`Fonts::body`].
pub const FONT: &str = "embedded://neon_ui/fonts/Rajdhani-SemiBold.ttf";
/// Display face embedded by [`crate::NeonUiPlugin`], for titles and numbers
/// that matter: the default [`Fonts::display`].
pub const FONT_DISPLAY: &str = "embedded://neon_ui/fonts/Rajdhani-Bold.ttf";
/// Every face the default [`Fonts`] names, for a loading screen to load
/// before the first screen with text.
pub const FACES: [&str; 2] = [FONT, FONT_DISPLAY];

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

/// A text node in the body face.
pub fn text(content: impl Into<String>, size: FontSize, color: impl Into<Tint>) -> impl Scene {
    styled_text(
        content.into(),
        Face::Body,
        size,
        tracking(size, 0.02),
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
        tracking(FONT_XS, 0.18),
        Tint::TEXT_MUTED,
    )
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

    /// A face the default fonts gained and the list did not would show no
    /// text for a frame in a game that loads the list first.
    #[test]
    fn the_listed_faces_are_the_default_fonts() {
        let Fonts { body, display } = Fonts::default();
        assert_eq!(FACES.map(Cow::Borrowed), [body, display]);
    }
}
