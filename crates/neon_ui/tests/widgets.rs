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
    ui_widgets::{Activate, ModalDialog, ModalDialogBarrier, ModalDialogPlugin, RequestClose},
    window::SystemCursorIcon,
};
use neon_ui::{
    NeonUiPlugin,
    containers::NeonModal,
    controls::{NeonButton, NeonPager, NeonStepper, NeonTextButton, PagerLabel, StepperValue},
    display::{
        BarFill, Column, Dot, MeterReadout, NeonBar, NeonDots, NeonMeter, NeonStat, NeonTable,
        StatValue, TableRow,
    },
    headless::{PageChanged, Pager, PagerStep, Stepper, StepperKey, stepper_self_update},
    skin::{self, OwnTextColor},
    theme::{self, Palette, Tint, neon},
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
        NeonUiPlugin,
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
        @NeonTextButton { @label: "GO", @skin: skin::ROW_ACCENT }
        InteractionDisabled
    });
    app.update();
    app.update();

    let button = find::<NeonTextButton>(&mut app);
    let world = app.world();
    assert_eq!(
        world.get::<BackgroundColor>(button).unwrap().0,
        skin::DISABLED.fill.resolve(&Palette::NEON)
    );
    assert_eq!(
        world.get::<EntityCursor>(button).unwrap(),
        &EntityCursor::System(SystemCursorIcon::NotAllowed)
    );
    let label = find::<Text>(&mut app);
    assert_eq!(
        app.world().get::<TextColor>(label).unwrap().0,
        skin::DISABLED.text.resolve(&Palette::NEON)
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

/// A palette like abyss's: red chrome, yellow under the pointer, cyan
/// forward.
const EMBER: Palette = Palette {
    chrome: Color::srgb(1.0, 0.38, 0.32),
    fill_idle: Color::srgb(0.11, 0.05, 0.06),
    pointer: Color::srgb(0.99, 0.89, 0.03),
    forward: Color::srgb(0.03, 0.89, 0.99),
    ..Palette::NEON
};

#[test]
fn the_games_palette_draws_the_widgets() {
    let mut app = app();
    app.insert_resource(EMBER);
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonTextButton { @label: "GO", @skin: skin::ROW }
    });
    app.update();

    let button = find::<NeonTextButton>(&mut app);
    let label = find::<Text>(&mut app);
    let world = app.world();
    assert_eq!(
        world.get::<BackgroundColor>(button).unwrap().0,
        EMBER.fill_idle
    );
    assert_eq!(world.get::<BorderColor>(button).unwrap().left, EMBER.chrome);
    assert_eq!(world.get::<TextColor>(label).unwrap().0, EMBER.chrome);
}

#[test]
fn a_skin_follows_a_new_palette() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonTextButton { @label: "GO", @skin: skin::ROW }
    });
    app.update();
    let button = find::<NeonTextButton>(&mut app);
    assert_eq!(
        app.world().get::<BorderColor>(button).unwrap().left,
        neon::VIOLET
    );

    app.insert_resource(EMBER)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(16),
        ));
    // Skins ease towards the new colours as time passes.
    for _ in 0..60 {
        app.update();
    }
    let left = app.world().get::<BorderColor>(button).unwrap().left;
    let distance = (left.to_linear().to_vec4() - EMBER.chrome.to_linear().to_vec4())
        .abs()
        .max_element();
    assert!(distance < 0.01, "{left:?} is not {:?}", EMBER.chrome);
}

#[test]
fn text_is_written_in_the_games_fonts() {
    let mut app = app();
    app.insert_resource(theme::Fonts {
        body: "ui/fonts/Body.ttf".into(),
        display: "ui/fonts/Display.ttf".into(),
    });
    app.world_mut().commands().spawn_scene(bsn! {
        Node Children [
            @theme::text("body", theme::FONT_SM, Tint::TEXT) Inside
            --
            @theme::display("display", theme::FONT_SM, Tint::TEXT)
        ]
    });
    app.update();

    let path_of = |app: &mut App, text: &str| {
        let world = app.world_mut();
        let mut texts = world.query::<(&Text, &TextFont)>();
        let (_, font) = texts.iter(world).find(|(t, _)| t.0 == text).unwrap();
        match &font.font {
            bevy::text::FontSource::Handle(handle) => handle.path().unwrap().to_string(),
            other => panic!("{other:?} is not a handle"),
        }
    };
    assert_eq!(path_of(&mut app, "body"), "ui/fonts/Body.ttf");
    assert_eq!(path_of(&mut app, "display"), "ui/fonts/Display.ttf");
}

