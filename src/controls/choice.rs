//! [`NeonChoice`]: one of a few options side by side, a segmented
//! control drawn over Bevy's headless `RadioGroup`.

use bevy::{
    input_focus::tab_navigation::TabIndex,
    picking::{cursor::EntityCursor, hover::Hovered},
    prelude::*,
    ui::{Checked, InteractionDisabled},
    ui_widgets::{RadioButton, RadioGroup, ValueChange},
    window::SystemCursorIcon,
};

use super::Names;
use crate::{
    focus::FocusIndicator,
    scroll::TapToActivate,
    skin::{self, Skin},
    theme,
};

/// One of a few options, the chosen one lit: side by side, sharing the
/// width (text size "100% | 130% | 160% | 200%"), or stacked, each a
/// full-width row (a palette, its colours shown beside its name; see
/// [`NeonChoiceProps::details`]). Each option is a touch target at least
/// [`theme::TARGET_MIN`] tall. Side by side, the options are as wide as
/// each other, and never narrower than the widest label needs: a choice
/// given no width is as wide as that makes it.
///
/// Tapping an option chooses it and triggers a [`ChoiceChanged`] on the
/// choice; arrow keys move the choice while it has focus. Setting
/// [`NeonChoice::selected`] from code moves the light but triggers
/// nothing.
///
/// ```ignore
/// bsn! {
///     @NeonChoice { @options: vec!["OFF".into(), "ON".into()] }
///     NeonChoice { selected: 1 }
///     on(|changed: On<ChoiceChanged>| info!("chose {}", changed.index))
/// }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(NeonChoiceProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonChoice {
    /// The index of the chosen option.
    pub selected: usize,
    /// Whether the choice is locked: its options take no taps or keys,
    /// and show dimmed, the chosen one still lit.
    pub disabled: bool,
}

/// Props of a [`NeonChoice`].
#[derive(Default)]
pub struct NeonChoiceProps {
    /// The options' labels, in order.
    pub options: Vec<String>,
    /// What each option shows beside its label, in order, if anything: a
    /// swatch of the colours it picks, say. Options past the end show only
    /// their label.
    pub details: Vec<Box<dyn SceneList>>,
    /// Whether the options stack, each a full-width row with its details on
    /// the right, rather than sit side by side.
    pub stacked: bool,
}

/// An option of a [`NeonChoice`], by its index.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct ChoiceOption(pub usize);

/// The player chose another option of a [`NeonChoice`] or a
/// [`NeonDropdown`](super::NeonDropdown).
#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChoiceChanged {
    /// The choice or dropdown.
    pub entity: Entity,
    /// The option chosen.
    pub index: usize,
}

impl NeonChoice {
    fn scene(props: NeonChoiceProps) -> impl Scene {
        let stacked = props.stacked;
        let mut details = props.details.into_iter();
        let options: Vec<_> = props
            .options
            .into_iter()
            .enumerate()
            .map(|(index, label)| {
                let text = skin::TOGGLE_OFF.idle.text;
                let detail = details.next().unwrap_or_else(|| Box::new(bsn_list! {}));
                // Side by side, options share the width, their label above
                // their details; stacked, each is a row, label on the left.
                let (direction, justify, padding) = if stacked {
                    (
                        FlexDirection::Row,
                        JustifyContent::SpaceBetween,
                        UiRect::axes(px(12), px(8)),
                    )
                } else {
                    (
                        FlexDirection::Column,
                        JustifyContent::Center,
                        UiRect::axes(px(8), px(6)),
                    )
                };
                bsn! {
                    @skin::skinned(skin::TOGGLE_OFF)
                    RadioButton
                    TapToActivate
                    ChoiceOption({index})
                    EntityCursor::System(SystemCursorIcon::Pointer)
                    Hovered
                    Node {
                        flex_direction: direction,
                        min_width: px(theme::TARGET_MIN),
                        min_height: px(theme::TARGET_MIN),
                        padding: padding,
                        justify_content: justify,
                        align_items: AlignItems::Center,
                        column_gap: theme::SP_MD,
                        row_gap: theme::SP_XS,
                    }
                    Children [
                        @theme::display(label, theme::FONT_SM, text)
                        Names
                        --
                        {detail}
                    ]
                }
            })
            .collect();
        bsn! {
            NeonChoice
            RadioGroup
            // The group takes focus, and arrow keys move the choice.
            TabIndex(0)
            FocusIndicator
            on(choose)
            // Side by side, options are columns of a grid, as wide as each
            // other and as the widest label needs: they share a width given
            // to the choice, and size it when none is.
            Node {
                display: { if stacked { Display::Flex } else { Display::Grid } },
                flex_direction: FlexDirection::Column,
                grid_auto_flow: GridAutoFlow::Column,
                grid_auto_columns: vec![GridTrack::flex(1.0)],
                column_gap: px(4),
                row_gap: px(4),
                align_items: AlignItems::Stretch,
            }
            Children [ {options} ]
        }
    }
}

/// Chooses the option the group reports, and tells the game.
fn choose(
    change: On<ValueChange<Entity>>,
    mut choices: Query<&mut NeonChoice>,
    options: Query<&ChoiceOption>,
    mut commands: Commands,
) {
    let (Ok(mut choice), Ok(option)) = (choices.get_mut(change.source), options.get(change.value))
    else {
        return;
    };
    if !choice.disabled && choice.selected != option.0 {
        choice.selected = option.0;
        commands.trigger(ChoiceChanged {
            entity: change.source,
            index: option.0,
        });
    }
}

/// Lights the chosen option of every new or changed choice.
pub(super) fn light_choices(
    choices: Query<(&NeonChoice, &Children), Changed<NeonChoice>>,
    options: Query<(&ChoiceOption, Has<Checked>, Has<InteractionDisabled>)>,
    mut commands: Commands,
) {
    for (choice, children) in &choices {
        for &child in children {
            let Ok((option, checked, disabled)) = options.get(child) else {
                continue;
            };
            let chosen = option.0 == choice.selected;
            if chosen && !checked {
                commands.entity(child).insert(Checked);
            } else if !chosen && checked {
                commands.entity(child).remove::<Checked>();
            }
            if choice.disabled && !disabled {
                commands.entity(child).insert(InteractionDisabled);
            } else if !choice.disabled && disabled {
                commands.entity(child).remove::<InteractionDisabled>();
            }
        }
    }
}

/// An option eases to the lit skin when chosen, and back when not.
pub(super) fn restyle_chosen(
    insert: On<Insert<Checked>>,
    mut options: Query<&mut Skin, With<ChoiceOption>>,
) {
    if let Ok(mut skin) = options.get_mut(insert.entity) {
        *skin = skin::TOGGLE_ON;
    }
}

pub(super) fn restyle_unchosen(
    remove: On<Remove<Checked>>,
    mut options: Query<&mut Skin, With<ChoiceOption>>,
) {
    if let Ok(mut skin) = options.get_mut(remove.entity) {
        *skin = skin::TOGGLE_OFF;
    }
}
