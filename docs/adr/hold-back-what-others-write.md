---
type: Architecture Decision Record
title: Hold back what others write
description: 'What the kit overrides on a node a game writes too is held back through crate::hold: each held thing has one record per node, which counts exactly the holders on the node wherever code runs; others'' writes meanwhile are recorded, and the latest is put back once the last holder lets go.'
tags: [architecture, input, focus]
generated:
  by: arkouda/0.8.0
  at: 2026-12-19T00:00:00Z
status: draft
lifecycle: proposed
deciders: [manuelmauro]
---

# Hold back what others write

## Status

Proposed

## Context

Some widgets need a node they don't own to have a component their own
way for a while. The game writes that component too, and so do other
parts of the kit. Each writer used to override the others:

| Writer | What it wrote | What was lost |
|---|---|---|
| A fade | `Pickable`, the keys (`TabIndex`, `AutoDirectionalNavigation`) and the hidden flag of every node under it | Code of its own (`anim/held.rs`), tied to `Faded` |
| A carousel | A modal `TabGroup` on each page it hadn't committed, saved and restored (`Parked(Option<TabGroup>)`) | A game's own `TabGroup` on such a page put the page back in the order, and the restore threw it away |
| A stepper, a pager, a choice | `InteractionDisabled` taken off a key, a step or an option as it stopped being at its end, out of turns or locked | A game's own lock on the part |
| A neon dropdown | `InteractionDisabled`, with a flag of whether the lock was its own | A lock the game put on while its own was there |
| A scroll | `InteractionDisabled` on the control it took a drag from, in a record of its own (`HeldByScroll { locked }`, a public field a game could write), which the dropdown had to know by name | |
| `interactive()` | The "not allowed" `EntityCursor` as `InteractionDisabled` came, and the pointer as it went | A game's own cursor; a control a scroll held showed "not allowed" while it looked enabled |
| The focus rings | The ring's `Outline` on each lit indicator, and none on every other | A game's own outline, as soon as focus moved |
| `tap_inside_scrolls` | `ActivateOnPress` off and `TapToActivate` on, once, as a control was given one inside a scroll | A control moved out tapped for good; one moved in kept activating on press |
| `Decoration` | The hidden flag, by a rule of its own that knew of the fade's by name | |

The Bevy 0.20.1 facts the design relies on:

- **Keys.** `TabNavigation::navigate_in_group` (bevy_input_focus,
  `tab_navigation.rs`) gathers every `TabGroup` that isn't modal,
  wherever it is, so a modal group on a page can't take a group inside
  it out of the order. `gather_focusable` leaves out only nodes whose
  `InheritedVisibility` is false, nodes without a `TabIndex` or with a
  negative one, and what lies under a modal group it doesn't start
  from. `AcquireFocus` focuses any node with a `TabIndex`, even a
  negative one.
- **Screen readers.** `update_accessibility_nodes` (bevy_winit,
  `accessibility.rs`) builds the tree from every entity with an
  `AccessibilityNode`, whatever its `Visibility`, each under its parent
  when that has one. AccessKit (accesskit_consumer, `filters.rs`) leaves
  out a node marked hidden with all under it. The hidden flag is a field
  of `AccessibilityNode`, so a write to it can't be told from a write to
  the label by change tick.
- **Cursor.** Picking (`bevy_picking`, `cursor.rs`, `update_cursor`, in
  `PreUpdate` at `PickingSystems::Last`) copies the hovered entity's
  `EntityCursor`, or its nearest ancestor's, to the window.
