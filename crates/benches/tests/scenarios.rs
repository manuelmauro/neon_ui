//! Each scenario does what its name says, so a benchmark times that and
//! not a screen at rest.

use std::collections::BTreeMap;

use benches::{Kit, Moment, Steady};
use bevy::{
    prelude::*,
    text::{FontAtlas, FontAtlasSet},
};
use headless_ui::{
    headless::DropdownPopup,
    overscroll::{Edge, Overscroll},
    scroll::Scroll,
};
use ui_testkit::{all, changes_in_a_frame, one, rect};

/// The `component`s a measured frame of `moment` writes.
fn written(moment: &mut Moment, component: &str) -> usize {
    let changes = moment.frame(changes_in_a_frame);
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

/// The plain list is the neon list without the kit: as many nodes and
/// labels, its rows laid out where the kit's are, and at rest like it.
#[test]
fn a_plain_list_is_laid_out_as_the_kits() {
    let [plain, neon] = [
        Steady::plain(10),
        Steady::idle(Kit::Neon, Kit::Neon.list(10)),
    ]
    .map(|mut screen| {
        assert_eq!(changes_in_a_frame(&mut screen.app), at_rest());
        let rows = all::<With<bevy::ui_widgets::Checkbox>>(&mut screen.app);
        let places: Vec<Rect> = rows.iter().map(|&row| rect(&screen.app, row)).collect();
        let nodes = all::<With<Node>>(&mut screen.app).len();
        let labels = all::<With<Text>>(&mut screen.app).len();
        (nodes, labels, places)
    });
    assert_eq!(plain, neon);
    assert_eq!(plain.1, 10);
}

#[test]
fn every_row_eases_for_as_long_as_it_is_timed() {
    for kit in Kit::ALL {
        let mut screen = Steady::easing(kit, 7);
        for _ in 0..300 {
            screen.frame(App::update);
        }
        let changes = changes_in_a_frame(&mut screen.app);
        assert_eq!(changes.get("SkinState"), Some(&7), "{kit:?}: {changes:?}");
    }
}

/// Every node of the list that shows something is faded anew in each frame,
/// and never all the way.
#[test]
fn every_row_fades_for_as_long_as_it_is_timed() {
    for kit in Kit::ALL {
        let mut screen = Steady::fading(kit, 7);
        let texts = all::<With<Text>>(&mut screen.app);
        assert_eq!(texts.len(), 7, "{kit:?}");
        let alpha = |app: &App| app.world().get::<TextColor>(texts[6]).unwrap().0.alpha();
        for frame in 0..300 {
            let before = alpha(&screen.app);
            let changes = screen.frame(changes_in_a_frame);
            assert_eq!(changes.get("TextColor"), Some(&7), "{kit:?}: {changes:?}");
            let now = alpha(&screen.app);
            assert!(now > 0.1 && now < 0.9, "{kit:?}, frame {frame}: {now}");
            assert!((now - before).abs() > 0.1, "{kit:?}, frame {frame}: {now}");
        }
    }
}

/// The pull keeps the top edge lit, by another amount each frame, while the
/// list stays where it is.
#[test]
fn the_edge_glows_anew_every_frame() {
    for kit in Kit::ALL {
        let mut screen = Steady::overscrolling(kit, 100);
        let scroll = one::<Scroll>(&mut screen.app);
        let row = screen.app.world().get::<Children>(scroll).unwrap()[0];
        let at = rect(&screen.app, row);
        let lit = |app: &App| {
            app.world()
                .get::<Overscroll>(scroll)
                .unwrap()
                .glow(Edge::Top)
        };
        for frame in 0..200 {
            let before = lit(&screen.app);
            let changes = screen.frame(changes_in_a_frame);
            let now = lit(&screen.app);
            assert!(before > 0.0 && now > 0.0, "{kit:?}, frame {frame}");
            assert_ne!(now, before, "{kit:?}, frame {frame}");
            let written = ["Node", "BackgroundGradient"].map(|name| changes.get(name).copied());
            assert_eq!(written, [Some(1); 2], "{kit:?}: {changes:?}");
        }
        assert_eq!(rect(&screen.app, row), at, "{kit:?}");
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
            screen.frame(App::update);
            let now = rect(&screen.app, content).min;
            let moved = (now - at).length();
            assert!((moved - 10.0).abs() < 0.51, "frame {frame}: {moved} dp");
            at = now;
        }
    }
}

