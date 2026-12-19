//! [`Pager`]: a page among a number of pages, turned by buttons, or by a
//! swipe on a [`PageSwipe`] area.

use bevy::{
    picking::events::PointerDrag,
    prelude::*,
    ui::{InteractionDisabled, UiScale},
    ui_widgets::Activate,
};

use super::PartsMoved;
use super::carousel::{Carousel, ReducedMotion, release_target};
use crate::{
    grip::{End, Finger, Fingers, FingersDown, Grip, Lift, Off, Taken, path, taken_around},
    hold,
    overscroll::{Edge, Overscroll},
    scroll::{DRAG_SLOP, ScrollDrag, claim, claim_all_inside},
};

/// A page among `pages`, for a list too long for one screen, turned by the
/// [`PagerStep`] buttons among its descendants, or by a swipe on a
/// [`PageSwipe`] around it. Pages count from 0.
///
/// The steps move `page` within `0..pages` and trigger a [`PageChanged`]
/// on the pager; an observer shows that page. Setting `page` from code
/// triggers nothing.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct Pager {
    pub page: usize,
    pub pages: usize,
}

impl Pager {
    /// Goes to `page`, kept within `0..pages`: as setting `page`, it
    /// triggers nothing (a [`Carousel`] pans there).
    pub fn go_to(&mut self, page: usize) {
        self.page = page.min(self.pages.saturating_sub(1));
    }

    /// The page one step `step`'s way, kept within `0..pages`.
    pub fn turned(&self, step: PagerStep) -> usize {
        match step {
            PagerStep::Previous => self.page.saturating_sub(1),
            PagerStep::Next => self
                .page
                .saturating_add(1)
                .min(self.pages.saturating_sub(1)),
        }
    }
}

/// Which way a [`Pager`]'s step turns the page. A step that has nowhere to
/// turn (back on the first page, on on the last) is locked
/// (`InteractionDisabled`), and let go of once it has, held so by the rule
/// of [`crate::hold`]: a lock the game puts on a step, or takes off, is
/// the step's once nothing in the kit holds it locked. Given anew by an
/// insert, not changed in place, so its lock follows it as it is given.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
#[component(immutable)]
pub enum PagerStep {
    #[default]
    Previous,
    Next,
}

/// Triggered on a [`Pager`] when its steps turn it to a new page.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct PageChanged {
    pub entity: Entity,
    pub page: usize,
}

/// Turns the pager `entity` one step, telling the game if the page moved.
fn turn(entity: Entity, step: PagerStep, pagers: &mut Query<&mut Pager>, commands: &mut Commands) {
    let Ok(mut pager) = pagers.get_mut(entity) else {
        return;
    };
    let page = pager.turned(step);
    if page != pager.page {
        pager.page = page;
        commands.trigger(PageChanged { entity, page });
    }
}

/// A pager's step with nowhere to turn: held locked.
#[derive(Debug, Default)]
pub(crate) struct NowhereToTurn;

hold::holder!(NowhereToTurn, InteractionDisabled, kit);

/// Locks each pager's step that has nowhere to turn, and lets go of
/// every other: a step is held exactly while the pager it turns (the
/// nearest around it) has nowhere to turn it to. In a frame a pager
/// turned, or a part or what is around one came, went or moved
/// ([`PartsMoved`]), so a step moved under a pager, or out from under it,
/// or one that stops being a step, is locked or let go of as it is, as a
/// stepper's keys are. A frame with none of these costs nothing here.
pub(super) fn disable_pager_steps(
    moved: Res<PartsMoved>,
    turned: Query<(), Changed<Pager>>,
    steps: Query<(Entity, &PagerStep, Has<NowhereToTurn>)>,
    strays: Query<Entity, (With<NowhereToTurn>, Without<PagerStep>)>,
    parents: Query<&ChildOf>,
    pagers: Query<&Pager>,
    mut commands: Commands,
) {
    if !moved.is_changed() && turned.is_empty() {
        return;
    }
    for (entity, &step, held) in &steps {
        let nowhere = parents
            .iter_ancestors(entity)
            .find_map(|ancestor| pagers.get(ancestor).ok())
            .is_some_and(|pager| pager.turned(step) == pager.page);
        if nowhere != held {
            commands
                .entity(entity)
                .queue_silenced(hold::holding::<NowhereToTurn>(nowhere));
        }
    }
    for entity in &strays {
        commands
            .entity(entity)
            .queue_silenced(hold::holding::<NowhereToTurn>(false));
    }
}

