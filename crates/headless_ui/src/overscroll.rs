//! The glow at the end of a list: the feedback that a drag reached as far
//! as there is to go, as Android's edge effect gives it.
//!
//! A [`Scroll`](crate::scroll::Scroll) dragged past its top or
//! bottom, or a [`PageSwipe`](crate::headless::PageSwipe) swiped past its
//! first or last page (a [`Carousel`](crate::headless::Carousel)'s too),
//! lights the edge it was pulled toward, by how far the finger went past
//! it once the drag was the scroll's or the swipe's: the further
//! the pull, the brighter, though never past full. Letting go fades the
//! glow out.

use crate::schedule::UiPhase;
use bevy::{
    picking::Pickable,
    prelude::*,
    ui::{ComputedUiTargetCamera, UiGlobalTransform},
};

/// How deep the glow reaches into the area from its edge, in dp.
pub const GLOW_DEPTH: f32 = 32.0;
/// The pull, in dp, at which the glow is about two thirds lit.
const PULL_SCALE: f32 = 80.0;
/// How long a glow takes to fade once the drag lets go.
const FADE_SECONDS: f32 = 0.35;
/// How far a fling running into an edge pulls it, in seconds of its speed.
const ABSORB_SECONDS: f32 = 0.04;
/// Above the UI it lights, below modals.
const GLOW_Z: i32 = 5;

/// The colour edges glow in. A kit keeps it in step with its palette;
/// insert your own to change it.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default, PartialEq)]
pub struct OverscrollGlow(pub Color);

impl Default for OverscrollGlow {
    fn default() -> Self {
        Self(Color::WHITE)
    }
}

/// An edge of an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

impl Edge {
    const ALL: [Edge; 4] = [Edge::Left, Edge::Top, Edge::Right, Edge::Bottom];

    fn index(self) -> usize {
        self as usize
    }
}

/// How far a drag pulls an area past its edges, and how lit each edge
/// is. Scrolls and page swipes keep one; the kit draws it.
#[derive(Component, Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct Overscroll {
    /// The pull past each edge, in dp, while a drag holds it.
    pulled: [f32; 4],
    /// How lit each edge is, 0 to 1.
    glow: [f32; 4],
    /// Whether a drag is pulling.
    held: bool,
    /// The glow drawn at each lit edge.
    #[reflect(ignore)]
    nodes: [Option<Entity>; 4],
}

impl Overscroll {
    /// Pulls `edge` to `dp` past it (0: not at all), as a drag holds it.
    pub fn set(&mut self, edge: Edge, dp: f32) {
        self.held = true;
        self.pulled[edge.index()] = dp.max(0.0);
    }

    /// Moves a scroll at `position`, within `0..=max`, `by` dp. Past the
    /// ends, the drag pulls the `start` or `end` edge rather than moving
    /// on; moving back first takes the pull away. Returns the new
    /// position.
    pub fn scroll(&mut self, position: f32, max: f32, by: f32, start: Edge, end: Edge) -> f32 {
        self.held = true;
        let mut by = by;
        let start_pull = &mut self.pulled[start.index()];
        if *start_pull > 0.0 && by > 0.0 {
            let back = by.min(*start_pull);
            *start_pull -= back;
            by -= back;
        }
        let end_pull = &mut self.pulled[end.index()];
        if *end_pull > 0.0 && by < 0.0 {
            let back = (-by).min(*end_pull);
            *end_pull -= back;
            by += back;
        }
        let wanted = position + by;
        if max > 0.0 {
            if wanted < 0.0 {
                self.pulled[start.index()] -= wanted;
            } else if wanted > max {
                self.pulled[end.index()] += wanted - max;
            }
        }
        wanted.clamp(0.0, max.max(0.0))
    }

    /// A fling ran into `edge` at `speed` dp a second: the edge lights up
    /// as if pulled for [`ABSORB_SECONDS`] at that speed, and fades.
    pub fn absorb(&mut self, edge: Edge, speed: f32) {
        let i = edge.index();
        self.glow[i] = self.glow[i].max(lit(speed.abs() * ABSORB_SECONDS));
    }

    /// The drag let go: the glow fades.
    pub fn release(&mut self) {
        self.held = false;
        self.pulled = [0.0; 4];
    }

