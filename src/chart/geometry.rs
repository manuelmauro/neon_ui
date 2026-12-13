//! A chart laid out in logical pixels: plain shapes, worked out without
//! Bevy systems, then drawn with UI nodes.
//!
//! Data goes through three spaces: data units, a fraction of each axis
//! (from its [`Scale`](super::Scale)), then pixels inside the chart's node,
//! with y growing downwards.

use bevy::{math::DVec2, prelude::*};

use crate::{
    chart::{Axis, Mark, NeonChart, Series, Side},
    theme::Palette,
};

/// Everything a chart draws, in logical pixels from its top left corner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    /// Grid lines and series' lines, back to front.
    pub segments: Vec<Segment>,
    pub markers: Vec<Marker>,
    pub labels: Vec<Label>,
}

/// A straight line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub from: Vec2,
    pub to: Vec2,
    pub width: f32,
    pub color: Color,
    pub glow: Option<(Color, f32)>,
}

/// A square marker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    pub center: Vec2,
    pub side: f32,
    pub color: Color,
    pub glow: Option<(Color, f32)>,
}

/// An axis label, beside the chart, at the height of its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub side: Side,
    pub y: f32,
    pub color: Color,
}

/// Lays `chart` out in an area of `size`, in the colours of `palette`.
pub fn layout(chart: &NeonChart, size: Vec2, palette: &Palette) -> Drawing {
    let mut drawing = Drawing::default();
    for axis in &chart.axes {
        for value in axis.ticks.values(&axis.scale) {
            let y = y_of(axis, value, size);
            if let Some(color) = axis.grid {
                drawing.segments.push(Segment {
                    from: Vec2::new(0.0, y),
                    to: Vec2::new(size.x, y),
                    width: 1.0,
                    color: color.resolve(palette),
                    glow: None,
                });
            }
            drawing.labels.push(Label {
                text: axis.format.format(value),
                side: axis.side,
                y,
                color: axis.color.resolve(palette),
            });
        }
    }
    for series in &chart.series {
        let Some(axis) = chart.axis_on(series.side) else {
            warn_once!(
                "a chart series is drawn against a {:?} axis the chart lacks",
                series.side
            );
            continue;
        };
        // A point that is not a finite number is missing: nothing is drawn
        // for it, and a line breaks around it.
        let points: Vec<Option<Vec2>> = series
            .data
            .iter()
            .map(|&point| {
                let pixels = point
                    .is_finite()
                    .then(|| to_pixels(chart, axis, point, size));
                pixels.filter(|pixels| pixels.is_finite())
            })
            .collect();
        draw_series(&mut drawing, series, &points, palette);
    }
    drawing
}

fn draw_series(drawing: &mut Drawing, series: &Series, points: &[Option<Vec2>], palette: &Palette) {
    let glow = (series.glow > 0.0).then(|| (series.glow_tint().resolve(palette), series.glow));
    let color = series.color.resolve(palette);
    let segment = |from: Vec2, to: Vec2| Segment {
        from,
        to,
        width: series.width,
        color,
        glow,
    };
    match series.mark {
        Mark::Line => {
            for pair in points.windows(2) {
                if let [Some(a), Some(b)] = *pair {
                    drawing.segments.push(segment(a, b));
                }
            }
        }
        Mark::Step => {
            for pair in points.windows(2) {
                let [Some(a), Some(b)] = *pair else {
                    continue;
                };
                let corner = Vec2::new(b.x, a.y);
                drawing.segments.push(segment(a, corner));
                if corner != b {
                    drawing.segments.push(segment(corner, b));
                }
            }
        }
        Mark::Points => {
            let last = points.len().saturating_sub(1);
            for (i, &center) in points.iter().enumerate() {
                let Some(center) = center else {
                    continue;
                };
                let side = match series.last_width {
                    Some(width) if i == last => width,
                    _ => series.width,
                };
                drawing.markers.push(Marker {
                    center,
                    side,
                    color,
                    glow,
                });
            }
        }
    }
}

fn to_pixels(chart: &NeonChart, axis: &Axis, point: DVec2, size: Vec2) -> Vec2 {
    let x = chart.x.normalize(point.x) as f32 * size.x;
    Vec2::new(x, y_of(axis, point.y, size))
}

