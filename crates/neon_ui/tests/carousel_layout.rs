//! The carousel under Bevy's real UI layout, in a window: where its pages
//! end up, and how tall it is, are what layout makes of them.

mod support;

use std::fmt::Write;

use bevy::{
    ecs::system::RunSystemOnce,
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
        touch::TouchPhase,
    },
    input_focus::{
        FocusCause, InputFocus,
        directional_navigation::DirectionalNavigationPlugin,
        tab_navigation::{TabGroup, TabIndex, TabNavigationPlugin},
    },
    math::CompassOctant,
    picking::{Pickable, events::PointerPress},
    prelude::*,
    ui::{
        auto_directional_navigation::{AutoDirectionalNavigation, AutoDirectionalNavigator},
        picking_backend::{UiPickingCamera, UiPickingSettings},
    },
};
use neon_ui::{
    NeonUiPlugin,
    anim::{AfterFade, FadeOut},
    headless::{Carousel, CarouselFocus, CarouselPage, CarouselShield, PageSwipe, Pager},
};
use support::Line;
use ui_testkit::{rect, touch};

/// An app laying out its UI in a 400 × 300 dp window at scale 2.
fn app() -> App {
    ui_testkit::layout_app(400, 300, NeonUiPlugin)
}

/// Pages of different heights, in a carousel 300 dp wide, 50 dp in.
fn carousel(app: &mut App) -> (Entity, [Entity; 3]) {
    let world = app.world_mut();
    let root = world
        .spawn(Node {
            padding: UiRect::left(px(50)),
            align_items: AlignItems::Start,
            ..default()
        })
        .id();
    let carousel = world
        .spawn((
            Carousel::default(),
            Pager { page: 0, pages: 3 },
            PageSwipe::default(),
            Node {
                width: px(300),
                ..default()
            },
            ChildOf(root),
        ))
        .id();
    let pages = [100.0, 160.0, 40.0].map(|height| {
        let page = world
            .spawn((CarouselPage::default(), ChildOf(carousel)))
            .id();
        world.spawn((
            Node {
                height: px(height),
                ..default()
            },
            TabIndex(0),
            ChildOf(page),
        ));
        page
    });
    for (index, &page) in pages.iter().enumerate() {
        world.entity_mut(page).insert(CarouselPage(index));
    }
    app.update();
    app.update();
    (carousel, pages)
}

/// The pages lie side by side as far off as the pan is from each, each
/// as wide as the carousel, which is as tall as its tallest page.
#[test]
fn the_pages_lie_side_by_side_along_the_pan() {
    let mut app = app();
    let (carousel, pages) = carousel(&mut app);
    let frame = rect(&app, carousel);
    assert_eq!((frame.min.x, frame.width()), (50.0, 300.0));
    assert_eq!(frame.height(), 160.0, "as tall as the tallest page");
    for (index, &page) in pages.iter().enumerate() {
        let at = rect(&app, page);
        assert_eq!(at.width(), 300.0);
        assert_eq!(at.min.x, 50.0 + 300.0 * index as f32, "page {index}");
        assert_eq!(at.min.y, frame.min.y);
    }

    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 1;
    for _ in 0..6 {
        app.update();
    }
    let pan = app.world().get::<Carousel>(carousel).unwrap().pan();
    assert!(pan > 0.2 && pan < 0.95, "on its way: {pan}");
    for (index, &page) in pages.iter().enumerate() {
        let expected = 50.0 + 300.0 * (index as f32 - pan);
        assert!(
            (rect(&app, page).min.x - expected).abs() < 0.5,
            "page {index}"
        );
    }
    let frame_now = rect(&app, carousel);
    assert_eq!(frame_now, frame, "the carousel itself stays put");
}

/// The carousel's tree, one entity a line, indented by depth: what it is,
/// where layout put it, and what the carousel made of it (shown, taking
/// taps, in the tab order: each page's content has a tab index, which the
/// carousel holds off it while the page is off the keys). No entity ids,
/// so it reads the same each run.
fn tree(app: &App, carousel: Entity) -> String {
    support::tree(app, carousel, &|app, e| {
        let what = if let Some(pager) = e.get::<Pager>() {
            format!("Carousel page {} of {}", pager.page, pager.pages)
        } else if let Some(page) = e.get::<CarouselPage>() {
            format!("CarouselPage({})", page.0)
        } else if e.contains::<CarouselShield>() {
            "CarouselShield".to_owned()
        } else {
            "Node".to_owned()
        };
        let mut notes = Vec::new();
        if e.contains::<CarouselShield>() {
            // What Bevy's UI picking goes by: whether it is drawn, and its
            // `Pickable`.
            let takes = e.get::<InheritedVisibility>().is_some_and(|v| v.get())
                && e.get::<Pickable>().is_none_or(|p| p.is_hoverable);
            notes.push(
                if takes {
                    "takes taps"
                } else {
                    "lets taps through"
                }
                .to_owned(),
            );
        } else if e.get::<Visibility>() == Some(&Visibility::Hidden) {
            notes.push("hidden".to_owned());
        }
        if e.contains::<TabIndex>() {
            notes.push("in the tab order".to_owned());
        }
        if e.contains::<CarouselFocus>() {
            notes.push("focus target".to_owned());
        }
        if app.world().resource::<InputFocus>().get() == Some(e.id()) {
            notes.push("focused".to_owned());
        }
        Some(Line { what, notes })
    })
}

/// The carousel's tree at rest on its first page, and on its way to the
/// second, not yet half way: where each page lies, which shows, and which
/// takes input. The second takes taps, and the first still has the keys.
#[test]
fn the_tree_at_rest_and_panning() {
    let mut app = app();
    let (carousel, pages) = carousel(&mut app);
    let world = app.world();
    let content = world
        .get::<Children>(pages[1])
        .unwrap()
        .iter()
        .find(|&kid| !world.entity(kid).contains::<CarouselShield>())
        .unwrap();
    app.world_mut().entity_mut(content).insert(CarouselFocus);
    app.update();
    let mut both = format!("at rest:\n{}", tree(&app, carousel));
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 1;
    for _ in 0..6 {
        app.update();
    }
    let pan = app.world().get::<Carousel>(carousel).unwrap().pan();
    write!(
        both,
        "\n6 frames toward page 1, pan {pan:.3}:\n{}",
        tree(&app, carousel)
    )
    .unwrap();
    insta::assert_snapshot!(both);
}

/// Every entity a press reached, the first frame it lands and as it
/// bubbles up.
#[derive(Resource, Default)]
struct Pressed(Vec<Entity>);

/// Presses the middle of what page `index` of `pages` shows, and gives
/// what the press reached.
fn press_on(app: &mut App, pages: [Entity; 3], index: usize) -> Vec<Entity> {
    let shown = rect(app, pages[index]).intersect(rect(app, carousel_of(app, pages)));
    assert!(!shown.is_empty(), "page {index} shows");
    press_at(app, shown.center())
}

/// Presses `at`, and gives what the press reached.
fn press_at(app: &mut App, at: Vec2) -> Vec<Entity> {
    if !app.world().contains_resource::<Pressed>() {
        app.init_resource::<Pressed>().add_observer(
            |press: On<PointerPress>, mut pressed: ResMut<Pressed>| pressed.0.push(press.entity),
        );
    }
    touch(app, TouchPhase::Started, at);
    app.update();
    touch(app, TouchPhase::Ended, at);
    app.update();
    std::mem::take(&mut app.world_mut().resource_mut::<Pressed>().0)
}

fn carousel_of(app: &App, pages: [Entity; 3]) -> Entity {
    app.world().get::<ChildOf>(pages[0]).unwrap().parent()
}

