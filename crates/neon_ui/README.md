# neon_ui

A mobile-first UI kit for [Bevy] 0.20 games: neon over deep space, with square corners,
hairline frames with a thick accent stripe, a condensed face (Rajdhani by
default) and glows instead of drop shadows.
Which neons, and which faces, are the game's.

The kit is mobile first (see [the ADR](docs/adr/mobile-first-dp-layout.md)):

- **Real units.** Every size is in dp, Bevy's logical pixels: Android's
  dp, and iOS's and the web's pt. The UI is not scaled to fit the window,
  so a 48 px button is 48 dp on every screen.
- **Platform minimums.** Controls are touch targets of at least
  `theme::TARGET_MIN` (48 dp) both ways; text is never under 12 sp; the
  palette's text meets 4.5:1 contrast and its frames 3:1. Tests hold the
  kit to all three.
- **Responsive layout.** `layout::WindowClass` (compact, medium,
  expanded, as in Material 3) tells screens when to switch arrangement.
  Under 360 dp wide the UI scales down a little, never below ×0.85; past
  that, content scrolls in a `NeonScroll`.
- **Text size.** The type tokens are in rem, and `theme::TextScale`
  (1.0–2.0) sets the root size: fill it from the OS text size or an
  in-app setting, and all the kit's text follows.

- `theme`: the `Palette` and `Fonts` resources, `Tint`s (a colour by its
  role in the palette, or a fixed one), `contrast` and `composite`,
  typography (in rem, scaled by `TextScale`), spacing and touch-target
  tokens; text and panels.
- `skin`: `Skin`s, which ease widgets between their idle, hover, pressed
  and disabled looks, nudging them any way and lighting their `SkinIcon`s
  and `SkinStripe` marks along; the kit's skins (`skin::ROW`, ...);
  `skinned` and `interactive`; a fix for quick taps that would otherwise
  leave buttons stuck pressed.
- `anim`: `FadeOut`, which takes a node and everything under it
  (including what is spawned there later) to transparent and makes them
  inert, as HTML's `inert` does (off the pointer, out of the tab order and
  directional navigation, focus on them let go, hidden from screen
  readers), then leaves it or despawns it. Fades inside fades multiply;
  removing one puts the node back. `AnimPlugin` adds the fades alone, for
  a test, and may be added next to the kit's plugins too.
- `controls`: `NeonButton`, `NeonTextButton`, `NeonCheckbox`, `NeonPager`
  (previous and next buttons around "page / pages") and `NeonStepper` (a
  whole number between − and + keys), the last two drawn over the
  headless parts below; `NeonChoice` (one of a few options, side by side
  or stacked, over the headless `Choice`) and `NeonDropdown` (one of a list, as a button showing the
  chosen option that opens a popup of them all, placed under or over it
  inside the safe area and scrolling when taller than the room it has;
  touch, mouse and keyboard; drawn over the headless `Dropdown`). Both trigger `ChoiceChanged`, so one swaps
  for the other, and an observer may refuse the choice by setting
  `selected` back. A dropdown's `DropdownOptions` may be replaced while
  it is open; a choice left past their end moves to the last option and
  triggers `ChoiceChanged`.
