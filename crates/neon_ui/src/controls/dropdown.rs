//! [`NeonDropdown`]: the neon look of a headless [`Dropdown`]: closed, a
//! button with the chosen option's label, opened, a popup of every option.

use bevy::{
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Button, ValueChange},
};

use crate::{
    headless::{
        Dropdown, DropdownLayer, DropdownList, DropdownOption, DropdownPlacement, DropdownPopup,
        DropdownPopupSpawned, SelectedOption,
    },
    popup::Popups,
    scroll::{HeldByScroll, NeonScroll, TapToActivate},
    skin::{self, SkinStripe},
    theme::{self, Tint, tinted},
};

use super::{ChoiceChanged, Names};

/// The space between a dropdown and its popup, in dp.
const GAP: f32 = 4.0;

/// The least space a popup keeps from the edges of the safe area, in dp.
const MARGIN: f32 = 8.0;

/// The least room, in dp, for a popup beside its dropdown that does not
/// fit there whole: under it, a few rows show at once and the rest scroll;
/// with less room on both sides, the popup goes over the dropdown instead.
const MIN_ROOM: f32 = 3.0 * theme::TARGET_MIN;

/// One of a list of options, as a dropdown: closed, a button showing the
/// chosen option's label and a chevron; open, a popup of every option, the
/// chosen one lit and marked. For a choice among more options than fit side
/// by side or comfortably stacked (a language, say); a
/// [`NeonChoice`](super::NeonChoice) shows a few at once.
///
/// It is a drop-in for a [`NeonChoice`](super::NeonChoice): the same
/// `selected` and `disabled`, and picking an option triggers the same
/// [`ChoiceChanged`] on the dropdown, whose observer may refuse it by
/// setting `selected` back. Setting [`NeonDropdown::selected`] from code
/// shows the new option but triggers nothing. The options are in
/// [`DropdownOptions`], which may be replaced while it is shown, an open
/// popup following in place. A choice past the end of the options (fewer
/// of them, say) moves to the last one, and that triggers a
/// [`ChoiceChanged`], so the game keeps an index that exists.
///
/// The behaviour is the headless [`Dropdown`]'s, which it comes with and
/// keeps in step with its own fields. A tap on the button, or Enter, Space
/// or an arrow key while it has focus, opens it; [`NeonDropdown::open`]
/// does too. Open, the popup goes under the dropdown, or over it where
/// there is no room under it, inside the safe area and above the rest of
/// the UI (at [`DROPDOWN_Z`](crate::headless::DROPDOWN_Z)); a popup taller
/// than the room it has scrolls. Keyboard focus moves to the chosen option;
/// the arrow keys, Home and End move it. A tap or Enter on an option picks
/// it and closes the popup; a tap anywhere outside it, Esc or Tab closes it
/// without picking. Focus goes back to the dropdown as it closes, and Esc
/// goes no further, so a modal or overlay behind it stays open.
///
/// ```ignore
/// bsn! {
///     @NeonDropdown { @options: vec!["ENGLISH".into(), "ITALIANO".into()] }
///     NeonDropdown { selected: 1 }
///     on(|changed: On<ChoiceChanged>| info!("chose {}", changed.index))
/// }
/// ```
#[derive(SceneComponent, Clone, Debug, Default, PartialEq, Reflect)]
#[scene(NeonDropdownProps)]
#[reflect(Component, Clone, Default)]
pub struct NeonDropdown {
    /// The index of the chosen option.
    pub selected: usize,
    /// Whether the dropdown is locked: it doesn't open, and shows dimmed,
    /// its option still shown. Locking an open dropdown closes it. It adds
    /// `InteractionDisabled`, and takes away only the one it added: one the
    /// game adds itself stays.
    pub disabled: bool,
    /// Whether its popup is open.
    pub open: bool,
}

/// Props of a [`NeonDropdown`].
#[derive(Default)]
pub struct NeonDropdownProps {
    /// The options' labels, in order.
    pub options: Vec<String>,
}

/// The labels of a [`NeonDropdown`]'s options, in order. Replace them to
/// change the options: the button and an open popup follow.
#[derive(Component, Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DropdownOptions(pub Vec<String>);

/// The label of a [`NeonDropdown`]'s button: the chosen option's.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DropdownLabel;

/// The chevron of a [`NeonDropdown`]'s button: down while closed, up while
/// open.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DropdownChevron;

