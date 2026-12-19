//! [`Grip`]: who is on a drag area ([`Scroll`](crate::scroll::Scroll),
//! [`PageSwipe`](crate::headless::PageSwipe)): the one finger its drag
//! follows, and the controls each finger on it holds off.
//!
//! The rules (the decision record `follow-one-finger-per-drag-area`, in
//! `docs/adr`, says why):
//!
//! - A finger is a pointer's primary button: a touch, a pen, the mouse's
//!   left button. A right or middle button drags nothing, is no part of
//!   a gesture and activates no control, as on a desktop (see
//!   [`refuse_other_buttons`](crate::scroll::refuse_other_buttons)).
//! - An area follows one finger at a time, as Android's and iOS's lists
//!   and pages do. Another finger on it doesn't move it, and its lift
//!   doesn't end the drag.
//! - Once the area has taken the gesture, a finger landing on it doesn't
//!   tap the control under it: the control is held off until that finger
//!   lifts. So is the control under each finger already down on it.
//! - When the finger the drag follows lifts, or is cancelled, while
//!   another is still down on the area, that one carries the drag on from
//!   where it is; but not one another area has the gesture under, whose
//!   drags this area never sees.
//! - An area inside one that has the gesture takes none: every finger on
//!   it is the outer area's.
//! - A drag ends by its finger, wherever picking sends the end: picking
//!   sends a drag's end to the control it started on, which a game may
//!   have rebuilt or despawned since, and a release to what the finger
//!   hovered last frame. So each area hears every release and drag end,
//!   and keeps its own fingers'; and a finger picking no longer has down,
//!   with neither heard, was cancelled (picking forgets a finger it
//!   cancels, whether or not the cancel reached anything). A touch the
//!   platform lost is cancelled too, as soon as a touch event shows it
//!   lost (see [`touch_lost`](crate::scroll::touch_lost)): a cancel, in
//!   every way, the same lift path.
//!
//! A grip only records what its area holds: the area puts the hold on a
//! control as it claims it, and one sweep over every area lets a control
//! go once none claims it (see `let_go_of_strays`), as two areas may hold
//! one control.

use bevy::{
    ecs::system::SystemParam,
    picking::{
        events::{PointerDragEnd, PointerPress, PointerRelease, PointerState},
        pointer::{PointerButton, PointerId},
    },
    prelude::*,
    ui_widgets::{Button, Checkbox, RadioButton},
};

/// Buttons, checkboxes and radio buttons: the controls an area knows of.
pub(crate) type Controls<'w, 's> =
    Query<'w, 's, (), Or<(With<Button>, With<Checkbox>, With<RadioButton>)>>;

/// The control `entity` is, or is inside.
pub(crate) fn control_of(
    entity: Entity,
    parents: &Query<&ChildOf>,
    controls: &Controls,
) -> Option<Entity> {
    path(entity, parents).find(|&e| controls.contains(e))
}

/// The target of a pointer event and every ancestor: where the scrolls
/// and swipes it concerns are.
///
/// Bevy's widgets stop the pointer events they handle from bubbling past
/// them: a button stops its press, release, drag end and cancel. So the
/// kit reads those from picking's messages, which reach it whatever
/// handled them, rather than observing them on its areas.
pub(crate) fn path<'a>(
    target: Entity,
    parents: &'a Query<&ChildOf>,
) -> impl Iterator<Item = Entity> + 'a {
    std::iter::once(target).chain(parents.iter_ancestors(target))
}

/// A pointer's primary button held down: a touch, a pen, or the mouse's
/// left button. Only it drags an area, as on every platform the kit runs
/// on: picking reports a drag for each button, but a right or middle
/// button dragged on a desktop list scrolls nothing. A pointer's other
/// buttons are no fingers: they move no area, are no part of its gesture,
/// and catch no fling (and activate no control: see
/// [`refuse_other_buttons`](crate::scroll::refuse_other_buttons)).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub(crate) struct Finger {
    pub pointer: PointerId,
}

impl Finger {
    /// The finger of `pointer`'s `button`, if it is one: the primary
    /// button (picking reports every touch as one).
    pub(crate) fn of(pointer: PointerId, button: PointerButton) -> Option<Finger> {
        (button == PointerButton::Primary).then_some(Finger { pointer })
    }

    /// An order of fingers pressed at the same instant, as picking stamps
    /// every press of a frame alike: touches, then the mouse, then custom
    /// pointers, each by id.
    fn rank(&self) -> (u8, u128) {
        match self.pointer {
            PointerId::Touch(id) => (0, u128::from(id)),
            PointerId::Mouse => (1, 0),
            PointerId::Custom(id) => (2, id.as_u128()),
        }
    }
}

