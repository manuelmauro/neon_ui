//! What the kits allocate, with nothing drawn (`just bench-memory`): each
//! frame, for a screen, and whether showing it again and again grows.
//!
//! The counts come from this program's own allocator, so they leave out
//! what the system and the GPU's driver hold.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

use benches::{Kit, Moment, Steady, bare_app, showing};
use bevy::app::App;
use ui_testkit::frames;

/// The system's allocator, counting.
struct Counting;

/// Allocations made so far, and the bytes they asked for.
static MADE: AtomicUsize = AtomicUsize::new(0);
static ASKED: AtomicUsize = AtomicUsize::new(0);
/// Bytes held now, and the most held since the peak was last reset.
static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn count(bytes: usize) {
    MADE.fetch_add(1, Relaxed);
    ASKED.fetch_add(bytes, Relaxed);
    let held = HELD.fetch_add(bytes, Relaxed) + bytes;
    PEAK.fetch_max(held, Relaxed);
}

// SAFETY: every call is the system allocator's own, with the same arguments;
// counting touches only atomics, and allocates nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller keeps `alloc`'s contract.
        let at = unsafe { System.alloc(layout) };
        if !at.is_null() {
            count(layout.size());
        }
        at
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller keeps `alloc_zeroed`'s contract.
        let at = unsafe { System.alloc_zeroed(layout) };
        if !at.is_null() {
            count(layout.size());
        }
        at
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: the caller keeps `dealloc`'s contract.
        unsafe { System.dealloc(at, layout) };
        HELD.fetch_sub(layout.size(), Relaxed);
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller keeps `realloc`'s contract.
        let moved = unsafe { System.realloc(at, layout, size) };
        if !moved.is_null() {
            // The old block is given back only once the new one is there.
            count(size);
            HELD.fetch_sub(layout.size(), Relaxed);
        }
        moved
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Frames the steady screens are averaged over: ten seconds' worth.
const FRAMES: usize = 600;

/// Times a screen is shown and despawned to see whether it grows.
const SHOWINGS: usize = 50;

fn held() -> usize {
    HELD.load(Relaxed)
}

/// `bytes` in KiB.
fn kib(bytes: usize) -> f64 {
    bytes as f64 / 1024.0
}

/// Bytes gained (or lost) from `before` to `after`, in KiB.
fn gained(before: usize, after: usize) -> f64 {
    kib(after) - kib(before)
}

/// Runs a frame, and counts the allocations it made and the bytes they
/// asked for.
fn counted(app: &mut App) -> (usize, usize) {
    let (made, asked) = (MADE.load(Relaxed), ASKED.load(Relaxed));
    app.update();
    (MADE.load(Relaxed) - made, ASKED.load(Relaxed) - asked)
}

/// Prints what each of `times` frames allocates, on average.
fn per_frame(name: &str, times: usize, mut frame: impl FnMut() -> (usize, usize)) {
    let (made, asked) = (0..times)
        .map(|_| frame())
        .fold((0, 0), |sum, frame| (sum.0 + frame.0, sum.1 + frame.1));
    println!(
        "{name:<24} {:>10.1} {:>10.1}",
        made as f64 / times as f64,
        kib(asked) / times as f64
    );
}

/// Prints what each frame of a steady screen allocates.
fn steady(name: &str, mut screen: Steady) {
    // Tables and queues grow to their size in the first few.
    for _ in 0..60 {
        screen.frame(App::update);
    }
    per_frame(name, FRAMES, || screen.frame(counted));
}

fn main() {
    println!("{:<24} {:>10} {:>10}", "each frame", "allocs", "KiB");
    steady("bare", Steady::bare());
    for kit in Kit::ALL {
        let name = kit.name();
        steady(&format!("{name} idle"), Steady::idle(kit, kit.tea_party()));
        steady(
            &format!("{name} idle, 1000 rows"),
            Steady::idle(kit, kit.list(1000)),
        );
        steady(
            &format!("{name} easing, 100 rows"),
            Steady::easing(kit, 100),
        );
        steady(
            &format!("{name} scrolling, 100"),
            Steady::scrolling(kit, 100),
        );
    }
    steady("neon panning", Steady::panning());

    println!("\n{:<24} {:>10} {:>10}", "an app, KiB", "held", "peak");
    let start = |name: &str, build: &dyn Fn() -> App| {
        let before = held();
        PEAK.store(before, Relaxed);
        let mut app = build();
        frames(&mut app, 10);
        println!(
            "{name:<24} {:>10.0} {:>10.0}",
            gained(before, held()),
            gained(before, PEAK.load(Relaxed))
        );
    };
    start("bare", &|| bare_app());
    for kit in Kit::ALL {
        start(kit.name(), &|| kit.app());
        start(&format!("{} with its faces", kit.name()), &|| kit.ready());
        start(&format!("{} tea party", kit.name()), &|| {
            showing(kit.ready(), kit.tea_party())
        });
    }

    println!("\n{:<24} {:>10}", "shown again, KiB", "a showing");
    for kit in Kit::ALL {
        let mut screen = Moment::screen_appears(kit);
        let mut show = |times| {
            for _ in 0..times {
                screen.frame(App::update);
            }
            held()
        };
        // Tables and queues grow to their size in the first few.
        let before = show(SHOWINGS);
        let grown = gained(before, show(SHOWINGS)) / SHOWINGS as f64;
        println!("{:<24} {grown:>+10.2}", kit.name());
    }
}
