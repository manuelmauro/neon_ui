//! The kit's containers under Bevy's real UI layout, in a 400 × 300 dp
//! window, as `insta` snapshots: a modal over a screen, and settings
//! with their controls, narrow and wide.

mod support;

use bevy::{
    ecs::world::EntityRef,
    prelude::*,
    ui_widgets::{ModalDialog, ModalDialogBarrier},
};
use neon_ui::{
    NeonUiPlugin,
    containers::{self, NeonCallout, NeonHeader, NeonModal, NeonSetting},
    controls::{Choice, ChoiceOption, NeonChoice, NeonTextButton},
    theme,
};
use support::Line;

fn app() -> App {
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    support::load_fonts(&mut app);
    app
}

fn describe(app: &App, e: EntityRef) -> Option<Line> {
    let what = if e.contains::<NeonModal>() {
        "NeonModal".to_owned()
    } else if e.contains::<ModalDialog>() {
        "ModalDialog".to_owned()
    } else if e.contains::<NeonHeader>() {
        "NeonHeader".to_owned()
    } else if e.contains::<NeonCallout>() {
        "NeonCallout".to_owned()
    } else if e.contains::<NeonSetting>() {
        "NeonSetting".to_owned()
    } else if e.contains::<NeonChoice>() {
        "NeonChoice".to_owned()
    } else if let Some(option) = e.get::<ChoiceOption>() {
        format!("ChoiceOption {}", option.0)
    } else if e.contains::<NeonTextButton>() {
        "NeonTextButton".to_owned()
    } else {
        support::kind(e)
    };
    let mut notes = support::notes(app, e);
    if e.contains::<ModalDialogBarrier>() {
        notes.push("barrier".to_owned());
    }
    if let Some(z) = e.get::<GlobalZIndex>() {
        notes.push(format!("z {}", z.0));
    }
    Some(Line { what, notes })
}

/// A screen with a header and a callout, and a modal over it with a
/// button: where the panel goes, and what takes the keyboard.
#[test]
fn a_modal_over_a_screen() {
    let mut app = app();
    let aside = bsn_list! { @theme::caption("LAST 9") };
    let callout = bsn_list! { @theme::text("Saved.", theme::FONT_SM, theme::Tint::TEXT) };
    app.world_mut().commands().spawn_scene(bsn! {
        @containers::screen_root()
        Children [
            @NeonHeader { @title: "PROGRESS", @aside: aside }
            --
            @NeonCallout { @contents: callout }
        ]
    });
    let contents = bsn_list! { @NeonTextButton { @label: "RESUME" } };
    app.world_mut().commands().spawn_scene(bsn! {
        @NeonModal { @contents: contents, @width: px(300) }
    });
    for _ in 0..3 {
        app.update();
    }
    let world = app.world_mut();
    let mut roots: Vec<Entity> = world
        .query_filtered::<Entity, (With<Node>, Without<ChildOf>)>()
        .iter(world)
        .collect();
    roots.sort();
    let out: String = roots
        .into_iter()
        .map(|root| support::tree(&app, root, &describe))
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!(out);
}

/// A setting whose control is a choice, narrow (the control beside the
/// words) and wide (under them): how wide the options are against their
/// labels.
#[test]
fn settings_narrow_and_wide() {
    let mut out = String::new();
    for wide in [false, true] {
        let mut app = app();
        let control = bsn_list! {
            @NeonChoice { @options: vec!["SLOW".into(), "NORMAL".into(), "FAST".into()] }
            Choice { selected: 1 }
        };
        app.world_mut().commands().spawn_scene(bsn! {
            Node { width: percent(100), flex_direction: FlexDirection::Column, padding: UiRect::all(px(16)) }
            Children [
                @NeonSetting {
                    @title: "Pace",
                    @description: "How fast the letters come.",
                    @control: control,
                    @wide: wide,
                }
            ]
        });
        for _ in 0..3 {
            app.update();
        }
        support::options_hold_their_labels(&mut app);
        let setting = ui_testkit::one::<NeonSetting>(&mut app);
        out.push_str(if wide { "\nwide:\n" } else { "narrow:\n" });
        out.push_str(&support::tree(&app, setting, &describe));
    }
    insta::assert_snapshot!(out);
}

/// A screen is the window's height however tall its content, so what
/// overflows scrolls: on a desktop too, where no safe area pins the root.
///
/// Wrong answer: a root `percent(100)` tall in the flow. Bevy lays roots
/// out in a grid whose row grows with them, so that is the window's height
/// at least, and the scroll in it never overflows.
#[test]
fn a_screen_taller_than_the_window_scrolls() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @containers::screen_root()
        Children [
            @neon_ui::scroll::NeonScroll
            Node { flex_grow: 1., min_height: px(0) }
            Children [ Node { height: px(1000), flex_shrink: 0. } ]
        ]
    });
    ui_testkit::frames(&mut app, 3);
    let scroll = ui_testkit::one::<neon_ui::scroll::NeonScroll>(&mut app);
    let node = app.world().get::<ComputedNode>(scroll).unwrap();
    assert_eq!(
        ui_testkit::rect(&app, scroll),
        Rect::new(0.0, 0.0, 400.0, 300.0)
    );
    assert_eq!(node.content_size.y * node.inverse_scale_factor, 1000.0);
}
