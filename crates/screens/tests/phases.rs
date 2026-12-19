//! Every system of every kit runs, in each schedule it is in, in exactly
//! one of headless_ui's [`UiPhase`]s, one of that schedule's (see the ADR
//! *Order the kits' systems by phases*), so the phases' order is the only
//! order between kits' systems that needs stating.

use bevy::{
    ecs::schedule::{InternedScheduleLabel, ScheduleLabel},
    prelude::*,
};
use headless_ui::schedule::UiPhase;

const PHASES: [UiPhase; 12] = [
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

/// The schedule `phase` is configured in: in any other it orders nothing.
fn schedule_of(phase: UiPhase) -> InternedScheduleLabel {
    use UiPhase::*;
    match phase {
        Ready | Hovered | Input => PreUpdate.intern(),
        Parts | VisualStates | Behaviour | Looks => Update.intern(),
        Structure | FocusRings | BeforeLayout | AfterLayout => PostUpdate.intern(),
        FinalPaint => Last.intern(),
    }
}

/// The crates whose systems must each be in one phase.
const KITS: [&str; 3] = ["headless_ui::", "neon_ui::", "pastel_ui::"];

/// Each system of the crates `kits` in `app`'s schedules that isn't in
/// exactly one phase, and that one of its own schedule, with the phases
/// it is in. (Bevy itself refuses a system in two phases of one schedule,
/// which are chained.) A system is the crate's if its name has the
/// crate's path anywhere in it: one defined in a plugin's `build` is
/// named after the plugin's impl, and a piped one after both halves.
/// Startup isn't a frame: a kit makes its assets there (pastel's tiles and
/// swashes), in no phase. Also the names of the crates' systems it looked
/// at.
fn misfiled(mut app: App, kits: &[&str]) -> (Vec<String>, Vec<String>) {
    app.update();
    // Built too: the schedules a frame doesn't run (`FixedUpdate` with no
    // time elapsed, the state transitions).
    let labels: Vec<_> = app
        .world()
        .resource::<Schedules>()
        .iter()
        .map(|(_, schedule)| schedule.label())
        .collect();
    for label in labels {
        app.world_mut().schedule_scope(label, |world, schedule| {
            schedule.initialize(world).expect("the schedule builds");
        });
    }
    let (mut misfiled, mut seen) = (Vec::new(), Vec::new());
    for (label, schedule) in app.world().resource::<Schedules>().iter() {
        if schedule.label() == Startup.intern() {
            continue;
        }
        let graph = schedule.graph();
        let systems = schedule.systems().expect("the schedule has run");
        for (key, system) in systems {
            let name = system.name().to_string();
            if !kits.iter().any(|kit| name.contains(kit)) {
                continue;
            }
            let phases: Vec<UiPhase> = PHASES
                .into_iter()
                .filter(|phase| {
                    graph
                        .systems_in_set(phase.intern())
                        .is_ok_and(|systems| systems.contains(&key))
                })
                .collect();
            if phases.len() != 1 || schedule_of(phases[0]) != schedule.label() {
                misfiled.push(format!("{label:?}: {name} in {phases:?}"));
            }
            seen.push(name);
        }
    }
    (misfiled, seen)
}

/// Wrong answer: a check that looks only at the systems a phase holds,
/// which a system added in none never fails. Ruled out by: walking every
/// system of every schedule, and the control below, which adds one.
#[test]
fn every_kit_system_is_in_one_phase() {
    // A system of the core and of the kit, from the first schedule and
    // the last, so no schedule was left out.
    for (kit, app, own) in [
        (
            "neon",
            ui_testkit::layout_app(412, 800, neon_ui::NeonUiPlugins),
            "neon_ui::skin::animate::animate_skins",
        ),
        (
            "pastel",
            ui_testkit::layout_app(412, 800, pastel_ui::PastelUiPlugins),
            "pastel_ui::skin::animate::animate_skins",
        ),
    ] {
        let (misfiled, seen) = misfiled(app, &KITS);
        assert_eq!(misfiled, Vec::<String>::new(), "{kit}");
        for system in [
            "headless_ui::scroll::forget_lost_drags",
            "headless_ui::anim::fade",
            own,
        ] {
            assert!(seen.iter().any(|name| name == system), "{kit}: {system}");
        }
    }
}

/// What the control below adds from inside a plugin, as a kit does.
struct Control;

impl Plugin for Control {
    fn build(&self, app: &mut App) {
        fn local() {}
        fn piped_in() -> u32 {
            1
        }
        fn piped_out(_: In<u32>) {}
        fn misplaced() {}
        app.add_systems(
            Update,
            (
                local,
                piped_in.pipe(piped_out),
                misplaced.in_set(UiPhase::Structure),
            ),
        );
    }
}

/// A system added in no phase is found, and so is one in a phase of
/// another schedule, which orders it against nothing; one in a phase of
/// its own schedule isn't. They are this test's own, named as the kits'
/// are, by their crate: a free function, one defined in a plugin's
/// `build` and a piped pair, whose names don't start with it.
#[test]
fn a_system_in_no_phase_is_found() {
    fn filed() {}
    fn unfiled() {}
    let mut app = ui_testkit::layout_app(412, 800, neon_ui::NeonUiPlugins);
    app.add_systems(Update, (filed.in_set(UiPhase::Behaviour), unfiled))
        .add_plugins(Control);
    let (mut found, seen) = misfiled(app, &["phases::"]);
    found.sort();
    assert_eq!(seen.len(), 5, "{seen:?}");
    assert_eq!(found.len(), 4, "{found:?}");
    for (found, system) in found.iter().zip([
        "local in []",
        "misplaced in [Structure]",
        "piped_out",
        "unfiled in []",
    ]) {
        assert!(found.contains(system), "{found}, not {system}");
    }
}

/// The focus rings are drawn once focus that can't stay is let go, by
/// whichever system lets go of it: no ring is drawn round focus let go
/// in the same frame.
///
/// Wrong answer: the rings ordered after the fade's release alone, which
/// leaves them racing the carousel's, of focus on a page off the keys.
/// Ruled out by: no system at all may be left unordered against the
/// rings, which read the focus every release writes.
#[test]
fn nothing_races_the_focus_rings() {
    for (kit, mut app) in [
        (
            "neon",
            ui_testkit::layout_app(412, 800, neon_ui::NeonUiPlugins),
        ),
        (
            "pastel",
            ui_testkit::layout_app(412, 800, pastel_ui::PastelUiPlugins),
        ),
    ] {
        app.update();
        let schedule = app
            .world()
            .resource::<Schedules>()
            .get(PostUpdate)
            .expect("PostUpdate is there");
        let names: Vec<_> = schedule
            .systems()
            .expect("the schedule has run")
            .map(|(key, system)| (key, system.name().to_string()))
            .collect();
        let name = |key| &names.iter().find(|(k, _)| *k == key).expect("a system").1;
        let rings = "headless_ui::focus::update_focus_rings";
        assert!(names.iter().any(|(_, name)| name == rings), "{kit}");
        let racing: Vec<_> = schedule
            .graph()
            .conflicting_systems()
            .iter()
            .filter_map(|(a, b, _)| match (name(*a), name(*b)) {
                (a, b) if a == rings => Some(b.clone()),
                (a, b) if b == rings => Some(a.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(racing, Vec::<String>::new(), "{kit}");
    }
}