/// A game that sets `UiScale` itself turns the kit's fallback scale off.
#[test]
fn the_scaling_can_be_turned_off() {
    use bevy::window::{PrimaryWindow, WindowResolution};
    use neon_ui::ResponsivePlugin;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        InputPlugin,
        InputFocusPlugin,
    ))
    .insert_resource(UiScale(1.25))
    .add_plugins(neon_ui::NeonUiPlugins.build().disable::<ResponsivePlugin>());
    app.world_mut().spawn((
        Window {
            resolution: WindowResolution::new(300, 640),
            ..default()
        },
        PrimaryWindow,
    ));
    app.update();
    assert_eq!(app.world().resource::<UiScale>().0, 1.25);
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
        neon_ui::NeonUiPlugins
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
        @NeonButton { @skin: skin::KEY, @caption: caption }
    });
    app.update();
    app.update();

    let nested = find::<Nested>(&mut app);
    let own = find::<Kept>(&mut app);
    let world = app.world();
    assert_eq!(
        world.get::<TextColor>(nested).unwrap().0,
        skin::KEY.idle.text.resolve(&Palette::NEON)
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
    assert_eq!(world.get::<TextColor>(readout).unwrap().0, neon::TEXT);

    let meter = find::<NeonMeter>(&mut app);
    app.world_mut().get_mut::<NeonMeter>(meter).unwrap().value = None;
    app.update();
    let world = app.world();
    assert_eq!(world.get::<Node>(fill).unwrap().width, percent(0));
    assert_eq!(world.get::<Text>(readout).unwrap().0, "—");
    assert_eq!(world.get::<TextColor>(readout).unwrap().0, neon::TEXT_FAINT);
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
        @NeonPager
        Pager { pages: 2 }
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

/// The steps that are disabled, as a stepper's keys at its ends.
fn disabled_steps(app: &mut App) -> Vec<PagerStep> {
    app.world_mut()
        .query_filtered::<&PagerStep, With<InteractionDisabled>>()
        .iter(app.world())
        .copied()
        .collect()
}

/// A pager's step with nowhere to turn is disabled: back on the first
/// page, on on the last, both with a single page.
#[test]
fn a_pagers_steps_are_off_at_its_ends() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonPager
        Pager { pages: 3 }
    });
    app.update();
    app.update();
    assert_eq!(disabled_steps(&mut app), vec![PagerStep::Previous]);
    let pager = find::<NeonPager>(&mut app);
    app.world_mut().get_mut::<Pager>(pager).unwrap().page = 1;
    app.update();
    app.update();
    assert_eq!(disabled_steps(&mut app), vec![]);
    app.world_mut().get_mut::<Pager>(pager).unwrap().page = 2;
    app.update();
    app.update();
    assert_eq!(disabled_steps(&mut app), vec![PagerStep::Next]);
    app.world_mut().get_mut::<Pager>(pager).unwrap().pages = 1;
    app.world_mut().get_mut::<Pager>(pager).unwrap().page = 0;
    app.update();
    app.update();
    let mut both = disabled_steps(&mut app);
    both.sort_by_key(|step| *step as u8);
    assert_eq!(both, vec![PagerStep::Previous, PagerStep::Next]);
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
            NeonTable::cell("3", Tint::TEXT),
            NeonTable::cell("80%", Tint::TEXT),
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
    let one = || vec![vec![NeonTable::cell("3", Tint::TEXT)]];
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
        color: Tint::FORWARD,
        glow: Tint::GLOW_FORWARD,
    };
    app.update();
    let world = app.world();
    assert_eq!(world.get::<Node>(fill).unwrap().width, percent(90));
    assert_eq!(world.get::<BackgroundColor>(fill).unwrap().0, neon::MAGENTA);
    assert_eq!(
        world.get::<BoxShadow>(fill).unwrap().0[0].color,
        neon::GLOW_MAGENTA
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
            .filter(|(_, color)| color.0 == neon::MINT)
            .map(|(dot, _)| dot.index)
            .collect()
    };
    assert_eq!(lit(&mut app), vec![1]);

    let dots = find::<NeonDots>(&mut app);
    app.world_mut().get_mut::<NeonDots>(dots).unwrap().current = 2;
    app.update();
    assert_eq!(lit(&mut app), vec![2]);
}

