//! The surfaces everything is laid on: the [`paper`] of a screen and the
//! [`card`]s on it, and the corners they are cut with.

use bevy::prelude::*;

use super::{Tint, themed, tinted};
use crate::pattern::{Pattern, PatternFill, pattern_layer};

/// Corners of controls: soft, never sharp.
pub const RADIUS_CONTROL: f32 = 14.0;
/// Corners of cards and modals.
pub const RADIUS_CARD: f32 = 20.0;
/// Fully round ends, for pills and chips.
pub const RADIUS_PILL: f32 = 9999.0;

/// A screen's paper: the palette's paper with a faint grain, filling its
/// parent, or the window as a UI root. Usually under
/// [`screen_root`](crate::containers::screen_root). It doesn't grow with
/// its content, so put what may not fit in a
/// [`PastelScroll`](crate::scroll::PastelScroll).
pub fn paper() -> impl Scene {
    let background = tinted(Tint::PAPER, BackgroundColor);
    bsn! {
        Node {
            width: percent(100),
            height: percent(100),
            // Bevy lays roots out in a grid whose tracks grow to their
            // contents' minimum size, and 100% is of those tracks. With no
            // minimum, a paper that is a root stays the window's size.
            min_width: px(0),
            min_height: px(0),
        }
        @{background}
        Children [
            @pattern_layer(
                PatternFill::new(Pattern::Grain, Tint::TEXT.with_alpha(0.05)).scaled(48.0),
                BorderRadius::ZERO,
            )
        ]
    }
}

/// A card: a sheet of the palette's card paper with soft corners and a
/// faint frame, lifted off the page on a soft shadow.
pub fn card() -> impl Scene {
    let fill = tinted(Tint::CARD, BackgroundColor);
    let border = tinted(Tint::EDGE_FAINT, BorderColor::all);
    let shadow = themed(|p| BoxShadow::new(p.shadow, px(0), px(4), px(0), px(16)));
    bsn! {
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Stretch,
            padding: UiRect::all(px(20)),
            row_gap: px(12),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(RADIUS_CARD)),
        }
        @{fill}
        @{border}
        @{shadow}
    }
}
