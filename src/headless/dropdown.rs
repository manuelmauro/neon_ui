//! [`Dropdown`]: one of a list of options, picked from a popup it opens.

use bevy::{
    input::{ButtonState, keyboard::KeyboardInput},
    input_focus::{FocusCause, FocusedInput, InputFocus, InputFocusVisible},
    picking::{Pickable, events::PointerPress},
    prelude::*,
    ui::{ComputedUiTargetCamera, InteractionDisabled, UiSystems},
    ui_widgets::{Activate, ValueChange},
};

use crate::safe_area::SafeAreaRoot;

/// How high an open dropdown's popup is drawn: over the rest of the UI,
/// modals and overlays a little above it included.
pub const DROPDOWN_Z: i32 = 100;

/// One of a list of options, picked from a popup the dropdown opens. Put
/// it on a Bevy [`Button`](bevy::ui_widgets::Button), or anything else
/// that triggers [`Activate`] and takes focus.
///
/// An [`Activate`] on the dropdown (a tap, or Enter or Space while it has
/// focus) opens it, or closes it; so does an arrow key while it has focus
/// and is closed, and so does setting [`Dropdown::open`]. With
/// [`InteractionDisabled`] it doesn't open, and an open one closes.
///
/// Open, it spawns its popup as a UI root of its own, tied to it with
/// [`PopupOf`], drawn at [`DROPDOWN_Z`] over the whole window: a press on
/// it, outside the options, closes the popup. In it is an area kept inside
/// the safe area, and the dropdown triggers [`DropdownPopupSpawned`] for
/// a look to fill it: with a [`DropdownPopup`] frame holding a
/// [`DropdownList`] column of [`DropdownOption`] buttons, one per option.
/// The frame is hidden until placed by the dropdown (see
/// [`DropdownPlacement`]), and scrolls if taller than the room it has.
///
/// Keyboard focus moves to the selected option; the arrow keys, Home and
/// End move it. An [`Activate`] on an option (a tap or Enter) closes the
/// popup and, if it is another option, triggers a `ValueChange<usize>` on
/// the dropdown with its index; Esc or Tab closes it without picking.
/// Focus goes back to the dropdown as it closes, and Esc goes no further,
/// so a modal behind it stays open.
///
/// Like Bevy's headless widgets it is controlled: an observer of the
/// `ValueChange` sets `selected` (or refuses the change), and
/// [`dropdown_self_update`] is one that always accepts. Changing
/// `selected` while the popup is open builds it again, and so does
/// despawning the popup while `open` stays set: a look does that when its
/// options change.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(DropdownPlacement)]
pub struct Dropdown {
    /// The index of the selected option.
    pub selected: usize,
    /// Whether its popup is open.
    pub open: bool,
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

/// The open popup of a [`Dropdown`], by the dropdown: a layer over the
/// whole window (a press on it, outside the options, closes the popup).
/// It is a UI root of its own, so no panel or scroll around the dropdown
/// clips it; it goes when the popup closes, and with its dropdown.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = DropdownPopups)]
pub struct PopupOf(#[entities] pub Entity);

/// The open popup of a [`Dropdown`], if any (see [`PopupOf`]).
#[derive(Component, Debug, Default, PartialEq, Eq)]
#[relationship_target(relationship = PopupOf, linked_spawn)]
pub struct DropdownPopups(Vec<Entity>);

/// Triggered on a [`Dropdown`] when it spawns its popup, opening or built
/// again: the look fills `area` with a [`DropdownPopup`].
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
/// whole height.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DropdownList;

/// An option in an open [`Dropdown`]'s popup, by its index: a Bevy
/// [`Button`](bevy::ui_widgets::Button), or anything else that triggers
/// [`Activate`].
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct DropdownOption(pub usize);

/// The dropdowns' popups follow their state in this set, in `Update`: a
/// look that changes a [`Dropdown`] each frame goes before it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DropdownSystems;

/// Sets a [`Dropdown`]'s selected option to the one its `ValueChange`
/// reports: add it as an observer on a dropdown whose every pick is
/// accepted.
pub fn dropdown_self_update(change: On<ValueChange<usize>>, mut dropdowns: Query<&mut Dropdown>) {
    if let Ok(mut dropdown) = dropdowns.get_mut(change.source) {
        dropdown.selected = change.value;
    }
}

/// The option selected when a popup was built: a new one builds it again.
#[derive(Component, Clone, Copy, Debug, Default)]
struct BuiltFor(usize);

/// The area a popup is placed in: the window's safe area.
#[derive(Component, Clone, Copy, Debug, Default)]
struct PopupArea;

/// An option to scroll into view once it is laid out: the one focus moved
/// to.
#[derive(Component, Clone, Copy, Debug, Default)]
struct ScrollIntoView;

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
/// browser's select.
fn open_with_arrows(
    mut key: On<FocusedInput<KeyboardInput>>,
    mut dropdowns: Query<&mut Dropdown, Without<InteractionDisabled>>,
) {
    let input = &key.event().input;
    if input.state != ButtonState::Pressed
        || !matches!(input.key_code, KeyCode::ArrowDown | KeyCode::ArrowUp)
    {
        return;
    }
    let focused = key.focused_entity;
    if key.event_target() != focused {
        return;
    }
    if let Ok(mut dropdown) = dropdowns.get_mut(focused)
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

/// An [`Activate`] on an option picks it: the dropdown closes with focus
/// back on it, and asks for the option if it is another one.
fn pick_option(
    activate: On<Activate>,
    options: Query<&DropdownOption>,
    parents: Query<&ChildOf>,
    popups: Query<&PopupOf>,
    mut dropdowns: Query<&mut Dropdown, Without<InteractionDisabled>>,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    let Ok(option) = options.get(activate.entity) else {
        return;
    };
    let Some(source) = dropdown_of(activate.entity, &parents, &popups) else {
        return;
    };
    let Ok(mut dropdown) = dropdowns.get_mut(source) else {
        return;
    };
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
/// nothing else: what is under it is not pressed.
fn close_on_outside_press(
    mut press: On<PointerPress>,
    popups: Query<&PopupOf>,
    mut dropdowns: Query<&mut Dropdown>,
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

/// The dropdowns, with their popups, lock and camera.
type DropdownsWithPopups<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Dropdown,
        Option<&'static DropdownPopups>,
        Has<InteractionDisabled>,
        Option<&'static ComputedUiTargetCamera>,
    ),
>;

/// Opens, closes or builds again each dropdown's popup as its state asks.
/// A locked dropdown closes. Focus inside a popup that closes goes back to
/// its dropdown.
fn sync_popups(
    mut dropdowns: DropdownsWithPopups,
    children: Query<&Children>,
    built: Query<&BuiltFor>,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    for (entity, mut dropdown, popups, locked, camera) in &mut dropdowns {
        if locked && dropdown.open {
            dropdown.open = false;
        }
        let shown: &[Entity] = popups.map_or(&[], |popups| &popups.0);
        if !dropdown.open && shown.is_empty() {
            continue;
        }
        let current = !shown.is_empty()
            && shown.iter().all(|&popup| {
                built
                    .get(popup)
                    .is_ok_and(|built| built.0 == dropdown.selected)
            });
        if dropdown.open && current {
            continue;
        }
        let refocus = focus.get().is_some_and(|focused| {
            shown.iter().any(|&popup| {
                focused == popup || children.iter_descendants(popup).any(|e| e == focused)
            })
        });
        for &popup in shown {
            commands.entity(popup).despawn();
        }
        if !dropdown.open {
            if refocus {
                focus.set(entity, FocusCause::Navigated);
            }
            continue;
        }
        let selected = dropdown.selected;
        let camera = camera.and_then(ComputedUiTargetCamera::get);
        commands.queue(move |world: &mut World| open_popup(world, entity, selected, camera));
    }
}

/// Spawns the popup of `dropdown`, its option `selected` selected, has the
/// look fill it, and moves focus into it.
fn open_popup(world: &mut World, dropdown: Entity, selected: usize, camera: Option<Entity>) {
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
        BuiltFor(selected),
        whole.clone(),
        GlobalZIndex(DROPDOWN_Z),
        PopupOf(dropdown),
    ));
    if let Some(camera) = camera {
        layer.insert(UiTargetCamera(camera));
    }
    layer.observe(close_on_outside_press).observe(popup_keys);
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
/// [`place_popups`]) and scrolling, and focus on option `index` (the first
/// if it has none such), scrolled into view once laid out.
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

impl DropdownPlacement {
    /// Places a popup `height` dp tall (all of it, unscrolled) for a
    /// dropdown at `anchor`, in an area `area` dp large, kept `margin` from
    /// its edges: as wide as the dropdown and in line with it, moved in if
    /// that leaves the area; under it if it fits there, or else over it; or
    /// else on the side with more room, scrolling, if that is at least
    /// `min_room`; or else over the dropdown, centred in the area and as
    /// tall as it.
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
        let below = room.max.y - (anchor.max.y + gap);
        let above = anchor.min.y - gap - room.min.y;
        let under = |max_height: f32| (anchor.max.y + gap, max_height);
        let over = |max_height: f32| (anchor.min.y - gap - height.min(max_height), max_height);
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
    Query<'w, 's, (&'static PopupOf, &'static Children)>,
    Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
);

/// Places each open popup by its dropdown (see [`DropdownPlacement`])
/// once both are laid out, and shows it once it is laid out where it goes:
/// hidden until then, it never shows a frame at the wrong place.
fn place_popups(
    (layers, laid_out): Placing,
    placements: Query<&DropdownPlacement>,
    areas: Query<&Children, With<PopupArea>>,
    mut frames: Query<(&mut Node, &mut Visibility, &ComputedNode, &Children), With<DropdownPopup>>,
    lists: Query<&ComputedNode, With<DropdownList>>,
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
        let placement = placements.get(dropdown).copied().unwrap_or_default();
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
            let at = placement.place(anchor, height, area_rect.size() * scale);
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
    lists: Query<&ChildOf, With<DropdownList>>,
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

/// The dropdowns' observers and systems: popups follow their state in
/// `Update`, and are placed, and focused options scrolled into view, after
/// layout.
pub(super) fn plugin(app: &mut App) {
    app.register_type::<Dropdown>()
        .register_type::<DropdownPlacement>()
        .register_type::<DropdownPopup>()
        .register_type::<DropdownList>()
        .register_type::<DropdownOption>()
        .init_resource::<InputFocus>()
        .init_resource::<InputFocusVisible>()
        .add_observer(toggle_dropdown)
        .add_observer(open_with_arrows)
        .add_observer(pick_option)
        .add_systems(Update, sync_popups.in_set(DropdownSystems))
        .add_systems(
            PostUpdate,
            (place_popups, scroll_into_view).after(UiSystems::Layout),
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
}