pub(super) fn turn_pager(
    activate: On<Activate>,
    steps: Query<&PagerStep>,
    parents: Query<&ChildOf>,
    mut pagers: Query<&mut Pager>,
    mut commands: Commands,
) {
    let Ok(&step) = steps.get(activate.entity) else {
        return;
    };
    let Some(entity) = parents
        .iter_ancestors(activate.entity)
        .find(|&ancestor| pagers.contains(ancestor))
    else {
        return;
    };
    turn(entity, step, &mut pagers, &mut commands);
}

/// How far, in dp, a swipe goes sideways to turn the page, unless its
/// area says otherwise (see [`SwipeThreshold`]).
pub const SWIPE_DISTANCE: f32 = 48.0;

/// How fast, in dp per second, a swipe let go of while moving turns the
/// page however short it went: a flick.
pub const FLICK_VELOCITY: f32 = 400.0;

/// How long, in seconds, a finger may hold still before it lets go and
/// still flick: held longer, it has stopped.
const FLICK_WINDOW: f32 = 0.1;

/// How much of each new measure of a swipe's speed its velocity takes: a
/// little smoothing, against a touch's jitter.
const VELOCITY_SMOOTHING: f32 = 0.6;

/// How far, in dp, a swipe on this [`PageSwipe`] area goes sideways to turn
/// the page without a flick, in place of [`SWIPE_DISTANCE`]: a screen
/// that slides with the finger turns once it is half way, say. The game
/// may change it as it goes (the window resized); a swipe uses the value
/// it has when it ends.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct SwipeThreshold(pub f32);

impl Default for SwipeThreshold {
    fn default() -> Self {
        SwipeThreshold(SWIPE_DISTANCE)
    }
}

/// An area a sideways swipe turns the [`Pager`] in (the area itself, or
/// its first pager among its descendants): to the left for the next page,
/// to the right for the previous one, as a phone turns pages. Put it
/// around the list and its pager, so the whole list can be swiped.
///
/// Let go, a swipe turns the page once it has gone [`SWIPE_DISTANCE`] (or
/// the area's [`SwipeThreshold`]), or if it is let go of moving at
/// [`FLICK_VELOCITY`] or faster, however short: a flick, as a phone turns
/// pages. A flick back against the way it went turns nothing.
///
/// A drag decides its way once it passes [`DRAG_SLOP`]: sideways, it is
/// the swipe's, and a [`Scroll`](crate::scroll::Scroll) around
/// the area doesn't move; up or down, it is the scroll's. A swipe that
/// starts on a button doesn't press it. Swiped past the first or last
/// page, the area lights the edge it is pulled toward, by how far the
/// finger went since the swipe took the drag (a carousel's: by how far
/// its pan was pulled, the same).
///
/// Only a pointer's primary button swipes (a touch, a pen, the mouse's
/// left button): a right or middle button dragged on the area turns
/// nothing, and pans no carousel.
///
/// An area follows one finger at a time (the decision record
/// `follow-one-finger-per-drag-area` says how): a second finger doesn't
/// move the swipe, and once the drag is the swipe's, the control under
/// that finger is held off and doesn't activate on its lift; the first
/// finger lifting, the second carries it on. A control given
/// `ActivateOnPress` in the area activates on a tap instead, as in a
/// [`Scroll`](crate::scroll::Scroll): a swipe must be able to start on it
/// (decided as it is given `ActivateOnPress`: see
/// [`tap_inside_drag_areas`](crate::scroll::tap_inside_drag_areas)). Inside a
/// list or area that has the gesture, an area that hasn't takes none.
///
/// Areas nest, as a paged table in a paged screen: an inner area with
/// nothing to turn (no pager, or a single page) leaves its sideways drags
/// to the area around it. One with pages keeps them, even past its first
/// or last page, where its edge lights: a swipe too many doesn't turn the
/// page around it.
#[derive(Component, Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(Overscroll)]
pub struct PageSwipe {
    /// Who is on the drag: the finger it follows, and the controls held
    /// off under each finger.
    grip: Grip,
    /// How far the current drag has gone, in dp.
    travelled: Vec2,
    /// Whether the drag is this area's swipe (`Some(true)`), not its own
    /// (`Some(false)`: up or down, or sideways with nothing to turn, left
    /// to an area around it), or not yet decided.
    sideways: Option<bool>,
    /// How far the drag had gone sideways, in dp, when the swipe took it:
    /// a pull past the first or last page counts from there, as a
    /// carousel's pan follows the finger from there.
    taken: f32,
    /// How fast the drag is going, in dp per second, as of its last move;
    /// zero once the finger has held still for [`FLICK_WINDOW`].
    velocity: Vec2,
    /// When the drag last moved, in seconds of [`Time`], and how far it
    /// has gone since, in a frame not yet measured.
    moved: Option<(f32, Vec2)>,
}

