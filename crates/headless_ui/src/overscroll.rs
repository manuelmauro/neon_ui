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
//!
//! A glow is a child of the area it lights, drawn over the area's content
//! and kept still as it scrolls. So it is drawn by the area's camera, in
//! the area's layer (a modal's, a dropdown's), clipped as the area is, and
//! goes with the area.
//!
//! An area with nothing in it, no UI node of its own under it, is not lit:
//! the glow shows that its content has gone as far as it goes, and there
//! is none. Nor could it be drawn there: Bevy lays out a node with
//! children by them, and one without by its own measure, such as a
//! text's or an image's, so a glow, the area's one child, would take that
//! size away. The kit's areas are not lit that way: a scroll moves what
//! is in it, and a page swipe turns the pager in it.

use crate::schedule::UiPhase;
use bevy::{
    ecs::entity::{ComponentCloneCtx, SourceComponent},
    picking::Pickable,
    prelude::*,
    ui::IgnoreScroll,
};

/// How deep the glow reaches into the area from its edge, in dp, though
/// never past the area's middle.
pub const GLOW_DEPTH: f32 = 32.0;
/// The pull, in dp, at which the glow is about two thirds lit.
const PULL_SCALE: f32 = 80.0;
/// How long a glow takes to fade once the drag lets go.
const FADE_SECONDS: f32 = 0.35;
/// How far a fling running into an edge pulls it, in seconds of its speed.
pub(crate) const ABSORB_SECONDS: f32 = 0.04;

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
/// is. Scrolls and page swipes keep one, and each lit edge is drawn as an
/// [`EdgeGlow`] in the area, in the [`OverscrollGlow`] colour.
#[derive(Component, Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
#[component(clone_behavior = Custom(let_go_on_copy))]
pub struct Overscroll {
    /// The pull past each edge, in dp, while a drag holds it.
    pulled: [f32; 4],
    /// How lit each edge is, 0 to 1: written only by the glows, each
    /// frame, so it is what that frame draws.
    glow: [f32; 4],
    /// How lit a fling struck each edge since the glows last lit them:
    /// they light the edge as much, then fade it from there.
    struck: [f32; 4],
    /// Whether a drag is pulling.
    held: bool,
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
    /// as if pulled for [`ABSORB_SECONDS`] at that speed, and fades. The
    /// light shows, and its fade starts, once the glows next light the
    /// edges, so the frame it hits draws it whole, at any frame rate.
    pub fn absorb(&mut self, edge: Edge, speed: f32) {
        let i = edge.index();
        self.struck[i] = self.struck[i].max(lit(speed.abs() * ABSORB_SECONDS));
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

    /// Lights each edge by its pull while held, and fades it after, from
    /// a fling's light where one struck it since.
    fn advance(&mut self, seconds: f32) {
        for i in 0..4 {
            let glow = if self.held {
                lit(self.pulled[i])
            } else {
                (self.glow[i] - seconds / FADE_SECONDS).max(0.0)
            };
            self.glow[i] = glow.max(self.struck[i]);
        }
        self.struck = [0.0; 4];
    }

    /// Whether the glows have anything to light or fade.
    fn lighting(&self) -> bool {
        self.held || self.glow != [0.0; 4] || self.struck != [0.0; 4]
    }
}

/// The clone behaviour of [`Overscroll`]: a copy is lit as the original
/// is, but not pulled. The pull is whoever holds it (the area's drag, or
/// the game's own `set` each frame), which the copy doesn't have: copied,
/// it would stay held, lit for good, with nothing to let it go. So the
/// copy's light fades from where it is, as after a drag's end.
fn let_go_on_copy(source: &SourceComponent, ctx: &mut ComponentCloneCtx) {
    if let Some(original) = source.read::<Overscroll>() {
        let mut copy = original.clone();
        copy.release();
        ctx.write_target_component(copy);
    }
}

/// How lit an edge pulled `dp` past is: quickly at first, then less and
/// less, never past full.
pub(crate) fn lit(dp: f32) -> f32 {
    1.0 - (-dp.max(0.0) / PULL_SCALE).exp()
}

pub(crate) struct OverscrollPlugin;

impl Plugin for OverscrollPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OverscrollGlow>()
            .register_type::<OverscrollGlow>()
            .register_type::<Overscroll>()
            .register_type::<EdgeGlow>()
            // It makes and takes away nodes, in the colour a kit lights in
            // `Looks`: after `Behaviour`, where a fling or a carousel's pan
            // pulls an edge, so a glow shows in the frame its edge lights;
            // before layout, which lays it out in that frame; and before
            // the fades dim it with its area in `FinalPaint`.
            .add_systems(PostUpdate, glow_edges.in_set(UiPhase::Structure));
    }
}

/// A glow drawn over an edge of its parent, an [`Overscroll`] area: over
/// the area's content, kept still as it scrolls, and letting the pointer
/// through to what is under it. It is made and taken away with its edge's
/// light; something walking an area's children for its own leaves these
/// out (`Without<EdgeGlow>`).
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component, Clone, PartialEq)]
#[require(
    Node,
    ZIndex(i32::MAX),
    IgnoreScroll(BVec2::TRUE),
    Pickable = Pickable::IGNORE
)]
pub struct EdgeGlow(Edge);

impl EdgeGlow {
    /// The edge it lights.
    pub fn edge(self) -> Edge {
        self.0
    }
}

