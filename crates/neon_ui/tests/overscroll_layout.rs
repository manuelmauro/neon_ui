//! The overscroll glow under Bevy's real UI layout: where it lands on the
//! screen, what it is drawn over and clipped by, which camera draws it,
//! and when it goes.

mod support;

use bevy::{
    camera::{RenderTarget, RenderTargetInfo},
    ecs::schedule::ScheduleBuildSettings,
    prelude::*,
    ui::{CalculatedClip, ComputedUiTargetCamera, UiGlobalTransform, UiStack, UiSystems},
};
use neon_ui::{
    NeonUiPlugin,
    containers::MODAL_Z,
    headless::DROPDOWN_Z,
    overscroll::{Edge, Overscroll},
};

/// An app at scale 2 with an area 200 × 120 dp at (30, 50), held 80 dp past
/// `edge`, and its glow laid out.
fn pulled(edge: Edge) -> (App, Entity) {
    let mut app = support::layout_app(400, 300, NeonUiPlugin);
    let area = spawn_pulled(&mut app, edge);
    frames(&mut app);
    (app, area)
}

/// Spawns that area, not yet laid out.
fn spawn_pulled(app: &mut App, edge: Edge) -> Entity {
    spawn_sized(app, edge, 200.0, 120.0)
}

/// Spawns an area `width` × `height` dp at (30, 50), held 80 dp past `edge`.
fn spawn_sized(app: &mut App, edge: Edge, width: f32, height: f32) -> Entity {
    let mut overscroll = Overscroll::default();
    overscroll.set(edge, 80.0);
    let node = Node {
        position_type: PositionType::Absolute,
        left: px(30),
        top: px(50),
        width: px(width),
        height: px(height),
        ..default()
    };
    app.world_mut().spawn((node, overscroll)).id()
}

