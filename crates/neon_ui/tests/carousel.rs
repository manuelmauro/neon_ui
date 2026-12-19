//! The headless carousel, on bare nodes with only [`HeadlessPlugin`]: its
//! pages are plain nodes with plain Bevy buttons, and its width is set by
//! hand where layout would set it.

use bevy::{
    input_focus::{
        InputFocus,
        tab_navigation::{TabGroup, TabIndex},
    },
    picking::{
        events::{Pointer, PointerDrag, PointerDragEnd},
        pointer::{PointerButton, PointerId},
    },
    prelude::*,
    ui_widgets::{Activate, Button},
};
use neon_ui::{
    grip::{DRAG_SLOP, HeldByDragArea},
    headless::{
        Carousel, CarouselFocus, CarouselPage, CarouselShield, EDGE_GIVE, HeadlessPlugin,
        PageChanged, PageSwipe, Pager, PagerStep, ReducedMotion,
    },
    overscroll::{Edge, Overscroll},
};
use ui_testkit::{cancel, end_drag, frames, headless_app, lifted, pointer_of, pressing};

/// The carousel's width in the tests, in dp.
const WIDTH: f32 = 400.0;

/// The pages committed by swipes and steps, in order.
#[derive(Resource, Default)]
struct Committed(Vec<usize>);

fn app() -> App {
    let mut app = headless_app();
    app.add_plugins((bevy::ui_widgets::ButtonPlugin, HeadlessPlugin))
        .init_resource::<Committed>()
        .add_observer(
            |changed: On<PageChanged>, mut committed: ResMut<Committed>| {
                committed.0.push(changed.page)
            },
        );
    app
}

/// Gives `entity` the size layout would, `width` dp wide.
fn lay_out(app: &mut App, entity: Entity, width: f32) {
    let mut node = app.world_mut().get_mut::<ComputedNode>(entity).unwrap();
    node.size = Vec2::new(width, 300.0);
    node.inverse_scale_factor = 1.0;
}

/// A swiped carousel on `page` of `pages`, a button on each page, the
/// first two pages' buttons taking the focus on their page.
fn carousel(app: &mut App, page: usize, pages: usize) -> Entity {
    let world = app.world_mut();
    let carousel = world
        .spawn((
            Carousel::default(),
            Pager { page, pages },
            PageSwipe::default(),
        ))
        .id();
    for index in 0..pages {
        let page = world
            .spawn((
                CarouselPage(index),
                TabGroup::new(index as i32),
                ChildOf(carousel),
            ))
            .id();
        let mut button = world.spawn((Button, Node::default(), TabIndex(0), ChildOf(page)));
        if index < 2 {
            button.insert(CarouselFocus);
        }
    }
    lay_out(app, carousel, WIDTH);
    app.update();
    carousel
}

fn move_by(app: &mut App, on: Entity, dx: f32) {
    ui_testkit::drag(app, on, Vec2::new(dx, 0.0));
    app.update();
}

/// Moves a touch on `on` by `dx` dp, in moves of `step` dp a frame.
fn slide(app: &mut App, on: Entity, dx: f32, step: f32) {
    let moves = (dx.abs() / step).round().max(1.0) as usize;
    for _ in 0..moves {
        move_by(app, on, dx / moves as f32);
    }
}

/// Drags a touch on `on`: past the slop, where the swipe takes it, then
/// `dx` dp further in moves of `step` dp a frame.
fn drag_by(app: &mut App, on: Entity, dx: f32, step: f32) {
    move_by(app, on, DRAG_SLOP * dx.signum());
    slide(app, on, dx, step);
}

/// Drags slowly (a flick is a fast one), and holds the touch there.
fn drag(app: &mut App, on: Entity, dx: f32) {
    drag_by(app, on, dx, 4.0);
    frames(app, 10);
}

fn lift(app: &mut App, on: Entity) {
    end_drag(app, on);
    app.update();
}

fn pan(app: &App, carousel: Entity) -> f32 {
    app.world().get::<Carousel>(carousel).unwrap().pan()
}

