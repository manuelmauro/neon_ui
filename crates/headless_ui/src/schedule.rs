//! When the kits' systems run: the [`UiPhase`]s of a frame.
//!
//! Every system of every kit is, in each schedule it runs in, in exactly
//! one phase, one of that schedule's (the release of focus under a fade
//! runs in two), and the kits order phases, not pairs of systems. What a
//! system reads and writes decides its phase:
//!
//! - nothing layout or visibility propagation reads is written after
//!   [`UiPhase::FocusRings`], except past change detection, as
//!   [`ImageRedraw`](crate::redraw::ImageRedraw) does, or to hold back
//!   what others wrote in [`UiPhase::BeforeLayout`]; after layout, write
//!   only what is drawn or read by the accessibility tree;
//! - a pass that needs the last word goes at a schedule boundary;
//! - each field has one owner, which writes it only on a real change;
//! - invariants are kept in structure (relationships, required components,
//!   children), not patched up by systems.
//!
//! A game orders its own systems against the phases. One that changes a
//! kit's widget from code (a carousel's page, a dropdown's choice, options
//! or open state, a control disabled) goes before [`UiPhase::Parts`], where
//! the kits' widgets and their headless parts take it up, so it shows in
//! that frame. One that reads what the kits did in the frame (a look, a
//! label, a [`ContentInk`](crate::paint::ContentInk)) goes after
//! [`UiPhase::Looks`]. One that spawns, despawns or moves a kit's widgets
//! or their parts in `PostUpdate` (a carousel's pages, a skinned widget)
//! goes before [`UiPhase::Structure`], where the kits take up the tree.
//! One that writes what layout reads in `PostUpdate`, a widget's
//! `Outline` among it, goes before Bevy's layout (`UiSystems::Layout`), as
//! Bevy has it. One that colours nodes in `Last`
//! goes before [`UiPhase::FinalPaint`]. A system ordered against none of them may run
//! on either side of any phase of its schedule, from frame to frame.

use bevy::{
    a11y::AccessibilitySystems,
    camera::visibility::VisibilitySystems,
    ecs::schedule::{InternedScheduleLabel, ScheduleLabel},
    input::InputSystems,
    input_focus::InputFocusSystems,
    picking::PickingSystems,
    prelude::*,
    ui::UiSystems,
    ui_widgets::MenuFocusSystem,
};

