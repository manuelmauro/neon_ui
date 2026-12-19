//! [`Carousel`]: pages side by side in a row, panned by the finger.

use crate::schedule::UiPhase;
use bevy::{
    ecs::{relationship::Relationship, system::SystemParam},
    input_focus::{FocusCause, InputFocus},
    picking::Pickable,
    prelude::*,
};

use super::pager::{FLICK_VELOCITY, PageSwipe, Pager, pager_of};
use crate::a11y::HiddenFlag;
use crate::hold::{self, Keys};
use crate::overscroll::{Edge, Overscroll};
use crate::popup::{PopupOf, UiTree, below_in, up_in};

/// How quickly a carousel's pan settles on a page, per second: a
/// critically damped spring. Let go still, the pan is 95% of the way there
/// in about 0.4 s, within a dp or two of the page in about 0.6 s, and
/// settled (see [`Carousel::settled`]) in 0.6 to 0.8 s on a phone-wide
/// carousel, the more so the further it had to go. Let go of a slow flick, it speeds up
/// from the finger's speed before it slows (to about 2.5 times it, for a
/// short flick), never passing the page.
pub const PAN_RATE: f32 = 11.0;

/// How much of each frame's speed the pan's velocity takes while dragged.
const VELOCITY_SMOOTHING: f32 = 0.5;

/// The most a drag pulls the pan past the first or last page, in pages:
/// however far the finger goes, the page gives no more than this.
pub const EDGE_GIVE: f32 = 0.2;

/// How stiff the edge is: the share of the finger's first moves past it
/// that the page follows.
const EDGE_STIFFNESS: f32 = 0.5;

/// Within this of a page, in dp, and this slow, in dp a second (half a dp a
/// frame at 60 fps), the pan has arrived: the step that ends the spring
/// skips less than half a dp of it.
const ARRIVED: f32 = 0.5;
const STILL: f32 = 30.0;

/// The same, in pages, for a carousel not laid out yet (no width).
const ARRIVED_PAGES: f32 = 1e-3;
const STILL_PAGES: f32 = 5e-2;

/// Pages in a row, one window of them on show, that a sideways swipe pans
/// through: the page under the finger follows it one to one, the next one
/// comes in from the side, and let go, the row springs to a page.
///
/// A carousel is a [`Pager`] (which it requires): `Pager::page` is the
/// committed page, `Pager::pages` how many there are. What moves is the
/// [`pan`](Carousel::pan), where along the row the carousel is, in pages
/// (0 on the first page, 1 on the second, ...): the one value the pages'
/// places follow, and that a game can follow too (a camera flying
/// between two places in a scene as the pages pan).
///
/// - **Pages** are the carousel's children marked [`CarouselPage`] with
///   their index. The carousel lays them over each other in one grid cell
///   (so it is as tall as its tallest page) and moves each by a transform
///   as far off as the pan is from it: nothing is laid out again as it
///   pans. A page fully off it is hidden; one sliding in or out, other
///   than the committed page, is shielded from taps (a drag on it still
///   pans). Only the page with the focus is on the keys and read by
///   screen readers: the committed page once the pan is half way to it,
///   and until then the page nearest the pan on the way there, from the
///   page it is leaving. The others are out of the tab order, off the
///   arrows and hidden from screen readers, whatever tab groups are on
///   them or in them, even while one slides in or out on show. The game
///   spawns the pages, all at once or only those near the pan, and may
///   rebuild them at any time.
///   Clip the carousel (`overflow: Overflow::clip_x()`) if pages should
///   not show past its sides.
/// - **The finger**: a [`PageSwipe`] on the carousel, or on an ancestor to
///   swipe a wider area (the whole screen), pans it once the drag is
///   sideways. Let go, the carousel commits to the page nearest the pan
///   (it went half way), or flicked at [`FLICK_VELOCITY`], to the next
///   page the flick's way: the same flicks a pager turns on, cancelled by
///   a finger held still or a flick back. A commit sets `Pager::page` and
///   triggers [`PageChanged`](super::PageChanged), and the pan springs to
///   it (at [`PAN_RATE`], never past it). A drag past the first or last
///   page gives a little ([`EDGE_GIVE`]) and lights that edge of the
///   swipe area. Grabbed while it springs, the pan stops under the finger
///   and follows it from there. Carousels nest as page swipes do: an inner
///   one with pages keeps its swipes, even past its ends.
/// - **From code**, set `Pager::page` (or [`Pager::go_to`]): a button, a
///   key, Back. The pan springs there as after a swipe; as a pager set
///   from code, it triggers nothing. [`PagerStep`](super::PagerStep)
///   buttons inside it turn it, and trigger `PageChanged`.
/// - **Focus**: the focus and the keys go with a page committed once the
///   pan is half way to it (more than half of it on show). A
///   [`CarouselFocus`] on it takes the focus then, and as it is spawned
///   on a page with the keys. Until then the focus stays where it was,
///   while its page is the nearest the pan: on a jump past pages, each
///   takes the keys in turn as the pan passes it, but not the focus.
///   Focus on a page off the keys is let go: as the page hands the keys
///   on, and however the focus comes there (Bevy's `AutoFocus`, the
///   game), a carousel nested on the page included.
/// - **Reduced motion**: with [`ReducedMotion`] on, nothing follows the
///   finger and the pages cut, and a swipe commits as a pager's does
///   (far enough, see [`SwipeThreshold`](super::SwipeThreshold), or
///   flicked).
///
/// Spawned (or inserted) with its pager on a page, the carousel rests
/// there: nothing slides in.
///
/// ```ignore
/// bsn! {
///     Carousel
///     Pager { pages: 3 }
///     PageSwipe
///     Node { overflow: Overflow::clip_x() }
///     on(|changed: On<PageChanged>| info!("page {}", changed.page))
///     Children [
///         CarouselPage(0) Children [ /* ... */ ]
///         --
///         CarouselPage(1) Children [ /* ... */ ]
///         --
///         CarouselPage(2) Children [ /* ... */ ]
///     ]
/// }
/// ```
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(Pager, Node)]
pub struct Carousel {
    /// Where along the row the carousel is, in pages.
    pan: f32,
    /// In pages a second.
    velocity: f32,
    /// Where the pan was when the finger took it, plus the drag that took
    /// it there: the pan is this, less the drag (before the edges resist).
    grabbed: Option<f32>,
    /// The page with the keys, for them to go on as the pan goes to the
    /// committed page ([`keys_on_the_way`]).
    keyed: Option<usize>,
}

