//! `--bench`: a scripted session, drawn for real, and how long its frames
//! took (`just bench-render`).
//!
//! It draws as fast as it can, with vsync off, so the times say what a
//! frame costs rather than how often the screen refreshes. Keep its window
//! in view and leave the machine alone: a covered window may not be drawn.
//!
//! A frame's time is from its beginning to the next one's, so it covers the
//! renderer and the wait for the screen to take the picture. The update's
//! is the app's own share: input, the kit, layout and text.
//!
//! The script runs on the clock, not on frames, so a slow machine plays the
//! same session in fewer of them.

use bevy::{
    ecs::entity::EntityHashMap,
    input::touch::{TouchInput, TouchPhase},
    platform::time::Instant,
    prelude::*,
    ui_widgets::Button,
    window::{PresentMode, PrimaryWindow, WindowEvent, WindowOccluded},
    winit::WinitSettings,
};
use headless_ui::{
    headless::{Dropdown, DropdownPopup},
    interaction::VisualState,
    scroll::Scroll,
};
use serde_json::{Value, json};

/// The window's size, in dp: short enough for every screen to have more
/// than a [`STROKE`] to scroll, or it would time the glow of its edge.
pub const SIZE: (u32, u32) = (412, 480);

/// Seconds at the start that aren't measured: pipelines compile, and faces
/// and patterns load.
const WARM_UP: f64 = 3.0;

/// Seconds each phase is measured for.
const PHASE: f64 = 4.0;

/// Seconds between a tap's landing and lifting, and between one tap, or one
/// opening of the dropdown, and the next.
const BEAT: f64 = 0.5;

/// How far up the finger scrolls, in dp, and how many seconds it takes to
/// go up and back.
const STROKE: f64 = 60.0;
const STROKE_TIME: f64 = 1.0;

/// What the session does, one after the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Nothing touches the screen.
    Idle,
    /// A finger scrolls the screen up and down.
    Scroll,
    /// A finger taps a button, over and over.
    Press,
    /// The dropdown opens and closes, on a screen that has one.
    Dropdown,
}

impl Phase {
    const ALL: [Phase; 4] = [Phase::Idle, Phase::Scroll, Phase::Press, Phase::Dropdown];

    fn name(self) -> &'static str {
        match self {
            Phase::Idle => "idle",
            Phase::Scroll => "scroll",
            Phase::Press => "press",
            Phase::Dropdown => "dropdown",
        }
    }

    /// The phase `at` seconds into the session, and how far into the phase
    /// that is; none while warming up or once it is over.
    fn at(at: f64) -> Option<(Phase, f64)> {
        let measured = at - WARM_UP;
        if measured < 0.0 {
            return None;
        }
        let phase = Phase::ALL.get((measured / PHASE) as usize)?;
        Some((*phase, measured % PHASE))
    }

    /// What [`witness`] counts in the phase, as the report names it; none
    /// for the one that does nothing.
    fn deed(self) -> Option<&'static str> {
        match self {
            Phase::Idle => None,
            Phase::Scroll => Some("scrolled_dp"),
            Phase::Press => Some("presses_shown"),
            Phase::Dropdown => Some("popups_shown"),
        }
    }

    /// Seconds from the session's start to its end.
    fn end() -> f64 {
        WARM_UP + PHASE * Phase::ALL.len() as f64
    }
}

/// Whether the beat `at` seconds into a phase is one with the finger down,
/// or the dropdown open: every other one.
fn down(at: f64) -> bool {
    ((at / BEAT) as u64).is_multiple_of(2)
}

/// How far up the finger is, in dp, `at` seconds into scrolling.
fn stroke(at: f64) -> f32 {
    let turn = at / STROKE_TIME * std::f64::consts::TAU;
    (STROKE * (1.0 - turn.cos()) / 2.0) as f32
}

