//! What the kits' tests and benchmarks share: apps that lay a UI out
//! without a window or a renderer, on a fixed 60 fps clock, and a scripted
//! finger. It knows neither kit: each caller adds the one it looks at.
//!
//! Development only. No kit depends on it outside its tests.

use std::time::Duration;

use bevy::{
    app::Plugins,
    asset::LoadState,
    camera::{CameraPlugin, NormalizedRenderTarget, RenderTargetInfo},
    ecs::query::QueryFilter,
    input::InputPlugin,
    input_focus::InputFocusPlugin,
    picking::{
        events::{PointerCancel, PointerDrag, PointerDragEnd},
        pointer::{Location, PointerButton, PointerId},
    },
    prelude::*,
    scene::ScenePlugin,
    time::TimeUpdateStrategy,
    ui::{UiPlugin, UiScale},
    window::{ExitCondition, PrimaryWindow, WindowPlugin, WindowResolution},
};

/// One frame, in seconds. The apps' time steps by exactly this each update
/// but the first, which only starts the clock and takes no time.
pub const DT: f32 = 1.0 / 60.0;

/// A headless app (no layout, no window) whose clock steps a 60th of a
/// second a frame.
pub fn headless_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputPlugin, InputFocusPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            DT,
        )))
        .init_resource::<UiScale>();
    app
}

/// An app laying out its UI in a `width` × `height` dp window at scale 2,
/// its clock stepping a 60th of a second a frame, with Bevy's headless
/// widgets and `plugins` (the kit, usually) added.
pub fn layout_app<M>(width: u32, height: u32, plugins: impl Plugins<M>) -> App {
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
    ))
    .add_plugins(plugins)
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        DT,
    )))
    .init_asset::<bevy::image::TextureAtlasLayout>()
    .init_asset::<bevy::mesh::Mesh>()
    .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>();
    let world = app.world_mut();
    world.spawn((
        Window {
            resolution: WindowResolution::new(width, height),
            ..default()
        },
        PrimaryWindow,
    ));
    let mut camera = Camera::default();
    camera.computed.target_info = Some(RenderTargetInfo {
        physical_size: UVec2::new(width * 2, height * 2),
        scale_factor: 2.0,
    });
    world.spawn((Camera2d, camera));
    app
}

/// Loads the faces at `paths` and runs frames until they are in, so text
/// spawned after is measured from its first frame, as it would be after a
/// loading screen. How many frames that takes varies: spawn what is traced
/// or measured after it.
///
/// # Panics
///
/// If a face fails to load, or is not in after 1000 frames.
pub fn load_faces<const N: usize>(app: &mut App, paths: [&'static str; N]) {
    let server = app.world().resource::<AssetServer>().clone();
    let faces: Vec<Handle<Font>> = paths.into_iter().map(|path| server.load(path)).collect();
    for _ in 0..1000 {
        let mut loaded = true;
        for (face, path) in faces.iter().zip(paths) {
            match server.load_state(face) {
                LoadState::Loaded => {}
                LoadState::Failed(error) => panic!("{path} failed to load: {error}"),
                _ => loaded = false,
            }
        }
        if loaded {
            // Kept, so the faces aren't dropped and loaded again.
            app.world_mut().spawn(KeptFaces(faces));
            return;
        }
        app.update();
        std::thread::yield_now();
    }
    panic!("the faces never loaded: {paths:?}");
}

/// Holds the loaded faces for as long as the app runs.
#[derive(Component)]
struct KeptFaces(#[expect(dead_code, reason = "held, never read")] Vec<Handle<Font>>);

/// Runs `n` frames.
pub fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// The one entity with a `C`.
pub fn one<C: Component>(app: &mut App) -> Entity {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<C>>()
        .single(world)
        .unwrap()
}

/// Every entity matching `F`, by index: in spawn order, as long as none was
/// despawned before them, since a later spawn may take its index again.
pub fn all<F: QueryFilter>(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    let mut found: Vec<Entity> = world.query_filtered::<Entity, F>().iter(world).collect();
    // `Entity`'s own order compares opaque bits, which run against the index.
    found.sort_by_key(|entity| entity.index_u32());
    found
}

/// Where `entity` was laid out, in dp.
pub fn rect(app: &App, entity: Entity) -> Rect {
    let world = app.world();
    let node = world.get::<ComputedNode>(entity).unwrap();
    let at = world.get::<UiGlobalTransform>(entity).unwrap();
    let scale = node.inverse_scale_factor;
    Rect::from_center_size(at.translation * scale, node.size() * scale)
}

/// A touch, for the pointer events the tests trigger.
pub fn pointer() -> Pointer {
    let location = Location {
        target: NormalizedRenderTarget::None {
            width: 400,
            height: 800,
        },
        position: Vec2::ZERO,
    };
    Pointer::new(PointerId::Touch(1), location)
}

/// Triggers a drag by `delta` on `entity`, as picking would. Unlike
/// [`end_drag`] and [`cancel`] it writes no message: the kits observe drags
/// where they bubble, and read only the ends from picking's messages.
pub fn drag(app: &mut App, entity: Entity, delta: Vec2) {
    app.world_mut().trigger(PointerDrag {
        entity,
        pointer: pointer(),
        button: PointerButton::Primary,
        distance: Vec2::ZERO,
        delta,
    });
}

/// Ends the drag on `entity`, as picking would: triggered on it, and
/// written as a message for what reads them.
pub fn end_drag(app: &mut App, entity: Entity) {
    let end = PointerDragEnd {
        entity,
        pointer: pointer(),
        button: PointerButton::Primary,
        distance: Vec2::ZERO,
    };
    app.world_mut().trigger(end.clone());
    app.world_mut().write_message(end);
}

/// Cancels the touch on `entity`, as the system would.
pub fn cancel(app: &mut App, entity: Entity) {
    let hit = bevy::picking::backend::HitData::new(Entity::PLACEHOLDER, 0.0, None, None);
    let cancel = PointerCancel {
        entity,
        pointer: pointer(),
        hit,
    };
    app.world_mut().trigger(cancel.clone());
    app.world_mut().write_message(cancel);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Entity`'s own order runs against the order of spawning: sorting by
    /// it lists the last one first.
    #[test]
    fn all_lists_in_spawn_order() {
        let mut app = App::new();
        let spawned: Vec<Entity> = (0..4)
            .map(|_| app.world_mut().spawn(Node::default()).id())
            .collect();
        // Moved to another table, the first is no longer the first a query
        // meets.
        app.world_mut()
            .entity_mut(spawned[0])
            .insert(Name::new("moved"));
        assert_eq!(all::<With<Node>>(&mut app), spawned);
    }

    /// A wrong path fails at once and by name, not after a thousand frames.
    #[test]
    #[should_panic(expected = "fonts/missing.ttf failed to load")]
    fn a_face_that_is_not_there_is_named() {
        let mut app = layout_app(400, 300, ());
        load_faces(&mut app, ["fonts/missing.ttf"]);
    }
}
