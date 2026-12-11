//! The animated look of interactive widgets.
//!
//! A [`Skin`] gives a widget a [`Look`] at rest, under the pointer, pressed
//! and while disabled, and the widget eases between them as its state
//! changes. [`skinned`] draws a node with a skin (a hairline frame with a
//! thick stripe on the left, a fill and a glow), and the text, [`SkinIcon`]s
//! and [`SkinStripe`]s inside it take the skin's colours. [`interactive`]
//! adds the pointer cursor, keyboard focus and focus ring every interactive
//! widget shares. Looks are written in [`Tint`](crate::theme::Tint)s, so a
//! skin follows the game's [`Palette`](crate::theme::Palette).
//!
//! The kit's own skins are [`ROW`], [`ROW_ACCENT`], [`ROW_SELECTED`],
//! [`ROW_INERT`], [`KEY`], [`TOGGLE_ON`] and [`TOGGLE_OFF`]; [`DISABLED`] is
//! the disabled look they share.

use bevy::prelude::*;

use crate::anim::FadeSystems;

mod animate;
mod look;
mod paint;
mod pointer;
mod presets;

pub use animate::{SkinEasing, SkinState, skinned};
pub use look::{FillGradient, GLOW_RADIUS, Look, STRIPE_BORDER, Shade};
pub use paint::{OwnTextColor, SkinIcon, SkinStripe};
pub(crate) use pointer::TouchPress;
pub use pointer::{Interactive, interactive};
pub use presets::{
    DISABLED, KEY, KEY_QUIET, ROW, ROW_ACCENT, ROW_INERT, ROW_SELECTED, TOGGLE_OFF, TOGGLE_ON,
};

/// The looks of a widget at rest, under the pointer, pressed, and while
/// [`InteractionDisabled`](bevy::ui::InteractionDisabled). Widgets ease
/// between them.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(SkinState)]
pub struct Skin {
    pub idle: Look,
    pub hover: Look,
    pub press: Look,
    pub disabled: Look,
}

impl Default for Skin {
    fn default() -> Self {
        ROW
    }
}

impl Skin {
    /// Whether any of its looks fills with a gradient.
    pub fn has_gradient(&self) -> bool {
        [self.idle, self.hover, self.press, self.disabled]
            .iter()
            .any(|look| look.fill_gradient.is_some())
    }

    /// A skin that looks the same whatever the pointer does: a frame drawn
    /// like a widget's that isn't one.
    pub const fn still(look: Look) -> Skin {
        Skin {
            idle: look,
            hover: look,
            press: look,
            disabled: look,
        }
    }

    fn pick(&self, disabled: bool, pressed: bool, hovered: bool) -> Look {
        if disabled {
            self.disabled
        } else if pressed {
            self.press
        } else if hovered {
            self.hover
        } else {
            self.idle
        }
    }
}

/// Registers skin easing, the disabled cursor and the fix for quick taps.
pub(crate) struct SkinPlugin;

impl Plugin for SkinPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SkinEasing>()
            .register_type::<SkinEasing>()
            .register_type::<Skin>()
            .register_type::<SkinState>()
            .register_type::<OwnTextColor>()
            .register_type::<SkinIcon>()
            .register_type::<SkinStripe>()
            .register_type::<Interactive>()
            .add_observer(pointer::track_touch_presses)
            .add_observer(pointer::show_disabled_cursor)
            .add_observer(pointer::show_enabled_cursor)
            .add_systems(
                Update,
                (
                    crate::scroll::activate_missed_taps,
                    pointer::release_touch_presses,
                    animate::animate_skins,
                    paint::paint_newcomers,
                )
                    .chain()
                    .before(FadeSystems),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_beats_pressed_beats_hovered_beats_idle() {
        assert_eq!(ROW.pick(true, true, true), ROW.disabled);
        assert_eq!(ROW.pick(false, true, true), ROW.press);
        assert_eq!(ROW.pick(false, true, false), ROW.press);
        assert_eq!(ROW.pick(false, false, true), ROW.hover);
        assert_eq!(ROW.pick(false, false, false), ROW.idle);
    }

    #[test]
    fn a_still_skin_looks_the_same_whatever_the_pointer_does() {
        for (disabled, pressed, hovered) in [
            (false, false, false),
            (false, false, true),
            (false, true, true),
            (true, false, false),
        ] {
            assert_eq!(ROW_INERT.pick(disabled, pressed, hovered), ROW_INERT.idle);
        }
    }
}
