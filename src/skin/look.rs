//! What a skin is made of: the [`Look`] of a widget in one state, its
//! [`FillGradient`], the [`Shade`] a look resolves to under a palette, and
//! the frame and glow sizes the kit's looks share.

use bevy::{color::Mix, prelude::*};

use crate::theme::{Palette, Tint};

/// How a widget looks in one interaction state.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct Look {
    pub fill: Tint,
    /// Fills with a two-stop gradient from [`Look::fill`] instead of with
    /// it alone. A skin with a gradient in any of its looks draws every
    /// look with one ([`BackgroundGradient`], over a clear
    /// [`BackgroundColor`]): a look without is a gradient from its fill to
    /// itself. A widget given another skin later gains or loses its
    /// gradient with it, so a game may swap flat and gradient skins freely.
    pub fill_gradient: Option<FillGradient>,
    /// The hairline frame.
    pub edge: Tint,
    /// The thick stripe on the left edge.
    pub stripe: Tint,
    /// Text anywhere inside the widget, except under [`OwnTextColor`](super::OwnTextColor) or
    /// another skinned widget.
    pub text: Tint,
    pub glow: Tint,
    /// How far the glow spills around the widget, blurred, in logical
    /// pixels (a CSS `box-shadow`'s blur radius); the kit's looks use
    /// [`GLOW_RADIUS`].
    pub glow_radius: f32,
    /// How far the glow reaches out before it starts to blur, in logical
    /// pixels (a CSS `box-shadow`'s spread radius); 0 in the kit's looks.
    pub glow_spread: f32,
    /// How far the widget slides, in logical pixels: right and down.
    pub nudge: Vec2,
}

/// A fill that runs from a [`Look::fill`] to another colour, across the
/// widget.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct FillGradient {
    /// The colour the fill runs to.
    pub end: Tint,
    /// Which way it runs, as a [`LinearGradient::angle`]: clockwise from
    /// up, in radians.
    pub angle: f32,
}

impl FillGradient {
    /// From the fill at the top to `end` at the bottom.
    pub const fn to_bottom(end: Tint) -> FillGradient {
        FillGradient {
            end,
            angle: LinearGradient::TO_BOTTOM,
        }
    }

    /// From the fill on the left to `end` on the right.
    pub const fn to_right(end: Tint) -> FillGradient {
        FillGradient {
            end,
            angle: LinearGradient::TO_RIGHT,
        }
    }
}

impl Look {
    /// The colours of this look under `palette`.
    pub fn resolve(&self, palette: &Palette) -> Shade {
        let fill = self.fill.resolve(palette);
        Shade {
            fill,
            fill_end: self
                .fill_gradient
                .map_or(fill, |gradient| gradient.end.resolve(palette)),
            fill_angle: self
                .fill_gradient
                .map_or(LinearGradient::TO_BOTTOM, |gradient| gradient.angle),
            edge: self.edge.resolve(palette),
            stripe: self.stripe.resolve(palette),
            text: self.text.resolve(palette),
            glow: self.glow.resolve(palette),
            glow_radius: self.glow_radius,
            glow_spread: self.glow_spread,
            nudge: self.nudge,
        }
    }
}

/// A [`Look`] under a [`Palette`]: the colours on screen.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct Shade {
    pub fill: Color,
    /// Where the fill's gradient ends: [`Shade::fill`] for a flat fill.
    pub fill_end: Color,
    pub fill_angle: f32,
    pub edge: Color,
    pub stripe: Color,
    pub text: Color,
    pub glow: Color,
    pub glow_radius: f32,
    pub glow_spread: f32,
    pub nudge: Vec2,
}

impl Shade {
    /// `t` of the way to `other`, and its glow `glow_t` of the way.
    pub(super) fn mix(&self, other: &Shade, t: f32, glow_t: f32) -> Shade {
        Shade {
            fill: self.fill.mix(&other.fill, t),
            fill_end: self.fill_end.mix(&other.fill_end, t),
            // Which way a gradient runs doesn't ease.
            fill_angle: other.fill_angle,
            edge: self.edge.mix(&other.edge, t),
            stripe: self.stripe.mix(&other.stripe, t),
            text: self.text.mix(&other.text, t),
            glow: self.glow.mix(&other.glow, glow_t),
            glow_radius: self.glow_radius.lerp(other.glow_radius, glow_t),
            glow_spread: self.glow_spread.lerp(other.glow_spread, glow_t),
            nudge: self.nudge + (other.nudge - self.nudge) * t,
        }
    }

    pub(super) fn distance(&self, other: &Shade) -> f32 {
        let color = |a: Color, b: Color| {
            let (a, b) = (a.to_linear().to_vec4(), b.to_linear().to_vec4());
            (a - b).abs().max_element()
        };
        color(self.fill, other.fill)
            .max(color(self.fill_end, other.fill_end))
            .max((self.fill_angle - other.fill_angle).abs())
            .max(color(self.edge, other.edge))
            .max(color(self.stripe, other.stripe))
            .max(color(self.text, other.text))
            .max(color(self.glow, other.glow))
            .max((self.glow_radius - other.glow_radius).abs() / 100.0)
            .max((self.glow_spread - other.glow_spread).abs() / 100.0)
            .max((self.nudge - other.nudge).abs().max_element() / 100.0)
    }
}

/// How far the kit's looks glow, in logical pixels: [`Look::glow_radius`].
pub const GLOW_RADIUS: f32 = 22.0;

/// Border widths of a skinned frame: hairlines, and the thick stripe on
/// the left.
pub const STRIPE_BORDER: UiRect =
    UiRect::new(Val::Px(3.0), Val::Px(1.0), Val::Px(1.0), Val::Px(1.0));

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::ROW;

    /// A look nudged away eases back towards where the other look sits,
    /// not further out.
    #[test]
    fn a_nudge_eases_back_as_well_as_out() {
        let palette = Palette::NEON;
        let (out, home) = (ROW.hover.resolve(&palette), ROW.idle.resolve(&palette));
        assert_eq!(out.nudge, Vec2::new(10.0, 0.0));
        assert_eq!(out.mix(&home, 0.5, 0.5).nudge, Vec2::new(5.0, 0.0));
        assert_eq!(out.mix(&home, 1.0, 1.0).nudge, home.nudge);
    }

    /// How far apart two looks are is their largest difference: a colour
    /// channel as it is, the glow's radius and spread and the nudge per
    /// 100px.
    #[test]
    fn looks_are_as_far_apart_as_their_largest_difference() {
        let base = Shade {
            glow_radius: 10.0,
            glow_spread: 10.0,
            nudge: Vec2::new(10.0, 10.0),
            ..ROW.idle.resolve(&Palette::NEON)
        };
        let apart = |a: &Shade, b: &Shade, by: f32| {
            let distance = a.distance(b);
            assert!((distance - by).abs() < 1e-6, "{distance} is not {by}");
        };
        apart(
            &base,
            &Shade {
                glow_radius: 60.0,
                ..base
            },
            0.5,
        );
        apart(
            &base,
            &Shade {
                glow_spread: 60.0,
                ..base
            },
            0.5,
        );
        apart(
            &base,
            &Shade {
                nudge: Vec2::new(60.0, 10.0),
                ..base
            },
            0.5,
        );
        let black = Shade {
            fill: Color::linear_rgb(0.0, 0.0, 0.0),
            ..base
        };
        let red = Shade {
            fill: Color::linear_rgb(0.25, 0.0, 0.0),
            ..base
        };
        apart(&black, &red, 0.25);
    }
}
