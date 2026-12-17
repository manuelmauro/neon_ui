//! The kits' screens, to look at, and to compare: the same settings screen
//! drawn by pastel_ui and by neon_ui, over the same headless parts, and
//! neon's gallery of the widgets the settings have no use for.
//!
//! ```text
//! cargo run -p showcase -- pastel
//! cargo run -p showcase -- neon
//! cargo run -p showcase -- gallery
//! cargo run -p showcase -- pastel --screenshot pastel.png
//! cargo run --release -p showcase -- pastel --bench pastel.json
//! ```
//!
//! On the web (`just web`), the page's query picks the screen
//! (`index.html?neon`), and `just screenshot` captures it in headless
//! Chrome, where a desktop without a display can't draw a window.
//!
//! With `--screenshot`, it saves the window once the fonts and patterns
//! are in, and quits. With `--bench`, it plays a scripted session as fast
//! as it can draw, writes how long its frames took, and quits (see
//! [`bench`]).

use bevy::{
    camera::{ImageRenderTarget, RenderTarget},
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::screenshot::{Screenshot, save_to_disk},
    },
    ui::IsDefaultUiCamera,
    ui_widgets::checkbox_self_update,
    window::WindowResolution,
};
use headless_ui::headless::stepper_self_update;

// The web has no file to write the times to.
#[cfg(not(target_arch = "wasm32"))]
mod bench;

/// The screens there are to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Pastel,
    Neon,
    Gallery,
}

impl Screen {
    const ALL: [Screen; 3] = [Screen::Pastel, Screen::Neon, Screen::Gallery];

    fn name(self) -> &'static str {
        match self {
            Screen::Pastel => "pastel",
            Screen::Neon => "neon",
            Screen::Gallery => "gallery",
        }
    }

    fn named(name: &str) -> Option<Screen> {
        Screen::ALL.into_iter().find(|screen| screen.name() == name)
    }
}

/// What to do with the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Mode {
    /// Show it until the window is closed.
    Show,
    /// Save a picture of it to this path, and quit.
    Screenshot(String),
    /// Time it, write the times to this path, and quit.
    #[cfg(not(target_arch = "wasm32"))]
    Bench(String),
}

/// Where to save the picture: there is one only for [`Mode::Screenshot`].
#[derive(Resource)]
struct ScreenshotTo(String);

/// How many frames the screen is drawn for before its picture is taken.
const SETTLE: u32 = 600;

/// The window's size, in dp.
const SIZE: (u32, u32) = (412, 900);

/// The program's arguments, after its name: on the web, the screen the
/// page's query names (`?neon`), if it names one.
fn args() -> Vec<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let query = web_sys::window()
            .and_then(|window| window.location().search().ok())
            .unwrap_or_default();
        // A link may carry parameters of its own: they are not for us.
        query
            .trim_start_matches('?')
            .split('&')
            .filter(|arg| Screen::named(arg).is_some())
            .take(1)
            .map(String::from)
            .collect()
    }
    #[cfg(not(target_arch = "wasm32"))]
    std::env::args().skip(1).collect()
}

/// The screen and what to do with it, as `args` ask: pastel's, to look at,
/// if they don't say.
///
/// # Errors
///
/// If they ask for something there is not, so a misspelt screen isn't taken
/// for another one, or for two things at once.
fn parse(args: impl IntoIterator<Item = String>) -> Result<(Screen, Mode), String> {
    let mut args = args.into_iter();
    let (mut screen, mut mode) = (None, None);
    while let Some(arg) = args.next() {
        let mut path = || args.next().ok_or(format!("{arg} needs a path to write to"));
        let asked = match arg.as_str() {
            "--screenshot" => Mode::Screenshot(path()?),
            #[cfg(not(target_arch = "wasm32"))]
            "--bench" => Mode::Bench(path()?),
            name => {
                let names = Screen::ALL.map(Screen::name).join(", ");
                let named =
                    Screen::named(name).ok_or(format!("no screen {name:?}: there are {names}"))?;
                if screen.replace(named).is_some() {
                    return Err("one screen at a time".to_owned());
                }
                continue;
            }
        };
        if mode.replace(asked).is_some() {
            return Err("one picture or one bench at a time".to_owned());
        }
    }
    Ok((screen.unwrap_or(Screen::Pastel), mode.unwrap_or(Mode::Show)))
}

