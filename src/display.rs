//! Widgets that show a value without taking input: meters and stat tiles.

use bevy::prelude::*;

use crate::theme;

/// A labelled meter: the label, a track filled to the value with a glow,
/// and the value as a percentage. Without a value it shows a dash and
/// fades its text, for "no data yet".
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
    /// How full the meter is, from 0 to 1; `None` for no value.
    pub value: Option<f32>,
}

/// Props of a [`NeonMeter`].
pub struct NeonMeterProps {
    pub label: String,
    /// The width the label takes, so the tracks of stacked meters line up.
    pub label_width: Val,
    /// The fill's colour.
    pub color: Color,
    /// The fill's glow.
    pub glow: Color,
}

impl Default for NeonMeterProps {
    fn default() -> Self {
        Self {
            label: String::new(),
            label_width: px(90),
            color: theme::MINT,
            glow: theme::GLOW_MINT,
        }
    }
}

impl NeonMeter {
    fn scene(props: NeonMeterProps) -> impl Scene {
        bsn! {
            Node { align_items: AlignItems::Center, column_gap: px(12) }
            Children [
                @theme::display(props.label, theme::FONT_XS, theme::TEXT)
                MeterText
                Node { width: {props.label_width} }
                --
                Node { flex_grow: 1., height: px(8) }
                BackgroundColor(theme::TRACK)
                Children [
                    Node { width: percent(0), height: percent(100) }
                    BackgroundColor({props.color})
                    BoxShadow::new(props.glow, px(0), px(0), px(0), px(10))
                    MeterFill
                ]
                --
                @theme::text("", theme::FONT_SM, theme::TEXT)
                MeterText
                MeterReadout
                Node { width: px(48), justify_content: JustifyContent::End }
            ]
        }
    }

    /// The value as the meter writes it: a whole percentage, or a dash.
    pub fn readout(&self) -> String {
        match self.value {
            Some(value) => format!("{:.0}%", value.clamp(0.0, 1.0) * 100.0),
            None => "—".into(),
        }
    }
}

/// The filled part of a [`NeonMeter`]'s track.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct MeterFill;

/// The text of a [`NeonMeter`] that fades without a value.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct MeterText;

/// The value written beside a [`NeonMeter`]'s track.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct MeterReadout;

/// A large value over a small caption, like "3-BACK" over "BEST LEVEL".
#[derive(SceneComponent, Clone, Debug, Default, Reflect)]
#[scene(NeonStatProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonStat;

/// Props of a [`NeonStat`].
#[derive(Default)]
pub struct NeonStatProps {
    pub value: String,
    pub caption: String,
}

impl NeonStat {
    fn scene(props: NeonStatProps) -> impl Scene {
        bsn! {
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(4),
            }
            Children [
                @theme::display(props.value, theme::FONT_XL, theme::TEXT)
                --
                @theme::caption(props.caption)
            ]
        }
    }
}

pub(crate) struct DisplayPlugin;

impl Plugin for DisplayPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<NeonMeter>()
            .register_type::<MeterFill>()
            .register_type::<MeterText>()
            .register_type::<MeterReadout>()
            .register_type::<NeonStat>()
            .add_systems(Update, update_meters);
    }
}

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

/// Fills each new or changed meter to its value and writes the readout.
fn update_meters(
    meters: Query<(Entity, &NeonMeter), Changed<NeonMeter>>,
    children: Query<&Children>,
    mut fills: Query<&mut Node, With<MeterFill>>,
    mut texts: MeterTexts,
) {
    for (entity, meter) in &meters {
        let fill = meter.value.map_or(0.0, |v| v.clamp(0.0, 1.0) * 100.0);
        let color = if meter.value.is_some() {
            theme::TEXT
        } else {
            theme::TEXT_FAINT
        };
        for part in children.iter_descendants(entity) {
            if let Ok(mut node) = fills.get_mut(part) {
                node.width = percent(fill);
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
    }
}
