//! The dropdown, spawned from its scene in a headless app: opening and
//! closing it, picking by tap and by key, and its popup's life.

use bevy::{
    camera::NormalizedRenderTarget,
    input::{
        ButtonState, InputPlugin,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, FocusedInput, InputFocus, InputFocusPlugin},
    picking::{
        backend::HitData,
        events::{Pointer, PointerPress},
        pointer::{Location, PointerButton, PointerId},
    },
    prelude::*,
    scene::ScenePlugin,
    ui::{InteractionDisabled, UiScale},
    ui_widgets::{Activate, ButtonPlugin, ModalDialogPlugin},
};
use neon_ui::{
    NeonUiPlugin,
    controls::{ChoiceChanged, DropdownChevron, DropdownLabel, DropdownOptions, NeonDropdown},
    headless::{DROPDOWN_Z, Dropdown, DropdownOption, DropdownPopup},
    popup::PopupOf,
    skin::{self, Skin},
    theme,
};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        ScenePlugin,
        InputPlugin,
        InputFocusPlugin,
        ModalDialogPlugin,
        // Enter and Space on a button, as `DefaultPlugins` adds it.
        ButtonPlugin,
        NeonUiPlugin,
    ))
    .init_resource::<UiScale>()
    // Labels hold handles to the embedded fonts, which this app never loads.
    .init_asset::<Font>()
    .init_resource::<Chosen>()
    .init_resource::<Escaped>();
    app
}

/// What the game was told was chosen.
#[derive(Resource, Default)]
struct Chosen(Vec<usize>);

/// How many times Esc reached the window.
#[derive(Resource, Default)]
struct Escaped(usize);

/// A dropdown of three languages, the third chosen, and the window keys
/// go up to.
fn languages(app: &mut App) -> (Entity, Entity) {
    let window = app
        .world_mut()
        .spawn(Window::default())
        .observe(
            |key: On<FocusedInput<KeyboardInput>>, mut escaped: ResMut<Escaped>| {
                if key.event().input.key_code == KeyCode::Escape
                    && key.event().input.state == ButtonState::Pressed
                {
                    escaped.0 += 1;
                }
            },
        )
        .id();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonDropdown { @options: vec!["AS DEVICE".into(), "ENGLISH".into(), "日本語".into()] }
        NeonDropdown { selected: 2 }
        on(|changed: On<ChoiceChanged>, mut chosen: ResMut<Chosen>| chosen.0.push(changed.index))
    });
    app.update();
    app.update();
    let dropdown = app
        .world_mut()
        .query_filtered::<Entity, With<NeonDropdown>>()
        .single(app.world())
        .unwrap();
    (dropdown, window)
}

fn state(app: &App, dropdown: Entity) -> NeonDropdown {
    app.world().get::<NeonDropdown>(dropdown).unwrap().clone()
}

fn label(app: &mut App) -> String {
    let world = app.world_mut();
    world
        .query_filtered::<&Text, With<DropdownLabel>>()
        .single(world)
        .unwrap()
        .0
        .clone()
}

/// The options of the open popup whose mark shows.
fn marked(app: &mut App) -> Vec<usize> {
    let world = app.world_mut();
    let mut nodes = world.query::<&Node>();
    let mut options = world.query::<(&DropdownOption, &Children)>();
    let mut marked: Vec<_> = options
        .iter(world)
        .filter(|(_, children)| {
            let mark = nodes.get(world, *children.last().unwrap()).unwrap();
            mark.display != Display::None
        })
        .map(|(option, _)| option.0)
        .collect();
    marked.sort_unstable();
    marked
}

/// The options shown in the open popup, by index: each one's entity,
/// label and skin.
fn shown(app: &mut App) -> Vec<(usize, Entity, String, Skin)> {
    let world = app.world_mut();
    let mut options = world.query::<(Entity, &DropdownOption, &Children, &Skin)>();
    let mut texts = world.query::<&Text>();
    let mut rows: Vec<_> = options
        .iter(world)
        .map(|(entity, option, children, skin)| {
            let label = children
                .iter()
                .find_map(|child| texts.get(world, child).ok())
                .unwrap()
                .0
                .clone();
            (option.0, entity, label, *skin)
        })
        .collect();
    rows.sort_by_key(|row| row.0);
    rows
}

fn popups(app: &mut App) -> usize {
    let world = app.world_mut();
    world
        .query_filtered::<(), With<DropdownPopup>>()
        .iter(world)
        .count()
}

fn focused(app: &App) -> Option<Entity> {
    app.world().resource::<InputFocus>().get()
}

fn activate(app: &mut App, entity: Entity) {
    app.world_mut().trigger(Activate { entity });
    app.update();
}