/// Following a position (a carousel's pan), the light spreads between
/// the two dots it is between, each as long and lit as near it is.
#[test]
fn dots_follow_a_position_between_them() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonDots { @count: 3, current: 0 }
    });
    app.update();
    let dots = find::<NeonDots>(&mut app);
    app.world_mut().get_mut::<NeonDots>(dots).unwrap().position = Some(1.25);
    app.update();
    let widths = |app: &mut App| -> Vec<(usize, Val, Color)> {
        let mut dots: Vec<_> = app
            .world_mut()
            .query::<(&Dot, &Node, &BackgroundColor)>()
            .iter(app.world())
            .map(|(dot, node, color)| (dot.index, node.width, color.0))
            .collect();
        dots.sort_by_key(|(index, ..)| *index);
        dots
    };
    let shown = widths(&mut app);
    assert_eq!(shown[0].1, px(6.0), "a dot or more away: unlit");
    assert_eq!(shown[0].2, neon::EDGE);
    assert_eq!(shown[1].1, px(12.0), "three quarters lit");
    assert_eq!(shown[2].1, px(8.0), "a quarter lit");
    assert!(shown[1].2 != neon::EDGE && shown[1].2 != neon::MINT);
    let row = app.world().get::<NeonDots>(dots).unwrap();
    assert_eq!((row.lit(1), row.lit(2)), (0.75, 0.25));

    app.world_mut().get_mut::<NeonDots>(dots).unwrap().position = Some(2.0);
    app.update();
    let shown = widths(&mut app);
    assert_eq!((shown[2].1, shown[2].2), (px(14.0), neon::MINT), "on it");
    assert_eq!(shown[1].1, px(6.0));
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
        @NeonStepper { @suffix: "-BACK" }
        Stepper { value: 1, min: 1, max: 2 }
        on(stepper_self_update)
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

/// Under the pointer a skin lights its icons in its text colour and its
/// marks in its stripe colour, and nudges the widget its look's way.
#[test]
fn a_skin_lights_its_icons_and_marks() {
    let mut app = app();
    let lifted = skin::Skin {
        hover: skin::Look {
            nudge: Vec2::new(0.0, -3.0),
            ..skin::ROW.hover
        },
        ..skin::ROW
    };
    app.world_mut().commands().spawn_scene(bsn! {
        Node @skin::skinned(lifted) bevy::picking::hover::Hovered Children [
            Node ImageNode skin::SkinIcon
            --
            Node BorderColor skin::SkinStripe
        ]
    });
    app.update();
    let world = app.world_mut();
    let widget = world
        .query_filtered::<Entity, With<skin::Skin>>()
        .single(world)
        .unwrap();
    world
        .entity_mut(widget)
        .insert(bevy::picking::hover::Hovered(true));
    // No time passes: the first look is put on at once.
    world.entity_mut(widget).insert(skin::SkinState::default());
    app.update();
    let world = app.world_mut();
    let icon = world
        .query_filtered::<&ImageNode, With<skin::SkinIcon>>()
        .single(world)
        .unwrap()
        .color;
    assert_eq!(icon, neon::MINT);
    let mark = world
        .query_filtered::<&BorderColor, With<skin::SkinStripe>>()
        .single(world)
        .unwrap()
        .top;
    assert_eq!(mark, neon::MINT);
    let nudge = world.get::<UiTransform>(widget).unwrap().translation;
    assert_eq!(nudge, Val2::px(0.0, -3.0));
}

fn timed_app() -> App {
    let mut app = app();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(16),
    ));
    app
}

/// A skinned button fading out stays faded while its skin eases to another
/// look: the skin doesn't paint it back to opaque.
#[test]
fn a_fade_beats_a_skin_easing() {
    use neon_ui::anim::{AfterFade, FadeOut};
    let mut app = timed_app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonTextButton { @label: "GO", @skin: skin::ROW_ACCENT }
    });
    app.update();
    app.update();
    let button = find::<NeonTextButton>(&mut app);
    let label = find::<Text>(&mut app);
    app.world_mut()
        .entity_mut(button)
        .insert(FadeOut::new(0.2, AfterFade::Stay));
    // Halfway, while the skin eases to its disabled look, the button keeps
    // getting fainter.
    for _ in 0..6 {
        app.update();
    }
    app.world_mut()
        .entity_mut(button)
        .insert(InteractionDisabled);
    let mut last = 1.0;
    for _ in 0..30 {
        app.update();
        let alpha = app
            .world()
            .get::<BackgroundColor>(button)
            .unwrap()
            .0
            .alpha();
        assert!(alpha <= last, "{alpha} after {last}");
        last = alpha;
    }
    let world = app.world();
    assert_eq!(world.get::<BackgroundColor>(button).unwrap().0.alpha(), 0.0);
    assert_eq!(world.get::<BorderColor>(button).unwrap().left.alpha(), 0.0);
    assert_eq!(world.get::<TextColor>(label).unwrap().0.alpha(), 0.0);
}

