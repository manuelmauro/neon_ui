//! The kit's plugins at their edges: focus rings, checkbox restyling, UI
//! scaling and type registration, in a headless app.

use bevy::{
    input::InputPlugin,
    input_focus::{FocusCause, InputFocus, InputFocusPlugin, InputFocusVisible},
    prelude::*,
    scene::ScenePlugin,
    ui::{Checked, UiScale},
    window::{PrimaryWindow, WindowResolution},
};
use neon_ui::{
    NeonUiPlugin, ResponsivePlugin,
    containers::{NeonCallout, NeonHeader, NeonModal},
    controls::{CheckFrame, CheckMark, NeonCheckbox},
    focus::{FocusIndicator, FocusWithinIndicator},
    popup::PopupOf,
    safe_area::SafeAreaRoot,
    skin::{self, Skin},
    theme::{Palette, Tint},
};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        ScenePlugin,
        InputPlugin,
        InputFocusPlugin,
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

/// Moves keyboard focus to `entity`, as Tab would.
fn focus(app: &mut App, entity: Entity) {
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(entity, FocusCause::Navigated);
}

fn outline(app: &App, entity: Entity) -> Option<Outline> {
    app.world().get::<Outline>(entity).copied()
}

/// A focusable control inside a group, the group's ring around it, and a
/// second control; focus visible and on nothing yet.
fn focus_app() -> (App, Entity, Entity, Entity) {
    let mut app = app();
    let first = app.world_mut().spawn(FocusIndicator).id();
    let second = app.world_mut().spawn(FocusIndicator).id();
    let group = app
        .world_mut()
        .spawn(FocusWithinIndicator)
        .add_children(&[first])
        .id();
    app.insert_resource(InputFocusVisible(true));
    app.update();
    (app, group, first, second)
}

/// The ring is an outline in the pointer's colour, 2 px wide and 3 px out,
/// around the focused control and the group it is in.
#[test]
fn keyboard_focus_rings_the_control_and_its_group() {
    let (mut app, group, first, second) = focus_app();
    focus(&mut app, first);
    app.update();

    let ring = Outline {
        width: px(2),
        offset: px(3),
        color: Palette::NEON.pointer,
    };
    assert_eq!(outline(&app, first), Some(ring));
    assert_eq!(outline(&app, group), Some(ring));
    assert_eq!(outline(&app, second), None);
}

/// Focus in a popup of a control in the group (an open dropdown's list)
/// is inside the group, which keeps its ring; a popup is not a part of the
/// control, so focus on the control rings none in its popup.
///
/// Wrong answer: groups found by the hierarchy alone, so the ring around a
/// form goes for as long as a dropdown in it is open. Also ruled out: the
/// popup's ring lit as one of the focused control's parts.
#[test]
fn focus_in_a_popup_rings_the_group_around_its_owner() {
    let (mut app, group, first, _) = focus_app();
    let popup = app.world_mut().spawn(PopupOf(first)).id();
    let option = app.world_mut().spawn((FocusIndicator, ChildOf(popup))).id();
    focus(&mut app, option);
    app.update();
    assert!(outline(&app, option).is_some());
    assert!(outline(&app, group).is_some());
    assert_eq!(outline(&app, first), None);
    focus(&mut app, first);
    app.update();
    assert!(outline(&app, first).is_some());
    assert_eq!(outline(&app, option), None);
}

/// Focus moving inside a group leaves the group's ring as it is, rather
/// than putting it on again, which would lay the group out again for
/// nothing.
///
/// Wrong answer: every lit indicator's ring put on again whenever focus
/// moves, a write with the value it had. Ruled out by: the group's ring
/// is looked at by when it was last written, beside the controls' rings,
/// which do move.
#[test]
fn focus_moving_inside_a_group_leaves_its_ring() {
    let (mut app, group, first, _) = focus_app();
    let inner = app.world_mut().spawn((FocusIndicator, ChildOf(group))).id();
    focus(&mut app, first);
    app.update();
    let written = |app: &App| {
        app.world()
            .entity(group)
            .get_ref::<Outline>()
            .unwrap()
            .last_changed()
    };
    let before = written(&app);
    focus(&mut app, inner);
    app.update();
    assert!(outline(&app, inner).is_some());
    assert_eq!(outline(&app, first), None);
    assert_eq!(written(&app), before);
}

/// Moving focus, with nothing else changing, moves the ring.
#[test]
fn the_ring_follows_focus() {
    let (mut app, group, first, second) = focus_app();
    focus(&mut app, first);
    app.update();
    focus(&mut app, second);
    app.update();

    assert!(outline(&app, second).is_some());
    assert_eq!(outline(&app, first), None);
    assert_eq!(outline(&app, group), None);
}

