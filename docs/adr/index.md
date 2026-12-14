---
okf_version: "0.2"
---

# Architecture Decision Record

## Proposed

* [Kits share a headless core](shared-headless-core.md) - Split the repository into a workspace: headless_ui holds all behaviour that does not depend on a look, and neon_ui and pastel_ui are looks drawn over it.

## Accepted

* [Mobile-first UI in real dp with responsive layout](mobile-first-dp-layout.md) - Author every size in density-independent pixels at UiScale 1, adapt layouts to window size classes, scale down only as a bounded fallback, and scale type with the OS text size.
