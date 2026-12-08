//! [`NeonBar`]: a track filled to a value, with a glow.

use bevy::prelude::*;

use crate::theme::{Palette, Tint, tinted};

/// A bar filled to a value: a track, and a fill with a glow. The value
/// and colours live on the component, so change them and the bar follows
/// (a timer turning red near the end, say). Patch in a `Node` to size it;
/// the fill is as thick as the bar.
///
/// ```ignore
/// bsn! { @NeonBar { value: 0.4 } Node { width: percent(100), height: px(4) } }
/// ```
#[derive(SceneComponent, Clone, Debug, PartialEq, Reflect)]
#[scene(NeonBarProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonBar {
    /// How full the bar is, from 0 to 1.
    pub value: f32,
    /// The fill's colour.
    pub color: Tint,
    /// The fill's glow.
    pub glow: Tint,
}

impl Default for NeonBar {
    fn default() -> Self {
        Self {
            value: 0.0,
            color: Tint::POINTER,
            glow: Tint::GLOW_POINTER,
        }
    }
}

/// Props of a [`NeonBar`].
pub struct NeonBarProps {
    /// How far the glow spills around the fill.
    pub glow_radius: Val,
}

impl Default for NeonBarProps {
    fn default() -> Self {
        Self {
            glow_radius: px(10),
        }
    }
}

impl NeonBar {
    fn scene(props: NeonBarProps) -> impl Scene {
        let track = tinted(Tint::TRACK, BackgroundColor);
        // The bar's colours come with its first update.
        bsn! {
            Node { width: percent(100), height: px(8) }
            @{track}
            Children [
                Node { width: percent(0), height: percent(100) }
                BackgroundColor(Color::NONE)
                BoxShadow::new(Color::NONE, px(0), px(0), px(0), {props.glow_radius})
                BarFill
            ]
        }
    }
}

/// The filled part of a [`NeonBar`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct BarFill;

type BarFills<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Node,
        &'static mut BackgroundColor,
        &'static mut BoxShadow,
    ),
    With<BarFill>,
>;

/// Fills each new or changed bar to its value, in its colours.
pub(super) fn update_bars(
    bars: Query<(Entity, Ref<NeonBar>)>,
    children: Query<&Children>,
    mut fills: BarFills,
    palette: Res<Palette>,
) {
    for (entity, bar) in &bars {
        if !bar.is_changed() && !palette.is_changed() {
            continue;
        }
        for part in children.iter_descendants(entity) {
            if let Ok((mut node, mut color, mut shadow)) = fills.get_mut(part) {
                node.width = percent(bar.value.clamp(0.0, 1.0) * 100.0);
                color.0 = bar.color.resolve(&palette);
                if let Some(style) = shadow.0.first_mut() {
                    style.color = bar.glow.resolve(&palette);
                }
            }
        }
    }
}