/// The shield over `page`.
fn shield(app: &App, page: Entity) -> Entity {
    let world = app.world();
    world
        .get::<Children>(page)
        .unwrap()
        .iter()
        .find(|&kid| world.entity(kid).contains::<CarouselShield>())
        .unwrap()
}

/// Sets `carousel` on its way to page 1, past half way, where the keys
/// and the focus go to it, the first page still showing.
fn toward_page_1(app: &mut App, carousel: Entity) {
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 1;
    let pan = |app: &App| app.world().get::<Carousel>(carousel).unwrap().pan();
    while pan(app) <= 0.5 {
        app.update();
    }
    // The keys are handed over in the frame after the pan passes half way.
    app.update();
    assert!(pan(app) < 0.8, "on its way: {}", pan(app));
}

/// A press on the page sliding out while the carousel settles on another,
/// the carousel fading, reaches nothing under the fade: not the page's
/// shield, nor the carousel it would bubble to, but goes through to what
/// the carousel is on. Without the fade it lands on the shield.
///
/// Wrong answer: a fade that takes the shields off the pointer as it
/// begins, with the first page committed and its shield letting taps
/// through, and leaves the carousel to shield the page as it is no
/// longer committed: ruled out by committing the second page after the
/// fade began.
#[test]
fn a_press_on_a_page_sliding_out_reaches_nothing_while_the_carousel_fades() {
    for fading in [false, true] {
        let mut app = app();
        let (carousel, pages) = carousel(&mut app);
        if fading {
            app.world_mut()
                .entity_mut(carousel)
                .insert(FadeOut::new(10.0, AfterFade::Stay));
        }
        toward_page_1(&mut app, carousel);
        let reached = press_on(&mut app, pages, 0);
        if fading {
            let root = app.world().get::<ChildOf>(carousel).unwrap().parent();
            assert_eq!(reached[..1], [root], "through to what is under it");
        } else {
            let shield = shield(&app, pages[0]);
            assert_eq!(reached[..3], [shield, pages[0], carousel]);
        }
    }
}

/// The frame a fade is taken away from a carousel that committed another
/// page while it faded, the pages take taps as they are now: the page
/// committed since takes them, the one before is shielded.
///
/// Wrong answer: a fade that puts back how each shield took the pointer
/// when the fade began, which the carousel corrects only later in the
/// frame, after the press has been picked: ruled out by pressing in the
/// first frame after the fade is gone, on both pages.
#[test]
fn a_fade_taken_away_leaves_the_pages_shielded_as_they_are_now() {
    let mut app = app();
    let (carousel, pages) = carousel(&mut app);
    app.world_mut()
        .entity_mut(carousel)
        .insert(FadeOut::new(10.0, AfterFade::Stay));
    toward_page_1(&mut app, carousel);
    app.world_mut().entity_mut(carousel).remove::<FadeOut>();
    app.update();
    assert_eq!(press_on(&mut app, pages, 1)[..2], [pages[1], carousel]);
    let shield = shield(&app, pages[0]);
    assert_eq!(press_on(&mut app, pages, 0)[..1], [shield]);
}

/// A page built again while it slides out, not committed and still
/// showing, is shielded before any pointer can reach it: a press in the
/// next frame lands on its shield, not on its content.
///
/// Wrong answer: a shield spawned in `Structure` but not ordered before
/// Bevy's UI stack (`UiSystems::Stack`), which picking goes by, so that
/// the page is picked unshielded for a frame; or one spawned after
/// layout. Ruled out by pressing in the frame after the page is built.
#[test]
fn a_page_built_again_while_it_slides_out_is_shielded_at_once() {
    let mut app = app();
    let (carousel, mut pages) = carousel(&mut app);
    toward_page_1(&mut app, carousel);
    let world = app.world_mut();
    world.entity_mut(pages[0]).despawn();
    pages[0] = world.spawn((CarouselPage(0), ChildOf(carousel))).id();
    let content = world
        .spawn((
            Node {
                width: percent(100),
                height: px(100),
                ..default()
            },
            ChildOf(pages[0]),
        ))
        .id();
    app.update();
    let reached = press_on(&mut app, pages, 0);
    let shield = shield(&app, pages[0]);
    assert_eq!(reached[..1], [shield], "not {content}: {reached:?}");
}

/// What is done to a page sliding out (page 0), or one off the carousel
/// (page 2), to leave a node that is no page of the carousel.
#[derive(Clone, Copy, Debug)]
enum NoPage {
    /// The page moved beside the carousel.
    Moved(usize),
    /// The page left in the carousel, no longer a [`CarouselPage`].
    Unmarked(usize),
    /// The page copied whole beside the carousel, all but its
    /// `CarouselPage` (Bevy's linked cloning).
    CopiedUnmarked(usize),
    /// What is on page 0, its shield with it, moved onto a node beside
    /// the carousel.
    ChildrenMoved,
}

/// The node on `page` that isn't its shield.
fn content_of(world: &World, page: Entity) -> Entity {
    world
        .get::<Children>(page)
        .unwrap()
        .iter()
        .find(|&kid| !world.entity(kid).contains::<CarouselShield>())
        .unwrap()
}

/// A node that is no page of the carousel, though it was one or was
/// copied from one, shows and takes taps as any node does: a press on
/// what is on it reaches that, not a shield left over it. It is laid out
/// as the game set it, with nothing the carousel wrote to the page left
/// on it (hidden, moved along the row, in the carousel's one cell). A
/// page that loses its `CarouselPage` loses its shield, despawned.
///
/// Wrong answers: a shield taken off a node only as it loses its
/// `CarouselPage`, left shown over a copy that never had one or a node
/// it was moved onto (ruled out by the copy and the children moved); a
/// page given back its taps but not what the carousel wrote to it, so
/// that one off the carousel when it leaves stays hidden and moved off
/// past the window (ruled out by page 2, moved, unmarked and copied),
/// or left in the carousel's one cell, over the pages (ruled out by a
/// page unmarked laid out below them); a shield only hidden as its page loses the marker (ruled out by the
/// shield gone). The control: the same press on page 0, a page, lands
/// on its shield.
#[test]
fn a_node_no_longer_a_page_shows_and_takes_taps() {
    use NoPage::*;
    for no_page in [
        Moved(0),
        Moved(2),
        Unmarked(0),
        Unmarked(2),
        CopiedUnmarked(0),
        CopiedUnmarked(2),
        ChildrenMoved,
    ] {
        let mut app = app();
        let (carousel, pages) = carousel(&mut app);
        toward_page_1(&mut app, carousel);
        for page in pages {
            let content = content_of(app.world(), page);
            app.world_mut().get_mut::<Node>(content).unwrap().width = percent(100);
        }
        let shields = pages.map(|page| shield(&app, page));
        assert_eq!(press_on(&mut app, pages, 0)[..1], [shields[0]], "a page");
        let root = app.world().get::<ChildOf>(carousel).unwrap().parent();
        let column = Node {
            width: px(300),
            flex_direction: FlexDirection::Column,
            ..default()
        };
        let world = app.world_mut();
        let elsewhere = world.spawn((column, ChildOf(root))).id();
        let content = match no_page {
            Moved(index) => {
                world.entity_mut(pages[index]).insert(ChildOf(elsewhere));
                content_of(world, pages[index])
            }
            Unmarked(index) => {
                world.entity_mut(pages[index]).remove::<CarouselPage>();
                content_of(world, pages[index])
            }
            CopiedUnmarked(index) => {
                let copy = world
                    .entity_mut(pages[index])
                    .clone_and_spawn_with_opt_out(|builder| {
                        builder.linked_cloning(true).deny::<CarouselPage>();
                    });
                world.entity_mut(copy).insert(ChildOf(elsewhere));
                content_of(world, copy)
            }
            ChildrenMoved => {
                let content = content_of(world, pages[0]);
                for kid in [content, shields[0]] {
                    world.entity_mut(kid).insert(ChildOf(elsewhere));
                }
                content
            }
        };
        app.update();
        let window = Rect::new(0.0, 0.0, 400.0, 300.0);
        let shown = rect(&app, content).intersect(window);
        assert!(!shown.is_empty(), "{no_page:?}: in the window");
        let reached = press_at(&mut app, shown.center());
        assert_eq!(reached[..1], [content], "{no_page:?}");
        let keys = app.world().get::<TabIndex>(content);
        assert_eq!(keys, Some(&TabIndex(0)), "{no_page:?}: on the keys");
        if let Unmarked(index) = no_page {
            let gone = app.world().get_entity(shields[index]).is_err();
            assert!(gone, "{no_page:?}: its shield despawned");
            // Out of the pages' one cell: in the row below them.
            let below = rect(&app, pages[1]).max.y;
            assert_eq!(rect(&app, content).min.y, below, "{no_page:?}");
        }
    }
}

