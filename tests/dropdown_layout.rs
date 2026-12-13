//! The dropdown under Bevy's real UI layout, in a window: what hand-set
//! layouts can't show, such as what layout makes of the popup's placement.

use bevy::{
    camera::{CameraPlugin, RenderTargetInfo},
    input::InputPlugin,
    input_focus::{InputFocus, InputFocusPlugin},
    prelude::*,
    scene::ScenePlugin,
    ui::UiPlugin,
    ui_widgets::{Activate, ButtonPlugin, ModalDialogPlugin},
    window::{ExitCondition, PrimaryWindow, WindowPlugin, WindowResolution},
};
use neon_ui::{
    NeonUiPlugin,
    controls::NeonDropdown,
    headless::{DropdownOption, DropdownPopup, PopupOf},
};

/// An app laying out its UI in a 400 × 300 dp window at scale 2, as on a
/// phone held sideways.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        ScenePlugin,
        InputPlugin,
        InputFocusPlugin,
        ModalDialogPlugin,
        ButtonPlugin,
        bevy::picking::DefaultPickingPlugins,
        TransformPlugin,
        CameraPlugin,
        WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            close_when_requested: false,
            ..default()
        },
        UiPlugin,
        bevy::text::TextPlugin,
        bevy::image::ImagePlugin::default(),
        NeonUiPlugin,
    ))
    .init_asset::<bevy::image::TextureAtlasLayout>()
    .init_asset::<bevy::mesh::Mesh>()
    .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>();
    app.world_mut().spawn((
        Window {
            resolution: WindowResolution::new(400, 300),
            ..default()
        },
        PrimaryWindow,
    ));
    app
}

/// A 2D camera on the window, its size known before rendering runs.
fn camera(app: &mut App, order: isize) -> Entity {
    let mut camera = Camera { order, ..default() };
    camera.computed.target_info = Some(RenderTargetInfo {
        physical_size: UVec2::new(800, 600),
        scale_factor: 2.0,
    });
    app.world_mut().spawn((Camera2d, camera)).id()
}

fn one<C: Component>(app: &mut App) -> Entity {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<C>>()
        .single(world)
        .unwrap()
}

/// Where `entity` was laid out, in physical pixels.
fn rect(app: &App, entity: Entity) -> Rect {
    let world = app.world();
    let node = world.get::<ComputedNode>(entity).unwrap();
    let at = world.get::<UiGlobalTransform>(entity).unwrap();
    Rect::from_center_size(at.translation, node.size())
}

/// A popup too tall for the room under its dropdown opens scrolled to its
/// chosen option, the last, which shows inside it, focused.
#[test]
fn a_scrolling_popup_opens_on_its_choice() {
    let mut app = app();
    camera(&mut app, 0);
    let options: Vec<String> = (0..10).map(|i| format!("OPTION {i}")).collect();
    app.world_mut().commands().spawn_scene(bsn! {
        Node { width: percent(100), height: percent(100), padding: UiRect::top(px(60)) }
        Children [
            @NeonDropdown { @options: {options} }
            NeonDropdown { selected: 9 }
            Node { width: px(200), height: px(48) }
        ]
    });
    for _ in 0..3 {
        app.update();
    }
    let dropdown = one::<NeonDropdown>(&mut app);
    app.world_mut().trigger(Activate { entity: dropdown });
    for _ in 0..6 {
        app.update();
    }

    let frame = one::<DropdownPopup>(&mut app);
    assert_eq!(
        app.world().get::<Visibility>(frame),
        Some(&Visibility::Inherited)
    );
    let world = app.world_mut();
    let last = world
        .query::<(Entity, &DropdownOption)>()
        .iter(world)
        .find(|(_, option)| option.0 == 9)
        .unwrap()
        .0;
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(last));
    let view = rect(&app, frame);
    let row = rect(&app, last);
    // Shorter than its list: it scrolls.
    assert!(view.height() < 10.0 * 48.0 * 2.0, "{view:?}");
    assert!(
        view.min.y <= row.min.y && row.max.y <= view.max.y,
        "row {row:?} out of view {view:?}"
    );
}

/// A dropdown open from the frame it is spawned in, before its UI camera
/// is worked out, has its popup drawn by that camera once it is.
#[test]
fn a_popup_follows_its_dropdowns_camera() {
    let mut app = app();
    camera(&mut app, 0);
    let other = camera(&mut app, 1);
    app.world_mut().commands().spawn_scene(bsn! {
        Node { width: percent(100), height: percent(100) }
        UiTargetCamera({other})
        Children [
            @NeonDropdown { @options: vec!["A".into(), "B".into()] }
            NeonDropdown { open: true }
            Node { width: px(200), height: px(48) }
        ]
    });
    for _ in 0..3 {
        app.update();
    }
    let layer = one::<PopupOf>(&mut app);
    assert_eq!(
        app.world().get::<UiTargetCamera>(layer).map(|c| c.0),
        Some(other)
    );
}