/// The phases of a frame the kits' systems run in, in the order they run.
/// Layout (Bevy's `ui_layout_system`) comes between
/// [`BeforeLayout`](UiPhase::BeforeLayout) and
/// [`AfterLayout`](UiPhase::AfterLayout), and render extraction after
/// [`FinalPaint`](UiPhase::FinalPaint).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UiPhase {
    /// In `PreUpdate`, before Bevy's picking and focus dispatch send this
    /// frame's pointer events and keys, whose observers read kit state,
    /// and before picking copies the hovered widget's cursor to the
    /// window (`PickingSystems::Last`): lost drags and swipes are
    /// forgotten, focus under a fade or on a carousel's page off the keys
    /// is let go, and the game's writes to a cursor held at "not allowed"
    /// (a widget that looks disabled) are held back.
    Ready,
    /// In `PreUpdate`, between picking's hover maps and the pointer events
    /// it sends from them (both in `PickingSystems::Hover`): what each
    /// pointer is about to press or lift on is known, and no observer has
    /// heard of it yet. A control another button than a pointer's primary
    /// is about to press or lift on is held off for the frame, so the
    /// event does nothing to it.
    Hovered,
    /// In `PreUpdate`, after picking and focus dispatch: what they and the
    /// window sent is read into kit state. Drags and swipes end, flings
    /// are caught, the window's size class is followed.
    Input,
    /// The kits' first phase in `Update`: kit widgets and their headless
    /// parts agree, and the parts check and lock what they say
    /// (`Checked`, `InteractionDisabled`), which the states follow. A
    /// game's change to a widget goes before it.
    Parts,
    /// In `Update`: quick taps settle, and every
    /// [`VisualState`](crate::interaction::VisualState) is worked out.
    VisualStates,
    /// In `Update`: what widgets do. Popups open and close, carousels
    /// move, scrolls fling, fades tick, labels and displays show their
    /// values.
    Behaviour,
    /// The kits' last phase in `Update`: how widgets show what they now
    /// are. Skins ease, content is painted, the palette's shared parts are
    /// lit, and controls are named to screen readers. Nothing orders it
    /// against a game's own `Update` systems: one that reads the looks
    /// goes after it.
    Looks,
    /// In `PostUpdate`, before the UI is prepared and stacked
    /// (`UiSystems::Stack`, which picking and drawing go by) and visibility
    /// propagated: the tree and layout inputs. Nodes are spawned,
    /// despawned and reparented, skins dressed, pages and popups placed
    /// (from the last layout), the text scale and the safe area applied.
    Structure,
    /// In `PostUpdate`, after Bevy's menus put focus on what they open and
    /// before the frame's focus events and layout: focus that can't stay
    /// where it is (under a fade, on a carousel's page off the keys) is let
    /// go, and then the focus rings (outlines, which layout reads) are
    /// drawn. Bevy's `menu_on_lose_focus` and tab lists'
    /// `update_tablist_derived_state` read the focus too, but are in no
    /// set this can be ordered against: they may see focus let go here a
    /// frame late.
    FocusRings,
    /// In `PostUpdate`, in Bevy's [`UiSystems::Layout`] just before layout
    /// reads the nodes (`ui_layout_system`), so after every system ordered
    /// before layout: the last word over what layout reads that the kit
    /// holds at a value. The game's writes to a focus ring's outline are
    /// held back, and the rings restyled.
    BeforeLayout,
    /// In `PostUpdate`, after layout and what Bevy works out from it
    /// (`UiSystems::PostLayout`: clipping, text, the accessibility nodes'
    /// labels and bounds), and before the accessibility tree is built:
    /// writes only for drawing or the accessibility tree, past layout's
    /// change detection, with the last word over Bevy's. Pattern layers are
    /// cut and fitted to their laid-out nodes, and a node held hidden from
    /// screen readers (marked
    /// [`HiddenFromScreenReaders`](crate::a11y::HiddenFromScreenReaders),
    /// under a fade, or on a carousel page off the keys) that someone
    /// showed is hidden again.
    AfterLayout,
    /// In `Last`: the focus rings held back from the game's writes made
    /// after layout, and the fades, which hold back a node's `Pickable`
    /// and its focus ring's `Outline`, dim its colours and put back what no fade
    /// covers any more, after everything `Update` and `PostUpdate`
    /// spawn, move or colour: what a fade dims is dimmed in the frame
    /// that draws it, however late in it a node came under the fade or was
    /// given a colour. Bevy's UI and text read those colours only to draw
    /// them, so dimming them last costs no frame. A
    /// system that reads one under a fade after `Update`, as bevy_feathers'
    /// themed icons read their `TextColor` in `PostUpdate`, gets it as it
    /// stands then: as the fade dimmed it the frame before, or undimmed if
    /// it was written since.
    FinalPaint,
}

impl UiPhase {
    /// Every phase, in the order they run.
    pub const ALL: [UiPhase; 12] = [
        UiPhase::Ready,
        UiPhase::Hovered,
        UiPhase::Input,
        UiPhase::Parts,
        UiPhase::VisualStates,
        UiPhase::Behaviour,
        UiPhase::Looks,
        UiPhase::Structure,
        UiPhase::FocusRings,
        UiPhase::BeforeLayout,
        UiPhase::AfterLayout,
        UiPhase::FinalPaint,
    ];

    /// The schedule the phase is configured in: in any other it orders
    /// nothing. A phase added here must go in [`UiPhase::ALL`] too.
    pub fn schedule(self) -> InternedScheduleLabel {
        use UiPhase::*;
        match self {
            Ready | Hovered | Input => PreUpdate.intern(),
            Parts | VisualStates | Behaviour | Looks => Update.intern(),
            Structure | FocusRings | BeforeLayout | AfterLayout => PostUpdate.intern(),
            FinalPaint => Last.intern(),
        }
    }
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
                    .before(PickingSystems::Last)
                    .before(InputFocusSystems::Dispatch),
                Hovered
                    .after(bevy::picking::hover::generate_hovermap)
                    .before(bevy::picking::events::pointer_events),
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
                // Bevy orders its UI stack, which picking and drawing go
                // by, against none of its other sets: before it, a node
                // spawned here is picked and drawn in this frame.
                Structure
                    .before(UiSystems::Prepare)
                    .before(UiSystems::Stack)
                    .before(VisibilitySystems::VisibilityPropagate),
                FocusRings
                    .after(MenuFocusSystem)
                    .before(InputFocusSystems::FocusChangeEvents)
                    .before(UiSystems::Layout),
                BeforeLayout
                    .in_set(UiSystems::Layout)
                    .before(bevy::ui::ui_layout_system),
                AfterLayout
                    .after(UiSystems::Layout)
                    .after(UiSystems::PostLayout)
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
    use bevy::ecs::{component::ComponentId, schedule::ScheduleLabel};

    use super::*;
    use crate::HeadlessUiPlugin;

