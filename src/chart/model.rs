//! What a chart shows: its axes and series, in data units.

use super::scale::{Format, Scale, Ticks};
use crate::theme::Tint;
use bevy::{math::DVec2, prelude::*};

/// A chart drawn with UI nodes inside its own node, redrawn whenever its
/// data or its laid-out size changes. Size it with a `Node` patch; its
/// children are its drawing, so don't give it others.
///
/// ```ignore
/// commands.spawn_scene(bsn! {
///     chart
///     Node { width: percent(100), height: px(240) }
/// });
/// ```
///
/// Replace or change the component to redraw with new data.
#[derive(Component, Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(Node, DrawnSize)]
pub struct NeonChart {
    /// The horizontal axis, left to right. It has no labels.
    pub x: Scale,
    /// Vertical axes, at most one per side.
    pub axes: Vec<Axis>,
    /// Drawn in order, the first at the back.
    pub series: Vec<Series>,
}

impl NeonChart {
    pub fn new(x: Scale) -> Self {
        Self { x, ..default() }
    }

    pub fn axis(mut self, axis: Axis) -> Self {
        self.axes.push(axis);
        self
    }

    pub fn series(mut self, series: Series) -> Self {
        self.series.push(series);
        self
    }

    /// The vertical axis on `side`, if there is one.
    pub fn axis_on(&self, side: Side) -> Option<&Axis> {
        self.axes.iter().find(|axis| axis.side == side)
    }
}

/// The size a [`NeonChart`] was last drawn at, in logical pixels.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DrawnSize(pub Vec2);

/// Which side of the chart a vertical axis is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Clone, Default)]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// A vertical axis: a scale, its labels, and grid lines across the chart.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Clone, Default)]
pub struct Axis {
    pub side: Side,
    pub scale: Scale,
    pub ticks: Ticks,
    pub format: Format,
    /// The colour of the labels.
    pub color: Tint,
    /// The colour of a line across the chart at every tick; none if `None`.
    pub grid: Option<Tint>,
}

impl Axis {
    pub fn left(scale: Scale) -> Self {
        Self::new(Side::Left, scale)
    }

    pub fn right(scale: Scale) -> Self {
        Self::new(Side::Right, scale)
    }

    fn new(side: Side, scale: Scale) -> Self {
        Self {
            side,
            scale,
            ticks: Ticks::None,
            format: Format::integer(),
            color: Tint::TEXT_MUTED,
            grid: None,
        }
    }

    pub fn ticks(mut self, ticks: Ticks) -> Self {
        self.ticks = ticks;
        self
    }

    pub fn format(mut self, format: Format) -> Self {
        self.format = format;
        self
    }

    pub fn color(mut self, color: impl Into<Tint>) -> Self {
        self.color = color.into();
        self
    }

    pub fn grid(mut self, color: impl Into<Tint>) -> Self {
        self.grid = Some(color.into());
        self
    }
}

/// How a series draws its points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Clone, Default)]
pub enum Mark {
    /// Straight lines from point to point.
    #[default]
    Line,
    /// Across at each point's value, then up or down to the next.
    Step,
    /// A square marker at every point.
    Points,
}

/// Points of data, in data units, drawn against one vertical axis.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Clone, Default)]
pub struct Series {
    pub mark: Mark,
    /// `x` on the chart's scale, `y` on the axis's.
    pub data: Vec<DVec2>,
    /// The vertical axis the series is drawn against.
    pub side: Side,
    pub color: Tint,
    /// Line thickness, or the side of a square marker, in logical pixels.
    pub width: f32,
    /// The side of the last marker, to single out the latest value.
    pub last_width: Option<f32>,
    /// How far the series' light spills around it, in logical pixels.
    pub glow: f32,
    /// The colour of the glow; the series' colour, softened, if `None`.
    pub glow_color: Option<Tint>,
}

impl Series {
    pub fn line(data: impl Into<Vec<DVec2>>) -> Self {
        Self::new(Mark::Line, data.into(), 2.0)
    }

    pub fn step(data: impl Into<Vec<DVec2>>) -> Self {
        Self::new(Mark::Step, data.into(), 2.0)
    }

    pub fn points(data: impl Into<Vec<DVec2>>) -> Self {
        Self::new(Mark::Points, data.into(), 8.0)
    }

    fn new(mark: Mark, data: Vec<DVec2>, width: f32) -> Self {
        Self {
            mark,
            data,
            side: Side::Left,
            color: Tint::CHROME,
            width,
            last_width: None,
            glow: 0.0,
            glow_color: None,
        }
    }

    /// Draws the series against the axis on `side`.
    pub fn on(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    pub fn color(mut self, color: impl Into<Tint>) -> Self {
        self.color = color.into();
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Draws the last marker with this side instead.
    pub fn emphasize_last(mut self, width: f32) -> Self {
        self.last_width = Some(width);
        self
    }

    /// A glow of the series' own colour, softened.
    pub fn glow(mut self, radius: f32) -> Self {
        self.glow = radius;
        self
    }

    /// A glow of the given colour.
    pub fn glow_with(mut self, color: impl Into<Tint>, radius: f32) -> Self {
        self.glow = radius;
        self.glow_color = Some(color.into());
        self
    }

    /// The glow's colour.
    pub(crate) fn glow_tint(&self) -> Tint {
        self.glow_color
            .unwrap_or_else(|| self.color.with_alpha(0.55))
    }
}
