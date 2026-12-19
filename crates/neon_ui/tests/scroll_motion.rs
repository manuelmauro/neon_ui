//! Traces of a [`NeonScroll`] under the finger on a fixed 60 fps clock, as
//! `insta` snapshots: the drag, the fling after it, the edge glow, and
//! the control under the finger, frame by frame.

mod support;

use bevy::{
    picking::{
        backend::HitData,
        events::{PointerPress, PointerRelease},
        pointer::PointerButton,
    },
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::Button,
};
use neon_ui::{
    controls::NeonTextButton,
    grip::HeldByDragArea,
    overscroll::{Edge, Overscroll},
    scroll::{NeonScroll, ScrollDrag},
};
use support::{Align::*, Column, Row, fixed};
use ui_testkit::DT;

/// Frames a fling or a glow may take to stop before the trace gives up.
const SETTLE_LIMIT: usize = 240;

/// A scroll 200 dp tall over 600 dp of content (400 dp to scroll), at
/// `at`, with a button in it.
fn scroll(app: &mut App, at: f32) -> (Entity, Entity) {
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonScroll
        Children [ @NeonTextButton { @label: "OK" } ]
    });
    app.update();
    app.update();
    let scroll = ui_testkit::one::<NeonScroll>(app);
    let button = ui_testkit::one::<Button>(app);
    let world = app.world_mut();
    let mut node = world.get_mut::<ComputedNode>(scroll).unwrap();
    node.size = Vec2::new(200.0, 200.0);
    node.content_size = Vec2::new(200.0, 600.0);
    node.inverse_scale_factor = 1.0;
    world.get_mut::<ScrollPosition>(scroll).unwrap().y = at;
    app.update();
    (scroll, button)
}

/// A step of a gesture, one or more frames.
#[derive(Clone, Copy)]
enum Step {
    /// The finger moves `dy` dp (down: positive) in `frames` equal moves.
    Slide { dy: f32, frames: usize },
    /// The finger lands on the button.
    Press,
    /// The finger lifts without having dragged.
    Release,
    /// The finger holds still, or nothing touches, for `frames`.
    Wait { frames: usize },
    /// The drag ends.
    Lift,
    /// Nothing touches until the scroll stops and its glow is out.
    Settle,
}

use Step::*;

const COLUMNS: [Column; 7] = [
    Column("frame", 5, Right),
    Column("input", 10, Left),
    Column("scroll dp", 9, Right),
    Column("dp/s", 6, Right),
    Column("phase", 6, Left),
    Column("glow", 9, Left),
    Column("button", 0, Left),
];

fn hit() -> HitData {
    HitData::new(Entity::PLACEHOLDER, 0.0, None, None)
}