- **Outline.** The UI extraction redraws a node only for a change
  (`extract_uinode_changes`, bevy_ui_render), so a fade's dimming of a
  ring marks the `Outline` changed. Layout reads the outline too
  (`ui_layout_system`, the `ComputedNode`'s outline width and offset).
- **Hooks and observers.** An insert runs the added components'
  `on_add` hooks, then `Add` observers, then `on_insert` hooks, then
  `Insert` observers (`bundle/insert.rs`, `after_insert`). A removal
  runs `Discard` observers and `on_discard` hooks, then `Remove`
  observers, then `on_remove` hooks, before storage is touched
  (`bundle/remove.rs`); a despawn does the same for every component
  (`world_mut.rs`, `despawn`). Each world change then flushes the
  commands queued since it started, in order.
- **Required components.** A component's requirements land in the same
  insert as it (`register_required_components`), and
  `EntityWorldMut::remove_with_requires` takes them off with it
  unconditionally, whatever else requires them (`world_mut.rs`,
  `register_contributed_bundle_info`).
- **Ticks.** An observer runs at the tick the world is at, which the
  change that ran it was made at, and moves the world's tick on as it
  starts (`increment_change_tick`, as every system does); a hook is no
  system at all. So a write in place either makes lands at the tick of
  the change that set it off, and a hook that runs after an observer of
  the same change finds the world at a later tick.
- **Entity cloning.** `EntityCloner` (`clone_entities.rs`), and every
  call built on it (`clone_and_spawn`, `clone_with_opt_out`,
  `clone_components`, `move_components`, their commands), picks how to
  copy each component of the source: the cloner's own override, else
  the component's `clone_behavior` (`Ignore`, or a `Custom` function
  given the source's value), else its default, which is `Clone` for a
  component that derives both, and otherwise reflection, which skips a
  type the app doesn't register. A component that implements
  `Component` by hand gets the default only. A `Custom` function is
  given the source's component alone, not the rest of the source, nor
  what the clone was told to leave out: `ComponentCloneCtx` has neither
  the filter nor the insert mode, which the cloner keeps apart from it,
  and no hook or observer of the insert is told the mode either. It can
  queue a step of its own (`ComponentCloneCtx::queue_deferred`), which
  Bevy runs with the whole world once every component is read, in the
  order they were read, and before the copy is written or, in a move,
  anything is taken off the source. A command that step queues runs at
  the flush that ends the write; in a move, at the flush of the removal
  from the source, before the write. The filter is asked of each
  component the source has, and of nothing else: a component the source
  lacks is never offered, whatever the clone was told, and an opt-in
  clone that allows one leaves the same as one that doesn't. The order
  it asks in is no promise: an opt-out clone goes by the source's
  components (table ones, then sparse), an opt-in one by what it allows,
  then what that requires, in a hash map's order; and an opt-in clone
  copies what a component it allows requires only onto a target that
  lacks it. What it copies is
  written in one insert on the target, at the world's change tick, with
  the requirements of what it copies (`insert_by_ids`), running hooks
  and observers as any insert does. What the clone leaves out is left
  out of that insert: a component denied (`deny`, which denies what
  requires it too), one an opt-in clone doesn't allow, and, with
  `InsertMode::Keep`, one the target has already. On an entity that has
  a component already, the copy replaces it: its `on_discard` hook runs
  on the old value, then its `on_insert` on the new, and neither
  `on_add` nor `on_remove`. A move (`move_components`) takes off the
  source, after, as one removal, what it copies and every component with
  a `Custom` behaviour, written or not; one that is `Ignore`d stays.

## Decision

### The model

`crate::hold` holds the one model for what the kit holds on a node that
another writes too, and every writer above goes through it.

**The invariant: a node's record of a thing held counts exactly the
holders of it on the node, wherever an observer or a command of a
game's or the kit's runs, and is on the node while any of them is.**
One exception: the `Remove` observers of a removal that takes the
record off itself see it aside, empty, as it settles (below); none of
the kit's reads a record there. Code that follows what is held (the cursor follows the lock, a scroll's
taps follow the press, a carousel's keys follow the pages, a dropdown's
lock follows the dropdown) can go by the holder on the node or by the
record: they agree.

It holds by construction:

- **A thing held** is a whole component (`Holdable`), or one field, the
  hidden flag (`a11y::HiddenFlag`). How a held node has a component is
  the component's own policy (`Holdable::HELD`, a `HeldAs`), not the
  holder's: **off** the node (the keys), **on** it, a marker
  (`InteractionDisabled`, `TapToActivate`), or **at a value** read from
  the world as the node is held (`HeldAs::at(fn(&World) -> T)`:
  `Pickable` at `IGNORE`, `EntityCursor` at "not allowed", a ring's
  `Outline` at what `FocusRing` says). The owner of what a value is read
  from moves every node held to it as that changes (`Held::hold_at`,
  which `focus::hold_rings_back` calls).
- **A record** (`hold::Record<K>`) is one per node per thing held,
  shared by every holder of it there. It keeps the holders, by
  component id, and how far it has come (`Stage`: landed, a copy
  landing or landed, or holding the node): the count's own, which no
  kind can reach. What it keeps of the node is its kind's (`hold::Kind`):
  `Whole<T>` for a component (what the node would have without any
  holder, the value held at, the tick of the kit's last write),
  `HiddenFlag` for the flag (whether the node would be hidden without
  any), and a fade's `ColourTracks` for the colours (each as it would
  be without the fade). `Held<T>` is a component's record, and can say whether the node
  would have it without one named holder (`Held::has_without`).
- **A holder** is a component on each node it holds, declared by
  `hold::holder!`, the one way to make one. The macro writes the
  holder's `Component`: the records of what it holds required, from its
  `Holds`, its two hooks, and its clone behaviour, by who puts it on
  (below). It is put on by `hold`, taken off by
  `let_go`, or by anyone, any way: by the game, in a bundle, with the
  node.
- **Its hooks count it.** `on_add` (`hold::seized`) counts it in, and
  `on_remove` (`hold::released`) counts it out. Bevy runs them before
  any observer of the insert, or any command, and after every observer
  of the removal. Only other components' hooks in the same insert or
  removal run between the change and the count, and none of the kit's
  reads a record.
- **What a hook can't do, it queues,** in order, at the command flush
  the change makes. The first holder has the node recorded and held
  (`hold_now`): the one point a node is recorded at, for every kind, so
  that whatever a game's observer of the holder landing wrote is the
  node's own. Until then the record holds nothing, and lends nothing to
  the observers that see writes (`Record::held`). The last holder to go
  has the record taken off (`let_go_now`), unless a holder has come
  again by then, which finds the node still held. Every change of
  holders is told of (`Kind::holders_changed`, `Holdable::holders_changed`).
