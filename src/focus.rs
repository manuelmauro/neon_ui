//! Focus rings: a mint outline around what keyboard focus is on, shown
//! after keyboard navigation and hidden again by the pointer.

use bevy::{
    input_focus::{InputFocus, InputFocusVisible},
    platform::collections::HashSet,
    prelude::*,
    ui::UiSystems,
    ui_widgets::MenuFocusSystem,
};

use crate::theme::FOCUS_RING;

/// Shows a focus ring on this entity while it, or something inside it, has
/// keyboard focus. Put it on the part of a widget the ring should go around.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct FocusIndicator;

/// Shows a focus ring on this entity while keyboard focus is anywhere
/// inside it, for groups of controls such as a list.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct FocusWithinIndicator;

pub(crate) struct FocusPlugin;

impl Plugin for FocusPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<FocusIndicator>()
            .register_type::<FocusWithinIndicator>()
            .add_systems(
                PostUpdate,
                update_focus_rings
                    .after(MenuFocusSystem)
                    .in_set(UiSystems::Content),
            );
    }
}

fn ring() -> Outline {
    Outline {
        width: px(2),
        offset: px(3),
        color: FOCUS_RING,
    }
}

type Indicators<'w, 's> = Query<
    'w,
    's,
    (Entity, Has<FocusIndicator>, Has<FocusWithinIndicator>),
    Or<(With<FocusIndicator>, With<FocusWithinIndicator>)>,
>;

/// Outlines the indicators around the focused entity while focus is visible.
fn update_focus_rings(
    mut commands: Commands,
    focus: Res<InputFocus>,
    focus_visible: Res<InputFocusVisible>,
    indicators: Indicators,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    mut lit: Local<HashSet<Entity>>,
) {
    if !focus.is_changed() && !focus_visible.is_changed() {
        return;
    }
    lit.clear();
    if let Some(focused) = focus.get().filter(|_| focus_visible.0) {
        // The focused entity and its parts (a ring may go on a part, such as
        // a checkbox's box).
        let down = std::iter::once(focused).chain(children.iter_descendants(focused));
        lit.extend(down.filter(|&e| indicators.get(e).is_ok_and(|(_, on_self, _)| on_self)));
        // The groups around it.
        let up = std::iter::once(focused).chain(parents.iter_ancestors(focused));
        lit.extend(up.filter(|&e| indicators.get(e).is_ok_and(|(_, _, within)| within)));
    }
    for (entity, _, _) in &indicators {
        if lit.contains(&entity) {
            commands.entity(entity).insert(ring());
        } else {
            commands.entity(entity).remove::<Outline>();
        }
    }
}
