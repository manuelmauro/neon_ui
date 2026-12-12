//! [`NeonDropdown`]: one of a list of options, shown closed as a button
//! with the chosen option's label, opened as a popup of every option.

use bevy::{
    input::{ButtonState, keyboard::KeyboardInput},
    input_focus::{FocusCause, FocusedInput, InputFocus, InputFocusVisible},
    picking::{Pickable, events::PointerPress},
    prelude::*,
    ui::{ComputedUiTargetCamera, InteractionDisabled, UiSystems},
    ui_widgets::{Activate, Button},
};

use crate::{
    safe_area::SafeAreaRoot,
    scroll::{NeonScroll, TapToActivate},
    skin::{self, SkinStripe},
    theme::{self, Tint, tinted},
};

use super::ChoiceChanged;

/// How high an open dropdown's popup is drawn: over the rest of the UI,
/// [`NeonModal`](crate::containers::NeonModal)s and overlays a little above
/// them included.
pub const DROPDOWN_Z: i32 = 100;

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
/// A tap on the button, or Enter, Space or an arrow key while it has
/// focus, opens it; [`NeonDropdown::open`] does too. Open, the popup goes
/// under the dropdown, or over it where there is no room under it, inside
/// the safe area and above the rest of the UI (at [`DROPDOWN_Z`]); a popup
/// taller than the room it has scrolls. Keyboard focus moves to the chosen
/// option; the arrow keys, Home and End move it. A tap or Enter on an option
/// picks it and closes the popup; a tap anywhere outside it, Esc or Tab
/// closes it without picking. Focus goes back to the dropdown as it closes,
/// and Esc goes no further, so a modal or overlay behind it stays open.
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