/// A page taken out of its carousel keeps its shield, hidden, and put
/// back while it slides out has that one shown again: the same shield,
/// and only one.
///
/// Wrong answer: a shield despawned as its page leaves the carousel,
/// and a new one made in `Structure` once it is back, so that a page
/// put back after `Structure` is unshielded for a frame. Ruled out by
/// the shield's entity, and the one shield over the page.
#[test]
fn a_page_put_back_in_its_carousel_keeps_its_shield() {
    let mut app = app();
    let (carousel, pages) = carousel(&mut app);
    toward_page_1(&mut app, carousel);
    let shield = shield(&app, pages[0]);
    let root = app.world().get::<ChildOf>(carousel).unwrap().parent();
    app.world_mut().entity_mut(pages[0]).insert(ChildOf(root));
    app.update();
    let visibility = |app: &App| *app.world().get::<Visibility>(shield).unwrap();
    assert_eq!(visibility(&app), Visibility::Hidden, "out: hidden");
    app.world_mut()
        .entity_mut(pages[0])
        .insert(ChildOf(carousel));
    app.update();
    let world = app.world();
    let over = world.get::<Children>(pages[0]).unwrap().iter();
    let over: Vec<_> = over
        .filter(|&kid| world.entity(kid).contains::<CarouselShield>())
        .collect();
    assert_eq!(over, [shield], "the one it had");
    assert_eq!(visibility(&app), Visibility::Inherited, "back: shown");
}

/// A page's shield moved onto another page, which has one of its own, is
/// despawned: every shield is over exactly one page, and that page's
/// only one, so the committed page, given a second, still takes taps.
///
/// Wrong answer: a page's first shield placed and the others left as
/// they were, shown over the committed page. Ruled out by the press on
/// it, and its one shield.
#[test]
fn a_shield_moved_onto_another_page_is_despawned() {
    let mut app = app();
    let (carousel, pages) = carousel(&mut app);
    toward_page_1(&mut app, carousel);
    let content = content_of(app.world(), pages[1]);
    app.world_mut().get_mut::<Node>(content).unwrap().width = percent(100);
    let own = shield(&app, pages[1]);
    let moved = shield(&app, pages[0]);
    app.world_mut().entity_mut(moved).insert(ChildOf(pages[1]));
    app.update();
    assert!(app.world().get_entity(moved).is_err(), "despawned");
    assert_eq!(shield(&app, pages[1]), own);
    assert_eq!(press_on(&mut app, pages, 1)[..1], [content]);
}

/// Where Bevy's UI picking takes only nodes marked [`Pickable`] (and
/// cameras marked [`UiPickingCamera`]), a page sliding out is shielded
/// all the same: a press on it lands on its shield, not on the page the
/// game marked.
///
/// Wrong answer: a shield that takes taps only by having no `Pickable`,
/// which this setting skips.
#[test]
fn a_page_sliding_out_is_shielded_where_picking_needs_markers() {
    let mut app = app();
    app.insert_resource(UiPickingSettings {
        require_markers: true,
    });
    let camera = ui_testkit::one::<Camera2d>(&mut app);
    app.world_mut().entity_mut(camera).insert(UiPickingCamera);
    let (carousel, pages) = carousel(&mut app);
    for entity in pages.into_iter().chain([carousel]) {
        app.world_mut()
            .entity_mut(entity)
            .insert(Pickable::default());
    }
    toward_page_1(&mut app, carousel);
    let shield = shield(&app, pages[0]);
    assert_eq!(press_on(&mut app, pages, 0)[..1], [shield]);
}

/// A page off the carousel is hidden, its shield with it: in a carousel
/// that doesn't clip its pages, a press beside it, where the next page
/// would lie, reaches neither the page nor its shield.
///
/// Wrong answer: a shield shown over a page that isn't committed whether
/// or not the page is (`Visibility::Visible`), so it takes taps where its
/// hidden page lies.
#[test]
fn a_press_where_a_hidden_page_lies_reaches_none_of_it() {
    let mut app = app();
    let (_, pages) = carousel(&mut app);
    let beside = rect(&app, pages[1]);
    assert_eq!(beside.min.x, 350.0, "beside the carousel, in the window");
    let shield = shield(&app, pages[1]);
    let reached = press_at(&mut app, Vec2::new(375.0, 20.0));
    assert!(
        !reached.contains(&shield) && !reached.contains(&pages[1]),
        "{reached:?}"
    );
}

/// An app laid out as [`app`]'s, with Tab and the arrows.
fn keys_app() -> App {
    let mut app = app();
    app.add_plugins((
        bevy::input_focus::InputDispatchPlugin,
        TabNavigationPlugin,
        DirectionalNavigationPlugin,
    ));
    app
}

/// A key: a node 40 dp square, in the tab order (index 0) and on the
/// arrows.
fn key(world: &mut World, parent: Entity) -> Entity {
    let node = Node {
        width: px(40),
        height: px(40),
        ..default()
    };
    world
        .spawn((
            node,
            TabIndex(0),
            AutoDirectionalNavigation::default(),
            ChildOf(parent),
        ))
        .id()
}

/// A carousel of three pages with a key at the start of each, in a tab
/// group of order 10, and two keys to its right in groups of their own:
/// `before`, in the tab order before it (5), and `after`, after it (20).
struct Keyed {
    carousel: Entity,
    pages: [Entity; 3],
    keys: [Entity; 3],
    before: Entity,
    after: Entity,
    after_group: Entity,
}

fn keyed(app: &mut App) -> Keyed {
    let world = app.world_mut();
    let row = Node {
        align_items: AlignItems::Start,
        ..default()
    };
    let root = world.spawn(row).id();
    let group = |world: &mut World, order| {
        world
            .spawn((Node::default(), TabGroup::new(order), ChildOf(root)))
            .id()
    };
    let carousel_group = group(world, 10);
    let before_group = group(world, 5);
    let after_group = group(world, 20);
    let before = key(world, before_group);
    let after = key(world, after_group);
    let carousel = world
        .spawn((
            Carousel::default(),
            Pager { page: 0, pages: 3 },
            PageSwipe::default(),
            Node {
                width: px(300),
                ..default()
            },
            ChildOf(carousel_group),
        ))
        .id();
    let pages = [0, 1, 2].map(|index| world.spawn((CarouselPage(index), ChildOf(carousel))).id());
    let keys = pages.map(|page| key(world, page));
    app.update();
    app.update();
    Keyed {
        carousel,
        pages,
        keys,
        before,
        after,
        after_group,
    }
}

