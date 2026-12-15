//! pastel_ui's controls, spawned in an app as a game would: they lay out as
//! touch targets, sit on the shared headless parts, and their skins ease,
//! lift and print their patterns.

use std::time::Duration;

use bevy::{
    asset::LoadState,
    camera::{CameraPlugin, RenderTargetInfo},
    input::InputPlugin,
    input_focus::{InputFocus, InputFocusPlugin, InputFocusVisible},
    prelude::*,
    scene::ScenePlugin,
    time::TimeUpdateStrategy,
    ui::{Checked, InteractionDisabled, UiPlugin},
    ui_widgets::{Activate, Button, RadioButton},
    window::{ExitCondition, PrimaryWindow, WindowResolution},
};
use headless_ui::interaction::{Interactive, VisualState};
use pastel_ui::{
    PastelUiPlugin,
    controls::{
        CheckTick, PastelCheckbox, PastelChoice, PastelPager, PastelStepper, PastelTextButton,
        StepperValue,
    },
    headless::{Choice, Pager, Stepper, StepperKey, stepper_self_update},
    pattern::{Pattern, PatternFill, PatternLayer, TILE_PX, patterned},
    skin::{self, Skin},
    theme::{self, Palette, TARGET_MIN, Tint},
};

/// An app laying out its UI in a 400 × 800 dp window at scale 2, its clock
/// stepping a 60th of a second a frame, with the kit and its faces loaded.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        ScenePlugin,
        InputPlugin,
        InputFocusPlugin,
        bevy::ui_widgets::UiWidgetsPlugins,
        bevy::picking::DefaultPickingPlugins,
        TransformPlugin,
        CameraPlugin,
        WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            close_when_requested: false,
            ..default()
        },
        UiPlugin,
        bevy::text::TextPlugin,
        bevy::image::ImagePlugin::default(),
        PastelUiPlugin,
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        1.0 / 60.0,
    )))
    .init_asset::<bevy::image::TextureAtlasLayout>()
    .init_asset::<bevy::mesh::Mesh>()
    .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
    .add_observer(stepper_self_update);
    let world = app.world_mut();
    world.spawn((
        Window {
            resolution: WindowResolution::new(400, 800),
            ..default()
        },
        PrimaryWindow,
    ));
    let mut camera = Camera::default();
    camera.computed.target_info = Some(RenderTargetInfo {
        physical_size: UVec2::new(800, 1600),
        scale_factor: 2.0,
    });
    world.spawn((Camera2d, camera));
    load_fonts(&mut app);
    app
}

fn load_fonts(app: &mut App) {
    let server = app.world().resource::<AssetServer>().clone();
    let faces: Vec<Handle<Font>> = [theme::FONT_BODY, theme::FONT_HAND, theme::FONT_FLOURISH]
        .into_iter()
        .map(|path| server.load(path))
        .collect();
    for _ in 0..1000 {
        if faces
            .iter()
            .all(|face| matches!(server.load_state(face), LoadState::Loaded))
        {
            app.world_mut().spawn(KeptFaces(faces));
            return;
        }
        app.update();
        std::thread::yield_now();
    }
    panic!("the kit's faces never loaded");
}

#[derive(Component)]
struct KeptFaces(#[allow(dead_code)] Vec<Handle<Font>>);

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn all<F: bevy::ecs::query::QueryFilter>(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, F>().iter(world).collect()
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
                @patterned(fill, BorderRadius::all(px(12)))
                Node { width: px(300), height: px(100) }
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