impl PageSwipe {
    /// How far the current drag has gone, in dp; zero between drags. A
    /// game can follow a swipe with it, as a scene that turns with the
    /// finger.
    pub fn travelled(&self) -> Vec2 {
        self.travelled
    }

    /// Whether the current drag is this area's swipe (`Some(true)`), not
    /// its own (`Some(false)`), or not yet decided (`None`, also between
    /// drags).
    pub fn sideways(&self) -> Option<bool> {
        self.sideways
    }

    /// How fast the current drag is going, in dp per second, as of its
    /// last move: zero once the finger has held still for a tenth of a
    /// second (it would no longer flick), and between drags.
    pub fn velocity(&self) -> Vec2 {
        self.velocity
    }

    /// Whether a finger on the area's drag holds `control` off.
    pub(crate) fn claims(&self, control: Entity) -> bool {
        self.grip.claims(control)
    }

    /// The finger the area has the gesture under: the one it follows,
    /// once the drag is its swipe.
    pub(crate) fn gesture(&self) -> Option<Finger> {
        self.grip.followed().filter(|_| self.sideways == Some(true))
    }

    /// Adds a move of `delta` dp at `now` seconds: measures the drag's
    /// speed over the time since the last move (moves in the same frame
    /// count together).
    fn track(&mut self, delta: Vec2, now: f32) {
        self.travelled += delta;
        let Some((at, pending)) = self.moved else {
            // The first move: no time to measure it over yet.
            self.moved = Some((now, Vec2::ZERO));
            return;
        };
        let pending = pending + delta;
        let dt = now - at;
        if dt <= 0.0 {
            self.moved = Some((at, pending));
            return;
        }
        let instant = pending / dt;
        self.velocity = if self.velocity == Vec2::ZERO {
            instant
        } else {
            self.velocity.lerp(instant, VELOCITY_SMOOTHING)
        };
        self.moved = Some((now, Vec2::ZERO));
    }

    /// Forgets the drag's speed if the finger has held still since its
    /// last move for longer than [`FLICK_WINDOW`], as of `now`.
    fn hold_still(&mut self, now: f32) {
        if let Some((at, pending)) = self.moved
            && pending == Vec2::ZERO
            && now - at > FLICK_WINDOW
        {
            self.velocity = Vec2::ZERO;
        }
    }

    /// How fast the drag was going as it was let go of at `now`: still, if
    /// the finger had stopped.
    fn release_velocity(&self, now: f32) -> Vec2 {
        match self.moved {
            Some((at, _)) if now - at <= FLICK_WINDOW => self.velocity,
            _ => Vec2::ZERO,
        }
    }
}