fn main() -> AppExit {
    #[cfg(not(target_arch = "wasm32"))]
    let started = std::time::Instant::now();
    let (screen, mode) = match parse(args()) {
        Ok(asked) => asked,
        Err(error) => {
            // The app would log it, but there is none yet.
            eprintln!("{error}");
            return AppExit::error();
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if let Mode::Bench(path) = &mode
        && let Err(error) = bench::clear(path)
    {
        eprintln!("{path}: {error}");
        return AppExit::error();
    }
    let size = match &mode {
        #[cfg(not(target_arch = "wasm32"))]
        Mode::Bench(_) => bench::SIZE,
        _ => SIZE,
    };

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: format!("{} — showcase", screen.name()),
            resolution: WindowResolution::new(size.0, size.1),
            canvas: Some("#showcase".into()),
            // On the web, the page's size: a screenshot picks it.
            fit_canvas_to_parent: true,
            ..default()
        }),
        ..default()
    }));
    add_camera(&mut app, &mode);
    show(&mut app, screen);
    #[cfg(not(target_arch = "wasm32"))]
    if let Mode::Bench(path) = mode {
        app.add_plugins(bench::BenchPlugin {
            screen: screen.name(),
            path,
            started,
        });
    }
    app.run()
}

/// Adds `screen`, its kit, and what its controls need to change.
fn show(app: &mut App, screen: Screen) {
    app.add_observer(checkbox_self_update)
        .add_observer(stepper_self_update);
    match screen {
        Screen::Gallery => app
            .add_plugins(neon_ui::NeonUiPlugins)
            .insert_resource(ClearColor(neon_ui::theme::neon::VOID))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn_scene(screens::neon::gallery());
            }),
        Screen::Neon => app
            .add_plugins(neon_ui::NeonUiPlugins)
            .insert_resource(ClearColor(neon_ui::theme::neon::VOID))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn_scene(screens::neon::tea_party());
            }),
        Screen::Pastel => app
            .add_plugins(pastel_ui::PastelUiPlugins)
            .insert_resource(ClearColor(pastel_ui::theme::pastel::CREAM))
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn_scene(screens::pastel::tea_party());
            }),
    };
}

/// Adds the camera the UI is drawn with, and, if `mode` asks for a
/// picture, what takes it.
fn add_camera(app: &mut App, mode: &Mode) {
    app.add_systems(Startup, spawn_camera);
    if let Mode::Screenshot(path) = mode {
        app.insert_resource(ScreenshotTo(path.clone()))
            .add_systems(Update, take_screenshot);
    }
}

/// The camera the UI is drawn with: into the window, or, for a
/// screenshot, into a picture of a phone's screen at 2× (a window that
/// isn't shown may never be drawn).
fn spawn_camera(
    to: Option<Res<ScreenshotTo>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    if to.is_none() {
        commands.spawn(Camera2d);
        return;
    }
    let image =
        Image::new_target_texture(SIZE.0 * 2, SIZE.1 * 2, TextureFormat::Bgra8UnormSrgb, None);
    let target = RenderTarget::Image(ImageRenderTarget {
        handle: images.add(image),
        scale_factor: 2.0,
    });
    // Bevy gives the UI to a camera that draws into the window, unless one
    // is marked.
    commands.spawn((Camera2d, IsDefaultUiCamera, target));
}

