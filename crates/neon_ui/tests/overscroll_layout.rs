//! The overscroll glow under Bevy's real UI layout: where it lands on the
//! screen, which camera draws it, and when it goes.

use bevy::{
    camera::{RenderTarget, RenderTargetInfo},
    prelude::*,
    ui::{ComputedUiTargetCamera, UiGlobalTransform},
};
use neon_ui::{
    NeonUiPlugin,
    overscroll::{Edge, Overscroll},
};

/// An app at scale 2 with an area 200 × 120 dp at (30, 50), held 80 dp past
/// `edge`, and its glow laid out.
fn pulled(edge: Edge) -> (App, Entity) {
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    let area = spawn_pulled(&mut app, edge);
    frames(&mut app);
    (app, area)
}

/// Spawns that area, not yet laid out.
fn spawn_pulled(app: &mut App, edge: Edge) -> Entity {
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
    app.world_mut().spawn((node, overscroll)).id()
}

/// Runs the frames a glow takes to show: it is placed, or moved, from its
/// area's last layout, so it is laid out in the frame after the area's.
fn frames(app: &mut App) {
    for _ in 0..2 {
        app.update();
    }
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

/// Another camera, its target at scale 3, that nothing is drawn by unless
/// it asks to be.
fn other_camera(app: &mut App) -> Entity {
    let mut camera = Camera {
        order: -1,
        ..default()
    };
    camera.computed.target_info = Some(RenderTargetInfo {
        physical_size: UVec2::new(1200, 900),
        scale_factor: 3.0,
    });
    app.world_mut().spawn((Camera2d, camera)).id()
}

/// The cameras the glows are drawn by.
fn drawn_by(app: &mut App) -> Vec<Option<Entity>> {
    let world = app.world_mut();
    world
        .query_filtered::<&ComputedUiTargetCamera, With<BackgroundGradient>>()
        .iter(world)
        .map(ComputedUiTargetCamera::get)
        .collect()
}

/// An area in another window, or another camera's part of one, glows there:
/// from the first frame the glow is laid out, and when the area moves to
/// another camera while it is lit. At scale 3 the area is at (90, 150) to
/// (690, 510) in physical pixels, and the glow 96 deep.
///
/// Wrong answers: leaving the glow, which is no child of the area, to the
/// default camera, which lights up another window; and giving it the area's
/// camera only as it is spawned.
#[test]
fn a_glow_is_drawn_by_its_areas_camera() {
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    let default = ui_testkit::one::<Camera>(&mut app);
    let other = other_camera(&mut app);
    let area = spawn_pulled(&mut app, Edge::Top);
    app.world_mut()
        .entity_mut(area)
        .insert(UiTargetCamera(other));
    let at_2 = Rect::new(60.0, 100.0, 460.0, 164.0);
    let at_3 = Rect::new(90.0, 150.0, 690.0, 246.0);

    frames(&mut app);
    assert_eq!(drawn_by(&mut app), [Some(other)]);
    assert_eq!(glows(&mut app), [at_3]);

    // Moved to the default camera, and back.
    for (camera, on_screen) in [(default, at_2), (other, at_3)] {
        app.world_mut()
            .entity_mut(area)
            .insert(UiTargetCamera(camera));
        frames(&mut app);
        assert_eq!(drawn_by(&mut app), [Some(camera)]);
        assert_eq!(glows(&mut app), [on_screen]);
    }
}

/// An area no camera draws has no glow either, though a drag still holds
/// it: here the one camera turns to a target off the screen, and is the
/// default for no UI then. The glow is back as soon as the area is drawn
/// again, by the camera that draws it now. The glow is placed before
/// layout from the camera its area was last drawn by, so each of these
/// shows the frame after the area's camera changes, as a move does.
///
/// Wrong answers: leaving the glow to the camera the area had, which would
/// draw it alone on the new target; and, once it has gone, never lighting
/// it again in the same pull.
#[test]
fn a_glow_shows_only_while_a_camera_draws_its_area() {
    let (mut app, area) = pulled(Edge::Top);
    let default = ui_testkit::one::<Camera>(&mut app);
    assert_eq!(drawn_by(&mut app), [Some(default)]);

    let off_screen = RenderTarget::None {
        size: UVec2::new(800, 600),
    };
    app.world_mut().entity_mut(default).insert(off_screen);
    frames(&mut app);
    let world = app.world();
    let area_camera = world.get::<ComputedUiTargetCamera>(area).unwrap().get();
    assert_eq!(area_camera, None, "nothing draws the area");
    assert_eq!(drawn_by(&mut app), []);

    let other = other_camera(&mut app);
    frames(&mut app);
    assert_eq!(drawn_by(&mut app), [Some(other)]);
    assert_eq!(glows(&mut app), [Rect::new(90.0, 150.0, 690.0, 246.0)]);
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
