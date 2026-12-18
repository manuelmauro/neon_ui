---
type: Architecture Decision Record
title: Popups are roots under their owner
description: A popup layer stays a UI root of its own, tied to its owner by PopupOf, and what the kit applies to all under a node (a fade) follows PopupOf as it follows ChildOf.
tags: [architecture, popups, fade]
generated:
  by: arkouda/0.8.0
  at: 2026-12-18T17:38:09Z
status: draft
lifecycle: proposed
deciders: [manuelmauro]
---

# Popups are roots under their owner

## Status

Proposed

## Context

An open dropdown draws its list on a layer over the whole window, so no
panel or scroll around the dropdown clips it, and it stacks above modals.
The layer was spawned as a UI root of its own, tied to the dropdown by
`PopupOf`, and nothing but the dropdown's own code knew of the tie. The
fade (`FadeOut`) covers what is under a node by `ChildOf`, so when the
screen holding an open dropdown faded out, the popup stayed at full
strength over it, took presses and keys, kept focus and was read out.

Three ways out were weighed:

1. **Make the popup a child of its dropdown**, escaping its layout, clip
   and transform with Bevy 0.20's `FixedNode` (and `OverrideClip`), and
   stacking it with `GlobalZIndex`, as the kits' modals and bevy_feathers'
   menus do. Everything that follows `ChildOf` would then follow the popup
   for free: the fade, visibility, the camera, despawning. But so would
   everything that goes up `ChildOf`: picking events bubble from the popup
   into the dropdown and the widgets around it, and Bevy's `Hovered` and the
   kit's touch hover count the dropdown hovered while a pointer is anywhere
   on the window-wide layer. Tried on this branch: a press on the popup's
   frame, between its options, reached the dropdown's `Button`, showed it
   pressed and activated it, closing the popup; drags in the list would
   reach the scrolls and pagers around the dropdown, keys the widgets
   around it, and the options would join the screen's tab order. Each needs
   the layer to stop that kind of event or state at itself: a list of
   special cases that grows with every event Bevy or the kit adds.
2. **Close the popup when a fade comes over its dropdown.** The popup
   would vanish at once while the screen around it fades, and a fade taken
   away would not bring it back: the fade would mean one thing for children
   and another for popups.
3. **Keep the popup a root, and have what the kit applies to all under a
   node follow `PopupOf` as it follows `ChildOf`.** The popup is out of its
   owner's tree for what should not reach the owner (layout, clip,
   stacking, input), and under it for what should (the fade and its
   inertness, despawning).

## Decision

Option 3. `PopupOf` and its target `Popups` are the kit's own relationship
(in `headless_ui::popup`), not the dropdown's: a popup is a UI root of its
own that lies under its owner, as if it were one of its children, for
everything the kit applies to what is under a node. That walk is
`UiTree`: up from a node goes to a popup's owner rather than its parent,
and down from one goes into its children and its popups. The fade uses it
to mark what it covers, to take in what comes under it (by a `ChildOf` or a
`PopupOf` put on), to multiply fades and put back what no fade covers, and
to let go of focus. Popups are despawned with their owner (`linked_spawn`).

A widget that draws over the window for a node (a menu, a tooltip) spawns
its layer as a root with `PopupOf`. One that is part of the page's own
content and should take the page's events, as a modal does, stays a child
(`FixedNode` where it must escape the layout). A part that is decoration
and takes no input, as an overscroll glow, is a child of what it decorates.

## Consequences

- An open dropdown fades with the screen it is on, and is inert with it
  from the first frame: off the pointer, out of the tab order, its focus
  let go, hidden from screen readers. A popup opened under a fade, or a
  dropdown moved under one, comes under it too, and a fade taken away
  puts the popup back.
- What the kit adds later that applies to all under a node must walk
  `UiTree`, not `ChildOf`, or popups escape it as the fade's popups did.
- Bevy's own subtree effects don't follow `PopupOf`: visibility, a
  hidden or `Display::None` ancestor, and the UI camera. The dropdown
  handles them itself, closing when hidden and following its camera.
- The fade walks one more relationship as it goes up from each faded
  node, a lookup per step.
