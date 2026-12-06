# neon_ui

A UI kit for [Bevy] 0.20 games, extracted from nback: neon over deep space,
with square corners, hairline frames with a thick accent stripe, a
condensed face (Rajdhani) and glows instead of drop shadows.

- `theme`: palette, typography and spacing tokens; text, panels and
  dividers; `Skin`s, which ease widgets between their idle, hover and
  pressed looks; focus rings for keyboard navigation; a fix for quick taps
  that would otherwise leave buttons stuck pressed.
- `widgets`: `screen_root`, `modal`, `checkbox` and `back_on_escape`.
- `safe_area`: lays out `SafeAreaRoot`s inside the safe area on Android
  and iOS.
- UI scaling: `Val::Px` values are authored for a reference size and scaled
  uniformly to the window.

## Use

```rust
use bevy::prelude::*;
use neon_ui::{NeonUiPlugin, theme, widgets};

app.add_plugins(NeonUiPlugin {
    reference_size: Vec2::new(720.0, 1280.0),
});

commands.spawn_scene(bsn! {
    @widgets::screen_root()
    Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center }
    Children [
        @theme::panel()
        Children [
            @theme::display("PAUSED", theme::FONT_3XL, theme::VIOLET)
            --
            @theme::text_button("RESUME", theme::ROW_ACCENT, theme::FONT_MD)
            on(|_: On<Activate>| info!("resume"))
            Node { height: px(56) }
        ]
    ]
});
```

Buttons activate on press-down and trigger `Activate`. Checkboxes are
controlled: they trigger `ValueChange<bool>`, and your observer inserts or
removes `Checked`. A game's own skins are built from the public `Look`
fields and the palette, as nback does in `src/style.rs`.

- **Fonts:** the plugin embeds them. Load `theme::FONT` and
  `theme::FONT_DISPLAY` before the first screen, for example in a loading
  state, so that no frame shows without text.
- **Android:** the activity measures the insets and calls a native
  `setSafeArea(int, int, int, int)`. Export it from the game's crate, named
  after the activity's package and class:

  ```rust
  neon_ui::export_android_safe_area!(Java_com_example_game_MainActivity_setSafeArea);
  ```

## Bevy features

The kit enables only the Bevy features it uses (`just clippy-kit` checks
that it builds with them alone). Rendering (`bevy_ui_render`, a window
backend) is the game's choice.

## Fonts

Rajdhani is under the SIL Open Font License; see
[src/fonts/Rajdhani-OFL.txt](src/fonts/Rajdhani-OFL.txt).

[Bevy]: https://bevy.org
