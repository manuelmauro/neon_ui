//! Each scenario does what its name says, so a benchmark times that and
//! not a screen at rest.

use std::collections::BTreeMap;

use benches::{Kit, Moment, Steady};
use bevy::prelude::*;
use headless_ui::scroll::Scroll;
use ui_testkit::{all, changes_in_a_frame, one, rect};

/// The `component`s a measured frame of `moment` writes.
fn written(moment: &mut Moment, component: &str) -> usize {
    moment.begin();
    let changes = changes_in_a_frame(&mut moment.app);
    changes.get(component).copied().unwrap_or_default()
}

fn at_rest() -> BTreeMap<String, usize> {
    changes_in_a_frame(&mut Steady::bare().app)
}

#[test]
fn an_idle_list_shows_its_rows_and_rests() {
    for kit in Kit::ALL {
        let nodes = |rows| {
            let mut screen = Steady::idle(kit, kit.list(rows));
            assert_eq!(changes_in_a_frame(&mut screen.app), at_rest(), "{kit:?}");
            all::<With<bevy::ui_widgets::Checkbox>>(&mut screen.app).len()
        };
        assert_eq!((nodes(3), nodes(10)), (3, 10), "{kit:?}");
    }
}

#[test]
fn every_row_eases_for_as_long_as_it_is_timed() {
    for kit in Kit::ALL {
        let mut screen = Steady::easing(kit, 7);
        for _ in 0..300 {
            screen.frame();
        }
        let changes = changes_in_a_frame(&mut screen.app);
        assert_eq!(changes.get("SkinState"), Some(&7), "{kit:?}: {changes:?}");
    }
}

#[test]
fn the_finger_moves_the_content_every_frame() {
    let scrolling = Kit::ALL.map(|kit| {
        let mut screen = Steady::scrolling(kit, 100);
        let scroll = one::<Scroll>(&mut screen.app);
        let row = screen.app.world().get::<Children>(scroll).unwrap()[0];
        (screen, row)
    });
    let mut panning = Steady::panning();
    let page = all::<With<headless_ui::headless::CarouselPage>>(&mut panning.app)[0];
    for (mut screen, content) in scrolling.into_iter().chain([(panning, page)]) {
        let mut at = rect(&screen.app, content).min;
        for frame in 0..200 {
            screen.frame();
            let now = rect(&screen.app, content).min;
            let moved = (now - at).length();
            assert!((moved - 10.0).abs() < 0.51, "frame {frame}: {moved} dp");
            at = now;
        }
    }
}

/// The measured frame does the work, the first time and after being put
/// back.
#[test]
fn a_moment_happens_in_its_frame_each_time() {
    let of_each_kit = Kit::ALL.into_iter().flat_map(|kit| {
        [
            ("appears", Moment::screen_appears(kit), "ChildOf"),
            ("palette", Moment::palette_swaps(kit), "SkinState"),
            ("text", Moment::text_grows(kit), "ComputedNode"),
        ]
    });
    let of_neon = [
        ("dropdown", Moment::dropdown_opens(), "ChildOf"),
        ("chart", Moment::chart_redraws(), "ChildOf"),
    ];
    for (name, mut moment, writes) in of_each_kit.chain(of_neon) {
        let first = written(&mut moment, writes);
        assert!(first > 0, "{name}");
        for _ in 0..2 {
            moment.end();
            assert_eq!(
                changes_in_a_frame(&mut moment.app).get(writes),
                None,
                "{name}"
            );
            assert_eq!(written(&mut moment, writes), first, "{name}");
        }
    }
}
