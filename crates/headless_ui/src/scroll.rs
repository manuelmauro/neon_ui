//! [`Scroll`]: a column that scrolls by touch drag and by mouse wheel,
//! for content that may not fit: long screens, and any screen at a large
//! [`TextScale`](crate::tokens::TextScale).
//!
//! On a touch screen a drag that starts on a control must scroll, not
//! press it. The kit's controls activate on a tap anyway (see
//! [`TapToActivate`]); one given `ActivateOnPress` taps instead while it is
//! inside a scroll or a swipe area, as a drag couldn't start on it, and
//! activates on press again once out of every one ([`TapsInDragArea`]).
//! Once a drag passes [`DRAG_SLOP`] the scroll
//! takes the gesture, and the control under the finger lets go without
//! activating; a drag that goes sideways is left to a swipe around the
//! scroll (a [`PageSwipe`](crate::headless::PageSwipe)). Dragged past its top or bottom, the scroll lights that
//! edge (see [`overscroll`](crate::overscroll)).
//!
//! Let go while moving, the scroll flings on, slowing as native lists do,
//! and lights the edge it runs into. A touch catches a fling: it stops
//! the scroll, and doesn't press the control under it.
//!
//! Only a pointer's primary button drags it (a touch, a pen, the mouse's
//! left button): a right or middle button dragged on it scrolls nothing,
//! and one clicked on a control, in a scroll or not, does nothing to it
//! (see [`refuse_other_buttons`]).
//! A scroll follows one finger at a time (the decision record
//! `follow-one-finger-per-drag-area` says how): a second finger doesn't
//! move it, and once it scrolls, the control under that finger is held
//! off and doesn't activate; the first finger lifting, the second carries
//! the drag on.

use crate::schedule::UiPhase;
use bevy::{
    ecs::{event::EventPattern, system::SystemParam},
    input::touch::{TouchInput, TouchPhase},
    picking::{
        PickingSystems,
        events::{
            PointerDrag, PointerDragEnd, PointerPress, PointerRelease, PointerScroll, PointerState,
        },
        hover::{HoverMap, PreviousHoverMap},
        pointer::{PointerAction, PointerId, PointerInput},
    },
    prelude::*,
    ui::{Checked, InteractionDisabled, Pressed, UiScale},
    ui_widgets::{
        Activate, ActivateOnPress, Checkbox, RadioButton, RadioGroup, ScrollArea, ValueChange,
    },
};

use crate::{
    grip::{End, Finger, Fingers, FingersDown, Grip, Lift, Off, Taken, path, taken_around},
    headless::PageSwipe,
    hold::{self, HeldAs, Holdable},
    interaction::TouchPress,
    overscroll::{Edge, Overscroll},
};

/// How far, in dp, a finger moves before a press becomes a scroll.
pub const DRAG_SLOP: f32 = 8.0;

/// How much of a drag's latest movement sets the speed it flings at, in
/// seconds.
const VELOCITY_WINDOW: f64 = 0.1;
/// A finger still this long, in seconds, before it lifts doesn't fling.
const STILL: f64 = 0.07;
/// The slowest fling, and the fastest, in dp a second (Android's).
const MIN_FLING: f32 = 50.0;
const MAX_FLING: f32 = 8000.0;
/// How quickly a fling slows: its speed falls by a factor of e every
/// `1 / DECELERATION` seconds (iOS's normal rate).
const DECELERATION: f32 = 2.0;
/// Slower than this, in dp a second, a fling stops.
const STOP: f32 = 10.0;

/// A column whose content scrolls vertically when it overflows: by touch
/// drag, mouse wheel or trackpad. Give it a bounded height (a fixed one,
/// or `flex_grow` with `min_height: px(0)` in a column) for it to have
/// anything to scroll.
///
/// ```ignore
/// bsn! {
///     @Scroll
///     Node { flex_grow: 1., min_height: px(0) }
///     Children [ /* rows */ ]
/// }
/// ```
#[derive(SceneComponent, Clone, Default, Reflect)]
#[scene(ScrollProps)]
#[reflect(Component, Clone, Default)]
pub struct Scroll;

/// Props of a [`Scroll`]; it has none of its own.
#[derive(Default)]
pub struct ScrollProps {}

impl Scroll {
    fn scene(_: ScrollProps) -> impl Scene {
        bsn! {
            ScrollArea
            ScrollDrag
            Overscroll
            Node {
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
            }
            on(drag_scroll)
            on(wheel_stops_fling)
        }
    }
}

/// How far the current drag on a [`Scroll`] has gone, and whether it
/// has become a scroll.
#[derive(Component, Clone, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct ScrollDrag {
    /// Who is on the drag: the finger it follows, and the controls held
    /// off under each finger.
    grip: Grip,
    /// How far the drag went, in dp, until it picks its way.
    travelled: Vec2,
    scrolling: bool,
    /// The drag went sideways: it is not the scroll's, but a swipe's
    /// around it.
    sideways: bool,
    /// The drag's latest movement: when, in seconds, and how far it had
    /// scrolled by then, in dp.
    #[reflect(ignore)]
    track: Vec<(f64, f32)>,
    /// How far the drag has scrolled, in dp.
    travel: f32,
    /// A fling's speed, in dp a second (toward the end: positive).
    fling: f32,
}

impl ScrollDrag {
    /// Notes the drag scrolled `by` dp at `now` seconds.
    fn track(&mut self, now: f64, by: f32) {
        self.travel += by;
        self.track.push((now, self.travel));
        self.track.retain(|&(t, _)| now - t <= VELOCITY_WINDOW);
    }

    /// The speed to fling at, in dp a second, when the drag lets go at
    /// `now`: how fast it scrolled lately, unless it stopped first.
    fn fling_speed(&self, now: f64) -> f32 {
        let (Some(&(first, from)), Some(&(last, to))) = (self.track.first(), self.track.last())
        else {
            return 0.0;
        };
        if now - last > STILL || last - first < 1e-3 {
            return 0.0;
        }
        let speed = (to - from) / (last - first) as f32;
        if speed.abs() < MIN_FLING {
            return 0.0;
        }
        speed.clamp(-MAX_FLING, MAX_FLING)
    }

    /// Whether a fling is under way.
    pub fn flinging(&self) -> bool {
        self.fling != 0.0
    }

    /// The finger the scroll has the gesture under: the one it follows,
    /// once it scrolls.
    pub(crate) fn gesture(&self) -> Option<Finger> {
        self.grip.followed().filter(|_| self.scrolling)
    }
}

/// How far a scroll of `node` can go, in dp.
fn scroll_range(node: &ComputedNode) -> f32 {
    let visible = node.size().y * node.inverse_scale_factor;
    let content = node.content_size().y * node.inverse_scale_factor;
    (content - visible).max(0.0)
}

/// A control that activates on a tap: when the finger or button lifts on
/// it, not when it lands. Sliding off before lifting cancels the tap, and
/// the control shows as pressed only while the pointer is on it. As both
/// Android and iOS do it, and every kit control does, unless it is given
/// `ActivateOnPress`: for controls whose moment matters, such as a game's
/// answer, outside a [`Scroll`] or [`PageSwipe`] area (one given it in an
/// area taps while it is there: see [`TapsInDragArea`]).
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct TapToActivate;

/// A control inside a drag area (a [`Scroll`], or a [`PageSwipe`] area, a
/// carousel's among them) that would activate on press: held to activate
/// on a tap instead, so that a drag can start on it, by the rule of
/// [`crate::hold`], for exactly as long as it is inside one. Its
/// `ActivateOnPress` and its `TapToActivate`, and what the game writes to
/// them meanwhile, are its own once it is out of every one. Its
/// `ActivateOnPress` is held off the control, so taking it away meanwhile
/// does nothing that can be seen, and it is back once out: a control that
/// should stop activating on press has it taken away once it is out.
#[derive(Debug, Default)]
pub(crate) struct TapsInDragArea;

hold::holder!(TapsInDragArea, (ActivateOnPress, TapToActivate), kit);

/// Whether a control activates on press: it doesn't, held in a scroll.
impl Holdable for ActivateOnPress {
    const HELD: HeldAs<Self> = HeldAs::Off;
}

/// Whether a control activates on a tap: it does, held in a scroll.
impl Holdable for TapToActivate {
    const HELD: HeldAs<Self> = HeldAs::On(TapToActivate);
}

/// A control a scroll or swipe took the gesture from: held locked
/// (`InteractionDisabled`) until the drag ends, so the release doesn't
/// activate it, but still looking enabled.
///
/// The kit's own, put on only by the scroll and the swipe, and with no
/// state. The lock is held by the rule of [`crate::hold`], shared with
/// whoever else locks the control: the game, or a part of the kit (a
/// stepper's key at its end, a locked choice). Its lock or unlock during
/// the hold is the control's once the hold lets go, and the control looks
/// disabled meanwhile only if it would be locked without the hold. Taken
/// off by anyone, it lets go. Also on a control another button than the
/// primary presses or lifts on, for that frame (see
/// [`refuse_other_buttons`]).
#[derive(Debug)]
pub struct HeldByScroll(());

hold::holder!(HeldByScroll, InteractionDisabled, kit);

/// Holds off `control`, the target of a gesture a scroll or swipe took:
/// its release must not activate it. Held already, it is left as it is;
/// and so is one whose hold the game took off while an area still claims
/// it ([`HoldTakenOff`]).
pub(crate) fn hold_control(mut control: EntityWorldMut) {
    if control.contains::<HoldTakenOff>() {
        return;
    }
    control.remove::<Pressed>();
    hold_keeping_press(control);
}

/// Holds off `control` as [`hold_control`] does, but keeps its press: for
/// the frame another button than the primary presses or lifts on it,
/// while the primary may be down on it (see [`refuse_other_buttons`]).
/// It holds a control whose hold the game took off too: no button but
/// the primary activates a control, whatever the game let go of.
fn hold_keeping_press(mut control: EntityWorldMut) {
    hold::hold_with(&mut control, HeldByScroll(()));
}

/// Holds off, for this frame, each control another button than a
/// pointer's primary is about to press or lift on, so it does nothing to
/// it: no kit control is activated, checked or pressed by a right or
/// middle button, at rest or under a gesture, as on a desktop. A game
/// that wants a right click reads it from picking.
///
/// Bevy's widgets take a press and a click of any button, and read only
/// whether the control is disabled or pressed as they do. So this runs
/// before picking sends the frame's pointer events, and the sweep (see
/// [`let_go_of_strays`]) lets go once they are sent. A press goes to what
/// the pointer hovers; a release, and the click with it, to what it
/// hovered the frame before. The hold keeps the control's press, which
/// is the primary's if anything's, so the primary's tap goes on. Holds
/// are per frame: a primary press or lift on the same control in that
/// very frame is refused with it, and so may be a key on it.
pub(crate) fn refuse_other_buttons(
    mut inputs: MessageReader<PointerInput>,
    (hovered, was_hovered): (Option<Res<HoverMap>>, Option<Res<PreviousHoverMap>>),
    down: FingersDown,
    mut commands: Commands,
) {
    for input in inputs.read() {
        let (PointerAction::Press(button) | PointerAction::Release(button)) = input.action else {
            continue;
        };
        if Finger::of(input.pointer_id, button).is_some() {
            continue;
        }
        let map = match input.action {
            PointerAction::Press(_) => hovered.as_deref().map(|map| &map.0),
            _ => was_hovered.as_deref().map(|map| &map.0),
        };
        let targets = map.and_then(|map| map.get(&input.pointer_id));
        for &target in targets.into_iter().flat_map(|hits| hits.keys()) {
            if let Some(control) = down.control_of(target) {
                commands.entity(control).queue_silenced(hold_keeping_press);
            }
        }
    }
}

/// A control a scroll or swipe claims whose [`HeldByScroll`] someone else
/// took off (the game: the kit lets go only of a control no area claims).
/// The game has its way until no area claims the control any more, every
/// finger it was claimed under lifted: no claim holds it again meanwhile,
/// a new finger's or another area's, so its release reaches it. Taken off
/// by [`let_go_of_strays`] then; never copied with the control.
#[derive(Component, Debug)]
#[component(clone_behavior = Ignore)]
pub(crate) struct HoldTakenOff;

/// Whether the scrolls and swipes on a control's path claim it.
#[derive(SystemParam)]
pub(crate) struct Claims<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    scrolls: Query<'w, 's, &'static ScrollDrag>,
    swipes: Query<'w, 's, &'static PageSwipe>,
}

impl Claims<'_, '_> {
    /// Whether an area on `control`'s path claims it.
    fn claimed(&self, control: Entity) -> bool {
        path(control, &self.parents).any(|area| {
            self.scrolls
                .get(area)
                .is_ok_and(|state| state.grip.claims(control))
                || self
                    .swipes
                    .get(area)
                    .is_ok_and(|swipe| swipe.claims(control))
        })
    }
}

/// A scroll's hold taken off a control an area still claims: the game's,
/// so it stays off for the drag (see [`HoldTakenOff`]). A control
/// despawned is gone, and needs nothing.
fn note_hold_taken_off(remove: On<Remove<HeldByScroll>>, claims: Claims, mut commands: Commands) {
    if claims.claimed(remove.entity) {
        commands.entity(remove.entity).try_insert(HoldTakenOff);
    }
}

/// Lets go of a held control.
pub(crate) fn release_control(mut control: EntityWorldMut) {
    hold::let_go::<HeldByScroll>(&mut control);
}

/// Tapped controls that may have missed their click: still pressed, by a
/// touch, and not held off by a scroll.
type PressedTaps<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static TouchPress,
        Has<Checkbox>,
        Has<RadioButton>,
        Has<Checked>,
    ),
    (
        With<TapToActivate>,
        With<Pressed>,
        Without<InteractionDisabled>,
        // Activated already, on its press.
        Without<ActivateOnPress>,
    ),
>;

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

/// Scrolls by the drag once it passes [`DRAG_SLOP`], and holds off the
/// control the drag started on. Inside an area that has the gesture, a
/// scroll that hasn't takes none: the drag goes on to that area.
fn drag_scroll(
    mut drag: On<PointerDrag>,
    mut scrolls: Query<(
        &mut ScrollDrag,
        &mut ScrollPosition,
        &mut Overscroll,
        &ComputedNode,
    )>,
    (down, swipes): (FingersDown, Query<&PageSwipe>),
    (ui_scale, time): (Res<UiScale>, Res<Time<Real>>),
    mut commands: Commands,
) {
    let around = taken_around(drag.entity, &down.parents, |area| {
        scrolls
            .get(area)
            .ok()
            .and_then(|(state, ..)| state.gesture())
            .or_else(|| swipes.get(area).ok().and_then(PageSwipe::gesture))
    });
    let Ok((mut state, mut position, mut overscroll, node)) = scrolls.get_mut(drag.entity) else {
        return;
    };
    if around && !state.scrolling {
        // The drag is the area's around, whose gesture this is.
        return;
    }
    let Some(finger) = Finger::of(drag.pointer.id, drag.button) else {
        // Another button than the primary drags nothing.
        return;
    };
    if !state.grip.follow(finger) {
        // Another finger's: the scroll follows one. Once the scroll has
        // the gesture, this finger is part of it, and the scrolls around
        // don't take it either.
        if state.scrolling {
            drag.propagate(false);
        }
        return;
    }
    if state.sideways {
        return;
    }
    let scale = ui_scale.0.max(f32::EPSILON);
    let delta = drag.delta / scale;
    state.track(time.elapsed_secs_f64(), -delta.y);
    if !state.scrolling {
        // Until the drag picks its way, a swipe around the scroll follows
        // it too, and both pick the same way at the same slop.
        state.travelled += delta;
        if state.travelled.length() < DRAG_SLOP {
            return;
        }
        if state.travelled.x.abs() > state.travelled.y.abs() {
            state.sideways = true;
            return;
        }
        state.scrolling = true;
        if let Some(control) = down.control_of(drag.original_event_target()) {
            claim(&mut state.grip, finger, control, &mut commands);
        }
        claim_all_inside(&mut state.grip, drag.entity, &down, &mut commands);
    }
    // An inner scroll takes the drag; outer ones don't move with it.
    drag.propagate(false);
    let max = scroll_range(node);
    position.y = overscroll.scroll(position.y, max, -delta.y, Edge::Top, Edge::Bottom);
}

/// Follows each scroll's fingers: a press catches a fling, or lands on a
/// scroll another finger drags; a lift ends the drag, or hands it over.
///
/// A press on a flinging scroll stops it, and the control under it is
/// held off, so lifting doesn't activate it; the scroll follows the
/// finger, unless it follows another already. A press on a scroll another
/// finger is scrolling holds the control under it off too (see
/// [`grip`](crate::grip)).
///
/// As the finger the drag follows lifts, or is cancelled, the drag is
/// handed to another finger down inside the scroll, if any (but one
/// another area has the gesture under), which carries it on from there,
/// measuring its own speed. Otherwise the drag ends, and flings on if it
/// was still moving as the finger lifted; a cancelled one doesn't fling.
/// Each finger off the scroll drops what it held; picking sends the click
/// before the release and the drag's end, so a held control has already
/// refused it.
pub(crate) fn follow_fingers(
    mut fingers: Fingers,
    mut scrolls: Query<(Entity, &mut ScrollDrag, &mut Overscroll)>,
    swipes: Query<(Entity, &PageSwipe)>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    for (finger, target) in fingers.presses() {
        // Held by the innermost scroll it concerns.
        let mut control = fingers.down.control_of(target);
        for area in path(target, &fingers.down.parents) {
            let Ok((_, mut state, _)) = scrolls.get_mut(area) else {
                continue;
            };
            let caught = state.flinging();
            if caught {
                state.fling = 0.0;
                state.grip.follow(finger);
            }
            let taken = state.scrolling;
            if (caught || taken)
                && let Some(control) = control.take()
            {
                claim(&mut state.grip, finger, control, &mut commands);
            }
        }
    }
    let now = time.elapsed_secs_f64();
    let lifts = fingers.lifts();
    let mut taken = Taken::new(
        scrolls
            .iter()
            .map(|(area, state, ..)| (area, state.gesture()))
            .chain(
                swipes
                    .iter()
                    .map(|(area, swipe, ..)| (area, swipe.gesture())),
            ),
    );
    for (area, mut state, mut overscroll) in &mut scrolls {
        // Only a scroll a lift concerns is written, so a resting one reads
        // as unchanged.
        for lift in fingers.off(&state.grip, &lifts) {
            let next = || fingers.down.next_inside(area, &taken, |_| false);
            lift_off((&mut state, &mut overscroll), lift, next, now);
            taken.set(area, state.gesture());
        }
    }
}

/// `lift`'s finger is off the scroll: see [`follow_fingers`].
fn lift_off(
    (state, overscroll): (&mut ScrollDrag, &mut Overscroll),
    lift: Lift,
    next: impl FnOnce() -> Option<Finger>,
    now: f64,
) {
    match state.grip.lift(lift.finger, next) {
        Off::Kept => {}
        Off::HandedOver => {
            state.track.clear();
            // Before the drag picks its way, the new finger's own drag
            // picks it (once it has, how far it went is no longer read).
            state.travelled = Vec2::ZERO;
        }
        Off::Ended => {
            // Pulled past an edge, the scroll lets the pull go rather than
            // fling.
            let pulled =
                overscroll.pulled(Edge::Top) > 0.0 || overscroll.pulled(Edge::Bottom) > 0.0;
            let fling = match lift.end {
                End::Lifted if state.scrolling && !pulled => state.fling_speed(now),
                End::Lifted => 0.0,
                // Nothing new; a fling under way goes on.
                End::Cancelled => state.fling,
            };
            overscroll.release();
            *state = ScrollDrag { fling, ..default() };
        }
    }
}

/// Lets go of what the drag areas claim no more ([`let_go_of_strays`]),
/// and marks a hold the game took off ([`HoldTakenOff`]): for the
/// scrolls' plugin and the headless widgets' alike, as either has areas
/// that claim controls. Added once, by whichever comes first.
struct ClaimsPlugin;

impl Plugin for ClaimsPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(note_hold_taken_off).add_systems(
            PreUpdate,
            // After every area has taken its holds and let them go this
            // frame, the forgotten drags' too: the scrolls' in
            // `follow_fingers`, the swipes' in `end_swipes`.
            let_go_of_strays
                .after(follow_fingers)
                .after(crate::headless::pager::end_swipes)
                .in_set(UiPhase::Input),
        );
    }
}

/// Adds [`ClaimsPlugin`] unless it is in already.
pub(crate) fn add_claims(app: &mut App) {
    if !app.is_plugin_added::<ClaimsPlugin>() {
        app.add_plugins(ClaimsPlugin);
    }
}

/// The controls a scroll's hold is on, or was taken off mid-drag: whether
/// each is held, whether it is marked [`HoldTakenOff`], and whether it is
/// pressed.
type HeldOrTakenOff<'w, 's> = Query<
    'w,
    's,
    (Entity, Has<HeldByScroll>, Has<HoldTakenOff>, Has<Pressed>),
    Or<(With<HeldByScroll>, With<HoldTakenOff>)>,
>;

/// Lets go of each control no scroll or swipe on its path holds off any
/// more: every area that held it has let it go. Areas hold controls
/// alone, and two can hold one (a list scrolling around a swipe, a finger
/// on a control in both); only this lets go, so a control is let go once
/// the last area holding it does. It also lets go of a control moved out
/// from under the area holding it, whose drag's end would never reach
/// that area, and of one held for the frame another button pressed or
/// lifted on it (see [`refuse_other_buttons`]). A control whose hold the
/// game took off is the kit's to hold again once no area claims it
/// ([`HoldTakenOff`]); one held meanwhile was held for another button,
/// and is let go of all the same.
///
/// A control let go with no finger down on it is not pressed: a hold
/// for another button keeps the control's press, and a primary lift it
/// refused in that frame never took it away.
pub(crate) fn let_go_of_strays(
    held: HeldOrTakenOff,
    claims: Claims,
    down: FingersDown,
    mut commands: Commands,
) {
    for (control, held, taken_off, pressed) in &held {
        let claimed = claims.claimed(control);
        if held && (!claimed || taken_off) {
            let free = pressed && down.down_inside(control).is_empty();
            let mut control = commands.entity(control);
            control.queue_silenced(release_control);
            if free {
                control.try_remove::<Pressed>();
            }
        }
        if taken_off && !claimed {
            commands.entity(control).try_remove::<HoldTakenOff>();
        }
    }
}

