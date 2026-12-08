//! Scales, ticks and label formats: how data values map onto an axis and
//! which of them it labels. Plain Rust, no Bevy systems.

use bevy::prelude::*;

/// Maps data values onto an axis, as a fraction from 0 (the start of the
/// axis) to 1 (its end).
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, Default)]
#[non_exhaustive]
pub enum Scale {
    /// Evenly spaced values from `min` to `max`.
    Linear { min: f64, max: f64 },
}

impl Default for Scale {
    fn default() -> Self {
        Scale::linear(0.0, 1.0)
    }
}

impl Scale {
    pub const fn linear(min: f64, max: f64) -> Self {
        Scale::Linear { min, max }
    }

    /// The lowest and highest value on the axis.
    pub fn range(&self) -> (f64, f64) {
        match *self {
            Scale::Linear { min, max } => (min.min(max), min.max(max)),
        }
    }

    /// Where `value` falls on the axis, from 0 to 1. Values outside the
    /// scale are pinned to its ends; on a scale with no extent (`min ==
    /// max`) every value sits in the middle.
    pub fn normalize(&self, value: f64) -> f64 {
        match *self {
            Scale::Linear { min, max } => {
                if (max - min).abs() < f64::EPSILON {
                    0.5
                } else {
                    ((value - min) / (max - min)).clamp(0.0, 1.0)
                }
            }
        }
    }
}

/// Which values an axis labels (and draws grid lines at).
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Clone, Default)]
pub enum Ticks {
    /// No labels.
    #[default]
    None,
    /// Every multiple of the step within the scale.
    Step(f64),
    /// About this many labels at round values: steps of 1, 2 or 5 times a
    /// power of ten.
    Nice(usize),
    /// These values, where they fall within the scale.
    Values(Vec<f64>),
}

impl Ticks {
    /// The labelled values on `scale`, lowest first.
    pub fn values(&self, scale: &Scale) -> Vec<f64> {
        let (min, max) = scale.range();
        match self {
            Ticks::None => Vec::new(),
            Ticks::Step(step) => multiples(*step, min, max),
            Ticks::Nice(count) => multiples(nice_step(max - min, *count), min, max),
            Ticks::Values(values) => {
                let mut values: Vec<f64> = values
                    .iter()
                    .copied()
                    .filter(|v| (min..=max).contains(v))
                    .collect();
                values.sort_by(f64::total_cmp);
                values
            }
        }
    }
}

/// The round step (1, 2 or 5 times a power of ten) that splits `extent`
/// into about `count` labelled values.
pub fn nice_step(extent: f64, count: usize) -> f64 {
    let intervals = count.saturating_sub(1).max(1) as f64;
    let rough = extent.abs() / intervals;
    if rough <= 0.0 || !rough.is_finite() {
        return 1.0;
    }
    let magnitude = 10f64.powf(rough.log10().floor());
    let residual = rough / magnitude;
    let nice = if residual <= 1.0 {
        1.0
    } else if residual <= 2.0 {
        2.0
    } else if residual <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * magnitude
}

/// The multiples of `step` from `min` to `max`.
fn multiples(step: f64, min: f64, max: f64) -> Vec<f64> {
    if step <= 0.0 || !step.is_finite() {
        return Vec::new();
    }
    // Counted in whole steps, so the values don't drift with float error.
    let slack = 1e-9;
    let first = (min / step - slack).ceil() as i64;
    let last = (max / step + slack).floor() as i64;
    (first..=last).map(|k| k as f64 * step).collect()
}

/// How an axis writes its labels: a number with a fixed count of decimals,
/// then a suffix.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Clone, Default)]
pub struct Format {
    pub decimals: usize,
    pub suffix: String,
}

impl Format {
    /// Whole numbers, like `3`.
    pub fn integer() -> Self {
        Self::default()
    }

    /// Whole percentages, like `50%`.
    pub fn percent() -> Self {
        Self {
            decimals: 0,
            suffix: "%".into(),
        }
    }