/// Which way a drag by `travelled` dp goes, once it is far enough to tell:
/// sideways if more across than up or down.
fn sideways(travelled: Vec2) -> Option<bool> {
    (travelled.length() >= DRAG_SLOP).then(|| travelled.x.abs() > travelled.y.abs())
}

/// The step a sideways swipe by `dx` dp, let go of at `vx` dp per second,
/// turns: if it went `threshold` dp, or was flicked its way. A flick back
/// turns nothing, however far it went.
pub(super) fn swipe_step(dx: f32, vx: f32, threshold: f32) -> Option<PagerStep> {
    let step = |toward: f32| {
        if toward < 0.0 {
            PagerStep::Next
        } else {
            PagerStep::Previous
        }
    };
    if vx.abs() >= FLICK_VELOCITY {
        return (dx != 0.0 && dx.signum() == vx.signum()).then(|| step(vx));
    }
    (dx != 0.0 && dx.abs() >= threshold).then(|| step(dx))
}

/// The pager a swipe on `area` turns: the area's own; or else the first
/// [`Carousel`] among its descendants (a whole screen swiped to pan the
/// carousel in it), or else their first pager.
pub(super) fn pager_of(
    area: Entity,
    children: &Query<&Children>,
    pagers: &Query<&Pager>,
    carousels: &Query<(), With<Carousel>>,
) -> Option<Entity> {
    if pagers.contains(area) {
        return Some(area);
    }
    children
        .iter_descendants(area)
        .find(|&e| carousels.contains(e) && pagers.contains(e))
        .or_else(|| {
            children
                .iter_descendants(area)
                .find(|&e| pagers.contains(e))
        })
}

/// The edge a swipe by `dx` dp pulls past, and how far, on a pager at its
/// first or last page.
fn pulled_past(pager: &Pager, dx: f32) -> Option<(Edge, f32)> {
    let last = pager.pages.saturating_sub(1);
    if dx < 0.0 && pager.page >= last {
        Some((Edge::Right, -dx))
    } else if dx > 0.0 && pager.page == 0 {
        Some((Edge::Left, dx))
    } else {
        None
    }
}

/// Whether there is a page to turn: a pager, with more than one page.
fn has_pages(pager: Option<&Pager>) -> bool {
    pager.is_some_and(|pager| pager.pages > 1)
}

pub(super) fn swipe_pages(
    mut drag: On<PointerDrag>,
    mut swipes: Query<(&mut PageSwipe, &mut Overscroll)>,
    (children, pagers, carousels): (Query<&Children>, Query<&Pager>, Query<(), With<Carousel>>),
    down: FingersDown,
    (ui_scale, time, reduced, scrolls): (
        Res<UiScale>,
        Res<Time>,
        Res<ReducedMotion>,
        Query<&ScrollDrag>,
    ),
    mut commands: Commands,
) {
    let area = drag.entity;
    let inside_another = down
        .parents
        .iter_ancestors(area)
        .any(|ancestor| swipes.contains(ancestor));
    let around = taken_around(area, &down.parents, |e| {
        swipes
            .get(e)
            .ok()
            .and_then(|(swipe, _)| swipe.gesture())
            .or_else(|| scrolls.get(e).ok().and_then(ScrollDrag::gesture))
    });
    let Ok((mut swipe, mut overscroll)) = swipes.get_mut(area) else {
        return;
    };
    if around && swipe.sideways != Some(true) {
        // The drag is the area's around, whose gesture this is.
        return;
    }
    let Some(finger) = Finger::of(drag.pointer.id, drag.button) else {
        // Another button than the primary drags nothing.
        return;
    };
    if !swipe.grip.follow(finger) {
        // Another finger's: the area follows one. Once the swipe has the
        // gesture, this finger is part of it, and a scroll around doesn't
        // take it either.
        if swipe.sideways == Some(true) {
            drag.propagate(false);
        }
        return;
    }
    swipe.track(
        drag.delta / ui_scale.0.max(f32::EPSILON),
        time.elapsed_secs(),
    );
    let pager_entity = pager_of(area, &children, &pagers, &carousels);
    let pager = pager_entity.and_then(|e| pagers.get(e).ok());
    if swipe.sideways.is_none() {
        swipe.sideways = sideways(swipe.travelled).map(|sideways| {
            // With nothing to turn, it goes to the area around, if any.
            sideways && (has_pages(pager) || !inside_another)
        });
        if swipe.sideways == Some(true) {
            swipe.taken = swipe.travelled.x;
            if let Some(control) = down.control_of(drag.original_event_target()) {
                claim(&mut swipe.grip, finger, control, &mut commands);
            }
            claim_all_inside(&mut swipe.grip, area, &down, &mut commands);
        }
    }
    if swipe.sideways == Some(true) {
        // The swipe's: a scroll around it stays put.
        drag.propagate(false);
        // A carousel lights the edge itself, as far as its pan was pulled
        // (see `move_carousels`), unless it cuts.
        let panned = pager_entity.is_some_and(|e| carousels.contains(e)) && !reduced.0;
        if !panned {
            // Past the first or last page, the edge it pulls toward lights,
            // as far as the finger went since the swipe took the drag.
            let pull = pager.and_then(|pager| pulled_past(pager, swipe.travelled.x - swipe.taken));
            overscroll.set(Edge::Left, 0.0);
            overscroll.set(Edge::Right, 0.0);
            if let Some((edge, dp)) = pull {
                overscroll.set(edge, dp);
            }
        }
    }
}

