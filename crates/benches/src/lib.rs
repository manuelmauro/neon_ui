//! What the benchmarks run: screens that stay in one state frame after
//! frame ([`Steady`]), and single frames that do a lot at once
//! ([`Moment`]). The frame times and the memory report run the same ones,
//! from [`steady`] and [`moments`], under the same ids. `tests/scenarios.rs`
//! pins that each does what its name says, so none quietly measures an idle
//! screen.

use bevy::{
    app::Plugins, input::touch::TouchPhase, prelude::*, ui::InteractionDisabled,
    ui_widgets::Checkbox,
};
use headless_ui::{
    anim::{AfterFade, FadeOut},
    headless::{Carousel, Dropdown},
    interaction::Interactive,
    safe_area::SafeAreaRoot,
    scroll::Scroll,
    tokens::{FONT_MD, TARGET_MIN, TextScale},
};
use neon_ui::chart::NeonChart;
use ui_testkit::{DT, all, frames, layout_app, load_faces, one, rect, touch};

/// The window every scenario is laid out in, in dp: a phone's.
const WINDOW: (u32, u32) = (412, 900);

/// Frames for a screen to be drawn in full and to ease to a stop.
const SETTLE: usize = 60;

/// How far the finger goes up and down each frame, in dp.
const STROKE: f32 = 10.0;

/// An app with no kit, its start-up not yet run.
pub fn bare_app() -> App {
    app_with(())
}

fn app_with<M>(plugins: impl Plugins<M>) -> App {
    let (width, height) = WINDOW;
    layout_app(width, height, plugins)
}

/// One of the kits, to run the same scenario in each.
#[derive(Clone, Copy, Debug)]
pub enum Kit {
    Neon,
    Pastel,
}

impl Kit {
    pub const ALL: [Kit; 2] = [Kit::Neon, Kit::Pastel];

    pub fn name(self) -> &'static str {
        match self {
            Kit::Neon => "neon",
            Kit::Pastel => "pastel",
        }
    }

    /// An app with the kit, its start-up not yet run.
    pub fn app(self) -> App {
        match self {
            Kit::Neon => app_with(neon_ui::NeonUiPlugins),
            Kit::Pastel => app_with(pastel_ui::PastelUiPlugins),
        }
    }

    /// An app with the kit and its faces, and nothing on screen.
    pub fn ready(self) -> App {
        let mut app = self.app();
        match self {
            Kit::Neon => load_faces(&mut app, neon_ui::theme::FACES),
            Kit::Pastel => load_faces(&mut app, pastel_ui::theme::FACES),
        }
        app
    }

    /// The tea party's settings.
    pub fn tea_party(self) -> Box<dyn Scene> {
        match self {
            Kit::Neon => Box::new(screens::neon::tea_party()),
            Kit::Pastel => Box::new(screens::pastel::tea_party()),
        }
    }

    /// A scrolling list of `rows` checkboxes.
    pub fn list(self, rows: usize) -> Box<dyn Scene> {
        match self {
            Kit::Neon => Box::new(screens::neon::list(rows)),
            Kit::Pastel => Box::new(screens::pastel::list(rows)),
        }
    }

    /// Makes easing so slow that it never arrives.
    fn ease_forever(self, app: &mut App) {
        const AGES: f32 = 1e9;
        match self {
            Kit::Neon => {
                app.insert_resource(neon_ui::skin::SkinEasing::from_seconds(AGES, AGES));
            }
            Kit::Pastel => {
                app.insert_resource(pastel_ui::skin::SkinEasing::from_seconds(AGES, AGES));
            }
        }
    }

    /// Swaps the palette for one whose chrome is another colour, or back.
    fn swap_palette(self, app: &mut App, swapped: bool) {
        let chrome = Color::srgb(0.9, 0.5, 0.1);
        match self {
            Kit::Neon => {
                let mut palette = neon_ui::theme::Palette::NEON;
                if swapped {
                    palette.chrome = chrome;
                }
                app.insert_resource(palette);
            }
            Kit::Pastel => {
                let mut palette = pastel_ui::theme::Palette::PASTEL;
                if swapped {
                    palette.chrome = chrome;
                }
                app.insert_resource(palette);
            }
        }
    }
}

/// A scenario, by the id both reports give it. It is made ready only when
/// it is run, so one that is filtered out costs nothing.
pub struct Scenario<S> {
    pub id: String,
    pub ready: Box<dyn Fn() -> S>,
}

impl<S> Scenario<S> {
    fn new(id: impl Into<String>, ready: impl Fn() -> S + 'static) -> Self {
        Self {
            id: id.into(),
            ready: Box::new(ready),
        }
    }
}