impl Carousel {
    /// At rest on `page`.
    pub fn resting(page: usize) -> Carousel {
        Carousel {
            pan: page as f32,
            ..default()
        }
    }

    /// Where along the row the carousel is, in pages: 0 on the first
    /// page, 1 on the second; between them as it pans, and a little past
    /// the ends as a drag pulls it there.
    pub fn pan(&self) -> f32 {
        self.pan
    }

    /// Whether the finger is panning it.
    pub fn dragging(&self) -> bool {
        self.grabbed.is_some()
    }

    /// Whether the pan is still, on a page: the spring has come within half
    /// a dp of it, slower than half a dp a frame, and stepped onto it.
    pub fn settled(&self) -> bool {
        self.grabbed.is_none() && self.velocity == 0.0 && self.pan.fract() == 0.0
    }

    /// Where a drag of `dx` dp, across pages `width` dp wide, has taken
    /// the pan, before and after the edges resist, with `last` the last
    /// page.
    fn dragged_to(&self, from: f32, dx: f32, width: f32, last: f32) -> (f32, f32) {
        let raw = from - dx / width.max(1.0);
        (raw, resist(raw, last))
    }

    /// Moves the pan for a frame of `dt` seconds: under the finger if it
    /// drags `dragged` dp sideways across pages `width` dp wide, toward
    /// `target` otherwise. Returns how far past the first page (less than
    /// 0) or the last one (more than 0) the finger has pulled it, in pages.
    fn step(&mut self, target: f32, dragged: Option<f32>, width: f32, dt: f32, last: f32) -> f32 {
        let Some(dx) = dragged else {
            self.grabbed = None;
            self.ease(target, dt, width);
            return 0.0;
        };
        // Taken where it is, wherever that is: still, or springing.
        let from = *self.grabbed.get_or_insert(self.pan + dx / width.max(1.0));
        let (raw, at) = self.dragged_to(from, dx, width, last);
        if dt > 0.0 {
            let speed = (at - self.pan) / dt;
            self.velocity += (speed - self.velocity) * VELOCITY_SMOOTHING;
        }
        self.pan = at;
        raw - raw.clamp(0.0, last.max(0.0))
    }

    /// Springs toward `target`, critically damped, from the speed the
    /// finger left it at, but never past `target`, across pages `width` dp
    /// wide.
    fn ease(&mut self, target: f32, dt: f32, width: f32) {
        let x = self.pan - target;
        // No faster toward the target than lands on it without overshoot.
        let v = if x > 0.0 {
            self.velocity.max(-PAN_RATE * x)
        } else {
            self.velocity.min(-PAN_RATE * x)
        };
        let c = v + PAN_RATE * x;
        let decay = (-PAN_RATE * dt).exp();
        let x = (x + c * dt) * decay;
        let v = (v - PAN_RATE * c * dt) * decay;
        let (arrived, still) = if width >= 1.0 {
            (ARRIVED / width, STILL / width)
        } else {
            (ARRIVED_PAGES, STILL_PAGES)
        };
        if x.abs() < arrived && v.abs() < still {
            self.pan = target;
            self.velocity = 0.0;
        } else {
            self.pan = target + x;
            self.velocity = v;
        }
    }

    /// Lets go of the pan where a drag of `dx` dp took it, across pages
    /// `width` dp wide with `last` the last page, to spring on from there.
    /// Returns where that is.
    pub(super) fn let_go(&mut self, dx: f32, width: f32, last: f32) -> f32 {
        if let Some(from) = self.grabbed.take() {
            self.pan = self.dragged_to(from, dx, width, last).1;
        }
        if self.pan < 0.0 || self.pan > last.max(0.0) {
            // Pulled past an end, it springs straight back.
            self.velocity = 0.0;
        }
        self.pan
    }

    /// Cuts to `page`: nothing moving, nothing held.
    fn cut(&mut self, page: usize) {
        self.pan = page as f32;
        self.velocity = 0.0;
        self.grabbed = None;
    }
}

/// The pan at `raw` with the edges resisting past the first page and
/// `last`: past either, it gives less and less, never more than
/// [`EDGE_GIVE`].
fn resist(raw: f32, last: f32) -> f32 {
    let last = last.max(0.0);
    let give = |over: f32| EDGE_GIVE * (1.0 - (-over * EDGE_STIFFNESS / EDGE_GIVE).exp());
    if raw < 0.0 {
        -give(-raw)
    } else if raw > last {
        last + give(raw - last)
    } else {
        raw
    }
}

/// The page a swipe let go of with the pan at `pan` commits to: flicked
/// (`vx` dp a second, at least [`FLICK_VELOCITY`]) the way it went (`dx`),
/// the next page that way; flicked back, none but `page`, the committed
/// one; otherwise the page nearest the pan. Within `0..=last`.
pub(super) fn release_target(pan: f32, dx: f32, vx: f32, page: usize, last: usize) -> usize {
    // Against rounding: a pan a hair short of a page is on it.
    const EPSILON: f32 = 1e-3;
    let target = if vx.abs() >= FLICK_VELOCITY {
        if dx == 0.0 || dx.signum() != vx.signum() {
            return page.min(last);
        }
        // To the left, the page after the pan; to the right, the one before.
        if vx < 0.0 {
            (pan + EPSILON).floor() + 1.0
        } else {
            (pan - EPSILON).ceil() - 1.0
        }
    } else {
        pan.round()
    };
    target.clamp(0.0, last as f32) as usize
}

