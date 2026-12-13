//! Motion traces of the carousel: scripted gestures through a headless app
//! at a fixed 60 fps, each frame's state written as a row of a table and
//! kept as an `insta` snapshot. A change to how the pan moves shows up as
//! a diff of the rows it changed.
//!
//! Review a changed trace with `just snapshots` (needs `cargo-insta`).

use std::{fmt::Write, time::Duration};

use bevy::{
    camera::NormalizedRenderTarget,
    input::InputPlugin,
    input_focus::InputFocusPlugin,
    picking::{
        events::{PointerDrag, PointerDragEnd},
        pointer::{Location, PointerButton, PointerId},
    },
    prelude::*,
    time::TimeUpdateStrategy,
    ui::UiScale,
};
use neon_ui::{
    headless::{Carousel, CarouselPage, HeadlessPlugin, PageSwipe, Pager, ReducedMotion},
    overscroll::{Edge, Overscroll},
    scroll::DRAG_SLOP,
};

/// The carousel's width, in dp.
const WIDTH: f32 = 400.0;

/// One frame, in seconds: the app's time steps by exactly this.
const DT: f32 = 1.0 / 60.0;

/// Frames a spring may take to settle before the trace gives up.
const SETTLE_LIMIT: usize = 120;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        InputFocusPlugin,
        HeadlessPlugin,
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        DT,
    )))
    .init_resource::<UiScale>();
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

fn pointer() -> Pointer {
    let location = Location {
        target: NormalizedRenderTarget::None {
            width: 400,
            height: 800,
        },
        position: Vec2::ZERO,
    };
    Pointer::new(PointerId::Touch(1), location)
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

/// What a frame did, and what came of it.
struct Row {
    frame: usize,
    input: String,
    finger: f32,
    swipe_vx: f32,
    pan: f32,
    pan_v: f32,
    page: usize,
    phase: &'static str,
    edge: String,
}

impl Row {
    /// What a sampled-out row may not hide: a change of phase, of page, or
    /// of which edge is lit is always written.
    fn discrete(&self) -> (&str, usize, Option<char>) {
        (
            self.phase,
            self.page,
            self.edge.chars().next().filter(|&c| c != '-'),
        )
    }
}

/// `x` to `places` decimals, without a "-0".
fn fixed(x: f32, places: usize) -> String {
    let s = format!("{x:.places$}");
    if s.trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.')
    {
        s.trim_start_matches('-').to_owned()
    } else {
        s
    }
}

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
        rows.push(Row {
            frame,
            input,
            finger: swipe.travelled().x,
            swipe_vx: swipe.velocity().x,
            pan: c.pan(),
            pan_v: (c.pan() - before) / DT,
            page: world.get::<Pager>(carousel).unwrap().page,
            phase: if c.dragging() {
                "drag"
            } else if c.settled() {
                "rest"
            } else {
                "spring"
            },
            edge: if left > 0.0 {
                format!("L{}", fixed(left, 1))
            } else if right > 0.0 {
                format!("R{}", fixed(right, 1))
            } else {
                "-".to_owned()
            },
        });
    };
    for &step in steps {
        match step {
            Slide { dx, frames } => {
                let each = dx / frames as f32;
                for _ in 0..frames {
                    app.world_mut().trigger(PointerDrag {
                        entity: carousel,
                        pointer: pointer(),
                        button: PointerButton::Primary,
                        distance: Vec2::ZERO,
                        delta: Vec2::new(each, 0.0),
                    });
                    record(app, format!("move {}", fixed(each, 1)), &mut rows);
                }
            }
            Wait { frames } => {
                for _ in 0..frames {
                    record(app, String::new(), &mut rows);
                }
            }
            Lift => {
                let end = PointerDragEnd {
                    entity: carousel,
                    pointer: pointer(),
                    button: PointerButton::Primary,
                    distance: Vec2::ZERO,
                };
                app.world_mut().trigger(end.clone());
                app.world_mut().write_message(end);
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
    table(&rows, every)
}

fn table(rows: &[Row], every: usize) -> String {
    let mut out = String::new();
    writeln!(
        out,
        "frame | input      | finger dp | swipe dp/s |    pan | pan pg/s | page | phase  | edge"
    )
    .unwrap();
    let mut skipped = 0;
    for (i, row) in rows.iter().enumerate() {
        let changed = i == 0 || rows[i - 1].discrete() != row.discrete();
        let last = i + 1 == rows.len();
        // A move's input is the same each frame of a slide: only its first
        // and last are events.
        let event = !row.input.is_empty()
            && (i == 0
                || rows[i - 1].input != row.input
                || rows.get(i + 1).is_none_or(|next| next.input != row.input));
        if !(changed || last || event || row.frame % every == 0) {
            skipped += 1;
            continue;
        }
        if skipped > 0 {
            writeln!(out, "  ... {skipped} frame(s)").unwrap();
            skipped = 0;
        }
        writeln!(
            out,
            "{:>5} | {:<10} | {:>9} | {:>10} | {:>6} | {:>8} | {:>4} | {:<6} | {}",
            row.frame,
            row.input,
            fixed(row.finger, 1),
            fixed(row.swipe_vx, 0),
            fixed(row.pan, 3),
            fixed(row.pan_v, 2),
            row.page,
            row.phase,
            row.edge,
        )
        .unwrap();
    }
    out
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
