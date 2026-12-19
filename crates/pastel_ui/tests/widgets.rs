//! pastel_ui's controls, spawned in an app as a game would: they lay out as
//! touch targets, sit on the shared headless parts, and their skins ease,
//! lift and print their patterns.

use bevy::reflect::tuple_struct::GetTupleStructField;
use bevy::{
    input_focus::{InputFocus, InputFocusVisible},
    picking::Pickable,
    prelude::*,
    ui::{Checked, InteractionDisabled},
    ui_widgets::{Activate, Button, ModalDialog, RadioButton},
};
use headless_ui::{
    anim::{AfterFade, FadeOut},
    children::ReplaceChildrenExt,
    interaction::{Interactive, VisualState},
};
use pastel_ui::{
    PastelUiPlugin,
    containers::{PastelModal, screen_root},
    controls::{
        CheckTick, PastelCheckbox, PastelChoice, PastelPager, PastelStepper, PastelTextButton,
        StepperValue,
    },
    headless::{Choice, Pager, Stepper, StepperKey, stepper_self_update},
    pattern::{Pattern, PatternFill, PatternLayer, TILE_PX, pattern_layer, patterned},
    scroll::PastelScroll,
    skin::{self, Skin},
    theme::{self, Palette, TARGET_MIN, Tint},
};
use ui_testkit::{all, frames, layout_app_at, load_faces, one, rect};

/// An app laying out its UI in a 400 × 800 dp window at scale 2, its clock
/// stepping a 60th of a second a frame, with the kit and its faces loaded.
fn app() -> App {
    app_at(2.0)
}

fn app_at(scale: f32) -> App {
    let mut app = layout_app_at(400, 800, scale, PastelUiPlugin);
    app.add_observer(stepper_self_update);
    load_faces(&mut app, theme::FACES);
    app
}

fn size(app: &App, entity: Entity) -> Vec2 {
    let node = app.world().get::<ComputedNode>(entity).unwrap();
    node.size() * node.inverse_scale_factor
}

fn spawn(app: &mut App, scenes: impl SceneList) {
    app.world_mut().commands().spawn_scene(bsn! {
        Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Start }
        Children [ {scenes} ]
    });
    frames(app, 3);
}

/// Every control, and every key and option inside one, is a touch target
/// at least 48 dp both ways.
#[test]
fn every_control_is_a_touch_target() {
    let mut app = app();
    spawn(
        &mut app,
        bsn_list! {
            @PastelTextButton { @label: "Go" }
            --
            @PastelCheckbox { @label: "Honey" }
            --
            @PastelChoice { @options: vec!["A".into(), "B".into()] }
            --
            @PastelStepper
            Stepper { value: 2, min: 1, max: 5 }
            --
            @PastelPager
            Pager { pages: 3 }
        },
    );
    let targets = all::<Or<(With<Interactive>, With<RadioButton>)>>(&mut app);
    // A button, a checkbox, two options, two keys and two arrows.
    assert_eq!(targets.len(), 8);
    for target in targets {
        let size = size(&app, target);
        assert!(
            size.x >= TARGET_MIN - 0.01 && size.y >= TARGET_MIN - 0.01,
            "a target is {size}"
        );
    }
}

/// A pastel stepper is the shared headless stepper: its + key steps the
/// value, and the value is written in its label.
#[test]
fn a_stepper_steps_by_the_shared_headless_stepper() {
    let mut app = app();
    spawn(
        &mut app,
        bsn_list! {
            @PastelStepper { @suffix: " cups" }
            Stepper { value: 2, min: 1, max: 3 }
        },
    );
    let up = all::<With<StepperKey>>(&mut app)
        .into_iter()
        .find(|&e| app.world().get::<StepperKey>(e) == Some(&StepperKey::Up))
        .unwrap();
    app.world_mut().trigger(Activate { entity: up });
    frames(&mut app, 2);
    let label = |app: &mut App| {
        let world = app.world_mut();
        let mut values = world.query_filtered::<&Text, With<StepperValue>>();
        values.single(world).unwrap().0.clone()
    };
    assert_eq!(label(&mut app), "3 cups");
    // At the top of its range, the + key turns itself off.
    assert!(app.world().entity(up).contains::<InteractionDisabled>());
}

/// Checking a checkbox ticks its box and washes it in the chosen skin.
#[test]
fn a_checked_checkbox_is_ticked() {
    let mut app = app();
    spawn(&mut app, bsn_list! { @PastelCheckbox { @label: "Lemon" } });
    let checkbox = all::<With<PastelCheckbox>>(&mut app)[0];
    let tick = all::<With<CheckTick>>(&mut app)[0];
    assert_eq!(
        app.world().get::<Visibility>(tick),
        Some(&Visibility::Hidden)
    );
    app.world_mut().entity_mut(checkbox).insert(Checked);
    frames(&mut app, 1);
    assert_eq!(app.world().get::<Skin>(checkbox), Some(&skin::CHIP_ON));
    assert_eq!(
        app.world().get::<Visibility>(tick),
        Some(&Visibility::Inherited)
    );
}