/// A slow fade fades the look the skin eases to, not the one it had when
/// the fade began.
#[test]
fn a_fade_follows_the_skins_new_look() {
    use neon_ui::anim::{AfterFade, FadeOut};
    let mut app = timed_app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonTextButton { @label: "GO", @skin: skin::ROW_ACCENT }
    });
    app.update();
    let button = find::<NeonTextButton>(&mut app);
    app.world_mut()
        .entity_mut(button)
        .insert((FadeOut::new(10.0, AfterFade::Stay), InteractionDisabled));
    for _ in 0..60 {
        app.update();
    }
    let fill = app.world().get::<BackgroundColor>(button).unwrap().0;
    let disabled = skin::DISABLED.fill.resolve(&Palette::NEON);
    assert!(fill.alpha() < 1.0 && fill.alpha() > 0.5, "fading: {fill:?}");
    let distance = (fill.with_alpha(1.0).to_linear().to_vec4() - disabled.to_linear().to_vec4())
        .abs()
        .max_element();
    assert!(distance < 0.01, "{fill:?} is not {disabled:?}, faded");
}

/// A node faded out and left in place takes no pointer, and lighting it
/// up (as hover would) doesn't bring it back.
#[test]
fn a_faded_node_ignores_the_pointer() {
    use bevy::picking::{Pickable, hover::Hovered};
    use neon_ui::anim::{AfterFade, FadeOut};
    let mut app = timed_app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonTextButton { @label: "GO", @skin: skin::ROW }
    });
    app.update();
    let button = find::<NeonTextButton>(&mut app);
    let label = find::<Text>(&mut app);
    app.world_mut()
        .entity_mut(button)
        .insert(FadeOut::new(0.1, AfterFade::Stay));
    for _ in 0..10 {
        app.update();
    }
    for part in [button, label] {
        assert_eq!(app.world().get::<Pickable>(part), Some(&Pickable::IGNORE));
    }
    app.world_mut().entity_mut(button).insert(Hovered(true));
    for _ in 0..30 {
        app.update();
    }
    let world = app.world();
    assert_eq!(world.get::<BackgroundColor>(button).unwrap().0.alpha(), 0.0);
    assert_eq!(
        world.get::<BoxShadow>(button).unwrap().0[0].color.alpha(),
        0.0
    );
    assert_eq!(world.get::<TextColor>(label).unwrap().0.alpha(), 0.0);
}

/// Icons, marks and text put inside a skinned widget once it has settled
/// take its colours at once, not at its next change of look.
#[test]
fn what_comes_into_a_settled_skin_is_painted() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        Node @skin::skinned(skin::ROW)
    });
    app.update();
    app.update();
    let widget = find::<skin::Skin>(&mut app);
    let world = app.world_mut();
    let icon = world
        .spawn((
            Node::default(),
            ImageNode::default(),
            skin::SkinIcon,
            ChildOf(widget),
        ))
        .id();
    let mark = world
        .spawn((
            Node::default(),
            BorderColor::all(Color::WHITE),
            skin::SkinStripe,
            ChildOf(widget),
        ))
        .id();
    let text = world
        .spawn((Text::new("x"), TextColor(Color::WHITE), ChildOf(widget)))
        .id();
    app.update();
    let world = app.world();
    assert_eq!(world.get::<ImageNode>(icon).unwrap().color, neon::VIOLET);
    assert_eq!(world.get::<BorderColor>(mark).unwrap().top, neon::VIOLET);
    assert_eq!(world.get::<TextColor>(text).unwrap().0, neon::VIOLET);
}

/// What is moved into a settled skinned widget is painted as the widget is
/// now, like what is spawned there.
#[test]
fn what_moves_into_a_settled_skin_is_painted() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        Node @skin::skinned(skin::ROW)
    });
    app.update();
    app.update();
    let widget = find::<skin::Skin>(&mut app);
    let elsewhere = app.world_mut().spawn(Node::default()).id();
    let text = app
        .world_mut()
        .spawn((Text::new("x"), TextColor(Color::WHITE), ChildOf(elsewhere)))
        .id();
    app.update();
    app.world_mut().entity_mut(text).insert(ChildOf(widget));
    app.update();
    assert_eq!(app.world().get::<TextColor>(text).unwrap().0, neon::VIOLET);
}

