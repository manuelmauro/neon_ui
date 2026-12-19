//! The overscroll glow under Bevy's real UI layout: where it lands on the
//! screen, what it is drawn over and clipped by, which camera draws it,
//! and when it goes.

use bevy::{
    camera::{NormalizedRenderTarget, RenderTarget, RenderTargetInfo},
    ecs::schedule::ScheduleBuildSettings,
    picking::{
        hover::HoverMap,
        pointer::{Location, PointerId, PointerLocation},
    },
    prelude::*,
    ui::{CalculatedClip, ComputedUiTargetCamera, ContentSize, UiGlobalTransform, UiStack},
    window::PrimaryWindow,
};
use headless_ui::schedule::UiPhase;
use neon_ui::{
    NeonUiPlugin,
    anim::{AfterFade, FadeOut},
    containers::MODAL_Z,
    headless::DROPDOWN_Z,
    overscroll::{Edge, EdgeGlow, Overscroll, OverscrollGlow},
};

/// An app at scale 2 with an area 200 × 120 dp at (30, 50), held 80 dp past
/// `edge`, and its glow laid out: a glow shows in the frame its edge
/// lights.
fn pulled(edge: Edge) -> (App, Entity) {
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    let area = spawn_area(&mut app, edge, area_node(200.0, 120.0));
    app.update();
    (app, area)
}

/// An area's box: `width` × `height` dp at (30, 50).
fn area_node(width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(30),
        top: px(50),
        width: px(width),
        height: px(height),
        ..default()
    }
}

/// Spawns an area in `node`, held 80 dp past `edge`, not yet laid out,
/// with content that takes no room: an area with nothing in it is not lit.
fn spawn_area(app: &mut App, edge: Edge, node: Node) -> Entity {
    let area = spawn_empty_area(app, edge, node);
    app.world_mut().spawn((Node::default(), ChildOf(area)));
    area
}

/// Spawns an area in `node`, held 80 dp past `edge`, with nothing in it.
fn spawn_empty_area(app: &mut App, edge: Edge, node: Node) -> Entity {
    let mut overscroll = Overscroll::default();
    overscroll.set(edge, 80.0);
    app.world_mut().spawn((node, overscroll)).id()
}

/// Spawns the area of [`pulled`], not yet laid out.
fn spawn_pulled(app: &mut App, edge: Edge) -> Entity {
    spawn_area(app, edge, area_node(200.0, 120.0))
}