    /// The pull past `edge`, in dp.
    pub fn pulled(&self, edge: Edge) -> f32 {
        self.pulled[edge.index()]
    }

    /// How lit `edge` is, 0 to 1.
    pub fn glow(&self, edge: Edge) -> f32 {
        self.glow[edge.index()]
    }

    /// Lights each edge by its pull while held, and fades it after.
    fn advance(&mut self, seconds: f32) {
        for i in 0..4 {
            self.glow[i] = if self.held {
                lit(self.pulled[i])
            } else {
                (self.glow[i] - seconds / FADE_SECONDS).max(0.0)
            };
        }
    }
}

/// How lit an edge pulled `dp` past is: quickly at first, then less and
/// less, never past full.
fn lit(dp: f32) -> f32 {
    1.0 - (-dp.max(0.0) / PULL_SCALE).exp()
}

pub(crate) struct OverscrollPlugin;

impl Plugin for OverscrollPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OverscrollGlow>()
            .register_type::<OverscrollGlow>()
            .register_type::<Overscroll>()
            .add_observer(drop_glows)
            .add_systems(PostUpdate, glow_edges.in_set(UiPhase::Structure));
    }
}

/// A glow drawn over an edge of an [`Overscroll`] area.
#[derive(Component, Clone, Copy, Debug)]
struct EdgeGlow;

/// Lights, places and fades every area's edge glows, from the area's
/// size, place and camera as last laid out, before this frame's layout
/// lays the glows out.
fn glow_edges(
    time: Res<Time>,
    color: Res<OverscrollGlow>,
    mut areas: Query<(
        &mut Overscroll,
        &ComputedNode,
        &UiGlobalTransform,
        &ComputedUiTargetCamera,
    )>,
    mut glows: Query<(&mut Node, &mut BackgroundGradient, &mut UiTargetCamera), With<EdgeGlow>>,
    mut commands: Commands,
) {
    let seconds = time.delta_secs();
    for (mut overscroll, node, transform, camera) in &mut areas {
        if !overscroll.held && overscroll.glow == [0.0; 4] && overscroll.nodes == [None; 4] {
            // Nothing lit, and nothing drawn.
            continue;
        }
        overscroll.advance(seconds);
        let scale = node.inverse_scale_factor;
        let size = node.size() * scale;
        let corner = transform.translation * scale - size / 2.0;
        for edge in Edge::ALL {
            let i = edge.index();
            let glow = overscroll.glow[i];
            // An area no camera draws has no glow either.
            let Some(camera) = camera.get().filter(|_| glow > 0.0) else {
                if let Some(entity) = overscroll.nodes[i].take() {
                    commands.entity(entity).try_despawn();
                }
                continue;
            };
            // The glow is a root of its own, which the default camera would
            // draw wherever the area is.
            let drawn_by = UiTargetCamera(camera);
            let place = glow_node(edge, corner, size);
            let (Val::Px(width), Val::Px(height)) = (place.width, place.height) else {
                continue;
            };
            let gradient = glow_gradient(edge, color.0, glow, width, height);
            match overscroll.nodes[i].and_then(|e| glows.get_mut(e).ok()) {
                Some((mut node, mut fill, mut target)) => {
                    *node = place;
                    *fill = gradient;
                    *target = drawn_by;
                }
                None => {
                    let entity = commands
                        .spawn((
                            EdgeGlow,
                            place,
                            gradient,
                            drawn_by,
                            GlobalZIndex(GLOW_Z),
                            Pickable::IGNORE,
                        ))
                        .id();
                    overscroll.nodes[i] = Some(entity);
                }
            }
        }
    }
}

/// The glow's box along `edge` of the area at `corner`, `size` dp.
fn glow_node(edge: Edge, corner: Vec2, size: Vec2) -> Node {
    let depth = GLOW_DEPTH.min(size.x / 2.0).min(size.y / 2.0).max(0.0);
    let (left, top, width, height) = match edge {
        Edge::Left => (corner.x, corner.y, depth, size.y),
        Edge::Right => (corner.x + size.x - depth, corner.y, depth, size.y),
        Edge::Top => (corner.x, corner.y, size.x, depth),
        Edge::Bottom => (corner.x, corner.y + size.y - depth, size.x, depth),
    };
    Node {
        position_type: PositionType::Absolute,
        left: px(left),
        top: px(top),
        width: px(width),
        height: px(height),
        ..default()
    }
}