/// Presses and lets go of `key`, a frame each, sent to what has focus.
fn tap(app: &mut App, key_code: KeyCode, logical_key: Key) {
    let window = ui_testkit::one::<Window>(app);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: logical_key.clone(),
            state,
            text: None,
            repeat: false,
            window,
        });
        app.update();
    }
}

fn focus(app: &mut App, entity: Entity) {
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(entity, FocusCause::Navigated);
}

fn focused(app: &App) -> Option<Entity> {
    app.world().resource::<InputFocus>().get()
}

/// Where Tab goes, `n` times over, from `from`: what has focus after
/// each.
fn tab_cycle<const N: usize>(app: &mut App, from: Entity) -> [Option<Entity>; N] {
    focus(app, from);
    [(); N].map(|_| {
        tap(app, KeyCode::Tab, Key::Tab);
        focused(app)
    })
}

fn shows(app: &App, entity: Entity) -> bool {
    app.world()
        .get::<InheritedVisibility>(entity)
        .unwrap()
        .get()
}

/// A page sliding out is out of the tab order, whatever tab group the
/// game gives it or puts in it: Tab passes its key by, there and round.
///
/// Wrong answer: a modal tab group put on the page, which Bevy tabs
/// through only from inside it (the carousel's way before). Ruled out
/// by: the game's own group, put on the page, and, apart, a group of the
/// game's inside the page, around its key: Bevy gathers every group that
/// isn't modal, wherever it is.
#[test]
fn a_page_sliding_out_is_out_of_the_tab_order_whatever_its_tab_groups() {
    for inside in [false, true] {
        let mut app = keys_app();
        let k = keyed(&mut app);
        toward_page_1(&mut app, k.carousel);
        let world = app.world_mut();
        if inside {
            let around = world
                .spawn((Node::default(), TabGroup::new(15), ChildOf(k.pages[0])))
                .id();
            world.entity_mut(k.keys[0]).insert(ChildOf(around));
        } else {
            world.entity_mut(k.pages[0]).insert(TabGroup::new(15));
        }
        app.update();
        let cycle = tab_cycle(&mut app, k.before);
        assert_eq!(
            cycle,
            [k.keys[1], k.after, k.before].map(Some),
            "inside: {inside}"
        );
        assert!(shows(&app, k.keys[0]), "still sliding out");
    }
}

/// A page committed has the tab group the game gave it while it was
/// off the carousel: its key comes in the group's place in the order.
///
/// Wrong answer: putting back what the page had as it stopped being
/// committed (no group), which leaves its key in the carousel's group,
/// before `after`. Ruled out by: the game's group, of order 25, putting
/// the key after `after`.
#[test]
fn a_page_committed_keeps_the_tab_group_the_game_gave_it() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    app.world_mut()
        .entity_mut(k.pages[1])
        .insert(TabGroup::new(25));
    app.update();
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 1;
    ui_testkit::frames(&mut app, 60);
    assert_eq!(
        tab_cycle(&mut app, k.after),
        [k.keys[1], k.before].map(Some)
    );
}

/// The arrows pass a page sliding out by: west of the key of the page
/// the carousel is going to, there is nothing, though the key of the
/// page going away shows there.
///
/// Wrong answer: taking the page out of the tab order alone, which
/// leaves its key on the arrows. Ruled out by: west of the second
/// page's key, with the first page sliding out to its left; east of it,
/// `before` is found, so the second page's key is on the arrows.
#[test]
fn a_page_sliding_out_is_off_the_arrows() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    toward_page_1(&mut app, k.carousel);
    assert!(shows(&app, k.keys[0]), "sliding out");
    assert!(rect(&app, k.keys[0]).max.x < rect(&app, k.keys[1]).min.x);
    assert_eq!(
        arrow(&mut app, k.keys[1], CompassOctant::West),
        Some(k.keys[1])
    );
    assert_eq!(
        arrow(&mut app, k.keys[1], CompassOctant::East),
        Some(k.before)
    );
}

/// A tab index the game writes on a key of a page out of the tab order
/// is held off it too, and is the key's once its page is committed.
///
/// Wrong answer: putting back the index the key had as its page stopped
/// being committed. Ruled out by: the 3 written after, found on the key.
#[test]
fn a_tab_index_written_on_a_page_out_of_the_tab_order_is_held_off_then_put_back() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    toward_page_1(&mut app, k.carousel);
    app.world_mut().entity_mut(k.keys[0]).insert(TabIndex(3));
    app.update();
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.keys[1], k.after, k.before].map(Some)
    );
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 0;
    ui_testkit::frames(&mut app, 60);
    assert_eq!(app.world().get::<TabIndex>(k.keys[0]), Some(&TabIndex(3)));
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.keys[0], k.after].map(Some)
    );
}

/// A fade around the carousel and the carousel each keep a key out of
/// the tab order while either holds it there: the fade taken away from
/// a page the carousel still holds out, and the page committed under a
/// fade, leave the key out; it is back once both have let go.
///
/// Wrong answers: a fade that, taken away, puts back the tab index the
/// carousel holds off, and a carousel that does the same as it commits
/// the page under the fade. Ruled out by: Tab after each, then after
/// both.
#[test]
fn a_fade_and_the_carousel_each_keep_a_key_out_of_the_tab_order() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    let fade = |app: &mut App, on: bool| {
        let mut carousel = app.world_mut().entity_mut(k.carousel);
        if on {
            carousel.insert(FadeOut::new(10.0, AfterFade::Stay));
        } else {
            carousel.remove::<FadeOut>();
        }
        app.update();
    };
    fade(&mut app, true);
    toward_page_1(&mut app, k.carousel);
    fade(&mut app, false);
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.keys[1], k.after, k.before].map(Some),
        "the fade gone, the page still sliding out"
    );
    fade(&mut app, true);
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 0;
    ui_testkit::frames(&mut app, 60);
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.after, k.before].map(Some),
        "committed under the fade"
    );
    fade(&mut app, false);
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.keys[0], k.after].map(Some)
    );
}

/// A key put on a page out of the tab order is out of it too, and one
/// moved off such a page is back in it.
///
/// Wrong answers: holding only what was on the page as it stopped being
/// committed, and holding what has left it. Ruled out by: a key spawned
/// on the page sliding out, passed by, and its first key, moved next to
/// `after`, then made a root, with its tab index.
#[test]
fn what_comes_on_a_page_out_of_the_tab_order_is_out_and_what_leaves_is_back() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    toward_page_1(&mut app, k.carousel);
    let world = app.world_mut();
    let newcomer = key(world, k.pages[0]);
    world.entity_mut(k.keys[0]).insert(ChildOf(k.after_group));
    app.update();
    assert!(shows(&app, newcomer), "on show");
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.keys[1], k.after, k.keys[0], k.before].map(Some)
    );
    assert!(
        app.world()
            .entity(k.keys[0])
            .contains::<AutoDirectionalNavigation>()
    );
    assert!(
        !app.world()
            .entity(newcomer)
            .contains::<AutoDirectionalNavigation>()
    );
    app.world_mut().entity_mut(newcomer).remove::<ChildOf>();
    app.update();
    assert_eq!(app.world().get::<TabIndex>(newcomer), Some(&TabIndex(0)));
    assert!(
        app.world()
            .entity(newcomer)
            .contains::<AutoDirectionalNavigation>()
    );
}