/// A page of a [`Carousel`], its child: which page it is, counted from 0.
/// The carousel places it, shows or hides it, and shields it; leave its
/// `UiTransform`'s translation, its `Visibility` and its grid cell
/// (`Node::grid_row` and `grid_column`) to the carousel. Taken out of its
/// carousel, or no longer a page, it has them back as a node is spawned
/// with them (not moved, shown as its parent is, placed where layout
/// puts it), and so has a copy of it that is no page.
///
/// While the page is off the keys (any page but the committed one, once
/// the pan is half way to it, and until then the page nearest the pan on
/// the way there),
/// the carousel holds the [`TabIndex`] and the
/// [`AutoDirectionalNavigation`] off each node on it, the page included,
/// whenever it comes there, so that neither Tab nor the arrows reach it;
/// tab groups it leaves alone. On it is under it as the kit has it: the
/// popups of its nodes ([`PopupOf`]) are on it too. One put on such a
/// node meanwhile is recorded and taken off again as it is put there,
/// and the latest is the node's once the page is on the keys, or the
/// node leaves the page (or the page its carousel). One taken off
/// meanwhile can't be seen, as the node has none, so the one from before
/// comes back. Focus on such a node is let go.
///
/// It holds each such node hidden from screen readers too, as
/// [`HiddenFromScreenReaders`](crate::a11y::HiddenFromScreenReaders)
/// does: its `AccessibilityNode`, whenever it has one, is hidden, and
/// once the page is on the keys, or the node leaves it, is shown or left
/// hidden as the node would be without the carousel. A node the game hid
/// before its page left the keys stays hidden; one it shows meanwhile,
/// or gives a new accessibility node, is hidden again before the
/// accessibility tree is built, and is as the game left it after. One the
/// game hides in place meanwhile (`set_hidden`) looks as the carousel
/// holds it, so is shown again with its page if it was shown before:
/// mark it `HiddenFromScreenReaders` instead, which holds it hidden
/// whatever page it is on.
///
/// A [`FadeOut`](crate::anim::FadeOut) over the node holds the keys off
/// and the node hidden too, and the node has them back once neither
/// does.
///
/// [`TabIndex`]: bevy::input_focus::tab_navigation::TabIndex
/// [`AutoDirectionalNavigation`]: bevy::ui::auto_directional_navigation::AutoDirectionalNavigation
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(Node)]
pub struct CarouselPage(pub usize);

/// What takes the focus on a page of a [`Carousel`]: as it is spawned, if
/// its page has the keys (as [`AutoFocus`](bevy::input_focus::AutoFocus)
/// does), and whenever its page is committed, once the pan is half way to
/// it, where the page takes the keys. On a carousel nested on a page, it
/// goes with every page it is on.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct CarouselFocus;

/// Over a page of a [`Carousel`]: takes the page's taps while it slides
/// in or out, not committed, and lets drags go on to the swipe. The
/// carousel gives each page one, as its child, on the pointer (with a
/// [`Pickable`], so it takes taps where picking needs one), and hides it
/// over the committed page, which lets the taps through. It never writes
/// the shield's `Pickable` again, so that a
/// [`FadeOut`](crate::anim::FadeOut) around the carousel holds it off the
/// pointer with nothing to fight. A page is given its shield in
/// [`UiPhase::Structure`], before it is laid out or picked, so that a
/// page copied whole keeps the one copied with it. There, too, every
/// shield is over exactly one page, its only one: a page taken out of
/// its carousel has its shield hidden, kept for a carousel it may be
/// put back in, and any other shield is despawned (one over a node no
/// longer a [`CarouselPage`], which loses it at once as well, or a copy
/// that is none, or a node a shield was moved onto, or a second over a
/// page). A node that is no page of a carousel takes taps as any node
/// does.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct CarouselShield;

/// Whether motion is reduced: carousels cut to a page instead of
/// panning, and don't follow the finger. The kit can't know the
/// player's or the device's choice: the game sets it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Resource, Clone, Default)]
pub struct ReducedMotion(pub bool);

/// A page off the keys: everything on it is ([`OnParkedPage`]). The
/// carousel's, by its rule, so not copied: a copy that is a page of a
/// carousel is parked as it is placed, and one that is no page would
/// have nothing let go of it.
#[derive(Component, Clone, Copy, Debug)]
#[component(clone_behavior = Ignore)]
struct Parked;

/// A page the carousel has placed: what it wrote to it (its translation,
/// visibility and grid cell) is given back ([`give_back`]) as it leaves
/// its carousel or is no longer a page. Copied with the page, so that a
/// copy that is no page has them back too.
#[derive(Component, Clone, Copy, Debug)]
struct Placed;

/// A node on a page off the keys, of any carousel: the carousel holds
/// its keys off it ([`Keys`]), so that neither Tab nor the arrows reach
/// it, and its hidden flag set ([`HiddenFlag`]), so that screen readers
/// don't meet it, by the rule of [`crate::hold`], until it is on no such
/// page. Tab groups are left alone: Bevy tabs through every group that
/// isn't modal, wherever it is, so a group can't take what is in it out
/// of the order.
#[derive(Debug, Default)]
struct OnParkedPage;

hold::holder!(OnParkedPage, (Keys, HiddenFlag), kit);

pub(super) fn plugin(app: &mut App) {
    hold::watch::<OnParkedPage>(app);
    app.register_type::<Carousel>()
        .register_type::<CarouselPage>()
        .register_type::<CarouselFocus>()
        .register_type::<CarouselShield>()
        .register_type::<ReducedMotion>()
        .init_resource::<ReducedMotion>()
        .add_observer(lay_out_carousel)
        .add_observer(rest_on_page)
        .add_observer(place_new_page)
        .add_observer(place_moved_page)
        .add_observer(place_orphaned_page)
        .add_observer(unmark_page)
        .add_observer(park)
        .add_observer(unpark)
        .add_observer(adopt_moved::<ChildOf>)
        .add_observer(adopt_moved::<PopupOf>)
        .add_observer(release_orphan)
        .add_observer(release_disowned)
        .add_systems(PreUpdate, let_go_of_parked_focus.in_set(UiPhase::Ready))
        // The keys go on as the pan moves, and the focus to a page the
        // pan has just come half way to.
        .add_systems(
            Update,
            (move_carousels, hand_on_the_keys)
                .chain()
                .in_set(UiPhase::Behaviour),
        )
        .add_systems(
            PostUpdate,
            (
                place_pages.in_set(UiPhase::Structure),
                let_go_of_parked_focus
                    .in_set(UiPhase::FocusRings)
                    .in_set(crate::focus::LetGoOfFocus),
            ),
        );
}

/// Lays a carousel's pages over each other, in one cell as wide as it.
fn lay_out_carousel(insert: On<Insert<Carousel>>, mut nodes: Query<&mut Node>) {
    if let Ok(mut node) = nodes.get_mut(insert.entity) {
        node.display = Display::Grid;
        node.grid_template_columns = vec![RepeatedGridTrack::minmax(
            1,
            MinTrackSizingFunction::Px(0.0),
            MaxTrackSizingFunction::Fraction(1.0),
        )];
        node.grid_template_rows = vec![RepeatedGridTrack::auto(1)];
    }
}

