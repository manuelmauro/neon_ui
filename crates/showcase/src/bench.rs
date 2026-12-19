//! `--bench`: a scripted session, drawn for real, and how long its frames
//! took (`just bench-render`).
//!
//! It draws as fast as it can, with vsync off, so the times say what a
//! frame costs rather than how often the screen refreshes. Where a system
//! can't present without vsync, Bevy falls back to it and doesn't say so to
//! the app: frame times that all sit at the screen's refresh are its, and
//! not the kit's.
//!
//! Keep the window in view and leave the machine alone: a covered window
//! may not be drawn. A run whose window was covered while it was timed is
//! refused where the system tells. Windows, Wayland and Android don't, and
//! macOS tells only of a change, so a window that opens covered and stays
//! so may pass.
//!
//! A frame's time is from its beginning to the next one's: the pace of
//! frames, not the work of one. The renderer draws a frame while the app
//! updates the next, so the pace is about that of the slower of the two,
//! and what a frame costs to draw can show in the time of the one after.
//! The update's time is the app's own share: input, the kit, layout and
//! text.
//!
//! The script runs on the clock, not on frames, so a slow machine plays the
//! same session in fewer of them.

use bevy::{
    ecs::entity::EntityHashMap,
    ecs::message::MessageUpdateSystems,
    input::touch::{TouchInput, TouchPhase},
    picking::PickingSystems,
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Button, ScrollIntoView},
    window::{ExitSystems, PresentMode, PrimaryWindow, WindowEvent, WindowOccluded},
    winit::WinitSettings,
};
use headless_ui::{
    grip::{DRAG_SLOP, HeldByDragArea},
    headless::{Dropdown, DropdownOption, DropdownPopup, PagerStep, StepperKey},
    interaction::VisualState,
    scroll::Scroll,
};
use serde_json::{Value, json};
use std::{f64::consts::TAU, ops::RangeInclusive, time::Instant};

/// The window's size, in dp: short enough for every screen to have more
/// than [`LEAD`] and [`STROKE`] to scroll, or the finger would pull on its
/// bottom edge, and the glow there would be timed too.
pub const SIZE: (u32, u32) = (412, 480);

/// Seconds at the start that aren't measured: pipelines compile, and faces
/// and patterns load.
const WARM_UP: f64 = 3.0;

/// Seconds each phase is measured for.
const PHASE: f64 = 4.0;

/// Seconds between a tap's landing and lifting, and between one tap, or one
/// opening of the dropdown, and the next.
const BEAT: f64 = 0.5;

/// How far up the finger goes before its strokes, in dp, and how many
/// seconds that takes. The scroll doesn't follow the first [`DRAG_SLOP`] of
/// a drag, so a finger that came back to where it landed would pull on the
/// top edge: it strokes from further up, with room to spare.
const LEAD: f64 = 3.0 * DRAG_SLOP as f64;
const LEAD_TIME: f64 = 0.2;

/// How far up from there each stroke goes, in dp, before it comes back, and
/// how many there are.
const STROKE: f64 = 60.0;
const STROKES: f64 = 4.0;

/// Seconds the finger is still before it lifts: longer than the scroll
/// remembers how fast it went (70 ms), so it doesn't fling on into the next
/// phase.
const HOLD: f64 = 0.2;

/// Seconds a stroke takes, up and back: they fill what is left of the phase.
const STROKE_TIME: f64 = (PHASE - LEAD_TIME - HOLD) / STROKES;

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

    /// What [`end_frame`] counts in the phase, as the report names it, and
    /// how much of it the script comes to; none for the phase that does
    /// nothing.
    fn due(self) -> Option<(&'static str, RangeInclusive<f64>)> {
        let beats = PHASE / (2.0 * BEAT);
        match self {
            Phase::Idle => None,
            Phase::Scroll => {
                // A slow machine draws no frame at the very turn of a
                // stroke, and some of the lead is lost to the slop. The
                // content never goes further than the finger.
                let strokes = 2.0 * STROKE * STROKES;
                Some(("scrolled_dp", 0.95 * strokes..=strokes + LEAD))
            }
            Phase::Press => Some(("presses_shown", beats..=beats)),
            Phase::Dropdown => Some(("popups_shown", beats..=beats)),
        }
    }
}

/// Where the script is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// Nothing is measured yet.
    WarmUp,
    /// In a phase, and this many seconds into it.
    Playing(Phase, f64),
    /// Every phase was played.
    Over,
}

impl Step {
    /// Where the script is `elapsed` seconds into the session.
    fn at(elapsed: f64) -> Step {
        let measured = elapsed - WARM_UP;
        if measured < 0.0 {
            return Step::WarmUp;
        }
        match Phase::ALL.get((measured / PHASE) as usize) {
            Some(phase) => Step::Playing(*phase, measured % PHASE),
            None => Step::Over,
        }
    }