/// A game may add the fades on their own as well as with the kit, before
/// or after it, and they still run once.
#[test]
fn the_fades_can_be_added_with_the_kit() {
    use neon_ui::anim::{AfterFade, AnimPlugin, FadeOut};
    let mut after = timed_app();
    after.add_plugins(AnimPlugin);
    let mut before = App::new();
    before
        .add_plugins((
            MinimalPlugins,
            AnimPlugin,
            AssetPlugin::default(),
            ScenePlugin,
        ))
        .add_plugins((
            InputPlugin,
            InputFocusPlugin,
            ModalDialogPlugin,
            NeonUiPlugin,
        ))
        .init_resource::<UiScale>()
        .init_asset::<Font>()
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(16),
        ));
    for mut app in [after, before] {
        let node = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        app.world_mut()
            .entity_mut(node)
            .insert(FadeOut::new(0.16, AfterFade::Stay));
        // Halfway through: twice the systems would have it nearly clear.
        for _ in 0..6 {
            app.update();
        }
        let alpha = app.world().get::<BackgroundColor>(node).unwrap().0.alpha();
        assert!(alpha > 0.3 && alpha < 0.7, "halfway: {alpha}");
    }
}

/// Each look sets how wide its glow spills: the kit's skins keep the 22px
/// glow they always had, and a game's may glow wider under the pointer.
#[test]
fn a_look_sets_how_wide_it_glows() {
    let mut app = app();
    let wide = skin::Skin {
        idle: skin::Look {
            glow_radius: 14.0,
            ..skin::ROW.idle
        },
        hover: skin::Look {
            glow_radius: 26.0,
            glow_spread: 2.0,
            ..skin::ROW.hover
        },
        ..skin::ROW
    };
    app.world_mut().commands().spawn_scene(bsn! {
        Node @skin::skinned(wide)
    });
    app.world_mut().commands().spawn_scene(bsn! {
        Node @skin::skinned(skin::ROW) OwnTextColor
    });
    app.update();
    let world = app.world_mut();
    let mut widgets =
        world.query_filtered::<(Entity, &BoxShadow, Has<OwnTextColor>), With<skin::Skin>>();
    let mut wide_widget = None;
    for (entity, shadow, plain) in widgets.iter(world) {
        let glow = &shadow.0[0];
        if plain {
            assert_eq!(glow.blur_radius, px(skin::GLOW_RADIUS));
            assert_eq!(skin::GLOW_RADIUS, 12.0);
        } else {
            assert_eq!((glow.blur_radius, glow.spread_radius), (px(14), px(0)));
            wide_widget = Some(entity);
        }
    }
    let widget = wide_widget.unwrap();
    world.entity_mut(widget).insert((
        bevy::picking::hover::Hovered(true),
        skin::SkinState::default(),
    ));
    app.update();
    let glow = &app.world().get::<BoxShadow>(widget).unwrap().0[0];
    assert_eq!((glow.blur_radius, glow.spread_radius), (px(26), px(2)));
}

/// The glow can ease slower than the colours, like CSS transitions of two
/// durations; by default both ease alike.
#[test]
fn the_glow_can_ease_slower_than_the_colours() {
    assert_eq!(skin::SkinEasing::default(), skin::SkinEasing::DEFAULT);
    assert_eq!(
        skin::SkinEasing::DEFAULT.rate,
        skin::SkinEasing::DEFAULT.glow_rate
    );
    let mut app = timed_app();
    app.insert_resource(skin::SkinEasing::from_seconds(0.12, 0.3));
    app.world_mut().commands().spawn_scene(bsn! {
        Node @skin::skinned(skin::ROW)
    });
    app.update();
    let widget = find::<skin::Skin>(&mut app);
    app.world_mut()
        .entity_mut(widget)
        .insert(bevy::picking::hover::Hovered(true));
    // 0.128s: the colours are there, the glow well short of it.
    for _ in 0..8 {
        app.update();
    }
    let hover = skin::ROW.hover.resolve(&Palette::NEON);
    let world = app.world();
    let fill = world.get::<BackgroundColor>(widget).unwrap().0;
    let distance = (fill.to_linear().to_vec4() - hover.fill.to_linear().to_vec4())
        .abs()
        .max_element();
    assert!(distance < 0.01, "{fill:?} is not {:?}", hover.fill);
    let glow = world.get::<BoxShadow>(widget).unwrap().0[0].color.alpha();
    assert!(glow < 0.8 * hover.glow.alpha(), "glow at {glow}");
    assert!(glow > 0.2 * hover.glow.alpha(), "glow at {glow}");
}

fn stops(app: &App, entity: Entity) -> (f32, Vec<Color>) {
    let gradient = app.world().get::<BackgroundGradient>(entity).unwrap();
    let [Gradient::Linear(linear)] = gradient.0.as_slice() else {
        panic!("one linear gradient: {gradient:?}");
    };
    (linear.angle, linear.stops.iter().map(|s| s.color).collect())
}

