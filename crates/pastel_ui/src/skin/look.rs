//! What a skin is made of: the [`Look`] of a widget in one state, and the
//! [`Shade`] a look resolves to under a palette.

use bevy::{color::Mix, prelude::*};

use crate::{
    pattern::PatternFill,
    theme::{Palette, Tint},
};

/// The width of a skinned widget's ink frame, in dp.
pub const EDGE_WIDTH: f32 = 1.5;

/// How a widget looks in one interaction state.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct Look {
    pub fill: Tint,
    /// A pattern printed over the fill, inside the corners. A look
    /// without one fades out the pattern printed before it, and a widget
    /// put on in such a look is printed with the first its skin's looks
    /// have, in no ink.
    pub pattern: Option<PatternFill>,
    /// The thin ink frame.
    pub edge: Tint,
    /// Text anywhere inside the widget, except under
    /// [`OwnTextColor`](super::OwnTextColor) or another skinned widget.
    pub text: Tint,
    /// Marks inside the widget ([`SkinMark`](super::SkinMark)): a check, a
    /// chevron.
    pub mark: Tint,
    /// The shadow it casts on the page.
    pub shadow: Tint,
    /// How far it lifts off the page, in dp: it rises half as far, and
    /// its shadow falls and softens with it. 0 lies flat.
    pub lift: f32,
    /// How far it turns, in degrees, clockwise: a card picked up isn't
    /// held quite straight.
    pub tilt: f32,
}

impl Look {
    /// The colours of this look under `palette`.
    pub fn resolve(&self, palette: &Palette) -> Shade {
        Shade {
            fill: self.fill.resolve(palette),
            pattern: self
                .pattern
                .map_or(Color::NONE, |pattern| pattern.ink.resolve(palette)),
            edge: self.edge.resolve(palette),
            text: self.text.resolve(palette),
            mark: self.mark.resolve(palette),
            shadow: self.shadow.resolve(palette),
            lift: self.lift,
            tilt: self.tilt,
        }
    }
}

/// A [`Look`] under a [`Palette`]: what is on screen.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct Shade {
    pub fill: Color,
    /// The pattern's ink: transparent for a look without one.
    pub pattern: Color,
    pub edge: Color,
    pub text: Color,
    pub mark: Color,
    pub shadow: Color,
    pub lift: f32,
    pub tilt: f32,
}

impl Shade {
    /// `t` of the way to `other`, and its lift and tilt `motion_t` of the
    /// way.
    pub(super) fn mix(&self, other: &Shade, t: f32, motion_t: f32) -> Shade {
        // A pattern fading in or out keeps its colour and fades its alpha.
        let pattern_from = if self.pattern.alpha() == 0.0 {
            other.pattern.with_alpha(0.0)
        } else {
            self.pattern
        };
        let pattern_to = if other.pattern.alpha() == 0.0 {
            self.pattern.with_alpha(0.0)
        } else {
            other.pattern
        };
        Shade {
            fill: self.fill.mix(&other.fill, t),
            pattern: pattern_from.mix(&pattern_to, t),
            edge: self.edge.mix(&other.edge, t),
            text: self.text.mix(&other.text, t),
            mark: self.mark.mix(&other.mark, t),
            shadow: self.shadow.mix(&other.shadow, motion_t),
            lift: self.lift.lerp(other.lift, motion_t),
            tilt: self.tilt.lerp(other.tilt, motion_t),
        }
    }

    pub(super) fn distance(&self, other: &Shade) -> f32 {
        let color = |a: Color, b: Color| {
            let (a, b) = (a.to_linear().to_vec4(), b.to_linear().to_vec4());
            (a - b).abs().max_element()
        };
        // A pattern's colour doesn't count where it doesn't show.
        let premultiplied = |c: Color| {
            let c = c.to_linear();
            Color::LinearRgba(LinearRgba::new(
                c.red * c.alpha,
                c.green * c.alpha,
                c.blue * c.alpha,
                c.alpha,
            ))
        };
        color(self.fill, other.fill)
            .max(color(
                premultiplied(self.pattern),
                premultiplied(other.pattern),
            ))
            .max(color(self.edge, other.edge))
            .max(color(self.text, other.text))
            .max(color(self.mark, other.mark))
            .max(color(self.shadow, other.shadow))
            .max((self.lift - other.lift).abs() / 100.0)
            .max((self.tilt - other.tilt).abs() / 100.0)
    }

    /// The shadow it casts: lower and softer the higher it lifts.
    pub fn box_shadow(&self) -> ShadowStyle {
        ShadowStyle {
            color: self.shadow,
            x_offset: px(0),
            y_offset: px(1.0 + self.lift),
            spread_radius: px(0),
            blur_radius: px(2.0 + 3.0 * self.lift),
        }
    }

    /// Where it sits: risen half its lift, turned by its tilt.
    pub fn transform(&self) -> UiTransform {
        UiTransform {
            translation: Val2::px(0.0, -self.lift / 2.0),
            rotation: Rot2::degrees(self.tilt),
            ..default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::BUTTON;

    /// A pattern fading out keeps its colour on the way, rather than
    /// passing through black.
    #[test]
    fn a_pattern_fades_in_its_own_colour() {
        let palette = Palette::PASTEL;
        let (plain, printed) = (
            BUTTON.idle.resolve(&palette),
            BUTTON.hover.resolve(&palette),
        );
        assert_eq!(plain.pattern, Color::NONE);
        let halfway = printed.mix(&plain, 0.5, 0.5).pattern;
        let ink = printed.pattern;
        assert!((halfway.alpha() - ink.alpha() / 2.0).abs() < 1e-4);
        let (a, b) = (halfway.to_srgba(), ink.to_srgba());
        assert!((a.red - b.red).abs() < 1e-4 && (a.green - b.green).abs() < 1e-4);
    }

    /// A pattern faded all the way out is as good as none, so a widget
    /// easing to a look without one settles.
    #[test]
    fn a_faded_pattern_is_no_pattern() {
        let palette = Palette::PASTEL;
        let plain = BUTTON.idle.resolve(&palette);
        let faded = Shade {
            pattern: BUTTON.hover.resolve(&palette).pattern.with_alpha(0.0),
            ..plain
        };
        assert_eq!(faded.distance(&plain), 0.0);
    }

    /// The higher a widget lifts, the further below and the softer its
    /// shadow, and the higher it sits.
    #[test]
    fn lifting_lowers_and_softens_the_shadow() {
        let shade = |lift| Shade {
            lift,
            ..BUTTON.idle.resolve(&Palette::PASTEL)
        };
        let (low, high) = (shade(1.0), shade(4.0));
        let (ls, hs) = (low.box_shadow(), high.box_shadow());
        assert!(matches!((ls.y_offset, hs.y_offset), (Val::Px(a), Val::Px(b)) if a < b));
        assert!(matches!((ls.blur_radius, hs.blur_radius), (Val::Px(a), Val::Px(b)) if a < b));
        assert_eq!(high.transform().translation, Val2::px(0.0, -2.0));
    }
}
