//! [`NeonStepper`]: a whole number between − and + keys, kept within a
//! range.

use bevy::{
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, ValueChange},
};

use super::NeonTextButton;
use crate::{
    skin,
    theme::{self, Tint},
};

/// A whole number between − and + keys, such as a level: `[-] 3-BACK [+]`.
///
/// Like Bevy's headless widgets it is controlled: a key triggers a
/// `ValueChange<i64>` with the value one step over, kept within
/// `min..=max`, and the game's observer sets `value` (or refuses the
/// change). The text follows `value`, and a key turns disabled at its end
/// of the range.
///
/// ```ignore
/// bsn! {
///     @NeonStepper { @suffix: "-BACK", value: 3, min: 1, max: 9 }
///     on(|change: On<ValueChange<i64>>, mut steppers: Query<&mut NeonStepper>| {
///         steppers.get_mut(change.source).unwrap().value = change.value;
///     })
/// }
/// ```
#[derive(SceneComponent, Clone, Debug, PartialEq, Reflect)]
#[scene(NeonStepperProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonStepper {
    pub value: i64,
    pub min: i64,
    pub max: i64,
}

impl Default for NeonStepper {
    fn default() -> Self {
        Self {
            value: 0,
            min: i64::MIN,
            max: i64::MAX,
        }
    }
}

/// Props of a [`NeonStepper`].
pub struct NeonStepperProps {
    /// Written after the number, as in "3-BACK".
    pub suffix: String,
    /// The width the number takes, so the keys stay put as it changes.
    pub value_width: Val,
    /// The number's size.
    pub font_size: FontSize,
}

impl Default for NeonStepperProps {
    fn default() -> Self {
        Self {
            suffix: String::new(),
            value_width: px(150),
            font_size: theme::FONT_2XL,
        }
    }
}

impl NeonStepper {
    fn scene(props: NeonStepperProps) -> impl Scene {
        bsn! {
            Node { align_items: AlignItems::Center, column_gap: theme::SP_MD }
            Children [
                @stepper_key("-", StepperKey::Down)
                --
                Node { min_width: {props.value_width}, justify_content: JustifyContent::Center }
                Children [
                    @theme::display("", props.font_size, Tint::TEXT)
                    StepperValue { suffix: {props.suffix} }
                ]
                --
                @stepper_key("+", StepperKey::Up)
            ]
        }
    }

    /// The text the stepper shows.
    pub fn label(&self, suffix: &str) -> String {
        format!("{}{suffix}", self.value)
    }
}

fn stepper_key(label: &'static str, key: StepperKey) -> impl Scene {
    bsn! {
        @NeonTextButton { @label: label, @skin: skin::KEY, @font_size: theme::FONT_LG }
        key
        on(step_stepper)
        Node { width: px(48), height: px(48) }
    }
}

/// Which way a [`NeonStepper`]'s key steps.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub enum StepperKey {
    #[default]
    Down,
    Up,
}

/// The number of a [`NeonStepper`], and what's written after it.
#[derive(Component, Clone, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct StepperValue {
    pub suffix: String,
}

fn step_stepper(
    activate: On<Activate>,
    keys: Query<&StepperKey>,
    parents: Query<&ChildOf>,
    steppers: Query<&NeonStepper>,
    mut commands: Commands,
) {
    let Ok(key) = keys.get(activate.entity) else {
        return;
    };
    let Some((source, stepper)) = parents
        .iter_ancestors(activate.entity)
        .find_map(|entity| steppers.get(entity).ok().map(|stepper| (entity, stepper)))
    else {
        return;
    };
    let value = match key {
        StepperKey::Down => stepper.value.saturating_sub(1),
        StepperKey::Up => stepper.value.saturating_add(1),
    }
    .clamp(stepper.min, stepper.max);
    if value != stepper.value {
        commands.trigger(ValueChange {
            source,
            value,
            is_final: true,
        });
    }
}

/// Writes each new or changed stepper's number, and disables a key at its
/// end of the range.
pub(super) fn update_steppers(
    steppers: Query<(Entity, &NeonStepper), Changed<NeonStepper>>,
    children: Query<&Children>,
    mut values: Query<(&mut Text, &StepperValue)>,
    keys: Query<&StepperKey>,
    mut commands: Commands,
) {
    for (entity, stepper) in &steppers {
        for part in children.iter_descendants(entity) {
            if let Ok((mut text, value)) = values.get_mut(part) {
                text.0 = stepper.label(&value.suffix);
            }
            if let Ok(key) = keys.get(part) {
                let at_end = match key {
                    StepperKey::Down => stepper.value <= stepper.min,
                    StepperKey::Up => stepper.value >= stepper.max,
                };
                if at_end {
                    commands.entity(part).try_insert(InteractionDisabled);
                } else {
                    commands.entity(part).try_remove::<InteractionDisabled>();
                }
            }
        }
    }
}
