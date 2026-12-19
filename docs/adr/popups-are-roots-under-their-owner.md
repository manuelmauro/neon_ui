---
type: Architecture Decision Record
title: Popups are roots under their owner
description: A popup layer stays a UI root of its own, tied to its owner by PopupOf, and what headless_ui applies to all under a node (a fade, a focus-within ring) follows PopupOf as it follows ChildOf. A root popup's UiTargetCamera is the kit's, kept to its owner's camera over any the game writes, as a child is drawn by its parent's.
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

What goes up `ChildOf` in Bevy 0.20.1 is what decides where a popup can
sit. Pointer events bubble to the parent until a root
(`PointerTraversal`, bevy_picking `events.rs:121`). `Hovered` counts a node
hovered while a pointer is on any of its descendants (`update_is_hovered`,
bevy_picking `hover.rs:444`), and so does the kit's touch hover. Keys and
focus requests bubble the same way (`WindowTraversal`, bevy_input_focus
`lib.rs:238`), and Tab looks for the nearest `TabGroup` among the focused
node's ancestors (bevy_input_focus `tab_navigation.rs:204`).

Four ways out were weighed:

1. **Make the popup a child of its dropdown**, escaping its layout, clip
   and transform with Bevy 0.20's `FixedNode` and `OverrideClip`, and
   stacking it with `GlobalZIndex`, as the kits' modals do (`FixedNode`).
   Everything that follows `ChildOf` would then follow the popup for free:
   the fade, visibility, the camera, despawning. But so would everything
   that goes up `ChildOf`. Tried on this branch: a press on the popup's
   frame, between its options, reached the dropdown's `Button`, showed it
   pressed and activated it, closing the popup; the dropdown counted as
   hovered while a pointer was anywhere on the window-wide layer. Drags in
   the list would reach the scrolls and pagers around the dropdown, keys
   the widgets around it, and the options would join the screen's
   `TabGroup`.
2. **Make the popup a sibling of the dropdown under a wrapper**, as
   bevy_feathers 0.20.1 builds its menus: the popup (`OverrideClip`,
   `GlobalZIndex(100)` and `Popover`, no `FixedNode`) is a child of a
   `FeathersMenu` container beside the menu button (bevy_feathers
   `controls/menu.rs`), not of the button. That spares the button the
   presses and the hover of option 1, but nothing around the wrapper:
   a press or a drag on the layer still bubbles through the wrapper into
   the scrolls, pagers and screen around it, `Hovered` still counts them
   hovered, and the options still join the screen's `TabGroup`. Upstream
   stops what bubbles with `propagate(false)` in each observer
   (bevy_ui_widgets `menu.rs:238`). Both options need the layer to stop
   each kind of event or state at itself: a list of special cases that
   grows with every event Bevy or the kit adds. A wrapper would also
   make every dropdown two entities, in every look and layout.
3. **Close the popup when a fade comes over its dropdown.** The popup
   would vanish at once while the screen around it fades, and a fade taken
   away would not bring it back: the fade would mean one thing for children
   and another for popups.
4. **Keep the popup a root, and have what headless_ui applies to all under
   a node follow `PopupOf` as it follows `ChildOf`.** The popup is out of
   its owner's tree for what should not reach the owner (layout, clip,
   stacking, input), and under it for what should (the fade and its
   inertness, a focus-within ring, despawning).

## Decision

Option 4. `PopupOf` and its target `Popups` are the kit's own relationship
(in `headless_ui::popup`), not the dropdown's: a popup is a UI root of its
own that lies under its owner, as if it were one of its children, for
everything headless_ui applies to what is under a node. That walk is
`UiTree` (`pub(crate)`): it is Bevy's hierarchy, but for a popup that is a
root, which lies under its owner. Up from a node goes to its parent, or a
root popup's owner; down from one goes into its children and its root
popups.

- **A popup given a parent is that parent's child**, for the kit as for
  Bevy, which lays it out, draws it and sends its input there; its owner
  only despawns it. So the walk never disagrees with what is drawn, and a
  removal only takes a node out from under its parent, never into a fade
  unseen. The one move that does, a popup losing its parent and so coming
  under its owner, the fade takes in as it happens.