/// A carousel spawned (or inserted) rests on its page.
fn rest_on_page(add: On<Add<Carousel>>, mut carousels: Query<(&mut Carousel, &Pager)>) {
    if let Ok((mut carousel, pager)) = carousels.get_mut(add.entity) {
        let page = pager.page.min(pager.pages.saturating_sub(1));
        carousel.cut(page);
    }
}

/// A page in its place as it comes, so it never shows a frame out of it
/// (pages spawned late in a frame, after the carousel placed its pages).
fn place_new_page(add: On<Add<CarouselPage>>, mut commands: Commands) {
    place_now(add.entity, &mut commands);
}

/// A page moved into a carousel, or out of one, placed and parked or let
/// go of at once, as one spawned there is.
fn place_moved_page(
    insert: On<Insert<ChildOf>>,
    pages: Query<(), With<CarouselPage>>,
    mut commands: Commands,
) {
    if pages.contains(insert.entity) {
        place_now(insert.entity, &mut commands);
    }
}

/// A page taken out of its carousel, to be a root, let go of at once.
fn place_orphaned_page(
    remove: On<Remove<ChildOf>>,
    pages: Query<(), With<CarouselPage>>,
    mut commands: Commands,
) {
    if pages.contains(remove.entity) {
        place_now(remove.entity, &mut commands);
    }
}

/// Places the pages once the command queue reaches this, `page` with them.
/// A page without a shield is given one in `Structure`, not here (see
/// [`Shields`]).
fn place_now(page: Entity, commands: &mut Commands) {
    commands.queue(move |world: &mut World| {
        // Gone already, or not yet in a carousel: placed with the others.
        if world.get_entity(page).is_ok() {
            world.run_system_cached(place_pages_now).ok();
        }
    });
}

/// A node no longer a page is no page off the keys, has back what the
/// carousel wrote to it, and has no shield, at once (`Structure` makes
/// sure of it besides, see [`CarouselShield`]).
fn unmark_page(
    remove: On<Remove<CarouselPage>>,
    children: Query<&Children>,
    shields: Query<(), With<CarouselShield>>,
    mut placed: Query<(&mut Node, &mut UiTransform, &mut Visibility), With<Placed>>,
    mut commands: Commands,
) {
    commands.entity(remove.entity).try_remove::<Parked>();
    if let Ok((node, transform, visibility)) = placed.get_mut(remove.entity) {
        give_back(node, transform, visibility);
        commands.entity(remove.entity).try_remove::<Placed>();
    }
    for &kid in children.get(remove.entity).into_iter().flatten() {
        if shields.contains(kid) {
            commands.entity(kid).try_despawn();
        }
    }
}

/// Takes what is on a page that hands the keys on off them.
fn park(add: On<Add<Parked>>, mut commands: Commands) {
    let page = add.entity;
    commands.queue(move |world: &mut World| hold_where_parked(world, page));
}

/// Puts what is on a page given the keys back on them, but what is also
/// on a page around it off the keys.
fn unpark(remove: On<Remove<Parked>>, mut commands: Commands) {
    let page = remove.entity;
    commands.queue(move |world: &mut World| hold_where_parked(world, page));
}

/// Takes what is spawned or moved onto a page off the keys off them, as
/// it comes there, as a child (`R` is [`ChildOf`]) or a popup
/// ([`PopupOf`]), and puts what is moved off one back.
fn adopt_moved<R: Relationship>(
    insert: On<Insert<R>>,
    tree: UiTree,
    parked: Query<(), With<Parked>>,
    held: Query<(), With<OnParkedPage>>,
    mut commands: Commands,
) {
    let node = insert.entity;
    if held.contains(node) || tree.up(node).any(|e| parked.contains(e)) {
        commands.queue(move |world: &mut World| hold_where_parked(world, node));
    }
}

/// Puts what is taken off a page off the keys back on them: a node made
/// a root, or a popup no longer anyone's. Takes a popup that loses its
/// parent, and so comes under its owner, off them if its owner is on such
/// a page.
fn release_orphan(
    remove: On<Remove<ChildOf>>,
    tree: UiTree,
    owners: Query<&PopupOf>,
    parked: Query<(), With<Parked>>,
    held: Query<(), With<OnParkedPage>>,
    mut commands: Commands,
) {
    let node = remove.entity;
    let owned_on_parked = owners
        .get(node)
        .is_ok_and(|&PopupOf(owner)| tree.up(owner).any(|e| parked.contains(e)));
    if held.contains(node) || owned_on_parked {
        commands.queue(move |world: &mut World| hold_where_parked(world, node));
    }
}

/// Puts a popup that is no longer anyone's back on the keys.
fn release_disowned(
    remove: On<Remove<PopupOf>>,
    held: Query<(), With<OnParkedPage>>,
    mut commands: Commands,
) {
    let node = remove.entity;
    if held.contains(node) {
        commands.queue(move |world: &mut World| hold_where_parked(world, node));
    }
}

/// Holds the keys off `root` and everything under it where they are on a
/// page off the keys, and lets go of them where they aren't. Under is as
/// the kit has it ([`UiTree`]): a node's popups are on its page too.
fn hold_where_parked(world: &mut World, root: Entity) {
    if world.get_entity(root).is_err() {
        return;
    }
    let above = up_in(world, root)
        .skip(1)
        .any(|e| world.get::<Parked>(e).is_some());
    let mut todo = vec![(root, above)];
    while let Some((entity, above)) = todo.pop() {
        let Ok(mut node) = world.get_entity_mut(entity) else {
            continue;
        };
        let on_parked = above || node.contains::<Parked>();
        if on_parked {
            hold::hold::<OnParkedPage>(&mut node);
        } else {
            hold::let_go::<OnParkedPage>(&mut node);
        }
        // A walk down meets a loop only from a node on it, and ends back
        // at `root` (see `PopupOf`).
        let under = below_in(world, entity).filter(|&e| e != root);
        todo.extend(under.map(|e| (e, on_parked)).collect::<Vec<_>>());
    }
}

