---
type: Architecture Decision Record
title: Hold back what others write, one record per holder
description: 'Whatever a widget overrides on nodes it does not own (a fade, a carousel''s pages off the keys) it holds back through crate::hold: others'' writes are recorded and the latest put back, each holder keeping its own record; the carousel takes pages off the keys by holding each node''s TabIndex and AutoDirectionalNavigation off, never through a TabGroup.'
tags: [architecture, input, focus]
generated:
  by: arkouda/0.8.0
  at: 2026-12-18T17:36:38Z
status: draft
lifecycle: proposed
deciders: [manuelmauro]
---

# Hold back what others write, one record per holder

## Status

Proposed

## Context

Some widgets need a node they don't own to have a component their own
way for a while. A fade holds every node under it off the pointer, out
of the tab order, off the arrows and hidden from screen readers. A
carousel takes the pages it hasn't committed out of the tab order.

The carousel did it by saving the page's `TabGroup` and putting a modal
one in its place (`Parked(Option<TabGroup>)`), then restoring the saved
one on commit. That had two writers for one component. A game's own
`TabGroup`, put on a page that wasn't committed, replaced the modal one
and put the page back in the tab order. The restore on commit then threw
the game's group away. The lever was also wrong in itself. Bevy 0.20.1's
`TabNavigation::navigate_in_group` (bevy_input_focus, `tab_navigation.rs`)
gathers every `TabGroup` that isn't modal wherever it is, so a modal
group on the page can't take a group of the game's inside it out of the
order. `gather_focusable` leaves out only nodes whose `InheritedVisibility`
is false, nodes without a `TabIndex` or with a negative one, and what
lies under a modal group it doesn't start from. A carousel can't use the
first for a page that is sliding in, which shows. The last can't hold
against groups elsewhere. `AcquireFocus` focuses any node with a
`TabIndex`, even a negative one.

The fade had already solved the two-writer problem: while it holds a
component, others' writes are recorded and the latest is put back when
it lets go (`anim/held.rs`). But that code was tied to the fade's own
`Faded` component.

## Decision

- `crate::hold` holds the shared model. `Holder<T>` records what a node
  would have if it weren't held. `HeldAt` (held at a value, with writes
  known by change tick) and `HeldOff` (held off the node, with writes
  seen by an `Insert` observer) say how a component is held. `Holds<T>`
  is implemented by each holder's own per-node component (`Faded`,
  the carousel's `OffTheKeys`), and the systems `hold_back::<H, T>` and
  `hold_off::<H, T>` are generic over it.
- Each holder keeps its own record. Two holders of one component off one
  node compose without knowing of each other. What one puts back as it
  lets go is an insert that the other records and takes off again, so
  the node has the component back once neither holds it.
- A carousel takes a page it hasn't committed off the keys by holding
  `TabIndex` and `AutoDirectionalNavigation` off every node on it, the
  page included. That covers whatever comes there later, and a carousel
  on such a page. It never touches a `TabGroup`. A node is held exactly
  while it is on a page marked `Parked` (any ancestor, or itself). One
  function (`settle`) applies that rule to a subtree whenever a page is
  parked or committed, and whenever a node is moved onto or off a parked
  page.
- Pointer input is left to the carousel's own shields. They are entities
  the carousel spawns and owns, so there is no second writer.

## Consequences

- A game's tab groups on or in a page are its own: Tab passes an
  uncommitted page by whatever groups are there, and a committed page
  keeps the group the game gave it.
- A page sliding in or out is off the arrows too. Before, it was only
  out of Tab.
- A `TabIndex` or `AutoDirectionalNavigation` that a game writes on a
  held node is recorded and is the node's once it is let go. One that a
  game takes off a held node can't be seen, because the node has none,
  so the one from before comes back. This is the same limit `HeldOff`
  has under a fade.
- Holding at a value (`HeldAt`) has only one holder so far, the fade's
  `Pickable`. Two holders at a value would need more than this, because
  each would take the other's held value for a write.
- Every `ChildOf` insert runs one more observer. It walks the node's
  ancestors and queues work only under a parked page, as the fade's
  newcomer observer already does.
