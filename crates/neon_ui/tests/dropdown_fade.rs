//! A dropdown open on a screen that fades out, under Bevy's real UI layout
//! and picking: its popup, a UI root of its own drawn over the window, is
//! under the fade with its dropdown, so it fades with the screen and is
//! inert with it.

use bevy::{
    a11y::AccessibilityNode, ecs::system::RunSystemOnce, input::touch::TouchPhase,
    input_focus::InputFocus, picking::Pickable, picking::events::PointerPress, prelude::*,
};
use neon_ui::{
    NeonUiPlugin,
    anim::{AfterFade, FadeOut},
    controls::NeonDropdown,
    headless::{Dropdown, DropdownList, DropdownOption, DropdownPopup, OpenDropdowns},
    popup::PopupOf,
};
use ui_testkit::{frames, layout_app, rect, touch};

fn app() -> App {
    layout_app(400, 600, NeonUiPlugin)
}

/// A fade slow enough to be part of the way after a few frames.
const FADE: FadeOut = FadeOut::new(1.0, AfterFade::Stay);

/// Two screens side by side, each a white fill holding a dropdown, both
/// open if `open`; gives the screens and their dropdowns, left first.
fn two_screens(app: &mut App, open: bool) -> ([Entity; 2], [Entity; 2]) {
    app.world_mut().commands().spawn_scene(bsn! {
        Node { width: percent(100), height: percent(100) }
        Children [
            Node { width: px(200), height: percent(100), padding: UiRect::top(px(40)) }
            BackgroundColor(Color::WHITE)
            Children [
                @NeonDropdown { @options: vec!["A".into(), "B".into(), "C".into()] }
                NeonDropdown { open: {open} }
                Node { width: px(160), height: px(48) }
            ]
            --
            Node { width: px(200), height: percent(100), padding: UiRect::top(px(40)) }
            BackgroundColor(Color::WHITE)
            Children [
                @NeonDropdown { @options: vec!["A".into(), "B".into(), "C".into()] }
                NeonDropdown { open: {open} }
                Node { width: px(160), height: px(48) }
            ]
        ]
    });
    frames(app, 6);
    let world = app.world_mut();
    let mut dropdowns: Vec<(Entity, Entity)> = world
        .query_filtered::<(Entity, &ChildOf), With<NeonDropdown>>()
        .iter(world)
        .map(|(dropdown, screen)| (screen.parent(), dropdown))
        .collect();
    dropdowns.sort_by(|a, b| rect(app, a.0).min.x.total_cmp(&rect(app, b.0).min.x));
    let [(left, a), (right, b)] = dropdowns[..] else {
        panic!("two dropdowns: {dropdowns:?}");
    };
    ([left, right], [a, b])
}

/// The popup layer of `dropdown`, if it is open.
fn layer(app: &mut App, dropdown: Entity) -> Option<Entity> {
    let world = app.world_mut();
    world
        .query::<(Entity, &PopupOf)>()
        .iter(world)
        .find(|(_, of)| of.0 == dropdown)
        .map(|(layer, _)| layer)
}

/// The popup frame and options of `dropdown`'s open popup, options by
/// index.
fn popup(app: &mut App, dropdown: Entity) -> (Entity, Vec<Entity>) {
    let layer = layer(app, dropdown).expect("the popup is open");
    let world = app.world_mut();
    let mut parents = world.query::<&ChildOf>();
    let mut in_layer = |world: &World, e: Entity| {
        std::iter::successors(Some(e), |&e| {
            parents.get(world, e).ok().map(ChildOf::parent)
        })
        .any(|e| e == layer)
    };
    let frame = world
        .query_filtered::<Entity, With<DropdownPopup>>()
        .iter(world)
        .find(|&e| in_layer(world, e))
        .unwrap();
    let mut options: Vec<(usize, Entity)> = world
        .query::<(Entity, &DropdownOption)>()
        .iter(world)
        .filter(|&(e, _)| in_layer(world, e))
        .map(|(e, option)| (option.0, e))
        .collect();
    options.sort_unstable();
    (frame, options.into_iter().map(|(_, e)| e).collect())
}