/// Hiding focus (the pointer was used) takes the ring off, and showing it
/// again puts it back, with focus staying where it was.
#[test]
fn the_ring_shows_only_while_focus_is_visible() {
    let (mut app, _, first, _) = focus_app();
    focus(&mut app, first);
    app.update();
    app.insert_resource(InputFocusVisible(false));
    app.update();
    assert_eq!(outline(&app, first), None);

    app.insert_resource(InputFocusVisible(true));
    app.update();
    assert!(outline(&app, first).is_some());
}

/// A new palette recolours a ring already shown.
#[test]
fn the_ring_takes_a_new_palettes_pointer_colour() {
    let (mut app, _, first, _) = focus_app();
    focus(&mut app, first);
    app.update();
    let pointer = Color::srgb(1.0, 0.5, 0.0);
    app.insert_resource(Palette {
        pointer,
        ..Palette::NEON
    });
    app.update();

    assert_eq!(outline(&app, first).unwrap().color, pointer);
}

fn checkbox_look(app: &mut App) -> (Skin, Color, Color) {
    let checkbox = find::<NeonCheckbox>(app);
    let frame = find::<CheckFrame>(app);
    let mark = find::<CheckMark>(app);
    let world = app.world();
    (
        *world.get::<Skin>(checkbox).unwrap(),
        world.get::<BorderColor>(frame).unwrap().left,
        world.get::<BackgroundColor>(mark).unwrap().0,
    )
}

/// Checking a checkbox lights its row, frame and mark in the pointer's
/// colour; unchecking dims the frame and empties the mark again.
#[test]
fn a_checkbox_restyles_as_it_is_checked_and_unchecked() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonCheckbox { @label: "SOUND" }
    });
    app.update();
    let off = (
        skin::TOGGLE_OFF,
        Tint::CHROME_DIM.resolve(&Palette::NEON),
        Tint::NONE.resolve(&Palette::NEON),
    );
    assert_eq!(checkbox_look(&mut app), off);

    let checkbox = find::<NeonCheckbox>(&mut app);
    app.world_mut().entity_mut(checkbox).insert(Checked);
    app.update();
    let pointer = Palette::NEON.pointer;
    assert_eq!(checkbox_look(&mut app), (skin::TOGGLE_ON, pointer, pointer));

    app.world_mut().entity_mut(checkbox).remove::<Checked>();
    app.update();
    assert_eq!(checkbox_look(&mut app), off);
}

/// The UI stays at real dp on phones and up, scales down a little in a
/// window narrower than the kit is laid out for, and reports the window's
/// width class.
#[test]
fn the_ui_follows_the_window_width() {
    use neon_ui::layout::WindowClass;

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ResponsivePlugin))
        .init_resource::<UiScale>();
    let window = app
        .world_mut()
        .spawn((
            Window {
                resolution: WindowResolution::new(412, 915),
                ..default()
            },
            PrimaryWindow,
        ))
        .id();
    app.update();
    assert_eq!(app.world().resource::<UiScale>().0, 1.0);
    assert_eq!(*app.world().resource::<WindowClass>(), WindowClass::Compact);

    let resize = |app: &mut App, width: u32| {
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .resolution
            .set(width as f32, 900.0);
        app.update();
    };
    resize(&mut app, 324);
    assert_eq!(app.world().resource::<UiScale>().0, 0.9);
    resize(&mut app, 1024);
    assert_eq!(app.world().resource::<UiScale>().0, 1.0);
    assert_eq!(
        *app.world().resource::<WindowClass>(),
        WindowClass::Expanded
    );
}

/// The kit's marker and container components are registered for
/// reflection, so scenes and inspectors can name them.
#[test]
fn the_kits_components_are_registered_for_reflection() {
    let app = app();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    for (name, registered) in [
        (
            "NeonModal",
            registry.contains(std::any::TypeId::of::<NeonModal>()),
        ),
        (
            "NeonHeader",
            registry.contains(std::any::TypeId::of::<NeonHeader>()),
        ),
        (
            "NeonCallout",
            registry.contains(std::any::TypeId::of::<NeonCallout>()),
        ),
        (
            "FocusIndicator",
            registry.contains(std::any::TypeId::of::<FocusIndicator>()),
        ),
        (
            "FocusWithinIndicator",
            registry.contains(std::any::TypeId::of::<FocusWithinIndicator>()),
        ),
        (
            "SafeAreaRoot",
            registry.contains(std::any::TypeId::of::<SafeAreaRoot>()),
        ),
    ] {
        assert!(registered, "{name} is not registered");
    }
}
