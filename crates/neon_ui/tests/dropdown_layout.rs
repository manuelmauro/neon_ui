//! The dropdown under Bevy's real UI layout, in a window: what hand-set
//! layouts can't show, such as what layout makes of the popup's placement.

use bevy::{camera::RenderTargetInfo, input_focus::InputFocus, prelude::*, ui_widgets::Activate};
use neon_ui::{
    NeonUiPlugin,
    controls::NeonDropdown,
    headless::{DropdownOption, DropdownPopup},
    popup::PopupOf,
};
use ui_testkit::{frames, layout_app, one, rect};

/// A popup too tall for the room under its dropdown opens scrolled to its
/// chosen option, the last, which shows inside it, focused.
#[test]
fn a_scrolling_popup_opens_on_its_choice() {
    let mut app = layout_app(400, 300, NeonUiPlugin);
    let options: Vec<String> = (0..10).map(|i| format!("OPTION {i}")).collect();
    app.world_mut().commands().spawn_scene(bsn! {
        Node { width: percent(100), height: percent(100), padding: UiRect::top(px(60)) }
        Children [
            @NeonDropdown { @options: {options} }
            NeonDropdown { selected: 9 }
            Node { width: px(200), height: px(48) }
        ]
    });
    frames(&mut app, 3);
    let dropdown = one::<NeonDropdown>(&mut app);
    app.world_mut().trigger(Activate { entity: dropdown });
    frames(&mut app, 6);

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
    assert!(view.height() < 10.0 * 48.0, "{view:?}");
    assert!(
        view.min.y <= row.min.y && row.max.y <= view.max.y,
        "row {row:?} out of view {view:?}"
    );
}

/// A dropdown open from the frame it is spawned in, before its UI camera
/// is worked out, has its popup drawn by that camera once it is.
#[test]
fn a_popup_follows_its_dropdowns_camera() {
    let mut app = layout_app(400, 300, NeonUiPlugin);
    let mut camera = Camera {
        order: 1,
        ..default()
    };
    // Its size is known before rendering runs, as the app's own camera's is.
    camera.computed.target_info = Some(RenderTargetInfo {
        physical_size: UVec2::new(800, 600),
        scale_factor: 2.0,
    });
    let other = app.world_mut().spawn((Camera2d, camera)).id();
    app.world_mut().commands().spawn_scene(bsn! {
        Node { width: percent(100), height: percent(100) }
        UiTargetCamera({other})
        Children [
            @NeonDropdown { @options: vec!["A".into(), "B".into()] }
            NeonDropdown { open: true }
            Node { width: px(200), height: px(48) }
        ]
    });
    frames(&mut app, 3);
    let layer = one::<PopupOf>(&mut app);
    assert_eq!(
        app.world().get::<UiTargetCamera>(layer).map(|c| c.0),
        Some(other)
    );
}

/// Any popup that is a root is drawn by its owner's UI camera, not only a
/// dropdown's, and follows it as it changes; one with a parent is drawn
/// by its parent's, as Bevy has it.
///
/// Wrong answer: each widget follows the camera for its own popups, so a
/// game's popup is drawn by the window's camera. Ruled out by the popup
/// that has a parent, left as Bevy draws it.
#[test]
fn every_popup_follows_its_owners_camera() {
    let mut app = layout_app(400, 300, NeonUiPlugin);
    let camera = |order| Camera { order, ..default() };
    let first = app.world_mut().spawn((Camera2d, camera(1))).id();
    let second = app.world_mut().spawn((Camera2d, camera(2))).id();
    let screen = app
        .world_mut()
        .spawn((Node::default(), UiTargetCamera(first)))
        .id();
    let owner = app
        .world_mut()
        .spawn((Node::default(), ChildOf(screen)))
        .id();
    let popup = app
        .world_mut()
        .spawn((Node::default(), PopupOf(owner)))
        .id();
    let host = app.world_mut().spawn(Node::default()).id();
    let parented = app
        .world_mut()
        .spawn((Node::default(), PopupOf(owner), ChildOf(host)))
        .id();
    frames(&mut app, 3);
    let drawn_by = |app: &App, e| app.world().get::<UiTargetCamera>(e).map(|c| c.0);
    assert_eq!(drawn_by(&app, popup), Some(first));
    assert_eq!(drawn_by(&app, parented), None);
    app.world_mut()
        .entity_mut(screen)
        .insert(UiTargetCamera(second));
    frames(&mut app, 3);
    assert_eq!(drawn_by(&app, popup), Some(second));
    assert_eq!(drawn_by(&app, parented), None);
}