/// A choice set from code checks its option, which takes the chosen skin.
#[test]
fn a_chosen_option_takes_the_chosen_skin() {
    let mut app = app();
    spawn(
        &mut app,
        bsn_list! {
            @PastelChoice { @options: vec!["Tea".into(), "Coffee".into()] }
            Choice { selected: 0 }
        },
    );
    let choice = all::<With<PastelChoice>>(&mut app)[0];
    app.world_mut().get_mut::<Choice>(choice).unwrap().selected = 1;
    frames(&mut app, 2);
    let skins: Vec<Skin> = all::<With<RadioButton>>(&mut app)
        .into_iter()
        .map(|e| *app.world().get::<Skin>(e).unwrap())
        .collect();
    assert_eq!(skins, [skin::CHIP_OFF, skin::CHIP_ON]);
}

/// A choice is drawn as it is set from the frame it spawns: its chosen
/// option in the chosen skin, the others not, and every option of a
/// locked choice disabled.
///
/// Wrong answer: options checked and locked after the looks are worked
/// out in a frame, which draws the chosen option unchosen and the locked
/// ones enabled, and eases them over in the frames after.
#[test]
fn a_choice_is_drawn_as_it_is_set_from_the_start() {
    let mut app = app();
    let palette = *app.world().resource::<Palette>();
    let options = || vec!["Tea".into(), "Coffee".into()];
    let spawn = |app: &mut App, choice: Choice| {
        app.world_mut()
            .commands()
            .spawn_scene(bsn! { @PastelChoice { @options: options() } })
            .insert(choice)
            .id()
    };
    let open = spawn(
        &mut app,
        Choice {
            selected: 1,
            disabled: false,
        },
    );
    let locked = spawn(
        &mut app,
        Choice {
            selected: 1,
            disabled: true,
        },
    );
    app.update();
    let chips = |app: &App, choice: Entity| -> Vec<skin::Shade> {
        let children = app.world().get::<Children>(choice).unwrap();
        children.iter().map(|chip| shown(app, chip)).collect()
    };
    assert_eq!(
        chips(&app, open),
        [skin::CHIP_OFF.idle, skin::CHIP_ON.idle].map(|look| look.resolve(&palette)),
    );
    assert_eq!(
        chips(&app, locked),
        [skin::CHIP_OFF.disabled, skin::CHIP_ON.disabled].map(|look| look.resolve(&palette)),
    );
}

/// A skin that prints a pattern prints it on a layer under the widget's
/// content, a tile every so many dp across the laid-out widget.
#[test]
fn a_patterned_skin_prints_under_the_content() {
    let mut app = app();
    spawn(
        &mut app,
        bsn_list! {
            @PastelTextButton { @label: "Pour", @skin: skin::BUTTON_FORWARD }
            Node { width: px(200), height: px(60) }
        },
    );
    let button = all::<With<Button>>(&mut app)[0];
    let children = app.world().get::<Children>(button).unwrap();
    let layer = children[0];
    let print = app.world().get::<PatternLayer>(layer).copied().unwrap();
    let pattern = skin::BUTTON_FORWARD.idle.pattern.unwrap();
    assert_eq!(print.scale, pattern.scale);
    let image = app.world().get::<ImageNode>(layer).unwrap();
    assert_eq!(image.image, pattern.pattern.handle());
    let tiles = size(&app, layer) / pattern.scale;
    let rect = image.rect.unwrap();
    assert!((rect.max - tiles * TILE_PX as f32).abs().max_element() < 0.5);
    // Its text is still on top, after it.
    assert!(
        app.world().get::<Text>(children[1]).is_some()
            || app.world().get::<Children>(children[1]).is_some()
    );
}

