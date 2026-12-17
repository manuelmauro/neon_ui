//! What the snapshot tests share, over `ui_testkit`'s apps on a fixed 60 fps
//! clock and scripted drags: the kit's own apps, per-frame tables sampled
//! down to the rows that matter, and one-line-an-entity trees of what layout
//! made of a widget.
//!
//! Every snapshot is plain text, written the same each run: numbers to a
//! fixed precision (never "-0"), no entity ids, no `Debug` dumps. Review a
//! changed one with `just snapshots` (needs `cargo-insta`).

// Each test crate uses some of this.
#![allow(dead_code)]

use std::fmt::Write;

use bevy::{
    a11y::AccessibilityNode,
    ecs::world::EntityRef,
    input_focus::{
        InputFocus,
        tab_navigation::{TabGroup, TabIndex},
    },
    picking::Pickable,
    prelude::*,
    scene::ScenePlugin,
    ui::{Checked, InteractionDisabled, Pressed},
};
use ui_testkit::{headless_app, load_faces, rect};

/// `x` to `places` decimals, without a "-0".
pub fn fixed(x: f32, places: usize) -> String {
    let s = format!("{x:.places$}");
    if s.trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.')
    {
        s.trim_start_matches('-').to_owned()
    } else {
        s
    }
}

/// A colour as `#rrggbbaa`, in sRGB.
pub fn hex(color: Color) -> String {
    let [r, g, b, a] = color.to_srgba().to_u8_array();
    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
}

/// A headless app with the kit and Bevy's headless widgets, its scenes
/// spawned but nothing laid out; its labels hold handles to fonts it never
/// loads.
pub fn kit_app() -> App {
    let mut app = headless_app();
    app.add_plugins((
        AssetPlugin::default(),
        ScenePlugin,
        bevy::ui_widgets::ButtonPlugin,
        bevy::ui_widgets::CheckboxPlugin,
        bevy::ui_widgets::RadioGroupPlugin,
        neon_ui::NeonUiPlugin,
    ))
    .init_asset::<Font>()
    .add_message::<bevy::input::touch::TouchInput>();
    app
}

/// Loads the kit's two faces: see [`load_faces`].
pub fn load_fonts(app: &mut App) {
    load_faces(app, [neon_ui::theme::FONT, neon_ui::theme::FONT_DISPLAY]);
}

/// Asserts every side-by-side option of each choice holds its label, and
/// the options of a choice are as wide as each other.
pub fn options_hold_their_labels(app: &mut App) {
    let options: Vec<(Entity, Entity)> = app
        .world_mut()
        .query_filtered::<(Entity, &ChildOf), With<neon_ui::controls::ChoiceOption>>()
        .iter(app.world())
        .map(|(option, parent)| (option, parent.parent()))
        .collect();
    for &(option, choice) in &options {
        let outer = rect(app, option);
        for &label in app.world().get::<Children>(option).into_iter().flatten() {
            if app.world().get::<Text>(label).is_none() {
                continue;
            }
            let inner = rect(app, label);
            assert!(
                inner.min.x >= outer.min.x - 0.5 && inner.max.x <= outer.max.x + 0.5,
                "a label {inner:?} spills out of its option {outer:?}"
            );
        }
        let first = options.iter().find(|(_, c)| *c == choice).unwrap().0;
        let width = rect(app, first).width();
        let stacked = rect(app, first).min.x == outer.min.x && first != option;
        assert!(
            stacked || (outer.width() - width).abs() <= 1.0,
            "options of a choice {width} and {} wide",
            outer.width()
        );
    }
}

/// How a column of a table lines its values up.
#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Right,
}