/// Presses `code` on the focused entity, as the input dispatch would.
fn key(app: &mut App, window: Entity, code: KeyCode, logical: Key) {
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

/// Closed, a dropdown shows the chosen option's label beside a chevron,
/// and no popup; a tap opens one with every option, the chosen one lit,
/// focused and drawn over the rest of the UI.
#[test]
fn a_dropdown_shows_its_choice_and_opens_on_a_tap() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    assert_eq!(label(&mut app), "日本語");
    assert_eq!(popups(&mut app), 0);
    let world = app.world_mut();
    let closed = world
        .query_filtered::<&UiTransform, With<DropdownChevron>>()
        .single(world)
        .unwrap()
        .rotation;

    activate(&mut app, dropdown);
    assert!(state(&app, dropdown).open);
    assert_eq!(popups(&mut app), 1);
    let rows = shown(&mut app);
    let labels: Vec<_> = rows.iter().map(|row| row.2.as_str()).collect();
    assert_eq!(labels, ["AS DEVICE", "ENGLISH", "日本語"]);
    let lit: Vec<_> = rows
        .iter()
        .filter(|row| row.3 == skin::TOGGLE_ON)
        .map(|row| row.0)
        .collect();
    assert_eq!(lit, [2]);
    assert_eq!(marked(&mut app), [2]);
    assert_eq!(focused(&app), Some(rows[2].1));

    let world = app.world_mut();
    let (layer, z) = world
        .query::<(&PopupOf, &GlobalZIndex)>()
        .single(world)
        .unwrap();
    assert_eq!((layer.0, z.0), (dropdown, DROPDOWN_Z));
    let open = world
        .query_filtered::<&UiTransform, With<DropdownChevron>>()
        .single(world)
        .unwrap()
        .rotation;
    assert_ne!(open, closed, "the chevron turns");

    // Every option is a full-size touch target.
    let world = app.world_mut();
    for node in world
        .query_filtered::<&Node, With<DropdownOption>>()
        .iter(world)
    {
        assert_eq!(node.min_height, px(theme::TARGET_MIN));
    }

    // A second tap closes it.
    activate(&mut app, dropdown);
    assert!(!state(&app, dropdown).open);
    assert_eq!(popups(&mut app), 0);
}

/// Tapping an option picks it: the dropdown closes, shows it, has the
/// focus back and tells the game, once; picking the chosen one again only
/// closes it.
#[test]
fn picking_an_option_chooses_it_and_closes() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    activate(&mut app, dropdown);
    let first = shown(&mut app)[0].1;
    activate(&mut app, first);

    assert_eq!(state(&app, dropdown).selected, 0);
    assert!(!state(&app, dropdown).open);
    assert_eq!(popups(&mut app), 0);
    assert_eq!(focused(&app), Some(dropdown));
    assert_eq!(label(&mut app), "AS DEVICE");
    assert_eq!(app.world().resource::<Chosen>().0, [0]);

    activate(&mut app, dropdown);
    let first = shown(&mut app)[0].1;
    activate(&mut app, first);
    assert!(!state(&app, dropdown).open);
    assert_eq!(app.world().resource::<Chosen>().0, [0], "told once");

    // Set from code, it shows the new option and tells nothing.
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .selected = 1;
    app.update();
    assert_eq!(label(&mut app), "ENGLISH");
    assert_eq!(app.world().resource::<Chosen>().0, [0]);
}

/// From the keyboard: an arrow opens the dropdown, the arrows, Home and
/// End move among the options, Enter picks; Esc closes it and goes no
/// further, Tab closes it, and both give the dropdown its focus back.
#[test]
fn the_keyboard_opens_moves_picks_and_closes() {
    let mut app = app();
    let (dropdown, window) = languages(&mut app);
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(dropdown, bevy::input_focus::FocusCause::Navigated);

    key(&mut app, window, KeyCode::ArrowDown, Key::ArrowDown);
    assert!(state(&app, dropdown).open);
    let rows: Vec<_> = shown(&mut app).iter().map(|row| row.1).collect();
    assert_eq!(focused(&app), Some(rows[2]), "on the chosen option");
    key(&mut app, window, KeyCode::ArrowDown, Key::ArrowDown);
    assert_eq!(focused(&app), Some(rows[2]), "the last stays last");
    key(&mut app, window, KeyCode::Home, Key::Home);
    assert_eq!(focused(&app), Some(rows[0]));
    key(&mut app, window, KeyCode::ArrowUp, Key::ArrowUp);
    assert_eq!(focused(&app), Some(rows[0]), "the first stays first");
    key(&mut app, window, KeyCode::ArrowDown, Key::ArrowDown);
    assert_eq!(focused(&app), Some(rows[1]));
    key(&mut app, window, KeyCode::End, Key::End);
    assert_eq!(focused(&app), Some(rows[2]));
    key(&mut app, window, KeyCode::ArrowUp, Key::ArrowUp);
    assert_eq!(focused(&app), Some(rows[1]));

    // Enter on an option activates it, as on any button.
    key(&mut app, window, KeyCode::Enter, Key::Enter);
    assert_eq!(state(&app, dropdown).selected, 1);
    assert!(!state(&app, dropdown).open);
    assert_eq!(focused(&app), Some(dropdown));
    assert_eq!(app.world().resource::<Chosen>().0, [1]);

    // Enter on the dropdown opens it; Esc closes it, and is spent.
    key(&mut app, window, KeyCode::Enter, Key::Enter);
    assert!(state(&app, dropdown).open);
    key(&mut app, window, KeyCode::Escape, Key::Escape);
    assert!(!state(&app, dropdown).open);
    assert_eq!(popups(&mut app), 0);
    assert_eq!(focused(&app), Some(dropdown));
    assert_eq!(app.world().resource::<Escaped>().0, 0);
    // Closed, Esc is left for the screen.
    key(&mut app, window, KeyCode::Escape, Key::Escape);
    assert_eq!(app.world().resource::<Escaped>().0, 1);

    key(&mut app, window, KeyCode::ArrowUp, Key::ArrowUp);
    assert!(state(&app, dropdown).open);
    key(&mut app, window, KeyCode::Tab, Key::Tab);
    assert!(!state(&app, dropdown).open);
    assert_eq!(focused(&app), Some(dropdown));
    assert_eq!(app.world().resource::<Chosen>().0, [1], "nothing picked");
}