fn fill(app: &App, entity: Entity) -> f32 {
    app.world()
        .get::<BackgroundColor>(entity)
        .unwrap()
        .0
        .alpha()
}

fn hidden(app: &App, entity: Entity) -> bool {
    app.world()
        .get::<AccessibilityNode>(entity)
        .unwrap()
        .is_hidden()
}

/// Every entity a press reached, as it bubbles up.
#[derive(Resource, Default)]
struct Pressed(Vec<Entity>);

/// Presses `at` with a finger and lifts it, and gives what the press
/// reached.
fn press_at(app: &mut App, at: Vec2) -> Vec<Entity> {
    if !app.world().contains_resource::<Pressed>() {
        app.init_resource::<Pressed>().add_observer(
            |press: On<PointerPress>, mut pressed: ResMut<Pressed>| pressed.0.push(press.entity),
        );
    }
    touch(app, TouchPhase::Started, at);
    app.update();
    touch(app, TouchPhase::Ended, at);
    app.update();
    std::mem::take(&mut app.world_mut().resource_mut::<Pressed>().0)
}

/// An open popup fades with the screen its dropdown is on, as faint as
/// the screen, while the popup of a dropdown on another screen stays as it
/// was.
///
/// Wrong answer: a popup drawn as a root of its own, which the fade of the
/// screen never reaches, left at full strength. Also ruled out, by the
/// other screen's popup: one that dims every open popup.
#[test]
fn an_open_popup_fades_with_its_screen() {
    let mut app = app();
    let (screens, dropdowns) = two_screens(&mut app, true);
    let frames_of = dropdowns.map(|dropdown| popup(&mut app, dropdown).0);
    let before = frames_of.map(|frame| fill(&app, frame));
    assert!(before[0] > 0.5, "the popup is drawn: {before:?}");

    app.world_mut().entity_mut(screens[0]).insert(FADE);
    frames(&mut app, 30);
    let screen = fill(&app, screens[0]);
    assert!(0.1 < screen && screen < 0.9, "part of the way: {screen}");
    assert!(
        (fill(&app, frames_of[0]) - before[0] * screen).abs() < 1e-5,
        "the popup is as faint as its screen: {} against {}",
        fill(&app, frames_of[0]),
        before[0] * screen
    );
    assert_eq!(fill(&app, frames_of[1]), before[1]);
}

/// A press on the option of a popup whose screen is fading reaches
/// nothing of the popup, and the dropdown stays as it was: open, its
/// choice unchanged. Without the fade, the same press lands on the option.
///
/// Wrong answer: a popup out of the fade's reach, which takes the press
/// and picks the option. Also ruled out: a fade that takes the options
/// off the pointer but leaves the layer they are on, which would take the
/// press and close the popup.
#[test]
fn a_popup_takes_no_press_while_its_screen_fades() {
    for fading in [false, true] {
        let mut app = app();
        let (screens, dropdowns) = two_screens(&mut app, false);
        app.world_mut()
            .get_mut::<NeonDropdown>(dropdowns[0])
            .unwrap()
            .open = true;
        frames(&mut app, 6);
        let layer = layer(&mut app, dropdowns[0]).unwrap();
        let (_, options) = popup(&mut app, dropdowns[0]);
        if fading {
            app.world_mut().entity_mut(screens[0]).insert(FADE);
            app.update();
        }
        let at = rect(&app, options[1]).center();
        let reached = press_at(&mut app, at);
        let dropdown = app.world().get::<Dropdown>(dropdowns[0]).unwrap();
        if fading {
            assert!(
                !reached.contains(&options[1]) && !reached.contains(&layer),
                "{reached:?}"
            );
            assert_eq!((dropdown.open, dropdown.selected), (true, 0));
        } else {
            assert!(reached.contains(&options[1]), "{reached:?}");
            assert_eq!((dropdown.open, dropdown.selected), (false, 1));
        }
    }
}