- **A record settles its own removal,** by its `on_discard` hook,
  however it is taken off: by its let go, with the node, or by a game,
  under holders it leaves (`remove_with_requires` on one of them). Bevy
  runs it before the `on_remove` hook of any holder taken off with it.
  It is kept aside (`Orphans<K>`) until
  the command flush after, still counting its holders: one that lands
  meanwhile takes it back. Until then the node has an empty record,
  which holds nothing. Then (`settle`) it is put back on under the
  holders still on the node, which hold the node again, seeing what the
  game wrote meanwhile as a write while held (`Kind::hold_again`); with
  none, what it says is put back. The record is off the node before
  anything is put back, so a put back isn't seen as a write.
- **A copy is the node as the game set it.** A node copied by Bevy's
  entity cloning keeps the invariant on the copy by one rule, which the
  record and `hold::holder!` give every kind and every holder: **a copy
  is the copied node as the game set it, cloned with the clone's own
  options, then held by the holders that land with it.** Part by part,
  what the clone copied is the copied node's, and what it didn't, the
  node's own from before (`Kind::copied`). The rule is kept in three
  parts: what the clone tells the kit, the stand-ins, and the copy's
  landing.

  **What the clone tells the kit.** Each of the kit's components a
  clone copies says so, in the step its clone behaviour queues, in any
  order (`hold::report`): a record (`copy_record`), a stand-in, and a
  holder the game puts on (`copy_holder`). Whichever is first reads the
  copied node and the node it lands on as the game set them, where it
  is exact (`Copied`): a node held is looked at first, as the kit's next
  look would (`Kind::look`), so that a write it hadn't seen there is
  seen by its change tick, which the copy doesn't have; a copy not yet
  holding keeps what it will; and the node it lands on is read before
  the clone writes it (`Copied::before`). A look writes only the record:
  the stand-ins it may change are put right at the command flush after,
  since a move takes off the source only what the clone read. A record
  that holds the node, or a copy not yet holding, is copied, with no
  holders; one that doesn't hold it yet isn't, so a holder copied with
  it brings a new one, which records the copy as it is.

  **The stand-ins.** Where the hold leaves a part on the node as the
  game has it (a component held on or at a value, an accessibility node,
  a colour), the clone's filter decides on it as it would on the node as
  the game set it, and what the clone wrote, at the tick the record was
  written at, tells what it copied. Where the hold doesn't, or where the
  clone writes no record, a stand-in does: a component the filter and
  the insert mode decide on in the part's place (`hold::Stand<K, P>`, one
  type for every kind and part). It requires its part, so a deny of the
  part, which denies what requires it, denies it; it is sparse,
  immutable and of no data; and its clone behaviour writes nothing and
  tells the kit it was copied (`Copied::offered`). Each kind puts its
  own on and off (`Kind::stand`), and an observer of each part's
  `Add` and `Remove` puts them right at the command flush after:
  - `Own<T>`, for a whole component, on every node that, as the game set
    it, has `T`: on a held node while the record says it would have `T`
    without its holders, whether the hold takes `T` off or leaves it on;
    on any other, while it has `T`. So `InsertMode::Keep` skips it where
    it would skip the game's `T`, held off or not, and copies it where
    the game's is missing. A held node that holds `T` off, given the
    game's `T` where it had none, has it put on beside its stand-in, as
    a write while held, and taken off again: a stand-in goes on only
    beside what it stands for.
  - For the hidden flag, one beside a held node's accessibility node;
    for the colours, one beside each colour component of a faded node.
    These are needed only where the clone writes no record: under
    `InsertMode::Keep` over a held node, which keeps that node's record.

  A held node has its stand-ins from the first command flush after it
  lands, at which it is held (`hold_now`, `copy_now`): a node cloned
  before then holds nothing yet, and is copied as the game's.

  **The landing.** What is to be done to the copy as it lands is done in
  the record's `on_insert` hook (`Kind::landing`), after the `Add`
  observers of the write and before its `Insert` ones: on a faded node,
  the colours the clone wrote as the copied node's fade left them are
  dimmed as far as the node's own fade has them, so that the node's fade
  goes on from there for all its colours, the ones the clone left out
  its own. A value written in place on the copy as it lands, by a game's
  observer of the clone, is the copy's own, told by its value.
  - The copy lends nothing until the command flush the clone makes, so
    no observer of the clone takes what it wrote for a write while held.
    Then (`copy_now`, queued once, by the record's `on_add` hook on a
    node with none, by the settle of the record it is written over, and
    otherwise by its `on_insert` hook) it is held, or let go of.
  - A copy whose record never landed, though a stand-in or a game's
    holder of the copied node came, landed on a node with a record the
    clone kept: under `InsertMode::Keep`, or by an opt-in clone that
    brings what a holder requires only where it is missing. It lands
    over that record at the clone's flush, by the same `Kind::landing`
    and `Kind::copied` (`hold::land_over`): what the clone wrote, at its
    tick, is the copied node's, and what it didn't, the node's own.
  - The copy is held by the holders that came with it, and by the
    node's own. With none it is never held: what it keeps is put back
    there and then, and no holder is told of, since none came or went.
  - A holder is declared by who puts it on, which is how a copy has it.
    One the kit puts on by a rule of its own (declared `kit`) is the
    rule's, and not copied (`ComponentCloneBehavior::Ignore`): to the
    kit's rules a copy is a node spawned as the game set it, and each
    holds it where it finds it so, as it would a node spawned there, at
    its next run: at the clone's flush for the rules observers run (a
    `ChildOf` or `PopupOf` inserted, a lock, a fade, a drag area's taps, a
    page parked), at the next `UiPhase::Parts` for a part's lock, at the
    next `VisualStates` for a dropdown's. A copied holder would hold the
    copy where no rule gave it; most rules let go of such a stray at
    their next run, but not all: no rule would let go of a copy of a
    page off the keys put nowhere. One the game puts on (the mark,
    declared `game`) is the game's, copied as it is, whatever the app
    registers, and holds the copy as it holds the node.
  - A copy over a node that has a record of the same thing replaces it:
    the old one is kept aside by its `on_discard` hook, and the copy takes
    back its holders, which are still on the node, as it lands. What the
    clone copied is a write to that node while held, the latest; what it
    didn't, the node keeps.
  - A move (`move_components`) is a copy, and takes off the node what it
    took: its record, if it took it, and what the record kept of what
    the move took is the copy's alone, so the node has none of it back
    once let go of (`Kind::moved`). Its holders the kit put on stay, and
    hold the node still. A move under `InsertMode::Keep` onto a held
    node leaves the node its record: that record forgets what the
    stand-ins the move took stand for. What the hold took off and the
    move left, by a deny or an opt-in clone, is the node's still.
