//! The headless parts, driven by plain Bevy buttons with no neon look and
//! only [`HeadlessPlugin`]: the behaviour must not lean on the kit's theme
//! or skins.

use bevy::{
    camera::NormalizedRenderTarget,
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, FocusedInput, InputFocus},
    picking::{
        backend::HitData,
        events::{Pointer, PointerPress},
        pointer::{Location, PointerButton, PointerId},
    },
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button, ValueChange},
};
use neon_ui::headless::{
    DROPDOWN_Z, Dropdown, DropdownList, DropdownOption, DropdownPopup, DropdownPopupSpawned,
    HeadlessPlugin, OpenDropdowns, PageChanged, Pager, PagerStep, SelectedOption, Stepper,
    StepperKey, dropdown_self_update, stepper_self_update,
};
use neon_ui::popup::{PopupOf, Popups};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, HeadlessPlugin));
    app
}

/// Spawns `widget` with a button for each of `parts` under a plain node, so
/// the parts are descendants but not children.
fn spawn<W: Component, P: Component + Copy>(app: &mut App, widget: W, parts: &[P]) -> Entity {
    let world = app.world_mut();
    let widget = world.spawn(widget).id();
    let row = world.spawn(ChildOf(widget)).id();
    for &part in parts {
        world.spawn((Button, part, ChildOf(row)));
    }
    widget
}

fn activate<P: Component + PartialEq>(app: &mut App, part: P) {
    let button = app
        .world_mut()
        .query::<(Entity, &P)>()
        .iter(app.world())
        .find(|(_, p)| **p == part)
        .unwrap()
        .0;
    app.world_mut().trigger(Activate { entity: button });
    app.update();
}

/// The values a stepper was asked to take, in order.
#[derive(Resource, Default)]
struct Asked(Vec<i64>);

#[test]
fn a_stepper_asks_and_waits_to_be_set() {
    let mut app = app();
    app.init_resource::<Asked>();
    let stepper = spawn(
        &mut app,
        Stepper {
            value: 5,
            min: 0,
            max: 9,
        },
        &[StepperKey::Down, StepperKey::Up],
    );
    app.world_mut().entity_mut(stepper).observe(
        |change: On<ValueChange<i64>>, mut asked: ResMut<Asked>| {
            assert!(change.is_final);
            asked.0.push(change.value);
        },
    );
    app.update();

    // Nothing applies the change, so the value stays and each key asks
    // for one step from 5.
    activate(&mut app, StepperKey::Up);
    activate(&mut app, StepperKey::Down);
    assert_eq!(app.world().resource::<Asked>().0, vec![6, 4]);
    assert_eq!(app.world().get::<Stepper>(stepper).unwrap().value, 5);
}

fn disabled(app: &mut App) -> Vec<StepperKey> {
    app.world_mut()
        .query_filtered::<&StepperKey, With<InteractionDisabled>>()
        .iter(app.world())
        .copied()
        .collect()
}

#[test]
fn a_self_updating_stepper_disables_its_keys_at_the_ends() {
    let mut app = app();
    let stepper = spawn(
        &mut app,
        Stepper {
            value: 1,
            min: 0,
            max: 2,
        },
        &[StepperKey::Down, StepperKey::Up],
    );
    app.world_mut()
        .entity_mut(stepper)
        .observe(stepper_self_update);
    app.update();
    assert!(disabled(&mut app).is_empty());

    activate(&mut app, StepperKey::Down);
    assert_eq!(app.world().get::<Stepper>(stepper).unwrap().value, 0);
    assert_eq!(disabled(&mut app), vec![StepperKey::Down]);

    activate(&mut app, StepperKey::Up);
    activate(&mut app, StepperKey::Up);
    // At the top: one more step goes nowhere.
    activate(&mut app, StepperKey::Up);
    assert_eq!(app.world().get::<Stepper>(stepper).unwrap().value, 2);
    assert_eq!(disabled(&mut app), vec![StepperKey::Up]);
}

#[test]
fn a_key_outside_a_stepper_does_nothing() {
    let mut app = app();
    app.init_resource::<Asked>();
    app.add_observer(|change: On<ValueChange<i64>>, mut asked: ResMut<Asked>| {
        asked.0.push(change.value);
    });
    app.world_mut().spawn((Button, StepperKey::Up));
    app.update();
    activate(&mut app, StepperKey::Up);
    assert!(app.world().resource::<Asked>().0.is_empty());
}

/// The pages a pager turned to, in order.
#[derive(Resource, Default)]
struct Turned(Vec<usize>);

#[test]
fn a_pager_turns_itself_within_its_pages() {
    let mut app = app();
    app.init_resource::<Turned>();
    let pager = spawn(
        &mut app,
        Pager { page: 0, pages: 3 },
        &[PagerStep::Previous, PagerStep::Next],
    );
    app.world_mut().entity_mut(pager).observe(
        |changed: On<PageChanged>, mut turned: ResMut<Turned>| turned.0.push(changed.page),
    );
    app.update();

    // At the first page, back goes nowhere.
    activate(&mut app, PagerStep::Previous);
    activate(&mut app, PagerStep::Next);
    activate(&mut app, PagerStep::Next);
    // At the last page, on goes nowhere.
    activate(&mut app, PagerStep::Next);
    activate(&mut app, PagerStep::Previous);

    assert_eq!(app.world().resource::<Turned>().0, vec![1, 2, 1]);
    assert_eq!(app.world().get::<Pager>(pager).unwrap().page, 1);
}

/// What a dropdown was asked to pick, and the popups it had filled, by the
/// option selected.
#[derive(Resource, Default)]
struct Dropped {
    asked: Vec<usize>,
    filled: Vec<usize>,
}

/// A dropdown of `options` plain buttons, `selected` selected, filled by a
/// look of bare nodes; and the window keys go up to.
fn dropdown(app: &mut App, selected: usize, options: usize) -> (Entity, Entity) {
    app.init_resource::<Dropped>();
    let window = app.world_mut().spawn(Window::default()).id();
    let dropdown = app
        .world_mut()
        .spawn((
            Dropdown {
                selected,
                ..default()
            },
            Button,
        ))
        .observe(
            |change: On<ValueChange<usize>>, mut dropped: ResMut<Dropped>| {
                assert!(change.is_final);
                dropped.asked.push(change.value);
            },
        )
        .observe(
            move |spawned: On<DropdownPopupSpawned>,
                  mut dropped: ResMut<Dropped>,
                  mut commands: Commands| {
                dropped.filled.push(spawned.selected);
                let frame = commands
                    .spawn((DropdownPopup, Node::default(), ChildOf(spawned.area)))
                    .id();
                let list = commands
                    .spawn((DropdownList, Node::default(), ChildOf(frame)))
                    .id();
                for index in 0..options {
                    commands.spawn((
                        Button,
                        DropdownOption(index),
                        Node::default(),
                        ChildOf(list),
                    ));
                }
            },
        )
        .id();
    app.update();
    (dropdown, window)
}

