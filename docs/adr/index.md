---
okf_version: "0.2"
---

# Architecture Decision Record

## Proposed

* [Hold back what others write, one record per holder](hold-back-what-others-write-one-record-per-holder.md) - A whole component the kit overrides on nodes a game writes too (the fade's Pickable, TabIndex and AutoDirectionalNavigation; a carousel's keys off pages without the focus; InteractionDisabled held on by scrolls, steppers, pagers, choices and dropdowns; the not-allowed cursor of a widget that looks disabled) is held back through crate::hold: others' writes are recorded and the latest put back. A component held at a value has one holder, named by its type; the keys any number, each with its own record; a marker held on any number, sharing one record on the node. The carousel takes a page off the keys by holding each node's TabIndex and AutoDirectionalNavigation off, never through a TabGroup, and the keys go with the focus.
* [Measure performance in three layers](measure-performance-in-three-layers.md) - Pin per-frame work with counts in the tests, time and weigh frames headless in a benches crate, and measure real rendering with a scripted showcase run; only the counts can fail a check.
* [Order the kits' systems by phases](order-the-kits-systems-by-phases.md) - One public UiPhase set enum in headless_ui, configured once, files every kit system into one phase of the frame, from reading input to the fades' final paint; the kits order phases, not pairs of systems.
* [Popups are roots under their owner](popups-are-roots-under-their-owner.md) - A popup layer stays a UI root of its own, tied to its owner by PopupOf, and what headless_ui applies to all under a node (a fade, a focus-within ring) follows PopupOf as it follows ChildOf.
* [Kits share a headless core](shared-headless-core.md) - Split the repository into a workspace: headless_ui holds all behaviour that does not depend on a look, and neon_ui and pastel_ui are looks drawn over it.

## Accepted

* [Mobile-first UI in real dp with responsive layout](mobile-first-dp-layout.md) - Author every size in density-independent pixels at UiScale 1, adapt layouts to window size classes, scale down only as a bounded fallback, and scale type with the OS text size.
