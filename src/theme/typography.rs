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

/// The root font size, in sp at a [`TextScale`] of 1: body text. The type
/// tokens are multiples of it ([`FontSize::Rem`]), so they all follow the
/// player's text size through Bevy's `RemSize`.
pub const REM: f32 = 16.0;

/// Captions, table cells, key caps: the smallest text, 12 sp.
pub const FONT_XS: FontSize = FontSize::Rem(0.75);
/// Labels and secondary text, 14 sp.
pub const FONT_SM: FontSize = FontSize::Rem(0.875);
/// Body text and button labels, 16 sp.
pub const FONT_MD: FontSize = FontSize::Rem(1.0);
/// 18 sp.
pub const FONT_LG: FontSize = FontSize::Rem(1.125);
/// Primary buttons and values, 22 sp.
pub const FONT_XL: FontSize = FontSize::Rem(1.375);
/// Large values, 28 sp.
pub const FONT_2XL: FontSize = FontSize::Rem(1.75);
/// Titles, 36 sp.
pub const FONT_3XL: FontSize = FontSize::Rem(2.25);

/// The player's text size, as a factor of the type tokens: 1.0 by
/// default, up to [`TextScale::MAX`]. Fill it from the OS setting
/// (Android's font scale, iOS's Dynamic Type) or from an in-app one; the
/// kit keeps Bevy's `RemSize` in step, so every text set in the tokens
/// resizes. Only text grows: layouts must wrap or stack around it.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default, PartialEq)]
pub struct TextScale(f32);

impl TextScale {
    pub const MIN: f32 = 1.0;
    pub const MAX: f32 = 2.0;

    /// `scale`, kept within `MIN..=MAX` (anything not a number is 1).
    pub fn new(scale: f32) -> Self {
        if scale.is_finite() {
            Self(scale.clamp(Self::MIN, Self::MAX))
        } else {
            Self(Self::MIN)
        }
    }

    pub fn get(self) -> f32 {
        self.0
    }

    /// The root font size at this scale, in sp.
    pub fn rem(self) -> f32 {
        REM * self.0
    }
}

impl Default for TextScale {
    fn default() -> Self {
        Self(1.0)
    }
}

/// Keeps Bevy's `RemSize` at the player's text size (an app without
/// Bevy's text has none).
pub(crate) fn apply_text_scale(scale: Res<TextScale>, rem: Option<ResMut<bevy::text::RemSize>>) {
    let size = scale.rem();
    if let Some(mut rem) = rem
        && rem.0 != size
    {
        rem.0 = size;
    }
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

    /// No type token is under 12 sp, the smallest legible size on Android
    /// and iOS.
    #[test]
    fn no_text_is_under_12_sp() {
        for token in [
            FONT_XS, FONT_SM, FONT_MD, FONT_LG, FONT_XL, FONT_2XL, FONT_3XL,
        ] {
            let FontSize::Rem(rem) = token else {
                panic!("type tokens are in rem, so they follow the text size");
            };
            assert!(rem * REM >= 12.0, "{token:?} is under 12 sp");
        }
    }

    /// The kit keeps Bevy's root font size, which the type tokens are in,
    /// at the text scale.
    #[test]
    fn the_text_scale_sets_the_root_font_size() {
        use bevy::text::RemSize;

        let mut app = App::new();
        app.init_resource::<RemSize>()
            .insert_resource(TextScale::new(1.5))
            .add_systems(Update, apply_text_scale);
        app.update();
        assert_eq!(app.world().resource::<RemSize>().0, 24.0);
        app.insert_resource(TextScale::new(1.0));
        app.update();
        assert_eq!(app.world().resource::<RemSize>().0, REM);
    }

    #[test]
    fn the_text_scale_stays_within_its_range() {
        assert_eq!(TextScale::new(0.5).get(), 1.0);
        assert_eq!(TextScale::new(1.3).get(), 1.3);
        assert_eq!(TextScale::new(5.0).get(), 2.0);
        assert_eq!(TextScale::new(f32::NAN).get(), 1.0);
        assert_eq!(TextScale::new(2.0).rem(), 32.0);
    }
}