/// Focus on the option of an open popup is let go as the popup's screen
/// begins to fade, so no key reaches it; a fade of another screen leaves
/// it there.
///
/// Wrong answer: a popup out of the fade's reach, its focused option
/// still taking the keys (Esc, the arrows, Enter) under a fading screen.
#[test]
fn focus_in_a_popup_is_let_go_as_its_screen_fades() {
    for (faded, kept) in [(1, true), (0, false)] {
        let mut app = app();
        let (screens, dropdowns) = two_screens(&mut app, false);
        app.world_mut()
            .get_mut::<NeonDropdown>(dropdowns[0])
            .unwrap()
            .open = true;
        frames(&mut app, 6);
        let (_, options) = popup(&mut app, dropdowns[0]);
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(options[0]));

        app.world_mut().entity_mut(screens[faded]).insert(FADE);
        app.update();
        let focus = app.world().resource::<InputFocus>().get();
        assert_eq!(focus, kept.then_some(options[0]), "screen {faded} faded");
    }
}

/// Screen readers lose an open popup as its screen begins to fade, the
/// whole of it: its list and options are hidden, and its layer and frame
/// are nothing to them; the popup of a dropdown on another screen is read
/// as before.
///
/// Wrong answer: a popup out of the fade's reach, read out over a screen
/// on its way out. Also ruled out: one hidden but for its list box, which
/// would still be read, empty.
#[test]
fn screen_readers_lose_a_popup_with_its_screen() {
    let mut app = app();
    let (screens, dropdowns) = two_screens(&mut app, true);
    let parts = dropdowns.map(|dropdown| {
        let layer = layer(&mut app, dropdown).unwrap();
        let (frame, options) = popup(&mut app, dropdown);
        let list = app.world().get::<Children>(frame).unwrap()[0];
        assert!(app.world().get::<DropdownList>(list).is_some());
        (
            [layer, frame],
            std::iter::once(list).chain(options).collect::<Vec<_>>(),
        )
    });
    app.world_mut().entity_mut(screens[0]).insert(FADE);
    app.update();
    let read = |e| {
        app.world()
            .get::<AccessibilityNode>(e)
            .map(|n| !n.is_hidden())
    };
    let ([layer, frame], read_out) = &parts[0];
    assert_eq!([read(*layer), read(*frame)], [None, None]);
    assert!(read_out.iter().all(|&e| read(e) == Some(false)));
    assert!(parts[1].1.iter().all(|&e| read(e) == Some(true)));
}

/// A popup opened while its screen is fading comes under the fade as it
/// is spawned: as faint as the screen, off the pointer and hidden from
/// screen readers.
///
/// Wrong answer: a fade that reaches the popups open as it began, and
/// none opened later.
#[test]
fn a_popup_opened_under_a_fade_is_under_it() {
    let mut app = app();
    let (screens, dropdowns) = two_screens(&mut app, false);
    // What the popup's frame is drawn in unfaded, from the other screen.
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdowns[1])
        .unwrap()
        .open = true;
    frames(&mut app, 6);
    let other = popup(&mut app, dropdowns[1]).0;
    let unfaded = fill(&app, other);

    app.world_mut().entity_mut(screens[0]).insert(FADE);
    frames(&mut app, 20);
    app.world_mut()
        .get_mut::<NeonDropdown>(dropdowns[0])
        .unwrap()
        .open = true;
    frames(&mut app, 6);
    let layer = layer(&mut app, dropdowns[0]).unwrap();
    let (frame, options) = popup(&mut app, dropdowns[0]);
    let screen = fill(&app, screens[0]);
    assert!((fill(&app, frame) - unfaded * screen).abs() < 1e-5);
    for e in std::iter::once(layer).chain(options.iter().copied()) {
        assert_eq!(app.world().get::<Pickable>(e), Some(&Pickable::IGNORE));
    }
    assert!(options.iter().all(|&e| hidden(&app, e)));
}

