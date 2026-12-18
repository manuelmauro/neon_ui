//! [`Dropdown`]: one of a list of options, picked from a popup it opens.

use crate::schedule::UiPhase;
use accesskit::{NodeId, Role};
use bevy::{
    a11y::AccessibilityNode,
    ecs::system::SystemParam,
    input::{ButtonState, keyboard::KeyboardInput},
    input_focus::{AcquireFocus, FocusCause, FocusedInput, InputFocus, InputFocusVisible},
    picking::{Pickable, events::PointerPress},
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, ValueChange},
};

use crate::{
    anim::Faded,
    hold::{self, Holder},
    popup::{PopupOf, Popups, UiTree},
    safe_area::SafeAreaRoot,
};

/// How high an open dropdown's popup is drawn: over the rest of the UI,
/// modals and overlays a little above it included.
pub const DROPDOWN_Z: i32 = 100;

/// One of a list of options, picked from a popup the dropdown opens. Put
/// it on a Bevy [`Button`](bevy::ui_widgets::Button), or anything else
/// that triggers [`Activate`] and takes focus.
///
/// An [`Activate`] on the dropdown (a tap, or Enter or Space while it has
/// focus) opens it, or closes it; so does an arrow key while it has focus
/// and is closed, and so does setting [`Dropdown::open`]. Locked, with
/// [`InteractionDisabled`] (which [`Dropdown::disabled`] holds on it), it
/// doesn't open, and an open one closes; so does
/// one hidden, by `Visibility::Hidden` or `Display::None` on it or around
/// it. While it is laid out to no size its popup hides, and takes no
/// presses.
///
/// Open, it spawns its popup as a UI root of its own, a
/// [`DropdownLayer`] tied to it with [`PopupOf`], drawn at [`DROPDOWN_Z`]
/// over the whole window by the dropdown's UI camera: no panel or scroll
/// around the dropdown clips it, and presses and keys in it don't go up
/// through the dropdown and what is around it. It is under the dropdown
/// all the same for a fade, which fades it and makes it inert with the
/// dropdown. It goes when the popup closes, with its dropdown, and when
/// the entity loses its `Dropdown`. A press on it, outside the options,
/// closes the popup. In it is an area kept inside the safe area, and the
/// dropdown triggers [`DropdownPopupSpawned`] for a look to fill it: with
/// a [`DropdownPopup`] frame holding a [`DropdownList`] column of
/// [`DropdownOption`] buttons, one per option. The frame is hidden until
/// placed by the dropdown (see [`DropdownPlacement`]), and scrolls if
/// taller than the room it has.
///
/// Keyboard focus moves to the selected option, scrolled into view once
/// the popup is placed; the arrow keys, Home and End move it. A press in
/// the popup off the options leaves focus in it. An [`Activate`] on an
/// option of the open popup (a tap or Enter) closes it and, if it is
/// another option, triggers a `ValueChange<usize>` on the dropdown with
/// its index; Esc, Tab or a press outside the options closes it without
/// picking. Focus goes back to the dropdown as it closes, Tab then moves
/// on to the next control, and Esc goes no further, so a modal behind it
/// stays open. A game's own Back (Android's, say) closes the open popups
/// first with [`OpenDropdowns`].
///
/// Like Bevy's headless widgets it is controlled: an observer of the
/// `ValueChange` sets `selected` (or refuses the change), and
/// [`dropdown_self_update`] is one that always accepts. The selected
/// option of an open popup has [`SelectedOption`], moved in place when
/// `selected` changes.
///
/// To assistive technology (through its `AccessibilityNode`, as Bevy's
/// headless widgets do it) the dropdown is a combo box, expanded while
/// open and then controlling its popup's [`DropdownList`], a list box;
/// each option is a list box option, the selected one selected. Options a
/// look adds to or takes from the open popup are taken in, focus going to
/// the selected one if its own option went; despawning the popup while
/// `open` stays set builds it again.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(DropdownPlacement)]
pub struct Dropdown {
    /// The index of the selected option.
    pub selected: usize,
    /// Whether its popup is open.
    pub open: bool,
    /// Whether it is locked: it holds `InteractionDisabled` on the
    /// dropdown while set, by the rule of [`crate::hold`]. A lock the game
    /// puts on the dropdown itself, or takes off, meanwhile or at any
    /// time, is the dropdown's once nothing in the kit holds it locked.
    pub disabled: bool,
}

