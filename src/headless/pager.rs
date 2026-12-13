//! [`Pager`]: a page among a number of pages, turned by buttons, or by a
//! swipe on a [`PageSwipe`] area.

use bevy::{
    picking::events::{PointerCancel, PointerDrag, PointerDragEnd},
    prelude::*,
    ui::UiScale,
    ui_widgets::Activate,
};

use crate::{
    overscroll::{Edge, Overscroll},
    scroll::{Controls, DRAG_SLOP, control_of, hold, path, release},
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

/// Which way a [`Pager`]'s step turns the page.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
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

/// How far, in dp, a swipe goes sideways to turn the page.
pub const SWIPE_DISTANCE: f32 = 48.0;

/// An area a sideways swipe turns the [`Pager`] in (the area itself, or
/// its first pager among its descendants): to the left for the next page,
/// to the right for the previous one, as a phone turns pages. Put it
/// around the list and its pager, so the whole list can be swiped.
///
/// A drag decides its way once it passes [`DRAG_SLOP`]: sideways, it is
/// the swipe's, and a [`NeonScroll`](crate::scroll::NeonScroll) around
/// the area doesn't move; up or down, it is the scroll's. A swipe that
/// starts on a button doesn't press it. Swiped past the first or last
/// page, the area lights the edge it is pulled toward.
///
/// Areas nest, as a paged table in a paged screen: an inner area with
/// nothing to turn (no pager, or a single page) leaves its sideways drags
/// to the area around it. One with pages keeps them, even past its first
/// or last page, where its edge lights: a swipe too many doesn't turn the
/// page around it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(Overscroll)]
pub struct PageSwipe {
    /// How far the current drag has gone, in dp.
    travelled: Vec2,
    /// Whether the drag is this area's swipe (`Some(true)`), not its own
    /// (`Some(false)`: up or down, or sideways with nothing to turn, left
    /// to an area around it), or not yet decided.
    sideways: Option<bool>,
    /// The control the swipe started on, held off until it ends.
    held: Option<Entity>,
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
}

/// Which way a drag by `travelled` dp goes, once it is far enough to tell:
/// sideways if more across than up or down.
fn sideways(travelled: Vec2) -> Option<bool> {
    (travelled.length() >= DRAG_SLOP).then(|| travelled.x.abs() > travelled.y.abs())
}

/// The step a sideways swipe by `dx` dp turns, if it went far enough.
fn swipe_step(dx: f32) -> Option<PagerStep> {
    if dx <= -SWIPE_DISTANCE {
        Some(PagerStep::Next)
    } else if dx >= SWIPE_DISTANCE {
        Some(PagerStep::Previous)
    } else {
        None
    }
}

/// The pager a swipe on `area` turns: the area's own, or its first among
/// its descendants.
fn pager_of(area: Entity, children: &Query<&Children>, pagers: &Query<&Pager>) -> Option<Entity> {
    std::iter::once(area)
        .chain(children.iter_descendants(area))
        .find(|&e| pagers.contains(e))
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
    (children, pagers): (Query<&Children>, Query<&Pager>),
    parents: Query<&ChildOf>,
    controls: Controls,
    ui_scale: Res<UiScale>,
    mut commands: Commands,
) {
    let area = drag.entity;
    let inside_another = parents
        .iter_ancestors(area)
        .any(|ancestor| swipes.contains(ancestor));
    let Ok((mut swipe, mut overscroll)) = swipes.get_mut(area) else {
        return;
    };
    swipe.travelled += drag.delta / ui_scale.0.max(f32::EPSILON);
    let pager = pager_of(area, &children, &pagers).and_then(|e| pagers.get(e).ok());
    if swipe.sideways.is_none() {
        swipe.sideways = sideways(swipe.travelled).map(|sideways| {
            // With nothing to turn, it goes to the area around, if any.
            sideways && (has_pages(pager) || !inside_another)
        });
        if swipe.sideways == Some(true)
            && let Some(control) = control_of(drag.original_event_target(), &parents, &controls)
        {
            commands.entity(control).queue_silenced(hold);
            swipe.held = Some(control);
        }
    }
    if swipe.sideways == Some(true) {
        // The swipe's: a scroll around it stays put.
        drag.propagate(false);
        // Past the first or last page, the edge it pulls toward lights.
        let pull = pager.and_then(|pager| pulled_past(pager, swipe.travelled.x));
        overscroll.set(Edge::Left, 0.0);
        overscroll.set(Edge::Right, 0.0);
        if let Some((edge, dp)) = pull {
            overscroll.set(edge, dp);
        }
    }
}

/// Ends the swipes around each drag that ended (see
/// [`path`](crate::scroll::path) for why from messages): lets go of the
/// held control, and turns the page if the swipe went far enough. A
/// cancelled touch turns nothing.
pub(super) fn end_swipes(
    mut ends: MessageReader<PointerDragEnd>,
    mut cancels: MessageReader<PointerCancel>,
    parents: Query<&ChildOf>,
    mut swipes: Query<(&mut PageSwipe, &mut Overscroll)>,
    children: Query<&Children>,
    mut pagers: Query<&mut Pager>,
    mut commands: Commands,
) {
    let ended: Vec<(Entity, bool)> = ends
        .read()
        .map(|end| (end.entity, true))
        .chain(cancels.read().map(|cancel| (cancel.entity, false)))
        .collect();
    for (target, may_turn) in ended {
        for area in path(target, &parents) {
            let Ok((mut swipe, mut overscroll)) = swipes.get_mut(area) else {
                continue;
            };
            overscroll.release();
            let ended = std::mem::take(&mut *swipe);
            if let Some(control) = ended.held {
                commands.entity(control).queue_silenced(release);
            }
            if !may_turn || ended.sideways != Some(true) {
                continue;
            }
            let Some(step) = swipe_step(ended.travelled.x) else {
                continue;
            };
            if let Some(pager) = pager_of(area, &children, &pagers.as_readonly()) {
                turn(pager, step, &mut pagers, &mut commands);
            }
        }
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
            held: None,
        };
        assert_eq!(swiping.travelled(), Vec2::new(-40.0, 3.0));
        assert_eq!(swiping.sideways(), Some(true));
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
        assert_eq!(swipe_step(-SWIPE_DISTANCE), Some(PagerStep::Next));
        assert_eq!(swipe_step(SWIPE_DISTANCE), Some(PagerStep::Previous));
        assert_eq!(swipe_step(SWIPE_DISTANCE - 1.0), None);
        assert_eq!(swipe_step(0.0), None);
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