fn trace(
    app: &mut App,
    (scroll, button): (Entity, Entity),
    steps: &[Step],
    every: usize,
) -> String {
    let mut rows = Vec::new();
    let mut frame = 0;
    // Where the scroll was after the frame before: a drag moves it as it
    // is triggered, before the frame runs.
    let mut before = app.world().get::<ScrollPosition>(scroll).unwrap().y;
    let mut record = |app: &mut App, input: String, rows: &mut Vec<Row>| {
        frame += 1;
        app.update();
        let world = app.world();
        let at = world.get::<ScrollPosition>(scroll).unwrap().y;
        let state = world.get::<ScrollDrag>(scroll).unwrap();
        let over = world.get::<Overscroll>(scroll).unwrap();
        let (top, bottom) = (over.glow(Edge::Top), over.glow(Edge::Bottom));
        let (top_pull, bottom_pull) = (over.pulled(Edge::Top), over.pulled(Edge::Bottom));
        let glow = if top > 0.0 || top_pull > 0.0 {
            format!("T{} {}", fixed(top, 2), fixed(top_pull, 0))
        } else if bottom > 0.0 || bottom_pull > 0.0 {
            format!("B{} {}", fixed(bottom, 2), fixed(bottom_pull, 0))
        } else {
            "-".to_owned()
        };
        let phase = if state.flinging() {
            "fling"
        } else if input.starts_with("move") {
            "drag"
        } else {
            "-"
        };
        let control = world.entity(button);
        let held = if control.contains::<HeldByDragArea>() {
            "held"
        } else if control.contains::<InteractionDisabled>() {
            "disabled"
        } else if control.contains::<bevy::ui::Pressed>() {
            "pressed"
        } else {
            "-"
        };
        let key = format!("{phase} {} {held}", &glow[..1]);
        rows.push(Row {
            frame,
            cells: vec![
                frame.to_string(),
                input.clone(),
                fixed(at, 1),
                fixed((at - std::mem::replace(&mut before, at)) / DT, 0),
                phase.to_owned(),
                glow,
                held.to_owned(),
            ],
            key,
            input,
        });
    };
    for &step in steps {
        match step {
            Slide { dy, frames } => {
                let each = dy / frames as f32;
                for _ in 0..frames {
                    ui_testkit::drag(app, button, Vec2::new(0.0, each));
                    record(app, format!("move {}", fixed(each, 1)), &mut rows);
                }
            }
            Press => {
                let press = PointerPress {
                    entity: button,
                    pointer: ui_testkit::pointer(),
                    button: PointerButton::Primary,
                    hit: hit(),
                    count: 1,
                };
                ui_testkit::touching(app, button);
                app.world_mut().trigger(press.clone());
                app.world_mut().write_message(press);
                record(app, "press".to_owned(), &mut rows);
            }
            Release => {
                let release = PointerRelease {
                    entity: button,
                    pointer: ui_testkit::pointer(),
                    button: PointerButton::Primary,
                    hit: hit(),
                };
                ui_testkit::lifted(app, bevy::picking::pointer::PointerId::Touch(1));
                app.world_mut().trigger(release.clone());
                app.world_mut().write_message(release);
                record(app, "release".to_owned(), &mut rows);
            }
            Wait { frames } => {
                for _ in 0..frames {
                    record(app, String::new(), &mut rows);
                }
            }
            Lift => {
                ui_testkit::end_drag(app, button);
                record(app, "lift".to_owned(), &mut rows);
            }
            Settle => {
                for _ in 0..SETTLE_LIMIT {
                    let world = app.world();
                    let over = world.get::<Overscroll>(scroll).unwrap();
                    let lit = [Edge::Top, Edge::Bottom]
                        .into_iter()
                        .any(|edge| over.glow(edge) > 0.0);
                    if !world.get::<ScrollDrag>(scroll).unwrap().flinging() && !lit {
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

/// Dragged up at 1200 dp/s and let go moving: past the slop the scroll
/// takes the drag and holds the button off; let go, it flings on,
/// slowing, until it stops.
#[test]
fn a_drag_let_go_moving_flings_and_slows() {
    let mut app = support::kit_app();
    let parts = scroll(&mut app, 0.0);
    let steps = [
        Slide {
            dy: -120.0,
            frames: 6,
        },
        Lift,
        Settle,
    ];
    insta::assert_snapshot!(trace(&mut app, parts, &steps, 6));
}

/// A fling that runs into the end stops there and lights the bottom
/// edge, which fades.
#[test]
fn a_fling_into_the_end_lights_it() {
    let mut app = support::kit_app();
    let parts = scroll(&mut app, 200.0);
    let steps = [
        Slide {
            dy: -120.0,
            frames: 6,
        },
        Lift,
        Settle,
    ];
    insta::assert_snapshot!(trace(&mut app, parts, &steps, 3));
}

/// Dragged 120 dp past the top: the top edge lights with the pull; let
/// go, the pull goes and the glow fades. Held still before lifting, the
/// drag doesn't fling.
#[test]
fn a_pull_past_the_top_lights_and_fades() {
    let mut app = support::kit_app();
    let parts = scroll(&mut app, 0.0);
    let steps = [
        Slide {
            dy: 128.0,
            frames: 16,
        },
        Wait { frames: 6 },
        Lift,
        Settle,
    ];
    insta::assert_snapshot!(trace(&mut app, parts, &steps, 4));
}

/// A touch catches a fling: the scroll stops under it, the button under
/// it held off, not pressed; it lifts without a drag, and the button is
/// let go.
#[test]
fn a_touch_catches_a_fling() {
    let mut app = support::kit_app();
    let parts = scroll(&mut app, 0.0);
    let steps = [
        Slide {
            dy: -120.0,
            frames: 6,
        },
        Lift,
        Wait { frames: 8 },
        Press,
        Wait { frames: 4 },
        Release,
        Wait { frames: 2 },
    ];
    insta::assert_snapshot!(trace(&mut app, parts, &steps, 4));
}
