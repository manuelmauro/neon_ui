# headless_ui

Behaviour without a look, shared by the Bevy UI kits built on it
([`neon_ui`](../neon_ui), [`pastel_ui`](../pastel_ui)). It knows no
palette, skin or face; see `src/lib.rs` for the modules, and
[the ADR](../../docs/adr/shared-headless-core.md) for where the line runs.

A kit adds `HeadlessUiPlugin` (more than one kit may: it sets up once),
requires `VisualState` and `ContentInk` on its looked widgets, eases its
look towards the `VisualState` in `UiPhase::Looks` and paints
content through `ContentPainter` (whenever it writes a widget's
`ContentInk`, it paints that widget's content with it, in the same
system), and keeps `FocusRing` and
`OverscrollGlow` in its palette.
