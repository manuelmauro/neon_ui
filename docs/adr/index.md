---
okf_version: "0.2"
---

# Architecture Decision Record

## Proposed

* [Hold back what others write](hold-back-what-others-write.md) - What the kit overrides on a node a game writes too is held back through crate::hold: each held thing has one record per node, which counts exactly the holders on the node wherever code runs; others' writes meanwhile are recorded, and the latest is put back once the last holder lets go.
* [Measure performance in three layers](measure-performance-in-three-layers.md) - Pin per-frame work with counts in the tests, time and weigh frames headless in a benches crate, and measure real rendering with a scripted showcase run; only the counts can fail a check.
* [Order the kits' systems by phases](order-the-kits-systems-by-phases.md) - One public UiPhase set enum in headless_ui, configured once, files every kit system into one phase of the frame, from reading input to the fades' final paint; the kits order phases, not pairs of systems.
* [Popups are roots under their owner](popups-are-roots-under-their-owner.md) - A popup layer stays a UI root of its own, tied to its owner by PopupOf, and what headless_ui applies to all under a node (a fade, a focus-within ring) follows PopupOf as it follows ChildOf. A root popup's UiTargetCamera is the kit's, kept to its owner's camera over any the game writes, as a child is drawn by its parent's.
* [Kits share a headless core](shared-headless-core.md) - Split the repository into a workspace: headless_ui holds all behaviour that does not depend on a look, and neon_ui and pastel_ui are looks drawn over it.

## Accepted

* [Mobile-first UI in real dp with responsive layout](mobile-first-dp-layout.md) - Author every size in density-independent pixels at UiScale 1, adapt layouts to window size classes, scale down only as a bounded fallback, and scale type with the OS text size.