/// Light at the middle of the edge, fading into the area and toward the
/// edge's ends: a half ellipse over the glow's `width` × `height` box.
fn glow_gradient(
    edge: Edge,
    color: Color,
    glow: f32,
    width: f32,
    height: f32,
) -> BackgroundGradient {
    let stops = vec![
        ColorStop::new(color.with_alpha(0.9 * glow), percent(0)),
        ColorStop::new(color.with_alpha(0.35 * glow), percent(40)),
        ColorStop::new(color.with_alpha(0.0), percent(100)),
    ];
    let (position, rx, ry) = match edge {
        Edge::Left => (UiPosition::LEFT, width, height / 2.0),
        Edge::Right => (UiPosition::RIGHT, width, height / 2.0),
        Edge::Top => (UiPosition::TOP, width / 2.0, height),
        Edge::Bottom => (UiPosition::BOTTOM, width / 2.0, height),
    };
    BackgroundGradient::from(RadialGradient {
        position,
        shape: RadialGradientShape::Ellipse(px(rx), px(ry)),
        stops,
        ..default()
    })
}

/// An area going takes its glows with it.
fn drop_glows(remove: On<Remove<Overscroll>>, areas: Query<&Overscroll>, mut commands: Commands) {
    if let Ok(overscroll) = areas.get(remove.entity) {
        for entity in overscroll.nodes.iter().flatten() {
            commands.entity(*entity).try_despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scroll_pulls_past_its_ends_and_gives_the_pull_back_first() {
        let mut o = Overscroll::default();
        let (start, end) = (Edge::Top, Edge::Bottom);
        assert_eq!(o.scroll(10.0, 100.0, -30.0, start, end), 0.0);
        assert_eq!(o.pulled(start), 20.0, "past the top");
        assert_eq!(
            o.scroll(0.0, 100.0, 15.0, start, end),
            0.0,
            "the pull first"
        );
        assert_eq!(o.pulled(start), 5.0);
        assert_eq!(
            o.scroll(0.0, 100.0, 15.0, start, end),
            10.0,
            "then the scroll"
        );
        assert_eq!(o.pulled(start), 0.0);
        assert_eq!(o.scroll(90.0, 100.0, 30.0, start, end), 100.0);
        assert_eq!(o.pulled(end), 20.0, "past the bottom");
        assert_eq!(o.scroll(100.0, 100.0, -15.0, start, end), 100.0);
        assert_eq!(o.pulled(end), 5.0);
        assert_eq!(o.scroll(100.0, 100.0, -15.0, start, end), 90.0);
        assert_eq!(o.pulled(end), 0.0);
    }

    /// A list can grow while a drag holds it past an end, which is then no
    /// longer where the scroll is: the drag scrolls on into what is new.
    ///
    /// Wrong answer: adding to a pull there already is, wherever the scroll.
    #[test]
    fn a_pulled_scroll_goes_on_into_what_is_new() {
        for (edge, by, to) in [(Edge::Top, -30.0, 20.0), (Edge::Bottom, 30.0, 80.0)] {
            let mut o = Overscroll::default();
            o.set(edge, 20.0);
            let at = o.scroll(50.0, 100.0, by, Edge::Top, Edge::Bottom);
            assert_eq!(at, to, "{edge:?}");
        }
    }

    #[test]
    fn nothing_to_scroll_pulls_nothing() {
        let mut o = Overscroll::default();
        assert_eq!(o.scroll(0.0, 0.0, -30.0, Edge::Top, Edge::Bottom), 0.0);
        assert_eq!(o.pulled(Edge::Top), 0.0);
    }

    #[test]
    fn the_glow_grows_with_the_pull_and_fades_after() {
        assert_eq!(lit(0.0), 0.0);
        assert!(lit(20.0) < lit(80.0) && lit(80.0) < lit(400.0));
        assert!(lit(10_000.0) <= 1.0);

        let mut o = Overscroll::default();
        o.set(Edge::Right, 80.0);
        o.advance(0.016);
        let lit_now = o.glow(Edge::Right);
        assert!(lit_now > 0.6 && lit_now < 0.7);
        o.release();
        o.advance(FADE_SECONDS / 2.0);
        assert!(o.glow(Edge::Right) < lit_now);
        o.advance(FADE_SECONDS);
        assert_eq!(o.glow(Edge::Right), 0.0);
    }

    /// An edge pulled before a frame glows in that frame, laid out along
    /// the edge where the area was last laid out.
    ///
    /// Wrong answer: placing the glow from this frame's layout, after it,
    /// so the glow is laid out only in the next frame. Ruled out by: the
    /// glow's laid-out box, read in the frame of the pull.
    #[test]
    fn a_pulled_edge_glows_laid_out_in_that_frame() {
        let mut app = ui_testkit::layout_app(400, 800, crate::HeadlessUiPlugin);
        let area = app
            .world_mut()
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(10),
                    top: px(20),
                    width: px(300),
                    height: px(200),
                    ..default()
                },
                Overscroll::default(),
            ))
            .id();
        ui_testkit::frames(&mut app, 2);
        app.world_mut()
            .get_mut::<Overscroll>(area)
            .unwrap()
            .set(Edge::Top, 80.0);
        app.update();
        let glow = ui_testkit::one::<EdgeGlow>(&mut app);
        let at = ui_testkit::rect(&app, glow);
        assert_eq!(at.min, Vec2::new(10.0, 20.0));
        assert_eq!(at.size(), Vec2::new(300.0, GLOW_DEPTH));
    }

    /// Each glow is a box of its own along its edge, out of the flow. In an
    /// area too short or too narrow for two whole glows, those of opposite
    /// edges meet in the middle.
    ///
    /// Wrong answer: a glow as deep whatever the area, which would lie over
    /// the one across from it, or reach out of the area.
    #[test]
    fn the_glow_lies_along_its_edge() {
        let corner = Vec2::new(10.0, 20.0);
        let roomy = Vec2::new(300.0, 200.0);
        let short = Vec2::new(300.0, 40.0);
        let narrow = Vec2::new(40.0, 200.0);
        for (size, edge, left, top, width, height) in [
            (roomy, Edge::Left, 10.0, 20.0, 32.0, 200.0),
            (roomy, Edge::Top, 10.0, 20.0, 300.0, 32.0),
            (roomy, Edge::Right, 278.0, 20.0, 32.0, 200.0),
            (roomy, Edge::Bottom, 10.0, 188.0, 300.0, 32.0),
            (short, Edge::Top, 10.0, 20.0, 300.0, 20.0),
            (short, Edge::Bottom, 10.0, 40.0, 300.0, 20.0),
            (narrow, Edge::Left, 10.0, 20.0, 20.0, 200.0),
            (narrow, Edge::Right, 30.0, 20.0, 20.0, 200.0),
        ] {
            let along = Node {
                position_type: PositionType::Absolute,
                left: px(left),
                top: px(top),
                width: px(width),
                height: px(height),
                ..default()
            };
            assert_eq!(glow_node(edge, corner, size), along, "{edge:?} of {size}");
        }
    }

    /// The light is brightest at the middle of its edge, and is out where
    /// its box ends: at its depth into the area, and at the edge's ends.
    ///
    /// Wrong answers: a gradient centred on the box, as Bevy's is unless
    /// told, and one whose radii are the whole box's, cut off at its ends.
    #[test]
    fn the_glow_shines_from_the_middle_of_its_edge() {
        let color = Color::srgb(0.2, 0.4, 0.6);
        // Half lit, to tell it from a glow that is always at full strength.
        let stops = [(0.45, 0), (0.175, 40), (0.0, 100)]
            .map(|(alpha, at)| ColorStop::new(color.with_alpha(alpha), percent(at)));
        for (edge, width, height, position, rx, ry) in [
            (Edge::Left, 32.0, 200.0, UiPosition::LEFT, 32.0, 100.0),
            (Edge::Top, 300.0, 32.0, UiPosition::TOP, 150.0, 32.0),
            (Edge::Right, 32.0, 200.0, UiPosition::RIGHT, 32.0, 100.0),
            (Edge::Bottom, 300.0, 32.0, UiPosition::BOTTOM, 150.0, 32.0),
        ] {
            let light = RadialGradient::new(
                position,
                RadialGradientShape::Ellipse(px(rx), px(ry)),
                stops.to_vec(),
            );
            assert_eq!(
                glow_gradient(edge, color, 0.5, width, height),
                light.into(),
                "{edge:?}"
            );
        }
    }
}