/// Runs the frames a glow takes to show, and to follow a change to its
/// area: it is made in the frame its edge lights, and laid out with the
/// area.
fn frames(app: &mut App) {
    app.update();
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
/// 64 deep: it lies along its edge, out of the area's flow.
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

/// In an area too short or too narrow for two whole glows, those of
/// opposite edges meet in the middle: 300 × 40 dp, or 40 × 200, at
/// (60, 100) in physical pixels.
///
/// Wrong answer: a glow as deep whatever the area, which would lie over
/// the one across from it, or reach out of the area.
#[test]
fn opposite_glows_meet_in_the_middle_of_a_small_area() {
    for (edge, width, height, on_screen) in [
        (Edge::Top, 300.0, 40.0, Rect::new(60.0, 100.0, 660.0, 140.0)),
        (
            Edge::Bottom,
            300.0,
            40.0,
            Rect::new(60.0, 140.0, 660.0, 180.0),
        ),
        (
            Edge::Left,
            40.0,
            200.0,
            Rect::new(60.0, 100.0, 100.0, 500.0),
        ),
        (
            Edge::Right,
            40.0,
            200.0,
            Rect::new(100.0, 100.0, 140.0, 500.0),
        ),
    ] {
        let mut app = support::layout_app(400, 300, NeonUiPlugin);
        spawn_sized(&mut app, edge, width, height);
        frames(&mut app);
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

/// The cameras the glows are drawn by; a glow no camera draws is not
/// counted, as nothing shows it.
fn drawn_by(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    world
        .query_filtered::<&ComputedUiTargetCamera, With<BackgroundGradient>>()
        .iter(world)
        .filter_map(ComputedUiTargetCamera::get)
        .collect()
}

/// An area in another window, or another camera's part of one, glows there:
/// from the first frame the glow is laid out, and when the area moves to
/// another camera while it is lit. At scale 3 the area is at (90, 150) to
/// (690, 510) in physical pixels, and the glow 96 deep.
///
/// Wrong answers: leaving the glow to the default camera, which lights up
/// another window; and giving it the area's camera only as it is made.
#[test]
fn a_glow_is_drawn_by_its_areas_camera() {
    let mut app = support::layout_app(400, 300, NeonUiPlugin);
    let default = support::one::<Camera>(&mut app);
    let other = other_camera(&mut app);
    let area = spawn_pulled(&mut app, Edge::Top);
    app.world_mut()
        .entity_mut(area)
        .insert(UiTargetCamera(other));
    let at_2 = Rect::new(60.0, 100.0, 460.0, 164.0);
    let at_3 = Rect::new(90.0, 150.0, 690.0, 246.0);

    frames(&mut app);
    assert_eq!(drawn_by(&mut app), [other]);
    assert_eq!(glows(&mut app), [at_3]);

    // Moved to the default camera, and back.
    for (camera, on_screen) in [(default, at_2), (other, at_3)] {
        app.world_mut()
            .entity_mut(area)
            .insert(UiTargetCamera(camera));
        frames(&mut app);
        assert_eq!(drawn_by(&mut app), [camera]);
        assert_eq!(glows(&mut app), [on_screen]);
    }
}

/// An area no camera draws has no glow either, though a drag still holds
/// it: here the one camera turns to a target off the screen, and is the
/// default for no UI then. The glow is back as soon as the area is drawn
/// again, by the camera that draws it now.
///
/// Wrong answers: leaving the glow to the camera the area had, which would
/// draw it alone on the new target; and, once it has gone, never lighting
/// it again in the same pull.
#[test]
fn a_glow_shows_only_while_a_camera_draws_its_area() {
    let (mut app, area) = pulled(Edge::Top);
    let default = support::one::<Camera>(&mut app);
    assert_eq!(drawn_by(&mut app), [default]);

    let off_screen = RenderTarget::None {
        size: UVec2::new(800, 600),
    };
    app.world_mut().entity_mut(default).insert(off_screen);
    app.update();
    let world = app.world();
    let area_camera = world.get::<ComputedUiTargetCamera>(area).unwrap().get();
    assert_eq!(area_camera, None, "nothing draws the area");
    assert_eq!(drawn_by(&mut app), []);

    let other = other_camera(&mut app);
    frames(&mut app);
    assert_eq!(drawn_by(&mut app), [other]);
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

/// Wrong answer: leaving the glow lit on the screen for good.
#[test]
fn an_area_takes_its_glow_with_it() {
    let (mut app, area) = pulled(Edge::Top);
    assert_eq!(glows(&mut app).len(), 1);
    app.world_mut().despawn(area);
    app.update();
    assert_eq!(glows(&mut app), []);
}

/// The one glow.
fn glow(app: &mut App) -> Entity {
    support::one::<BackgroundGradient>(app)
}

/// Where `entity` is in the order the UI is drawn in, back to front.
fn drawn_at(app: &App, entity: Entity) -> usize {
    let stack = app.world().resource::<UiStack>();
    stack.uinodes.iter().position(|&e| e == entity).unwrap()
}

/// An area in a modal, or in a dropdown's popup, glows over that layer: over
/// the area, over a row added to it after the glow, and under a layer above.
///
/// Wrong answers: a glow at a fixed height of its own, which goes under any
/// layer higher than it; a glow drawn in the area's layer but in the order
/// it was added, which a later row covers.
#[test]
fn a_glow_is_drawn_over_the_layer_its_area_is_in() {
    for z in [MODAL_Z, DROPDOWN_Z] {
        let mut app = support::layout_app(400, 300, NeonUiPlugin);
        let layer = app
            .world_mut()
            .spawn((Node::default(), GlobalZIndex(z)))
            .id();
        let area = spawn_pulled(&mut app, Edge::Top);
        app.world_mut().entity_mut(area).insert(ChildOf(layer));
        let above = app
            .world_mut()
            .spawn((Node::default(), GlobalZIndex(z + 1)))
            .id();
        frames(&mut app);
        let row = app.world_mut().spawn((Node::default(), ChildOf(area))).id();
        frames(&mut app);

        let glow = glow(&mut app);
        let at = drawn_at(&app, glow);
        assert!(drawn_at(&app, area) < at, "over its area, at {z}");
        assert!(drawn_at(&app, row) < at, "over the row, at {z}");
        assert!(at < drawn_at(&app, above), "under the layer above, at {z}");
    }
}

/// An area half out of a clipping parent glows only where it shows: the
/// parent is 100 dp square at (30, 50), (60, 100) to (260, 300) in
/// physical pixels, and the area's bottom glow (60, 276) to (460, 340).
///
/// Wrong answer: a glow clipped by nothing, lit over whatever is beside
/// the parent.
#[test]
fn a_glow_is_clipped_with_its_area() {
    let mut app = support::layout_app(400, 300, NeonUiPlugin);
    let parent = app
        .world_mut()
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: px(30),
            top: px(50),
            width: px(100),
            height: px(100),
            overflow: Overflow::clip(),
            ..default()
        })
        .id();
    let area = spawn_pulled(&mut app, Edge::Bottom);
    let mut node = app.world().get::<Node>(area).unwrap().clone();
    (node.left, node.top) = (px(0), px(0));
    app.world_mut()
        .entity_mut(area)
        .insert((node, ChildOf(parent)));
    frames(&mut app);

    let glow = glow(&mut app);
    assert_eq!(glows(&mut app), [Rect::new(60.0, 276.0, 460.0, 340.0)]);
    let clip = app.world().get::<CalculatedClip>(glow).expect("clipped");
    assert!(clip.contains_point(Vec2::new(100.0, 290.0)), "inside both");
    assert!(
        !clip.contains_point(Vec2::new(300.0, 290.0)),
        "beside the parent"
    );
}

/// A scrolled area's glow stays on the area's edge, not on its content: the
/// area scrolled to its end, 480 dp down 600, still glows at its bottom.
///
/// Wrong answer: a glow among the area's content, scrolled with it.
#[test]
fn a_glow_stays_on_its_edge_as_its_area_scrolls() {
    let mut app = support::layout_app(400, 300, NeonUiPlugin);
    let area = spawn_pulled(&mut app, Edge::Bottom);
    app.world_mut().entity_mut(area).insert((
        Node {
            position_type: PositionType::Absolute,
            left: px(30),
            top: px(50),
            width: px(200),
            height: px(120),
            flex_direction: FlexDirection::Column,
            overflow: Overflow::scroll_y(),
            ..default()
        },
        ScrollPosition(Vec2::new(0.0, 480.0)),
    ));
    let content = Node {
        height: px(600),
        flex_shrink: 0.0,
        ..default()
    };
    app.world_mut().spawn((content, ChildOf(area)));
    frames(&mut app);

    assert_eq!(glows(&mut app), [Rect::new(60.0, 276.0, 460.0, 340.0)]);
    let scrolled = app.world().get::<ComputedNode>(area).unwrap().content_size;
    assert_eq!(
        scrolled.y, 1200.0,
        "the glow adds nothing to scroll through"
    );
}

/// A glow lights what the area shows its content in, inside its border:
/// with a 4 dp border and 6 dp of padding, the top glow is (34, 54) to
/// (226, 86) in dp, (68, 108) to (452, 172) in physical pixels.
///
/// Wrong answers: a glow over the border, which the area's own clip cuts
/// off when it scrolls, and one inside the padding, short of the edge.
#[test]
fn a_glow_lights_the_inside_of_its_areas_border() {
    let mut app = support::layout_app(400, 300, NeonUiPlugin);
    let area = spawn_pulled(&mut app, Edge::Top);
    let mut node = app.world().get::<Node>(area).unwrap().clone();
    node.border = UiRect::all(px(4));
    node.padding = UiRect::all(px(6));
    app.world_mut().entity_mut(area).insert(node);
    frames(&mut app);

    assert_eq!(glows(&mut app), [Rect::new(68.0, 108.0, 452.0, 172.0)]);
}

/// Steady and lit, a glow is left alone: nothing about it is laid out again
/// frame after frame.
///
/// Wrong answer: placing the glow anew every frame, which lays the UI out
/// again for as long as it is lit.
#[test]
fn a_steady_glow_is_not_laid_out_again() {
    let (mut app, _) = pulled(Edge::Top);
    let glow = glow(&mut app);
    let placed = |app: &App| {
        app.world()
            .entity(glow)
            .get_ref::<Node>()
            .unwrap()
            .last_changed()
    };
    let before = placed(&app);
    app.update();
    assert_eq!(placed(&app), before);
}

/// The frames to go before an area is taken away.
#[derive(Resource)]
struct Doomed(Entity, u32);

fn despawn_doomed(mut doomed: ResMut<Doomed>, mut commands: Commands) {
    if doomed.1 == 0 {
        commands.entity(doomed.0).try_despawn();
    }
    doomed.1 = doomed.1.wrapping_sub(1);
}

/// An app whose `area` is taken away `frame` frames on, by something that
/// runs alongside the glow, unordered: its despawn is queued before the
/// glow's work, and both are applied together after, the despawn first.
fn doomed_app(frame: u32, area: impl FnOnce(&mut App) -> Entity) -> (App, Entity) {
    let mut app = support::layout_app(400, 300, NeonUiPlugin);
    app.edit_schedule(PostUpdate, |schedule| {
        schedule.set_build_settings(ScheduleBuildSettings {
            auto_insert_apply_deferred: false,
            ..default()
        });
    })
    .add_systems(PostUpdate, despawn_doomed.before(UiSystems::Layout));
    let area = area(&mut app);
    app.insert_resource(Doomed(area, frame));
    for _ in 0..8 {
        app.update();
    }
    assert!(app.world().get_entity(area).is_err(), "gone");
    (app, area)
}

/// An area taken away in the frame its glow first lights takes the glow
/// with it, whichever frame that is.
///
/// Wrong answer: a glow put in place after its area has gone, left lit on
/// the screen for good.
#[test]
fn an_area_gone_as_it_lights_leaves_no_glow() {
    for frame in 0..6 {
        let (mut app, _) = doomed_app(frame, |app| spawn_pulled(app, Edge::Top));
        assert_eq!(glows(&mut app), [], "gone in frame {frame}");
    }
}

/// An area whose [`Overscroll`] is put back with another glows only as the
/// new one says.
///
/// Wrong answer: forgetting the glows the old one drew, left lit for good.
#[test]
fn a_replaced_overscroll_takes_its_glow_with_it() {
    let (mut app, area) = pulled(Edge::Top);
    app.world_mut()
        .entity_mut(area)
        .insert(Overscroll::default());
    frames(&mut app);
    assert_eq!(glows(&mut app), []);

    let mut bottom = Overscroll::default();
    bottom.set(Edge::Bottom, 80.0);
    app.world_mut().entity_mut(area).insert(bottom);
    frames(&mut app);
    assert_eq!(glows(&mut app), [Rect::new(60.0, 276.0, 460.0, 340.0)]);
}

/// A lit area cloned 130 dp lower glows on its own, and keeps glowing when
/// the first goes.
///
/// Wrong answer: a clone sharing the first area's glow, which is drawn on
/// one of them only, and goes with the first.
#[test]
fn a_cloned_area_glows_on_its_own() {
    let (mut app, area) = pulled(Edge::Top);
    let clone = app.world_mut().entity_mut(area).clone_and_spawn();
    let mut node = app.world().get::<Node>(area).unwrap().clone();
    node.top = px(180);
    app.world_mut().entity_mut(clone).insert(node);
    frames(&mut app);
    let first = Rect::new(60.0, 100.0, 460.0, 164.0);
    let second = Rect::new(60.0, 360.0, 460.0, 424.0);
    let mut lit = glows(&mut app);
    lit.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
    assert_eq!(lit, [first, second]);

    app.world_mut().despawn(area);
    frames(&mut app);
    assert_eq!(glows(&mut app), [second]);
}
