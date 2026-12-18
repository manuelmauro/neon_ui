//! When the kits' systems run: the [`UiPhase`]s of a frame.
//!
//! Every system of every kit is in exactly one phase, and the kits order
//! phases, not pairs of systems. What a system reads and writes decides
//! its phase:
//!
//! - before layout, write only layout inputs; after it, only what is drawn;
//! - a pass that needs the last word goes at a schedule boundary;
//! - each field has one owner, which writes it only on a real change;
//! - invariants are kept in structure (relationships, required components,
//!   children), not patched up by systems.
//!
//! A game orders its own systems against the phases: a system that sets a
//! carousel's page or a dropdown from code, to move this frame, goes
//! before [`UiPhase::Behaviour`]; one that colours nodes in `Last` goes
//! before [`UiPhase::FinalPaint`].

use bevy::{
    a11y::AccessibilitySystems, camera::visibility::VisibilitySystems, input::InputSystems,
    input_focus::InputFocusSystems, picking::PickingSystems, prelude::*, ui::UiSystems,
    ui_widgets::MenuFocusSystem,
};

/// The phases of a frame the kits' systems run in, in the order they run.
/// Layout (Bevy's [`UiSystems::Layout`]) comes between
/// [`FocusRings`](UiPhase::FocusRings) and [`AfterLayout`](UiPhase::AfterLayout), and
/// render extraction after [`FinalPaint`](UiPhase::FinalPaint).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UiPhase {
    /// In `PreUpdate`, before Bevy's picking and focus dispatch send this
    /// frame's pointer events and keys, whose observers read kit state:
    /// lost drags and swipes are forgotten, focus under a fade is let go,
    /// and controls in a scroll are set to activate on a tap.
    Ready,
    /// In `PreUpdate`, after picking and focus dispatch: what they and the
    /// window sent is read into kit state. Drags and swipes end, flings
    /// are caught, the window's size class is followed.
    Input,
    /// In `Update`: kit widgets and their headless parts agree, and the
    /// parts check and lock what they say (`Checked`,
    /// `InteractionDisabled`), which the states follow.
    Parts,
    /// In `Update`: quick taps settle, and every
    /// [`VisualState`](crate::interaction::VisualState) is worked out.
    VisualStates,
    /// In `Update`: what widgets do. Popups open and close, carousels
    /// move, scrolls fling, fades tick, labels and displays show their
    /// values.
    Behaviour,
    /// Last in `Update`: how widgets show what they now are. Skins ease,
    /// content is painted, the palette's shared parts are lit, and
    /// controls are named to screen readers.
    Looks,
    /// In `PostUpdate`, before the UI is prepared and visibility
    /// propagated: the tree and layout inputs. Nodes are spawned,
    /// despawned and reparented, skins dressed, pages and popups placed
    /// (from the last layout), the text scale and the safe area applied.
    Structure,
    /// In `PostUpdate`, after Bevy's menus put focus on what they open and
    /// before the frame's focus events and layout: focus under a fade is
    /// let go, and focus rings (outlines, which layout reads) are drawn.
    FocusRings,
    /// In `PostUpdate`, after layout and before the accessibility tree is
    /// built: writes only for drawing, past layout's change detection.
    /// Pattern layers are cut and fitted to their nodes, and a faded node
    /// is hidden again from screen readers.
    AfterLayout,
    /// In `Last`: the fades, which hold back a node's `Pickable`, dim its
    /// colours and put back what no fade covers any more, after everything
    /// `Update` and `PostUpdate` spawn, move or colour: what a fade dims is
    /// dimmed in the frame that draws it, however late in it a node came
    /// under the fade or was given a colour. Bevy's UI and text read those
    /// colours only to draw them, so dimming them last costs no frame. A
    /// system that reads one under a fade after `Update`, as bevy_feathers'
    /// themed icons read their `TextColor` in `PostUpdate`, gets it as it
    /// stands then: as the fade dimmed it the frame before, or undimmed if
    /// it was written since.
    FinalPaint,
}

/// Configures the phases. Every public plugin of headless_ui adds it, so
/// any of them alone has its systems' phases ordered; added more than
/// once, it configures once.
pub(crate) struct PhasesPlugin;