/// A press outside the options closes the popup without picking; a press
/// on the popup's own frame does not.
#[test]
fn a_press_outside_closes_the_popup() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    activate(&mut app, dropdown);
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
    assert!(state(&app, dropdown).open, "the frame is inside");

    let world = app.world_mut();
    let layer = world
        .query_filtered::<Entity, With<PopupOf>>()
        .single(world)
        .unwrap();
    press(&mut app, layer);
    assert!(!state(&app, dropdown).open);
    assert_eq!(popups(&mut app), 0);
    assert_eq!(state(&app, dropdown).selected, 2);
    assert!(app.world().resource::<Chosen>().0.is_empty());
}

/// A locked dropdown doesn't open, by tap or key, and locking an open one
/// closes it.
#[test]
fn a_locked_dropdown_stays_closed() {
    let mut app = app();
    let (dropdown, window) = languages(&mut app);
    activate(&mut app, dropdown);
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .disabled = true;
    app.update();
    assert!(!state(&app, dropdown).open);
    assert_eq!(popups(&mut app), 0);
    assert!(
        app.world()
            .entity(dropdown)
            .contains::<InteractionDisabled>()
    );
    assert_eq!(label(&mut app), "日本語", "still shows its choice");

    activate(&mut app, dropdown);
    assert!(!state(&app, dropdown).open);
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(dropdown, bevy::input_focus::FocusCause::Navigated);
    key(&mut app, window, KeyCode::ArrowDown, Key::ArrowDown);
    assert!(!state(&app, dropdown).open);
    // Its choice set from code meanwhile, it stays locked.
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .selected = 1;
    app.update();
    assert!(
        app.world()
            .entity(dropdown)
            .contains::<InteractionDisabled>()
    );

    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .disabled = false;
    app.update();
    assert!(
        !app.world()
            .entity(dropdown)
            .contains::<InteractionDisabled>()
    );
}

/// New options show at once: on the button, and in a popup open meanwhile,
/// built again.
#[test]
fn options_can_be_replaced() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    let italian = || {
        DropdownOptions(vec![
            "COME IL DISPOSITIVO".into(),
            "INGLESE".into(),
            "日本語".into(),
            "ITALIANO".into(),
        ])
    };
    app.world_mut().entity_mut(dropdown).insert(italian());
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .selected = 3;
    app.update();
    assert_eq!(label(&mut app), "ITALIANO");

    activate(&mut app, dropdown);
    app.world_mut()
        .entity_mut(dropdown)
        .insert(DropdownOptions(vec!["A".into(), "B".into()]));
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .selected = 0;
    app.update();
    assert_eq!(popups(&mut app), 1, "one popup, built again");
    let labels: Vec<_> = shown(&mut app).into_iter().map(|row| row.2).collect();
    assert_eq!(labels, ["A", "B"]);
    assert_eq!(label(&mut app), "A");
}

/// A dropdown that goes takes its open popup with it.
#[test]
fn an_open_popup_goes_with_its_dropdown() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    activate(&mut app, dropdown);
    assert_eq!(popups(&mut app), 1);
    app.world_mut().entity_mut(dropdown).despawn();
    app.update();
    assert_eq!(popups(&mut app), 0);
    let world = app.world_mut();
    assert_eq!(
        world
            .query_filtered::<(), With<DropdownOption>>()
            .iter(world)
            .count(),
        0
    );
}

