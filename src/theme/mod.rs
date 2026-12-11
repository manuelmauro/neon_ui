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

pub use palette::{Palette, Role, Tint, composite, contrast, neon, rgb, rgba, themed, tinted};
pub use surface::{
    SP_LG, SP_MD, SP_SM, SP_XL, SP_XS, TARGET_COMFORT, TARGET_GAP, TARGET_MIN, panel,
};
pub use typography::{
    FONT, FONT_2XL, FONT_3XL, FONT_DISPLAY, FONT_LG, FONT_MD, FONT_SM, FONT_XL, FONT_XS, Face,
    Fonts, REM, TextScale, caption, display, font, text,
};

/// Registers the palette and the fonts.
pub(crate) struct ThemePlugin;

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Palette>()
            .init_resource::<Fonts>()
            .init_resource::<TextScale>()
            .register_type::<Palette>()
            .register_type::<Fonts>()
            .register_type::<TextScale>()
            .add_systems(
                PreUpdate,
                typography::apply_text_scale.run_if(resource_changed::<TextScale>),
            );
    }
}