/// A pattern is drawn over the whole of its node from the frame it
/// spawns, and from the frame it resizes: stretched over the node, the
/// part of the tiled texture it shows fitted to the node's size in that
/// same frame from the tile's corner, cut with the corners of the inside
/// of the node's border, in its pattern and ink. On skinned widgets and
/// printed cards, with and without a border, at scales where Taffy rounds
/// a border to whole pixels (1 and 1.5) and where it needn't (2).
///
/// Wrong answers: an image sized to its texture rect ([`NodeImageMode::Auto`]),
/// which Bevy draws in the proportions it measured a frame earlier: a
/// square in the middle of a wide button as it spawns, a narrow strip of
/// a widened one; a layer given its parent's outer corners, which leaves
/// an unprinted sliver inside each corner of the 14 dp button and of the
/// bordered cards (the pill's are clamped to its height either way); and
/// one given the skin's radius less its 1.5 dp frame, which is right only
/// at scale 2: at 1 Taffy draws that frame a pixel wide, at 1.5 two, and
/// the ink crosses onto it. Ruled out at those scales by the 14 dp button,
/// and by the card whose border's sides all differ, whose inside's
/// corners are elliptical.
#[test]
fn a_pattern_covers_its_node_from_the_frame_it_spawns_or_resizes() {
    for scale in [1.0, 1.5, 2.0] {
        let mut app = app_at(scale);
        let fill = PatternFill::new(Pattern::Grain, Tint::TEXT).scaled(10.0);
        app.world_mut().commands().spawn_scene(bsn! {
            Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Start }
            Children [
                @PastelTextButton { @label: "Pour", @skin: skin::BUTTON_FORWARD }
                Node { width: px(200), height: px(60) }
                --
                @PastelTextButton { @label: "Pour", @skin: skin::BUTTON }
                Node { width: px(200), height: px(60) }
                --
                @patterned(fill)
                Node { width: px(300), height: px(100), border_radius: BorderRadius::all(px(12)) }
                --
                @patterned(fill)
                Node {
                    width: px(300),
                    height: px(100),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(12)),
                }
                --
                @patterned(fill)
                Node {
                    width: px(300),
                    height: px(100),
                    border: UiRect::new(px(1.5), px(2), px(3), px(4.5)),
                    border_radius: BorderRadius::all(px(12)),
                }
            ]
        });
        let palette = *app.world().resource::<Palette>();
        let card_ink = fill.ink.resolve(&palette);
        let covered = |app: &mut App, when: &str| {
            let layers = all::<With<PatternLayer>>(app);
            assert_eq!(layers.len(), 5, "{when}");
            for layer in layers {
                let parent = app.world().get::<ChildOf>(layer).unwrap().parent();
                assert_eq!(
                    corners(app, layer),
                    inner_corners(app, parent),
                    "{when} at {scale}: {parent}"
                );
                let (pattern, ink) = match app.world().get::<Skin>(parent) {
                    Some(skin) => (
                        skin.pattern().unwrap().pattern,
                        skin.idle.resolve(&palette).pattern,
                    ),
                    None => (fill.pattern, card_ink),
                };
                let image = app.world().get::<ImageNode>(layer).unwrap();
                assert_eq!(image.image, pattern.handle(), "{when}");
                assert_eq!(image.color, ink, "{when}");
                assert_eq!(image.image_mode, NodeImageMode::Stretch, "{when}");
                let tile = app.world().get::<PatternLayer>(layer).unwrap().scale;
                let tiles = size(app, layer) / tile;
                let rect = image.rect.unwrap();
                assert_eq!(rect.min, Vec2::ZERO, "{when}");
                assert!(
                    (rect.size() - tiles * TILE_PX as f32).abs().max_element() < 0.5,
                    "{when}: {rect:?} for {tiles} tiles"
                );
            }
        };
        app.update();
        covered(&mut app, "spawned");
        for node in all::<With<PatternLayer>>(&mut app) {
            let parent = app.world().get::<ChildOf>(node).unwrap().parent();
            let width = size(&app, parent).x;
            app.world_mut().get_mut::<Node>(parent).unwrap().width = px(width + 90.0);
        }
        app.update();
        covered(&mut app, "resized");
        // Cut anew without a change of size: the layer follows its
        // parent's corners, not its own layout.
        for node in all::<With<PatternLayer>>(&mut app) {
            let parent = app.world().get::<ChildOf>(node).unwrap().parent();
            app.world_mut()
                .get_mut::<Node>(parent)
                .unwrap()
                .border_radius = BorderRadius::all(px(20));
        }
        app.update();
        covered(&mut app, "recut");
    }
}