/// A popup of the dropdown that is not its list, a game's tooltip, say,
/// is left alone: kept while the dropdown is closed, beside the list once
/// it opens and as it closes, and when the dropdown loses its `Dropdown`.
///
/// Wrong answer: every popup of the dropdown taken for its list, so the
/// tooltip goes while the dropdown is closed, or the list never opens
/// beside it. Ruled out against the list, which opens and goes.
#[test]
fn a_dropdown_leaves_other_popups_alone() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    let tip = app
        .world_mut()
        .spawn((Node::default(), PopupOf(dropdown)))
        .id();
    app.update();
    app.update();
    assert!(app.world().get_entity(tip).is_ok(), "kept while closed");
    activate(&mut app, dropdown);
    app.update();
    assert_eq!(popups(&mut app), 1, "the list opens beside it");
    assert_eq!(shown(&mut app).len(), 3);
    activate(&mut app, dropdown);
    assert_eq!(popups(&mut app), 0);
    assert!(app.world().get_entity(tip).is_ok(), "kept as the list goes");
    activate(&mut app, dropdown);
    assert_eq!(popups(&mut app), 1);
    app.world_mut().entity_mut(dropdown).remove::<Dropdown>();
    app.update();
    assert_eq!(popups(&mut app), 0);
    assert!(
        app.world().get_entity(tip).is_ok(),
        "kept as the dropdown goes"
    );
}

/// Focus in a popup of something in the list (a game's tooltip on an
/// option, say) is in the dropdown's popup: as the dropdown closes, it
/// goes back to the dropdown, as from an option.
///
/// Wrong answer: only what is in the list's own hierarchy counts as in
/// it, so focus is left on the tooltip, which goes with the list.
#[test]
fn focus_in_a_popup_of_the_list_goes_back_as_it_closes() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    activate(&mut app, dropdown);
    let row = shown(&mut app)[0].1;
    let tip = app.world_mut().spawn((Node::default(), PopupOf(row))).id();
    let link = app.world_mut().spawn((Node::default(), ChildOf(tip))).id();
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(link, FocusCause::Navigated);
    app.update();
    assert_eq!(focused(&app), Some(link));
    activate(&mut app, dropdown);
    assert!(!state(&app, dropdown).open);
    assert!(
        app.world().get_entity(tip).is_err(),
        "it goes with the list"
    );
    assert_eq!(focused(&app), Some(dropdown));
}

/// The dropdown's text is in the game's fonts, so the fallbacks a game
/// registers for them apply to it.
#[test]
fn a_dropdown_writes_in_the_games_fonts() {
    let mut app = app();
    app.insert_resource(theme::Fonts {
        body: "ui/fonts/Body.ttf".into(),
        display: "ui/fonts/Display.ttf".into(),
    });
    let (dropdown, _) = languages(&mut app);
    activate(&mut app, dropdown);
    let world = app.world_mut();
    let mut texts = world.query::<(&Text, &TextFont)>();
    let fonts: Vec<_> = texts
        .iter(world)
        .map(|(text, font)| match &font.font {
            bevy::text::FontSource::Handle(handle) => {
                (text.0.clone(), handle.path().unwrap().to_string())
            }
            other => panic!("{other:?} is not a handle"),
        })
        .collect();
    // The button's label and the three options.
    assert_eq!(fonts.len(), 4);
    assert!(
        fonts.iter().all(|(_, path)| path == "ui/fonts/Display.ttf"),
        "{fonts:?}"
    );
}

/// Lays `entity` out by hand (no layout runs here): `size` dp centred at
/// `center`, with `edges` dp of border and padding inside.
fn lay_out(app: &mut App, entity: Entity, center: Vec2, size: Vec2, edges: (f32, f32)) {
    let world = app.world_mut();
    let mut node = world.get_mut::<ComputedNode>(entity).unwrap();
    node.size = size;
    node.inverse_scale_factor = 1.0;
    node.border.min_inset = Vec2::splat(edges.0);
    node.border.max_inset = Vec2::splat(edges.0);
    node.padding.min_inset = Vec2::splat(edges.1);
    node.padding.max_inset = Vec2::splat(edges.1);
    *world.get_mut::<UiGlobalTransform>(entity).unwrap() =
        UiGlobalTransform::from_translation(center);
}