/// A dropdown moved, open, under a fading node brings its popup under the
/// fade: off the pointer and hidden from screen readers in that frame.
///
/// Wrong answer: a fade that takes in what is moved under it by the
/// children it brings, and not by its popups.
#[test]
fn a_dropdown_moved_under_a_fade_brings_its_popup() {
    let mut app = app();
    let (screens, dropdowns) = two_screens(&mut app, true);
    let (_, options) = popup(&mut app, dropdowns[1]);
    app.world_mut().entity_mut(screens[0]).insert(FADE);
    app.update();
    app.world_mut()
        .entity_mut(dropdowns[1])
        .insert(ChildOf(screens[0]));
    app.update();
    assert!(
        options
            .iter()
            .all(|&e| app.world().get::<Pickable>(e) == Some(&Pickable::IGNORE))
    );
    assert!(options.iter().all(|&e| hidden(&app, e)));
}

/// Taking a screen's fade away puts its open popup back: drawn as before,
/// on the pointer and before screen readers.
///
/// Wrong answer: a popup the fade takes in and never lets go of, since no
/// node around it, as the hierarchy has it, had the fade.
#[test]
fn a_popup_comes_back_when_its_screens_fade_is_taken_away() {
    let mut app = app();
    let (screens, dropdowns) = two_screens(&mut app, true);
    let (frame, options) = popup(&mut app, dropdowns[0]);
    let before = fill(&app, frame);
    app.world_mut().entity_mut(screens[0]).insert(FADE);
    frames(&mut app, 20);
    app.world_mut().entity_mut(screens[0]).remove::<FadeOut>();
    app.update();
    assert_eq!(fill(&app, frame), before);
    for &e in &options {
        assert_ne!(app.world().get::<Pickable>(e), Some(&Pickable::IGNORE));
        assert!(!hidden(&app, e));
    }
}

/// A screen that fades and is despawned takes its dropdown's open popup
/// with it.
///
/// Wrong answer: a popup left over the window, lit, once the screen it
/// was opened on has gone.
#[test]
fn a_popup_goes_with_its_screen() {
    let mut app = app();
    let (screens, dropdowns) = two_screens(&mut app, true);
    let gone = layer(&mut app, dropdowns[0]).unwrap();
    app.world_mut()
        .entity_mut(screens[0])
        .insert(FadeOut::new(0.1, AfterFade::Despawn));
    frames(&mut app, 10);
    assert!(app.world().get_entity(gone).is_err());
    assert!(layer(&mut app, dropdowns[1]).is_some());
}

/// A game's Back leaves alone a dropdown open on a screen that is fading,
/// inert as it is: `OpenDropdowns` doesn't count it, and closes only the
/// one on the other screen.
///
/// Wrong answer: every open dropdown counted, so Back is spent closing a
/// popup the user can't reach, on a screen on its way out. Ruled out
/// against the other screen's dropdown, counted and closed.
#[test]
fn back_leaves_a_fading_screens_dropdown_alone() {
    let mut app = app();
    let (screens, dropdowns) = two_screens(&mut app, true);
    app.world_mut().entity_mut(screens[0]).insert(FADE);
    app.update();
    let open = |app: &App| dropdowns.map(|d| app.world().get::<Dropdown>(d).unwrap().open);
    let any = |app: &mut App| {
        app.world_mut()
            .run_system_once(|dropdowns: OpenDropdowns| dropdowns.any())
            .unwrap()
    };
    let close_all = |app: &mut App| {
        app.world_mut()
            .run_system_once(|mut dropdowns: OpenDropdowns| dropdowns.close_all())
            .unwrap()
    };
    assert!(any(&mut app));
    assert!(close_all(&mut app));
    assert_eq!(open(&app), [true, false]);
    assert!(!any(&mut app));
    assert!(!close_all(&mut app));
    assert_eq!(open(&app), [true, false]);
}
