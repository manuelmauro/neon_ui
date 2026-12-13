//! Interactive widgets, drawn with [`skin`](crate::skin)s on top of Bevy's
//! headless widgets and the kit's own [`headless`](crate::headless) parts.
//!
//! Each is a scene component: spawn it with `@NeonButton { @skin: ..., }`,
//! setting only the props you need (the rest have defaults), and patch in a
//! `Node` to size it. Controls activate on a tap: when the
//! finger lifts on them, cancelled by sliding off (see
//! [`TapToActivate`](crate::scroll::TapToActivate)). Buttons trigger
//! `Activate`; checkboxes trigger `ValueChange<bool>`; a [`NeonChoice`]
//! chooses itself and triggers [`ChoiceChanged`], and so does a
//! [`NeonDropdown`], the same choice shown as a button that opens a popup
//! of the options. Add
//! `InteractionDisabled` to turn a widget off: it fades to its skin's
//! disabled look and ignores input. A [`NeonPager`] triggers
//! [`PageChanged`](crate::headless::PageChanged), and a [`NeonStepper`]
//! `ValueChange<i64>`; their state is on the headless
//! [`Pager`](crate::headless::Pager) and [`Stepper`](crate::headless::Stepper)
//! they come with. A [`NeonDropdown`]'s behaviour is the headless
//! [`Dropdown`](crate::headless::Dropdown)'s, whose popup it fills.
//!
//! To assistive technology each control is named by what it says: a text
//! button by its label, a checkbox and each option of a choice or a
//! dropdown by theirs; a dropdown's value is its chosen option. A button
//! with a caption of its own, or a glyph for a label (a pager's arrows, a
//! stepper's keys), can be named by the game with an `AccessibleLabel`.

use bevy::{a11y::AccessibilityNode, prelude::*};

mod button;
mod checkbox;
mod choice;
mod dropdown;
mod pager;
mod stepper;

pub use button::{NeonButton, NeonButtonProps, NeonTextButton, NeonTextButtonProps};
pub use checkbox::{CheckFrame, CheckMark, NeonCheckbox, NeonCheckboxProps};
pub use choice::{ChoiceChanged, ChoiceOption, NeonChoice, NeonChoiceProps};
pub use dropdown::{
    DropdownChevron, DropdownLabel, DropdownOptions, NeonDropdown, NeonDropdownProps,
};
pub use pager::{NeonPager, NeonPagerProps, PagerLabel};
pub use stepper::{NeonStepper, NeonStepperProps, StepperValue};

/// Which of its control's properties a text gives to assistive
/// technology: what the control is called (a button's caption, a check
/// box's or an option's label), or its value (a dropdown's chosen option).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Names {
    #[default]
    Label,
    Value,
}

/// Tells assistive technology what each control says: each text marked
/// [`Names`], as it is spawned and changed, is the label or value of the
/// nearest control around it (the nearest with an `AccessibilityNode`).
fn name_controls(
    texts: Query<(Entity, &Text, &Names), Changed<Text>>,
    parents: Query<&ChildOf>,
    mut controls: Query<&mut AccessibilityNode>,
) {
    for (entity, text, names) in &texts {
        let Some(control) = parents
            .iter_ancestors(entity)
            .find(|&e| controls.contains(e))
        else {
            continue;
        };
        let Ok(mut node) = controls.get_mut(control) else {
            continue;
        };
        match names {
            Names::Label if node.label() != Some(text.0.as_str()) => {
                node.set_label(text.0.clone());
            }
            Names::Value if node.value() != Some(text.0.as_str()) => {
                node.set_value(text.0.clone());
            }
            _ => {}
        }
    }
}

pub(crate) struct ControlsPlugin;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<NeonButton>()
            .register_type::<NeonTextButton>()
            .register_type::<NeonCheckbox>()
            .register_type::<CheckFrame>()
            .register_type::<CheckMark>()
            .register_type::<NeonPager>()
            .register_type::<PagerLabel>()
            .register_type::<NeonStepper>()
            .register_type::<StepperValue>()
            .register_type::<NeonChoice>()
            .register_type::<ChoiceOption>()
            .add_observer(choice::restyle_chosen)
            .add_observer(choice::restyle_unchosen)
            .add_systems(
                Update,
                (
                    pager::label_pagers,
                    stepper::label_steppers,
                    choice::light_choices,
                    // After the dropdowns relabel themselves.
                    name_controls.after(dropdown::DropdownLabelling),
                ),
            );
        dropdown::plugin(app);
    }
}
