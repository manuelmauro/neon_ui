# pastel_ui

A mobile-first UI kit for [Bevy] 0.20 games in pastel paper: cream pages
and soft cards, washes of lavender, mint and rose printed with patterns,
calligraphy for titles and labels, and paper that lifts and tilts under the
finger.

It is [neon_ui](../neon_ui)'s sibling. Both are drawn over the same headless core,
[`headless_ui`](../headless_ui): the same steppers, pagers, carousels,
choices and dropdowns, the same scrolling, taps, focus and screen-reader
names, the same mobile-first tokens. Only the look differs.

## The design language

- **Paper, not light.** Where neon glows, pastel lifts: every skinned
  widget is a sheet with a soft plum shadow under it. Under the pointer it
  rises (its shadow falls further and softens) and turns a degree, like a
  card picked up; pressed, it settles almost flat; disabled, it lies flat.
- **Ink and wash.** Each role of the palette comes twice: a deep ink for
  lines and text (3:1 or better on every paper) and a soft wash to fill
  with. Text is plum ink, never grey on pastel.
- **Patterns as texture.** Fills may be printed with a pattern in a faint
  ink: dots under the pointer, candy stripes on the way forward, gingham
  on what is chosen, paper grain on the page. Patterns sit inside rounded
  corners and ease in and out with the look.
- **Calligraphy for voice, a sans for reading.** Titles in a flourished
  copperplate, labels and values in an upright handwriting script, and
  anything read quickly or small in a rounded sans. Ornaments (dividers,
  underlines, curls) are written with a broad-edged nib, so their strokes
  swell and thin as a pen's do.
- **Soft corners.** 14 dp on controls, 20 dp on cards, round ends on keys
  and chips.

## Modules

- `theme`: the `Palette` of roles and its `Tint`s, the `pastel` colours,
  the faces (`flourish`, `hand`, `text`, `caption`), `paper` and `card`,
  corner radii, and the shared tokens re-exported.
- `pattern`: `Pattern::{Dots, Gingham, Stripes, Grid, Waves, Rings,
  Sprinkles, Grain}`, drawn at start-up as seamless tiles (no image files)
  and tinted by any colour; `PatternFill` (a pattern, its ink and its
  scale); `patterned` and `pattern_layer` to print one on any node.
- `calligraphy`: the broad `Nib` and the `Swash`es it writes (`Divider`,
  `Underline`, `Curl`); `swash` lays one out.
- `skin`: `Skin`s of four `Look`s (fill, pattern, edge, text, mark,
  shadow, lift, tilt) and a corner radius; the kit's skins (`BUTTON`,
  `BUTTON_FORWARD`, `KEY`, `QUIET`, `CHIP_ON`, `CHIP_OFF`, `DISABLED`);
  `skinned` and `interactive`; `SkinEasing`.
- `controls`: `PastelButton`, `PastelTextButton`, `PastelCheckbox`,
  `PastelChoice`, `PastelStepper` and `PastelPager`.
- `containers`: `screen_root`, `heading` (handwriting over a brushed
  underline), `rule` (a calligraphic divider), `tape` (washi tape holding
  a card to the page) and `PastelModal`.
- `scroll`: `PastelScroll`; `headless`, `anim`, `focus`, `layout`,
  `overscroll` and `safe_area` are the shared ones.

## Use

```rust
use bevy::prelude::*;
use pastel_ui::{
    PastelUiPlugins,
    containers::{heading, rule, screen_root, tape},
    controls::{PastelChoice, PastelTextButton},
    headless::Choice,
    pattern::Pattern,
    skin,
    theme::{self, Tint},
};

app.add_plugins(PastelUiPlugins);

commands.spawn_scene(bsn! {
    @theme::paper()
    Children [
        @screen_root()
        Node { padding: UiRect::all(px(20)), row_gap: px(16) }
        Children [
            @theme::flourish("Tea Party", theme::FONT_3XL, Tint::CHROME)
            --
            @theme::card()
            Children [
                @tape(Tint::FORWARD_WASH, Pattern::Dots, Tint::FORWARD.with_alpha(0.35))
                --
                @heading("Your table", theme::FONT_2XL, Tint::POINTER_WASH)
                --
                @PastelChoice { @options: vec!["Tea".into(), "Coffee".into()] }
                Choice { selected: 0 }
                --
                @rule()
                --
                @PastelTextButton { @label: "Pour the tea", @skin: skin::BUTTON_FORWARD }
                on(|_: On<Activate>| info!("pour"))
            ]
        ]
    ]
});
```