- **Watching** what sees others' writes is added by `hold::watch::<H>`
  from each plugin that puts `H` on, once per thing however many
  holders and plugins watch it, in any order. Nothing has to be
  registered before a holder is first spawned. A holder that lands in
  an app that doesn't watch what it holds panics in every build, naming
  `HeadlessUiPlugin`.

### Others' writes

While a node is held, a write by anyone else is recorded and held back,
and the latest is the node's once the last holder lets go:

| What is held | A write is | Seen by | Held back |
|---|---|---|---|
| Off | an insert | an `Insert` observer | taken off again at once |
| On | an insert, or a removal | an `Insert`, or a `Remove`, observer | a removal put back at the next command flush |
| At a value | a change, or a removal | the change tick, when next held back (`hold_back::<T>`, before each reader reads it), or a `Remove` observer | written over; a removal put back at the next command flush |
| The hidden flag | a new `AccessibilityNode`, or the node shown in place | an `Insert` observer, or its value, before Bevy builds the tree (`hide_again`, in `UiPhase::AfterLayout`, over the nodes whose accessibility node changed) | hidden again |

Each reader of a value held schedules its `hold_back` before it reads
it: the fade's in `Last` before it dims, the cursor's in `PreUpdate`
before picking, the ring's in `UiPhase::BeforeLayout` (inside Bevy's
`UiSystems::Layout`, just before `ui_layout_system`) and again before
`UiPhase::FinalPaint`, and the fade's of each ring it dims. A value held
that lets go puts back what was recorded only if the component is still
as the kit last wrote it: one changed since is a write `hold_back`
hasn't seen yet, and stays.

### The kit's own writes

Every write of the kit's to a held node is marked as its own in the
record, by its tick, so that no reader takes it for another's: those
made from a command (holding a node, holding it anew after a removal),
those `hold_back` makes (so that it can run before each of several
readers), and those of a kit system that writes over the held value as
it reads it (`Held::write_over`: the fade dims a held ring's colour,
holding the node back first, so a game's write made since is recorded,
not dimmed). A write from a command moves the world's change tick on,
so that a write straight after isn't taken for the kit's. A value the
kit puts on a node that had none is the one write a tick can't tell:
an observer's or a hook's write in place lands at the kit's own tick,
so it is told by its value (`HeldAs::At`'s `same`, for which a value
held is `PartialEq`), recorded and held back at once.

### A node despawned

Any change the kit makes to a node can run others' code (observers of
it, observers of any change, and the commands they queue), and any of
it may despawn the node. Each step that changes the node says whether
it is still there (`hold::Gone`, passed on with `?`), and the kit then
stops and leaves it alone: its records go with it, nothing is put back,
and no holder is told of. `hold_with` leaves a node already gone alone.

### The holders

Each is held while its rule finds the node so, from the rule's next run
after the node comes so (below):