/// Lights and fades every area's edge glows: among the area's children,
/// one glow for each lit edge, and none for an edge that is not lit or an
/// area with nothing in it; and no glow out of an area.
fn glow_edges(
    time: Res<Time>,
    color: Res<OverscrollGlow>,
    mut areas: Query<(Entity, &mut Overscroll, Option<&Children>)>,
    mut glows: Query<(&EdgeGlow, &mut BackgroundGradient)>,
    content: Query<(), (With<Node>, Without<EdgeGlow>)>,
    placed: Query<(Entity, Option<&ChildOf>), With<EdgeGlow>>,
    mut commands: Commands,
) {
    let seconds = time.delta_secs();
    for (area, mut overscroll, children) in &mut areas {
        if overscroll.lighting() {
            overscroll.advance(seconds);
        }
        let children = children.map_or(&[][..], |children| &children[..]);
        // Bevy lays out a node with children by them, and one without by
        // its own measure (a text's, an image's): a glow, the one child of
        // an area with nothing in it, would take its size away.
        let holds = children.iter().any(|&child| content.contains(child));
        let mut drawn = [false; 4];
        for &child in children {
            let Ok((&EdgeGlow(edge), mut fill)) = glows.get_mut(child) else {
                continue;
            };
            let glow = if holds { overscroll.glow(edge) } else { 0.0 };
            if glow > 0.0 && !drawn[edge.index()] {
                drawn[edge.index()] = true;
                fill.set_if_neq(glow_gradient(edge, color.0, glow));
            } else {
                // Gone already if its area went in the same frame.
                commands.entity(child).try_despawn();
            }
        }
        for edge in Edge::ALL {
            let glow = overscroll.glow(edge);
            if holds && glow > 0.0 && !drawn[edge.index()] {
                let lit = (
                    EdgeGlow(edge),
                    glow_node(edge),
                    glow_gradient(edge, color.0, glow),
                );
                // The area may be gone by the time the glow would be made.
                commands
                    .entity(area)
                    .queue_silenced(move |mut area: EntityWorldMut| {
                        area.with_child(lit);
                    });
            }
        }
    }
    // A glow let go of by its area, or left in one that no longer has an
    // `Overscroll`.
    for (glow, parent) in &placed {
        if parent.is_none_or(|parent| !areas.contains(parent.parent())) {
            commands.entity(glow).try_despawn();
        }
    }
}

/// The glow's box along `edge`, within the area's border: as long as the
/// edge, and [`GLOW_DEPTH`] deep but never past the area's middle.
fn glow_node(edge: Edge) -> Node {
    let (depth, half, zero) = (px(GLOW_DEPTH), percent(50), px(0));
    let at = Node {
        position_type: PositionType::Absolute,
        ..default()
    };
    match edge {
        Edge::Left => Node {
            left: zero,
            top: zero,
            bottom: zero,
            width: depth,
            max_width: half,
            ..at
        },
        Edge::Right => Node {
            right: zero,
            top: zero,
            bottom: zero,
            width: depth,
            max_width: half,
            ..at
        },
        Edge::Top => Node {
            top: zero,
            left: zero,
            right: zero,
            height: depth,
            max_height: half,
            ..at
        },
        Edge::Bottom => Node {
            bottom: zero,
            left: zero,
            right: zero,
            height: depth,
            max_height: half,
            ..at
        },
    }
}

/// Light at the middle of the edge, fading into the area and toward the
/// edge's ends: a half ellipse over the glow's box.
fn glow_gradient(edge: Edge, color: Color, glow: f32) -> BackgroundGradient {
    let stops = vec![
        ColorStop::new(color.with_alpha(0.9 * glow), percent(0)),
        ColorStop::new(color.with_alpha(0.35 * glow), percent(40)),
        ColorStop::new(color.with_alpha(0.0), percent(100)),
    ];
    let (position, rx, ry) = match edge {
        Edge::Left => (UiPosition::LEFT, percent(100), percent(50)),
        Edge::Right => (UiPosition::RIGHT, percent(100), percent(50)),
        Edge::Top => (UiPosition::TOP, percent(50), percent(100)),
        Edge::Bottom => (UiPosition::BOTTOM, percent(50), percent(100)),
    };
    BackgroundGradient::from(RadialGradient {
        position,
        shape: RadialGradientShape::Ellipse(rx, ry),
        stops,
        ..default()
    })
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
    /// the edge.
    ///
    /// Wrong answer: making the glow after this frame's layout, so it is
    /// laid out only in the next frame. Ruled out by: the glow's laid-out
    /// box, read in the frame of the pull.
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
                // An area with nothing in it is not lit.
                children![Node::default()],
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

    /// The light is brightest at the middle of its edge, and is out where
    /// its box ends: at its depth into the area, and at the edge's ends.
    ///
    /// Wrong answers: a gradient centred on the box, as Bevy's is unless
    /// told, and one whose radii are the whole box's, cut off at its ends,
    /// or its length's for its depth too.
    #[test]
    fn the_glow_shines_from_the_middle_of_its_edge() {
        let color = Color::srgb(0.2, 0.4, 0.6);
        // Half lit, to tell it from a glow that is always at full strength.
        let stops = [(0.45, 0), (0.175, 40), (0.0, 100)]
            .map(|(alpha, at)| ColorStop::new(color.with_alpha(alpha), percent(at)));
        // The radii are the box's, across and along it.
        for (edge, position, rx, ry) in [
            (Edge::Left, UiPosition::LEFT, 100, 50),
            (Edge::Top, UiPosition::TOP, 50, 100),
            (Edge::Right, UiPosition::RIGHT, 100, 50),
            (Edge::Bottom, UiPosition::BOTTOM, 50, 100),
        ] {
            let light = RadialGradient::new(
                position,
                RadialGradientShape::Ellipse(percent(rx), percent(ry)),
                stops.to_vec(),
            );
            assert_eq!(glow_gradient(edge, color, 0.5), light.into(), "{edge:?}");
        }
    }
}