fn page(app: &App, carousel: Entity) -> usize {
    app.world().get::<Pager>(carousel).unwrap().page
}

fn committed(app: &App) -> Vec<usize> {
    app.world().resource::<Committed>().0.clone()
}

/// The page `index` of `carousel`.
fn page_entity(app: &mut App, carousel: Entity, index: usize) -> Entity {
    let world = app.world_mut();
    world
        .query::<(Entity, &CarouselPage, &ChildOf)>()
        .iter(world)
        .find(|(_, page, parent)| page.0 == index && parent.parent() == carousel)
        .unwrap()
        .0
}

/// The button on page `index` of `carousel`.
fn button(app: &mut App, carousel: Entity, index: usize) -> Entity {
    let page = page_entity(app, carousel, index);
    let world = app.world_mut();
    world
        .query_filtered::<(Entity, &ChildOf), With<Button>>()
        .iter(world)
        .find(|(_, parent)| parent.parent() == page)
        .unwrap()
        .0
}

/// How far right of the carousel page `index` is, in its widths, and
/// whether it shows.
fn placed(app: &mut App, carousel: Entity, index: usize) -> (f32, bool) {
    let entity = page_entity(app, carousel, index);
    let world = app.world();
    let translation = world.get::<UiTransform>(entity).unwrap().translation;
    let offset = match translation.x {
        Val::Percent(percent) => percent / 100.0,
        Val::Px(0.0) => 0.0,
        x => panic!("placed in percent of its width: {x:?}"),
    };
    let shows = *world.get::<Visibility>(entity).unwrap() != Visibility::Hidden;
    (offset, shows)
}

/// Whether page `index` takes input: its button in the tab order (with
/// its tab index), and no shield shown over the page.
fn takes_input(app: &mut App, carousel: Entity, index: usize) -> bool {
    let entity = page_entity(app, carousel, index);
    let tabbed = {
        let button = button(app, carousel, index);
        app.world().get::<TabIndex>(button) == Some(&TabIndex(0))
    };
    let world = app.world_mut();
    let shields: Vec<Visibility> = world
        .query_filtered::<(&ChildOf, &Visibility), With<CarouselShield>>()
        .iter(world)
        .filter(|(parent, _)| parent.parent() == entity)
        .map(|(_, visibility)| *visibility)
        .collect();
    assert!(!shields.is_empty(), "page {index} has a shield");
    tabbed && shields.iter().all(|&shield| shield == Visibility::Hidden)
}

/// How many shields page `index` of `carousel` has.
fn shields(app: &mut App, carousel: Entity, index: usize) -> usize {
    let page = page_entity(app, carousel, index);
    let world = app.world_mut();
    world
        .query_filtered::<&ChildOf, With<CarouselShield>>()
        .iter(world)
        .filter(|parent| parent.parent() == page)
        .count()
}

/// The visibility of each shield over `page`, an entity.
fn shields_over(app: &mut App, page: Entity) -> Vec<Visibility> {
    let world = app.world_mut();
    world
        .query_filtered::<(&ChildOf, &Visibility), With<CarouselShield>>()
        .iter(world)
        .filter(|(parent, _)| parent.parent() == page)
        .map(|(_, visibility)| *visibility)
        .collect()
}

fn focused(app: &App) -> Option<Entity> {
    app.world().resource::<InputFocus>().get()
}

/// The pages follow the finger, one to one, and back; nothing commits
/// until it lets go.
#[test]
fn the_pages_follow_the_finger() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let on = button(&mut app, carousel, 0);
    assert_eq!(placed(&mut app, carousel, 1), (1.0, false));
    drag(&mut app, on, -100.0);
    assert_eq!(pan(&app, carousel), 0.25);
    assert_eq!(placed(&mut app, carousel, 0), (-0.25, true));
    assert_eq!(placed(&mut app, carousel, 1), (0.75, true));
    assert_eq!(placed(&mut app, carousel, 2), (1.75, false));
    assert!(app.world().get::<Carousel>(carousel).unwrap().dragging());
    slide(&mut app, on, 60.0, 4.0);
    assert!((pan(&app, carousel) - 0.1).abs() < 1e-5, "back with it");
    assert_eq!(page(&app, carousel), 0);
    assert!(committed(&app).is_empty());
}

