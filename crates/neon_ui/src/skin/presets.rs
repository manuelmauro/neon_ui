//! The kit's skins and looks: menu rows, keys, toggles and the disabled
//! look they share.

use bevy::prelude::*;

use super::{GLOW_RADIUS, Look, Skin};
use crate::theme::Tint;

/// A widget that can't be used right now: faded, flat and still.
pub const DISABLED: Look = Look {
    fill: Tint::FILL_IDLE,
    fill_gradient: None,
    edge: Tint::EDGE_FAINT,
    stripe: Tint::CHROME_DIM,
    text: Tint::TEXT_FAINT,
    glow: Tint::NO_GLOW,
    glow_radius: GLOW_RADIUS,
    glow_spread: 0.0,
    nudge: Vec2::new(0.0, 0.0),
};

const ROW_HOVER: Look = Look {
    fill: Tint::FILL_HOVER,
    fill_gradient: None,
    edge: Tint::POINTER,
    stripe: Tint::POINTER,
    text: Tint::POINTER,
    glow: Tint::GLOW_POINTER,
    glow_radius: GLOW_RADIUS,
    glow_spread: 0.0,
    nudge: Vec2::new(5.0, 0.0),
};

/// A menu entry: a chrome outline, lit in the pointer's colour and nudged
/// right under the pointer.
pub const ROW: Skin = Skin {
    idle: Look {
        fill: Tint::FILL_IDLE,
        fill_gradient: None,
        edge: Tint::EDGE,
        stripe: Tint::CHROME,
        text: Tint::CHROME,
        glow: Tint::NO_GLOW,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
    hover: ROW_HOVER,
    press: Look {
        fill: Tint::FILL_PRESS,
        ..ROW_HOVER
    },
    disabled: DISABLED,
};

/// The action a screen leads to: a slab in the forward colour.
pub const ROW_ACCENT: Skin = Skin {
    idle: Look {
        fill: Tint::FORWARD,
        fill_gradient: None,
        edge: Tint::FORWARD,
        stripe: Tint::FORWARD,
        text: Tint::INK,
        glow: Tint::GLOW_FORWARD,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
    hover: Look {
        fill: Tint::POINTER,
        fill_gradient: None,
        edge: Tint::POINTER,
        stripe: Tint::POINTER,
        text: Tint::INK,
        glow: Tint::GLOW_POINTER,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(5.0, 0.0),
    },
    press: Look {
        fill: Tint::POINTER_PRESS,
        fill_gradient: None,
        edge: Tint::POINTER,
        stripe: Tint::POINTER,
        text: Tint::INK,
        glow: Tint::GLOW_POINTER,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(5.0, 0.0),
    },
    disabled: DISABLED,
};

/// A menu entry that is the one chosen: in the forward colour, still lit
/// and nudged under the pointer.
pub const ROW_SELECTED: Skin = Skin {
    idle: Look {
        fill: Tint::FORWARD_SOFT,
        fill_gradient: None,
        edge: Tint::FORWARD,
        stripe: Tint::FORWARD,
        text: Tint::FORWARD,
        glow: Tint::NO_GLOW,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
    hover: Look {
        fill: Tint::FORWARD_SOFT,
        fill_gradient: None,
        edge: Tint::FORWARD,
        stripe: Tint::FORWARD,
        text: Tint::FORWARD,
        glow: Tint::GLOW_POINTER,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(5.0, 0.0),
    },
    press: Look {
        fill: Tint::FILL_PRESS,
        fill_gradient: None,
        edge: Tint::FORWARD,
        stripe: Tint::FORWARD,
        text: Tint::FORWARD,
        glow: Tint::GLOW_POINTER,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(5.0, 0.0),
    },
    disabled: DISABLED,
};

/// A row drawn like a menu entry that isn't one, such as a choice with
/// nothing to choose: muted, and still under the pointer. Spawn it without
/// [`interactive`](super::interactive), so it takes no focus and shows no pointer cursor.
pub const ROW_INERT: Skin = Skin::still(Look {
    fill: Tint::FILL_IDLE,
    fill_gradient: None,
    edge: Tint::EDGE_FAINT,
    stripe: Tint::CHROME_DIM,
    text: Tint::TEXT_MUTED,
    glow: Tint::NO_GLOW,
    glow_radius: GLOW_RADIUS,
    glow_spread: 0.0,
    nudge: Vec2::new(0.0, 0.0),
});

/// A small square control (steppers, pagination): lights up, doesn't move.
pub const KEY: Skin = Skin {
    idle: ROW.idle,
    hover: Look {
        nudge: Vec2::new(0.0, 0.0),
        ..ROW.hover
    },
    press: Look {
        nudge: Vec2::new(0.0, 0.0),
        ..ROW.press
    },
    disabled: DISABLED,
};

/// A key with no frame until touched: a light control beside content that
/// has other ways in, as a pager's arrows beside a list that swipes.
pub const KEY_QUIET: Skin = Skin {
    idle: Look {
        fill: Tint::NONE,
        fill_gradient: None,
        edge: Tint::NONE,
        stripe: Tint::NONE,
        text: Tint::CHROME,
        glow: Tint::NO_GLOW,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
    hover: KEY.hover,
    press: KEY.press,
    disabled: Look {
        fill: Tint::NONE,
        edge: Tint::NONE,
        stripe: Tint::NONE,
        ..DISABLED
    },
};

/// A checked checkbox.
pub const TOGGLE_ON: Skin = Skin {
    idle: Look {
        fill: Tint::POINTER_SOFT,
        fill_gradient: None,
        edge: Tint::POINTER.with_alpha(0.35),
        stripe: Tint::POINTER,
        text: Tint::TEXT,
        glow: Tint::NO_GLOW,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
    hover: KEY.hover,
    press: KEY.press,
    // Locked, a checked control still shows that it is checked, dimmed.
    disabled: Look {
        fill: Tint::POINTER_SOFT.with_alpha(0.12),
        fill_gradient: None,
        edge: Tint::POINTER.with_alpha(0.15),
        stripe: Tint::POINTER.with_alpha(0.45),
        text: Tint::TEXT_MUTED,
        glow: Tint::NO_GLOW,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
};

/// An unchecked checkbox.
pub const TOGGLE_OFF: Skin = Skin {
    idle: Look {
        fill: Tint::FILL_IDLE,
        fill_gradient: None,
        edge: Tint::EDGE_FAINT,
        stripe: Tint::CHROME_DIM,
        text: Tint::TEXT_MUTED,
        glow: Tint::NO_GLOW,
        glow_radius: GLOW_RADIUS,
        glow_spread: 0.0,
        nudge: Vec2::new(0.0, 0.0),
    },
    hover: KEY.hover,
    press: KEY.press,
    disabled: DISABLED,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        skin::Shade,
        theme::{Palette, neon::*, rgb, rgba},
    };

    /// The neon palette draws the kit's skins in the colours they had as
    /// constants, before the palette: a game on the default palette looks
    /// as it did.
    #[test]
    fn the_neon_palette_keeps_the_skins_colours() {
        let look = |fill, edge, stripe, text, glow, nudge: f32| Shade {
            fill,
            fill_end: fill,
            fill_angle: LinearGradient::TO_BOTTOM,
            edge,
            stripe,
            text,
            glow,
            glow_radius: 12.0,
            glow_spread: 0.0,
            nudge: Vec2::new(nudge, 0.0),
        };
        let no_glow = rgba(157, 123, 255, 0.0);
        let row_hover = look(FILL_HOVER, MINT, MINT, MINT, GLOW_MINT, 5.0);
        let disabled = look(FILL_IDLE, EDGE_FAINT, VIOLET_DIM, TEXT_FAINT, no_glow, 0.0);
        let cases = [
            (
                ROW.idle,
                look(FILL_IDLE, EDGE, VIOLET, VIOLET, no_glow, 0.0),
            ),
            (ROW.hover, row_hover),
            (
                ROW.press,
                Shade {
                    fill: FILL_PRESS,
                    fill_end: FILL_PRESS,
                    ..row_hover
                },
            ),
            (ROW.disabled, disabled),
            (
                ROW_ACCENT.idle,
                look(MAGENTA, MAGENTA, MAGENTA, INK, GLOW_MAGENTA, 0.0),
            ),
            (
                ROW_ACCENT.hover,
                look(MINT, MINT, MINT, INK, GLOW_MINT, 5.0),
            ),
            (
                ROW_ACCENT.press,
                look(rgb(60, 200, 150), MINT, MINT, INK, GLOW_MINT, 5.0),
            ),
            (
                KEY.hover,
                Shade {
                    nudge: Vec2::new(0.0, 0.0),
                    ..row_hover
                },
            ),
            (
                KEY.press,
                Shade {
                    fill: FILL_PRESS,
                    fill_end: FILL_PRESS,
                    nudge: Vec2::new(0.0, 0.0),
                    ..row_hover
                },
            ),
            (
                TOGGLE_ON.idle,
                look(
                    rgb(12, 34, 34),
                    rgba(94, 255, 196, 0.35),
                    MINT,
                    TEXT,
                    no_glow,
                    0.0,
                ),
            ),
            (
                TOGGLE_OFF.idle,
                look(FILL_IDLE, EDGE_FAINT, VIOLET_DIM, TEXT_MUTED, no_glow, 0.0),
            ),
        ];
        for (i, (skin, was)) in cases.into_iter().enumerate() {
            assert_eq!(skin.resolve(&Palette::NEON), was, "case {i}");
        }
    }
}
