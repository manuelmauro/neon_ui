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
    /// `current`: a carousel's pan.
    pub position: Option<f32>,
}

impl NeonDots {
    /// How lit dot `index` is, 0 to 1: fully on the position, not at all a
    /// dot or more away.
    pub fn lit(&self, index: usize) -> f32 {
        let at = self.position.unwrap_or(self.current as f32);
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
        for part in children.iter_descendants(entity) {
            if let Ok((dot, mut node, mut color)) = dots.get_mut(part) {
                let lit = row.lit(dot.index);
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
