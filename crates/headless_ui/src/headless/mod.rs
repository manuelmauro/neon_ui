//! Behaviour without a look, for widgets Bevy's headless
//! [`bevy::ui_widgets`] lacks.
//!
//! These parts follow `bevy_ui_widgets`' conventions and know nothing of
//! any kit's palette, skins or typography: any look can be put on them,
//! and each kit's controls put its own (neon_ui's `NeonStepper`,
//! pastel_ui's `PastelStepper` are the same [`Stepper`] underneath).
//!
//! - [`Stepper`]: a whole number kept within a range, stepped by
//!   [`StepperKey`] buttons inside it. It is controlled: a key triggers a
//!   `ValueChange<i64>`, which [`stepper_self_update`] can apply.
//! - [`Pager`]: a page among `pages`, turned by [`PagerStep`] buttons
//!   inside it or a swipe on a [`PageSwipe`] area around it; it moves
//!   itself and triggers [`PageChanged`]. A swipe turns it once far
//!   enough ([`SwipeThreshold`]) or flicked; in progress, it reports how
//!   far it has gone ([`PageSwipe::travelled`]), to follow it.
//! - [`Carousel`]: a pager whose pages ([`CarouselPage`]) sit side by side
//!   in a row and pan with the finger, one to one, then spring to the page
//!   committed (half way, or flicked). Its [`pan`](Carousel::pan), in
//!   pages, is the one value the pages follow, and a game can follow it
//!   too. Offscreen pages hide, pages in transit take no taps or focus,
//!   and a [`CarouselFocus`] takes the focus once its page is committed and
//!   the pan is half way to it.
//!   With [`ReducedMotion`], which the game sets, it cuts instead.
//! - [`Choice`]: one of a few options side by side, chosen by tapping
//!   it, over Bevy's `RadioGroup`; it triggers [`ChoiceChanged`].
//! - [`Dropdown`]: one of a list of options, picked from a popup it opens
//!   over the rest of the UI and places by itself (see
//!   [`DropdownPlacement`]); touch, mouse and keyboard. It spawns the popup
//!   and triggers [`DropdownPopupSpawned`] for a look to fill it with
//!   [`DropdownOption`] buttons, marking the selected one with
//!   [`SelectedOption`]; to screen readers it is a combo box and its popup
//!   a list box. It is controlled: a pick triggers a
//!   `ValueChange<usize>`, which [`dropdown_self_update`] can apply. A
//!   game's Back closes open popups first with [`OpenDropdowns`].
//!
//! The keys, steps, dropdowns and options are Bevy
//! [`Button`](bevy::ui_widgets::Button)s, or anything else that triggers
//! [`Activate`](bevy::ui_widgets::Activate).

use bevy::prelude::*;

mod carousel;
mod choice;
mod dropdown;
mod pager;
mod stepper;

pub use carousel::{
    Carousel, CarouselFocus, CarouselPage, CarouselShield, CarouselSystems, EDGE_GIVE, PAN_RATE,
    ReducedMotion,
};
pub use choice::{Choice, ChoiceChanged, ChoiceOption};
pub use dropdown::{
    DROPDOWN_Z, Dropdown, DropdownLayer, DropdownList, DropdownOption, DropdownPlacement,
    DropdownPopup, DropdownPopupSpawned, DropdownSystems, OpenDropdowns, SelectedOption,
    dropdown_self_update,
};
pub use pager::{
    FLICK_VELOCITY, PageChanged, PageSwipe, Pager, PagerStep, SWIPE_DISTANCE, SwipeThreshold,
};
pub use stepper::{Stepper, StepperKey, stepper_self_update};

/// The observers and systems of the headless parts. Part of
/// [`HeadlessUiPlugin`](crate::HeadlessUiPlugin); a game that wants only
/// these parts adds this alone.
pub struct HeadlessPlugin;

impl Plugin for HeadlessPlugin {
    fn build(&self, app: &mut App) {
        crate::schedule::add_phases(app);
        app.register_type::<Choice>()
            .register_type::<ChoiceOption>()
            .add_observer(choice::choose)
            .register_type::<Stepper>()
            .register_type::<StepperKey>()
            .register_type::<Pager>()
            .register_type::<PagerStep>()
            .add_observer(stepper::step_stepper)
            .register_type::<PageSwipe>()
            .register_type::<SwipeThreshold>()
            .add_observer(pager::turn_pager)
            .add_observer(pager::swipe_pages)
            .add_message::<bevy::picking::events::PointerDragEnd>()
            .add_message::<bevy::picking::events::PointerCancel>()
            .add_message::<bevy::input::touch::TouchInput>()
            .add_systems(
                PreUpdate,
                pager::forget_lost_swipes
                    .after(bevy::input::InputSystems)
                    .before(bevy::picking::PickingSystems::Last),
            )
            .add_systems(
                PreUpdate,
                (pager::end_swipes, pager::hold_swipes_still)
                    .chain()
                    .after(bevy::picking::PickingSystems::Last),
            )
            // They check and lock the parts' options and keys, which their
            // looks follow: so before the states are worked out, or a part
            // is drawn for a frame as it was and eases to how it is.
            .add_systems(
                Update,
                (
                    stepper::disable_stepper_keys,
                    pager::disable_pager_steps,
                    choice::check_choices,
                )
                    .before(crate::interaction::InteractionSystems::States),
            );
        dropdown::plugin(app);
        carousel::plugin(app);
    }
}

/// The nearest ancestor of `entity` that has a `C`.
fn ancestor_with<'a, C: Component>(
    entity: Entity,
    parents: &Query<&ChildOf>,
    widgets: &'a Query<&C>,
) -> Option<(Entity, &'a C)> {
    parents
        .iter_ancestors(entity)
        .find_map(|ancestor| widgets.get(ancestor).ok().map(|widget| (ancestor, widget)))
}
