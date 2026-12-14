//! [`PastelChoice`]: one of a few options, as a row of chips.

use bevy::{
    input_focus::tab_navigation::TabIndex,
    picking::{cursor::EntityCursor, hover::Hovered},
    prelude::*,
    ui::Checked,
    ui_widgets::RadioButton,
    window::SystemCursorIcon,
};
use headless_ui::{
    a11y::Names,
    focus::FocusIndicator,
    headless::{Choice, ChoiceOption},
};

use crate::{
    scroll::TapToActivate,
    skin::{self, Skin},
    theme,
};

/// One of a few options, as chips side by side (wrapping onto more rows
/// when they don't fit): the chosen one washed lavender and printed with
/// gingham. Each chip is a touch target at least [`theme::TARGET_MIN`]
/// tall.
///
/// Its state is the headless [`Choice`] it comes with, which you patch;
/// tapping an option chooses it and triggers a
/// [`ChoiceChanged`](crate::headless::ChoiceChanged).
///
/// ```ignore
/// bsn! {
///     @PastelChoice { @options: vec!["Tea".into(), "Coffee".into()] }
///     Choice { selected: 1 }
///     on(|changed: On<ChoiceChanged>| info!("chose {}", changed.index))
/// }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(PastelChoiceProps)]
#[reflect(Component, Clone, Default)]
pub struct PastelChoice;

/// Props of a [`PastelChoice`].
#[derive(Default)]
pub struct PastelChoiceProps {
    /// The options' labels, in order.
    pub options: Vec<String>,
}

impl PastelChoice {
    fn scene(props: PastelChoiceProps) -> impl Scene {
        let options: Vec<_> = props
            .options
            .into_iter()
            .enumerate()
            .map(|(index, label)| {
                let text = skin::CHIP_OFF.idle.text;
                bsn! {
                    @skin::skinned(skin::CHIP_OFF)
                    RadioButton
                    TapToActivate
                    ChoiceOption({index})
                    EntityCursor::System(SystemCursorIcon::Pointer)
                    Hovered
                    Node {
                        min_width: px(theme::TARGET_MIN),
                        min_height: px(theme::TARGET_MIN),
                        padding: UiRect::axes(px(18), px(4)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                    }
                    Children [
                        @theme::hand(label, theme::FONT_LG, text)
                        Names
                    ]
                }
            })
            .collect();
        bsn! {
            PastelChoice
            Choice
            // The group takes focus, and arrow keys move the choice.
            TabIndex(0)
            FocusIndicator
            Node {
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(theme::TARGET_GAP),
                row_gap: px(theme::TARGET_GAP),
                align_items: AlignItems::Center,
            }
            Children [ {options} ]
        }
    }
}

/// A chip eases to the chosen skin when chosen, and back when not.
pub(super) fn restyle_chosen(
    insert: On<Insert<Checked>>,
    mut options: Query<&mut Skin, With<ChoiceOption>>,
) {
    if let Ok(mut skin) = options.get_mut(insert.entity) {
        *skin = skin::CHIP_ON;
    }
}

pub(super) fn restyle_unchosen(
    remove: On<Remove<Checked>>,
    mut options: Query<&mut Skin, With<ChoiceOption>>,
) {
    if let Ok(mut skin) = options.get_mut(remove.entity) {
        *skin = skin::CHIP_OFF;
    }
}