    /// The probes in the order they ran: each by its pair, and whether it
    /// is the pair's later one.
    #[derive(Resource, Default)]
    struct Ran(Vec<(usize, bool)>);

    /// What the two probes of pair `N` both write: unless the schedule
    /// orders them, Bevy reports them as conflicting on it.
    #[derive(Resource, Default)]
    struct Pair<const N: usize>;

    fn probe<const N: usize, const LATER: bool>(_: ResMut<Pair<N>>, mut ran: ResMut<Ran>) {
        ran.0.push((N, LATER));
    }

    /// Puts a probe of pair `N` in `before` and one in `after`, both in
    /// `schedule`. Gives back `N` and what the two share.
    fn pair<const N: usize>(
        app: &mut App,
        schedule: impl ScheduleLabel + Clone,
        before: impl SystemSet,
        after: impl SystemSet,
    ) -> (usize, ComponentId) {
        app.add_systems(schedule.clone(), probe::<N, false>.in_set(before));
        app.add_systems(schedule, probe::<N, true>.in_set(after));
        (N, app.world_mut().init_resource::<Pair<N>>())
    }

    /// A game's systems that write what layout reads, ordered before
    /// layout as Bevy has it, and against no phase.
    #[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
    struct GameBeforeLayout;

    /// Systems that run after Bevy's layout itself, in its set or not.
    #[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
    struct GameAfterLayout;

    /// Each phase is ordered after the one before it and against each
    /// Bevy set it is placed against, in an app with the kit and Bevy's
    /// input, picking, focus, widgets and UI.
    ///
    /// Wrong answer: a placement left out that the executor happens to
    /// keep anyway (`Ready` after `InputSystems`, `AfterLayout` before the
    /// accessibility tree), which a check of the order the probes ran in
    /// alone passes. Ruled out by: each pair's two probes write a resource
    /// of their own, so a pair the schedule leaves unordered conflicts.
    /// `FocusRings` after `MenuFocusSystem` and before `FocusChangeEvents`
    /// can't fail here: Bevy's own orderings imply both in this app. Nor
    /// can `Ready` before `PickingSystems::Last`, which picking's own chain
    /// implies; the scroll's window tests, in an app without picking's
    /// sets, fail without it.
    #[test]
    fn each_phase_is_ordered_where_it_is_placed() {
        use UiPhase::*;
        let mut app = ui_testkit::layout_app(400, 800, HeadlessUiPlugin);
        app.init_resource::<Ran>();
        app.configure_sets(PostUpdate, GameBeforeLayout.before(UiSystems::Layout))
            .configure_sets(
                PostUpdate,
                GameAfterLayout.after(bevy::ui::ui_layout_system),
            );
        let (focus_events, propagate) = (
            InputFocusSystems::FocusChangeEvents,
            VisibilitySystems::VisibilityPropagate,
        );
        let pairs = [
            (
                pair::<0>(&mut app, PreUpdate, InputSystems, Ready),
                "input, Ready",
            ),
            (
                pair::<1>(&mut app, PreUpdate, Ready, PickingSystems::Hover),
                "Ready, hover",
            ),
            (
                pair::<2>(&mut app, PreUpdate, Ready, InputFocusSystems::Dispatch),
                "Ready, dispatch",
            ),
            (pair::<3>(&mut app, PreUpdate, Ready, Input), "Ready, Input"),
            (
                pair::<4>(&mut app, PreUpdate, PickingSystems::Last, Input),
                "picking, Input",
            ),
            (
                pair::<5>(&mut app, PreUpdate, InputFocusSystems::Dispatch, Input),
                "dispatch, Input",
            ),
            (
                pair::<6>(&mut app, Update, Parts, VisualStates),
                "Parts, VisualStates",
            ),
            (
                pair::<7>(&mut app, Update, VisualStates, Behaviour),
                "VisualStates, Behaviour",
            ),
            (
                pair::<8>(&mut app, Update, Behaviour, Looks),
                "Behaviour, Looks",
            ),
            (
                pair::<9>(&mut app, PostUpdate, Structure, UiSystems::Prepare),
                "Structure, prepare",
            ),
            (
                pair::<10>(&mut app, PostUpdate, Structure, propagate),
                "Structure, visibility",
            ),
            (
                pair::<11>(&mut app, PostUpdate, Structure, FocusRings),
                "Structure, FocusRings",
            ),
            (
                pair::<12>(&mut app, PostUpdate, MenuFocusSystem, FocusRings),
                "menus, FocusRings",
            ),
            (
                pair::<13>(&mut app, PostUpdate, FocusRings, focus_events),
                "FocusRings, events",
            ),
            (
                pair::<14>(&mut app, PostUpdate, FocusRings, UiSystems::Layout),
                "FocusRings, layout",
            ),
            (
                pair::<15>(&mut app, PostUpdate, FocusRings, AfterLayout),
                "FocusRings, AfterLayout",
            ),
            (
                pair::<16>(&mut app, PostUpdate, UiSystems::Layout, AfterLayout),
                "layout, AfterLayout",
            ),
            (
                pair::<17>(
                    &mut app,
                    PostUpdate,
                    AfterLayout,
                    AccessibilitySystems::Update,
                ),
                "AfterLayout, a11y",
            ),
            (
                pair::<18>(&mut app, PostUpdate, UiSystems::PostLayout, AfterLayout),
                "post-layout, AfterLayout",
            ),
            (
                pair::<19>(&mut app, PreUpdate, Ready, PickingSystems::Last),
                "Ready, picking's cursor",
            ),
            (
                pair::<20>(&mut app, PostUpdate, FocusRings, BeforeLayout),
                "FocusRings, BeforeLayout",
            ),
            (
                pair::<21>(&mut app, PostUpdate, GameBeforeLayout, BeforeLayout),
                "a game's write before layout, BeforeLayout",
            ),
            (
                pair::<22>(&mut app, PostUpdate, BeforeLayout, GameAfterLayout),
                "BeforeLayout, layout",
            ),
            (
                pair::<23>(&mut app, PostUpdate, BeforeLayout, AfterLayout),
                "BeforeLayout, AfterLayout",
            ),
            (
                pair::<24>(&mut app, PreUpdate, Ready, Hovered),
                "Ready, Hovered",
            ),
            (
                pair::<25>(&mut app, PreUpdate, Hovered, Input),
                "Hovered, Input",
            ),
            (
                pair::<26>(&mut app, PostUpdate, Structure, UiSystems::Stack),
                "Structure, stack",
            ),
        ];
        app.update();
        for (label, schedule) in app.world().resource::<Schedules>().iter() {
            for (_, _, on) in schedule.graph().conflicting_systems().iter() {
                for ((_, shared), name) in &pairs {
                    assert!(!on.contains(shared), "{name}: unordered in {label:?}");
                }
            }
        }
        let ran = &app.world().resource::<Ran>().0;
        for ((n, _), name) in pairs {
            let at = |later| {
                ran.iter()
                    .position(|&probe| probe == (n, later))
                    .unwrap_or_else(|| panic!("{name}: a probe didn't run"))
            };
            assert!(at(false) < at(true), "{name}: run the other way round");
        }
    }

