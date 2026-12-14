//! Widgets that show values without taking input: bars, meters, stat
//! tiles, step dots and tables.

use bevy::prelude::*;

use crate::anim::FadeSystems;

mod bar;
mod dots;
mod meter;
mod stat;
mod table;

pub use bar::{BarFill, NeonBar, NeonBarProps};
pub use dots::{Dot, NeonDots, NeonDotsProps};
pub use meter::{MeterReadout, MeterText, NeonMeter, NeonMeterProps};
pub use stat::{NeonStat, NeonStatProps, StatValue};
pub use table::{Column, NeonTable, Row, TableRow};

pub(crate) struct DisplayPlugin;

impl Plugin for DisplayPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<NeonBar>()
            .register_type::<BarFill>()
            .register_type::<NeonMeter>()
            .register_type::<MeterText>()
            .register_type::<MeterReadout>()
            .register_type::<NeonStat>()
            .register_type::<StatValue>()
            .register_type::<NeonDots>()
            .register_type::<Dot>()
            .register_type::<NeonTable>()
            .register_type::<TableRow>()
            .add_observer(table::stack_table_rows)
            .add_systems(
                Update,
                (
                    // Meters set their bars' values, which bars then draw.
                    (meter::update_meters, bar::update_bars).chain(),
                    stat::update_stats,
                    dots::update_dots,
                )
                    // A fading bar fades whatever colour it is given.
                    .before(FadeSystems),
            );
    }
}
