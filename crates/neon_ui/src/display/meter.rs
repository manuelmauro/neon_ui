//! [`NeonMeter`]: a label, a bar filled to a value, and the value as a
//! percentage.

use bevy::prelude::*;

use super::NeonBar;
use crate::theme::{self, Palette, Tint};

/// A labelled meter: the label, a [`NeonBar`] filled to the value, and the
/// value as a percentage. Without a value it shows a dash and fades its
/// text, for "no data yet".
///
/// The value lives on the component: change `value` and the meter follows.
///
/// ```ignore
/// bsn! { @NeonMeter { @label: "POSITION", value: { Some(0.8) } } }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(NeonMeterProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonMeter {
    /// How full the meter is, from 0 to 1; `None` for no value. A value
    /// that is not a number reads as none.
    pub value: Option<f32>,
}

/// Props of a [`NeonMeter`].
pub struct NeonMeterProps {
    pub label: String,
    /// The width the label takes, so the tracks of stacked meters line up.
    pub label_width: Val,
    /// The fill's colour.
    pub color: Tint,
    /// The fill's glow.
    pub glow: Tint,
}

impl Default for NeonMeterProps {
    fn default() -> Self {
        Self {
            label: String::new(),
            label_width: px(80),
            color: Tint::POINTER,
            glow: Tint::GLOW_POINTER,
        }
    }
}

impl NeonMeter {
    fn scene(props: NeonMeterProps) -> impl Scene {
        bsn! {
            Node { align_items: AlignItems::Center, column_gap: px(8) }
            Children [
                @theme::display(props.label, theme::FONT_XS, Tint::TEXT)
                MeterText
                Node { width: {props.label_width} }
                --
                @NeonBar { color: {props.color}, glow: {props.glow} }
                Node { flex_grow: 1., height: px(6) }
                --
                @theme::text("", theme::FONT_SM, Tint::TEXT)
                MeterText
                MeterReadout
                Node { min_width: px(40), justify_content: JustifyContent::End }
            ]
        }
    }

    /// The value the meter shows: none for one that is not a number.
    fn shown(&self) -> Option<f32> {
        self.value.filter(|value| !value.is_nan())
    }

    /// The value as the meter writes it: a whole percentage, or a dash.
    pub fn readout(&self) -> String {
        match self.shown() {
            Some(value) => format!("{:.0}%", value.clamp(0.0, 1.0) * 100.0),
            None => "—".into(),
        }
    }
}

/// The text of a [`NeonMeter`] that fades without a value.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct MeterText;

/// The value written beside a [`NeonMeter`]'s track.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct MeterReadout;

type MeterTexts<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut TextColor,
        Option<&'static mut Text>,
        Has<MeterReadout>,
    ),
    With<MeterText>,
>;

/// Fills each new or changed meter's bar to its value and writes the
/// readout.
pub(super) fn update_meters(
    meters: Query<(Entity, &NeonMeter), Changed<NeonMeter>>,
    children: Query<&Children>,
    mut bars: Query<&mut NeonBar>,
    mut texts: MeterTexts,
    palette: Res<Palette>,
) {
    for (entity, meter) in &meters {
        let color = if meter.shown().is_some() {
            palette.text
        } else {
            palette.text_faint
        };
        for part in children.iter_descendants(entity) {
            if let Ok(mut bar) = bars.get_mut(part) {
                bar.value = meter.shown().unwrap_or(0.0);
            }
            if let Ok((mut text_color, text, is_readout)) = texts.get_mut(part) {
                text_color.0 = color;
                if is_readout && let Some(mut text) = text {
                    text.0 = meter.readout();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_readout_is_a_whole_percentage_or_a_dash() {
        let meter = |value| NeonMeter { value };
        assert_eq!(meter(Some(0.8)).readout(), "80%");
        assert_eq!(meter(Some(0.57)).readout(), "57%");
        assert_eq!(meter(Some(1.4)).readout(), "100%");
        assert_eq!(meter(None).readout(), "—");
        assert_eq!(meter(Some(f32::NAN)).readout(), "—", "not a number");
    }
}