/// A page taken from its carousel, moved out of it or no longer marked
/// a page, is back in the tab order.
///
/// Wrong answer: letting go of a page only as its carousel commits it.
/// Ruled out by: the first page, sliding out, taken away, and Tab.
#[test]
fn a_page_taken_from_its_carousel_is_back_in_the_tab_order() {
    for moved in [false, true] {
        let mut app = keys_app();
        let k = keyed(&mut app);
        toward_page_1(&mut app, k.carousel);
        let mut page = app.world_mut().entity_mut(k.pages[0]);
        if moved {
            page.insert(ChildOf(k.after_group));
        } else {
            page.remove::<CarouselPage>();
        }
        app.update();
        let expected = if moved {
            [k.keys[1], k.after, k.keys[0], k.before]
        } else {
            [k.keys[0], k.keys[1], k.after, k.before]
        }
        .map(Some);
        assert_eq!(tab_cycle(&mut app, k.before), expected, "moved: {moved}");
    }
}

/// A carousel on a page of another that is out of the tab order is out
/// of it all, whichever page it commits, until the outer page is
/// committed: then only its committed page is in it.
///
/// Wrong answer: letting go of a page's keys as its own carousel
/// commits it, though the page it is on is still out. Ruled out by: the
/// inner carousel turned to its second page while the outer page slides
/// out, then the outer page committed.
#[test]
fn a_carousel_on_a_page_out_of_the_tab_order_is_out_of_it_all() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    let world = app.world_mut();
    let inner = world
        .spawn((
            Carousel::default(),
            Pager { page: 0, pages: 2 },
            Node {
                width: px(200),
                ..default()
            },
            ChildOf(k.pages[0]),
        ))
        .id();
    let inner_keys = [0, 1].map(|index| {
        let page = world.spawn((CarouselPage(index), ChildOf(inner))).id();
        key(world, page)
    });
    app.update();
    toward_page_1(&mut app, k.carousel);
    app.world_mut().get_mut::<Pager>(inner).unwrap().page = 1;
    ui_testkit::frames(&mut app, 2);
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.keys[1], k.after, k.before].map(Some)
    );
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 0;
    ui_testkit::frames(&mut app, 60);
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.keys[0], inner_keys[1], k.after].map(Some)
    );
}

/// A tab list on a page that isn't committed, its tab chosen meanwhile,
/// has that tab selected and in the tab order once its page is committed,
/// as Bevy's tabs have it: the chosen tab at index 0, the other at -1.
///
/// Wrong answer: putting the tabs' indices back and leaving Bevy's tab
/// list to work out its roving index and selection only when something
/// it watches changes, which putting them back is not. Ruled out by:
/// nothing else changing after the commit.
#[test]
fn a_tab_list_on_a_page_committed_late_selects_its_tab() {
    use bevy::ui::Selected;
    use bevy::ui_widgets::{SelectedTab, Tab, TabList};
    let mut app = keys_app();
    let k = keyed(&mut app);
    let world = app.world_mut();
    let list = world
        .spawn((Node::default(), TabList::default(), ChildOf(k.pages[1])))
        .id();
    let tabs = [0, 1].map(|_| world.spawn((Node::default(), Tab, ChildOf(list))).id());
    app.update();
    app.world_mut()
        .entity_mut(list)
        .insert(SelectedTab(Some(tabs[1])));
    app.update();
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 1;
    ui_testkit::frames(&mut app, 60);
    let world = app.world();
    assert_eq!(
        tabs.map(|tab| world.get::<TabIndex>(tab).copied()),
        [Some(TabIndex(-1)), Some(TabIndex(0))]
    );
    assert_eq!(
        tabs.map(|tab| world.entity(tab).contains::<Selected>()),
        [false, true]
    );
}

/// Where the arrows go from `from` toward `octant`: what has focus after.
fn arrow(app: &mut App, from: Entity, octant: CompassOctant) -> Option<Entity> {
    focus(app, from);
    app.update();
    app.world_mut()
        .run_system_once(move |mut arrows: AutoDirectionalNavigator| {
            let _ = arrows.navigate(octant);
        })
        .unwrap();
    focused(app)
}

/// The keys go with the focus: the page going away keeps them, and the
/// focus, until the pan is half way to the next page, and hands both
/// over then. Tab from its focused key goes on from there, the arrows
/// leave it, and the next page's key is off them until the hand-over;
/// then the focus is let go, that page having no focus target.
///
/// Wrong answer: taking the page going away off the keys as soon as the
/// next page is committed, the focus left on its key until half way: Tab
/// from there goes to the start of the order (`before`) and the arrows
/// find nothing. Ruled out by: Tab and East from the key, with the pan
/// still mostly on its page.
#[test]
fn the_keys_go_with_the_focus_at_half_way() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 1;
    app.update();
    focus(&mut app, k.keys[0]);
    tap(&mut app, KeyCode::Tab, Key::Tab);
    assert_eq!(focused(&app), Some(k.after), "Tab goes on from the key");
    assert_eq!(
        arrow(&mut app, k.keys[0], CompassOctant::East),
        Some(k.before),
        "the arrows leave it"
    );
    let pan = app.world().get::<Carousel>(k.carousel).unwrap().pan();
    assert!(pan < 0.5, "mostly on the first page: {pan}");
    assert_eq!(app.world().get::<TabIndex>(k.keys[1]), None);
    focus(&mut app, k.keys[0]);
    ui_testkit::frames(&mut app, 60);
    assert_eq!(focused(&app), None, "let go at the hand-over");
    assert_eq!(app.world().get::<TabIndex>(k.keys[0]), None);
    assert_eq!(app.world().get::<TabIndex>(k.keys[1]), Some(&TabIndex(0)));
}

/// Focus put on a node of a page that isn't committed is let go, however
/// it comes there: by `AutoFocus` as the node is spawned, or by the game.
///
/// Wrong answer: guarding only the carousel's own `CarouselFocus`. Ruled
/// out by: Bevy's `AutoFocus`, which takes the focus as it is added.
#[test]
fn focus_put_on_a_page_that_isnt_committed_is_let_go() {
    for auto in [true, false] {
        let mut app = keys_app();
        let k = keyed(&mut app);
        let world = app.world_mut();
        let node = key(world, k.pages[2]);
        if auto {
            world.entity_mut(node).insert(bevy::input_focus::AutoFocus);
        } else {
            focus(&mut app, node);
        }
        app.update();
        assert_eq!(focused(&app), None, "auto: {auto}");
    }
}

/// A carousel on a page of another: focus in it is let go as the outer
/// page hands the keys over, and the focus target on its committed page
/// takes the focus as the outer page it is on takes them.
///
/// Wrong answer: going by the nearest page alone, which is the inner
/// carousel's, committed: focus stays on a key that no longer shows, and
/// the target is never found. Ruled out by: the inner carousels resting
/// on their committed pages throughout.
#[test]
fn focus_in_a_carousel_on_a_page_goes_with_the_outer_page() {
    for targeted in [false, true] {
        let mut app = keys_app();
        let k = keyed(&mut app);
        let world = app.world_mut();
        let inner = |world: &mut World, page| {
            let inner = world
                .spawn((
                    Carousel::default(),
                    Pager { page: 0, pages: 2 },
                    Node {
                        width: px(200),
                        ..default()
                    },
                    ChildOf(page),
                ))
                .id();
            let page = world.spawn((CarouselPage(0), ChildOf(inner))).id();
            world.spawn((CarouselPage(1), ChildOf(inner)));
            key(world, page)
        };
        let leaving = inner(world, k.pages[0]);
        let target = inner(world, k.pages[1]);
        if targeted {
            world.entity_mut(target).insert(CarouselFocus);
        }
        app.update();
        focus(&mut app, leaving);
        app.update();
        app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 1;
        ui_testkit::frames(&mut app, 60);
        assert_eq!(focused(&app), targeted.then_some(target), "{targeted}");
    }
}

