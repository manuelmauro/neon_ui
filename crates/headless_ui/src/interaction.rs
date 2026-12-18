//! How interactive widgets meet the pointer, and the state a widget's look
//! should show.
//!
//! - [`interactive`]: the cursor, keyboard focusability and focus ring every
//!   interactive widget shares, and the "not allowed" cursor while it
//!   looks disabled.
//! - [`VisualState`]: idle, hovered, pressed or disabled, worked out every
//!   frame from the mouse, the fingers, the keyboard and scrolls holding a
//!   control off. A kit eases its look towards the state's, in
//!   [`UiPhase::Looks`](crate::schedule::UiPhase::Looks).
//! - The fix for quick taps: a touch that starts and ends within one frame
//!   would otherwise leave a button pressed for good.

use bevy::{
    ecs::{
        component::ComponentIdFor,
        entity::{EntityHashMap, EntityHashSet},
    },
    input::touch::{TouchInput, TouchPhase},
    input_focus::{InputFocus, InputFocusVisible, tab_navigation::TabIndex},
    picking::{
        cursor::EntityCursor,
        events::PointerPress,
        hover::{HoverMap, Hovered},
        pointer::PointerId,
    },
    prelude::*,
    ui::{InteractionDisabled, Pressed},
    window::SystemCursorIcon,
};

use crate::{
    focus::FocusIndicator,
    hold::{self, Held, HeldAs, Holdable, Holder},
    scroll::HeldByScroll,
};

/// Marks a widget made with [`interactive`]. It has a [`VisualState`],
/// which its cursor follows.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(VisualState)]
pub struct Interactive;

/// Pointer cursor, keyboard focusability and focus ring shared by all
/// interactive widgets.
///
/// While the widget looks [`Disabled`](VisualState::Disabled), its
/// [`EntityCursor`] is held at "not allowed", by the rule of
/// [`crate::hold`]: a cursor the game gives it meanwhile, or takes away,
/// is the widget's once it looks enabled again, and the pointer given
/// here is only the one it starts with. A control a scroll holds off
/// looks enabled, and keeps its cursor.
pub fn interactive() -> impl Scene {
    bsn! {
        Interactive
        EntityCursor::System(SystemCursorIcon::Pointer)
        TabIndex(0)
        FocusIndicator
        Hovered
    }
}

/// The look a widget should show: what its interaction state comes to.
///
/// Kept up to date every frame on every entity that has one, so a kit's
/// look component requires it and reads it.
///
/// - **Disabled** beats everything: [`InteractionDisabled`], unless only a
///   scroll holds the control off (see
///   [`HeldByScroll`](crate::scroll::HeldByScroll)), which keeps the look it
///   had.
/// - **Pressed** while the pointer that pressed it stays on it (sliding off
///   cancels a tap, and looks so), or until the key that pressed it is let
///   go.
/// - **Hovered** under the mouse, or with keyboard focus showing, so the
///   keyboard user sees where they are.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
#[reflect(Component, Clone, Default, PartialEq)]
pub enum VisualState {
    #[default]
    Idle,
    Hovered,
    Pressed,
    Disabled,
}

impl VisualState {
    /// The state of a widget that is `disabled`, `pressed` and `hovered`,
    /// in that order of precedence.
    pub const fn of(disabled: bool, pressed: bool, hovered: bool) -> VisualState {
        if disabled {
            VisualState::Disabled
        } else if pressed {
            VisualState::Pressed
        } else if hovered {
            VisualState::Hovered
        } else {
            VisualState::Idle
        }
    }
}

/// The pointer that pressed a widget, or none for a press from the keyboard
/// (a shortcut, Enter or Space): its press shows while that pointer stays
/// on the widget, and a keyboard press shows until let go.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PressedBy(Option<PointerId>);

/// The fingers on each entity: those a touch hovers, and their ancestors.
/// Bevy's [`Hovered`] follows only the mouse.
fn under_touches(
    hover_map: Option<&HoverMap>,
    parents: &Query<&ChildOf>,
) -> EntityHashMap<Vec<PointerId>> {
    let mut under = EntityHashMap::<Vec<PointerId>>::default();
    for (pointer, hits) in hover_map.into_iter().flat_map(|map| map.iter()) {
        if !matches!(pointer, PointerId::Touch(_)) {
            continue;
        }
        let mut entities = EntityHashSet::default();
        for &entity in hits.keys() {
            entities.insert(entity);
            entities.extend(parents.iter_ancestors(entity));
        }
        for entity in entities {
            under.entry(entity).or_default().push(*pointer);
        }
    }
    under
}

/// Whether `pointer` is on the widget: the mouse by [`Hovered`], a finger by
/// `fingers`, those on the widget.
fn on_widget(pointer: PointerId, mouse_over: bool, fingers: &[PointerId]) -> bool {
    match pointer {
        PointerId::Mouse => mouse_over,
        finger => fingers.contains(&finger),
    }
}

/// The pointer pressing a widget just pressed: the mouse with its button
/// down on it, or a finger on it; none, and the keyboard pressed it.
fn pressing_pointer(
    mouse_over: bool,
    mouse_down: bool,
    fingers: &[PointerId],
) -> Option<PointerId> {
    if mouse_over && mouse_down {
        Some(PointerId::Mouse)
    } else {
        fingers.first().copied()
    }
}

/// Where the pointers are, and whether the mouse is down.
type Pointers<'w, 's> = (
    Option<Res<'w, HoverMap>>,
    Query<'w, 's, &'static ChildOf>,
    Option<Res<'w, ButtonInput<MouseButton>>>,
);