/// The area whose swipes pan `carousel`: the carousel's own [`PageSwipe`],
/// or the nearest one around it whose swipes go to it.
fn swipe_area(
    carousel: Entity,
    parents: &Query<&ChildOf>,
    areas: &Query<(&PageSwipe, &mut Overscroll)>,
    children: &Query<&Children>,
    pagers: &Query<&Pager>,
    carousels: &Query<(), With<Carousel>>,
) -> Option<Entity> {
    std::iter::once(carousel)
        .chain(parents.iter_ancestors(carousel))
        .find(|&area| areas.contains(area))
        .filter(|&area| pager_of(area, children, pagers, carousels) == Some(carousel))
}

type Carousels<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Carousel,
        &'static Pager,
        Option<&'static ComputedNode>,
    ),
>;

/// Moves each carousel's pan for this frame: under the finger while its
/// swipe drags sideways, springing to its page otherwise; and lights the
/// edge a drag pulls it past.
fn move_carousels(
    (time, reduced): (Res<Time>, Res<ReducedMotion>),
    mut carousels: Carousels,
    mut areas: Query<(&PageSwipe, &mut Overscroll)>,
    (parents, children): (Query<&ChildOf>, Query<&Children>),
    (pagers, only_carousels): (Query<&Pager>, Query<(), With<Carousel>>),
) {
    for (entity, mut carousel, pager, node) in &mut carousels {
        let last = pager.pages.saturating_sub(1);
        let page = pager.page.min(last);
        if reduced.0 {
            if carousel.pan != page as f32 || !carousel.settled() {
                carousel.cut(page);
            }
            continue;
        }
        let width = node.map_or(0.0, |node| node.size().x * node.inverse_scale_factor);
        let area = swipe_area(
            entity,
            &parents,
            &areas,
            &children,
            &pagers,
            &only_carousels,
        );
        let dragged = area
            .and_then(|area| areas.get(area).ok())
            .and_then(|(swipe, _)| (swipe.sideways() == Some(true)).then(|| swipe.travelled().x));
        let mut moved = *carousel;
        let past = moved.step(page as f32, dragged, width, time.delta_secs(), last as f32);
        carousel.set_if_neq(moved);
        if dragged.is_some()
            && let Some(Ok((_, mut overscroll))) = area.map(|area| areas.get_mut(area))
        {
            // The edge lights as far as the finger pulled past it.
            overscroll.set(Edge::Left, (-past * width).max(0.0));
            overscroll.set(Edge::Right, (past * width).max(0.0));
        }
    }
}

/// Each page `entity` is on, nearest first, with its index and the
/// carousel it is in: through popups too ([`UiTree`]).
fn pages_of<'a>(
    entity: Entity,
    tree: &'a UiTree,
    parents: &'a Query<&ChildOf>,
    pages: &'a Query<&CarouselPage>,
) -> impl Iterator<Item = (usize, Entity)> + 'a {
    tree.up(entity)
        .filter_map(|e| Some((pages.get(e).ok()?.0, parents.get(e).ok()?.parent())))
}

/// The page of `carousel` that has the keys and the focus: the
/// committed page once the pan is half way to it, and until then the
/// page nearest the pan on the way there ([`keys_on_the_way`]).
fn keyed_page(carousel: &Carousel, pager: &Pager) -> usize {
    carousel.keyed.unwrap_or(pager.page)
}

/// Whether every page `entity` is on is its carousel's keyed page.
fn on_keyed_pages(
    entity: Entity,
    tree: &UiTree,
    parents: &Query<&ChildOf>,
    pages: &Query<&CarouselPage>,
    carousels: &Query<(Entity, &mut Carousel, &Pager)>,
) -> bool {
    pages_of(entity, tree, parents, pages).all(|(index, of)| {
        carousels
            .get(of)
            .is_ok_and(|(_, carousel, pager)| keyed_page(carousel, pager) == index)
    })
}

/// The page the keys go with, on the way from `keyed`, the page that has
/// them, to `page`, the committed one, with the pan at `pan`: the page
/// nearest the pan, more than half on show, of those from one to the
/// other. Short of half way from `keyed`, it keeps them, the pan behind
/// it or past the edge included; from half way to `page`, that has them.
fn keys_on_the_way(keyed: usize, page: usize, pan: f32) -> usize {
    if (pan - page as f32).abs() <= 0.5 {
        return page;
    }
    // Behind the first page, the pan rounds to it.
    let nearest = pan.round() as usize;
    nearest.clamp(keyed.min(page), keyed.max(page))
}

/// Hands the keys on as the pan goes to the committed page, each page on
/// the way taking them as it is the nearest the pan
/// ([`keys_on_the_way`]), and the focus to the committed page as it takes
/// them, once the pan is half way to it: the focus goes to the
/// [`CarouselFocus`] on it, on keyed pages only, so that one on a
/// carousel nested on the page is found too. A page passed on the way
/// takes the keys and not the focus. One spawned on keyed pages takes the
/// focus as it comes.
fn hand_on_the_keys(
    mut carousels: Query<(Entity, &mut Carousel, &Pager)>,
    (pages, parents, tree): (Query<&CarouselPage>, Query<&ChildOf>, UiTree),
    targets: Query<Entity, With<CarouselFocus>>,
    added: Query<Entity, Added<CarouselFocus>>,
    mut focus: Option<ResMut<InputFocus>>,
) {
    let mut handed = Vec::new();
    for (entity, mut carousel, pager) in &mut carousels {
        let Some(keyed) = carousel.keyed else {
            // Spawned, the pan is on the page already, and its targets
            // are new too, focused below.
            carousel.keyed = Some(pager.page);
            continue;
        };
        let next = keys_on_the_way(keyed, pager.page, carousel.pan);
        if next == keyed {
            continue;
        }
        carousel.keyed = Some(next);
        if next == pager.page {
            handed.push((next, entity));
        }
    }
    let Some(focus) = focus.as_mut() else {
        return;
    };
    for page in handed {
        let target = targets.iter().find(|&target| {
            pages_of(target, &tree, &parents, &pages).any(|on| on == page)
                && on_keyed_pages(target, &tree, &parents, &pages, &carousels)
        });
        if let Some(target) = target {
            focus.set(target, FocusCause::Auto);
        }
    }
    for target in &added {
        if pages_of(target, &tree, &parents, &pages).next().is_some()
            && on_keyed_pages(target, &tree, &parents, &pages, &carousels)
        {
            focus.set(target, FocusCause::Auto);
        }
    }
}

