//! Design tokens: the palette, the faces, the corners and the paper
//! surfaces are made of.
//!
//! The look is pastel paper: cream pages and soft cards laid on them,
//! lifting on gentle plum shadows; rounded corners; thin ink frames; washes
//! of lavender, mint and rose, often printed with a [pattern](crate::pattern);
//! calligraphy for titles and labels ([`hand`], [`flourish`]) over a
//! rounded sans for reading.
//!
//! Which colours and faces those are is the game's: the kit draws with the
//! [`Palette`] resource ([`Palette::PASTEL`] unless the game inserts its
//! own) and the [`Fonts`] resource. Spacing, touch targets and the type
//! scale are the mobile-first tokens every kit on `headless_ui` shares,
//! re-exported here.

use bevy::prelude::*;

mod palette;
mod surface;
mod typography;

pub use headless_ui::{
    color::{composite, contrast, rgb, rgba},
    tokens::{
        FONT_2XL, FONT_3XL, FONT_LG, FONT_MD, FONT_SM, FONT_XL, FONT_XS, REM, SP_LG, SP_MD, SP_SM,
        SP_XL, SP_XS, TARGET_COMFORT, TARGET_GAP, TARGET_MIN, TextScale,
    },
};
pub use palette::{Palette, Role, Tint, pastel, themed, tinted};
pub use surface::{RADIUS_CARD, RADIUS_CONTROL, RADIUS_PILL, card, paper};
pub use typography::{
    FACES, FONT_BODY, FONT_FLOURISH, FONT_HAND, Face, Fonts, HAND_MIN, caption, flourish, font,
    hand, in_face, text,
};

/// Registers the palette and the fonts, and keeps the shared parts that
/// draw in the palette.
pub(crate) struct ThemePlugin;

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Palette>()
            .init_resource::<Fonts>()
            .register_type::<Palette>()
            .register_type::<Fonts>()
            .add_systems(
                Update,
                palette::light_shared_parts
                    .run_if(resource_changed::<Palette>)
                    .in_set(headless_ui::schedule::UiPhase::Looks),
            );
    }
}