type StateQuery<'w> = (
    Entity,
    &'w mut VisualState,
    Option<&'w Hovered>,
    Has<Pressed>,
    Option<&'w PressedBy>,
    Has<InteractionDisabled>,
    Option<&'w Held<InteractionDisabled>>,
);

/// Works out every widget's [`VisualState`].
pub(crate) fn update_visual_states(
    mut widgets: Query<StateQuery>,
    (focus, focus_visible): (Res<InputFocus>, Res<InputFocusVisible>),
    (hover_map, parents, mouse): Pointers,
    scroll: ComponentIdFor<HeldByScroll>,
    mut commands: Commands,
) {
    let focused = focus.get().filter(|_| focus_visible.0);
    let touched = under_touches(hover_map.as_deref(), &parents);
    let mouse_down = mouse.is_some_and(|mouse| mouse.pressed(MouseButton::Left));
    for (entity, mut state, hovered, pressed, pressed_by, locked, held) in &mut widgets {
        let mouse_over = hovered.is_some_and(|h| h.get());
        let fingers = touched.get(&entity).map(Vec::as_slice).unwrap_or_default();
        let by = match (pressed, pressed_by) {
            (true, Some(by)) => Some(by.0),
            (true, None) => {
                let by = pressing_pointer(mouse_over, mouse_down, fingers);
                commands.entity(entity).try_insert(PressedBy(by));
                Some(by)
            }
            (false, by) => {
                if by.is_some() {
                    commands.entity(entity).try_remove::<PressedBy>();
                }
                None
            }
        };
        // A pointer's press shows only while that pointer is on the
        // widget: slid off, the tap is cancelled (see `TapToActivate`), and
        // it looks so. A keyboard press shows until the key is let go.
        let pressed =
            by.is_some_and(|by| by.is_none_or(|pointer| on_widget(pointer, mouse_over, fingers)));
        // Keyboard focus looks like hover, so the keyboard user sees where they are.
        let hovered = mouse_over || focused == Some(entity);
        let disabled = looks_disabled(locked, held, scroll.get());
        state.set_if_neq(VisualState::of(disabled, pressed, hovered));
    }
}

/// Whether a widget looks disabled: locked, unless only a scroll holds
/// it locked (`scroll`, [`HeldByScroll`]'s id), which it does only to
/// refuse the release: then only if it would be locked without the hold.
fn looks_disabled(
    locked: bool,
    held: Option<&Held<InteractionDisabled>>,
    scroll: bevy::ecs::component::ComponentId,
) -> bool {
    held.map_or(locked, |held| held.has_without(scroll))
}

/// An interactive widget that looks disabled: its cursor is held at "not
/// allowed".
#[derive(Component, Debug, Default)]
#[component(on_remove = hold::released::<Self>)]
pub(crate) struct LooksDisabled;

impl Holder for LooksDisabled {
    type Holds = EntityCursor;
}

/// The cursor on a widget: "not allowed" while it looks disabled.
impl Holdable for EntityCursor {
    const HELD: HeldAs<Self> = HeldAs::At(EntityCursor::System(SystemCursorIcon::NotAllowed));

    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

/// Interactive widgets whose look has changed.
type ChangedLooks = (With<Interactive>, Changed<VisualState>);

/// Holds the cursor of each interactive widget that has come to look
/// disabled, and lets go of each that no longer does: the cursor follows
/// the look, not `InteractionDisabled`, which a scroll's hold puts on a
/// control that looks enabled.
pub(crate) fn hold_disabled_cursors(
    widgets: Query<(Entity, &VisualState, Has<LooksDisabled>), ChangedLooks>,
    mut commands: Commands,
) {
    for (entity, &state, held) in &widgets {
        let disabled = state == VisualState::Disabled;
        if disabled != held {
            commands
                .entity(entity)
                .queue_silenced(hold::holding::<LooksDisabled>(disabled));
        }
    }
}

/// The touch that pressed a button or checkbox, so the press can be undone when that
/// touch ends.
#[derive(Component)]
pub(crate) struct TouchPress(pub(crate) u64);

/// Remembers which touch pressed each button.
pub(crate) fn track_touch_presses(
    press: On<PointerPress>,
    controls: crate::scroll::Controls,
    mut commands: Commands,
) {
    if let PointerId::Touch(id) = press.pointer.id
        && controls.contains(press.entity)
    {
        commands.entity(press.entity).try_insert(TouchPress(id));
    }
}

/// Releases buttons whose touch has ended.
///
/// Picking sends `Press` to what the pointer hovers now but `Release` to what
/// it hovered the frame before. A quick tap that starts and ends within one
/// frame has no previous frame, so the button never hears the release and
/// would stay [`Pressed`] for good.
pub(crate) fn release_touch_presses(
    mut touches: MessageReader<TouchInput>,
    pressed: Query<(Entity, &TouchPress)>,
    mut commands: Commands,
) {
    for touch in touches.read() {
        if !matches!(touch.phase, TouchPhase::Ended | TouchPhase::Canceled) {
            continue;
        }
        for (entity, press) in &pressed {
            if press.0 == touch.id {
                commands
                    .entity(entity)
                    .try_remove::<(Pressed, TouchPress)>();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_beats_pressed_beats_hovered_beats_idle() {
        use VisualState::*;
        assert_eq!(VisualState::of(true, true, true), Disabled);
        assert_eq!(VisualState::of(false, true, true), Pressed);
        assert_eq!(VisualState::of(false, true, false), Pressed);
        assert_eq!(VisualState::of(false, false, true), Hovered);
        assert_eq!(VisualState::of(false, false, false), Idle);
    }
}
