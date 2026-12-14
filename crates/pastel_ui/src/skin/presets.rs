//! The kit's skins, all of palette roles, so they follow the game's
//! [`Palette`](crate::theme::Palette).

use super::{Look, Skin};
use crate::{
    pattern::{Pattern, PatternFill},
    theme::{RADIUS_CONTROL, RADIUS_PILL, Tint},
};

/// The look every kit skin has while disabled: flat on the page, its ink
/// faded, its frame barely there.
pub const DISABLED: Look = Look {
    fill: Tint::CARD_DEEP,
    pattern: None,
    edge: Tint::EDGE_FAINT,
    text: Tint::TEXT_FAINT,
    mark: Tint::TEXT_FAINT,
    shadow: Tint::NO_SHADOW,
    lift: 0.0,
    tilt: 0.0,
};

/// A button on a card: card paper in an ink frame, lifting under the
/// pointer into a mint wash printed with dots.
pub const BUTTON: Skin = Skin {
    idle: Look {
        fill: Tint::CARD,
        pattern: None,
        edge: Tint::EDGE,
        text: Tint::TEXT,
        mark: Tint::CHROME,
        shadow: Tint::SHADOW,
        lift: 2.0,
        tilt: 0.0,
    },
    hover: Look {
        fill: Tint::POINTER_WASH,
        pattern: Some(PatternFill::new(Pattern::Dots, Tint::POINTER.with_alpha(0.16)).scaled(12.0)),
        edge: Tint::POINTER,
        text: Tint::TEXT,
        mark: Tint::POINTER,
        shadow: Tint::SHADOW,
        lift: 4.0,
        tilt: -0.8,
    },
    press: Look {
        fill: Tint::POINTER_PRESS,
        pattern: Some(PatternFill::new(Pattern::Dots, Tint::POINTER.with_alpha(0.22)).scaled(12.0)),
        edge: Tint::POINTER,
        text: Tint::TEXT,
        mark: Tint::POINTER,
        shadow: Tint::SHADOW,
        lift: 0.5,
        tilt: 0.0,
    },
    disabled: DISABLED,
    radius: RADIUS_CONTROL,
};

const FORWARD_IDLE: Look = Look {
    fill: Tint::FORWARD_WASH,
    pattern: Some(PatternFill::new(Pattern::Stripes, Tint::FORWARD.with_alpha(0.08)).scaled(20.0)),
    edge: Tint::FORWARD,
    text: Tint::TEXT,
    mark: Tint::FORWARD,
    shadow: Tint::SHADOW,
    lift: 2.5,
    tilt: 0.0,
};

/// The way forward (play, continue, confirm): a rose wash printed with
/// candy stripes, in a rose frame.
pub const BUTTON_FORWARD: Skin = Skin {
    idle: FORWARD_IDLE,
    hover: Look {
        pattern: Some(
            PatternFill::new(Pattern::Stripes, Tint::FORWARD.with_alpha(0.16)).scaled(20.0),
        ),
        lift: 5.0,
        tilt: 0.8,
        ..FORWARD_IDLE
    },
    press: Look {
        pattern: Some(
            PatternFill::new(Pattern::Stripes, Tint::FORWARD.with_alpha(0.24)).scaled(20.0),
        ),
        lift: 0.5,
        tilt: 0.0,
        ..FORWARD_IDLE
    },
    disabled: DISABLED,
    radius: RADIUS_PILL,
};

/// A round key: a stepper's − and +.
pub const KEY: Skin = BUTTON.with_radius(RADIUS_PILL);

const QUIET_IDLE: Look = Look {
    fill: Tint::NONE,
    pattern: None,
    edge: Tint::NONE,
    text: Tint::TEXT_MUTED,
    mark: Tint::TEXT_MUTED,
    shadow: Tint::NO_SHADOW,
    lift: 0.0,
    tilt: 0.0,
};

/// A control that is only ink until the pointer comes: a pager's arrows.
pub const QUIET: Skin = Skin {
    idle: QUIET_IDLE,
    hover: Look {
        fill: Tint::POINTER_WASH,
        text: Tint::TEXT,
        mark: Tint::POINTER,
        ..QUIET_IDLE
    },
    press: Look {
        fill: Tint::POINTER_PRESS,
        text: Tint::TEXT,
        mark: Tint::POINTER,
        ..QUIET_IDLE
    },
    disabled: Look {
        fill: Tint::NONE,
        edge: Tint::NONE,
        ..DISABLED
    },
    radius: RADIUS_PILL,
};

/// An option not chosen, or a box not checked: card paper in an ink frame.
pub const CHIP_OFF: Skin = Skin {
    idle: Look {
        lift: 1.0,
        ..BUTTON.idle
    },
    hover: Look {
        lift: 3.0,
        tilt: 0.0,
        ..BUTTON.hover
    },
    press: Look {
        lift: 0.0,
        ..BUTTON.press
    },
    disabled: DISABLED,
    radius: RADIUS_PILL,
};

const CHIP_ON_IDLE: Look = Look {
    fill: Tint::CHROME_WASH,
    pattern: Some(PatternFill::new(Pattern::Gingham, Tint::CHROME.with_alpha(0.12)).scaled(10.0)),
    edge: Tint::CHROME,
    text: Tint::TEXT,
    mark: Tint::CHROME,
    shadow: Tint::SHADOW,
    lift: 1.0,
    tilt: 0.0,
};

/// An option chosen, or a box checked: a lavender wash printed with
/// gingham, in the chrome's ink.
pub const CHIP_ON: Skin = Skin {
    idle: CHIP_ON_IDLE,
    hover: Look {
        lift: 3.0,
        ..CHIP_ON_IDLE
    },
    press: Look {
        lift: 0.0,
        ..CHIP_ON_IDLE
    },
    disabled: Look {
        pattern: Some(
            PatternFill::new(Pattern::Gingham, Tint::TEXT_FAINT.with_alpha(0.10)).scaled(10.0),
        ),
        ..DISABLED
    },
    radius: RADIUS_PILL,
};