- **A popup can't be under itself.** A `PopupOf` naming what is under the
  popup is taken off as it is put on, with a warning, as Bevy takes off a
  relationship naming the entity itself. A `ChildOf` that moves an owner
  under its own popup is the game's error, as a loop of `ChildOf` is in
  Bevy; the walk up ends on a loop (Brent's method, a comparison a step)
  and the walk down, which can only reach a loop from a node on it, ends
  back there.
- **What uses the walk.** The fade, to mark what it covers, to take in
  what comes under it (a `ChildOf` or a `PopupOf` put on, a popup's
  parent taken off), to multiply fades and put back what no fade covers,
  and to let go of focus. `FocusWithinIndicator`, to find the groups
  around the focused node, so a form keeps its ring while focus is in a
  dropdown's list. And the dropdown, to tell what is in its popup.
- **What stays on `ChildOf`**: input routing and hover, which must not
  reach the owner, and a widget's own parts (a ring's part, a look's
  painted parts, a dropdown's options), which a popup is not.
- **What every popup gets from the popup module**: a root popup is drawn
  by its owner's UI camera, followed as it changes, and despawned with its
  owner (`linked_spawn`).
- **A root popup's camera is the kit's.** `follow_owners_cameras` keeps a
  root popup's `UiTargetCamera` to the camera worked out for its owner
  (`ComputedUiTargetCamera`), and overwrites one the game puts on it; it
  is not held back as a game's write is under
  `hold-back-what-others-write`. A popup is drawn for its owner, as a
  child is for its parent: placed over the owner, on the owner's screen,
  so another camera would draw it where the owner isn't. Bevy 0.20.1
  itself reads `UiTargetCamera` only on a root
  (`propagate_ui_target_cameras`, bevy_ui `update.rs`: each root's
  `UiTargetCamera`, or the default UI camera, is propagated to all under
  it, and a node with a parent is never made a source), so a child's
  own camera is never its own either. A popup is a root only so that its
  owner's layout, clip, stacking and input don't reach it; its camera
  follows the owner as a child's would. A game that wants a layer drawn
  by another camera spawns a root of its own, not a popup, or draws the
  owner with that camera. A popup given a parent has its camera from
  that parent, and the kit leaves its `UiTargetCamera` alone, as Bevy
  ignores it. Bevy's visibility doesn't reach it from its
  owner: what spawns one closes or hides it while its owner is hidden, as
  a dropdown closes.
- **A widget's own popups are marked.** `Popups` lists every popup of a
  node, so a widget handles only those it marks as its own (a dropdown's
  `DropdownLayer`) and leaves a game's other popups alone.

A widget that draws over the window for a node (a menu, a tooltip) spawns
its layer as a root with `PopupOf`. One that is part of the page's own
content and should take the page's events, as a modal does, stays a child
(`FixedNode` where it must escape the layout). A part that is decoration
and takes no input, as an overscroll glow, is a child of what it decorates.

## Consequences

- An open dropdown fades with the screen it is on, and is inert with it
  from the first frame: off the pointer, out of the tab order, its focus
  let go, hidden from screen readers, and left alone by a game's Back
  (`OpenDropdowns`). A popup opened under a fade, or a dropdown moved
  under one, comes under it too, and a fade taken away puts the popup
  back.
- What headless_ui adds later that applies to all under a node must walk
  `UiTree`, not `ChildOf`, or popups escape it as the fade's popups did.
  `UiTree` is crate-private while only headless_ui needs it; a look that
  comes to need it makes it public then.
- Bevy's own subtree effects don't follow `PopupOf` to a root popup:
  visibility and a `Display::None` ancestor. The popup module follows the
  owner's camera; closing or hiding on a hidden owner is each widget's.
- A game's `UiTargetCamera` on a root popup is overwritten by the next
  `PostUpdate`; one on a popup with a parent is left, and ignored by
  Bevy, as on any child.
- The fade walks one more relationship as it goes up from each faded
  node: a lookup on each root it reaches.