fn y_of(axis: &Axis, value: f64, size: Vec2) -> f32 {
    size.y * (1.0 - axis.scale.normalize(value) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::{Format, Scale, Ticks};

    const SIZE: Vec2 = Vec2::new(300.0, 200.0);

    fn chart(series: Series) -> NeonChart {
        NeonChart::new(Scale::linear(0.0, 2.0))
            .axis(Axis::left(Scale::linear(0.0, 10.0)))
            .series(series)
    }

    fn data(points: &[(f64, f64)]) -> Vec<DVec2> {
        points.iter().map(|&(x, y)| DVec2::new(x, y)).collect()
    }

    #[test]
    fn data_lands_inside_the_area_with_higher_values_higher_up() {
        let drawing = layout(
            &chart(Series::points(data(&[(0.0, 0.0), (2.0, 10.0)]))),
            SIZE,
            &Palette::NEON,
        );
        let centers: Vec<_> = drawing.markers.iter().map(|m| m.center).collect();
        assert_eq!(centers, vec![Vec2::new(0.0, 200.0), Vec2::new(300.0, 0.0)]);
    }

    #[test]
    fn a_line_joins_neighbouring_points() {
        let drawing = layout(
            &chart(Series::line(data(&[(0.0, 0.0), (1.0, 5.0), (2.0, 5.0)]))),
            SIZE,
            &Palette::NEON,
        );
        assert_eq!(drawing.segments.len(), 2);
        assert_eq!(drawing.segments[0].to, Vec2::new(150.0, 100.0));
    }

    /// A point that is not a finite number is a gap: a marker is missing,
    /// a line breaks around it, and everything drawn is finite.
    #[test]
    fn a_missing_point_is_a_gap() {
        let gappy = data(&[
            (0.0, 0.0),
            (0.5, f64::NAN),
            (1.0, 5.0),
            (1.5, 2.0),
            (f64::INFINITY, 1.0),
        ]);
        for series in [
            Series::points(gappy.clone()),
            Series::line(gappy.clone()),
            Series::step(gappy.clone()),
        ] {
            let mark = series.mark;
            let drawing = layout(&chart(series), SIZE, &Palette::NEON);
            for marker in &drawing.markers {
                assert!(marker.center.is_finite(), "{mark:?}: {marker:?}");
            }
            for segment in &drawing.segments {
                assert!(
                    segment.from.is_finite() && segment.to.is_finite(),
                    "{mark:?}: {segment:?}"
                );
            }
            match mark {
                Mark::Points => assert_eq!(drawing.markers.len(), 3),
                // Only the points at 1.0 and 1.5 are neighbours.
                Mark::Line => assert_eq!(drawing.segments.len(), 1),
                Mark::Step => assert_eq!(drawing.segments.len(), 2),
            }
        }
    }

    #[test]
    fn a_step_goes_across_then_up_and_skips_flat_risers() {
        let drawing = layout(
            &chart(Series::step(data(&[(0.0, 0.0), (1.0, 0.0), (2.0, 10.0)]))),
            SIZE,
            &Palette::NEON,
        );
        let ends: Vec<_> = drawing.segments.iter().map(|s| (s.from, s.to)).collect();
        assert_eq!(
            ends,
            vec![
                (Vec2::new(0.0, 200.0), Vec2::new(150.0, 200.0)),
                (Vec2::new(150.0, 200.0), Vec2::new(300.0, 200.0)),
                (Vec2::new(300.0, 200.0), Vec2::new(300.0, 0.0)),
            ]
        );
    }

    #[test]
    fn the_last_marker_can_stand_out() {
        let series = Series::points(data(&[(0.0, 1.0), (1.0, 2.0)]))
            .width(7.0)
            .emphasize_last(12.0);
        let sides: Vec<_> = layout(&chart(series), SIZE, &Palette::NEON)
            .markers
            .iter()
            .map(|m| m.side)
            .collect();
        assert_eq!(sides, vec![7.0, 12.0]);
    }

    #[test]
    fn a_single_point_on_a_flat_scale_is_centred() {
        let mut chart = chart(Series::points(data(&[(0.0, 5.0)])));
        chart.x = Scale::linear(0.0, 0.0);
        let drawing = layout(&chart, SIZE, &Palette::NEON);
        assert_eq!(drawing.markers[0].center, Vec2::new(150.0, 100.0));
    }

    #[test]
    fn ticks_label_both_axes_and_grid_lines_only_where_asked() {
        let chart = NeonChart::new(Scale::linear(0.0, 1.0))
            .axis(
                Axis::left(Scale::linear(1.0, 3.0))
                    .ticks(Ticks::Step(1.0))
                    .grid(Color::WHITE),
            )
            .axis(
                Axis::right(Scale::linear(0.0, 100.0))
                    .ticks(Ticks::Nice(3))
                    .format(Format::percent()),
            );
        let drawing = layout(&chart, SIZE, &Palette::NEON);
        let labels: Vec<_> = drawing
            .labels
            .iter()
            .map(|l| (l.text.as_str(), l.side, l.y))
            .collect();
        assert_eq!(
            labels,
            vec![
                ("1", Side::Left, 200.0),
                ("2", Side::Left, 100.0),
                ("3", Side::Left, 0.0),
                ("0%", Side::Right, 200.0),
                ("50%", Side::Right, 100.0),
                ("100%", Side::Right, 0.0),
            ]
        );
        assert_eq!(drawing.segments.len(), 3, "a grid line per left tick");
    }

    /// A series glows only with a radius above zero, in its glow colour.
    #[test]
    fn a_series_glows_only_when_given_a_radius() {
        let line = || Series::line(data(&[(0.0, 1.0), (1.0, 2.0)]));
        let glow_of = |series| layout(&chart(series), SIZE, &Palette::NEON).segments[0].glow;
        assert_eq!(glow_of(line()), None);
        assert_eq!(glow_of(line().glow(0.0)), None);
        assert_eq!(
            glow_of(line().glow_with(Color::WHITE, 4.0)),
            Some((Color::WHITE, 4.0))
        );
    }

    #[test]
    fn a_series_without_its_axis_is_left_out() {
        let series = Series::line(data(&[(0.0, 1.0), (1.0, 2.0)])).on(Side::Right);
        assert!(
            layout(&chart(series), SIZE, &Palette::NEON)
                .segments
                .is_empty()
        );
    }
}
