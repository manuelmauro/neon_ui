//! Motion traces of the carousel: scripted gestures through a headless app
//! at a fixed 60 fps, each frame's state written as a row of a table and
//! kept as an `insta` snapshot. A change to how the pan moves shows up as
//! a diff of the rows it changed.
//!
//! Review a changed trace with `just snapshots` (needs `cargo-insta`).

mod support;

use bevy::{
    input_focus::{FocusCause, InputFocus},
    picking::Pickable,
    prelude::*,
};
use neon_ui::{
    headless::{
        Carousel, CarouselFocus, CarouselPage, CarouselShield, HeadlessPlugin, PageSwipe, Pager,
        ReducedMotion,
    },
    overscroll::{Edge, Overscroll},
    scroll::DRAG_SLOP,
};
use support::{Align::*, Column, Row, fixed};
use ui_testkit::DT;

/// The carousel's width, in dp.
const WIDTH: f32 = 400.0;

/// Frames a spring may take to settle before the trace gives up.
const SETTLE_LIMIT: usize = 120;

fn app() -> App {
    let mut app = ui_testkit::headless_app();
    app.add_plugins(HeadlessPlugin);
    app
}

/// A carousel on `page` of `pages`, `WIDTH` dp wide, swiped on itself.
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
        world.spawn((CarouselPage(index), ChildOf(carousel)));
    }
    let mut node = world.get_mut::<ComputedNode>(carousel).unwrap();
    node.size = Vec2::new(WIDTH, 300.0);
    node.inverse_scale_factor = 1.0;
    app.update();
    carousel
}

/// A step of a gesture, one or more frames.
#[derive(Clone, Copy)]
enum Step {
    /// The touch moves `dx` dp in `frames` equal moves, one a frame.
    Slide { dx: f32, frames: usize },
    /// The touch holds still, or nothing touches, for `frames`.
    Wait { frames: usize },
    /// The touch lifts.
    Lift,
    /// Nothing touches until the carousel settles.
    Settle,
}

use Step::*;

/// The touch takes the swipe: a move past the slop, `dx`'s way.
fn take(dx: f32) -> Step {
    Slide {
        dx: DRAG_SLOP * dx.signum(),
        frames: 1,
    }
}

const COLUMNS: [Column; 9] = [
    Column("frame", 5, Right),
    Column("input", 10, Left),
    Column("finger dp", 9, Right),
    Column("swipe dp/s", 10, Right),
    Column("pan", 6, Right),
    Column("pan pg/s", 8, Right),
    Column("page", 4, Right),
    Column("phase", 6, Left),
    Column("edge", 0, Left),
];

/// Runs `steps` on `carousel` and writes a row each `every` frames, and
/// on every frame with input or a change of phase, page or edge.
fn trace(app: &mut App, carousel: Entity, steps: &[Step], every: usize) -> String {
    let mut rows = Vec::new();
    let mut frame = 0;
    let mut record = |app: &mut App, input: String, rows: &mut Vec<Row>| {
        frame += 1;
        let before = app.world().get::<Carousel>(carousel).unwrap().pan();
        app.update();
        let world = app.world();
        let c = world.get::<Carousel>(carousel).unwrap();
        let swipe = world.get::<PageSwipe>(carousel).unwrap();
        let over = world.get::<Overscroll>(carousel).unwrap();
        let (left, right) = (over.pulled(Edge::Left), over.pulled(Edge::Right));
        let page = world.get::<Pager>(carousel).unwrap().page;
        let phase = if c.dragging() {
            "drag"
        } else if c.settled() {
            "rest"
        } else {
            "spring"
        };
        let edge = if left > 0.0 {
            format!("L{}", fixed(left, 1))
        } else if right > 0.0 {
            format!("R{}", fixed(right, 1))
        } else {
            "-".to_owned()
        };
        // A change of phase, of page, of which edge is lit, or of whether
        // the swipe has a speed is always written.
        let key = format!(
            "{phase} {page} {} {}",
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
                fixed(c.pan(), 3),
                fixed((c.pan() - before) / DT, 2),
                page.to_string(),
                phase.to_owned(),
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
                    ui_testkit::drag(app, carousel, Vec2::new(each, 0.0));
                    record(app, format!("move {}", fixed(each, 1)), &mut rows);
                }
            }
            Wait { frames } => {
                for _ in 0..frames {
                    record(app, String::new(), &mut rows);
                }
            }
            Lift => {
                ui_testkit::end_drag(app, carousel);
                record(app, "lift".to_owned(), &mut rows);
            }
            Settle => {
                for _ in 0..SETTLE_LIMIT {
                    let settled = app.world().get::<Carousel>(carousel).unwrap().settled();
                    if settled {
                        break;
                    }
                    record(app, String::new(), &mut rows);
                }
                // One frame at rest, to show it stays there.
                record(app, String::new(), &mut rows);
            }
        }
    }
    support::table(&COLUMNS, &rows, every)
}

