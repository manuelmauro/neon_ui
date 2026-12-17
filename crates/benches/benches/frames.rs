//! How long whole frames take, with layout, text and picking but nothing
//! drawn (`just bench`). `idle/bare` is Bevy's own share: what a kit costs
//! is what is over it.
//!
//! Compare runs on one quiet machine, back to back.

use std::{
    hint::black_box,
    time::{Duration, Instant},
};

use benches::{Kit, Scenario, bare_app};
use bevy::app::App;
use criterion::{Criterion, criterion_group, criterion_main};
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
    let mut group = c.benchmark_group("startup");
    group.bench_function("bare", |b| {
        b.iter_with_large_drop(|| {
            let mut app = bare_app();
            app.update();
            app
        });
    });
    for kit in Kit::ALL {
        group.bench_function(kit.name(), |b| {
            b.iter_with_large_drop(|| {
                let mut app = kit.app();
                app.update();
                app
            });
        });
    }
    group.bench_function("pastel/patterns", |b| {
        b.iter_with_large_drop(|| Pattern::ALL.map(|pattern| black_box(pattern).image()));
    });
    group.bench_function("pastel/swashes", |b| {
        b.iter_with_large_drop(|| Swash::ALL.map(|swash| black_box(swash).image()));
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
