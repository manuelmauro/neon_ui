---
okf_version: "0.2"
---

# Architecture Decision Record

## Proposed

* [Measure performance in three layers](measure-performance-in-three-layers.md) - Pin per-frame work with counts in the tests, time and weigh frames headless in a benches crate, and measure real rendering with a scripted showcase run; only the counts can fail a check.
* [Kits share a headless core](shared-headless-core.md) - Split the repository into a workspace: headless_ui holds all behaviour that does not depend on a look, and neon_ui and pastel_ui are looks drawn over it.

## Accepted

* [Mobile-first UI in real dp with responsive layout](mobile-first-dp-layout.md) - Author every size in density-independent pixels at UiScale 1, adapt layouts to window size classes, scale down only as a bounded fallback, and scale type with the OS text size.