/// A slow drag (360 dp/s, under a flick) past half a page, held, and let
/// go: it commits to the next page and springs on to it.
#[test]
fn slow_drag_past_half_settles_on_the_next_page() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let steps = [
        take(-1.0),
        Slide {
            dx: -240.0,
            frames: 40,
        },
        Wait { frames: 10 },
        Lift,
        Settle,
    ];
    insta::assert_snapshot!(trace(&mut app, carousel, &steps, 5));
}

/// A short flick (40 dp at 600 dp/s) let go of moving: it turns the
/// page, the spring carrying on the finger's speed.
#[test]
fn short_flick_turns_the_page() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let steps = [
        take(-1.0),
        Slide {
            dx: -40.0,
            frames: 4,
        },
        Lift,
        Settle,
    ];
    insta::assert_snapshot!(trace(&mut app, carousel, &steps, 3));
}

/// A drag a quarter page (well past the 48 dp swipe distance, short of
/// half), held still, and let go: it springs back.
#[test]
fn short_drag_springs_back() {
    let mut app = app();
    let carousel = carousel(&mut app, 1, 3);
    let steps = [
        take(-1.0),
        Slide {
            dx: -100.0,
            frames: 25,
        },
        Wait { frames: 10 },
        Lift,
        Settle,
    ];
    insta::assert_snapshot!(trace(&mut app, carousel, &steps, 5));
}

/// A drag of 200 dp past the first page: the pan gives less and less,
/// never more than the edge give, the left edge lights; let go, it springs
/// straight back.
#[test]
fn drag_past_the_first_page_resists_and_springs_back() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let steps = [
        take(1.0),
        Slide {
            dx: 200.0,
            frames: 40,
        },
        Lift,
        Settle,
    ];
    insta::assert_snapshot!(trace(&mut app, carousel, &steps, 5));
}

/// A flick past the last page: nothing to turn to; the pan gives, and
/// springs back.
#[test]
fn flick_past_the_last_page_springs_back() {
    let mut app = app();
    let carousel = carousel(&mut app, 2, 3);
    let steps = [
        take(-1.0),
        Slide {
            dx: -60.0,
            frames: 4,
        },
        Lift,
        Settle,
    ];
    insta::assert_snapshot!(trace(&mut app, carousel, &steps, 3));
}

/// A flick, and the touch back down mid-spring: the pan stops under the
/// finger, without a jump, and follows it back; let go held still, nearer
/// the first page, it commits back there.
#[test]
fn grabbed_mid_spring_it_follows_from_there() {
    let mut app = app();
    let carousel = carousel(&mut app, 0, 3);
    let steps = [
        take(-1.0),
        Slide {
            dx: -40.0,
            frames: 4,
        },
        Lift,
        Wait { frames: 6 },
        take(1.0),
        Slide {
            dx: 160.0,
            frames: 40,
        },
        Wait { frames: 10 },
        Lift,
        Settle,
    ];
    insta::assert_snapshot!(trace(&mut app, carousel, &steps, 5));
}

/// With motion reduced, nothing follows the finger: a swipe past the
/// swipe distance turns the page, and the pan cuts to it.
#[test]
fn reduced_motion_cuts() {
    let mut app = app();
    app.insert_resource(ReducedMotion(true));
    let carousel = carousel(&mut app, 0, 3);
    let steps = [
        take(-1.0),
        Slide {
            dx: -60.0,
            frames: 15,
        },
        Wait { frames: 10 },
        Lift,
        Settle,
    ];
    insta::assert_snapshot!(trace(&mut app, carousel, &steps, 5));
}

