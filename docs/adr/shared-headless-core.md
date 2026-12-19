---
type: Architecture Decision Record
title: Kits share a headless core
description: 'Split the repository into a workspace: headless_ui holds all behaviour that does not depend on a look, and neon_ui and pastel_ui are looks drawn over it.'
tags: [architecture, workspace, theming]
generated:
  by: arkouda/0.8.0
  at: 2026-12-14T11:54:16Z
status: draft
lifecycle: proposed
deciders: [manuelmauro]
---

# Kits share a headless core

## Status

Proposed

## Context

neon_ui was one crate. Most of it never depended on the neon look: the
headless widgets (steppers, pagers, page swipes, carousels, dropdowns),
scrolling with drags, flings and the tap-to-activate rules, the overscroll
edge, fades, focus rings, the safe area, the responsive layout and the
mobile-first tokens. A few seams were tangled with it, though:

- The skin animation worked out each widget's interaction state (mouse
  hover, which finger or key pressed it, keyboard focus showing as hover,
  a control a scroll holds off keeping its enabled look) in the same system
  that eased the neon colours and glows.
- The text, icons and marks inside a widget were painted with the neon
  skin's colours by code that only needed "a text colour and a mark
  colour".
- Focus rings and the overscroll glow read `Palette::pointer` and
  `Palette::chrome` directly.
- A segmented choice kept which option was chosen on the styled
  `NeonChoice` itself, and the naming of controls for screen readers lived
  with the neon controls.

A second kit, pastel_ui (pastel paper, calligraphy, printed patterns), has
to behave exactly like neon_ui to the finger, the mouse, the keyboard and
the screen reader. Copying that behaviour would fork the most carefully
tested part of the code (the snapshot and motion traces of scrolls,
swipes, the carousel and dropdowns). bevy_feathers draws the same line:
behaviour in bevy_ui_widgets, look in the kit.

## Decision

The repository, renamed `ui_kits` from `neon_ui`, is a Cargo workspace of
three crates and a showcase:

- **headless_ui** holds everything that doesn't depend on a look: the
  headless widgets (now including `Choice`), `scroll`, `overscroll`,
  `anim`, `focus`, `safe_area`, `layout`, `a11y`, the `tokens` (spacing,
  touch targets, the type scale, `TextScale`) and `color` (WCAG contrast,
  compositing). It knows no palette, skin or face.
- **The look seam.** headless_ui works out a `VisualState` (idle, hovered,
  pressed, disabled) for every widget that has one, in
  `UiPhase::VisualStates` (see *Order the kits' systems by phases*). A
  kit's skin requires it and eases its own look towards the state's in
  `UiPhase::Looks`, writing a `ContentInk` that the shared
  `ContentPainter` paints text, `InkIcon`s and `InkMark`s with; whoever
  writes the ink paints the widget's content with it in the same system. What the core must draw (focus rings, the overscroll
  glow) it draws from resources (`FocusRing`, `OverscrollGlow`) each kit
  keeps in step with its palette.
- **neon_ui** and **pastel_ui** are looks over the core: palette and
  `Tint` roles, faces, skins and their animation, and controls that are
  scene components over the headless parts. They re-export the shared
  modules under the same paths (`neon_ui::scroll`, `pastel_ui::headless`),
  and add `HeadlessUiPlugin`, which sets up once however many kits add it.
- Both kits keep the same role names (chrome, pointer, forward) and the
  same control conventions (state on the headless part, patched:
  `Choice { selected: 1 }`, `Pager { pages: 4 }`), so a game thinks of
  them alike.
- The kits' tests run headless with only the kits' own Bevy features; the
  showcase, which needs rendering, is left out of the workspace's default
  members.
- The core stays in this repository, with both kits, while its interface
  still changes: one pull request changes the core and both kits, guarded
  by all of their tests. It moves to a repository of its own once that
  interface settles, a third kit or a game uses it directly, or it is
  published.

## Consequences

- One implementation of every gesture and state rule: a fix in the core
  fixes both kits, and the core's tests and neon_ui's snapshot and motion
  traces guard it. neon_ui's suite passes unchanged across the split.
- Games that depend on neon_ui by git revision build unchanged: Cargo
  finds the package by name in the workspace, and the moved modules are
  re-exported at their old paths. nback type-checks against it with no
  edits.
- One breaking change: a `NeonChoice`'s state moved to the headless
  `Choice`, so `NeonChoice { selected: 1 }` becomes `Choice { selected: 1 }`
  (two lines in nback, at its next bump).
- A new kit is a palette, faces, a `Look` and its easing, and the scene
  components: pastel_ui is about 3,400 lines with its tests, over a core
  of about 7,000 that it doesn't repeat.
- The seam is a component (`VisualState`), not a trait: kits stay free to
  ease whatever their looks are made of (neon's glows and stripes,
  pastel's patterns, lift and tilt) without generic skins. The cost is a
  little duplication in each kit's easing system.
- A game should add one kit's plugin group: both add Bevy's tab navigation
  and cursor icon plugins, which Bevy refuses twice.
- The repository is renamed `ui_kits`; GitHub redirects the old URL, so
  games' dependencies on `github.com/manuelmauro/neon_ui` keep resolving.
