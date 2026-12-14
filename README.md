# neon_ui and headless_ui

A mobile-first UI kit for [Bevy] 0.20 games, and the headless core it
shares with other kits, as a Cargo workspace:

| Crate | What it is |
| --- | --- |
| [`headless_ui`](crates/headless_ui) | Behaviour without a look: steppers, pagers, page swipes, carousels, choices and dropdowns; scrolling with drags and flings; the overscroll edge; fades; focus rings; the safe area; responsive layout; the `VisualState` looks follow; naming controls to screen readers; the mobile-first tokens and WCAG contrast. |
| [`neon_ui`](crates/neon_ui) | Neon over deep space: square corners, hairline frames with a thick stripe, a condensed face, glows. |

[pastel_ui](https://github.com/manuelmauro/pastel_ui) (pastel paper,
calligraphy, printed patterns) is a second kit over the same core, in its
own repository, so the two behave alike to the finger, the mouse, the
keyboard and the screen reader. See
[the ADR](docs/adr/shared-headless-core.md) for where the line between them
runs, and [the mobile-first ADR](docs/adr/mobile-first-dp-layout.md) for
the units and minimums both keep.

Games and kits depend on these crates by git revision; Cargo finds each by
name in the workspace:

```toml
neon_ui = { git = "https://github.com/manuelmauro/neon_ui", rev = "..." }
headless_ui = { git = "https://github.com/manuelmauro/neon_ui", rev = "..." }
```

`just ci` checks the format, lints the crates with only their own Bevy
features and runs the tests.

## License

The code is available under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. The fonts neon_ui embeds are under the SIL Open Font
License; see `crates/neon_ui/src/fonts`.

[Bevy]: https://bevy.org
