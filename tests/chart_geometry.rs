//! Charts laid out in pixels, as `insta` snapshots: the labels, segments
//! and markers [`geometry::layout`] works out for a few charts, and the
//! UI nodes a chart draws them with.

mod support;

use bevy::{math::DVec2, prelude::*};
use neon_ui::{
    chart::{Axis, Format, NeonChart, Scale, Series, Ticks, geometry},
    theme::{Palette, Tint},
};
use support::{fixed, hex};

const SIZE: Vec2 = Vec2::new(300.0, 160.0);

fn data(points: &[(f64, f64)]) -> Vec<DVec2> {
    points.iter().map(|&(x, y)| DVec2::new(x, y)).collect()
}

fn at(p: Vec2) -> String {
    format!("({}, {})", fixed(p.x, 1), fixed(p.y, 1))
}

fn glow(glow: Option<(Color, f32)>) -> String {
    glow.map_or(String::new(), |(color, radius)| {
        format!(" glow {} {}", hex(color), fixed(radius, 0))
    })
}

/// The drawing of `chart` at `SIZE`, a line a part.
fn drawing(chart: &NeonChart) -> String {
    let drawing = geometry::layout(chart, SIZE, &Palette::NEON);
    let mut out = String::new();
    for label in &drawing.labels {
        out.push_str(&format!(
            "label {:?} {:?} y {} {}\n",
            label.text,
            label.side,
            fixed(label.y, 1),
            hex(label.color)
        ));
    }
    for s in &drawing.segments {
        out.push_str(&format!(
            "segment {} -> {} w {} {}{}\n",
            at(s.from),
            at(s.to),
            fixed(s.width, 1),
            hex(s.color),
            glow(s.glow)
        ));
    }
    for m in &drawing.markers {
        out.push_str(&format!(
            "marker {} side {} {}{}\n",
            at(m.center),
            fixed(m.side, 1),
            hex(m.color),
            glow(m.glow)
        ));
    }
    out
}

/// The module's own example: scores over nine games, a line and its
/// points, the last one singled out, on a percent axis with nice ticks.
#[test]
fn scores_line_and_points() {
    let scores = data(&[
        (0.0, 40.0),
        (1.0, 55.0),
        (2.0, 50.0),
        (3.0, 70.0),
        (4.0, 65.0),
        (5.0, 80.0),
    ]);
    let chart = NeonChart::new(Scale::linear(0.0, 5.0))
        .axis(
            Axis::left(Scale::linear(0.0, 100.0))
                .ticks(Ticks::Nice(3))
                .format(Format::percent())
                .grid(Tint::EDGE_FAINT),
        )
        .series(Series::line(scores.clone()).color(Tint::POINTER).glow(6.0))
        .series(
            Series::points(scores)
                .color(Tint::POINTER)
                .emphasize_last(12.0),
        );
    insta::assert_snapshot!(drawing(&chart));
}

/// Two axes, a step series on each: levels on the left, a count on the
/// right with a fractional step.
#[test]
fn steps_on_two_axes() {
    let chart = NeonChart::new(Scale::linear(0.0, 4.0))
        .axis(Axis::left(Scale::linear(1.0, 5.0)).ticks(Ticks::Step(1.0)))
        .axis(
            Axis::right(Scale::linear(0.0, 1.5))
                .ticks(Ticks::Step(0.5))
                .format(Format {
                    decimals: 1,
                    suffix: String::new(),
                }),
        )
        .series(Series::step(data(&[
            (0.0, 2.0),
            (1.0, 2.0),
            (2.0, 3.0),
            (4.0, 1.0),
        ])))
        .series(
            Series::step(data(&[(0.0, 0.25), (2.0, 1.25), (3.0, 1.25)]))
                .on(neon_ui::chart::Side::Right)
                .color(Tint::FORWARD),
        );
    insta::assert_snapshot!(drawing(&chart));
}

/// What falls outside the scales, a flat scale, a point that is not a
/// number, a lone point and an axis-less series.
#[test]
fn edge_cases() {
    let chart = NeonChart::new(Scale::linear(0.0, 2.0))
        .axis(
            Axis::left(Scale::linear(0.0, 10.0))
                .ticks(Ticks::Values(vec![-5.0, 0.0, 2.5, 10.0, 12.0])),
        )
        .series(Series::points(data(&[
            (-1.0, 5.0),
            (1.0, -3.0),
            (3.0, 20.0),
            (1.0, f64::NAN),
        ])))
        .series(Series::line(data(&[(1.0, 5.0)])))
        .series(Series::line(data(&[(0.0, 1.0), (2.0, 2.0)])).on(neon_ui::chart::Side::Right));
    let flat = NeonChart::new(Scale::linear(1.0, 1.0))
        .axis(Axis::left(Scale::linear(3.0, 3.0)).ticks(Ticks::Nice(4)))
        .series(Series::line(data(&[(1.0, 3.0), (1.0, 3.0)])));
    let reversed = NeonChart::new(Scale::linear(2.0, 0.0))
        .axis(Axis::left(Scale::linear(10.0, 0.0)).ticks(Ticks::Step(5.0)))
        .series(Series::points(data(&[(0.0, 0.0), (2.0, 10.0)])));
    insta::assert_snapshot!(format!(
        "out of range:\n{}\nflat scales:\n{}\nreversed scales:\n{}",
        drawing(&chart),
        drawing(&flat),
        drawing(&reversed)
    ));
}

/// The UI nodes a drawn chart is made of, in its node: each segment a
/// thin node turned about its middle, each marker a square, each label
/// beside the chart.
#[test]
fn the_nodes_a_chart_draws() {
    let mut app = support::kit_app();
    let chart = NeonChart::new(Scale::linear(0.0, 2.0))
        .axis(Axis::left(Scale::linear(0.0, 10.0)).ticks(Ticks::Step(5.0)))
        .series(Series::line(data(&[(0.0, 0.0), (1.0, 10.0), (2.0, 10.0)])).width(3.0))
        .series(Series::points(data(&[(2.0, 10.0)])));
    let entity = app.world_mut().spawn(chart).id();
    let mut node = app.world_mut().get_mut::<ComputedNode>(entity).unwrap();
    node.size = SIZE;
    node.inverse_scale_factor = 1.0;
    app.update();
    let mut out = String::new();
    for &part in app.world().get::<Children>(entity).unwrap() {
        let e = app.world().entity(part);
        let node = e.get::<Node>().unwrap();
        let val = |v: Val| match v {
            Val::Px(px) => fixed(px, 1),
            Val::Auto => "auto".to_owned(),
            other => format!("{other:?}"),
        };
        let what = match e.get::<Text>() {
            Some(text) => format!("text {:?}", text.0),
            None => "node".to_owned(),
        };
        let turn = e
            .get::<UiTransform>()
            .map(|t| t.rotation.as_degrees())
            .filter(|&d| d != 0.0)
            .map_or(String::new(), |d| format!(" turned {}°", fixed(d, 1)));
        out.push_str(&format!(
            "{what} left {} right {} top {} w {} h {}{turn}\n",
            val(node.left),
            val(node.right),
            val(node.top),
            val(node.width),
            val(node.height),
        ));
    }
    insta::assert_snapshot!(out);
}