fn dropdown_state(app: &App, dropdown: Entity) -> Dropdown {
    *app.world().get::<Dropdown>(dropdown).unwrap()
}

/// The open popup's options, by index.
fn options(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    let mut rows: Vec<_> = world
        .query::<(Entity, &DropdownOption)>()
        .iter(world)
        .map(|(entity, option)| (option.0, entity))
        .collect();
    rows.sort_unstable();
    rows.into_iter().map(|(_, entity)| entity).collect()
}

fn layers(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<PopupOf>>()
        .iter(world)
        .collect()
}

fn focused(app: &App) -> Option<Entity> {
    app.world().resource::<InputFocus>().get()
}

fn trigger(app: &mut App, entity: Entity) {
    app.world_mut().trigger(Activate { entity });
    app.update();
}

/// Presses and releases `code` on the focused entity, as the input dispatch
/// would.
fn press_key(app: &mut App, window: Entity, code: KeyCode, logical: Key) {
    let focused = focused(app).expect("something has focus");
    for state in [ButtonState::Pressed, ButtonState::Released] {
        let input = KeyboardInput {
            key_code: code,
            logical_key: logical.clone(),
            state,
            text: None,
            repeat: false,
            window,
        };
        app.world_mut()
            .trigger(FocusedInput::new(focused, input, window));
        app.world_mut().flush();
    }
    app.update();
}

/// An activated dropdown spawns its popup as a root of its own, high over
/// the rest, has the look fill it, hides the frame until placed and
/// focuses the selected option; activated again, it closes.
#[test]
fn a_dropdown_opens_a_popup_for_a_look_to_fill() {
    let mut app = app();
    let (dropdown, _) = dropdown(&mut app, 1, 3);
    assert!(layers(&mut app).is_empty());

    trigger(&mut app, dropdown);
    assert!(dropdown_state(&app, dropdown).open);
    assert_eq!(app.world().resource::<Dropped>().filled, [1]);
    let layer = layers(&mut app)[0];
    let world = app.world();
    assert_eq!(world.get::<PopupOf>(layer), Some(&PopupOf(dropdown)));
    assert_eq!(
        world.get::<GlobalZIndex>(layer),
        Some(&GlobalZIndex(DROPDOWN_Z))
    );
    assert!(world.get::<ChildOf>(layer).is_none(), "a root");
    let world = app.world_mut();
    let (visibility, node) = world
        .query_filtered::<(&Visibility, &Node), With<DropdownPopup>>()
        .single(world)
        .unwrap();
    assert_eq!(*visibility, Visibility::Hidden);
    assert_eq!(node.position_type, PositionType::Absolute);
    let rows = options(&mut app);
    assert_eq!(rows.len(), 3);
    assert_eq!(focused(&app), Some(rows[1]));

    trigger(&mut app, dropdown);
    assert!(!dropdown_state(&app, dropdown).open);
    assert!(layers(&mut app).is_empty());
    assert!(options(&mut app).is_empty());
}

/// Picking another option closes the popup, gives the dropdown its focus
/// back and asks for the option, which only an observer sets; picking the
/// selected one only closes it.
#[test]
fn a_dropdown_asks_for_a_pick_and_waits_to_be_set() {
    let mut app = app();
    let (dropdown, _) = dropdown(&mut app, 1, 3);
    trigger(&mut app, dropdown);
    let third = options(&mut app)[2];
    trigger(&mut app, third);
    assert!(!dropdown_state(&app, dropdown).open);
    assert!(layers(&mut app).is_empty());
    assert_eq!(focused(&app), Some(dropdown));
    assert_eq!(app.world().resource::<Dropped>().asked, [2]);
    assert_eq!(dropdown_state(&app, dropdown).selected, 1, "not set");

    trigger(&mut app, dropdown);
    let second = options(&mut app)[1];
    trigger(&mut app, second);
    assert!(!dropdown_state(&app, dropdown).open);
    assert_eq!(app.world().resource::<Dropped>().asked, [2], "asked once");

    app.world_mut()
        .entity_mut(dropdown)
        .observe(dropdown_self_update);
    trigger(&mut app, dropdown);
    let first = options(&mut app)[0];
    trigger(&mut app, first);
    assert_eq!(dropdown_state(&app, dropdown).selected, 0);
}

/// How many times Esc reached the window.
#[derive(Resource, Default)]
struct Escaped(usize);

/// From the keyboard: an arrow opens the dropdown, the arrows, Home and
/// End move among the options; Esc closes it and is spent, Tab closes it,
/// and both give the dropdown its focus back.
#[test]
fn a_dropdown_answers_the_keyboard() {
    let mut app = app();
    let (dropdown, window) = dropdown(&mut app, 0, 3);
    app.init_resource::<Escaped>();
    app.world_mut().entity_mut(window).observe(
        |key: On<FocusedInput<KeyboardInput>>, mut escaped: ResMut<Escaped>| {
            if key.event().input.key_code == KeyCode::Escape
                && key.event().input.state == ButtonState::Pressed
            {
                escaped.0 += 1;
            }
        },
    );
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(dropdown, FocusCause::Navigated);

    press_key(&mut app, window, KeyCode::ArrowUp, Key::ArrowUp);
    assert!(dropdown_state(&app, dropdown).open);
    let rows = options(&mut app);
    assert_eq!(focused(&app), Some(rows[0]));
    press_key(&mut app, window, KeyCode::ArrowDown, Key::ArrowDown);
    assert_eq!(focused(&app), Some(rows[1]));
    press_key(&mut app, window, KeyCode::End, Key::End);
    assert_eq!(focused(&app), Some(rows[2]));
    press_key(&mut app, window, KeyCode::ArrowDown, Key::ArrowDown);
    assert_eq!(focused(&app), Some(rows[2]), "the last stays last");
    press_key(&mut app, window, KeyCode::Home, Key::Home);
    assert_eq!(focused(&app), Some(rows[0]));

    press_key(&mut app, window, KeyCode::Escape, Key::Escape);
    assert!(!dropdown_state(&app, dropdown).open);
    assert!(layers(&mut app).is_empty());
    assert_eq!(focused(&app), Some(dropdown));
    assert_eq!(app.world().resource::<Escaped>().0, 0, "spent");
    press_key(&mut app, window, KeyCode::Escape, Key::Escape);
    assert_eq!(app.world().resource::<Escaped>().0, 1, "closed, left be");

    press_key(&mut app, window, KeyCode::ArrowDown, Key::ArrowDown);
    assert!(dropdown_state(&app, dropdown).open);
    press_key(&mut app, window, KeyCode::Tab, Key::Tab);
    assert!(!dropdown_state(&app, dropdown).open);
    assert_eq!(focused(&app), Some(dropdown));
    assert!(app.world().resource::<Dropped>().asked.is_empty());
}

