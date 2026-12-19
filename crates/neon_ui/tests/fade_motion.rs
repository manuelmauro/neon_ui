//! Traces of [`FadeOut`]: a node and what is under it fading frame by frame
//! on a fixed 60 fps clock, as `insta` snapshots.

mod support;

use bevy::{picking::Pickable, prelude::*};
use neon_ui::anim::{AfterFade, AnimPlugin, FadeOut};
use support::{Align::*, Column, Row, fixed};

fn app() -> App {
    let mut app = ui_testkit::headless_app();
    app.add_plugins(AnimPlugin);
    app
}

fn white(app: &mut App) -> Entity {
    app.world_mut()
        .spawn((Node::default(), BackgroundColor(Color::WHITE)))
        .id()
}

/// The alpha of `entity`'s fill, or "gone".
fn alpha(app: &App, entity: Entity) -> String {
    app.world()
        .get::<BackgroundColor>(entity)
        .map_or("gone".to_owned(), |fill| fixed(fill.0.alpha(), 3))
}

fn pointer(app: &App, entity: Entity) -> &'static str {
    match app.world().get_entity(entity).ok() {
        None => "gone",
        Some(e) => match e.get::<Pickable>() {
            Some(&Pickable::IGNORE) => "ignore",
            Some(_) => "custom",
            None => "takes",
        },
    }
}

const COLUMNS: [Column; 5] = [
    Column("frame", 5, Right),
    Column("input", 22, Left),
    Column("outer a", 7, Right),
    Column("inner a", 7, Right),
    Column("inner pointer", 0, Left),
];

/// Runs `frames` frames, the input of a frame applied before it runs, and
/// writes the alpha of `outer` and `inner` after each.
fn trace(
    app: &mut App,
    (outer, inner): (Entity, Entity),
    frames: usize,
    input: &dyn Fn(usize, &mut App) -> Option<&'static str>,
) -> String {
    let mut rows = Vec::new();
    for frame in 1..=frames {
        let what = input(frame, app).unwrap_or_default();
        app.update();
        let cells = vec![
            frame.to_string(),
            what.to_owned(),
            alpha(app, outer),
            alpha(app, inner),
            pointer(app, inner).to_owned(),
        ];
        rows.push(Row {
            frame,
            key: format!("{} {}", cells[4], cells[2] == "gone"),
            cells,
            input: what.to_owned(),
        });
    }
    support::table(&COLUMNS, &rows, 1)
}

/// A quarter-second fade that despawns: eased in and out (smoothstep),
/// the child as faint as its parent, both off the pointer from the first
/// frame, and gone once faded.
#[test]
fn a_fade_eases_out_and_despawns() {
    let mut app = app();
    let outer = white(&mut app);
    let inner = app
        .world_mut()
        .spawn((
            Node::default(),
            BackgroundColor(Color::WHITE),
            ChildOf(outer),
        ))
        .id();
    app.update();
    let snapshot = trace(&mut app, (outer, inner), 18, &|frame, app| {
        (frame == 1).then(|| {
            app.world_mut()
                .entity_mut(outer)
                .insert(FadeOut::new(0.25, AfterFade::Despawn));
            "fade 0.25 s, despawn"
        })
    });
    insta::assert_snapshot!(snapshot);
}

/// A fade inside a fade multiplies; the inner one inserted again with
/// longer to go carries on from where it is; taking the outer away puts
/// back what only it faded.
#[test]
fn fades_nest_lengthen_and_come_off() {
    let mut app = app();
    let outer = white(&mut app);
    let inner = app
        .world_mut()
        .spawn((
            Node::default(),
            BackgroundColor(Color::WHITE),
            ChildOf(outer),
        ))
        .id();
    app.update();
    let snapshot = trace(&mut app, (outer, inner), 30, &|frame, app| match frame {
        1 => {
            app.world_mut()
                .entity_mut(inner)
                .insert(FadeOut::new(0.5, AfterFade::Stay));
            Some("inner fade 0.5 s")
        }
        6 => {
            app.world_mut()
                .entity_mut(outer)
                .insert(FadeOut::new(0.25, AfterFade::Stay));
            Some("outer fade 0.25 s")
        }
        12 => {
            app.world_mut()
                .entity_mut(inner)
                .insert(FadeOut::new(1.0, AfterFade::Stay));
            Some("inner again, 1 s")
        }
        20 => {
            app.world_mut().entity_mut(outer).remove::<FadeOut>();
            Some("outer taken away")
        }
        _ => None,
    });
    insta::assert_snapshot!(snapshot);
}