/// The glyphs drawn so far, in every size.
fn glyphs(app: &App) -> usize {
    let atlases = app.world().resource::<FontAtlasSet>();
    let glyphs = |atlas: &FontAtlas| atlas.glyph_to_atlas_index.len();
    atlases.values().flatten().map(glyphs).sum()
}

/// No moment draws a glyph in the frame it measures: the first one would,
/// and no other, so the first would cost more than the rest.
#[test]
fn a_moment_finds_its_glyphs_drawn() {
    let of_each_kit = Kit::ALL.into_iter().flat_map(|kit| {
        [
            ("appears", Moment::screen_appears(kit)),
            ("palette", Moment::palette_swaps(kit)),
            ("text", Moment::text_grows(kit)),
        ]
    });
    let of_neon = [
        ("popup", Moment::popup_spawns()),
        ("chart", Moment::chart_redraws()),
    ];
    for (name, mut moment) in of_each_kit.chain(of_neon) {
        let before = glyphs(&moment.app);
        assert!(before > 0, "{name}");
        let after = moment.frame(|app| {
            app.update();
            glyphs(app)
        });
        assert_eq!(after, before, "{name}");
    }
}

/// The popup is there after the measured frame, and not yet shown.
#[test]
fn a_popup_spawns_hidden() {
    let mut moment = Moment::popup_spawns();
    assert_eq!(all::<With<DropdownPopup>>(&mut moment.app), []);
    let shown = moment.frame(|app| {
        app.update();
        let popup = one::<DropdownPopup>(app);
        *app.world().get::<Visibility>(popup).unwrap()
    });
    assert_eq!(shown, Visibility::Hidden);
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
        ("popup", Moment::popup_spawns(), "ChildOf"),
        ("chart", Moment::chart_redraws(), "ChildOf"),
    ];
    for (name, mut moment, writes) in of_each_kit.chain(of_neon) {
        let first = written(&mut moment, writes);
        assert!(first > 0, "{name}");
        for _ in 0..2 {
            assert_eq!(
                changes_in_a_frame(&mut moment.app).get(writes),
                None,
                "{name}"
            );
            assert_eq!(written(&mut moment, writes), first, "{name}");
        }
    }
}

/// The screen's width, in dp.
fn screen_width(app: &mut App) -> f32 {
    let [screen] = all::<(With<Node>, Without<ChildOf>)>(app)[..] else {
        panic!("one screen");
    };
    rect(app, screen).width()
}

/// A screen being resized is laid out anew every frame, at the width it
/// was given; the frame after a resize finds it narrowed, and is laid out
/// no further.
#[test]
fn a_resized_screen_is_laid_out_at_its_new_width() {
    for kit in Kit::ALL {
        let mut resizing = Steady::resizing(kit);
        let mut widths = Vec::new();
        for _ in 0..4 {
            let changes = resizing.frame(changes_in_a_frame);
            assert!(changes.contains_key("ComputedNode"), "{kit:?}");
            widths.push(screen_width(&mut resizing.app));
        }
        assert!(
            widths[0] != widths[1] && widths[0] == widths[2],
            "{widths:?}"
        );

        let mut after = Moment::after_resize(kit);
        let full = screen_width(&mut after.app);
        for _ in 0..2 {
            let (changes, narrowed) = after.frame(|app| {
                let changes = changes_in_a_frame(app);
                (changes, screen_width(app))
            });
            assert!((narrowed - full * 0.9).abs() < 0.5, "{kit:?}: {narrowed}");
            assert_eq!(changes, at_rest(), "{kit:?}");
        }
    }
}
