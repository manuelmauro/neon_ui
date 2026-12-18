//! Focus rings: an outline around what keyboard focus is on, shown after
//! keyboard navigation and hidden again by the pointer. The kit sets how it
//! looks ([`FocusRing`]); neon draws it in the pointer's colour.

use crate::schedule::UiPhase;
use bevy::{
    input_focus::{InputFocus, InputFocusVisible},
    platform::collections::HashSet,
    prelude::*,
};

use crate::popup::UiTree;

/// Shows a focus ring on this entity while it, or something inside it, has
/// keyboard focus. Put it on the part of a widget the ring should go around.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct FocusIndicator;

/// Shows a focus ring on this entity while keyboard focus is anywhere
/// inside it, for groups of controls such as a list. Inside it is what is
/// under it, popups included (see [`PopupOf`](crate::popup::PopupOf)): a
/// group keeps its ring while focus is in the open list of a dropdown in
/// it.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct FocusWithinIndicator;

/// How focus rings look. A kit keeps it in step with its palette; insert
/// your own to change it.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default, PartialEq)]
pub struct FocusRing {
    pub width: Val,
    /// How far out from the widget the ring is drawn.
    pub offset: Val,
    pub color: Color,
}

impl Default for FocusRing {
    fn default() -> Self {
        Self {
            width: px(2),
            offset: px(3),
            color: Color::srgb(0.25, 0.55, 1.0),
        }
    }
}

impl FocusRing {
    fn outline(&self) -> Outline {
        Outline {
            width: self.width,
            offset: self.offset,
            color: self.color,
        }
    }
}

/// The systems in [`UiPhase::FocusRings`] that let go of focus that can't
/// stay where it is (under a fade, on a page off the keys), which the
/// rings follow, so no ring is drawn round focus let go in that frame.
/// The one ordering inside a phase between systems of different modules.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LetGoOfFocus;

pub(crate) struct FocusPlugin;

impl Plugin for FocusPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FocusRing>()
            .register_type::<FocusRing>()
            .register_type::<FocusIndicator>()
            .register_type::<FocusWithinIndicator>()
            .add_systems(
                PostUpdate,
                update_focus_rings
                    .in_set(UiPhase::FocusRings)
                    .after(LetGoOfFocus),
            );
    }
}

type Indicators<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Has<FocusIndicator>,
        Has<FocusWithinIndicator>,
        Option<&'static Outline>,
    ),
    Or<(With<FocusIndicator>, With<FocusWithinIndicator>)>,
>;

/// Outlines the indicators around the focused entity while focus is visible.
fn update_focus_rings(
    mut commands: Commands,
    (focus, focus_visible): (Res<InputFocus>, Res<InputFocusVisible>),
    indicators: Indicators,
    children: Query<&Children>,
    tree: UiTree,
    mut lit: Local<HashSet<Entity>>,
    ring: Res<FocusRing>,
) {
    if !focus.is_changed() && !focus_visible.is_changed() && !ring.is_changed() {
        return;
    }
    lit.clear();
    if let Some(focused) = focus.get().filter(|_| focus_visible.0) {
        // The focused entity and its parts (a ring may go on a part, such as
        // a checkbox's box).
        let down = std::iter::once(focused).chain(children.iter_descendants(focused));
        lit.extend(down.filter(|&e| indicators.get(e).is_ok_and(|(_, on_self, ..)| on_self)));
        // The groups around it, round a popup's owner too.
        let up = tree.up(focused);
        lit.extend(up.filter(|&e| indicators.get(e).is_ok_and(|(_, _, within, _)| within)));
    }
    // Each ring is put on, or taken off, only where it changes: a ring
    // put on is laid out.
    let outline = ring.outline();
    for (entity, _, _, drawn) in &indicators {
        if lit.contains(&entity) {
            if drawn != Some(&outline) {
                commands.entity(entity).try_insert(outline);
            }
        } else if drawn.is_some() {
            commands.entity(entity).try_remove::<Outline>();
        }
    }
}
