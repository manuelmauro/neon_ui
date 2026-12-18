//! The animated look of interactive widgets.
//!
//! A [`Skin`] gives a widget a [`Look`] at rest, under the pointer, pressed
//! and while disabled, and the widget eases between them as its
//! [`VisualState`] (worked out by the shared core) changes. A pastel look is
//! paper: a fill, optionally printed with a [pattern](crate::pattern), a
//! thin ink frame, and a soft shadow under it as far as it **lifts** off
//! the page. Under the pointer a widget lifts and may **tilt** a little, as
//! a card picked up does; pressed, it settles flat. Text, [`SkinIcon`]s and
//! [`SkinMark`]s inside take the look's colours.
//!
//! The kit's skins are [`BUTTON`], [`BUTTON_FORWARD`], [`KEY`], [`QUIET`],
//! [`CHIP_ON`] and [`CHIP_OFF`]; [`DISABLED`] is the disabled look they
//! share.

use bevy::prelude::*;
use headless_ui::interaction::{InteractionSystems, VisualState};

mod animate;
mod look;
mod presets;

pub use animate::{SkinEasing, SkinState, skinned};
pub use headless_ui::{
    interaction::{Interactive, interactive},
    paint::{InkIcon as SkinIcon, InkMark as SkinMark, OwnTextColor},
};
pub use look::{EDGE_WIDTH, Look, Shade};
pub use presets::{BUTTON, BUTTON_FORWARD, CHIP_OFF, CHIP_ON, DISABLED, KEY, QUIET};

use crate::theme::RADIUS_CONTROL;

/// The looks of a widget at rest, under the pointer, pressed, and while
/// [`InteractionDisabled`](bevy::ui::InteractionDisabled), and the corners
/// it is cut with. Widgets ease between the looks.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(SkinState)]
pub struct Skin {
    pub idle: Look,
    pub hover: Look,
    pub press: Look,
    pub disabled: Look,
    /// The corners' radius, in dp ([`RADIUS_PILL`](crate::theme::RADIUS_PILL)
    /// for round ends).
    pub radius: f32,
}

impl Default for Skin {
    fn default() -> Self {
        BUTTON
    }
}

impl Skin {
    /// A skin that looks the same whatever the pointer does: a sheet drawn
    /// like a widget's that isn't one.
    pub const fn still(look: Look) -> Skin {
        Skin {
            idle: look,
            hover: look,
            press: look,
            disabled: look,
            radius: RADIUS_CONTROL,
        }
    }

    /// The same looks, with corners of `radius` dp.
    pub const fn with_radius(self, radius: f32) -> Skin {
        Skin { radius, ..self }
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

    /// The pattern of the first of its looks that has one: what its
    /// pattern layer is printed with. Looks without one fade it out.
    pub fn pattern(&self) -> Option<crate::pattern::PatternFill> {
        [self.idle, self.hover, self.press, self.disabled]
            .iter()
            .find_map(|look| look.pattern)
    }

    pub(crate) fn border_radius(&self) -> BorderRadius {
        BorderRadius::all(px(self.radius))
    }

    /// The corners of the inside of the skin's frame, which Bevy rounds by
    /// the frame's corners less its width ([`EDGE_WIDTH`]): those of
    /// whatever fills the widget edge to edge, as its pattern does.
    pub(crate) fn inner_radius(&self) -> BorderRadius {
        BorderRadius::all(px((self.radius - EDGE_WIDTH).max(0.0)))
    }
}

pub(crate) struct SkinPlugin;

impl Plugin for SkinPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SkinEasing>()
            .register_type::<SkinEasing>()
            .register_type::<Skin>()
            .register_type::<SkinState>()
            .add_observer(animate::print_patterns)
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
        assert_eq!(BUTTON.look(VisualState::Disabled), BUTTON.disabled);
        assert_eq!(BUTTON.look(VisualState::Pressed), BUTTON.press);
        assert_eq!(BUTTON.look(VisualState::Hovered), BUTTON.hover);
        assert_eq!(BUTTON.look(VisualState::Idle), BUTTON.idle);
    }

    /// Under the pointer a widget lifts off the page; pressed, it settles
    /// lower than it rests; disabled, it lies flat.
    #[test]
    fn widgets_lift_under_the_pointer_and_settle_when_pressed() {
        for skin in [BUTTON, BUTTON_FORWARD, KEY, CHIP_OFF, CHIP_ON] {
            assert!(skin.hover.lift > skin.idle.lift, "{skin:?}");
            assert!(skin.press.lift < skin.idle.lift, "{skin:?}");
            assert_eq!(skin.disabled.lift, 0.0);
        }
    }
}
