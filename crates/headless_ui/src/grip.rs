//! [`Grip`]: who is on a drag area ([`Scroll`](crate::scroll::Scroll),
//! [`PageSwipe`](crate::headless::PageSwipe)): the one finger its drag
//! follows, and the controls held off under each finger on it.
//!
//! An area follows one finger at a time, as Android's and iOS's lists and
//! pages do. Another finger on it doesn't move it, and its lift doesn't
//! end the drag. Once the area has taken the gesture, a finger landing on
//! it presses nothing: the control under it is held off until it lifts.
//! When the finger the drag follows lifts while another is still down on
//! the area, that one carries the drag on from where it is.
//!
//! A drag ends by its finger, wherever picking sends the end: picking
//! sends a drag's end to the control it started on, which a game may have
//! rebuilt or despawned since, a release to what the finger hovered last
//! frame, and a cancel to what it hovers, if anything. So each area
//! hears every release, end and cancel, and keeps the ones of its own
//! fingers; and a finger picking no longer has down is let go of, with
//! no end heard.

use bevy::{
    ecs::system::SystemParam,
    picking::{
        events::{PointerCancel, PointerDragEnd, PointerPress, PointerRelease, PointerState},
        pointer::{PointerButton, PointerId},
    },
    prelude::*,
};

use crate::scroll::{Controls, control_of, hold, path, release};

/// A pointer's button held down: a finger, or a mouse button. Two buttons
/// of a mouse are two fingers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub(crate) struct Finger {
    pub pointer: PointerId,
    pub button: PointerButton,
}

impl Finger {
    pub(crate) fn new(pointer: PointerId, button: PointerButton) -> Finger {
        Finger { pointer, button }
    }
}

/// Who is on an area's drag: the finger it follows, and the controls held
/// off under each finger on it.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub(crate) struct Grip {
    /// The finger the drag follows, from its first move; or the one that
    /// caught a fling, until it lifts.
    driver: Option<Finger>,
    /// The controls held off, each with the finger on it.
    held: Vec<(Finger, Entity)>,
}

impl Grip {
    /// The finger the drag follows.
    pub fn driver(&self) -> Option<Finger> {
        self.driver
    }

    /// Whether the drag follows `finger`: it does if it follows no other.
    pub fn follows(&mut self, finger: Finger) -> bool {
        *self.driver.get_or_insert(finger) == finger
    }

    /// The drag follows `finger` from here.
    pub fn take(&mut self, finger: Finger) {
        self.driver = Some(finger);
    }

    /// Whether `finger` is on the drag: followed, or holding a control.
    pub fn has(&self, finger: Finger) -> bool {
        self.driver == Some(finger) || self.holds(finger)
    }

    /// Whether a control is held off under `finger`.
    pub fn holds(&self, finger: Finger) -> bool {
        self.held.iter().any(|&(on, _)| on == finger)
    }

    /// Every finger on the drag.
    pub fn fingers(&self) -> impl Iterator<Item = Finger> + '_ {
        self.driver
            .into_iter()
            .chain(self.held.iter().map(|&(finger, _)| finger))
    }

    /// Holds off `control`, under `finger`: its release must not activate
    /// it.
    pub fn hold(&mut self, finger: Finger, control: Entity, commands: &mut Commands) {
        if self.held.contains(&(finger, control)) {
            return;
        }
        // Held already under another finger, the hold finds it disabled
        // and leaves it be; it is let go once neither is on it.
        commands.entity(control).queue_silenced(hold);
        self.held.push((finger, control));
    }

    /// Holds off the control under each finger picking has down inside
    /// `area`: the area has taken the gesture, and none of its fingers
    /// presses anything.
    pub fn hold_all_inside(
        &mut self,
        area: Entity,
        state: &PointerState,
        (parents, controls): (&Query<&ChildOf>, &Controls),
        commands: &mut Commands,
    ) {
        for (finger, target) in down_inside(state, area, parents) {
            if let Some(control) = control_of(target, parents, controls) {
                self.hold(finger, control, commands);
            }
        }
    }

    /// Lets go of the controls held under `finger`, but for any another
    /// finger on the drag still has under it; and of the drag, if it followed
    /// `finger`.
    pub fn let_go(&mut self, finger: Finger, commands: &mut Commands) {
        if self.driver == Some(finger) {
            self.driver = None;
        }
        let (gone, kept): (Vec<_>, Vec<_>) = self.held.iter().partition(|&&(on, _)| on == finger);
        self.held = kept;
        for (_, control) in gone {
            if !self.held.iter().any(|&(_, held)| held == control) {
                commands.entity(control).queue_silenced(release);
            }
        }
    }

    /// Lets go of every control held and of the drag.
    pub fn let_go_all(&mut self, commands: &mut Commands) {
        // A control under two fingers is let go twice: the second finds it
        // let go already.
        for (_, control) in std::mem::take(&mut self.held) {
            commands.entity(control).queue_silenced(release);
        }
        self.driver = None;
    }
}

/// A finger that lifted, or was cancelled, or that picking no longer has
/// down; and whether it lifted, ending its drag as a release would (a
/// scroll may fling, a swipe may turn the page).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lift {
    pub finger: Finger,
    pub lifted: bool,
}