- `headless`: behaviour without a look, for widgets `bevy_ui_widgets`
  lacks, shared with every kit on the `headless_ui` crate (as are `anim`,
  `focus`, `layout`, `overscroll`, `safe_area` and `scroll`, re-exported
  here). `Choice` keeps which of a few options is chosen, checking its
  `ChoiceOption` radio buttons, and triggers `ChoiceChanged`. `Stepper` keeps a whole number within a range, stepped by
  `StepperKey` buttons; it is controlled, triggering `ValueChange<i64>`
  (`stepper_self_update` applies it), and disables a key at its end of the
  range. `Pager` turns a page within `0..pages` with `PagerStep` buttons
  and triggers `PageChanged`; a `PageSwipe` turns it once far enough
  (`SWIPE_DISTANCE`, or the area's `SwipeThreshold`) or flicked
  (`FLICK_VELOCITY`), and in progress reports how far and how fast it
  has gone (`travelled`, `sideways`, `velocity`), to follow it. A swipe
  presses nothing it starts on: a control given `ActivateOnPress` in the
  area activates on a tap there, as in a scroll. That is decided as the
  control is given it: one moved into an area, or with an area added
  around it, afterwards keeps firing as the finger lands, and one moved
  out stays a tap control, until `ActivateOnPress` is removed, if there,
  and inserted again.
  `Carousel` is a pager whose pages (`CarouselPage(index)` children) sit
  side by side in a row: a swipe pans them one to one with the finger,
  and let go, the row springs (`PAN_RATE`, critically damped, never past
  the page) to the page nearest the pan, or the next one a flick's way
  (the same flick rules as `PageSwipe`). Grabbed as it springs, it stops
  under the finger; dragged past an end, it gives a little (`EDGE_GIVE`)
  and lights the edge. Its `pan()`, in pages, is the one value the pages
  follow, and a game can follow it too (a camera between two places).
  `Pager::page` is the committed page: set it (or `Pager::go_to`) from a
  button, a key or Back and the pan springs there. Pages move by
  transform, in one grid cell (the carousel is as tall as its tallest
  page); a page off it hides, and a page sliding in or out other than the
  committed one is shielded from taps (drags still pan). The keys and
  the focus go to the committed page once the pan is half way to it, and
  until then the keys stay with the page nearest the pan on the way
  there. The other pages are out of the tab order, off the arrows and
  hidden from screen readers (a tab index a game puts on one meanwhile
  is its own once the page has the keys, one it takes off comes back),
  focus on them is let go, and a `CarouselFocus` takes the focus as the
  committed page takes the keys. The game spawns the pages, all or only
  those near the pan.
  A `PageSwipe` on the carousel, or on an area around it (a whole
  screen), pans it; carousels nest as page swipes do. The game sets
  `ReducedMotion` to have carousels cut instead. `Dropdown` picks one of a list from a popup
  it spawns as a UI root over the rest, places under or over itself
  inside the safe area (`DropdownPlacement`) and scrolls; touch, mouse
  and keyboard. It triggers `DropdownPopupSpawned` for a look to fill the
  popup with `DropdownOption` buttons, marks the selected one
  `SelectedOption` (to screen readers it is a combo box, its popup a list
  box of options, the selected one selected), and is controlled, triggering `ValueChange<usize>`
  (`dropdown_self_update` applies it). Esc closes an open popup and goes
  no further; a platform Back (Android's) doesn't go through focus, so a
  game's Back handler asks `OpenDropdowns` first:
  `if dropdowns.close_all() { return; }`. `HeadlessPlugin` adds them
  alone.
- `containers`: `screen_root`, `rule` (a divider), `NeonModal`,
  `NeonHeader` (a caption on the left, anything on the right) and
  `NeonCallout` (a row with a coloured stripe on its left, for cases or
  rules told apart by colour).
- `chart`: `NeonChart`, 2D charts drawn with UI nodes (lines, steps and
  glowing markers over scaled axes), with scales, "nice" ticks and label
  formats; `NeonLegend`, a swatch and caption per series.
- `display`: `NeonBar` (a track and a glowing fill, its value and colours
  on the component), `NeonMeter` (a label, a bar filled to a value, and
  the value as a percentage; a dash without one), `NeonStat` (a large
  value with a caption under or over it), `NeonDots` (one dot per step,
  the current one lit, or the light spread between two as a `position`,
  such as a carousel's pan, moves) and `NeonTable` (faint column titles over striped
  rows of any cell scenes, with a faint row when empty).
- `focus`: focus rings for keyboard navigation.
- `safe_area`: lays out `SafeAreaRoot`s inside the safe area on Android
  and iOS.
- `layout`: `WindowClass`, the window's width class, and
  `ResponsivePlugin`, which keeps it current and scales the UI down a
  little in windows under `MIN_LAYOUT_WIDTH`.
- `scroll`: `NeonScroll`, a column that scrolls by touch drag, mouse
  wheel and trackpad. A drag past `DRAG_SLOP` scrolls without pressing the
  control it started on, even one given `ActivateOnPress`.

The kit is laid out like `bevy_feathers` and built on the same headless
`bevy_ui_widgets`, but made for games: skins ease between looks instead
of switching colour tokens. Behaviour `bevy_ui_widgets` lacks is written
headless first, in `headless`, which knows nothing of the theme or skins;
the controls only add the look.

## Use

```rust
use bevy::prelude::*;
use neon_ui::{NeonUiPlugins, containers, controls::NeonTextButton, skin, theme::{self, Tint}};

app.add_plugins(NeonUiPlugins);

commands.spawn_scene(bsn! {
    @containers::screen_root()
    Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center }
    Children [
        @theme::panel()
        Children [
            @theme::display("PAUSED", theme::FONT_3XL, Tint::CHROME)
            --
            @NeonTextButton { @label: "RESUME", @skin: skin::ROW_ACCENT }
            on(|_: On<Activate>| info!("resume"))
            Node { height: px(56) }
        ]
    ]
});
```

A `screen_root` is never larger than the window, and a `NeonModal`'s panel
never larger than the screen. Put content that may not fit (a long list, a
large `TextScale`) in a `NeonScroll` with
`Node { flex_grow: 1., min_height: px(0) }`. Without one, centred content
that is too tall is cut off at the top as well as the bottom.

Controls are scene components: set the props you need and leave the rest
to their defaults. Controls activate on a tap, as on Android and iOS: when the finger lifts
on them, and sliding off cancels. Add `ActivateOnPress` to a control whose
moment matters (a game's answer) to have it activate as the finger lands.
Buttons trigger `Activate`.
Checkboxes are controlled: they trigger `ValueChange<bool>`, and your
observer inserts or removes `Checked`. A stepper's, a pager's and a
choice's state is on the headless part they come with, which you patch:
`@NeonStepper { @suffix: "-BACK" } Stepper { value: 3, min: 1, max: 9 }`,
`@NeonPager Pager { pages: 4 }`,
`@NeonChoice { @options: options } Choice { selected: 1 }`. Add `InteractionDisabled` to turn a
control off. Text anywhere inside a button takes its skin's colour, except
under `OwnTextColor`.

`NeonModal` is built on the headless `ModalDialog`: focus stays inside it,
and Esc or a press on the backdrop triggers `RequestClose`, which you
observe on the modal to close it.

## Theming

The kit draws with the `Palette` resource: a colour per role, such as the
interface's chrome, what the pointer is on, the way forward, surfaces,
frames, fills and text. It is `Palette::NEON` (violet chrome, mint under
the pointer, magenta forward; the colours are named in `theme::neon`)
unless the game inserts its own:

```rust
app.insert_resource(Palette {
    chrome: rgb(255, 98, 81),
    pointer: rgb(252, 226, 8),
    forward: rgb(8, 226, 252),
    ..Palette::NEON
});
```

Colours given to the kit are `Tint`s, so a widget can take a role
(`Tint::POINTER`, `Tint::TEXT_MUTED.with_alpha(0.5)`) or a fixed `Color`.
The kit's skins (`skin::ROW`, `ROW_ACCENT`, `ROW_SELECTED`, `ROW_INERT`,
`KEY`, `TOGGLE_ON`, `TOGGLE_OFF`) are made of roles, so they follow the palette.
A game's own skins are built from the public `Look` fields, of roles or
colours, often starting from one of the kit's looks:

```rust
use bevy::prelude::*;
use neon_ui::{
    skin::{self, FillGradient, Look, Skin, SkinEasing},
    theme::{self, Tint},
};

/// An answer button: lights up in place, glowing wider under the pointer.
const ANSWER: Skin = Skin {
    idle: Look {
        text: Tint::TEXT,
        glow_radius: 14.0,
        ..skin::ROW.idle
    },
    hover: Look {
        glow_radius: 26.0,
        glow_spread: 2.0,
        nudge: Vec2::ZERO,
        ..skin::ROW.hover
    },
    press: Look {
        fill: Tint::POINTER,
        text: Tint::INK,
        nudge: Vec2::ZERO,
        ..skin::ROW.press
    },
    disabled: skin::DISABLED,
};

/// A plate in the forward colour, filled top to bottom with a gradient.
const PLATE: Skin = Skin::still(Look {
    fill: Tint::FORWARD_SOFT,
    fill_gradient: Some(FillGradient::to_bottom(Tint::SURFACE_DEEP)),
    edge: Tint::FORWARD,
    stripe: Tint::FORWARD,
    text: Tint::FORWARD,
    glow: Tint::GLOW_FORWARD,
    glow_radius: 20.0,
    glow_spread: 0.0,
    nudge: Vec2::ZERO,
});

// Colours ease in about 0.12s and glows in 0.3s, like CSS transitions.
app.insert_resource(SkinEasing::from_seconds(0.12, 0.3));

commands.spawn_scene(bsn! {
    @NeonTextButton { @label: "MATCH", @skin: ANSWER }
});
commands.spawn_scene(bsn! {
    Node { padding: UiRect::all(px(12)) }
    @skin::skinned(PLATE)
    Children [ @theme::display("TARGET", theme::FONT_SM, Tint::FORWARD) ]
});
```

`Skin::still` makes a skin that doesn't react to the pointer, and
`skin::skinned` draws any node with a skin. The kit's looks glow 22
pixels wide (`skin::GLOW_RADIUS`) with no spread, and `SkinEasing`
eases colours and glows alike at 24 per second unless the game inserts
its own. A game's own scenes take the palette's colours with
`theme::themed` and `theme::tinted`, which work them out as the scene
spawns.

Set the palette before spawning: widgets read it as they spawn. Skins,
focus rings, bars, meters, dots and charts follow a later change; other
colours keep the palette they spawned with.

- **With `bevy_feathers`:** `FeathersPlugins` adds `TabNavigationPlugin`
  and `CursorIconPlugin` too, so disable them in the kit's group:
  `NeonUiPlugins.build().disable::<TabNavigationPlugin>().disable::<CursorIconPlugin>()`.

- **Fonts:** text is written in the `Fonts` resource's body and display
  faces, asset paths that default to the Rajdhani the plugin embeds
  (`theme::FONT` and `theme::FONT_DISPLAY`, listed in `theme::FACES`).
  Insert your own to change them, and load them before the first screen,
  for example in a loading state, so that no frame shows without text.
- **Scaling:** a game that sets `UiScale` itself disables the kit's
  fallback: `NeonUiPlugins.build().disable::<ResponsivePlugin>()`.
- **Android:** the activity measures the insets and calls a native
  `setSafeArea(int, int, int, int)`. Export it from the game's crate, named
  after the activity's package and class:

  ```rust
  neon_ui::export_android_safe_area!(Java_com_example_game_MainActivity_setSafeArea);
  ```

## Charts

A `NeonChart` holds a horizontal scale, up to one vertical `Axis` per side
and a list of `Series`, all in data units, and redraws whenever its data
or its laid-out size changes:

```rust
use neon_ui::{chart::{Axis, Format, NeonChart, Scale, Series, Side, Ticks}, theme::Tint};

let scores: Vec<DVec2> = (0..10).map(|i| DVec2::new(i as f64, 50.0 + 4.0 * i as f64)).collect();
let chart = NeonChart::new(Scale::linear(0.0, 9.0))
    .axis(
        Axis::right(Scale::linear(0.0, 100.0))
            .ticks(Ticks::Nice(3))
            .format(Format::percent())
            .color(Tint::POINTER),
    )
    .series(Series::line(scores.clone()).on(Side::Right).color(Tint::POINTER).width(1.5))
    .series(Series::points(scores).on(Side::Right).color(Tint::POINTER).width(7.0).emphasize_last(12.0));

commands.spawn_scene(bsn! {
    chart
    Node { width: percent(100), height: px(240) }
});
```

Axis labels sit just outside the chart's node, so leave about 30 logical
pixels for them on each side that has an axis. A series is drawn against
the axis on its side; one whose side has no axis is left out. Bars,
categorical or logarithmic axes, x-axis labels and hover come when a chart
needs them.

## Bevy features

The kit enables only the Bevy features it uses (`just clippy` checks
that it builds with them alone). Rendering (`bevy_ui_render`, a window
backend) is the game's choice.

## License

The code is available under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. The Rajdhani font is under the SIL Open Font License; see
[src/fonts/Rajdhani-OFL.txt](src/fonts/Rajdhani-OFL.txt).

[Bevy]: https://bevy.org