| Holder | Holds | Held while |
|---|---|---|
| `grip::HeldByDragArea` (public to read, no state, made only by the kit) | `InteractionDisabled` | a drag area (a scroll or swipe) on the control's path claims it: a finger on the control is part of a gesture the area took (see `follow-one-finger-per-drag-area`); one no area claims any more (every such finger lifted, or lost, or the control moved out mid-drag) is let go of by the sweep in `PreUpdate`, after the lost touches are forgotten (`Ready`) and after the drags end (`Input`) |
| `grip::UnderAnotherButton` (public to read, no state, made only by the kit) | `InteractionDisabled` | another button than a pointer's primary is about to press or lift on the control, this frame: put on in `UiPhase::Hovered`, before picking sends the frame's pointer events, and let go in `Input`, after (see `follow-one-finger-per-drag-area`) |
| `stepper::AtItsEnd` | `InteractionDisabled` | the key's stepper (the nearest around it) is at the key's end |
| `pager::NowhereToTurn` | `InteractionDisabled` | the step's pager (the nearest around it) has nowhere to turn it |
| `choice::OfALockedChoice` | `InteractionDisabled` | the option is a child of a `disabled` `Choice` |
| `dropdown::LockedDropdown` | `InteractionDisabled` | the `Dropdown`'s `disabled` is set; a neon dropdown keeps its own in step both ways |
| `interaction::LooksDisabled` | `EntityCursor`, at "not allowed" | the widget is interactive and looks disabled: locked, unless only the kit's refusals lock it (a drag area's hold, another button's), and then only while it would be locked without them (`looks_disabled`, which the look uses too) |
| `focus::Ringed` | `Outline`, at the ring | the indicator's ring shows |
| `grip::TapsInDragArea` | `ActivateOnPress`, off; `TapToActivate`, on | the control is inside a drag area, a `Scroll` or a `PageSwipe` (under one by `ChildOf`), and has `ActivateOnPress`, or would without the hold |
| `anim::Faded` | `Pickable`, at `IGNORE`; the keys; the hidden flag; the colours, dimmed | the node is under a fade |
| `carousel::OnParkedPage` | the keys; the hidden flag | the node, or anything it is under, is a page off the keys (`Parked`) |
| `a11y::HiddenFromScreenReaders` (public) | the hidden flag | it is on the node |

How each is kept to its rule:

- **The parts' locks** are worked out from the part up in each frame
  something they go by may have changed: an owner (by its change tick),
  or a part, an owner or any node's parent put on or taken off since
  the check last ran (`Insert` and `Remove` observers mark one resource
  changed, `PartsMoved`, which the checks read by its tick). A key's and
  a step's way are immutable components, so they are given anew only by
  an insert, which is seen. A holder left on what is no longer a part is
  let go of by the same check, and a dropdown's as `Dropdown` is taken
  off.
- **The cursor** is held and let go of at the command flush after
  anything it goes by changes: the lock or `Interactive` put on or taken
  off (`Insert` and `Remove` observers), or a holder of the lock joining
  or leaving (`holders_changed`, since nothing else marks that). So it
  follows a lock before picking next copies the cursor to the window.
  The pointer `interactive()` gives is only the one it starts with.
- **A ring** is held by `update_focus_rings`, which puts `Ringed` on
  where a ring comes and takes it off where one goes, only as the focus,
  its visibility or the indicators change. A ring restyled is followed
  by its hold.
- **A drag area's hold** has several claimants on one node: the scrolls
  and swipes on its path, each claiming the control under each of its
  fingers in its `Grip`. The claims live in the claimants, not in the
  holder, which has no state: an area puts the hold on as it claims a
  control, never lets go itself, and one sweep (`let_go_of_strays`, run
  after the areas drop the lost touches' claims and again after every
  area has taken and dropped its claims for the frame) lets go of each
  control no area on its path claims. A holder kind with
  several claimants per node is kept this way, by a sweep over the
  claimants, not by any one of them.
- **A drag area's taps** follow `tap_in_drag_areas`, which applies the
  rule to a subtree whenever a control is given `ActivateOnPress`, a
  node is given a parent or made a root, or a `Scroll` or a `PageSwipe`
  is put on or taken off, at the next command flush, and walks only while some
  control would activate on press. These are observers, not systems.