    fn phase(self) -> Option<Phase> {
        match self {
            Step::Playing(phase, _) => Some(phase),
            Step::WarmUp | Step::Over => None,
        }
    }
}

/// Whether the beat `at` seconds into a phase is one with the finger down,
/// or the dropdown open: every other one.
fn down(at: f64) -> bool {
    ((at / BEAT) as u64).is_multiple_of(2)
}

/// How far up the finger is, in dp, `at` seconds into scrolling.
fn reach(at: f64) -> f32 {
    let lead = LEAD * (at / LEAD_TIME).min(1.0);
    let strokes = ((at - LEAD_TIME) / STROKE_TIME).clamp(0.0, STROKES);
    let stroke = STROKE * (1.0 - (strokes * TAU).cos()) / 2.0;
    (lead + stroke) as f32
}

/// The time under which `percent` of the `sorted` ones are (nearest rank).
fn percentile(sorted: &[f64], percent: f64) -> f64 {
    let rank = (percent / 100.0 * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Percentiles of `times`, in milliseconds, and what share of them, in
/// percent, were over the budget of a 60 and a 120 Hz screen; none if there
/// are none. A phase lasts as long however fast it is drawn, so how many
/// were over would not compare.
fn summary(mut times: Vec<f64>) -> Value {
    if times.is_empty() {
        return Value::Null;
    }
    times.sort_by(f64::total_cmp);
    let over = |budget: f64| {
        let over = times.iter().filter(|&&time| time > budget).count();
        100.0 * over as f64 / times.len() as f64
    };
    json!({
        "count": times.len(),
        "p50_ms": percentile(&times, 50.0),
        "p95_ms": percentile(&times, 95.0),
        "p99_ms": percentile(&times, 99.0),
        "max_ms": times[times.len() - 1],
        "over_60hz_percent": over(1000.0 / 60.0),
        "over_120hz_percent": over(1000.0 / 120.0),
    })
}

/// Plays the session on `screen`, writes what it took to `path`, and quits.
pub struct BenchPlugin {
    pub screen: &'static str,
    pub path: String,
    /// When the program started.
    pub started: Instant,
}

impl Plugin for BenchPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(WinitSettings::continuous())
            .add_systems(Startup, unlock_frame_rate)
            .add_systems(First, read_clock.before(begin_frame));
        add_session(app, self.screen, self.path.clone(), self.started);
    }
}

/// Plays the session by whatever sets the [`Clock`]: the real one, or a
/// test's.
fn add_session(app: &mut App, screen: &'static str, path: String, started: Instant) {
    app.insert_resource(Clock(started))
        .insert_resource(Session {
            screen,
            path,
            started,
            frame: None,
            second_update: None,
            finished: false,
            button: None,
            hidden: false,
            covered: false,
            measured: default(),
        })
        // Touches go out as the window's own do, before picking and the kit
        // read them, so both see one in the same frame.
        .add_systems(
            First,
            (begin_frame, choose_button, move_finger, open_dropdowns)
                .chain()
                .after(MessageUpdateSystems)
                .before(PickingSystems::Input),
        )
        .add_systems(
            Last,
            (end_frame, finish, refuse_early_exit)
                .chain()
                // Which quit as the window is closed.
                .after(ExitSystems),
        );
}

/// When the frame under way began. It is read once a frame, so nothing in
/// the frame can take it for a later part of the script than the rest does.
#[derive(Resource)]
struct Clock(Instant);

#[derive(Resource)]
struct Session {
    screen: &'static str,
    path: String,
    started: Instant,
    /// When the frame under way began, and where the script is in it.
    frame: Option<(Instant, Step)>,
    /// When the second frame began, and the script with it. The app has
    /// started and laid the screen out by then, but the first picture may
    /// not be drawn yet, nor its pipelines compiled.
    second_update: Option<Instant>,
    /// Whether [`finish`] was through with it.
    finished: bool,
    /// The button to tap, once the script comes to it.
    button: Option<Tapped>,
    /// Whether the window is covered now, as far as the system told.
    hidden: bool,
    /// Whether it was covered in a frame that was measured: the times are no
    /// good then.
    covered: bool,
    /// What each phase came to, in the order of [`Phase::ALL`].
    measured: [Measured; Phase::ALL.len()],
}

/// The button the finger taps.
struct Tapped {
    entity: Entity,
    /// What it says.
    label: Option<String>,
}

