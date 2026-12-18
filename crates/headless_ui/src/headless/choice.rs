//! [`Choice`]: one of a few options, chosen by tapping it (a segmented
//! control), over Bevy's headless `RadioGroup`.

use bevy::{
    prelude::*,
    ui::{Checked, InteractionDisabled},
    ui_widgets::{RadioGroup, ValueChange},
};

use super::PartsMoved;
use crate::hold::{self, Holder};

/// Which of its options a choice has chosen. Put it with a `RadioGroup`
/// whose children are `RadioButton`s marked [`ChoiceOption`]s: the chosen
/// one is `Checked`, and while the choice is `disabled` every option is
/// held `InteractionDisabled`, the chosen one still checked, by the rule
/// of [`crate::hold`]. A lock the game puts on an option, or takes off, is
/// held back meanwhile, and is the option's once nothing in the kit holds
/// it locked.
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
#[derive(Component, Debug, Default)]
#[component(on_remove = hold::released::<Self>)]
pub(crate) struct OfALockedChoice;

impl Holder for OfALockedChoice {
    type Holds = InteractionDisabled;
}

/// Checks the chosen option of every new or changed choice.
pub(super) fn check_choices(
    choices: Query<(&Choice, &Children), Changed<Choice>>,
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

/// An option, the node it is a child of, and whether it is held locked.
type OptionQuery<'w> = (Entity, Option<&'w ChildOf>, Has<OfALockedChoice>);

/// Locks each option of a locked choice, and lets go of every other: an
/// option is held exactly while it is a child of a choice that is
/// `disabled`. In a frame a choice changed, or a part or what is around
/// one came, went or moved ([`PartsMoved`]), so an option put in a locked
/// choice, or taken out of one, or one that stops being an option, is
/// locked or let go of as it is. A frame with none of these costs nothing
/// here.
pub(super) fn lock_choice_options(
    moved: Res<PartsMoved>,
    chosen: Query<(), Changed<Choice>>,
    options: Query<OptionQuery, With<ChoiceOption>>,
    strays: Query<Entity, (With<OfALockedChoice>, Without<ChoiceOption>)>,
    choices: Query<&Choice>,
    mut commands: Commands,
) {
    if !moved.is_changed() && chosen.is_empty() {
        return;
    }
    for (entity, parent, held) in &options {
        let locked = parent
            .and_then(|parent| choices.get(parent.parent()).ok())
            .is_some_and(|choice| choice.disabled);
        if locked != held {
            commands
                .entity(entity)
                .queue_silenced(hold::holding::<OfALockedChoice>(locked));
        }
    }
    for entity in &strays {
        commands
            .entity(entity)
            .queue_silenced(hold::holding::<OfALockedChoice>(false));
    }
}