/// A look can fill with a two-stop gradient, which eases like a fill; a
/// skin without one keeps a flat fill.
#[test]
fn a_look_can_fill_with_a_gradient() {
    use skin::FillGradient;
    let mut app = app();
    let plate = skin::Skin {
        idle: skin::Look {
            fill: Tint::FORWARD,
            fill_gradient: Some(FillGradient::to_bottom(Tint::FORWARD_SOFT)),
            ..skin::ROW.idle
        },
        ..skin::ROW
    };
    app.world_mut().commands().spawn_scene(bsn! {
        Node @skin::skinned(plate)
    });
    app.world_mut().commands().spawn_scene(bsn! {
        Node @skin::skinned(skin::ROW) OwnTextColor
    });
    app.update();
    let world = app.world_mut();
    let flat = world
        .query_filtered::<Entity, (With<skin::Skin>, With<OwnTextColor>)>()
        .single(world)
        .unwrap();
    let widget = world
        .query_filtered::<Entity, (With<skin::Skin>, Without<OwnTextColor>)>()
        .single(world)
        .unwrap();
    assert!(world.get::<BackgroundGradient>(flat).is_none());
    assert_eq!(world.get::<BackgroundColor>(widget).unwrap().0, Color::NONE);
    assert_eq!(
        stops(&app, widget),
        (
            LinearGradient::TO_BOTTOM,
            vec![neon::MAGENTA, neon::MAGENTA_SOFT]
        )
    );
    // Under the pointer the look is flat: both stops take its fill.
    app.world_mut().entity_mut(widget).insert((
        bevy::picking::hover::Hovered(true),
        skin::SkinState::default(),
    ));
    app.update();
    assert_eq!(
        stops(&app, widget).1,
        vec![neon::FILL_HOVER, neon::FILL_HOVER]
    );
    assert_eq!(
        app.world().get::<BackgroundColor>(widget).unwrap().0,
        Color::NONE
    );
}

/// A widget can change skins between a gradient fill and a flat one either
/// way: the gradient comes and goes with the skin.
#[test]
fn a_widget_can_swap_a_gradient_skin_for_a_flat_one_and_back() {
    use skin::FillGradient;
    let mut app = app();
    let plate = skin::Skin {
        idle: skin::Look {
            fill: Tint::FORWARD,
            fill_gradient: Some(FillGradient::to_bottom(Tint::FORWARD_SOFT)),
            ..skin::ROW.idle
        },
        ..skin::ROW
    };
    app.world_mut().commands().spawn_scene(bsn! {
        Node @skin::skinned(plate)
    });
    app.update();
    let widget = find::<skin::Skin>(&mut app);
    // Settle at once rather than ease, by forgetting the look it had.
    app.world_mut()
        .entity_mut(widget)
        .insert((skin::ROW, skin::SkinState::default()));
    app.update();
    app.update();
    assert!(
        app.world().get::<BackgroundGradient>(widget).is_none(),
        "the gradient goes with the skin: {:?}",
        app.world().get::<BackgroundGradient>(widget)
    );
    let flat = skin::ROW.idle.resolve(&Palette::NEON).fill;
    assert_eq!(app.world().get::<BackgroundColor>(widget).unwrap().0, flat);

    app.world_mut()
        .entity_mut(widget)
        .insert((plate, skin::SkinState::default()));
    app.update();
    app.update();
    assert_eq!(
        app.world().get::<BackgroundColor>(widget).unwrap().0,
        Color::NONE
    );
    assert_eq!(
        stops(&app, widget),
        (
            LinearGradient::TO_BOTTOM,
            vec![neon::MAGENTA, neon::MAGENTA_SOFT]
        )
    );
}

/// The least size a node can take in one direction: its fixed size, or
/// its minimum, whichever is larger (in dp; 0 for anything else).
fn least(size: Val, min: Val) -> f32 {
    let px = |v: Val| if let Val::Px(px) = v { px } else { 0.0 };
    px(size).max(px(min))
}

