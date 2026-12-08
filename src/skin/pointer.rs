//! How interactive widgets meet the pointer: [`interactive`]'s cursor,
//! focusability and focus ring, the "not allowed" cursor while disabled,
//! and releasing buttons a quick tap would leave pressed.

use bevy::{
    input::touch::{TouchInput, TouchPhase},
    input_focus::tab_navigation::TabIndex,
    picking::{cursor::EntityCursor, events::PointerPress, hover::Hovered, pointer::PointerId},
    prelude::*,
    ui::{InteractionDisabled, Pressed},
    ui_widgets::Button,
    window::SystemCursorIcon,
};

use crate::focus::FocusIndicator;

/// Marks a widget made with [`interactive`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct Interactive;

/// Pointer cursor (a "not allowed" one while [`InteractionDisabled`]),
/// keyboard focusability and focus ring shared by all interactive widgets.
pub fn interactive() -> impl Scene {
    bsn! {
        Interactive
        EntityCursor::System(SystemCursorIcon::Pointer)
        TabIndex(0)
        FocusIndicator
        Hovered
    }
}

pub(super) fn show_disabled_cursor(
    add: On<Add<InteractionDisabled>>,
    widgets: Query<(), With<Interactive>>,
    mut commands: Commands,
) {
    if widgets.contains(add.entity) {
        commands
            .entity(add.entity)
            .try_insert(EntityCursor::System(SystemCursorIcon::NotAllowed));
    }
}

pub(super) fn show_enabled_cursor(
    remove: On<Remove<InteractionDisabled>>,
    widgets: Query<(), With<Interactive>>,
    mut commands: Commands,
) {
    if widgets.contains(remove.entity) {
        // The widget may be on its way out.
        commands
            .entity(remove.entity)
            .try_insert(EntityCursor::System(SystemCursorIcon::Pointer));
    }
}

/// The touch that pressed a [`Button`], so the press can be undone when that
/// touch ends.
#[derive(Component)]
pub(super) struct TouchPress(u64);

/// Remembers which touch pressed each button.
pub(super) fn track_touch_presses(
    press: On<PointerPress>,
    buttons: Query<(), With<Button>>,
    mut commands: Commands,
) {
    if let PointerId::Touch(id) = press.pointer.id
        && buttons.contains(press.entity)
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
pub(super) fn release_touch_presses(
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