/// What a phase came to.
#[derive(Default)]
struct Measured {
    /// How long its frames took, in milliseconds.
    frames: Vec<f64>,
    /// How long the app's update took in each of them.
    updates: Vec<f64>,
    /// How much of what is [due](Phase::due) in it was seen.
    count: f64,
}

impl Measured {
    /// What the report says of `phase`.
    fn report(&self, phase: Phase) -> Value {
        let mut report = json!({
            "frame": summary(self.frames.clone()),
            "update": summary(self.updates.clone()),
        });
        if let Some((counted, _)) = phase.due() {
            report[counted] = json!((self.count * 10.0).round() / 10.0);
        }
        report
    }

    /// Why the times of `phase` are not to be trusted, if they aren't: it
    /// had none, or did less or more than its script, so that they are
    /// partly those of some other phase.
    fn fault(&self, phase: Phase) -> Option<String> {
        let name = phase.name();
        if self.frames.is_empty() {
            return Some(format!("{name}: no frames"));
        }
        let (counted, due) = phase.due()?;
        if due.contains(&self.count) {
            return None;
        }
        let (least, most) = due.into_inner();
        Some(format!(
            "{name}: {counted} came to {:.1}, not {least:.0} to {most:.0}",
            self.count
        ))
    }
}

impl Session {
    /// Begins a frame at `now`. The time since the one before began is that
    /// frame's, and is put down to the phase it was in, and so is what
    /// `occlusions` tells, each time the window was covered or uncovered
    /// since.
    ///
    /// The script starts with the second frame.
    fn begin_frame(&mut self, now: Instant, occlusions: &[bool]) {
        let covered = self.hidden || occlusions.contains(&true);
        self.hidden = occlusions.last().copied().unwrap_or(self.hidden);
        let step = match self.frame {
            None => Step::WarmUp,
            Some((before, step)) => {
                if let Some(phase) = step.phase() {
                    let took = (now - before).as_secs_f64() * 1000.0;
                    self.measured[phase as usize].frames.push(took);
                    self.covered |= covered;
                }
                let start = *self.second_update.get_or_insert(now);
                Step::at((now - start).as_secs_f64())
            }
        };
        self.frame = Some((now, step));
    }

    /// Where the script is in the frame under way.
    fn step(&self) -> Step {
        self.frame.map_or(Step::WarmUp, |(_, step)| step)
    }
}

fn unlock_frame_rate(mut window: Single<&mut Window, With<PrimaryWindow>>) {
    window.present_mode = PresentMode::AutoNoVsync;
}

fn read_clock(mut clock: ResMut<Clock>) {
    clock.0 = Instant::now();
}

fn begin_frame(
    clock: Res<Clock>,
    mut session: ResMut<Session>,
    mut occluded: MessageReader<WindowOccluded>,
) {
    let occlusions: Vec<bool> = occluded.read().map(|window| window.occluded).collect();
    session.begin_frame(clock.0, &occlusions);
}

/// The buttons whose tap changes nothing on the screen: not a key of a
/// stepper or a pager, which turns a number and is disabled at its end, nor
/// a dropdown, which opens. One the scroll holds off as the finger lifts is
/// enabled again by the time it is tapped.
type PlainButtons<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static ComputedNode, &'static UiGlobalTransform),
    (
        With<Button>,
        Or<(Without<InteractionDisabled>, With<HeldByDragArea>)>,
        Without<StepperKey>,
        Without<PagerStep>,
        Without<Dropdown>,
        Without<DropdownOption>,
    ),
>;

/// The middle of a node, in dp.
fn middle(node: &ComputedNode, at: &UiGlobalTransform) -> Vec2 {
    at.translation * node.inverse_scale_factor
}

/// The topmost of the `buttons`, or the leftmost of those beside it.
fn first_button(buttons: &PlainButtons) -> Option<Entity> {
    let placed = || {
        buttons
            .iter()
            .map(|(button, node, at)| (button, node, middle(node, at)))
    };
    let (_, top, at) = placed().min_by(|(.., a), (.., b)| a.y.total_cmp(&b.y))?;
    let below = at.y + top.size().y * top.inverse_scale_factor / 2.0;
    placed()
        .filter(|(.., at)| at.y < below)
        .min_by(|(.., a), (.., b)| a.x.total_cmp(&b.x))
        .map(|(button, ..)| button)
}

/// Chooses the button to tap as the presses begin, and scrolls it into view:
/// the finger lands a frame later, when it is there.
fn choose_button(
    mut session: ResMut<Session>,
    buttons: PlainButtons,
    children: Query<&Children>,
    texts: Query<&Text>,
    mut commands: Commands,
) {
    if session.step().phase() != Some(Phase::Press) || session.button.is_some() {
        return;
    }
    let Some(entity) = first_button(&buttons) else {
        return;
    };
    commands.trigger(ScrollIntoView { entity });
    let label = children
        .iter_descendants(entity)
        .find_map(|part| texts.get(part).ok())
        .map(|text| text.0.clone());
    session.button = Some(Tapped { entity, label });
}

