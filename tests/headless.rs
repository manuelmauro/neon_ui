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
    DropdownPopups, HeadlessPlugin, PageChanged, Pager, PagerStep, PopupOf, Stepper, StepperKey,
    dropdown_self_update, stepper_self_update,
};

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
                open: false,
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

/// Open from code, a dropdown opens its popup; a new selection, or its
/// popup despawned while it stays open, builds the popup again.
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
    app.update();
    assert_eq!(layers(&mut app).len(), 1);
    let rows = options(&mut app);
    assert_eq!(focused(&app), Some(rows[1]));

    let layer = layers(&mut app)[0];
    app.world_mut().entity_mut(layer).despawn();
    app.update();
    assert_eq!(layers(&mut app).len(), 1);
    assert_eq!(app.world().resource::<Dropped>().filled, [0, 1, 1]);
    assert!(app.world().get::<DropdownPopups>(dropdown).is_some());

    // It goes with its dropdown.
    app.world_mut().entity_mut(dropdown).despawn();
    app.update();
    assert!(layers(&mut app).is_empty());
}
