//! Display widgets' edge cases in a headless app: a table's rows and a
//! bar's colours.

use bevy::{
    input::InputPlugin, input_focus::InputFocusPlugin, prelude::*, scene::ScenePlugin, ui::UiScale,
};
use neon_ui::{
    NeonUiPlugin,
    display::{BarFill, Column, NeonBar, NeonTable},
    theme::{Palette, Tint},
};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        ScenePlugin,
        InputPlugin,
        InputFocusPlugin,
        NeonUiPlugin,
    ))
    .init_resource::<UiScale>()
    // Labels hold handles to the embedded fonts, which this app never loads.
    .init_asset::<Font>();
    app
}

fn find<C: Component>(app: &mut App) -> Entity {
    app.world_mut()
        .query_filtered::<Entity, With<C>>()
        .single(app.world())
        .unwrap()
}

/// Spawns `table` with `rows` and returns its rows, header first.
fn spawn_table(
    app: &mut App,
    table: &NeonTable,
    rows: Vec<Vec<Box<dyn SceneList>>>,
) -> Vec<Entity> {
    let children = table.rows(rows);
    let shown = table.clone();
    app.world_mut().commands().spawn_scene(bsn! {
        shown
        Children [ {children} ]
    });
    app.update();
    let entity = find::<NeonTable>(app);
    app.world().get::<Children>(entity).unwrap().to_vec()
}

/// The texts of a row's cells, in order.
fn texts(app: &App, row: Entity) -> Vec<String> {
    let world = app.world();
    world
        .get::<Children>(row)
        .unwrap()
        .iter()
        .flat_map(|cell| world.get::<Children>(cell).unwrap().to_vec())
        .map(|text| world.get::<Text>(text).unwrap().0.clone())
        .collect()
}

/// An empty table's faint row has a dash in every column but the last,
/// which says why.
#[test]
fn an_empty_table_writes_its_text_in_the_last_column_only() {
    let mut app = app();
    let table = NeonTable::new([
        Column::new("A", 30.0),
        Column::new("B", 30.0),
        Column::new("C", 40.0),
    ])
    .empty("none");
    let rows = spawn_table(&mut app, &table, Vec::new());
    assert_eq!(texts(&app, rows[0]), ["A", "B", "C"]);
    assert_eq!(texts(&app, rows[1]), ["—", "—", "none"]);
}

/// Rows are striped from the first: every other one, starting with it,
/// has a faint background.
#[test]
fn rows_are_striped_every_other_from_the_first() {
    let mut app = app();
    let table = NeonTable::new([Column::new("N", 100.0)]);
    let row = |n: &str| vec![NeonTable::cell(n, Tint::TEXT)];
    let rows = spawn_table(&mut app, &table, vec![row("1"), row("2"), row("3")]);
    let stripe = Tint::EDGE_FAINT.with_alpha(0.08).resolve(&Palette::NEON);
    let backgrounds: Vec<_> = rows
        .iter()
        .map(|&row| app.world().get::<BackgroundColor>(row).unwrap().0)
        .collect();
    assert_eq!(
        backgrounds,
        [Color::NONE, stripe, Color::NONE, stripe],
        "the header, then rows 1 to 3"
    );
}

/// A new palette repaints a bar's fill even though the bar didn't change.
#[test]
fn a_new_palette_repaints_a_bar() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonBar { value: 0.5 }
    });
    app.update();
    let fill = find::<BarFill>(&mut app);
    assert_eq!(
        app.world().get::<BackgroundColor>(fill).unwrap().0,
        Palette::NEON.pointer
    );

    let pointer = Color::srgb(0.99, 0.89, 0.03);
    app.insert_resource(Palette {
        pointer,
        ..Palette::NEON
    });
    app.update();
    assert_eq!(app.world().get::<BackgroundColor>(fill).unwrap().0, pointer);
}