/// A dropdown whose [`Dropdown::disabled`] is set: held locked.
#[derive(Component, Debug, Default)]
#[component(on_remove = hold::released::<Self>)]
pub(crate) struct LockedDropdown;

impl Holder for LockedDropdown {
    type Holds = InteractionDisabled;
}

/// Locks each new or changed dropdown that is `disabled`, and lets go of
/// each that no longer is.
fn lock_dropdowns(
    dropdowns: Query<(Entity, &Dropdown, Has<LockedDropdown>), Changed<Dropdown>>,
    mut commands: Commands,
) {
    for (entity, dropdown, held) in &dropdowns {
        if dropdown.disabled != held {
            commands
                .entity(entity)
                .queue_silenced(hold::holding::<LockedDropdown>(dropdown.disabled));
        }
    }
}

/// Lets go of the lock of a node that is no longer a dropdown, as it
/// stops being one.
fn unlock_undropped(remove: On<Remove<Dropdown>>, mut commands: Commands) {
    commands
        .entity(remove.entity)
        .queue_silenced(hold::holding::<LockedDropdown>(false));
}

/// Where a [`Dropdown`]'s popup goes, in dp: under the dropdown, `gap`
/// away, or over it where there is no room under it, keeping `margin`
/// from the edges of the safe area. A popup that fits on neither side goes
/// on the side with more room and scrolls, if that is at least `min_room`;
/// with less on both sides, it covers the dropdown.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DropdownPlacement {
    /// The space between the dropdown and its popup.
    pub gap: f32,
    /// The least space the popup keeps from the edges of the safe area.
    pub margin: f32,
    /// The least room beside the dropdown for a popup that does not fit
    /// there whole, as it scrolls: a few rows' worth.
    pub min_room: f32,
}

impl Default for DropdownPlacement {
    fn default() -> Self {
        Self {
            gap: 4.0,
            margin: 8.0,
            // Three rows of 48 dp, the common least touch target.
            min_room: 144.0,
        }
    }
}

/// The layer of an open [`Dropdown`]'s popup: the UI root it spawns over
/// the whole window, tied to it with [`PopupOf`]. Of the dropdown's
/// [`Popups`], these are its own; it leaves any other alone.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DropdownLayer;

/// The dropdown's own popup layers among `popups`: those with a
/// [`DropdownLayer`].
fn own_layers<'a>(
    popups: Option<&'a Popups>,
    layers: &'a Query<(), With<DropdownLayer>>,
) -> impl Iterator<Item = Entity> + 'a {
    popups
        .into_iter()
        .flatten()
        .copied()
        .filter(|&popup| layers.contains(popup))
}

/// Triggered on a [`Dropdown`] when it spawns its popup, opening or built
/// again: the look fills `area` with a [`DropdownPopup`]. Later changes
/// are shown in place: the selected option by [`SelectedOption`].
#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropdownPopupSpawned {
    /// The dropdown.
    pub entity: Entity,
    /// The popup's area, inside the safe area: the [`DropdownPopup`] goes
    /// among its children.
    pub area: Entity,
    /// The selected option, to show as such.
    pub selected: usize,
}

/// The frame of an open [`Dropdown`]'s popup, a child of its area: the
/// dropdown places it (setting its position, width and greatest height),
/// hides it until then, and scrolls it. Its [`DropdownList`] is among its
/// children.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DropdownPopup;

/// The column of options in a [`DropdownPopup`]: the [`DropdownOption`]s
/// are its children. It should never shrink, so its height is the popup's
/// whole height. To assistive technology it is a list box.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(AccessibilityNode(accesskit::Node::new(Role::ListBox)))]
pub struct DropdownList;

/// An option in an open [`Dropdown`]'s popup, by its index: a Bevy
/// [`Button`](bevy::ui_widgets::Button), or anything else that triggers
/// [`Activate`].
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DropdownOption(pub usize);

/// The [`DropdownOption`] of an open popup that is its dropdown's selected
/// one: the dropdown adds it, and moves it when `selected` changes, for a
/// look to show (observing its `Add` and `Remove`).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct SelectedOption;

/// The open [`Dropdown`]s, for a game's Back to close before it goes back:
/// a platform's Back (Android's gesture or button) doesn't reach the
/// focused popup the way Esc does. A dropdown under a
/// [`FadeOut`](crate::anim::FadeOut) is inert, and left out: on a screen
/// on its way out, it is not what Back closes.
///
/// ```ignore
/// fn back(mut dropdowns: OpenDropdowns, mut commands: Commands) {
///     if dropdowns.close_all() {
///         return; // Back closed a popup, and does nothing else.
///     }
///     commands.trigger(GoBack);
/// }
/// ```
#[derive(SystemParam)]
pub struct OpenDropdowns<'w, 's> {
    dropdowns: Query<'w, 's, &'static mut Dropdown, Without<Faded>>,
}

