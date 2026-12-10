//! The headless parts, driven by plain Bevy buttons with no neon look and
//! only [`HeadlessPlugin`]: the behaviour must not lean on the kit's theme
//! or skins.

use bevy::{
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button, ValueChange},
};
use neon_ui::headless::{
    HeadlessPlugin, PageChanged, Pager, PagerStep, Stepper, StepperKey, stepper_self_update,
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