/// An open popup is placed under its dropdown, as wide as it, and shows
/// only once laid out there; the chosen option, out of view in a short
/// popup, is scrolled into it first. (Under real layout, see
/// tests/dropdown_layout.rs.)
#[test]
fn a_popup_is_placed_by_its_dropdown_and_shows_its_choice() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    activate(&mut app, dropdown);
    let world = app.world_mut();
    let frame = world
        .query_filtered::<Entity, With<DropdownPopup>>()
        .single(world)
        .unwrap();
    let area = world.get::<ChildOf>(frame).unwrap().parent();
    let list = world.get::<Children>(frame).unwrap()[0];
    assert_eq!(world.get::<Visibility>(frame), Some(&Visibility::Hidden));
    // Not laid out yet: left where it is, and hidden.
    app.update();
    assert_eq!(
        app.world().get::<Visibility>(frame),
        Some(&Visibility::Hidden)
    );

    lay_out(
        &mut app,
        area,
        Vec2::new(200.0, 400.0),
        Vec2::new(400.0, 800.0),
        (0.0, 0.0),
    );
    lay_out(
        &mut app,
        dropdown,
        Vec2::new(120.0, 124.0),
        Vec2::new(200.0, 48.0),
        (1.0, 8.0),
    );
    lay_out(
        &mut app,
        list,
        Vec2::new(120.0, 300.0),
        Vec2::new(190.0, 152.0),
        (0.0, 0.0),
    );
    lay_out(
        &mut app,
        frame,
        Vec2::new(120.0, 182.0),
        Vec2::new(200.0, 60.0),
        (1.0, 4.0),
    );
    let rows: Vec<_> = shown(&mut app).iter().map(|row| row.1).collect();
    for (i, &row) in rows.iter().enumerate() {
        let y = 152.0 + 5.0 + 24.0 + i as f32 * 52.0;
        lay_out(
            &mut app,
            row,
            Vec2::new(120.0, y),
            Vec2::new(190.0, 48.0),
            (1.0, 8.0),
        );
    }
    app.update();
    let node = app.world().get::<Node>(frame).unwrap();
    assert_eq!(
        (node.left, node.top, node.width),
        (px(20), px(124.0 + 24.0 + 4.0), px(200))
    );
    assert_eq!(node.max_height, px(800.0 - 8.0 - 152.0));
    assert_eq!(
        app.world().get::<Visibility>(frame),
        Some(&Visibility::Hidden),
        "placed, not yet laid out there"
    );
    assert_eq!(app.world().get::<ScrollPosition>(frame).unwrap().y, 0.0);

    // Laid out there (by hand, as before: 60 dp tall), it scrolls, and
    // stays hidden until the scroll is laid out too. The third option's
    // bottom, 157 + 2 × 52 + 48 = 309, is under the view's, 212 - 5 = 207.
    app.update();
    assert_eq!(app.world().get::<ScrollPosition>(frame).unwrap().y, 102.0);
    assert_eq!(
        app.world().get::<Visibility>(frame),
        Some(&Visibility::Hidden)
    );

    app.update();
    assert_eq!(
        app.world().get::<Visibility>(frame),
        Some(&Visibility::Inherited)
    );
}

/// A game that refuses a pick in its `ChoiceChanged` observer, setting
/// `selected` back as it would on a `NeonChoice`, keeps its refusal; one
/// that opens the dropdown again there has it open.
#[test]
fn a_refused_pick_stays_refused_and_a_reopen_stays_open() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    app.world_mut().entity_mut(dropdown).observe(
        |changed: On<ChoiceChanged>, mut dropdowns: Query<&mut NeonDropdown>| {
            dropdowns.get_mut(changed.entity).unwrap().selected = 2;
        },
    );
    activate(&mut app, dropdown);
    let first = shown(&mut app)[0].1;
    activate(&mut app, first);
    app.update();
    assert_eq!(app.world().resource::<Chosen>().0, [0], "told");
    assert_eq!(state(&app, dropdown).selected, 2, "refused");
    assert_eq!(app.world().get::<Dropdown>(dropdown).unwrap().selected, 2);
    assert_eq!(label(&mut app), "日本語");

    let mut app = self::app();
    let (dropdown, _) = languages(&mut app);
    app.world_mut().entity_mut(dropdown).observe(
        |changed: On<ChoiceChanged>, mut dropdowns: Query<&mut NeonDropdown>| {
            dropdowns.get_mut(changed.entity).unwrap().open = true;
        },
    );
    activate(&mut app, dropdown);
    let first = shown(&mut app)[0].1;
    activate(&mut app, first);
    app.update();
    assert_eq!(state(&app, dropdown).selected, 0);
    assert!(state(&app, dropdown).open, "opened again");
    assert!(app.world().get::<Dropdown>(dropdown).unwrap().open);
    assert_eq!(popups(&mut app), 1);
}