impl OpenDropdowns<'_, '_> {
    /// Whether any dropdown is open.
    pub fn any(&self) -> bool {
        self.dropdowns.iter().any(|dropdown| dropdown.open)
    }

    /// Closes every open dropdown, as Esc would (focus in a popup goes
    /// back to its dropdown), and tells whether there was one.
    pub fn close_all(&mut self) -> bool {
        let mut closed = false;
        for mut dropdown in &mut self.dropdowns {
            if dropdown.open {
                dropdown.open = false;
                closed = true;
            }
        }
        closed
    }
}

/// Sets a [`Dropdown`]'s selected option to the one its `ValueChange`
/// reports: add it as an observer on a dropdown whose every pick is
/// accepted.
pub fn dropdown_self_update(change: On<ValueChange<usize>>, mut dropdowns: Query<&mut Dropdown>) {
    if let Ok(mut dropdown) = dropdowns.get_mut(change.source) {
        dropdown.selected = change.value;
    }
}

/// The area a popup is placed in: the window's safe area.
#[derive(Component, Clone, Copy, Debug, Default)]
struct PopupArea;

/// An option to scroll into view once it is laid out: the one focus moved
/// to.
#[derive(Component, Clone, Copy, Debug, Default)]
struct ScrollIntoView;

/// A popup frame laid out where it was placed: layout has applied its
/// placement, so its options can be scrolled into view in it.
#[derive(Component, Clone, Copy, Debug, Default)]
struct LaidOut;

/// An [`Activate`] on the dropdown opens the popup, or closes it.
fn toggle_dropdown(
    activate: On<Activate>,
    mut dropdowns: Query<&mut Dropdown, Without<InteractionDisabled>>,
) {
    if let Ok(mut dropdown) = dropdowns.get_mut(activate.entity) {
        dropdown.open = !dropdown.open;
    }
}

/// An arrow key on the closed dropdown opens it, as on a phone's or a
/// browser's select: on the dropdown itself, not on something focusable
/// inside it whose key went up to it.
fn open_with_arrows(
    mut key: On<FocusedInput<KeyboardInput>>,
    focus: Res<InputFocus>,
    mut dropdowns: Query<&mut Dropdown, Without<InteractionDisabled>>,
) {
    let input = &key.event().input;
    if input.state != ButtonState::Pressed
        || !matches!(input.key_code, KeyCode::ArrowDown | KeyCode::ArrowUp)
    {
        return;
    }
    // The key's target is rewritten to each entity it goes up through, so
    // it is the focus that tells where it came from.
    let at = key.event_target();
    if focus.get() != Some(at) {
        return;
    }
    if let Ok(mut dropdown) = dropdowns.get_mut(at)
        && !dropdown.open
    {
        key.propagate(false);
        dropdown.open = true;
    }
}

/// The dropdown whose popup `entity` is in, the nearest round it.
fn dropdown_of(
    entity: Entity,
    tree: &UiTree,
    popups: &Query<&PopupOf, With<DropdownLayer>>,
) -> Option<Entity> {
    tree.up(entity)
        .find_map(|e| popups.get(e).ok())
        .map(|popup| popup.0)
}

/// An [`Activate`] on an option of an open popup picks it: the dropdown
/// closes with focus back on it, and asks for the option if it is another
/// one. Once closed, a popup still there until it goes takes no more.
fn pick_option(
    activate: On<Activate>,
    options: Query<&DropdownOption>,
    tree: UiTree,
    popups: Query<&PopupOf, With<DropdownLayer>>,
    mut dropdowns: Query<&mut Dropdown, Without<InteractionDisabled>>,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    let Ok(option) = options.get(activate.entity) else {
        return;
    };
    let Some(source) = dropdown_of(activate.entity, &tree, &popups) else {
        return;
    };
    let Ok(mut dropdown) = dropdowns.get_mut(source) else {
        return;
    };
    if !dropdown.open {
        return;
    }
    dropdown.open = false;
    focus.set(source, FocusCause::Navigated);
    if dropdown.selected != option.0 {
        commands.trigger(ValueChange {
            source,
            value: option.0,
            is_final: true,
        });
    }
}