/// A press on the layer, outside the options, closes the popup without
/// picking; one on the frame does not.
#[test]
fn a_press_outside_a_dropdowns_popup_closes_it() {
    let mut app = app();
    let (dropdown, _) = dropdown(&mut app, 0, 2);
    trigger(&mut app, dropdown);
    let press = |app: &mut App, entity: Entity| {
        let location = Location {
            target: NormalizedRenderTarget::None {
                width: 400,
                height: 800,
            },
            position: Vec2::ZERO,
        };
        app.world_mut().trigger(PointerPress {
            entity,
            pointer: Pointer::new(PointerId::Touch(1), location),
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            count: 1,
        });
        app.update();
    };
    let world = app.world_mut();
    let frame = world
        .query_filtered::<Entity, With<DropdownPopup>>()
        .single(world)
        .unwrap();
    press(&mut app, frame);
    assert!(dropdown_state(&app, dropdown).open, "the frame is inside");
    let layer = layers(&mut app)[0];
    press(&mut app, layer);
    assert!(!dropdown_state(&app, dropdown).open);
    assert!(layers(&mut app).is_empty());
    assert!(app.world().resource::<Dropped>().asked.is_empty());
}

/// A disabled dropdown doesn't open, and disabling an open one closes it.
#[test]
fn a_disabled_dropdown_stays_closed() {
    let mut app = app();
    let (dropdown, _) = dropdown(&mut app, 0, 2);
    trigger(&mut app, dropdown);
    app.world_mut()
        .entity_mut(dropdown)
        .insert(InteractionDisabled);
    app.update();
    assert!(!dropdown_state(&app, dropdown).open);
    assert!(layers(&mut app).is_empty());
    trigger(&mut app, dropdown);
    assert!(!dropdown_state(&app, dropdown).open);
}

/// Open from code, a dropdown opens its popup; its popup despawned while
/// it stays open, it builds the popup again, with its selection then.
#[test]
fn a_dropdowns_popup_is_built_again_when_asked() {
    let mut app = app();
    let (dropdown, _) = dropdown(&mut app, 0, 2);
    app.world_mut().get_mut::<Dropdown>(dropdown).unwrap().open = true;
    app.update();
    assert_eq!(layers(&mut app).len(), 1);

    app.world_mut()
        .get_mut::<Dropdown>(dropdown)
        .unwrap()
        .selected = 1;
    let layer = layers(&mut app)[0];
    app.world_mut().entity_mut(layer).despawn();
    app.update();
    assert_eq!(layers(&mut app).len(), 1);
    let rows = options(&mut app);
    assert_eq!(focused(&app), Some(rows[1]));
    assert_eq!(app.world().resource::<Dropped>().filled, [0, 1]);
    assert!(app.world().get::<Popups>(dropdown).is_some());

    // It goes with its dropdown.
    app.world_mut().entity_mut(dropdown).despawn();
    app.update();
    assert!(layers(&mut app).is_empty());
}

/// Presses `entity` with a pointer, as picking would.
fn pointer_press(app: &mut App, entity: Entity) {
    let location = Location {
        target: NormalizedRenderTarget::None {
            width: 400,
            height: 800,
        },
        position: Vec2::ZERO,
    };
    app.world_mut().trigger(PointerPress {
        entity,
        pointer: Pointer::new(PointerId::Touch(1), location),
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
        count: 1,
    });
    app.update();
}

/// An app with pointer focus, as `DefaultPlugins` has it: a press asks
/// for focus on what it lands on, and clears it on the window.
fn pointer_focus_app() -> (App, Entity, Entity) {
    use bevy::{
        input::InputPlugin,
        input_focus::{InputFocusPlugin, pointer_focus::PointerFocusPlugin},
        window::PrimaryWindow,
    };
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        InputFocusPlugin,
        PointerFocusPlugin,
        HeadlessPlugin,
    ));
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    let (dropdown, window) = dropdown(&mut app, 1, 3);
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(dropdown, FocusCause::Navigated);
    (app, dropdown, window)
}

/// A press outside the options closes the popup with focus back on the
/// dropdown, although the press asked the window to clear focus.
#[test]
fn a_press_outside_a_popup_gives_its_dropdown_focus_back() {
    let (mut app, dropdown, _) = pointer_focus_app();
    trigger(&mut app, dropdown);
    assert_eq!(focused(&app), Some(options(&mut app)[1]));
    let layer = layers(&mut app)[0];
    pointer_press(&mut app, layer);
    app.update();
    assert!(!dropdown_state(&app, dropdown).open);
    assert_eq!(focused(&app), Some(dropdown));
}

/// A press inside the popup but on no option (its frame, its list, between
/// rows) keeps focus in the popup, so its keys still work: Esc closes it
/// and goes no further.
#[test]
fn a_press_inside_a_popup_keeps_its_focus() {
    let (mut app, dropdown, window) = pointer_focus_app();
    app.init_resource::<Escaped>();
    app.world_mut().entity_mut(window).observe(
        |key: On<FocusedInput<KeyboardInput>>, mut escaped: ResMut<Escaped>| {
            if key.event().input.key_code == KeyCode::Escape
                && key.event().input.state == ButtonState::Pressed
            {
                escaped.0 += 1;
            }
        },
    );
    trigger(&mut app, dropdown);
    let rows = options(&mut app);
    let world = app.world_mut();
    let frame = world
        .query_filtered::<Entity, With<DropdownPopup>>()
        .single(world)
        .unwrap();
    let list = world
        .query_filtered::<Entity, With<DropdownList>>()
        .single(world)
        .unwrap();
    for inside in [frame, list] {
        pointer_press(&mut app, inside);
        assert!(dropdown_state(&app, dropdown).open);
        assert_eq!(focused(&app), Some(rows[1]), "still in the popup");
    }
    press_key(&mut app, window, KeyCode::Escape, Key::Escape);
    assert!(!dropdown_state(&app, dropdown).open);
    assert_eq!(focused(&app), Some(dropdown));
    assert_eq!(app.world().resource::<Escaped>().0, 0, "spent");
}

