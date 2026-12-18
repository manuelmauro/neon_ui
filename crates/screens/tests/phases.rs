//! Every system of every kit runs in exactly one of headless_ui's
//! [`UiPhase`]s (see the ADR *Order the kits' systems by phases*), so the
//! phases' order is the only order between kits' systems that needs
//! stating.

use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use headless_ui::schedule::UiPhase;

const PHASES: [UiPhase; 10] = [
    UiPhase::Ready,
    UiPhase::Input,
    UiPhase::Parts,
    UiPhase::VisualStates,
    UiPhase::Behaviour,
    UiPhase::Looks,
    UiPhase::Structure,
    UiPhase::FocusRings,
    UiPhase::AfterLayout,
    UiPhase::FinalPaint,
];

/// The crates whose systems must each be in one phase.
const KITS: [&str; 3] = ["headless_ui::", "neon_ui::", "pastel_ui::"];

/// Each system of the crates `kits` in `app`'s schedules that is in no
/// phase, or in more than one, with the phases it is in. (Bevy itself
/// refuses a system in two phases of one schedule, which are chained.)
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
            if !kits.iter().any(|kit| name.starts_with(kit)) {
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
            if phases.len() != 1 {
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

/// A system added in no phase is found, and one in a phase isn't. They
/// are this test's own, named as the kits' are by their crate.
#[test]
fn a_system_in_no_phase_is_found() {
    fn filed() {}
    fn unfiled() {}
    let mut app = ui_testkit::layout_app(412, 800, neon_ui::NeonUiPlugins);
    app.add_systems(Update, (filed.in_set(UiPhase::Behaviour), unfiled));
    let (found, seen) = misfiled(app, &["phases::"]);
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].ends_with("unfiled in []"), "{found:?}");
}
