//! What whole screens do each frame, counted: exact, and the same on every
//! machine, so a screen that starts doing more work fails here and needs no
//! clock to show it (see the ADR *Measure performance in three layers*).

use std::collections::BTreeMap;

use bevy::{
    input::touch::TouchPhase, platform::collections::HashSet, prelude::*, ui_widgets::Button,
};
use headless_ui::{headless::Dropdown, interaction::VisualState, scroll::Scroll};
use ui_testkit::{all, changes_in_a_frame, frames, layout_app, load_faces, one, rect, touch};

/// Frames an ease may take to end: a second.
const SETTLE_LIMIT: usize = 60;

/// Components written when text or boxes are laid out again, rather than
/// repainted.
const LAYOUT: [&str; 4] = ["Node", "ComputedNode", "Text", "TextFont"];

/// An app with neon_ui and its faces, in a phone's window `height` dp tall.
fn neon(height: u32) -> App {
    let mut app = layout_app(412, height, neon_ui::NeonUiPlugins);
    load_faces(
        &mut app,
        [neon_ui::theme::FONT, neon_ui::theme::FONT_DISPLAY],
    );
    app
}

/// An app with pastel_ui and its faces, in a phone's window `height` dp
/// tall.
fn pastel(height: u32) -> App {
    use pastel_ui::theme::{FONT_BODY, FONT_FLOURISH, FONT_HAND};
    let mut app = layout_app(412, height, pastel_ui::PastelUiPlugins);
    load_faces(&mut app, [FONT_BODY, FONT_HAND, FONT_FLOURISH]);
    app
}

/// Shows `scene` and runs it until everything in it is in place: a chart
/// draws its parts a frame after it is laid out.
fn showing(mut app: App, scene: impl Scene) -> App {
    app.world_mut().commands().spawn_scene(scene);
    frames(&mut app, 5);
    app
}

