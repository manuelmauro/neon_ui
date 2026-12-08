//! A chart's edge cases in a headless app: when it redraws, and where its
//! parts land. Its node is sized by hand (no layout runs here).

use bevy::{
    input::InputPlugin, input_focus::InputFocusPlugin, math::DVec2, prelude::*, scene::ScenePlugin,
    ui::UiScale,
};
use neon_ui::{
    NeonUiPlugin,
    chart::{Axis, DrawnSize, NeonChart, Scale, Series, Ticks},
    theme::Palette,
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
    // Labels hold handles to the kit's fonts, which this app never loads.
    .init_asset::<Font>();
    app
}

/// A chart of one line from (0, 0) to (1, 10), 3 pixels thick, over an x
/// scale of 0 to 2 and a y scale of 0 to 10.
fn line() -> NeonChart {
    NeonChart::new(Scale::linear(0.0, 2.0))
        .axis(Axis::left(Scale::linear(0.0, 10.0)))
        .series(Series::line(vec![DVec2::new(0.0, 0.0), DVec2::new(1.0, 10.0)]).width(3.0))
}

fn spawn(app: &mut App, chart: NeonChart, size: Vec2, inverse_scale_factor: f32) -> Entity {
    let entity = app.world_mut().spawn(chart).id();
    let mut node = app.world_mut().get_mut::<ComputedNode>(entity).unwrap();
    node.size = size;
    node.inverse_scale_factor = inverse_scale_factor;
    app.update();
    entity
}

fn parts(app: &App, entity: Entity) -> Vec<Entity> {
    app.world()
        .get::<Children>(entity)
        .map_or_else(Vec::new, |children| children.to_vec())
}

/// A node under a pixel wide or tall is not drawn in, and one exactly a
/// pixel is.
#[test]
fn a_chart_under_a_pixel_wide_or_tall_draws_nothing() {
    for size in [Vec2::new(0.5, 200.0), Vec2::new(300.0, 0.5)] {
        let mut app = app();
        let entity = spawn(&mut app, line(), size, 1.0);
        assert!(parts(&app, entity).is_empty(), "drawn at {size}");
    }
    for size in [Vec2::new(1.0, 200.0), Vec2::new(300.0, 1.0)] {
        let mut app = app();
        let entity = spawn(&mut app, line(), size, 1.0);
        assert_eq!(parts(&app, entity).len(), 1, "not drawn at {size}");
    }
}

/// The chart is laid out in logical pixels: its physical size scaled
/// down.
#[test]
fn a_chart_is_drawn_at_its_logical_size() {
    let mut app = app();
    let entity = spawn(&mut app, line(), Vec2::new(600.0, 400.0), 0.5);
    assert_eq!(
        app.world().get::<DrawnSize>(entity).unwrap().0,
        Vec2::new(300.0, 200.0)
    );
}

/// A chart whose data, size and palette stay the same keeps its drawing,
/// and a new palette redraws it.
#[test]
fn a_chart_is_redrawn_only_when_something_changes() {
    let mut app = app();
    let entity = spawn(&mut app, line(), Vec2::new(300.0, 200.0), 1.0);
    let drawn = parts(&app, entity);
    app.update();
    app.update();
    assert_eq!(parts(&app, entity), drawn, "redrawn with nothing changed");

    app.insert_resource(Palette {
        chrome: Color::WHITE,
        ..Palette::NEON
    });
    app.update();
    let redrawn = parts(&app, entity);
    assert_ne!(redrawn, drawn, "not redrawn for a new palette");
    assert_eq!(
        app.world().get::<BackgroundColor>(redrawn[0]).unwrap().0,
        Color::WHITE,
        "the line in the new chrome"
    );
}

/// A segment is a node as long as the line plus its width, centred on the
/// line's middle, turned to the line's angle.
#[test]
fn a_segment_is_centred_on_its_line_and_turned_along_it() {
    let mut app = app();
    // In pixels, the line runs from (0, 200) to (150, 0): 250 long, its
    // middle at (75, 100).
    let entity = spawn(&mut app, line(), Vec2::new(300.0, 200.0), 1.0);
    let segment = parts(&app, entity)[0];
    let world = app.world();
    let node = world.get::<Node>(segment).unwrap();
    assert_eq!(node.left, px(75.0 - 125.0));
    assert_eq!(node.top, px(100.0 - 1.5));
    assert_eq!(node.width, px(253.0));
    assert_eq!(node.height, px(3.0));
    let angle = world
        .get::<UiTransform>(segment)
        .unwrap()
        .rotation
        .as_radians();
    let expected = (-200.0f32).atan2(150.0);
    assert!((angle - expected).abs() < 1e-5, "{angle} vs {expected}");
}

/// A glowing series' nodes cast a shadow of the glow's colour and radius.
#[test]
fn a_glowing_segment_casts_its_glow() {
    let mut app = app();
    let mut chart = line();
    chart.series[0] = chart.series[0].clone().glow_with(Color::WHITE, 6.0);
    let entity = spawn(&mut app, chart, Vec2::new(300.0, 200.0), 1.0);
    let segment = parts(&app, entity)[0];
    let shadow = &app.world().get::<BoxShadow>(segment).unwrap().0;
    assert_eq!(shadow.len(), 1);
    assert_eq!(shadow[0].color, Color::WHITE);
    assert_eq!(shadow[0].blur_radius, px(6.0));
}

/// Labels sit just outside the chart: left of a left axis, right of a
/// right one.
#[test]
fn labels_sit_outside_their_side_of_the_chart() {
    let mut app = app();
    let chart = NeonChart::new(Scale::linear(0.0, 1.0))
        .axis(Axis::left(Scale::linear(0.0, 1.0)).ticks(Ticks::Values(vec![1.0])))
        .axis(Axis::right(Scale::linear(0.0, 1.0)).ticks(Ticks::Values(vec![0.0])));
    let entity = spawn(&mut app, chart, Vec2::new(300.0, 200.0), 1.0);
    let parts = parts(&app, entity);
    assert_eq!(parts.len(), 2);
    let node = |part| app.world().get::<Node>(part).unwrap().clone();
    let (left, right) = (node(parts[0]), node(parts[1]));
    assert_eq!((left.left, left.right), (px(-28.0), Val::Auto));
    assert_eq!(left.top, px(-10.0));
    assert_eq!((right.left, right.right), (Val::Auto, px(-30.0)));
    assert_eq!(right.top, px(190.0));
}