/// Screen readers skip what only decorates: the pattern printed on a
/// button or a card, and a swash, are hidden from assistive technology,
/// and stay hidden as Bevy notes their images change; the button they
/// are on is still read, named by its caption.
///
/// Wrong answers: Bevy's own, an image with no name for each pattern and
/// swash; a decoration hidden as it spawns but shown again once Bevy, as
/// an image changes, makes it an image once more (ruled out by the
/// changes after the first check); and a decoration kept from the tree
/// with the widget it is on (ruled out by the button, read with its
/// caption).
#[test]
fn screen_readers_skip_decoration() {
    use accesskit::Role;
    use bevy::a11y::AccessibilityNode;
    use pastel_ui::calligraphy::{Swash, swash};
    let mut app = app();
    let fill = PatternFill::new(Pattern::Grain, Tint::TEXT).scaled(10.0);
    spawn(
        &mut app,
        bsn_list! {
            @PastelTextButton { @label: "Pour", @skin: skin::BUTTON_FORWARD }
            --
            @patterned(fill)
            Node { width: px(300), height: px(100) }
            --
            @swash(Swash::Curl, Tint::FORWARD)
            Node { width: px(56) }
        },
    );
    // Whether a screen reader meets `entity`: it is in the tree, and
    // neither it nor any node above it there is hidden. Bevy hangs a node
    // under its parent when that has a node, and under the window if not.
    let read = |app: &App, entity: Entity| {
        let world = app.world();
        let above = |e: Entity| {
            world
                .get::<ChildOf>(e)
                .map(ChildOf::parent)
                .filter(|&parent| world.get::<AccessibilityNode>(parent).is_some())
        };
        world.get::<AccessibilityNode>(entity).is_some()
            && std::iter::successors(Some(entity), |&e| above(e))
                .all(|e| !world.get::<AccessibilityNode>(e).unwrap().is_hidden())
    };
    let decorations = |app: &mut App| {
        let curl = Swash::Curl.handle();
        let mut images = app
            .world_mut()
            .query_filtered::<(Entity, &ImageNode, Has<PatternLayer>), ()>();
        images
            .iter(app.world())
            .filter(|(_, image, layer)| *layer || image.image == curl)
            .map(|(entity, ..)| entity)
            .collect::<Vec<_>>()
    };
    let check = |app: &mut App, when: &str| {
        let found = decorations(app);
        assert_eq!(found.len(), 3, "{when}: two patterns and a swash");
        for entity in found {
            assert!(!read(app, entity), "{when}: {entity} is read");
        }
        let button = one::<PastelTextButton>(app);
        assert!(read(app, button), "{when}: the button is read");
        let node = app.world().get::<AccessibilityNode>(button).unwrap();
        assert_eq!(node.role(), Role::Button, "{when}");
        assert_eq!(node.label(), Some("Pour"), "{when}");
    };
    check(&mut app, "spawned");
    for entity in decorations(&mut app) {
        app.world_mut()
            .get_mut::<ImageNode>(entity)
            .unwrap()
            .set_changed();
    }
    app.update();
    check(&mut app, "changed");
}

/// The radii of `node`'s corners as drawn, in physical px.
fn corners(app: &App, node: Entity) -> [Vec2; 4] {
    let r = app
        .world()
        .get::<ComputedNode>(node)
        .unwrap()
        .border_radius();
    [r.top_left, r.top_right, r.bottom_right, r.bottom_left]
}

/// The radii of the inner edge of `node`'s frame, which Bevy draws each
/// its corner's radius less the frame's width there.
fn inner_corners(app: &App, node: Entity) -> [Vec2; 4] {
    let border = app.world().get::<ComputedNode>(node).unwrap().border;
    let (min, max) = (border.min_inset, border.max_inset);
    let insets = [min, Vec2::new(max.x, min.y), max, Vec2::new(min.x, max.y)];
    let outer = corners(app, node);
    std::array::from_fn(|i| (outer[i] - insets[i]).max(Vec2::ZERO))
}

/// A widget drawn in `skin`, spawned as the next frame starts.
fn skinned(app: &mut App, skin: Skin, bundle: impl Bundle) -> Entity {
    app.world_mut()
        .commands()
        .spawn_scene(bsn! { @skin::skinned(skin) })
        .insert(bundle)
        .id()
}

