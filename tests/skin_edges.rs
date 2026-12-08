//! Edges of the kit's skins: quick taps, settling, and fonts with no
//! [`Fonts`](theme::Fonts) inserted.

use bevy::{
    asset::AssetPath,
    camera::NormalizedRenderTarget,
    input::{
        InputPlugin,
        touch::{TouchInput, TouchPhase},
    },
    input_focus::InputFocusPlugin,
    picking::{
        backend::HitData,
        events::{Pointer, PointerPress},
        pointer::{Location, PointerButton, PointerId},
    },
    prelude::*,
    scene::ScenePlugin,
    text::FontSource,
    time::TimeUpdateStrategy,
    ui::{Pressed, UiScale},
    ui_widgets::{Button, ButtonPlugin},
};
use neon_ui::{
    NeonUiPlugin,
    skin::{self, Look, Skin},
    theme::{self, Tint},
};
use std::time::Duration;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        ScenePlugin,
        InputPlugin,
        InputFocusPlugin,
        ButtonPlugin,
        NeonUiPlugin,
    ))
    .init_resource::<UiScale>()
    // Labels hold handles to the embedded fonts, which this app never loads.
    .init_asset::<Font>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        16,
    )));
    app
}

fn find<C: Component>(app: &mut App) -> Entity {
    app.world_mut()
        .query_filtered::<Entity, With<C>>()
        .single(app.world())
        .unwrap()
}

/// Presses `button` with the touch `id`, as picking would.
fn touch_press(app: &mut App, button: Entity, id: u64) {
    let location = Location {
        target: NormalizedRenderTarget::None {
            width: 100,
            height: 100,
        },
        position: Vec2::ZERO,
    };
    app.world_mut().trigger(PointerPress {
        entity: button,
        pointer: Pointer::new(PointerId::Touch(id), location),
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
        count: 1,
    });
    app.world_mut().flush();
}

fn touch(app: &mut App, id: u64, phase: TouchPhase) {
    app.world_mut().write_message(TouchInput {
        phase,
        position: Vec2::ZERO,
        window: Entity::PLACEHOLDER,
        force: None,
        id,
    });
}

/// A quick tap, too quick for picking to see the release, lets go of the
/// button its touch pressed once that touch ends or is cancelled, and of
/// no other: a finger still down, or still moving, keeps its button
/// pressed.
#[test]
fn a_touch_lets_go_of_the_button_it_pressed_when_it_ends() {
    let mut app = app();
    let [first, second, third] =
        [(); 3].map(|_| app.world_mut().spawn((Node::default(), Button)).id());
    app.update();
    touch_press(&mut app, first, 1);
    touch_press(&mut app, second, 2);
    touch_press(&mut app, third, 3);
    for button in [first, second, third] {
        assert!(app.world().entity(button).contains::<Pressed>());
    }

    touch(&mut app, 1, TouchPhase::Moved);
    app.update();
    assert!(app.world().entity(first).contains::<Pressed>(), "moving");

    touch(&mut app, 1, TouchPhase::Ended);
    touch(&mut app, 3, TouchPhase::Canceled);
    app.update();
    assert!(!app.world().entity(first).contains::<Pressed>(), "ended");
    assert!(
        app.world().entity(second).contains::<Pressed>(),
        "still down"
    );
    assert!(
        !app.world().entity(third).contains::<Pressed>(),
        "cancelled"
    );
}

/// A widget that has settled on its look writes nothing more, frame after
/// frame, so it costs nothing and a fade that is over stays over.
#[test]
fn a_settled_skin_writes_nothing() {
    let mut app = app();
    app.world_mut().commands().spawn_scene(bsn! {
        Node @skin::skinned(skin::ROW) Children [
            @theme::text("x", theme::FONT_SM, Tint::TEXT)
        ]
    });
    for _ in 0..3 {
        app.update();
    }
    let widget = find::<Skin>(&mut app);
    let label = find::<Text>(&mut app);
    let changed = |app: &App| {
        let world = app.world();
        (
            world
                .entity(widget)
                .get_ref::<BackgroundColor>()
                .unwrap()
                .last_changed(),
            world
                .entity(widget)
                .get_ref::<BorderColor>()
                .unwrap()
                .last_changed(),
            world
                .entity(label)
                .get_ref::<TextColor>()
                .unwrap()
                .last_changed(),
        )
    };
    let then = changed(&app);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(changed(&app), then);
}

/// A look all but reached is taken outright: within 0.002 of it, the
/// widget lands exactly on its colours rather than creeping on forever.
#[test]
fn a_look_all_but_reached_is_landed_on() {
    let mut app = app();
    let skin = |red: f32| Skin {
        idle: Look {
            fill: Tint::color(Color::linear_rgb(red, 0.0, 0.0)),
            ..skin::ROW.idle
        },
        ..skin::ROW
    };
    app.world_mut().commands().spawn_scene(bsn! {
        Node @skin::skinned(skin(0.0))
    });
    app.update();
    app.update();
    let widget = find::<Skin>(&mut app);
    let fill = |app: &App| app.world().get::<BackgroundColor>(widget).unwrap().0;
    assert_eq!(fill(&app), Color::linear_rgb(0.0, 0.0, 0.0));

    app.world_mut().entity_mut(widget).insert(skin(0.002));
    app.update();
    assert_eq!(fill(&app), Color::linear_rgb(0.002, 0.0, 0.0));
}

/// A game that inserts no fonts writes in the kit's own, at the size asked.
#[test]
fn text_without_fonts_is_written_in_the_kits_at_its_size() {
    let mut app = app();
    app.world_mut().remove_resource::<theme::Fonts>();
    app.world_mut().commands().spawn_scene(bsn! {
        Node Children [
            @theme::text("body", theme::FONT_3XL, Tint::TEXT)
        ]
    });
    app.update();
    let label = find::<Text>(&mut app);
    let font = app.world().get::<TextFont>(label).unwrap();
    assert_eq!(font.font_size, theme::FONT_3XL);
    let FontSource::Handle(handle) = &font.font else {
        panic!("{:?} is not a handle", font.font);
    };
    assert_eq!(handle.path(), Some(&AssetPath::parse(theme::FONT)));
}
