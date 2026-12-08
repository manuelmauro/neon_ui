//! Interactive widgets, drawn with [`skin`](crate::skin)s on top of Bevy's
//! headless widgets.
//!
//! Each is a scene component: spawn it with `@NeonButton { @skin: ..., }`,
//! setting only the props you need (the rest have defaults), and patch in a
//! `Node` to size it. Buttons activate on press-down and trigger
//! `Activate`; checkboxes trigger `ValueChange<bool>`. Add
//! `InteractionDisabled` to turn a widget off: it fades to its skin's
//! disabled look and ignores input. A [`NeonPager`] triggers
//! [`PageChanged`], and a [`NeonStepper`] `ValueChange<i64>`.

use bevy::prelude::*;

mod button;
mod checkbox;
mod pager;
mod stepper;

pub use button::{NeonButton, NeonButtonProps, NeonTextButton, NeonTextButtonProps};
pub use checkbox::{CheckFrame, CheckMark, NeonCheckbox, NeonCheckboxProps};
pub use pager::{NeonPager, NeonPagerProps, PageChanged, PagerLabel, PagerStep};
pub use stepper::{NeonStepper, NeonStepperProps, StepperKey, StepperValue};

pub(crate) struct ControlsPlugin;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<NeonButton>()
            .register_type::<NeonTextButton>()
            .register_type::<NeonCheckbox>()
            .register_type::<CheckFrame>()
            .register_type::<CheckMark>()
            .register_type::<NeonPager>()
            .register_type::<PagerStep>()
            .register_type::<PagerLabel>()
            .register_type::<NeonStepper>()
            .register_type::<StepperKey>()
            .register_type::<StepperValue>()
            .add_systems(Update, (pager::label_pagers, stepper::update_steppers));
    }
}