/// The chosen option and openness a [`NeonDropdown`] and its [`Dropdown`]
/// last agreed on: whichever differs from it since was changed, and the
/// other follows. And the lock `disabled` last put on.
#[derive(Component, Clone, Copy, Debug, Default)]
struct Agreed {
    selected: usize,
    open: bool,
    /// Whether `disabled` was last seen set, and its lock put on.
    locked: bool,
    /// Whether the lock put on added `InteractionDisabled`, which goes
    /// with it; otherwise it was the game's, and stays.
    owns_lock: bool,
}

/// An option row of a [`NeonDropdown`]'s popup, lit by its
/// [`SelectedOption`].
#[derive(Component, Clone, Copy, Debug, Default)]
struct NeonOption;

/// The label of an option row.
#[derive(Component, Clone, Copy, Debug, Default)]
struct OptionLabel;

/// The mark of an option row, shown on the chosen one.
#[derive(Component, Clone, Copy, Debug, Default)]
struct OptionMark;

impl NeonDropdown {
    fn scene(props: NeonDropdownProps) -> impl Scene {
        let text = skin::KEY.idle.text;
        let label = props.options.first().cloned().unwrap_or_default();
        bsn! {
            NeonDropdown
            Dropdown
            Agreed
            DropdownPlacement { gap: GAP, margin: MARGIN, min_room: MIN_ROOM }
            DropdownOptions({props.options})
            @skin::interactive()
            @skin::skinned(skin::KEY)
            Button
            TapToActivate
            on(choose)
            on(fill_popup)
            Node {
                min_width: px(theme::TARGET_MIN),
                min_height: px(theme::TARGET_MIN),
                padding: UiRect::axes(px(12), px(8)),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: theme::SP_MD,
            }
            Children [
                @theme::display(label, theme::FONT_SM, text)
                DropdownLabel
                Names::Value
                Node { flex_grow: 1., flex_shrink: 1., min_width: px(0) }
                --
                @chevron()
            ]
        }
    }
}

/// A chevron drawn with two edges of a square turned on its corner, lit
/// with its button.
fn chevron() -> impl Scene {
    bsn! {
        DropdownChevron
        SkinStripe
        BorderColor
        Node {
            width: px(8),
            height: px(8),
            flex_shrink: 0.,
            border: UiRect::new(px(0), px(2), px(0), px(2)),
            // Turned, its point sits a little low: centre it.
            margin: UiRect::bottom(px(3)),
        }
        UiTransform { rotation: {chevron_turn(false)} }
    }
}

/// How far the chevron is turned: its point down while closed, up while
/// open.
fn chevron_turn(open: bool) -> Rot2 {
    Rot2::degrees(if open { 225.0 } else { 45.0 })
}

/// The framed, scrolling list of a dropdown's options, its option
/// `selected` lit, put in the popup's area.
fn popup_frame(options: &[String], selected: usize) -> impl Scene + use<> {
    let rows: Vec<_> = options
        .iter()
        .enumerate()
        .map(|(index, label)| option_row(index, label.clone(), index == selected))
        .collect();
    let frame = tinted(Tint::EDGE, BorderColor::all);
    let fill = tinted(Tint::VOID, BackgroundColor);
    let glow = tinted(Tint::GLOW_CHROME, |color| {
        BoxShadow::new(color.with_alpha(0.25), px(0), px(0), px(0), px(16))
    });
    bsn! {
        DropdownPopup
        @NeonScroll
        Node {
            position_type: PositionType::Absolute,
            border: UiRect::all(px(1)),
            padding: UiRect::all(theme::SP_XS),
        }
        @{frame}
        @{fill}
        @{glow}
        Children [
            DropdownList
            Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.,
                row_gap: theme::SP_XS,
            }
            Children [ {rows} ]
        ]
    }
}

/// An option in the popup: a row with its label, the chosen one lit and
/// marked.
fn option_row(index: usize, label: String, chosen: bool) -> impl Scene {
    let row = if chosen {
        skin::TOGGLE_ON
    } else {
        skin::TOGGLE_OFF
    };
    let text = row.idle.text;
    let fill = tinted(Tint::POINTER, BackgroundColor);
    let display = mark_display(chosen);
    bsn! {
        @skin::interactive()
        @skin::skinned(row)
        Button
        TapToActivate
        DropdownOption(index)
        NeonOption
        Node {
            min_width: px(theme::TARGET_MIN),
            min_height: px(theme::TARGET_MIN),
            padding: UiRect::axes(px(12), px(8)),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: theme::SP_MD,
        }
        Children [
            // It takes the row's width: shrunk to its least, a label in a
            // script that breaks anywhere (日本語) would stand one
            // character a line.
            @theme::display(label, theme::FONT_SM, text)
            OptionLabel
            Names
            Node { flex_grow: 1., flex_shrink: 1., min_width: px(0) }
            --
            OptionMark
            Node { width: px(8), height: px(8), flex_shrink: 0., display: display }
            @{fill}
        ]
    }
}