/// A swipe holds off the button it starts on until the finger lifts, in
/// an app with the headless widgets alone, without the scrolls' plugin:
/// the button is let go as the swipe ends, and taps again.
///
/// Wrong-answer: only the scrolls' plugin lets go of what a swipe held.
/// Ruled-out-by: the button's hold and lock gone once the finger lifts.
#[test]
fn a_swipe_lets_go_of_its_button_without_the_scrolls_plugin() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let on = button(&mut app, carousel, 0);
    drag(&mut app, on, -100.0);
    let held = |app: &App| app.world().entity(on).contains::<HeldByDragArea>();
    assert!(held(&app), "held while it swipes");
    lift(&mut app, on);
    assert!(!held(&app), "let go");
    assert!(
        !app.world()
            .entity(on)
            .contains::<bevy::ui::InteractionDisabled>()
    );
}

/// Let go half way, the carousel commits to the next page, tells the game
/// once, and springs on to it without passing it; short of half way,
/// slowly, it springs back and commits nothing.
#[test]
fn let_go_half_way_it_commits_and_springs_on() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let on = button(&mut app, carousel, 0);
    drag(&mut app, on, -220.0);
    lift(&mut app, on);
    assert_eq!(page(&app, carousel), 1);
    assert_eq!(committed(&app), [1]);
    let mut last = pan(&app, carousel);
    for _ in 0..60 {
        let at = pan(&app, carousel);
        assert!(at >= last && at <= 1.0);
        last = at;
        app.update();
    }
    assert_eq!(pan(&app, carousel), 1.0);
    assert!(app.world().get::<Carousel>(carousel).unwrap().settled());
    assert_eq!(placed(&mut app, carousel, 0), (-1.0, false));

    let on = button(&mut app, carousel, 1);
    drag(&mut app, on, -150.0);
    lift(&mut app, on);
    assert_eq!(page(&app, carousel), 1, "short");
    frames(&mut app, 60);
    assert_eq!(pan(&app, carousel), 1.0);
    assert_eq!(committed(&app), [1]);
}

/// Flicked, a short swipe commits, either way; held still before it lets
/// go, or flicked back against the way it went, it doesn't.
#[test]
fn a_flick_commits_however_short() {
    let mut app = app();
    let carousel = carousel(&mut app, 1, 3);
    let on = button(&mut app, carousel, 1);
    // 10 dp a frame is 600 dp/s: a flick.
    drag_by(&mut app, on, -40.0, 10.0);
    lift(&mut app, on);
    assert_eq!(page(&app, carousel), 2);
    frames(&mut app, 60);
    let on = button(&mut app, carousel, 2);
    drag_by(&mut app, on, 40.0, 10.0);
    lift(&mut app, on);
    assert_eq!(page(&app, carousel), 1, "and back");
    frames(&mut app, 60);

    let on = button(&mut app, carousel, 1);
    drag_by(&mut app, on, -40.0, 10.0);
    frames(&mut app, 30);
    lift(&mut app, on);
    assert_eq!(page(&app, carousel), 1, "held still");
    frames(&mut app, 60);
    drag_by(&mut app, on, -160.0, 4.0);
    slide(&mut app, on, 30.0, 10.0);
    lift(&mut app, on);
    assert_eq!(page(&app, carousel), 1, "flicked back");
    assert_eq!(committed(&app), [2, 1]);
}

/// A page set from code (a button, Back) pans there the same way, and
/// tells nothing; a pager step inside turns it, and tells.
#[test]
fn a_page_set_from_code_pans_the_same_way() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    app.world_mut().get_mut::<Pager>(carousel).unwrap().go_to(9);
    assert_eq!(page(&app, carousel), 2, "within the pages");
    app.update();
    let first = pan(&app, carousel);
    assert!(first > 0.0 && first < 1.0, "it springs: {first}");
    frames(&mut app, 3);
    let at = pan(&app, carousel);
    assert!((placed(&mut app, carousel, 0).0 + at).abs() < 1e-5);
    frames(&mut app, 90);
    assert_eq!(pan(&app, carousel), 2.0);
    assert!(committed(&app).is_empty());

    let step = app
        .world_mut()
        .spawn((Button, PagerStep::Previous, ChildOf(carousel)))
        .id();
    app.world_mut().trigger(Activate { entity: step });
    app.update();
    assert_eq!(committed(&app), [1]);
    frames(&mut app, 60);
    assert_eq!(pan(&app, carousel), 1.0);
}