    pub fn format(&self, value: f64) -> String {
        format!("{value:.*}{}", self.decimals, self.suffix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linear_scale_maps_its_range_onto_zero_to_one() {
        let scale = Scale::linear(1.0, 4.0);
        assert_eq!(scale.normalize(1.0), 0.0);
        assert_eq!(scale.normalize(2.5), 0.5);
        assert_eq!(scale.normalize(4.0), 1.0);
    }

    #[test]
    fn values_outside_the_scale_are_pinned_to_its_ends() {
        let scale = Scale::linear(0.0, 100.0);
        assert_eq!(scale.normalize(-5.0), 0.0);
        assert_eq!(scale.normalize(120.0), 1.0);
    }

    #[test]
    fn a_scale_with_no_extent_puts_everything_in_the_middle() {
        assert_eq!(Scale::linear(3.0, 3.0).normalize(3.0), 0.5);
    }

    #[test]
    fn steps_label_every_multiple_in_range() {
        let ticks = Ticks::Step(1.0).values(&Scale::linear(1.0, 4.0));
        assert_eq!(ticks, vec![1.0, 2.0, 3.0, 4.0]);
        let ticks = Ticks::Step(0.1).values(&Scale::linear(0.0, 0.3));
        assert_eq!(ticks.len(), 4, "no value lost to float error: {ticks:?}");
    }

    #[test]
    fn nice_steps_are_one_two_or_five_times_a_power_of_ten() {
        assert_eq!(nice_step(100.0, 3), 50.0);
        // 25 per interval rounds up to the next nice step.
        assert_eq!(nice_step(100.0, 5), 50.0);
        assert_eq!(nice_step(10.0, 6), 2.0);
        assert_eq!(nice_step(0.7, 8), 0.1);
        assert_eq!(nice_step(3000.0, 4), 1000.0);
    }

    #[test]
    fn nice_ticks_on_a_percentage() {
        let ticks = Ticks::Nice(3).values(&Scale::linear(0.0, 100.0));
        assert_eq!(ticks, vec![0.0, 50.0, 100.0]);
    }

    #[test]
    fn listed_ticks_outside_the_scale_are_left_out() {
        let ticks = Ticks::Values(vec![50.0, 0.0, 150.0]).values(&Scale::linear(0.0, 100.0));
        assert_eq!(ticks, vec![0.0, 50.0]);
    }

    /// A scale as wide as `f64::EPSILON` still has an extent: only a
    /// narrower one collapses to the middle.
    #[test]
    fn a_scale_one_epsilon_wide_still_spans_zero_to_one() {
        let scale = Scale::linear(0.0, f64::EPSILON);
        assert_eq!(scale.normalize(0.0), 0.0);
        assert_eq!(scale.normalize(f64::EPSILON), 1.0);
    }

    /// Nice ticks split the scale's extent, not where it sits: a scale
    /// away from zero gets the same step as one starting at zero.
    #[test]
    fn nice_ticks_split_the_extent_of_a_scale_away_from_zero() {
        let ticks = Ticks::Nice(3).values(&Scale::linear(100.0, 200.0));
        assert_eq!(ticks, vec![100.0, 150.0, 200.0]);
    }

    /// With no extent to split, or one that isn't a number, the step falls
    /// back to 1.
    #[test]
    fn a_nice_step_over_nothing_or_infinity_is_one() {
        assert_eq!(nice_step(0.0, 3), 1.0);
        assert_eq!(nice_step(f64::INFINITY, 3), 1.0);
    }

    /// A step that isn't a positive finite number labels nothing.
    #[test]
    fn a_step_that_is_not_a_number_labels_nothing() {
        let scale = Scale::linear(0.0, 1.0);
        assert!(Ticks::Step(f64::NAN).values(&scale).is_empty());
        assert!(Ticks::Step(f64::INFINITY).values(&scale).is_empty());
    }

    /// Multiples start at the first one at or above the scale's minimum,
    /// counted in steps, whatever the step's size.
    #[test]
    fn steps_start_at_the_first_multiple_in_range() {
        let ticks = Ticks::Step(10.0).values(&Scale::linear(20.0, 40.0));
        assert_eq!(ticks, vec![20.0, 30.0, 40.0]);
        let ticks = Ticks::Step(0.5).values(&Scale::linear(1.0, 2.0));
        assert_eq!(ticks, vec![1.0, 1.5, 2.0]);
    }

    #[test]
    fn formats() {
        assert_eq!(Format::integer().format(3.0), "3");
        assert_eq!(Format::percent().format(50.0), "50%");
        let one_decimal = Format {
            decimals: 1,
            suffix: " s".into(),
        };
        assert_eq!(one_decimal.format(2.26), "2.3 s");
    }
}