/// The swipes [`forget_lost_swipes`] ended, for [`end_swipes`] to end as
/// a cancel ends one.
#[derive(Resource, Default)]
pub(crate) struct LostSwipes(Vec<(Entity, PageSwipe)>);

/// Lets go of each lost touch on a swipe area (see
/// [`touch_lost`](crate::scroll::touch_lost)) as a cancel, through the
/// area's one lift path: a lost touch the swipe follows hands it to a
/// finger still down inside the area, or ends it, turning nothing (and
/// [`end_swipes`] lets a carousel's pan go, as for a cancel); another's
/// drops what it held. Ordered as
/// [`forget_lost_drags`](crate::scroll::forget_lost_drags), for the same
/// reasons.
pub(crate) fn forget_lost_swipes(
    touches: Option<Res<Touches>>,
    mut swipes: Query<(Entity, &mut PageSwipe, &mut Overscroll)>,
    scrolls: Query<(Entity, &ScrollDrag)>,
    down: FingersDown,
    mut lost_swipes: ResMut<LostSwipes>,
) {
    let Some(touches) = touches else {
        return;
    };
    let lost = |finger: Finger| crate::scroll::touch_lost(finger.pointer, &touches);
    let mut taken = Taken::new(
        swipes
            .iter()
            .map(|(area, swipe, ..)| (area, swipe.gesture()))
            .chain(
                scrolls
                    .iter()
                    .map(|(area, state, ..)| (area, state.gesture())),
            ),
    );
    for (area, mut swipe, mut overscroll) in &mut swipes {
        let gone: Vec<_> = swipe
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
            if let Some(ended) = lift_off((&mut swipe, &mut overscroll), lift, next) {
                lost_swipes.0.push((area, ended));
            }
            taken.set(area, swipe.gesture());
        }
    }
}