/// Taken while it springs, the pan stops under the finger and follows it
/// from there, back to the page it left if let go past half way.
#[test]
fn a_swipe_takes_the_pan_where_it_is() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 2);
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 1;
    frames(&mut app, 8);
    let on = button(&mut app, carousel, 0);
    move_by(&mut app, on, DRAG_SLOP);
    let taken = pan(&app, carousel);
    assert!(taken > 0.3 && taken < 0.9, "{taken}");
    frames(&mut app, 5);
    assert!((pan(&app, carousel) - taken).abs() < 1e-5, "it holds");
    slide(&mut app, on, 160.0, 4.0);
    frames(&mut app, 10);
    assert!((pan(&app, carousel) - (taken - 0.4)).abs() < 1e-4);
    lift(&mut app, on);
    assert_eq!(page(&app, carousel), 0, "past half way back");
    frames(&mut app, 60);
    assert_eq!(pan(&app, carousel), 0.0);
}

/// Swiped past the first or last page, the pages give a little and the
/// edge lights; let go, they spring back and nothing commits. A cancelled
/// touch commits nothing either.
#[test]
fn past_the_ends_it_resists_and_lights_the_edge() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 2);
    let on = button(&mut app, carousel, 0);
    drag(&mut app, on, 120.0);
    let at = pan(&app, carousel);
    assert!(at < 0.0 && at > -EDGE_GIVE, "it gives: {at}");
    let edges = app.world().get::<Overscroll>(carousel).unwrap();
    assert!((edges.pulled(Edge::Left) - 120.0).abs() < 1e-3);
    assert_eq!(edges.pulled(Edge::Right), 0.0);
    lift(&mut app, on);
    frames(&mut app, 60);
    assert_eq!(pan(&app, carousel), 0.0);
    assert!(committed(&app).is_empty());

    drag(&mut app, on, -300.0);
    cancel(&mut app, on);
    frames(&mut app, 60);
    assert_eq!(
        (page(&app, carousel), pan(&app, carousel)),
        (0, 0.0),
        "cancelled"
    );
}

/// Only the committed page takes input: the others are hidden off the
/// carousel, and while they slide, shielded and out of the tab order;
/// committed, a page's button is back in it once the pan is half way to
/// it, where the focus goes too. The carousel leaves the pages' own tab
/// groups alone.
#[test]
fn only_the_committed_page_takes_input() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    assert!(takes_input(&mut app, carousel, 0));
    assert!(!takes_input(&mut app, carousel, 1));
    let on = button(&mut app, carousel, 0);
    drag(&mut app, on, -100.0);
    assert!(placed(&mut app, carousel, 1).1, "showing");
    assert!(!takes_input(&mut app, carousel, 1), "but taking nothing");
    lift(&mut app, on);
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 1;
    while pan(&app, carousel) <= 0.5 {
        app.update();
    }
    assert!(takes_input(&mut app, carousel, 1));
    assert!(!takes_input(&mut app, carousel, 0));
    assert!(placed(&mut app, carousel, 0).1, "while it slides out");
    let page = page_entity(&mut app, carousel, 1);
    assert_eq!(
        app.world().get::<TabGroup>(page).unwrap().order,
        1,
        "its own"
    );
}