/// A popup of a node on a page sliding out is on the page, as it is
/// under a fade: what is in it is out of the tab order and off the
/// arrows, though it is a UI root of its own, in a tab group the game
/// gave it; and focus in it is let go.
///
/// Wrong answer: going by `ChildOf` alone, which stops at the popup.
/// Ruled out by: the popup's key, in its group of order 30, passed by.
#[test]
fn a_popup_of_a_page_sliding_out_is_off_the_keys() {
    use neon_ui::popup::PopupOf;
    let mut app = keys_app();
    let k = keyed(&mut app);
    let world = app.world_mut();
    let popup = world
        .spawn((Node::default(), TabGroup::new(30), PopupOf(k.keys[0])))
        .id();
    let option = key(world, popup);
    app.update();
    assert_eq!(
        tab_cycle(&mut app, k.after),
        [option, k.before, k.keys[0]].map(Some),
        "committed: its popup is in the tab order"
    );
    focus(&mut app, option);
    app.update();
    toward_page_1(&mut app, k.carousel);
    assert_eq!(focused(&app), None, "let go");
    let held = app.world().entity(option);
    assert!(!held.contains::<TabIndex>() && !held.contains::<AutoDirectionalNavigation>());
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.keys[1], k.after, k.before].map(Some)
    );
}

/// A popup goes on and off a page off the keys as it goes under and out
/// from under the page: given a parent elsewhere, it is under that
/// parent and on the keys; losing it, it is under its owner, off them;
/// no longer anyone's popup, it is on them again.
///
/// Wrong answers: going by where the popup was when the page went off
/// the keys, and missing the moves that change what it is under without
/// a `ChildOf` put on. Ruled out by: the popup's key after each move.
#[test]
fn a_popup_moved_onto_and_off_a_page_off_the_keys_follows_it() {
    use neon_ui::popup::PopupOf;
    let mut app = keys_app();
    let k = keyed(&mut app);
    toward_page_1(&mut app, k.carousel);
    let world = app.world_mut();
    let popup = world
        .spawn((Node::default(), PopupOf(k.keys[0]), ChildOf(k.after_group)))
        .id();
    let option = key(world, popup);
    let on_keys = |app: &mut App| {
        app.world_mut().flush();
        app.world().get::<TabIndex>(option) == Some(&TabIndex(0))
    };
    assert!(on_keys(&mut app), "under its parent, on the keys");
    app.world_mut().entity_mut(popup).remove::<ChildOf>();
    assert!(!on_keys(&mut app), "under its owner, off them");
    app.world_mut().entity_mut(popup).remove::<PopupOf>();
    assert!(on_keys(&mut app), "no one's, on them");
    app.world_mut().entity_mut(popup).insert(PopupOf(k.keys[0]));
    assert!(!on_keys(&mut app), "its owner's again, off them");
}

/// A page moved out of its carousel, or made a root, is back on the keys
/// at once, for a system later in the frame, not only once the carousel
/// next places its pages; and one moved into a carousel, not its page
/// with the keys, is off them at once.
///
/// Wrong answer: placing a page moved only when the pages are placed,
/// in `PostUpdate`. Ruled out by: the key's tab index, read straight
/// after each move.
#[test]
fn a_page_moved_out_of_its_carousel_is_on_the_keys_at_once() {
    for rootless in [false, true] {
        let mut app = keys_app();
        let k = keyed(&mut app);
        let world = app.world_mut();
        let mut page = world.entity_mut(k.pages[2]);
        if rootless {
            page.remove::<ChildOf>();
        } else {
            page.insert(ChildOf(k.after_group));
        }
        world.flush();
        assert_eq!(
            world.get::<TabIndex>(k.keys[2]),
            Some(&TabIndex(0)),
            "rootless: {rootless}"
        );
        world.entity_mut(k.pages[2]).insert(ChildOf(k.carousel));
        world.flush();
        assert_eq!(world.get::<TabIndex>(k.keys[2]), None, "moved back in");
    }
}

/// A key of a page committed again is back on the arrows: east of it is
/// `before`, to the carousel's right.
///
/// Wrong answer: a carousel that puts the tab index back and leaves the
/// key off the arrows, from which navigation finds nothing. Ruled out
/// by: the first page's key, slid out and back, reaching `before`.
#[test]
fn a_page_committed_again_is_back_on_the_arrows() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    toward_page_1(&mut app, k.carousel);
    assert!(
        !app.world()
            .entity(k.keys[0])
            .contains::<AutoDirectionalNavigation>(),
        "off the arrows while it slides out"
    );
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 0;
    ui_testkit::frames(&mut app, 60);
    assert!(
        app.world()
            .entity(k.keys[0])
            .contains::<AutoDirectionalNavigation>()
    );
    assert_eq!(
        arrow(&mut app, k.keys[0], CompassOctant::East),
        Some(k.before)
    );
}

/// A page with a tab index of its own is out of the tab order while it
/// slides out, the page itself as what is on it, and has it back once
/// committed.
///
/// Wrong answer: holding only what is under the page. Ruled out by: the
/// page, in the tab order before its key, passed by.
#[test]
fn a_page_with_a_tab_index_of_its_own_is_out_of_the_tab_order_while_it_slides() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    app.world_mut().entity_mut(k.pages[1]).insert(TabIndex(-1));
    app.world_mut().entity_mut(k.pages[0]).insert(TabIndex(0));
    app.update();
    assert_eq!(app.world().get::<TabIndex>(k.pages[1]), None, "parked");
    toward_page_1(&mut app, k.carousel);
    assert_eq!(app.world().get::<TabIndex>(k.pages[0]), None);
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.keys[1], k.after, k.before].map(Some)
    );
    ui_testkit::frames(&mut app, 60);
    assert_eq!(app.world().get::<TabIndex>(k.pages[1]), Some(&TabIndex(-1)));
}

/// A node of a carousel made one of its pages, other than the page with
/// the keys, is off them at once, as a page spawned there is.
///
/// Wrong answer: placing a page only as it is spawned or moved there.
/// Ruled out by: a child of the carousel, there already, marked a page.
#[test]
fn a_node_made_a_page_is_off_the_keys_at_once() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    let world = app.world_mut();
    let node = world.spawn((Node::default(), ChildOf(k.carousel))).id();
    let on_it = key(world, node);
    app.update();
    let world = app.world_mut();
    assert_eq!(world.get::<TabIndex>(on_it), Some(&TabIndex(0)));
    world.entity_mut(node).insert(CarouselPage(2));
    world.flush();
    assert_eq!(world.get::<TabIndex>(on_it), None);
}

/// The focus goes to a target on the page taking the keys, and to no
/// other: a carousel without one on its next page leaves alone a target
/// on another carousel's page with the keys.
///
/// Wrong answer: taking any target on pages with the keys. Ruled out
/// by: a second carousel's target, on its committed page, never focused.
#[test]
fn the_focus_goes_only_to_a_target_on_the_page_taking_the_keys() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    let world = app.world_mut();
    let other = world
        .spawn((
            Carousel::default(),
            Pager { page: 0, pages: 1 },
            Node {
                width: px(100),
                ..default()
            },
            ChildOf(k.after_group),
        ))
        .id();
    let page = world.spawn((CarouselPage(0), ChildOf(other))).id();
    let elsewhere = key(world, page);
    app.update();
    app.world_mut().entity_mut(elsewhere).insert(CarouselFocus);
    app.update();
    focus(&mut app, k.keys[0]);
    app.update();
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 1;
    ui_testkit::frames(&mut app, 60);
    assert_eq!(focused(&app), None);
}

