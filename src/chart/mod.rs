//! 2D charts in the kit's look: lines, steps and glowing markers over
//! scaled axes, drawn with UI nodes so they sit in a layout like any other
//! widget.
//!
//! - [`NeonChart`]: the component, holding the data in data units.
//! - [`scale`]: scales, ticks ("nice" round values) and label formats.
//! - [`geometry`]: lays a chart out in pixels, without Bevy systems.
//!
//! [`crate::NeonUiPlugins`] redraws charts; spawn a [`NeonChart`] in a node
//! of the size you want:
//!
//! ```ignore
//! let chart = NeonChart::new(Scale::linear(0.0, 9.0))
//!     .axis(Axis::left(Scale::linear(0.0, 100.0)).ticks(Ticks::Nice(3)).format(Format::percent()))
//!     .series(Series::line(scores).color(theme::MINT))
//!     .series(Series::points(scores).color(theme::MINT).emphasize_last(12.0));
//! commands.spawn_scene(bsn! { chart Node { width: percent(100), height: px(240) } });
//! ```
//!
//! Axis labels sit just outside the chart's node, so leave room for them
//! on the sides (about 30 logical pixels).

use bevy::prelude::*;

use crate::{children::ReplaceChildrenExt, theme};

pub mod geometry;
mod model;
pub mod scale;

pub use model::{Axis, DrawnSize, Mark, NeonChart, Series, Side};
pub use scale::{Format, Scale, Ticks};

use geometry::{Label, Marker, Segment};

/// Redraws every [`NeonChart`] when its data or size changes.
pub(crate) struct ChartPlugin;

impl Plugin for ChartPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<NeonChart>()
            .register_type::<DrawnSize>()
            .add_systems(Update, redraw_charts);
    }
}

/// Redraws a chart when it is first laid out, when it is resized, and when
/// its data changes.
fn redraw_charts(
    mut commands: Commands,
    mut charts: Query<(Entity, Ref<NeonChart>, &ComputedNode, &mut DrawnSize)>,
) {
    for (entity, chart, node, mut drawn) in &mut charts {
        let size = node.size() * node.inverse_scale_factor();
        if size.x < 1.0 || size.y < 1.0 {
            continue;
        }
        if !chart.is_changed() && size.abs_diff_eq(drawn.0, 0.5) {
            continue;
        }
        drawn.0 = size;
        // In one go, so a redraw never shows an empty chart for a frame.
        commands.replace_children(entity, parts(&geometry::layout(&chart, size)));
    }
}

fn parts(drawing: &geometry::Drawing) -> Vec<Box<dyn Scene>> {
    let segments = drawing
        .segments
        .iter()
        .map(|&s| Box::new(segment(s)) as Box<dyn Scene>);
    let markers = drawing
        .markers
        .iter()
        .map(|&m| Box::new(marker(m)) as Box<dyn Scene>);
    let labels = drawing
        .labels
        .iter()
        .map(|l| Box::new(label(l.clone())) as Box<dyn Scene>);
    segments.chain(markers).chain(labels).collect()
}

/// A glow around a node, or none.
fn shadow(glow: Option<(Color, f32)>) -> BoxShadow {
    let (color, radius) = glow.unwrap_or((Color::NONE, 0.0));
    BoxShadow::new(color, px(0), px(0), px(0), px(radius))
}

/// A thin node from `from` to `to`, laid out flat around its middle and
/// then turned.
fn segment(s: Segment) -> impl Scene {
    let length = s.from.distance(s.to);
    let middle = (s.from + s.to) / 2.0;
    let angle = (s.to - s.from).to_angle();
    let (left, top) = (middle.x - length / 2.0, middle.y - s.width / 2.0);
    let glow = shadow(s.glow);
    bsn! {
        Node {
            position_type: PositionType::Absolute,
            left: px(left),
            top: px(top),
            // Overlapping the next segment by its width closes the joints.
            width: px(length + s.width),
            height: px(s.width),
        }
        BackgroundColor({ s.color })
        glow
        UiTransform { rotation: { Rot2::radians(angle) } }
    }
}

/// A square marker, like a lit tile.
fn marker(m: Marker) -> impl Scene {
    let glow = shadow(m.glow);
    bsn! {
        Node {
            position_type: PositionType::Absolute,
            left: px(m.center.x - m.side / 2.0),
            top: px(m.center.y - m.side / 2.0),
            width: px(m.side),
            height: px(m.side),
        }
        BackgroundColor({ m.color })
        glow
    }
}

/// How far labels sit outside the chart: the room a short label needs.
const LABEL_LEFT: f32 = 28.0;
const LABEL_RIGHT: f32 = 30.0;
/// Half a label's height, to centre it on its value.
const LABEL_HALF_HEIGHT: f32 = 10.0;

/// A value on an axis, beside the chart.
fn label(l: Label) -> impl Scene {
    let (left, right) = match l.side {
        Side::Left => (px(-LABEL_LEFT), Val::Auto),
        Side::Right => (Val::Auto, px(-LABEL_RIGHT)),
    };
    bsn! {
        @theme::text(l.text, theme::FONT_XS, l.color)
        Node {
            position_type: PositionType::Absolute,
            left: {left},
            right: {right},
            top: px(l.y - LABEL_HALF_HEIGHT),
        }
    }
}
