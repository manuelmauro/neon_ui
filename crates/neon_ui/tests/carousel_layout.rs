//! The carousel under Bevy's real UI layout, in a window: where its pages
//! end up, and how tall it is, are what layout makes of them.

mod support;

use std::fmt::Write;

use bevy::{
    input::touch::TouchPhase,
    input_focus::tab_navigation::TabGroup,
    picking::{Pickable, events::PointerPress},
    prelude::*,
    ui::picking_backend::{UiPickingCamera, UiPickingSettings},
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
/// taps, in the tab order). No entity ids, so it reads the same each run.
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
        let hidden = e.get::<Visibility>() == Some(&Visibility::Hidden);
        if e.contains::<CarouselShield>() {
            // A shield is hidden to let taps through.
            notes.push(
                if hidden {
                    "lets taps through"
                } else {
                    "takes taps"
                }
                .to_owned(),
            );
        } else if hidden {
            notes.push("hidden".to_owned());
        }
        if e.contains::<CarouselPage>() && e.get::<TabGroup>().is_some_and(|tabs| tabs.modal) {
            notes.push("out of the tab order".to_owned());
        }
        if e.contains::<CarouselFocus>() {
            notes.push("focus target".to_owned());
        }
        if app
            .world()
            .resource::<bevy::input_focus::InputFocus>()
            .get()
            == Some(e.id())
        {
            notes.push("focused".to_owned());
        }
        Some(Line { what, notes })
    })
}

/// The carousel's tree at rest on its first page, and on its way to the
/// second: where each page lies, which shows, and which takes input.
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
    app.init_resource::<Pressed>();
    if !app.world().contains_resource::<PressedWatched>() {
        app.insert_resource(PressedWatched).add_observer(
            |press: On<PointerPress>, mut pressed: ResMut<Pressed>| pressed.0.push(press.entity),
        );
    }
    app.world_mut().resource_mut::<Pressed>().0.clear();
    touch(app, TouchPhase::Started, at);
    app.update();
    touch(app, TouchPhase::Ended, at);
    app.update();
    std::mem::take(&mut app.world_mut().resource_mut::<Pressed>().0)
}

/// That [`Pressed`] is filled.
#[derive(Resource)]
struct PressedWatched;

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

/// Sets `carousel` on its way to page 1, the first page still showing.
fn toward_page_1(app: &mut App, carousel: Entity) {
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 1;
    for _ in 0..6 {
        app.update();
    }
    let pan = app.world().get::<Carousel>(carousel).unwrap().pan();
    assert!(pan > 0.2 && pan < 0.8, "on its way: {pan}");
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
fn a_press_beside_the_page_reaches_nothing_while_the_carousel_fades() {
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
