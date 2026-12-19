//! Interactive widgets, drawn with [`skin`](crate::skin)s over Bevy's
//! headless widgets and the shared [`headless`](crate::headless) parts:
//! the same behaviour as neon_ui's controls, in pastel paper.
//!
//! Each is a scene component: spawn it with `@PastelButton { @skin: ..., }`,
//! setting only the props you need, and patch in a `Node` to size it.
//! Controls activate on a tap (see
//! [`TapToActivate`](crate::scroll::TapToActivate)). Buttons trigger
//! `Activate`; checkboxes `ValueChange<bool>` (they are controlled: insert
//! or remove `Checked`); a [`PastelChoice`] chooses itself and triggers
//! [`ChoiceChanged`](crate::headless::ChoiceChanged); a [`PastelStepper`]
//! triggers `ValueChange<i64>` and a [`PastelPager`]
//! [`PageChanged`](crate::headless::PageChanged). Their state is on the
//! headless [`Choice`](crate::headless::Choice),
//! [`Stepper`](crate::headless::Stepper) and
//! [`Pager`](crate::headless::Pager) they come with, which you patch. Add
//! `InteractionDisabled` to turn a control off.

use bevy::prelude::*;

mod button;
mod checkbox;
mod choice;
mod pager;
mod stepper;

pub use button::{PastelButton, PastelButtonProps, PastelTextButton, PastelTextButtonProps};
pub use checkbox::{CheckBox, CheckTick, PastelCheckbox, PastelCheckboxProps};
pub use choice::{PastelChoice, PastelChoiceProps};
pub use pager::{PagerLabel, PastelPager, PastelPagerProps};
pub use stepper::{PastelStepper, PastelStepperProps, StepperValue};

pub(crate) struct ControlsPlugin;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<PastelButton>()
            .register_type::<PastelTextButton>()
            .register_type::<PastelCheckbox>()
            .register_type::<CheckBox>()
            .register_type::<CheckTick>()
            .register_type::<PastelChoice>()
            .register_type::<PastelPager>()
            .register_type::<PagerLabel>()
            .register_type::<PastelStepper>()
            .register_type::<StepperValue>()
            .add_observer(choice::restyle_chosen)
            .add_observer(choice::restyle_unchosen)
            .add_systems(
                Update,
                (pager::label_pagers, stepper::label_steppers)
                    .in_set(headless_ui::schedule::UiPhase::Behaviour),
            );
    }
}
