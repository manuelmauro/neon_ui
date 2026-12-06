//! The kit's widgets, spawned from their scenes in a headless app.

use bevy::{
    input::{
        ButtonState, InputPlugin,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusedInput, InputFocusPlugin, tab_navigation::TabGroup},
    picking::cursor::EntityCursor,
    prelude::*,
    scene::ScenePlugin,
    ui::{InteractionDisabled, UiScale},
    ui_widgets::{
        Activate, ModalDialog, ModalDialogBarrier, ModalDialogPlugin, RequestClose, ValueChange,
    },
    window::SystemCursorIcon,
};
use neon_ui::{
    NeonUiPlugin,
    containers::NeonModal,
    controls::{
        NeonButton, NeonPager, NeonStepper, NeonTextButton, PageChanged, PagerLabel, PagerStep,
        StepperKey, StepperValue,
    },
    display::{
        BarFill, Column, Dot, MeterReadout, NeonBar, NeonDots, NeonMeter, NeonStat, NeonTable,
        StatValue, TableRow,
    },
    theme::{self, OwnTextColor},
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
        NeonUiPlugin {
            reference_size: Vec2::new(720.0, 1280.0),
        },
    ))
    .init_resource::<UiScale>()
    // Labels hold handles to the embedded fonts, which this app never loads.
    .init_asset::<Font>();
    app
}

fn find<C: Component>(app: &mut App) -> Entity {
    app.world_mut()
        .query_filtered::<Entity, With<C>>()
        .single(app.world())
        .unwrap()
}

#[derive(Component, Clone, Default)]
struct Inside;

#[derive(Resource, Default)]
struct Closed(bool);

#[test]
fn esc_inside_a_modal_requests_close() {
    let mut app = app();
    app.init_resource::<Closed>();
    let contents = bsn_list! { Node Inside };
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonModal { @contents: contents, @width: px(300) }
        on(|_: On<RequestClose>, mut closed: ResMut<Closed>| closed.0 = true)
    });
    app.update();

    let modal = find::<NeonModal>(&mut app);
    assert!(app.world().entity(modal).contains::<ModalDialogBarrier>());
    let panel = find::<ModalDialog>(&mut app);
    assert_eq!(app.world().get::<ChildOf>(panel).unwrap().parent(), modal);
    assert!(app.world().get::<TabGroup>(panel).unwrap().modal);

    let inside = find::<Inside>(&mut app);
    assert_eq!(app.world().get::<ChildOf>(inside).unwrap().parent(), panel);
    let window = app.world_mut().spawn_empty().id();
    let esc = KeyboardInput {
        key_code: KeyCode::Escape,
        logical_key: Key::Escape,
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window,
    };
    app.world_mut()
        .trigger(FocusedInput::new(inside, esc, window));
    app.world_mut().flush();
    assert!(app.world().resource::<Closed>().0);
}

#[test]
fn a_disabled_button_fades_and_refuses_the_pointer() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonTextButton { @label: "GO", @skin: theme::ROW_ACCENT }
        InteractionDisabled
    });
    app.update();
    app.update();

    let button = find::<NeonTextButton>(&mut app);
    let world = app.world();
    assert_eq!(
        world.get::<BackgroundColor>(button).unwrap().0,
        theme::DISABLED.fill
    );
    assert_eq!(
        world.get::<EntityCursor>(button).unwrap(),
        &EntityCursor::System(SystemCursorIcon::NotAllowed)
    );
    let label = find::<Text>(&mut app);
    assert_eq!(
        app.world().get::<TextColor>(label).unwrap().0,
        theme::DISABLED.text
    );

    app.world_mut()
        .entity_mut(button)
        .remove::<InteractionDisabled>();
    app.update();
    assert_eq!(
        app.world().get::<EntityCursor>(button).unwrap(),
        &EntityCursor::System(SystemCursorIcon::Pointer)
    );
}

/// `bevy_feathers` adds both plugins too; a game using both kits disables
/// them in the kit's group, as the docs of `NeonUiPlugins` show.
#[test]
fn the_plugin_group_makes_room_for_another_kit() {
    use bevy::{
        input_focus::tab_navigation::TabNavigationPlugin, picking::cursor::CursorIconPlugin,
    };

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        InputPlugin,
        InputFocusPlugin,
    ))
    .init_resource::<UiScale>()
    .add_plugins(
        neon_ui::NeonUiPlugins {
            reference_size: Vec2::new(720.0, 1280.0),
        }
        .build()
        .disable::<TabNavigationPlugin>()
        .disable::<CursorIconPlugin>(),
    )
    .add_plugins((TabNavigationPlugin, CursorIconPlugin));
    app.update();
}

#[derive(Component, Clone, Default)]
struct Nested;

#[derive(Component, Clone, Default)]
struct Kept;