/// A skin's layer is printed, in the frame the skin is put on, as the
/// look the widget shows: its resting look's ink, none at all for a skin
/// that prints only under a finger, and for a widget disabled from the
/// start its disabled look's pattern, scale and ink. It stays so in the
/// frames after.
///
/// Wrong answers: one ink for every layer; a skin's first pattern's ink,
/// which would print a resting button with its hover dots; the resting
/// look's ink whatever the widget's state, which keeps the disabled
/// button's stripes in their resting ink; and the disabled look's ink on
/// the skin's first pattern, which prints the dots of the disabled look
/// as the resting look's stripes.
#[test]
fn a_skin_prints_its_look_from_the_start() {
    let mut app = app();
    let palette = *app.world().resource::<Palette>();
    let dotted = Skin {
        disabled: skin::Look {
            pattern: Some(PatternFill::new(Pattern::Dots, Tint::TEXT.with_alpha(0.1)).scaled(12.0)),
            ..skin::DISABLED
        },
        ..skin::BUTTON_FORWARD
    };
    let disabled = skinned(&mut app, dotted, InteractionDisabled);
    let widgets = [skin::BUTTON_FORWARD, skin::BUTTON].map(|skin| {
        (
            skinned(&mut app, skin, ()),
            skin.idle,
            skin.idle.pattern.or(skin.pattern()).unwrap(),
        )
    });
    let printed = [(disabled, dotted.disabled, dotted.disabled.pattern.unwrap())];
    for frame in 0..5 {
        app.update();
        for (widget, look, fill) in widgets.into_iter().chain(printed) {
            let layer = app.world().get::<Children>(widget).unwrap()[0];
            let image = app.world().get::<ImageNode>(layer).unwrap();
            let when = format!("{widget}, frame {frame}");
            assert_eq!(image.color, look.resolve(&palette).pattern, "{when}");
            assert_eq!(image.image, fill.pattern.handle(), "{when}");
            let scale = app.world().get::<PatternLayer>(layer).unwrap().scale;
            assert_eq!(scale, fill.scale, "{when}");
        }
    }
    assert_eq!(
        skin::BUTTON.idle.resolve(&palette).pattern,
        Color::NONE,
        "the control: a skin that prints nothing at rest"
    );
    let (resting, disabled) = (
        dotted.idle.pattern.unwrap(),
        dotted.disabled.pattern.unwrap(),
    );
    assert_ne!(
        resting.ink.resolve(&palette),
        disabled.ink.resolve(&palette)
    );
    assert_ne!(resting.pattern, disabled.pattern);
    assert_ne!(resting.scale, disabled.scale);
}

/// A widget whose skin is changed in place is cut with the new skin's
/// corners, and its pattern's layer with the inside of them, in the frame
/// of the change.
///
/// Wrong answer: corners taken from the skin only as the widget spawns,
/// which leave a button made round with its 14 dp corners, and its
/// pattern cut with them.
#[test]
fn a_widget_takes_the_corners_of_a_new_skin() {
    let mut app = app();
    spawn(
        &mut app,
        bsn_list! {
            @PastelTextButton { @label: "Pour", @skin: skin::BUTTON }
            Node { width: px(200), height: px(60) }
        },
    );
    let button = all::<With<Button>>(&mut app)[0];
    let round = skin::BUTTON.with_radius(theme::RADIUS_PILL);
    *app.world_mut().get_mut::<Skin>(button).unwrap() = round;
    app.update();
    let node = app.world().get::<Node>(button).unwrap();
    assert_eq!(
        node.border_radius,
        BorderRadius::all(px(theme::RADIUS_PILL))
    );
    // Round ends: half its 60 dp height, 60 px at scale 2.
    assert_eq!(corners(&app, button), [Vec2::splat(60.0); 4]);
    let layer = app.world().get::<Children>(button).unwrap()[0];
    assert_eq!(corners(&app, layer), inner_corners(&app, button));
}

/// The look a widget shows: between two looks while it eases.
fn shown(app: &App, widget: Entity) -> skin::Shade {
    let state = app.world().get::<skin::SkinState>(widget).unwrap();
    state
        .get_field::<Option<skin::Shade>>(0)
        .copied()
        .flatten()
        .unwrap()
}

/// A widget whose skin is changed in place to one that prints a pattern
/// gets a layer to print it on, in the frame of the change, in the ink
/// the widget shows as it eases there.
///
/// Wrong answers: a layer given only as a skin is put on, which a skin
/// changed in place never is: the quiet arrow made a forward button would
/// print no stripes; and one printed in the new look's ink, which shows
/// the stripes at once while the rest of the widget eases in.
#[test]
fn a_widget_changed_to_a_patterned_skin_prints_it() {
    let mut app = app();
    let widget = skinned(&mut app, skin::QUIET, ());
    frames(&mut app, 2);
    assert!(
        app.world().get::<Children>(widget).is_none(),
        "the control: a quiet skin prints nothing"
    );
    *app.world_mut().get_mut::<Skin>(widget).unwrap() = skin::BUTTON_FORWARD;
    app.update();
    let layer = app.world().get::<Children>(widget).unwrap()[0];
    let palette = *app.world().resource::<Palette>();
    let image = app.world().get::<ImageNode>(layer).unwrap();
    let fill = skin::BUTTON_FORWARD.idle.pattern.unwrap();
    assert_eq!(image.image, fill.pattern.handle());
    assert_eq!(image.color, shown(&app, widget).pattern);
    let ink = skin::BUTTON_FORWARD.idle.resolve(&palette).pattern;
    assert!(
        (0.0..ink.alpha()).contains(&image.color.alpha()) && image.color.alpha() > 0.0,
        "on its way in: {:?}",
        image.color
    );
    assert_eq!(
        app.world().get::<PatternLayer>(layer).unwrap().scale,
        fill.scale
    );
}

