//! [`NeonStat`]: a large value with a small caption.

use bevy::prelude::*;

use crate::theme::{self, Tint};

/// A large value with a small caption: "3-BACK" over "BEST LEVEL", or, with
/// `caption_above`, "ROUND" over "4/24". Centred; patch in a `Node` with
/// other `align_items` to line it up on a side.
///
/// The value lives on the component: change `value` and the text follows.
///
/// ```ignore
/// bsn! { @NeonStat { value: {"3-BACK".to_string()}, @caption: "BEST LEVEL" } }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(NeonStatProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonStat {
    pub value: String,
}

/// Props of a [`NeonStat`].
pub struct NeonStatProps {
    pub caption: String,
    /// The caption over the value instead of under it.
    pub caption_above: bool,
    /// The value's size.
    pub size: FontSize,
    /// The value's colour.
    pub color: Tint,
}

impl Default for NeonStatProps {
    fn default() -> Self {
        Self {
            caption: String::new(),
            caption_above: false,
            size: theme::FONT_XL,
            color: Tint::TEXT,
        }
    }
}

impl NeonStat {
    fn scene(props: NeonStatProps) -> impl Scene {
        let direction = if props.caption_above {
            FlexDirection::ColumnReverse
        } else {
            FlexDirection::Column
        };
        bsn! {
            Node {
                flex_direction: direction,
                align_items: AlignItems::Center,
                row_gap: px(2),
            }
            Children [
                @theme::display("", props.size, props.color)
                StatValue
                --
                @theme::caption(props.caption)
            ]
        }
    }
}

/// The value text of a [`NeonStat`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct StatValue;

/// Writes each new or changed stat's value.
pub(super) fn update_stats(
    stats: Query<(Entity, &NeonStat), Changed<NeonStat>>,
    children: Query<&Children>,
    mut values: Query<&mut Text, With<StatValue>>,
) {
    for (entity, stat) in &stats {
        for part in children.iter_descendants(entity) {
            if let Ok(mut text) = values.get_mut(part) {
                text.0.clone_from(&stat.value);
            }
        }
    }
}
