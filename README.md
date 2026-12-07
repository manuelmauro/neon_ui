# neon_ui

A UI kit for [Bevy] 0.20 games, extracted from [nback]: neon over deep space,
with square corners, hairline frames with a thick accent stripe, a
condensed face (Rajdhani) and glows instead of drop shadows.

- `theme`: palette, typography and spacing tokens; text and panels;
  `Skin`s, which ease widgets between their idle, hover, pressed and
  disabled looks; a fix for quick taps that would otherwise leave
  buttons stuck pressed.
- `controls`: `NeonButton`, `NeonTextButton`, `NeonCheckbox`, `NeonPager`
  (previous and next buttons around "page / pages"; it triggers
  `PageChanged`) and `NeonStepper` (a whole number between − and + keys,
  kept within a range; it triggers `ValueChange<i64>`).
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
  the current one lit) and `NeonTable` (faint column titles over striped
  rows of any cell scenes, with a faint row when empty).
- `focus`: focus rings for keyboard navigation.
- `safe_area`: lays out `SafeAreaRoot`s inside the safe area on Android
  and iOS.
- UI scaling: `Val::Px` values are authored for a reference size and scaled
  uniformly to the window.

The kit is laid out like `bevy_feathers` and built on the same headless
`bevy_ui_widgets`, but made for games: skins ease between looks instead
of switching colour tokens.

## Use

```rust
use bevy::prelude::*;
use neon_ui::{NeonUiPlugins, containers, controls::NeonTextButton, theme};

app.add_plugins(NeonUiPlugins {
    reference_size: Vec2::new(720.0, 1280.0),
});

commands.spawn_scene(bsn! {
    @containers::screen_root()
    Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center }
    Children [
        @theme::panel()
        Children [
            @theme::display("PAUSED", theme::FONT_3XL, theme::VIOLET)
            --
            @NeonTextButton { @label: "RESUME", @skin: theme::ROW_ACCENT }
            on(|_: On<Activate>| info!("resume"))
            Node { height: px(56) }
        ]
    ]
});
```

Controls are scene components: set the props you need and leave the rest
to their defaults. Buttons activate on press-down and trigger `Activate`.
Checkboxes are controlled: they trigger `ValueChange<bool>`, and your
observer inserts or removes `Checked`. Add `InteractionDisabled` to turn a
control off. Text anywhere inside a button takes its skin's colour, except
under `OwnTextColor`.

`NeonModal` is built on the headless `ModalDialog`: focus stays inside it,
and Esc or a press on the backdrop triggers `RequestClose`, which you
observe on the modal to close it.

A game's own skins are built from the public `Look` fields and the
palette, as nback does in `src/style.rs`.

- **With `bevy_feathers`:** `FeathersPlugins` adds `TabNavigationPlugin`
  and `CursorIconPlugin` too, so disable them in the kit's group:
  `NeonUiPlugins { .. }.build().disable::<TabNavigationPlugin>().disable::<CursorIconPlugin>()`.

- **Fonts:** the plugin embeds them. Load `theme::FONT` and
  `theme::FONT_DISPLAY` before the first screen, for example in a loading
  state, so that no frame shows without text.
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
use neon_ui::chart::{Axis, Format, NeonChart, Scale, Series, Side, Ticks};

let scores: Vec<DVec2> = (0..10).map(|i| DVec2::new(i as f64, 50.0 + 4.0 * i as f64)).collect();
let chart = NeonChart::new(Scale::linear(0.0, 9.0))
    .axis(
        Axis::right(Scale::linear(0.0, 100.0))
            .ticks(Ticks::Nice(3))
            .format(Format::percent())
            .color(theme::MINT),
    )
    .series(Series::line(scores.clone()).on(Side::Right).color(theme::MINT).width(1.5))
    .series(Series::points(scores).on(Side::Right).color(theme::MINT).width(7.0).emphasize_last(12.0));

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

## Fonts

Rajdhani is under the SIL Open Font License; see
[src/fonts/Rajdhani-OFL.txt](src/fonts/Rajdhani-OFL.txt).

[Bevy]: https://bevy.org
[nback]: https://github.com/manuelmauro/nback
