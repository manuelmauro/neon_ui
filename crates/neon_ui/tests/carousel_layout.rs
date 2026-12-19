//! The carousel under Bevy's real UI layout, in a window: where its pages
//! end up, and how tall it is, are what layout makes of them.

mod support;

use std::fmt::Write;

use bevy::{input_focus::tab_navigation::TabGroup, picking::Pickable, prelude::*};
use neon_ui::{
    NeonUiPlugin,
    headless::{Carousel, CarouselFocus, CarouselPage, CarouselShield, PageSwipe, Pager},
};
use support::Line;
use ui_testkit::rect;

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
        if e.get::<Visibility>() == Some(&Visibility::Hidden) {
            notes.push("hidden".to_owned());
        }
        if e.contains::<CarouselShield>() {
            notes.push(
                match e.get::<Pickable>() {
                    Some(&Pickable::IGNORE) => "lets taps through",
                    _ => "takes taps",
                }
                .to_owned(),
            );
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
