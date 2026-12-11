---
type: Architecture Decision Record
title: Mobile-first UI in real dp with responsive layout
description: Author every size in density-independent pixels at UiScale 1, adapt layouts to window size classes, scale down only as a bounded fallback, and scale type with the OS text size.
tags: [layout, mobile, accessibility]
generated:
  by: arkouda/0.8.0
  at: 2026-12-11T09:03:42Z
status: stable
lifecycle: accepted
deciders: [manuelmauro]
---

# Mobile-first UI in real dp with responsive layout

## Status

Accepted

## Context

neon_ui scales the whole UI with `ScaleToFitPlugin`. A game authors its
`Val::Px` values for a reference size (nback uses 720×1280), and the kit
sets `UiScale` to the largest factor at which that size fits the window.
On a desktop window this keeps the proportions of the design. On a phone
it makes every size depend on the device:

- A 412 dp wide phone draws the 720 px reference at ×0.57, a 360 dp one
  at ×0.5. A 56 px button becomes 32 dp or 28 dp, under Android's 48 dp
  and iOS's 44 pt minimum touch targets. 16 px captions become 8–9 sp,
  under the 11–12 sp minimum for legible text.
- Changing the reference size only moves the problem. Authored for a
  412 dp phone, the UI shrinks to ×0.87 on a 360 dp one. Authored for
  360 dp, it doubles on a tablet. A fixed size in the code never maps to a
  fixed physical size.
- On tablets, foldables and in landscape the UI is a magnified phone
  layout. Google Play requires games to use large screens properly
  (adaptive layout, no letterboxing) from August 2027. iPadOS 26 treats
  `UIRequiresFullScreen` as a compatibility mode.
- The OS text size (Android font scale, iOS Dynamic Type) can't be
  honoured. If the UI shrinks to fit, larger text is scaled back down.
  Apple's *Larger Text* accessibility label needs text up to 200%.

Bevy's logical pixels are already density-independent. winit reports the
platform's scale factor, so at `UiScale(1.0)` one `Val::Px` is one dp on
Android and one pt on iOS and the web. Native mobile toolkits (Compose,
SwiftUI, CSS) work this way. They lay out in dp or pt, absorb the
differences between screens with flexible layout, and switch arrangement
at window-size breakpoints.

## Decision

neon_ui is a mobile-first UI kit. Its sizes are real units and its
layouts respond to the window.

- **Real units.** Every `Val::Px` in the kit and in games built on it is a
  dp (Android) or pt (iOS, web). `UiScale` stays at 1.0 except for the
  fallback below. `ScaleToFitPlugin` and the `reference_size` of
  `NeonUiPlugins` are removed.
- **Platform minimums as tokens.** The kit defines `TARGET_MIN` (48), the
  smallest touch target, `TARGET_COMFORT` (56), for primary and edge
  actions, and `TARGET_GAP` (8), the space between adjacent targets. Its
  interactive controls default to at least `TARGET_MIN` in both
  directions. A test asserts every control's minimum size.
- **A type scale in sp.** The tokens start at 12 (captions) with body text
  at 16. No text token is under 12.
- **Text scale.** A `TextScale` resource, between 1.0 and 2.0, multiplies
  the type tokens. The game fills it from the OS setting (Android
  `Configuration.fontScale`, iOS `preferredContentSizeCategory`) or from
  its own setting. Only text grows: layouts wrap or stack instead of
  truncating.
- **Window size classes.** A `WindowClass` resource (`Compact` under
  600 dp wide, `Medium` up to 840 dp, `Expanded` from 840 dp, as in
  Material 3) is kept up to date with the window. Containers read it to
  cap content widths and switch from a column to side-by-side panes.
  Games read it for their own screens.
- **Bounded fallback scale.** Below `MIN_LAYOUT_WIDTH` (360 dp), a narrow
  phone or a split-screen sliver, `UiScale` scales down in proportion to
  the width, never below 0.85. Past that floor, content scrolls instead
  of shrinking. Nothing ever scales up.
- **Contrast is part of the palette.** Every text role of a palette meets
  4.5:1 against its backgrounds, and borders and states meet 3:1. A test
  asserts it for `Palette::NEON`.

## Consequences

- A size in the code is the size on the screen. Platform minimums can be
  checked by reading the code, and the kit's tests enforce them.
- This is a breaking change. Every game built on the kit converts its
  authored sizes once (nback: ×0.5 from its 720×1280 reference, then
  raises them to the minimums) and must lay out for widths from 320 dp
  to tablets. Screens that relied on a fixed canvas need flexible layout,
  scrolling or a size-class variant.
- Desktop windows look as they would on a large phone or tablet, not as
  a scaled copy of the phone design. A window under 360 dp wide scales
  down slightly. That is acceptable on desktop, where the kit is not
  primarily aimed.
- Tablets, foldables and landscape get layouts made for them, which is
  what Google Play's large-screen requirements and iPadOS windowing ask
  for.
- The OS text size and an in-app text size both work, at the cost of
  testing screens at 100%, 130% and 200% text.
- Screen readers, haptics and other platform integrations stay out of the
  kit. Games that integrate them can rely on sizes and layout matching
  the platform's conventions.