    /// Whether `PreUpdate`'s graph orders `from` before `to`: by a path of
    /// `before`/`after` edges, not by how the executor happens to run
    /// systems it may run in either order.
    fn ordered(app: &App, from: impl SystemSet, to: impl SystemSet) -> bool {
        use bevy::ecs::schedule::{NodeId, graph::Direction};
        let graph = app
            .world()
            .resource::<Schedules>()
            .get(PreUpdate)
            .unwrap()
            .graph();
        let node = |set: bevy::ecs::schedule::InternedSystemSet| {
            NodeId::Set(graph.system_sets.get_key(set).unwrap())
        };
        let to = node(to.intern());
        let mut to_visit = vec![node(from.intern())];
        let mut visited = bevy::platform::collections::HashSet::new();
        while let Some(at) = to_visit.pop() {
            if at == to {
                return true;
            }
            if visited.insert(at) {
                to_visit.extend(
                    graph
                        .dependency()
                        .neighbors_directed(at, Direction::Outgoing),
                );
            }
        }
        false
    }

    /// `Hovered` runs between picking's hover maps and the pointer events
    /// it sends from them: what a pointer is about to press or lift on is
    /// known, and nothing has heard of it yet.
    ///
    /// Wrong answer: `Hovered` in picking's `Hover` set, or merely after
    /// `Ready`, which the executor may run on either side of the maps or
    /// the events. Ruled out by: the graph's edges from the maps to the
    /// phase and from the phase to the events. Picking's systems are
    /// sets of their own type, which no probe can be put in, so the graph
    /// is read rather than a pair of probes.
    #[test]
    fn hovered_is_between_the_hover_maps_and_the_pointer_events() {
        use bevy::picking::{events::pointer_events, hover::generate_hovermap};
        let mut app = ui_testkit::layout_app(400, 800, HeadlessUiPlugin);
        app.update();
        let maps = generate_hovermap.into_system_set();
        let events = pointer_events.into_system_set();
        assert!(ordered(&app, maps, UiPhase::Hovered), "the maps, Hovered");
        assert!(
            ordered(&app, UiPhase::Hovered, events),
            "Hovered, the events"
        );
    }
}
