//! How long whole frames take, with layout, text and picking but nothing
//! drawn (`just bench`). `idle/plain` is the neon list's nodes and text with
//! no kit: what neon costs at rest is what `idle/neon` is over it, at as many
//! rows. `idle/bare`, an app with one empty node, is only the least a frame
//! takes, since Bevy's own layout, text and picking grow with the nodes.
//!
//! The systems run on one thread: the workspace's Bevy leaves out
//! `multi_threaded`, which a game most likely turns on.
//!
//! Compare runs on one quiet machine, back to back.

use std::{
    hint::black_box,
    time::{Duration, Instant},
};

use benches::{Kit, Scenario, bare_app};
use bevy::app::App;
use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use pastel_ui::{calligraphy::Swash, pattern::Pattern};

/// Runs a frame, and says how long it took.
fn timed(app: &mut App) -> Duration {
    let start = Instant::now();
    app.update();
    start.elapsed()
}

/// Times the frames of each steady screen, and not the player's input.
fn steady(c: &mut Criterion) {
    for Scenario { id, ready } in benches::steady() {
        // Criterion calls the closure more than once, and not at all for
        // what is filtered out.
        let mut screen = None;
        c.bench_function(&id, |b| {
            let screen = screen.get_or_insert_with(&ready);
            b.iter_custom(|times| (0..times).map(|_| screen.frame(timed)).sum());
        });
    }
}

/// Times the one frame of each moment, and not what readies it or puts it
/// back.
fn moments(c: &mut Criterion) {
    for Scenario { id, ready } in benches::moments() {
        let mut moment = None;
        c.bench_function(&id, |b| {
            let moment = moment.get_or_insert_with(&ready);
            b.iter_custom(|times| (0..times).map(|_| moment.frame(timed)).sum());
        });
    }
}

/// What a kit adds to a game's start: the app built and its first frame
/// run. Pastel draws its patterns and swashes in it.
fn startup(c: &mut Criterion) {
    each_dropped(c, "startup/bare", || started(bare_app()));
    for kit in Kit::ALL {
        let id = format!("startup/{}", kit.name());
        each_dropped(c, &id, || started(kit.app()));
    }
    each_dropped(c, "startup/pastel/patterns", || {
        Pattern::ALL.map(|pattern| black_box(pattern).image())
    });
    each_dropped(c, "startup/pastel/swashes", || {
        Swash::ALL.map(|swash| black_box(swash).image())
    });
}

/// `app`, its first frame run.
fn started(mut app: App) -> App {
    app.update();
    app
}

/// Times `build`, and drops what it built, untimed, before the next: a
/// batch of apps kept together would each start in a fuller memory than a
/// game does.
fn each_dropped<T>(c: &mut Criterion, id: &str, mut build: impl FnMut() -> T) {
    c.bench_function(id, |b| {
        b.iter_batched(|| (), |()| build(), BatchSize::PerIteration);
    });
}

criterion_group!(frames, steady);
criterion_group! {
    name = once;
    // Fewer samples: a second of frames that aren't timed follows each
    // moment, and each start builds an app.
    config = Criterion::default().sample_size(30);
    targets = moments, startup
}
criterion_main!(frames, once);
