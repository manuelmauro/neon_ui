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

use headless_ui::interaction::{InteractionSystems, VisualState};

mod animate;
mod look;
mod presets;

pub use animate::{SkinEasing, SkinState, skinned};
pub use look::{FillGradient, GLOW_RADIUS, Look, STRIPE_BORDER, Shade};
// What a skin paints inside its widget, and the interactive parts every
// widget shares, are the shared ones; a stripe is neon's name for a mark.
pub use headless_ui::{
    interaction::{Interactive, interactive},
    paint::{InkIcon as SkinIcon, InkMark as SkinStripe, OwnTextColor},
};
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

    /// The look for `state`.
    pub const fn look(&self, state: VisualState) -> Look {
        match state {
            VisualState::Idle => self.idle,
            VisualState::Hovered => self.hover,
            VisualState::Pressed => self.press,
            VisualState::Disabled => self.disabled,
        }
    }
}

/// Registers skin easing; the shared core works out the states skins
/// follow.
pub(crate) struct SkinPlugin;

impl Plugin for SkinPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SkinEasing>()
            .register_type::<SkinEasing>()
            .register_type::<Skin>()
            .register_type::<SkinState>()
            .add_systems(
                Update,
                animate::animate_skins.in_set(InteractionSystems::Looks),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_has_its_look() {
        assert_eq!(ROW.look(VisualState::Disabled), ROW.disabled);
        assert_eq!(ROW.look(VisualState::Pressed), ROW.press);
        assert_eq!(ROW.look(VisualState::Hovered), ROW.hover);
        assert_eq!(ROW.look(VisualState::Idle), ROW.idle);
    }

    #[test]
    fn a_still_skin_looks_the_same_whatever_the_pointer_does() {
        for state in [
            VisualState::Idle,
            VisualState::Hovered,
            VisualState::Pressed,
            VisualState::Disabled,
        ] {
            assert_eq!(ROW_INERT.look(state), ROW_INERT.idle);
        }
    }
}