/// Lets go of each lost touch on a scroll (see [`touch_lost`]) as a
/// cancel, through the scroll's one lift path: a lost touch the drag
/// follows hands it to a finger still down inside the scroll, or ends it
/// with no fling (a fling under way goes on, for the new touch to catch);
/// another's drops what it held.
///
/// This runs with this frame's touches, before picking sends this
/// frame's drags: a lost touch's id may come back for a new gesture this
/// very frame (platforms reuse ids), whose drags must not carry the lost
/// one's on. Picking may never hear of the lost touch: a touch whose
/// cancel never came, its id reused, is still down as far as picking
/// knows, so it hands nothing to one.
pub(crate) fn forget_lost_drags(
    touches: Option<Res<Touches>>,
    mut scrolls: Query<(Entity, &mut ScrollDrag, &mut Overscroll)>,
    swipes: Query<(Entity, &PageSwipe)>,
    (down, time): (FingersDown, Res<Time<Real>>),
) {
    let Some(touches) = touches else {
        return;
    };
    let lost = |finger: Finger| touch_lost(finger.pointer, &touches);
    let mut taken = Taken::new(
        scrolls
            .iter()
            .map(|(area, state, ..)| (area, state.gesture()))
            .chain(
                swipes
                    .iter()
                    .map(|(area, swipe, ..)| (area, swipe.gesture())),
            ),
    );
    let now = time.elapsed_secs_f64();
    for (area, mut state, mut overscroll) in &mut scrolls {
        let gone: Vec<_> = state
            .grip
            .fingers()
            .into_iter()
            .filter(|&f| lost(f))
            .collect();
        for finger in gone {
            let next = || down.next_inside(area, &taken, lost);
            let lift = Lift {
                finger,
                end: End::Cancelled,
            };
            lift_off((&mut state, &mut overscroll), lift, next, now);
            taken.set(area, state.gesture());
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

/// The mouse wheel takes over from a fling.
fn wheel_stops_fling(scroll: On<PointerScroll>, mut scrolls: Query<&mut ScrollDrag>) {
    if let Ok(mut state) = scrolls.get_mut(scroll.entity) {
        state.fling = 0.0;
    }
}

/// Moves flinging scrolls on, slowing; one that runs into an end stops
/// there and lights that edge.
fn fling(
    time: Res<Time<Real>>,
    mut scrolls: Query<(
        &mut ScrollDrag,
        &mut ScrollPosition,
        &mut Overscroll,
        &ComputedNode,
    )>,
) {
    let seconds = time.delta_secs();
    for (mut state, mut position, mut overscroll, node) in &mut scrolls {
        if !state.flinging() {
            continue;
        }
        let (moved, speed) = fling_step(state.fling, seconds);
        let max = scroll_range(node);
        let wanted = position.y + moved;
        position.y = wanted.clamp(0.0, max);
        state.fling = speed;
        if wanted < 0.0 || wanted > max {
            if max > 0.0 {
                let edge = if wanted < 0.0 {
                    Edge::Top
                } else {
                    Edge::Bottom
                };
                overscroll.absorb(edge, speed);
            }
            state.fling = 0.0;
        }
    }
}

/// How far a fling at `speed` dp a second goes in `seconds`, and its
/// speed after: it slows exponentially, the same at any frame rate.
fn fling_step(speed: f32, seconds: f32) -> (f32, f32) {
    let decay = (-DECELERATION * seconds).exp();
    let moved = speed * (1.0 - decay) / DECELERATION;
    let after = speed * decay;
    (moved, if after.abs() < STOP { 0.0 } else { after })
}

/// Whether `node` is a drag area: a [`Scroll`], or a [`PageSwipe`] area.
fn is_drag_area(node: EntityRef) -> bool {
    node.contains::<Scroll>() || node.contains::<PageSwipe>()
}

/// Has every control at or under `root` that would activate on press tap
/// instead while it is inside a drag area, and let go of each that is not
/// ([`TapsInDragArea`]). Inside an area is under one by `ChildOf`, which
/// the drag that must start on it comes up through.
fn tap_in_drag_areas(world: &mut World, root: Entity) {
    if world.get_entity(root).is_err() {
        return;
    }
    let above = std::iter::successors(world.get::<ChildOf>(root), |c| world.get::<ChildOf>(c.0));
    let in_area = above
        .map(ChildOf::parent)
        .any(|e| is_drag_area(world.entity(e)));
    let mut stack = vec![(root, in_area)];
    let mut turned = Vec::new();
    while let Some((entity, in_area)) = stack.pop() {
        let node = world.entity(entity);
        let taps = node.contains::<TapsInDragArea>();
        if (taps || node.contains::<ActivateOnPress>()) && taps != in_area {
            turned.push((entity, in_area));
        }
        let below = in_area || is_drag_area(node);
        if let Some(children) = node.get::<Children>() {
            stack.extend(children.iter().map(|child| (child, below)));
        }
    }
    // Holding one may run a game's observers, which may despawn another.
    for (entity, in_area) in turned {
        if let Ok(node) = world.get_entity_mut(entity) {
            hold::holding::<TapsInDragArea>(in_area)(node);
        }
    }
}

/// Has a control given `ActivateOnPress` tap instead if it is inside a
/// drag area, at the next command flush. One held already is held by the
/// hold, which takes it off again.
fn tap_on_press_in_drag_area(
    insert: On<Insert<ActivateOnPress>>,
    held: Query<(), With<TapsInDragArea>>,
    mut commands: Commands,
) {
    let entity = insert.entity;
    if !held.contains(entity) {
        commands.queue(move |world: &mut World| tap_in_drag_areas(world, entity));
    }
}

/// Has the controls at or under a node whose place among the drag areas
/// may have changed tap while inside one, and activate on press once out
/// of every one, at the next command flush: a node given a parent or made
/// a root, or made a drag area or no longer one (`E` is an `Insert` or a
/// `Remove` of [`ChildOf`], [`Scroll`] or [`PageSwipe`]). Only while some control would
/// activate on press: otherwise there is nothing to walk.
fn tap_where_moved<E>(moved: On<E>, on_press: OnPress, mut commands: Commands)
where
    E: EventPattern<Event: EntityEvent>,
{
    if !on_press.is_empty() {
        let entity = moved.event().event_target();
        commands.queue(move |world: &mut World| tap_in_drag_areas(world, entity));
    }
}

/// Controls that would activate on press, held to a tap or not.
type OnPress<'w, 's> = Query<'w, 's, (), Or<(With<ActivateOnPress>, With<TapsInDragArea>)>>;

/// Activates tapped controls whose tap picking missed.
///
/// Picking sends `Release` (and so `Click`) to what the pointer hovered
/// the frame before. A tap that starts and ends within one frame has no
/// frame before, so the control never hears its click. A control that
/// should activate on a tap and is still pressed when its touch ends, and
/// not held by a scroll, missed it: activate it here. This runs before the
/// kit's release of quick taps clears the press (see `SkinPlugin`).
pub(crate) fn activate_missed_taps(
    mut touches: MessageReader<TouchInput>,
    pressed: PressedTaps,
    parents: Query<&ChildOf>,
    groups: Query<(), With<RadioGroup>>,
    mut commands: Commands,
) {
    for touch in touches.read() {
        if !matches!(touch.phase, TouchPhase::Ended) {
            continue;
        }
        for (entity, press, checkbox, radio, checked) in &pressed {
            if press.0 != touch.id {
                continue;
            }
            if radio {
                // As Bevy's radio button does on a click: it reports being
                // checked, and its group which one is.
                if checked {
                    continue;
                }
                commands.trigger(ValueChange {
                    source: entity,
                    value: true,
                    is_final: true,
                });
                if let Some(group) = parents.iter_ancestors(entity).find(|&e| groups.contains(e)) {
                    commands.trigger(ValueChange {
                        source: group,
                        value: entity,
                        is_final: true,
                    });
                }
            } else if checkbox {
                commands.trigger(ValueChange {
                    source: entity,
                    value: !checked,
                    is_final: true,
                });
            } else {
                commands.trigger(Activate { entity });
            }
        }
    }
}

pub(crate) struct ScrollPlugin;

impl Plugin for ScrollPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<Scroll>()
            .register_type::<ScrollDrag>()
            .register_type::<TapToActivate>()
            .add_message::<PointerPress>()
            .add_message::<PointerRelease>()
            .add_message::<PointerDragEnd>()
            .add_message::<TouchInput>()
            .add_message::<PointerInput>()
            // Picking's `InteractionPlugin` keeps it; a game without it
            // has no fingers down.
            .init_resource::<PointerState>()
            // With this frame's hover maps, before picking sends this
            // frame's pointer events from them.
            .add_systems(PreUpdate, refuse_other_buttons.in_set(UiPhase::Hovered))
            .add_observer(tap_on_press_in_drag_area)
            .add_observer(tap_where_moved::<Insert<ChildOf>>)
            .add_observer(tap_where_moved::<Remove<ChildOf>>)
            .add_observer(tap_where_moved::<Insert<Scroll>>)
            .add_observer(tap_where_moved::<Remove<Scroll>>)
            .add_observer(tap_where_moved::<Insert<PageSwipe>>)
            .add_observer(tap_where_moved::<Remove<PageSwipe>>)
            .add_systems(
                PreUpdate,
                (
                    // With this frame's touches, and before picking sends
                    // this frame's drags (from its `Hover` set), which
                    // record their pointer and must start from a forgotten
                    // state.
                    forget_lost_drags
                        .in_set(UiPhase::Ready)
                        .before(PickingSystems::ProcessInput),
                    follow_fingers.in_set(UiPhase::Input),
                ),
            )
            .add_systems(Update, fling.in_set(UiPhase::Behaviour));
        add_claims(app);
        hold::watch::<HeldByScroll>(app);
        hold::watch::<TapsInDragArea>(app);
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        input::InputPlugin, input_focus::InputFocusPlugin, scene::ScenePlugin, ui::UiScale,
    };

    use bevy::{
        picking::{
            cursor::EntityCursor,
            events::{PointerCancel, PointerClick},
            pointer::PointerId,
        },
        ui_widgets::Button,
        window::SystemCursorIcon,
    };

    use super::*;
    use crate::{HeadlessUiPlugin, interaction::interactive};

    /// A button as a kit makes one, without a look: it activates on a tap.
    fn plain_button(label: &'static str) -> impl Scene {
        bsn! {
            @interactive()
            Button
            TapToActivate
            Node { min_width: px(48), min_height: px(48) }
            Children [ Text(label) ]
        }
    }

    #[derive(Resource, Default)]
    struct Activated(usize);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            ScenePlugin,
            InputPlugin,
            InputFocusPlugin,
            // Bevy's own widgets, as an app has them: a button stops the
            // pointer events it handles from bubbling past it.
            bevy::ui_widgets::ButtonPlugin,
            bevy::ui_widgets::CheckboxPlugin,
            bevy::ui_widgets::RadioGroupPlugin,
            // Picking's sets, in its order; the tests send its events.
            bevy::picking::PickingPlugin,
            HeadlessUiPlugin,
        ))
        .init_resource::<UiScale>()
        .init_resource::<Activated>()
        .init_asset::<Font>()
        .add_message::<TouchInput>()
        // Picking's, which the tests send as picking would.
        .add_message::<PointerCancel>()
        .add_observer(|_: On<Activate>, mut activated: ResMut<Activated>| activated.0 += 1);
        app
    }

    fn button(app: &mut App) -> Entity {
        app.world_mut().commands().spawn_scene(bsn! {
            @Scroll
            Children [ @plain_button("OK") ]
        });
        app.update();
        app.update();
        app.world_mut()
            .query_filtered::<Entity, With<Button>>()
            .single(app.world())
            .unwrap()
    }

    /// Has the scroll around `control` hold it off, as a drag on it that
    /// became a scroll does.
    fn hold_in_scroll(app: &mut App, control: Entity) {
        let scroll = app
            .world_mut()
            .query_filtered::<Entity, With<Scroll>>()
            .single(app.world())
            .unwrap();
        // Touch 1, down on the control, as the drag's finger is.
        let finger = Finger::of(PointerId::Touch(1), PointerButton::Primary).unwrap();
        pressing(app, finger.pointer, control);
        let mut state = app.world_mut().get_mut::<ScrollDrag>(scroll).unwrap();
        state.grip.follow(finger);
        state.grip.claim(finger, control);
        hold_control(app.world_mut().entity_mut(control));
    }

    /// Has the scroll around `control` let go of it, as a drag's end does.
    fn let_go_in_scroll(app: &mut App, control: Entity) {
        let scroll = app
            .world_mut()
            .query_filtered::<Entity, With<Scroll>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .resource_mut::<PointerState>()
            .get_mut(PointerId::Touch(1), PointerButton::Primary)
            .pressing
            .clear();
        app.world_mut().get_mut::<ScrollDrag>(scroll).unwrap().grip = Grip::Free;
        release_control(app.world_mut().entity_mut(control));
    }

    fn end_touch(app: &mut App, id: u64) {
        app.world_mut().write_message(TouchInput {
            phase: TouchPhase::Ended,
            position: Vec2::ZERO,
            window: Entity::PLACEHOLDER,
            force: None,
            id,
        });
        app.update();
    }

    /// A button outside any scroll.
    fn free_button(app: &mut App, on_press: bool) -> Entity {
        if on_press {
            app.world_mut().commands().spawn_scene(bsn! {
                @plain_button("GO")
                ActivateOnPress
            });
        } else {
            app.world_mut()
                .commands()
                .spawn_scene(bsn! { @plain_button("GO") });
        }
        app.update();
        app.update();
        app.world_mut()
            .query_filtered::<Entity, With<Button>>()
            .single(app.world())
            .unwrap()
    }

    fn click(app: &mut App, on: Entity) {
        pick(
            app,
            PointerClick {
                entity: on,
                pointer: touch(),
                button: bevy::picking::pointer::PointerButton::Primary,
                hit: hit(),
                duration: std::time::Duration::from_millis(80),
                count: 1,
            },
        );
    }

    fn release(app: &mut App, on: Entity) {
        pick(
            app,
            PointerRelease {
                entity: on,
                pointer: touch(),
                button: bevy::picking::pointer::PointerButton::Primary,
                hit: hit(),
            },
        );
    }

    fn activated(app: &App) -> usize {
        app.world().resource::<Activated>().0
    }

    /// A button activates when the finger lifts on it, not when it lands.
    #[test]
    fn a_button_activates_when_the_finger_lifts_on_it() {
        let mut app = app();
        let button = free_button(&mut app, false);
        press(&mut app, button);
        assert!(app.world().entity(button).contains::<Pressed>());
        assert_eq!(activated(&app), 0, "not as the finger lands");
        click(&mut app, button);
        release(&mut app, button);
        end_touch(&mut app, 1);
        assert_eq!(activated(&app), 1, "once, as it lifts");
    }

    /// Sliding off a button before lifting cancels the tap.
    #[test]
    fn sliding_off_a_button_cancels_its_tap() {
        let mut app = app();
        let button = free_button(&mut app, false);
        let elsewhere = app.world_mut().spawn(Node::default()).id();
        press(&mut app, button);
        // Lifted elsewhere: picking clicks nothing, and ends the drag that
        // started on the button.
        release(&mut app, elsewhere);
        pick(
            &mut app,
            PointerDragEnd {
                entity: button,
                pointer: touch(),
                button: bevy::picking::pointer::PointerButton::Primary,
                distance: Vec2::new(0.0, 120.0),
            },
        );
        end_touch(&mut app, 1);
        assert_eq!(activated(&app), 0);
        assert!(!app.world().entity(button).contains::<Pressed>());
    }

    /// A control given `ActivateOnPress` activates as the finger lands,
    /// and only then.
    #[test]
    fn a_control_on_press_activates_as_the_finger_lands_once() {
        let mut app = app();
        let button = free_button(&mut app, true);
        press(&mut app, button);
        assert_eq!(activated(&app), 1, "as the finger lands");
        release(&mut app, button);
        end_touch(&mut app, 1);
        assert_eq!(activated(&app), 1, "not again as it lifts");
    }

    #[test]
    fn controls_in_a_scroll_activate_on_a_tap() {
        let mut app = app();
        let button = button(&mut app);
        assert!(app.world().entity(button).contains::<TapToActivate>());
        // Even one given `ActivateOnPress`: a drag must start on it.
        app.world_mut().entity_mut(button).insert(ActivateOnPress);
        app.update();
        assert!(!app.world().entity(button).contains::<ActivateOnPress>());
    }

    /// An empty scroll, and a game's own control beside it that activates
    /// on press, with no tap of its own.
    fn scroll_and_control_on_press(app: &mut App) -> (Entity, Entity) {
        app.world_mut().commands().spawn_scene(bsn! { @Scroll });
        app.update();
        let scroll = app
            .world_mut()
            .query_filtered::<Entity, With<Scroll>>()
            .single(app.world())
            .unwrap();
        let node = Node {
            min_width: px(48),
            min_height: px(48),
            ..default()
        };
        let control = app.world_mut().spawn((node, Button, ActivateOnPress)).id();
        app.update();
        (scroll, control)
    }

    /// Whether `control` activates on press, and on a tap.
    fn activates_on(app: &App, control: Entity) -> (bool, bool) {
        let control = app.world().entity(control);
        (
            control.contains::<ActivateOnPress>(),
            control.contains::<TapToActivate>(),
        )
    }

    /// A control that activates on press, moved into a scroll, activates
    /// on a tap there, so that a drag can start on it; moved out again, it
    /// activates on press as before, with no tap of its own; and a kit's
    /// control moved out beside it keeps the tap it had.
    ///
    /// Wrong answers: controls made to tap only as they are given
    /// `ActivateOnPress` (ruled out by the one moved in: on a tap there),
    /// and a scroll's tap left on a control after it (ruled out by the
    /// press back, the tap gone, and the press that activates it at once
    /// out of the scroll and not in it).
    #[test]
    fn a_control_on_press_has_it_back_once_out_of_its_scroll() {
        let mut app = app();
        let (scroll, control) = scroll_and_control_on_press(&mut app);
        app.world_mut().commands().spawn_scene(bsn! {
            @Scroll
            Children [ @plain_button("OK") ]
        });
        ui_testkit::frames(&mut app, 2);
        let kits = app
            .world_mut()
            .query_filtered::<Entity, (With<Button>, With<TapToActivate>)>()
            .single(app.world())
            .unwrap();
        app.world_mut().entity_mut(control).insert(ChildOf(scroll));
        app.update();
        assert_eq!(activates_on(&app, control), (false, true), "in the scroll");
        press(&mut app, control);
        assert_eq!(activated(&app), 0, "not as the finger lands");
        release(&mut app, control);
        end_touch(&mut app, 1);
        app.world_mut().entity_mut(control).remove::<ChildOf>();
        app.world_mut().entity_mut(kits).remove::<ChildOf>();
        app.update();
        assert_eq!(activates_on(&app, control), (true, false), "out of it");
        assert_eq!(activates_on(&app, kits), (false, true), "the kit's");
        let before = activated(&app);
        press(&mut app, control);
        assert_eq!(activated(&app), before + 1, "as the finger lands");
    }

    /// An empty swipe area, with pages to turn, and a game's own control
    /// beside it that activates on press, with no tap of its own.
    fn swipe_area_and_control_on_press(app: &mut App) -> (Entity, Entity) {
        use crate::headless::{PageSwipe, Pager};
        let area = app
            .world_mut()
            .spawn((
                Node::default(),
                PageSwipe::default(),
                Pager { page: 0, pages: 3 },
            ))
            .id();
        let control = app
            .world_mut()
            .spawn((Node::default(), Button, ActivateOnPress))
            .id();
        app.update();
        (area, control)
    }

    /// A control that activates on press, moved into a swipe area (no
    /// scroll around it), activates on a tap there, as in a scroll, so a
    /// swipe can start on it; moved out again, it activates on press as
    /// before, with no tap of its own. The same a page further down, on a
    /// carousel's page, and moved out from there.
    ///
    /// Wrong answers: only a scroll holds its controls to a tap, so the
    /// control moved in fires as the finger lands (ruled out by the tap in
    /// the area); and the swipe areas' conversion made once, as the
    /// control is given `ActivateOnPress`, and one way (ruled out by the
    /// one moved in, given it before, and by the press back once out).
    #[test]
    fn a_control_on_press_taps_only_while_in_a_swipe_area() {
        let mut app = app();
        let (area, control) = swipe_area_and_control_on_press(&mut app);
        app.world_mut().entity_mut(control).insert(ChildOf(area));
        app.update();
        assert_eq!(activates_on(&app, control), (false, true), "in the area");
        app.world_mut().entity_mut(control).remove::<ChildOf>();
        app.update();
        assert_eq!(activates_on(&app, control), (true, false), "out of it");
        let page = app.world_mut().spawn((Node::default(), ChildOf(area))).id();
        app.world_mut().entity_mut(control).insert(ChildOf(page));
        app.update();
        assert_eq!(activates_on(&app, control), (false, true), "on a page");
        app.world_mut().entity_mut(control).remove::<ChildOf>();
        app.update();
        assert_eq!(activates_on(&app, control), (true, false), "off the page");
        let before = activated(&app);
        press(&mut app, control);
        assert_eq!(activated(&app), before + 1, "as the finger lands");
    }

    /// A node made a swipe area around a control that activates on press
    /// holds it to a tap; no longer one, it lets go, and the control
    /// activates on press again. A scroll around both still holds it.
    ///
    /// Wrong answers: only a `Scroll` put on or taken off decides anew
    /// (ruled out by the tap as the area comes, and the press as it goes);
    /// and a swipe area's going letting go of a control a scroll still
    /// holds to a tap (ruled out by the tap kept under the scroll).
    #[test]
    fn a_swipe_area_coming_and_going_holds_and_lets_go() {
        use crate::headless::PageSwipe;
        let mut app = app();
        let (_, control) = swipe_area_and_control_on_press(&mut app);
        let row = app.world_mut().spawn(Node::default()).id();
        app.world_mut().entity_mut(control).insert(ChildOf(row));
        app.update();
        assert_eq!(activates_on(&app, control), (true, false), "nothing around");
        app.world_mut().entity_mut(row).insert(PageSwipe::default());
        app.update();
        assert_eq!(activates_on(&app, control), (false, true), "an area now");
        app.world_mut().entity_mut(row).remove::<PageSwipe>();
        app.update();
        assert_eq!(activates_on(&app, control), (true, false), "no longer");
        let (scroll, _) = scroll_and_control_on_press(&mut app);
        app.world_mut()
            .entity_mut(row)
            .insert((PageSwipe::default(), ChildOf(scroll)));
        app.update();
        app.world_mut().entity_mut(row).remove::<PageSwipe>();
        app.update();
        assert_eq!(activates_on(&app, control), (false, true), "the scroll's");
    }

    /// What the game writes to a control's press and tap while a scroll
    /// holds it to a tap is the control's once the scroll lets go, as the
    /// scroll is taken off what it is in; made a scroll again, that holds
    /// it to a tap again.
    ///
    /// Wrong answers: a control given back what it had as the scroll took
    /// it (ruled out by the tap the game gave it meanwhile, kept after),
    /// a press put on meanwhile left on (ruled out by the tap held), and a
    /// scroll that lets go, or holds, only as the control moves (ruled out
    /// by the press back as the scroll goes, and the tap as it comes).
    #[test]
    fn a_games_writes_to_a_control_in_a_scroll_are_its_own_after() {
        let mut app = app();
        let (scroll, control) = scroll_and_control_on_press(&mut app);
        let inner = app
            .world_mut()
            .spawn((Node::default(), ChildOf(scroll)))
            .id();
        app.world_mut().entity_mut(control).insert(ChildOf(inner));
        app.update();
        let world = app.world_mut();
        world.entity_mut(control).remove::<ActivateOnPress>();
        world
            .entity_mut(control)
            .insert((ActivateOnPress, TapToActivate));
        world.flush();
        assert_eq!(activates_on(&app, control), (false, true), "held");
        app.update();
        app.world_mut().entity_mut(scroll).remove::<Scroll>();
        app.update();
        assert_eq!(activates_on(&app, control), (true, true), "let go");
        app.world_mut().entity_mut(scroll).insert(Scroll);
        app.update();
        assert_eq!(activates_on(&app, control), (false, true), "a scroll again");
        assert_eq!(activates_on(&app, inner), (false, false), "no control");
        assert!(!app.world().entity(inner).contains::<TapsInDragArea>());
    }

    /// A control a game despawns as another is held to a tap, in the same
    /// move into a scroll, is passed by: the walk holds the rest.
    ///
    /// Wrong answer: a walk that holds every control it collected, gone
    /// or not, which panics on the one despawned. Ruled out by: the move
    /// made, and the control left held.
    #[test]
    fn a_control_despawned_as_its_row_comes_into_a_scroll_is_passed_by() {
        let mut app = app();
        let (scroll, _) = scroll_and_control_on_press(&mut app);
        let world = app.world_mut();
        let row = world.spawn(Node::default()).id();
        let first = world.spawn((Button, ActivateOnPress, ChildOf(row))).id();
        let second = world.spawn((Button, ActivateOnPress, ChildOf(row))).id();
        world.add_observer(
            move |remove: On<Remove<ActivateOnPress>>,
                  mut commands: Commands,
                  mut once: Local<bool>| {
                if !std::mem::replace(&mut *once, true) {
                    let other = if remove.entity == first {
                        second
                    } else {
                        first
                    };
                    commands.entity(other).try_despawn();
                }
            },
        );
        app.update();
        app.world_mut().entity_mut(row).insert(ChildOf(scroll));
        app.update();
        let left: Vec<_> = [first, second]
            .into_iter()
            .filter(|&e| app.world().get_entity(e).is_ok())
            .collect();
        assert_eq!(left.len(), 1, "one despawned");
        assert_eq!(activates_on(&app, left[0]), (false, true), "held");
    }

    /// A tap too quick for picking to click still activates its control,
    /// once; one a scroll held off doesn't.
    #[test]
    fn a_missed_tap_activates_and_a_held_one_does_not() {
        let mut app = app();
        let button = button(&mut app);
        app.world_mut()
            .entity_mut(button)
            .insert((Pressed, TouchPress(7)));
        end_touch(&mut app, 3);
        assert_eq!(app.world().resource::<Activated>().0, 0, "another touch");
        end_touch(&mut app, 7);
        assert_eq!(app.world().resource::<Activated>().0, 1);
        assert!(!app.world().entity(button).contains::<Pressed>());
        end_touch(&mut app, 7);
        assert_eq!(app.world().resource::<Activated>().0, 1, "released");

        hold_in_scroll(&mut app, button);
        app.world_mut()
            .entity_mut(button)
            .insert((Pressed, TouchPress(8)));
        end_touch(&mut app, 8);
        assert_eq!(app.world().resource::<Activated>().0, 1, "held");
    }

    /// A missed tap on a checkbox in a scroll toggles it.
    #[test]
    fn a_missed_tap_toggles_a_checkbox() {
        #[derive(Resource, Default)]
        struct Changed(Vec<bool>);

        let mut app = app();
        app.init_resource::<Changed>().add_observer(
            |change: On<ValueChange<bool>>, mut changed: ResMut<Changed>| {
                changed.0.push(change.value);
            },
        );
        app.world_mut().commands().spawn_scene(bsn! {
            @Scroll
            Children [ @interactive() Checkbox TapToActivate ]
        });
        app.update();
        app.update();
        let checkbox = app
            .world_mut()
            .query_filtered::<Entity, With<Checkbox>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .entity_mut(checkbox)
            .insert((Pressed, TouchPress(4)));
        end_touch(&mut app, 4);
        app.world_mut()
            .entity_mut(checkbox)
            .insert((Pressed, TouchPress(4), Checked));
        end_touch(&mut app, 4);
        assert_eq!(app.world().resource::<Changed>().0, [true, false]);
    }

    /// A missed tap on a radio button in a scroll checks it, and tells its
    /// group which one is checked.
    #[test]
    fn a_missed_tap_chooses_an_option() {
        #[derive(Resource, Default)]
        struct Chosen(Vec<Entity>);

        let mut app = app();
        app.init_resource::<Chosen>().add_observer(
            |change: On<ValueChange<Entity>>, mut chosen: ResMut<Chosen>| {
                chosen.0.push(change.value);
            },
        );
        app.world_mut().commands().spawn_scene(bsn! {
            @Scroll
            Children [
                RadioGroup
                Children [
                    @interactive() RadioButton TapToActivate Checked
                    --
                    @interactive() RadioButton TapToActivate
                ]
            ]
        });
        app.update();
        app.update();
        let world = app.world_mut();
        let second = world
            .query_filtered::<Entity, (With<RadioButton>, Without<Checked>)>()
            .single(world)
            .unwrap();
        world.entity_mut(second).insert((Pressed, TouchPress(5)));
        end_touch(&mut app, 5);
        assert_eq!(app.world().resource::<Chosen>().0, [second]);
    }

    fn pointer(id: PointerId) -> bevy::picking::events::Pointer {
        use bevy::{camera::NormalizedRenderTarget, picking::pointer::Location};
        let location = Location {
            target: NormalizedRenderTarget::None {
                width: 400,
                height: 800,
            },
            position: Vec2::ZERO,
        };
        bevy::picking::events::Pointer::new(id, location)
    }

    /// The finger the tests drag with: touch 1.
    fn touch() -> bevy::picking::events::Pointer {
        pointer(PointerId::Touch(1))
    }

    fn mouse() -> bevy::picking::events::Pointer {
        pointer(PointerId::Mouse)
    }

    fn drag_with(app: &mut App, pointer: bevy::picking::events::Pointer, on: Entity, delta: Vec2) {
        pressing(app, pointer.id, on);
        app.world_mut().trigger(PointerDrag {
            entity: on,
            pointer,
            button: bevy::picking::pointer::PointerButton::Primary,
            distance: Vec2::ZERO,
            delta,
        });
        app.update();
    }

    /// Picking has `pointer`'s primary button down, as it has for any
    /// drag: on `on`, unless it is down on something already.
    fn pressing(app: &mut App, pointer: PointerId, on: Entity) {
        let location = self::pointer(pointer).location().clone();
        let mut state = app
            .world_mut()
            .resource_mut::<bevy::picking::events::PointerState>();
        let buttons = state.get_mut(pointer, bevy::picking::pointer::PointerButton::Primary);
        if buttons.pressing.is_empty() {
            buttons
                .pressing
                .insert(on, (location, bevy::platform::time::Instant::now(), hit()));
        }
    }

    fn drag_by(app: &mut App, on: Entity, delta: Vec2) {
        drag_with(app, touch(), on, delta);
    }

    fn drag(app: &mut App, on: Entity, dy: f32) {
        drag_by(app, on, Vec2::new(0.0, dy));
    }

    /// What picking's `PointerState` makes of a pointer event it sends:
    /// a press puts the finger down on what it pressed, and a release, a
    /// drag's end or a cancel lifts it, as `pointer_events` does in the
    /// frame it sends them.
    trait Picked {
        fn picked(&self, state: &mut bevy::picking::events::PointerState);
    }

    impl Picked for PointerPress {
        fn picked(&self, state: &mut bevy::picking::events::PointerState) {
            let location = self.pointer.location().clone();
            state
                .get_mut(self.pointer.id, self.button)
                .pressing
                .entry(self.entity)
                .or_insert((location, bevy::platform::time::Instant::now(), hit()));
        }
    }

    impl Picked for PointerRelease {
        fn picked(&self, state: &mut bevy::picking::events::PointerState) {
            state.get_mut(self.pointer.id, self.button).clear();
        }
    }

    impl Picked for PointerDragEnd {
        fn picked(&self, state: &mut bevy::picking::events::PointerState) {
            state.get_mut(self.pointer.id, self.button).clear();
        }
    }

    impl Picked for PointerCancel {
        fn picked(&self, state: &mut bevy::picking::events::PointerState) {
            state.clear(self.pointer.id);
        }
    }

    impl Picked for PointerClick {
        fn picked(&self, _: &mut bevy::picking::events::PointerState) {}
    }

    /// Sends a pointer event as picking does: triggered, to bubble up from
    /// its target, and written as a message, with picking's state of the
    /// pointer as it leaves it.
    fn pick<E>(app: &mut App, event: E)
    where
        E: Message + Clone + Picked + for<'a> bevy::ecs::event::Event<Trigger<'a>: Default>,
    {
        event.picked(&mut app.world_mut().resource_mut());
        app.world_mut().trigger(event.clone());
        app.world_mut().write_message(event);
        app.update();
    }

    fn end_drag_on(app: &mut App, on: Entity) {
        end_drag_with(app, touch(), on);
    }

    fn end_drag_with(app: &mut App, pointer: bevy::picking::events::Pointer, on: Entity) {
        pick(
            app,
            PointerDragEnd {
                entity: on,
                pointer,
                button: bevy::picking::pointer::PointerButton::Primary,
                distance: Vec2::ZERO,
            },
        );
    }

    /// A paged list in a scroll: its `PageSwipe` area holds a pager at
    /// page 1 of 3 and a button, inside a scroll 200 dp taller than it is.
    fn paged(app: &mut App) -> (Entity, Entity, Entity) {
        use crate::headless::{PageSwipe, Pager};
        app.world_mut().commands().spawn_scene(bsn! {
            @Scroll
            Children [
                PageSwipe
                Node
                Children [
                    Pager { page: 1, pages: 3 }
                    --
                    @plain_button("ROW")
                ]
            ]
        });
        app.update();
        let world = app.world_mut();
        let scroll = world
            .query_filtered::<Entity, With<Scroll>>()
            .single(world)
            .unwrap();
        let pager = world
            .query_filtered::<Entity, With<Pager>>()
            .single(world)
            .unwrap();
        let button = world
            .query_filtered::<Entity, With<Button>>()
            .single(world)
            .unwrap();
        let mut node = world.get_mut::<ComputedNode>(scroll).unwrap();
        node.size = Vec2::new(200.0, 200.0);
        node.content_size = Vec2::new(200.0, 400.0);
        node.inverse_scale_factor = 1.0;
        (scroll, pager, button)
    }

    /// A sideways drag on a scroll is left to a swipe around it: the page
    /// turns and the scroll stays put. Up or down, the scroll takes it.
    #[test]
    fn a_scroll_leaves_sideways_drags_to_a_swipe_around_it() {
        use crate::headless::{PageSwipe, Pager};

        let mut app = app();
        app.world_mut().commands().spawn_scene(bsn! {
            PageSwipe
            Pager { pages: 2 }
            Node
            Children [
                @Scroll
                Children [ @plain_button("ROW") ]
            ]
        });
        app.update();
        let world = app.world_mut();
        let scroll = world
            .query_filtered::<Entity, With<Scroll>>()
            .single(world)
            .unwrap();
        let pager = world
            .query_filtered::<Entity, With<Pager>>()
            .single(world)
            .unwrap();
        let button = world
            .query_filtered::<Entity, With<Button>>()
            .single(world)
            .unwrap();
        let mut node = world.get_mut::<ComputedNode>(scroll).unwrap();
        node.size = Vec2::new(200.0, 200.0);
        node.content_size = Vec2::new(200.0, 400.0);
        node.inverse_scale_factor = 1.0;

        drag_by(&mut app, button, Vec2::new(-5.0, -2.0));
        drag_by(&mut app, button, Vec2::new(-30.0, -4.0));
        drag_by(&mut app, button, Vec2::new(-30.0, -4.0));
        assert_eq!(scrolled(&app, scroll), 0.0, "the scroll stays put");
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 1, "the swipe turns the page");

        drag_by(&mut app, button, Vec2::new(2.0, -9.0));
        drag_by(&mut app, button, Vec2::new(60.0, -20.0));
        assert!(scrolled(&app, scroll) > 0.0, "up: the scroll's");
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 1, "and no page turns");
    }

    /// A swipe area in another (a paged table on a paged screen) keeps the
    /// swipes on it while it has pages, past its last page too; with
    /// nothing to turn, the area around it takes them.
    #[test]
    fn an_inner_area_with_nothing_to_turn_leaves_swipes_to_the_outer() {
        use crate::headless::{PageSwipe, Pager};

        #[derive(Component, Clone, Default)]
        struct Outer;
        #[derive(Component, Clone, Default)]
        struct Single;

        let mut app = app();
        app.world_mut().commands().spawn_scene(bsn! {
            Outer
            PageSwipe
            Pager { page: 1, pages: 3 }
            Node
            Children [
                PageSwipe
                Node
                Children [
                    Pager { pages: 2 }
                    --
                    @plain_button("PAGED")
                ]
                --
                Single
                PageSwipe
                Node
                Children [ @plain_button("SINGLE") ]
            ]
        });
        app.update();
        let world = app.world_mut();
        let outer = world
            .query_filtered::<Entity, With<Outer>>()
            .single(world)
            .unwrap();
        let inner = world
            .query_filtered::<Entity, (With<Pager>, Without<Outer>)>()
            .single(world)
            .unwrap();
        let single = world
            .query_filtered::<Entity, With<Single>>()
            .single(world)
            .unwrap();
        let mut buttons = world.query_filtered::<(Entity, &ChildOf), With<Button>>();
        let on_single = buttons
            .iter(world)
            .find(|(_, parent)| parent.parent() == single)
            .unwrap()
            .0;
        let on_paged = buttons
            .iter(world)
            .find(|(_, parent)| parent.parent() != single)
            .unwrap()
            .0;
        let swipe = |app: &mut App, on: Entity, dx: f32| {
            drag_by(app, on, Vec2::new(dx / 2.0, 0.0));
            drag_by(app, on, Vec2::new(dx / 2.0, 0.0));
            end_drag_on(app, on);
        };

        swipe(&mut app, on_paged, -60.0);
        assert_eq!(
            (page(&app, inner), page(&app, outer)),
            (1, 1),
            "the inner turns"
        );
        swipe(&mut app, on_paged, -60.0);
        assert_eq!(
            (page(&app, inner), page(&app, outer)),
            (1, 1),
            "past its last page: still the inner's"
        );
        swipe(&mut app, on_paged, 60.0);
        assert_eq!(
            (page(&app, inner), page(&app, outer)),
            (0, 1),
            "back: the inner"
        );
        swipe(&mut app, on_single, 60.0);
        assert_eq!(page(&app, outer), 0, "nothing to turn: the outer");
    }

    /// A swipe on an area with a threshold turns once it has gone that
    /// far, or once flicked however short; a short, slow one turns
    /// nothing, and neither does one held still before it is let go of.
    #[test]
    fn a_swipe_turns_far_enough_or_flicked() {
        use crate::headless::{PageSwipe, Pager, SwipeThreshold};
        use bevy::time::TimeUpdateStrategy;
        use std::time::Duration;

        let mut app = app();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            1.0 / 60.0,
        )));
        app.world_mut().commands().spawn_scene(bsn! {
            PageSwipe
            SwipeThreshold(200.0)
            Pager { pages: 3 }
            Node
            Children [ @plain_button("ROW") ]
        });
        app.update();
        let world = app.world_mut();
        let pager = world
            .query_filtered::<Entity, With<Pager>>()
            .single(world)
            .unwrap();
        let button = world
            .query_filtered::<Entity, With<Button>>()
            .single(world)
            .unwrap();
        // `dx` dp a frame, `frames` times, then held still `held` frames.
        let swipe = |app: &mut App, dx: f32, frames: usize, held: usize| {
            for _ in 0..frames {
                drag_by(app, button, Vec2::new(dx, 0.0));
            }
            for _ in 0..held {
                app.update();
            }
            end_drag_on(app, button);
            page(app, pager)
        };
        // 2 dp a frame is 120 dp/s: slow.
        assert_eq!(swipe(&mut app, -2.0, 30, 0), 0, "60 dp: short of 200");
        assert_eq!(swipe(&mut app, -2.0, 110, 0), 1, "220 dp: far enough");
        // 10 dp a frame is 600 dp/s: a flick.
        assert_eq!(swipe(&mut app, -10.0, 3, 0), 2, "30 dp, flicked");
        assert_eq!(swipe(&mut app, 10.0, 3, 30), 2, "flicked, but held");
        assert_eq!(swipe(&mut app, 10.0, 3, 0), 1, "flicked back");
    }

    fn page(app: &App, pager: Entity) -> usize {
        app.world()
            .get::<crate::headless::Pager>(pager)
            .unwrap()
            .page
    }

    /// A sideways swipe turns the page, without scrolling or pressing the
    /// button it started on; up or down, the drag scrolls and turns
    /// nothing.
    #[test]
    fn a_sideways_swipe_turns_the_page_and_does_not_scroll() {
        let mut app = app();
        let (scroll, pager, button) = paged(&mut app);
        app.world_mut().entity_mut(button).insert(Pressed);

        drag_by(&mut app, button, Vec2::new(-30.0, 4.0));
        drag_by(&mut app, button, Vec2::new(-30.0, -6.0));
        assert_eq!(scrolled(&app, scroll), 0.0, "the scroll stays put");
        let held = app.world().entity(button);
        assert!(held.contains::<HeldByScroll>() && !held.contains::<Pressed>());
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 2, "to the left: the next page");
        assert!(!app.world().entity(button).contains::<HeldByScroll>());
        assert_eq!(app.world().resource::<Activated>().0, 0);

        drag_by(&mut app, button, Vec2::new(-60.0, 0.0));
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 2, "no page past the last");

        drag_by(&mut app, button, Vec2::new(30.0, 0.0));
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 2, "too short to turn");

        drag_by(&mut app, button, Vec2::new(60.0, 0.0));
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 1, "to the right: the previous page");

        drag_by(&mut app, button, Vec2::new(4.0, -30.0));
        drag_by(&mut app, button, Vec2::new(60.0, -10.0));
        assert!(scrolled(&app, scroll) > 0.0, "up or down: the scroll's");
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 1, "and it turns nothing");
    }

    /// A drag never unlocks a locked control: held, it looks locked, and
    /// stays locked after.
    ///
    /// Wrong answers: a hold that puts back no lock (ruled out by the lock
    /// after), and a look that hides every lock under a hold (ruled out by
    /// the disabled look during it).
    #[test]
    fn a_drag_leaves_a_locked_control_locked() {
        use crate::interaction::VisualState;

        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        app.world_mut()
            .entity_mut(button)
            .insert((InteractionDisabled, VisualState::default()));

        drag(&mut app, button, -30.0);
        assert!(scrolled(&app, scroll) > 0.0, "it still scrolls");
        assert!(app.world().entity(button).contains::<HeldByScroll>());
        let state = app.world().get::<VisualState>(button);
        assert_eq!(state, Some(&VisualState::Disabled));
        end_drag_on(&mut app, button);
        assert!(app.world().entity(button).contains::<InteractionDisabled>());
    }

    /// A control locked while held stays locked when the hold lets go; one
    /// locked and unlocked again is enabled, and held off until then.
    #[test]
    fn a_lock_during_a_hold_outlasts_it() {
        let mut app = app();
        let (_, button) = scroll(&mut app);

        drag(&mut app, button, -30.0);
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        end_drag_on(&mut app, button);
        let locked = app.world().entity(button);
        assert!(locked.contains::<InteractionDisabled>() && !locked.contains::<HeldByScroll>());

        app.world_mut()
            .entity_mut(button)
            .remove::<InteractionDisabled>();
        drag(&mut app, button, -30.0);
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        app.world_mut()
            .entity_mut(button)
            .remove::<InteractionDisabled>();
        app.update();
        assert!(
            app.world().entity(button).contains::<InteractionDisabled>(),
            "still held off"
        );
        end_drag_on(&mut app, button);
        let released = app.world().entity(button);
        assert!(
            !released.contains::<InteractionDisabled>() && !released.contains::<HeldByScroll>()
        );
    }

    /// A scroll whose content is 200 dp taller than it is.
    fn scroll(app: &mut App) -> (Entity, Entity) {
        let button = button(app);
        let scroll = app
            .world_mut()
            .query_filtered::<Entity, With<Scroll>>()
            .single(app.world())
            .unwrap();
        let mut node = app.world_mut().get_mut::<ComputedNode>(scroll).unwrap();
        // In physical pixels, at a scale factor of 2.
        node.size = Vec2::new(200.0, 200.0);
        node.content_size = Vec2::new(200.0, 600.0);
        node.inverse_scale_factor = 0.5;
        (scroll, button)
    }

    fn scrolled(app: &App, scroll: Entity) -> f32 {
        app.world().get::<ScrollPosition>(scroll).unwrap().y
    }

    fn start_touch(app: &mut App, id: u64) {
        app.world_mut().write_message(TouchInput {
            phase: TouchPhase::Started,
            position: Vec2::ZERO,
            window: Entity::PLACEHOLDER,
            force: None,
            id,
        });
        app.update();
    }

    /// A drag whose end never came (the platform took the touch over, and
    /// its cancel missed the scroll) is forgotten as the next gesture
    /// starts: the scroll scrolls again, and lets the control go.
    #[test]
    fn a_new_touch_forgets_a_drag_that_never_ended() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        // A sideways drag, left to a swipe around the scroll, that never
        // ends.
        drag_by(&mut app, button, Vec2::new(30.0, 0.0));
        drag(&mut app, button, -20.0);
        assert_eq!(scrolled(&app, scroll), 0.0, "stuck sideways");

        start_touch(&mut app, 2);
        drag(&mut app, button, -10.0);
        drag(&mut app, button, -10.0);
        assert!(scrolled(&app, scroll) > 0.0, "a new drag scrolls");

        // And a lost drag that held a control lets it go.
        let mut app2 = self::app();
        let (_, button) = self::scroll(&mut app2);
        drag(&mut app2, button, -20.0);
        assert!(app2.world().entity(button).contains::<HeldByScroll>());
        start_touch(&mut app2, 2);
        assert!(!app2.world().entity(button).contains::<HeldByScroll>());
    }

    fn cancel_touch(app: &mut App, id: u64) {
        app.world_mut().write_message(TouchInput {
            phase: TouchPhase::Canceled,
            position: Vec2::ZERO,
            window: Entity::PLACEHOLDER,
            force: None,
            id,
        });
        app.update();
    }

    /// A sideways swipe on the paged list in `paged`, far enough to turn
    /// the page had it ended, that never ends: it holds the button off.
    fn lose_a_swipe(app: &mut App, button: Entity, dx: f32) {
        drag_by(app, button, Vec2::new(dx / 2.0, 4.0));
        drag_by(app, button, Vec2::new(dx / 2.0, -4.0));
        assert!(app.world().entity(button).contains::<HeldByScroll>());
    }

    /// The drags picking sends this frame, as it does: from
    /// `pointer_events`, in [`PickingSystems::Hover`].
    #[derive(Resource, Default)]
    struct PickedDrags(Vec<PointerDrag>);

    fn picking_app() -> App {
        let mut app = app();
        app.init_resource::<PickedDrags>().add_systems(
            PreUpdate,
            (|mut drags: ResMut<PickedDrags>, mut commands: Commands| {
                for drag in drags.0.drain(..) {
                    commands.trigger(drag);
                }
            })
            .in_set(PickingSystems::Hover),
        );
        app
    }

    /// Whether `PreUpdate` orders `system` before `set`: by a path of
    /// `before`/`after` edges, not by how the executor happens to run
    /// systems it may run in either order.
    fn ordered_before<M>(app: &App, system: impl IntoSystemSet<M>, set: impl SystemSet) -> bool {
        use bevy::ecs::schedule::{NodeId, graph::Direction};
        let graph = app
            .world()
            .resource::<Schedules>()
            .get(PreUpdate)
            .unwrap()
            .graph();
        let set = NodeId::Set(graph.system_sets.get_key(set.intern()).unwrap());
        let systems = graph
            .systems_in_set(system.into_system_set().intern())
            .unwrap();
        let mut to_visit: Vec<_> = systems.iter().map(|&key| NodeId::System(key)).collect();
        assert!(!to_visit.is_empty());
        let mut visited = bevy::platform::collections::HashSet::new();
        while let Some(node) = to_visit.pop() {
            if node == set {
                return true;
            }
            if visited.insert(node) {
                to_visit.extend(
                    graph
                        .dependency()
                        .neighbors_directed(node, Direction::Outgoing),
                );
            }
        }
        false
    }

    /// A lost drag is forgotten before picking sends the frame's drags: a
    /// touch that starts and moves in one frame drags from a clean slate,
    /// for a scroll and for a swipe. Picking sends drags from its `Hover`
    /// set, which runs before `PickingSystems::Last`.
    ///
    /// Wrong-answer: forgetting at any point before `PickingSystems::Last`,
    /// after the frame's drags.
    /// Ruled-out-by: the lost drag went sideways; the new touch's first
    /// move of 20 dp up, in the frame it lands, scrolls those 20 dp, not
    /// nothing (left to the lost drag's swipe, then forgotten with it);
    /// and a new swipe of 60 dp left, after a lost one of 60 dp right,
    /// turns the page, which it doesn't with its first 30 dp forgotten.
    /// Either can come out right by chance, the executor free to run the
    /// systems in either order, so the test also checks that both are
    /// ordered before picking's `Hover` set.
    #[test]
    fn a_lost_drag_is_forgotten_before_the_frames_drags() {
        let mut app = picking_app();
        let (scroll, button) = scroll(&mut app);
        drag_by(&mut app, button, Vec2::new(30.0, 0.0));
        // Down, as picking has a finger it sends drags of.
        down(&mut app, PointerId::Touch(2), button);
        app.world_mut()
            .resource_mut::<PickedDrags>()
            .0
            .push(PointerDrag {
                entity: button,
                pointer: pointer(PointerId::Touch(2)),
                button: bevy::picking::pointer::PointerButton::Primary,
                distance: Vec2::ZERO,
                delta: Vec2::new(0.0, -20.0),
            });
        start_touch(&mut app, 2);
        assert_eq!(scrolled(&app, scroll), 20.0, "the new touch scrolls");
        // Ordered so, not by the executor's choice in this run.
        assert!(ordered_before(
            &app,
            forget_lost_drags,
            PickingSystems::Hover
        ));
        assert!(ordered_before(
            &app,
            crate::headless::pager::forget_lost_swipes,
            PickingSystems::Hover
        ));

        let mut app = picking_app();
        let (_, pager, button) = paged(&mut app);
        lose_a_swipe(&mut app, button, 60.0);
        // Touch 1 is gone: picking has it up, as it has a touch the
        // platform cancelled. Touch 2 is down, as picking has a finger it
        // sends drags of.
        up(&mut app, PointerId::Touch(1));
        down(&mut app, PointerId::Touch(2), button);
        app.world_mut()
            .resource_mut::<PickedDrags>()
            .0
            .push(PointerDrag {
                entity: button,
                pointer: pointer(PointerId::Touch(2)),
                button: bevy::picking::pointer::PointerButton::Primary,
                distance: Vec2::ZERO,
                delta: Vec2::new(-30.0, 4.0),
            });
        start_touch(&mut app, 2);
        drag_with(
            &mut app,
            pointer(PointerId::Touch(2)),
            button,
            Vec2::new(-30.0, -4.0),
        );
        end_drag_with(&mut app, pointer(PointerId::Touch(2)), button);
        assert_eq!(page(&app, pager), 2, "the new swipe turns the page");
    }

    /// Sends these touches in one frame.
    fn touches_in_a_frame(app: &mut App, touches: &[(TouchPhase, u64)]) {
        for &(phase, id) in touches {
            app.world_mut().write_message(TouchInput {
                phase,
                position: Vec2::ZERO,
                window: Entity::PLACEHOLDER,
                force: None,
                id,
            });
        }
        app.update();
    }

    /// A step of a test, on its app.
    type Step = fn(&mut App);

    /// The ways a touch's id comes back for a new gesture while a drag of
    /// that id is lost: Android gives the first finger of every gesture
    /// id 0, so a touch whose cancel never came starts again under its
    /// own id; and a touch cancelled and started again in one frame.
    fn reused_ids() -> [(Step, &'static str); 2] {
        fn started_again(app: &mut App) {
            start_touch(app, 1);
        }
        fn cancelled_and_started(app: &mut App) {
            touches_in_a_frame(app, &[(TouchPhase::Canceled, 1), (TouchPhase::Started, 1)]);
        }
        [
            (started_again, "started again"),
            (cancelled_and_started, "cancelled and started in a frame"),
        ]
    }

    /// A new gesture whose touch has the lost drag's id forgets that drag
    /// all the same: a drag kept from before the touch started can't be
    /// its own.
    ///
    /// Wrong-answer: a drag is lost only while its touch is not down, so
    /// the new touch under the same id keeps it, and the new drag goes on
    /// from the lost one's state.
    /// Ruled-out-by: the lost drag went sideways; kept, the drag up after
    /// the new touch would be left to a swipe and scroll nothing, not 20
    /// dp; and the control a lost drag held is let go.
    #[test]
    fn a_new_touch_under_a_lost_drags_id_forgets_it() {
        for (comes_back, name) in reused_ids() {
            let mut app = app();
            let (scroll, button) = scroll(&mut app);
            start_touch(&mut app, 1);
            drag_by(&mut app, button, Vec2::new(30.0, 0.0));
            drag(&mut app, button, -20.0);
            assert_eq!(scrolled(&app, scroll), 0.0, "{name}: stuck sideways");

            comes_back(&mut app);
            drag(&mut app, button, -10.0);
            drag(&mut app, button, -10.0);
            assert_eq!(scrolled(&app, scroll), 20.0, "{name}: a new drag scrolls");

            let mut app = self::app();
            let (_, button) = self::scroll(&mut app);
            start_touch(&mut app, 1);
            drag(&mut app, button, -20.0);
            assert!(app.world().entity(button).contains::<HeldByScroll>());
            comes_back(&mut app);
            assert!(
                !app.world().entity(button).contains::<HeldByScroll>(),
                "{name}: let go"
            );
        }
    }

    /// A new gesture whose touch has the lost swipe's id forgets that
    /// swipe all the same, and turns nothing.
    ///
    /// Wrong-answer: a swipe is lost only while its touch is not down.
    /// Ruled-out-by: the button let go as the touch comes back, and the
    /// page it went far enough to turn stays put as the new drag ends.
    #[test]
    fn a_new_touch_under_a_lost_swipes_id_forgets_it() {
        for (comes_back, name) in reused_ids() {
            let mut app = app();
            let (_, pager, button) = paged(&mut app);
            start_touch(&mut app, 1);
            lose_a_swipe(&mut app, button, -60.0);
            comes_back(&mut app);
            assert!(
                !app.world().entity(button).contains::<HeldByScroll>(),
                "{name}: let go"
            );
            drag_by(&mut app, button, Vec2::new(-4.0, 0.0));
            end_drag_on(&mut app, button);
            assert_eq!(page(&app, pager), 1, "{name}: turns nothing");
        }
    }

    /// The ways a lost drag's touch shows gone while other fingers stay
    /// down: touch 2 is down as touch 3 lands, or touch 2 is cancelled
    /// with touch 3 down.
    fn gone_beside_a_finger() -> [(Step, Step, &'static str); 2] {
        fn one_down(app: &mut App) {
            start_touch(app, 2);
        }
        fn two_down(app: &mut App) {
            start_touch(app, 2);
            start_touch(app, 3);
        }
        fn lands(app: &mut App) {
            start_touch(app, 3);
        }
        fn cancelled(app: &mut App) {
            cancel_touch(app, 2);
        }
        [
            (one_down, lands, "a touch lands beside one down"),
            (two_down, cancelled, "a touch is cancelled beside one down"),
        ]
    }

    /// A drag whose own touch is gone is lost as a touch comes, however
    /// many other fingers are down.
    ///
    /// Wrong-answer: fingers are counted, so a drag is lost only as a
    /// touch starts with no other finger down, or as the last one is
    /// cancelled.
    /// Ruled-out-by: touch 1's drag, with touch 2 down as touch 3 lands,
    /// or with touch 3 down as touch 2 is cancelled, lets go of the
    /// control it held.
    #[test]
    fn a_drag_whose_touch_is_gone_is_lost_beside_a_finger_down() {
        for (before, comes, name) in gone_beside_a_finger() {
            let mut app = app();
            let (_, button) = scroll(&mut app);
            before(&mut app);
            drag(&mut app, button, -20.0);
            assert!(app.world().entity(button).contains::<HeldByScroll>());
            comes(&mut app);
            assert!(
                !app.world().entity(button).contains::<HeldByScroll>(),
                "{name}: let go"
            );
        }
    }

    /// A swipe whose own touch is gone is lost as a touch comes, however
    /// many other fingers are down.
    ///
    /// Wrong-answer: fingers are counted, as for a drag.
    /// Ruled-out-by: touch 1's swipe, with touch 2 down as touch 3 lands,
    /// or with touch 3 down as touch 2 is cancelled, lets go of the
    /// button and turns nothing.
    #[test]
    fn a_swipe_whose_touch_is_gone_is_lost_beside_a_finger_down() {
        for (before, comes, name) in gone_beside_a_finger() {
            let mut app = app();
            let (_, pager, button) = paged(&mut app);
            before(&mut app);
            lose_a_swipe(&mut app, button, -60.0);
            comes(&mut app);
            assert!(
                !app.world().entity(button).contains::<HeldByScroll>(),
                "{name}: let go"
            );
            end_drag_on(&mut app, button);
            assert_eq!(page(&app, pager), 1, "{name}: turns nothing");
        }
    }

    /// A swipe whose end never came (the platform took the touch over, and
    /// its cancel missed the area) is forgotten as the next gesture starts:
    /// the button is let go, no page turns, and a drag up or down scrolls
    /// again. A finger put down beside one still down starts no gesture,
    /// and leaves the swipe under way.
    ///
    /// Wrong-answer: the swipe left as it was, keeping the drags that
    /// follow as its own (the scroll stuck, the button held off).
    /// Ruled-out-by: the button let go, and the drag up that scrolls.
    /// Wrong-answer: the swipe forgotten by ending it, as a drag end would.
    /// Ruled-out-by: the page it went far enough to turn stays put.
    /// Wrong-answer: any finger put down forgets it, even a second one.
    /// Ruled-out-by: the swipe with a finger still down keeps the button
    /// held, and turns the page as it ends.
    #[test]
    fn a_new_touch_forgets_a_swipe_that_never_ended() {
        let mut app = app();
        let (scroll, pager, button) = paged(&mut app);
        lose_a_swipe(&mut app, button, -60.0);

        start_touch(&mut app, 2);
        assert!(!app.world().entity(button).contains::<HeldByScroll>());
        assert_eq!(page(&app, pager), 1, "forgetting turns nothing");
        drag_by(&mut app, button, Vec2::new(4.0, -30.0));
        drag_by(&mut app, button, Vec2::new(0.0, -10.0));
        assert_eq!(scrolled(&app, scroll), 40.0, "a drag up scrolls");
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 1, "and turns nothing");

        // The control: the first finger is still down as a second one
        // comes.
        let mut app = self::app();
        let (_, pager, button) = paged(&mut app);
        start_touch(&mut app, 1);
        lose_a_swipe(&mut app, button, -60.0);
        start_touch(&mut app, 2);
        assert!(app.world().entity(button).contains::<HeldByScroll>());
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 2, "the swipe was still under way");
    }

    /// A touch leaves a mouse's swipe on a paged list alone, whether it
    /// starts or the platform cancels it: the swipe keeps the button held,
    /// and turns the page as the mouse lets go.
    ///
    /// Wrong-answer: every swipe is forgotten as a touch starts, or as the
    /// last finger is cancelled, whichever pointer drives it.
    /// Ruled-out-by: a mouse swipe far enough to turn the page, then a tap,
    /// or a cancel of the only finger down: the button still held, and the
    /// page turned as the mouse lets go.
    #[test]
    fn a_touch_leaves_a_mouse_swipe_alone() {
        fn tap(app: &mut App) {
            start_touch(app, 2);
            end_touch(app, 2);
        }
        fn cancelled(app: &mut App) {
            cancel_touch(app, 2);
        }
        for (touch_comes, name) in [(tap as fn(&mut App), "a tap"), (cancelled, "a cancel")] {
            let mut app = app();
            let (_, pager, button) = paged(&mut app);
            // Down before the swipe, for the cancel to be of the only
            // finger.
            start_touch(&mut app, 2);
            drag_with(&mut app, mouse(), button, Vec2::new(-30.0, 4.0));
            drag_with(&mut app, mouse(), button, Vec2::new(-30.0, -4.0));
            assert!(app.world().entity(button).contains::<HeldByScroll>());

            touch_comes(&mut app);
            assert!(
                app.world().entity(button).contains::<HeldByScroll>(),
                "{name}: still held"
            );
            end_drag_with(&mut app, mouse(), button);
            assert_eq!(page(&app, pager), 2, "{name}: the swipe turns the page");
        }
    }

    /// A swipe whose last finger the platform cancelled, the cancel
    /// missing the area, is forgotten then and there: its edge stops
    /// lighting and the button is let go, not left until the next touch.
    /// A cancel of one finger of two leaves the swipe under way.
    ///
    /// Wrong-answer: the swipe kept until the next gesture starts.
    /// Ruled-out-by: the edge dark and the button let go as the cancel
    /// comes, with no touch since.
    /// Wrong-answer: any finger cancelled forgets it.
    /// Ruled-out-by: the cancel with a finger still down keeps the edge
    /// lit and the button held.
    #[test]
    fn a_cancelled_last_finger_forgets_a_swipe() {
        let pulled = |app: &mut App| {
            let world = app.world_mut();
            world
                .query_filtered::<&Overscroll, With<crate::headless::PageSwipe>>()
                .single(world)
                .unwrap()
                .pulled(Edge::Left)
        };
        // On the first page, swiped to the right: past the left edge.
        let first_page = |app: &mut App| {
            let (_, pager, button) = paged(app);
            app.world_mut()
                .get_mut::<crate::headless::Pager>(pager)
                .unwrap()
                .page = 0;
            button
        };

        let mut app = app();
        let button = first_page(&mut app);
        start_touch(&mut app, 1);
        lose_a_swipe(&mut app, button, 60.0);
        assert_eq!(pulled(&mut app), 30.0, "pulled past the left edge");
        cancel_touch(&mut app, 1);
        assert_eq!(pulled(&mut app), 0.0, "the edge let go");
        assert!(!app.world().entity(button).contains::<HeldByScroll>());

        // The control: a second finger is cancelled, the first still down.
        let mut app = self::app();
        let button = first_page(&mut app);
        start_touch(&mut app, 1);
        start_touch(&mut app, 2);
        lose_a_swipe(&mut app, button, 60.0);
        cancel_touch(&mut app, 2);
        assert_eq!(pulled(&mut app), 30.0, "still lit");
        assert!(app.world().entity(button).contains::<HeldByScroll>());
    }

    /// A drag whose last finger the platform cancelled, the cancel missing
    /// the scroll, is forgotten then and there: the pull past its edge is
    /// let go and so is the control it held, not left until the next
    /// touch. A cancel of one finger of two leaves the drag under way.
    ///
    /// Wrong-answer: the drag let go but its pull kept, lighting the edge
    /// on.
    /// Ruled-out-by: the pull past the top back to 0 as the cancel comes.
    /// Wrong-answer: the drag kept until the next gesture starts.
    /// Ruled-out-by: the control let go with no touch since.
    /// Wrong-answer: any finger cancelled forgets it.
    /// Ruled-out-by: the cancel with a finger still down keeps the pull
    /// and the control held.
    #[test]
    fn a_cancelled_last_finger_forgets_a_drag() {
        let pulled = |app: &App, scroll| {
            app.world()
                .get::<Overscroll>(scroll)
                .unwrap()
                .pulled(Edge::Top)
        };

        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        start_touch(&mut app, 1);
        // Down at the top: past the slop, and pulled past the top.
        drag(&mut app, button, 20.0);
        assert_eq!(pulled(&app, scroll), 20.0, "pulled past the top");
        assert!(app.world().entity(button).contains::<HeldByScroll>());
        cancel_touch(&mut app, 1);
        assert_eq!(pulled(&app, scroll), 0.0, "the pull let go");
        assert!(!app.world().entity(button).contains::<HeldByScroll>());

        // The control: a second finger is cancelled, the first still down.
        let mut app = self::app();
        let (scroll, button) = self::scroll(&mut app);
        start_touch(&mut app, 1);
        start_touch(&mut app, 2);
        drag(&mut app, button, 20.0);
        cancel_touch(&mut app, 2);
        assert_eq!(pulled(&app, scroll), 20.0, "still pulled");
        assert!(app.world().entity(button).contains::<HeldByScroll>());
    }

    /// A drag scrolls once it passes the slop, within the content, and
    /// holds off the control it started on until it ends.
    #[test]
    fn a_drag_past_the_slop_scrolls_and_holds_the_control_off() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        app.world_mut().entity_mut(button).insert(Pressed);

        drag(&mut app, button, -3.0);
        drag(&mut app, button, -4.0);
        assert_eq!(scrolled(&app, scroll), 0.0, "within the slop");
        assert!(app.world().entity(button).contains::<Pressed>());

        drag(&mut app, button, -5.0);
        assert_eq!(scrolled(&app, scroll), 5.0, "up the drag, past the slop");
        let held = app.world().entity(button);
        assert!(held.contains::<HeldByScroll>() && held.contains::<InteractionDisabled>());
        assert!(!held.contains::<Pressed>());

        drag(&mut app, button, 2.0);
        assert_eq!(scrolled(&app, scroll), 3.0, "and back down");
        drag(&mut app, button, -1000.0);
        assert_eq!(scrolled(&app, scroll), 200.0, "no further than the content");
        let pulled = |app: &App| {
            app.world()
                .get::<Overscroll>(scroll)
                .unwrap()
                .pulled(Edge::Bottom)
        };
        assert_eq!(pulled(&app), 803.0, "the rest pulls past the bottom");
        drag(&mut app, button, 800.0);
        assert_eq!(
            scrolled(&app, scroll),
            200.0,
            "dragging back gives the pull back first"
        );
        drag(&mut app, button, 1000.0);
        assert_eq!(scrolled(&app, scroll), 0.0, "no further than the top");
        drag(&mut app, button, -100.0);
        assert_eq!(scrolled(&app, scroll), 0.0, "still giving the pull back");

        end_drag_on(&mut app, button);
        let released = app.world().entity(button);
        assert!(!released.contains::<HeldByScroll>());
        assert!(!released.contains::<InteractionDisabled>());
        let overscroll = app.world().get::<Overscroll>(scroll).unwrap();
        assert_eq!(
            overscroll.pulled(Edge::Top),
            0.0,
            "letting go lets the pull go"
        );

        // A new drag starts within the slop again.
        drag(&mut app, button, -7.0);
        assert_eq!(scrolled(&app, scroll), 0.0);
        drag(&mut app, button, -3.0);
        assert_eq!(scrolled(&app, scroll), 3.0, "past the slop: it scrolls");
    }

    /// A control a game despawns as a drag on it becomes a scroll, from
    /// its observer of the press taken off it, is passed by: the drag
    /// scrolls on, and ends, holding nothing.
    ///
    /// Wrong answer: the scroll's hold, which takes the press off first,
    /// holding the control as if it were still there, which panics. Ruled
    /// out by: the control gone, the scroll scrolled by the drag and by
    /// the rest of it, and no hold left.
    #[test]
    fn a_control_despawned_as_a_scroll_takes_its_drag_is_passed_by() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        app.world_mut().entity_mut(button).insert(Pressed);
        app.world_mut()
            .add_observer(move |remove: On<Remove<Pressed>>, mut commands: Commands| {
                if remove.entity == button {
                    commands.entity(button).try_despawn();
                }
            });
        drag(&mut app, button, -30.0);
        assert!(app.world().get_entity(button).is_err(), "gone");
        let first = scrolled(&app, scroll);
        assert!(first > 0.0, "scrolled");
        drag(&mut app, scroll, -10.0);
        assert_eq!(scrolled(&app, scroll), first + 10.0, "scrolls on");
        end_drag_on(&mut app, scroll);
        let held = app
            .world_mut()
            .query::<&HeldByScroll>()
            .iter(app.world())
            .count();
        assert_eq!(held, 0);
    }

    /// A drag of exactly the slop is a scroll.
    #[test]
    fn a_drag_of_the_slop_scrolls() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        drag(&mut app, button, -DRAG_SLOP);
        assert_eq!(scrolled(&app, scroll), DRAG_SLOP);
    }

    /// Drags are in window pixels; the scroll moves in the UI's dp.
    #[test]
    fn a_drag_scrolls_in_the_uis_units() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        app.insert_resource(UiScale(0.5));
        drag(&mut app, button, -10.0);
        drag(&mut app, button, -10.0);
        // The first drag (20 dp) passes the slop and scrolls too.
        assert_eq!(scrolled(&app, scroll), 40.0);
    }

    /// The control a scroll holds off keeps its enabled look, and looks
    /// disabled while it would be locked without the hold: locked by the
    /// game, or by another holder of the lock.
    ///
    /// Wrong answers: a look that follows `InteractionDisabled` (ruled out
    /// by the enabled look under the hold alone), one that hides every
    /// lock under a hold (ruled out by the game's lock, and the stepper's,
    /// shown), and one that takes a lock for gone as the game takes its
    /// own off, though the stepper still holds one (ruled out by the
    /// disabled look after the game's unlock).
    #[test]
    fn a_held_control_looks_enabled_unless_locked() {
        use crate::headless::{Stepper, StepperKey};
        use crate::interaction::VisualState;

        let mut app = app();
        let button = button(&mut app);
        let scroll = app.world().get::<ChildOf>(button).unwrap().parent();
        let stepper = app
            .world_mut()
            .spawn((
                Stepper {
                    value: 1,
                    min: 0,
                    max: 1,
                },
                ChildOf(scroll),
            ))
            .id();
        app.world_mut().entity_mut(button).insert((
            VisualState::default(),
            StepperKey::Down,
            ChildOf(stepper),
        ));
        app.update();
        let state = |app: &App| *app.world().get::<VisualState>(button).unwrap();
        let lock = |app: &mut App, on: bool| {
            let mut button = app.world_mut().entity_mut(button);
            if on {
                button.insert(InteractionDisabled);
            } else {
                button.remove::<InteractionDisabled>();
            }
            app.update();
        };
        hold_in_scroll(&mut app, button);
        app.update();
        assert_eq!(state(&app), VisualState::Idle, "held");
        assert!(app.world().entity(button).contains::<InteractionDisabled>());
        lock(&mut app, true);
        assert_eq!(state(&app), VisualState::Disabled, "the game's lock");
        lock(&mut app, false);
        assert_eq!(state(&app), VisualState::Idle, "the game's unlock");

        app.world_mut().get_mut::<Stepper>(stepper).unwrap().value = 0;
        app.update();
        assert_eq!(state(&app), VisualState::Disabled, "at its end");
        lock(&mut app, true);
        lock(&mut app, false);
        assert_eq!(state(&app), VisualState::Disabled, "still at its end");

        let_go_in_scroll(&mut app, button);
        app.update();
        assert_eq!(state(&app), VisualState::Disabled, "let go of: at its end");
        app.world_mut().get_mut::<Stepper>(stepper).unwrap().value = 1;
        app.update();
        assert_eq!(state(&app), VisualState::Idle);
        assert!(!app.world().entity(button).contains::<InteractionDisabled>());
    }

    fn cursor(app: &App, control: Entity) -> Option<EntityCursor> {
        app.world().get::<EntityCursor>(control).cloned()
    }

    const NOT_ALLOWED: EntityCursor = EntityCursor::System(SystemCursorIcon::NotAllowed);

    /// A disabled control shows the "not allowed" cursor, and its own
    /// once enabled: the latest the game gave it, even while disabled.
    ///
    /// Wrong answers: a control enabled again given the kit's pointer
    /// (ruled out by the game's grab, given before), one given back what
    /// it had as it was disabled (ruled out by the help the game gave it
    /// while disabled), and a game's write shown while disabled (ruled
    /// out by "not allowed" after it).
    #[test]
    fn a_disabled_control_shows_not_allowed_and_then_its_own_cursor() {
        let mut app = app();
        let button = free_button(&mut app, false);
        let grab = EntityCursor::System(SystemCursorIcon::Grab);
        let help = EntityCursor::System(SystemCursorIcon::Help);
        assert_eq!(
            cursor(&app, button),
            Some(EntityCursor::System(SystemCursorIcon::Pointer))
        );
        app.world_mut().entity_mut(button).insert(grab.clone());
        app.update();
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        assert_eq!(cursor(&app, button), Some(NOT_ALLOWED));
        app.world_mut().entity_mut(button).insert(help.clone());
        app.update();
        assert_eq!(cursor(&app, button), Some(NOT_ALLOWED), "still disabled");
        app.world_mut()
            .entity_mut(button)
            .remove::<InteractionDisabled>();
        app.update();
        assert_eq!(cursor(&app, button), Some(help));

        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        app.world_mut().entity_mut(button).remove::<EntityCursor>();
        app.update();
        assert_eq!(cursor(&app, button), Some(NOT_ALLOWED), "held");
        app.world_mut()
            .entity_mut(button)
            .remove::<InteractionDisabled>();
        app.update();
        assert_eq!(cursor(&app, button), None, "the game took it away");
    }

    /// A control a scroll holds off keeps its cursor, as it keeps its
    /// look; locked during the hold, it shows "not allowed", and keeps it
    /// after while locked.
    ///
    /// Wrong answer: a cursor that follows `InteractionDisabled`, which
    /// the hold puts on. Ruled out by the pointer during the hold.
    #[test]
    fn a_held_control_keeps_its_cursor_until_locked() {
        let mut app = app();
        let (_, button) = scroll(&mut app);
        let pointer = Some(EntityCursor::System(SystemCursorIcon::Pointer));
        drag(&mut app, button, -30.0);
        assert!(app.world().entity(button).contains::<InteractionDisabled>());
        assert_eq!(cursor(&app, button), pointer, "held, not locked");
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        assert_eq!(cursor(&app, button), Some(NOT_ALLOWED), "locked");
        end_drag_on(&mut app, button);
        assert_eq!(cursor(&app, button), Some(NOT_ALLOWED), "still locked");
        app.world_mut()
            .entity_mut(button)
            .remove::<InteractionDisabled>();
        app.update();
        assert_eq!(cursor(&app, button), pointer);
    }

    /// A control a scroll holds off shows "not allowed" as soon as another
    /// holder locks it too, and its own cursor again as soon as that one
    /// lets go, the scroll still holding it.
    ///
    /// Wrong answer: a cursor that follows the lock as it comes and goes,
    /// and the record of it as it is made and dropped, but not a holder
    /// joining or leaving a record already there. Ruled out by the lock
    /// on throughout, under the scroll's hold.
    #[test]
    fn a_held_controls_cursor_follows_a_holder_joining_and_leaving() {
        use crate::headless::{Stepper, StepperKey};

        let mut app = app();
        let button = button(&mut app);
        let scroll = app.world().get::<ChildOf>(button).unwrap().parent();
        let stepper = app
            .world_mut()
            .spawn((
                Stepper {
                    value: 1,
                    min: 0,
                    max: 1,
                },
                ChildOf(scroll),
            ))
            .id();
        app.world_mut()
            .entity_mut(button)
            .insert((StepperKey::Down, ChildOf(stepper)));
        app.update();
        let pointer = Some(EntityCursor::System(SystemCursorIcon::Pointer));
        hold_in_scroll(&mut app, button);
        app.update();
        assert_eq!(cursor(&app, button), pointer, "held by the scroll alone");
        // A frame for the stepper's lock, and one for the cursor to follow
        // it before picking reads it.
        let step_to = |app: &mut App, value| {
            app.world_mut().get_mut::<Stepper>(stepper).unwrap().value = value;
            app.update();
            app.update();
        };
        step_to(&mut app, 0);
        assert_eq!(cursor(&app, button), Some(NOT_ALLOWED), "at its end too");
        step_to(&mut app, 1);
        assert_eq!(cursor(&app, button), pointer, "the scroll's alone again");
        assert!(app.world().entity(button).contains::<InteractionDisabled>());
    }

    /// A fling slows the same at any frame rate, and goes as far as its
    /// speed over the deceleration.
    #[test]
    fn a_fling_slows_alike_at_any_frame_rate() {
        let (once, after_once) = fling_step(1000.0, 0.5);
        let (first, mid) = fling_step(1000.0, 0.25);
        let (second, after_twice) = fling_step(mid, 0.25);
        assert!((once - (first + second)).abs() < 1e-3);
        assert!((after_once - after_twice).abs() < 1e-3);
        let (all, stopped) = fling_step(1000.0, 60.0);
        assert!((all - 1000.0 / DECELERATION).abs() < 1e-2);
        assert_eq!(stopped, 0.0, "stops once slow");
    }

    /// The fling speed is the drag's latest, unless the finger stopped.
    #[test]
    fn a_drag_flings_at_its_latest_speed_unless_it_stopped() {
        let mut drag = ScrollDrag::default();
        drag.track(0.0, 0.0);
        drag.track(0.05, 50.0);
        drag.track(0.1, 50.0);
        assert_eq!(drag.fling_speed(0.1), 1000.0, "100 dp in 0.1 s");
        assert_eq!(drag.fling_speed(0.1 + STILL + 0.01), 0.0, "held still");
        drag.track(0.3, 1.0);
        assert_eq!(drag.fling_speed(0.3), 0.0, "one recent sample, no speed");
        let mut slow = ScrollDrag::default();
        slow.track(0.0, 0.0);
        slow.track(0.1, 2.0);
        assert_eq!(slow.fling_speed(0.1), 0.0, "too slow to fling");
    }

    /// Runs the app at 60 frames a second.
    fn paced(app: &mut App) {
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ));
        app.update();
    }

    fn fling_speed(app: &App, scroll: Entity) -> f32 {
        app.world().get::<ScrollDrag>(scroll).unwrap().fling
    }

    /// Let go while moving, a scroll flings on, slowing, and lights the
    /// edge it runs into.
    #[test]
    fn a_scroll_let_go_while_moving_flings_on_to_its_end() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        paced(&mut app);
        for _ in 0..6 {
            drag(&mut app, button, -20.0);
        }
        let dragged = scrolled(&app, scroll);
        end_drag_on(&mut app, button);
        let speed = fling_speed(&app, scroll);
        // 20 dp a frame, 1200 dp a second, less the frame it flung.
        let expected = 1200.0 * (-DECELERATION / 60.0).exp();
        assert!((speed - expected).abs() < 1.0, "the drag's speed: {speed}");
        app.update();
        assert!(scrolled(&app, scroll) > dragged, "on past the drag");
        for _ in 0..120 {
            app.update();
        }
        assert_eq!(scrolled(&app, scroll), 200.0, "to the end");
        assert_eq!(fling_speed(&app, scroll), 0.0, "and stops there");
        let edges = app.world().get::<Overscroll>(scroll).unwrap();
        assert_eq!(edges.pulled(Edge::Bottom), 0.0, "a fling pulls nothing");
    }

    /// A drag that hasn't picked its way, however fast, doesn't fling as
    /// it lifts; nor does one still pulled past an edge, which lets the
    /// pull go, even as the finger heads back.
    ///
    /// Wrong-answer: every lift flings at the finger's speed.
    /// Ruled-out-by: a quick 6 dp (within the slop) leaving no fling.
    /// Wrong-answer: a drag pulled past an edge flings away from it as
    /// the finger heads back (past either edge, or only past both).
    /// Ruled-out-by: a pull past the top, then past the bottom, headed
    /// back fast but still pulled, leaving no fling and the list at its
    /// edge.
    #[test]
    fn a_drag_within_the_slop_or_pulled_past_an_edge_doesnt_fling() {
        let mut slop = app();
        let (list, button) = scroll(&mut slop);
        paced(&mut slop);
        drag(&mut slop, button, -3.0);
        drag(&mut slop, button, -3.0);
        end_drag_on(&mut slop, button);
        assert_eq!(fling_speed(&slop, list), 0.0, "within the slop");
        for (pull, edge, at) in [(20.0, Edge::Top, 0.0), (-20.0, Edge::Bottom, 200.0)] {
            let mut app = app();
            let (scroll, button) = scroll(&mut app);
            paced(&mut app);
            if edge == Edge::Bottom {
                for _ in 0..10 {
                    drag(&mut app, button, -20.0);
                }
                end_drag_on(&mut app, button);
                for _ in 0..240 {
                    app.update();
                }
                assert_eq!(scrolled(&app, scroll), 200.0, "at the end");
            }
            for _ in 0..4 {
                drag(&mut app, button, pull);
            }
            // Held still, then headed back fast.
            for _ in 0..8 {
                app.update();
            }
            drag(&mut app, button, -pull / 4.0);
            drag(&mut app, button, -pull / 4.0);
            let pulled = app.world().get::<Overscroll>(scroll).unwrap().pulled(edge);
            assert!(pulled > 0.0, "{edge:?}: still pulled");
            end_drag_on(&mut app, button);
            assert_eq!(fling_speed(&app, scroll), 0.0, "{edge:?}: no fling");
            for _ in 0..30 {
                app.update();
            }
            assert_eq!(scrolled(&app, scroll), at, "{edge:?}: at the edge");
        }
    }

    /// A finger that stops before it lifts doesn't fling.
    #[test]
    fn a_scroll_let_go_still_stays() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        paced(&mut app);
        for _ in 0..6 {
            drag(&mut app, button, -20.0);
        }
        for _ in 0..6 {
            app.update();
        }
        end_drag_on(&mut app, button);
        assert_eq!(fling_speed(&app, scroll), 0.0);
    }

    fn press(app: &mut App, on: Entity) {
        pick(
            app,
            PointerPress {
                entity: on,
                pointer: touch(),
                button: bevy::picking::pointer::PointerButton::Primary,
                hit: hit(),
                count: 1,
            },
        );
    }

    fn hit() -> bevy::picking::backend::HitData {
        bevy::picking::backend::HitData::new(Entity::PLACEHOLDER, 0.0, None, None)
    }

    /// A touch catches a fling: the scroll stops, and the control under
    /// the touch neither looks pressed nor activates when it lifts.
    #[test]
    fn a_touch_catches_a_fling_without_pressing() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        paced(&mut app);
        for _ in 0..3 {
            drag(&mut app, button, -20.0);
        }
        end_drag_on(&mut app, button);
        assert!(fling_speed(&app, scroll) > 0.0);

        press(&mut app, button);
        let at = scrolled(&app, scroll);
        app.update();
        assert_eq!(scrolled(&app, scroll), at, "stopped");
        let held = app.world().entity(button);
        assert!(held.contains::<InteractionDisabled>() && !held.contains::<Pressed>());

        pick(
            &mut app,
            PointerRelease {
                entity: button,
                pointer: touch(),
                button: bevy::picking::pointer::PointerButton::Primary,
                hit: hit(),
            },
        );
        let released = app.world().entity(button);
        assert!(!released.contains::<InteractionDisabled>(), "enabled again");
        assert_eq!(app.world().resource::<Activated>().0, 0, "not activated");
    }

    /// A touch on a scroll at rest presses as usual.
    #[test]
    fn a_touch_on_a_still_scroll_presses() {
        let mut app = app();
        let (_, button) = scroll(&mut app);
        press(&mut app, button);
        let pressed = app.world().entity(button);
        assert!(pressed.contains::<Pressed>() && !pressed.contains::<InteractionDisabled>());
    }

    /// A touch the system cancels ends its drag: the control is let go,
    /// and the scroll doesn't fling.
    #[test]
    fn a_cancelled_drag_lets_go_without_a_fling() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        paced(&mut app);
        for _ in 0..3 {
            drag(&mut app, button, -20.0);
        }
        assert!(app.world().entity(button).contains::<HeldByScroll>());
        pick(
            &mut app,
            PointerCancel {
                entity: button,
                pointer: touch(),
                hit: hit(),
            },
        );
        assert!(!app.world().entity(button).contains::<HeldByScroll>());
        assert_eq!(fling_speed(&app, scroll), 0.0);
    }

    /// A lost drag is forgotten however little it did: one still within
    /// the slop, and a touch that only caught a fling.
    ///
    /// Wrong-answer: only a drag that picked its way (or only one that
    /// moved) is under way.
    /// Ruled-out-by: the 7 dp across, short of the slop, left over would
    /// make the next drag up sideways, and the scroll wouldn't move; and
    /// the control held by the touch that caught the fling, which never
    /// moved, is let go.
    #[test]
    fn a_new_touch_forgets_a_lost_drag_however_little_it_did() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        drag_by(&mut app, button, Vec2::new(7.0, 0.0));
        start_touch(&mut app, 2);
        for _ in 0..3 {
            drag(&mut app, button, -4.0);
        }
        assert_eq!(scrolled(&app, scroll), 8.0, "up, from the slop on");

        let mut app = self::app();
        let (scroll, button) = self::scroll(&mut app);
        paced(&mut app);
        for _ in 0..3 {
            drag(&mut app, button, -20.0);
        }
        end_drag_on(&mut app, button);
        press(&mut app, button);
        assert_eq!(fling_speed(&app, scroll), 0.0, "caught");
        assert!(app.world().entity(button).contains::<HeldByScroll>());
        start_touch(&mut app, 2);
        assert!(!app.world().entity(button).contains::<HeldByScroll>());
    }

    /// A lost drag's speed goes with it: the next flick flings as fast as
    /// it went, as if the lost drag had never been, even when it ends
    /// soon after: whether a new touch or the platform's cancel of the last
    /// finger proved it lost.
    ///
    /// Wrong-answer: a drag is under way only while it is away from where
    /// it began, picked its way or holds a control, so a lost one whose
    /// moves cancel out is kept, its samples too.
    /// Ruled-out-by: the 3 dp down and back up, within the slop, whose
    /// samples are within the speed's window of the flick's end: kept,
    /// they slow its fling to 731 dp a second, not 1161.
    #[test]
    fn a_lost_drags_samples_are_forgotten() {
        // Three frames before the flick, in every arm.
        fn idle(app: &mut App, _: Entity) {
            app.update();
            app.update();
            start_touch(app, 2);
        }
        fn lost_to_a_new_touch(app: &mut App, button: Entity) {
            drag(app, button, 3.0);
            drag(app, button, -3.0);
            start_touch(app, 2);
        }
        fn lost_to_a_cancel(app: &mut App, button: Entity) {
            drag(app, button, 3.0);
            drag(app, button, -3.0);
            cancel_touch(app, 1);
        }
        let flick = |before: fn(&mut App, Entity)| {
            let mut app = app();
            let (scroll, button) = scroll(&mut app);
            paced(&mut app);
            before(&mut app, button);
            for _ in 0..3 {
                drag(&mut app, button, -20.0);
            }
            end_drag_on(&mut app, button);
            fling_speed(&app, scroll)
        };
        let fresh = flick(idle);
        assert!(fresh > 1000.0, "a flick: {fresh}");
        assert_eq!(flick(lost_to_a_new_touch), fresh, "a new touch");
        assert_eq!(flick(lost_to_a_cancel), fresh, "a cancel");
    }

    /// A touch leaves a mouse's drag on a scroll alone, whether it starts
    /// or the platform cancels it: only a touch's own drag can be lost to
    /// it. The drag goes on scrolling, and the control it started on stays
    /// held.
    ///
    /// Wrong-answer: every scroll's drag is forgotten as a touch starts,
    /// or as the last finger is cancelled, whichever pointer drives it.
    /// Ruled-out-by: a mouse drag past the slop, then a tap, or a cancel
    /// of the only finger down, then 4 dp more of the mouse: the button is
    /// still held, and the scroll follows those 4 dp.
    #[test]
    fn a_touch_leaves_a_mouse_drag_alone() {
        fn tap(app: &mut App) {
            start_touch(app, 2);
            end_touch(app, 2);
        }
        fn cancelled(app: &mut App) {
            cancel_touch(app, 2);
        }
        for (touch_comes, name) in [(tap as fn(&mut App), "a tap"), (cancelled, "a cancel")] {
            let mut app = app();
            let (scroll, button) = scroll(&mut app);
            // Down before the drag, for the cancel to be of the only
            // finger: a tap's touch starts it again, harmlessly.
            start_touch(&mut app, 2);
            drag_with(&mut app, mouse(), button, Vec2::new(0.0, -20.0));
            let before = scrolled(&app, scroll);
            assert_eq!(before, 20.0, "the mouse scrolls");
            assert!(app.world().entity(button).contains::<HeldByScroll>());

            touch_comes(&mut app);
            assert!(
                app.world().entity(button).contains::<HeldByScroll>(),
                "{name}: still held"
            );
            drag_with(&mut app, mouse(), button, Vec2::new(0.0, -4.0));
            assert_eq!(scrolled(&app, scroll), 24.0, "{name}: scrolls on");
        }
    }

    /// A flick whose finger lifts as another lands, in the same frame,
    /// flings as fast as one lifted alone: its end is on its way, so its
    /// drag is not lost.
    ///
    /// Wrong-answer: a touch drag is lost once its finger is no longer
    /// down, as a touch starts, so the flick is forgotten before its end
    /// comes, and doesn't fling.
    /// Ruled-out-by: the flick lifted as touch 2 lands flings at the speed
    /// of the one lifted alone.
    /// Wrong-answer: a touch that starts under the drag's id this frame
    /// always loses the drag, even as that id just lifted.
    /// Ruled-out-by: the flick lifted as a touch lands under its own id,
    /// as Android numbers each gesture's first finger, flings all the
    /// same. `Touches` can't tell that from a new tap whose end never
    /// comes, and the end that may be on its way wins.
    #[test]
    fn a_flick_lifted_as_a_touch_lands_flings() {
        let flick = |lands: Option<u64>| {
            let mut app = app();
            let (scroll, button) = scroll(&mut app);
            paced(&mut app);
            start_touch(&mut app, 1);
            for _ in 0..3 {
                drag(&mut app, button, -20.0);
            }
            app.world_mut().write_message(TouchInput {
                phase: TouchPhase::Ended,
                position: Vec2::ZERO,
                window: Entity::PLACEHOLDER,
                force: None,
                id: 1,
            });
            if let Some(id) = lands {
                app.world_mut().write_message(TouchInput {
                    phase: TouchPhase::Started,
                    position: Vec2::ZERO,
                    window: Entity::PLACEHOLDER,
                    force: None,
                    id,
                });
            }
            end_drag_on(&mut app, button);
            fling_speed(&app, scroll)
        };
        let alone = flick(None);
        assert!(alone > 1000.0, "a flick: {alone}");
        assert_eq!(flick(Some(2)), alone, "another touch lands");
        assert_eq!(flick(Some(1)), alone, "a touch lands under its id");
    }

    /// A new touch leaves a scroll with no drag to forget untouched: it
    /// writes neither its drag nor its overscroll, so neither reads as
    /// changed.
    ///
    /// Wrong-answer: every scroll is reset as a touch starts, whether it
    /// was dragged or not, which is the same state but marked changed.
    /// Ruled-out-by: the ticks a resting scroll's drag and overscroll were
    /// last changed at stay where they were, while a drag moves the drag's.
    /// Wrong-answer: letting go of a caught fling keeps the touch that
    /// caught it, so the next touch finds it lost and resets the scroll.
    /// Ruled-out-by: the same ticks staying put after a fling is caught
    /// and let go.
    #[test]
    fn a_new_touch_leaves_a_resting_scroll_unchanged() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        app.update();
        let ticks = |app: &App, scroll: Entity| {
            let scroll = app.world().entity(scroll);
            (
                scroll.get_ref::<ScrollDrag>().unwrap().last_changed(),
                scroll.get_ref::<Overscroll>().unwrap().last_changed(),
            )
        };
        let resting = ticks(&app, scroll);
        start_touch(&mut app, 2);
        assert_eq!(ticks(&app, scroll), resting);
        drag(&mut app, button, 3.0);
        assert_ne!(ticks(&app, scroll).0, resting.0, "a drag writes the drag");

        // A fling caught and let go leaves the scroll resting too: the
        // touch that caught it is gone with it.
        let mut app = self::app();
        let (scroll, button) = self::scroll(&mut app);
        paced(&mut app);
        for _ in 0..3 {
            drag(&mut app, button, -20.0);
        }
        end_drag_on(&mut app, button);
        press(&mut app, button);
        release(&mut app, button);
        assert!(!app.world().entity(button).contains::<HeldByScroll>());
        app.update();
        let resting = ticks(&app, scroll);
        start_touch(&mut app, 2);
        assert_eq!(ticks(&app, scroll), resting, "caught and let go");
    }

    /// A drag lost while the scroll flings (one left dragging on as another
    /// lifted and flung it) is let go without the fling: as the next
    /// gesture starts, the scroll lets go of the control and flings on,
    /// and a press then catches it, holding off the control under it
    /// rather than pressing it. Picking sends a touch's press in the frame
    /// the touch starts: the press catches the fling all the same.
    ///
    /// Wrong-answer: the drag forgotten with all it holds, its fling too.
    /// Ruled-out-by: the scroll still flinging after the new touch, and
    /// the control the press lands on held off, not pressed.
    /// Wrong-answer: the press catches the fling before the lost drag is
    /// forgotten, which then lets go of the control just caught.
    /// Ruled-out-by: the touch and its press in one frame, leaving the
    /// control held off.
    #[test]
    fn a_new_touch_keeps_a_fling_for_it_to_catch() {
        let lose_a_drag_while_flinging = |app: &mut App| {
            let (scroll, button) = scroll(app);
            paced(app);
            for _ in 0..3 {
                drag(app, button, -10.0);
            }
            end_drag_on(app, button);
            // A drag still going on is lost.
            for _ in 0..3 {
                drag(app, button, -10.0);
            }
            assert!(fling_speed(app, scroll) > 0.0);
            assert!(app.world().entity(button).contains::<HeldByScroll>());
            (scroll, button)
        };

        let mut app = app();
        let (scroll, button) = lose_a_drag_while_flinging(&mut app);
        start_touch(&mut app, 3);
        assert!(fling_speed(&app, scroll) > 0.0, "still flinging");
        let control = app.world().entity(button);
        assert!(!control.contains::<HeldByScroll>(), "the lost drag lets go");
        press(&mut app, button);
        assert_eq!(fling_speed(&app, scroll), 0.0, "caught");
        let control = app.world().entity(button);
        assert!(control.contains::<HeldByScroll>(), "held off");
        assert!(!control.contains::<Pressed>(), "not pressed");

        // The touch and its press in one frame, as picking sends them.
        let mut app = self::app();
        let (scroll, button) = lose_a_drag_while_flinging(&mut app);
        app.world_mut().write_message(TouchInput {
            phase: TouchPhase::Started,
            position: Vec2::ZERO,
            window: Entity::PLACEHOLDER,
            force: None,
            id: 3,
        });
        press(&mut app, button);
        assert_eq!(fling_speed(&app, scroll), 0.0, "caught");
        let control = app.world().entity(button);
        assert!(control.contains::<HeldByScroll>(), "held off");
        assert!(!control.contains::<Pressed>(), "not pressed");
    }

    // One pointer per drag: each area follows the finger that started its
    // drag, and only that one.

    /// Touch `id`.
    fn touch_n(id: u64) -> bevy::picking::events::Pointer {
        pointer(PointerId::Touch(id))
    }

    fn press_with(app: &mut App, pointer: bevy::picking::events::Pointer, on: Entity) {
        pick(
            app,
            PointerPress {
                entity: on,
                pointer,
                button: bevy::picking::pointer::PointerButton::Primary,
                hit: hit(),
                count: 1,
            },
        );
    }

    /// `pointer` lifts off `on`, as picking sends it: the click, then the
    /// release.
    fn lift_with(app: &mut App, pointer: bevy::picking::events::Pointer, on: Entity) {
        let primary = bevy::picking::pointer::PointerButton::Primary;
        app.world_mut().write_message(PointerClick {
            entity: on,
            pointer: pointer.clone(),
            button: primary,
            hit: hit(),
            duration: std::time::Duration::from_millis(80),
            count: 1,
        });
        app.world_mut().trigger(PointerClick {
            entity: on,
            pointer: pointer.clone(),
            button: primary,
            hit: hit(),
            duration: std::time::Duration::from_millis(80),
            count: 1,
        });
        pick(
            app,
            PointerRelease {
                entity: on,
                pointer,
                button: primary,
                hit: hit(),
            },
        );
    }

    /// Picking has `pointer`'s primary button down on `on`, as it does
    /// from a press until the release or cancel.
    fn down(app: &mut App, pointer: PointerId, on: Entity) {
        use bevy::picking::{events::PointerState, pointer::PointerButton};
        let location = self::pointer(pointer).location();
        app.world_mut()
            .get_resource_or_init::<PointerState>()
            .get_mut(pointer, PointerButton::Primary)
            .pressing
            .insert(on, (location, bevy::platform::time::Instant::now(), hit()));
    }

    /// Picking no longer has `pointer` down: it lifted, or was cancelled.
    fn up(app: &mut App, pointer: PointerId) {
        app.world_mut()
            .resource_mut::<bevy::picking::events::PointerState>()
            .clear(pointer);
    }

    /// A scroll 200 dp shorter than its content, with buttons A and B.
    fn two_buttons(app: &mut App) -> (Entity, Entity, Entity) {
        app.world_mut().commands().spawn_scene(bsn! {
            @Scroll
            Children [ @plain_button("A") -- @plain_button("B") ]
        });
        app.update();
        app.update();
        let world = app.world_mut();
        let scroll = world
            .query_filtered::<Entity, With<Scroll>>()
            .single(world)
            .unwrap();
        let mut node = world.get_mut::<ComputedNode>(scroll).unwrap();
        node.size = Vec2::new(200.0, 200.0);
        node.content_size = Vec2::new(200.0, 400.0);
        node.inverse_scale_factor = 1.0;
        let children = world.get::<Children>(scroll).unwrap();
        (scroll, children[0], children[1])
    }

    fn held(app: &App, control: Entity) -> bool {
        app.world().entity(control).contains::<HeldByScroll>()
    }

    /// A second finger on a scroll another drags neither scrolls it nor,
    /// lifting, ends the first one's drag.
    ///
    /// Wrong-answer: every finger's moves scroll it, adding up.
    /// Ruled-out-by: the second finger's 30 dp leave it at the first's 20.
    /// Wrong-answer: the latest finger to move drives it.
    /// Ruled-out-by: the same 20.
    /// Wrong-answer: any finger's end ends the drag.
    /// Ruled-out-by: after the second finger's end, A still held and the
    /// first finger's 5 dp scrolling at once, with no slop to pass again.
    #[test]
    fn a_second_finger_neither_adds_to_nor_ends_a_drag() {
        let mut app = app();
        let (scroll, a, b) = two_buttons(&mut app);
        drag_with(&mut app, touch_n(1), a, Vec2::new(0.0, -20.0));
        assert_eq!(scrolled(&app, scroll), 20.0);
        drag_with(&mut app, touch_n(2), b, Vec2::new(0.0, -30.0));
        assert_eq!(scrolled(&app, scroll), 20.0, "the second finger's moves");
        end_drag_with(&mut app, touch_n(2), b);
        assert!(held(&app, a), "the first finger's drag goes on");
        drag_with(&mut app, touch_n(1), a, Vec2::new(0.0, -5.0));
        assert_eq!(scrolled(&app, scroll), 25.0, "still scrolling");
        end_drag_with(&mut app, touch_n(1), a);
        assert!(!held(&app, a));
    }

    /// The finger driving a drag lifts while another is still down on the
    /// scroll: that one carries the drag on from there, as Android's and
    /// iOS's lists do. Nothing flings, the first finger's control is let
    /// go, and the drag's speed is the new finger's alone.
    ///
    /// Wrong-answer: the first finger's lift ends the drag, flinging.
    /// Ruled-out-by: no fling, though it flicked, beside the same flick
    /// with no other finger down, which flings.
    /// Wrong-answer: the drag ends, and the other finger starts a new one.
    /// Ruled-out-by: its 5 dp scroll at once, short of the slop.
    /// Wrong-answer: the drag hands over with the first finger's speed.
    /// Ruled-out-by: the second finger, lifted without moving fast, doesn't
    /// fling.
    #[test]
    fn a_finger_left_on_a_scroll_carries_its_drag_on() {
        let flick = |app: &mut App, a: Entity| {
            paced(app);
            down(app, PointerId::Touch(1), a);
            for _ in 0..3 {
                drag_with(app, touch_n(1), a, Vec2::new(0.0, -20.0));
            }
            up(app, PointerId::Touch(1));
            end_drag_with(app, touch_n(1), a);
        };
        let mut app = app();
        let (scroll, a, _) = two_buttons(&mut app);
        flick(&mut app, a);
        assert!(fling_speed(&app, scroll) > 1000.0, "alone, it flings");

        let mut app = self::app();
        let (scroll, a, b) = two_buttons(&mut app);
        down(&mut app, PointerId::Touch(2), b);
        flick(&mut app, a);
        assert_eq!(fling_speed(&app, scroll), 0.0, "handed over");
        assert!(!held(&app, a), "the first finger's control is let go");
        let at = scrolled(&app, scroll);
        drag_with(&mut app, touch_n(2), b, Vec2::new(0.0, -5.0));
        assert_eq!(scrolled(&app, scroll), at + 5.0, "carried on");
        assert!(held(&app, b), "the scroll has the second finger's gesture");
        up(&mut app, PointerId::Touch(2));
        end_drag_with(&mut app, touch_n(2), b);
        assert_eq!(fling_speed(&app, scroll), 0.0, "its own speed");
        assert!(!held(&app, b));
        assert_eq!(activated(&app), 0);
    }

    /// A finger landing on a list another finger is scrolling presses
    /// nothing, as on a phone: the control under it is held off until it
    /// lifts, and then let go without activating. Landing before the list
    /// took the drag, it presses as usual.
    ///
    /// Wrong-answer: a second finger presses and taps as if alone.
    /// Ruled-out-by: B not pressed, held, and not activated as it lifts.
    /// Wrong-answer: the held control stays held once its finger lifts.
    /// Ruled-out-by: B let go and enabled after the lift.
    /// Wrong-answer: a finger's lift lets go of the control under it, held
    /// or not by another finger too.
    /// Ruled-out-by: A, the drag's, still held after a third finger on it
    /// lifts.
    /// Wrong-answer: any finger on a dragged area is held off.
    /// Ruled-out-by: B pressed while the first drag is within the slop.
    #[test]
    fn a_finger_landing_on_a_scrolling_list_presses_nothing() {
        let mut app = app();
        let (_, a, b) = two_buttons(&mut app);
        drag_with(&mut app, touch_n(1), a, Vec2::new(0.0, -20.0));
        press_with(&mut app, touch_n(2), b);
        let control = app.world().entity(b);
        assert!(!control.contains::<Pressed>(), "not pressed");
        assert!(control.contains::<HeldByScroll>(), "held off");
        lift_with(&mut app, touch_n(2), b);
        end_touch(&mut app, 2);
        assert_eq!(activated(&app), 0, "not activated");
        let control = app.world().entity(b);
        assert!(!control.contains::<HeldByScroll>() && !control.contains::<InteractionDisabled>());
        assert!(held(&app, a), "the first finger's drag goes on");
        // A finger on the control the drag holds, lifting, leaves it held.
        press_with(&mut app, touch_n(3), a);
        lift_with(&mut app, touch_n(3), a);
        assert!(held(&app, a), "still held by the drag");

        // The control: the first finger is still within the slop.
        let mut app = self::app();
        let (_, a, b) = two_buttons(&mut app);
        drag_with(&mut app, touch_n(1), a, Vec2::new(0.0, -3.0));
        press_with(&mut app, touch_n(2), b);
        assert!(app.world().entity(b).contains::<Pressed>(), "pressed");
    }

    /// A touch catching a fling while a drag is still under way (one
    /// finger flung the scroll and lifted, another drags on) stops the
    /// fling but leaves the drag its finger and its held control: each
    /// control is let go as its own finger lifts.
    ///
    /// Wrong-answer: the catch takes the drag over, its control and its
    /// finger in place of the drag's.
    /// Ruled-out-by: A, the dragging finger's, let go as that finger ends,
    /// not left held for good; B, the catcher's, let go as it lifts, while
    /// A stays held.
    #[test]
    fn a_catch_leaves_a_drag_under_way_its_control() {
        let mut app = app();
        let (scroll, a, b) = two_buttons(&mut app);
        paced(&mut app);
        for _ in 0..3 {
            drag(&mut app, a, -20.0);
        }
        end_drag_on(&mut app, a);
        // A drag still going on as the scroll flings.
        for _ in 0..3 {
            drag(&mut app, a, -10.0);
        }
        assert!(fling_speed(&app, scroll) > 0.0);
        assert!(held(&app, a));

        press_with(&mut app, touch_n(2), b);
        assert_eq!(fling_speed(&app, scroll), 0.0, "caught");
        assert!(held(&app, b), "the catcher's control held off");
        lift_with(&mut app, touch_n(2), b);
        assert!(!held(&app, b), "let go as the catcher lifts");
        assert!(held(&app, a), "the drag's still held");
        end_drag_on(&mut app, a);
        assert!(!held(&app, a), "let go as the drag ends");
    }

    /// A drag ends by its pointer's end or cancel wherever picking sends
    /// it: to a target the drag no longer has under the scroll (a row
    /// rebuilt or despawned mid-drag), the mouse's included, which is
    /// never found lost. Another pointer's end there leaves it.
    ///
    /// Wrong-answer: a drag ends only by an end sent inside its area.
    /// Ruled-out-by: the mouse's end elsewhere letting A go, and the
    /// touch's cancel elsewhere too.
    /// Wrong-answer: any end elsewhere ends it.
    /// Ruled-out-by: touch 2's end elsewhere leaving A held.
    #[test]
    fn a_drag_ends_by_its_pointer_wherever_the_end_goes() {
        let mut app = app();
        let (_, a, _) = two_buttons(&mut app);
        let elsewhere = app.world_mut().spawn(Node::default()).id();
        drag_with(&mut app, mouse(), a, Vec2::new(0.0, -20.0));
        end_drag_with(&mut app, touch_n(2), elsewhere);
        assert!(held(&app, a), "another pointer's end");
        end_drag_with(&mut app, mouse(), elsewhere);
        assert!(!held(&app, a), "the mouse's end, elsewhere");

        drag_with(&mut app, touch_n(1), a, Vec2::new(0.0, -20.0));
        assert!(held(&app, a));
        pick(
            &mut app,
            PointerCancel {
                entity: elsewhere,
                pointer: touch_n(1),
                hit: hit(),
            },
        );
        assert!(!held(&app, a), "the touch's cancel, elsewhere");

        // A swipe: it ends, and turns the page.
        let mut app = self::app();
        let (_, pager, button) = paged(&mut app);
        let elsewhere = app.world_mut().spawn(Node::default()).id();
        drag_with(&mut app, mouse(), button, Vec2::new(-60.0, 0.0));
        end_drag_with(&mut app, mouse(), elsewhere);
        assert!(!held(&app, button), "the swipe's end, elsewhere");
        assert_eq!(page(&app, pager), 2);
    }

    /// A drag whose pointer picking no longer has down is let go, though
    /// no end or cancel reached the scroll: picking sends a cancel only to
    /// what the pointer hovers, and a custom pointer is never found lost.
    ///
    /// Wrong-answer: a drag waits for its end or cancel.
    /// Ruled-out-by: A let go once picking has the pointer up, with no
    /// event since; held while picking has it down.
    #[test]
    fn a_drag_picking_no_longer_has_down_is_let_go() {
        let custom = PointerId::Custom(bevy::asset::uuid::Uuid::from_u128(7));
        let mut app = app();
        let (_, a, _) = two_buttons(&mut app);
        down(&mut app, custom, a);
        drag_with(&mut app, pointer(custom), a, Vec2::new(0.0, -20.0));
        app.update();
        assert!(held(&app, a), "down");
        up(&mut app, custom);
        app.update();
        assert!(!held(&app, a), "up");

        // A swipe: let go, turning nothing.
        let mut app = self::app();
        let (_, pager, button) = paged(&mut app);
        down(&mut app, custom, button);
        drag_with(&mut app, pointer(custom), button, Vec2::new(-60.0, 0.0));
        app.update();
        assert!(held(&app, button), "a swipe, down");
        up(&mut app, custom);
        app.update();
        assert!(!held(&app, button), "a swipe, up");
        assert_eq!(page(&app, pager), 1, "as a cancel: no page turned");
    }

    /// The swipe area's pager page and how far its drag has gone.
    fn swiped(app: &mut App) -> Vec2 {
        let world = app.world_mut();
        world
            .query::<&crate::headless::PageSwipe>()
            .single(world)
            .unwrap()
            .travelled()
    }

    /// A second finger on a paged list another swipes neither moves the
    /// swipe nor, lifting, ends it.
    ///
    /// Wrong-answer: both fingers' moves add up.
    /// Ruled-out-by: the swipe at the first finger's -60 after the
    /// second's -60.
    /// Wrong-answer: any finger's end ends the swipe.
    /// Ruled-out-by: no page turned as the second finger ends, and the
    /// page turned as the first does.
    #[test]
    fn a_second_finger_neither_adds_to_nor_ends_a_swipe() {
        let mut app = app();
        let (_, pager, button) = paged(&mut app);
        lose_a_swipe(&mut app, button, -60.0);
        drag_with(&mut app, touch_n(2), button, Vec2::new(-60.0, 0.0));
        assert_eq!(swiped(&mut app), Vec2::new(-60.0, 0.0));
        end_drag_with(&mut app, touch_n(2), button);
        assert_eq!(page(&app, pager), 1, "the second finger's end");
        assert!(held(&app, button), "the swipe goes on");
        end_drag_on(&mut app, button);
        assert_eq!(page(&app, pager), 2, "the first finger's end");
    }

    /// The finger swiping lifts while another is still down on the area:
    /// that one carries the swipe on, as a phone's pages do. No page turns
    /// as the first lifts, and the swipe's speed is the new finger's.
    ///
    /// Wrong-answer: the first finger's lift ends the swipe.
    /// Ruled-out-by: the page that turns as it lifts alone stays put.
    /// Wrong-answer: the swipe hands over with the first finger's speed,
    /// a flick.
    /// Ruled-out-by: the second finger, back to -40 dp (short of the 48 to
    /// turn) and lifted slowly, turns nothing; and its first move, with
    /// nothing to measure it from, leaves the speed at nothing.
    #[test]
    fn a_finger_left_on_a_swipe_carries_it_on() {
        let swipe = |app: &mut App, button: Entity| {
            paced(app);
            down(app, PointerId::Touch(1), button);
            lose_a_swipe(app, button, -60.0);
            up(app, PointerId::Touch(1));
            end_drag_on(app, button);
        };
        let mut app = app();
        let (_, pager, button) = paged(&mut app);
        swipe(&mut app, button);
        assert_eq!(page(&app, pager), 2, "alone, it turns");

        let mut app = self::app();
        let (_, pager, button) = paged(&mut app);
        down(&mut app, PointerId::Touch(2), button);
        swipe(&mut app, button);
        assert_eq!(page(&app, pager), 1, "handed over");
        assert_eq!(swiped(&mut app), Vec2::new(-60.0, 0.0));
        drag_with(&mut app, touch_n(2), button, Vec2::new(20.0, 0.0));
        assert_eq!(swiped(&mut app), Vec2::new(-40.0, 0.0), "carried on");
        let world = app.world_mut();
        let velocity = world
            .query::<&crate::headless::PageSwipe>()
            .single(world)
            .unwrap()
            .velocity();
        assert_eq!(velocity, Vec2::ZERO, "one move of its own: no speed yet");
        up(&mut app, PointerId::Touch(2));
        end_drag_with(&mut app, touch_n(2), button);
        assert_eq!(page(&app, pager), 1, "its own speed: no flick");
        assert!(!held(&app, button));
    }

    /// A finger landing on an area another finger swipes presses nothing:
    /// the control under it is held off until it lifts.
    ///
    /// Wrong-answer: a second finger presses and taps as if alone.
    /// Ruled-out-by: B not pressed, and not activated as it lifts.
    #[test]
    fn a_finger_landing_on_a_swipe_presses_nothing() {
        use crate::headless::{PageSwipe, Pager};
        let mut app = app();
        app.world_mut().commands().spawn_scene(bsn! {
            PageSwipe
            Pager { pages: 3 }
            Node
            Children [ @plain_button("A") -- @plain_button("B") ]
        });
        app.update();
        let world = app.world_mut();
        let area = world
            .query_filtered::<Entity, With<PageSwipe>>()
            .single(world)
            .unwrap();
        let children = world.get::<Children>(area).unwrap();
        let (a, b) = (children[0], children[1]);
        drag_with(&mut app, touch_n(1), a, Vec2::new(-30.0, 0.0));
        assert!(held(&app, a));
        press_with(&mut app, touch_n(2), b);
        assert!(!app.world().entity(b).contains::<Pressed>(), "not pressed");
        lift_with(&mut app, touch_n(2), b);
        end_touch(&mut app, 2);
        assert_eq!(activated(&app), 0, "not activated");
        assert!(!held(&app, b));
        assert!(held(&app, a), "the swipe goes on");
    }

    /// A second finger on an area that has the gesture is part of it: the
    /// area around doesn't take that finger's drag either, though it never
    /// saw the first finger's (taken at its first move).
    ///
    /// Wrong-answer: an area ignores a second finger's drag and lets it
    /// go on to the area around.
    /// Ruled-out-by: the swipe around a scrolled list turning no page for
    /// the second finger's swipe, and the scroll around a swiped area not
    /// scrolling for the second finger's drag up.
    #[test]
    fn a_second_finger_goes_no_further_than_the_area_with_the_gesture() {
        use crate::headless::{PageSwipe, Pager};
        let mut app = app();
        app.world_mut().commands().spawn_scene(bsn! {
            PageSwipe
            Pager { pages: 2 }
            Node
            Children [
                @Scroll
                Children [ @plain_button("ROW") ]
            ]
        });
        app.update();
        let world = app.world_mut();
        let scroll = world
            .query_filtered::<Entity, With<Scroll>>()
            .single(world)
            .unwrap();
        let pager = world
            .query_filtered::<Entity, With<Pager>>()
            .single(world)
            .unwrap();
        let button = world
            .query_filtered::<Entity, With<Button>>()
            .single(world)
            .unwrap();
        let mut node = world.get_mut::<ComputedNode>(scroll).unwrap();
        node.size = Vec2::new(200.0, 200.0);
        node.content_size = Vec2::new(200.0, 400.0);
        node.inverse_scale_factor = 1.0;
        drag_with(&mut app, touch_n(1), button, Vec2::new(0.0, -20.0));
        drag_with(&mut app, touch_n(2), button, Vec2::new(-30.0, 0.0));
        drag_with(&mut app, touch_n(2), button, Vec2::new(-30.0, 0.0));
        end_drag_with(&mut app, touch_n(2), button);
        assert_eq!(page(&app, pager), 0, "no page turned");

        let mut app = self::app();
        let (scroll, _, button) = paged(&mut app);
        drag_with(&mut app, touch_n(1), button, Vec2::new(-30.0, 0.0));
        drag_with(&mut app, touch_n(2), button, Vec2::new(0.0, -30.0));
        assert_eq!(scrolled(&app, scroll), 0.0, "not scrolled");
    }

    /// Tests through picking's own `pointer_events` (its
    /// `InteractionPlugin`), fed real pointer input and hits: presses,
    /// drags, releases, drag ends, cancels and `PointerState` all come
    /// from picking, in picking's order.
    mod picked {
        use std::collections::HashMap;

        use bevy::{
            camera::NormalizedRenderTarget,
            picking::{
                InteractionPlugin,
                backend::{HitData, PointerHits},
                pointer::{Location, PointerAction, PointerButton, PointerInput},
            },
        };

        use super::*;
        use crate::headless::{PageSwipe, Pager};

        /// What a finger does in a frame.
        #[derive(Clone, Copy)]
        pub(super) enum Act {
            /// Lands on an entity, which it hovers from then on.
            Down(Entity),
            /// Moves by this many pixels.
            Move(Vec2),
            Up,
            /// The platform cancels it.
            Cancel,
            /// Presses this button on an entity, which it hovers from
            /// then on: `Down` is the primary's.
            Press(PointerButton, Entity),
            /// Lets go of this button: `Up` is the primary's.
            Release(PointerButton),
            /// Hovers nothing from now on, with no input of its own: what
            /// was under it moved away.
            Away,
        }
        use Act::*;

        pub(super) fn dx(x: f32) -> Act {
            Move(Vec2::new(x, 0.0))
        }

        pub(super) fn dy(y: f32) -> Act {
            Move(Vec2::new(0.0, y))
        }

        /// Custom pointer `n`: a finger the platform never loses.
        pub(super) fn finger(n: u128) -> PointerId {
            PointerId::Custom(bevy::asset::uuid::Uuid::from_u128(n))
        }

        /// The fingers on the screen: where each is, and what it hovers.
        pub(super) struct Fingers(HashMap<PointerId, (Vec2, Option<Entity>)>);

        impl Fingers {
            /// Spawns the pointers `ids`, as picking's input plugins do.
            pub fn new(app: &mut App, ids: &[PointerId]) -> Fingers {
                for &id in ids {
                    app.world_mut().spawn(id);
                }
                Fingers(HashMap::new())
            }

            /// One frame of input: what each finger does, in order.
            pub fn frame(&mut self, app: &mut App, acts: &[(PointerId, Act)]) {
                let location = |position| Location {
                    target: NormalizedRenderTarget::None {
                        width: 400,
                        height: 800,
                    },
                    position,
                };
                let mut inputs = Vec::new();
                for &(id, act) in acts {
                    let action = match act {
                        Down(on) => {
                            self.0.insert(id, (Vec2::ZERO, Some(on)));
                            PointerAction::Press(PointerButton::Primary)
                        }
                        Press(button, on) => {
                            // Another of its buttons may be down: it stays
                            // where it is.
                            self.0.entry(id).or_insert((Vec2::ZERO, None)).1 = Some(on);
                            PointerAction::Press(button)
                        }
                        Release(button) => PointerAction::Release(button),
                        Move(delta) => {
                            self.0.get_mut(&id).unwrap().0 += delta;
                            PointerAction::Move { delta }
                        }
                        Up => PointerAction::Release(PointerButton::Primary),
                        Cancel => PointerAction::Cancel,
                        Away => {
                            self.0.get_mut(&id).unwrap().1 = None;
                            continue;
                        }
                    };
                    inputs.push(PointerInput::new(id, location(self.0[&id].0), action));
                    // A touch is in bevy's `Touches` too, from the same
                    // input.
                    if let PointerId::Touch(touch) = id {
                        let phase = match act {
                            Down(_) | Press(..) => TouchPhase::Started,
                            Move(_) => TouchPhase::Moved,
                            Up | Release(_) => TouchPhase::Ended,
                            Cancel => TouchPhase::Canceled,
                            Away => unreachable!("no input"),
                        };
                        app.world_mut().write_message(TouchInput {
                            phase,
                            position: self.0[&id].0,
                            window: Entity::PLACEHOLDER,
                            force: None,
                            id: touch,
                        });
                    }
                }
                for (&id, &(_, on)) in &self.0 {
                    let Some(on) = on else {
                        continue;
                    };
                    let hit = HitData::new(Entity::PLACEHOLDER, 0.0, None, None);
                    app.world_mut()
                        .write_message(PointerHits::new(id, vec![(on, hit)], 0.0));
                }
                for input in inputs {
                    app.world_mut().write_message(input);
                }
                app.update();
                for &(id, act) in acts {
                    if matches!(act, Up | Cancel) {
                        self.0.remove(&id);
                    }
                }
            }
        }

        /// The tests' app, with picking's pointer events.
        pub(super) fn app() -> App {
            let mut app = super::app();
            app.add_plugins(InteractionPlugin);
            app
        }

        fn swipe(app: &App, area: Entity) -> &PageSwipe {
            app.world().get::<PageSwipe>(area).unwrap()
        }

        /// The finger the drag follows lifting before the drag picks its
        /// way, the finger left carries it on from where that one is: its
        /// own drag picks the way.
        ///
        /// Wrong-answer: the drag hands over keeping how far the first
        /// finger went, the second finger's way decided by both.
        /// Ruled-out-by: the first finger goes 7 dp sideways (within the
        /// 8 dp slop) and lifts, and the second's drag straight down
        /// scrolls the list, rather than going sideways at its fourth dp.
        #[test]
        fn a_drag_handed_over_before_it_picks_its_way_starts_afresh() {
            let mut app = app();
            let (scroll, a, b) = two_buttons(&mut app);
            let (f1, f2) = (finger(1), finger(2));
            let mut fingers = Fingers::new(&mut app, &[f1, f2]);
            fingers.frame(&mut app, &[(f1, Down(a)), (f2, Down(b))]);
            fingers.frame(&mut app, &[(f1, dx(7.0))]);
            fingers.frame(&mut app, &[(f1, Up)]);
            for _ in 0..12 {
                fingers.frame(&mut app, &[(f2, dy(-1.0))]);
            }
            // From its eighth dp, where it passes the slop.
            assert_eq!(scrolled(&app, scroll), 5.0, "scrolled");
        }

        /// The same for a swipe: the finger left picks the way.
        ///
        /// Wrong-answer: as for a scroll, the way decided by both fingers.
        /// Ruled-out-by: the second finger's drag straight down, after the
        /// first went 7 dp sideways, scrolls the list around the area, and
        /// the swipe doesn't take it.
        #[test]
        fn a_swipe_handed_over_before_it_picks_its_way_starts_afresh() {
            let mut app = app();
            let (scroll, _, button) = paged(&mut app);
            let area = app
                .world_mut()
                .query_filtered::<Entity, With<PageSwipe>>()
                .single(app.world())
                .unwrap();
            let (f1, f2) = (finger(1), finger(2));
            let mut fingers = Fingers::new(&mut app, &[f1, f2]);
            fingers.frame(&mut app, &[(f1, Down(button)), (f2, Down(area))]);
            fingers.frame(&mut app, &[(f1, dx(-7.0))]);
            fingers.frame(&mut app, &[(f1, Up)]);
            for _ in 0..12 {
                fingers.frame(&mut app, &[(f2, dy(-1.0))]);
            }
            assert_eq!(swipe(&app, area).sideways(), Some(false));
            assert_eq!(scrolled(&app, scroll), 5.0, "the list scrolls");
        }

        /// A paged area holding a header button and a list with a row in
        /// it, on page 1 of 3: the area, its pager, the header, the list
        /// and the row.
        fn paged_list(app: &mut App) -> (Entity, Entity, Entity, Entity, Entity) {
            app.world_mut().commands().spawn_scene(bsn! {
                PageSwipe
                Node
                Children [
                    Pager { page: 1, pages: 3 }
                    --
                    @plain_button("HEADER")
                    --
                    @Scroll
                    Children [ @plain_button("ROW") ]
                ]
            });
            app.update();
            app.update();
            let world = app.world_mut();
            let area = world
                .query_filtered::<Entity, With<PageSwipe>>()
                .single(world)
                .unwrap();
            let pager = world
                .query_filtered::<Entity, With<Pager>>()
                .single(world)
                .unwrap();
            let list = world
                .query_filtered::<Entity, With<Scroll>>()
                .single(world)
                .unwrap();
            let header = world.get::<Children>(area).unwrap()[1];
            let row = world.get::<Children>(list).unwrap()[0];
            let mut node = world.get_mut::<ComputedNode>(list).unwrap();
            node.size = Vec2::new(200.0, 200.0);
            node.content_size = Vec2::new(200.0, 400.0);
            node.inverse_scale_factor = 1.0;
            (area, pager, header, list, row)
        }

        /// While a swipe has the gesture, a second finger on a list in it
        /// is part of the swipe: the list doesn't take it, and once the
        /// first finger lifts, it swipes on.
        ///
        /// Wrong-answer: the list, following no finger, takes the second
        /// one's drag as its own.
        /// Ruled-out-by: the list not scrolling for its 30 dp up; and,
        /// handed the swipe, its 80 dp back to the right moving the swipe
        /// to +20 and turning the page back, not leaving it at -60 to turn
        /// on as it lifts.
        #[test]
        fn a_list_in_a_swiped_area_leaves_a_second_finger_to_the_swipe() {
            let mut app = app();
            let (area, pager, header, list, row) = paged_list(&mut app);
            let (f1, f2) = (finger(1), finger(2));
            let mut fingers = Fingers::new(&mut app, &[f1, f2]);
            fingers.frame(&mut app, &[(f1, Down(header))]);
            fingers.frame(&mut app, &[(f1, dx(-30.0))]);
            fingers.frame(&mut app, &[(f1, dx(-30.0))]);
            fingers.frame(&mut app, &[(f2, Down(row))]);
            fingers.frame(&mut app, &[(f2, dy(-30.0))]);
            assert_eq!(scrolled(&app, list), 0.0, "the list leaves it");
            fingers.frame(&mut app, &[(f1, Up)]);
            fingers.frame(&mut app, &[(f2, dx(40.0))]);
            fingers.frame(&mut app, &[(f2, dx(40.0))]);
            assert_eq!(swipe(&app, area).travelled().x, 20.0, "swiped on");
            fingers.frame(&mut app, &[(f2, Up)]);
            assert_eq!(page(&app, pager), 0, "turned back");
            assert_eq!(scrolled(&app, list), 0.0);
        }

        /// The same the other way round: while a list has the gesture, a
        /// second finger on a paged area in it is part of the list's
        /// gesture, and swipes nothing.
        ///
        /// Wrong-answer: the area, following no finger, takes the second
        /// one's swipe as its own.
        /// Ruled-out-by: the second finger's 60 dp to the left, which
        /// would turn the page alone, turning nothing, and leaving the
        /// area undecided.
        #[test]
        fn a_paged_area_in_a_scrolled_list_leaves_a_second_finger_to_the_list() {
            let mut app = app();
            app.world_mut().commands().spawn_scene(bsn! {
                @Scroll
                Children [
                    PageSwipe
                    Node
                    Children [
                        Pager { page: 1, pages: 3 }
                        --
                        @plain_button("ROW")
                    ]
                    --
                    @plain_button("BELOW")
                ]
            });
            app.update();
            app.update();
            let world = app.world_mut();
            let list = world
                .query_filtered::<Entity, With<Scroll>>()
                .single(world)
                .unwrap();
            let area = world
                .query_filtered::<Entity, With<PageSwipe>>()
                .single(world)
                .unwrap();
            let pager = world
                .query_filtered::<Entity, With<Pager>>()
                .single(world)
                .unwrap();
            let row = world.get::<Children>(area).unwrap()[1];
            let below = world.get::<Children>(list).unwrap()[1];
            let mut node = world.get_mut::<ComputedNode>(list).unwrap();
            node.size = Vec2::new(200.0, 200.0);
            node.content_size = Vec2::new(200.0, 400.0);
            node.inverse_scale_factor = 1.0;
            let (f1, f2) = (finger(1), finger(2));
            let mut fingers = Fingers::new(&mut app, &[f1, f2]);
            fingers.frame(&mut app, &[(f1, Down(below))]);
            fingers.frame(&mut app, &[(f1, dy(-30.0))]);
            fingers.frame(&mut app, &[(f2, Down(row))]);
            fingers.frame(&mut app, &[(f2, dx(-30.0))]);
            fingers.frame(&mut app, &[(f2, dx(-30.0))]);
            assert_eq!(swipe(&app, area).sideways(), None, "the area leaves it");
            fingers.frame(&mut app, &[(f2, Up)]);
            assert_eq!(page(&app, pager), 1, "no page turned");
            assert_eq!(scrolled(&app, list), 30.0);
        }

        /// An area's finger lifting doesn't hand the drag to a finger
        /// another area inside it has the gesture under: that finger's
        /// drags go to the other area, never to this one.
        ///
        /// Wrong-answer: the drag goes to the earliest finger down inside
        /// the area, whatever has its gesture.
        /// Ruled-out-by: the swipe, its finger lifted 60 dp to the left
        /// while a second finger scrolls the list in it, turning the page
        /// as it lifts, rather than waiting, frozen, for the second finger
        /// to lift; and the list scrolling on under the second finger.
        #[test]
        fn a_drag_is_not_handed_to_a_finger_another_area_has() {
            let mut app = app();
            let (_, pager, header, list, row) = paged_list(&mut app);
            let (f1, f2) = (finger(1), finger(2));
            let mut fingers = Fingers::new(&mut app, &[f1, f2]);
            fingers.frame(&mut app, &[(f2, Down(row))]);
            fingers.frame(&mut app, &[(f2, dy(-30.0))]);
            assert_eq!(scrolled(&app, list), 30.0);
            fingers.frame(&mut app, &[(f1, Down(header))]);
            fingers.frame(&mut app, &[(f1, dx(-30.0))]);
            fingers.frame(&mut app, &[(f1, dx(-30.0))]);
            fingers.frame(&mut app, &[(f1, Up)]);
            assert_eq!(page(&app, pager), 2, "turned as its finger lifts");
            fingers.frame(&mut app, &[(f2, dy(-10.0))]);
            assert_eq!(scrolled(&app, list), 40.0, "the list scrolls on");
        }

        /// A control two areas hold off is let go once neither does: one
        /// area's drag ending doesn't let go of a control another still
        /// holds, its finger still on it.
        ///
        /// Wrong-answer: each area lets go of what it held as its drag
        /// ends, whoever else holds it.
        /// Ruled-out-by: the list's drag ending as its finger lifts leaves
        /// the row the swipe inside it holds still held (and disabled),
        /// until the finger on the row lifts, which then doesn't tap it.
        #[test]
        fn a_control_two_areas_hold_is_let_go_once_neither_does() {
            let mut app = app();
            app.world_mut().commands().spawn_scene(bsn! {
                @Scroll
                Children [
                    PageSwipe
                    Node
                    Children [
                        Pager { page: 1, pages: 3 }
                        --
                        @plain_button("HEADER")
                        --
                        @plain_button("ROW")
                    ]
                    --
                    @plain_button("BELOW")
                ]
            });
            app.update();
            app.update();
            let world = app.world_mut();
            let list = world
                .query_filtered::<Entity, With<Scroll>>()
                .single(world)
                .unwrap();
            let area = world
                .query_filtered::<Entity, With<PageSwipe>>()
                .single(world)
                .unwrap();
            let (header, row) = {
                let children = world.get::<Children>(area).unwrap();
                (children[1], children[2])
            };
            let below = world.get::<Children>(list).unwrap()[1];
            let mut node = world.get_mut::<ComputedNode>(list).unwrap();
            node.size = Vec2::new(200.0, 200.0);
            node.content_size = Vec2::new(200.0, 400.0);
            node.inverse_scale_factor = 1.0;
            let (f1, f2, f3) = (finger(1), finger(2), finger(3));
            let mut fingers = Fingers::new(&mut app, &[f1, f2, f3]);
            // The swipe takes f1, then the list f3, beside it.
            fingers.frame(&mut app, &[(f1, Down(header))]);
            fingers.frame(&mut app, &[(f1, dx(-30.0))]);
            fingers.frame(&mut app, &[(f3, Down(below))]);
            fingers.frame(&mut app, &[(f3, dy(-30.0))]);
            assert_eq!(scrolled(&app, list), 30.0);
            // f2 lands on the row: both areas have the gesture over it.
            fingers.frame(&mut app, &[(f2, Down(row))]);
            assert!(held(&app, row));
            // The swipe goes to f2; the list's drag ends, f2 being the
            // swipe's.
            fingers.frame(&mut app, &[(f1, Up)]);
            fingers.frame(&mut app, &[(f3, Up)]);
            assert_eq!(swipe(&app, area).sideways(), Some(true));
            assert!(held(&app, row), "the swipe still holds it");
            assert!(app.world().entity(row).contains::<InteractionDisabled>());
            fingers.frame(&mut app, &[(f2, Up)]);
            assert!(!held(&app, row), "let go");
            assert_eq!(activated(&app), 0, "not tapped");
        }

        /// The touch a drag follows cancelled while another is down on
        /// the list: the other carries the drag on, as a lift would hand
        /// it, and the control under it stays held off.
        ///
        /// Wrong-answer: a touch cancelled, its drag is forgotten whole,
        /// letting go of every finger's control.
        /// Ruled-out-by: the second touch's 5 dp scrolling at once (not
        /// held back by the slop again), and B still held while it is down,
        /// then let go untapped as it lifts.
        #[test]
        fn a_cancelled_touch_hands_its_drag_over() {
            let mut app = app();
            let (scroll, a, b) = two_buttons(&mut app);
            let (t1, t2) = (PointerId::Touch(1), PointerId::Touch(2));
            let mut fingers = Fingers::new(&mut app, &[t1, t2]);
            fingers.frame(&mut app, &[(t1, Down(a))]);
            fingers.frame(&mut app, &[(t1, dy(-20.0))]);
            fingers.frame(&mut app, &[(t2, Down(b))]);
            assert!(held(&app, b));
            fingers.frame(&mut app, &[(t1, Cancel)]);
            assert!(held(&app, b), "the second touch's control");
            assert!(!held(&app, a), "the cancelled one's");
            fingers.frame(&mut app, &[(t2, dy(-5.0))]);
            assert_eq!(scrolled(&app, scroll), 25.0, "carried on");
            fingers.frame(&mut app, &[(t2, Up)]);
            assert!(!held(&app, b));
            assert_eq!(activated(&app), 0);
        }

        /// A finger the drag doesn't follow cancelled: the control it held
        /// off is let go then, untapped, and the drag goes on, for a touch
        /// (lost to the platform) as for any pointer picking cancels.
        ///
        /// Wrong-answer: only the finger followed is watched for a cancel,
        /// leaving the other's control held until the drag ends.
        /// Ruled-out-by: B let go as its finger is cancelled, with A still
        /// held and the list scrolling on.
        #[test]
        fn a_cancelled_second_finger_lets_go_of_its_control() {
            for second in [finger(2), PointerId::Touch(2)] {
                let mut app = app();
                let (scroll, a, b) = two_buttons(&mut app);
                let first = finger(1);
                let mut fingers = Fingers::new(&mut app, &[first, second]);
                fingers.frame(&mut app, &[(first, Down(a))]);
                fingers.frame(&mut app, &[(first, dy(-20.0))]);
                fingers.frame(&mut app, &[(second, Down(b))]);
                assert!(held(&app, b), "{second:?}: held");
                fingers.frame(&mut app, &[(second, Cancel)]);
                assert!(!held(&app, b), "{second:?}: let go");
                assert!(held(&app, a), "{second:?}: the drag's own");
                fingers.frame(&mut app, &[(first, dy(-5.0))]);
                assert_eq!(scrolled(&app, scroll), 25.0, "{second:?}: on");
                fingers.frame(&mut app, &[(first, Up)]);
                assert_eq!(activated(&app), 0, "{second:?}: nothing tapped");
            }
        }

        /// The same for a swipe: the touch left carries it on, and it
        /// turns the page as that touch lifts.
        ///
        /// Wrong-answer: the swipe forgotten as the touch is cancelled.
        /// Ruled-out-by: the second touch's 60 dp more to the left moving
        /// the swipe on from -60 to -120, and turning the page.
        #[test]
        fn a_cancelled_touch_hands_its_swipe_over() {
            let mut app = app();
            let (area, pager, header, _, row) = paged_list(&mut app);
            let (t1, t2) = (PointerId::Touch(1), PointerId::Touch(2));
            let mut fingers = Fingers::new(&mut app, &[t1, t2]);
            fingers.frame(&mut app, &[(t1, Down(header))]);
            fingers.frame(&mut app, &[(t1, dx(-30.0))]);
            fingers.frame(&mut app, &[(t1, dx(-30.0))]);
            fingers.frame(&mut app, &[(t2, Down(row))]);
            fingers.frame(&mut app, &[(t1, Cancel)]);
            assert_eq!(page(&app, pager), 1, "nothing turned");
            fingers.frame(&mut app, &[(t2, dx(-30.0))]);
            fingers.frame(&mut app, &[(t2, dx(-30.0))]);
            assert_eq!(swipe(&app, area).travelled().x, -120.0, "swiped on");
            fingers.frame(&mut app, &[(t2, Up)]);
            assert_eq!(page(&app, pager), 2);
            assert_eq!(activated(&app), 0);
        }

        /// The drag is handed to the finger left that landed first.
        ///
        /// Wrong-answer: the latest to land, or the lowest id.
        /// Ruled-out-by: finger 3, landed a frame before finger 2, carrying
        /// the drag on, its 5 dp scrolling and finger 2's not.
        #[test]
        fn the_finger_that_landed_first_takes_over() {
            let mut app = app();
            let (scroll, a, b) = two_buttons(&mut app);
            let (f1, f2, f3) = (finger(1), finger(2), finger(3));
            let mut fingers = Fingers::new(&mut app, &[f1, f2, f3]);
            fingers.frame(&mut app, &[(f1, Down(a))]);
            fingers.frame(&mut app, &[(f1, dy(-20.0))]);
            fingers.frame(&mut app, &[(f3, Down(b))]);
            fingers.frame(&mut app, &[(f2, Down(b))]);
            fingers.frame(&mut app, &[(f1, Up)]);
            fingers.frame(&mut app, &[(f2, dy(-5.0))]);
            assert_eq!(scrolled(&app, scroll), 20.0, "not finger 2");
            fingers.frame(&mut app, &[(f3, dy(-5.0))]);
            assert_eq!(scrolled(&app, scroll), 25.0, "finger 3");
        }

        /// Of two fingers that landed in one frame (picking stamps every
        /// press of a frame alike), the drag is handed to the same one
        /// whatever the order they came in: the lower id.
        ///
        /// Wrong-answer: the first found in picking's map of fingers, an
        /// order of hashing.
        /// Ruled-out-by: finger 2 carrying the drag on, its 5 dp
        /// scrolling and finger 3's not, with 3 and 2 landing in either
        /// order, and with ids that hash either side of each other.
        #[test]
        fn fingers_landing_together_take_over_in_a_fixed_order() {
            for (low, high) in [(2, 3), (5, 4), (9, 17), (40, 33)] {
                for swapped in [false, true] {
                    let mut app = app();
                    let (scroll, a, b) = two_buttons(&mut app);
                    let (f1, lo, hi) = (finger(1), finger(low.min(high)), finger(low.max(high)));
                    let mut fingers = Fingers::new(&mut app, &[f1, lo, hi]);
                    fingers.frame(&mut app, &[(f1, Down(a))]);
                    fingers.frame(&mut app, &[(f1, dy(-20.0))]);
                    let landing = if swapped {
                        [(hi, Down(b)), (lo, Down(b))]
                    } else {
                        [(lo, Down(b)), (hi, Down(b))]
                    };
                    fingers.frame(&mut app, &landing);
                    fingers.frame(&mut app, &[(f1, Up)]);
                    fingers.frame(&mut app, &[(hi, dy(-5.0))]);
                    assert_eq!(
                        scrolled(&app, scroll),
                        20.0,
                        "{low}, {high}: not {}",
                        low.max(high)
                    );
                    fingers.frame(&mut app, &[(lo, dy(-5.0))]);
                    assert_eq!(
                        scrolled(&app, scroll),
                        25.0,
                        "{low}, {high}: {}",
                        low.min(high)
                    );
                }
            }
        }

        /// A finger already down on a control in an area as the area takes
        /// the gesture is part of it: the control is held off, and its
        /// lift doesn't tap it. For a list and for a swipe.
        ///
        /// Wrong-answer: only fingers landing after the area takes the
        /// gesture are held.
        /// Ruled-out-by: B, pressed by the second finger before the first
        /// one's drag passed the slop, held as it does, and not tapped as
        /// the second finger lifts.
        #[test]
        fn a_finger_down_as_an_area_takes_the_gesture_taps_nothing() {
            let mut app = app();
            let (scroll, a, b) = two_buttons(&mut app);
            let (f1, f2) = (finger(1), finger(2));
            let mut fingers = Fingers::new(&mut app, &[f1, f2]);
            fingers.frame(&mut app, &[(f1, Down(a)), (f2, Down(b))]);
            assert!(app.world().entity(b).contains::<Pressed>());
            fingers.frame(&mut app, &[(f1, dy(-20.0))]);
            assert!(held(&app, b), "held as the list takes it");
            fingers.frame(&mut app, &[(f2, Up)]);
            assert_eq!(activated(&app), 0, "not tapped");
            assert!(!held(&app, b) && held(&app, a));
            assert_eq!(scrolled(&app, scroll), 20.0);

            let mut app = self::app();
            app.world_mut().commands().spawn_scene(bsn! {
                PageSwipe
                Pager { pages: 3 }
                Node
                Children [ @plain_button("A") -- @plain_button("B") ]
            });
            app.update();
            let world = app.world_mut();
            let area = world
                .query_filtered::<Entity, With<PageSwipe>>()
                .single(world)
                .unwrap();
            let (a, b) = {
                let children = world.get::<Children>(area).unwrap();
                (children[0], children[1])
            };
            let mut fingers = Fingers::new(&mut app, &[f1, f2]);
            fingers.frame(&mut app, &[(f1, Down(a)), (f2, Down(b))]);
            fingers.frame(&mut app, &[(f1, dx(-30.0))]);
            assert!(held(&app, b), "held as the swipe takes it");
            fingers.frame(&mut app, &[(f2, Up)]);
            assert_eq!(activated(&app), 0, "not tapped");
        }

        /// A finger down outside an area is no part of its gesture: its
        /// control isn't held off as the area takes the gesture, and the
        /// drag isn't handed to it.
        ///
        /// Wrong-answer: every finger picking has down counts, wherever it
        /// is.
        /// Ruled-out-by: the button outside the list not held as the list
        /// scrolls, and the list flinging as its finger lifts, not handed
        /// to the finger outside.
        #[test]
        fn a_finger_outside_an_area_is_no_part_of_its_gesture() {
            let mut app = app();
            let (scroll, a, _) = two_buttons(&mut app);
            app.world_mut()
                .commands()
                .spawn_scene(bsn! { @plain_button("OUTSIDE") });
            app.update();
            let outside = app
                .world_mut()
                .query_filtered::<Entity, (With<Button>, Without<ChildOf>)>()
                .single(app.world())
                .unwrap();
            paced(&mut app);
            let (f1, f2) = (finger(1), finger(2));
            let mut fingers = Fingers::new(&mut app, &[f1, f2]);
            fingers.frame(&mut app, &[(f2, Down(outside))]);
            fingers.frame(&mut app, &[(f1, Down(a))]);
            for _ in 0..3 {
                fingers.frame(&mut app, &[(f1, dy(-20.0))]);
            }
            assert!(!held(&app, outside), "not held");
            fingers.frame(&mut app, &[(f1, Up)]);
            assert!(fling_speed(&app, scroll) > 0.0, "flings");
        }

        /// A list, with a swipe with pages in it, a button on them, and a
        /// button below them: the list, the swipe, its pager, and the two
        /// buttons.
        fn pages_in_a_list(app: &mut App) -> (Entity, Entity, Entity, Entity, Entity) {
            app.world_mut().commands().spawn_scene(bsn! {
                @Scroll
                Children [
                    PageSwipe
                    Node
                    Children [
                        Pager { page: 1, pages: 3 }
                        --
                        @plain_button("ON THE PAGES")
                    ]
                    --
                    @plain_button("BELOW")
                ]
            });
            app.update();
            app.update();
            let world = app.world_mut();
            let list = world
                .query_filtered::<Entity, With<Scroll>>()
                .single(world)
                .unwrap();
            let area = world
                .query_filtered::<Entity, With<PageSwipe>>()
                .single(world)
                .unwrap();
            let pager = world
                .query_filtered::<Entity, With<Pager>>()
                .single(world)
                .unwrap();
            let on_pages = world.get::<Children>(area).unwrap()[1];
            let below = world.get::<Children>(list).unwrap()[1];
            let mut node = world.get_mut::<ComputedNode>(list).unwrap();
            node.size = Vec2::new(200.0, 200.0);
            node.content_size = Vec2::new(200.0, 400.0);
            node.inverse_scale_factor = 1.0;
            (list, area, pager, on_pages, below)
        }

        /// A game that takes a scroll's hold off a control mid-drag has its
        /// way until every finger the drag holds the control under lifts:
        /// a second finger landing on it doesn't hold it again. Once they
        /// have lifted, a new drag on it holds it as any.
        ///
        /// Wrong-answer: each new claim on the control holds it, so the
        /// second finger's holds it again and its release never reaches it.
        /// Ruled-out-by: the control unheld after the second finger lands.
        /// Wrong-answer: a control the game let go of is never held again.
        /// Ruled-out-by: the next drag holding it.
        #[test]
        fn a_hold_a_game_took_off_stays_off_for_the_drag() {
            let mut app = app();
            let (_, a, _) = two_buttons(&mut app);
            let (f1, f2, f3) = (finger(1), finger(2), finger(3));
            let mut fingers = Fingers::new(&mut app, &[f1, f2, f3]);
            fingers.frame(&mut app, &[(f1, Down(a))]);
            fingers.frame(&mut app, &[(f1, dy(-20.0))]);
            assert!(held(&app, a), "held");
            app.world_mut().entity_mut(a).remove::<HeldByScroll>();
            app.update();
            fingers.frame(&mut app, &[(f2, Down(a))]);
            assert!(!held(&app, a), "the game's way");
            fingers.frame(&mut app, &[(f1, Up), (f2, Up)]);
            fingers.frame(&mut app, &[(f3, Down(a))]);
            fingers.frame(&mut app, &[(f3, dy(-20.0))]);
            assert!(held(&app, a), "a new drag holds it");
        }

        /// A game that takes the hold off a control one area claims isn't
        /// overruled by another area claiming it: a list around a swipe
        /// that takes a second finger's gesture holds off the controls
        /// under every finger inside it, but not one the game let go of.
        ///
        /// Wrong-answer: an area holds each control it claims first, so the
        /// list holds again the control the swipe held and the game let go.
        /// Ruled-out-by: the button on the pages unheld once the list
        /// scrolls, beside the button below, which the list holds.
        #[test]
        fn a_hold_a_game_took_off_isnt_put_back_by_another_area() {
            let mut app = app();
            let (_, _, _, on_pages, below) = pages_in_a_list(&mut app);
            let (f1, f2) = (finger(1), finger(2));
            let mut fingers = Fingers::new(&mut app, &[f1, f2]);
            fingers.frame(&mut app, &[(f1, Down(on_pages))]);
            fingers.frame(&mut app, &[(f1, dx(-30.0))]);
            assert!(held(&app, on_pages), "held by the swipe");
            app.world_mut()
                .entity_mut(on_pages)
                .remove::<HeldByScroll>();
            app.update();
            fingers.frame(&mut app, &[(f2, Down(below))]);
            fingers.frame(&mut app, &[(f2, dy(-30.0))]);
            assert!(held(&app, below), "held by the list");
            assert!(!held(&app, on_pages), "the game's way");
        }

        /// A list's drag isn't handed to a finger on a swipe inside it that
        /// has the gesture: that finger is the swipe's, which carries its
        /// drag on with it as both areas' fingers lift in one frame. The
        /// list's fingers are seen to before the swipes', always.
        ///
        /// Wrong-answer: an area hands its drag to any finger left inside
        /// it that no other area has the gesture under yet, so the list,
        /// seen first, takes the finger the swipe was about to.
        /// Ruled-out-by: the list's drag ended and the swipe following the
        /// third finger, the page not turned by the first finger's lift.
        #[test]
        fn a_list_is_not_handed_a_finger_on_a_swipe_inside_it_with_the_gesture() {
            let mut app = app();
            let (list, area, pager, on_pages, below) = pages_in_a_list(&mut app);
            let (f1, f2, f3) = (finger(1), finger(2), finger(3));
            let mut fingers = Fingers::new(&mut app, &[f1, f2, f3]);
            fingers.frame(&mut app, &[(f1, Down(on_pages))]);
            fingers.frame(&mut app, &[(f1, dx(-30.0))]);
            fingers.frame(&mut app, &[(f2, Down(below))]);
            fingers.frame(&mut app, &[(f2, dy(-30.0))]);
            let gesture = |app: &App| {
                (
                    app.world().get::<ScrollDrag>(list).unwrap().gesture(),
                    swipe(app, area).gesture(),
                )
            };
            let (held_by_list, swiping) = gesture(&app);
            assert_eq!(held_by_list.map(|f| f.pointer), Some(f2), "the list");
            assert_eq!(swiping.map(|f| f.pointer), Some(f1), "the swipe");
            fingers.frame(&mut app, &[(f3, Down(on_pages))]);
            fingers.frame(&mut app, &[(f1, Up), (f2, Up)]);
            let (held_by_list, swiping) = gesture(&app);
            assert_eq!(held_by_list, None, "the list's drag ended");
            assert_eq!(swiping.map(|f| f.pointer), Some(f3), "the swipe's goes on");
            assert_eq!(page(&app, pager), 1, "nothing turned");
        }

        /// Two areas' fingers lifting in one frame: the outer area's drag
        /// isn't handed to a finger inside an inner area with the gesture,
        /// whichever area is seen to first, though that area only takes
        /// the finger in the same frame.
        ///
        /// Wrong-answer: each area asks what the others have the gesture
        /// under as it goes, so the outer one, seen first, finds the
        /// finger no area's yet.
        /// Ruled-out-by: the outer list ending as its finger lifts, not
        /// following the finger the inner list carries on with, whose 10 dp
        /// scroll the inner list alone.
        #[test]
        fn a_drag_is_not_handed_to_a_finger_an_inner_area_takes_in_the_frame() {
            for last in [false, true] {
                let mut app = app();
                app.world_mut().commands().spawn_scene(bsn! {
                    @Scroll
                    Children [
                        @Scroll
                        Children [ @plain_button("ROW 1") -- @plain_button("ROW 2") ]
                        --
                        @plain_button("BELOW")
                    ]
                });
                app.update();
                app.update();
                let world = app.world_mut();
                let below = world
                    .query_filtered::<(Entity, &ChildOf), With<Button>>()
                    .iter(world)
                    .map(|(button, _)| button)
                    .last()
                    .unwrap();
                let outer = world.get::<ChildOf>(below).unwrap().parent();
                let inner = world.get::<Children>(outer).unwrap()[0];
                // Either list seen to first: an entity taken out of its table
                // and put back goes last.
                let moved = if last { outer } else { inner };
                let drag = world.entity_mut(moved).take::<ScrollDrag>().unwrap();
                world.entity_mut(moved).insert(drag);
                for list in [outer, inner] {
                    let mut node = world.get_mut::<ComputedNode>(list).unwrap();
                    node.size = Vec2::new(200.0, 200.0);
                    node.content_size = Vec2::new(200.0, 400.0);
                    node.inverse_scale_factor = 1.0;
                }
                let rows = world.get::<Children>(inner).unwrap().to_vec();
                assert!(world.get::<Scroll>(inner).is_some() && rows.len() == 2);
                let (f1, f2, f3) = (finger(1), finger(2), finger(3));
                let mut fingers = Fingers::new(&mut app, &[f1, f2, f3]);
                fingers.frame(&mut app, &[(f1, Down(rows[0]))]);
                fingers.frame(&mut app, &[(f1, dy(-30.0))]);
                fingers.frame(&mut app, &[(f2, Down(below))]);
                fingers.frame(&mut app, &[(f2, dy(-30.0))]);
                assert_eq!((scrolled(&app, inner), scrolled(&app, outer)), (30.0, 30.0));
                fingers.frame(&mut app, &[(f3, Down(rows[1]))]);
                fingers.frame(&mut app, &[(f1, Up), (f2, Up)]);
                let followed =
                    |app: &App, list| app.world().get::<ScrollDrag>(list).unwrap().grip.followed();
                assert_eq!(followed(&app, outer), None, "the outer list's drag ended");
                assert_eq!(
                    followed(&app, inner).map(|finger| finger.pointer),
                    Some(f3),
                    "the inner one's goes on"
                );
                fingers.frame(&mut app, &[(f3, dy(-10.0))]);
                assert_eq!((scrolled(&app, inner), scrolled(&app, outer)), (40.0, 30.0));
            }
        }

        /// Each of the mouse's other buttons, which picking reports drags
        /// for as for the primary.
        const OTHER_BUTTONS: [PointerButton; 2] = [PointerButton::Secondary, PointerButton::Middle];

        /// A drag of the mouse's `button` pressed on `on`: four moves of
        /// `by`. The button is still down; `Release` it.
        fn mouse_drag(app: &mut App, button: PointerButton, on: Entity, by: Act) -> Fingers {
            let mouse = PointerId::Mouse;
            let mut fingers = Fingers::new(app, &[mouse]);
            fingers.frame(app, &[(mouse, Press(button, on))]);
            for _ in 0..4 {
                fingers.frame(app, &[(mouse, by)]);
            }
            fingers
        }

        /// Only the primary button drags a list, as on a desktop: a right
        /// or middle button dragged on it scrolls nothing.
        ///
        /// Wrong-answer: a finger is any pointer's button held down, as
        /// picking reports drags for every button.
        /// Ruled-out-by: the right and the middle button's 40 dp up leave
        /// the list where it was; the left's, beside them, scroll it 40.
        #[test]
        fn only_the_primary_button_scrolls() {
            for button in OTHER_BUTTONS {
                let mut app = app();
                let (scroll, a, _) = two_buttons(&mut app);
                let mut mouse = mouse_drag(&mut app, button, a, dy(-10.0));
                mouse.frame(&mut app, &[(PointerId::Mouse, Release(button))]);
                assert_eq!(scrolled(&app, scroll), 0.0, "{button:?}");
            }
            let mut app = app();
            let (scroll, a, _) = two_buttons(&mut app);
            mouse_drag(&mut app, PointerButton::Primary, a, dy(-10.0));
            assert_eq!(scrolled(&app, scroll), 40.0, "the primary");
        }

        /// Only the primary button swipes a page, and it alone moves the
        /// list around a swipe that a button's drag doesn't take.
        ///
        /// Wrong-answer: as for a list, any button swipes.
        /// Ruled-out-by: the right and the middle button's 80 dp to the
        /// left leave the page where it was and the swipe with nothing
        /// travelled; the left's turn it.
        #[test]
        fn only_the_primary_button_swipes_a_page() {
            for button in OTHER_BUTTONS {
                let mut app = app();
                let (area, pager, header, ..) = paged_list(&mut app);
                let mut mouse = mouse_drag(&mut app, button, header, dx(-20.0));
                mouse.frame(&mut app, &[(PointerId::Mouse, Release(button))]);
                assert_eq!(page(&app, pager), 1, "{button:?}");
                assert_eq!(swipe(&app, area).travelled(), Vec2::ZERO, "{button:?}");
            }
            let mut app = app();
            let (_, pager, header, ..) = paged_list(&mut app);
            let mut mouse = mouse_drag(&mut app, PointerButton::Primary, header, dx(-20.0));
            mouse.frame(&mut app, &[(PointerId::Mouse, Up)]);
            assert_eq!(page(&app, pager), 2, "the primary");
        }

        /// A carousel 400 dp wide, on page 0 of 3, a button on each page:
        /// the carousel and the first page's button.
        fn carousel(app: &mut App) -> (Entity, Entity) {
            use crate::headless::{Carousel, CarouselPage};
            let world = app.world_mut();
            let carousel = world
                .spawn((
                    Carousel::default(),
                    Pager { page: 0, pages: 3 },
                    PageSwipe::default(),
                ))
                .id();
            let mut first = None;
            for index in 0..3 {
                let page = world.spawn((CarouselPage(index), ChildOf(carousel))).id();
                let button = world.spawn((Button, Node::default(), ChildOf(page))).id();
                first.get_or_insert(button);
            }
            app.update();
            let mut node = app.world_mut().get_mut::<ComputedNode>(carousel).unwrap();
            node.size = Vec2::new(400.0, 300.0);
            node.inverse_scale_factor = 1.0;
            (carousel, first.unwrap())
        }

        /// Only the primary button pans a carousel.
        ///
        /// Wrong-answer: any button pans it, as any swipes.
        /// Ruled-out-by: the right and the middle button's 80 dp leave it
        /// unpanned, and on its page once they let go; the left's pan it.
        #[test]
        fn only_the_primary_button_pans_a_carousel() {
            use crate::headless::Carousel;
            let pan = |app: &App, carousel| app.world().get::<Carousel>(carousel).unwrap().pan();
            for button in OTHER_BUTTONS {
                let mut app = app();
                let (carousel, first) = self::carousel(&mut app);
                let mut mouse = mouse_drag(&mut app, button, first, dx(-20.0));
                assert_eq!(pan(&app, carousel), 0.0, "{button:?}");
                mouse.frame(&mut app, &[(PointerId::Mouse, Release(button))]);
                assert_eq!(page(&app, carousel), 0, "{button:?}");
            }
            let mut app = app();
            let (carousel, first) = self::carousel(&mut app);
            mouse_drag(&mut app, PointerButton::Primary, first, dx(-20.0));
            assert!(pan(&app, carousel) > 0.1, "the primary pans it");
        }

        /// Another button than the primary is no finger on an area: held
        /// on a control as a list takes the gesture, or pressed on one as
        /// it scrolls, it isn't held off by the area; the drag isn't
        /// handed to it; and pressed on a flinging list, it doesn't catch
        /// the fling. It does nothing to the control either (see
        /// `another_button_activates_nothing_under_a_gesture`).
        ///
        /// Wrong-answer: a finger is any pointer's button, as picking keeps
        /// one state per pointer and button.
        /// Ruled-out-by: B, under a right button pressed before the list
        /// takes the gesture, not held as it does; nor B again, under a
        /// middle press as the list scrolls.
        /// Wrong-answer: only drags are the primary's, while the fingers
        /// down inside an area still count every button.
        /// Ruled-out-by: the list flinging as the left lets go, not handed
        /// to the right button still down, which never moves it.
        /// Wrong-answer: presses still count every button.
        /// Ruled-out-by: the list still flinging after a middle press on it.
        #[test]
        fn another_button_is_no_finger_on_an_area() {
            let mut app = app();
            let (scroll, a, b) = two_buttons(&mut app);
            paced(&mut app);
            let (f1, f2) = (finger(1), finger(2));
            let mut fingers = Fingers::new(&mut app, &[f1, f2]);
            fingers.frame(&mut app, &[(f1, Down(a))]);
            fingers.frame(&mut app, &[(f2, Press(PointerButton::Secondary, b))]);
            fingers.frame(&mut app, &[(f1, dy(-20.0))]);
            assert!(held(&app, a), "the primary's control held");
            assert!(!held(&app, b), "the right button's not held");
            fingers.frame(&mut app, &[(f2, Release(PointerButton::Secondary))]);
            fingers.frame(&mut app, &[(f2, Press(PointerButton::Middle, b))]);
            assert!(!held(&app, b), "a press as it scrolls not held");
            fingers.frame(&mut app, &[(f2, Release(PointerButton::Middle))]);
            fingers.frame(&mut app, &[(f2, Press(PointerButton::Secondary, b))]);
            for _ in 0..2 {
                fingers.frame(&mut app, &[(f1, dy(-20.0))]);
            }
            fingers.frame(&mut app, &[(f1, Up)]);
            assert!(fling_speed(&app, scroll) > 0.0, "flings, not handed over");
            fingers.frame(&mut app, &[(f2, Release(PointerButton::Secondary))]);
            fingers.frame(&mut app, &[(f2, Press(PointerButton::Middle, a))]);
            assert!(fling_speed(&app, scroll) > 0.0, "not caught");
        }

        /// Activations and changes, as a game hears them: each button's
        /// `Activate`, and each checkbox's or radio button's change, and
        /// each radio group's.
        #[derive(Resource, Default, Debug, PartialEq)]
        struct Heard {
            toggled: usize,
            chosen: usize,
        }

        fn hear_changes(app: &mut App) {
            app.init_resource::<Heard>()
                .add_observer(|_: On<ValueChange<bool>>, mut heard: ResMut<Heard>| {
                    heard.toggled += 1;
                })
                .add_observer(|_: On<ValueChange<Entity>>, mut heard: ResMut<Heard>| {
                    heard.chosen += 1;
                });
        }

        fn heard(app: &App) -> (usize, usize, usize) {
            let heard = app.world().resource::<Heard>();
            (activated(app), heard.toggled, heard.chosen)
        }

        /// A kit button, one given `ActivateOnPress`, a checkbox and a
        /// radio button in a group, outside every area.
        fn resting_controls(app: &mut App) -> [Entity; 4] {
            let world = app.world_mut();
            let tap = world.spawn((Button, TapToActivate)).id();
            let on_press = world.spawn((Button, ActivateOnPress)).id();
            let checkbox = world.spawn((Checkbox, TapToActivate)).id();
            let group = world.spawn(RadioGroup).id();
            let radio = world
                .spawn((RadioButton, TapToActivate, ChildOf(group)))
                .id();
            app.update();
            [tap, on_press, checkbox, radio]
        }

        /// A pointer's other buttons activate no control, as on a desktop:
        /// a right or middle click on a button, on one given
        /// `ActivateOnPress`, on a checkbox or on a radio button does
        /// nothing to it, whether the button goes down and up in two
        /// frames or in one. A game reads that click from picking itself.
        ///
        /// Wrong-answer: Bevy's widgets as they are, which take a press and
        /// a click of any button.
        /// Ruled-out-by: nothing activated or changed by the right's and
        /// the middle's clicks, and no control left pressed; the primary's
        /// click on each, beside them, activating the buttons and changing
        /// the checkbox, the radio button and its group.
        /// Wrong-answer: the kit strips the press another button leaves, so
        /// its click finds the control unpressed.
        /// Ruled-out-by: the checkbox and the radio button, whose clicks
        /// Bevy takes pressed or not, and the control given
        /// `ActivateOnPress`, which activates as the button lands.
        /// Wrong-answer: the control refuses only another button's click in
        /// a later frame than its press.
        /// Ruled-out-by: the same clicks in one frame.
        #[test]
        fn another_button_activates_no_control() {
            let mut app = app();
            hear_changes(&mut app);
            let controls = resting_controls(&mut app);
            let mouse = PointerId::Mouse;
            let mut fingers = Fingers::new(&mut app, &[mouse]);
            for control in controls {
                for button in OTHER_BUTTONS {
                    fingers.frame(&mut app, &[(mouse, Press(button, control))]);
                    fingers.frame(&mut app, &[(mouse, Release(button))]);
                    fingers.frame(
                        &mut app,
                        &[(mouse, Press(button, control)), (mouse, Release(button))],
                    );
                    assert_eq!(heard(&app), (0, 0, 0), "{control} {button:?}");
                    assert!(!app.world().entity(control).contains::<Pressed>());
                }
            }
            for control in controls {
                fingers.frame(&mut app, &[(mouse, Press(PointerButton::Primary, control))]);
                fingers.frame(&mut app, &[(mouse, Release(PointerButton::Primary))]);
            }
            assert_eq!(heard(&app), (2, 2, 1), "the primary's clicks");
        }

        /// The primary button taps a control while another is down on it,
        /// and another clicked on it while the primary is down leaves the
        /// primary's tap as it was.
        ///
        /// Wrong-answer: the control refuses every press while another
        /// button is down on it.
        /// Ruled-out-by: the left's click with the right held activating it.
        /// Wrong-answer: refusing the other button undoes the press the
        /// primary has on the control.
        /// Ruled-out-by: the left's lift after a right click activating it.
        #[test]
        fn the_primary_taps_whatever_another_button_does() {
            let mut app = app();
            let [tap, ..] = resting_controls(&mut app);
            let mouse = PointerId::Mouse;
            let (left, right) = (PointerButton::Primary, PointerButton::Secondary);
            let mut fingers = Fingers::new(&mut app, &[mouse]);
            fingers.frame(&mut app, &[(mouse, Press(right, tap))]);
            fingers.frame(&mut app, &[(mouse, Press(left, tap))]);
            fingers.frame(&mut app, &[(mouse, Release(left))]);
            assert_eq!(activated(&app), 1, "the left's click, the right held");
            fingers.frame(&mut app, &[(mouse, Release(right))]);
            fingers.frame(&mut app, &[(mouse, Press(left, tap))]);
            fingers.frame(&mut app, &[(mouse, Press(right, tap))]);
            fingers.frame(&mut app, &[(mouse, Release(right))]);
            assert_eq!(activated(&app), 1, "not the right's click");
            fingers.frame(&mut app, &[(mouse, Release(left))]);
            assert_eq!(activated(&app), 2, "the left's lift, after it");
        }

        /// A primary lift in the very frame another button lands on the
        /// control leaves it unpressed: Bevy's widgets read one state for
        /// all of a frame's pointer events, so the control refuses both,
        /// and a press nothing holds down any more is let go with it.
        ///
        /// Wrong-answer: the refused lift leaves the control pressed for
        /// good, showing pressed under the mouse.
        /// Ruled-out-by: the control not pressed once the frame is over,
        /// and the next click activating it once.
        #[test]
        fn a_lift_refused_with_another_button_leaves_nothing_pressed() {
            let mut app = app();
            let [tap, ..] = resting_controls(&mut app);
            let mouse = PointerId::Mouse;
            let (left, right) = (PointerButton::Primary, PointerButton::Secondary);
            let mut fingers = Fingers::new(&mut app, &[mouse]);
            fingers.frame(&mut app, &[(mouse, Press(left, tap))]);
            fingers.frame(
                &mut app,
                &[(mouse, Release(left)), (mouse, Press(right, tap))],
            );
            assert!(!app.world().entity(tap).contains::<Pressed>());
            fingers.frame(&mut app, &[(mouse, Release(right))]);
            let before = activated(&app);
            fingers.frame(&mut app, &[(mouse, Press(left, tap))]);
            fingers.frame(&mut app, &[(mouse, Release(left))]);
            assert_eq!(activated(&app), before + 1, "the next click");
        }

        /// Under a gesture as at rest, another button activates nothing: a
        /// right or middle click on a row of a flinging list, or of one
        /// the left button is scrolling. It doesn't catch the fling either.
        ///
        /// Wrong-answer: another button is no part of the gesture, and the
        /// control under it is left to Bevy's widgets, which activate it.
        /// Ruled-out-by: no activation from the click on B as the list
        /// flings, nor as another finger scrolls it.
        /// Wrong-answer: another button's press catches the fling.
        /// Ruled-out-by: the list still flinging after the click.
        #[test]
        fn another_button_activates_nothing_under_a_gesture() {
            for button in OTHER_BUTTONS {
                let mut app = app();
                let (scroll, a, b) = two_buttons(&mut app);
                paced(&mut app);
                let mouse = PointerId::Mouse;
                let mut fingers = mouse_drag(&mut app, PointerButton::Primary, a, dy(-10.0));
                fingers.frame(&mut app, &[(mouse, Up)]);
                assert!(fling_speed(&app, scroll) > 0.0, "flings");
                fingers.frame(&mut app, &[(mouse, Press(button, b))]);
                fingers.frame(&mut app, &[(mouse, Release(button))]);
                assert_eq!(activated(&app), 0, "{button:?} as it flings");
                assert!(fling_speed(&app, scroll) > 0.0, "{button:?}: not caught");
                let f1 = finger(1);
                let mut finger1 = Fingers::new(&mut app, &[f1]);
                finger1.frame(&mut app, &[(f1, Down(a))]);
                for _ in 0..3 {
                    finger1.frame(&mut app, &[(f1, dy(-10.0))]);
                }
                assert!(held(&app, a), "the finger scrolls");
                fingers.frame(&mut app, &[(mouse, Press(button, b))]);
                fingers.frame(&mut app, &[(mouse, Release(button))]);
                finger1.frame(&mut app, &[(f1, Up)]);
                assert_eq!(activated(&app), 0, "{button:?} as it scrolls");
            }
        }

        /// A control whose hold the game took off mid-drag still refuses
        /// another button, for that frame alone: the right or middle click
        /// on it does nothing, and it is let go again as the click is
        /// done, though the list still claims it, as the game had it.
        ///
        /// Wrong-answer: the sweep leaves every control a drag claims held,
        /// so the one-frame hold keeps the control held for the rest of
        /// the drag, against the game's let go.
        /// Ruled-out-by: A unheld after the click, the finger still down.
        /// Wrong-answer: a control the game let go of takes every button.
        /// Ruled-out-by: no activation from the click.
        #[test]
        fn a_hold_a_game_took_off_still_refuses_another_button() {
            for button in OTHER_BUTTONS {
                let mut app = app();
                let (_, a, _) = two_buttons(&mut app);
                let (f1, mouse) = (finger(1), PointerId::Mouse);
                let mut fingers = Fingers::new(&mut app, &[f1, mouse]);
                fingers.frame(&mut app, &[(f1, Down(a))]);
                fingers.frame(&mut app, &[(f1, dy(-20.0))]);
                app.world_mut().entity_mut(a).remove::<HeldByScroll>();
                app.update();
                fingers.frame(&mut app, &[(mouse, Press(button, a))]);
                fingers.frame(&mut app, &[(mouse, Release(button))]);
                assert_eq!(activated(&app), 0, "{button:?}");
                assert!(!held(&app, a), "{button:?}: the game's way again");
            }
        }

        /// The left button's drag goes on through the right button's lift
        /// on the same mouse: a release or drag end is the lift of its own
        /// button alone.
        ///
        /// Wrong-answer: any release or drag end of a pointer lifts its
        /// finger.
        /// Ruled-out-by: A still held, and the list scrolling on, after the
        /// right button lets go mid-drag.
        #[test]
        fn a_drag_goes_on_through_another_buttons_lift() {
            let mut app = app();
            let (scroll, a, _) = two_buttons(&mut app);
            paced(&mut app);
            let mouse = PointerId::Mouse;
            let (left, right) = (PointerButton::Primary, PointerButton::Secondary);
            let mut fingers = Fingers::new(&mut app, &[mouse]);
            fingers.frame(&mut app, &[(mouse, Press(right, a))]);
            fingers.frame(&mut app, &[(mouse, Press(left, a))]);
            for _ in 0..2 {
                fingers.frame(&mut app, &[(mouse, dy(-10.0))]);
            }
            assert!(held(&app, a), "held at the slop");
            fingers.frame(&mut app, &[(mouse, Release(right))]);
            assert!(held(&app, a), "still held");
            fingers.frame(&mut app, &[(mouse, dy(-10.0))]);
            assert_eq!(scrolled(&app, scroll), 30.0, "scrolls on");
            fingers.frame(&mut app, &[(mouse, Release(left))]);
            assert!(fling_speed(&app, scroll) > 0.0, "flings");
            assert!(!held(&app, a), "let go");
            assert_eq!(activated(&app), 0);
        }

        /// A primary that picking forgot, with no lift heard, is off the
        /// area though another button of its pointer is still down.
        ///
        /// Wrong-answer: a finger is down while any button of its pointer
        /// is.
        /// Ruled-out-by: A, held by the left button's catch of the fling,
        /// let go as the left lifts over nothing, the right still down.
        #[test]
        fn a_primary_gone_unheard_is_off_whatever_else_is_down() {
            let mut app = app();
            let (scroll, a, b) = two_buttons(&mut app);
            paced(&mut app);
            let mouse = PointerId::Mouse;
            let (left, right) = (PointerButton::Primary, PointerButton::Secondary);
            let mut fingers = mouse_drag(&mut app, left, a, dy(-10.0));
            fingers.frame(&mut app, &[(mouse, Up)]);
            fingers.frame(&mut app, &[(mouse, Press(left, a))]);
            assert_eq!(fling_speed(&app, scroll), 0.0, "caught");
            assert!(held(&app, a), "held by the catch");
            fingers.frame(&mut app, &[(mouse, Press(right, b))]);
            // The list moves out from under the mouse: picking sends the
            // left's lift nowhere.
            fingers.frame(&mut app, &[(mouse, Away)]);
            fingers.frame(&mut app, &[(mouse, Release(left))]);
            assert!(!held(&app, a), "let go");
        }

        /// A control given `ActivateOnPress` in a swipe area (no list
        /// around it) activates on a tap instead, as in a list: a swipe
        /// that starts on it activates nothing, and a tap on it activates
        /// it once, as the finger lifts, a touch that lands and lifts in
        /// one frame too. A bare `Button`, as a game makes one: the kit
        /// gives it the tap control's `TapToActivate`.
        ///
        /// Wrong-answer: only a list turns these into tap controls, so the
        /// control fires as the swipe's finger lands on it.
        /// Ruled-out-by: no activation as the finger lands, through the
        /// 90 dp swipe that turns the page, or as it lifts.
        /// Wrong-answer: a swipe area holds such a control off as the
        /// finger lands, so it never activates.
        /// Ruled-out-by: the tap beside it activating it once, on lift.
        /// Wrong-answer: the control loses `ActivateOnPress` and gains
        /// nothing, so a tap picking misses (see `activate_missed_taps`)
        /// does nothing.
        /// Ruled-out-by: the quick tap activating it once more.
        #[test]
        fn a_control_on_press_in_a_swipe_area_activates_on_a_tap() {
            let mut app = app();
            app.world_mut().commands().spawn_scene(bsn! {
                PageSwipe
                Pager { pages: 3 }
                Node
                Children [ Button ActivateOnPress ]
            });
            app.update();
            app.update();
            let world = app.world_mut();
            let area = world
                .query_filtered::<Entity, With<PageSwipe>>()
                .single(world)
                .unwrap();
            let answer = world.get::<Children>(area).unwrap()[0];
            let f1 = finger(1);
            let mut fingers = Fingers::new(&mut app, &[f1]);
            fingers.frame(&mut app, &[(f1, Down(answer))]);
            assert_eq!(activated(&app), 0, "not as the finger lands");
            for _ in 0..3 {
                fingers.frame(&mut app, &[(f1, dx(-30.0))]);
            }
            fingers.frame(&mut app, &[(f1, Up)]);
            assert_eq!(page(&app, area), 1, "the swipe turns the page");
            assert_eq!(activated(&app), 0, "the swipe activates nothing");
            fingers.frame(&mut app, &[(f1, Down(answer))]);
            fingers.frame(&mut app, &[(f1, Up)]);
            assert_eq!(activated(&app), 1, "a tap, as it lifts");
            let touch = PointerId::Touch(7);
            let mut touches = Fingers::new(&mut app, &[touch]);
            touches.frame(&mut app, &[(touch, Down(answer)), (touch, Up)]);
            assert_eq!(activated(&app), 2, "a quick tap");
        }

        /// The same in a carousel, whose pages hold its controls: a swipe
        /// that starts on one given `ActivateOnPress` pans the carousel
        /// and activates nothing, and a quick tap on it activates it.
        ///
        /// Wrong-answer: only a control right inside the swipe area is
        /// turned, not one a page further down.
        /// Ruled-out-by: no activation as the finger lands on the first
        /// page's button, a carousel page below the area, nor as the pan
        /// goes on.
        /// Wrong-answer: the control loses `ActivateOnPress` and gains
        /// nothing.
        /// Ruled-out-by: a touch landing and lifting on it in one frame
        /// activating it once.
        #[test]
        fn a_control_on_press_in_a_carousel_activates_on_a_tap() {
            use crate::headless::Carousel;
            let mut app = app();
            let (carousel, first) = self::carousel(&mut app);
            app.world_mut().entity_mut(first).insert(ActivateOnPress);
            app.update();
            let f1 = finger(1);
            let mut fingers = Fingers::new(&mut app, &[f1]);
            fingers.frame(&mut app, &[(f1, Down(first))]);
            assert_eq!(activated(&app), 0, "not as the finger lands");
            for _ in 0..4 {
                fingers.frame(&mut app, &[(f1, dx(-20.0))]);
            }
            let pan = app.world().get::<Carousel>(carousel).unwrap().pan();
            assert!(pan > 0.1, "the carousel pans");
            fingers.frame(&mut app, &[(f1, Up)]);
            assert_eq!(activated(&app), 0, "the swipe activates nothing");
            let touch = PointerId::Touch(7);
            let mut touches = Fingers::new(&mut app, &[touch]);
            touches.frame(&mut app, &[(touch, Down(first)), (touch, Up)]);
            assert_eq!(activated(&app), 1, "a quick tap");
        }

        /// A finger on `on` dragging `dx` dp slowly, 4 dp a frame at 60
        /// frames a second (240 dp/s, no flick), then held still past the
        /// flick window, and lifted.
        fn slow_swipe(app: &mut App, on: Entity, dx: f32) {
            paced(app);
            let f1 = finger(1);
            let mut fingers = Fingers::new(app, &[f1]);
            fingers.frame(app, &[(f1, Down(on))]);
            for _ in 0..(dx.abs() / 4.0) as usize {
                fingers.frame(app, &[(f1, self::dx(4.0 * dx.signum()))]);
            }
            for _ in 0..10 {
                fingers.frame(app, &[]);
            }
            fingers.frame(app, &[(f1, Up)]);
        }

        /// A carousel let go a quarter of a page on commits by its pan, to
        /// the page nearest, as it moves with the finger; with motion
        /// reduced, its pages cut and it turns as a pager's swipe does,
        /// once the swipe has gone far enough.
        ///
        /// Wrong-answer: the carousel's way is taken with motion reduced,
        /// and the pager's with full motion (the test reversed).
        /// Ruled-out-by: 100 dp of 400 left on page 0 with full motion,
        /// and turned to page 1 with motion reduced (past the swipe's 48
        /// dp).
        #[test]
        fn a_carousel_let_go_commits_by_its_pan_unless_motion_is_reduced() {
            use crate::headless::ReducedMotion;
            for (reduced, turned) in [(false, 0), (true, 1)] {
                let mut app = app();
                app.insert_resource(ReducedMotion(reduced));
                let (carousel, first) = self::carousel(&mut app);
                slow_swipe(&mut app, first, -100.0);
                assert_eq!(page(&app, carousel), turned, "reduced: {reduced}");
            }
        }

        /// A carousel on a 2× display, 800 px wide, is 400 dp: let go
        /// with its pan past half a page, it commits to the next. The pan
        /// starts as the swipe takes the drag, at the slop: a finger 240
        /// dp on has panned it about 232 dp.
        ///
        /// Wrong-answer: its width in pixels, not dp (or divided by the
        /// display's scale, or with it added).
        /// Ruled-out-by: page 1, not page 0, as a pan of about 232 dp is
        /// past half of 400, with some 30 dp to spare, but short of half
        /// of 800, 1600 or 800.5.
        #[test]
        fn a_carousel_commits_in_dp_at_any_display_scale() {
            let mut app = app();
            let (carousel, first) = self::carousel(&mut app);
            let mut node = app.world_mut().get_mut::<ComputedNode>(carousel).unwrap();
            node.size = Vec2::new(800.0, 600.0);
            node.inverse_scale_factor = 0.5;
            slow_swipe(&mut app, first, -240.0);
            assert_eq!(page(&app, carousel), 1);
        }
    }

    /// A scroll's hold taken off the control by anyone, not only by the
    /// scroll as the drag ends, lets go of it: its lock goes with it, and
    /// the game's own lock and unlock after are the control's.
    ///
    /// Wrong answers: a count of the holders that only a let go brings
    /// down (ruled out by the lock gone with the holder), and one brought
    /// down without the lock put back (ruled out by the game's unlock,
    /// sticking after its lock).
    #[test]
    fn a_hold_taken_off_by_anyone_lets_go() {
        let mut app = app();
        let button = button(&mut app);
        hold_in_scroll(&mut app, button);
        app.update();
        assert!(app.world().entity(button).contains::<InteractionDisabled>());
        app.world_mut().entity_mut(button).remove::<HeldByScroll>();
        app.update();
        let locked = |app: &App| app.world().entity(button).contains::<InteractionDisabled>();
        assert!(!locked(&app), "let go of with its holder");
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        app.world_mut()
            .entity_mut(button)
            .remove::<InteractionDisabled>();
        app.update();
        assert!(!locked(&app), "the game's unlock sticks");
    }

    /// A window with the mouse over `over`, whose cursor picking sets from
    /// the hovered entity's, as an app with a window has it.
    fn window_over(app: &mut App, over: Entity) -> Entity {
        use bevy::picking::{cursor::CursorIconPlugin, hover::HoverMap, pointer::PointerId};
        app.add_plugins(CursorIconPlugin);
        let window = app.world_mut().spawn(bevy::window::Window::default()).id();
        let mut map = HoverMap::default();
        map.0
            .insert(PointerId::Mouse, [(over, hit())].into_iter().collect());
        app.insert_resource(map);
        window
    }

    fn window_cursor(app: &App, window: Entity) -> Option<bevy::window::CursorIcon> {
        app.world().get::<bevy::window::CursorIcon>(window).cloned()
    }

    fn shows(icon: SystemCursorIcon) -> Option<bevy::window::CursorIcon> {
        Some(icon.into())
    }

    /// The window shows "not allowed" over a locked control in the frame
    /// it is locked, and its own cursor again in the frame it is unlocked.
    ///
    /// Wrong answer: holding the cursor, and letting go of it, after
    /// picking has copied it to the window for that frame. Ruled out by
    /// the window's cursor after one frame each way.
    #[test]
    fn the_window_shows_a_lock_in_its_frame() {
        let mut app = app();
        let button = free_button(&mut app, false);
        let window = window_over(&mut app, button);
        app.update();
        assert_eq!(
            window_cursor(&app, window),
            shows(SystemCursorIcon::Pointer)
        );
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        assert_eq!(
            window_cursor(&app, window),
            shows(SystemCursorIcon::NotAllowed),
            "locked"
        );
        app.world_mut()
            .entity_mut(button)
            .remove::<InteractionDisabled>();
        app.update();
        assert_eq!(
            window_cursor(&app, window),
            shows(SystemCursorIcon::Pointer),
            "unlocked"
        );
    }

    /// The window never shows a cursor the game gives a locked control,
    /// nor its lack of one: the hold is put back before picking reads it.
    ///
    /// Wrong answer: a cursor held back after picking has copied it to
    /// the window. Ruled out by "not allowed" in the frame of each write.
    #[test]
    fn the_window_never_shows_a_games_cursor_on_a_locked_control() {
        let mut app = app();
        let button = free_button(&mut app, false);
        let window = window_over(&mut app, button);
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        app.update();
        let help = EntityCursor::System(SystemCursorIcon::Help);
        app.world_mut().entity_mut(button).insert(help);
        app.update();
        assert_eq!(
            window_cursor(&app, window),
            shows(SystemCursorIcon::NotAllowed),
            "the game's cursor"
        );
        app.world_mut().entity_mut(button).remove::<EntityCursor>();
        app.update();
        assert_eq!(
            window_cursor(&app, window),
            shows(SystemCursorIcon::NotAllowed),
            "the game's lack of one"
        );
    }

    /// A widget that stops being interactive while locked lets go of its
    /// cursor: the game's writes after are its own.
    ///
    /// Wrong answer: a cursor held until the look changes, which nothing
    /// works out for a widget no longer interactive. Ruled out by the
    /// game's help shown after.
    #[test]
    fn a_widget_no_longer_interactive_lets_go_of_its_cursor() {
        let mut app = app();
        let button = free_button(&mut app, false);
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        assert_eq!(cursor(&app, button), Some(NOT_ALLOWED));
        app.world_mut()
            .entity_mut(button)
            .remove::<crate::interaction::Interactive>();
        app.update();
        let help = EntityCursor::System(SystemCursorIcon::Help);
        app.world_mut().entity_mut(button).insert(help.clone());
        app.update();
        app.update();
        assert_eq!(cursor(&app, button), Some(help));
    }

    /// A locked node made interactive shows "not allowed" at once, though
    /// its look, disabled already, doesn't change.
    ///
    /// Wrong answer: a cursor held only as the look changes. Ruled out by
    /// the node's look, disabled before it was made interactive.
    #[test]
    fn a_locked_node_made_interactive_shows_not_allowed() {
        use crate::interaction::{Interactive, VisualState};

        let mut app = app();
        let pointer = EntityCursor::System(SystemCursorIcon::Pointer);
        let node = app
            .world_mut()
            .spawn((InteractionDisabled, VisualState::default(), pointer))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<VisualState>(node),
            Some(&VisualState::Disabled)
        );
        app.world_mut().entity_mut(node).insert(Interactive);
        app.update();
        assert_eq!(cursor(&app, node), Some(NOT_ALLOWED));
    }

    /// A control moved out of its scroll mid-drag is let go of: the
    /// drag's end, which the scroll hears through the control's
    /// ancestors, can't reach it, and the gesture is no longer the
    /// control's to refuse.
    ///
    /// Wrong answer: a control let go of only as the drag ends. Ruled out
    /// by the control unlocked, and the game's unlock its own, the drag
    /// never ended.
    #[test]
    fn a_control_moved_out_of_its_scroll_is_let_go() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        drag(&mut app, button, -30.0);
        assert!(app.world().entity(button).contains::<HeldByScroll>());
        app.world_mut().entity_mut(button).remove::<ChildOf>();
        app.update();
        let locked = |app: &App| app.world().entity(button).contains::<InteractionDisabled>();
        assert!(!locked(&app), "moved out mid-drag");
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        app.world_mut()
            .entity_mut(button)
            .remove::<InteractionDisabled>();
        app.update();
        assert!(!locked(&app), "the game's unlock sticks");
        assert!(app.world().get_entity(scroll).is_ok());
    }

    /// A scroll's hold on a control lets go as the scroll stops being one,
    /// though a swipe area around it still is: only an area that holds
    /// the control keeps it held.
    ///
    /// Wrong answer: a hold kept by any swipe area around the control.
    /// Ruled out by the control unlocked under the swipe, which holds
    /// nothing.
    #[test]
    fn a_hold_lets_go_with_its_scroll_inside_a_swipe() {
        let mut app = app();
        let button = button(&mut app);
        let scroll = app.world().get::<ChildOf>(button).unwrap().parent();
        let swipe = app
            .world_mut()
            .spawn(crate::headless::PageSwipe::default())
            .id();
        app.world_mut().entity_mut(scroll).insert(ChildOf(swipe));
        hold_in_scroll(&mut app, button);
        app.update();
        let locked = |app: &App| app.world().entity(button).contains::<InteractionDisabled>();
        assert!(locked(&app), "held by its scroll");
        app.world_mut().entity_mut(scroll).remove::<ScrollDrag>();
        app.update();
        assert!(!locked(&app), "its scroll no longer one");
    }

    /// A button the game unlocks from its observer of the "not allowed"
    /// cursor put on it, as it is locked, shows none after, as it had, and
    /// is unlocked; locked again later, it shows "not allowed". So is one
    /// beside it, locked alike and left locked, shown "not allowed".
    ///
    /// Wrong answers: a cursor's record that counts the widget's hold of
    /// it before the hold is on the widget, so that the cursor, following
    /// the unlock, finds nothing to let go of, and the hold put on after
    /// holds "not allowed" for good (ruled out by no cursor after); and a
    /// hold put on first and counted after the cursor is written, whose
    /// let go finds it not counted and leaves the cursor held by a record
    /// with no holder (the same).
    #[test]
    fn a_button_unlocked_as_its_cursor_is_held_shows_its_own_after() {
        #[derive(Resource)]
        struct Once;
        let mut app = app();
        let button = free_button(&mut app, false);
        let beside = app
            .world_mut()
            .spawn((Node::default(), Button, crate::interaction::Interactive))
            .id();
        for control in [button, beside] {
            app.world_mut().entity_mut(control).remove::<EntityCursor>();
        }
        app.world_mut().add_observer(
            move |e: On<Insert<EntityCursor>>, o: Option<Res<Once>>, mut c: Commands| {
                if e.entity == button && o.is_some() {
                    c.remove_resource::<Once>();
                    c.entity(button).remove::<InteractionDisabled>();
                }
            },
        );
        app.update();
        app.world_mut().insert_resource(Once);
        for control in [button, beside] {
            app.world_mut()
                .entity_mut(control)
                .insert(InteractionDisabled);
        }
        app.update();
        app.update();
        let locked = |app: &App| app.world().entity(button).contains::<InteractionDisabled>();
        assert!(!locked(&app), "the game's unlock");
        assert_eq!(cursor(&app, button), None, "its own: none");
        assert_eq!(cursor(&app, beside), Some(NOT_ALLOWED), "beside: locked");
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        app.update();
        assert_eq!(cursor(&app, button), Some(NOT_ALLOWED), "locked again");
        app.world_mut()
            .entity_mut(button)
            .remove::<InteractionDisabled>();
        app.update();
        assert_eq!(cursor(&app, button), None, "unlocked again: none");
    }

    /// A control that activates on press, moved into a scroll, that the
    /// game moves out again from its observer of the press taken off it,
    /// as the scroll holds it to a tap, activates on press after, with no
    /// tap; one beside it moved in alike and left there taps.
    ///
    /// Wrong answers: a record of the press and the tap that counts the
    /// scroll's hold before it is on the control, so that the control,
    /// moved out, is no control that would activate on press, nothing
    /// looks at it, and the hold put on after holds it to a tap for good
    /// (ruled out by the press back and no tap); and a hold put on first
    /// and counted after, whose let go leaves the press held off by a
    /// record with no holder (the same).
    #[test]
    fn a_control_moved_out_of_its_scroll_as_it_is_held_to_a_tap_has_its_press_back() {
        #[derive(Resource)]
        struct Once;
        let mut app = app();
        let (scroll, control) = scroll_and_control_on_press(&mut app);
        let beside = app
            .world_mut()
            .spawn((Node::default(), Button, ActivateOnPress))
            .id();
        app.world_mut().add_observer(
            move |e: On<Remove<ActivateOnPress>>, o: Option<Res<Once>>, mut c: Commands| {
                if e.entity == control && o.is_some() {
                    c.remove_resource::<Once>();
                    c.entity(control).remove::<ChildOf>();
                }
            },
        );
        app.update();
        app.world_mut().insert_resource(Once);
        for node in [control, beside] {
            app.world_mut().entity_mut(node).insert(ChildOf(scroll));
        }
        app.update();
        app.update();
        assert!(app.world().get::<ChildOf>(control).is_none(), "moved out");
        assert_eq!(activates_on(&app, control), (true, false), "out of it");
        assert_eq!(activates_on(&app, beside), (false, true), "beside: in it");
    }

    /// What of `control` the kit's holders hold: whether it activates on
    /// press and on a tap, whether it is locked, and its cursor.
    fn held_of(app: &App, control: Entity) -> ((bool, bool), bool, Option<EntityCursor>) {
        let locked = app
            .world()
            .entity(control)
            .contains::<InteractionDisabled>();
        (activates_on(app, control), locked, cursor(app, control))
    }

    /// A copy of an interactive control the kit holds is, to the kit's
    /// rules, a control spawned as the game set it, in the scroll and out of it: one in a
    /// scroll taps there, one put nowhere activates on press; one copied
    /// mid-drag isn't held off, the drag being the control's, not the
    /// copy's; and one copied as the game locks the control shows "not
    /// allowed" as the control does, and the game's cursor once unlocked.
    ///
    /// Wrong answers: a copy of what the control has while held, no press,
    /// a tap, a lock, which no holder lets go of (ruled out by each copy
    /// as a control the game spawns with it, there); and a copy held by a
    /// holder copied with it (ruled out by the copy put nowhere, and the
    /// copy of the dragged control, as their twins).
    #[test]
    fn a_copy_of_a_control_the_kit_holds_is_as_one_spawned_there() {
        use crate::interaction::Interactive;
        let mut app = app();
        let (scroll, control) = scroll_and_control_on_press(&mut app);
        app.world_mut().entity_mut(control).insert(ChildOf(scroll));
        app.update();
        let grab = EntityCursor::System(SystemCursorIcon::Grab);
        let node = app.world().get::<Node>(control).unwrap().clone();
        let mut twins = Vec::new();
        let mut copy_now = |app: &mut App, locked: bool| {
            for under in [Some(scroll), None] {
                let mut source = app.world_mut().entity_mut(control);
                let copy = match under {
                    Some(_) => source.clone_and_spawn(),
                    None => source.clone_and_spawn_with_opt_out(|builder| {
                        builder.deny::<ChildOf>();
                    }),
                };
                let mut fresh = app.world_mut().spawn((
                    node.clone(),
                    Button,
                    ActivateOnPress,
                    Interactive,
                    grab.clone(),
                ));
                if let Some(under) = under {
                    fresh.insert(ChildOf(under));
                }
                if locked {
                    fresh.insert(InteractionDisabled);
                }
                twins.push((copy, fresh.id()));
            }
        };
        app.world_mut()
            .entity_mut(control)
            .insert((Interactive, grab.clone()));
        app.update();
        copy_now(&mut app, false);
        hold_in_scroll(&mut app, control);
        app.update();
        copy_now(&mut app, false);
        let_go_in_scroll(&mut app, control);
        app.world_mut()
            .entity_mut(control)
            .insert(InteractionDisabled);
        app.update();
        assert_eq!(cursor(&app, control), Some(NOT_ALLOWED));
        copy_now(&mut app, true);
        for frame in 0..3 {
            app.update();
            for &(copy, fresh) in &twins {
                assert_eq!(
                    held_of(&app, copy),
                    held_of(&app, fresh),
                    "frame {frame}: {copy} as {fresh}"
                );
            }
        }
        let (copy, _) = twins[4];
        assert_eq!(
            cursor(&app, copy),
            Some(NOT_ALLOWED),
            "locked, in the scroll"
        );
        for &(copy, fresh) in &twins[4..] {
            for entity in [copy, fresh] {
                app.world_mut()
                    .entity_mut(entity)
                    .remove::<InteractionDisabled>();
            }
        }
        app.update();
        for &(copy, fresh) in &twins {
            assert_eq!(held_of(&app, copy), held_of(&app, fresh), "unlocked");
        }
        assert_eq!(cursor(&app, copy), Some(grab), "the game's");
    }
}