/// Where each glow is on the screen, in physical pixels.
fn glows(app: &mut App) -> Vec<Rect> {
    let world = app.world_mut();
    world
        .query_filtered::<(&ComputedNode, &UiGlobalTransform), With<EdgeGlow>>()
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

/// An area shrunk while it glows, too short or too narrow for two whole
/// glows, has those of opposite edges meet in the middle: 300 × 40 dp, or
/// 40 × 200, at (60, 100) in physical pixels.
///
/// Wrong answers: a glow as deep whatever the area, which would lie over
/// the one across from it, or reach out of the area; and one sized to the
/// area as the glow is made, which keeps the first size.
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
        let (mut app, area) = pulled(edge);
        let shrunk = area_node(width, height);
        app.world_mut().entity_mut(area).insert(shrunk);
        app.update();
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

/// The camera each glow is drawn by.
fn drawn_by(app: &mut App) -> Vec<Option<Entity>> {
    let world = app.world_mut();
    world
        .query_filtered::<&ComputedUiTargetCamera, With<EdgeGlow>>()
        .iter(world)
        .map(ComputedUiTargetCamera::get)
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
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    let default = ui_testkit::one::<Camera>(&mut app);
    let other = other_camera(&mut app);
    let area = spawn_pulled(&mut app, Edge::Top);
    app.world_mut()
        .entity_mut(area)
        .insert(UiTargetCamera(other));
    let at_2 = Rect::new(60.0, 100.0, 460.0, 164.0);
    let at_3 = Rect::new(90.0, 150.0, 690.0, 246.0);

    app.update();
    assert_eq!(drawn_by(&mut app), [Some(other)]);
    assert_eq!(glows(&mut app), [at_3]);

    // Moved to the default camera, and back.
    for (camera, on_screen) in [(default, at_2), (other, at_3)] {
        app.world_mut()
            .entity_mut(area)
            .insert(UiTargetCamera(camera));
        app.update();
        assert_eq!(drawn_by(&mut app), [Some(camera)]);
        assert_eq!(glows(&mut app), [on_screen]);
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
    ui_testkit::one::<EdgeGlow>(app)
}

/// Where `entity` is in the order the UI is drawn in, back to front.
fn drawn_at(app: &App, entity: Entity) -> usize {
    let stack = app.world().resource::<UiStack>();
    stack.uinodes.iter().position(|&e| e == entity).unwrap()
}

/// An area in a modal, or in a dropdown's popup, glows over that layer: over
/// the area, over a row added to it after the glow and raised high within
/// it (`ZIndex(1000)`), and under a layer above.
///
/// Wrong answers: a glow at a fixed height of its own, which goes under any
/// layer higher than it; a glow drawn in the area's layer but in the order
/// it was added, which a later row covers; and one raised a little in its
/// area, which a raised row, such as a sticky header, covers.
#[test]
fn a_glow_is_drawn_over_the_layer_its_area_is_in() {
    for z in [MODAL_Z, DROPDOWN_Z] {
        let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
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
        app.update();
        let row = (Node::default(), ZIndex(1000), ChildOf(area));
        let row = app.world_mut().spawn(row).id();
        app.update();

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
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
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
    let node = Node {
        left: px(0),
        top: px(0),
        ..area_node(200.0, 120.0)
    };
    let area = spawn_area(&mut app, Edge::Bottom, node);
    app.world_mut().entity_mut(area).insert(ChildOf(parent));
    app.update();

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
/// area scrolled to its end, 480 dp down 600, still glows at its bottom;
/// scrolled 600 dp along 800, at its right.
///
/// Wrong answers: a glow among the area's content, scrolled with it; and
/// one held still on one axis only.
#[test]
fn a_glow_stays_on_its_edge_as_its_area_scrolls() {
    for (edge, direction, overflow, content, at_end, on_screen) in [
        (
            Edge::Bottom,
            FlexDirection::Column,
            Overflow::scroll_y(),
            Vec2::new(200.0, 600.0),
            Vec2::new(0.0, 480.0),
            Rect::new(60.0, 276.0, 460.0, 340.0),
        ),
        (
            Edge::Right,
            FlexDirection::Row,
            Overflow::scroll_x(),
            Vec2::new(800.0, 120.0),
            Vec2::new(600.0, 0.0),
            Rect::new(396.0, 100.0, 460.0, 340.0),
        ),
    ] {
        let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
        let node = Node {
            flex_direction: direction,
            overflow,
            ..area_node(200.0, 120.0)
        };
        let area = spawn_area(&mut app, edge, node);
        app.world_mut()
            .entity_mut(area)
            .insert(ScrollPosition(at_end));
        let content_node = Node {
            width: px(content.x),
            height: px(content.y),
            flex_shrink: 0.0,
            ..default()
        };
        app.world_mut().spawn((content_node, ChildOf(area)));
        app.update();

        assert_eq!(glows(&mut app), [on_screen], "{edge:?}");
        let scrolled = app.world().get::<ComputedNode>(area).unwrap().content_size;
        assert_eq!(
            scrolled,
            content * 2.0,
            "the glow adds nothing to scroll through, {edge:?}"
        );
    }
}

/// A glow lights what the area shows its content in, inside its border:
/// with a 4 dp border and 6 dp of padding, that is (34, 54) to (226, 166)
/// in dp, (68, 108) to (452, 332) in physical pixels, and each glow lies
/// along its edge of it.
///
/// Wrong answers: a glow over the border, which the area's own clip cuts
/// off when it scrolls; and one inside the padding, short of the edge, as
/// a glow left where the area's content starts is.
#[test]
fn a_glow_lights_the_inside_of_its_areas_border() {
    for (edge, on_screen) in [
        (Edge::Left, Rect::new(68.0, 108.0, 132.0, 332.0)),
        (Edge::Top, Rect::new(68.0, 108.0, 452.0, 172.0)),
        (Edge::Right, Rect::new(388.0, 108.0, 452.0, 332.0)),
        (Edge::Bottom, Rect::new(68.0, 268.0, 452.0, 332.0)),
    ] {
        let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
        let node = Node {
            border: UiRect::all(px(4)),
            padding: UiRect::all(px(6)),
            ..area_node(200.0, 120.0)
        };
        spawn_area(&mut app, edge, node);
        app.update();
        assert_eq!(glows(&mut app), [on_screen], "{edge:?}");
    }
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

/// An area to take away, and the frames to go before it is: none once it
/// has been.
#[derive(Resource)]
struct Doomed {
    area: Entity,
    in_frames: Option<u32>,
}

fn despawn_doomed(mut doomed: ResMut<Doomed>, mut commands: Commands) {
    doomed.in_frames = match doomed.in_frames {
        Some(0) => {
            commands.entity(doomed.area).despawn();
            None
        }
        later => later.map(|frames| frames - 1),
    };
}

/// An app whose `area` is taken away `frame` frames on, by something that
/// runs before the glows: its despawn is queued before the glows' work,
/// and both are applied together after, the despawn first. No glow is
/// left in any frame after the area has gone.
///
/// With `PostUpdate`'s sync points off, the glows' commands are applied
/// only at the end of `PostUpdate`, after layout, so in this app a glow is
/// laid out a frame late. Assert here only whether a glow is there, never
/// where it lies.
fn doomed_app(frame: u32, area: impl FnOnce(&mut App) -> Entity) -> (App, Entity) {
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    app.edit_schedule(PostUpdate, |schedule| {
        schedule.set_build_settings(ScheduleBuildSettings {
            auto_insert_apply_deferred: false,
            ..default()
        });
    })
    .add_systems(PostUpdate, despawn_doomed.before(UiPhase::Structure));
    let area = area(&mut app);
    app.insert_resource(Doomed {
        area,
        in_frames: Some(frame),
    });
    for at in 0..8 {
        app.update();
        if app.world().get_entity(area).is_err() {
            assert_eq!(glows(&mut app), [], "frame {at}, gone in frame {frame}");
        }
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
    app.update();
    assert_eq!(glows(&mut app), []);

    let mut bottom = Overscroll::default();
    bottom.set(Edge::Bottom, 80.0);
    app.world_mut().entity_mut(area).insert(bottom);
    app.update();
    assert_eq!(glows(&mut app), [Rect::new(60.0, 276.0, 460.0, 340.0)]);
}

/// A lit area cloned 130 dp lower, with what is in it, glows on its own,
/// and keeps glowing when the first goes.
///
/// Wrong answer: a clone sharing the first area's glow, which is drawn on
/// one of them only, and goes with the first.
#[test]
fn a_cloned_area_glows_on_its_own() {
    let (mut app, area) = pulled(Edge::Top);
    let clone = app
        .world_mut()
        .entity_mut(area)
        .clone_and_spawn_with_opt_out(|builder| {
            builder.linked_cloning(true);
        });
    let lower = Node {
        top: px(180),
        ..area_node(200.0, 120.0)
    };
    app.world_mut().entity_mut(clone).insert(lower);
    app.update();
    let first = Rect::new(60.0, 100.0, 460.0, 164.0);
    let second = Rect::new(60.0, 360.0, 460.0, 424.0);
    let mut lit = glows(&mut app);
    lit.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
    assert_eq!(lit, [first, second]);

    app.world_mut().despawn(area);
    app.update();
    assert_eq!(glows(&mut app), [second]);
}

/// The light at the middle of the one glow's edge.
fn light(app: &mut App) -> Color {
    let glow = glow(app);
    let fill = app.world().get::<BackgroundGradient>(glow).unwrap();
    let Gradient::Radial(light) = &fill.0[0] else {
        panic!("a radial light")
    };
    light.stops[0].color
}

/// A glow is as bright as its edge is lit, frame after frame, in the glow
/// colour: brighter as the pull goes on, dimmer as it fades, and in a new
/// colour once the colour changes.
///
/// Wrong answer: a glow painted once, as it is made.
#[test]
fn a_glow_shines_as_lit_as_its_edge() {
    let (mut app, area) = pulled(Edge::Top);
    let mut last = Color::NONE;
    let mut shines = |app: &mut App, why: &str| {
        let lit = app.world().get::<Overscroll>(area).unwrap().glow(Edge::Top);
        let colour = app.world().resource::<OverscrollGlow>().0;
        let light = light(app);
        assert_eq!(light, colour.with_alpha(0.9 * lit), "{why}");
        assert_ne!(light, last, "{why}: changed");
        last = light;
    };
    shines(&mut app, "pulled");

    let mut overscroll = app.world_mut().get_mut::<Overscroll>(area).unwrap();
    overscroll.set(Edge::Top, 300.0);
    app.update();
    shines(&mut app, "pulled further");

    let mut overscroll = app.world_mut().get_mut::<Overscroll>(area).unwrap();
    overscroll.release();
    for _ in 0..5 {
        app.update();
    }
    shines(&mut app, "fading");

    app.insert_resource(OverscrollGlow(Color::srgb(1.0, 0.0, 0.0)));
    app.update();
    shines(&mut app, "recoloured");
}

/// The glow colour a game's system sets next, once.
#[derive(Resource, Default)]
struct Recolour(Option<Color>);

fn recolour(mut next: ResMut<Recolour>, mut glow: ResMut<OverscrollGlow>) {
    if let Some(colour) = next.0.take() {
        glow.0 = colour;
    }
}

/// A glow colour a game sets in `Update` after the kits' `Looks`, as a
/// game that reads or follows what the kits did is told to, shines in
/// that frame. With `a_glow_shines_as_lit_as_its_edge`, it pins the glows
/// to `UiPhase::Structure`, whatever order the executor picks.
///
/// Wrong answer: painting the glows in `Looks`, where a kit lights the
/// colour too; the game's colour then shows a frame late.
#[test]
fn a_glow_shines_in_a_colour_set_after_the_looks() {
    let (mut app, _) = pulled(Edge::Top);
    app.init_resource::<Recolour>()
        .add_systems(Update, recolour.after(UiPhase::Looks));
    app.update();
    let red = Color::srgb(1.0, 0.0, 0.0);
    app.world_mut().resource_mut::<Recolour>().0 = Some(red);
    app.update();
    let light = light(&mut app);
    assert_eq!(light, red.with_alpha(light.alpha()));
}

/// A pointer over a row under a lit glow is over the row: the glow lets it
/// through.
///
/// Wrong answer: a glow that takes the pointer, as a node does unless told
/// otherwise, so that a row at the edge can't be pressed while it glows,
/// nor for as long as the glow fades.
#[test]
fn a_glow_lets_the_pointer_through() {
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    let area = spawn_pulled(&mut app, Edge::Top);
    let row = Node {
        width: percent(100),
        height: px(40),
        ..default()
    };
    let row = app.world_mut().spawn((row, ChildOf(area))).id();
    app.update();

    let window = ui_testkit::one::<PrimaryWindow>(&mut app);
    let camera = ui_testkit::one::<Camera>(&mut app);
    let target = app.world().get::<RenderTarget>(camera).unwrap();
    let target: NormalizedRenderTarget = target.normalize(Some(window)).unwrap();
    // 10 dp into the area: on the row, and on the glow over it.
    let location = Location {
        target,
        position: Vec2::new(100.0, 60.0),
    };
    let world = app.world_mut();
    let mouse = world
        .query::<(Entity, &PointerId)>()
        .iter(world)
        .find_map(|(entity, id)| id.is_mouse().then_some(entity))
        .unwrap();
    world
        .entity_mut(mouse)
        .insert(PointerLocation::new(location));
    // Two frames: a glow in the way shows in the hover map only in the
    // second, a frame after the row.
    app.update();
    app.update();

    let glow = glow(&mut app);
    let hovered = &app.world().resource::<HoverMap>()[&PointerId::Mouse];
    assert!(!hovered.contains_key(&glow), "not the glow");
    assert!(hovered.contains_key(&row), "the row");
}

/// An area lit along its top that is given another area's children, top
/// glow and all, as a list's rows are moved to another, still glows there
/// once: the glow it is given goes, as it has its own. The area they were
/// taken from, now with nothing in it, has none.
///
/// Wrong answer: keeping every glow found on a lit edge, so that two are
/// drawn over each other, twice as bright.
#[test]
fn an_edge_glows_once_whatever_an_area_is_given() {
    let (mut app, first) = pulled(Edge::Top);
    let second = spawn_area(&mut app, Edge::Top, area_node(200.0, 120.0));
    app.update();
    let rows = app.world().get::<Children>(first).unwrap().to_vec();
    app.world_mut().entity_mut(second).add_children(&rows);
    assert_eq!(glows_in(&mut app, second), 2, "given a second top glow");

    app.update();
    assert_eq!(glows_in(&mut app, second), 1);
    assert_eq!(glows_in(&mut app, first), 0);
}

/// How many glows `area` has.
fn glows_in(app: &mut App, area: Entity) -> usize {
    let world = app.world_mut();
    world
        .query_filtered::<&ChildOf, With<EdgeGlow>>()
        .iter(world)
        .filter(|glow| glow.parent() == area)
        .count()
}

/// A glow out of any area goes: one its area lets go of with the rest of
/// its children, as a list does to rebuild its rows (the area, given new
/// ones, glows anew), and one in an area whose [`Overscroll`] is taken
/// away.
///
/// Wrong answer: walking only the areas' children, which leaves the glow
/// let go of lit for good, at the corner of the screen as a root of its
/// own, and the other in the area that is no longer one.
#[test]
fn a_glow_out_of_an_area_goes() {
    let (mut app, area) = pulled(Edge::Top);
    let rebuilt = (Node::default(), ChildOf(area));
    app.world_mut().entity_mut(area).detach_all_children();
    app.world_mut().spawn(rebuilt);
    app.update();
    assert_eq!(glows(&mut app).len(), 1, "a new glow in the area");
    assert_eq!(glows_in(&mut app, area), 1);

    app.world_mut().entity_mut(area).remove::<Overscroll>();
    app.update();
    assert_eq!(glows(&mut app), []);
}

/// An area with nothing in it, such as a text or an image alone, sized by
/// what it holds (here 400 × 240 physical pixels), is not lit: a glow
/// would be its one child, and Bevy lays out a node that has children by
/// them, not by its own measure, so it would lose its size as it glows. A
/// child that is not a UI node is not laid out, and changes nothing. Given
/// a row, 200 × 120 dp, it is lit, and keeps its size.
///
/// Wrong answers: lighting every area, so that a text or an image alone
/// shrinks to nothing; and lighting none that measures itself, though a
/// node with children is laid out by them, glow or not.
#[test]
fn an_area_with_nothing_in_it_is_not_lit() {
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    let node = Node {
        position_type: PositionType::Absolute,
        left: px(30),
        top: px(50),
        ..default()
    };
    let area = spawn_empty_area(&mut app, Edge::Top, node);
    let measured = ContentSize::fixed_size(Vec2::new(400.0, 240.0));
    app.world_mut().entity_mut(area).insert(measured);
    app.world_mut().spawn(ChildOf(area));
    let size = |app: &App| app.world().get::<ComputedNode>(area).unwrap().size();
    for _ in 0..2 {
        app.update();
        assert_eq!(size(&app), Vec2::new(400.0, 240.0));
        assert_eq!(glows(&mut app), [], "nothing in it");
    }

    let row = Node {
        width: px(200),
        height: px(120),
        ..default()
    };
    let row = app.world_mut().spawn((row, ChildOf(area))).id();
    app.update();
    assert_eq!(size(&app), Vec2::new(400.0, 240.0));
    assert_eq!(glows(&mut app), [Rect::new(60.0, 100.0, 460.0, 164.0)]);

    // Its row taken away while it glows, its glow goes too.
    app.world_mut().despawn(row);
    app.update();
    assert_eq!(size(&app), Vec2::new(400.0, 240.0));
    assert_eq!(glows(&mut app), []);
}

/// A glow in an area fading out, as a modal or a popup does as it closes,
/// fades with it, as much as the area's own fill: half way, and gone at
/// the end.
///
/// Wrong answer: a glow painted at full strength after the fade has
/// dimmed it, which outlives the fading layer it is in.
#[test]
fn a_glow_fades_with_its_area() {
    let (mut app, area) = pulled(Edge::Top);
    let fill = BackgroundColor(Color::WHITE);
    let fade = FadeOut::new(0.5, AfterFade::Stay);
    app.world_mut().entity_mut(area).insert((fill, fade));
    let faded = |app: &mut App| {
        let left = app.world().get::<BackgroundColor>(area).unwrap().0.alpha();
        let lit = app.world().get::<Overscroll>(area).unwrap().glow(Edge::Top);
        assert_eq!(light(app).alpha(), 0.9 * lit * left, "as faded as its area");
        left
    };
    for _ in 0..15 {
        app.update();
    }
    let left = faded(&mut app);
    assert!(left > 0.0 && left < 1.0, "half way: {left}");
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(faded(&mut app), 0.0, "gone");
}
