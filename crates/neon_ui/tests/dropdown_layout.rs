//! The dropdown under Bevy's real UI layout, in a window: what hand-set
//! layouts can't show, such as what layout makes of the popup's placement.

use bevy::{
    camera::RenderTargetInfo,
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusedInput, InputFocus},
    prelude::*,
    ui_widgets::Activate,
};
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

/// A dropdown of ten options open on the first, in a window too short
/// for its popup: the popup's frame and its rows, in order.
fn open_scrolling_popup() -> (App, Entity, Vec<Entity>) {
    let mut app = layout_app(400, 300, NeonUiPlugin);
    let options: Vec<String> = (0..10).map(|i| format!("OPTION {i}")).collect();
    app.world_mut().commands().spawn_scene(bsn! {
        Node { width: percent(100), height: percent(100), padding: UiRect::top(px(60)) }
        Children [
            @NeonDropdown { @options: {options} }
            Node { width: px(200), height: px(48) }
        ]
    });
    frames(&mut app, 3);
    let dropdown = one::<NeonDropdown>(&mut app);
    app.world_mut().trigger(Activate { entity: dropdown });
    frames(&mut app, 6);
    let frame = one::<DropdownPopup>(&mut app);
    let world = app.world_mut();
    let mut rows: Vec<_> = world
        .query::<(Entity, &DropdownOption)>()
        .iter(world)
        .map(|(entity, option)| (option.0, entity))
        .collect();
    rows.sort_unstable();
    let rows = rows.into_iter().map(|(_, row)| row).collect();
    (app, frame, rows)
}

/// Presses the down arrow on what has focus, without running a frame.
fn arrow_down(app: &mut App) {
    arrow(app, KeyCode::ArrowDown, Key::ArrowDown);
}

/// Presses `key_code` on what has focus, without running a frame.
fn arrow(app: &mut App, key_code: KeyCode, logical_key: Key) {
    let window = one::<Window>(app);
    let focused = app.world().resource::<InputFocus>().get().unwrap();
    for state in [ButtonState::Pressed, ButtonState::Released] {
        let input = KeyboardInput {
            key_code,
            logical_key: logical_key.clone(),
            state,
            text: None,
            repeat: false,
            window,
        };
        app.world_mut()
            .trigger(FocusedInput::new(focused, input, window));
        app.world_mut().flush();
    }
}

/// Each row the down arrow moves focus to past the bottom of the popup is
/// in view in the frame the key comes in, as it is drawn: scrolled before
/// that frame's layout.
///
/// Wrong answer: the row scrolled to after layout, from this frame's,
/// which lays the scroll out only in the next frame. Ruled out by: the row
/// is looked at after the key's own frame alone.
#[test]
fn an_arrow_key_scrolls_its_row_into_view_in_its_frame() {
    let (mut app, frame, rows) = open_scrolling_popup();
    let view = rect(&app, frame);
    assert!(rect(&app, rows[9]).max.y > view.max.y, "the last row shows");
    for (i, &row) in rows.iter().enumerate().skip(1) {
        arrow_down(&mut app);
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(row));
        let at = rect(&app, row);
        assert!(
            view.min.y <= at.min.y && at.max.y <= view.max.y,
            "row {i} at {at:?}, out of view {view:?}"
        );
    }
}

/// How far a scroll of the game's moves the popup down this frame, in dp,
/// as a fling's step does.
#[derive(Resource, Default)]
struct Step(f32);

fn step_scrolls(
    mut step: ResMut<Step>,
    mut frames: Query<&mut ScrollPosition, With<DropdownPopup>>,
) {
    for mut position in &mut frames {
        position.y += step.0;
    }
    step.0 = 0.0;
}

/// Where the row the down arrow moves to past the popup's bottom is
/// drawn, with the popup scrolled down by `step` dp in that frame before
/// the kit scrolls it.
fn row_after_arrow_with_step(step: f32) -> (Rect, Rect) {
    let (mut app, frame, rows) = open_scrolling_popup();
    app.init_resource::<Step>()
        .add_systems(Update, step_scrolls);
    let view = rect(&app, frame);
    let past = rows
        .iter()
        .position(|&row| rect(&app, row).max.y > view.max.y)
        .expect("a row out of view");
    for _ in 1..past {
        arrow_down(&mut app);
        app.update();
    }
    app.world_mut().resource_mut::<Step>().0 = step;
    arrow_down(&mut app);
    app.update();
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(rows[past]));
    (rect(&app, rows[past]), view)
}

/// A row scrolled into view while something else scrolls the popup in
/// the same frame, as a fling does, lands just in view, where it would
/// have with nothing else scrolling.
///
/// Wrong answer: the kit's scroll added to the scroll as written since
/// the layout it measured the row in, which scrolls past the row by the
/// other's step. Ruled out by: a step of 10 dp beside none, the row at
/// the view's bottom in both.
#[test]
fn a_row_scrolled_into_view_during_a_scroll_lands_just_in_view() {
    let (still, view) = row_after_arrow_with_step(0.0);
    let (stepped, _) = row_after_arrow_with_step(10.0);
    assert!(
        still.max.y <= view.max.y && still.max.y > view.max.y - 10.0,
        "{still:?} in {view:?}"
    );
    assert_eq!(stepped, still);
}

/// Where the row the up arrow moves to past the popup's top is drawn,
/// from the popup scrolled to its end, with the popup scrolled up by
/// `step` dp in that frame before the kit scrolls it.
fn row_after_arrow_up_with_step(step: f32) -> (Rect, Rect) {
    let (mut app, frame, rows) = open_scrolling_popup();
    app.init_resource::<Step>()
        .add_systems(Update, step_scrolls);
    let view = rect(&app, frame);
    for _ in 1..rows.len() {
        arrow_down(&mut app);
        app.update();
    }
    let past = rows
        .iter()
        .rposition(|&row| rect(&app, row).min.y < view.min.y)
        .expect("a row out of view");
    for _ in past + 2..rows.len() {
        arrow(&mut app, KeyCode::ArrowUp, Key::ArrowUp);
        app.update();
    }
    app.world_mut().resource_mut::<Step>().0 = -step;
    arrow(&mut app, KeyCode::ArrowUp, Key::ArrowUp);
    app.update();
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(rows[past]));
    (rect(&app, rows[past]), view)
}

/// The same going up: a row scrolled into view at the popup's top while
/// something else scrolls it lands just in view there.
///
/// Wrong answer: the row's top taken for its bottom or its middle, which
/// scroll a row going down right. Ruled out by: the row's top at the
/// view's top, with a step and without.
#[test]
fn a_row_scrolled_up_into_view_during_a_scroll_lands_just_in_view() {
    let (still, view) = row_after_arrow_up_with_step(0.0);
    let (stepped, _) = row_after_arrow_up_with_step(10.0);
    assert!(
        still.min.y >= view.min.y && still.min.y < view.min.y + 10.0,
        "{still:?} in {view:?}"
    );
    assert_eq!(stepped, still);
}