/// The script's finger.
#[derive(Default)]
struct Finger {
    /// The phase it is playing.
    phase: Option<Phase>,
    /// Where it is, in dp, while it is down.
    down: Option<Vec2>,
}

/// Moves the finger to where the script has it in this frame.
fn move_finger(
    session: Res<Session>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut finger: Local<Finger>,
    mut touches: MessageWriter<TouchInput>,
    mut events: MessageWriter<WindowEvent>,
) {
    let (entity, window) = *window;
    let step = session.step();
    let next = if step.phase() != finger.phase {
        // It lifts between phases, so each starts with a touch of its own.
        finger.phase = step.phase();
        None
    } else {
        match step {
            Step::Playing(Phase::Scroll, at) => {
                let from = Vec2::new(window.width() / 2.0, window.height() * 0.8);
                Some(from - Vec2::Y * reach(at))
            }
            // Where it landed, while it is down.
            Step::Playing(Phase::Press, at) if down(at) => finger.down.or_else(|| {
                let button = session.button.as_ref()?.entity;
                let (node, at) = nodes.get(button).ok()?;
                Some(middle(node, at))
            }),
            _ => None,
        }
    };
    let (phase, position) = match (finger.down, next) {
        (None, Some(at)) => (TouchPhase::Started, at),
        (Some(before), Some(at)) if before != at => (TouchPhase::Moved, at),
        (Some(at), None) => (TouchPhase::Ended, at),
        _ => return,
    };
    finger.down = next;
    let touch = TouchInput {
        phase,
        position,
        window: entity,
        force: None,
        id: 1,
    };
    touches.write(touch);
    events.write(touch.into());
}

/// Opens and closes the dropdowns as the script has them in this frame.
fn open_dropdowns(session: Res<Session>, mut dropdowns: Query<&mut Dropdown>) {
    let open = matches!(session.step(), Step::Playing(Phase::Dropdown, at) if down(at));
    for mut dropdown in &mut dropdowns {
        if dropdown.open != open {
            dropdown.open = open;
        }
    }
}

/// Makes sure a report can be written to `path`, and that none is there:
/// one left from an earlier run could be taken for this one's.
///
/// # Errors
///
/// If `path` can't be written to.
pub fn clear(path: &str) -> std::io::Result<()> {
    std::fs::File::create(path)?;
    std::fs::remove_file(path)
}

/// Takes the time of the update that is ending, and counts what it did of
/// what its phase is there to do.
fn end_frame(
    mut session: ResMut<Session>,
    scrolls: Query<(Entity, &ScrollPosition), With<Scroll>>,
    states: Query<&VisualState, Changed<VisualState>>,
    popups: Query<&InheritedVisibility, (With<DropdownPopup>, Changed<InheritedVisibility>)>,
    mut were: Local<EntityHashMap<f32>>,
) {
    let mut scrolled = 0.0;
    for (scroll, position) in &scrolls {
        let was = were.insert(scroll, position.y).unwrap_or(position.y);
        scrolled += f64::from((position.y - was).abs());
    }
    let Some((began, Step::Playing(phase, _))) = session.frame else {
        return;
    };
    let count = match phase {
        Phase::Idle => 0.0,
        Phase::Scroll => scrolled,
        Phase::Press => {
            let pressed = states.iter().filter(|s| **s == VisualState::Pressed);
            pressed.count() as f64
        }
        // A popup is hidden until it is placed, a frame after it is built.
        Phase::Dropdown => popups.iter().filter(|shown| shown.get()).count() as f64,
    };
    let took = began.elapsed().as_secs_f64() * 1000.0;
    let measured = &mut session.measured[phase as usize];
    measured.updates.push(took);
    measured.count += count;
}

/// Why the times in `window` don't compare with another run's, if it isn't
/// the size asked for: a system may give it another, or a hand resize it.
fn window_fault(window: &Window) -> Option<String> {
    // Within a dp: a window has whole pixels, at any scale.
    let asked = Vec2::new(SIZE.0 as f32, SIZE.1 as f32);
    if (window.size() - asked).abs().max_element() < 1.0 {
        return None;
    }
    Some(format!("the window is {} dp, not {asked}", window.size()))
}

/// The memory the system holds for the program, in MiB, where it says.
fn memory_mib() -> Option<f64> {
    memory_stats::memory_stats().map(|memory| memory.physical_mem as f64 / (1024.0 * 1024.0))
}

