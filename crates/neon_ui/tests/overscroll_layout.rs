//! The overscroll glow under Bevy's real UI layout, at scale 2: where it
//! lands on the screen, and when it goes.

use bevy::{prelude::*, ui::UiGlobalTransform};
use neon_ui::{
    NeonUiPlugin,
    overscroll::{Edge, Overscroll},
};

/// An app with an area 200 × 120 dp at (30, 50), held 80 dp past `edge`,
/// and its glow laid out.
fn pulled(edge: Edge) -> (App, Entity) {
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    let mut overscroll = Overscroll::default();
    overscroll.set(edge, 80.0);
    let node = Node {
        position_type: PositionType::Absolute,
        left: px(30),
        top: px(50),
        width: px(200),
        height: px(120),
        ..default()
    };
    let area = app.world_mut().spawn((node, overscroll)).id();
    // The glow is placed from the area's last layout, so it is laid out in
    // the frame after the area's first.
    for _ in 0..2 {
        app.update();
    }
    (app, area)
}

/// Where each glow is on the screen, in physical pixels: the only
/// gradients, as the area has none.
fn glows(app: &mut App) -> Vec<Rect> {
    let world = app.world_mut();
    world
        .query_filtered::<(&ComputedNode, &UiGlobalTransform), With<BackgroundGradient>>()
        .iter(world)
        .map(|(node, at)| Rect::from_center_size(at.translation, node.size()))
        .collect()
}

/// The area is at (60, 100) to (460, 340) in physical pixels, and a glow is
/// 64 deep.
///
/// Wrong answers: taking the area's size or place in physical pixels for
/// dp, and its middle for its corner.
#[test]
fn a_glow_lands_on_the_edge_it_lights() {
    for (edge, on_screen) in [
        (Edge::Left, Rect::new(60.0, 100.0, 124.0, 340.0)),
        (Edge::Top, Rect::new(60.0, 100.0, 460.0, 164.0)),
        (Edge::Right, Rect::new(396.0, 100.0, 460.0, 340.0)),
        (Edge::Bottom, Rect::new(60.0, 276.0, 460.0, 340.0)),
    ] {
        let (mut app, _) = pulled(edge);
        assert_eq!(glows(&mut app), [on_screen], "{edge:?}");
    }
}

/// Wrong answers: a glow left in the tree, unlit, once it has faded, and an
/// area written to every frame though nothing is lit, which would show as
/// changed for good.
#[test]
fn a_glow_goes_once_it_has_faded() {
    let (mut app, area) = pulled(Edge::Top);
    app.world_mut()
        .get_mut::<Overscroll>(area)
        .unwrap()
        .release();
    app.update();
    assert_eq!(glows(&mut app).len(), 1, "it fades first");
    // Half a second: longer than the fade.
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(glows(&mut app), []);

    let written = |app: &App| {
        let area = app.world().entity(area);
        area.get_ref::<Overscroll>().unwrap().last_changed()
    };
    let before = written(&app);
    app.update();
    assert_eq!(written(&app), before, "at rest");
}

/// Wrong answer: leaving the glow, which is no child of the area, lit on
/// the screen for good.
#[test]
fn an_area_takes_its_glow_with_it() {
    let (mut app, area) = pulled(Edge::Top);
    assert_eq!(glows(&mut app).len(), 1);
    app.world_mut().despawn(area);
    app.update();
    assert_eq!(glows(&mut app), []);
}
