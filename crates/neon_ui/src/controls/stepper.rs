//! [`NeonStepper`]: the neon look of a headless [`Stepper`].

use bevy::prelude::*;

use super::NeonTextButton;
use crate::{
    headless::{Stepper, StepperKey},
    skin,
    theme::{self, Tint},
};

/// A whole number between − and + keys, such as a level: `[-] 3-BACK [+]`.
///
/// The number and its range are on the headless [`Stepper`] it comes with:
/// patch it to set them. Like Bevy's headless widgets it is controlled: a
/// key triggers a `ValueChange<i64>`, and the game's observer sets
/// [`Stepper::value`] (or refuses the change). The text follows the value,
/// and a key fades to its skin's disabled look at its end of the range.
///
/// ```ignore
/// bsn! {
///     @NeonStepper { @suffix: "-BACK" }
///     Stepper { value: 3, min: 1, max: 9 }
///     on(|change: On<ValueChange<i64>>, mut steppers: Query<&mut Stepper>| {
///         steppers.get_mut(change.source).unwrap().value = change.value;
///     })
/// }
/// ```
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(NeonStepperProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonStepper;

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
            value_width: px(96),
            font_size: theme::FONT_2XL,
        }
    }
}

impl NeonStepper {
    fn scene(props: NeonStepperProps) -> impl Scene {
        bsn! {
            Stepper
            Node { align_items: AlignItems::Center, column_gap: theme::SP_SM }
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

    /// The text a stepper shows for `stepper`.
    pub fn label(stepper: &Stepper, suffix: &str) -> String {
        format!("{}{suffix}", stepper.value)
    }
}

fn stepper_key(label: &'static str, key: StepperKey) -> impl Scene {
    bsn! {
        @NeonTextButton { @label: label, @skin: skin::KEY, @font_size: theme::FONT_LG }
        key
        Node { width: px(theme::TARGET_MIN), height: px(theme::TARGET_MIN) }
    }
}

/// The number of a [`NeonStepper`], and what's written after it.
#[derive(Component, Clone, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct StepperValue {
    pub suffix: String,
}

/// Neon steppers whose value or range changed.
type ChangedSteppers<'w, 's> =
    Query<'w, 's, (Entity, &'static Stepper), (With<NeonStepper>, Changed<Stepper>)>;

/// Writes each new or changed neon stepper's number.
pub(super) fn label_steppers(
    steppers: ChangedSteppers,
    children: Query<&Children>,
    mut values: Query<(&mut Text, &StepperValue)>,
) {
    for (entity, stepper) in &steppers {
        for part in children.iter_descendants(entity) {
            if let Ok((mut text, value)) = values.get_mut(part) {
                text.0 = NeonStepper::label(stepper, &value.suffix);
            }
        }
    }
}