/// A pick needs the popup open: a second one, after a first closed it and
/// before it goes, is ignored.
#[test]
fn a_closed_dropdown_takes_no_pick() {
    let mut app = app();
    let (dropdown, _) = dropdown(&mut app, 1, 3);
    trigger(&mut app, dropdown);
    let rows = options(&mut app);
    app.world_mut().trigger(Activate { entity: rows[0] });
    app.world_mut().trigger(Activate { entity: rows[2] });
    app.update();
    assert_eq!(app.world().resource::<Dropped>().asked, [0]);
}

/// A dropdown that loses its `Dropdown` while open takes its popup away,
/// rather than leave a layer over the window swallowing every press.
#[test]
fn a_dropdown_removed_while_open_takes_its_popup_away() {
    let mut app = app();
    let (dropdown, _) = dropdown(&mut app, 0, 2);
    trigger(&mut app, dropdown);
    assert_eq!(layers(&mut app).len(), 1);
    app.world_mut().entity_mut(dropdown).remove::<Dropdown>();
    app.update();
    assert!(layers(&mut app).is_empty());
    assert!(options(&mut app).is_empty());
}

/// An arrow key opens a closed dropdown only when the dropdown itself has
/// focus, not something focusable inside it.
#[test]
fn an_arrow_on_a_control_inside_a_dropdown_leaves_it_closed() {
    let mut app = app();
    let (dropdown, window) = dropdown(&mut app, 0, 2);
    let inside = app.world_mut().spawn((Button, ChildOf(dropdown))).id();
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(inside, FocusCause::Navigated);
    press_key(&mut app, window, KeyCode::ArrowDown, Key::ArrowDown);
    assert!(!dropdown_state(&app, dropdown).open);
    assert_eq!(focused(&app), Some(inside));
}

/// A new selection while the popup is open shows in place: the same
/// popup, its selected option marked anew, focus left where it was.
#[test]
fn a_new_selection_shows_in_the_open_popup() {
    let mut app = app();
    let (dropdown, _) = dropdown(&mut app, 0, 3);
    trigger(&mut app, dropdown);
    let layer = layers(&mut app)[0];
    let rows = options(&mut app);
    let marked = |app: &mut App| {
        let world = app.world_mut();
        let mut marked: Vec<_> = world
            .query_filtered::<&DropdownOption, With<SelectedOption>>()
            .iter(world)
            .map(|option| option.0)
            .collect();
        marked.sort_unstable();
        marked
    };
    assert_eq!(marked(&mut app), [0]);
    app.world_mut()
        .get_mut::<Dropdown>(dropdown)
        .unwrap()
        .selected = 2;
    app.update();
    assert_eq!(layers(&mut app), [layer]);
    assert_eq!(options(&mut app), rows);
    assert_eq!(marked(&mut app), [2]);
    assert_eq!(focused(&app), Some(rows[0]));
    app.update();
    assert_eq!(marked(&mut app), [2], "and stays");
    assert_eq!(app.world().resource::<Dropped>().filled, [0], "filled once");
}

/// A game's Back closes every open popup in one call, before it does
/// anything else, and is told whether there was one.
#[test]
fn back_can_close_the_open_popups_first() {
    #[derive(Resource, Default)]
    struct Closed(Vec<bool>);

    let mut app = app();
    app.init_resource::<Closed>();
    let (dropdown, _) = dropdown(&mut app, 0, 2);
    let back = app.register_system(|mut dropdowns: OpenDropdowns, mut closed: ResMut<Closed>| {
        let open = dropdowns.any();
        closed.0.push(dropdowns.close_all());
        assert_eq!(closed.0.last(), Some(&open));
        assert!(!dropdowns.any());
    });
    trigger(&mut app, dropdown);
    let row = options(&mut app)[0];
    assert_eq!(focused(&app), Some(row));
    app.world_mut().run_system(back).unwrap();
    app.update();
    assert!(!dropdown_state(&app, dropdown).open);
    assert!(layers(&mut app).is_empty());
    assert_eq!(focused(&app), Some(dropdown));
    app.world_mut().run_system(back).unwrap();
    assert_eq!(app.world().resource::<Closed>().0, [true, false]);
}

/// A press on an option focuses it; one on the popup off the options, with
/// focus outside it, puts focus on the selected option, or on the first
/// with none such.
#[test]
fn a_press_in_a_popup_puts_focus_on_an_option() {
    let (mut app, dropdown, _) = pointer_focus_app();
    trigger(&mut app, dropdown);
    let rows = options(&mut app);
    pointer_press(&mut app, rows[0]);
    assert_eq!(focused(&app), Some(rows[0]));

    let world = app.world_mut();
    let frame = world
        .query_filtered::<Entity, With<DropdownPopup>>()
        .single(world)
        .unwrap();
    pointer_press(&mut app, frame);
    assert_eq!(focused(&app), Some(rows[0]), "kept where it was");
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(dropdown, FocusCause::Navigated);
    pointer_press(&mut app, frame);
    assert_eq!(focused(&app), Some(rows[1]), "the selected one");

    app.world_mut()
        .get_mut::<Dropdown>(dropdown)
        .unwrap()
        .selected = 7;
    app.world_mut().resource_mut::<InputFocus>().clear();
    pointer_press(&mut app, frame);
    assert_eq!(focused(&app), Some(rows[0]), "the first");
    assert!(dropdown_state(&app, dropdown).open);
}