/// Who is on an area's drag.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub(crate) enum Grip {
    /// No finger: no drag.
    #[default]
    Free,
    /// The drag follows `finger`, from its first move, or from catching a
    /// fling; `claims` are the controls held off, each with the finger on
    /// it (one under two fingers twice).
    Following {
        finger: Finger,
        claims: Vec<(Finger, Entity)>,
    },
}

/// What a finger's lift did to a grip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Off {
    /// Another finger than the one followed (its claims, if any, dropped),
    /// or none: the drag goes on as it was.
    Kept,
    /// The finger followed: another carries the drag on.
    HandedOver,
    /// The finger followed, with none to carry it on: the drag is over,
    /// every claim dropped.
    Ended,
}

impl Grip {
    /// The finger the drag follows.
    pub fn followed(&self) -> Option<Finger> {
        match self {
            Grip::Free => None,
            Grip::Following { finger, .. } => Some(*finger),
        }
    }

    /// Follows `finger`, unless the drag follows another: whether it
    /// follows `finger`.
    pub fn follow(&mut self, finger: Finger) -> bool {
        match self {
            Grip::Free => {
                *self = Grip::Following {
                    finger,
                    claims: Vec::new(),
                };
                true
            }
            Grip::Following {
                finger: followed, ..
            } => *followed == finger,
        }
    }

    fn claims_slice(&self) -> &[(Finger, Entity)] {
        match self {
            Grip::Free => &[],
            Grip::Following { claims, .. } => claims,
        }
    }

    /// Whether a finger on the drag holds `control` off.
    pub fn claims(&self, control: Entity) -> bool {
        self.claims_slice().iter().any(|&(_, held)| held == control)
    }

    /// Holds `control` off under `finger`, whose lift must not tap it:
    /// whether the claim is new. A free grip claims nothing: only an area
    /// following a finger holds controls off.
    pub fn claim(&mut self, finger: Finger, control: Entity) -> bool {
        let Grip::Following { claims, .. } = self else {
            return false;
        };
        if claims.contains(&(finger, control)) {
            return false;
        }
        claims.push((finger, control));
        true
    }

    /// Every finger on the drag, once each.
    pub fn fingers(&self) -> Vec<Finger> {
        let mut fingers: Vec<Finger> = self.followed().into_iter().collect();
        for &(finger, _) in self.claims_slice() {
            if !fingers.contains(&finger) {
                fingers.push(finger);
            }
        }
        fingers
    }

    /// `finger` is off the drag: its claims are dropped, and if the drag
    /// followed it, it follows `next()` from here, or is over.
    pub fn lift(&mut self, lifted: Finger, next: impl FnOnce() -> Option<Finger>) -> Off {
        let Grip::Following { finger, claims } = self else {
            return Off::Kept;
        };
        claims.retain(|&(on, _)| on != lifted);
        if *finger != lifted {
            return Off::Kept;
        }
        match next() {
            Some(next) => {
                *finger = next;
                Off::HandedOver
            }
            None => {
                *self = Grip::Free;
                Off::Ended
            }
        }
    }
}

/// How a finger left a drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// Lifted: a scroll may fling, a swipe may turn the page.
    Lifted,
    /// Cancelled, or no longer down with no lift heard: nothing flings or
    /// turns.
    Cancelled,
}

/// A finger off the screen, and how it left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lift {
    pub finger: Finger,
    pub end: End,
}

/// Which fingers picking has down where: for the areas' observers and
/// systems alike.
#[derive(SystemParam)]
pub(crate) struct FingersDown<'w, 's> {
    state: Res<'w, PointerState>,
    pub parents: Query<'w, 's, &'static ChildOf>,
    controls: Controls<'w, 's>,
}

impl FingersDown<'_, '_> {
    /// Whether picking still has `finger` down, as far as it knows: picking
    /// forgets a finger as it lifts or is cancelled, whether or not the
    /// event reached anything.
    pub fn down(&self, finger: Finger) -> bool {
        self.state
            .get(finger.pointer, PointerButton::Primary)
            .is_some_and(|buttons| !buttons.pressing.is_empty())
    }

    /// The fingers picking has down on something inside `area`, and that
    /// thing: the earliest pressed first, those pressed at one instant in
    /// a fixed order (see [`Finger::rank`]).
    pub fn down_inside(&self, area: Entity) -> Vec<(Finger, Entity)> {
        let mut down: Vec<_> = self
            .state
            .pointer_buttons
            .iter()
            .filter_map(|(&(pointer, button), buttons)| {
                Some((Finger::of(pointer, button)?, buttons))
            })
            .flat_map(|(finger, buttons)| {
                buttons
                    .pressing
                    .iter()
                    .map(move |(&target, &(_, at, _))| (at, finger, target))
            })
            .filter(|&(_, _, target)| path(target, &self.parents).any(|e| e == area))
            .collect();
        down.sort_by_key(|&(at, finger, _)| (at, finger.rank()));
        down.into_iter()
            .map(|(_, finger, target)| (finger, target))
            .collect()
    }

