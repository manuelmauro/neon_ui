//! The drag areas ([`Scroll`](crate::scroll::Scroll),
//! [`PageSwipe`](crate::headless::PageSwipe), and the carousel that pans
//! from one): what every one of them shares. A [`Grip`] records who is on
//! an area's drag: the one finger it follows, and the controls each finger
//! on it holds off. [`DragAreas`] lists the kinds of area, once, for every
//! rule that goes by all of them.
//!
//! The rules (the decision record `follow-one-finger-per-drag-area`, in
//! `docs/adr`, says why):
//!
//! - An area follows one finger at a time, as Android's and iOS's lists
//!   and pages do. Another finger on it doesn't move it, and its lift
//!   doesn't end the drag.
//! - Once the area has taken the gesture, a finger landing on it doesn't
//!   tap the control under it: the control is held off until that finger
//!   lifts. So is the control under each finger already down on it.
//! - When the finger the drag follows lifts, or is cancelled, while
//!   another is still down on the area, that one carries the drag on from
//!   where it is; but not one on an area inside it that has the gesture,
//!   whose gesture that finger is part of.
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
//!   lost (see [`touch_lost`]): a cancel, in every way, the same lift
//!   path.
//!
//! A grip only records what its area holds: the area puts the hold on a
//! control as it claims it ([`claim`], [`HeldByDragArea`]), and one sweep
//! over every area lets a control go once none claims it
//! ([`let_go_of_strays`]), as two areas may hold one control. The sweep,
//! and what goes with it, is [`GripPlugin`]'s, for the scrolls' plugin and
//! the headless parts' alike.

use bevy::{
    ecs::{
        entity::{ComponentCloneCtx, SourceComponent},
        system::SystemParam,
    },
    picking::{
        events::{PointerDragEnd, PointerPress, PointerRelease, PointerState},
        pointer::{PointerButton, PointerId},
    },
    prelude::*,
    ui::{InteractionDisabled, Pressed},
    ui_widgets::{Button, Checkbox, RadioButton},
};

use crate::{headless::PageSwipe, hold, schedule::UiPhase, scroll::ScrollDrag};