/// Every interactive control the kit spawns is a touch target of at least
/// `TARGET_MIN` dp in both directions (Android's 48 dp; iOS asks 44 pt).
#[test]
fn every_control_is_a_full_size_touch_target() {
    use bevy::ui_widgets::{Button, Checkbox};
    use neon_ui::controls::NeonCheckbox;

    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        Node
        Children [
            @NeonTextButton { @label: "OK" }
            --
            @NeonButton
            --
            @NeonCheckbox { @label: "SOUND" }
            --
            @NeonStepper
            Stepper { value: 2, min: 1, max: 9 }
            --
            @NeonPager
            Pager { pages: 3 }
            --
            @neon_ui::controls::NeonChoice { @options: vec!["A".into(), "B".into()] }
            --
            @neon_ui::controls::NeonDropdown { @options: vec!["A".into(), "B".into()] }
        ]
    });
    app.update();

    let world = app.world_mut();
    let mut controls = world.query_filtered::<(Entity, &Node), Or<(
        With<Button>,
        With<Checkbox>,
        With<bevy::ui_widgets::RadioButton>,
    )>>();
    let sizes: Vec<_> = controls
        .iter(world)
        .map(|(entity, node)| {
            (
                entity,
                least(node.width, node.min_width),
                least(node.height, node.min_height),
            )
        })
        .collect();
    // Two buttons, a checkbox, two stepper keys, two pager keys, two
    // options and a dropdown (its options are only there while it is open;
    // see tests/dropdown.rs).
    assert_eq!(sizes.len(), 10);
    for (entity, width, height) in sizes {
        assert!(
            width >= theme::TARGET_MIN && height >= theme::TARGET_MIN,
            "{entity} is {width}×{height} dp"
        );
    }
}

#[derive(Resource, Default)]
struct Chosen(Vec<usize>);

fn chosen_options(app: &mut App) -> Vec<usize> {
    use bevy::ui::Checked;
    use neon_ui::controls::ChoiceOption;
    let world = app.world_mut();
    let mut options = world.query_filtered::<&ChoiceOption, With<Checked>>();
    options.iter(world).map(|option| option.0).collect()
}

/// A choice lights the option it holds, chooses the one its group reports
/// (telling the game once), and follows a choice set from code.
#[test]
fn a_choice_lights_and_reports_the_chosen_option() {
    use bevy::ui_widgets::{RadioGroup, ValueChange};
    use neon_ui::controls::{ChoiceChanged, ChoiceOption, NeonChoice};

    let mut app = app();
    app.init_resource::<Chosen>();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonChoice { @options: vec!["100%".into(), "130%".into(), "160%".into()] }
        NeonChoice { selected: 1 }
        on(|changed: On<ChoiceChanged>, mut chosen: ResMut<Chosen>| chosen.0.push(changed.index))
    });
    app.update();
    app.update();
    assert_eq!(chosen_options(&mut app), [1]);

    let group = find::<RadioGroup>(&mut app);
    let world = app.world_mut();
    let mut options = world.query::<(Entity, &ChoiceOption, &skin::Skin)>();
    let lit: Vec<_> = options
        .iter(world)
        .filter(|(_, _, skin)| **skin == skin::TOGGLE_ON)
        .map(|(_, option, _)| option.0)
        .collect();
    assert_eq!(lit, [1]);
    let third = options
        .iter(world)
        .find(|(_, option, _)| option.0 == 2)
        .unwrap()
        .0;

    let pick = |app: &mut App, option: Entity| {
        app.world_mut().trigger(ValueChange {
            source: group,
            value: option,
            is_final: true,
        });
        app.update();
    };
    pick(&mut app, third);
    assert_eq!(chosen_options(&mut app), [2]);
    assert_eq!(app.world().get::<NeonChoice>(group).unwrap().selected, 2);
    pick(&mut app, third);
    assert_eq!(app.world().resource::<Chosen>().0, [2], "told once");

    app.world_mut()
        .get_mut::<NeonChoice>(group)
        .unwrap()
        .selected = 0;
    app.update();
    assert_eq!(chosen_options(&mut app), [0]);
    assert_eq!(
        app.world().resource::<Chosen>().0,
        [2],
        "code tells nothing"
    );
}

/// A setting shows its name and what it does.
#[test]
fn a_setting_reads_as_a_sentence() {
    use neon_ui::containers::NeonSetting;

    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonSetting {
            @title: "Show letters",
            @description: "Writes each spoken letter on screen too.",
            @control: {bsn_list! { @NeonTextButton { @label: "ON" } }},
        }
    });
    app.update();
    let world = app.world_mut();
    let mut texts = world.query::<&Text>();
    let texts: Vec<_> = texts.iter(world).map(|t| t.0.clone()).collect();
    for text in [
        "Show letters",
        "Writes each spoken letter on screen too.",
        "ON",
    ] {
        assert!(
            texts.iter().any(|t| t == text),
            "{text} missing from {texts:?}"
        );
    }
}