/// Writes what the session came to once it is over, and quits: with an
/// error if its times are no good.
fn finish(
    mut session: ResMut<Session>,
    window: Single<&Window, With<PrimaryWindow>>,
    dropdowns: Query<(), With<Dropdown>>,
    mut exit: MessageWriter<AppExit>,
) {
    if session.step() != Step::Over {
        return;
    }
    session.finished = true;
    let mut faults = Vec::new();
    if session.covered {
        faults.push("the window was covered".to_owned());
    }
    faults.extend(window_fault(&window));
    let mut phases = serde_json::Map::new();
    for (phase, measured) in Phase::ALL.into_iter().zip(&session.measured) {
        // With no dropdown to open, its phase is another idle one.
        if phase == Phase::Dropdown && dropdowns.is_empty() {
            continue;
        }
        let mut report = measured.report(phase);
        if phase == Phase::Press {
            report["button"] = json!(session.button.as_ref().map(|button| &button.label));
        }
        phases.insert(phase.name().to_owned(), report);
        faults.extend(measured.fault(phase));
    }
    let second_update = session
        .second_update
        .map(|second| (second - session.started).as_secs_f64() * 1000.0);
    let report = json!({
        "screen": session.screen,
        "optimized": !cfg!(debug_assertions),
        "window": {
            "physical_width": window.physical_width(),
            "physical_height": window.physical_height(),
            "scale_factor": window.scale_factor(),
        },
        "faults": faults,
        "second_update_ms": second_update,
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

/// Quitting before the session is over, as closing the window does, leaves
/// no report: that is an error, not a success.
fn refuse_early_exit(session: Res<Session>, mut exits: ResMut<Messages<AppExit>>) {
    if !session.finished && !exits.is_empty() {
        error!("quit before the session was over: nothing is written");
        exits.write(AppExit::error());
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    use bevy::{
        ecs::message::MessageCursor, picking::events::PointerClick, window::WindowResolution,
    };
    use headless_ui::{
        headless::{Pager, Stepper},
        overscroll::{Edge, Overscroll},
        scroll::ScrollDrag,
    };
    use ui_testkit::{DT, frames, layout_app, load_faces, one};

    use super::*;
    use crate::Screen;

    /// `screen`, its faces in, and its session about to begin by a clock of
    /// 60 frames a second, which the kit's own follows. Nothing is drawn.
    fn playing(screen: Screen, path: &str) -> App {
        let mut app = layout_app(SIZE.0, SIZE.1, ());
        crate::show(&mut app, screen);
        match screen {
            Screen::Pastel => {
                use pastel_ui::theme::{FONT_BODY, FONT_FLOURISH, FONT_HAND};
                load_faces(&mut app, [FONT_BODY, FONT_HAND, FONT_FLOURISH]);
            }
            Screen::Neon | Screen::Gallery => {
                use neon_ui::theme::{FONT, FONT_DISPLAY};
                load_faces(&mut app, [FONT, FONT_DISPLAY]);
            }
        }
        frames(&mut app, 60);
        add_session(&mut app, screen.name(), path.to_owned(), Instant::now());
        app
    }

    /// Runs a frame, the clock a 60th of a second on.
    fn step(app: &mut App) {
        app.world_mut().resource_mut::<Clock>().0 += Duration::from_secs_f32(DT);
        app.update();
    }

    /// A path no other run writes its report to.
    fn report_path() -> String {
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        let run = RUNS.fetch_add(1, Ordering::Relaxed);
        let file = format!("showcase-{}-{run}.json", std::process::id());
        std::env::temp_dir().join(file).display().to_string()
    }

    /// Runs the session until the app quits, `look`ing at each frame, and
    /// returns how it quit and what it wrote.
    fn run(screen: Screen, mut look: impl FnMut(&mut App, Step)) -> (AppExit, Value) {
        let path = report_path();
        let mut app = playing(screen, &path);
        let exit = loop {
            step(&mut app);
            let now = app.world().resource::<Session>().step();
            look(&mut app, now);
            if let Some(exit) = app.should_exit() {
                break exit;
            }
        };
        let report = std::fs::read_to_string(&path).expect("a report");
        std::fs::remove_file(&path).expect("it was just read");
        (exit, serde_json::from_str(&report).expect("JSON"))
    }

    /// The gallery's whole session, frame by frame: popups are up only in
    /// the dropdown's phase, and each tap is picked, and clicks, in the
    /// very frame the finger lifts.
    ///
    /// Wrong answers: opening the dropdown by a clock read again, so its
    /// first frame counts as a press; touches sent after picking has read
    /// the window's events, which the kit then sees a frame before picking
    /// does, and takes for taps too quick to have been picked.
    #[test]
    fn a_session_plays_each_phase_in_its_own_frames() {
        let mut clicks = Vec::new();
        let (mut lifts, mut click_reader) = (MessageCursor::default(), MessageCursor::default());
        let mut taps = 0;
        let (exit, report) = run(Screen::Gallery, |app, now| {
            let world = app.world_mut();
            let mut popups = world.query::<&DropdownPopup>();
            let open = popups.iter(world).count();
            assert!(open == 0 || now.phase() == Some(Phase::Dropdown), "{now:?}");
            let lifted = lifts
                .read(world.resource::<Messages<TouchInput>>())
                .filter(|touch| touch.phase == TouchPhase::Ended)
                .count();
            let clicked = click_reader
                .read(world.resource::<Messages<PointerClick>>())
                .count();
            if now.phase() == Some(Phase::Press) && taps < 5 {
                // The first to lift ends the scroll.
                taps += lifted;
                clicks.push((lifted, clicked));
            }
        });
        assert_eq!(exit, AppExit::Success, "{report:#}");
        assert_eq!(report["phases"]["press"]["presses_shown"], 4.0);
        assert_eq!(report["phases"]["dropdown"]["popups_shown"], 4.0);
        let lifts: Vec<_> = clicks.iter().filter(|(lifted, _)| *lifted > 0).collect();
        assert_eq!(lifts.len(), 5, "the scroll, and four taps");
        assert!(lifts[1..].iter().all(|lift| **lift == (1, 1)), "{lifts:?}");
        for phase in Phase::ALL {
            let frames = &report["phases"][phase.name()]["frame"]["count"];
            let frames = frames.as_u64().unwrap_or_default();
            assert!((239..=241).contains(&frames), "{phase:?}: {frames} frames");
        }
    }

    /// On every screen the finger moves the content there and back, and
    /// neither pulls it past an edge, which would light a glow, nor flings
    /// it as it lifts, which would move it in the next phase.
    ///
    /// Wrong answers: stroking from where the finger landed, the first of
    /// which only gets a drag going, so that the way back ends past the top;
    /// a window so tall that a screen hasn't the room.
    #[test]
    fn scrolling_stays_clear_of_the_edges() {
        for screen in Screen::ALL {
            let mut lifted = false;
            run(screen, |app, now| {
                let world = app.world_mut();
                let mut scrolls = world.query::<(&ScrollDrag, &Overscroll)>();
                for (drag, overscroll) in scrolls.iter(world) {
                    let lit = [Edge::Top, Edge::Bottom].map(|edge| overscroll.glow(edge));
                    assert_eq!(lit, [0.0; 2], "{screen:?} {now:?}");
                    assert!(!drag.flinging(), "{screen:?} {now:?}");
                }
                lifted |= now.phase() == Some(Phase::Press);
            });
            assert!(lifted, "{screen:?}");
        }
    }

    /// Every screen has a button to tap, the same one each time, and its
    /// taps show but change nothing else: no popup, no other number or page.
    ///
    /// Wrong answers: tapping whichever button comes first, which may be a
    /// stepper's key that is disabled at the end of its range; only looking
    /// among those in view, of which pastel has none.
    #[test]
    fn taps_land_on_a_button_that_changes_nothing() {
        for (screen, button) in [
            (Screen::Pastel, "Later"),
            (Screen::Neon, "LATER"),
            (Screen::Gallery, "FIRST"),
        ] {
            let mut before = None;
            let (_, report) = run(screen, |app, now| {
                let world = app.world_mut();
                let mut numbers = world.query::<AnyOf<(&Stepper, &Pager)>>();
                let numbers: Vec<_> = numbers
                    .iter(world)
                    .map(|(stepper, pager)| (stepper.copied(), pager.copied()))
                    .collect();
                assert!(!numbers.is_empty(), "{screen:?}");
                let before = before.get_or_insert_with(|| numbers.clone());
                assert_eq!(*before, numbers, "{screen:?} {now:?}");
            });
            let press = &report["phases"]["press"];
            assert_eq!(press["presses_shown"], 4.0, "{screen:?}");
            assert_eq!(press["button"], button, "{screen:?}");
        }
    }

    /// An app that quits before the session is over, as one whose window is
    /// closed does, quits with an error, and writes nothing.
    #[test]
    fn quitting_early_is_an_error() {
        let path = report_path();
        let mut app = playing(Screen::Neon, &path);
        frames(&mut app, 10);
        assert_eq!(app.should_exit(), None);
        app.world_mut().write_message(AppExit::Success);
        step(&mut app);
        assert_eq!(app.should_exit(), Some(AppExit::error()));
        assert!(!std::path::Path::new(&path).exists());

        // Even in the frame the session ends in, whose window is gone.
        let mut app = playing(Screen::Neon, &path);
        frames(&mut app, 2);
        app.world_mut().resource_mut::<Clock>().0 += Duration::from_secs(60);
        let window = one::<PrimaryWindow>(&mut app);
        app.world_mut().despawn(window);
        app.world_mut().write_message(AppExit::Success);
        app.update();
        assert_eq!(app.world().resource::<Session>().step(), Step::Over);
        assert_eq!(app.should_exit(), Some(AppExit::error()));
    }

    /// The report of a run before is gone once the next one starts, and a
    /// path that can't be written is known before the session is played.
    #[test]
    fn a_run_starts_without_a_report() {
        let path = report_path();
        std::fs::write(&path, "the run before").unwrap();
        assert!(clear(&path).is_ok());
        assert!(!std::path::Path::new(&path).exists());
        assert!(clear(&path).is_ok(), "nothing to remove");
        assert!(clear(&format!("{path}/in/no/directory.json")).is_err());
    }

    /// A report that can't be written is an error, however good its times.
    #[test]
    fn a_report_that_is_not_written_is_an_error() {
        let mut app = playing(Screen::Gallery, "/no/such/directory/report.json");
        while app.should_exit().is_none() {
            step(&mut app);
        }
        assert_eq!(app.should_exit(), Some(AppExit::error()));
    }

    /// A window covered while it was timed spoils the run; one that was
    /// uncovered again before doesn't.
    ///
    /// Wrong answers: holding a covering in the warm-up against the run;
    /// forgetting one that the system told of before the timing started, or
    /// one over within a frame.
    #[test]
    fn a_covering_counts_only_while_the_window_is_timed() {
        // What the system tells in the frame that ends at each time.
        let covered = |told: [(f64, &[bool]); 4]| {
            let started = Instant::now();
            let mut app = App::new();
            add_session(&mut app, "none", String::new(), started);
            let mut session = app.world_mut().remove_resource::<Session>().unwrap();
            for (at, occlusions) in told {
                session.begin_frame(started + Duration::from_secs_f64(at), occlusions);
            }
            session.covered
        };
        let (timed, later) = (WARM_UP + 1.0, WARM_UP + 1.1);
        assert!(!covered([
            (0.0, &[]),
            (0.1, &[]),
            (timed, &[]),
            (later, &[])
        ]));
        assert!(!covered([
            (0.0, &[]),
            (0.1, &[true]),
            (timed, &[false]),
            (later, &[])
        ]));
        assert!(covered([
            (0.0, &[]),
            (0.1, &[true]),
            (timed, &[]),
            (later, &[])
        ]));
        assert!(covered([
            (0.0, &[]),
            (0.1, &[]),
            (timed, &[]),
            (later, &[true, false])
        ]));
    }

    /// A window of another size is a fault, whatever its scale; a rounding
    /// to whole pixels isn't.
    #[test]
    fn a_window_of_another_size_is_a_fault() {
        let window = |width, height, scale| {
            let resolution = WindowResolution::new(width, height).with_scale_factor_override(scale);
            window_fault(&Window {
                resolution,
                ..default()
            })
        };
        assert_eq!(window(412, 480, 1.0), None);
        assert_eq!(window(824, 960, 2.0), None);
        assert_eq!(window(618, 721, 1.5), None);
        assert!(window(412, 480, 2.0).is_some());
        assert!(window(412, 470, 1.0).is_some());
    }

    /// Phases follow one another from the end of the warm-up, each starting
    /// anew, and nothing is measured before or after.
    #[test]
    fn the_session_goes_through_its_phases_in_turn() {
        assert_eq!(Step::at(0.0), Step::WarmUp);
        assert_eq!(Step::at(WARM_UP - 0.01), Step::WarmUp);
        for (i, phase) in Phase::ALL.into_iter().enumerate() {
            let start = WARM_UP + PHASE * i as f64;
            assert_eq!(Step::at(start), Step::Playing(phase, 0.0));
            assert_eq!(Step::at(start + 1.5), Step::Playing(phase, 1.5));
            assert_eq!(phase as usize, i, "its place in the times");
        }
        let end = WARM_UP + PHASE * Phase::ALL.len() as f64;
        assert_eq!(Step::at(end), Step::Over);
    }

    /// A frame's time is put down to the phase it began in, however far it
    /// ran into the next, the session's last frame included.
    ///
    /// Wrong answers: putting it down to the phase it ended in; dropping the
    /// frame the session ends in.
    #[test]
    fn a_frame_belongs_to_the_phase_it_began_in() {
        let started = Instant::now();
        let mut app = App::new();
        add_session(&mut app, "none", String::new(), started);
        let mut session = app.world_mut().remove_resource::<Session>().unwrap();
        // The script starts with the second frame, a second in.
        session.begin_frame(started, &[]);
        let mut begin = |at: f64| {
            session.begin_frame(started + Duration::from_secs_f64(1.0 + at), &[]);
            session.step()
        };
        assert_eq!(begin(0.0), Step::WarmUp);
        let idle = WARM_UP + PHASE - 0.25;
        assert_eq!(begin(idle).phase(), Some(Phase::Idle));
        assert_eq!(begin(idle + 0.5).phase(), Some(Phase::Scroll));
        let last = WARM_UP + 4.0 * PHASE - 0.25;
        assert_eq!(begin(last).phase(), Some(Phase::Dropdown));
        assert_eq!(begin(last + 1.0), Step::Over);
        let times = session.measured.map(|phase| phase.frames);
        let long = (last - idle - 0.5) * 1000.0;
        assert_eq!(times, [vec![500.0], vec![long], vec![], vec![1000.0]]);
    }

    /// The finger leads up from where it landed, strokes from there and
    /// back, and is still for the rest of the phase.
    #[test]
    fn the_finger_leads_up_strokes_and_holds() {
        let close = |at: f64, dp: f32| assert!((reach(at) - dp).abs() < 1e-3, "{at}");
        close(0.0, 0.0);
        close(0.1, 12.0);
        close(0.2, 24.0);
        // A stroke takes 0.9 s.
        close(0.2 + 0.225, 54.0);
        close(0.2 + 0.45, 84.0);
        close(0.2 + 0.9, 24.0);
        close(0.2 + 3.5 * 0.9, 84.0);
        close(3.8, 24.0);
        close(3.99, 24.0);
    }

    #[test]
    fn every_other_beat_is_down() {
        let beats = [0.0, 0.49, 0.5, 0.99, 1.0].map(down);
        assert_eq!(beats, [true, true, false, false, true]);
    }

    /// Nearest rank: a time that was measured, never one between two.
    ///
    /// Wrong answer: rounding the rank down, which hides the slowest of a
    /// few.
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
    ///
    /// Wrong answer: taking the times as they come, unsorted.
    #[test]
    fn a_summary_gives_the_share_of_frames_over_each_budget() {
        let times = vec![20.0, 1.0, 10.0, 1000.0 / 120.0, 2.0];
        let summary = summary(times);
        assert_eq!(summary["count"], 5);
        assert_eq!(summary["over_60hz_percent"], 20.0);
        assert_eq!(summary["over_120hz_percent"], 40.0);
        assert_eq!(summary["max_ms"], 20.0);
        assert_eq!(summary["p50_ms"], 1000.0 / 120.0);
        assert_eq!(super::summary(Vec::new()), Value::Null);
    }

    /// A phase that did less than its script, or more, is a fault, and its
    /// times are still reported; the idle one has nothing to show.
    ///
    /// Wrong answer: taking anything but nothing for enough.
    #[test]
    fn a_phase_that_strays_from_its_script_is_a_fault() {
        let measured = |count| Measured {
            frames: vec![2.0],
            updates: vec![1.0],
            count,
        };
        let faulty = |phase, counts: &[f64]| -> Vec<bool> {
            let fault = |&count| measured(count).fault(phase).is_some();
            counts.iter().map(fault).collect()
        };
        assert_eq!(faulty(Phase::Idle, &[0.0]), [false]);
        for phase in [Phase::Press, Phase::Dropdown] {
            let faults = faulty(phase, &[0.0, 1.0, 3.0, 4.0, 5.0]);
            assert_eq!(faults, [true, true, true, false, true], "{phase:?}");
        }
        let faults = faulty(Phase::Scroll, &[0.0, 0.3, 450.0, 460.0, 500.0, 510.0]);
        assert_eq!(faults, [true, true, true, false, false, true]);

        let short = measured(120.44);
        let fault = "scroll: scrolled_dp came to 120.4, not 456 to 504";
        assert_eq!(short.fault(Phase::Scroll).as_deref(), Some(fault));
        let report = short.report(Phase::Scroll);
        assert_eq!(report["scrolled_dp"], 120.4);
        assert_eq!(report["frame"]["p50_ms"], 2.0);
        assert_eq!(report["update"]["p50_ms"], 1.0);
        let never = Measured::default().fault(Phase::Idle);
        assert_eq!(never.as_deref(), Some("idle: no frames"));
    }
}
