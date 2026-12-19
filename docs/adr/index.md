---
okf_version: "0.2"
---

# Architecture Decision Record

## Proposed

* [Hold back what others write](hold-back-what-others-write.md) - A whole component the kit overrides on nodes a game writes too (the fade's Pickable and keys; a carousel's keys off pages without the focus; InteractionDisabled held by scrolls, steppers, pagers, choices and dropdowns; the not-allowed cursor of a widget that looks disabled; a focus ring's Outline, at the value the FocusRing resource gives; the ActivateOnPress, held off, and TapToActivate, held on, of a control inside a scroll), and the screen readers' hidden flag of an AccessibilityNode (held by a fade, the HiddenFromScreenReaders mark and a carousel page off the keys), is held back through crate::hold: how a held node has a component (off, on, or at a value read from the world, which the owner of what it is read from moves held nodes to as that changes) is the component's own policy, every holder of it on a node shares one record there (what the node would have without them, and the set of holders), which lands with the first holder and counts the holders by their own hooks, so that it counts exactly the holders on the node wherever anyone's code runs, others' writes are recorded and the latest put back once the last holder lets go, the kit's own writes over a held value (another hold_back's, a fade's dimming, which holds the node back first) are marked as its own, and a holder lets go however it is taken off. The carousel takes a page off the keys by holding each node's TabIndex and AutoDirectionalNavigation off, never through a TabGroup, and hides it from screen readers by holding each node's hidden flag; the keys and the screen readers go with the focus.
* [Measure performance in three layers](measure-performance-in-three-layers.md) - Pin per-frame work with counts in the tests, time and weigh frames headless in a benches crate, and measure real rendering with a scripted showcase run; only the counts can fail a check.
* [Order the kits' systems by phases](order-the-kits-systems-by-phases.md) - One public UiPhase set enum in headless_ui, configured once, files every kit system into one phase of the frame, from reading input to the fades' final paint; the kits order phases, not pairs of systems.
* [Popups are roots under their owner](popups-are-roots-under-their-owner.md) - A popup layer stays a UI root of its own, tied to its owner by PopupOf, and what headless_ui applies to all under a node (a fade, a focus-within ring) follows PopupOf as it follows ChildOf. A root popup's UiTargetCamera is the kit's, kept to its owner's camera over any the game writes, as a child is drawn by its parent's.
* [Kits share a headless core](shared-headless-core.md) - Split the repository into a workspace: headless_ui holds all behaviour that does not depend on a look, and neon_ui and pastel_ui are looks drawn over it.

## Accepted

* [Mobile-first UI in real dp with responsive layout](mobile-first-dp-layout.md) - Author every size in density-independent pixels at UiScale 1, adapt layouts to window size classes, scale down only as a bounded fallback, and scale type with the OS text size.
