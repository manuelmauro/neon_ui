//! Design tokens: the palette, typography, spacing and panels.
//!
//! The look is neon over deep space, in three neons with a job each: the
//! interface's own chrome, what the pointer (or the keyboard) is on, and
//! the way forward. Square corners, hairline frames with a thick accent
//! stripe, a condensed face, and glows instead of drop shadows. Surfaces
//! are translucent, so a scene drawn behind the UI shows through. The
//! animated look of interactive widgets is in [`skin`](crate::skin).
//!
//! Which colours those are is the game's: the kit draws with the
//! [`Palette`] resource, [`Palette::NEON`] unless the game inserts its own,
//! and with the faces of the [`Fonts`] resource. Colours given to the kit
//! are [`Tint`]s: a role of the palette, or a fixed colour. Set both
//! resources before spawning: widgets read them when they spawn, and only
//! skins and the kit's own updates follow a later change.

use bevy::prelude::*;

mod palette;
mod surface;
mod typography;

// The mobile-first tokens and colour arithmetic are shared with every kit
// on `headless_ui`.
pub use headless_ui::{
    color::{composite, contrast, rgb, rgba},
    tokens::{
        FONT_2XL, FONT_3XL, FONT_LG, FONT_MD, FONT_SM, FONT_XL, FONT_XS, REM, SP_LG, SP_MD, SP_SM,
        SP_XL, SP_XS, TARGET_COMFORT, TARGET_GAP, TARGET_MIN, TextScale,
    },
};
pub use palette::{Palette, Role, Tint, neon, themed, tinted};
pub use surface::panel;
pub use typography::{FACES, FONT, FONT_DISPLAY, Face, Fonts, caption, display, font, text};

/// Registers the palette and the fonts.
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