/// How an option row's mark shows: only on the chosen one.
fn mark_display(chosen: bool) -> Display {
    if chosen { Display::Flex } else { Display::None }
}

/// Lights an option row as chosen or not, as the headless dropdown marks
/// it: its skin and its mark.
fn light_option(
    row: Entity,
    chosen: bool,
    rows: &mut Query<(&mut skin::Skin, &Children), With<NeonOption>>,
    marks: &mut Query<&mut Node, With<OptionMark>>,
) {
    let Ok((mut skin, children)) = rows.get_mut(row) else {
        return;
    };
    set(
        &mut *skin,
        if chosen {
            skin::TOGGLE_ON
        } else {
            skin::TOGGLE_OFF
        },
    );
    for &child in children {
        if let Ok(mut node) = marks.get_mut(child) {
            set(&mut node.display, mark_display(chosen));
        }
    }
}

fn light_selected(
    add: On<Add<SelectedOption>>,
    mut rows: Query<(&mut skin::Skin, &Children), With<NeonOption>>,
    mut marks: Query<&mut Node, With<OptionMark>>,
) {
    light_option(add.entity, true, &mut rows, &mut marks);
}

fn unlight_unselected(
    remove: On<Remove<SelectedOption>>,
    mut rows: Query<(&mut skin::Skin, &Children), With<NeonOption>>,
    mut marks: Query<&mut Node, With<OptionMark>>,
) {
    light_option(remove.entity, false, &mut rows, &mut marks);
}

/// Fills the popup the headless dropdown spawned with the neon frame and
/// a row per option.
fn fill_popup(
    spawned: On<DropdownPopupSpawned>,
    options: Query<&DropdownOptions, With<NeonDropdown>>,
    mut commands: Commands,
) {
    let Ok(options) = options.get(spawned.entity) else {
        return;
    };
    commands
        .spawn_scene(popup_frame(&options.0, spawned.selected))
        .insert(ChildOf(spawned.area));
}

/// Chooses the option the headless dropdown asks for, and tells the game.
/// Both sides agree on it, and on the popup closing, before the game is
/// told: what its observer sets then (`selected` back, refusing; `open`,
/// opening again) is a change of its own, and wins.
fn choose(
    change: On<ValueChange<usize>>,
    mut dropdowns: Query<(&mut NeonDropdown, &mut Dropdown, &mut Agreed)>,
    mut commands: Commands,
) {
    let Ok((mut dropdown, mut headless, mut agreed)) = dropdowns.get_mut(change.source) else {
        return;
    };
    if dropdown.disabled || dropdown.selected == change.value {
        return;
    }
    dropdown.selected = change.value;
    headless.selected = change.value;
    set(&mut dropdown.open, headless.open);
    agreed.selected = change.value;
    agreed.open = headless.open;
    commands.trigger(ChoiceChanged {
        entity: change.source,
        index: change.value,
    });
}

/// Sets `to` to `value` if it isn't already, so an unchanged one is not
/// marked changed.
fn set<T: PartialEq>(to: &mut T, value: T) {
    if *to != value {
        *to = value;
    }
}

/// The dropdowns that changed, with what they show.
type ChangedDropdowns<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut NeonDropdown,
        &'static mut Dropdown,
        &'static mut Agreed,
        &'static DropdownOptions,
        Has<InteractionDisabled>,
        Has<HeldByScroll>,
    ),
    Or<(
        Changed<NeonDropdown>,
        Changed<Dropdown>,
        Changed<DropdownOptions>,
    )>,
>;