/// To assistive technology a dropdown is a combo box, collapsed, and
/// expanded while open, then controlling its popup's list box; the
/// options are list box options, the selected one selected, which follows
/// a new selection.
#[test]
fn a_dropdown_tells_assistive_technology_what_it_is() {
    use accesskit::{NodeId, Role};
    use bevy::a11y::AccessibilityNode;

    let mut app = app();
    let (dropdown, _) = dropdown(&mut app, 1, 3);
    app.update();
    let node = |app: &App, entity: Entity| {
        app.world()
            .get::<AccessibilityNode>(entity)
            .unwrap()
            .0
            .clone()
    };
    let closed = node(&app, dropdown);
    assert_eq!(closed.role(), Role::ComboBox);
    assert_eq!(closed.is_expanded(), Some(false));
    assert!(closed.controls().is_empty());

    trigger(&mut app, dropdown);
    let world = app.world_mut();
    let list = world
        .query_filtered::<Entity, With<DropdownList>>()
        .single(world)
        .unwrap();
    let open = node(&app, dropdown);
    assert_eq!(open.role(), Role::ComboBox);
    assert_eq!(open.is_expanded(), Some(true));
    assert_eq!(open.controls(), [NodeId(list.to_bits())]);
    assert_eq!(node(&app, list).role(), Role::ListBox);
    let described = |app: &mut App| {
        options(app)
            .into_iter()
            .map(|row| {
                let row = node(app, row);
                (row.role(), row.is_selected())
            })
            .collect::<Vec<_>>()
    };
    let option = |selected| (Role::ListBoxOption, Some(selected));
    assert_eq!(
        described(&mut app),
        [option(false), option(true), option(false)]
    );

    app.world_mut()
        .get_mut::<Dropdown>(dropdown)
        .unwrap()
        .selected = 2;
    app.update();
    assert_eq!(
        described(&mut app),
        [option(false), option(false), option(true)]
    );

    trigger(&mut app, dropdown);
    let closed = node(&app, dropdown);
    assert_eq!(closed.is_expanded(), Some(false));
    assert!(closed.controls().is_empty());
}

/// Whether the part `part` is locked (`InteractionDisabled`).
fn locked<P: Component + PartialEq>(app: &mut App, part: P) -> bool {
    app.world_mut()
        .query::<(&P, Has<InteractionDisabled>)>()
        .iter(app.world())
        .find(|(p, _)| **p == part)
        .unwrap()
        .1
}

/// Locks `part`, or unlocks it, as a game would.
fn lock<P: Component + PartialEq>(app: &mut App, part: P, on: bool) {
    let entity = app
        .world_mut()
        .query::<(Entity, &P)>()
        .iter(app.world())
        .find(|(_, p)| **p == part)
        .unwrap()
        .0;
    let mut entity = app.world_mut().entity_mut(entity);
    if on {
        entity.insert(InteractionDisabled);
    } else {
        entity.remove::<InteractionDisabled>();
    }
}

/// A stepper locks a key only while it is at its end, and a game's own
/// lock on a key is the key's whatever the stepper does: one put on a key
/// off its end stays as the value moves, and one put on or taken off a
/// key the stepper locks is the key's once the value leaves the end.
///
/// Wrong answers: the stepper taking off every lock off the ends (ruled
/// out by Up, locked by the game mid-range and still locked after the
/// value moves), and a stepper that puts back what the key had as it
/// came to the end (ruled out by Down, unlocked then and locked by the
/// game at the end: locked after).
#[test]
fn a_stepper_keeps_a_games_own_lock_on_its_keys() {
    let mut app = app();
    let stepper = spawn(
        &mut app,
        Stepper {
            value: 1,
            min: 0,
            max: 3,
        },
        &[StepperKey::Down, StepperKey::Up],
    );
    app.update();
    let set = |app: &mut App, value| {
        app.world_mut().get_mut::<Stepper>(stepper).unwrap().value = value;
        app.update();
    };
    lock(&mut app, StepperKey::Up, true);
    set(&mut app, 2);
    assert!(locked(&mut app, StepperKey::Up), "the game's lock stays");
    assert!(!locked(&mut app, StepperKey::Down));

    set(&mut app, 0);
    assert!(locked(&mut app, StepperKey::Down), "at its end");
    lock(&mut app, StepperKey::Down, false);
    app.update();
    assert!(locked(&mut app, StepperKey::Down), "still at its end");
    lock(&mut app, StepperKey::Down, true);
    set(&mut app, 1);
    assert!(
        locked(&mut app, StepperKey::Down),
        "the game's lock, put on at the end"
    );
    lock(&mut app, StepperKey::Down, false);
    set(&mut app, 0);
    lock(&mut app, StepperKey::Down, true);
    lock(&mut app, StepperKey::Down, false);
    set(&mut app, 2);
    assert!(
        !locked(&mut app, StepperKey::Down),
        "the game's unlock, made at the end"
    );
    assert!(
        locked(&mut app, StepperKey::Up),
        "the game's lock, all along"
    );
}

/// A pager locks a step only while it has nowhere to turn, and a game's
/// own lock on a step stays as the page turns.
///
/// Wrong answer: the pager taking off every lock from a step that can
/// turn. Ruled out by Next, locked by the game on the first page and
/// still locked on the second; and Previous, locked by the game on the
/// first page, where the pager locks it too, and still locked after.
#[test]
fn a_pager_keeps_a_games_own_lock_on_its_steps() {
    let mut app = app();
    let pager = spawn(
        &mut app,
        Pager { page: 0, pages: 3 },
        &[PagerStep::Previous, PagerStep::Next],
    );
    app.update();
    assert!(locked(&mut app, PagerStep::Previous), "nowhere to turn");
    lock(&mut app, PagerStep::Previous, true);
    lock(&mut app, PagerStep::Next, true);
    app.world_mut().get_mut::<Pager>(pager).unwrap().page = 1;
    app.update();
    assert!(locked(&mut app, PagerStep::Next), "the game's lock stays");
    assert!(
        locked(&mut app, PagerStep::Previous),
        "the game's, put on at the end"
    );
    lock(&mut app, PagerStep::Previous, false);
    app.update();
    assert!(!locked(&mut app, PagerStep::Previous));
}