/// Lets go of the focus on a node off the keys, on a page that doesn't
/// have them: as its page hands them on, and however it is put
/// there (Bevy's `AutoFocus`, the game). In `PostUpdate`, after the pages
/// are placed and before Bevy sends the frame's focus events and the
/// rings are drawn, and in `PreUpdate`, before keys are sent to what has
/// focus.
fn let_go_of_parked_focus(focus: Option<ResMut<InputFocus>>, held: Query<(), With<OnParkedPage>>) {
    if let Some(mut focus) = focus
        && focus.get().is_some_and(|focused| held.contains(focused))
    {
        focus.clear();
    }
}

/// Where a page goes, and whether it takes input.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Placement {
    /// How far right of the carousel the page is, in its widths.
    offset: f32,
    /// Whether any of it is on show.
    shows: bool,
    /// Whether it is the committed page: unshielded.
    on: bool,
}

impl Placement {
    /// The placement of page `index` with the pan at `pan` and `page`
    /// committed.
    fn of(index: usize, pan: f32, page: usize) -> Placement {
        let offset = index as f32 - pan;
        Placement {
            offset,
            shows: offset.abs() < 1.0,
            on: index == page,
        }
    }

    fn translation(self) -> Val2 {
        Val2::new(Val::Percent(100.0 * self.offset), Val::Px(0.0))
    }

    fn visibility(self) -> Visibility {
        if self.shows {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    }

    /// The visibility of the page's shield: shown over a page that is
    /// not committed, to take its taps, and hidden over the committed one,
    /// to let them through.
    fn shield_visibility(self) -> Visibility {
        if self.on {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }
    }
}

type Pages<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static CarouselPage,
        Option<&'static ChildOf>,
        &'static mut Node,
        &'static mut UiTransform,
        &'static mut Visibility,
        Has<Parked>,
        Has<Placed>,
        Option<&'static Children>,
    ),
>;

/// What the carousel wrote to a page, given back as a node is spawned
/// with it: not moved, shown as its parent is, and placed where layout
/// puts it, not in the carousel's one cell.
fn give_back(
    mut node: Mut<Node>,
    mut transform: Mut<UiTransform>,
    mut visibility: Mut<Visibility>,
) {
    let auto = GridPlacement::default();
    if node.grid_row != auto || node.grid_column != auto {
        node.grid_row = auto;
        node.grid_column = auto;
    }
    let still = UiTransform::default().translation;
    if transform.translation != still {
        transform.translation = still;
    }
    visibility.set_if_neq(Visibility::Inherited);
}

/// Whether placing the pages gives a page that has no shield one.
///
/// Only `Structure` does. A page copied whole (Bevy's linked cloning) is
/// copied before its children, and placed at once as it lands: given a
/// shield then, it would have two once its own was copied after it. By
/// `Structure` every copy made earlier in the frame is whole, and its
/// shield is among its children; and since `Structure` runs before
/// layout and Bevy's UI stack, a page has its shield before it is laid
/// out or picked, and so before any pointer can reach it. A page spawned
/// in `PostUpdate` after `Structure`, against the phases' rule that a
/// game spawns a kit's widgets and their parts there before `Structure`,
/// can take one frame's taps unshielded.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shields {
    Made,
    Left,
}

/// Nodes placed as pages that are no longer pages.
type Unmarked<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Node,
        &'static mut UiTransform,
        &'static mut Visibility,
    ),
    (With<Placed>, Without<CarouselPage>, Without<CarouselShield>),
>;

