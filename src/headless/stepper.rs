//! [`Stepper`]: a whole number kept within a range, stepped by keys.

use bevy::{
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, ValueChange},
};

use super::ancestor_with;

/// A whole number kept within `min..=max`, such as a level, stepped by the
/// [`StepperKey`] buttons among its descendants.
///
/// Like Bevy's headless widgets it is controlled: a key triggers a
/// `ValueChange<i64>` on the stepper with the value one step over, kept
/// within the range, and an observer sets `value` (or refuses the change).
/// [`stepper_self_update`] is one that always accepts. A key is disabled
/// (with [`InteractionDisabled`]) at its end of the range.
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

/// Which way a [`Stepper`]'s key steps.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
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

/// Disables each new or changed stepper's keys at their end of the range,
/// and enables the others.
pub(super) fn disable_stepper_keys(
    steppers: Query<(Entity, &Stepper), Changed<Stepper>>,
    children: Query<&Children>,
    keys: Query<&StepperKey>,
    mut commands: Commands,
) {
    for (entity, stepper) in &steppers {
        for part in children.iter_descendants(entity) {
            let Ok(&key) = keys.get(part) else {
                continue;
            };
            if stepper.at_end(key) {
                commands.entity(part).try_insert(InteractionDisabled);
            } else {
                commands.entity(part).try_remove::<InteractionDisabled>();
            }
        }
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