/// A button on a page off the keys, copied with Bevy's entity cloning,
/// has a copy as the game gave it the button: one copied onto the page is
/// off the keys with the button, and on them, with the tab index the game
/// gave it, as the page is given them; one copied with no parent, on no
/// page, is on them at once. The button itself is held as before.
///
/// Wrong answers: a copy of what the button has while its page is off the
/// keys, no tab index, which no holder gives back, so that the copy is out
/// of the tab order for good (ruled out by both copies' tab index 0, once
/// on no page off the keys); and a copy held by the page's holder copied
/// with it, which nothing lets go of on a node on no page (ruled out by
/// the root copy's tab index at once).
#[test]
fn a_copy_of_a_button_on_a_page_off_the_keys_has_them_as_the_game_gave_them() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let parked = button(&mut app, carousel, 1);
    assert_eq!(app.world().get::<TabIndex>(parked), None, "off the keys");
    let world = app.world_mut();
    let beside = world.entity_mut(parked).clone_and_spawn();
    let alone = world
        .entity_mut(parked)
        .clone_and_spawn_with_opt_out(|builder| {
            builder.deny::<ChildOf>();
        });
    app.update();
    let tab = |app: &App, entity| app.world().get::<TabIndex>(entity).copied();
    assert_eq!(
        tab(&app, alone),
        Some(TabIndex(0)),
        "on no page: on the keys"
    );
    assert_eq!(tab(&app, beside), None, "on the page: off the keys");
    assert_eq!(tab(&app, parked), None, "the button: off the keys");
    turn_half_way(&mut app, carousel, 1);
    assert_eq!(tab(&app, beside), Some(TabIndex(0)), "the copy on the page");
    assert_eq!(tab(&app, parked), Some(TabIndex(0)), "the button");
    assert_eq!(tab(&app, alone), Some(TabIndex(0)), "the copy on no page");
}

/// Turns `carousel` to `page` from code, and runs frames until its pan is
/// half way there: the focus stays where it was until then.
fn turn_half_way(app: &mut App, carousel: Entity, page: usize) {
    let before = focused(app);
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = page;
    for _ in 0..60 {
        app.update();
        if (pan(app, carousel) - page as f32).abs() <= 0.5 {
            return;
        }
        assert_eq!(focused(app), before, "moved with the page mostly off");
    }
    panic!("never half way to {page}");
}

/// The focus starts on the committed page's target, goes to the target
/// of each page committed once the pan is half way to it (not while that
/// page is mostly off the carousel), and leaves a page going away that
/// has none.
#[test]
fn the_focus_goes_with_the_committed_page() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let first = button(&mut app, carousel, 0);
    let second = button(&mut app, carousel, 1);
    assert_eq!(focused(&app), Some(first));
    turn_half_way(&mut app, carousel, 1);
    assert_eq!(focused(&app), Some(second));
    turn_half_way(&mut app, carousel, 2);
    assert_eq!(focused(&app), None, "off the page going away");

    // Focus outside the pages stays where it is, unless a page committed
    // has a target.
    let outside = app.world_mut().spawn(Button).id();
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(outside, bevy::input_focus::FocusCause::Navigated);
    turn_half_way(&mut app, carousel, 1);
    assert_eq!(focused(&app), Some(second));
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(outside, bevy::input_focus::FocusCause::Navigated);
    turn_half_way(&mut app, carousel, 2);
    assert_eq!(focused(&app), Some(outside));
}

/// A page committed and taken back before the pan is half way to it
/// never takes the focus.
#[test]
fn a_page_taken_back_early_never_takes_the_focus() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let first = button(&mut app, carousel, 0);
    button(&mut app, carousel, 1);
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 1;
    frames(&mut app, 3);
    assert!(pan(&app, carousel) < 0.5);
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 0;
    frames(&mut app, 60);
    assert_eq!(focused(&app), Some(first));
}