/// The nodes a screen reader meets, as Bevy last built the accessibility
/// tree in `PostUpdate`: each with an `AccessibilityNode` that is not
/// hidden, nor any node above it there, and the focused one whatever it
/// is. Bevy hangs a node under its parent when that has a node, and under
/// the window if not, and gives AccessKit `InputFocus` as the tree's
/// focus; AccessKit leaves out a hidden node with all under it, but
/// keeps the focused node, hidden or not (accesskit_consumer,
/// `filters.rs`, `common_filter_base`).
#[derive(Resource, Default)]
struct ReadOut(Vec<Entity>);

/// A [`keys_app`] that notes what screen readers meet each frame.
fn read_app() -> App {
    use bevy::a11y::{AccessibilityNode, AccessibilitySystems};
    let mut app = keys_app();
    app.init_resource::<ReadOut>().add_systems(
        PostUpdate,
        (|nodes: Query<(Entity, &AccessibilityNode, Option<&ChildOf>)>,
          all: Query<(&AccessibilityNode, Option<&ChildOf>)>,
          focus: Res<InputFocus>,
          mut read: ResMut<ReadOut>| {
            read.0 = nodes
                .iter()
                .filter(|&(entity, node, parent)| {
                    if focus.get() == Some(entity) {
                        return true;
                    }
                    let mut hidden = node.is_hidden();
                    let mut up = parent.map(ChildOf::parent);
                    while let Some(Ok((node, parent))) = up.map(|e| all.get(e)) {
                        hidden |= node.is_hidden();
                        up = parent.map(ChildOf::parent);
                    }
                    !hidden
                })
                .map(|(entity, ..)| entity)
                .collect();
        })
        .after(AccessibilitySystems::Update),
    );
    app
}

/// A [`keyed`] carousel whose keys, and `before` and `after`, are buttons
/// to screen readers, each with the accessibility node Bevy gives one.
fn read_keyed(app: &mut App) -> Keyed {
    let k = keyed(app);
    for key in k.keys.into_iter().chain([k.before, k.after]) {
        app.world_mut()
            .entity_mut(key)
            .insert(bevy::ui_widgets::Button);
    }
    app.update();
    k
}

/// Which of `entities` screen readers met as the last frame's tree was
/// built.
fn read<const N: usize>(app: &App, entities: [Entity; N]) -> [bool; N] {
    let read = &app.world().resource::<ReadOut>().0;
    entities.map(|entity| read.contains(&entity))
}

/// Sets `carousel` on its way to page 1, short of half way: page 1
/// slides in, on show, and page 0 still has the keys.
fn short_of_page_1(app: &mut App, carousel: Entity) {
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 1;
    app.update();
    app.update();
    let pan = app.world().get::<Carousel>(carousel).unwrap().pan();
    assert!(pan > 0.0 && pan < 0.5, "on its way, short of half: {pan}");
}

/// Screen readers meet only the page with the keys, as Tab and the
/// arrows do: at rest, the page on show; while the carousel slides to the
/// next page, the page it is leaving until the pan is half way, and the
/// one it goes to from then on, though both show throughout. A popup of a
/// node on a page they don't meet is not met either; what is beside the
/// carousel is met throughout.
///
/// Wrong answers: hiding only the pages off the carousel, which leaves
/// the page sliding in, and then the one sliding out, read, both on show
/// (ruled out by `keys[1]` short of half way and `keys[0]` past it); going
/// by the committed page, which hands the reader the page sliding in at
/// once (ruled out by `keys[0]` read, `keys[1]` not, short of half way);
/// hiding the page and not each node on it, which Bevy hangs under the
/// window, the page having no node of its own (ruled out by every key);
/// and going by `ChildOf` alone, which stops at the popup, a root of its
/// own (ruled out by the popup's option).
#[test]
fn screen_readers_meet_only_the_page_with_the_keys() {
    use neon_ui::popup::PopupOf;
    let mut app = read_app();
    let k = read_keyed(&mut app);
    let popup = app
        .world_mut()
        .spawn((Node::default(), PopupOf(k.keys[0])))
        .id();
    let option = key(app.world_mut(), popup);
    app.world_mut()
        .entity_mut(option)
        .insert(bevy::ui_widgets::Button);
    app.update();
    let all = |k: &Keyed| [k.keys[0], k.keys[1], k.keys[2], option, k.before, k.after];
    assert_eq!(
        read(&app, all(&k)),
        [true, false, false, true, true, true],
        "at rest on page 0"
    );
    short_of_page_1(&mut app, k.carousel);
    assert!(shows(&app, k.keys[1]), "page 1 slides in");
    assert_eq!(
        read(&app, all(&k)),
        [true, false, false, true, true, true],
        "short of half way"
    );
    toward_page_1(&mut app, k.carousel);
    assert!(shows(&app, k.keys[0]), "page 0 slides out");
    assert_eq!(
        read(&app, all(&k)),
        [false, true, false, false, true, true],
        "past half way"
    );
}

/// Which key screen readers met as the last frame's tree was built, of
/// `k`'s three, checking on the way that it is the one key on the keys
/// (in the tab order), and on show: the keys and the reader go together,
/// with a page on show.
fn the_one_read(app: &App, k: &Keyed) -> usize {
    let read = read(app, k.keys);
    let keyed = k.keys.map(|key| app.world().get::<TabIndex>(key).is_some());
    assert_eq!(read, keyed, "read as keyed");
    assert_eq!(read.iter().filter(|&&r| r).count(), 1, "one read: {read:?}");
    let index = read.iter().position(|&r| r).unwrap();
    assert!(shows(app, k.keys[index]), "page {index} read, on show");
    index
}

/// Frame by frame as the carousel slides to page 1, and back before it
/// gets there, screen readers meet exactly one page, the one with the
/// keys, on show, and it changes only once each way.
///
/// Wrong answer: the reader moved a frame apart from the keys, or one
/// page parked a frame late, which three moments alone pass. Ruled out
/// by: every frame, read as keyed, and one page read.
#[test]
fn every_frame_screen_readers_meet_one_page_on_show() {
    let mut app = read_app();
    let k = read_keyed(&mut app);
    let mut seen = vec![the_one_read(&app, &k)];
    let pan = |app: &App| app.world().get::<Carousel>(k.carousel).unwrap().pan();
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 1;
    while pan(&app) < 0.8 {
        app.update();
        seen.push(the_one_read(&app, &k));
    }
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 0;
    for _ in 0..60 {
        app.update();
        seen.push(the_one_read(&app, &k));
    }
    seen.dedup();
    assert_eq!(seen, [0, 1, 0]);
}

/// A jump of two pages hands the keys, and screen readers, on to each
/// page as it is the nearest the pan, from the page it leaves to the one
/// it goes to: never a page off the carousel while one between is on
/// show. The focus is let go as the page it is on hands the keys on, and
/// the focus target of the page passed on the way is passed by: the one
/// of the page gone to takes the focus.
///
/// Wrong answer: the keys kept by the page left until the pan is half
/// way to the page gone to, which reads, and keeps the focus on, a page
/// off the carousel, while the page between shows (ruled out by every
/// frame: the page read on show). Another: handing the focus to each
/// page passed on the way (ruled out by `keys[1]`'s target never
/// focused).
#[test]
fn a_jump_past_a_page_reads_the_page_on_show() {
    let mut app = read_app();
    let k = read_keyed(&mut app);
    for target in [k.keys[1], k.keys[2]] {
        app.world_mut().entity_mut(target).insert(CarouselFocus);
    }
    focus(&mut app, k.keys[0]);
    app.update();
    let mut seen = vec![the_one_read(&app, &k)];
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 2;
    for _ in 0..60 {
        app.update();
        seen.push(the_one_read(&app, &k));
        let focused = focused(&app);
        assert_ne!(focused, Some(k.keys[1]), "the target passed on the way");
        assert!(focused.is_none_or(|f| shows(&app, f)), "focus on show");
    }
    seen.dedup();
    assert_eq!(seen, [0, 1, 2]);
    assert_eq!(focused(&app), Some(k.keys[2]));
}

