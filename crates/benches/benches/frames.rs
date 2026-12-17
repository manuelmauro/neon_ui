//! How long whole frames take, with layout, text and picking but nothing
//! drawn (`just bench`). `idle/bare` is Bevy's own share: what a kit costs
//! is what is over it.
//!
//! Compare runs on one quiet machine, back to back.

use std::{
    hint::black_box,
    time::{Duration, Instant},
};

use benches::{Kit, Moment, Steady, bare_app};
use bevy::app::App;
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use pastel_ui::{calligraphy::Swash, pattern::Pattern};

/// Runs a frame, and says how long it took.
fn timed(app: &mut App) -> Duration {
    let start = Instant::now();
    app.update();
    start.elapsed()
}

/// Times the frames of a steady screen, and not the player's input.
fn steady(c: &mut Criterion, group: &str, id: BenchmarkId, mut screen: Steady) {
    c.benchmark_group(group).bench_function(id, |b| {
        b.iter_custom(|times| (0..times).map(|_| screen.frame(timed)).sum());
    });
}

/// Times the one frame of a moment, and not what readies it or puts it
/// back.
fn moment(c: &mut Criterion, group: &str, id: &str, mut moment: Moment) {
    c.benchmark_group(group)
        // Each is followed by a second of frames that aren't timed.
        .sample_size(30)
        .bench_function(id, |b| {
            b.iter_custom(|times| (0..times).map(|_| moment.frame(timed)).sum());
        });
}

fn idle(c: &mut Criterion) {
    steady(
        c,
        "idle",
        BenchmarkId::from_parameter("bare"),
        Steady::bare(),
    );
    for kit in Kit::ALL {
        let name = kit.name();
        let id = BenchmarkId::new(name, "tea_party");
        steady(c, "idle", id, Steady::idle(kit, kit.tea_party()));
        for rows in [10, 100, 1000] {
            let id = BenchmarkId::new(name, rows);
            steady(c, "idle", id, Steady::idle(kit, kit.list(rows)));
        }
    }
}

fn moving(c: &mut Criterion) {
    for kit in Kit::ALL {
        let name = kit.name();
        for rows in [10, 100] {
            let id = BenchmarkId::new(name, rows);
            steady(c, "easing", id, Steady::easing(kit, rows));
        }
        let id = BenchmarkId::new(name, 100);
        steady(c, "scrolling", id, Steady::scrolling(kit, 100));
        let id = BenchmarkId::new(name, 100);
        steady(c, "overscrolling", id, Steady::overscrolling(kit, 100));
        let id = BenchmarkId::new(name, 100);
        steady(c, "fading", id, Steady::fading(kit, 100));
    }
    let id = BenchmarkId::from_parameter("neon");
    steady(c, "panning", id, Steady::panning());
}

fn moments(c: &mut Criterion) {
    for kit in Kit::ALL {
        let name = kit.name();
        moment(c, "screen_appears", name, Moment::screen_appears(kit));
        moment(c, "palette_swaps", name, Moment::palette_swaps(kit));
        moment(c, "text_grows", name, Moment::text_grows(kit));
    }
    moment(c, "popup_spawns", "neon", Moment::popup_spawns());
    moment(c, "chart_redraws", "neon", Moment::chart_redraws());
}

/// What a kit adds to a game's start: the app built and its first frame
/// run. Pastel draws its patterns and swashes in it.
fn startup(c: &mut Criterion) {
    let mut group = c.benchmark_group("startup");
    group.sample_size(30);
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

criterion_group!(benches, idle, moving, moments, startup);
criterion_main!(benches);