#[test]
fn text_deep_in_a_button_follows_its_skin_unless_it_keeps_its_own() {
    let mut app = app();
    let kept = Color::srgb(1.0, 0.0, 0.0);
    let caption = bsn_list! {
        Node
        Children [ Text("deep") TextColor(Color::WHITE) Nested ]
        --
        Node
        OwnTextColor
        Children [ Text("kept") TextColor(kept) Kept ]
    };
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonButton { @skin: theme::KEY, @caption: caption }
    });
    app.update();
    app.update();

    let nested = find::<Nested>(&mut app);
    let own = find::<Kept>(&mut app);
    let world = app.world();
    assert_eq!(
        world.get::<TextColor>(nested).unwrap().0,
        theme::KEY.idle.text
    );
    assert_eq!(world.get::<TextColor>(own).unwrap().0, kept);
}

#[test]
fn a_meter_fills_to_its_value_and_follows_it() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonMeter { @label: "POSITION", value: { Some(0.8) } }
    });
    app.update();

    let fill = find::<BarFill>(&mut app);
    let readout = find::<MeterReadout>(&mut app);
    let world = app.world();
    assert_eq!(world.get::<Node>(fill).unwrap().width, percent(80));
    assert_eq!(world.get::<Text>(readout).unwrap().0, "80%");
    assert_eq!(world.get::<TextColor>(readout).unwrap().0, theme::TEXT);

    let meter = find::<NeonMeter>(&mut app);
    app.world_mut().get_mut::<NeonMeter>(meter).unwrap().value = None;
    app.update();
    let world = app.world();
    assert_eq!(world.get::<Node>(fill).unwrap().width, percent(0));
    assert_eq!(world.get::<Text>(readout).unwrap().0, "—");
    assert_eq!(
        world.get::<TextColor>(readout).unwrap().0,
        theme::TEXT_FAINT
    );
}

/// The pages a pager turned to, in order.
#[derive(Resource, Default)]
struct Turned(Vec<usize>);

fn record_turn(changed: On<PageChanged>, mut turned: ResMut<Turned>) {
    turned.0.push(changed.page);
}

fn press(app: &mut App, step: PagerStep) {
    let button = app
        .world_mut()
        .query::<(Entity, &PagerStep)>()
        .iter(app.world())
        .find(|(_, s)| **s == step)
        .unwrap()
        .0;
    app.world_mut().trigger(Activate { entity: button });
    app.update();
}

#[test]
fn a_pager_turns_within_its_pages() {
    let mut app = app();
    app.init_resource::<Turned>();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonPager { pages: 2 }
        on(record_turn)
    });
    app.update();
    let label = find::<PagerLabel>(&mut app);
    assert_eq!(app.world().get::<Text>(label).unwrap().0, "1 / 2");

    // At the first page, back goes nowhere.
    press(&mut app, PagerStep::Previous);
    press(&mut app, PagerStep::Next);
    // At the last page, on goes nowhere.
    press(&mut app, PagerStep::Next);

    assert_eq!(app.world().resource::<Turned>().0, vec![1]);
    assert_eq!(app.world().get::<Text>(label).unwrap().0, "2 / 2");
}

fn rows(app: &mut App) -> usize {
    app.world_mut()
        .query_filtered::<(), With<TableRow>>()
        .iter(app.world())
        .count()
}

fn texts(app: &mut App) -> Vec<String> {
    app.world_mut()
        .query::<&Text>()
        .iter(app.world())
        .map(|text| text.0.clone())
        .collect()
}

#[test]
fn a_table_shows_its_rows_or_the_empty_row() {
    let mut app = app();
    let table = NeonTable::new([Column::new("N", 50.0), Column::new("SCORE", 50.0)]).empty("none");
    let cells = || {
        vec![
            NeonTable::cell("3", theme::TEXT),
            NeonTable::cell("80%", theme::TEXT),
        ]
    };
    let children = table.rows(vec![cells(), cells()]);
    let shown = table.clone();
    app.world_mut().commands().spawn_scene(bsn! {
        shown
        Children [ {children} ]
    });
    app.update();
    // The header and two rows, stacked.
    assert_eq!(rows(&mut app), 3);
    let entity = find::<NeonTable>(&mut app);
    assert_eq!(
        app.world().get::<Node>(entity).unwrap().flex_direction,
        FlexDirection::Column
    );

    let mut commands = app.world_mut().commands();
    table.show(&mut commands, entity, Vec::new());
    // Swapped as soon as the command runs, without waiting a frame, so
    // the table is never drawn empty.
    app.world_mut().flush();
    // The header and the empty row, whose last cell says so.
    assert_eq!(rows(&mut app), 2);
    let texts = texts(&mut app);
    assert!(texts.contains(&"none".to_string()), "{texts:?}");
    assert!(!texts.contains(&"80%".to_string()), "{texts:?}");
    assert_eq!(app.world().get::<Children>(entity).unwrap().len(), 2);
}