/// A widget whose skin is changed in place to one printed with another
/// pattern prints the new one, at its scale, in the frame of the change,
/// though its colours are the same.
///
/// Wrong answer: a layer given a new pattern only as the widget's colours
/// change, which keeps the stripes of the skin it had.
#[test]
fn a_widget_changed_to_another_pattern_prints_it() {
    let mut app = app();
    let widget = skinned(&mut app, skin::BUTTON_FORWARD, ());
    frames(&mut app, 2);
    let stripes = skin::BUTTON_FORWARD.idle.pattern.unwrap();
    let dots = PatternFill {
        pattern: Pattern::Dots,
        scale: 14.0,
        ..stripes
    };
    let dotted = Skin {
        idle: skin::Look {
            pattern: Some(dots),
            ..skin::BUTTON_FORWARD.idle
        },
        ..skin::BUTTON_FORWARD
    };
    let layer = app.world().get::<Children>(widget).unwrap()[0];
    let ink = app.world().get::<ImageNode>(layer).unwrap().color;
    *app.world_mut().get_mut::<Skin>(widget).unwrap() = dotted;
    app.update();
    let image = app.world().get::<ImageNode>(layer).unwrap();
    assert_eq!(image.image, Pattern::Dots.handle());
    assert_eq!(image.color, ink, "the control: the same ink");
    assert_eq!(app.world().get::<PatternLayer>(layer).unwrap().scale, 14.0);
}

/// A layer printed under a fading node fades with it from the frame it is
/// printed: on a widget put there, and on one there whose skin is changed
/// to one that prints.
///
/// Wrong answer: a layer printed after the fades have run in a frame,
/// which shows its full ink for that frame under a node faded away.
/// Ruled out beside a widget printed outside the fade, in full ink.
#[test]
fn a_layer_printed_under_a_fade_fades_with_it() {
    let mut app = app();
    let faded = app
        .world_mut()
        .spawn((Node::default(), FadeOut::new(0.0, AfterFade::Stay)))
        .id();
    let quiet = skinned(&mut app, skin::QUIET, ChildOf(faded));
    frames(&mut app, 2);
    let ink = |app: &App, widget: Entity| {
        let layer = app.world().get::<Children>(widget).unwrap()[0];
        app.world().get::<ImageNode>(layer).unwrap().color
    };
    let put = skinned(&mut app, skin::BUTTON_FORWARD, ChildOf(faded));
    let outside = skinned(&mut app, skin::BUTTON_FORWARD, ());
    app.update();
    assert_eq!(ink(&app, put).alpha(), 0.0, "put under the fade");
    assert!(ink(&app, outside).alpha() > 0.0, "the control: no fade");
    *app.world_mut().get_mut::<Skin>(quiet).unwrap() = skin::BUTTON_FORWARD;
    app.update();
    assert_eq!(ink(&app, quiet).alpha(), 0.0, "changed under the fade");
}

/// What the kit spawns off the pointer, under a fading node, is off it
/// still once the fade is taken away: a printed layer, washi tape (and the
/// layer printed on it) and a swash, put there as the node fades. The
/// widget the layer is printed on takes the pointer again.
///
/// Wrong answers: a fade that, taken away, puts every node back on the
/// pointer, as if nothing had been off it before: ruled out by the
/// layers, the tape and the swash; and one that leaves everything as it
/// made it: ruled out by the widget.
#[test]
fn what_the_kit_keeps_off_the_pointer_stays_off_it_after_a_fade() {
    let mut app = app();
    let faded = app
        .world_mut()
        .spawn((Node::default(), FadeOut::new(1.0, AfterFade::Stay)))
        .id();
    app.update();
    let widget = skinned(&mut app, skin::BUTTON_FORWARD, ChildOf(faded));
    app.world_mut().commands().spawn_scene(bsn! {
        Node
        ChildOf({faded})
        Children [
            @pastel_ui::containers::tape(Tint::FORWARD, Pattern::Gingham, Tint::FORWARD)
            --
            @pastel_ui::calligraphy::swash(pastel_ui::calligraphy::Swash::Curl, Tint::FORWARD)
        ]
    });
    frames(&mut app, 3);
    let world = app.world();
    let kids = |e: Entity| world.get::<Children>(e).map_or(Vec::new(), |c| c.to_vec());
    let layer = kids(widget)[0];
    let holder = kids(faded).into_iter().find(|&e| e != widget).unwrap();
    let [tape, swash] = kids(holder)[..] else {
        panic!("the tape and the swash");
    };
    let tape_layer = kids(tape)[0];
    for e in [layer, tape_layer] {
        assert!(world.entity(e).contains::<PatternLayer>(), "{e}");
    }
    app.world_mut().entity_mut(faded).remove::<FadeOut>();
    app.update();
    let world = app.world();
    let mut tree = vec![faded];
    let mut off = Vec::new();
    while let Some(e) = tree.pop() {
        tree.extend(world.get::<Children>(e).into_iter().flatten());
        if let Some(pickable) = world.get::<Pickable>(e) {
            assert_eq!(pickable, &Pickable::IGNORE, "{e}");
            off.push(e);
        }
    }
    off.sort();
    let mut kept = vec![layer, tape, tape_layer, swash];
    kept.sort();
    assert_eq!(off, kept, "only what the kit put off the pointer is off it");
}