/// Rows of the lists at rest.
const LISTS: [usize; 3] = [10, 100, 1000];

/// Readies a list of so many rows.
type OfList = fn(Kit, usize) -> Steady;

/// Every steady screen that is measured.
pub fn steady() -> Vec<Scenario<Steady>> {
    let mut all = vec![
        Scenario::new("idle/bare", Steady::bare),
        Scenario::new("panning/neon", Steady::panning),
    ];
    for rows in LISTS {
        all.push(Scenario::new(format!("idle/plain/{rows}"), move || {
            Steady::plain(rows)
        }));
    }
    for kit in Kit::ALL {
        let name = kit.name();
        all.push(Scenario::new(format!("idle/{name}/tea_party"), move || {
            Steady::idle(kit, kit.tea_party())
        }));
        for rows in LISTS {
            all.push(Scenario::new(format!("idle/{name}/{rows}"), move || {
                Steady::idle(kit, kit.list(rows))
            }));
        }
        for rows in [10, 100] {
            all.push(Scenario::new(format!("easing/{name}/{rows}"), move || {
                Steady::easing(kit, rows)
            }));
        }
        all.push(Scenario::new(format!("resizing/{name}"), move || {
            Steady::resizing(kit)
        }));
        let of_a_list: [(&str, OfList); 3] = [
            ("fading", Steady::fading),
            ("scrolling", Steady::scrolling),
            ("overscrolling", Steady::overscrolling),
        ];
        for (does, ready) in of_a_list {
            all.push(Scenario::new(format!("{does}/{name}/100"), move || {
                ready(kit, 100)
            }));
        }
    }
    all
}

type OfKit = fn(Kit) -> Moment;

/// Every moment that is measured.
pub fn moments() -> Vec<Scenario<Moment>> {
    let mut all = vec![
        Scenario::new("popup_spawns/neon", Moment::popup_spawns),
        Scenario::new("chart_redraws/neon", Moment::chart_redraws),
    ];
    for kit in Kit::ALL {
        let of_a_kit: [(&str, OfKit); 4] = [
            ("screen_appears", Moment::screen_appears),
            ("after_resize", Moment::after_resize),
            ("palette_swaps", Moment::palette_swaps),
            ("text_grows", Moment::text_grows),
        ];
        for (does, ready) in of_a_kit {
            let id = format!("{does}/{}", kit.name());
            all.push(Scenario::new(id, move || ready(kit)));
        }
    }
    all
}

/// How wide a narrowed screen is, in percent of the window.
const NARROWED: f32 = 90.0;

/// Gives the screen, the UI's one root, `width` percent of the window.
fn set_screen_width(app: &mut App, width: f32) {
    let [screen] = all::<(With<Node>, Without<ChildOf>)>(app)[..] else {
        panic!("one screen");
    };
    let mut node = app.world_mut().get_mut::<Node>(screen).expect("a screen");
    node.width = percent(width);
}

/// Shows `scene` in `app` and lets it come to rest.
pub fn showing(app: App, scene: impl Scene) -> App {
    ui_testkit::showing(app, scene, SETTLE)
}

/// The face of the neon list's labels, for an app without the kit.
const FACE: &[u8] = include_bytes!("../../neon_ui/src/fonts/Rajdhani-Bold.ttf");