/// A press on the layer, outside the options, closes the popup and does
/// nothing else: what is under it is not pressed. A layer left without
/// its dropdown goes.
fn close_on_outside_press(
    mut press: On<PointerPress>,
    popups: Query<&PopupOf>,
    mut dropdowns: Query<&mut Dropdown>,
    mut commands: Commands,
) {
    if press.entity != press.original_event_target() {
        return;
    }
    let Ok(popup) = popups.get(press.entity) else {
        return;
    };
    let Ok(mut dropdown) = dropdowns.get_mut(popup.0) else {
        commands.entity(press.entity).try_despawn();
        return;
    };
    press.propagate(false);
    dropdown.open = false;
}

/// A press in a popup asks for focus where it lands, which goes up to the
/// window and clears it if nothing on the way takes it. The popup takes
/// it: a press outside the options gives the closing dropdown focus back;
/// one on an option focuses it; one elsewhere in the popup (its frame,
/// its list, between options) keeps focus in the popup, so its keys still
/// work.
fn keep_focus_in_popup(
    mut acquire: On<AcquireFocus>,
    popups: Query<&PopupOf>,
    dropdowns: Query<&Dropdown>,
    (parents, tree): (Query<&ChildOf>, UiTree),
    children: Query<&Children>,
    options: Query<&DropdownOption>,
    mut focus: ResMut<InputFocus>,
) {
    let layer = acquire.event_target();
    let Ok(&PopupOf(entity)) = popups.get(layer) else {
        return;
    };
    let Ok(dropdown) = dropdowns.get(entity) else {
        return;
    };
    acquire.propagate(false);
    let target = acquire.original_event_target();
    let row = std::iter::once(target)
        .chain(parents.iter_ancestors(target))
        .take_while(|&e| e != layer)
        .find(|&e| options.contains(e));
    let inside = |e: Entity| tree.up(e).any(|e| e == layer);
    let to = if target == layer {
        entity
    } else if let Some(row) = row {
        row
    } else if focus.get().is_some_and(inside) {
        return;
    } else {
        let Some(row) = row_for(layer, dropdown.selected, &children, |e| {
            options.get(e).ok().map(|option| option.0)
        }) else {
            return;
        };
        row
    };
    if focus.get() != Some(to) {
        focus.set(to, FocusCause::Pressed);
    }
}

/// The option `index` of the popup `layer`, or its first one (as laid
/// out) if it has no such option.
fn row_for(
    layer: Entity,
    index: usize,
    children: &Query<&Children>,
    index_of: impl Fn(Entity) -> Option<usize>,
) -> Option<Entity> {
    let mut first = None;
    for e in children.iter_descendants(layer) {
        let Some(option) = index_of(e) else {
            continue;
        };
        if option == index {
            return Some(e);
        }
        first.get_or_insert(e);
    }
    first
}