/// Follows each swipe area's fingers (see [`grip`](crate::grip)): a press
/// on an area another finger swipes is held off; a lift ends the swipe,
/// or hands it over.
///
/// As the finger the swipe follows lifts, or is cancelled, the swipe is
/// handed to another finger down inside the area, if any (but one another
/// area has the gesture under), which carries it on from where it is (a
/// carousel's pan with it), its speed measured afresh. Otherwise the swipe
/// ends, and turns the page if it went far enough, or commits a carousel
/// to a page; a cancelled one turns nothing. Each finger off the area
/// drops what it held.
pub(crate) fn end_swipes(
    mut fingers: Fingers,
    mut swipes: Query<(
        Entity,
        &mut PageSwipe,
        &mut Overscroll,
        Option<&SwipeThreshold>,
    )>,
    (children, carousels): (Query<&Children>, Query<(), With<Carousel>>),
    (mut pagers, mut panned): (
        Query<&mut Pager>,
        Query<(&mut Carousel, Option<&ComputedNode>)>,
    ),
    (time, reduced, scrolls): (Res<Time>, Res<ReducedMotion>, Query<(Entity, &ScrollDrag)>),
    mut lost: ResMut<LostSwipes>,
    mut commands: Commands,
) {
    for (finger, target) in fingers.presses() {
        let Some(control) = fingers.down.control_of(target) else {
            continue;
        };
        // The innermost area that has the gesture holds the control.
        let taken = path(target, &fingers.down.parents).find(|&area| {
            swipes
                .get(area)
                .is_ok_and(|(_, swipe, _, _)| swipe.sideways == Some(true))
        });
        if let Some(Ok((_, mut swipe, _, _))) = taken.map(|area| swipes.get_mut(area)) {
            claim(&mut swipe.grip, finger, control, &mut commands);
        }
    }
    let lifts = fingers.lifts();
    let mut taken = Taken::new(
        swipes
            .iter()
            .map(|(area, swipe, ..)| (area, swipe.gesture()))
            .chain(
                scrolls
                    .iter()
                    .map(|(area, state, ..)| (area, state.gesture())),
            ),
    );
    // Those lost this frame end as cancelled ones.
    let mut ended: Vec<_> = lost
        .0
        .drain(..)
        .map(|(area, swiped)| {
            let threshold = swipes
                .get(area)
                .ok()
                .and_then(|(.., threshold)| threshold.copied());
            (area, swiped, false, threshold)
        })
        .collect();
    for (area, mut swipe, mut overscroll, threshold) in &mut swipes {
        // Only an area a lift concerns is written.
        for lift in fingers.off(&swipe.grip, &lifts) {
            let next = || fingers.down.next_inside(area, &taken, |_| false);
            if let Some(swiped) = lift_off((&mut swipe, &mut overscroll), lift, next) {
                ended.push((area, swiped, lift.end == End::Lifted, threshold.copied()));
            }
            taken.set(area, swipe.gesture());
        }
    }
    for (area, ended, may_turn, threshold) in ended {
        if ended.sideways != Some(true) {
            continue;
        }
        let Some(pager) = pager_of(area, &children, &pagers.as_readonly(), &carousels) else {
            continue;
        };
        let vx = ended.release_velocity(time.elapsed_secs()).x;
        if !reduced.0
            && let Ok((mut carousel, node)) = panned.get_mut(pager)
        {
            let width = node.map_or(0.0, |node| node.size().x * node.inverse_scale_factor);
            let page = commit(&mut carousel, &ended, vx, width, may_turn, pager, &pagers);
            if let Some(page) = page {
                go(pager, page, &mut pagers, &mut commands);
            }
            continue;
        }
        if !may_turn {
            continue;
        }
        let threshold = threshold.unwrap_or_default().0;
        let Some(step) = swipe_step(ended.travelled.x, vx, threshold) else {
            continue;
        };
        turn(pager, step, &mut pagers, &mut commands);
    }
}

/// `lift`'s finger is off the swipe area: see [`end_swipes`]. Returns
/// the swipe, if it ended.
fn lift_off(
    (swipe, overscroll): (&mut PageSwipe, &mut Overscroll),
    lift: Lift,
    next: impl FnOnce() -> Option<Finger>,
) -> Option<PageSwipe> {
    match swipe.grip.lift(lift.finger, next) {
        Off::Kept => None,
        Off::HandedOver => {
            swipe.velocity = Vec2::ZERO;
            swipe.moved = None;
            // Before the drag picks its way, the new finger's own drag
            // picks it.
            if swipe.sideways.is_none() {
                swipe.travelled = Vec2::ZERO;
            }
            None
        }
        Off::Ended => {
            overscroll.release();
            Some(std::mem::take(swipe))
        }
    }
}

