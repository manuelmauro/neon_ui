//! What whole screens do each frame, counted: exact, and the same on every
//! machine, so a screen that starts doing more work fails here and needs no
//! clock to show it (see the ADR *Measure performance in three layers*).

use std::collections::BTreeMap;

use bevy::{
    input::touch::TouchPhase,
    input_focus::{InputFocus, InputFocusVisible},
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::Button,
};
use headless_ui::{
    anim::{AfterFade, FadeOut},
    headless::{Choice, Dropdown},
    interaction::VisualState,
    overscroll::EdgeGlow,
    paint::InkIcon,
    safe_area::SafeAreaRoot,
    scroll::Scroll,
};
use pastel_ui::pattern::PatternLayer;
use ui_testkit::{
    all, changes_in_a_frame, frames, layout_app, load_faces, one, rect, showing, touch,
    written_in_a_frame,
};

/// Frames an ease may take to end: a second.
const SETTLE_LIMIT: usize = 60;

/// Frames for a screen to be in place: a chart draws its parts a frame after
/// it is laid out.
const IN_PLACE: usize = 5;

/// An app with neon_ui and its faces, in a phone's window `height` dp tall.
fn neon(height: u32) -> App {
    let mut app = layout_app(412, height, neon_ui::NeonUiPlugins);
    load_faces(&mut app, neon_ui::theme::FACES);
    app
}

/// An app with pastel_ui and its faces, in a phone's window `height` dp
/// tall.
fn pastel(height: u32) -> App {
    let mut app = layout_app(412, height, pastel_ui::PastelUiPlugins);
    load_faces(&mut app, pastel_ui::theme::FACES);
    app
}

