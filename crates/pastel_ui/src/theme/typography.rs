//! The faces the kit writes in ([`Fonts`]) and text nodes in them.
//!
//! Calligraphy carries the voice, and a rounded sans carries the reading:
//!
//! - [`flourish`]: a formal copperplate script (Great Vibes) for titles,
//!   large and short: a screen's name, a word of praise.
//! - [`hand`]: a lively upright script (Dancing Script) for headings, button
//!   labels and values, at [`FONT_LG`] and up.
//! - [`text`] and [`caption`]: a rounded sans (Nunito) for everything that
//!   must be read quickly or small.
//!
//! The type scale is the shared one (`headless_ui::tokens`), in rem, so it
//! follows the player's text size.

use std::borrow::Cow;

use bevy::{
    ecs::template::template,
    prelude::*,
    text::{FontSource, FontWeight, LetterSpacing},
};
use headless_ui::tokens::{FONT_LG, FONT_XS, tracking};

use super::{Tint, tinted};

/// Body face embedded by [`crate::PastelUiPlugin`]: the default
/// [`Fonts::body`]. A variable font, drawn at [`Face::weight`].
pub const FONT_BODY: &str = "embedded://pastel_ui/fonts/Nunito.ttf";
/// Handwriting face embedded by [`crate::PastelUiPlugin`]: the default
/// [`Fonts::hand`].
pub const FONT_HAND: &str = "embedded://pastel_ui/fonts/DancingScript.ttf";
/// Flourished face embedded by [`crate::PastelUiPlugin`]: the default
/// [`Fonts::flourish`].
pub const FONT_FLOURISH: &str = "embedded://pastel_ui/fonts/GreatVibes-Regular.ttf";
/// Every face the default [`Fonts`] names, for a loading screen to load
/// before the first screen with text.
pub const FACES: [&str; 3] = [FONT_BODY, FONT_HAND, FONT_FLOURISH];

/// The faces the kit writes in. Insert your own before spawning to change
/// them; each is an asset path.
#[derive(Resource, Clone, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default)]
pub struct Fonts {
    /// Reading text: [`text`], [`caption`], small labels.
    pub body: Cow<'static, str>,
    /// Handwriting: [`hand`], buttons' labels, headings and values.
    pub hand: Cow<'static, str>,
    /// Calligraphy with flourishes: [`flourish`], for titles.
    pub flourish: Cow<'static, str>,
}

impl Default for Fonts {
    fn default() -> Self {
        Self {
            body: Cow::Borrowed(FONT_BODY),
            hand: Cow::Borrowed(FONT_HAND),
            flourish: Cow::Borrowed(FONT_FLOURISH),
        }
    }
}

/// One of the [`Fonts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Body,
    Hand,
    Flourish,
}

impl Face {
    /// The weight the face is drawn at: a little heavier than regular, as
    /// thin strokes vanish on pale paper.
    pub const fn weight(self) -> FontWeight {
        match self {
            Face::Body => FontWeight(600),
            Face::Hand => FontWeight::BOLD,
            Face::Flourish => FontWeight::NORMAL,
        }
    }
}

impl Fonts {
    /// The asset path of `face`.
    pub fn path(&self, face: Face) -> &str {
        match face {
            Face::Body => &self.body,
            Face::Hand => &self.hand,
            Face::Flourish => &self.flourish,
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
            weight: face.weight(),
            ..default()
        })
    })
}

/// A text node in the body face.
pub fn text(content: impl Into<String>, size: FontSize, color: impl Into<Tint>) -> impl Scene {
    styled_text(content.into(), Face::Body, size, tracking(size, 0.0), color)
}

/// A text node in the handwriting face. Keep it at [`FONT_LG`] or larger:
/// a script's small letters are smaller than a sans's at the same size.
pub fn hand(content: impl Into<String>, size: FontSize, color: impl Into<Tint>) -> impl Scene {
    styled_text(
        content.into(),
        Face::Hand,
        size,
        tracking(size, 0.01),
        color,
    )
}

/// A title in the flourished face. Keep it short and large
/// ([`FONT_3XL`](headless_ui::tokens::FONT_3XL) and up): copperplate is
/// for display, not for reading.
pub fn flourish(content: impl Into<String>, size: FontSize, color: impl Into<Tint>) -> impl Scene {
    styled_text(
        content.into(),
        Face::Flourish,
        size,
        tracking(size, 0.0),
        color,
    )
}

/// A small caption above a group of controls, in the body face, spaced
/// out like a letterpress label.
pub fn caption(content: impl Into<String>) -> impl Scene {
    styled_text(
        content.into(),
        Face::Body,
        FONT_XS,
        tracking(FONT_XS, 0.14),
        Tint::TEXT_MUTED,
    )
}

/// A text node in `face`: [`text`], [`hand`] or [`flourish`].
pub fn in_face(
    content: impl Into<String>,
    face: Face,
    size: FontSize,
    color: impl Into<Tint>,
) -> impl Scene {
    let em = match face {
        Face::Hand => 0.01,
        Face::Body | Face::Flourish => 0.0,
    };
    styled_text(content.into(), face, size, tracking(size, em), color)
}

fn styled_text(
    content: String,
    face: Face,
    size: FontSize,
    spacing: LetterSpacing,
    color: impl Into<Tint>,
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

/// The smallest size the kit sets handwriting in.
pub const HAND_MIN: FontSize = FONT_LG;

#[cfg(test)]
mod tests {
    use super::*;

    /// A face the default fonts gained and the list did not would show no
    /// text for a frame in a game that loads the list first.
    #[test]
    fn the_listed_faces_are_the_default_fonts() {
        let Fonts {
            body,
            hand,
            flourish,
        } = Fonts::default();
        assert_eq!(FACES.map(Cow::Borrowed), [body, hand, flourish]);
    }
}
