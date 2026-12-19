//! [`Scroll`]: a column that scrolls by touch drag and by mouse wheel,
//! for content that may not fit: long screens, and any screen at a large
//! [`TextScale`](crate::tokens::TextScale).
//!
//! On a touch screen a drag that starts on a control must scroll, not
//! press it. The kit's controls activate on a tap anyway (see
//! [`TapToActivate`]); one given `ActivateOnPress` taps instead while it is
//! inside a scroll, as a drag couldn't start on it, and activates on press
//! again once out of it. Once a drag passes [`DRAG_SLOP`] the scroll
//! takes the gesture, and the control under the finger lets go without
//! activating; a drag that goes sideways is left to a swipe around the
//! scroll (a [`PageSwipe`](crate::headless::PageSwipe)). Dragged past its top or bottom, the scroll lights that
//! edge (see [`overscroll`](crate::overscroll)).
//!
//! Let go while moving, the scroll flings on, slowing as native lists do,
//! and lights the edge it runs into. A touch catches a fling: it stops
//! the scroll, and doesn't press the control under it.

use crate::schedule::UiPhase;
use bevy::{
    ecs::event::EventPattern,
    input::touch::{TouchInput, TouchPhase},
    picking::{
        PickingSystems,
        events::{
            PointerCancel, PointerDrag, PointerDragEnd, PointerPress, PointerRelease, PointerScroll,
        },
        pointer::PointerId,
    },
    prelude::*,
    ui::{Checked, InteractionDisabled, Pressed, UiScale},
    ui_widgets::{
        Activate, ActivateOnPress, Button, Checkbox, RadioButton, RadioGroup, ScrollArea,
        ValueChange,
    },
};