A `screen_root` covers its parent, a `paper` covers the window, and a
`PastelModal`'s card stays inside the screen: none grows with its content.
Put content that may not fit in a `PastelScroll` with
`Node { flex_grow: 1., min_height: px(0) }`.

Controls follow neon_ui's conventions: they activate on a tap; buttons
trigger `Activate`; checkboxes are controlled (`ValueChange<bool>`, then
insert or remove `Checked`); a choice's, a stepper's and a pager's state is
on the headless part they come with, which you patch (`Choice { selected:
1 }`, `Stepper { value: 2, min: 1, max: 6 }`, `Pager { pages: 3 }`). Add
`InteractionDisabled` to turn a control off.

## Theming

Insert your own `Palette` before spawning; skins are made of roles, so
they follow it:

```rust
use pastel_ui::theme::{Palette, rgb};

app.insert_resource(Palette {
    chrome: rgb(70, 110, 160),       // a blue ink
    chrome_wash: rgb(214, 230, 248), // and its wash
    ..Palette::PASTEL
});
```

A game's own skins start from the kit's looks:

```rust
use pastel_ui::{pattern::{Pattern, PatternFill}, skin::{self, Look, Skin}, theme::Tint};

/// A sticker: a butter wash printed with sprinkles, tilting more.
const STICKER: Skin = Skin {
    hover: Look {
        fill: Tint::color(pastel_ui::theme::pastel::BUTTER),
        pattern: Some(PatternFill::new(Pattern::Sprinkles, Tint::FORWARD.with_alpha(0.3))),
        tilt: -3.0,
        ..skin::BUTTON.hover
    },
    ..skin::BUTTON
};
```

Fonts are the `Fonts` resource (`body`, `hand`, `flourish`), asset paths
that default to the faces the plugin embeds (`theme::FACES`). Load them
before the first screen.

## Accessibility

The palette's text meets 4.5:1 and its inks and frames 3:1 on every paper
and wash (a test holds it to that). Every control is at least 48 dp both
ways. Handwriting is kept at 18 sp and up (`theme::HAND_MIN`), and
copperplate for short titles only; anything read quickly or small is in
the sans. Type follows the player's `TextScale`.

## How patterns are drawn

Bevy's tiled images ignore rounded corners. A pattern is drawn instead as
one image stretched over its node, whose texture coordinates run past the
tile and wrap: the tile's sampler repeats, and the image's `rect` is kept
the size of the node (in tiles) as it is laid out. It draws in the normal
image pass, with the node's corners, and needs no shader or render
feature, so the kit still builds headless with only its own Bevy features.
A `UiMaterial` (as bevy_feathers' alpha pattern) would allow procedural
patterns at any scale, at the cost of a render dependency.

## Fonts

Nunito, Dancing Script and Great Vibes, under the SIL Open Font License;
see `src/fonts`.

## Look

`just screenshot pastel target/pastel.png`, from the repository's root,
builds the showcase for the web and captures it at 2× in headless Chrome
(needs `wasm-bindgen-cli` at the version in `Cargo.lock`, and
`chrome-headless-shell`: Playwright's, or one named by `CHROME`), with no
display or GPU. `just showcase pastel` opens it in a window.

## License

The code is available under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](../../LICENSE-APACHE))
- MIT license ([LICENSE-MIT](../../LICENSE-MIT))

at your option.

[Bevy]: https://bevy.org
