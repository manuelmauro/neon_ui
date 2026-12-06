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
    ui_widgets::{ModalDialog, ModalDialogBarrier, ModalDialogPlugin, RequestClose},
    window::SystemCursorIcon,
};
use neon_ui::{
    NeonUiPlugin,
    containers::NeonModal,
    controls::{NeonButton, NeonTextButton},
    display::{MeterFill, MeterReadout, NeonMeter},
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

    let fill = find::<MeterFill>(&mut app);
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