/// An `InteractionDisabled` the game adds itself stays: at spawn, and on a
/// live dropdown whose choice is then set from code. Only the one
/// `disabled` added goes when it is cleared.
#[test]
fn a_dropdown_keeps_a_lock_it_did_not_add() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonDropdown { @options: vec!["A".into(), "B".into()] }
        InteractionDisabled
    });
    app.update();
    app.update();
    let world = app.world_mut();
    let dropdown = world
        .query_filtered::<Entity, With<NeonDropdown>>()
        .single(world)
        .unwrap();
    assert!(
        app.world()
            .entity(dropdown)
            .contains::<InteractionDisabled>()
    );
    activate(&mut app, dropdown);
    assert!(!state(&app, dropdown).open, "locked");

    let mut app = self::app();
    let (dropdown, _) = languages(&mut app);
    app.world_mut()
        .entity_mut(dropdown)
        .insert(InteractionDisabled);
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .selected = 1;
    app.update();
    app.update();
    assert!(
        app.world()
            .entity(dropdown)
            .contains::<InteractionDisabled>()
    );
    // Locked and unlocked by `disabled` meanwhile, it is still the game's.
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .disabled = true;
    app.update();
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .disabled = false;
    app.update();
    assert!(
        app.world()
            .entity(dropdown)
            .contains::<InteractionDisabled>()
    );
}

/// A game's own lock on a dropdown is the dropdown's whatever `disabled`
/// does meanwhile: one put on while `disabled` locks it stays once it is
/// cleared, and one taken off while `disabled` is set leaves it locked.
///
/// Wrong answers: `disabled` owning a lock it found none of when set,
/// and taking it off when cleared (ruled out by the game's lock put on
/// while set, there after), and a lock that follows `disabled` only as it
/// changes (ruled out by the game's unlock while set: still locked).
#[test]
fn a_dropdowns_lock_and_the_games_compose() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    let locked = |app: &App| {
        app.world()
            .entity(dropdown)
            .contains::<InteractionDisabled>()
    };
    let disable = |app: &mut App, disabled| {
        app.world_mut()
            .get_mut::<NeonDropdown>(dropdown)
            .unwrap()
            .disabled = disabled;
        app.update();
    };
    disable(&mut app, true);
    app.world_mut()
        .entity_mut(dropdown)
        .remove::<InteractionDisabled>();
    app.update();
    assert!(locked(&app), "`disabled` still set");
    activate(&mut app, dropdown);
    assert!(!state(&app, dropdown).open, "and it doesn't open");

    app.world_mut()
        .entity_mut(dropdown)
        .insert(InteractionDisabled);
    disable(&mut app, false);
    assert!(locked(&app), "the game's lock, put on while set");
    app.world_mut()
        .entity_mut(dropdown)
        .remove::<InteractionDisabled>();
    app.update();
    assert!(!locked(&app));
}

/// A dropdown locked by its `disabled` looks locked in the frame it is
/// set, and unlocked in the frame it is cleared: the lock the headless
/// part holds is on before the visual states follow it.
///
/// Wrong answer: the headless part's lock taken up after the states are
/// worked out (or before neon's sync tells it), which shows a frame late.
/// Ruled out by: each assert follows a single update.
#[test]
fn a_dropdowns_lock_shows_in_its_frame() {
    use headless_ui::interaction::VisualState;
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    let looks = |app: &App| *app.world().get::<VisualState>(dropdown).unwrap();
    assert_ne!(looks(&app), VisualState::Disabled);
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .disabled = true;
    app.update();
    assert_eq!(looks(&app), VisualState::Disabled, "locked in its frame");
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .disabled = false;
    app.update();
    assert_ne!(looks(&app), VisualState::Disabled, "unlocked in its frame");
}

/// Options replaced by fewer, leaving the choice past their end, move it to
/// the last one, shown on the button, and the game is told, as of a pick.
#[test]
fn fewer_options_move_the_choice_to_the_last() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    app.world_mut()
        .entity_mut(dropdown)
        .insert(DropdownOptions(vec!["A".into(), "B".into()]));
    app.update();
    app.update();
    assert_eq!(state(&app, dropdown).selected, 1);
    assert_eq!(app.world().get::<Dropdown>(dropdown).unwrap().selected, 1);
    assert_eq!(label(&mut app), "B");
    assert_eq!(app.world().resource::<Chosen>().0, [1]);

    // Opened, the last option is lit and focused.
    activate(&mut app, dropdown);
    let rows = shown(&mut app);
    assert_eq!(rows[1].3, skin::TOGGLE_ON);
    assert_eq!(focused(&app), Some(rows[1].1));
}

/// A second pick in the popup a first pick closed, before it goes, is
/// ignored.
#[test]
fn a_closed_popup_takes_no_second_pick() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    activate(&mut app, dropdown);
    let rows = shown(&mut app);
    app.world_mut().trigger(Activate { entity: rows[0].1 });
    app.world_mut().trigger(Activate { entity: rows[1].1 });
    app.update();
    assert_eq!(app.world().resource::<Chosen>().0, [0]);
    assert_eq!(state(&app, dropdown).selected, 0);
}

