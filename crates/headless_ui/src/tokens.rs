//! The mobile-first tokens every kit shares: spacing, touch targets and the
//! type scale, all in real units (see `docs/adr/mobile-first-dp-layout.md`),
//! and the player's [`TextScale`].
//!
//! Sizes are in dp: Bevy's logical pixels, which are Android's dp and iOS's
//! and the web's pt. Type sizes are in rem, so they follow [`TextScale`].

use bevy::{prelude::*, text::LetterSpacing};

/// Spacing on a 4 dp grid.
pub const SP_XS: Val = Val::Px(4.0);
pub const SP_SM: Val = Val::Px(8.0);
pub const SP_MD: Val = Val::Px(12.0);
pub const SP_LG: Val = Val::Px(16.0);
pub const SP_XL: Val = Val::Px(24.0);

/// The smallest touch target, in both directions: Android's 48 dp (iOS
/// asks for 44 pt).
pub const TARGET_MIN: f32 = 48.0;
/// A comfortable target, for primary actions and those near an edge.
pub const TARGET_COMFORT: f32 = 56.0;
/// The least space between two adjacent targets.
pub const TARGET_GAP: f32 = 8.0;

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

/// Letter spacing of `em` times the font size. Only pixel and rem sizes
/// can be followed; viewport-relative sizes get no extra spacing.
pub fn tracking(size: FontSize, em: f32) -> LetterSpacing {
    match size {
        FontSize::Px(px) => LetterSpacing::Px(px * em),
        FontSize::Rem(rem) => LetterSpacing::Rem(rem * em),
        _ => LetterSpacing::Px(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spacing follows the font size, in the unit the size is given in; a
    /// size relative to the viewport gets none.
    #[test]
    fn tracking_follows_the_font_size() {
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