/// A locked choice locks every option, and a game's own lock on one
/// option stays as the choice is locked and unlocked; a game's unlock
/// made while the choice is locked doesn't unlock it.
///
/// Wrong answers: the choice taking off every lock as it is unlocked
/// (ruled out by B, locked by the game, still locked after), and one
/// that takes a game's unlock for its own (ruled out by A, unlocked by
/// the game while the choice is locked, and locked until it isn't).
#[test]
fn a_choice_keeps_a_games_own_lock_on_its_options() {
    use neon_ui::headless::{Choice, ChoiceOption};

    let mut app = app();
    let world = app.world_mut();
    let choice = world.spawn(Choice::default()).id();
    world.spawn((Button, ChoiceOption(0), ChildOf(choice)));
    world.spawn((Button, ChoiceOption(1), ChildOf(choice)));
    app.update();
    let disable = |app: &mut App, disabled| {
        app.world_mut().get_mut::<Choice>(choice).unwrap().disabled = disabled;
        app.update();
    };
    lock(&mut app, ChoiceOption(1), true);
    disable(&mut app, true);
    assert!(locked(&mut app, ChoiceOption(0)));
    lock(&mut app, ChoiceOption(0), false);
    app.update();
    assert!(locked(&mut app, ChoiceOption(0)), "the choice is locked");
    disable(&mut app, false);
    assert!(!locked(&mut app, ChoiceOption(0)));
    assert!(locked(&mut app, ChoiceOption(1)), "the game's lock stays");
}

/// The entity of the part `part`.
fn part<P: Component + PartialEq>(app: &mut App, part: P) -> Entity {
    app.world_mut()
        .query::<(Entity, &P)>()
        .iter(app.world())
        .find(|(_, p)| **p == part)
        .unwrap()
        .0
}

/// Whether `entity` is locked.
fn is_locked(app: &App, entity: Entity) -> bool {
    app.world().entity(entity).contains::<InteractionDisabled>()
}

/// Locks `entity` and unlocks it again, as a game would, a frame each:
/// whether it is locked after.
fn lock_and_unlock(app: &mut App, entity: Entity) -> bool {
    app.world_mut()
        .entity_mut(entity)
        .insert(InteractionDisabled);
    app.update();
    app.world_mut()
        .entity_mut(entity)
        .remove::<InteractionDisabled>();
    app.update();
    is_locked(app, entity)
}

/// A stepper's key lets go of its lock as soon as it is no longer the
/// stepper's key at its end, whether it stops being a key or is moved out
/// from under the stepper, and the game's unlock is its own after; a key
/// moved in under a stepper at its end is locked.
///
/// Wrong answers: a key let go of only as the stepper changes (ruled out
/// by each key unlocked with the stepper left as it is), and one let go
/// of without its lock put back (ruled out by the game's unlock after).
#[test]
fn a_key_no_longer_at_its_steppers_end_lets_go() {
    let mut app = app();
    let stepper = spawn(
        &mut app,
        Stepper {
            value: 0,
            min: 0,
            max: 0,
        },
        &[StepperKey::Down, StepperKey::Up],
    );
    app.update();
    let down = part(&mut app, StepperKey::Down);
    let up = part(&mut app, StepperKey::Up);
    assert!(
        is_locked(&app, down) && is_locked(&app, up),
        "both at an end"
    );

    app.world_mut().entity_mut(down).remove::<StepperKey>();
    app.update();
    assert!(!is_locked(&app, down), "no longer a key");
    assert!(!lock_and_unlock(&mut app, down));

    let elsewhere = app.world_mut().spawn_empty().id();
    app.world_mut().entity_mut(up).insert(ChildOf(elsewhere));
    app.update();
    assert!(!is_locked(&app, up), "moved out from under the stepper");
    assert!(!lock_and_unlock(&mut app, up));

    app.world_mut().entity_mut(up).insert(ChildOf(stepper));
    app.update();
    assert!(is_locked(&app, up), "moved back in, at its end");
}

/// A pager's step lets go of its lock as soon as it is no longer a step
/// of a pager with nowhere to turn, and is locked as it is moved under
/// one.
///
/// Wrong answer: a step let go of only as its pager changes, and one
/// with no pager above it skipped. Ruled out by each step unlocked, the
/// pager left as it is.
#[test]
fn a_step_no_longer_with_nowhere_to_turn_lets_go() {
    let mut app = app();
    let pager = spawn(
        &mut app,
        Pager { page: 0, pages: 1 },
        &[PagerStep::Previous, PagerStep::Next],
    );
    app.update();
    let previous = part(&mut app, PagerStep::Previous);
    let next = part(&mut app, PagerStep::Next);
    assert!(is_locked(&app, previous) && is_locked(&app, next));

    app.world_mut().entity_mut(previous).remove::<PagerStep>();
    app.update();
    assert!(!is_locked(&app, previous), "no longer a step");
    assert!(!lock_and_unlock(&mut app, previous));

    app.world_mut().entity_mut(next).remove::<ChildOf>();
    app.update();
    assert!(!is_locked(&app, next), "moved out from under the pager");
    assert!(!lock_and_unlock(&mut app, next));

    app.world_mut().entity_mut(next).insert(ChildOf(pager));
    app.update();
    assert!(is_locked(&app, next), "moved back in, with nowhere to turn");
}

/// An option of a locked choice lets go of its lock as soon as it is no
/// longer one, whether it stops being an option or leaves the choice,
/// and is locked as it is put in one.
///
/// Wrong answer: an option let go of only as its choice changes. Ruled
/// out by each option unlocked, the choice left locked.
#[test]
fn an_option_no_longer_of_a_locked_choice_lets_go() {
    use neon_ui::headless::{Choice, ChoiceOption};

    let mut app = app();
    let world = app.world_mut();
    let choice = world
        .spawn(Choice {
            disabled: true,
            ..default()
        })
        .id();
    let first = world.spawn((Button, ChoiceOption(0), ChildOf(choice))).id();
    let second = world.spawn((Button, ChoiceOption(1), ChildOf(choice))).id();
    app.update();
    assert!(is_locked(&app, first) && is_locked(&app, second));

    app.world_mut().entity_mut(first).remove::<ChoiceOption>();
    app.update();
    assert!(!is_locked(&app, first), "no longer an option");
    assert!(!lock_and_unlock(&mut app, first));

    app.world_mut().entity_mut(second).remove::<ChildOf>();
    app.update();
    assert!(!is_locked(&app, second), "out of the choice");
    assert!(!lock_and_unlock(&mut app, second));

    app.world_mut().entity_mut(second).insert(ChildOf(choice));
    app.update();
    assert!(is_locked(&app, second), "put back in the locked choice");
}

/// A locked dropdown that stops being one lets go of its lock.
///
/// Wrong answer: a lock let go of only as `disabled` is cleared. Ruled
/// out by the node unlocked, and the game's unlock its own, after.
#[test]
fn a_dropdown_no_longer_one_lets_go_of_its_lock() {
    let mut app = app();
    let (dropdown, _) = dropdown(&mut app, 0, 2);
    app.world_mut()
        .get_mut::<Dropdown>(dropdown)
        .unwrap()
        .disabled = true;
    app.update();
    assert!(is_locked(&app, dropdown));
    app.world_mut().entity_mut(dropdown).remove::<Dropdown>();
    app.update();
    assert!(!is_locked(&app, dropdown), "no longer a dropdown");
    assert!(!lock_and_unlock(&mut app, dropdown));
}