/// Spawned on a page, a carousel rests there: nothing slides in. A page
/// built again is in its place as it comes, never a frame out of it, and
/// off the keys; its shield comes with the frame's `Structure`, before
/// the page is laid out, so before any pointer can reach it.
#[test]
fn pages_are_in_place_as_they_come() {
    let mut app = app();
    let carousel = carousel(&mut app, 2, 3);
    assert_eq!(pan(&app, carousel), 2.0);
    assert_eq!(placed(&mut app, carousel, 2), (0.0, true));
    assert_eq!(placed(&mut app, carousel, 1), (-1.0, false));

    let old = page_entity(&mut app, carousel, 1);
    let world = app.world_mut();
    world.entity_mut(old).despawn();
    let built = world
        .spawn((CarouselPage(1), TabGroup::new(4), ChildOf(carousel)))
        .id();
    world.spawn((Button, Node::default(), TabIndex(0), ChildOf(built)));
    world.flush();
    assert_eq!(placed(&mut app, carousel, 1), (-1.0, false));
    let on_it = button(&mut app, carousel, 1);
    assert_ne!(app.world().get::<TabIndex>(on_it), Some(&TabIndex(0)));
    app.update();
    assert_eq!(shields(&mut app, carousel, 1), 1);
    assert!(!takes_input(&mut app, carousel, 1));
    let group = app.world().get::<TabGroup>(built).unwrap();
    assert_eq!((group.order, group.modal), (4, false), "its own");
}

/// With motion reduced, nothing follows the finger; a short swipe commits
/// as a pager's does, and the pages cut.
#[test]
fn with_motion_reduced_the_pages_cut() {
    let mut app = app();
    app.insert_resource(ReducedMotion(true));
    let carousel = carousel(&mut app, 0, 3);
    let on = button(&mut app, carousel, 0);
    drag(&mut app, on, -100.0);
    assert_eq!(pan(&app, carousel), 0.0);
    assert_eq!(placed(&mut app, carousel, 1), (1.0, false));
    lift(&mut app, on);
    assert_eq!(committed(&app), [1]);
    assert_eq!(pan(&app, carousel), 1.0);
    assert_eq!(placed(&mut app, carousel, 0), (-1.0, false));
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 2;
    app.update();
    assert_eq!(pan(&app, carousel), 2.0, "from code too");
}

/// A swipe area around the carousel (the whole screen) pans it, in the
/// carousel's widths, and lights its own edges; a pager before it in the
/// area (the "page / pages" arrows in a header) doesn't take the swipe.
#[test]
fn an_area_around_the_carousel_pans_it() {
    let mut app = app();
    let world = app.world_mut();
    let screen = world.spawn((PageSwipe::default(), Node::default())).id();
    world.spawn((Pager { page: 0, pages: 5 }, ChildOf(screen)));
    let carousel = world
        .spawn((
            Carousel::default(),
            Pager { page: 0, pages: 2 },
            ChildOf(screen),
        ))
        .id();
    for index in 0..2 {
        world.spawn((CarouselPage(index), ChildOf(carousel)));
    }
    let elsewhere = world.spawn((Button, Node::default(), ChildOf(screen))).id();
    lay_out(&mut app, carousel, 200.0);
    app.update();
    drag(&mut app, elsewhere, -50.0);
    assert!((pan(&app, carousel) - 0.25).abs() < 1e-5, "50 dp of 200");
    drag(&mut app, elsewhere, 100.0);
    let edges = app.world().get::<Overscroll>(screen).unwrap();
    assert!(edges.pulled(Edge::Left) > 0.0, "the area's edge lights");
    lift(&mut app, elsewhere);
    frames(&mut app, 60);
    drag(&mut app, elsewhere, -150.0);
    lift(&mut app, elsewhere);
    assert_eq!(page(&app, carousel), 1);
}