/// How far, in dp, a finger moves before a press becomes a drag of an
/// area's: a scroll, or a swipe.
pub const DRAG_SLOP: f32 = 8.0;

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

    /// An order of fingers pressed at the same instant, as picking stamps
    /// every press of a frame alike: touches, then the mouse, then custom
    /// pointers, each by id, then by button.
    fn rank(&self) -> (u8, u128, u8) {
        let (kind, id) = match self.pointer {
            PointerId::Touch(id) => (0, u128::from(id)),
            PointerId::Mouse => (1, 0),
            PointerId::Custom(id) => (2, id.as_u128()),
        };
        let button = match self.button {
            PointerButton::Primary => 0,
            PointerButton::Secondary => 1,
            PointerButton::Middle => 2,
        };
        (kind, id, button)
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

    /// The fingers on the drag that are `lost`, each off it as a cancel.
    pub fn lost(&self, lost: impl Fn(Finger) -> bool) -> Vec<Lift> {
        self.fingers()
            .into_iter()
            .filter(|&finger| lost(finger))
            .map(|finger| Lift {
                finger,
                end: End::Cancelled,
            })
            .collect()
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
            .get(finger.pointer, finger.button)
            .is_some_and(|buttons| !buttons.pressing.is_empty())
    }

    /// The fingers picking has down on something inside `area`, and that
    /// thing: the earliest pressed first, those pressed at one instant in
    /// a fixed order (see [`Finger::rank`]).
    pub fn down_inside(&self, area: Entity) -> Vec<(Finger, Entity)> {
        let mut down: Vec<_> =
            self.state
                .pointer_buttons
                .iter()
                .flat_map(|(&(pointer, button), buttons)| {
                    buttons.pressing.iter().map(move |(&target, &(_, at, _))| {
                        (at, Finger::new(pointer, button), target)
                    })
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
    /// one `lost`, nor one on an area inside it that has the gesture,
    /// whose gesture the finger is part of (see [`Taken::between`]).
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
            .find(|&(finger, on)| !lost(finger) && !taken.between(on, area, &self.parents))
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
            .map(|press| (Finger::new(press.pointer.id, press.button), press.entity))
            .collect()
    }

    /// This frame's lifts: the fingers of each release and drag end,
    /// wherever it was sent. A finger's release and its drag's end come
    /// together; the first ends it, and the second finds it off.
    pub fn lifts(&mut self) -> Vec<Finger> {
        let releases = self
            .releases
            .read()
            .map(|release| Finger::new(release.pointer.id, release.button));
        let ends = self
            .ends
            .read()
            .map(|end| Finger::new(end.pointer.id, end.button));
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

/// The areas that have the gesture, as the frame's lifts start: what an
/// area handing its drag on goes by.
///
/// Only an area between a finger and the area handing over matters. A
/// finger's drags reach the areas on its path alone, so no area off it
/// can have the gesture under it. One between is the finger's to carry
/// on with (rule 2 of `follow-one-finger-per-drag-area`). One around the
/// area handing over leaves it nothing to take: an area inside one with
/// the gesture takes none (rule 3), so the finger it follows there drives
/// nothing. And lifts never give an area a gesture, only take one away
/// or hand it to another of the area's fingers, so the areas that have
/// one as the lifts start are all those between that ever can.
pub(crate) struct Taken(Vec<Entity>);

impl Taken {
    /// Of `areas`, each with the finger it has the gesture under, if any.
    pub fn new(areas: impl IntoIterator<Item = (Entity, Option<Finger>)>) -> Taken {
        Taken(
            areas
                .into_iter()
                .filter_map(|(area, finger)| finger.map(|_| area))
                .collect(),
        )
    }

    /// Whether an area between `on` and `area` (`on` included, `area`
    /// not) has the gesture: a finger down on `on` is part of it, for
    /// that area to carry on with, however the areas' lifts are ordered
    /// in the frame.
    pub fn between(&self, on: Entity, area: Entity, parents: &Query<&ChildOf>) -> bool {
        path(on, parents)
            .take_while(|&e| e != area)
            .any(|e| self.0.contains(&e))
    }
}

/// The clone behaviour of a drag area's state ([`ScrollDrag`],
/// [`PageSwipe`]): a copy starts at rest. The drag, and the fingers on
/// it, are the original's: picking sends their events along the
/// original's path, so a copy carrying them on would only act on their
/// lifts, turning a page or flinging for a gesture it never had.
pub(crate) fn at_rest<C: Component + Default>(_: &SourceComponent, ctx: &mut ComponentCloneCtx) {
    ctx.write_target_component(C::default());
}

/// A kind of drag area: a component with a [`Grip`], which takes the
/// gesture under the finger it follows once its drag picks its way.
pub(crate) trait DragArea {
    /// Who is on the area's drag.
    fn grip(&self) -> &Grip;

    /// The finger the area has the gesture under: the one it follows,
    /// once its drag is the area's.
    fn gesture(&self) -> Option<Finger>;
}

/// Every drag area, read. The one list of the kinds of area, so that no
/// rule that goes by every area (which has the gesture under a finger,
/// which claims a control) can leave a kind out: a new kind is added here,
/// and every such rule sees it.
#[derive(SystemParam)]
pub(crate) struct DragAreas<'w, 's> {
    scrolls: Query<'w, 's, (Entity, &'static ScrollDrag)>,
    swipes: Query<'w, 's, (Entity, &'static PageSwipe)>,
}

/// Every drag area read ([`DragAreas`], `p0`), and the areas of one kind
/// written (`p1`, by the query `D`): a system that moves its own areas by
/// what every area has, taking each in turn.
pub(crate) type WithAreas<'w, 's, D> =
    ParamSet<'w, 's, (DragAreas<'static, 'static>, Query<'static, 'static, D>)>;

impl DragAreas<'_, '_> {
    /// The areas `entity` is, of each kind: a scroll, a swipe area, both
    /// or neither.
    fn of(&self, entity: Entity) -> impl Iterator<Item = &dyn DragArea> {
        let scroll = self
            .scrolls
            .get(entity)
            .ok()
            .map(|(_, a)| a as &dyn DragArea);
        let swipe = self
            .swipes
            .get(entity)
            .ok()
            .map(|(_, a)| a as &dyn DragArea);
        scroll.into_iter().chain(swipe)
    }

    /// The finger each area has the gesture under, as of now.
    pub fn taken(&self) -> Taken {
        let scrolls = self.scrolls.iter().map(|(e, a)| (e, a.gesture()));
        let swipes = self.swipes.iter().map(|(e, a)| (e, a.gesture()));
        Taken::new(scrolls.chain(swipes))
    }

    /// Whether an area around `area` has the gesture. An area inside one
    /// that has the gesture takes none: every finger on it is the outer
    /// area's, as Android's pages intercept every pointer once they drag.
    pub fn taken_around(&self, area: Entity, parents: &Query<&ChildOf>) -> bool {
        parents
            .iter_ancestors(area)
            .any(|e| self.of(e).any(|area| area.gesture().is_some()))
    }

    /// Whether an area on `control`'s path claims it.
    pub fn claimed(&self, control: Entity, parents: &Query<&ChildOf>) -> bool {
        path(control, parents).any(|e| self.of(e).any(|area| area.grip().claims(control)))
    }
}

/// A control a drag area took the gesture from: held locked
/// (`InteractionDisabled`) until the drag ends, so the release doesn't
/// activate it, but still looking enabled.
///
/// The kit's own, put on only by the drag areas ([`claim`]), and with no
/// state. The lock is held by the rule of [`crate::hold`], shared with
/// whoever else locks the control: the game, or a part of the kit (a
/// stepper's key at its end, a locked choice). Its lock or unlock during
/// the hold is the control's once the hold lets go, and the control looks
/// disabled meanwhile only if it would be locked without the hold. Taken
/// off by anyone, it lets go.
#[derive(Debug)]
pub struct HeldByDragArea(());

hold::holder!(HeldByDragArea, InteractionDisabled, kit);

/// Holds off `control`, the target of a gesture a drag area took: its
/// release must not activate it. Held already, it is left as it is; and
/// so is one whose hold the game took off while an area still claims it
/// ([`HoldTakenOff`]).
fn hold_control(mut control: EntityWorldMut) {
    if control.contains::<HoldTakenOff>() {
        return;
    }
    control.remove::<Pressed>();
    hold::hold_with(&mut control, HeldByDragArea(()));
}

/// A control a drag area claims whose [`HeldByDragArea`] someone other
/// than the kit took off: the game. The game has its way until no area claims the control any more, every
/// finger it was claimed under lifted: no claim holds it again meanwhile,
/// a new finger's or another area's, so its release reaches it. Taken off
/// by [`let_go_of_strays`] then; never copied with the control.
#[derive(Component, Debug)]
#[component(clone_behavior = Ignore)]
pub(crate) struct HoldTakenOff;

/// The control the kit is letting go of, while it does
/// ([`release_control`]): its hold's removal is the kit's own, not the
/// game's ([`note_hold_taken_off`]).
#[derive(Resource, Default)]
struct LettingGo(Option<Entity>);

/// A drag area's hold taken off a control an area still claims, by
/// someone other than the kit ([`LettingGo`]): the game's, so it stays off
/// for the drag (see [`HoldTakenOff`]). A control despawned is gone, and
/// needs nothing.
fn note_hold_taken_off(
    remove: On<Remove<HeldByDragArea>>,
    letting_go: Res<LettingGo>,
    areas: DragAreas,
    parents: Query<&ChildOf>,
    mut commands: Commands,
) {
    if letting_go.0 != Some(remove.entity) && areas.claimed(remove.entity, &parents) {
        commands.entity(remove.entity).try_insert(HoldTakenOff);
    }
}

/// Lets go of a held control, as the kit: the hold's removal isn't taken
/// for the game's ([`LettingGo`]).
pub(crate) fn release_control(control: &mut EntityWorldMut) {
    let id = control.id();
    control.world_scope(|world| world.resource_mut::<LettingGo>().0 = Some(id));
    hold::let_go::<HeldByDragArea>(control);
    control.world_scope(|world| world.resource_mut::<LettingGo>().0 = None);
}

/// Has `grip` hold `control` off under `finger`: claimed anew, it is
/// held (see [`hold_control`]); it is let go once no area claims it (see
/// [`let_go_of_strays`]).
pub(crate) fn claim(grip: &mut Grip, finger: Finger, control: Entity, commands: &mut Commands) {
    if grip.claim(finger, control) {
        commands.entity(control).queue_silenced(hold_control);
    }
}

/// Has `grip`, its area `area` taking the gesture, hold off the control
/// under each finger picking has down inside it: none of them taps.
pub(crate) fn claim_all_inside(
    grip: &mut Grip,
    area: Entity,
    down: &FingersDown,
    commands: &mut Commands,
) {
    for (finger, target) in down.down_inside(area) {
        if let Some(control) = down.control_of(target) {
            claim(grip, finger, control, commands);
        }
    }
}

/// The drag areas' systems that take fingers off them, and drop the
/// claims those fingers made. The sweep ([`let_go_of_strays`]) runs after
/// them, in each phase they are in.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Lifts {
    /// In `UiPhase::Ready`: the lost touches, taken off as cancels
    /// (`forget_lost_drags`, `forget_lost_swipes`), in either order.
    Lost,
    /// In `UiPhase::Input`: the scrolls' lifts (`follow_fingers`), then
    /// the swipes' (`end_swipes`). Each reads what the other's areas have
    /// the gesture under, so they run in one order, whatever the executor
    /// picks.
    Scrolls,
    Swipes,
}

/// What every drag area shares, for the scrolls' plugin and the headless
/// parts' alike, as either has areas that claim controls: picking's state
/// and messages the areas read, the hold on what they claim
/// ([`HeldByDragArea`]), the sweep that lets go of it
/// ([`let_go_of_strays`]), and the mark of a hold the game took off
/// ([`HoldTakenOff`]). Added once, by whichever comes first
/// ([`add_grip`]).
struct GripPlugin;

impl Plugin for GripPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PointerPress>()
            .add_message::<PointerRelease>()
            .add_message::<PointerDragEnd>()
            // Picking's `InteractionPlugin` keeps it; a game without it
            // has no fingers down.
            .init_resource::<PointerState>()
            .init_resource::<LettingGo>()
            .add_observer(note_hold_taken_off)
            .configure_sets(PreUpdate, (Lifts::Scrolls, Lifts::Swipes).chain())
            .add_systems(
                PreUpdate,
                (
                    // After the lost touches' claims are dropped, before
                    // picking sends this frame's pointer events: a new
                    // touch may press what a lost one held (under its id,
                    // as platforms reuse them), and must find it let go.
                    let_go_of_strays.after(Lifts::Lost).in_set(UiPhase::Ready),
                    // After every area has taken its holds and let them
                    // go this frame.
                    let_go_of_strays.after(Lifts::Swipes).in_set(UiPhase::Input),
                ),
            );
        hold::watch::<HeldByDragArea>(app);
    }
}

/// Adds [`GripPlugin`] unless it is in already.
pub(crate) fn add_grip(app: &mut App) {
    if !app.is_plugin_added::<GripPlugin>() {
        app.add_plugins(GripPlugin);
    }
}

/// The controls a drag area's hold is on, or was taken off mid-drag:
/// whether each is held, and whether it is marked [`HoldTakenOff`].
type HeldOrTakenOff<'w, 's> = Query<
    'w,
    's,
    (Entity, Has<HeldByDragArea>, Has<HoldTakenOff>),
    Or<(With<HeldByDragArea>, With<HoldTakenOff>)>,
>;

/// Lets go of each control no drag area on its path holds off any more:
/// every area that held it has let it go. Areas hold controls alone, and
/// two can hold one (a list scrolling around a swipe, a finger on a
/// control in both); only this lets go, so a control is let go once the
/// last area holding it does. It also lets go of a control moved out from
/// under the area holding it, whose drag's end would never reach that
/// area. A control whose hold the game took off is the kit's to hold
/// again once no area claims it ([`HoldTakenOff`]).
pub(crate) fn let_go_of_strays(
    held: HeldOrTakenOff,
    areas: DragAreas,
    parents: Query<&ChildOf>,
    mut commands: Commands,
) {
    for (control, held, taken_off) in &held {
        if areas.claimed(control, &parents) {
            continue;
        }
        if held {
            commands
                .entity(control)
                .queue_silenced(|mut control: EntityWorldMut| release_control(&mut control));
        }
        if taken_off {
            commands.entity(control).try_remove::<HoldTakenOff>();
        }
    }
}

/// Whether the drag of `pointer` is lost, as of this frame's `touches`:
/// it is a touch's, a touch was cancelled or started this frame, and its
/// own is not just lifted, and is either not down or down anew. The
/// mouse's and custom pointers' drags are never lost. Only a cancel or a
/// new gesture can reveal one lost; a touch lifted ends its drag itself,
/// later this frame, even as another lands.
///
/// A touch that started this frame is not the one whose drag was kept
/// from before: platforms reuse ids (Android gives every gesture's first
/// finger id 0), so a lost touch whose cancel never came can start again
/// under its own id, or be cancelled and started again in one frame.
/// That holds only while this runs before picking sends the frame's
/// drags. A touch both lifted and started this frame may be a new tap
/// whose end never comes, or a finger lifted as another lands under its
/// id; `Touches` can't tell them apart, and the end on its way wins.
pub(crate) fn touch_lost(pointer: PointerId, touches: &Touches) -> bool {
    let Some(id) = pointer.get_touch_id() else {
        return false;
    };
    let changed = touches.any_just_canceled() || touches.any_just_pressed();
    changed
        && !touches.just_released(id)
        && (touches.get_pressed(id).is_none() || touches.just_pressed(id))
}