/// An open popup follows new options and a choice set from code in
/// place: the same frame, still shown and scrolled where it was, its rows
/// relabelled and lit anew.
#[test]
fn an_open_popup_follows_changes_in_place() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    activate(&mut app, dropdown);
    let world = app.world_mut();
    let frame = world
        .query_filtered::<Entity, With<DropdownPopup>>()
        .single(world)
        .unwrap();
    *world.get_mut::<Visibility>(frame).unwrap() = Visibility::Inherited;
    world.get_mut::<ScrollPosition>(frame).unwrap().y = 30.0;

    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .selected = 0;
    app.update();
    let world = app.world_mut();
    assert_eq!(
        world
            .query_filtered::<Entity, With<DropdownPopup>>()
            .single(world)
            .unwrap(),
        frame,
        "the same frame"
    );
    let lit: Vec<_> = shown(&mut app)
        .iter()
        .filter(|row| row.3 == skin::TOGGLE_ON)
        .map(|row| row.0)
        .collect();
    assert_eq!(lit, [0]);
    assert_eq!(marked(&mut app), [0]);

    app.world_mut()
        .entity_mut(dropdown)
        .insert(DropdownOptions(vec![
            "COME IL DISPOSITIVO".into(),
            "INGLESE".into(),
            "日本語".into(),
            "ITALIANO".into(),
        ]));
    app.update();
    app.update();
    let world = app.world_mut();
    assert_eq!(
        world
            .query_filtered::<Entity, With<DropdownPopup>>()
            .single(world)
            .unwrap(),
        frame,
        "the same frame"
    );
    assert_eq!(
        app.world().get::<Visibility>(frame),
        Some(&Visibility::Inherited)
    );
    assert_eq!(app.world().get::<ScrollPosition>(frame).unwrap().y, 30.0);
    let rows = shown(&mut app);
    let labels: Vec<_> = rows.iter().map(|row| row.2.as_str()).collect();
    assert_eq!(
        labels,
        ["COME IL DISPOSITIVO", "INGLESE", "日本語", "ITALIANO"]
    );
    let lit: Vec<_> = rows
        .iter()
        .filter(|row| row.3 == skin::TOGGLE_ON)
        .map(|row| row.0)
        .collect();
    assert_eq!(lit, [0]);
    assert_eq!(marked(&mut app), [0]);
}

/// A dropdown hidden while open, by an ancestor's `Display::None` or
/// `Visibility::Hidden`, closes its popup: it neither lingers over what
/// shows instead nor swallows the next press.
#[test]
fn a_hidden_dropdown_closes_its_popup() {
    let hides: [fn(&mut EntityWorldMut); 2] = [
        |node: &mut EntityWorldMut| node.get_mut::<Node>().unwrap().display = Display::None,
        |node: &mut EntityWorldMut| {
            node.insert(Visibility::Hidden);
        },
    ];
    for hide in hides {
        let mut app = app();
        app.world_mut().commands().spawn_scene(bsn! {
            Node
            Children [
                @NeonDropdown { @options: vec!["A".into(), "B".into()] }
            ]
        });
        app.update();
        app.update();
        let world = app.world_mut();
        let dropdown = world
            .query_filtered::<Entity, With<NeonDropdown>>()
            .single(world)
            .unwrap();
        let panel = world.get::<ChildOf>(dropdown).unwrap().parent();
        activate(&mut app, dropdown);
        assert_eq!(popups(&mut app), 1);
        // Shown itself, it stays open.
        app.world_mut().entity_mut(panel).insert(Visibility::Hidden);
        app.world_mut()
            .entity_mut(dropdown)
            .insert(Visibility::Visible);
        app.update();
        app.update();
        assert!(state(&app, dropdown).open);
        assert!(app.world().get::<Dropdown>(dropdown).unwrap().open);
        app.world_mut()
            .entity_mut(panel)
            .insert(Visibility::Inherited);
        app.world_mut()
            .entity_mut(dropdown)
            .insert(Visibility::Inherited);

        hide(&mut app.world_mut().entity_mut(panel));
        app.update();
        app.update();
        assert!(!state(&app, dropdown).open);
        assert_eq!(popups(&mut app), 0);
    }
}

