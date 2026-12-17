//! The kit's display widgets under Bevy's real UI layout, in a 400 × 300
//! dp window, as `insta` snapshots: what layout makes of a meter, dots,
//! a table and a stat tile, over a sweep of the values they show.

mod support;

use bevy::{ecs::world::EntityRef, prelude::*};
use neon_ui::{
    NeonUiPlugin,
    display::{
        BarFill, Column as TableColumn, Dot, MeterReadout, NeonDots, NeonMeter, NeonStat,
        NeonTable, TableRow,
    },
    theme::Tint,
};
use support::{Align::*, Column, Line, Row, fixed, hex};

fn app() -> App {
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    support::load_fonts(&mut app);
    app
}

/// Spawns `scene` in a padded column across the window, and runs a few
/// frames.
fn show(app: &mut App, scene: impl Scene) {
    app.world_mut().commands().spawn_scene(bsn! {
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(px(20)),
        }
        Children [ @{scene} ]
    });
    for _ in 0..3 {
        app.update();
    }
}

fn row(frame: usize, cells: Vec<String>) -> Row {
    Row {
        frame,
        key: cells[1..].join(" "),
        cells,
        input: String::new(),
    }
}

/// A meter 360 dp wide over a sweep of values, past both ends and none:
/// how far its fill goes, in dp of its track, and what it writes.
#[test]
fn a_meter_over_its_values() {
    let mut app = app();
    show(&mut app, bsn! { @NeonMeter { @label: "SCORE" } });
    let meter = ui_testkit::one::<NeonMeter>(&mut app);
    let fill = ui_testkit::one::<BarFill>(&mut app);
    let readout = ui_testkit::one::<MeterReadout>(&mut app);
    let track = app.world().get::<ChildOf>(fill).unwrap().parent();
    let values = [
        Some(0.0),
        Some(0.004),
        Some(0.005),
        Some(0.015),
        Some(0.37),
        Some(0.995),
        Some(1.0),
        Some(1.5),
        Some(-0.2),
        Some(f32::NAN),
        None,
    ];
    let columns = [
        Column("value", 6, Right),
        Column("track dp", 8, Right),
        Column("fill dp", 7, Right),
        Column("readout", 0, Left),
    ];
    let mut rows = Vec::new();
    for (i, value) in values.into_iter().enumerate() {
        app.world_mut().get_mut::<NeonMeter>(meter).unwrap().value = value;
        app.update();
        let text = app.world().get::<Text>(readout).unwrap().0.clone();
        rows.push(row(
            i,
            vec![
                value.map_or("none".to_owned(), |v| fixed(v, 3)),
                fixed(ui_testkit::rect(&app, track).width(), 1),
                fixed(ui_testkit::rect(&app, fill).width(), 1),
                text,
            ],
        ));
    }
    insta::assert_snapshot!(support::table(&columns, &rows, 1));
}

/// Three dots following a position, a carousel's pan, from a little past
/// the first to a little past the last, as a drag past the ends takes it:
/// where each dot is, how wide, and in what colour.
#[test]
fn dots_follow_a_position() {
    let mut app = app();
    show(&mut app, bsn! { @NeonDots { @count: 3 } });
    let row_entity = ui_testkit::one::<NeonDots>(&mut app);
    let mut dots = ui_testkit::all::<With<Dot>>(&mut app);
    dots.sort_by_key(|&d| app.world().get::<Dot>(d).unwrap().index);
    let columns = [
        Column("at", 5, Right),
        Column("dot 0", 18, Left),
        Column("dot 1", 18, Left),
        Column("dot 2", 0, Left),
    ];
    let mut rows = Vec::new();
    for (i, at) in [-0.2, 0.0, 0.25, 0.5, 1.0, 1.75, 2.0, 2.2]
        .into_iter()
        .enumerate()
    {
        app.world_mut()
            .get_mut::<NeonDots>(row_entity)
            .unwrap()
            .position = Some(at);
        app.update();
        let mut cells = vec![fixed(at, 2)];
        for &dot in &dots {
            let r = ui_testkit::rect(&app, dot);
            let color = app.world().get::<BackgroundColor>(dot).unwrap().0;
            cells.push(format!(
                "x{} w{} {}",
                fixed(r.min.x, 1),
                fixed(r.width(), 1),
                hex(color)
            ));
        }
        rows.push(row(i, cells));
    }
    insta::assert_snapshot!(support::table(&columns, &rows, 1));
}

fn describe(app: &App, e: EntityRef) -> Option<Line> {
    let what = if e.contains::<NeonTable>() {
        "NeonTable".to_owned()
    } else if e.contains::<TableRow>() {
        "Row".to_owned()
    } else if e.contains::<NeonStat>() {
        "NeonStat".to_owned()
    } else {
        support::kind(e)
    };
    let mut notes = support::notes(app, e);
    if let Some(fill) = e.get::<BackgroundColor>()
        && fill.0.alpha() > 0.0
    {
        notes.push(format!("fill {}", hex(fill.0)));
    }
    Some(Line { what, notes })
}

/// A table of a narrow and a wide column, one row's cell too long for its
/// column, padded to four rows; and the same table with no rows.
#[test]
fn a_table_and_its_columns() {
    let table = NeonTable::new([
        TableColumn::new("N", 30.0),
        TableColumn::new("PLAYER", 70.0),
    ])
    .empty("no games")
    .min_rows(4);
    let cells = |n: &str, name: &str| {
        vec![
            NeonTable::cell(n, Tint::TEXT),
            NeonTable::cell(name, Tint::TEXT),
        ]
    };
    let full = table.rows(vec![
        cells("1", "ADA"),
        cells("A LONG FIRST CELL HERE", "GRACE"),
    ]);
    let mut app = app();
    let shown = table.clone();
    show(&mut app, bsn! { shown Children [ {full} ] });
    let entity = ui_testkit::one::<NeonTable>(&mut app);
    let mut out = support::tree(&app, entity, &describe);
    let mut app = self::app();
    let empty = table.rows(Vec::new());
    let shown = table.clone();
    show(&mut app, bsn! { shown Children [ {empty} ] });
    let entity = ui_testkit::one::<NeonTable>(&mut app);
    out.push_str("\nempty:\n");
    out.push_str(&support::tree(&app, entity, &describe));
    insta::assert_snapshot!(out);
}

/// A stat tile with its caption under its value, and one above.
#[test]
fn stat_tiles() {
    let mut out = String::new();
    for above in [false, true] {
        let mut app = app();
        show(
            &mut app,
            bsn! { @NeonStat { @caption: "ROUND", @caption_above: above } NeonStat { value: "3/24" } },
        );
        let stat = ui_testkit::one::<NeonStat>(&mut app);
        out.push_str(&support::tree(&app, stat, &describe));
    }
    insta::assert_snapshot!(out);
}