/// A dropdown that the game stops being one from its observer of the lock
/// put on it, as it is locked, lets go of the lock, and the game's lock
/// and unlock are its own after; one beside it, locked alike and left a
/// dropdown, is locked.
///
/// Wrong answers: a lock's record that counts the dropdown's hold before
/// the hold is on it, so that the dropdown, let go of as it stops being
/// one, has nothing to let go of, and the hold put on after locks it for
/// good (ruled out by the node unlocked); and a hold put on first and
/// counted after, whose let go leaves the lock held by a record with no
/// holder (ruled out by the game's unlock sticking).
#[test]
fn a_dropdown_no_longer_one_as_it_is_locked_lets_go_of_its_lock() {
    #[derive(Resource)]
    struct Once;
    let mut app = app();
    let (dropdown, _) = dropdown(&mut app, 0, 2);
    let beside = app.world_mut().spawn(Dropdown::default()).id();
    app.world_mut().add_observer(
        move |e: On<Insert<InteractionDisabled>>, o: Option<Res<Once>>, mut c: Commands| {
            if e.entity == dropdown && o.is_some() {
                c.remove_resource::<Once>();
                c.entity(dropdown).remove::<Dropdown>();
            }
        },
    );
    app.update();
    app.world_mut().insert_resource(Once);
    for node in [dropdown, beside] {
        app.world_mut().get_mut::<Dropdown>(node).unwrap().disabled = true;
    }
    app.update();
    app.update();
    assert!(
        app.world().get::<Dropdown>(dropdown).is_none(),
        "no longer one"
    );
    assert!(!is_locked(&app, dropdown), "let go of");
    assert!(!lock_and_unlock(&mut app, dropdown), "the game's unlock");
    assert!(is_locked(&app, beside), "beside: locked");
}

/// The parts follow what is around them, not only themselves: a row of
/// keys or steps moved out from under its stepper or pager lets go, as do
/// the keys, steps and options of a stepper, pager or choice that stops
/// being one; made one again, it locks them again.
///
/// Wrong answer: parts checked as they themselves are moved or change
/// role, and as their owner changes, but not as an ancestor between them
/// is moved or the owner's role is taken away. Ruled out by each part let
/// go of with nothing on it touched.
#[test]
fn parts_follow_what_is_around_them() {
    use neon_ui::headless::{Choice, ChoiceOption};

    let mut app = app();
    let at_end = Stepper {
        value: 0,
        min: 0,
        max: 0,
    };
    let stepper = spawn(&mut app, at_end, &[StepperKey::Down, StepperKey::Up]);
    let pager = spawn(
        &mut app,
        Pager { page: 0, pages: 1 },
        &[PagerStep::Previous, PagerStep::Next],
    );
    let choice = app
        .world_mut()
        .spawn(Choice {
            disabled: true,
            ..default()
        })
        .id();
    let option = app
        .world_mut()
        .spawn((Button, ChoiceOption(0), ChildOf(choice)))
        .id();
    app.update();
    let down = part(&mut app, StepperKey::Down);
    let next = part(&mut app, PagerStep::Next);
    assert!(is_locked(&app, down) && is_locked(&app, next) && is_locked(&app, option));

    let row = app.world().get::<ChildOf>(down).unwrap().parent();
    app.world_mut().entity_mut(row).remove::<ChildOf>();
    app.update();
    assert!(!is_locked(&app, down), "its row moved out");
    app.world_mut().entity_mut(row).insert(ChildOf(stepper));
    app.update();
    assert!(is_locked(&app, down), "its row moved back");

    app.world_mut().entity_mut(stepper).remove::<Stepper>();
    app.world_mut().entity_mut(pager).remove::<Pager>();
    app.world_mut().entity_mut(choice).remove::<Choice>();
    app.update();
    assert!(!is_locked(&app, down), "no longer a stepper's");
    assert!(!is_locked(&app, next), "no longer a pager's");
    assert!(!is_locked(&app, option), "no longer a choice's");
    assert!(!lock_and_unlock(&mut app, down));

    app.world_mut().entity_mut(stepper).insert(at_end);
    app.update();
    assert!(is_locked(&app, down), "a stepper's again");
}

/// A key given the other way round follows its new way: a stepper at its
/// low end locks the key that steps down, whichever entity that is.
///
/// Wrong answer: a key checked as it comes, and as its stepper changes,
/// but not as its way is given anew. Ruled out by the stepper left as it
/// is.
#[test]
fn a_key_given_the_other_way_follows_it() {
    let mut app = app();
    spawn(
        &mut app,
        Stepper {
            value: 0,
            min: 0,
            max: 5,
        },
        &[StepperKey::Down, StepperKey::Up],
    );
    app.update();
    let down = part(&mut app, StepperKey::Down);
    let up = part(&mut app, StepperKey::Up);
    assert!(is_locked(&app, down) && !is_locked(&app, up));
    app.world_mut().entity_mut(down).insert(StepperKey::Up);
    app.world_mut().entity_mut(up).insert(StepperKey::Down);
    app.update();
    assert!(!is_locked(&app, down), "now steps up");
    assert!(is_locked(&app, up), "now steps down, at the low end");
}

/// Spawns, as a game would, a stepper at the bottom with its keys, a
/// pager on its first page with its steps, a locked choice with its
/// options, and a locked dropdown, and lets the kit lock what it locks.
/// Gives, for each part it locks (the stepper's Down, the pager's
/// Previous, the choice's options, the dropdown), the part and the node
/// it is under, if any.
fn parts_the_kit_locks(app: &mut App) -> Vec<(Entity, Option<Entity>)> {
    use neon_ui::headless::{Choice, ChoiceOption};
    spawn(
        app,
        Stepper {
            value: 0,
            min: 0,
            max: 2,
        },
        &[StepperKey::Down, StepperKey::Up],
    );
    spawn(
        app,
        Pager { page: 0, pages: 3 },
        &[PagerStep::Previous, PagerStep::Next],
    );
    // An option is a child of its choice.
    let world = app.world_mut();
    let choice = world
        .spawn(Choice {
            selected: 0,
            disabled: true,
        })
        .id();
    for option in 0..2 {
        world.spawn((Button, ChoiceOption(option), ChildOf(choice)));
    }
    let dropdown = app
        .world_mut()
        .spawn((
            Dropdown {
                disabled: true,
                ..default()
            },
            Button,
        ))
        .id();
    app.update();
    let held = [
        part(app, StepperKey::Down),
        part(app, PagerStep::Previous),
        part(app, ChoiceOption(0)),
        dropdown,
    ];
    held.into_iter()
        .map(|entity| {
            assert!(is_locked(app, entity), "{entity}: locked by the kit");
            (
                entity,
                app.world().get::<ChildOf>(entity).map(ChildOf::parent),
            )
        })
        .collect()
}