/// A carousel in another (a paged table on a page) keeps its swipes,
/// past its ends too, where it resists and the outer stays; one with a
/// single page leaves them to the outer.
#[test]
fn an_inner_carousel_keeps_its_swipes() {
    let mut app = app();
    let outer = carousel(&mut app, 0, 2);
    let holder = page_entity(&mut app, outer, 0);
    let world = app.world_mut();
    let inner = world
        .spawn((
            Carousel::default(),
            Pager { page: 0, pages: 2 },
            PageSwipe::default(),
            ChildOf(holder),
        ))
        .id();
    let mut rows = Vec::new();
    for index in 0..2 {
        let row = world.spawn((CarouselPage(index), ChildOf(inner))).id();
        rows.push(world.spawn((Button, Node::default(), ChildOf(row))).id());
    }
    lay_out(&mut app, inner, 200.0);
    app.update();

    drag(&mut app, rows[0], -120.0);
    assert!((pan(&app, inner) - 0.6).abs() < 1e-4);
    assert_eq!(pan(&app, outer), 0.0, "the outer stays");
    lift(&mut app, rows[0]);
    assert_eq!((page(&app, inner), page(&app, outer)), (1, 0));
    frames(&mut app, 60);
    drag(&mut app, rows[1], -120.0);
    assert!(pan(&app, inner) > 1.0, "past its last page, it gives");
    assert_eq!(pan(&app, outer), 0.0, "and the outer stays");
    lift(&mut app, rows[1]);
    assert_eq!((page(&app, inner), page(&app, outer)), (1, 0));
    frames(&mut app, 60);

    app.world_mut().get_mut::<Pager>(inner).unwrap().pages = 1;
    app.world_mut().get_mut::<Pager>(inner).unwrap().page = 0;
    frames(&mut app, 60);
    drag(&mut app, rows[0], -220.0);
    assert!(pan(&app, outer) > 0.5, "nothing to turn: the outer pans");
    lift(&mut app, rows[0]);
    assert_eq!(page(&app, outer), 1);
}

/// Touch `id`.
fn touch(id: u64) -> Pointer {
    pointer_of(PointerId::Touch(id))
}

/// Moves touch `id` on `on` by `dx` dp, in moves of 4 dp a frame.
fn slide_with(app: &mut App, id: u64, on: Entity, dx: f32) {
    let moves = (dx.abs() / 4.0).round().max(1.0) as usize;
    for _ in 0..moves {
        down(app, id, on);
        app.world_mut().trigger(PointerDrag {
            entity: on,
            pointer: touch(id),
            button: PointerButton::Primary,
            distance: Vec2::ZERO,
            delta: Vec2::new(dx / moves as f32, 0.0),
        });
        app.update();
    }
}

fn lift_with(app: &mut App, id: u64, on: Entity) {
    let end = PointerDragEnd {
        entity: on,
        pointer: touch(id),
        button: PointerButton::Primary,
        distance: Vec2::ZERO,
    };
    up(app, id);
    app.world_mut().trigger(end.clone());
    app.world_mut().write_message(end);
    app.update();
}

/// Picking has touch `id` down on `on`, as from its press to its lift.
fn down(app: &mut App, id: u64, on: Entity) {
    pressing(app, PointerId::Touch(id), PointerButton::Primary, on);
}

/// Picking no longer has touch `id` down: as it has once it sends the
/// touch's drag end or cancel.
fn up(app: &mut App, id: u64) {
    lifted(app, PointerId::Touch(id));
}

/// A second finger on a carousel another pans neither pans it nor,
/// lifting, lets go of the pan: the pages follow the first finger alone.
///
/// Wrong-answer: both fingers' moves pan it, adding up.
/// Ruled-out-by: the pan still a quarter after the second finger's 100 dp.
/// Wrong-answer: any finger's lift lets the pan go.
/// Ruled-out-by: still dragged, nothing committed, as the second lifts;
/// and the first finger's 120 dp more panning on from there.
#[test]
fn a_second_finger_neither_pans_nor_lets_go_of_a_carousel() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let on = button(&mut app, carousel, 0);
    drag(&mut app, on, -100.0);
    assert_eq!(pan(&app, carousel), 0.25);
    slide_with(&mut app, 2, on, -100.0);
    assert_eq!(pan(&app, carousel), 0.25, "the second finger's moves");
    lift_with(&mut app, 2, on);
    assert!(app.world().get::<Carousel>(carousel).unwrap().dragging());
    assert!(committed(&app).is_empty());
    slide(&mut app, on, -120.0, 4.0);
    assert!((pan(&app, carousel) - 0.55).abs() < 1e-5);
    frames(&mut app, 10);
    lift(&mut app, on);
    assert_eq!(committed(&app), [1]);
}

