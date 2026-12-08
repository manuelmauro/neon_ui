//! [`NeonDots`]: a row of dots, one per step, the current one lit.

use bevy::prelude::*;

use crate::theme::{Palette, Tint, tinted};

/// A row of dots, one per step, the current one long and lit: where a
/// player is in a short sequence, such as the pages of a tutorial.
///
/// The current step lives on the component: change `current` and the dots
/// follow.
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
                    Node { width: px(8), height: px(8) }
                    @{color}
                }
            })
            .collect();
        bsn! {
            Node { justify_content: JustifyContent::Center, column_gap: px(6) }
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
                let current = dot.index == row.current;
                node.width = px(if current { 22.0 } else { 8.0 });
                color.0 = if current {
                    palette.pointer
                } else {
                    palette.edge
                };
            }
        }
    }
}
