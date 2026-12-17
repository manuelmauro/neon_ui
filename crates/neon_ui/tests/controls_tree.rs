//! The kit's controls under Bevy's real UI layout, in a 400 × 300 dp
//! window, as `insta` snapshots: each one's tree, where its parts are,
//! what a screen reader is told of them, which take the keyboard, and
//! which are on, off or disabled.

mod support;

use bevy::{
    ecs::world::EntityRef,
    input_focus::{FocusCause, InputFocus, InputFocusVisible},
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::Button,
};
use neon_ui::{
    NeonUiPlugin,
    controls::{
        Choice, ChoiceOption, NeonButton, NeonCheckbox, NeonChoice, NeonPager, NeonStepper,
        NeonTextButton, PagerLabel, StepperValue,
    },
    headless::{Pager, PagerStep, Stepper, StepperKey},
    skin,
};
use support::Line;

fn app() -> App {
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    support::load_fonts(&mut app);
    app
}

/// Spawns `scene` in a padded column across the window, runs a few
/// frames, and writes the tree of its first part.
fn tree_of(app: &mut App, scene: impl Scene) -> String {
    app.world_mut().commands().spawn_scene(bsn! {
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Start,
            padding: UiRect::all(px(16)),
        }
        Children [ @{scene} ]
    });
    for _ in 0..3 {
        app.update();
    }
    let world = app.world_mut();
    let root = world
        .query_filtered::<Entity, (With<Node>, Without<ChildOf>, Without<Camera>)>()
        .iter(world)
        .next()
        .unwrap();
    let widget = world.get::<Children>(root).unwrap()[0];
    support::tree(app, widget, &describe)
}

fn describe(app: &App, e: EntityRef) -> Option<Line> {
    let what = if e.contains::<NeonTextButton>() {
        "NeonTextButton".to_owned()
    } else if e.contains::<NeonButton>() {
        "NeonButton".to_owned()
    } else if e.contains::<NeonCheckbox>() {
        "NeonCheckbox".to_owned()
    } else if e.contains::<NeonChoice>() {
        "NeonChoice".to_owned()
    } else if let Some(option) = e.get::<ChoiceOption>() {
        format!("ChoiceOption {}", option.0)
    } else if let Some(pager) = e.get::<Pager>() {
        format!("NeonPager page {} of {}", pager.page, pager.pages)
    } else if let Some(stepper) = e.get::<Stepper>() {
        format!(
            "NeonStepper {} in {}..={}",
            stepper.value, stepper.min, stepper.max
        )
    } else if let Some(step) = e.get::<PagerStep>() {
        format!("PagerStep::{step:?}")
    } else if let Some(key) = e.get::<StepperKey>() {
        format!("StepperKey::{key:?}")
    } else if e.contains::<PagerLabel>() {
        format!("PagerLabel {}", support::kind(e))
    } else if e.contains::<StepperValue>() {
        format!("StepperValue {}", support::kind(e))
    } else {
        support::kind(e)
    };
    Some(Line {
        what,
        notes: support::notes(app, e),
    })
}

/// A text button, a disabled one, and one with a caption of its own.
#[test]
fn buttons() {
    let mut app = app();
    let mut out = tree_of(&mut app, bsn! { @NeonTextButton { @label: "PLAY" } });
    let mut app = self::app();
    out.push_str(&tree_of(
        &mut app,
        bsn! { @NeonTextButton { @label: "LOCKED", @skin: skin::ROW_ACCENT } InteractionDisabled },
    ));
    let mut app = self::app();
    let caption = bsn_list! { Node { width: px(24), height: px(24) } };
    out.push_str(&tree_of(
        &mut app,
        bsn! { @NeonButton { @skin: skin::KEY, @caption: caption } },
    ));
    insta::assert_snapshot!(out);
}

/// A checkbox on and one off.
#[test]
fn checkboxes() {
    let mut app = app();
    let mut out = tree_of(
        &mut app,
        bsn! { @NeonCheckbox { @label: "SOUND", @checked: true } },
    );
    let mut app = self::app();
    out.push_str(&tree_of(
        &mut app,
        bsn! { @NeonCheckbox { @label: "MUSIC" } },
    ));
    insta::assert_snapshot!(out);
}

/// A choice of three side by side, the second chosen; the same stacked;
/// and the same locked. Side by side, the options are as wide as each
/// other, and as the widest label.
#[test]
fn choices() {
    let options = || vec!["EASY".to_owned(), "NORMAL".to_owned(), "HARD".to_owned()];
    let mut app = app();
    let mut out = tree_of(
        &mut app,
        bsn! { @NeonChoice { @options: {options()} } Choice { selected: 1 } },
    );
    support::options_hold_their_labels(&mut app);
    let mut app = self::app();
    out.push_str(&tree_of(
        &mut app,
        bsn! {
            @NeonChoice { @options: {options()}, @stacked: true }
            Choice { selected: 1 }
            Node { width: px(300) }
        },
    ));
    let mut app = self::app();
    out.push_str(&tree_of(
        &mut app,
        bsn! { @NeonChoice { @options: {options()} } Choice { selected: 1, disabled: true } },
    ));
    insta::assert_snapshot!(out);
}

/// A pager on its first page of three, and a stepper at its least value:
/// which steps and keys are on.
#[test]
fn pager_and_stepper_at_their_first() {
    let mut app = app();
    let mut out = tree_of(&mut app, bsn! { @NeonPager Pager { pages: 3 } });
    let mut app = self::app();
    out.push_str(&tree_of(
        &mut app,
        bsn! { @NeonStepper { @suffix: "-BACK" } Stepper { value: 1, min: 1, max: 9 } },
    ));
    insta::assert_snapshot!(out);
}

/// After keyboard navigation onto a button, its focus ring shows; the
/// pointer hides it again.
#[test]
fn the_focus_ring_shows_after_the_keyboard() {
    let mut app = app();
    tree_of(&mut app, bsn! { @NeonTextButton { @label: "PLAY" } });
    let button = ui_testkit::one::<Button>(&mut app);
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(button, FocusCause::Navigated);
    app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
    // Focus looks like hover: the button eases to its nudge.
    for _ in 0..30 {
        app.update();
    }
    let mut out = format!("keyboard:\n{}", support::tree(&app, button, &describe));
    app.world_mut().resource_mut::<InputFocusVisible>().0 = false;
    for _ in 0..30 {
        app.update();
    }
    out.push_str(&format!(
        "pointer:\n{}",
        support::tree(&app, button, &describe)
    ));
    insta::assert_snapshot!(out);
}
