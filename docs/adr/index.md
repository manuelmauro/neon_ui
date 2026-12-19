---
okf_version: "0.2"
---

# Architecture Decision Record

## Proposed

* [Follow one finger per drag area](follow-one-finger-per-drag-area.md) - A scroll, swipe or carousel follows one finger (a pointer's primary button; other buttons drag nothing and activate no control) at a time and hands its drag to a finger left on it as that one lifts or is cancelled; once an area has the gesture, every finger on it is part of it: the controls under them are held off, and areas inside it take none; ends are matched by finger, not by where picking sends them; and an area only claims the controls it holds off, which one sweep lets go once no area claims them.
* [Kits share a headless core](shared-headless-core.md) - Split the repository into a workspace: headless_ui holds all behaviour that does not depend on a look, and neon_ui and pastel_ui are looks drawn over it.

## Accepted

* [Mobile-first UI in real dp with responsive layout](mobile-first-dp-layout.md) - Author every size in density-independent pixels at UiScale 1, adapt layouts to window size classes, scale down only as a bounded fallback, and scale type with the OS text size.