/// The time under which `percent` of the `sorted` ones are (nearest rank).
fn percentile(sorted: &[f64], percent: f64) -> f64 {
    let rank = (percent / 100.0 * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Percentiles of `times`, in milliseconds, and how many were over the
/// budget of a 60 and a 120 Hz screen; none if there are none.
fn summary(mut times: Vec<f64>) -> Value {
    if times.is_empty() {
        return Value::Null;
    }
    times.sort_by(f64::total_cmp);
    let over = |budget: f64| times.iter().filter(|&&time| time > budget).count();
    json!({
        "count": times.len(),
        "p50_ms": percentile(&times, 50.0),
        "p95_ms": percentile(&times, 95.0),
        "p99_ms": percentile(&times, 99.0),
        "max_ms": times[times.len() - 1],
        "over_60hz": over(1000.0 / 60.0),
        "over_120hz": over(1000.0 / 120.0),
    })
}

/// Plays the session on `screen`, writes what it took to `path`, and quits.
pub struct BenchPlugin {
    pub screen: String,
    pub path: String,
    /// When the program started.
    pub started: Instant,
}

impl Plugin for BenchPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(WinitSettings::continuous())
            .insert_resource(Session {
                screen: self.screen.clone(),
                path: self.path.clone(),
                started: self.started,
                first_frame: None,
                last: None,
                finger: None,
                playing: None,
                covered: false,
                measured: default(),
            })
            .add_systems(Startup, unlock_frame_rate)
            .add_systems(First, time_frames)
            .add_systems(PreUpdate, play.before(bevy::input::InputSystems))
            .add_systems(Last, (witness, finish).chain());
    }
}

#[derive(Resource)]
struct Session {
    screen: String,
    path: String,
    started: Instant,
    /// When the second frame began: the first was laid out and handed to
    /// the renderer by then.
    first_frame: Option<Instant>,
    /// When the frame before began, and the phase it was in.
    last: Option<(Instant, Option<Phase>)>,
    /// Where the finger is, while it is down.
    finger: Option<Vec2>,
    /// The phase the finger is playing.
    playing: Option<Phase>,
    /// Whether the window was ever covered: its times are no good then.
    covered: bool,
    /// What each phase came to, in the order of [`Phase::ALL`].
    measured: [Measured; Phase::ALL.len()],
}

/// What a phase came to.
#[derive(Default)]
struct Measured {
    /// How long its frames took, in milliseconds.
    frames: Vec<f64>,
    /// How long the app's update took in each of them.
    updates: Vec<f64>,
    /// How much of its [`Phase::deed`] was seen on the screen.
    deeds: f64,
}

impl Measured {
    /// What the report says of `phase`.
    ///
    /// # Errors
    ///
    /// If it did not do what it is named after: its times are those of some
    /// other phase.
    fn report(&self, phase: Phase) -> Result<Value, String> {
        let mut report = json!({
            "frame": summary(self.frames.clone()),
            "update": summary(self.updates.clone()),
        });
        if let Some(deed) = phase.deed() {
            report[deed] = json!(self.deeds.round());
            if self.deeds == 0.0 {
                return Err(format!("{}: no {deed}", phase.name()));
            }
        }
        if self.frames.is_empty() {
            return Err(format!("{}: no frames", phase.name()));
        }
        Ok(report)
    }
}

impl Session {
    /// Seconds into the session, which starts with the second frame.
    fn elapsed(&self) -> Option<f64> {
        self.first_frame.map(|first| first.elapsed().as_secs_f64())
    }

    fn phase(&self) -> Option<(Phase, f64)> {
        Phase::at(self.elapsed()?)
    }
}

fn unlock_frame_rate(mut window: Single<&mut Window, With<PrimaryWindow>>) {
    window.present_mode = PresentMode::AutoNoVsync;
}

/// Puts the time since the last frame began down to the phase it was in.
fn time_frames(mut session: ResMut<Session>, mut occluded: MessageReader<WindowOccluded>) {
    let now = Instant::now();
    if let Some((before, phase)) = session.last {
        session.first_frame.get_or_insert(now);
        if let Some(phase) = phase {
            let took = (now - before).as_secs_f64() * 1000.0;
            session.measured[phase as usize].frames.push(took);
        }
    }
    session.covered |= occluded.read().any(|window| window.occluded);
    let phase = session.phase().map(|(phase, _)| phase);
    session.last = Some((now, phase));
}