- **A carousel** holds the keys off every node on every page but the one
  with the keys, the page included, which covers whatever comes there
  later, popups and carousels included; it never touches a `TabGroup`.
  The page with the keys is the committed page once the pan is half way
  to it, and until then the page nearest the pan on the way there, never
  a page gone off the carousel while one on the way shows. The keys go
  with the focus: the focus is let go as its page hands them on, and
  only the committed page's `CarouselFocus` takes it. `hold_where_parked`
  applies the rule to a subtree whenever a page is parked or given the
  keys, whenever a node is spawned or moved onto or off a parked page
  (`Insert`/`Remove` of `ChildOf` and `PopupOf`), and as a page moves
  into or out of a carousel, at the next command flush. The same holder
  holds the hidden flag, so screen readers meet the page with the keys
  and the focus, and no other: the screen reader's focus is the
  keyboard's (Bevy hands AccessKit `InputFocus`). Focus on a node off
  the keys is let go, in `PostUpdate` after the pages are placed and in
  `PreUpdate` before keys are sent, as the fade lets go of focus under
  it. Pointer input is left to the carousel's own shields, entities it
  spawns and owns, which follow the committed page at once. A page is
  given its shield in `Structure`, before it is laid out and stacked
  (`UiSystems::Stack`) and so before a pointer can reach it, not as it
  comes: a page copied whole is copied
  before its children, and a shield given it as it landed would be a
  second once its own was copied. `Structure` keeps every shield over
  exactly one page, its only one, whatever moved or copied it: a page
  taken out of its carousel has its shield hidden, kept for a carousel
  it may be put back in, and any other shield is despawned (over a node
  no longer a page, which loses it at once as well, over a copy of a
  page that is none, over a node it was moved onto, or a second over a
  page), so no node is left under one it can't be tapped through. Such
  a node has back, too, what the carousel wrote to the page (its
  translation, visibility and grid cell), as a node is spawned with
  them, so it shows; and a copy of a page is not parked with it, as
  nothing would let go of one that is no page.
- **A copy** of a node is held by the mark if the node is marked, and by
  the kit's holders as their rules find it, as a node spawned there is:
  a copy on a page off the keys is held as it lands there, and one with
  no parent is on no page; a copy of a part is locked, if its own is, at
  the next `UiPhase::Parts`, and one of a locked dropdown at the next
  `VisualStates`, so a copy made after them in a frame takes input
  unlocked until then, as a part spawned there would.
- **The mark** holds as it is put on, as every holder does. A write to
  the flag in place that hides a held node can't be told from the
  hold's own, so a game hides a node by marking it, not by writing the
  flag. It replaces `Decoration`, which did the same thing under a name
  that said only why.
- **A tab put back on the keys** marks its `TabList`'s `SelectedTab`
  changed (`Holdable::put_back` of `TabIndex`): Bevy 0.20.1's
  `update_tablist_derived_state` (bevy_ui_widgets, `tabs.rs`) works out
  a list's roving index and selection only from tabs with a `TabIndex`,
  and only when something it watches changes, which an index put back
  is not.
- What counts as under a node is the kit's `UiTree` (see
  `popups-are-roots-under-their-owner`): a node's popups are under it
  for the fade and the carousel alike.
- **A game that takes `HeldByDragArea` off a control mid-drag** has its
  way until the fingers lift: the control is let go of, and no claim
  holds it again while any area still claims it, a new finger's or
  another area's, so the release reaches it. The kit's own let-go says
  it is the kit's (`grip::release_control` names the control it lets go
  of as it does), so a hold taken off by anyone else where an area
  claims the control is the game's, as a fact rather than by what the
  kit happens not to do. The control is marked (`grip::HoldTakenOff`)
  until the sweep finds it claimed by none; a drag after that holds it
  as any.

The **colours** a fade dims are a thing held too (`anim::ColourTracks`,
a node's record of them), but their own kind's: what it keeps is
listed, and others' writes seen, as the fade paints the node each
frame, multiplied through nested fades, not by observers. A write is
told by its component's change tick against the tick the fade last
painted the node at, for a component that is a colour and nothing else,
and by its value elsewhere. So a copy, a move, a despawn and a let go
go through the record as for every other kind: a copy's colours, which
the clone wrote as the fade left the node's, are the fade's own from the
tick they landed at, and are put back as the copy is let go of. They
lie over what the hold holds of a ring: the fade dims a held ring's
outline as it shows, and puts it back, through the ring's hold.

## Alternatives considered

- **A record per holder** for the keys and for a value, and a shared
  one only for the lock: three traits, three record types, one holder
  of a value only (two would take each other's held value for a write),
  and a count that drifted from the holders on the node.
- **Counting by the kit's steps** (the first holder put the record on,
  held the node, and only then was put on; the last was taken off, then
  counted out a command later): between those writes, which run others'
  code, the record and the node disagreed, and code that followed what
  was held found the wrong answer. Putting the holder on first only
  moved the disagreement to the let go.
- **A relationship** from holder entities to the node: Bevy updates the
  target's collection in the source's `on_insert` hook and `on_discard`,
  the wrong side of the `Add` and `Remove` observers, so it would
  miscount in those very observers; it costs an entity per hold, and a
  holder's identity by entity breaks "one of its kind holds it already"
  and `has_without`.
- **One component per node with a set of holders for everything held:**
  it still needs what the node would have per thing, so it becomes a map
  keyed by thing, and loses `Query<(&mut Held<T>, &mut T)>`.
- **Registering each holder's hooks and requirements from its plugin**
  (`register_component_hooks`, `register_required_components`): Bevy
  takes them only before the holder is first spawned, panicking after,
  and `try_on_add` silently drops a hook for a holder that has one of
  its own. Declaring them in the holder's component leaves nothing to
  forget, or to order.
- **A copy held by the node's holders,** every holder copied with it:
  a kit's holder is held while something about the node in the kit is
  so, which a copy needn't be (a ring on the focus, a scroll's drag, a
  page off the keys for a copy with no parent). Most rules let go of a
  stray at their next run, which would make the copy held a while for
  nothing, but the carousel's finds no copy put nowhere, which would be
  held for good. A copy recorded as it lands, as a
  node spawned held, was what Bevy did with the records' default: it
  took what the node showed while held for the game's, so a copy of a
  marked node stayed hidden once unmarked, and one of a node held by a
  kit's holder, copied without it, was held for good.