/// A printed widget whose children are replaced is printed again in the
/// frame they are, under its new content.
///
/// Wrong answer: a widget that remembers it was given a layer, and never
/// prints again once the layer goes with the children it was among.
#[test]
fn a_widget_whose_children_are_replaced_is_printed_again() {
    let mut app = app();
    spawn(
        &mut app,
        bsn_list! {
            @PastelTextButton { @label: "Pour", @skin: skin::BUTTON_FORWARD }
        },
    );
    let button = all::<With<Button>>(&mut app)[0];
    let old = app.world().get::<Children>(button).unwrap()[0];
    let label: Box<dyn Scene> = Box::new(bsn! { Text("Brew") });
    app.world_mut()
        .commands()
        .replace_children(button, vec![label]);
    app.update();
    let children = app.world().get::<Children>(button).unwrap();
    assert!(app.world().get_entity(old).is_err(), "the old layer went");
    assert_eq!(children.len(), 2);
    let layer = children[0];
    assert!(app.world().get::<PatternLayer>(layer).is_some());
    assert!(app.world().get::<Text>(children[1]).is_some());
    let image = app.world().get::<ImageNode>(layer).unwrap();
    let palette = *app.world().resource::<Palette>();
    assert_eq!(
        image.color,
        skin::BUTTON_FORWARD.idle.resolve(&palette).pattern
    );
}

/// A pattern layer is a scene like any other: what a scene puts on it
/// patches the layer, and keeps the rest of it.
///
/// Wrong answer: a layer inserted whole, under which a scene's `Node`
/// replaces the layer's own, and the layer no longer fills its parent.
#[test]
fn a_pattern_layer_takes_a_patch() {
    let mut app = app();
    let fill = PatternFill::new(Pattern::Grain, Tint::TEXT);
    app.world_mut().commands().spawn_scene(bsn! {
        Node { width: px(200), height: px(100) }
        Children [ @pattern_layer(fill) Node { top: px(8) } ]
    });
    frames(&mut app, 2);
    let layer = one::<PatternLayer>(&mut app);
    let node = app.world().get::<Node>(layer).unwrap();
    assert_eq!(node.position_type, PositionType::Absolute);
    assert_eq!(
        (node.top, node.right, node.bottom, node.left),
        (px(8), px(0), px(0), px(0))
    );
    assert_eq!(size(&app, layer), Vec2::new(200.0, 92.0));
}

/// A printed card or button is as tall as its layout, not its texture: a
/// column holding them has nothing past them to scroll to.
#[test]
fn a_pattern_adds_nothing_to_scroll_past() {
    let mut app = app();
    let fill = PatternFill::new(Pattern::Grain, Tint::TEXT);
    spawn(
        &mut app,
        bsn_list! {
            Node { flex_direction: FlexDirection::Column, width: px(300) }
            Children [
                @patterned(fill)
                Node { width: px(300), height: px(100), border_radius: BorderRadius::all(px(12)) }
                --
                @PastelTextButton { @label: "Pour", @skin: skin::BUTTON_FORWARD }
                Node { width: px(200), height: px(60) }
            ]
        },
    );
    let column = all::<(With<Node>, With<Children>)>(&mut app)
        .into_iter()
        .find(|&entity| {
            (size(&app, entity) - Vec2::new(300.0, 160.0))
                .abs()
                .max_element()
                < 0.5
        })
        .expect("the column");
    let node = app.world().get::<ComputedNode>(column).unwrap();
    let content = node.content_size() * node.inverse_scale_factor;
    assert!(content.y <= 160.5, "content runs to {content} dp");
    assert!(content.x <= 300.5, "content runs to {content} dp");
}