/// A column of a table: its title, width and alignment. The title is
/// lined up as its values are.
#[derive(Clone, Copy)]
pub struct Column(pub &'static str, pub usize, pub Align);

/// A frame of a trace: its values, one a column, and what may not be
/// sampled out.
pub struct Row {
    pub frame: usize,
    pub cells: Vec<String>,
    /// What a sampled-out row may not hide: a row whose key differs from
    /// the row before is always written (a change of phase, page, ...).
    pub key: String,
    /// The frame's input, if any: the first and last frames of a run of
    /// the same input are always written.
    pub input: String,
}

/// The rows as a table: a row each `every` frames, and every row whose
/// key changed, the first and last of each run of an input, and the last.
/// Rows left out are counted in a "... n frame(s)" line.
pub fn table(columns: &[Column], rows: &[Row], every: usize) -> String {
    let line = |cells: &mut dyn Iterator<Item = &str>| {
        let mut out = String::new();
        for (i, (cell, &Column(_, width, align))) in cells.zip(columns).enumerate() {
            if i > 0 {
                out.push_str(" | ");
            }
            let last = i + 1 == columns.len();
            match align {
                Align::Left if last => out.push_str(cell),
                Align::Left => write!(out, "{cell:<width$}").unwrap(),
                Align::Right => write!(out, "{cell:>width$}").unwrap(),
            }
        }
        out
    };
    let mut out = String::new();
    writeln!(
        out,
        "{}",
        line(&mut columns.iter().map(|Column(title, ..)| *title))
    )
    .unwrap();
    let mut skipped = 0;
    for (i, row) in rows.iter().enumerate() {
        let changed = i == 0 || rows[i - 1].key != row.key;
        let last = i + 1 == rows.len();
        // A run of the same input: only its first and last are events.
        let event = !row.input.is_empty()
            && (i == 0
                || rows[i - 1].input != row.input
                || rows.get(i + 1).is_none_or(|next| next.input != row.input));
        if !(changed || last || event || row.frame % every == 0) {
            skipped += 1;
            continue;
        }
        if skipped > 0 {
            writeln!(out, "  ... {skipped} frame(s)").unwrap();
            skipped = 0;
        }
        writeln!(out, "{}", line(&mut row.cells.iter().map(String::as_str))).unwrap();
    }
    out
}

/// What a line of a [`tree`] says of an entity: what it is, and notes on
/// it.
pub struct Line {
    pub what: String,
    pub notes: Vec<String>,
}

/// The tree under `root`, one entity a line, indented by depth: what
/// `describe` says it is, where layout put it (in dp, rounded), and its
/// notes. `describe` returning `None` leaves the entity and everything
/// under it out. No entity ids, so it reads the same each run.
pub fn tree(app: &App, root: Entity, describe: &dyn Fn(&App, EntityRef) -> Option<Line>) -> String {
    fn walk(
        app: &App,
        entity: Entity,
        depth: usize,
        describe: &dyn Fn(&App, EntityRef) -> Option<Line>,
        out: &mut String,
    ) {
        let e = app.world().entity(entity);
        let Some(Line { what, notes }) = describe(app, e) else {
            return;
        };
        let at = rect(app, entity);
        writeln!(
            out,
            "{:indent$}{what} @ ({}, {}) {}x{}{}{}",
            "",
            fixed(at.min.x.round(), 0),
            fixed(at.min.y.round(), 0),
            fixed(at.width().round(), 0),
            fixed(at.height().round(), 0),
            if notes.is_empty() { "" } else { ": " },
            notes.join(", "),
            indent = depth * 2,
        )
        .unwrap();
        for &child in e.get::<Children>().into_iter().flatten() {
            walk(app, child, depth + 1, describe, out);
        }
    }
    let mut out = String::new();
    walk(app, root, 0, describe, &mut out);
    out
}

/// What an entity is, as far as Bevy's own parts tell: a text, or a node.
pub fn kind(e: EntityRef) -> String {
    if let Some(text) = e.get::<Text>() {
        format!("Text {:?}", text.0)
    } else {
        "Node".to_owned()
    }
}

/// The notes Bevy's own parts give an entity, as a player or a screen
/// reader meets it: its role and states, whether it shows, takes the
/// pointer and the keyboard, and has the focus (and its ring).
pub fn notes(app: &App, e: EntityRef) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(node) = e.get::<AccessibilityNode>() {
        let mut role = format!("{:?}", node.role());
        if let Some(expanded) = node.is_expanded() {
            role.push_str(if expanded { " expanded" } else { " collapsed" });
        }
        if node.is_selected() == Some(true) {
            role.push_str(" selected");
        }
        if let Some(label) = node.label() {
            write!(role, " {label:?}").unwrap();
        }
        if let Some(value) = node.value() {
            write!(role, " = {value:?}").unwrap();
        }
        notes.push(format!("[{role}]"));
    }
    if e.get::<Visibility>() == Some(&Visibility::Hidden) {
        notes.push("hidden".to_owned());
    }
    if e.get::<Node>()
        .is_some_and(|node| node.display == Display::None)
    {
        notes.push("display none".to_owned());
    }
    if e.get::<Pickable>() == Some(&Pickable::IGNORE) {
        notes.push("no pointer".to_owned());
    }
    if let Some(index) = e.get::<TabIndex>() {
        notes.push(format!("tab {}", index.0));
    }
    if let Some(group) = e.get::<TabGroup>() {
        notes.push(if group.modal {
            format!("tab group {} modal", group.order)
        } else {
            format!("tab group {}", group.order)
        });
    }
    if e.contains::<InteractionDisabled>() {
        notes.push("disabled".to_owned());
    }
    if e.contains::<Checked>() {
        notes.push("checked".to_owned());
    }
    if e.contains::<Pressed>() {
        notes.push("pressed".to_owned());
    }
    if app.world().resource::<InputFocus>().get() == Some(e.id()) {
        notes.push("focused".to_owned());
    }
    if e.contains::<Outline>() {
        notes.push("ring".to_owned());
    }
    notes
}