- **A clone behaviour for each held component** (`TabIndex`,
  `AccessibilityNode`, ...): they are Bevy's, and a behaviour is given
  only by a component's own `Component` or per cloner; the record is
  the kit's, and knows what the node would have.
- **Telling what a clone left out from the record's clone behaviour
  alone:** it is given neither the filter nor the insert mode, and is
  never asked of a component the node lacks, nor, under
  `InsertMode::Keep`, over a node that has a record. A stand-in for
  each part the filter can't see is the one thing of the kit's it
  decides on as on that part.
- **Watching the copied part's insert** instead of a stand-in: no
  observer is told the insert mode, so a Keep clone's write can't be
  told from a game's, and a part held off is written by no clone.
- **A sentinel value** of the part on the node in its place (a
  `TabIndex(-1)` for a key held off): Bevy's `AcquireFocus` focuses a
  node with a negative `TabIndex`, and a marker (`ActivateOnPress`,
  `InteractionDisabled`) has no value to stand for its absence.
- **A child entity** that carries the game's part: a clone copies no
  children unless linked, a linked one's deny would reach the child's
  real `TabIndex` and make it focusable, and it puts a non-UI child
  under a `Node`.
- **A resource keyed by entity** of what each node would have: Bevy's
  filter never sees it, so it can't follow a deny, an opt-in or Keep.
- **Stand-ins on held nodes only:** `InsertMode::Keep` goes by what the
  node it lands on has, so it couldn't tell a free node with its own
  part from a held one with none, and put the copied part over the
  first and left the second without it. On every node the game gives
  the part, it skips exactly what it would skip of the game's.
- **A stand-in type per kind,** each with its own clone function and
  its own way to the copy (before the write, through a side table read
  by an observer, and after it): they drifted (two didn't require their
  part, so a deny of it let them through), and every kind held would
  add one. One generic stand-in, one report, and one landing over a kept
  record, by the kinds' own `landing` and `copied`, serve all.
- **A stand-in that writes itself onto the copy,** so that its hooks
  run after the write: it requires its part, whose requirement Bevy
  would build where a deny of the part alone left none.
- **Leaving `remove_with_requires` unsupported** on the public holders:
  it is a stock Bevy call on a public type, and it left the node held
  for good.

## Consequences

What a game sees:

- A game's tab groups on or in a page are its own: Tab passes a page
  off the keys by whatever groups are there, and a page given the keys
  keeps the group the game gave it. A page sliding in or out is off the
  arrows too. During the first half of a slide, the page going away
  keeps the keys, the focus and the screen readers, and the page coming
  in, though it shows and takes taps, has none of them until the pan is
  half way to it.
- A game's write to anything the kit holds is the node's once the kit
  lets go: a lock on a stepper's key, a pager's step, a choice's option
  or a dropdown; a cursor on a control that stops looking disabled; an
  outline on a widget whose ring goes; a press or a tap on a control
  out of its scroll; a key or a group on a carousel page; a node shown
  or hidden from screen readers by its accessibility node. A write made
  as a holder lands, from the game's observer of it, is the node's own.
- A holder taken off from a game's code that the hold's own writes run
  lets go, and the node is as it was: a button unlocked from an
  observer of its cursor held at "not allowed" shows its own cursor; a
  control moved out of its scroll as its press is held off activates on
  press; a dropdown that stops being one as it is locked is unlocked; a
  key moved off its carousel page as it goes off the keys is on them.
  One put back from an observer of its going holds on: a node marked
  `HiddenFromScreenReaders` again as its mark comes off stays hidden.
- A holder taken off with its requirements (`remove_with_requires`)
  lets go like any other, and the holders it leaves hold on; what the
  game wrote to the node before the record is back is seen as a write
  while held.
- A game that despawns a node from an observer of what the kit writes
  there despawns it, and the kit goes on with every other node.
- A node a game copies with Bevy's entity cloning has a copy as the
  game set the node: a copy of a marked node is marked, hidden, and as
  the game had the node once unmarked; a copy of a button on a page off
  the keys has the tab index the game gave it once on no such page; a
  copy of a node held at a value has its own value once let go of.
  Copied over a node, it writes the copied node as the game set it.
  What the clone is told to leave out, by a deny, an opt-in clone that
  doesn't allow it, or `InsertMode::Keep` over what the node has, the
  copy leaves out of what is held as of the rest, held off or not: a
  copy of a page that denies its tab index has none, and one copied
  over a faded node leaves it the colours the clone left out, its own,
  dimmed as its fade dims them.
