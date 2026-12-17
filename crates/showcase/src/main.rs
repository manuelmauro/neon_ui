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
//! With `--screenshot`, it draws the screen into a picture the size of a
//! phone's, at 2×, rather than into the window, saves it after a few
//! seconds, for the fonts and patterns to be in, and quits. With
//! `--bench`, it plays a scripted session as fast as it can draw, writes
//! how long its frames took, and quits (see [`bench`]).

use std::{error::Error, io::Cursor, path::Path, time::Duration};

use bevy::{
    camera::{ImageRenderTarget, RenderTarget},
    image::ImageFormat,
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    time::common_conditions::once_after_delay,
    ui::IsDefaultUiCamera,
    ui_widgets::checkbox_self_update,
    window::{ExitSystems, WindowResolution},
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

/// The picture to take: there is one only for [`Mode::Screenshot`].
#[derive(Resource)]
struct ScreenshotTo {
    path: String,
    /// Whether [`finish_screenshot`] was through with it.
    finished: bool,
}

/// How long the screen is drawn for before its picture is taken: pipelines
/// compile, and faces and patterns load. A time, as nothing holds the frames
/// to a pace when none is shown in the window.
const SETTLE: Duration = Duration::from_secs(5);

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
    if let Mode::Screenshot(path) = &mode
        && let Err(error) = clear_picture(path)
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
        app.insert_resource(ScreenshotTo {
            path: path.clone(),
            finished: false,
        })
        .add_systems(Update, take_screenshot.run_if(once_after_delay(SETTLE)))
        // After what quits as the window is closed.
        .add_systems(Last, refuse_early_exit.after(ExitSystems));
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

/// Takes the picture of what the camera draws into. The target is the
/// camera's own: Bevy takes the same image at another scale for another
/// target, which nothing is drawn into.
fn take_screenshot(target: Single<&RenderTarget, With<IsDefaultUiCamera>>, mut commands: Commands) {
    commands
        .spawn(Screenshot(target.clone()))
        .observe(finish_screenshot);
}

/// Saves the picture taken, and quits: with an error if it can't be saved.
fn finish_screenshot(
    captured: On<ScreenshotCaptured>,
    mut to: ResMut<ScreenshotTo>,
    mut exit: MessageWriter<AppExit>,
) {
    to.finished = true;
    exit.write(match save_picture(&captured.image, &to.path) {
        Ok(()) => AppExit::Success,
        Err(error) => {
            error!("{}: {error}", to.path);
            AppExit::error()
        }
    });
}

/// Makes sure a picture can be saved to `path`, by saving a small one, and
/// that none is there: one left from an earlier run could be taken for this
/// one's.
///
/// # Errors
///
/// If a picture can't be saved to `path`.
fn clear_picture(path: &str) -> Result<(), Box<dyn Error>> {
    save_picture(&Image::default(), path)?;
    Ok(std::fs::remove_file(path)?)
}

/// Saves `image` to `path`, in the format its extension names.
///
/// Bevy's own `save_to_disk` only logs what goes wrong, and leaves an empty
/// file where it has no encoder for the format.
///
/// # Errors
///
/// If there is no such format, or `path` can't be written to.
fn save_picture(image: &Image, path: &str) -> Result<(), Box<dyn Error>> {
    let format = Path::new(path)
        .extension()
        .and_then(|extension| ImageFormat::from_extension(extension.to_str()?))
        .and_then(|format| format.as_image_crate_format())
        .ok_or("no picture can be written in that format: try .png")?;
    let mut bytes = Cursor::new(Vec::new());
    // Without the alpha, which isn't how see-through the screen is.
    let picture = image.clone().try_into_dynamic()?.to_rgb8();
    picture.write_to(&mut bytes, format)?;
    Ok(std::fs::write(path, bytes.into_inner())?)
}

/// Quitting before the picture is taken, as closing the window does, leaves
/// none: that is an error, not a success.
fn refuse_early_exit(to: Res<ScreenshotTo>, mut exits: ResMut<Messages<AppExit>>) {
    if !to.finished && !exits.is_empty() {
        error!("quit before the picture was taken: nothing is saved");
        exits.write(AppExit::error());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use bevy::{
        ecs::system::RunSystemOnce, time::TimeUpdateStrategy, ui::DefaultUiCamera,
        window::WindowRef,
    };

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

    /// What a frame of the tests' apps takes.
    const FRAME: Duration = Duration::from_millis(100);

    /// An app that was asked for `mode`, with nothing drawn.
    fn camera_app(mode: &Mode) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME));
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
        while app.world().resource::<Time>().elapsed() < SETTLE {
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

    /// A path in a new directory of its own, for a file of this `name`.
    fn new_path(name: &str) -> String {
        static PATHS: AtomicUsize = AtomicUsize::new(0);
        let n = PATHS.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("showcase-picture-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name).display().to_string()
    }

    /// Has an app asked for a screenshot at `path` take it, as the renderer
    /// hands it over, and returns how it quits.
    fn capture(path: &str) -> Option<AppExit> {
        let mut app = camera_app(&Mode::Screenshot(path.to_owned()));
        assert_eq!(settle(&mut app).len(), 1);
        let world = app.world_mut();
        let entity = world
            .query_filtered::<Entity, With<Screenshot>>()
            .single(world)
            .unwrap();
        let image = Image::default();
        world.trigger(ScreenshotCaptured { entity, image });
        app.update();
        app.should_exit()
    }

    /// Wrong answer: waiting for a file to be there, which quits as if all
    /// were well on an empty one or an earlier one, and never without one.
    #[test]
    fn it_quits_as_the_picture_was_saved_or_not() {
        let path = new_path("out.png");
        assert_eq!(capture(&path), Some(AppExit::Success));
        assert!(std::fs::metadata(&path).unwrap().len() > 0);

        let nowhere = format!("{path}/in/no/directory.png");
        assert_eq!(capture(&nowhere), Some(AppExit::error()));
    }

    /// An earlier picture is gone once the next one is asked for, and what
    /// can't be saved is known before the screen is drawn.
    #[test]
    fn a_picture_starts_without_an_earlier_one() {
        let path = new_path("out.png");
        std::fs::write(&path, "the picture before").unwrap();
        assert!(clear_picture(&path).is_ok());
        assert!(!Path::new(&path).exists());
        assert!(clear_picture(&path).is_ok(), "nothing to remove");
        assert!(clear_picture(&format!("{path}/in/no/directory.png")).is_err());
    }

    /// Bevy is built without an encoder for JPEG, and there is no telling
    /// what to write to a path that doesn't say. What is there isn't ours
    /// then: it stays as it was.
    #[test]
    fn a_path_of_no_known_format_is_refused_and_left_alone() {
        for name in ["out.jpg", "out.txt", "out"] {
            let path = new_path(name);
            assert!(clear_picture(&path).is_err(), "{name}");
            assert!(!Path::new(&path).exists(), "{name}");
            std::fs::write(&path, "something else").unwrap();
            assert!(clear_picture(&path).is_err(), "{name}");
            assert_eq!(std::fs::read(&path).unwrap(), b"something else", "{name}");
        }
    }

    /// Closing the window before the picture is taken is an error: there is
    /// none.
    #[test]
    fn quitting_before_the_picture_is_an_error() {
        let mut app = screenshot_app();
        app.update();
        app.world_mut().write_message(AppExit::Success);
        app.update();
        assert_eq!(app.should_exit(), Some(AppExit::error()));
    }

    /// Wrong answer: counting frames, which a fast machine draws before the
    /// fonts and patterns are in.
    #[test]
    fn a_picture_waits_as_long_however_fast_the_frames() {
        let mut app = screenshot_app();
        let frame = TimeUpdateStrategy::ManualDuration(Duration::from_millis(1));
        app.insert_resource(frame);
        for _ in 0..1000 {
            app.update();
        }
        let world = app.world_mut();
        assert_eq!(world.query::<&Screenshot>().iter(world).count(), 0);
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