/// What placing the pages reads and writes.
#[derive(SystemParam)]
struct Placing<'w, 's> {
    carousels: Query<'w, 's, (&'static Carousel, &'static Pager)>,
    pages: Pages<'w, 's>,
    shields: Query<'w, 's, &'static mut Visibility, (With<CarouselShield>, Without<CarouselPage>)>,
    /// Every shield, and what it is over.
    over: Query<'w, 's, (Entity, Option<&'static ChildOf>), With<CarouselShield>>,
    unmarked: Unmarked<'w, 's>,
    commands: Commands<'w, 's>,
}

/// Places the pages, and gives each page without a shield one: in
/// `Structure`.
fn place_pages(mut placing: Placing) {
    place(&mut placing, Shields::Made);
}

/// Places the pages as a page comes or goes ([`place_now`]), leaving a
/// page without a shield to `Structure` ([`Shields`]).
fn place_pages_now(mut placing: Placing) {
    place(&mut placing, Shields::Left);
}

/// Places each page as far off as the pan is from it, hides it once off
/// the carousel, shields all but the committed page from taps (one shield
/// a page, made as `making` says), and parks all but the page with the
/// keys, off them. A page taken out of its carousel has back what the
/// carousel wrote to it.
///
/// In `Structure` (`Shields::Made`) it makes sure besides that every
/// shield is over one page, that page's first, and that a node no longer
/// a page has back what the carousel wrote to it, however it came to be
/// one (a copy of a page, or the page itself): not as it comes, as a
/// page copied whole has its own shield only once the copy is done
/// ([`Shields`]).
fn place(placing: &mut Placing, making: Shields) {
    let Placing {
        carousels,
        pages,
        shields,
        over,
        unmarked,
        commands,
    } = placing;
    if making == Shields::Made {
        for (shield, parent) in over.iter() {
            let first = parent
                .and_then(|parent| pages.get(parent.parent()).ok())
                .and_then(|(.., kids)| {
                    kids.into_iter()
                        .flatten()
                        .copied()
                        .find(|&kid| shields.contains(kid))
                });
            if first != Some(shield) {
                commands.entity(shield).try_despawn();
            }
        }
        for (entity, node, transform, visibility) in unmarked.iter_mut() {
            give_back(node, transform, visibility);
            commands.entity(entity).remove::<Placed>();
        }
    }
    for (entity, page, parent, mut node, mut transform, mut visibility, parked, placed, kids) in
        pages.iter_mut()
    {
        let shield = kids
            .into_iter()
            .flatten()
            .copied()
            .find(|&kid| shields.contains(kid));
        let Some(Ok((carousel, pager))) = parent.map(|parent| carousels.get(parent.parent()))
        else {
            // Taken from its carousel: on the keys and the pointer as
            // anything else, and laid out as the game set it. Its shield
            // stays, hidden, for a carousel it may be put back in.
            if let Some(mut shield) = shield.and_then(|shield| shields.get_mut(shield).ok()) {
                shield.set_if_neq(Visibility::Hidden);
            }
            if placed {
                give_back(node, transform, visibility);
                commands.entity(entity).remove::<Placed>();
            }
            if parked {
                commands.entity(entity).remove::<Parked>();
            }
            continue;
        };
        if !placed {
            commands.entity(entity).insert(Placed);
        }
        let placement = Placement::of(page.0, carousel.pan(), pager.page);
        let keyed = page.0 == keyed_page(carousel, pager);
        // All in the carousel's one cell.
        let cell = GridPlacement::start(1);
        if node.grid_row != cell || node.grid_column != cell {
            node.grid_row = cell;
            node.grid_column = cell;
        }
        if transform.translation != placement.translation() {
            transform.translation = placement.translation();
        }
        visibility.set_if_neq(placement.visibility());
        match shield.and_then(|shield| shields.get_mut(shield).ok()) {
            Some(mut shield) => {
                shield.set_if_neq(placement.shield_visibility());
            }
            None if making == Shields::Made => {
                commands.spawn((
                    CarouselShield,
                    Node {
                        position_type: PositionType::Absolute,
                        width: percent(100),
                        height: percent(100),
                        ..default()
                    },
                    ZIndex(i32::MAX),
                    Pickable::default(),
                    placement.shield_visibility(),
                    ChildOf(entity),
                ));
            }
            // Left for `Structure` to make.
            None => {}
        }
        if keyed == parked {
            if parked {
                commands.entity(entity).remove::<Parked>();
            } else {
                commands.entity(entity).insert(Parked);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f32 = 400.0;
    const DT: f32 = 1.0 / 60.0;

    /// Springs `carousel` toward `target` for `seconds`.
    fn settle(carousel: &mut Carousel, target: f32, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            carousel.step(target, None, WIDTH, DT, 1.0);
        }
    }

    /// Each page is as far off as the pan is from it, in its widths,
    /// hidden once off the carousel; only the committed one takes input.
    #[test]
    fn a_page_is_placed_as_far_off_as_the_pan() {
        let first = Placement::of(0, 0.25, 0);
        assert_eq!(first.translation().x, Val::Percent(-25.0));
        assert_eq!(first.visibility(), Visibility::Inherited);
        assert!(first.on && first.shield_visibility() == Visibility::Hidden);
        let second = Placement::of(1, 0.25, 0);
        assert_eq!(second.translation().x, Val::Percent(75.0));
        assert!(!second.on && second.shield_visibility() == Visibility::Inherited);
        assert_eq!(Placement::of(1, 0.0, 0).visibility(), Visibility::Hidden);
        let gone = Placement::of(0, 1.0, 1);
        assert_eq!(gone.translation().x, Val::Percent(-100.0));
        assert_eq!(gone.visibility(), Visibility::Hidden);
        assert_eq!(Placement::of(2, 0.5, 0).visibility(), Visibility::Hidden);
    }

    /// Dragged, the pan follows the finger one to one from where the
    /// swipe took it (past the slop, without a jump), a page's width a
    /// page, and back as the finger goes back.
    #[test]
    fn the_pan_follows_the_finger_both_ways() {
        let mut pan = Carousel::resting(0);
        pan.step(0.0, Some(-10.0), WIDTH, DT, 1.0);
        assert_eq!(pan.pan(), 0.0, "taken");
        assert!(pan.dragging());
        pan.step(0.0, Some(-110.0), WIDTH, DT, 1.0);
        assert!((pan.pan() - 0.25).abs() < 1e-6);
        pan.step(0.0, Some(-310.0), WIDTH, DT, 1.0);
        assert!((pan.pan() - 0.75).abs() < 1e-6);
        assert!(pan.velocity > 0.0);
        pan.step(0.0, Some(-50.0), WIDTH, DT, 1.0);
        assert!((pan.pan() - 0.1).abs() < 1e-6, "back");
        assert!(!pan.settled());
    }

    /// Past the first or last page, the pan gives a little, less and less
    /// the further the finger goes, and reports how far it was pulled.
    #[test]
    fn past_the_ends_the_pan_resists() {
        let mut pan = Carousel::resting(0);
        pan.step(0.0, Some(10.0), WIDTH, DT, 1.0);
        let past = pan.step(0.0, Some(90.0), WIDTH, DT, 1.0);
        assert!((past + 0.2).abs() < 1e-6, "pulled 80 dp past: {past}");
        let some = pan.pan();
        assert!(some < 0.0 && some > -0.2, "it gives: {some}");
        pan.step(0.0, Some(1610.0), WIDTH, DT, 1.0);
        assert!(pan.pan() < some && pan.pan() > -EDGE_GIVE, "never far");
        let mut last = Carousel::resting(1);
        last.step(1.0, Some(-10.0), WIDTH, DT, 1.0);
        let past = last.step(1.0, Some(-50.0), WIDTH, DT, 1.0);
        assert!(past > 0.0 && last.pan() > 1.0 && last.pan() < 1.0 + EDGE_GIVE);
        assert_eq!(resist(0.5, 1.0), 0.5, "between the ends, as it is");
        assert!((resist(-0.01, 1.0) + 0.01 * EDGE_STIFFNESS).abs() < 1e-3);
    }

    /// Let go, the pan springs to the page and settles there, without
    /// passing it.
    #[test]
    fn let_go_the_pan_springs_to_the_page() {
        let mut pan = Carousel::resting(0);
        pan.step(0.0, Some(-240.0), WIDTH, DT, 1.0);
        let mut last = pan.pan();
        for _ in 0..60 {
            pan.step(1.0, None, WIDTH, DT, 1.0);
            assert!(pan.pan() >= last && pan.pan() <= 1.0);
            last = pan.pan();
        }
        assert_eq!(pan, Carousel::resting(1));
        assert!(pan.settled());

        let mut pan = Carousel::resting(0);
        pan.step(0.0, Some(-120.0), WIDTH, DT, 1.0);
        settle(&mut pan, 0.0, 1.0);
        assert_eq!(pan, Carousel::resting(0));
    }

    /// A flick's speed carries on in the spring, and doesn't overshoot.
    #[test]
    fn a_flick_carries_on_without_overshoot() {
        let mut flicked = Carousel::resting(0);
        flicked.step(0.0, Some(-10.0), WIDTH, DT, 1.0);
        flicked.step(0.0, Some(-40.0), WIDTH, DT, 1.0);
        let mut still = Carousel {
            velocity: 0.0,
            ..flicked
        };
        still.grabbed = None;
        flicked.step(1.0, None, WIDTH, DT, 1.0);
        still.step(1.0, None, WIDTH, DT, 1.0);
        assert!(flicked.pan() > still.pan());
        let mut fast = Carousel {
            pan: 0.9,
            velocity: 50.0,
            ..default()
        };
        fast.step(1.0, None, WIDTH, DT, 1.0);
        assert!(fast.pan() <= 1.0);
        let mut back = Carousel::resting(0);
        back.step(0.0, Some(10.0), WIDTH, DT, 1.0);
        back.step(0.0, Some(400.0), WIDTH, DT, 1.0);
        let pulled = back.pan();
        back.let_go(400.0, WIDTH, 1.0);
        back.step(0.0, None, WIDTH, DT, 1.0);
        assert!(back.pan() <= 0.0 && back.pan() > pulled, "from past an end");
    }

    /// Let go anywhere between two pages, still or flicked, the pan settles
    /// on the page within 0.85 s, and its last step onto it, which ends the
    /// spring, is under a dp: no jump shows as it comes to rest.
    #[test]
    fn let_go_the_pan_settles_soon_without_a_jump() {
        for (from, velocity) in [
            (0.05, 0.0),
            (0.4, 0.0),
            (0.6, 0.0),
            (0.95, 0.0),
            (0.13, 1.5),
        ] {
            for target in [0.0, 1.0] {
                let mut pan = Carousel {
                    pan: from,
                    velocity,
                    ..default()
                };
                let mut frames = 0;
                let mut before = pan.pan();
                while !pan.settled() {
                    before = pan.pan();
                    pan.step(target, None, WIDTH, DT, 1.0);
                    frames += 1;
                    assert!(frames < 100, "never settles from {from} to {target}");
                }
                assert!(
                    frames as f32 * DT <= 0.85,
                    "from {from} to {target}: {frames} frames"
                );
                let last = (pan.pan() - before).abs() * WIDTH;
                assert!(last < 1.0, "from {from} to {target}: last step {last} dp");
            }
        }
    }

    /// Taken while it springs, the pan stops where it is and follows the
    /// finger from there.
    #[test]
    fn grabbed_while_it_springs_the_pan_follows_from_there() {
        let mut pan = Carousel::resting(0);
        settle(&mut pan, 1.0, 0.1);
        let at = pan.pan();
        assert!(at > 0.2 && at < 0.9, "{at}");
        // The swipe is told apart from a scroll some dp in.
        pan.step(1.0, Some(12.0), WIDTH, DT, 1.0);
        assert!((pan.pan() - at).abs() < 1e-6, "no jump");
        pan.step(1.0, Some(52.0), WIDTH, DT, 1.0);
        assert!((pan.pan() - (at - 0.1)).abs() < 1e-6);
    }

    /// Let go, a swipe commits to the page nearest the pan, or flicked,
    /// to the next one the flick's way; flicked back, to none.
    /// The keys stay with the page they are on until the pan is half way
    /// to the next on the way to the committed page, and go to the
    /// committed page from exactly half way to it, from either side.
    ///
    /// Wrong answer: half way counted to the page nearest the pan alone,
    /// which, rounding a half up, keeps the keys on a page the pan has come
    /// half way back from. Ruled out by: 1.5 on the way back to page 1.
    #[test]
    fn the_keys_go_on_half_way_to_each_page_on_the_way() {
        assert_eq!(keys_on_the_way(0, 1, 0.4), 0, "short of half way");
        assert_eq!(keys_on_the_way(0, 1, 0.5), 1, "half way");
        assert_eq!(keys_on_the_way(1, 0, 0.5), 0, "half way back");
        assert_eq!(keys_on_the_way(2, 1, 1.5), 1, "half way back to 1");
        assert_eq!(keys_on_the_way(1, 0, 0.6), 1, "short of half way back");
        assert_eq!(keys_on_the_way(0, 2, 0.6), 1, "a page on the way");
        assert_eq!(keys_on_the_way(0, 2, 1.4), 1, "still the page between");
        assert_eq!(keys_on_the_way(1, 0, 1.2), 1, "turned back: not past it");
        assert_eq!(keys_on_the_way(0, 2, -0.2), 0, "the pan behind the first");
        assert_eq!(keys_on_the_way(2, 0, 2.3), 2, "past the last");
    }

    #[test]
    fn a_swipe_commits_half_way_or_flicked() {
        let slow = FLICK_VELOCITY - 1.0;
        assert_eq!(release_target(0.49, -196.0, -slow, 0, 1), 0, "short");
        assert_eq!(release_target(0.5, -200.0, 0.0, 0, 1), 1, "half way");
        assert_eq!(release_target(0.4, 40.0, 0.0, 1, 1), 0, "from 1, back");
        assert_eq!(release_target(1.6, -240.0, 0.0, 1, 5), 2);
        assert_eq!(release_target(2.6, -640.0, 0.0, 1, 5), 3, "two pages on");
        assert_eq!(release_target(-0.1, 40.0, 0.0, 0, 5), 0, "past the first");
        assert_eq!(release_target(5.1, -40.0, 0.0, 5, 5), 5, "past the last");
        let flick = FLICK_VELOCITY;
        assert_eq!(release_target(0.1, -40.0, -flick, 0, 1), 1, "flicked on");
        assert_eq!(release_target(0.9, 40.0, flick, 1, 1), 0, "flicked back");
        assert_eq!(release_target(1.0, -0.5, -flick, 1, 5), 2, "from a page");
        assert_eq!(
            release_target(0.9999, -1.0, -flick, 1, 5),
            2,
            "a hair short"
        );
        assert_eq!(release_target(0.0, 10.0, flick, 0, 5), 0, "none before");
        assert_eq!(release_target(1.0, -10.0, -flick, 1, 1), 1, "none after");
        // Against the way it went: the committed page, wherever the pan.
        assert_eq!(release_target(0.8, -320.0, flick, 0, 1), 0);
        assert_eq!(release_target(0.8, 0.0, flick, 0, 1), 0);
        assert_eq!(release_target(0.8, 0.0, 0.0, 3, 1), 1, "within the pages");
    }
}
