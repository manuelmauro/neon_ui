//! [`NeonDropdown`]: the neon look of a headless [`Dropdown`]: closed, a
//! button with the chosen option's label, opened, a popup of every option.

use bevy::{
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Button, ValueChange},
};

use crate::{
    headless::{
        Dropdown, DropdownList, DropdownOption, DropdownPlacement, DropdownPopup,
        DropdownPopupSpawned, DropdownPopups, DropdownSystems,
    },
    scroll::{NeonScroll, TapToActivate},
    skin::{self, SkinStripe},
    theme::{self, Tint, tinted},
};

use super::ChoiceChanged;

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
/// [`ChoiceChanged`] on the dropdown. Setting [`NeonDropdown::selected`]
/// from code shows the new option but triggers nothing. The options are in
/// [`DropdownOptions`], which may be replaced while it is shown.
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
    /// its option still shown. Locking an open dropdown closes it.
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
/// other follows.
#[derive(Component, Clone, Copy, Debug, Default)]
struct Agreed {
    selected: usize,
    open: bool,
}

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
    let mark = chosen.then(|| {
        let fill = tinted(Tint::POINTER, BackgroundColor);
        bsn_list! {
            Node { width: px(8), height: px(8), flex_shrink: 0. }
            @{fill}
        }
    });
    bsn! {
        @skin::interactive()
        @skin::skinned(row)
        Button
        TapToActivate
        DropdownOption(index)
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
            Node { flex_grow: 1., flex_shrink: 1., min_width: px(0) }
            --
            {mark}
        ]
    }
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
fn choose(
    change: On<ValueChange<usize>>,
    mut dropdowns: Query<(&mut NeonDropdown, &mut Dropdown)>,
    mut commands: Commands,
) {
    let Ok((mut dropdown, mut headless)) = dropdowns.get_mut(change.source) else {
        return;
    };
    if dropdown.disabled || dropdown.selected == change.value {
        return;
    }
    dropdown.selected = change.value;
    headless.selected = change.value;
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
        Ref<'static, DropdownOptions>,
        Option<&'static DropdownPopups>,
        Has<InteractionDisabled>,
    ),
    Or<(
        Changed<NeonDropdown>,
        Changed<Dropdown>,
        Changed<DropdownOptions>,
    )>,
>;

/// Keeps each new or changed dropdown and its headless [`Dropdown`] in
/// step, and shows it as it is: its label, its chevron and its lock. New
/// options while it is open have the headless dropdown build its popup
/// again.
fn sync_dropdowns(
    mut dropdowns: ChangedDropdowns,
    children: Query<&Children>,
    mut labels: Query<&mut Text, With<DropdownLabel>>,
    mut chevrons: Query<&mut UiTransform, With<DropdownChevron>>,
    mut commands: Commands,
) {
    for (entity, mut dropdown, mut headless, mut agreed, options, popups, locked) in &mut dropdowns
    {
        // Whichever side changed a field since they last agreed leads; the
        // game's change, on this side, wins a tie.
        let selected = if dropdown.selected != agreed.selected {
            dropdown.selected
        } else {
            headless.selected
        };
        let open = if dropdown.open != agreed.open {
            dropdown.open
        } else {
            headless.open
        } && !dropdown.disabled;
        set(&mut dropdown.selected, selected);
        set(&mut dropdown.open, open);
        set(&mut headless.selected, selected);
        set(&mut headless.open, open);
        *agreed = Agreed { selected, open };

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
        if dropdown.disabled && !locked {
            commands.entity(entity).insert(InteractionDisabled);
        } else if !dropdown.disabled && locked {
            commands.entity(entity).remove::<InteractionDisabled>();
        }
        // An open popup with the old options goes; the headless dropdown,
        // still open, builds it again.
        if options.is_changed() {
            for popup in popups.into_iter().flat_map(|popups| popups.iter()) {
                commands.entity(popup).despawn();
            }
        }
    }
}

/// Dropdowns and their headless parts agree, and show it, before the
/// headless part opens or closes their popups.
pub(super) fn plugin(app: &mut App) {
    app.register_type::<NeonDropdown>()
        .register_type::<DropdownOptions>()
        .register_type::<DropdownLabel>()
        .register_type::<DropdownChevron>()
        .add_systems(Update, sync_dropdowns.before(DropdownSystems));
}