/// Moves the finger, and the dropdown, to where the script has them now.
fn play(
    mut session: ResMut<Session>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    buttons: Query<(&VisualState, &ComputedNode, &UiGlobalTransform), With<Button>>,
    mut dropdowns: Query<&mut Dropdown>,
    mut touches: MessageWriter<TouchInput>,
    mut events: MessageWriter<WindowEvent>,
) {
    let (entity, window) = *window;
    let phase = session.phase();
    let playing = phase.map(|(phase, _)| phase);
    let turned = playing != session.playing;
    session.playing = playing;
    let finger = match phase {
        // Lifted between phases, so each starts with a finger of its own.
        _ if turned => None,
        Some((Phase::Scroll, at)) => {
            let from = Vec2::new(window.width() / 2.0, window.height() * 0.8);
            Some(from - Vec2::Y * stroke(at))
        }
        // Where it landed, while it is down.
        Some((Phase::Press, at)) if down(at) => session.finger.or_else(|| {
            buttons
                .iter()
                .filter(|(state, ..)| **state == VisualState::Idle)
                .map(|(_, node, at)| at.translation * node.inverse_scale_factor)
                .find(|at| Rect::from_corners(Vec2::ZERO, window.size()).contains(*at))
        }),
        _ => None,
    };
    let (touched, at) = match (session.finger, finger) {
        (None, Some(at)) => (TouchPhase::Started, at),
        (Some(before), Some(at)) if before != at => (TouchPhase::Moved, at),
        (Some(at), None) => (TouchPhase::Ended, at),
        _ => {
            open_dropdowns(phase, &mut dropdowns);
            return;
        }
    };
    session.finger = finger;
    let touch = TouchInput {
        phase: touched,
        position: at,
        window: entity,
        force: None,
        id: 1,
    };
    touches.write(touch);
    events.write(touch.into());
    open_dropdowns(phase, &mut dropdowns);
}

fn open_dropdowns(phase: Option<(Phase, f64)>, dropdowns: &mut Query<&mut Dropdown>) {
    let open = matches!(phase, Some((Phase::Dropdown, at)) if down(at));
    for mut dropdown in dropdowns {
        if dropdown.open != open {
            dropdown.open = open;
        }
    }
}

/// Takes the time of the update that is ending, and counts what it did for
/// all to see.
fn witness(
    mut session: ResMut<Session>,
    scrolls: Query<(Entity, &ScrollPosition), With<Scroll>>,
    pressed: Query<&VisualState, Changed<VisualState>>,
    popups: Query<(), Added<DropdownPopup>>,
    mut were: Local<EntityHashMap<f32>>,
) {
    let mut scrolled = 0.0;
    for (scroll, position) in &scrolls {
        let was = were.insert(scroll, position.y).unwrap_or(position.y);
        scrolled += (position.y - was).abs();
    }
    let Some((began, Some(phase))) = session.last else {
        return;
    };
    let deeds = match phase {
        Phase::Idle => 0.0,
        Phase::Scroll => f64::from(scrolled),
        Phase::Press => {
            let pressed = pressed.iter().filter(|s| **s == VisualState::Pressed);
            pressed.count() as f64
        }
        Phase::Dropdown => popups.iter().count() as f64,
    };
    let took = began.elapsed().as_secs_f64() * 1000.0;
    let measured = &mut session.measured[phase as usize];
    measured.updates.push(took);
    measured.deeds += deeds;
}

/// The memory the system holds for the program, in MiB, where it says.
fn memory_mib() -> Option<f64> {
    #[cfg(target_arch = "wasm32")]
    return None;
    #[cfg(not(target_arch = "wasm32"))]
    memory_stats::memory_stats().map(|memory| memory.physical_mem as f64 / (1024.0 * 1024.0))
}