/// The finger panning a carousel lifts while another is still down on it:
/// that one carries the pan on from where it is, as a phone's pages do.
///
/// Wrong-answer: the first finger's lift lets the pan go, and the other
/// finger takes it afresh, past the slop.
/// Ruled-out-by: still dragged and nothing committed as the first lifts,
/// and the second finger's 100 dp panning a quarter page on from there.
#[test]
fn a_finger_left_on_a_carousel_carries_the_pan_on() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let on = button(&mut app, carousel, 0);
    down(&mut app, 1, on);
    down(&mut app, 2, on);
    drag(&mut app, on, -150.0);
    assert!((pan(&app, carousel) - 0.375).abs() < 1e-5);
    up(&mut app, 1);
    lift(&mut app, on);
    assert!(app.world().get::<Carousel>(carousel).unwrap().dragging());
    assert!(committed(&app).is_empty());
    slide_with(&mut app, 2, on, -100.0);
    assert!((pan(&app, carousel) - 0.625).abs() < 1e-5, "carried on");
    frames(&mut app, 10);
    up(&mut app, 2);
    lift_with(&mut app, 2, on);
    assert_eq!(committed(&app), [1]);
}

/// A page copied alone, with its button (Bevy's linked cloning), into the
/// carousel it is on, is a page of it as one spawned there: one shield,
/// shown while the page isn't committed and hidden once it is.
///
/// Wrong answer: the copy placed as it lands, before Bevy copies its
/// children, and given a shield of its own besides the one copied with
/// it, of which only the first follows the pan (ruled out by counting
/// the copy's shields, and by every shield over it hidden once its page
/// is committed).
#[test]
fn a_page_copied_alone_has_one_shield() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let page = page_entity(&mut app, carousel, 1);
    let copy = app
        .world_mut()
        .entity_mut(page)
        .clone_and_spawn_with_opt_out(|builder| {
            builder.linked_cloning(true);
        });
    app.update();
    let parent = app.world().get::<ChildOf>(copy).map(ChildOf::parent);
    assert_eq!(parent, Some(carousel), "copied onto the carousel");
    assert_eq!(shields_over(&mut app, copy), [Visibility::Inherited]);
    turn_half_way(&mut app, carousel, 1);
    frames(&mut app, 30);
    assert_eq!(shields_over(&mut app, copy), [Visibility::Hidden]);
    assert_eq!(shields_over(&mut app, page), [Visibility::Hidden]);
}

/// A carousel copied whole, its pages and buttons with it (Bevy's linked
/// cloning), is a carousel as the game spawned it: the copy's page with
/// the keys has them, its other pages none, and turning the copy hands
/// them on in the copy alone. The carousel copied is left as it was.
///
/// Wrong answers: the copied pages' keys as the copy's records kept them
/// with no holder to let go, so the copy's page with the keys has none
/// (ruled out by its button's tab index); the copy's turn reaching
/// the carousel it was copied from (ruled out by its page 0 on the keys
/// and page 1 off them after); and a copied page given a shield of its
/// own besides the one copied with it, as Bevy copies a page before its
/// children, of which only one follows the pan (ruled out by one shield
/// on each page, and by the copy's page 1 unshielded once turned to).
#[test]
fn a_carousel_copied_whole_is_a_carousel_as_spawned() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let copy = app
        .world_mut()
        .entity_mut(carousel)
        .clone_and_spawn_with_opt_out(|builder| {
            builder.linked_cloning(true);
        });
    lay_out(&mut app, copy, WIDTH);
    app.update();
    for index in 0..3 {
        for of in [copy, carousel] {
            assert_eq!(shields(&mut app, of, index), 1, "page {index} of {of}");
        }
        let on = index == 0;
        assert_eq!(takes_input(&mut app, copy, index), on, "copy, page {index}");
        assert_eq!(takes_input(&mut app, carousel, index), on, "page {index}");
    }
    turn_half_way(&mut app, copy, 1);
    for _ in 0..30 {
        app.update();
    }
    for index in 0..3 {
        assert_eq!(
            takes_input(&mut app, copy, index),
            index == 1,
            "copy, page {index}"
        );
        assert_eq!(
            takes_input(&mut app, carousel, index),
            index == 0,
            "page {index}"
        );
    }
}
