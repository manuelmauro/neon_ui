//! The kits' screens, to look at, and to compare: the same settings screen
//! drawn by pastel_ui and by neon_ui, over the same headless parts, and
//! neon's gallery of the widgets the settings have no use for.
//!
//! ```text
//! cargo run -p showcase -- pastel
//! cargo run -p showcase -- neon
//! cargo run -p showcase -- gallery
//! cargo run -p showcase -- pastel --screenshot pastel.png
//! ```
//!
//! On the web (`just web`), the page's query picks the screen
//! (`index.html?neon`), and `just screenshot` captures it in headless
//! Chrome, where a desktop without a display can't draw a window.
//!
//! With `--screenshot`, it saves the window once the fonts and patterns
//! are in, and quits.

use bevy::{
    camera::{ImageRenderTarget, RenderTarget},
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::screenshot::{Screenshot, save_to_disk},
    },
    ui_widgets::checkbox_self_update,
    window::WindowResolution,
};
use headless_ui::headless::stepper_self_update;

#[derive(Resource)]
struct ScreenshotTo(Option<String>);

/// The picture a screenshot is drawn into: a phone's screen at 2×.
#[derive(Resource)]
struct Picture(Handle<Image>);

/// The window's size, in dp.
const SIZE: (u32, u32) = (412, 900);

/// The program's arguments: on the web, the page's query (`?neon`).
fn args() -> Vec<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let query = web_sys::window()
            .and_then(|window| window.location().search().ok())
            .unwrap_or_default();
        std::iter::once("showcase".to_string())
            .chain(query.trim_start_matches('?').split('&').map(String::from))
            .filter(|arg| !arg.is_empty())
            .collect()
    }
    #[cfg(not(target_arch = "wasm32"))]
    std::env::args().collect()
}

fn main() {
    let args = args();
    let kit = args.get(1).cloned().unwrap_or_else(|| "pastel".into());
    let screenshot = args
        .iter()
        .position(|a| a == "--screenshot")
        .and_then(|i| args.get(i + 1).cloned());

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: format!("{kit} — showcase"),
            resolution: WindowResolution::new(SIZE.0, SIZE.1),
            canvas: Some("#showcase".into()),
            // On the web, the page's size: a screenshot picks it.
            fit_canvas_to_parent: true,
            ..default()
        }),
        ..default()
    }))
    .insert_resource(ScreenshotTo(screenshot))
    .add_observer(checkbox_self_update)
    .add_observer(stepper_self_update)
    .add_systems(Startup, spawn_camera)
    .add_systems(Update, take_screenshot);
    match kit.as_str() {
        "gallery" => app
            .add_plugins(neon_ui::NeonUiPlugins)
            .insert_resource(ClearColor(neon_ui::theme::neon::VOID))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn_scene(screens::neon::gallery());
            }),
        "neon" => app
            .add_plugins(neon_ui::NeonUiPlugins)
            .insert_resource(ClearColor(neon_ui::theme::neon::VOID))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn_scene(screens::neon::tea_party());
            }),
        _ => app
            .add_plugins(pastel_ui::PastelUiPlugins)
            .insert_resource(ClearColor(pastel_ui::theme::pastel::CREAM))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn_scene(screens::pastel::tea_party());
            }),
    };
    app.run();
}

/// The camera the UI is drawn with: into the window, or, for a
/// screenshot, into a picture of a phone's screen at 2× (a window that
/// isn't shown may never be drawn).
fn spawn_camera(to: Res<ScreenshotTo>, mut images: ResMut<Assets<Image>>, mut commands: Commands) {
    if to.0.is_none() {
        commands.spawn(Camera2d);
        return;
    }
    let image =
        Image::new_target_texture(SIZE.0 * 2, SIZE.1 * 2, TextureFormat::Bgra8UnormSrgb, None);
    let handle = images.add(image);
    commands.spawn((
        Camera2d,
        RenderTarget::Image(ImageRenderTarget {
            handle: handle.clone(),
            scale_factor: 2.0,
        }),
    ));
    commands.insert_resource(Picture(handle));
}

/// Saves the picture once it has drawn for a while (shaders compiled,
/// fonts and images in), and quits once the picture is on disk.
fn take_screenshot(
    to: Res<ScreenshotTo>,
    picture: Option<Res<Picture>>,
    time: Res<Time>,
    mut frames: Local<u32>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let (Some(path), Some(picture)) = (&to.0, picture) else {
        return;
    };
    *frames += 1;
    if *frames == 600 {
        info!("screenshot at {:.1}s", time.elapsed_secs());
        commands
            .spawn(Screenshot::image(picture.0.clone()))
            .observe(save_to_disk(path.clone()));
    }
    if *frames > 660 && std::path::Path::new(path).exists() {
        exit.write(AppExit::Success);
    }
}
