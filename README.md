# ui_kits

Mobile-first UI kits for [Bevy] 0.20 games, over one headless core, as a
Cargo workspace:

| Crate | What it is |
| --- | --- |
| [`headless_ui`](crates/headless_ui) | Behaviour without a look: steppers, pagers, page swipes, carousels, choices and dropdowns; scrolling with drags and flings; the overscroll edge; fades; focus rings; the safe area; responsive layout; the `VisualState` looks follow; naming controls to screen readers; the mobile-first tokens and WCAG contrast. |
| [`neon_ui`](crates/neon_ui) | Neon over deep space: square corners, hairline frames with a thick stripe, a condensed face, glows. |
| [`pastel_ui`](crates/pastel_ui) | Pastel paper: cream pages and soft cards, washes of lavender, mint and rose printed with patterns, calligraphy, paper that lifts and tilts under the finger. |
| [`benches`](crates/benches) | Development only: what the kits cost, in time (`just bench`) and memory (`just bench-memory`), with nothing drawn. |
| [`screens`](crates/screens) | Development only: whole screens in each kit, which the showcase shows, the tests pin and the benchmarks time. |
| [`ui_testkit`](crates/ui_testkit) | Development only: the windowless apps and the scripted finger the kits' tests and benchmarks share. |
| [`showcase`](crates/showcase) | Those screens, to look at: the same one in each kit (`just showcase pastel`, `just showcase neon`) and neon's gallery (`just showcase gallery`); `just screenshot neon out.png` to capture it in headless Chrome, or `just bench-render neon` to time it drawn for real. |

The two kits are looks over the same core, so they behave alike to the
finger, the mouse, the keyboard and the screen reader. One change to the
core and both kits lands in one pull request, with both kits' tests. See
[the ADR](docs/adr/shared-headless-core.md) for where the line between them
runs, and [the mobile-first ADR](docs/adr/mobile-first-dp-layout.md) for
the units and minimums both keep.

Games depend on a kit by git revision; Cargo finds it by name in the
workspace:

```toml
neon_ui = { git = "https://github.com/manuelmauro/ui_kits", rev = "..." }
pastel_ui = { git = "https://github.com/manuelmauro/ui_kits", rev = "..." }
```

`just ci` checks the format, lints the kits, their screens and the
benchmarks with only the kits' own Bevy features, then with the tests
(which turn on Bevy's `debug`, for component names) and the showcase (which
turns on all of them), and runs the tests, the benchmarks' and the
showcase's included. It times nothing: that is `just bench` and
`just bench-render`, by hand.

## License

The code is available under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. The fonts the kits embed are under the SIL Open Font
License; see each kit's `src/fonts`.

[Bevy]: https://bevy.org