/// The nodes of the neon list, with nothing of the kit on them: in a
/// scrolling column, `rows` of Bevy's own checkboxes, each a box with a
/// mark in it and a label.
fn plain_list(rows: usize, face: &Handle<Font>) -> impl Bundle {
    let face = face.clone();
    let row = move |row| {
        let label = TextFont {
            font: face.clone().into(),
            font_size: FONT_MD,
            ..default()
        };
        (
            Checkbox,
            Node {
                min_width: px(TARGET_MIN),
                min_height: px(TARGET_MIN),
                padding: UiRect::axes(px(12), px(6)),
                column_gap: px(10),
                align_items: AlignItems::Center,
                ..default()
            },
            children![
                (
                    Node {
                        width: px(18),
                        height: px(18),
                        flex_shrink: 0.0,
                        border: UiRect::all(px(1)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BorderColor::all(Color::WHITE),
                    children![(
                        Node {
                            width: px(8),
                            height: px(8),
                            ..default()
                        },
                        BackgroundColor(Color::WHITE),
                    )],
                ),
                (Text(format!("OPTION {row}")), label),
            ],
        )
    };
    let column = Node {
        flex_direction: FlexDirection::Column,
        ..default()
    };
    (
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            top: px(0),
            bottom: px(0),
            ..column.clone()
        },
        children![(
            Node {
                flex_grow: 1.0,
                min_height: px(0),
                overflow: Overflow::scroll_y(),
                ..column
            },
            Children::spawn(SpawnIter((0..rows).map(row))),
        )],
    )
}

/// What a [`Steady`] screen's player does before each frame.
type Input = Box<dyn FnMut(&mut App)>;

/// A screen that does the same work every frame, for as long as it runs.
pub struct Steady {
    pub app: App,
    input: Input,
}

impl Steady {
    fn new(app: App, input: impl FnMut(&mut App) + 'static) -> Self {
        Self {
            app,
            input: Box::new(input),
        }
    }

    /// Lets the player act, then has `measure` run the next frame, so what
    /// the script costs is left out of it.
    pub fn frame<T>(&mut self, measure: impl FnOnce(&mut App) -> T) -> T {
        (self.input)(&mut self.app);
        measure(&mut self.app)
    }

    /// Bevy alone, with one empty node: the least a frame takes. Bevy's own
    /// work grows with the nodes, so what a kit adds is not what is over
    /// this, but what is over [`plain`](Self::plain).
    pub fn bare() -> Self {
        let mut app = bare_app();
        app.world_mut().spawn(Node::default());
        frames(&mut app, SETTLE);
        Self::new(app, |_| {})
    }

    /// Bevy alone, with the neon list's nodes and text: what is over it in
    /// the kit's list of as many `rows` is the kit's.
    pub fn plain(rows: usize) -> Self {
        let mut app = bare_app();
        let face = Font::from_bytes(FACE.to_vec());
        let face = app.world_mut().resource_mut::<Assets<Font>>().add(face);
        app.world_mut().spawn(plain_list(rows, &face));
        frames(&mut app, SETTLE);
        Self::new(app, |_| {})
    }

    /// `scene`, settled, and nobody touching it.
    pub fn idle(kit: Kit, scene: impl Scene) -> Self {
        Self::new(showing(kit.ready(), scene), |_| {})
    }

    /// A list of `rows` controls, each easing to another look.
    pub fn easing(kit: Kit, rows: usize) -> Self {
        let mut app = showing(kit.ready(), kit.list(rows));
        kit.ease_forever(&mut app);
        for control in all::<With<Interactive>>(&mut app) {
            app.world_mut()
                .entity_mut(control)
                .insert(InteractionDisabled);
        }
        frames(&mut app, 2);
        Self::new(app, |_| {})
    }

    /// The tea party narrowed and widened again, a little each frame, as
    /// a window's edge is dragged.
    pub fn resizing(kit: Kit) -> Self {
        let app = showing(kit.ready(), kit.tea_party());
        let mut narrower = true;
        Self::new(app, move |app| {
            set_screen_width(app, if narrower { NARROWED } else { 100.0 });
            narrower = !narrower;
        })
    }

    /// A finger scrolling a list of `rows` controls up and down.
    pub fn scrolling(kit: Kit, rows: usize) -> Self {
        let mut app = showing(kit.ready(), kit.list(rows));
        let scroll = one::<Scroll>(&mut app);
        let finger = rect(&app, scroll).center();
        // Away from the top first, where it would pull on the edge.
        Self::stroking(app, finger, Vec2::NEG_Y)
    }

    /// A finger pulling a list of `rows` controls past its top, more and
    /// less, so the edge glows and is lit anew each frame.
    pub fn overscrolling(kit: Kit, rows: usize) -> Self {
        let mut app = showing(kit.ready(), kit.list(rows));
        let scroll = one::<Scroll>(&mut app);
        let finger = rect(&app, scroll).center();
        Self::stroking(app, finger, Vec2::Y)
    }

    /// A list of `rows` controls fading out, and never done: each frame
    /// finds it a little fainter than the last, or a little less faint.
    pub fn fading(kit: Kit, rows: usize) -> Self {
        let mut app = showing(kit.ready(), kit.list(rows));
        let root = one::<SafeAreaRoot>(&mut app);
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.update();
        let mut elapsed = DT;
        let mut further = true;
        Self::new(app, move |app| {
            // A fade moves with the time it has run for: lengthened as that
            // grows, it stays about half way, however long it is measured.
            elapsed += DT;
            let gone = if further { 0.6 } else { 0.4 };
            further = !further;
            let mut fade = app.world_mut().get_mut::<FadeOut>(root);
            fade.as_mut().expect("the list fades").seconds = elapsed / gone;
        })
    }

    /// A finger panning the neon gallery's carousel from side to side.
    pub fn panning() -> Self {
        let mut app = showing(Kit::Neon.ready(), screens::neon::gallery());
        let carousel = one::<Carousel>(&mut app);
        let finger = rect(&app, carousel).center();
        // Towards the second page: the first has none before it.
        Self::stroking(app, finger, Vec2::NEG_X)
    }

    /// Lands a finger at `from`, drags it `way`, and strokes from there.
    fn stroking(mut app: App, from: Vec2, way: Vec2) -> Self {
        touch(&mut app, TouchPhase::Started, from);
        app.update();
        let mut at = from;
        for _ in 0..5 {
            at += way * STROKE;
            touch(&mut app, TouchPhase::Moved, at);
            app.update();
        }
        let mut back = true;
        Self::new(app, move |app| {
            at += way * if back { -STROKE } else { STROKE };
            back = !back;
            touch(app, TouchPhase::Moved, at);
        })
    }
}

/// A frame that does a lot at once, over and over: made ready, run, and put
/// back as it was. Its glyphs are drawn already, as after the first time.
pub struct Moment {
    pub app: App,
    begin: Input,
    end: Input,
}

impl Moment {
    fn new(
        app: App,
        begin: impl FnMut(&mut App) + 'static,
        end: impl FnMut(&mut App) + 'static,
    ) -> Self {
        let mut moment = Self {
            app,
            begin: Box::new(begin),
            end: Box::new(end),
        };
        // Once before it is measured: the glyphs it shows are drawn the
        // first time only, and would make that one dearer than the rest.
        moment.frame(App::update);
        moment
    }

    /// Makes the next frame the one to measure, has `measure` run it, then
    /// puts everything back and lets it come to rest.
    pub fn frame<T>(&mut self, measure: impl FnOnce(&mut App) -> T) -> T {
        (self.begin)(&mut self.app);
        let measured = measure(&mut self.app);
        (self.end)(&mut self.app);
        frames(&mut self.app, SETTLE);
        measured
    }

    /// The tea party appearing.
    pub fn screen_appears(kit: Kit) -> Self {
        Self::new(
            kit.ready(),
            move |app| {
                app.world_mut().commands().spawn_scene(kit.tea_party());
            },
            despawn_screens,
        )
    }

    /// The frame after the tea party is narrowed: laid out already in the
    /// frame it was, the screen should be at rest.
    pub fn after_resize(kit: Kit) -> Self {
        Self::new(
            showing(kit.ready(), kit.tea_party()),
            |app| {
                set_screen_width(app, NARROWED);
                app.update();
            },
            |app| set_screen_width(app, 100.0),
        )
    }

    /// The tea party taking another palette.
    pub fn palette_swaps(kit: Kit) -> Self {
        Self::new(
            showing(kit.ready(), kit.tea_party()),
            move |app| kit.swap_palette(app, true),
            move |app| kit.swap_palette(app, false),
        )
    }

    /// The tea party's text growing by half, and everything around it
    /// laid out again. Drawing the larger glyphs, which a player's first
    /// change of size also waits for, is left out.
    pub fn text_grows(kit: Kit) -> Self {
        Self::new(
            showing(kit.ready(), kit.tea_party()),
            |app| {
                app.insert_resource(TextScale::new(1.5));
            },
            |app| {
                app.insert_resource(TextScale::new(1.0));
            },
        )
    }

    /// The neon gallery's dropdown spawning its popup, the first of the
    /// three frames it takes to open. The popup is still hidden after it:
    /// the other two, which aren't measured, place it and then show it.
    pub fn popup_spawns() -> Self {
        let mut app = showing(Kit::Neon.ready(), screens::neon::gallery());
        let dropdown = one::<Dropdown>(&mut app);
        let set = move |app: &mut App, open| {
            let mut dropdown = app
                .world_mut()
                .get_mut::<Dropdown>(dropdown)
                .expect("the gallery's dropdown");
            dropdown.open = open;
        };
        Self::new(app, move |app| set(app, true), move |app| set(app, false))
    }

    /// The neon gallery's chart taking new scores.
    pub fn chart_redraws() -> Self {
        let mut app = showing(Kit::Neon.ready(), screens::neon::gallery());
        let chart = one::<NeonChart>(&mut app);
        let set = move |app: &mut App, games| {
            app.world_mut()
                .entity_mut(chart)
                .insert(screens::neon::scores(games));
        };
        Self::new(app, move |app| set(app, 1), move |app| set(app, 0))
    }
}

/// Despawns every UI root, and all that is in it.
fn despawn_screens(app: &mut App) {
    for root in all::<(With<Node>, Without<ChildOf>)>(app) {
        app.world_mut().despawn(root);
    }
}