/// Saves the picture once it has drawn for a while (shaders compiled,
/// fonts and images in), and quits once the picture is on disk.
fn take_screenshot(
    to: Res<ScreenshotTo>,
    // The camera's own target: Bevy takes the same image at another scale
    // for another target, which nothing is drawn into.
    target: Single<&RenderTarget, With<IsDefaultUiCamera>>,
    time: Res<Time>,
    mut frames: Local<u32>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    *frames += 1;
    if *frames == SETTLE {
        info!("screenshot at {:.1}s", time.elapsed_secs());
        commands
            .spawn(Screenshot(target.clone()))
            .observe(save_to_disk(to.0.clone()));
    }
    if *frames > SETTLE + 60 && std::path::Path::new(&to.0).exists() {
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use bevy::{ecs::system::RunSystemOnce, ui::DefaultUiCamera, window::WindowRef};

    use super::*;

    fn asked(line: &str) -> Result<(Screen, Mode), String> {
        parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn the_arguments_name_a_screen_and_what_to_do_with_it() {
        let bench = || Mode::Bench("out.json".to_owned());
        let picture = || Mode::Screenshot("out.png".to_owned());
        assert_eq!(asked(""), Ok((Screen::Pastel, Mode::Show)));
        assert_eq!(asked("neon"), Ok((Screen::Neon, Mode::Show)));
        assert_eq!(
            asked("gallery --bench out.json"),
            Ok((Screen::Gallery, bench()))
        );
        assert_eq!(asked("--bench out.json neon"), Ok((Screen::Neon, bench())));
        assert_eq!(asked("--bench out.json"), Ok((Screen::Pastel, bench())));
        assert_eq!(
            asked("neon --screenshot out.png"),
            Ok((Screen::Neon, picture()))
        );
    }

    /// Wrong answer: showing pastel for whatever isn't known, which a bench
    /// would then report under the name it was given.
    #[test]
    fn what_there_is_not_is_refused() {
        for line in [
            "galery --bench out.json",
            "galery",
            "neon pastel",
            "neon --bench",
            "--bench a.json --screenshot a.png",
            "--bench a.json --bench b.json",
        ] {
            assert!(asked(line).is_err(), "{line}");
        }
    }

    /// An app that was asked for `mode`, with nothing drawn.
    fn camera_app(mode: &Mode) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>();
        add_camera(&mut app, mode);
        app
    }

    /// An app that was asked for a screenshot. The path is never written to.
    fn screenshot_app() -> App {
        camera_app(&Mode::Screenshot("never-written.png".to_owned()))
    }

    /// Runs `app` for as long as a screen is drawn before its picture is
    /// taken, and returns the screenshots asked for by then.
    fn settle(app: &mut App) -> Vec<RenderTarget> {
        for _ in 0..SETTLE {
            app.update();
        }
        let world = app.world_mut();
        let mut screenshots = world.query::<&Screenshot>();
        screenshots.iter(world).map(|s| s.0.clone()).collect()
    }

    /// What the app's only camera draws into.
    fn drawn(app: &mut App) -> RenderTarget {
        let world = app.world_mut();
        let mut cameras = world.query_filtered::<&RenderTarget, With<Camera2d>>();
        cameras.single(world).unwrap().clone()
    }

    /// The screens draw into the picture: they name no camera, so they go
    /// to Bevy's default one.
    ///
    /// Wrong answer: a camera Bevy doesn't choose, as it looks only at
    /// those that draw into the window: the picture has the background
    /// alone.
    #[test]
    fn the_screens_are_drawn_into_the_picture() {
        let mut app = screenshot_app();
        app.update();
        let world = app.world_mut();
        let camera = world
            .query_filtered::<Entity, With<Camera2d>>()
            .single(world)
            .unwrap();
        let chosen = world
            .run_system_once(|ui: DefaultUiCamera| ui.get())
            .unwrap();
        assert_eq!(chosen, Some(camera));
    }

    /// A screenshot is of what the camera draws into: a phone's screen, at
    /// 2×. Bevy tells targets apart by their scale as well as their image.
    ///
    /// Wrong answers: the same image at a scale of 1, which nothing is
    /// drawn into, so that the picture saved is black; and a camera at a
    /// scale of 1 too, which lays the screen out for a tablet.
    #[test]
    fn a_screenshot_is_of_what_the_camera_draws_into() {
        let mut app = screenshot_app();
        let saved = settle(&mut app);
        let drawn = drawn(&mut app);
        assert_eq!(saved.len(), 1, "one picture, once the screen has settled");
        assert_eq!(saved[0].normalize(None), drawn.normalize(None));
        let RenderTarget::Image(picture) = drawn else {
            panic!("the camera draws into {drawn:?}");
        };
        assert_eq!(picture.scale_factor, 2.0);
        let images = app.world().resource::<Assets<Image>>();
        let size = images.get(&picture.handle).unwrap().size();
        assert_eq!(size, UVec2::new(824, 1800));
    }

    /// A screen that is only shown is drawn into the window, and no picture
    /// is taken of it.
    #[test]
    fn a_screen_to_look_at_is_drawn_into_the_window() {
        let mut app = camera_app(&Mode::Show);
        assert!(settle(&mut app).is_empty());
        let drawn = drawn(&mut app);
        assert!(
            matches!(drawn, RenderTarget::Window(WindowRef::Primary)),
            "{drawn:?}"
        );
    }
}