use crate::{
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
    /// The pointer driving the drag, from its first move; or the pointer
    /// that caught a fling (the mouse's too), until it lets go.
    pointer: Option<PointerId>,
    /// How far the drag went, in dp, until it picks its way.
    travelled: Vec2,
    scrolling: bool,
    /// The drag went sideways: it is not the scroll's, but a swipe's
    /// around it.
    sideways: bool,
    /// The control the drag started on, held off while the scroll runs;
    /// or the one under a touch that caught a fling, until it lifts.
    held: Option<Entity>,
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
/// answer, outside a [`Scroll`].
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct TapToActivate;

/// A control inside a scroll that would activate on press: held to
/// activate on a tap instead, so that a drag can start on it, by the rule
/// of [`crate::hold`], for exactly as long as it is inside a scroll. Its
/// `ActivateOnPress` and its `TapToActivate`, and what the game writes to
/// them meanwhile, are its own once it is out. Its `ActivateOnPress` is
/// held off the control, so taking it away meanwhile does nothing that
/// can be seen, and it is back once out: a control that should stop
/// activating on press has it taken away once it is out of the scroll.
#[derive(Debug, Default)]
pub(crate) struct TapsInScroll;

hold::holder!(TapsInScroll, (ActivateOnPress, TapToActivate), kit);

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
/// off by anyone, it lets go.
#[derive(Debug)]
pub struct HeldByScroll(());

hold::holder!(HeldByScroll, InteractionDisabled, kit);

/// Holds off `control`, the target of a gesture a scroll or swipe took:
/// its release must not activate it.
pub(crate) fn hold_control(mut control: EntityWorldMut) {
    control.remove::<Pressed>();
    hold::hold_with(&mut control, HeldByScroll(()));
}

/// Lets go of a held control.
pub(crate) fn release_control(mut control: EntityWorldMut) {
    hold::let_go::<HeldByScroll>(&mut control);
}

/// Buttons, checkboxes and radio buttons: the controls a scroll knows of.
pub(crate) type Controls<'w, 's> =
    Query<'w, 's, (), Or<(With<Button>, With<Checkbox>, With<RadioButton>)>>;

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

/// The control `entity` is, or is inside.
pub(crate) fn control_of(
    entity: Entity,
    parents: &Query<&ChildOf>,
    controls: &Controls,
) -> Option<Entity> {
    std::iter::once(entity)
        .chain(parents.iter_ancestors(entity))
        .find(|&e| controls.contains(e))
}

/// Scrolls by the drag once it passes [`DRAG_SLOP`], and holds off the
/// control the drag started on.
fn drag_scroll(
    mut drag: On<PointerDrag>,
    mut scrolls: Query<(
        &mut ScrollDrag,
        &mut ScrollPosition,
        &mut Overscroll,
        &ComputedNode,
    )>,
    parents: Query<&ChildOf>,
    controls: Controls,
    ui_scale: Res<UiScale>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    let Ok((mut state, mut position, mut overscroll, node)) = scrolls.get_mut(drag.entity) else {
        return;
    };
    if state.sideways {
        return;
    }
    state.pointer.get_or_insert(drag.pointer.id);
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
        if state.held.is_none()
            && let Some(control) = control_of(drag.original_event_target(), &parents, &controls)
        {
            commands.entity(control).queue_silenced(hold_control);
            state.held = Some(control);
        }
    }
    // An inner scroll takes the drag; outer ones don't move with it.
    drag.propagate(false);
    let max = scroll_range(node);
    position.y = overscroll.scroll(position.y, max, -delta.y, Edge::Top, Edge::Bottom);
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

/// Ends the drags on the scrolls around each drag that ended: lets go of
/// the held control, and flings on if the drag was still moving. A
/// cancelled touch ends its drag too, without a fling. Picking sends the
/// release's click before the drag's end, so the control has already
/// refused it.
fn end_drags(
    mut ends: MessageReader<PointerDragEnd>,
    mut cancels: MessageReader<PointerCancel>,
    parents: Query<&ChildOf>,
    mut scrolls: Query<(&mut ScrollDrag, &mut Overscroll)>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    let ended: Vec<(Entity, bool)> = ends
        .read()
        .map(|end| (end.entity, true))
        .chain(cancels.read().map(|cancel| (cancel.entity, false)))
        .collect();
    let now = time.elapsed_secs_f64();
    for (target, may_fling) in ended {
        // Swipes and scrolls around the inner one followed the drag until
        // it picked its way: they hear its end too.
        for area in path(target, &parents) {
            let Ok((mut state, mut overscroll)) = scrolls.get_mut(area) else {
                continue;
            };
            // Pulled past an edge, the scroll lets the pull go rather than
            // fling.
            let pulled =
                overscroll.pulled(Edge::Top) > 0.0 || overscroll.pulled(Edge::Bottom) > 0.0;
            let fling = if may_fling && state.scrolling && !pulled {
                state.fling_speed(now)
            } else {
                0.0
            };
            overscroll.release();
            if let Some(control) = state.held.take() {
                commands.entity(control).queue_silenced(release_control);
            }
            *state = ScrollDrag { fling, ..default() };
        }
    }
}

/// Lets go of each control that no scroll or swipe around it holds off
/// any more: moved out from under the area that took its gesture, or
/// that area no longer one. The drag's end reaches an area only through
/// the control's ancestors, so for such a control it would never come;
/// and the gesture is no longer the control's to refuse.
fn let_go_of_strays(
    held: Query<Entity, With<HeldByScroll>>,
    parents: Query<&ChildOf>,
    scrolls: Query<&ScrollDrag>,
    swipes: Query<&crate::headless::PageSwipe>,
    mut commands: Commands,
) {
    for control in &held {
        let holds = path(control, &parents).any(|area| {
            scrolls
                .get(area)
                .is_ok_and(|scroll| scroll.held == Some(control))
                || swipes.get(area).is_ok_and(|swipe| swipe.holds(control))
        });
        if !holds {
            commands.entity(control).queue_silenced(release_control);
        }
    }
}

/// Forgets the drags whose end never came: those of a touch the platform
/// cancelled, or that is gone as a new touch starts.
///
/// A drag ends with a drag end or a cancel, which picking sends only to
/// what the pointer hovers. When the platform takes a touch over (an
/// Android edge gesture, Back or Home, cancels it), the cancel can miss
/// the scroll: its drag would never end, and having gone sideways, it
/// would leave every later drag to a swipe around it, so the scroll would
/// stop scrolling and a drag would land as a tap. So as a touch is
/// cancelled or starts, a drag whose own touch is lost (see
/// [`touch_lost`]) is let go, as a cancel would, keeping a fling the new
/// touch then catches.
/// A mouse's drag, or a touch's still down, is left alone.
pub(crate) fn forget_lost_drags(
    touches: Option<Res<Touches>>,
    mut scrolls: Query<(&mut ScrollDrag, &mut Overscroll)>,
    mut commands: Commands,
) {
    let Some(touches) = touches else {
        return;
    };
    for (mut state, mut overscroll) in &mut scrolls {
        if !state
            .pointer
            .is_some_and(|pointer| touch_lost(pointer, &touches))
        {
            continue;
        }
        overscroll.release();
        if let Some(control) = state.held.take() {
            commands.entity(control).queue_silenced(release_control);
        }
        *state = ScrollDrag {
            fling: state.fling,
            ..default()
        };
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

/// A touch on a flinging scroll catches it: the scroll stops, and the
/// control under the touch is held off, so lifting doesn't activate it.
fn catch_flings(
    mut presses: MessageReader<PointerPress>,
    parents: Query<&ChildOf>,
    controls: Controls,
    mut scrolls: Query<&mut ScrollDrag>,
    mut commands: Commands,
) {
    for press in presses.read() {
        let mut caught = None;
        for area in path(press.entity, &parents) {
            if let Ok(mut state) = scrolls.get_mut(area)
                && state.flinging()
            {
                state.fling = 0.0;
                caught.get_or_insert(area);
            }
        }
        let Some(scroll) = caught else {
            continue;
        };
        if let Some(control) = control_of(press.entity, &parents, &controls)
            && let Ok(mut state) = scrolls.get_mut(scroll)
        {
            commands.entity(control).queue_silenced(hold_control);
            state.held = Some(control);
            state.pointer = Some(press.pointer.id);
        }
    }
}

/// The touch that caught a fling lifts without dragging: the control it
/// held off is enabled again (a drag lets go in `end_drags`). Picking
/// sends the click before the release, so the control has refused it.
fn let_go_caught(
    mut releases: MessageReader<PointerRelease>,
    parents: Query<&ChildOf>,
    mut scrolls: Query<&mut ScrollDrag>,
    mut commands: Commands,
) {
    for released in releases.read() {
        for area in path(released.entity, &parents) {
            let Ok(mut state) = scrolls.get_mut(area) else {
                continue;
            };
            if state.scrolling {
                continue;
            }
            if let Some(control) = state.held.take() {
                commands.entity(control).queue_silenced(release_control);
                state.pointer = None;
            }
        }
    }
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

/// Has every control at or under `root` that would activate on press tap
/// instead while it is inside a scroll, and let go of each that is not
/// ([`TapsInScroll`]). Inside a scroll is under one by `ChildOf`, which
/// the drag that must start on it comes up through.
fn tap_where_scrolled(world: &mut World, root: Entity) {
    if world.get_entity(root).is_err() {
        return;
    }
    let above = std::iter::successors(world.get::<ChildOf>(root), |c| world.get::<ChildOf>(c.0));
    let in_scroll = above
        .map(ChildOf::parent)
        .any(|e| world.entity(e).contains::<Scroll>());
    let mut stack = vec![(root, in_scroll)];
    let mut turned = Vec::new();
    while let Some((entity, in_scroll)) = stack.pop() {
        let node = world.entity(entity);
        let taps = node.contains::<TapsInScroll>();
        if (taps || node.contains::<ActivateOnPress>()) && taps != in_scroll {
            turned.push((entity, in_scroll));
        }
        let below = in_scroll || node.contains::<Scroll>();
        if let Some(children) = node.get::<Children>() {
            stack.extend(children.iter().map(|child| (child, below)));
        }
    }
    // Holding one may run a game's observers, which may despawn another.
    for (entity, in_scroll) in turned {
        if let Ok(node) = world.get_entity_mut(entity) {
            hold::holding::<TapsInScroll>(in_scroll)(node);
        }
    }
}

/// Has a control given `ActivateOnPress` tap instead if it is inside a
/// scroll, at the next command flush. One held already is held by the
/// hold, which takes it off again.
fn tap_on_press_in_scroll(
    insert: On<Insert<ActivateOnPress>>,
    held: Query<(), With<TapsInScroll>>,
    mut commands: Commands,
) {
    let entity = insert.entity;
    if !held.contains(entity) {
        commands.queue(move |world: &mut World| tap_where_scrolled(world, entity));
    }
}

/// Has the controls at or under a node whose place among the scrolls may
/// have changed tap while inside a scroll, and activate on press once out
/// of every scroll, at the next command flush: a node given a parent or
/// made a root, or given a scroll or no longer one (`E` is an `Insert` or
/// a `Remove` of [`ChildOf`] or [`Scroll`]). Only while some control would
/// activate on press: otherwise there is nothing to walk.
fn tap_where_moved<E>(moved: On<E>, on_press: OnPress, mut commands: Commands)
where
    E: EventPattern<Event: EntityEvent>,
{
    if !on_press.is_empty() {
        let entity = moved.event().event_target();
        commands.queue(move |world: &mut World| tap_where_scrolled(world, entity));
    }
}

/// Controls that would activate on press, held to a tap or not.
type OnPress<'w, 's> = Query<'w, 's, (), Or<(With<ActivateOnPress>, With<TapsInScroll>)>>;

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
            .add_message::<PointerCancel>()
            .add_message::<TouchInput>()
            .add_observer(tap_on_press_in_scroll)
            .add_observer(tap_where_moved::<Insert<ChildOf>>)
            .add_observer(tap_where_moved::<Remove<ChildOf>>)
            .add_observer(tap_where_moved::<Insert<Scroll>>)
            .add_observer(tap_where_moved::<Remove<Scroll>>)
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
                    // A touch that lands on a flinging scroll and lifts in
                    // one frame: the fling is caught, and the control it
                    // held off is let go, in that order, or the control
                    // stays held. A control no area holds any more is let
                    // go of once the drags have ended.
                    (catch_flings, let_go_caught, end_drags, let_go_of_strays)
                        .chain()
                        .in_set(UiPhase::Input),
                ),
            )
            .add_systems(Update, fling.in_set(UiPhase::Behaviour));
        hold::watch::<HeldByScroll>(app);
        hold::watch::<TapsInScroll>(app);
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        input::InputPlugin, input_focus::InputFocusPlugin, scene::ScenePlugin, ui::UiScale,
    };

    use bevy::{
        picking::{cursor::EntityCursor, events::PointerClick, pointer::PointerId},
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
        app.world_mut().get_mut::<ScrollDrag>(scroll).unwrap().held = Some(control);
        hold_control(app.world_mut().entity_mut(control));
    }

    /// Has the scroll around `control` let go of it, as a drag's end does.
    fn let_go_in_scroll(app: &mut App, control: Entity) {
        let scroll = app
            .world_mut()
            .query_filtered::<Entity, With<Scroll>>()
            .single(app.world())
            .unwrap();
        app.world_mut().get_mut::<ScrollDrag>(scroll).unwrap().held = None;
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
        assert!(!app.world().entity(inner).contains::<TapsInScroll>());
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
        app.world_mut().trigger(PointerDrag {
            entity: on,
            pointer,
            button: bevy::picking::pointer::PointerButton::Primary,
            distance: Vec2::ZERO,
            delta,
        });
        app.update();
    }

    fn drag_by(app: &mut App, on: Entity, delta: Vec2) {
        drag_with(app, touch(), on, delta);
    }

    fn drag(app: &mut App, on: Entity, dy: f32) {
        drag_by(app, on, Vec2::new(0.0, dy));
    }

    /// Sends a pointer event as picking does: triggered, to bubble up from
    /// its target, and written as a message.
    fn pick<E>(app: &mut App, event: E)
    where
        E: Message + Clone + for<'a> bevy::ecs::event::Event<Trigger<'a>: Default>,
    {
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

    /// A fling lights the edge it runs into in the frame it does, and its
    /// glow shows that frame, as lit as the edge.
    ///
    /// Wrong answer: drawing the glows before the fling has moved on, a
    /// frame late.
    #[test]
    fn a_fling_lights_its_edge_in_the_frame_it_hits() {
        let mut app = app();
        let (scroll, button) = scroll(&mut app);
        paced(&mut app);
        for _ in 0..6 {
            drag(&mut app, button, -20.0);
        }
        end_drag_on(&mut app, button);
        for _ in 0..120 {
            app.update();
            if fling_speed(&app, scroll) == 0.0 {
                break;
            }
        }
        let lit = app.world().get::<Overscroll>(scroll).unwrap();
        let lit = lit.glow(Edge::Bottom);
        assert!(lit > 0.0, "the fling hit the bottom");
        let world = app.world_mut();
        let mut glows = world.query::<(&crate::overscroll::EdgeGlow, &BackgroundGradient)>();
        let lights: Vec<_> = glows
            .iter(world)
            .map(|(glow, fill)| {
                let Gradient::Radial(light) = &fill.0[0] else {
                    panic!("a radial light")
                };
                (glow.edge(), light.stops[0].color.alpha())
            })
            .collect();
        assert_eq!(lights, [(Edge::Bottom, 0.9 * lit)]);
    }

    /// A fling that runs into an edge lights it as its speed says, at any
    /// frame rate: the frame it hits draws the edge as lit as
    /// [`Overscroll::absorb`] makes it, slow flings and long frames too.
    ///
    /// Wrong answer: fading the light in the frame it is struck, before it
    /// is drawn, so that a fling slower than about 100 dp a second at 60
    /// frames a second (200 at 30) draws no glow at all, and a faster one
    /// peaks dimmer the longer the frame.
    #[test]
    fn a_fling_lights_its_edge_as_its_speed_says() {
        for (fps, speed) in [(60.0, 80.0), (30.0, 150.0), (60.0, 2000.0)] {
            let mut app = app();
            let (scroll, _) = scroll(&mut app);
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1.0 / fps),
            ));
            app.update();
            // At its end, flinging on toward it.
            app.world_mut().get_mut::<ScrollPosition>(scroll).unwrap().y = 200.0;
            app.world_mut().get_mut::<ScrollDrag>(scroll).unwrap().fling = speed;
            app.update();
            let (_, hit_at) = fling_step(speed, 1.0 / fps as f32);
            // As if pulled that far.
            let lit = crate::overscroll::lit(hit_at * crate::overscroll::ABSORB_SECONDS);
            assert!(lit > 0.0);
            let edges = app.world().get::<Overscroll>(scroll).unwrap();
            assert_eq!(edges.glow(Edge::Bottom), lit, "{speed} dp/s at {fps} fps");
            let world = app.world_mut();
            let mut glows = world.query::<(&crate::overscroll::EdgeGlow, &BackgroundGradient)>();
            let lights: Vec<_> = glows
                .iter(world)
                .map(|(glow, fill)| {
                    let Gradient::Radial(light) = &fill.0[0] else {
                        panic!("a radial light")
                    };
                    (glow.edge(), light.stops[0].color.alpha())
                })
                .collect();
            assert_eq!(
                lights,
                [(Edge::Bottom, 0.9 * lit)],
                "{speed} dp/s at {fps} fps"
            );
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