/// The open popup of a [`NeonDropdown`], by the dropdown: a layer over the
/// whole window (a press on it, outside the options, closes the popup),
/// with the popup inside it. It is a UI root of its own, so no panel or
/// scroll around the dropdown clips it; it goes when the popup closes, and
/// with its dropdown.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = DropdownPopups)]
pub struct PopupOf(#[entities] pub Entity);

/// The open popup of a [`NeonDropdown`], if any (see [`PopupOf`]).
#[derive(Component, Debug, Default, PartialEq, Eq)]
#[relationship_target(relationship = PopupOf, linked_spawn)]
pub struct DropdownPopups(Vec<Entity>);

/// The framed, scrolling list of options in an open [`NeonDropdown`]'s
/// popup.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DropdownPopup;

/// An option in an open [`NeonDropdown`]'s popup, by its index.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DropdownOption(pub usize);

/// The option chosen when a popup was built: a new choice builds it again.
#[derive(Component, Clone, Copy, Debug, Default)]
struct BuiltFor(usize);

/// The column of options inside a [`DropdownPopup`]: it never shrinks, so
/// its height is the popup's whole height.
#[derive(Component, Clone, Copy, Debug, Default)]
struct OptionList;

/// The area a popup is placed in: the window's safe area.
#[derive(Component, Clone, Copy, Debug, Default)]
struct PopupArea;

/// An option to scroll into view once it is laid out: the one focus moved
/// to.
#[derive(Component, Clone, Copy, Debug, Default)]
struct ScrollIntoView;

impl NeonDropdown {
    fn scene(props: NeonDropdownProps) -> impl Scene {
        let text = skin::KEY.idle.text;
        let label = props.options.first().cloned().unwrap_or_default();
        bsn! {
            NeonDropdown
            DropdownOptions({props.options})
            @skin::interactive()
            @skin::skinned(skin::KEY)
            Button
            TapToActivate
            on(toggle)
            on(open_with_arrows)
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

/// The popup of a dropdown, its option `selected` lit. It is spawned as a
/// root, then tied to its dropdown with [`PopupOf`].
fn popup(options: &[String], selected: usize) -> impl Scene + use<> {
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
        BuiltFor(selected)
        // The whole window: a press here is outside the options.
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            top: px(0),
            bottom: px(0),
        }
        GlobalZIndex(DROPDOWN_Z)
        on(close_on_outside_press)
        on(popup_keys)
        Children [
            // The safe area; presses go through it to the layer.
            PopupArea
            SafeAreaRoot
            Pickable { should_block_lower: false, is_hoverable: false }
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
            }
            Children [
                DropdownPopup
                @NeonScroll
                // Hidden until placed (see `place_popups`).
                Visibility::Hidden
                Node {
                    position_type: PositionType::Absolute,
                    border: UiRect::all(px(1)),
                    padding: UiRect::all(theme::SP_XS),
                }
                @{frame}
                @{fill}
                @{glow}
                Children [
                    OptionList
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_shrink: 0.,
                        row_gap: theme::SP_XS,
                    }
                    Children [ {rows} ]
                ]
            ]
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
        on(pick)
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

/// A tap, Enter or Space on the button opens the popup, or closes it.
fn toggle(activate: On<Activate>, mut dropdowns: Query<&mut NeonDropdown>) {
    if let Ok(mut dropdown) = dropdowns.get_mut(activate.entity)
        && !dropdown.disabled
    {
        dropdown.open = !dropdown.open;
    }
}

/// An arrow key on the closed dropdown opens it, as on a phone's or a
/// browser's select.
fn open_with_arrows(
    mut key: On<FocusedInput<KeyboardInput>>,
    mut dropdowns: Query<&mut NeonDropdown>,
) {
    let input = &key.event().input;
    if input.state != ButtonState::Pressed
        || !matches!(input.key_code, KeyCode::ArrowDown | KeyCode::ArrowUp)
    {
        return;
    }
    let focused = key.focused_entity;
    if let Ok(mut dropdown) = dropdowns.get_mut(focused)
        && !dropdown.disabled
        && !dropdown.open
    {
        key.propagate(false);
        dropdown.open = true;
    }
}

/// The dropdown whose popup `entity` is in.
fn dropdown_of(
    entity: Entity,
    parents: &Query<&ChildOf>,
    popups: &Query<&PopupOf>,
) -> Option<Entity> {
    std::iter::once(entity)
        .chain(parents.iter_ancestors(entity))
        .find_map(|e| popups.get(e).ok())
        .map(|popup| popup.0)
}

/// A tap or Enter on an option picks it: the dropdown closes with focus
/// back on it, and tells the game if the choice changed.
fn pick(
    activate: On<Activate>,
    options: Query<&DropdownOption>,
    parents: Query<&ChildOf>,
    popups: Query<&PopupOf>,
    mut dropdowns: Query<&mut NeonDropdown>,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    let Ok(option) = options.get(activate.entity) else {
        return;
    };
    let Some(entity) = dropdown_of(activate.entity, &parents, &popups) else {
        return;
    };
    let Ok(mut dropdown) = dropdowns.get_mut(entity) else {
        return;
    };
    if dropdown.disabled {
        return;
    }
    dropdown.open = false;
    focus.set(entity, FocusCause::Navigated);
    if dropdown.selected != option.0 {
        dropdown.selected = option.0;
        commands.trigger(ChoiceChanged {
            entity,
            index: option.0,
        });
    }
}

/// A press on the layer, outside the options, closes the popup and does
/// nothing else: what is under it is not pressed.
fn close_on_outside_press(
    mut press: On<PointerPress>,
    popups: Query<&PopupOf>,
    mut dropdowns: Query<&mut NeonDropdown>,
) {
    if press.entity != press.original_event_target() {
        return;
    }
    press.propagate(false);
    if let Ok(popup) = popups.get(press.entity)
        && let Ok(mut dropdown) = dropdowns.get_mut(popup.0)
    {
        dropdown.open = false;
    }
}

/// Keys in an open popup: the arrow keys, Home and End move focus among the
/// options; Esc closes the popup and is spent; Tab closes it and goes on
/// from the dropdown, to the next control.
fn popup_keys(
    mut key: On<FocusedInput<KeyboardInput>>,
    popups: Query<&PopupOf>,
    children: Query<&Children>,
    options: Query<&DropdownOption>,
    mut dropdowns: Query<&mut NeonDropdown>,
    (mut focus, mut visible): (ResMut<InputFocus>, ResMut<InputFocusVisible>),
    mut commands: Commands,
) {
    let layer = key.event_target();
    let Ok(&PopupOf(entity)) = popups.get(layer) else {
        return;
    };
    let input = key.event().input.clone();
    if input.state != ButtonState::Pressed {
        // Esc closed the popup going down; coming up, it is spent too.
        if input.key_code == KeyCode::Escape {
            key.propagate(false);
        }
        return;
    }
    let Ok(mut dropdown) = dropdowns.get_mut(entity) else {
        return;
    };
    match input.key_code {
        KeyCode::Escape => {
            key.propagate(false);
            dropdown.open = false;
            focus.set(entity, FocusCause::Navigated);
        }
        KeyCode::Tab => {
            // Tab navigation, at the window, moves on from the dropdown.
            dropdown.open = false;
            focus.set(entity, FocusCause::Navigated);
        }
        KeyCode::ArrowDown | KeyCode::ArrowUp | KeyCode::Home | KeyCode::End => {
            key.propagate(false);
            let mut rows: Vec<_> = children
                .iter_descendants(layer)
                .filter_map(|e| options.get(e).ok().map(|option| (option.0, e)))
                .collect();
            rows.sort_unstable_by_key(|&(index, _)| index);
            let Some(last) = rows.len().checked_sub(1) else {
                return;
            };
            let at = rows
                .iter()
                .position(|&(_, e)| Some(e) == focus.get())
                .unwrap_or_else(|| dropdown.selected.min(last));
            let to = match input.key_code {
                KeyCode::ArrowDown => (at + 1).min(last),
                KeyCode::ArrowUp => at.saturating_sub(1),
                KeyCode::Home => 0,
                _ => last,
            };
            let row = rows[to].1;
            focus.set(row, FocusCause::Navigated);
            visible.0 = true;
            commands.entity(row).try_insert(ScrollIntoView);
        }
        _ => {}
    }
}

/// The dropdowns that changed, with what they show.
type ChangedDropdowns<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut NeonDropdown,
        Ref<'static, DropdownOptions>,
        Option<&'static DropdownPopups>,
        Has<InteractionDisabled>,
        Option<&'static ComputedUiTargetCamera>,
    ),
    Or<(Changed<NeonDropdown>, Changed<DropdownOptions>)>,
>;

/// Shows each new or changed dropdown as it is: its label, its chevron, its
/// lock, and its popup, opened, closed or built again for new options or a
/// new choice. Focus inside a popup that closes goes back to its dropdown.
fn sync_dropdowns(
    mut dropdowns: ChangedDropdowns,
    children: Query<&Children>,
    mut labels: Query<&mut Text, With<DropdownLabel>>,
    mut chevrons: Query<&mut UiTransform, With<DropdownChevron>>,
    built: Query<&BuiltFor>,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    for (entity, mut dropdown, options, popups, locked, camera) in &mut dropdowns {
        if dropdown.disabled && dropdown.open {
            dropdown.open = false;
        }
        let label = options
            .0
            .get(dropdown.selected)
            .cloned()
            .unwrap_or_default();
        for part in children.iter_descendants(entity) {
            if let Ok(mut text) = labels.get_mut(part)
                && text.0 != label
            {
                text.0.clone_from(&label);
            }
            if let Ok(mut transform) = chevrons.get_mut(part) {
                let turn = chevron_turn(dropdown.open);
                if transform.rotation != turn {
                    transform.rotation = turn;
                }
            }
        }
        if dropdown.disabled && !locked {
            commands.entity(entity).insert(InteractionDisabled);
        } else if !dropdown.disabled && locked {
            commands.entity(entity).remove::<InteractionDisabled>();
        }

        let shown: Vec<Entity> = popups.map(|p| p.0.clone()).unwrap_or_default();
        let current = shown.iter().all(|&popup| {
            built
                .get(popup)
                .is_ok_and(|built| built.0 == dropdown.selected)
        }) && !options.is_changed();
        if dropdown.open && !shown.is_empty() && current {
            continue;
        }
        let refocus = focus.get().is_some_and(|focused| {
            shown.iter().any(|&popup| {
                focused == popup || children.iter_descendants(popup).any(|e| e == focused)
            })
        });
        for popup in shown {
            commands.entity(popup).despawn();
        }
        if !dropdown.open {
            if refocus {
                focus.set(entity, FocusCause::Navigated);
            }
            continue;
        }
        let mut layer = commands.spawn_scene(popup(&options.0, dropdown.selected));
        layer.insert(PopupOf(entity));
        if let Some(camera) = camera.and_then(ComputedUiTargetCamera::get) {
            layer.insert(UiTargetCamera(camera));
        }
        let layer = layer.id();
        let selected = dropdown.selected;
        commands.queue(move |world: &mut World| focus_option(world, layer, selected));
    }
}

/// Moves focus to option `index` of the popup `layer` (the first if it has
/// none such), and scrolls it into view once laid out.
fn focus_option(world: &mut World, layer: Entity, index: usize) {
    let mut rows = Vec::new();
    let mut stack = vec![layer];
    while let Some(entity) = stack.pop() {
        let Ok(entity) = world.get_entity(entity) else {
            continue;
        };
        if let Some(option) = entity.get::<DropdownOption>() {
            rows.push((option.0, entity.id()));
        }
        stack.extend(entity.get::<Children>().into_iter().flatten());
    }
    rows.sort_unstable_by_key(|&(i, _)| i);
    let Some(&(_, row)) = rows.iter().find(|&&(i, _)| i == index).or(rows.first()) else {
        return;
    };
    world.entity_mut(row).insert(ScrollIntoView);
    if let Some(mut focus) = world.get_resource_mut::<InputFocus>() {
        focus.set(row, FocusCause::Navigated);
    }
}

/// Where a popup goes, in dp from the top left of the area it is placed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub max_height: f32,
}

/// Places a popup `height` dp tall (all of it, unscrolled) for a dropdown
/// at `anchor`, in an area `area` dp large, kept [`MARGIN`] from its
/// edges: as wide as the dropdown and in line with it, moved in if that
/// leaves the area; under it if it fits there, or else over it; or else on
/// the side with more room, scrolling, if that is at least [`MIN_ROOM`]; or
/// else over the dropdown, centred in the area and as tall as it.
pub(crate) fn place(anchor: Rect, height: f32, area: Vec2) -> Placement {
    let room = Rect::from_corners(
        Vec2::splat(MARGIN),
        (area - MARGIN).max(Vec2::splat(MARGIN)),
    );
    let width = anchor.width().min(room.width());
    // Not `clamp`: rounding may leave its bounds a hair the wrong way round.
    let left = anchor.min.x.min(room.max.x - width).max(room.min.x);
    let below = room.max.y - (anchor.max.y + GAP);
    let above = anchor.min.y - GAP - room.min.y;
    let under = |max_height: f32| (anchor.max.y + GAP, max_height);
    let over = |max_height: f32| (anchor.min.y - GAP - height.min(max_height), max_height);
    let (top, max_height) = if height <= below {
        under(below)
    } else if height <= above {
        over(above)
    } else if below.max(above) >= MIN_ROOM {
        if below >= above {
            under(below)
        } else {
            over(above)
        }
    } else {
        let tall = room.height();
        (room.min.y + (tall - height).max(0.0) / 2.0, tall)
    };
    Placement {
        left,
        top,
        width,
        max_height: max_height.max(0.0),
    }
}

/// Lays out what places the open popups: the dropdowns, their popups and
/// the areas they go in.
type Placing<'w, 's> = (
    Query<'w, 's, (&'static PopupOf, &'static Children)>,
    Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
);

/// Places each open popup by its dropdown (see [`place`]) once both are
/// laid out, and shows it once it is laid out where it goes: hidden until
/// then, it never shows a frame at the wrong place.
fn place_popups(
    (layers, laid_out): Placing,
    areas: Query<&Children, With<PopupArea>>,
    mut frames: Query<(&mut Node, &mut Visibility, &ComputedNode, &Children), With<DropdownPopup>>,
    lists: Query<&ComputedNode, With<OptionList>>,
) {
    for (&PopupOf(dropdown), layer_children) in &layers {
        let Some((area, area_children)) = layer_children
            .iter()
            .find_map(|e| areas.get(e).ok().map(|children| (e, children)))
        else {
            continue;
        };
        let (Ok((anchor_node, anchor_at)), Ok((area_node, area_at))) =
            (laid_out.get(dropdown), laid_out.get(area))
        else {
            continue;
        };
        if anchor_node.is_empty() || area_node.is_empty() {
            continue;
        }
        let scale = area_node.inverse_scale_factor;
        let area_rect = Rect::from_center_size(area_at.translation, area_node.size());
        let anchor = Rect::from_center_size(anchor_at.translation, anchor_node.size());
        let anchor = Rect::from_corners(
            (anchor.min - area_rect.min) * scale,
            (anchor.max - area_rect.min) * scale,
        );
        for &frame in area_children {
            let Ok((mut node, mut visibility, frame_node, frame_children)) = frames.get_mut(frame)
            else {
                continue;
            };
            let Some(list) = frame_children.iter().find_map(|e| lists.get(e).ok()) else {
                continue;
            };
            let edges = frame_node.border.min_inset
                + frame_node.border.max_inset
                + frame_node.padding.min_inset
                + frame_node.padding.max_inset;
            let height = (list.size().y + edges.y) * scale;
            let at = place(anchor, height, area_rect.size() * scale);
            let placed = (px(at.left), px(at.top), px(at.width), px(at.max_height));
            if (node.left, node.top, node.width, node.max_height) != placed {
                (node.left, node.top, node.width, node.max_height) = placed;
            } else if *visibility == Visibility::Hidden && !list.is_empty() {
                *visibility = Visibility::Inherited;
            }
        }
    }
}

/// Scrolls the option focus moved to into view in its popup, once it is
/// laid out.
fn scroll_into_view(
    rows: Query<(Entity, &ComputedNode, &UiGlobalTransform, &ChildOf), With<ScrollIntoView>>,
    lists: Query<&ChildOf, With<OptionList>>,
    mut frames: Query<
        (&ComputedNode, &UiGlobalTransform, &mut ScrollPosition),
        With<DropdownPopup>,
    >,
    mut commands: Commands,
) {
    for (row, row_node, row_at, list) in &rows {
        let Ok(frame) = lists.get(list.parent()) else {
            commands.entity(row).remove::<ScrollIntoView>();
            continue;
        };
        let Ok((frame_node, frame_at, mut position)) = frames.get_mut(frame.parent()) else {
            continue;
        };
        if row_node.is_empty() || frame_node.is_empty() {
            continue;
        }
        let scale = frame_node.inverse_scale_factor;
        let inset = frame_node.border.min_inset.y + frame_node.padding.min_inset.y;
        let view_top = frame_at.translation.y - frame_node.size().y / 2.0 + inset;
        let view_bottom = frame_at.translation.y + frame_node.size().y / 2.0
            - frame_node.border.max_inset.y
            - frame_node.padding.max_inset.y;
        let row_top = row_at.translation.y - row_node.size().y / 2.0;
        let row_bottom = row_at.translation.y + row_node.size().y / 2.0;
        let by = if row_top < view_top {
            row_top - view_top
        } else if row_bottom > view_bottom {
            row_bottom - view_bottom
        } else {
            0.0
        };
        if by != 0.0 {
            position.y = (position.y + by * scale).max(0.0);
        }
        commands.entity(row).remove::<ScrollIntoView>();
    }
}

/// Dropdowns follow their state in `Update`; popups are placed, and
/// focused options scrolled into view, after layout.
pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, sync_dropdowns).add_systems(
        PostUpdate,
        (place_popups, scroll_into_view).after(UiSystems::Layout),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Vec2 = Vec2::new(400.0, 800.0);

    fn anchor(top: f32) -> Rect {
        Rect::new(20.0, top, 220.0, top + 48.0)
    }

    /// A popup that fits under its dropdown goes there, as wide as it.
    #[test]
    fn a_popup_goes_under_its_dropdown() {
        let at = place(anchor(100.0), 200.0, AREA);
        assert_eq!(
            at,
            Placement {
                left: 20.0,
                top: 152.0,
                width: 200.0,
                max_height: 800.0 - MARGIN - 152.0,
            }
        );
    }

    /// With no room under its dropdown, it goes over it.
    #[test]
    fn a_popup_goes_over_its_dropdown_without_room_under_it() {
        let at = place(anchor(700.0), 200.0, AREA);
        assert_eq!(at.top, 700.0 - GAP - 200.0);
        assert_eq!(at.max_height, 700.0 - GAP - MARGIN);
    }

    /// Too tall for either side, it takes the side with more room, and
    /// scrolls in it.
    #[test]
    fn a_tall_popup_scrolls_on_the_side_with_more_room() {
        let under = place(anchor(300.0), 2000.0, AREA);
        assert_eq!(under.top, 352.0);
        assert_eq!(under.max_height, 800.0 - MARGIN - 352.0);

        let over = place(anchor(500.0), 2000.0, AREA);
        assert_eq!(over.top, MARGIN);
        assert_eq!(over.max_height, 500.0 - GAP - MARGIN);
    }

    /// With too little room on both sides, it goes over its dropdown,
    /// centred, as tall as the area allows.
    #[test]
    fn a_popup_with_no_room_beside_its_dropdown_covers_it() {
        let area = Vec2::new(400.0, 300.0);
        let tall = place(Rect::new(20.0, 120.0, 220.0, 168.0), 1000.0, area);
        assert_eq!(tall.top, MARGIN);
        assert_eq!(tall.max_height, 300.0 - 2.0 * MARGIN);
        let short = place(Rect::new(20.0, 120.0, 220.0, 168.0), 200.0, area);
        assert_eq!(short.top, MARGIN + (300.0 - 2.0 * MARGIN - 200.0) / 2.0);
    }

    /// A dropdown partly out of the area, or wider than it, still opens a
    /// popup inside it.
    #[test]
    fn a_popup_stays_inside_the_area() {
        let wide = place(Rect::new(-50.0, 100.0, 500.0, 148.0), 100.0, AREA);
        assert_eq!((wide.left, wide.width), (MARGIN, 400.0 - 2.0 * MARGIN));
        let right = place(Rect::new(300.0, 100.0, 450.0, 148.0), 100.0, AREA);
        assert_eq!(right.left + right.width, 400.0 - MARGIN);
    }
}