/// What each page of `carousel` shows as: on screen or hidden, taking
/// taps or shielded, and whether its focus target has the focus.
fn pages_column(app: &mut App, carousel: Entity) -> Vec<String> {
    let world = app.world_mut();
    let focused = world.resource::<InputFocus>().get();
    let mut pages: Vec<(usize, String)> = world
        .query::<(&CarouselPage, &ChildOf, &Visibility, &Children)>()
        .iter(world)
        .filter(|(_, parent, ..)| parent.parent() == carousel)
        .map(|(page, _, visibility, kids)| {
            let shown = if *visibility == Visibility::Hidden {
                "hidden"
            } else {
                "shown"
            };
            let shielded = kids.iter().any(|kid| {
                world.get::<CarouselShield>(kid).is_some()
                    && world.get::<Pickable>(kid) != Some(&Pickable::IGNORE)
            });
            let focus = kids.iter().any(|kid| Some(kid) == focused);
            let state = format!(
                "{shown}{}{}",
                if shielded { "" } else { " taps" },
                if focus { " focused" } else { "" }
            );
            (page.0, state)
        })
        .collect();
    pages.sort();
    pages.into_iter().map(|(_, state)| state).collect()
}

const FOCUS_COLUMNS: [Column; 7] = [
    Column("frame", 5, Right),
    Column("input", 10, Left),
    Column("pan", 6, Right),
    Column("page", 4, Right),
    Column("page 0", 19, Left),
    Column("page 1", 19, Left),
    Column("on screen", 0, Left),
];

/// A carousel of 3 pages, each with a focus target, the first focused.
fn focus_carousel(app: &mut App) -> Entity {
    let carousel = carousel(app, 0, 3);
    let world = app.world_mut();
    let pages: Vec<(Entity, usize)> = world
        .query::<(Entity, &CarouselPage)>()
        .iter(world)
        .map(|(entity, page)| (entity, page.0))
        .collect();
    for (page, index) in pages {
        let target = world.spawn((CarouselFocus, ChildOf(page))).id();
        if index == 0 {
            world
                .resource_mut::<InputFocus>()
                .set(target, FocusCause::Auto);
        }
    }
    app.update();
    carousel
}

/// Runs `frames` frames, the input of a frame applied before it runs, and
/// writes where the pan is, how each of the first two pages takes input,
/// and how much of page 1 is on screen.
fn focus_trace(
    app: &mut App,
    carousel: Entity,
    frames: usize,
    input: &dyn Fn(usize, &mut App) -> Option<String>,
) -> String {
    let mut rows = Vec::new();
    for frame in 1..=frames {
        let what = input(frame, app).unwrap_or_default();
        app.update();
        let pan = app.world().get::<Carousel>(carousel).unwrap().pan();
        let page = app.world().get::<Pager>(carousel).unwrap().page;
        let states = pages_column(app, carousel);
        let key = format!("{page} {} {}", states[0], states[1]);
        rows.push(Row {
            frame,
            cells: vec![
                frame.to_string(),
                what.clone(),
                fixed(pan, 3),
                page.to_string(),
                states[0].clone(),
                states[1].clone(),
                format!("{}%", fixed(100.0 * pan.clamp(0.0, 1.0), 0)),
            ],
            key,
            input: what,
        });
    }
    support::table(&FOCUS_COLUMNS, &rows, 4)
}

/// The page set from code: the pages and the focus as the pan springs
/// from page 0 to page 1.
#[test]
fn a_page_set_from_code_takes_the_focus_along() {
    let mut app = app();
    let carousel = focus_carousel(&mut app);
    let snapshot = focus_trace(&mut app, carousel, 24, &|frame, app| {
        (frame == 1).then(|| {
            app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 1;
            "page = 1".to_owned()
        })
    });
    insta::assert_snapshot!(snapshot);
}

/// A short flick: the pages and the focus as the flick commits and the
/// pan springs on.
#[test]
fn a_flick_takes_the_focus_along() {
    let mut app = app();
    let carousel = focus_carousel(&mut app);
    let snapshot = focus_trace(&mut app, carousel, 24, &|frame, app| {
        let dx = match frame {
            1 => -DRAG_SLOP,
            2..=5 => -10.0,
            6 => {
                ui_testkit::end_drag(app, carousel);
                return Some("lift".to_owned());
            }
            _ => return None,
        };
        ui_testkit::drag(app, carousel, Vec2::new(dx, 0.0));
        Some(format!("move {}", fixed(dx, 1)))
    });
    insta::assert_snapshot!(snapshot);
}