#[test]
fn a_short_page_is_padded_to_min_rows() {
    let table = NeonTable::new([Column::new("N", 100.0)]).min_rows(5);
    let one = || vec![vec![NeonTable::cell("3", theme::TEXT)]];
    // The header, the row and four blank rows.
    assert_eq!(table.rows(one()).len(), 6);
    // Already a full page: nothing added.
    let full: Vec<_> = (0..5).flat_map(|_| one()).collect();
    assert_eq!(table.rows(full).len(), 6);
}

#[test]
fn a_bar_follows_its_value_and_colours() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonBar { value: 0.25 }
    });
    app.update();
    let fill = find::<BarFill>(&mut app);
    assert_eq!(app.world().get::<Node>(fill).unwrap().width, percent(25));

    let bar = find::<NeonBar>(&mut app);
    *app.world_mut().get_mut::<NeonBar>(bar).unwrap() = NeonBar {
        value: 0.9,
        color: theme::MAGENTA,
        glow: theme::GLOW_MAGENTA,
    };
    app.update();
    let world = app.world();
    assert_eq!(world.get::<Node>(fill).unwrap().width, percent(90));
    assert_eq!(
        world.get::<BackgroundColor>(fill).unwrap().0,
        theme::MAGENTA
    );
    assert_eq!(
        world.get::<BoxShadow>(fill).unwrap().0[0].color,
        theme::GLOW_MAGENTA
    );
}

#[test]
fn a_stat_writes_its_value_and_follows_it() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonStat { value: {"1/24".to_string()}, @caption: "ROUND", @caption_above: true }
    });
    app.update();
    let value = find::<StatValue>(&mut app);
    assert_eq!(app.world().get::<Text>(value).unwrap().0, "1/24");
    let stat = find::<NeonStat>(&mut app);
    assert_eq!(
        app.world().get::<Node>(stat).unwrap().flex_direction,
        FlexDirection::ColumnReverse,
        "the caption goes on top"
    );

    app.world_mut().get_mut::<NeonStat>(stat).unwrap().value = "2/24".into();
    app.update();
    assert_eq!(app.world().get::<Text>(value).unwrap().0, "2/24");
}

#[test]
fn dots_light_the_current_step() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonDots { @count: 3, current: 1 }
    });
    app.update();
    let lit = |app: &mut App| -> Vec<usize> {
        app.world_mut()
            .query::<(&Dot, &BackgroundColor)>()
            .iter(app.world())
            .filter(|(_, color)| color.0 == theme::MINT)
            .map(|(dot, _)| dot.index)
            .collect()
    };
    assert_eq!(lit(&mut app), vec![1]);

    let dots = find::<NeonDots>(&mut app);
    app.world_mut().get_mut::<NeonDots>(dots).unwrap().current = 2;
    app.update();
    assert_eq!(lit(&mut app), vec![2]);
}

/// Applies a stepper's change, as a game's observer would.
fn accept_step(change: On<ValueChange<i64>>, mut steppers: Query<&mut NeonStepper>) {
    steppers.get_mut(change.source).unwrap().value = change.value;
}

fn step(app: &mut App, key: StepperKey) {
    let button = app
        .world_mut()
        .query::<(Entity, &StepperKey)>()
        .iter(app.world())
        .find(|(_, k)| **k == key)
        .unwrap()
        .0;
    app.world_mut().trigger(Activate { entity: button });
    app.update();
}

fn disabled_keys(app: &mut App) -> Vec<StepperKey> {
    app.world_mut()
        .query_filtered::<&StepperKey, With<InteractionDisabled>>()
        .iter(app.world())
        .copied()
        .collect()
}

#[test]
fn a_stepper_steps_within_its_range() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonStepper { @suffix: "-BACK", value: 1, min: 1, max: 2 }
        on(accept_step)
    });
    app.update();
    let text = find::<StepperValue>(&mut app);
    assert_eq!(app.world().get::<Text>(text).unwrap().0, "1-BACK");
    assert_eq!(disabled_keys(&mut app), vec![StepperKey::Down]);

    // Already at the bottom: nothing changes.
    step(&mut app, StepperKey::Down);
    assert_eq!(app.world().get::<Text>(text).unwrap().0, "1-BACK");

    step(&mut app, StepperKey::Up);
    assert_eq!(app.world().get::<Text>(text).unwrap().0, "2-BACK");
    assert_eq!(disabled_keys(&mut app), vec![StepperKey::Up]);

    // At the top: nothing changes.
    step(&mut app, StepperKey::Up);
    assert_eq!(app.world().get::<Text>(text).unwrap().0, "2-BACK");
}
