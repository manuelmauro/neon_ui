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
//!   too. Offscreen pages hide, pages in transit take no taps, only the
//!   page nearest the pan on its way to the committed one takes the keys
//!   and screen readers, and a [`CarouselFocus`] takes the focus once its
//!   page is committed and the pan is half way to it.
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

use crate::schedule::UiPhase;
use bevy::prelude::*;

mod carousel;
mod choice;
mod dropdown;
pub(crate) mod pager;
mod stepper;

pub use carousel::{
    Carousel, CarouselFocus, CarouselPage, CarouselShield, EDGE_GIVE, PAN_RATE, ReducedMotion,
};
pub use choice::{Choice, ChoiceChanged, ChoiceOption};
pub use dropdown::{
    DROPDOWN_Z, Dropdown, DropdownLayer, DropdownList, DropdownOption, DropdownPlacement,
    DropdownPopup, DropdownPopupSpawned, OpenDropdowns, SelectedOption, dropdown_self_update,
};
pub use pager::{
    FLICK_VELOCITY, PageChanged, PageSwipe, Pager, PagerStep, SWIPE_DISTANCE, SwipeThreshold,
};
pub use stepper::{Stepper, StepperKey, stepper_self_update};

/// Marked changed as a part (a stepper's key, a pager's step, a choice's
/// option) or its owner (a stepper, pager or choice) comes or goes, a key
/// or step is given its way anew, or any node is moved: what the parts
/// check (what is around a part) may have changed. Each part's check
/// reads it by its change tick, so it runs only in a frame something
/// changed since it last ran, and a settled screen costs no walk.
#[derive(Resource, Default)]
pub(crate) struct PartsMoved;

/// The parts, their owners, and a node's parent: what a part's lock goes
/// by besides its owner's state, which the checks follow by its change
/// tick.
type PartsAndParents = (
    ChildOf,
    StepperKey,
    Stepper,
    PagerStep,
    Pager,
    ChoiceOption,
    Choice,
);

/// Marks [`PartsMoved`] as a part, an owner or a parent is put on.
fn parts_put_on(_: On<Insert<PartsAndParents>>, mut moved: ResMut<PartsMoved>) {
    moved.set_changed();
}

/// Marks [`PartsMoved`] as a part, an owner or a parent is taken off.
fn parts_taken_off(_: On<Remove<PartsAndParents>>, mut moved: ResMut<PartsMoved>) {
    moved.set_changed();
}

/// The observers and systems of the headless parts. Part of
/// [`HeadlessUiPlugin`](crate::HeadlessUiPlugin); a game that wants only
/// these parts adds this alone.
pub struct HeadlessPlugin;

impl Plugin for HeadlessPlugin {
    fn build(&self, app: &mut App) {
        crate::schedule::add_phases(app);
        app.init_resource::<PartsMoved>()
            .add_observer(parts_put_on)
            .add_observer(parts_taken_off)
            .register_type::<Choice>()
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
            .add_message::<bevy::picking::events::PointerPress>()
            .add_message::<bevy::picking::events::PointerRelease>()
            .add_message::<bevy::picking::events::PointerDragEnd>()
            .init_resource::<bevy::picking::events::PointerState>()
            .init_resource::<pager::LostSwipes>()
            // Ordered as `forget_lost_drags`, for the same reasons.
            .add_systems(
                PreUpdate,
                (
                    pager::forget_lost_swipes
                        .in_set(UiPhase::Ready)
                        .before(bevy::picking::PickingSystems::ProcessInput),
                    // A swipe let go this frame turns by the speed it was
                    // let go at, before a still finger's is forgotten.
                    // Each of `end_swipes` and `follow_fingers` reads what
                    // the other's areas have the gesture under: in one
                    // order, whatever the executor picks.
                    (pager::end_swipes, pager::hold_swipes_still)
                        .chain()
                        .after(crate::scroll::follow_fingers)
                        .in_set(UiPhase::Input),
                ),
            )
            .add_systems(
                Update,
                (
                    stepper::disable_stepper_keys,
                    pager::disable_pager_steps,
                    choice::check_choices,
                    choice::lock_choice_options,
                )
                    .in_set(UiPhase::Parts),
            );
        crate::hold::watch::<stepper::AtItsEnd>(app);
        crate::hold::watch::<pager::NowhereToTurn>(app);
        crate::hold::watch::<choice::OfALockedChoice>(app);
        // A swipe holds the control it takes the gesture from, as a scroll
        // does, with or without the scrolls' plugin, and the sweep lets it
        // go.
        crate::hold::watch::<crate::scroll::HeldByScroll>(app);
        crate::scroll::add_claims(app);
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