impl Plugin for PhasesPlugin {
    fn build(&self, app: &mut App) {
        use UiPhase::*;
        app.configure_sets(
            PreUpdate,
            (
                Ready
                    .after(InputSystems)
                    .before(PickingSystems::Hover)
                    .before(InputFocusSystems::Dispatch),
                Input
                    .after(PickingSystems::Last)
                    .after(InputFocusSystems::Dispatch),
            )
                .chain(),
        )
        .configure_sets(Update, (Parts, VisualStates, Behaviour, Looks).chain())
        .configure_sets(
            PostUpdate,
            (
                Structure
                    .before(UiSystems::Prepare)
                    .before(VisibilitySystems::VisibilityPropagate),
                FocusRings
                    .after(MenuFocusSystem)
                    .before(InputFocusSystems::FocusChangeEvents)
                    .before(UiSystems::Layout),
                AfterLayout
                    .after(UiSystems::Layout)
                    .before(AccessibilitySystems::Update),
            )
                .chain(),
        )
        .configure_sets(Last, FinalPaint);
    }
}

/// Adds [`PhasesPlugin`] unless it is in already.
pub(crate) fn add_phases(app: &mut App) {
    if !app.is_plugin_added::<PhasesPlugin>() {
        app.add_plugins(PhasesPlugin);
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::schedule::ScheduleLabel;

    use super::*;
    use crate::HeadlessUiPlugin;

    #[derive(Resource, Default)]
    struct Ran(Vec<&'static str>);

    fn probe(app: &mut App, schedule: impl ScheduleLabel, set: impl SystemSet, name: &'static str) {
        app.add_systems(
            schedule,
            (move |mut ran: ResMut<Ran>| ran.0.push(name)).in_set(set),
        );
    }

    /// The phases run in their order, each where it is placed against
    /// Bevy's sets, in an app with the kit and Bevy's input, picking,
    /// focus, widgets and UI.
    ///
    /// Wrong answer: phases chained among themselves but not placed
    /// against Bevy (`Ready` after picking, `FocusRings` before the menus, or
    /// `AfterLayout` before layout). Ruled out by: a probe in each Bevy set
    /// the phases are placed against, beside one in each phase.
    #[test]
    fn the_phases_run_in_order_where_they_are_placed() {
        use UiPhase::*;
        let mut app = ui_testkit::layout_app(400, 800, HeadlessUiPlugin);
        app.init_resource::<Ran>();
        probe(&mut app, PreUpdate, InputSystems, "input systems");
        probe(&mut app, PreUpdate, Ready, "Ready");
        probe(&mut app, PreUpdate, PickingSystems::Hover, "picking hover");
        probe(&mut app, PreUpdate, PickingSystems::Last, "picking last");
        probe(&mut app, PreUpdate, InputFocusSystems::Dispatch, "dispatch");
        probe(&mut app, PreUpdate, Input, "Input");
        probe(&mut app, Update, Parts, "Parts");
        probe(&mut app, Update, VisualStates, "VisualStates");
        probe(&mut app, Update, Behaviour, "Behaviour");
        probe(&mut app, Update, Looks, "Looks");
        probe(&mut app, PostUpdate, Structure, "Structure");
        probe(&mut app, PostUpdate, UiSystems::Prepare, "prepare");
        let propagate = VisibilitySystems::VisibilityPropagate;
        probe(&mut app, PostUpdate, propagate, "visibility");
        probe(&mut app, PostUpdate, MenuFocusSystem, "menu focus");
        probe(&mut app, PostUpdate, FocusRings, "FocusRings");
        let events = InputFocusSystems::FocusChangeEvents;
        probe(&mut app, PostUpdate, events, "focus events");
        probe(&mut app, PostUpdate, UiSystems::Layout, "layout");
        probe(&mut app, PostUpdate, AfterLayout, "AfterLayout");
        probe(&mut app, PostUpdate, AccessibilitySystems::Update, "a11y");
        probe(&mut app, Last, FinalPaint, "FinalPaint");
        app.update();
        let ran = &app.world().resource::<Ran>().0;
        let at = |name: &str| {
            ran.iter()
                .position(|&r| r == name)
                .unwrap_or_else(|| panic!("{name} didn't run: {ran:?}"))
        };
        let phases = [
            "Ready",
            "Input",
            "Parts",
            "VisualStates",
            "Behaviour",
            "Looks",
            "Structure",
            "FocusRings",
            "AfterLayout",
            "FinalPaint",
        ];
        for pair in phases.windows(2) {
            assert!(at(pair[0]) < at(pair[1]), "{pair:?} in {ran:?}");
        }
        for (before, after) in [
            ("input systems", "Ready"),
            ("Ready", "picking hover"),
            ("Ready", "dispatch"),
            ("picking last", "Input"),
            ("dispatch", "Input"),
            ("Structure", "prepare"),
            ("Structure", "visibility"),
            ("menu focus", "FocusRings"),
            ("FocusRings", "focus events"),
            ("FocusRings", "layout"),
            ("layout", "AfterLayout"),
            ("AfterLayout", "a11y"),
        ] {
            assert!(at(before) < at(after), "{before} before {after} in {ran:?}");
        }
    }
}