/// The tea party in each kit, in a window `height` dp tall.
fn tea_parties(height: u32) -> [(&'static str, App); 2] {
    [
        ("neon", showing(neon(height), screens::neon::tea_party())),
        (
            "pastel",
            showing(pastel(height), screens::pastel::tea_party()),
        ),
    ]
}

/// What Bevy itself writes each frame for `roots` UI roots with nothing in
/// them: what a screen writes past it is the kit's.
fn bare(roots: usize) -> BTreeMap<String, usize> {
    let mut app = layout_app(412, 900, ());
    for _ in 0..roots {
        app.world_mut().spawn(Node::default());
    }
    frames(&mut app, 5);
    changes_in_a_frame(&mut app)
}

/// Runs frames until one writes no more than Bevy does for `roots` roots.
fn settle(app: &mut App, roots: usize) {
    let bare = bare(roots);
    assert!(
        (0..SETTLE_LIMIT).any(|_| changes_in_a_frame(app) == bare),
        "the screen never settles"
    );
}

/// The components on every entity, counted: what is left behind shows
/// whether it is an entity or a component on one that stays.
fn components(app: &App) -> (usize, usize) {
    app.world()
        .iter_entities()
        .fold((0, 0), |(entities, components), entity| {
            (
                entities + 1,
                components + entity.archetype().components().len(),
            )
        })
}

/// A settled screen writes nothing, whatever widgets are on it: an idle
/// game lays nothing out and extracts nothing again.
///
/// Wrong answer: an animation that writes the look it is already at, which
/// no picture shows.
#[test]
fn a_settled_screen_writes_nothing() {
    let bare = bare(1);
    let gallery = showing(neon(900), screens::neon::gallery());
    for (name, mut app) in tea_parties(900).into_iter().chain([("gallery", gallery)]) {
        for frame in 0..3 {
            assert_eq!(changes_in_a_frame(&mut app), bare, "{name}, frame {frame}");
        }
    }
}

/// A finger on a button shows in the frame it lands, repaints that button
/// alone, lays nothing out, and leaves the screen still once it has eased
/// there and, lifted, back.
///
/// Wrong answers: the press read a frame late; an ease that repaints every
/// widget while one moves, or never quite arrives.
#[test]
fn a_press_repaints_only_its_button_from_the_frame_it_lands() {
    let bare = bare(1);
    for (name, mut app) in tea_parties(1200) {
        let button = all::<With<Button>>(&mut app)
            .into_iter()
            .find(|&b| app.world().get::<VisualState>(b) == Some(&VisualState::Idle))
            .expect("a button to press");
        let at = rect(&app, button).center();
        for (phase, state) in [
            (TouchPhase::Started, VisualState::Pressed),
            (TouchPhase::Ended, VisualState::Idle),
        ] {
            touch(&mut app, phase, at);
            let first = changes_in_a_frame(&mut app);
            assert_eq!(app.world().get::<VisualState>(button), Some(&state));
            assert_eq!(first.get("BackgroundColor"), Some(&1), "{name}: {first:?}");
            for part in LAYOUT {
                assert_eq!(first.get(part), None, "{name}: {first:?}");
            }
            let mut eased = 0;
            loop {
                let changes = changes_in_a_frame(&mut app);
                if changes == bare {
                    break;
                }
                eased += 1;
                assert!(eased < SETTLE_LIMIT, "{name} never settles: {changes:?}");
                assert_eq!(changes.get("BackgroundColor"), Some(&1), "{name}");
                for part in LAYOUT {
                    assert_eq!(changes.get(part), None, "{name}: {changes:?}");
                }
            }
            assert!(eased > 0, "{name}: it eases, so it is not there at once");
        }
    }
}

/// Content follows the finger in the frame it moves, by as much as it
/// moved, and stays while the finger is still.
///
/// Wrong answer: scrolling a frame late, which the uneven moves tell from
/// this, or only in `ScrollPosition`, before layout has placed the content.
#[test]
fn content_follows_the_finger_in_the_frame_it_moves() {
    for (name, mut app) in tea_parties(600) {
        let scroll = one::<Scroll>(&mut app);
        let content = app.world().get::<Children>(scroll).expect("content")[0];
        let top = |app: &App| rect(app, content).min.y;
        let mut finger = Vec2::new(206.0, 500.0);
        touch(&mut app, TouchPhase::Started, finger);
        app.update();
        // Past the slop, where it becomes a scroll.
        finger.y -= 20.0;
        touch(&mut app, TouchPhase::Moved, finger);
        app.update();
        for up in [7.0, 31.0, 0.0, 13.0] {
            let before = top(&app);
            finger.y -= up;
            touch(&mut app, TouchPhase::Moved, finger);
            app.update();
            let moved = before - top(&app);
            assert!((moved - up).abs() < 0.51, "{name}: {moved} dp for {up}");
        }
    }
}

/// A dropdown opened and closed leaves nothing behind, on any entity.
#[test]
fn a_closed_dropdown_leaves_nothing_behind() {
    let mut app = showing(neon(900), screens::neon::gallery());
    let dropdown = one::<Dropdown>(&mut app);
    let set = |app: &mut App, open| {
        let mut dropdown = app.world_mut().get_mut::<Dropdown>(dropdown).unwrap();
        dropdown.open = open;
    };
    let closed = components(&app);
    for _ in 0..3 {
        set(&mut app, true);
        app.update();
        assert!(components(&app).0 > closed.0, "the popup is there");
        // The popup is a root of its own.
        settle(&mut app, 2);
        set(&mut app, false);
        app.update();
        settle(&mut app, 1);
        assert_eq!(components(&app), closed);
    }
}

/// A screen despawned takes everything it spawned with it, its images and
/// faces included, so showing it again and again costs no more than once.
///
/// What the first showing leaves is the baseline: Bevy keeps the glyphs it
/// has drawn, and the systems it has run by name, for the next time.
#[test]
fn a_despawned_screen_leaves_nothing_behind() {
    fn check(name: &str, mut app: App, scene: impl Fn() -> Box<dyn Scene>) {
        let before: HashSet<Entity> = app.world().iter_entities().map(|e| e.id()).collect();
        let mut show_and_despawn = || {
            app.world_mut().commands().spawn_scene(scene());
            frames(&mut app, 5);
            let shown = components(&app);
            let roots: Vec<Entity> = app
                .world_mut()
                .query_filtered::<Entity, (With<Node>, Without<ChildOf>)>()
                .iter(app.world())
                .filter(|root| !before.contains(root))
                .collect();
            for root in roots {
                app.world_mut().despawn(root);
            }
            frames(&mut app, 5);
            let images = app.world().resource::<Assets<Image>>().len();
            let faces = app.world().resource::<Assets<Font>>().len();
            (shown, (components(&app), images, faces))
        };
        let (shown, left) = show_and_despawn();
        assert!(shown.0 > left.0.0, "{name} was there");
        for _ in 0..3 {
            assert_eq!(show_and_despawn(), (shown, left), "{name}");
        }
    }
    check("neon", neon(900), || Box::new(screens::neon::tea_party()));
    check("gallery", neon(900), || Box::new(screens::neon::gallery()));
    check("pastel", pastel(900), || {
        Box::new(screens::pastel::tea_party())
    });
}
