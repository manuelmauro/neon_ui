//! Traces of a [`PageSwipe`] turning a plain [`Pager`] (no carousel), and
//! of the edge glow a swipe past the last page lights, on a pager and on a
//! carousel, on a fixed 60 fps clock, as `insta` snapshots.

mod support;

use bevy::prelude::*;
use neon_ui::{
    headless::{Carousel, CarouselPage, PageSwipe, Pager},
    overscroll::{Edge, Overscroll},
    scroll::DRAG_SLOP,
};
use support::{Align::*, Column, Row, fixed};

/// Frames a glow or a spring may take to settle before the trace gives up.
const SETTLE_LIMIT: usize = 120;

/// A swipe area on `page` of `pages`; a carousel 400 dp wide if asked.
fn area(app: &mut App, page: usize, pages: usize, carousel: bool) -> Entity {
    let world = app.world_mut();
    let area = world
        .spawn((Node::default(), Pager { page, pages }, PageSwipe::default()))
        .id();
    if carousel {
        world.entity_mut(area).insert(Carousel::default());
        for index in 0..pages {
            world.spawn((CarouselPage(index), ChildOf(area)));
        }
    }
    let mut node = world.get_mut::<ComputedNode>(area).unwrap();
    node.size = Vec2::new(400.0, 300.0);
    node.inverse_scale_factor = 1.0;
    app.update();
    area
}

/// A step of a gesture, one or more frames.
#[derive(Clone, Copy)]
enum Step {
    /// The finger moves `dx` dp in `frames` equal moves, one a frame.
    Slide { dx: f32, frames: usize },
    /// The finger holds still for `frames`.
    Wait { frames: usize },
    /// The finger lifts.
    Lift,
    /// Nothing touches until the glow is out (and a carousel at rest).
    Settle,
}

use Step::*;

/// The swipe takes the drag: a move of the slop, `dx`'s way.
fn take(dx: f32) -> Step {
    Slide {
        dx: DRAG_SLOP * dx.signum(),
        frames: 1,
    }
}

const COLUMNS: [Column; 8] = [
    Column("frame", 5, Right),
    Column("input", 10, Left),
    Column("finger dp", 9, Right),
    Column("swipe dp/s", 10, Right),
    Column("way", 5, Left),
    Column("page", 4, Right),
    Column("pan", 6, Right),
    Column("edge", 0, Left),
];

fn trace(app: &mut App, area: Entity, steps: &[Step], every: usize) -> String {
    let mut rows = Vec::new();
    let mut frame = 0;
    let mut record = |app: &mut App, input: String, rows: &mut Vec<Row>| {
        frame += 1;
        app.update();
        let world = app.world();
        let swipe = world.get::<PageSwipe>(area).unwrap();
        let over = world.get::<Overscroll>(area).unwrap();
        let page = world.get::<Pager>(area).unwrap().page;
        let way = match swipe.sideways() {
            Some(true) => "side",
            Some(false) => "other",
            None => "-",
        };
        let pan = world
            .get::<Carousel>(area)
            .map_or("-".to_owned(), |c| fixed(c.pan(), 3));
        let mut edge = "-".to_owned();
        for (name, side) in [("L", Edge::Left), ("R", Edge::Right)] {
            let (pull, glow) = (over.pulled(side), over.glow(side));
            if pull > 0.0 || glow > 0.0 {
                edge = format!("{name} pull {} glow {}", fixed(pull, 1), fixed(glow, 2));
            }
        }
        let key = format!(
            "{way} {page} {} {}",
            &edge[..1],
            swipe.velocity() == Vec2::ZERO
        );
        rows.push(Row {
            frame,
            cells: vec![
                frame.to_string(),
                input.clone(),
                fixed(swipe.travelled().x, 1),
                fixed(swipe.velocity().x, 0),
                way.to_owned(),
                page.to_string(),
                pan,
                edge,
            ],
            key,
            input,
        });
    };
    for &step in steps {
        match step {
            Slide { dx, frames } => {
                let each = dx / frames as f32;
                for _ in 0..frames {
                    ui_testkit::drag(app, area, Vec2::new(each, 0.0));
                    record(app, format!("move {}", fixed(each, 1)), &mut rows);
                }
            }
            Wait { frames } => {
                for _ in 0..frames {
                    record(app, String::new(), &mut rows);
                }
            }
            Lift => {
                ui_testkit::end_drag(app, area);
                record(app, "lift".to_owned(), &mut rows);
            }
            Settle => {
                for _ in 0..SETTLE_LIMIT {
                    let world = app.world();
                    let over = world.get::<Overscroll>(area).unwrap();
                    let lit = over.glow(Edge::Left) > 0.0 || over.glow(Edge::Right) > 0.0;
                    let moving = world.get::<Carousel>(area).is_some_and(|c| !c.settled());
                    if !lit && !moving {
                        break;
                    }
                    record(app, String::new(), &mut rows);
                }
                record(app, String::new(), &mut rows);
            }
        }
    }
    support::table(&COLUMNS, &rows, every)
}

/// A slow swipe (360 dp/s) of 60 dp, held still, let go: past the swipe
/// distance, it turns the page as it lifts.
#[test]
fn a_held_swipe_turns_the_page_by_distance() {
    let mut app = support::kit_app();
    let area = area(&mut app, 0, 3, false);
    let steps = [
        take(-1.0),
        Slide {
            dx: -52.0,
            frames: 9,
        },
        Wait { frames: 8 },
        Lift,
        Wait { frames: 1 },
    ];
    insta::assert_snapshot!(trace(&mut app, area, &steps, 4));
}

/// A flick of 30 dp at 600 dp/s turns the page, short of the swipe
/// distance; flicked back after going the other way, it turns nothing.
#[test]
fn a_flick_turns_the_page_and_a_flick_back_turns_none() {
    let mut app = support::kit_app();
    let area = area(&mut app, 1, 4, false);
    let steps = [
        take(-1.0),
        Slide {
            dx: -22.0,
            frames: 2,
        },
        Lift,
        take(-1.0),
        Slide {
            dx: -72.0,
            frames: 12,
        },
        Slide {
            dx: 40.0,
            frames: 4,
        },
        Lift,
        Wait { frames: 1 },
    ];
    insta::assert_snapshot!(trace(&mut app, area, &steps, 4));
}

/// The same 108 dp drag past the last page, on a plain pager and on a
/// carousel: how far each says the finger pulled (the same: since the
/// swipe took the drag), and how lit the edge is, as it pulls and as the
/// glow fades after.
#[test]
fn a_pull_past_the_last_page_on_a_pager_and_a_carousel() {
    let steps = [
        take(-1.0),
        Slide {
            dx: -100.0,
            frames: 10,
        },
        Lift,
        Settle,
    ];
    let mut both = String::new();
    let mut edges = Vec::new();
    for carousel in [false, true] {
        let mut app = support::kit_app();
        let area = area(&mut app, 2, 3, carousel);
        let trace = trace(&mut app, area, &steps, 4);
        // The edge column, frame by frame, while the finger pulls.
        let pulls: Vec<String> = trace
            .lines()
            .filter(|line| line.contains("move"))
            .map(|line| line.rsplit(" | ").next().unwrap().to_owned())
            .collect();
        edges.push(pulls);
        both.push_str(if carousel {
            "\ncarousel:\n"
        } else {
            "pager:\n"
        });
        both.push_str(&trace);
    }
    assert_eq!(edges[0], edges[1], "a pager and a carousel light alike");
    insta::assert_snapshot!(both);
}