/// The tea party in each kit, in a window `height` dp tall.
fn tea_parties(height: u32) -> [(&'static str, App); 2] {
    [
        (
            "neon",
            showing(neon(height), screens::neon::tea_party(), IN_PLACE),
        ),
        (
            "pastel",
            showing(pastel(height), screens::pastel::tea_party(), IN_PLACE),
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
    frames(&mut app, IN_PLACE);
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

/// A settled screen writes nothing, with any of these screens' widgets on
/// it: an idle game lays nothing out and extracts nothing again.
///
/// Wrong answer: an animation that writes the look it is already at, which
/// no picture shows.
#[test]
fn a_settled_screen_writes_nothing() {
    let bare = bare(1);
    let gallery = showing(neon(900), screens::neon::gallery(), IN_PLACE);
    for (name, mut app) in tea_parties(900).into_iter().chain([("gallery", gallery)]) {
        for frame in 0..3 {
            assert_eq!(changes_in_a_frame(&mut app), bare, "{name}, frame {frame}");
        }
    }
}

/// A screen rests with keyboard focus on a control and its ring shown, as
/// it does with none.
///
/// Wrong answer: a ring put on again every frame for as long as it shows.
#[test]
fn a_settled_screen_with_a_focused_control_writes_nothing() {
    for (name, mut app) in tea_parties(900) {
        let button = all::<With<Button>>(&mut app)[0];
        app.insert_resource(InputFocus::from_entity(button));
        app.insert_resource(InputFocusVisible(true));
        app.update();
        let rings = all::<With<Outline>>(&mut app).len();
        assert_eq!(rings, 1, "{name}");
        settle(&mut app, 1);
        let bare = bare(1);
        for frame in 0..3 {
            assert_eq!(changes_in_a_frame(&mut app), bare, "{name}, frame {frame}");
        }
    }
}

/// A palette change that leaves the focus ring's colour alone doesn't put
/// the ring on again, which would lay its node out again for nothing.
///
/// Wrong answer: the kit's ring set from the palette on every change of
/// it, a write with the value it had, which change detection still sees.
/// Ruled out by: the backdrop changed, with a ring shown.
#[test]
fn a_palette_change_leaves_the_focus_ring_alone() {
    for (name, mut app) in tea_parties(900) {
        let button = all::<With<Button>>(&mut app)[0];
        app.insert_resource(InputFocus::from_entity(button));
        app.insert_resource(InputFocusVisible(true));
        app.update();
        settle(&mut app, 1);
        let ring = all::<With<Outline>>(&mut app);
        assert_eq!(ring.len(), 1, "{name}");
        match name {
            "neon" => {
                let mut palette = app.world_mut().resource_mut::<neon_ui::theme::Palette>();
                palette.backdrop = Color::BLACK;
            }
            _ => {
                let mut palette = app.world_mut().resource_mut::<pastel_ui::theme::Palette>();
                palette.backdrop = Color::BLACK;
            }
        }
        let written = written_in_a_frame(&mut app);
        assert_eq!(written.get("Outline"), None, "{name}");
        assert_eq!(all::<With<Outline>>(&mut app), ring, "{name}");
    }
}

/// `counts` by component, as the testkit gives them.
fn counts(counts: &[(&str, usize)]) -> BTreeMap<String, usize> {
    counts.iter().map(|&(c, n)| (c.to_owned(), n)).collect()
}

/// `one` and `other`, added up.
fn sum(
    mut one: BTreeMap<String, usize>,
    other: &BTreeMap<String, usize>,
) -> BTreeMap<String, usize> {
    for (component, n) in other {
        *one.entry(component.clone()).or_default() += n;
    }
    one
}

/// Runs a frame, and counts what it wrote on `widget` and everything in it,
/// and what it wrote on the rest of the screen.
fn changes_in_and_around(app: &mut App, widget: Entity) -> [BTreeMap<String, usize>; 2] {
    let written = written_in_a_frame(app);
    let mut parents = app.world_mut().query::<&ChildOf>();
    let parents = parents.query(app.world());
    let is_inside = |e: Entity| e == widget || parents.iter_ancestors(e).any(|up| up == widget);
    let [mut inside, mut around] = [BTreeMap::new(), BTreeMap::new()];
    for (component, entities) in written {
        for entity in entities {
            let side = if is_inside(entity) {
                &mut inside
            } else {
                &mut around
            };
            *side.entry(component.clone()).or_default() += 1;
        }
    }
    [inside, around]
}

/// A finger on a button shows in the frame it lands, repaints that button
/// alone, and leaves the screen still once it has eased there and, lifted,
/// back. What each frame writes is listed whole, so nothing is added to it
/// unnoticed.
///
/// Neither kit lays anything out or measures anything: as the button eases,
/// nothing is written around it but what Bevy writes every frame, and no
/// `ContentSize` in it.
///
/// Wrong answers: the press read a frame late; an ease that repaints any
/// part of another widget while one moves, or never quite arrives; and the
/// colour of pastel's printed pattern written as any change to its
/// `ImageNode`, after which Bevy measures it, and the texts around the
/// button, again; and a lift that writes the drag areas around, which
/// follow no finger.
#[test]
fn a_press_repaints_only_its_button_from_the_frame_it_lands() {
    let bare = bare(1);
    let repaint = counts(&[
        ("BackgroundColor", 1),
        ("BorderColor", 1),
        ("BoxShadow", 1),
        ("ContentInk", 1),
        ("SkinState", 1),
        ("TextColor", 1),
        ("UiTransform", 1),
    ]);
    let paper = counts(&[
        // The pattern, to be drawn again in its new colour.
        ("ImageNodeSize", 1),
        // The sheet lifts and tilts, and takes its pattern and label along.
        // Bevy tells screen readers where the button and its pattern are
        // now: the pattern is hidden from them, but has its node all the
        // same. The label has none.
        ("UiGlobalTransform", 3),
        ("AccessibilityNode", 2),
    ]);
    let landing = counts(&[
        ("PickingInteraction", 1),
        ("Pressed", 1),
        ("PressedBy", 1),
        ("TouchPress", 1),
        ("VisualState", 1),
    ]);
    let lifting = counts(&[("PickingInteraction", 1), ("VisualState", 1)]);

    for (name, mut app) in tea_parties(1200) {
        let inside = match name {
            "pastel" => sum(repaint.clone(), &paper),
            _ => repaint.clone(),
        };
        let button = all::<With<Button>>(&mut app)
            .into_iter()
            .find(|&b| app.world().get::<VisualState>(b) == Some(&VisualState::Idle))
            .expect("a button to press");
        let at = rect(&app, button).center();
        for (phase, state, first_inside, first_around) in [
            (
                TouchPhase::Started,
                VisualState::Pressed,
                &landing,
                &BTreeMap::new(),
            ),
            // The scroll the button is in follows no finger, as nothing
            // dragged it: the lift is none of its business.
            (
                TouchPhase::Ended,
                VisualState::Idle,
                &lifting,
                &BTreeMap::new(),
            ),
        ] {
            touch(&mut app, phase, at);
            let first = changes_in_and_around(&mut app, button);
            assert_eq!(app.world().get::<VisualState>(button), Some(&state));
            let expected = [
                sum(inside.clone(), first_inside),
                sum(bare.clone(), first_around),
            ];
            assert_eq!(first, expected, "{name}, {phase:?}");
            let mut eased = 0;
            loop {
                let changes = changes_in_and_around(&mut app, button);
                if changes == [BTreeMap::new(), bare.clone()] {
                    break;
                }
                eased += 1;
                assert!(eased < SETTLE_LIMIT, "{name} never settles: {changes:?}");
                assert_eq!(changes, [inside.clone(), bare.clone()], "{name}");
            }
            assert!(eased > 0, "{name}: it eases, so it is not there at once");
        }
    }
}

/// The colour of every image.
fn image_colours(app: &mut App) -> BTreeMap<Entity, Color> {
    let world = app.world_mut();
    let mut images = world.query::<(Entity, &ImageNode)>();
    images.iter(world).map(|(e, i)| (e, i.color)).collect()
}

/// Runs a frame, and returns the images it gave another colour. Asserts
/// those are the ones it marks to be drawn again, and that neither it nor
/// the frame after lays anything out, so it runs that frame too, checked
/// the same way: the fades colour in `Last`, after layout, so what they
/// write is laid out, if at all, in the next frame.
///
/// Bevy's renderer draws an image again when its `ImageNode` or its
/// `ImageNodeSize` is marked as changed. Its layout takes one for resized
/// when its `ImageNode` is, through its `ContentSize`.
fn recoloured_without_layout(app: &mut App) -> Vec<Entity> {
    let recoloured = recoloured_in_a_frame_without_layout(app);
    recoloured_in_a_frame_without_layout(app);
    recoloured
}

/// Runs a frame, and returns the images it gave another colour. Asserts
/// those are the ones it marks to be drawn again, and that it lays nothing
/// out.
fn recoloured_in_a_frame_without_layout(app: &mut App) -> Vec<Entity> {
    let before = image_colours(app);
    let written = written_in_a_frame(app);
    let after = image_colours(app);
    let recoloured: Vec<Entity> = after
        .into_iter()
        .filter(|(image, colour)| before.get(image) != Some(colour))
        .map(|(image, _)| image)
        .collect();
    let mut drawn = written.get("ImageNodeSize").cloned().unwrap_or_default();
    drawn.sort();
    assert_eq!(drawn, recoloured, "marked to be drawn again");
    for laid_out in ["ContentSize", "ComputedTextBlock", "ComputedNode"] {
        assert_eq!(written.get(laid_out), None, "{laid_out}");
    }
    recoloured
}

/// An icon in a widget's ink takes its colour as the widget eases, and the
/// screen is not laid out for it.
///
/// Wrong answers: laying out the screen each frame of the ease, and an icon
/// given a colour that is never drawn.
#[test]
fn an_icon_eases_without_layout() {
    for (name, mut app) in tea_parties(1200) {
        let button = all::<With<Button>>(&mut app)
            .into_iter()
            .find(|&b| app.world().get::<VisualState>(b) == Some(&VisualState::Idle))
            .expect("a button to disable");
        let icon = app
            .world_mut()
            .spawn((ImageNode::default(), InkIcon, ChildOf(button)))
            .id();
        frames(&mut app, IN_PLACE);
        // Pressed, pastel's ink would stay as it is.
        app.world_mut()
            .entity_mut(button)
            .insert(InteractionDisabled);
        for _ in 0..3 {
            let recoloured = recoloured_without_layout(&mut app);
            assert!(recoloured.contains(&icon), "{name}");
        }
    }
}

/// A screen fades, its images too, without being laid out again.
///
/// Wrong answers: as for an icon that eases.
#[test]
fn a_screen_fades_without_layout() {
    for (name, mut app) in tea_parties(900) {
        let root = one::<SafeAreaRoot>(&mut app);
        let icon = app
            .world_mut()
            .spawn((ImageNode::default(), ChildOf(root)))
            .id();
        frames(&mut app, IN_PLACE);
        let fade = FadeOut::new(1.0, AfterFade::Stay);
        app.world_mut().entity_mut(root).insert(fade);
        app.update();
        for _ in 0..3 {
            let recoloured = recoloured_without_layout(&mut app);
            assert!(recoloured.contains(&icon), "{name}");
        }
        // And back, once the fade is taken away.
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        let recoloured = recoloured_without_layout(&mut app);
        assert!(recoloured.contains(&icon), "{name}, put back");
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
    let mut app = showing(neon(900), screens::neon::gallery(), IN_PLACE);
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

/// The UI's roots: a screen, and whatever is drawn over it on its own.
fn roots(app: &mut App) -> usize {
    all::<(With<Node>, Without<ChildOf>)>(app).len()
}

/// Pulls the gallery past its top and lets go, its edge still lit, and
/// opens its dropdown. The popup is a root of its own, and the glow is in
/// the scroll.
fn light_the_edge_and_open_the_dropdown(app: &mut App) {
    let dropdown = one::<Dropdown>(app);
    let scroll = one::<Scroll>(app);
    let area = rect(app, scroll);
    let mut finger = Vec2::new(area.center().x, area.min.y + 40.0);
    touch(app, TouchPhase::Started, finger);
    app.update();
    for _ in 0..4 {
        finger.y += 30.0;
        touch(app, TouchPhase::Moved, finger);
        app.update();
    }
    touch(app, TouchPhase::Ended, finger);
    app.update();
    app.world_mut().get_mut::<Dropdown>(dropdown).unwrap().open = true;
    frames(app, 2);
    assert_eq!(roots(app), 2, "the screen and the popup");
    let glow = one::<EdgeGlow>(app);
    let lit_in = app.world().get::<ChildOf>(glow).map(ChildOf::parent);
    assert_eq!(lit_in, Some(scroll), "the glow");
}

/// A screen despawned takes everything it spawned with it, its images and
/// faces included, so showing it again and again costs no more than once.
/// Only the screen itself is despawned, as a game would: what it drew over
/// itself, outside its own tree, has to go by itself.
///
/// What the first showing leaves is the baseline: Bevy keeps the glyphs it
/// has drawn, and the systems it has run by name, for the next time.
#[test]
fn a_despawned_screen_leaves_nothing_behind() {
    fn check(
        name: &str,
        mut app: App,
        scene: impl Fn() -> Box<dyn Scene>,
        use_it: impl Fn(&mut App),
    ) {
        let mut show_and_despawn = || {
            let screen = app.world_mut().commands().spawn_scene(scene()).id();
            frames(&mut app, IN_PLACE);
            use_it(&mut app);
            let shown = components(&app);
            app.world_mut().despawn(screen);
            frames(&mut app, IN_PLACE);
            assert_eq!(roots(&mut app), 0, "{name} left something on screen");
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
    let neon_party = || -> Box<dyn Scene> { Box::new(screens::neon::tea_party()) };
    let pastel_party = || -> Box<dyn Scene> { Box::new(screens::pastel::tea_party()) };
    let gallery = || -> Box<dyn Scene> { Box::new(screens::neon::gallery()) };
    check("neon", neon(900), neon_party, |_| {});
    check("pastel", pastel(900), pastel_party, |_| {});
    check("gallery", neon(900), gallery, |_| {});
    // Too short for the gallery, so it scrolls and has edges to pull.
    check(
        "gallery in use",
        neon(500),
        gallery,
        light_the_edge_and_open_the_dropdown,
    );
}

/// A widget given another size is laid out in the frame it changes, and
/// the screen is still from the next: what is drawn on it follows it in
/// that same frame, without a second layout.
///
/// Wrong answer: pastel's printed pattern refitted to the new size by any
/// change to its `ImageNode`, after which Bevy measures it again, and lays
/// out the screen a second time, a frame after the first.
#[test]
fn a_resized_widget_is_laid_out_once() {
    let bare = bare(1);
    for (name, mut app) in tea_parties(900) {
        let printed = all::<With<PatternLayer>>(&mut app);
        let button = all::<With<Button>>(&mut app)
            .into_iter()
            .find(|&b| {
                let children = app.world().get::<Children>(b).unwrap();
                name != "pastel" || printed.contains(&children[0])
            })
            .expect("a button to resize");
        let width = rect(&app, button).width();
        let mut node = app.world_mut().get_mut::<Node>(button).unwrap();
        node.width = px(width + 40.0);
        let resized = changes_in_a_frame(&mut app);
        assert!(resized.contains_key("ComputedNode"), "{name}: laid out");
        assert_eq!(rect(&app, button).width(), width + 40.0, "{name}");
        for frame in 0..3 {
            assert_eq!(changes_in_a_frame(&mut app), bare, "{name}, frame {frame}");
        }
    }
}

/// A printed widget spawned on a screen is laid out as it spawns, and its
/// pattern, fitted to it after that layout, is not laid out again.
///
/// Wrong answer: as for a resized widget, the pattern fitted after layout
/// by a change after which Bevy clears its `ContentSize` in the next frame,
/// and lays the screen out again.
#[test]
fn a_spawned_pattern_is_not_laid_out_again() {
    let mut app = showing(pastel(900), screens::pastel::tea_party(), IN_PLACE);
    let root = one::<SafeAreaRoot>(&mut app);
    let button = app
        .world_mut()
        .commands()
        .spawn_scene(bsn! {
            @pastel_ui::controls::PastelTextButton {
                @label: "Pour",
                @skin: pastel_ui::skin::BUTTON_FORWARD,
            }
        })
        .insert(ChildOf(root))
        .id();
    app.update();
    let layer = app.world().get::<Children>(button).unwrap()[0];
    assert!(app.world().get::<PatternLayer>(layer).is_some(), "printed");
    for frame in 0..3 {
        let written = written_in_a_frame(&mut app);
        let cleared = written.get("ContentSize").cloned().unwrap_or_default();
        assert!(!cleared.contains(&layer), "frame {frame}: laid out again");
    }
}

/// Choosing another option reprints the chip chosen in its new skin's
/// pattern, gingham for the dots its old skin prints under a finger, and
/// lays nothing out: not in the frame it is chosen, nor in any after it as
/// the chips ease. (The chip let go prints nothing at rest, and keeps its
/// texture.)
///
/// Wrong answer: the new pattern's texture written as any change to the
/// layer's `ImageNode`, after which Bevy takes the stretched layer for
/// resized and lays the screen out again, its texts included.
#[test]
fn a_chip_is_reprinted_without_layout() {
    let mut app = showing(pastel(1200), screens::pastel::tea_party(), IN_PLACE);
    let choice = one::<Choice>(&mut app);
    let textures = |app: &mut App| {
        let world = app.world_mut();
        let mut layers = world.query_filtered::<&ImageNode, With<PatternLayer>>();
        layers
            .iter(world)
            .map(|image| image.image.id())
            .collect::<Vec<_>>()
    };
    let before = textures(&mut app);
    app.world_mut().get_mut::<Choice>(choice).unwrap().selected = 1;
    let mut frames = 0;
    loop {
        let written = written_in_a_frame(&mut app);
        for laid_out in ["ContentSize", "ComputedTextBlock", "ComputedNode"] {
            assert_eq!(written.get(laid_out), None, "frame {frames}: {laid_out}");
        }
        if !written.contains_key("SkinState") {
            break;
        }
        frames += 1;
        assert!(frames < SETTLE_LIMIT, "never settles");
    }
    let after = textures(&mut app);
    let reprinted = before.iter().zip(&after).filter(|(b, a)| b != a).count();
    assert_eq!(reprinted, 1, "the chip chosen");
}