/// Writes what the session came to once it is over, and quits: with an
/// error if its times are no good.
fn finish(
    session: Res<Session>,
    dropdowns: Query<(), With<Dropdown>>,
    mut exit: MessageWriter<AppExit>,
) {
    if session.elapsed().is_none_or(|at| at < Phase::end()) {
        return;
    }
    let mut faults = Vec::new();
    if session.covered {
        faults.push("the window was covered".to_owned());
    }
    let mut phases = serde_json::Map::new();
    for (phase, measured) in Phase::ALL.into_iter().zip(&session.measured) {
        // With no dropdown to open, its phase is another idle one.
        if phase == Phase::Dropdown && dropdowns.is_empty() {
            continue;
        }
        match measured.report(phase) {
            Ok(report) => {
                phases.insert(phase.name().to_owned(), report);
            }
            Err(fault) => faults.push(fault),
        }
    }
    let first_frame = session
        .first_frame
        .map(|first| (first - session.started).as_secs_f64() * 1000.0);
    let report = json!({
        "screen": session.screen,
        "optimized": !cfg!(debug_assertions),
        "faults": faults,
        "first_frame_ms": first_frame,
        "process_memory_mib": memory_mib(),
        "phases": phases,
    });
    if let Err(error) = std::fs::write(&session.path, format!("{report:#}\n")) {
        faults.push(format!("{}: {error}", session.path));
    }
    for fault in &faults {
        error!("{fault}");
    }
    exit.write(if faults.is_empty() {
        AppExit::Success
    } else {
        AppExit::error()
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Phases follow one another from the end of the warm-up, each starting
    /// anew, and nothing is measured before or after.
    #[test]
    fn the_session_goes_through_its_phases_in_turn() {
        assert_eq!(Phase::at(0.0), None);
        assert_eq!(Phase::at(WARM_UP - 0.01), None);
        for (i, phase) in Phase::ALL.into_iter().enumerate() {
            let start = WARM_UP + PHASE * i as f64;
            assert_eq!(Phase::at(start), Some((phase, 0.0)));
            assert_eq!(Phase::at(start + 1.5), Some((phase, 1.5)));
            assert_eq!(phase as usize, i, "its place in the times");
        }
        assert_eq!(Phase::at(Phase::end()), None);
    }

    /// The finger starts where it landed, goes up the whole stroke by half
    /// its time and is back at the end of it.
    #[test]
    fn a_stroke_goes_up_and_back() {
        let close = |at: f64, dp: f32| assert!((stroke(at) - dp).abs() < 1e-3, "{at}");
        close(0.0, 0.0);
        close(STROKE_TIME / 4.0, 30.0);
        close(STROKE_TIME / 2.0, 60.0);
        close(STROKE_TIME, 0.0);
    }

    #[test]
    fn every_other_beat_is_down() {
        let beats = [0.0, 0.49, 0.5, 0.99, 1.0].map(down);
        assert_eq!(beats, [true, true, false, false, true]);
    }

    /// Nearest rank: a time that was measured, never one between two.
    ///
    /// Wrong answers: rounding the rank down, which hides the one slow frame
    /// in a hundred; taking the times unsorted.
    #[test]
    fn percentiles_are_measured_times() {
        let hundred: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&hundred, 50.0), 50.0);
        assert_eq!(percentile(&hundred, 99.0), 99.0);
        assert_eq!(percentile(&[1.0, 2.0, 9.0], 50.0), 2.0);
        assert_eq!(percentile(&[1.0, 2.0, 9.0], 95.0), 9.0);
        assert_eq!(percentile(&[4.0], 99.0), 4.0);
    }

    /// A frame is over a budget only past it, and an empty phase says so.
    #[test]
    fn a_summary_counts_the_frames_over_each_budget() {
        let times = vec![20.0, 1.0, 10.0, 1000.0 / 120.0, 2.0];
        let summary = summary(times);
        assert_eq!(summary["count"], 5);
        assert_eq!(summary["over_60hz"], 1);
        assert_eq!(summary["over_120hz"], 2);
        assert_eq!(summary["max_ms"], 20.0);
        assert_eq!(summary["p50_ms"], 1000.0 / 120.0);
        assert_eq!(super::summary(Vec::new()), Value::Null);
    }

    /// A phase that did nothing it is named after is a fault, not a number;
    /// the idle one has nothing to show for itself.
    #[test]
    fn a_phase_that_did_nothing_is_a_fault() {
        let measured = |deeds| Measured {
            frames: vec![2.0],
            updates: vec![1.0],
            deeds,
        };
        assert!(measured(0.0).report(Phase::Idle).is_ok());
        let scrolled = measured(120.4).report(Phase::Scroll).unwrap();
        assert_eq!(scrolled["scrolled_dp"], 120.0);
        assert_eq!(scrolled["frame"]["p50_ms"], 2.0);
        assert_eq!(scrolled["update"]["p50_ms"], 1.0);
        let fault = measured(0.0).report(Phase::Scroll);
        assert_eq!(fault, Err("scroll: no scrolled_dp".to_owned()));
        let never = Measured::default().report(Phase::Idle);
        assert_eq!(never, Err("idle: no frames".to_owned()));
    }
}
