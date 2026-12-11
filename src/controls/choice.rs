//! [`NeonChoice`]: one of a few options side by side, a segmented
//! control drawn over Bevy's headless `RadioGroup`.

use bevy::{
    input_focus::tab_navigation::TabIndex,
    picking::{cursor::EntityCursor, hover::Hovered},
    prelude::*,
    ui::Checked,
    ui_widgets::{ActivateOnPress, RadioButton, RadioGroup, ValueChange},
    window::SystemCursorIcon,
};

use crate::{
    focus::FocusIndicator,
    skin::{self, Skin},
    theme,
};

/// One of a few options, side by side, the chosen one lit: text size
/// "100% | 130% | 160% | 200%", or a palette. Each option is a touch target
/// at least [`theme::TARGET_MIN`] tall, and the options share the width.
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
}

/// Props of a [`NeonChoice`].
#[derive(Default)]
pub struct NeonChoiceProps {
    /// The options' labels, left to right.
    pub options: Vec<String>,
}

/// An option of a [`NeonChoice`], by its index.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct ChoiceOption(pub usize);

/// The player chose another option of a [`NeonChoice`].
#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChoiceChanged {
    /// The choice.
    pub entity: Entity,
    /// The option chosen.
    pub index: usize,
}

impl NeonChoice {
    fn scene(props: NeonChoiceProps) -> impl Scene {
        let options: Vec<_> = props
            .options
            .into_iter()
            .enumerate()
            .map(|(index, label)| {
                let text = skin::TOGGLE_OFF.idle.text;
                bsn! {
                    @skin::skinned(skin::TOGGLE_OFF)
                    RadioButton
                    ActivateOnPress
                    ChoiceOption({index})
                    EntityCursor::System(SystemCursorIcon::Pointer)
                    Hovered
                    Node {
                        flex_grow: 1.,
                        flex_basis: px(0),
                        min_width: px(theme::TARGET_MIN),
                        min_height: px(theme::TARGET_MIN),
                        padding: UiRect::axes(px(8), px(6)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                    }
                    Children [ @theme::display(label, theme::FONT_SM, text) ]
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
            Node {
                column_gap: px(4),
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
    if choice.selected != option.0 {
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
    options: Query<(&ChoiceOption, Has<Checked>)>,
    mut commands: Commands,
) {
    for (choice, children) in &choices {
        for &child in children {
            let Ok((option, checked)) = options.get(child) else {
                continue;
            };
            let chosen = option.0 == choice.selected;
            if chosen && !checked {
                commands.entity(child).insert(Checked);
            } else if !chosen && checked {
                commands.entity(child).remove::<Checked>();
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