/// Under the pointer (or keyboard focus, which looks the same) a button
/// lifts and prints its dots; disabled, it lies flat in its faded look.
#[test]
fn a_button_lifts_under_the_pointer_and_lies_flat_when_disabled() {
    let mut app = app();
    spawn(
        &mut app,
        bsn_list! { @PastelTextButton { @label: "Later" } },
    );
    let button = all::<With<Button>>(&mut app)[0];
    let lift = |app: &App| match app
        .world()
        .get::<UiTransform>(button)
        .unwrap()
        .translation
        .y
    {
        Val::Px(y) => -y,
        _ => f32::NAN,
    };
    assert_eq!(lift(&app), skin::BUTTON.idle.lift / 2.0);

    app.insert_resource(InputFocus::from_entity(button))
        .insert_resource(InputFocusVisible(true));
    frames(&mut app, 60);
    assert_eq!(
        app.world().get::<VisualState>(button),
        Some(&VisualState::Hovered)
    );
    assert!((lift(&app) - skin::BUTTON.hover.lift / 2.0).abs() < 0.01);
    let palette = Palette::PASTEL;
    let fill = app.world().get::<BackgroundColor>(button).unwrap().0;
    assert_eq!(fill, skin::BUTTON.hover.fill.resolve(&palette));
    let layer = app.world().get::<Children>(button).unwrap()[0];
    let ink = app.world().get::<ImageNode>(layer).unwrap().color;
    assert!(ink.alpha() > 0.1, "the dots print under the pointer");

    app.insert_resource(InputFocus::default());
    app.world_mut()
        .entity_mut(button)
        .insert(InteractionDisabled);
    frames(&mut app, 60);
    assert_eq!(lift(&app), 0.0);
    let text = app
        .world()
        .get::<Children>(button)
        .unwrap()
        .iter()
        .find_map(|e| app.world().get::<TextColor>(e))
        .unwrap()
        .0;
    assert_eq!(text, skin::DISABLED.text.resolve(&palette));
    let ink = app.world().get::<ImageNode>(layer).unwrap().color;
    assert!(ink.alpha() < 0.01, "a look without a pattern fades it out");
}

/// The shared parts that draw take the pastel palette: focus rings in the
/// pointer's ink, the overscroll glow in the chrome's.
#[test]
fn the_shared_parts_draw_in_the_palette() {
    let app = app();
    let palette = Palette::PASTEL;
    let ring = app.world().resource::<headless_ui::focus::FocusRing>();
    assert_eq!(ring.color, palette.pointer);
    let glow = app
        .world()
        .resource::<headless_ui::overscroll::OverscrollGlow>();
    assert_eq!(glow.0, palette.chrome);
}

/// A screen on a paper, as the kit's docs nest them, covers the paper
/// whole, its padding included, and scrolls what is larger than the window.
#[test]
fn a_screen_on_paper_scrolls() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @theme::paper()
        Node { padding: UiRect::all(px(20)) }
        Children [
            @screen_root()
            Children [
                @PastelScroll
                Node { flex_grow: 1., min_height: px(0) }
                Children [ Node { width: px(1000), height: px(1000), flex_shrink: 0. } ]
            ]
        ]
    });
    frames(&mut app, 3);
    let scroll = one::<PastelScroll>(&mut app);
    assert_eq!(rect(&app, scroll), Rect::new(0.0, 0.0, 400.0, 800.0));
}

/// A paper that is itself the UI root is the window's size however large
/// its content, so a scroll laid straight on it scrolls.
///
/// Wrong answer: `percent(100)` alone. Bevy lays roots out in a grid whose
/// tracks grow with them, so that is the window's size at least.
#[test]
fn a_paper_larger_than_the_window_scrolls() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        @theme::paper()
        Node { flex_direction: FlexDirection::Column }
        Children [
            @PastelScroll
            Node { flex_grow: 1., min_height: px(0) }
            Children [ Node { width: px(1000), height: px(1000), flex_shrink: 0. } ]
        ]
    });
    frames(&mut app, 3);
    let scroll = one::<PastelScroll>(&mut app);
    assert_eq!(rect(&app, scroll), Rect::new(0.0, 0.0, 400.0, 800.0));
}

/// A modal's card stays inside the window however tall its contents, so a
/// scroll in it scrolls.
///
/// Wrong answer: a card as tall as its contents, centred, which runs out
/// of the window at the top and the bottom.
#[test]
fn a_modal_taller_than_the_window_scrolls() {
    let mut app = app();
    let contents = bsn_list! {
        @PastelScroll
        Node { flex_grow: 1., min_height: px(0) }
        Children [ Node { height: px(1000), flex_shrink: 0. } ]
    };
    app.world_mut().commands().spawn_scene(bsn! {
        @PastelModal { @contents: contents, @width: px(300) }
    });
    frames(&mut app, 3);
    let card = one::<ModalDialog>(&mut app);
    let scroll = one::<PastelScroll>(&mut app);
    // The backdrop's padding, then the card's border and padding.
    assert_eq!(rect(&app, card), Rect::new(50.0, 16.0, 350.0, 784.0));
    assert_eq!(rect(&app, scroll), Rect::new(71.0, 37.0, 329.0, 763.0));
}
