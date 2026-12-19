//! A [`NeonDropdown`] under Bevy's real UI layout, in a 400 × 300 dp
//! window, as `insta` snapshots: its tree closed and open (where each
//! part is, its role to a screen reader, what takes the focus), and the
//! frames it takes its popup to open, placed and shown.

mod support;

use bevy::{input_focus::InputFocus, picking::Pickable, prelude::*, ui_widgets::Activate};
use neon_ui::{
    NeonUiPlugin,
    controls::{DropdownChevron, DropdownLabel, NeonDropdown},
    headless::{DropdownList, DropdownOption, DropdownPopup, SelectedOption},
    popup::PopupOf,
};
use support::{Align::*, Column, Line, Row, fixed};

fn app() -> App {
    let mut app = ui_testkit::layout_app(400, 300, NeonUiPlugin);
    support::load_fonts(&mut app);
    app
}

/// A screen with a dropdown of `options` options, the second chosen, `top`
/// dp down.
fn screen(app: &mut App, options: usize, top: f32) -> Entity {
    let options: Vec<String> = (0..options).map(|i| format!("OPTION {i}")).collect();
    app.world_mut().commands().spawn_scene(bsn! {
        Node {
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            padding: UiRect::axes(px(20), px(top)),
        }
        Children [
            @NeonDropdown { @options: {options} }
            NeonDropdown { selected: 1 }
            Node { width: px(200) }
        ]
    });
    for _ in 0..3 {
        app.update();
    }
    ui_testkit::one::<NeonDropdown>(app)
}

fn describe(app: &App, e: bevy::ecs::world::EntityRef) -> Option<Line> {
    let what = if e.contains::<NeonDropdown>() {
        "NeonDropdown".to_owned()
    } else if e.contains::<DropdownLabel>() {
        format!("Label {}", support::kind(e))
    } else if e.contains::<DropdownChevron>() {
        "Chevron".to_owned()
    } else if e.contains::<PopupOf>() {
        "PopupLayer".to_owned()
    } else if e.contains::<DropdownPopup>() {
        "Popup".to_owned()
    } else if e.contains::<DropdownList>() {
        "List".to_owned()
    } else if let Some(option) = e.get::<DropdownOption>() {
        format!("Option {}", option.0)
    } else {
        support::kind(e)
    };
    let mut notes = support::notes(app, e);
    if e.contains::<SelectedOption>() {
        notes.push("selected".to_owned());
    }
    if let Some(position) = e.get::<ScrollPosition>()
        && position.y != 0.0
    {
        notes.push(format!("scrolled {}", fixed(position.y, 0)));
    }
    // Pickable blocks presses below but takes none itself: the popup's
    // safe area lets presses through to the layer.
    if let Some(pickable) = e.get::<Pickable>()
        && *pickable != Pickable::IGNORE
        && !pickable.should_block_lower
    {
        notes.push("presses go through".to_owned());
    }
    Some(Line { what, notes })
}

/// Closed, then open on its chosen option (under it, with room to
/// spare): every part, where it is, and what a screen reader is told.
#[test]
fn the_dropdown_closed_and_open() {
    let mut app = app();
    let dropdown = screen(&mut app, 4, 40.0);
    let mut out = format!("closed:\n{}", support::tree(&app, dropdown, &describe));
    app.world_mut().trigger(Activate { entity: dropdown });
    for _ in 0..6 {
        app.update();
    }
    let layer = ui_testkit::one::<PopupOf>(&mut app);
    out.push_str(&format!(
        "\nopen:\n{}{}",
        support::tree(&app, dropdown, &describe),
        support::tree(&app, layer, &describe)
    ));
    insta::assert_snapshot!(out);
}

/// A popup too tall for the room under its dropdown opens over it, or on
/// the side with more room, scrolled to its choice: here, 10 options for
/// a dropdown low on the screen.
#[test]
fn a_tall_popup_low_on_the_screen() {
    let mut app = app();
    let dropdown = screen(&mut app, 10, 180.0);
    app.world_mut().trigger(Activate { entity: dropdown });
    for _ in 0..6 {
        app.update();
    }
    let layer = ui_testkit::one::<PopupOf>(&mut app);
    let popup = ui_testkit::one::<DropdownPopup>(&mut app);
    // Only the frame and its list, not every row.
    let shallow = |app: &App, e: bevy::ecs::world::EntityRef| {
        let line = describe(app, e)?;
        let parent = e.get::<ChildOf>().map(|c| c.parent());
        let row = e.contains::<DropdownOption>();
        let under_row = parent.is_some_and(|p| app.world().get::<DropdownOption>(p).is_some());
        (!under_row && (!row || e.contains::<SelectedOption>() || e.id() == popup)).then_some(line)
    };
    insta::assert_snapshot!(format!(
        "{}{}",
        support::tree(&app, dropdown, &describe),
        support::tree(&app, layer, &shallow)
    ));
}

const COLUMNS: [Column; 6] = [
    Column("frame", 5, Right),
    Column("input", 8, Left),
    Column("layer", 6, Left),
    Column("popup", 25, Left),
    Column("scroll", 6, Right),
    Column("focus", 0, Left),
];

/// Frame by frame from the tap that opens it: when the popup is spawned,
/// placed, laid out where it goes, scrolled to its choice and shown (drawn:
/// its visibility as Bevy propagated it that frame, which is what is
/// drawn), and where the focus is; then a tap on the dropdown again
/// closes it.
#[test]
fn the_popup_opens_frame_by_frame() {
    let mut app = app();
    let dropdown = screen(&mut app, 10, 180.0);
    let mut rows = Vec::new();
    for frame in 1..=10 {
        let input = match frame {
            1 | 8 => {
                app.world_mut().trigger(Activate { entity: dropdown });
                "tap"
            }
            _ => "",
        };
        app.update();
        let world = app.world_mut();
        let layer = world
            .query_filtered::<&Visibility, With<PopupOf>>()
            .iter(world)
            .next()
            .map_or("-", |v| {
                if *v == Visibility::Hidden {
                    "hidden"
                } else {
                    "shown"
                }
            });
        let popup = world
            .query_filtered::<(Entity, &InheritedVisibility, &ScrollPosition), With<DropdownPopup>>(
            )
            .iter(world)
            .next()
            .map(|(e, v, s)| (e, v.get(), s.y));
        let (popup, scroll) = match popup {
            None => ("-".to_owned(), "-".to_owned()),
            Some((e, drawn, y)) => {
                let at = ui_testkit::rect(&app, e);
                let shown = if drawn { "shown" } else { "hidden" };
                (
                    format!(
                        "{shown} @ {},{} {}x{}",
                        fixed(at.min.x, 0),
                        fixed(at.min.y, 0),
                        fixed(at.width(), 0),
                        fixed(at.height(), 0)
                    ),
                    fixed(y, 0),
                )
            }
        };
        let world = app.world_mut();
        let focused = world.resource::<InputFocus>().get();
        let focus = match focused {
            None => "-".to_owned(),
            Some(e) if e == dropdown => "dropdown".to_owned(),
            Some(e) => world
                .get::<DropdownOption>(e)
                .map_or("other".to_owned(), |o| format!("option {}", o.0)),
        };
        let cells = vec![
            frame.to_string(),
            input.to_owned(),
            layer.to_owned(),
            popup,
            scroll,
            focus,
        ];
        rows.push(Row {
            frame,
            key: cells[2..].join(" "),
            cells,
            input: input.to_owned(),
        });
    }
    insta::assert_snapshot!(support::table(&COLUMNS, &rows, 1));
}
