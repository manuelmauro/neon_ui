//! [`NeonDots`]: a row of dots, one per step, the current one lit.

use bevy::{color::Mix, prelude::*};

use crate::theme::{Palette, Tint, tinted};

/// A row of dots, one per step, the current one long and lit: where a
/// player is in a short sequence, such as the pages of a tutorial.
///
/// The current step lives on the component: change `current` and the dots
/// follow. Set `position` to follow something continuous instead, such as
/// a [`Carousel`](crate::headless::Carousel)'s pan: between two dots, the
/// light spreads over both, as long and as lit as near the position each
/// is.
///
/// ```ignore
/// bsn! { @NeonDots { @count: 5, current: 0 } }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(NeonDotsProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonDots {
    /// The lit dot, counted from 0.
    pub current: usize,
    /// Where between the dots the light is, counted from 0, in place of
    /// `current`: a carousel's pan. Past either end (a carousel pulled past
    /// its first or last page) it stays on the end dot.
    pub position: Option<f32>,
}

impl NeonDots {
    /// How lit dot `index` is, 0 to 1: fully on the position, not at all a
    /// dot or more away. Not knowing how many dots there are, it doesn't
    /// keep a position past the last on the last dot, as the row does
    /// (see [`lit_of`](Self::lit_of)).
    pub fn lit(&self, index: usize) -> f32 {
        let at = self.position.unwrap_or(self.current as f32);
        (1.0 - (index as f32 - at).abs()).clamp(0.0, 1.0)
    }

    /// How lit dot `index` of a row of `count` is, as the row draws it: as
    /// [`lit`](Self::lit), but a position past either end (or not a
    /// number) lights the end dot fully.
    pub fn lit_of(&self, index: usize, count: usize) -> f32 {
        let last = count.saturating_sub(1) as f32;
        let at = self.position.unwrap_or(self.current as f32);
        let at = if at.is_nan() {
            0.0
        } else {
            at.clamp(0.0, last)
        };
        (1.0 - (index as f32 - at).abs()).clamp(0.0, 1.0)
    }
}

/// Props of a [`NeonDots`].
#[derive(Default)]
pub struct NeonDotsProps {
    /// How many dots there are.
    pub count: usize,
}

impl NeonDots {
    fn scene(props: NeonDotsProps) -> impl Scene {
        let dots: Vec<_> = (0..props.count)
            .map(|index| {
                let color = tinted(Tint::EDGE, BackgroundColor);
                bsn! {
                    Dot { index: {index} }
                    Node { width: px(6), height: px(6) }
                    @{color}
                }
            })
            .collect();
        bsn! {
            Node { justify_content: JustifyContent::Center, column_gap: px(5) }
            Children [ {dots} ]
        }
    }
}

/// One dot of a [`NeonDots`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct Dot {
    pub index: usize,
}

/// Lights the current dot of each new or changed row of dots.
pub(super) fn update_dots(
    rows: Query<(Entity, &NeonDots), Changed<NeonDots>>,
    children: Query<&Children>,
    mut dots: Query<(&Dot, &mut Node, &mut BackgroundColor)>,
    palette: Res<Palette>,
) {
    for (entity, row) in &rows {
        let count = children
            .iter_descendants(entity)
            .filter(|&part| dots.contains(part))
            .count();
        for part in children.iter_descendants(entity) {
            if let Ok((dot, mut node, mut color)) = dots.get_mut(part) {
                let lit = row.lit_of(dot.index, count);
                let width = px(6.0 + 8.0 * lit);
                if node.width != width {
                    node.width = width;
                }
                let fill = if lit >= 1.0 {
                    palette.pointer
                } else if lit <= 0.0 {
                    palette.edge
                } else {
                    palette.edge.mix(&palette.pointer, lit)
                };
                if color.0 != fill {
                    color.0 = fill;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wherever the position, the dots' light adds up to one dot's: past
    /// either end it stays on the end dot, whole.
    #[test]
    fn the_light_is_one_dot_wherever_the_position() {
        for position in [-1.5, -0.2, 0.0, 0.3, 1.0, 1.7, 2.0, 2.2, 9.0, f32::NAN] {
            let row = NeonDots {
                current: 0,
                position: Some(position),
            };
            let total: f32 = (0..3).map(|index| row.lit_of(index, 3)).sum();
            assert!((total - 1.0).abs() < 1e-6, "{position}: {total}");
        }
        let past = NeonDots {
            current: 0,
            position: Some(2.2),
        };
        assert_eq!(past.lit_of(2, 3), 1.0);
        let before = NeonDots {
            current: 0,
            position: Some(-0.2),
        };
        assert_eq!(before.lit_of(0, 3), 1.0);
    }
}
