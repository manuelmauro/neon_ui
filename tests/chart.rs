//! A chart in a headless app, its node sized by hand (no layout runs here).

use bevy::{
    input::InputPlugin, input_focus::InputFocusPlugin, math::DVec2, prelude::*, scene::ScenePlugin,
    ui::UiScale,
};
use neon_ui::{
    NeonUiPlugin,
    chart::{Axis, DrawnSize, NeonChart, Scale, Series, Ticks},
};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        ScenePlugin,
        InputPlugin,
        InputFocusPlugin,
        NeonUiPlugin {
            reference_size: Vec2::new(720.0, 1280.0),
        },
    ))
    .init_resource::<UiScale>()
    // Labels hold handles to the kit's fonts, which this app never loads.
    .init_asset::<Font>();
    app
}

fn chart(points: usize) -> NeonChart {
    let data: Vec<DVec2> = (0..points).map(|i| DVec2::new(i as f64, 1.0)).collect();
    NeonChart::new(Scale::linear(0.0, 4.0))
        .axis(Axis::left(Scale::linear(0.0, 2.0)).ticks(Ticks::Step(1.0)))
        .series(Series::points(data))
}

fn resize(app: &mut App, entity: Entity, size: Vec2) {
    let mut node = app.world_mut().get_mut::<ComputedNode>(entity).unwrap();
    node.size = size;
    node.inverse_scale_factor = 1.0;
}

fn parts(app: &App, entity: Entity) -> usize {
    app.world()
        .get::<Children>(entity)
        .map_or(0, |children| children.len())
}

#[test]
fn a_chart_draws_once_laid_out_and_again_on_new_data_or_size() {
    let mut app = app();
    let entity = app.world_mut().spawn(chart(2)).id();
    app.update();
    assert_eq!(
        parts(&app, entity),
        0,
        "nothing to draw in a zero-size node"
    );

    resize(&mut app, entity, Vec2::new(300.0, 200.0));
    app.update();
    app.update();
    // 2 markers and 3 labels.
    assert_eq!(parts(&app, entity), 5);
    assert_eq!(
        app.world().get::<DrawnSize>(entity).unwrap().0,
        Vec2::new(300.0, 200.0)
    );

    *app.world_mut().get_mut::<NeonChart>(entity).unwrap() = chart(4);
    app.update();
    app.update();
    assert_eq!(parts(&app, entity), 7, "the old drawing is replaced");

    resize(&mut app, entity, Vec2::new(150.0, 100.0));
    app.update();
    app.update();
    assert_eq!(parts(&app, entity), 7);
    assert_eq!(
        app.world().get::<DrawnSize>(entity).unwrap().0,
        Vec2::new(150.0, 100.0)
    );
}
