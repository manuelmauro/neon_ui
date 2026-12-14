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

use bevy::prelude::*;
pub(crate) use headless_ui::a11y::Names;

mod button;
mod checkbox;
mod choice;
mod dropdown;
mod pager;
mod stepper;

pub use button::{NeonButton, NeonButtonProps, NeonTextButton, NeonTextButtonProps};
pub use checkbox::{CheckFrame, CheckMark, NeonCheckbox, NeonCheckboxProps};
pub use choice::{Choice, ChoiceChanged, ChoiceOption, NeonChoice, NeonChoiceProps};
pub use dropdown::{
    DropdownChevron, DropdownLabel, DropdownOptions, NeonDropdown, NeonDropdownProps,
};
pub use pager::{NeonPager, NeonPagerProps, PagerLabel};
pub use stepper::{NeonStepper, NeonStepperProps, StepperValue};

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
            .add_observer(choice::restyle_chosen)
            .add_observer(choice::restyle_unchosen)
            .add_systems(Update, (pager::label_pagers, stepper::label_steppers));
        dropdown::plugin(app);
        app.configure_sets(
            Update,
            dropdown::DropdownLabelling.before(headless_ui::a11y::NamingSystems),
        );
    }
}