/// The carousel puts back, as a page takes the keys, what each node on
/// it would be to screen readers without the carousel: a node the game
/// hid stays hidden, as does a decoration, and one the game marks hidden
/// from them while its page is off the keys; one the game showed, or
/// gave a new node, while the carousel hid it, is hidden meanwhile and
/// met after. The mark taken off, its node is met.
///
/// Wrong answers: a carousel that shows every node on a page as it takes
/// the keys (ruled out by the key the game hid, the decoration, and the
/// key marked); and one that hides a page only as it stops having the
/// keys (ruled out by the key the game showed, and the one given a new
/// node, while their page was off the keys, not met in that frame).
#[test]
fn a_page_given_the_keys_is_to_screen_readers_as_the_game_has_it() {
    use bevy::a11y::AccessibilityNode;
    use headless_ui::a11y::HiddenFromScreenReaders;
    let mut app = read_app();
    let k = read_keyed(&mut app);
    let ornament = app
        .world_mut()
        .spawn((
            Node::default(),
            ImageNode::default(),
            HiddenFromScreenReaders,
            ChildOf(k.pages[1]),
        ))
        .id();
    app.world_mut()
        .get_mut::<AccessibilityNode>(k.keys[0])
        .unwrap()
        .set_hidden();
    let renewed = key(app.world_mut(), k.pages[1]);
    let muted = key(app.world_mut(), k.pages[1]);
    app.world_mut()
        .entity_mut(muted)
        .insert(bevy::ui_widgets::Button);
    app.update();
    // Off the keys, the game shows one key, gives another a new node, and
    // marks a third hidden.
    app.world_mut()
        .get_mut::<AccessibilityNode>(k.keys[1])
        .unwrap()
        .clear_hidden();
    app.world_mut()
        .entity_mut(renewed)
        .insert(bevy::ui_widgets::Button);
    app.world_mut()
        .entity_mut(muted)
        .insert(HiddenFromScreenReaders);
    app.update();
    let these = [k.keys[0], k.keys[1], renewed, ornament, muted];
    assert_eq!(read(&app, these), [false; 5], "on page 0");
    toward_page_1(&mut app, k.carousel);
    assert_eq!(
        read(&app, these),
        [false, true, true, false, false],
        "page 1 given the keys"
    );
    app.world_mut()
        .entity_mut(muted)
        .remove::<HiddenFromScreenReaders>();
    app.update();
    assert_eq!(read(&app, [muted]), [true], "the mark taken off");
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 0;
    ui_testkit::frames(&mut app, 60);
    assert_eq!(
        read(&app, [k.keys[0], k.keys[1]]),
        [false, false],
        "page 0 given the keys back: the key the game hid, still hidden"
    );
}

/// A fade around the carousel and the carousel each keep a node from
/// screen readers while either holds it: the fade taken away from a page
/// the carousel still keeps from them, and a page given the keys under a
/// fade, leave its key unmet; it is met once both have let go.
///
/// Wrong answers: a fade that, taken away, shows a node the carousel
/// still hides, and a carousel that shows one as its page takes the keys
/// under a fade. Ruled out by: what is met after each, then after both.
#[test]
fn a_fade_and_the_carousel_each_keep_a_node_from_screen_readers() {
    let mut app = read_app();
    let k = read_keyed(&mut app);
    let fade = |app: &mut App, on: bool| {
        let mut carousel = app.world_mut().entity_mut(k.carousel);
        if on {
            carousel.insert(FadeOut::new(10.0, AfterFade::Stay));
        } else {
            carousel.remove::<FadeOut>();
        }
        app.update();
        app.update();
    };
    fade(&mut app, true);
    toward_page_1(&mut app, k.carousel);
    fade(&mut app, false);
    assert_eq!(
        read(&app, [k.keys[0], k.keys[1], k.after]),
        [false, true, true],
        "the fade gone, page 0 sliding out"
    );
    fade(&mut app, true);
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 0;
    ui_testkit::frames(&mut app, 60);
    assert_eq!(
        read(&app, [k.keys[0], k.keys[1], k.after]),
        [false, false, true],
        "page 0 given the keys under the fade"
    );
    fade(&mut app, false);
    assert_eq!(
        read(&app, [k.keys[0], k.keys[1], k.after]),
        [true, false, true]
    );
}

/// A key a game despawns from its observer of the key's tab index taken
/// off, as its page goes out of the tab order, is left gone, and the
/// carousel goes on: the key beside it on that page is out of the tab
/// order, and back once the page is committed.
///
/// Wrong answer: a carousel whose hold goes on with the key gone, which
/// panics the app, or stops its walk of the page there. Ruled out by:
/// the frames run, and Tab past the page's other key, then to it.
#[test]
fn a_key_despawned_as_its_page_goes_out_of_the_tab_order_leaves_the_rest_held() {
    let mut app = keys_app();
    let k = keyed(&mut app);
    let gone = key(app.world_mut(), k.pages[0]);
    app.world_mut().add_observer(
        move |remove: On<Remove<TabIndex>>, mut commands: Commands| {
            if remove.entity == gone {
                commands.entity(gone).try_despawn();
            }
        },
    );
    app.update();
    toward_page_1(&mut app, k.carousel);
    assert!(app.world().get_entity(gone).is_err(), "despawned");
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.keys[1], k.after, k.before].map(Some)
    );
    app.world_mut().get_mut::<Pager>(k.carousel).unwrap().page = 0;
    ui_testkit::frames(&mut app, 60);
    assert_eq!(
        tab_cycle(&mut app, k.before),
        [k.keys[0], k.after].map(Some)
    );
}

/// A key the game moves off its page, out of the carousel, from its
/// observer of the key's tab index taken off as its page goes out of the
/// tab order, is back on the keys: in the tab order and on the arrows,
/// as it was; the key beside it on that page is off them.
///
/// Wrong answers: a record of the keys that counts the page's hold before
/// the hold is on the key, so that the key, moved off the page, is no key
/// the carousel holds, nothing looks at it, and the hold put on after
/// holds it off the keys for good (ruled out by its tab index back); and a
/// hold put on first and counted after, whose let go leaves the keys held
/// off by a record with no holder (the same).
#[test]
fn a_key_moved_off_its_page_as_it_goes_out_of_the_tab_order_has_the_keys_back() {
    #[derive(Resource)]
    struct Once;
    let mut app = keys_app();
    let k = keyed(&mut app);
    let moved = key(app.world_mut(), k.pages[0]);
    let beside = key(app.world_mut(), k.pages[0]);
    let to = k.after_group;
    app.world_mut().add_observer(
        move |remove: On<Remove<TabIndex>>, once: Option<Res<Once>>, mut commands: Commands| {
            if remove.entity == moved && once.is_some() {
                commands.remove_resource::<Once>();
                commands.entity(moved).insert(ChildOf(to));
            }
        },
    );
    app.update();
    app.world_mut().insert_resource(Once);
    toward_page_1(&mut app, k.carousel);
    app.update();
    let keys = |app: &App, node: Entity| {
        let node = app.world().entity(node);
        (
            node.get::<TabIndex>().copied(),
            node.contains::<AutoDirectionalNavigation>(),
        )
    };
    assert_eq!(
        app.world().get::<ChildOf>(moved).map(ChildOf::parent),
        Some(to)
    );
    assert_eq!(keys(&app, moved), (Some(TabIndex(0)), true), "moved off");
    assert_eq!(keys(&app, beside), (None, false), "beside: off the keys");
}
