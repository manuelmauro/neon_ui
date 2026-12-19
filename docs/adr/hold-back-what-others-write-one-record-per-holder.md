---
type: Architecture Decision Record
title: Hold back what others write, one record per holder
description: 'A whole component a widget overrides on nodes it does not own (the fade''s Pickable, TabIndex and AutoDirectionalNavigation; a carousel''s keys off pages without the focus) is held back through crate::hold: others'' writes are recorded and the latest put back; a component held at a value has one holder, named by its type, and the keys any number, each with its own record. The carousel takes a page off the keys by holding each node''s TabIndex and AutoDirectionalNavigation off, never through a TabGroup, and the keys go with the focus.'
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

- `crate::hold` holds the shared model for a whole component held on a
  node another writes too. A holder is a per-node component
  (`Holding`), put on and taken off only by `hold` and `let_go`;
  `let_go` takes the holder off before putting back, so the holder's own
  observers can't take its put-back for a write.
- A component is held one of two ways, each with its own record:
  - **at a value** (`HeldAt`, record `At<T>`), with writes known by
    change tick. It has exactly one holder, named by the component's
    policy (`HeldAt::By`): two holders would each take the other's held
    value for a write, so a second is a compile error. `Pickable`, held
    by the fade, is the only one. Taking a node over moves the world's
    change tick on itself, so a write straight after isn't taken for the
    holder's.
  - **off the node** (`HeldOff`, record `Off<T>`), with writes seen by an
    `Insert` observer. These are the keys, `TabIndex` and
    `AutoDirectionalNavigation`, kept together as one record (`Keys`)
    and registered together for a holder (`keys_off::<H>`), so a holder
    can't hold one key and forget the other.
- Any number of holders hold the keys off one node, each keeping its own
  record, without knowing of each other. What one puts back as it lets
  go is an insert that the others record and take off again, so the node
  has its keys back once none holds them.
- Putting a tab of Bevy's `TabList` back on the keys marks the list's
  `SelectedTab` changed: Bevy 0.20.1's `update_tablist_derived_state`
  (bevy_ui_widgets, `tabs.rs`) works out a list's roving index and
  selection only from tabs with a `TabIndex`, and only when something it
  watches changes, which an index put back is not.
- What a holder holds a node for is its own, but what counts as under a
  node is the kit's `UiTree` (see `popups-are-roots-under-their-owner`):
  a node's popups are under it for the fade and the carousel alike.
- A carousel takes every page but the one with the focus off the keys
  by holding the keys off every node on it, the page included. That
  covers whatever comes there later, popups included, and a carousel on
  such a page. It never touches a `TabGroup`. The page with the keys is
  the committed page once the pan is half way to it, and until then the
  page it is leaving: the keys go with the focus, so the focused node is
  never off them. A node is held exactly while it, or anything it is
  under, is a page marked `Parked`. `hold_where_parked` applies that rule
  to a subtree whenever a page is parked or given the keys; whenever a
  node is spawned or moved onto or off a parked page, as a child or a
  popup (`Insert`/`Remove` of `ChildOf` and `PopupOf`); and a page moved
  into or out of a carousel is parked or let go of as it moves. Each of
  these is applied at the next command flush.
- Focus on a node off the keys is let go, in `PostUpdate` after the
  pages are placed and in `PreUpdate` before keys are sent, as the fade
  lets go of focus under it.
- Pointer input is left to the carousel's own shields, which follow the
  committed page at once. They are entities the carousel spawns and
  owns, so there is no second writer.

What this does not cover, each held by a rule of its own:

- **A field of a component.** The screen readers' hidden flag on an
  `AccessibilityNode` is held by the fade (`anim/held.rs`) and by
  `Decoration`, each by value, and each knows of the other by name. A
  third holder of that flag would have to be taught to both.
- **A marker held on.** `HeldByScroll` holds `InteractionDisabled` on a
  control while a scroll drags, by its own record.
- **Colours** the fade dims, multiplied through nested fades each frame
  (`ColourTracks`).

## Consequences

- A game's tab groups on or in a page are its own: Tab passes a page
  off the keys by whatever groups are there, and a page given the keys
  keeps the group the game gave it.
- A page sliding in or out is off the arrows too. Before, it was only
  out of Tab.
- During the first half of a slide, the page going away keeps the keys
  and the focus, and the page coming in, though it takes taps, is off
  the keys until the pan is half way to it.
- A key that a game writes on a held node is recorded and is the node's
  once it is let go. One that a game takes off a held node can't be
  seen, because the node has none, so the one from before comes back.
  The same goes for a key that comes with a component the game puts on
  a held node because that component requires it (Bevy's `Tab` requires
  `TabIndex(-1)`): it is recorded as the latest write, over one the game
  made before.
- Holding a component at a value with a second holder needs more than
  this model, and the types say so.
- Every `ChildOf` and `PopupOf` insert or removal runs one more
  observer. It walks the node's ancestors and queues work only under a
  parked page, or for a held node, as the fade's newcomer observers do.
