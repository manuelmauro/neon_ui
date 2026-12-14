//! [`PastelStepper`]: a whole number between round − and + keys.

use bevy::prelude::*;

use super::PastelTextButton;
use crate::{
    headless::{Stepper, StepperKey},
    skin,
    theme::{self, Face, Tint},
};

/// A whole number in the handwriting face between round − and + keys, over
/// the headless [`Stepper`] it comes with, which you patch:
/// `@PastelStepper { @suffix: " cups" } Stepper { value: 2, min: 1, max: 9 }`.
/// A key disables itself at its end of the range.
#[derive(SceneComponent, Default, Clone, Reflect)]
#[scene(PastelStepperProps)]
#[reflect(Component, Clone, Default)]
pub struct PastelStepper;

/// Props of a [`PastelStepper`].
pub struct PastelStepperProps {
    /// Written after the number.
    pub suffix: String,
    /// The value's width, so the keys don't move as it changes.
    pub value_width: Val,
    pub font_size: FontSize,
}

impl Default for PastelStepperProps {
    fn default() -> Self {
        Self {
            suffix: String::new(),
            value_width: px(96),
            font_size: theme::FONT_2XL,
        }
    }
}

impl PastelStepper {
    fn scene(props: PastelStepperProps) -> impl Scene {
        bsn! {
            Stepper
            Node { align_items: AlignItems::Center, column_gap: theme::SP_SM }
            Children [
                @stepper_key("−", StepperKey::Down)
                --
                Node { min_width: {props.value_width}, justify_content: JustifyContent::Center }
                Children [
                    @theme::hand("", props.font_size, Tint::TEXT)
                    StepperValue { suffix: {props.suffix} }
                ]
                --
                @stepper_key("+", StepperKey::Up)
            ]
        }
    }

    /// What a stepper shows for its value.
    pub fn label(stepper: &Stepper, suffix: &str) -> String {
        format!("{}{suffix}", stepper.value)
    }
}

fn stepper_key(label: &'static str, key: StepperKey) -> impl Scene {
    bsn! {
        @PastelTextButton {
            @label: label,
            @skin: skin::KEY,
            @font_size: theme::FONT_2XL,
            @face: Face::Body,
        }
        key
        Node {
            width: px(theme::TARGET_MIN),
            height: px(theme::TARGET_MIN),
            padding: UiRect::ZERO,
        }
    }
}

/// The text a [`PastelStepper`] writes its value in.
#[derive(Component, Clone, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct StepperValue {
    pub suffix: String,
}

type ChangedSteppers<'w, 's> =
    Query<'w, 's, (Entity, &'static Stepper), (With<PastelStepper>, Changed<Stepper>)>;

pub(super) fn label_steppers(
    steppers: ChangedSteppers,
    children: Query<&Children>,
    mut values: Query<(&mut Text, &StepperValue)>,
) {
    for (entity, stepper) in &steppers {
        for part in children.iter_descendants(entity) {
            if let Ok((mut text, value)) = values.get_mut(part) {
                text.0 = PastelStepper::label(stepper, &value.suffix);
            }
        }
    }
}
