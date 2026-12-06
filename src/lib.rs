//! A neon-over-deep-space UI kit for Bevy games, extracted from nback.
//!
//! - [`theme`]: the palette, typography, spacing, panels, and the animated
//!   [`Skin`](theme::Skin)s of interactive widgets (with focus rings and
//!   touch handling).
//! - [`widgets`]: widgets and whole-screen building blocks made of the
//!   theme's parts: screen roots, modals, checkboxes, Esc to go back.
//! - [`safe_area`]: keeps screen roots clear of notches and rounded corners
//!   on phones.
//! - UI scaling: `Val::Px` values are authored for a reference size and
//!   scaled uniformly to the window.
//!
//! Add [`NeonUiPlugin`] with the size the UI is authored for. The kit
//! embeds its fonts; load [`theme::FONT`] and [`theme::FONT_DISPLAY`] before
//! the first screen (e.g. in a loading state) so no frame shows without
//! text. Scenes are written with `bsn!`; widgets activate on press-down
//! and report `Activate` (buttons) or `ValueChange<bool>` (checkboxes).
//!
//! On Android, the activity reports the safe area through JNI; see
//! [`export_android_safe_area!`].

use bevy::{asset::embedded_asset, prelude::*};

pub mod safe_area;
mod scale;
pub mod theme;
pub mod widgets;

/// Sets up the kit: font embedding, skin easing, focus rings, cursor icons,
/// tab navigation, the safe area and UI scaling.
pub struct NeonUiPlugin {
    /// The window size, in logical pixels, that the UI's `Val::Px` values
    /// are authored for. The UI is scaled uniformly to fit the window.
    pub reference_size: Vec2,
}

impl Plugin for NeonUiPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "fonts/Rajdhani-SemiBold.ttf");
        embedded_asset!(app, "fonts/Rajdhani-Bold.ttf");
        app.add_plugins((
            theme::ThemePlugin,
            safe_area::SafeAreaPlugin,
            scale::ScalePlugin {
                reference_size: self.reference_size,
            },
        ));
    }
}