/// Keeps each new or changed dropdown and its headless [`Dropdown`] in
/// step, and shows it as it is: its label, its chevron and its lock. A
/// choice past the end of the options moves to the last one, and the game
/// is told.
fn sync_dropdowns(
    mut dropdowns: ChangedDropdowns,
    children: Query<&Children>,
    mut labels: Query<&mut Text, With<DropdownLabel>>,
    mut chevrons: Query<&mut UiTransform, With<DropdownChevron>>,
    mut commands: Commands,
) {
    for (entity, mut dropdown, mut headless, mut agreed, options, has_lock, held) in &mut dropdowns
    {
        // Whichever side changed a field since they last agreed leads; the
        // game's change, on this side, wins a tie.
        let wanted = if dropdown.selected != agreed.selected {
            dropdown.selected
        } else {
            headless.selected
        };
        let selected = options
            .0
            .len()
            .checked_sub(1)
            .map_or(wanted, |last| wanted.min(last));
        let open = if dropdown.open != agreed.open {
            dropdown.open
        } else {
            headless.open
        } && !dropdown.disabled;
        set(&mut dropdown.selected, selected);
        set(&mut dropdown.open, open);
        set(&mut headless.selected, selected);
        set(&mut headless.open, open);
        (agreed.selected, agreed.open) = (selected, open);
        if selected != wanted {
            commands.trigger(ChoiceChanged {
                entity,
                index: selected,
            });
        }

        let label = options.0.get(selected).cloned().unwrap_or_default();
        for part in children.iter_descendants(entity) {
            if let Ok(mut text) = labels.get_mut(part)
                && text.0 != label
            {
                text.0.clone_from(&label);
            }
            if let Ok(mut transform) = chevrons.get_mut(part) {
                set(&mut transform.rotation, chevron_turn(open));
            }
        }
        // The lock follows `disabled` as it changes, and takes away only
        // an `InteractionDisabled` it added. A scroll's hold shares it: a
        // lock put on during one is told to it by the insert, and owned.
        if dropdown.disabled && !agreed.locked {
            let owns = !has_lock || held;
            if owns {
                commands.entity(entity).insert(InteractionDisabled);
            }
            (agreed.locked, agreed.owns_lock) = (true, owns);
        } else if !dropdown.disabled && agreed.locked {
            if agreed.owns_lock && has_lock {
                commands.entity(entity).remove::<InteractionDisabled>();
            }
            (agreed.locked, agreed.owns_lock) = (false, false);
        }
    }
}

/// The open popups of dropdowns whose options changed.
type NewOptions<'w, 's> = Query<
    'w,
    's,
    (&'static DropdownOptions, &'static Dropdown, &'static Popups),
    (With<NeonDropdown>, Changed<DropdownOptions>),
>;

/// New options show in an open popup in place: its rows relabelled, rows
/// added or taken away, the frame and its scroll kept. The headless
/// dropdown marks the selected one.
fn relabel_popups(
    dropdowns: NewOptions,
    layers: Query<(), With<DropdownLayer>>,
    children: Query<&Children>,
    lists: Query<(), With<DropdownList>>,
    rows: Query<(), With<DropdownOption>>,
    mut labels: Query<&mut Text, With<OptionLabel>>,
    mut commands: Commands,
) {
    for (options, dropdown, popups) in &dropdowns {
        for layer in popups.iter().filter(|&layer| layers.contains(layer)) {
            let Some(list) = children
                .iter_descendants(layer)
                .find(|&e| lists.contains(e))
            else {
                continue;
            };
            let shown: Vec<_> = children
                .get(list)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&row| rows.contains(row))
                .collect();
            for (index, label) in options.0.iter().enumerate() {
                let Some(&row) = shown.get(index) else {
                    commands
                        .spawn_scene(option_row(index, label.clone(), index == dropdown.selected))
                        .insert(ChildOf(list));
                    continue;
                };
                for part in children.iter_descendants(row) {
                    if let Ok(mut text) = labels.get_mut(part)
                        && text.0 != *label
                    {
                        text.0.clone_from(label);
                    }
                }
            }
            for &row in shown.iter().skip(options.0.len()) {
                commands.entity(row).despawn();
            }
        }
    }
}

/// Dropdowns and their headless parts agree, and show it, and open popups
/// take in new options, as the parts' phase: before the states follow the
/// lock, and before the headless part opens, closes or updates their
/// popups.
pub(super) fn plugin(app: &mut App) {
    app.register_type::<NeonDropdown>()
        .register_type::<DropdownOptions>()
        .register_type::<DropdownLabel>()
        .register_type::<DropdownChevron>()
        .add_observer(light_selected)
        .add_observer(unlight_unselected)
        .add_systems(
            Update,
            // A row added for a new option is marked selected if it is
            // the choice the sync has just moved into the options' range.
            (sync_dropdowns, relabel_popups)
                .chain()
                .in_set(headless_ui::schedule::UiPhase::Parts),
        );
}