/// Stacked, a choice's options are full-width rows, each with its details
/// beside its label.
#[test]
fn a_stacked_choice_shows_each_options_details() {
    use neon_ui::controls::{ChoiceOption, NeonChoice};

    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonChoice {
            @options: vec!["NEON".into(), "MONO".into()],
            @details: vec![
                Box::new(bsn_list! { Text("five colours") }) as Box<dyn SceneList>,
                Box::new(bsn_list! { Text("five greys") }),
            ],
            @stacked: true,
        }
    });
    app.update();
    app.update();
    let world = app.world_mut();
    let group = world
        .query_filtered::<&Node, With<NeonChoice>>()
        .single(world)
        .unwrap();
    assert_eq!(group.flex_direction, FlexDirection::Column);
    let mut options = world.query::<(&ChoiceOption, &Node)>();
    for (_, node) in options.iter(world) {
        assert_eq!(node.flex_direction, FlexDirection::Row);
        assert_eq!(node.justify_content, JustifyContent::SpaceBetween);
    }
    let mut texts = world.query::<&Text>();
    let texts: Vec<_> = texts.iter(world).map(|t| t.0.clone()).collect();
    for text in ["NEON", "five colours", "MONO", "five greys"] {
        assert!(
            texts.iter().any(|t| t == text),
            "{text} missing from {texts:?}"
        );
    }
}

/// A locked choice takes no picks, and still shows what is chosen.
#[test]
fn a_disabled_choice_keeps_its_choice() {
    use bevy::{
        ui::{Checked, InteractionDisabled},
        ui_widgets::{RadioGroup, ValueChange},
    };
    use neon_ui::controls::{ChoiceOption, NeonChoice};

    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonChoice { @options: vec!["A".into(), "B".into()] }
        NeonChoice { selected: 1, disabled: true }
    });
    app.update();
    app.update();
    let group = find::<RadioGroup>(&mut app);
    let world = app.world_mut();
    let mut options = world.query::<(
        Entity,
        &ChoiceOption,
        Has<Checked>,
        Has<InteractionDisabled>,
    )>();
    let all: Vec<_> = options
        .iter(world)
        .map(|(e, o, c, d)| (e, o.0, c, d))
        .collect();
    assert!(all.iter().all(|&(_, _, _, disabled)| disabled));
    assert!(
        all.iter()
            .any(|&(_, index, checked, _)| index == 1 && checked)
    );
    let first = all.iter().find(|&&(_, index, _, _)| index == 0).unwrap().0;

    app.world_mut().trigger(ValueChange {
        source: group,
        value: first,
        is_final: true,
    });
    app.update();
    assert_eq!(app.world().get::<NeonChoice>(group).unwrap().selected, 1);

    app.world_mut()
        .get_mut::<NeonChoice>(group)
        .unwrap()
        .disabled = false;
    app.update();
    let world = app.world_mut();
    let mut disabled =
        world.query_filtered::<(), (With<ChoiceOption>, With<InteractionDisabled>)>();
    assert_eq!(disabled.iter(world).count(), 0, "unlocked");
}

/// What a control says names it to assistive technology: a button by its
/// caption, a checkbox and a choice's options by their labels; a dropdown
/// gives its chosen option as its value, following a new choice.
#[test]
fn controls_are_named_by_what_they_say() {
    use bevy::a11y::AccessibilityNode;
    use neon_ui::controls::{ChoiceOption, NeonCheckbox, NeonChoice, NeonDropdown};
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        Node
        Children [
            @NeonTextButton { @label: "PLAY" }
            --
            @NeonCheckbox { @label: "SOUND" }
            --
            @NeonChoice { @options: vec!["OFF".into(), "ON".into()] }
            --
            @NeonDropdown { @options: vec!["ENGLISH".into(), "ITALIANO".into()] }
        ]
    });
    app.update();
    app.update();
    let node = |app: &mut App, entity: Entity| {
        let node = app.world().get::<AccessibilityNode>(entity).unwrap();
        (
            node.label().map(str::to_owned),
            node.value().map(str::to_owned),
        )
    };
    let button = find::<NeonTextButton>(&mut app);
    assert_eq!(node(&mut app, button).0.as_deref(), Some("PLAY"));
    let checkbox = find::<NeonCheckbox>(&mut app);
    assert_eq!(node(&mut app, checkbox).0.as_deref(), Some("SOUND"));
    let on = app
        .world_mut()
        .query::<(Entity, &ChoiceOption)>()
        .iter(app.world())
        .find(|(_, option)| option.0 == 1)
        .unwrap()
        .0;
    assert_eq!(node(&mut app, on).0.as_deref(), Some("ON"));
    let _ = find::<NeonChoice>(&mut app);
    let dropdown = find::<NeonDropdown>(&mut app);
    assert_eq!(node(&mut app, dropdown).1.as_deref(), Some("ENGLISH"));
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdown)
        .unwrap()
        .selected = 1;
    app.update();
    app.update();
    assert_eq!(node(&mut app, dropdown).1.as_deref(), Some("ITALIANO"));
}