/// Spawns what the game gave `held`, a part the kit locks, under
/// `parent` if any: a fresh part as the game would spawn it there.
fn as_the_game_spawned(app: &mut App, held: Entity, parent: Option<Entity>) -> Entity {
    use neon_ui::headless::ChoiceOption;
    let world = app.world_mut();
    let node = world.entity(held);
    let key = node.get::<StepperKey>().copied();
    let step = node.get::<PagerStep>().copied();
    let option = node.get::<ChoiceOption>().copied();
    let dropdown = node.get::<Dropdown>().copied();
    let mut fresh = world.spawn(Button);
    if let Some(parent) = parent {
        fresh.insert(ChildOf(parent));
    }
    if let Some(key) = key {
        fresh.insert(key);
    }
    if let Some(step) = step {
        fresh.insert(step);
    }
    if let Some(option) = option {
        fresh.insert(option);
    }
    if let Some(dropdown) = dropdown {
        fresh.insert(dropdown);
    }
    fresh.id()
}

/// A copy of each part the kit locks by a rule of its own is, to the
/// rule, a part spawned as the game set it: a key at its stepper's end,
/// a step with nowhere to turn, an option of a locked choice and a locked
/// dropdown, each copied beside it and with no parent, are locked or not,
/// frame by frame, as a part the game spawns there with them, and so once
/// what they are under no longer locks them.
///
/// Wrong answers: a copy locked for good by a lock it was copied with,
/// or by a holder no rule gave it (ruled out by each copy with no parent,
/// or once its widget lets go, unlocked as its twin is); and a copy
/// unlocked for good by its copied record (ruled out by each copy under
/// its widget locked as its twin is).
#[test]
fn a_copy_of_a_part_the_kit_locks_is_as_a_part_spawned_there() {
    let mut app = app();
    let held = parts_the_kit_locks(&mut app);
    let mut twins = Vec::new();
    for &(part, parent) in &held {
        for under in [parent, None] {
            let mut node = app.world_mut().entity_mut(part);
            let copy = match under {
                Some(_) => node.clone_and_spawn(),
                None => node.clone_and_spawn_with_opt_out(|builder| {
                    builder.deny::<ChildOf>();
                }),
            };
            let fresh = as_the_game_spawned(&mut app, part, under);
            twins.push((copy, fresh));
        }
    }
    let alike = |app: &App, at: &str| {
        for &(copy, fresh) in &twins {
            assert_eq!(
                is_locked(app, copy),
                is_locked(app, fresh),
                "{at}: {copy} as {fresh}"
            );
        }
    };
    for frame in 0..3 {
        app.update();
        alike(&app, &format!("frame {frame}"));
    }
    assert!(
        twins
            .iter()
            .step_by(2)
            .all(|&(copy, _)| is_locked(&app, copy))
    );
    // Each widget lets go.
    let world = app.world_mut();
    world
        .query::<&mut Stepper>()
        .single_mut(world)
        .unwrap()
        .value = 1;
    world.query::<&mut Pager>().single_mut(world).unwrap().page = 1;
    world
        .query::<&mut neon_ui::headless::Choice>()
        .single_mut(world)
        .unwrap()
        .disabled = false;
    for mut dropdown in world.query::<&mut Dropdown>().iter_mut(world) {
        dropdown.disabled = false;
    }
    for frame in 0..3 {
        app.update();
        alike(&app, &format!("let go, frame {frame}"));
    }
    assert!(twins.iter().all(|&(copy, _)| !is_locked(&app, copy)));
}

/// A key and its copy, and when the copy is to be made.
#[derive(Resource)]
struct CopyLate {
    key: Entity,
    row: Entity,
    made: Option<(Entity, Entity)>,
    seen: Vec<(bool, bool)>,
}

/// A key at its stepper's end copied in `PostUpdate`, after the parts'
/// locks ran that frame, is locked as a key the game spawns beside it
/// then: unlocked to the next frame's input, in `PreUpdate`, and locked
/// from that frame's `UiPhase::Parts` on, as a part spawned there is.
///
/// Wrong answer: a copy that takes the key's lock with it, or one locked
/// later than a key spawned there (ruled out by the copy as its twin in
/// each frame's `PreUpdate`).
#[test]
fn a_key_copied_late_in_a_frame_is_locked_as_one_spawned_then() {
    let mut app = app();
    spawn(
        &mut app,
        Stepper {
            value: 0,
            min: 0,
            max: 2,
        },
        &[StepperKey::Down, StepperKey::Up],
    );
    app.update();
    let key = part(&mut app, StepperKey::Down);
    let row = app.world().get::<ChildOf>(key).unwrap().parent();
    app.insert_resource(CopyLate {
        key,
        row,
        made: None,
        seen: Vec::new(),
    })
    .add_systems(PostUpdate, |world: &mut World| {
        let late = world.resource::<CopyLate>();
        if late.made.is_some() {
            return;
        }
        let (key, row) = (late.key, late.row);
        let copy = world.entity_mut(key).clone_and_spawn();
        let fresh = world.spawn((Button, StepperKey::Down, ChildOf(row))).id();
        world.resource_mut::<CopyLate>().made = Some((copy, fresh));
    })
    .add_systems(
        PreUpdate,
        |late: ResMut<CopyLate>, locks: Query<Has<InteractionDisabled>>| {
            let late = late.into_inner();
            if let Some((copy, fresh)) = late.made {
                late.seen
                    .push((locks.get(copy).unwrap(), locks.get(fresh).unwrap()));
            }
        },
    );
    for _ in 0..3 {
        app.update();
    }
    let seen = &app.world().resource::<CopyLate>().seen;
    assert_eq!(seen, &[(false, false), (true, true)], "copy, twin");
}