/// What the areas need to know of their fingers: this frame's presses
/// and lifts, and which fingers picking has down where.
#[derive(SystemParam)]
pub(crate) struct Fingers<'w, 's> {
    presses: MessageReader<'w, 's, PointerPress>,
    releases: MessageReader<'w, 's, PointerRelease>,
    ends: MessageReader<'w, 's, PointerDragEnd>,
    cancels: MessageReader<'w, 's, PointerCancel>,
    state: Res<'w, PointerState>,
    pub parents: Query<'w, 's, &'static ChildOf>,
    pub controls: Controls<'w, 's>,
}

impl Fingers<'_, '_> {
    /// This frame's presses: the finger, and what it pressed.
    pub fn presses(&mut self) -> Vec<(Finger, Entity)> {
        self.presses
            .read()
            .map(|press| (Finger::new(press.pointer.id, press.button), press.entity))
            .collect()
    }

    /// This frame's lifts: each release, drag end and cancel, wherever it
    /// was sent. A finger's release and its drag's end come together; the
    /// first ends it, and the second finds nothing. A cancel is of every
    /// button of its pointer.
    pub fn lifts(&mut self) -> Vec<Lift> {
        let releases = self.releases.read().map(|release| Lift {
            finger: Finger::new(release.pointer.id, release.button),
            lifted: true,
        });
        let ends = self.ends.read().map(|end| Lift {
            finger: Finger::new(end.pointer.id, end.button),
            lifted: true,
        });
        let cancels = self.cancels.read().flat_map(|cancel| {
            let pointer = cancel.pointer.id;
            PointerButton::iter().map(move |button| Lift {
                finger: Finger::new(pointer, button),
                lifted: false,
            })
        });
        releases.chain(ends).chain(cancels).collect()
    }

    /// Whether picking still has `finger` down, as far as it knows: picking
    /// forgets a finger as it lifts or is cancelled, whether or not the
    /// event reached anything.
    pub fn down(&self, finger: Finger) -> bool {
        self.state
            .get(finger.pointer, finger.button)
            .is_some_and(|buttons| !buttons.pressing.is_empty())
    }

    /// The fingers picking has down on something inside `area`.
    pub fn down_inside(&self, area: Entity) -> Vec<(Finger, Entity)> {
        down_inside(&self.state, area, &self.parents)
    }

    /// The finger to carry a drag on `area` on as its finger lifts:
    /// another picking has down inside it, the earliest pressed, but for
    /// one another area has the gesture under (`taken`), whose drags
    /// that area takes, so this one would never see them. Picking forgets
    /// a finger as it lifts, or is cancelled, so not the one that did.
    pub fn next_inside(&self, area: Entity, taken: impl Fn(Finger) -> bool) -> Option<Finger> {
        self.down_inside(area)
            .into_iter()
            .map(|(finger, _)| finger)
            .find(|&finger| !taken(finger))
    }

    /// The fingers on `grip` picking no longer has down, whose lift no
    /// event brought: let go as if cancelled.
    pub fn gone(&self, grip: &Grip) -> Vec<Lift> {
        grip.fingers()
            .filter(|&finger| !self.down(finger))
            .map(|finger| Lift {
                finger,
                lifted: false,
            })
            .collect()
    }

    /// The control under a press of `target`.
    pub fn control_of(&self, target: Entity) -> Option<Entity> {
        control_of(target, &self.parents, &self.controls)
    }
}

/// The fingers `state` has down on something inside `area`, and that
/// thing, the earliest pressed first.
pub(crate) fn down_inside(
    state: &PointerState,
    area: Entity,
    parents: &Query<&ChildOf>,
) -> Vec<(Finger, Entity)> {
    let mut down: Vec<_> = state
        .pointer_buttons
        .iter()
        .flat_map(|(&(pointer, button), buttons)| {
            buttons
                .pressing
                .iter()
                .map(move |(&target, &(_, at, _))| (at, Finger::new(pointer, button), target))
        })
        .filter(|&(_, _, target)| path(target, parents).any(|e| e == area))
        .collect();
    down.sort_by_key(|&(at, _, _)| at);
    down.into_iter()
        .map(|(_, finger, target)| (finger, target))
        .collect()
}

/// Whether an area around `area` has the gesture: `gesture` gives the
/// finger an entity has it under, if it is an area that has one. An area
/// inside one that has the gesture takes none: every finger on it is the
/// outer area's, as Android's pages intercept every pointer once they
/// drag.
pub(crate) fn taken_around(
    area: Entity,
    parents: &Query<&ChildOf>,
    gesture: impl Fn(Entity) -> Option<Finger>,
) -> bool {
    parents.iter_ancestors(area).any(|e| gesture(e).is_some())
}

/// The fingers `areas` have the gesture under, but for `area`'s: `area`
/// can't hand its drag to one of them.
pub(crate) fn taken_elsewhere(areas: &[(Entity, Finger)], area: Entity, finger: Finger) -> bool {
    areas
        .iter()
        .any(|&(other, taken)| other != area && taken == finger)
}