- A node the game gives a component the kit can hold (the keys, a lock,
  a tap, a cursor, a picking policy, an outline) has a stand-in of it,
  held or not; a held node has one beside its accessibility node, and a
  faded node one beside each colour component. They are sparse,
  immutable and of no data, and none is public, so a game's query sees
  them only by type name (in an archetype, a remote `list`, an
  inspector). A copy that lands held, of a node holding a component off
  whose game has it, over a held node whose game has none, has the
  game's put on and taken off again as it lands, which its `Add` and
  `Remove` observers see.
- Taking the mark off puts the flag back as the node would have it
  without the mark, not always shown. A node the game hid in place while
  held looks as held, so is put back as recorded before.

The limits of what a write can be seen as:

- A clone that offers nothing of the kit's copies what the node shows
  while held, as it would of a node no hold knows of: an opt-in clone
  that allows a held component (an `InteractionDisabled`, an
  `AccessibilityNode`, a colour) but no holder of it, whose requirements
  would bring the record. Nothing it does reaches the kit, so nothing
  tells the copy from a node spawned so. An opt-out clone that denies a
  holder still copies the record, and the copy is never held.
- A clone's filter is asked only of what the copied node has, so where
  the hold takes a component off, nothing it does about that component
  differs from leaving it alone: an opt-in clone that allows it, with a
  holder, copies none; and one that denies it alone
  (`without_required_by_components`), which leaves the stand-in, copies
  the game's with the record. Bevy offers the clone behaviour of no
  component the source lacks, and tells none what it left out (#45).
- A deny of a part alone under `InsertMode::Keep`, onto a held node the
  game gave none of it, brings it, for every kind: the stand-in, which
  the deny leaves and the node lacks, is copied, and says the clone took
  the part.
- An opt-in clone that allows a part only where the node lacks it
  (`allow_if_new`), with a game's holder, onto a held node that shows
  it, leaves the node's own, as one that doesn't allow it: nothing tells
  the two apart.
- A move under `InsertMode::Keep`, or an opt-in move of a game's
  holder, onto a held node with no accessibility node or colour of its
  own: Bevy runs the step the kit queues at the removal from the moved
  node, before it writes the copy, and nothing of the kit's after. So
  the flag and the colours the move writes there are taken as the
  node's own as the copied node showed them: a copy of a hidden node
  stays hidden once let go of. A copy that isn't a move lands after its
  write.
- A key a game takes off a held node can't be seen, because the node has
  none, so the one from before comes back. A key that comes with a
  component a game puts on a held node because that component requires
  it (Bevy's `Tab` requires `TabIndex(-1)`) is recorded as the latest
  write.
- An insert that inserts nothing on a held node that has the component
  (`insert_if_new`, or a component that requires it) makes no `Insert`
  and leaves no change tick, so it is not seen: a game that asks for a
  lock "if there is none" on a node the kit holds locked gets none once
  the kit lets go. A write past change detection, or one in place that
  writes the very value held, looks as the kit's.
- A lock or a value a game takes off a held node is put back at the next
  command flush, so for that moment the node is without it to `Remove`
  and `Add` observers.
- A game's cursor written in `PreUpdate` after the kit holds it back
  shows for that frame; an outline written in `Last` after
  `UiPhase::FinalPaint` is drawn for that frame, around the ring as laid
  out, and held back in the next.

What it costs:

- Each holder's insert brings its records and runs one more hook, and
  each removal one more, and the record's own; a record is let go of at
  the command flush after its last holder goes. A despawned held node
  keeps its records aside until that flush. Each record's insert runs
  its `on_insert` hook, which looks at the record's stage and returns
  unless it is a copy landing.
- A copy reads each record on the node it copies, once, and is held, or
  has what it keeps put back, at the clone's flush. Each stand-in is
  one more sparse component, kept by an observer of its part's `Add`
  and `Remove`, which queues work only for a node a record holds, or
  for any node for a whole component's (`fading/*`, `idle/*`,
  `screen_appears/*` in the benches). A fade puts the
  colours back from a command as it lets go, through a query of its own,
  once per node; while it fades, it tells a colour written by its tick,
  as Bevy's `Changed` does (`fading/*` in the benches).
- A settled screen costs nothing: the parts' checks read a tick and the
  owners' change ticks, the cursor is held by observers, each lit ring
  costs two looks at its outline's change tick per frame, and
  `hide_again` visits only the nodes whose accessibility node changed.
  A frame in which a part, an owner or any node's parent came or went
  costs a walk up from each stepper key and pager step and a look at
  each choice option's parent; during a drag, a look at the held
  control's ancestors.
- Every `ChildOf`, `PopupOf` and `Scroll` insert or removal, and each
  of a part's or owner's, runs one more observer, which marks
  `PartsMoved` or queues work only under a parked page, for a held node,
  or while a control would activate on press.

What it asks of the kit's code:

- A holder is declared by `hold::holder!`, and watched by
  `hold::watch` from each plugin that puts it on. One the game puts on
  is declared `game`, and one the kit puts on `kit`.
- A field held needs a record kind and a way of seeing writes of its
  own, as the hidden flag has.