/// A popup whose dropdown is laid out to nothing hides, and so takes no
/// presses, until the dropdown has a size again.
#[test]
fn a_popup_hides_while_its_dropdown_has_no_size() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    activate(&mut app, dropdown);
    let world = app.world_mut();
    let frame = world
        .query_filtered::<Entity, With<DropdownPopup>>()
        .single(world)
        .unwrap();
    let area = world.get::<ChildOf>(frame).unwrap().parent();
    let layer = world.get::<ChildOf>(area).unwrap().parent();
    let list = world.get::<Children>(frame).unwrap()[0];
    lay_out(
        &mut app,
        area,
        Vec2::new(200.0, 400.0),
        Vec2::new(400.0, 800.0),
        (0.0, 0.0),
    );
    lay_out(
        &mut app,
        dropdown,
        Vec2::new(120.0, 124.0),
        Vec2::new(200.0, 48.0),
        (1.0, 8.0),
    );
    lay_out(
        &mut app,
        list,
        Vec2::new(120.0, 300.0),
        Vec2::new(190.0, 152.0),
        (0.0, 0.0),
    );
    lay_out(
        &mut app,
        frame,
        Vec2::new(120.0, 238.0),
        Vec2::new(200.0, 162.0),
        (1.0, 4.0),
    );
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        app.world().get::<Visibility>(layer),
        Some(&Visibility::Inherited)
    );
    let placed = app.world().get::<Node>(frame).unwrap().top;
    lay_out(&mut app, dropdown, Vec2::ZERO, Vec2::ZERO, (0.0, 0.0));
    app.update();
    assert_eq!(
        app.world().get::<Visibility>(layer),
        Some(&Visibility::Hidden)
    );
    assert_eq!(
        app.world().get::<Node>(frame).unwrap().top,
        placed,
        "left where it was"
    );
    lay_out(
        &mut app,
        dropdown,
        Vec2::new(120.0, 124.0),
        Vec2::new(200.0, 48.0),
        (1.0, 8.0),
    );
    app.update();
    assert_eq!(
        app.world().get::<Visibility>(layer),
        Some(&Visibility::Inherited)
    );
}

/// Tab in an open popup closes it and moves on from the dropdown to the
/// next control, as tab navigation would from the dropdown itself.
#[test]
fn tab_in_the_popup_moves_on_to_the_next_control() {
    use bevy::input_focus::tab_navigation::{TabGroup, TabNavigationPlugin};
    use bevy::window::PrimaryWindow;

    let mut app = app();
    app.add_plugins(TabNavigationPlugin);
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    app.world_mut().commands().spawn_scene(bsn! {
        Node
        TabGroup
        Children [
            @NeonDropdown { @options: vec!["A".into(), "B".into()] }
            Name::new("first")
            --
            @NeonDropdown { @options: vec!["C".into(), "D".into()] }
            Name::new("second")
        ]
    });
    app.update();
    app.update();
    let world = app.world_mut();
    let named = |world: &mut World, name: &str| {
        world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, n)| n.as_str() == name)
            .unwrap()
            .0
    };
    let first = named(world, "first");
    let second = named(world, "second");
    // Tab navigation skips what isn't shown; no visibility runs here.
    for control in [first, second] {
        world
            .entity_mut(control)
            .insert(InheritedVisibility::VISIBLE);
    }
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(first, bevy::input_focus::FocusCause::Navigated);
    key(&mut app, window, KeyCode::ArrowDown, Key::ArrowDown);
    assert!(state(&app, first).open);
    key(&mut app, window, KeyCode::Tab, Key::Tab);
    assert!(!state(&app, first).open);
    assert_eq!(popups(&mut app), 0);
    assert_eq!(focused(&app), Some(second));
}

/// A neon dropdown is a combo box to assistive technology, its options
/// list box options, the chosen one selected (see tests/headless.rs).
#[test]
fn a_dropdown_is_a_combo_box_to_assistive_technology() {
    use accesskit::Role;
    use bevy::a11y::AccessibilityNode;

    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    let role =
        |app: &App, entity: Entity| app.world().get::<AccessibilityNode>(entity).unwrap().role();
    assert_eq!(role(&app, dropdown), Role::ComboBox);
    activate(&mut app, dropdown);
    let rows = shown(&mut app);
    for row in &rows {
        assert_eq!(role(&app, row.1), Role::ListBoxOption);
        let selected = app
            .world()
            .get::<AccessibilityNode>(row.1)
            .unwrap()
            .is_selected();
        assert_eq!(selected, Some(row.0 == 2));
    }
}

/// A lock set on either side of a neon dropdown, its own `disabled` or
/// the headless `Dropdown`'s, is the dropdown's, and the other side
/// follows, as for its choice and its openness.
///
/// Wrong answer: the neon side always leading. Ruled out by the headless
/// side's lock, kept, and shown on the neon side.
#[test]
fn a_dropdowns_lock_follows_whichever_side_set_it() {
    let mut app = app();
    let (dropdown, _) = languages(&mut app);
    app.world_mut()
        .get_mut::<Dropdown>(dropdown)
        .unwrap()
        .disabled = true;
    app.update();
    app.update();
    assert!(state(&app, dropdown).disabled, "the neon side follows");
    assert!(
        app.world()
            .entity(dropdown)
            .contains::<InteractionDisabled>(),
        "locked"
    );
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .disabled = false;
    app.update();
    assert!(!app.world().get::<Dropdown>(dropdown).unwrap().disabled);
    assert!(
        !app.world()
            .entity(dropdown)
            .contains::<InteractionDisabled>()
    );
}
