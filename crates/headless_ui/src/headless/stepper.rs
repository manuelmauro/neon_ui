//! [`Stepper`]: a whole number kept within a range, stepped by keys.

use bevy::{
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, ValueChange},
};

use super::{PartsMoved, ancestor_with};
use crate::hold::{self, Holder};

/// A whole number kept within `min..=max`, such as a level, stepped by the
/// [`StepperKey`] buttons among its descendants.
///
/// Like Bevy's headless widgets it is controlled: a key triggers a
/// `ValueChange<i64>` on the stepper with the value one step over, kept
/// within the range, and an observer sets `value` (or refuses the change).
/// [`stepper_self_update`] is one that always accepts. A key is locked
/// (with [`InteractionDisabled`]) while it is at its end of the range,
/// held so by the rule of [`crate::hold`]: a lock the game puts on a key,
/// or takes off, meanwhile or at any time, is the key's once nothing in
/// the kit holds it locked (a scroll's hold may, mid-drag).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct Stepper {
    pub value: i64,
    pub min: i64,
    pub max: i64,
}

impl Default for Stepper {
    fn default() -> Self {
        Self {
            value: 0,
            min: i64::MIN,
            max: i64::MAX,
        }
    }
}

impl Stepper {
    /// The value one step `key`'s way, kept within the range.
    pub fn stepped(&self, key: StepperKey) -> i64 {
        match key {
            StepperKey::Down => self.value.saturating_sub(1),
            StepperKey::Up => self.value.saturating_add(1),
        }
        .clamp(self.min, self.max)
    }

    /// Whether the value is at `key`'s end of the range, where it steps no
    /// further.
    pub fn at_end(&self, key: StepperKey) -> bool {
        match key {
            StepperKey::Down => self.value <= self.min,
            StepperKey::Up => self.value >= self.max,
        }
    }
}

/// Which way a [`Stepper`]'s key steps. Given anew by an insert, not
/// changed in place, so its lock follows it as it is given.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
#[component(immutable)]
pub enum StepperKey {
    #[default]
    Down,
    Up,
}

/// Sets a [`Stepper`]'s value to the one its `ValueChange` reports: add it
/// as an observer on a stepper whose every change is accepted.
pub fn stepper_self_update(change: On<ValueChange<i64>>, mut steppers: Query<&mut Stepper>) {
    if let Ok(mut stepper) = steppers.get_mut(change.source) {
        stepper.value = change.value;
    }
}

pub(super) fn step_stepper(
    activate: On<Activate>,
    keys: Query<&StepperKey>,
    parents: Query<&ChildOf>,
    steppers: Query<&Stepper>,
    mut commands: Commands,
) {
    let Ok(&key) = keys.get(activate.entity) else {
        return;
    };
    let Some((source, stepper)) = ancestor_with(activate.entity, &parents, &steppers) else {
        return;
    };
    let value = stepper.stepped(key);
    if value != stepper.value {
        commands.trigger(ValueChange {
            source,
            value,
            is_final: true,
        });
    }
}

/// A stepper's key at its end of the range: held locked.
#[derive(Component, Debug, Default)]
#[component(on_remove = hold::released::<Self>)]
pub(crate) struct AtItsEnd;

impl Holder for AtItsEnd {
    type Holds = InteractionDisabled;
}

/// Locks each stepper's key at its end of the range, and lets go of
/// every other: a key is held exactly while it is a key of the stepper
/// it steps (the nearest around it, as [`step_stepper`] finds it), and
/// that stepper is at the key's end. In a frame a stepper changed, or a
/// part or what is around one came, went or moved ([`PartsMoved`]), so a
/// key moved under a stepper, or out from under it, or one that stops
/// being a key, is locked or let go of as it is; that costs a walk up
/// from each key. A frame with none of these costs nothing here.
pub(super) fn disable_stepper_keys(
    moved: Res<PartsMoved>,
    stepped: Query<(), Changed<Stepper>>,
    keys: Query<(Entity, &StepperKey, Has<AtItsEnd>)>,
    strays: Query<Entity, (With<AtItsEnd>, Without<StepperKey>)>,
    parents: Query<&ChildOf>,
    steppers: Query<&Stepper>,
    mut commands: Commands,
) {
    if !moved.is_changed() && stepped.is_empty() {
        return;
    }
    for (entity, &key, held) in &keys {
        let at_end = ancestor_with(entity, &parents, &steppers)
            .is_some_and(|(_, stepper)| stepper.at_end(key));
        if at_end != held {
            commands
                .entity(entity)
                .queue_silenced(hold::holding::<AtItsEnd>(at_end));
        }
    }
    for entity in &strays {
        commands
            .entity(entity)
            .queue_silenced(hold::holding::<AtItsEnd>(false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_stays_within_the_range() {
        let stepper = Stepper {
            value: 2,
            min: 1,
            max: 3,
        };
        assert_eq!(stepper.stepped(StepperKey::Down), 1);
        assert_eq!(stepper.stepped(StepperKey::Up), 3);
        let top = Stepper {
            value: 3,
            ..stepper
        };
        assert_eq!(top.stepped(StepperKey::Up), 3);
        assert!(top.at_end(StepperKey::Up));
        assert!(!top.at_end(StepperKey::Down));
    }

    #[test]
    fn a_step_does_not_overflow() {
        let stepper = Stepper {
            value: i64::MAX,
            ..default()
        };
        assert_eq!(stepper.stepped(StepperKey::Up), i64::MAX);
        let bottom = Stepper {
            value: i64::MIN,
            ..default()
        };
        assert_eq!(bottom.stepped(StepperKey::Down), i64::MIN);
    }
}