/// Forgets the speed of each swipe whose finger holds still: one let go
/// now wouldn't flick, and its velocity says so.
pub(super) fn hold_swipes_still(mut swipes: Query<&mut PageSwipe>, time: Res<Time>) {
    let now = time.elapsed_secs();
    for mut swipe in &mut swipes {
        if swipe.velocity != Vec2::ZERO {
            swipe.hold_still(now);
        }
    }
}

/// Lets go of a carousel panned by the swipe that `ended`, let go of at
/// `vx` dp a second, across pages `width` dp wide: the pan stays where the
/// finger left it, to spring on from there; returns the page it commits
/// to, unless the touch was cancelled (`may_turn` false).
fn commit(
    carousel: &mut Carousel,
    ended: &PageSwipe,
    vx: f32,
    width: f32,
    may_turn: bool,
    entity: Entity,
    pagers: &Query<&mut Pager>,
) -> Option<usize> {
    let pager = *pagers.get(entity).ok()?;
    let last = pager.pages.saturating_sub(1);
    let pan = carousel.let_go(ended.travelled.x, width, last as f32);
    may_turn.then(|| release_target(pan, ended.travelled.x, vx, pager.page, last))
}

/// Commits the pager `entity` to `page`, telling the game if it moved.
fn go(entity: Entity, page: usize, pagers: &mut Query<&mut Pager>, commands: &mut Commands) {
    let Ok(mut pager) = pagers.get_mut(entity) else {
        return;
    };
    if page != pager.page {
        pager.page = page;
        commands.trigger(PageChanged { entity, page });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swipe_reports_its_drag() {
        let idle = PageSwipe::default();
        assert_eq!(idle.travelled(), Vec2::ZERO);
        assert_eq!(idle.sideways(), None);
        let swiping = PageSwipe {
            travelled: Vec2::new(-40.0, 3.0),
            sideways: Some(true),
            ..default()
        };
        assert_eq!(swiping.travelled(), Vec2::new(-40.0, 3.0));
        assert_eq!(swiping.sideways(), Some(true));
    }

    /// A finger held still keeps its speed for the flick window, then
    /// reads as still, as a release then would; moving again, it is
    /// measured afresh.
    #[test]
    fn a_swipe_held_still_forgets_its_speed() {
        let mut swipe = PageSwipe::default();
        for frame in 0..5 {
            swipe.track(Vec2::new(-6.0, 0.0), frame as f32 / 60.0);
        }
        let moved = 4.0 / 60.0;
        assert!((swipe.velocity().x + 360.0).abs() < 1.0);
        swipe.hold_still(moved + FLICK_WINDOW * 0.9);
        assert_eq!(
            swipe.velocity(),
            swipe.release_velocity(moved + FLICK_WINDOW * 0.9)
        );
        assert!(swipe.velocity().x < -350.0, "still within the window");
        swipe.hold_still(moved + FLICK_WINDOW * 1.1);
        assert_eq!(swipe.velocity(), Vec2::ZERO, "held still");
        assert_eq!(
            swipe.release_velocity(moved + FLICK_WINDOW * 1.1),
            Vec2::ZERO
        );
        swipe.track(Vec2::new(-6.0, 0.0), moved + 0.2);
        swipe.track(Vec2::new(-6.0, 0.0), moved + 0.2 + 1.0 / 60.0);
        assert!(swipe.velocity().x < -100.0, "moving again");
    }

    #[test]
    fn a_drag_goes_the_way_it_went_most() {
        assert_eq!(sideways(Vec2::new(5.0, 5.0)), None, "within the slop");
        assert_eq!(sideways(Vec2::new(-9.0, 3.0)), Some(true));
        assert_eq!(sideways(Vec2::new(3.0, 9.0)), Some(false));
    }

    #[test]
    fn a_swipe_pulls_past_the_first_and_last_pages() {
        let first = Pager { page: 0, pages: 3 };
        let last = Pager { page: 2, pages: 3 };
        assert_eq!(pulled_past(&first, 30.0), Some((Edge::Left, 30.0)));
        assert_eq!(pulled_past(&first, -30.0), None, "a next page");
        assert_eq!(pulled_past(&last, -30.0), Some((Edge::Right, 30.0)));
        assert_eq!(pulled_past(&last, 30.0), None, "a page before");
        let only = Pager { page: 0, pages: 1 };
        assert!(pulled_past(&only, 30.0).is_some() && pulled_past(&only, -30.0).is_some());
    }

    #[test]
    fn a_swipe_turns_a_step_once_far_enough() {
        let step = |dx| swipe_step(dx, 0.0, SWIPE_DISTANCE);
        assert_eq!(step(-SWIPE_DISTANCE), Some(PagerStep::Next));
        assert_eq!(step(SWIPE_DISTANCE), Some(PagerStep::Previous));
        assert_eq!(step(SWIPE_DISTANCE - 1.0), None);
        assert_eq!(step(0.0), None);
        assert_eq!(swipe_step(-150.0, 0.0, 200.0), None, "its own threshold");
        assert_eq!(swipe_step(-200.0, 0.0, 200.0), Some(PagerStep::Next));
    }

    #[test]
    fn a_flick_turns_a_step_however_short() {
        let slow = FLICK_VELOCITY - 1.0;
        assert_eq!(
            swipe_step(-20.0, -FLICK_VELOCITY, 200.0),
            Some(PagerStep::Next)
        );
        assert_eq!(
            swipe_step(20.0, FLICK_VELOCITY, 200.0),
            Some(PagerStep::Previous)
        );
        assert_eq!(swipe_step(-20.0, -slow, 200.0), None, "too slow");
        // Flicked back against the way it went: nothing turns.
        assert_eq!(swipe_step(-250.0, FLICK_VELOCITY, 200.0), None);
        assert_eq!(swipe_step(0.0, FLICK_VELOCITY, 200.0), None);
    }

    #[test]
    fn a_swipe_measures_its_speed() {
        let mut swipe = PageSwipe::default();
        swipe.track(Vec2::new(-10.0, 0.0), 1.0);
        assert_eq!(swipe.velocity(), Vec2::ZERO, "nothing to measure yet");
        swipe.track(Vec2::new(-20.0, 0.0), 1.1);
        assert!((swipe.velocity().x + 200.0).abs() < 1e-3);
        // Another move in the same frame counts with the next one.
        swipe.track(Vec2::new(-10.0, 0.0), 1.1);
        assert!((swipe.velocity().x + 200.0).abs() < 1e-3);
        swipe.track(Vec2::new(-10.0, 0.0), 1.2);
        assert!((swipe.velocity().x + 200.0).abs() < 1e-3);
        assert_eq!(swipe.travelled(), Vec2::new(-50.0, 0.0));
        swipe.track(Vec2::new(-30.0, 0.0), 1.3);
        let v = swipe.velocity().x;
        assert!(v < -200.0 && v > -300.0, "smoothed: {v}");
        assert_eq!(
            swipe.release_velocity(1.3 + FLICK_WINDOW / 2.0),
            swipe.velocity()
        );
        assert_eq!(swipe.release_velocity(1.5), Vec2::ZERO, "it had stopped");
        assert_eq!(PageSwipe::default().release_velocity(1.0), Vec2::ZERO);
    }

    #[test]
    fn a_page_turns_within_the_pages() {
        let pager = Pager { page: 0, pages: 2 };
        assert_eq!(pager.turned(PagerStep::Previous), 0);
        assert_eq!(pager.turned(PagerStep::Next), 1);
        let last = Pager { page: 1, pages: 2 };
        assert_eq!(last.turned(PagerStep::Next), 1);
        assert_eq!(Pager::default().turned(PagerStep::Next), 0);
    }
}