/// An entity that loses its [`Dropdown`] loses its popup too.
fn remove_popups(
    remove: On<Remove<Dropdown>>,
    popups: Query<&Popups>,
    layers: Query<(), With<DropdownLayer>>,
    mut commands: Commands,
) {
    for layer in own_layers(popups.get(remove.entity).ok(), &layers) {
        commands.entity(layer).try_despawn();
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
    mut dropdowns: Query<&mut Dropdown>,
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

/// The dropdowns, with their popups and lock.
type DropdownsWithPopups<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Dropdown,
        Option<&'static Popups>,
        Has<InteractionDisabled>,
    ),
>;

/// What tells whether a node is shown: its display and visibility.
type Shown<'w, 's> = Query<'w, 's, (Option<&'static Node>, Option<&'static Visibility>)>;

/// Whether `entity` is shown: neither it nor anything around it has
/// `Display::None`, and its nearest `Visibility` other than `Inherited`,
/// if any, is not `Hidden`. Worked out here, not read from
/// `InheritedVisibility`, which a new entity has hidden until visibility
/// runs.
fn is_shown(entity: Entity, nodes: &Shown, parents: &Query<&ChildOf>) -> bool {
    let mut visible = None;
    for e in std::iter::once(entity).chain(parents.iter_ancestors(entity)) {
        let Ok((node, visibility)) = nodes.get(e) else {
            continue;
        };
        if node.is_some_and(|node| node.display == Display::None) {
            return false;
        }
        if visible.is_none() {
            visible = match visibility {
                Some(Visibility::Hidden) => Some(false),
                Some(Visibility::Visible) => Some(true),
                _ => None,
            };
        }
    }
    visible.unwrap_or(true)
}

/// What [`sync_popups`] reads of the open popups: their options and
/// whether focus is on something still there.
type PopupParts<'w, 's> = (
    Query<'w, 's, &'static Children>,
    Query<'w, 's, (&'static DropdownOption, Has<SelectedOption>)>,
    Query<'w, 's, ()>,
);

/// Opens or closes each dropdown's popup as its state asks. A locked or
/// hidden dropdown closes. Focus inside a popup that closes goes back to
/// its dropdown. An open popup follows its dropdown in place: its selected
/// option, and focus, if it was on an option that went. (It follows its
/// dropdown's camera as every popup does.)
fn sync_popups(
    mut dropdowns: DropdownsWithPopups,
    (nodes, parents, layers, tree): (
        Shown,
        Query<&ChildOf>,
        Query<(), With<DropdownLayer>>,
        UiTree,
    ),
    (children, options, alive): PopupParts,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    for (entity, mut dropdown, popups, locked) in &mut dropdowns {
        if dropdown.open && (locked || !is_shown(entity, &nodes, &parents)) {
            dropdown.open = false;
        }
        let shown = || own_layers(popups, &layers);
        if !dropdown.open {
            if shown().next().is_none() {
                continue;
            }
            let refocus = focus
                .get()
                .is_some_and(|focused| tree.up(focused).any(|e| shown().any(|popup| e == popup)));
            for popup in shown() {
                commands.entity(popup).despawn();
            }
            if refocus {
                focus.set(entity, FocusCause::Navigated);
            }
            continue;
        }
        if shown().next().is_none() {
            let selected = dropdown.selected;
            commands.queue(move |world: &mut World| open_popup(world, entity, selected));
            continue;
        }
        for layer in shown() {
            for row in children.iter_descendants(layer) {
                let Ok((option, marked)) = options.get(row) else {
                    continue;
                };
                let selected = option.0 == dropdown.selected;
                if selected && !marked {
                    commands.entity(row).insert(SelectedOption);
                } else if !selected && marked {
                    commands.entity(row).remove::<SelectedOption>();
                }
            }
            if let Some(focused) = focus.get()
                && !alive.contains(focused)
                && let Some(row) = row_for(layer, dropdown.selected, &children, |e| {
                    options.get(e).ok().map(|(option, _)| option.0)
                })
            {
                focus.set(row, FocusCause::Navigated);
                commands.entity(row).insert(ScrollIntoView);
            }
        }
    }
}

/// Spawns the popup of `dropdown`, its option `selected` selected, has the
/// look fill it, and moves focus into it.
fn open_popup(world: &mut World, dropdown: Entity, selected: usize) {
    if world.get_entity(dropdown).is_err() {
        return;
    }
    let whole = Node {
        position_type: PositionType::Absolute,
        left: px(0),
        right: px(0),
        top: px(0),
        bottom: px(0),
        ..default()
    };
    // The whole window: a press here is outside the options.
    let mut layer = world.spawn((
        DropdownLayer,
        whole.clone(),
        GlobalZIndex(DROPDOWN_Z),
        PopupOf(dropdown),
    ));
    layer
        .observe(close_on_outside_press)
        .observe(keep_focus_in_popup)
        .observe(popup_keys);
    let layer = layer.id();
    // The safe area; presses go through it to the layer.
    let area = world
        .spawn((
            PopupArea,
            SafeAreaRoot,
            Pickable {
                should_block_lower: false,
                is_hoverable: false,
            },
            whole,
            ChildOf(layer),
        ))
        .id();
    world.trigger(DropdownPopupSpawned {
        entity: dropdown,
        area,
        selected,
    });
    world.flush();
    prepare_popup(world, layer, selected);
}

/// Readies the filled popup `layer`: its frames hidden until placed (see
/// [`place_popups`]) and scrolling, option `index` marked selected, and
/// focus on it (the first if it has none such), scrolled into view once
/// placed.
fn prepare_popup(world: &mut World, layer: Entity, index: usize) {
    let mut rows = Vec::new();
    let mut frames = Vec::new();
    let mut stack = vec![layer];
    while let Some(entity) = stack.pop() {
        let Ok(entity) = world.get_entity(entity) else {
            continue;
        };
        if let Some(option) = entity.get::<DropdownOption>() {
            rows.push((option.0, entity.id()));
        }
        if entity.contains::<DropdownPopup>() {
            frames.push(entity.id());
        }
        stack.extend(entity.get::<Children>().into_iter().flatten());
    }
    for frame in frames {
        let mut frame = world.entity_mut(frame);
        if let Some(mut node) = frame.get_mut::<Node>() {
            node.position_type = PositionType::Absolute;
            node.overflow = Overflow::scroll_y();
        }
        frame.insert(Visibility::Hidden);
    }
    rows.sort_unstable_by_key(|&(i, _)| i);
    let selected = rows.iter().find(|&&(i, _)| i == index);
    if let Some(&(_, row)) = selected {
        world.entity_mut(row).insert(SelectedOption);
    }
    let Some(&(_, row)) = selected.or(rows.first()) else {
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

impl DropdownPlacement {
    /// Places a popup `height` dp tall (all of it, unscrolled) for a
    /// dropdown at `anchor`, in an area `area` dp large, kept `margin` from
    /// its edges: as wide as the dropdown and in line with it, moved in if
    /// that leaves the area; under it if it fits there, or else over it; or
    /// else on the side with more room, scrolling, if that is at least
    /// `min_room`; or else over the dropdown, centred in the area and as
    /// tall as it. A dropdown partly or wholly out of the room has its
    /// popup kept inside it.
    pub(crate) fn place(&self, anchor: Rect, height: f32, area: Vec2) -> Placement {
        let Self {
            gap,
            margin,
            min_room,
        } = *self;
        let room = Rect::from_corners(
            Vec2::splat(margin),
            (area - margin).max(Vec2::splat(margin)),
        );
        let width = anchor.width().min(room.width());
        // Not `clamp`: rounding may leave its bounds a hair the wrong way
        // round.
        let left = anchor.min.x.min(room.max.x - width).max(room.min.x);
        // The edges a popup under or over the dropdown starts from, kept
        // inside the room.
        let top_under = (anchor.max.y + gap).max(room.min.y).min(room.max.y);
        let bottom_over = (anchor.min.y - gap).min(room.max.y).max(room.min.y);
        let below = room.max.y - top_under;
        let above = bottom_over - room.min.y;
        let under = |max_height: f32| (top_under, max_height);
        let over = |max_height: f32| (bottom_over - height.min(max_height), max_height);
        let (top, max_height) = if height <= below {
            under(below)
        } else if height <= above {
            over(above)
        } else if below.max(above) >= min_room {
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
}

/// Lays out what places the open popups: the dropdowns, their popups and
/// the areas they go in.
type Placing<'w, 's> = (
    Query<
        'w,
        's,
        (&'static PopupOf, &'static Children, &'static mut Visibility),
        (With<DropdownLayer>, Without<DropdownPopup>),
    >,
    Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
);

/// The popup frames, as placed and laid out.
type Frames<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Node,
        &'static mut Visibility,
        &'static ComputedNode,
        &'static Children,
        Has<LaidOut>,
    ),
    (With<DropdownPopup>, Without<PopupOf>),
>;

/// The dropdowns, as assistive technology sees them.
type Described<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Dropdown,
        Option<&'static Popups>,
        Option<&'static mut AccessibilityNode>,
    ),
    Without<DropdownOption>,
>;

/// The options of open popups, as assistive technology sees them.
type DescribedOptions<'w, 's> = Query<
    'w,
    's,
    (Option<&'static mut AccessibilityNode>, Has<SelectedOption>),
    (With<DropdownOption>, Without<Dropdown>),
>;

/// Tells assistive technology what each dropdown is: a combo box, expanded
/// or collapsed, controlling its open popup's list box, whose options are
/// list box options, the selected one selected. A dropdown on a Bevy
/// `Button`, and options that are buttons, have their role changed from a
/// button's; anything else is given one.
fn describe_dropdowns(
    mut dropdowns: Described,
    layers: Query<(), With<DropdownLayer>>,
    children: Query<&Children>,
    lists: Query<(), With<DropdownList>>,
    mut options: DescribedOptions,
    mut commands: Commands,
) {
    for (entity, dropdown, popups, accessible) in &mut dropdowns {
        let list = own_layers(popups, &layers)
            .flat_map(|layer| children.iter_descendants(layer))
            .find(|&e| lists.contains(e));
        let controls: Vec<NodeId> = list
            .map(|list| NodeId(list.to_bits()))
            .into_iter()
            .collect();
        match accessible {
            Some(mut node) => {
                if node.role() != Role::ComboBox {
                    node.set_role(Role::ComboBox);
                }
                if node.is_expanded() != Some(dropdown.open) {
                    node.set_expanded(dropdown.open);
                }
                if node.controls() != controls.as_slice() {
                    if controls.is_empty() {
                        node.clear_controls();
                    } else {
                        node.set_controls(controls);
                    }
                }
            }
            None => {
                let mut node = accesskit::Node::new(Role::ComboBox);
                node.set_expanded(dropdown.open);
                if !controls.is_empty() {
                    node.set_controls(controls);
                }
                commands.entity(entity).insert(AccessibilityNode(node));
            }
        }
        for row in own_layers(popups, &layers).flat_map(|layer| children.iter_descendants(layer)) {
            let Ok((accessible, selected)) = options.get_mut(row) else {
                continue;
            };
            match accessible {
                Some(mut node) => {
                    if node.role() != Role::ListBoxOption {
                        node.set_role(Role::ListBoxOption);
                    }
                    if node.is_selected() != Some(selected) {
                        node.set_selected(selected);
                    }
                }
                None => {
                    let mut node = accesskit::Node::new(Role::ListBoxOption);
                    node.set_selected(selected);
                    commands.entity(row).insert(AccessibilityNode(node));
                }
            }
        }
    }
}

/// Places each open popup by its dropdown (see [`DropdownPlacement`])
/// once both are laid out, and shows it once it is laid out where it goes
/// and scrolled to its focused option: hidden until then, it never shows
/// a frame at the wrong place. While its dropdown is laid out to no size
/// (gone from the layout), the whole popup hides, and takes no presses.
fn place_popups(
    (mut layers, laid_out): Placing,
    placements: Query<&DropdownPlacement>,
    areas: Query<&Children, With<PopupArea>>,
    mut frames: Frames,
    lists: Query<(&ComputedNode, &ChildOf), With<DropdownList>>,
    to_scroll: Query<&ChildOf, With<ScrollIntoView>>,
    mut commands: Commands,
) {
    // The frames with an option still to scroll into view.
    let scrolling: Vec<Entity> = to_scroll
        .iter()
        .filter_map(|row| lists.get(row.parent()).ok())
        .map(|(_, frame)| frame.parent())
        .collect();
    for (&PopupOf(dropdown), layer_children, mut layer_visibility) in &mut layers {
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
        let gone = anchor_node.is_empty();
        let wanted = if gone {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *layer_visibility != wanted {
            *layer_visibility = wanted;
        }
        if gone || area_node.is_empty() {
            continue;
        }
        let placement = placements.get(dropdown).copied().unwrap_or_default();
        let scale = area_node.inverse_scale_factor;
        let area_rect = Rect::from_center_size(area_at.translation, area_node.size());
        let anchor = Rect::from_center_size(anchor_at.translation, anchor_node.size());
        let anchor = Rect::from_corners(
            (anchor.min - area_rect.min) * scale,
            (anchor.max - area_rect.min) * scale,
        );
        for &frame in area_children {
            let Ok((mut node, mut visibility, frame_node, frame_children, was_laid_out)) =
                frames.get_mut(frame)
            else {
                continue;
            };
            let Some((list, _)) = frame_children.iter().find_map(|e| lists.get(e).ok()) else {
                continue;
            };
            let edges = frame_node.border.min_inset
                + frame_node.border.max_inset
                + frame_node.padding.min_inset
                + frame_node.padding.max_inset;
            let height = (list.size().y + edges.y) * scale;
            let at = placement.place(anchor, height, area_rect.size() * scale);
            let placed = (px(at.left), px(at.top), px(at.width), px(at.max_height));
            if (node.left, node.top, node.width, node.max_height) != placed {
                (node.left, node.top, node.width, node.max_height) = placed;
                if was_laid_out {
                    commands.entity(frame).remove::<LaidOut>();
                }
                continue;
            }
            // Unchanged since the last layout, which applied it.
            if !was_laid_out {
                commands.entity(frame).insert(LaidOut);
            }
            if *visibility == Visibility::Hidden && !list.is_empty() && !scrolling.contains(&frame)
            {
                *visibility = Visibility::Inherited;
            }
        }
    }
}

/// The popup frames laid out where they were placed, and their scroll.
type LaidOutFrames<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static mut ScrollPosition,
    ),
    (With<DropdownPopup>, With<LaidOut>),
>;

/// Scrolls the option focus moved to into view in its popup, once the
/// popup is laid out where it was placed: before that, layout has it at
/// its whole height, and every option looks in view. From where the last
/// layout put the row, moved by what the popup has scrolled since.
fn scroll_into_view(
    rows: Query<(Entity, &ComputedNode, &UiGlobalTransform, &ChildOf), With<ScrollIntoView>>,
    lists: Query<&ChildOf, With<DropdownList>>,
    mut frames: LaidOutFrames,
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
        // The row as the scroll as it stands now will lay it out: it was
        // laid out at the scroll layout used, and something (a fling) may
        // have scrolled since.
        let scrolled = position.y / scale - frame_node.scroll_position.y;
        let row_top = row_at.translation.y - row_node.size().y / 2.0 - scrolled;
        let row_bottom = row_at.translation.y + row_node.size().y / 2.0 - scrolled;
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

/// The dropdowns' observers and systems: popups follow their state in
/// `Update`, where assistive technology is told of them too, and are
/// placed, then focused options scrolled into view, before layout, from
/// where the last layout put the dropdowns and their popups.
pub(super) fn plugin(app: &mut App) {
    hold::register::<LockedDropdown>(app);
    app.add_plugins(crate::popup::PopupPlugin)
        .register_type::<Dropdown>()
        .register_type::<DropdownLayer>()
        .register_type::<DropdownPlacement>()
        .register_type::<DropdownPopup>()
        .register_type::<DropdownList>()
        .register_type::<DropdownOption>()
        .register_type::<SelectedOption>()
        .init_resource::<InputFocus>()
        .init_resource::<InputFocusVisible>()
        .add_observer(toggle_dropdown)
        .add_observer(open_with_arrows)
        .add_observer(pick_option)
        .add_observer(remove_popups)
        .add_observer(unlock_undropped)
        // Assistive technology is told of the popups as they now are, with
        // the rows just spawned.
        .add_systems(
            Update,
            (
                // After the kits' dropdowns tell their parts of a lock
                // (`Parts`), and before the states follow it, so it shows
                // in the frame it is set.
                lock_dropdowns
                    .in_set(UiPhase::VisualStates)
                    .before(crate::interaction::update_visual_states),
                (sync_popups, describe_dropdowns)
                    .chain()
                    .in_set(UiPhase::Behaviour),
            ),
        )
        // An option is scrolled into view once its popup is laid out where
        // it was placed.
        .add_systems(
            PostUpdate,
            (place_popups, scroll_into_view)
                .chain()
                .in_set(UiPhase::Structure),
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Vec2 = Vec2::new(400.0, 800.0);
    const AT: DropdownPlacement = DropdownPlacement {
        gap: 4.0,
        margin: 8.0,
        min_room: 144.0,
    };
    const GAP: f32 = AT.gap;
    const MARGIN: f32 = AT.margin;

    fn place(anchor: Rect, height: f32, area: Vec2) -> Placement {
        AT.place(anchor, height, area)
    }

    fn anchor(top: f32) -> Rect {
        Rect::new(20.0, top, 220.0, top + 48.0)
    }

    #[test]
    fn the_default_placement_is_the_tested_one() {
        assert_eq!(DropdownPlacement::default(), AT);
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

    /// The least room is the placement's: with more of it asked, a popup
    /// that would scroll beside its dropdown covers it instead.
    #[test]
    fn the_least_room_is_configurable() {
        let area = Vec2::new(400.0, 300.0);
        let dropdown = Rect::new(20.0, 50.0, 220.0, 98.0);
        let scrolls = AT.place(dropdown, 1000.0, area);
        assert_eq!(scrolls.top, 98.0 + GAP);
        let picky = DropdownPlacement {
            min_room: 250.0,
            ..AT
        };
        assert_eq!(picky.place(dropdown, 1000.0, area).top, MARGIN);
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

    /// A dropdown above the area, or below it (scrolled out of view, still
    /// focused), opens a popup kept inside the area all the same.
    #[test]
    fn a_popup_stays_inside_the_area_vertically() {
        let above = place(Rect::new(20.0, -200.0, 220.0, -152.0), 200.0, AREA);
        assert_eq!(above.top, MARGIN);
        assert_eq!(above.max_height, 800.0 - 2.0 * MARGIN);

        let below = place(Rect::new(20.0, 900.0, 220.0, 948.0), 200.0, AREA);
        assert_eq!(below.top, 800.0 - MARGIN - 200.0);
        assert!(below.top + below.max_height.min(200.0) <= 800.0 - MARGIN);

        // Tall, it scrolls inside the area.
        let tall = place(Rect::new(20.0, -200.0, 220.0, -152.0), 2000.0, AREA);
        assert_eq!(tall.top, MARGIN);
        assert_eq!(tall.top + tall.max_height, 800.0 - MARGIN);
    }
}