    /// The finger to carry a drag on `area` on as its finger lifts:
    /// another picking has down inside it, the earliest pressed, but not
    /// one `lost`, nor one another area has (see [`Taken::passes`]).
    /// Picking forgets a finger as it lifts, or is cancelled, so not the
    /// one that did.
    pub fn next_inside(
        &self,
        area: Entity,
        taken: &Taken,
        lost: impl Fn(Finger) -> bool,
    ) -> Option<Finger> {
        self.down_inside(area)
            .into_iter()
            .find(|&(finger, on)| !lost(finger) && !taken.passes(area, finger, on, &self.parents))
            .map(|(finger, _)| finger)
    }

    /// The control under a press of `target`.
    pub fn control_of(&self, target: Entity) -> Option<Entity> {
        control_of(target, &self.parents, &self.controls)
    }
}

/// What the areas need to know of their fingers: this frame's presses
/// and lifts, and which fingers picking has down where.
#[derive(SystemParam)]
pub(crate) struct Fingers<'w, 's> {
    presses: MessageReader<'w, 's, PointerPress>,
    releases: MessageReader<'w, 's, PointerRelease>,
    ends: MessageReader<'w, 's, PointerDragEnd>,
    pub down: FingersDown<'w, 's>,
}

impl Fingers<'_, '_> {
    /// This frame's presses: the finger, and what it pressed.
    pub fn presses(&mut self) -> Vec<(Finger, Entity)> {
        self.presses
            .read()
            .filter_map(|press| Some((Finger::of(press.pointer.id, press.button)?, press.entity)))
            .collect()
    }

    /// This frame's lifts: the fingers of each release and drag end,
    /// wherever it was sent. A finger's release and its drag's end come
    /// together; the first ends it, and the second finds it off.
    pub fn lifts(&mut self) -> Vec<Finger> {
        let releases = self
            .releases
            .read()
            .filter_map(|release| Finger::of(release.pointer.id, release.button));
        let ends = self
            .ends
            .read()
            .filter_map(|end| Finger::of(end.pointer.id, end.button));
        releases.chain(ends).collect()
    }

    /// The fingers on `grip`'s drag off this frame: those of `lifts`,
    /// lifted, and those picking no longer has down, cancelled. A lift of
    /// a finger not on the drag isn't the drag's, so an area no lift
    /// concerns is left unwritten.
    pub fn off(&self, grip: &Grip, lifts: &[Finger]) -> Vec<Lift> {
        let mut off = Vec::new();
        for finger in grip.fingers() {
            let end = if lifts.contains(&finger) {
                End::Lifted
            } else if !self.down.down(finger) {
                End::Cancelled
            } else {
                continue;
            };
            off.push(Lift { finger, end });
        }
        off
    }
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

/// The finger each area has the gesture under, kept as lifts change it
/// within a frame: an area can't hand its drag to one another area has.
pub(crate) struct Taken(Vec<(Entity, Finger)>);

impl Taken {
    /// Of `areas`, each with the finger it has the gesture under, if any.
    pub fn new(areas: impl IntoIterator<Item = (Entity, Option<Finger>)>) -> Taken {
        Taken(
            areas
                .into_iter()
                .filter_map(|(area, finger)| Some((area, finger?)))
                .collect(),
        )
    }

    /// Whether an area other than `area` has the gesture under `finger`.
    pub fn elsewhere(&self, area: Entity, finger: Finger) -> bool {
        self.0
            .iter()
            .any(|&(other, under)| other != area && under == finger)
    }

    /// Whether `area` can't be handed `finger`, down on `on`: another area
    /// has the gesture under it, whose drags `area` would never see; or an
    /// area between `on` and `area` has a gesture, so the finger is part
    /// of it (it is that area's to carry on with). The second holds
    /// however the areas' lifts are ordered: the inner area may not have
    /// taken the finger yet this frame.
    pub fn passes(
        &self,
        area: Entity,
        finger: Finger,
        on: Entity,
        parents: &Query<&ChildOf>,
    ) -> bool {
        self.elsewhere(area, finger)
            || path(on, parents)
                .take_while(|&e| e != area)
                .any(|e| self.0.iter().any(|&(other, _)| other == e))
    }

    /// `area` has the gesture under `finger` now, if any.
    pub fn set(&mut self, area: Entity, finger: Option<Finger>) {
        self.0.retain(|&(other, _)| other != area);
        self.0.extend(finger.map(|finger| (area, finger)));
    }
}
