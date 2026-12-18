//! [`Choice`]: one of a few options, chosen by tapping it (a segmented
//! control), over Bevy's headless `RadioGroup`.

use bevy::{
    prelude::*,
    ui::{Checked, InteractionDisabled},
    ui_widgets::{RadioGroup, ValueChange},
};

use crate::hold::{self, Holding, Kept};

/// Which of its options a choice has chosen. Put it with a `RadioGroup`
/// whose children are `RadioButton`s marked [`ChoiceOption`]s: the chosen
/// one is `Checked`, and while the choice is `disabled` every option is
/// held `InteractionDisabled`, the chosen one still checked. A lock the
/// game puts on an option, or takes off, is held back meanwhile, and is
/// the option's once the choice is unlocked.
///
/// Tapping an option (or the arrow keys, through the group) chooses it and
/// triggers a [`ChoiceChanged`] on the choice. Setting
/// [`selected`](Choice::selected) from code moves the check but triggers
/// nothing. A kit's choice control comes with one, to patch:
///
/// ```ignore
/// bsn! {
///     @NeonChoice { @options: vec!["OFF".into(), "ON".into()] }
///     Choice { selected: 1 }
///     on(|changed: On<ChoiceChanged>| info!("chose {}", changed.index))
/// }
/// ```
#[derive(Component, Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(RadioGroup)]
pub struct Choice {
    /// The index of the chosen option.
    pub selected: usize,
    /// Whether the choice is locked: its options take no taps or keys,
    /// the chosen one still chosen.
    pub disabled: bool,
}

/// An option of a [`Choice`], by its index.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct ChoiceOption(pub usize);

/// The player chose another option of a [`Choice`] (or of a kit's
/// dropdown, which reports its picks the same way).
#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChoiceChanged {
    /// The choice or dropdown.
    pub entity: Entity,
    /// The option chosen.
    pub index: usize,
}

/// Chooses the option the group reports, and tells the game.
pub(super) fn choose(
    change: On<ValueChange<Entity>>,
    mut choices: Query<&mut Choice>,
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

/// An option of a locked choice: held locked.
#[derive(Component, Debug)]
pub(crate) struct OfALockedChoice;

impl Holding for OfALockedChoice {
    fn seize(node: &mut EntityWorldMut) -> Self {
        Kept::<InteractionDisabled>::seize(node);
        OfALockedChoice
    }

    fn put_back(self, node: &mut EntityWorldMut) {
        Kept::<InteractionDisabled>::put_back(node);
    }
}

/// Checks the chosen option of every new or changed choice, and locks or
/// lets go of its options.
pub(super) fn check_choices(
    choices: Query<(&Choice, &Children), Changed<Choice>>,
    options: Query<(&ChoiceOption, Has<Checked>, Has<OfALockedChoice>)>,
    mut commands: Commands,
) {
    for (choice, children) in &choices {
        for &child in children {
            let Ok((option, checked, held)) = options.get(child) else {
                continue;
            };
            let chosen = option.0 == choice.selected;
            if chosen && !checked {
                commands.entity(child).insert(Checked);
            } else if !chosen && checked {
                commands.entity(child).remove::<Checked>();
            }
            if choice.disabled != held {
                commands
                    .entity(child)
                    .queue_silenced(hold::holding::<OfALockedChoice>(choice.disabled));
            }
        }
    }
}
