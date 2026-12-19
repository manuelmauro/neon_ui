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
        component::{ComponentId, ComponentIdFor},
        entity::{EntityHashMap, EntityHashSet},
        system::SystemParam,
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
    grip::{HeldByDragArea, UnderAnotherButton},
    hold::{self, Held, HeldAs, Holdable},
};

/// Marks a widget made with [`interactive`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct Interactive;

/// Pointer cursor, keyboard focusability and focus ring shared by all
/// interactive widgets.
///
/// While the widget is disabled as its look shows it (see
/// [`VisualState`]), its [`EntityCursor`] is held at "not allowed", by the
/// rule of [`crate::hold`]: a cursor the game gives it meanwhile, or takes
/// away, is the widget's once it is enabled again, or no longer
/// interactive, and the pointer given here is only the one it starts
/// with. A control a drag area holds off looks enabled, and keeps its
/// cursor. The cursor is held, and let go of, as the lock changes, before
/// picking next copies it to the window, so the window shows a lock in
/// the frame it is first seen.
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
/// - **Disabled** beats everything: [`InteractionDisabled`], unless it is
///   there only by the kit's refusals ([`HeldByDragArea`], refusing the
///   release; [`UnderAnotherButton`], refusing another button's press or
///   click), which lock it only to refuse input: it looks disabled
///   exactly while it would be locked without them.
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
    refusals: Refusals,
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
        let disabled = looks_disabled(locked, held, &refusals.ids());
        state.set_if_neq(VisualState::of(disabled, pressed, hovered));
    }
}

/// The ids of the kit's holds that lock a control only to refuse input,
/// not to disable it: a drag area's ([`HeldByDragArea`]), refusing the
/// release, and another button's ([`UnderAnotherButton`]), refusing its
/// press or click.
#[derive(SystemParam)]
pub(crate) struct Refusals<'s> {
    area: ComponentIdFor<'s, HeldByDragArea>,
    button: ComponentIdFor<'s, UnderAnotherButton>,
}

impl Refusals<'_> {
    fn ids(&self) -> [ComponentId; 2] {
        [self.area.get(), self.button.get()]
    }
}

/// Whether a widget looks disabled: locked, unless only the kit's
/// refusals hold it locked (`refusals`, see [`Refusals`]): then only if it
/// would be locked without them. A lock not held yet is the game's own.
fn looks_disabled(
    locked: bool,
    held: Option<&Held<InteractionDisabled>>,
    refusals: &[ComponentId],
) -> bool {
    held.and_then(|held| held.has_without(refusals))
        .unwrap_or(locked)
}

/// An interactive widget that looks disabled: its cursor is held at "not
/// allowed".
#[derive(Debug, Default)]
pub(crate) struct LooksDisabled;

hold::holder!(LooksDisabled, EntityCursor, kit);

/// The cursor on a widget: "not allowed" while it looks disabled.
impl Holdable for EntityCursor {
    const HELD: HeldAs<Self> = HeldAs::at(|_| EntityCursor::System(SystemCursorIcon::NotAllowed));
}

/// Whether a control takes input: it doesn't, held locked. As the holders
/// of a lock change, its widget's cursor follows the look
/// ([`follow_the_lock`]).
impl Holdable for InteractionDisabled {
    const HELD: HeldAs<Self> = HeldAs::On(InteractionDisabled);

    fn holders_changed(node: &mut EntityWorldMut) {
        let entity = node.id();
        node.world_scope(|world| {
            world
                .commands()
                .queue(move |world: &mut World| follow_the_lock(world, entity));
        });
    }
}

/// Holds the cursor of `entity` if it is interactive and has come to look
/// disabled, and lets go of it if it no longer does, or is no longer
/// interactive. It goes by the lock as the look does ([`looks_disabled`]),
/// not by `InteractionDisabled` alone, which a drag area's hold puts on a
/// control that looks enabled. A command, run at the flush after anything
/// it goes by changes: the lock or interactivity put on or taken off
/// ([`lock_put_on`], [`lock_taken_off`]), or a holder of the lock joining or leaving
/// ([`Holdable::holders_changed`]). So it follows a lock before picking
/// next copies the cursor to the window, and a frame no one locks or
/// unlocks anything costs nothing here.
fn follow_the_lock(world: &mut World, entity: Entity) {
    let refusals = [
        world.register_component::<HeldByDragArea>(),
        world.register_component::<UnderAnotherButton>(),
    ];
    let Ok(node) = world.get_entity_mut(entity) else {
        return;
    };
    let disabled = node.contains::<Interactive>()
        && looks_disabled(
            node.contains::<InteractionDisabled>(),
            node.get::<Held<InteractionDisabled>>(),
            &refusals,
        );
    if disabled != node.contains::<LooksDisabled>() {
        hold::holding::<LooksDisabled>(disabled)(node);
    }
}

/// What the cursor's hold goes by on a widget, besides the holders of its
/// lock: whether it is interactive, and whether it is locked.
type LockOrInteractivity = (Interactive, InteractionDisabled);

/// Has the cursor of a widget given a lock or interactivity follow its
/// look, once the change is made.
pub(crate) fn lock_put_on(insert: On<Insert<LockOrInteractivity>>, mut commands: Commands) {
    let entity = insert.entity;
    commands.queue(move |world: &mut World| follow_the_lock(world, entity));
}

/// Has the cursor of a widget whose lock or interactivity is taken off
/// follow its look, once it is gone.
pub(crate) fn lock_taken_off(remove: On<Remove<LockOrInteractivity>>, mut commands: Commands) {
    let entity = remove.entity;
    commands.queue(move |world: &mut World| follow_the_lock(world, entity));
}

/// The touch that pressed a button or checkbox, so the press can be undone when that
/// touch ends.
#[derive(Component)]
pub(crate) struct TouchPress(pub(crate) u64);

/// Remembers which touch pressed each button.
pub(crate) fn track_touch_presses(
    press: On<PointerPress>,
    controls: crate::grip::Controls,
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
